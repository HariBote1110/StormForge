//! Follow Steam's `logs/content_log.txt` to learn when a "verify integrity" run has
//! finished. The app manifest (`.acf`) is only written after completion, so it cannot be
//! used to watch progress; the content log is appended to while Steam works.
//!
//! Completion is the line `AppID <id> scheduler finished : removed from schedule (result
//! <result>, ...)`. The earlier `staying in schedule` line is an intermediate state (more
//! Steam work for the app may follow) and does not count as completion.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;

/// A line of the content log that matters for a verification run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationEvent {
    /// `Start validating appID <id> ...`
    Started,
    /// `Validation: full scan in "<dir>" found N/M mismatching files (...)`, as the text
    /// after `found ` up to and including the closing `)`.
    MismatchSummary(String),
    /// `AppID <id> scheduler finished : removed from schedule (result <result>, ...)`
    Finished { result: String },
}

/// How a verification run ended, as reported by Steam.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationOutcome {
    /// Steam's result text, e.g. `No Error`.
    pub result: String,
    /// The last mismatch summary seen during the run, if any.
    pub summary: Option<String>,
}

impl ValidationOutcome {
    /// True when Steam reported success.
    pub fn succeeded(&self) -> bool {
        self.result == "No Error"
    }
}

#[derive(Debug, Error)]
pub enum WaitError {
    /// No `Start validating` line appeared within the start timeout.
    #[error("Steam did not start validating within the timeout")]
    NotStarted,
    /// The run started but did not finish within the total timeout.
    #[error("timed out waiting for Steam to finish validating")]
    TimedOut,
    #[error("io error: {0}")]
    Io(#[from] io::Error),
}

/// Classify one line of the content log for the given app ID.
pub fn parse_line(line: &str, app_id: &str) -> Option<ValidationEvent> {
    if line.contains(&format!("Start validating appID {app_id} ")) {
        return Some(ValidationEvent::Started);
    }

    if line.contains("Validation: full scan in") {
        let (_, after_found) = line.split_once(" found ")?;
        // Keep up to and including the `)` that closes the size in parentheses.
        let end = after_found.find(')')?;
        return Some(ValidationEvent::MismatchSummary(after_found[..=end].to_string()));
    }

    let marker = format!("AppID {app_id} scheduler finished : removed from schedule (result ");
    let start = line.find(&marker)? + marker.len();
    let result = line[start..].split(',').next()?.trim();
    (!result.is_empty()).then(|| ValidationEvent::Finished { result: result.to_string() })
}

/// Read the bytes in `[from, to)` of `path`. A file that has disappeared counts as empty.
fn read_range(path: &Path, from: u64, to: u64) -> io::Result<Vec<u8>> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    file.seek(SeekFrom::Start(from))?;
    let mut buf = Vec::new();
    file.take(to - from).read_to_end(&mut buf)?;
    Ok(buf)
}

/// Poll `log_path` from `start_offset` until the verification for `app_id` finishes.
///
/// Only bytes appended after `start_offset` are read. Events before the `Started` line
/// are ignored. A file that shrinks below the read position is treated as rotated and is
/// read again from the start. A missing file counts as "no new data yet". A partial last
/// line is buffered until its newline arrives.
pub fn wait_for_validation(
    log_path: &Path,
    start_offset: u64,
    app_id: &str,
    start_timeout: Duration,
    total_timeout: Duration,
    poll: Duration,
) -> Result<ValidationOutcome, WaitError> {
    let began = Instant::now();
    let mut position = start_offset;
    let mut pending: Vec<u8> = Vec::new();
    let mut started = false;
    let mut summary: Option<String> = None;

    loop {
        let len = match fs::metadata(log_path) {
            Ok(meta) => Some(meta.len()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => return Err(err.into()),
        };

        if let Some(len) = len {
            if len < position {
                // The log was rotated: read the new file from its beginning.
                position = 0;
                pending.clear();
            }
            if len > position {
                let chunk = read_range(log_path, position, len)?;
                position += chunk.len() as u64;
                pending.extend_from_slice(&chunk);

                // Only complete lines are classified; a partial tail waits in `pending`.
                while let Some(newline) = pending.iter().position(|&b| b == b'\n') {
                    let line_bytes: Vec<u8> = pending.drain(..=newline).collect();
                    let line = String::from_utf8_lossy(&line_bytes);
                    match parse_line(line.trim_end(), app_id) {
                        Some(ValidationEvent::Started) if !started => started = true,
                        Some(ValidationEvent::MismatchSummary(text)) if started => summary = Some(text),
                        Some(ValidationEvent::Finished { result }) if started => {
                            return Ok(ValidationOutcome { result, summary });
                        }
                        _ => {}
                    }
                }
            }
        }

        let elapsed = began.elapsed();
        if !started && elapsed >= start_timeout {
            return Err(WaitError::NotStarted);
        }
        if elapsed >= total_timeout {
            return Err(WaitError::TimedOut);
        }
        thread::sleep(poll);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::thread;

    const APP: &str = "573090";

    // Real lines copied verbatim from a macOS content_log.txt (trailing space included).
    const START: &str = "[2026-12-03 23:35:22] Start validating appID 573090 on BuildID 26998475";
    const MISMATCH: &str = "[2026-12-03 23:35:27] Validation: full scan in \"/Users/example/Library/Application Support/Steam/steamapps/common/Stormworks\" found 192/12640 mismatching files (9.96 MB/1.33 GB) in 4 seconds).";
    const STAYING: &str = "[2026-12-03 23:35:29] AppID 573090 scheduler finished : staying in schedule (result No Error, state 0xc)";
    const FINISHED: &str = "[2026-12-03 23:35:39] AppID 573090 scheduler finished : removed from schedule (result No Error, state 0xc) ";

    fn finished_with(result: &str) -> String {
        format!("[2026-12-03 23:35:39] AppID 573090 scheduler finished : removed from schedule (result {result}, state 0xc) ")
    }

    fn append(path: &Path, text: &str) {
        let mut file = fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn parses_real_started_line() {
        assert_eq!(parse_line(START, APP), Some(ValidationEvent::Started));
    }

    #[test]
    fn parses_real_mismatch_line_into_summary() {
        assert_eq!(
            parse_line(MISMATCH, APP),
            Some(ValidationEvent::MismatchSummary(
                "192/12640 mismatching files (9.96 MB/1.33 GB)".to_string()
            ))
        );
    }

    #[test]
    fn parses_real_finished_line_with_trailing_space() {
        assert_eq!(
            parse_line(FINISHED, APP),
            Some(ValidationEvent::Finished { result: "No Error".to_string() })
        );
    }

    #[test]
    fn intermediate_staying_in_schedule_is_not_completion() {
        assert_eq!(parse_line(STAYING, APP), None);
    }

    #[test]
    fn other_app_id_is_ignored() {
        let other_start = START.replace("appID 573090", "appID 123");
        let other_finish = FINISHED.replace("AppID 573090", "AppID 123");
        assert_eq!(parse_line(&other_start, APP), None);
        assert_eq!(parse_line(&other_finish, APP), None);
    }

    #[test]
    fn unrelated_line_is_ignored() {
        assert_eq!(parse_line("[2026-12-03 23:35:22] AppID 573090 state changed : Fully Installed,", APP), None);
    }

    #[test]
    fn detects_run_appended_after_delay_with_summary() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("content_log.txt");
        fs::write(&log, "old unrelated line\n").unwrap();
        let offset = fs::metadata(&log).unwrap().len();

        let writer_log = log.clone();
        let writer = thread::spawn(move || {
            thread::sleep(ms(100));
            append(&writer_log, &format!("{START}\n"));
            thread::sleep(ms(50));
            append(&writer_log, &format!("{MISMATCH}\n"));
            thread::sleep(ms(50));
            append(&writer_log, &format!("{FINISHED}\n"));
        });

        let outcome = wait_for_validation(&log, offset, APP, ms(5000), ms(10_000), ms(10)).unwrap();
        writer.join().unwrap();
        assert_eq!(outcome.result, "No Error");
        assert!(outcome.succeeded());
        assert_eq!(outcome.summary.as_deref(), Some("192/12640 mismatching files (9.96 MB/1.33 GB)"));
    }

    #[test]
    fn ignores_completion_lines_before_start_offset() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("content_log.txt");
        fs::write(&log, format!("{START}\n{}\n", finished_with("Old Failure"))).unwrap();
        let offset = fs::metadata(&log).unwrap().len();

        let writer_log = log.clone();
        let writer = thread::spawn(move || {
            thread::sleep(ms(50));
            append(&writer_log, &format!("{START}\n{FINISHED}\n"));
        });

        let outcome = wait_for_validation(&log, offset, APP, ms(5000), ms(10_000), ms(10)).unwrap();
        writer.join().unwrap();
        assert_eq!(outcome.result, "No Error");
    }

    #[test]
    fn finished_before_started_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("content_log.txt");
        fs::write(&log, "").unwrap();

        let writer_log = log.clone();
        let writer = thread::spawn(move || {
            thread::sleep(ms(50));
            append(&writer_log, &format!("{}\n{START}\n{}\n", finished_with("Stale"), finished_with("No Error")));
        });

        let outcome = wait_for_validation(&log, 0, APP, ms(5000), ms(10_000), ms(10)).unwrap();
        writer.join().unwrap();
        assert_eq!(outcome.result, "No Error");
    }

    #[test]
    fn no_start_within_start_timeout_is_not_started() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("content_log.txt");
        fs::write(&log, "").unwrap();

        let result = wait_for_validation(&log, 0, APP, ms(100), ms(5000), ms(10));
        assert!(matches!(result, Err(WaitError::NotStarted)), "{result:?}");
    }

    #[test]
    fn started_without_finish_is_timed_out() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("content_log.txt");
        fs::write(&log, format!("{START}\n{STAYING}\n")).unwrap();

        let result = wait_for_validation(&log, 0, APP, ms(5000), ms(200), ms(10));
        assert!(matches!(result, Err(WaitError::TimedOut)), "{result:?}");
    }

    #[test]
    fn rotation_by_truncate_and_rewrite_is_still_detected() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("content_log.txt");
        // A long filler so the rewritten (shorter) file is smaller than the read position.
        let filler = "x".repeat(4096);
        fs::write(&log, format!("{filler}\n")).unwrap();
        let offset = fs::metadata(&log).unwrap().len();

        let writer_log = log.clone();
        let writer = thread::spawn(move || {
            thread::sleep(ms(100));
            fs::write(&writer_log, format!("{START}\n{FINISHED}\n")).unwrap();
        });

        let outcome = wait_for_validation(&log, offset, APP, ms(5000), ms(10_000), ms(10)).unwrap();
        writer.join().unwrap();
        assert_eq!(outcome.result, "No Error");
    }

    #[test]
    fn partial_line_written_in_two_chunks_is_parsed_once_complete() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("content_log.txt");
        fs::write(&log, "").unwrap();

        let writer_log = log.clone();
        let writer = thread::spawn(move || {
            append(&writer_log, &format!("{START}\nAppID 573090 scheduler finished : removed from sch"));
            thread::sleep(ms(80));
            append(&writer_log, "edule (result No Error, state 0xc) \n");
        });

        let outcome = wait_for_validation(&log, 0, APP, ms(5000), ms(10_000), ms(10)).unwrap();
        writer.join().unwrap();
        assert_eq!(outcome.result, "No Error");
    }
}
