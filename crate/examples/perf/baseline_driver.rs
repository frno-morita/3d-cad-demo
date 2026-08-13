//! `perf-baseline` — the `TOOL-133` driver behind `pnpm perf:core:check`:
//! re-run the `TOOL-131` probes, diff the fresh table against the checked-in
//! baseline TSV, print per-row ratios, and exit non-zero when any row's
//! `ns/op` regression passes its threshold. `--write-baseline` refreshes the
//! file from the same fresh run instead.
//!
//! ```text
//! cargo run --release --example perf-baseline -- --check
//! cargo run --release --example perf-baseline -- --write-baseline
//! ```
//!
//! `perf:core` stays v1's behaviour: the three probes print their tables and
//! stop. This binary is the one place the baseline file is read or written.
//!
//! # Why a driver, and not flags on the probes
//!
//! The diff wants *all* rows in hand at once — a missing record and an
//! unmeasured row are both errors, and either judgement takes the whole table
//! against the whole file. Three separate binaries each holding a third of
//! the table cannot make it. One driver holding every row can, and as a
//! bonus `--check` pays the probes' calibration cost once per invocation,
//! not once per binary. The cost is the `#[path]` shape below: cargo compiles
//! an example as one crate root, so the driver reaches each probe's `probes()`
//! by *including its source* — the pattern `bench.rs` already established,
//! extended from one shared module to three. The rule that keeps it honest:
//! **the probe file is the single source, and its `main` is a one-line call
//! into the same `probes()` the driver calls**, so `perf-heightfield` alone
//! and this driver measure byte-identical work.
//!
//! # The thresholds are advisory, and that is the design
//!
//! Exit 1 means "at least one row's `ns/op` grew past its limit". What it
//! does not mean is "the code is slower" — on a loaded machine two runs of
//! identical code drift, and the 30% default is the line that keeps a busy
//! CPU from reading as a regression. The brief's words: a hard gate on a
//! noisy machine is a liar, so v2 starts advisory — this binary is wired into
//! nothing that gates. A genuine algorithmic regression sits far outside the
//! band; that is what the check exists to catch.

// bench.rs and the three probe sources are each `#[path]`-included into this
// one crate — the only way examples share code without a target of their own
// (bench.rs's header gives the full argument). Clippy's `duplicate_mod` sees
// the same file loaded by several `mod` items and asks for `use` instead;
// `use` cannot name the probe modules (they are this crate's own modules,
// not an extern crate), so the lint's one suggestion does not apply and the
// pattern is allowed here at the root, with this note as the reason.
#![allow(clippy::duplicate_mod)]

#[path = "baseline.rs"]
mod baseline;
#[path = "bench.rs"]
mod bench;
#[path = "codec.rs"]
mod codec;
#[path = "heightfield.rs"]
mod heightfield;
#[path = "solid.rs"]
mod solid;

use std::process::ExitCode;

/// The checked-in baseline, resolved against this file's own directory so the
/// command runs from any working directory. `CARGO_MANIFEST_DIR` is the
/// kernel crate's root at build time.
const BASELINE_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/perf/baseline.tsv");

/// The hardware line `--write-baseline` stamps into the header. `perf:core`'s
/// numbers are machine-relative; the file is the reference every later run is
/// judged against, so the machine that measured it is recorded, per the task
/// brief. There is no portable pure-Rust way to read the CPU model, and D22
/// forbids the crate that would — a std::process call to `sysctl` is
/// zero-dependency and covers exactly the machines this repo is developed on.
fn hardware() -> String {
    let chip = std::process::Command::new("sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown CPU".into());
    let os = std::process::Command::new("uname")
        .args(["-sm"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown OS".into());
    format!("{chip} ({os})")
}

/// Run every probe once and return the whole fresh table, in the baseline
/// file's row order: heightfield, solid, codec — the order `perf:core` runs
/// the binaries, so the diff table reads like three v1 tables concatenated.
fn fresh_rows() -> Vec<bench::Row> {
    let mut rows = heightfield::probes();
    rows.extend(solid::probes());
    rows.extend(codec::probes());
    rows
}

fn usage() -> ! {
    eprintln!("usage: perf-baseline (--check | --write-baseline)");
    eprintln!("  --check            diff a fresh run against {BASELINE_PATH}; exit 1 past a row's threshold");
    eprintln!(
        "  --write-baseline   refresh {BASELINE_PATH} from a fresh run (hardware line stamped)"
    );
    std::process::exit(2);
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["--check"] => "check",
        ["--write-baseline"] => "write",
        _ => usage(),
    };

    match mode {
        "check" => {
            let text = std::fs::read_to_string(BASELINE_PATH).unwrap_or_else(|e| {
                eprintln!("perf-baseline: cannot read {BASELINE_PATH}: {e}");
                eprintln!("run with --write-baseline first to create it");
                std::process::exit(2);
            });
            let records = baseline::parse(&text).unwrap_or_else(|e| {
                eprintln!("perf-baseline: {BASELINE_PATH}: {e}");
                std::process::exit(2);
            });
            eprintln!(
                "perf-baseline: measuring {} baseline rows...",
                records.len()
            );
            let rows = fresh_rows();
            let diffs = baseline::diff(&records, &rows).unwrap_or_else(|e| {
                eprintln!("perf-baseline: baseline and harness have drifted apart: {e}");
                eprintln!("refresh with --write-baseline if the probe set changed on purpose");
                std::process::exit(2);
            });
            let regressions = baseline::report(&diffs);
            if regressions > 0 {
                eprintln!(
                    "perf-baseline: {regressions} of {} rows regressed past threshold",
                    diffs.len()
                );
                ExitCode::from(1)
            } else {
                eprintln!("perf-baseline: all {} rows within threshold", diffs.len());
                ExitCode::SUCCESS
            }
        }
        "write" => {
            // No read of an existing file: a first write creates the
            // baseline, and a refresh rewrites it from the fresh run. The
            // checked-in file is never the input to its own refresh.
            eprintln!("perf-baseline: measuring...");
            let rows = fresh_rows();
            let records: Vec<_> = rows.iter().map(baseline::Record::from_row).collect();
            let out = baseline::render(&records, &hardware());
            std::fs::write(BASELINE_PATH, out).unwrap_or_else(|e| {
                eprintln!("perf-baseline: cannot write {BASELINE_PATH}: {e}");
                std::process::exit(2);
            });
            eprintln!(
                "perf-baseline: wrote {} rows to {BASELINE_PATH}",
                records.len()
            );
            ExitCode::SUCCESS
        }
        _ => unreachable!("usage() exits"),
    }
}
