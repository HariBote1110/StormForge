// Worker-thread + Slint-timer boilerplate shared by every long-running rom job.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, TryRecvError};
use std::thread;

use slint::{ComponentHandle, SharedString};

use stormforge_core::apply::ApplyStats;

use crate::model::refresh;
use crate::MainWindow;

/// Format apply statistics for the status line, with thousands separators for the
/// unchanged count (which can be ~15,000 on a real rom).
pub fn format_stats(stats: &ApplyStats, elapsed: std::time::Duration) -> String {
    fn thousands(n: usize) -> String {
        let digits = n.to_string();
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                out.push(',');
            }
            out.push(c);
        }
        out
    }
    let mode = if stats.full_rebuild { " (full rebuild)" } else { "" };
    format!(
        "Applied{}: restored {}, copied {}, removed {}, unchanged {} in {:.2}s",
        mode,
        thousands(stats.restored),
        thousands(stats.copied),
        thousands(stats.removed),
        thousands(stats.unchanged),
        elapsed.as_secs_f64(),
    )
}

/// Run `job` on a worker thread while the window shows a busy state, then report its
/// status string and refresh the models. A Slint timer polls for completion so the UI
/// event loop never blocks.
pub fn run_worker(
    window: &MainWindow,
    store_path: PathBuf,
    busy_text: &str,
    clear_pending_on_success: bool,
    job: impl FnOnce() -> Result<String, String> + Send + 'static,
) {
    window.set_busy(true);
    window.set_status_text(SharedString::from(busy_text));

    let (tx, rx) = mpsc::channel::<Result<String, String>>();
    thread::spawn(move || {
        let _ = tx.send(job());
    });

    let window_weak = window.as_weak();
    let timer = Rc::new(slint::Timer::default());
    let timer_for_closure = timer.clone();
    timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(100), move || {
        if let Ok(result) = rx.try_recv() {
            if let Some(window) = window_weak.upgrade() {
                window.set_busy(false);
                match result {
                    Ok(msg) => {
                        window.set_status_text(SharedString::from(msg));
                        if clear_pending_on_success {
                            window.set_pending(false);
                        }
                    }
                    Err(err) => window.set_status_text(SharedString::from(
                        crate::i18n::I18n::for_store(&store_path).f("FAILED_PREFIX", &[&err]),
                    )),
                }
                refresh(&window, &store_path);
            }
            timer_for_closure.stop();
        }
    });
    // Slint timers stop when dropped; keep this one alive until it stops itself.
    std::mem::forget(timer);
}

/// Run `job` on a worker thread without touching the busy state. The status line is only
/// updated when `job` returns `Some`, so a clean result is silent. Used for startup checks.
pub fn run_background_check(window: &MainWindow, job: impl FnOnce() -> Option<String> + Send + 'static) {
    let (tx, rx) = mpsc::channel::<Option<String>>();
    thread::spawn(move || {
        let _ = tx.send(job());
    });

    let window_weak = window.as_weak();
    let timer = Rc::new(slint::Timer::default());
    let timer_for_closure = timer.clone();
    timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(100), move || {
        match rx.try_recv() {
            Ok(result) => {
                if let (Some(window), Some(message)) = (window_weak.upgrade(), result) {
                    window.set_status_text(SharedString::from(message));
                }
                timer_for_closure.stop();
            }
            // The worker thread is gone without a result: stop polling.
            Err(TryRecvError::Disconnected) => timer_for_closure.stop(),
            Err(TryRecvError::Empty) => {}
        }
    });
    // Slint timers stop when dropped; keep this one alive until it stops itself.
    std::mem::forget(timer);
}
