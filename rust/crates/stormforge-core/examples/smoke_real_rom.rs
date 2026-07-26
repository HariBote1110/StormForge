//! Headless smoke test against a *real* Stormworks installation.
//!
//! Unlike `bench_apply`, which only ever touches a synthetic fixture inside a tempdir,
//! this example exercises the whole core pipeline (steam detection -> rom resolution ->
//! vanilla backup -> differential apply -> restore) against the actual game rom and the
//! same default paths the shipping app uses (`default_vanilla_backup_dir()` /
//! `default_manifest_path()`). It exists to validate real-world behaviour on machines
//! where the GUI cannot be observed (e.g. over SSH on Windows), in particular the cost of
//! the vanilla backup copy where reflink/clonefile acceleration is unavailable.
//!
//! ## Safety
//! This example writes to the real rom, so it is guarded:
//! - It refuses to do anything unless `STORMFORGE_SMOKE_CONFIRM=1` is set.
//! - It never applies a mod without a verified vanilla backup in place first.
//! - Whatever happens (success or failure partway through), the rom is always restored to
//!   vanilla by running `differential_apply(&rom, &backup, &[], &manifest)` as the very
//!   last step.
//! - By default the vanilla backup and manifest are left on disk afterwards (recopying a
//!   ~2 GB rom on every run is wasteful) — pass `STORMFORGE_SMOKE_CLEANUP=1` to remove
//!   them at the end.
//!
//! Run with:
//!   cargo run --release -p stormforge-core --example smoke_real_rom
//!
//! Environment variables:
//!   STORMFORGE_SMOKE_CONFIRM=1    required; without it the example only prints usage and exits 1.
//!   STORMFORGE_SMOKE_GAME_DIR     fallback game directory if Steam auto-detection fails.
//!   STORMFORGE_SMOKE_CLEANUP=1    if set, delete the vanilla backup + manifest at the end.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use stormforge_core::apply::differential_apply;
use stormforge_core::manifest;
use stormforge_core::mods;
use stormforge_core::rom;
use stormforge_core::steam;
use stormforge_core::store::Mod;

/// Number of real rom files to shadow with the synthetic test mod.
const SAMPLE_FILE_COUNT: usize = 20;
/// Content written into the sampled files by the synthetic test mod.
const SMOKE_MARKER: &str = "STORMFORGE SMOKE TEST";

fn print_usage_and_exit() -> ! {
    eprintln!("smoke_real_rom: headless smoke test against a real Stormworks installation.");
    eprintln!();
    eprintln!("This example WRITES to the real game rom (temporarily). It is disabled by");
    eprintln!("default; you must explicitly opt in.");
    eprintln!();
    eprintln!("Usage:");
    eprintln!("  STORMFORGE_SMOKE_CONFIRM=1 cargo run --release -p stormforge-core --example smoke_real_rom");
    eprintln!();
    eprintln!("Optional environment variables:");
    eprintln!("  STORMFORGE_SMOKE_GAME_DIR    fallback game directory if Steam auto-detection fails");
    eprintln!("  STORMFORGE_SMOKE_CLEANUP=1   delete the vanilla backup + manifest when done");
    eprintln!("                                (by default they are left in place to avoid");
    eprintln!("                                 recopying a multi-GB rom on every run)");
    std::process::exit(1);
}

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

/// A single step's outcome, tracked so the final summary can report pass/fail per step.
struct StepResult {
    label: &'static str,
    passed: bool,
}

/// Runs the actual smoke test. Returns the per-step results collected along the way, plus
/// a hard error if something in the setup (not the checks themselves) went wrong.
fn run_smoke_test(rom_path: &Path, backup_path: &Path, manifest_path: &Path) -> Result<Vec<StepResult>, String> {
    let mut results = Vec::new();

    println!("==> Backing up vanilla rom");
    let t = Instant::now();
    mods::backup_rom(rom_path, backup_path).map_err(|e| format!("vanilla backup failed: {e}"))?;
    let backup_elapsed = t.elapsed();
    let (backup_files, backup_size) = dir_stats(backup_path);
    println!(
        "    done in {:.3}s ({} files, {} bytes)",
        backup_elapsed.as_secs_f64(),
        with_thousands(backup_files),
        with_thousands(backup_size)
    );
    // From this point on a vanilla backup exists, so it is safe to apply mods.

    println!("==> Building synthetic test mod");
    let rom_files = collect_files_relative(rom_path);
    if rom_files.is_empty() {
        return Err("rom directory contains no files; cannot build a test mod".into());
    }
    let sample: Vec<PathBuf> = rom_files.into_iter().take(SAMPLE_FILE_COUNT).collect();
    println!("    sampling {} rom file(s) to shadow", sample.len());

    let mod_tmp = tempfile::tempdir().map_err(|e| format!("failed to create mod tempdir: {e}"))?;
    let mod_dir = mod_tmp.path().join("SmokeTestMod");
    for rel in &sample {
        let dest = mod_dir.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("failed to create mod dir {parent:?}: {e}"))?;
        }
        fs::write(&dest, SMOKE_MARKER).map_err(|e| format!("failed to write mod file {dest:?}: {e}"))?;
    }

    let smoke_mod = Mod {
        name: "SmokeTestMod".into(),
        path: mod_dir,
        author: "smoke_real_rom".into(),
        version: "1.0".into(),
        active: true,
    };
    let active = vec![smoke_mod];

    println!("==> Applying test mod (expect full rebuild)");
    let t = Instant::now();
    let stats = differential_apply(rom_path, backup_path, &active, manifest_path)
        .map_err(|e| format!("apply (mod active) failed: {e}"))?;
    let apply_elapsed = t.elapsed();
    println!(
        "    done in {:.3}s (copied {}, restored {}, removed {}, unchanged {}, full_rebuild={})",
        apply_elapsed.as_secs_f64(),
        stats.copied,
        stats.restored,
        stats.removed,
        stats.unchanged,
        stats.full_rebuild
    );

    println!("==> Verifying sampled files were shadowed");
    let mut shadow_ok = true;
    for rel in &sample {
        match fs::read(rom_path.join(rel)) {
            Ok(contents) if contents == SMOKE_MARKER.as_bytes() => {}
            Ok(_) => {
                eprintln!("    MISMATCH: {rel:?} does not contain the smoke marker");
                shadow_ok = false;
            }
            Err(e) => {
                eprintln!("    ERROR reading {rel:?}: {e}");
                shadow_ok = false;
            }
        }
    }
    println!("    {}", if shadow_ok { "all sampled files match" } else { "one or more files did not match" });
    results.push(StepResult { label: "mod files shadowed correctly", passed: shadow_ok });

    println!("==> Reapplying identical playlist (expect zero work)");
    let t = Instant::now();
    let stats = differential_apply(rom_path, backup_path, &active, manifest_path)
        .map_err(|e| format!("reapply failed: {e}"))?;
    let reapply_elapsed = t.elapsed();
    let zero_work = stats.copied + stats.restored + stats.removed == 0;
    println!(
        "    done in {:.3}s (copied {}, restored {}, removed {}, unchanged {})",
        reapply_elapsed.as_secs_f64(),
        stats.copied,
        stats.restored,
        stats.removed,
        stats.unchanged
    );
    println!("    {}", if zero_work { "zero work, as expected" } else { "UNEXPECTED WORK on identical reapply" });
    results.push(StepResult { label: "same-playlist reapply is zero work", passed: zero_work });

    println!("==> Deactivating test mod (restore to vanilla)");
    let t = Instant::now();
    let stats = differential_apply(rom_path, backup_path, &[], manifest_path)
        .map_err(|e| format!("restore failed: {e}"))?;
    let restore_elapsed = t.elapsed();
    println!(
        "    done in {:.3}s (copied {}, restored {}, removed {}, unchanged {})",
        restore_elapsed.as_secs_f64(),
        stats.copied,
        stats.restored,
        stats.removed,
        stats.unchanged
    );

    println!("==> Verifying sampled files match vanilla backup byte-for-byte");
    let mut restore_ok = true;
    for rel in &sample {
        let rom_bytes = fs::read(rom_path.join(rel));
        let backup_bytes = fs::read(backup_path.join(rel));
        match (rom_bytes, backup_bytes) {
            (Ok(a), Ok(b)) if a == b => {}
            (Ok(_), Ok(_)) => {
                eprintln!("    MISMATCH: {rel:?} does not match vanilla backup");
                restore_ok = false;
            }
            (rom_res, backup_res) => {
                eprintln!("    ERROR comparing {rel:?}: rom={rom_res:?} backup={backup_res:?}");
                restore_ok = false;
            }
        }
    }
    println!("    {}", if restore_ok { "all sampled files restored to vanilla" } else { "one or more files failed to restore" });
    results.push(StepResult { label: "files restored to vanilla byte-for-byte", passed: restore_ok });

    Ok(results)
}

fn main() {
    if std::env::var("STORMFORGE_SMOKE_CONFIRM").as_deref() != Ok("1") {
        print_usage_and_exit();
    }

    println!("==> Detecting game directory");
    let game_dir = steam::detect_game_path().or_else(|| std::env::var("STORMFORGE_SMOKE_GAME_DIR").ok().map(PathBuf::from));
    let game_dir = match game_dir {
        Some(dir) => dir,
        None => {
            eprintln!("Could not detect the Stormworks install path via Steam, and");
            eprintln!("STORMFORGE_SMOKE_GAME_DIR was not set. Aborting.");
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
    println!("    {} files, {} bytes", with_thousands(rom_files), with_thousands(rom_size));

    println!("==> Resolving default paths");
    let backup_path = match mods::default_vanilla_backup_dir() {
        Some(p) => p,
        None => {
            eprintln!("Could not resolve the default vanilla backup directory. Aborting.");
            std::process::exit(1);
        }
    };
    let manifest_path = match manifest::default_manifest_path() {
        Some(p) => p,
        None => {
            eprintln!("Could not resolve the default manifest path. Aborting.");
            std::process::exit(1);
        }
    };
    println!("    vanilla backup dir: {}", backup_path.display());
    println!("    manifest path:      {}", manifest_path.display());

    let outcome = run_smoke_test(&rom_path, &backup_path, &manifest_path);

    // Whatever happened above, always try to leave the rom in a vanilla state. A backup
    // may or may not exist depending on how far `run_smoke_test` got; `differential_apply`
    // itself checks for that and returns an error rather than doing anything destructive.
    println!("==> Restoring rom to vanilla (final safety step)");
    let restore_result = differential_apply(&rom_path, &backup_path, &[], &manifest_path);
    match &restore_result {
        Ok(stats) => println!(
            "    final restore ok (copied {}, restored {}, removed {}, unchanged {})",
            stats.copied, stats.restored, stats.removed, stats.unchanged
        ),
        Err(e) => eprintln!("    final restore FAILED: {e}"),
    }

    if std::env::var("STORMFORGE_SMOKE_CLEANUP").as_deref() == Ok("1") {
        println!("==> Cleaning up vanilla backup and manifest (STORMFORGE_SMOKE_CLEANUP=1)");
        if backup_path.exists() {
            if let Err(e) = fs::remove_dir_all(&backup_path) {
                eprintln!("    failed to remove backup dir: {e}");
            }
        }
        if manifest_path.exists() {
            if let Err(e) = fs::remove_file(&manifest_path) {
                eprintln!("    failed to remove manifest: {e}");
            }
        }
    } else {
        println!("==> Leaving vanilla backup and manifest in place (set STORMFORGE_SMOKE_CLEANUP=1 to remove)");
    }

    println!("\n==> Summary");
    let mut all_passed = restore_result.is_ok();
    match outcome {
        Ok(results) => {
            for step in &results {
                println!("    [{}] {}", if step.passed { "PASS" } else { "FAIL" }, step.label);
                all_passed &= step.passed;
            }
        }
        Err(e) => {
            eprintln!("    smoke test aborted before completing all checks: {e}");
            all_passed = false;
        }
    }
    println!("    [{}] final restore to vanilla", if restore_result.is_ok() { "PASS" } else { "FAIL" });

    if !all_passed {
        eprintln!("\nOne or more checks failed.");
        std::process::exit(1);
    }
    println!("\nAll checks passed.");
}
