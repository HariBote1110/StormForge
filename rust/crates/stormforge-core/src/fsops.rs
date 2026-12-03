//! Low-level filesystem primitives optimised for copy-on-write filesystems.
//!
//! On APFS (macOS) and ReFS (Windows Dev Drive), cloning a file is a constant-time
//! metadata operation rather than a data copy — measured ~11x faster than a byte copy
//! for a 104MB mod on APFS. `clone_or_copy_file` uses `reflink-copy` to clone where the
//! filesystem supports it and silently falls back to a normal copy elsewhere, so all
//! callers can treat it as "the fast copy".

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rayon::prelude::*;

/// Run `op`, retrying with linear backoff while it fails with `DirectoryNotEmpty`.
/// Other errors and success return immediately; after the last attempt the last
/// error is returned.
pub fn retry_on_dir_not_empty<T>(
    attempts: u32,
    delay: Duration,
    mut op: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let mut attempt = 1;
    loop {
        match op() {
            Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty && attempt < attempts => {
                std::thread::sleep(delay * attempt);
                attempt += 1;
            }
            result => return result,
        }
    }
}

/// Remove a directory tree, tolerating transient `DirectoryNotEmpty` errors caused by
/// other processes (Steam, Spotlight, Finder) creating entries while it is removed.
/// A missing path counts as success, since an earlier partial attempt may have removed it.
pub fn remove_dir_all_robust(path: &Path) -> io::Result<()> {
    retry_on_dir_not_empty(5, Duration::from_millis(200), || match fs::remove_dir_all(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    })
}

/// Copy a single file, preferring a filesystem clone (reflink/clonefile) and falling
/// back to a regular copy. Overwrites an existing destination file (clonefile refuses
/// to overwrite, so any existing destination is removed first).
pub fn clone_or_copy_file(src: &Path, dst: &Path) -> io::Result<()> {
    remove_existing(dst)?;
    // `reflink_or_copy` returns Ok(None) when a clone succeeded, Ok(Some(bytes)) when
    // it had to fall back to a byte copy — both are success for our purposes.
    reflink_copy::reflink_or_copy(src, dst).map(|_| ())
}

/// Remove `dst` if present, treating "already absent" as success. Avoids an extra
/// `exists()` stat per file — the common case (new backup/apply) always misses anyway.
fn remove_existing(dst: &Path) -> io::Result<()> {
    match fs::remove_file(dst) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Copy a single file within a `clone_dir_recursive` call, using `try_reflink` to decide
/// (once per call, not once per file) whether the filesystem pair supports cloning.
fn clone_or_copy_file_tracked(src: &Path, dst: &Path, try_reflink: &AtomicBool) -> io::Result<()> {
    remove_existing(dst)?;

    if try_reflink.load(Ordering::Relaxed) {
        match reflink_copy::reflink_or_copy(src, dst)? {
            // Clone succeeded.
            None => Ok(()),
            // Fell back to a byte copy — the filesystem pair doesn't support cloning
            // (e.g. NTFS). Remember that for the rest of this call so we stop paying
            // for a failing clone ioctl on every subsequent file.
            Some(_) => {
                try_reflink.store(false, Ordering::Relaxed);
                Ok(())
            }
        }
    } else {
        fs::copy(src, dst).map(|_| ())
    }
}

/// Recursively copy the contents of `src` into `dst` using `clone_or_copy_file` for
/// every file. Creates `dst` (and subdirectories) as needed and overwrites existing
/// files, matching `fs-extra`'s `fs.copy(src, dst, { overwrite: true })` semantics.
///
/// Directory walking and file creation happen up front (sequentially, they're cheap),
/// then all file copies run in parallel with rayon — copy latency, not bandwidth, is
/// the bottleneck for many small files, so parallelising it is the biggest lever.
pub fn clone_dir_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    let mut dirs = vec![dst.to_path_buf()];
    let mut files = Vec::new();
    collect_tree(src, dst, &mut dirs, &mut files)?;

    for dir in &dirs {
        fs::create_dir_all(dir)?;
    }

    // Reflink support is per volume-pair, not global, so this flag is scoped to a
    // single `clone_dir_recursive` call rather than cached process-wide: a different
    // call (different src/dst filesystems) may have different clone support.
    let try_reflink = AtomicBool::new(true);
    files
        .par_iter()
        .try_for_each(|(src_path, dst_path)| -> io::Result<()> {
            clone_or_copy_file_tracked(src_path, dst_path, &try_reflink)
        })
}

/// Walk `src` recursively, recording every directory that needs creating under `dst`
/// (including empty ones) and every (src, dst) file pair that needs copying.
fn collect_tree(
    src: &Path,
    dst: &Path,
    dirs: &mut Vec<PathBuf>,
    files: &mut Vec<(PathBuf, PathBuf)>,
) -> io::Result<()> {
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());

        if file_type.is_dir() {
            dirs.push(dst_path.clone());
            collect_tree(&src_path, &dst_path, dirs, files)?;
        } else if file_type.is_file() {
            files.push((src_path, dst_path));
        }
        // Symlinks are intentionally not followed/recreated; mod packages and the
        // vanilla rom backup are not expected to contain them.
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_file(path: &Path, contents: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = fs::File::create(path).unwrap();
        file.write_all(contents.as_bytes()).unwrap();
    }

    #[test]
    fn clones_a_file() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src.txt");
        let dst = tmp.path().join("dst.txt");
        write_file(&src, "hello");

        clone_or_copy_file(&src, &dst).unwrap();
        assert_eq!(fs::read_to_string(&dst).unwrap(), "hello");
    }

    #[test]
    fn overwrites_existing_destination() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src.txt");
        let dst = tmp.path().join("dst.txt");
        write_file(&src, "new contents");
        write_file(&dst, "old contents");

        clone_or_copy_file(&src, &dst).unwrap();
        assert_eq!(fs::read_to_string(&dst).unwrap(), "new contents");
    }

    #[test]
    fn clones_a_directory_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        write_file(&src.join("a.txt"), "a");
        write_file(&src.join("sub").join("b.txt"), "b");

        let dst = tmp.path().join("dst");
        clone_dir_recursive(&src, &dst).unwrap();

        assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "a");
        assert_eq!(fs::read_to_string(dst.join("sub").join("b.txt")).unwrap(), "b");
    }

    #[test]
    fn preserves_empty_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        fs::create_dir_all(src.join("empty_sub")).unwrap();
        write_file(&src.join("a.txt"), "a");

        let dst = tmp.path().join("dst");
        clone_dir_recursive(&src, &dst).unwrap();

        assert!(dst.join("empty_sub").is_dir());
        assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "a");
    }

    #[test]
    fn overwrites_existing_directory_contents() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        write_file(&src.join("a.txt"), "new");

        let dst = tmp.path().join("dst");
        write_file(&dst.join("a.txt"), "old");

        clone_dir_recursive(&src, &dst).unwrap();

        assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "new");
    }

    #[test]
    fn clones_a_deeply_nested_tree_with_many_files_in_parallel() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");

        // Spread 200 files across several nested subdirectories (3+ levels deep) so a
        // parallel-copy bug (e.g. writing a file before its parent directory exists)
        // would show up as a missing/failed file rather than being masked by luck.
        let subdirs = [
            "a",
            "a/b",
            "a/b/c",
            "d/e/f",
            "d/e/g",
            "h",
        ];
        let mut expected = Vec::new();
        for i in 0..200 {
            let subdir = subdirs[i % subdirs.len()];
            let rel = PathBuf::from(subdir).join(format!("file_{i}.txt"));
            let contents = format!("contents-{i}");
            write_file(&src.join(&rel), &contents);
            expected.push((rel, contents));
        }

        let dst = tmp.path().join("dst");
        clone_dir_recursive(&src, &dst).unwrap();

        for (rel, contents) in &expected {
            assert_eq!(
                fs::read_to_string(dst.join(rel)).unwrap(),
                *contents,
                "mismatch for {rel:?}"
            );
        }
    }

    #[test]
    fn retry_succeeds_after_two_dir_not_empty_failures() {
        let mut calls = 0;
        let result = retry_on_dir_not_empty(3, Duration::ZERO, || {
            calls += 1;
            if calls <= 2 {
                Err(io::Error::from(io::ErrorKind::DirectoryNotEmpty))
            } else {
                Ok(42)
            }
        });
        assert_eq!(result.unwrap(), 42);
        assert_eq!(calls, 3);
    }

    #[test]
    fn retry_gives_up_after_n_attempts_with_dir_not_empty() {
        let mut calls = 0;
        let result: io::Result<()> = retry_on_dir_not_empty(4, Duration::ZERO, || {
            calls += 1;
            Err(io::Error::from(io::ErrorKind::DirectoryNotEmpty))
        });
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::DirectoryNotEmpty);
        assert_eq!(calls, 4);
    }

    #[test]
    fn retry_returns_other_errors_after_one_call() {
        let mut calls = 0;
        let result: io::Result<()> = retry_on_dir_not_empty(5, Duration::ZERO, || {
            calls += 1;
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        });
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(calls, 1);
    }

    #[test]
    fn retry_success_on_first_try_calls_once() {
        let mut calls = 0;
        let result = retry_on_dir_not_empty(5, Duration::ZERO, || {
            calls += 1;
            Ok("done")
        });
        assert_eq!(result.unwrap(), "done");
        assert_eq!(calls, 1);
    }

    #[test]
    fn remove_dir_all_robust_removes_populated_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("rom");
        write_file(&root.join("a.txt"), "a");
        write_file(&root.join("sub").join("b.txt"), "b");

        remove_dir_all_robust(&root).unwrap();
        assert!(!root.exists());
    }

    #[test]
    fn remove_dir_all_robust_missing_path_is_ok() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("does-not-exist");

        remove_dir_all_robust(&missing).unwrap();
    }
}
