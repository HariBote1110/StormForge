//! Benchmark: vanilla rom backup speed against the *real* Stormworks installation.
//!
//! Unlike `smoke_real_rom`, this example never writes to the game rom at all — it only
//! reads it. The rom is cloned into a fresh `tempfile::tempdir()` for every run and that
//! directory is discarded afterwards, so it is always safe to run and needs no opt-in
//! environment variable.
//!
//! This exists to capture a before/after baseline for optimising
//! `fsops::clone_dir_recursive`, which currently copies files strictly sequentially (the
//! equivalent function in `apply.rs` was already parallelised with rayon).
//!
//! ## Safety
//! - The rom is only ever opened via `fsops::clone_dir_recursive`, which reads from `src`
//!   and writes to `dst`; `src` here is always the real rom path and `dst` is always a
//!   freshly created tempdir. Nothing under the rom directory is ever written to.
//! - Output never lands in `mods::default_vanilla_backup_dir()`, `%APPDATA%`, or any
//!   other persistent location.
//!
//! Run with:
//!   cargo run --release -p stormforge-core --example bench_backup_real
//!
//! Environment variables:
//!   STORMFORGE_BENCH_GAME_DIR    fallback game directory if Steam auto-detection fails.
//!   STORMFORGE_BENCH_RUNS        number of times to repeat the backup (default 1). Each
//!                                 run uses a brand new tempdir so no run ever overwrites
//!                                 files copied by a previous run.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use stormforge_core::fsops;
use stormforge_core::rom;
use stormforge_core::steam;

/// Formats a byte count with thousands separators, e.g. `1234567` -> `1,234,567`.
fn with_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().rev().enumerate() {
        if i != 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out.chars().rev().collect()
}

/// Recursively collects every file under `root`, returning paths relative to `root`.
fn collect_files_relative(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect_files_relative_inner(root, root, &mut out);
    out.sort();
    out
}

fn collect_files_relative_inner(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files_relative_inner(root, &path, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_path_buf());
        }
    }
}

/// Total size in bytes and file count for everything under `root`.
fn dir_stats(root: &Path) -> (u64, u64) {
    let files = collect_files_relative(root);
    let mut total_size = 0u64;
    for rel in &files {
        if let Ok(metadata) = fs::metadata(root.join(rel)) {
            total_size += metadata.len();
        }
    }
    (files.len() as u64, total_size)
}

/// Returns the median of a slice of durations. Panics on an empty slice.
fn median(mut durations: Vec<Duration>) -> Duration {
    durations.sort();
    let mid = durations.len() / 2;
    if durations.len().is_multiple_of(2) {
        (durations[mid - 1] + durations[mid]) / 2
    } else {
        durations[mid]
    }
}

fn main() {
    println!("==> Detecting game directory");
    let game_dir = steam::detect_game_path().or_else(|| std::env::var("STORMFORGE_BENCH_GAME_DIR").ok().map(PathBuf::from));
    let game_dir = match game_dir {
        Some(dir) => dir,
        None => {
            eprintln!("Could not detect the Stormworks install path via Steam, and");
            eprintln!("STORMFORGE_BENCH_GAME_DIR was not set. Aborting.");
            std::process::exit(1);
        }
    };
    println!("    game directory: {}", game_dir.display());

    println!("==> Resolving rom path");
    let rom_path = rom::get_rom_path(&game_dir);
    println!("    rom path: {}", rom_path.display());
    if !rom_path.exists() {
        eprintln!("Rom path does not exist. Aborting.");
        std::process::exit(1);
    }

    let (rom_files, rom_size) = dir_stats(&rom_path);
    if rom_files == 0 {
        eprintln!("Rom directory contains no files. Aborting.");
        std::process::exit(1);
    }
    println!("    {} files, {} bytes", with_thousands(rom_files), with_thousands(rom_size));

    let runs: usize = std::env::var("STORMFORGE_BENCH_RUNS")
        .ok()
        .and_then(|s| s.parse().ok())
        .filter(|&n| n > 0)
        .unwrap_or(1);
    println!("==> Running vanilla backup benchmark ({runs} run(s))");

    let mut elapsed_runs: Vec<Duration> = Vec::with_capacity(runs);
    for run in 1..=runs {
        // A fresh tempdir per run so we always measure a cold copy, never an overwrite
        // of files left behind by a previous run.
        let tmp = tempfile::tempdir().expect("failed to create tempdir");
        let dst = tmp.path().join("vanilla_backup");

        let t = Instant::now();
        fsops::clone_dir_recursive(&rom_path, &dst).expect("clone_dir_recursive failed");
        let elapsed = t.elapsed();

        let throughput_mb_s = (rom_size as f64 / 1_048_576.0) / elapsed.as_secs_f64().max(f64::EPSILON);
        let avg_ms_per_file = (elapsed.as_secs_f64() * 1000.0) / rom_files as f64;
        println!(
            "    run {run}/{runs}: {:.3}s ({:.2} MB/s, {:.3} ms/file)",
            elapsed.as_secs_f64(),
            throughput_mb_s,
            avg_ms_per_file
        );

        elapsed_runs.push(elapsed);
        // `tmp` is dropped here, deleting the tempdir before the next run starts.
    }

    let median_elapsed = median(elapsed_runs.clone());
    let median_throughput_mb_s = (rom_size as f64 / 1_048_576.0) / median_elapsed.as_secs_f64().max(f64::EPSILON);
    let median_avg_ms_per_file = (median_elapsed.as_secs_f64() * 1000.0) / rom_files as f64;

    println!("\n==> Summary");
    if runs > 1 {
        println!(
            "    median over {runs} runs: {:.3}s ({:.2} MB/s, {:.3} ms/file)",
            median_elapsed.as_secs_f64(),
            median_throughput_mb_s,
            median_avg_ms_per_file
        );
    }
    println!(
        "    BENCH_BACKUP_REAL: files={} bytes={} median_seconds={:.3} median_mb_per_s={:.2} median_ms_per_file={:.3}",
        rom_files,
        rom_size,
        median_elapsed.as_secs_f64(),
        median_throughput_mb_s,
        median_avg_ms_per_file
    );
}
