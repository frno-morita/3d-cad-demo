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
//! into the same `probes_at` the driver gates and calls**, so
//! `perf-heightfield` alone and this driver measure byte-identical work at
//! every admitted scale.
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

/// The hardware line `--write-baseline` stamps into the header — and the line
/// `--check` compares the stamp against (TOOL-238). `perf:core`'s numbers are
/// machine-relative; the file is the reference every later run is judged
/// against, so the machine that measured it is recorded, per the task brief.
/// There is no portable pure-Rust way to read the CPU model, and D22 forbids
/// the crate that would — a std::process call to `sysctl` (macOS) and a read
/// of `/proc/cpuinfo` (Linux, the same style `available_ram_mb` below reads
/// `/proc/meminfo`) are zero-dependency and cover exactly the machines this
/// repo is developed on. A host neither route reads stamps `unknown CPU`,
/// which the mismatch check below treats as unverifiable, never as drift.
fn hardware() -> String {
    let chip = std::process::Command::new("sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::fs::read_to_string("/proc/cpuinfo")
                .ok()
                .and_then(|text| {
                    text.lines()
                        .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim() == "model name"))
                        .map(|(_, v)| v.trim().to_string())
                })
                .filter(|s| !s.is_empty())
        })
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

/// Whether the baseline's stamped hardware and this machine's stamp fail the
/// TOOL-238 comparison. `None` — no stamp in the file at all — is a mismatch:
/// the 30% band exists to absorb INTRA-machine load noise, and an unstamped
/// file makes no machine claim, so nothing absorbs the drift either.
/// `unknown CPU` on EITHER side is never a mismatch — a host whose CPU
/// `hardware()` cannot read (neither macOS nor Linux above) cannot be told
/// apart from another, and crying wolf on an unreadable machine is exactly
/// what the check exists to stop. The stamp is a string so this seam can be
/// exercised from the test module without a second machine.
fn stamp_mismatch(stamped: Option<&str>, running: &str) -> bool {
    match stamped {
        Some(s) if s == running => false,
        Some(s) if s.starts_with("unknown CPU (") => false,
        _ if running.starts_with("unknown CPU (") => false,
        _ => true,
    }
}

/// RAM this machine can actually give a new fixture, in MiB — `None` when no
/// route answers (a non-macOS, non-Linux host, or a restricted `/proc`).
///
/// This is the TOOL-207 detection seam, and it reads AVAILABLE memory, not
/// total — the brief's own words ("predicted_heap vs available RAM"), and
/// the only figure that answers the question the gate asks: what will the
/// kernel let this process hold, today, beside whatever else is running?
/// Total RAM was the first cut and it failed exactly where it had to: a
/// 16 GB agent box shares itself with the agent's own harness (and, measured
/// 2026-08-15, a second agent's benchmarking — the gate admitted the 8192²
/// row on the strength of the 15.6 GB total while 8 GB was actually free,
/// and the row was OOM-killed). A busy machine IS the OOM condition, so the
/// gate reads the busy-aware figure. The instability this invites (the same
/// code skips on a busy day and measures on a quiet one) is the designed
/// behaviour, and it is safe because a skip is never silent: `--check` fails
/// loudly on the un-measured rows, so a busy-day check reports what it could
/// not measure rather than passing it.
///
/// Zero-dependency, like `hardware()` above and for its reason (D22).
/// Linux: `MemAvailable` from `/proc/meminfo` (the kernel's own estimate of
/// what a new process can claim without swapping; `MemTotal` as fallback).
/// macOS: `vm_stat` free + inactive pages — the reclaimable set, the same
/// quantity Activity Monitor calls available — falling back to the
/// `hw.memsize` total when `vm_stat` does not parse. There is no
/// cgroup/container-cap read: a capped agent container reads its HOST's
/// figure, overestimates, and may build a row the cap then kills — the
/// recorded limit of the seam (IDEA-250's OOM was on a bare 16 GB host,
/// which this answers exactly).
fn available_ram_mb() -> Option<f64> {
    // Linux: `MemAvailable: <n> kB` (kernel ≥3.14), `MemTotal` as fallback.
    if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
        let mut total = None;
        for line in text.lines() {
            let kb = |prefix: &str| {
                line.strip_prefix(prefix)
                    .and_then(|rest| rest.split_whitespace().next())
                    .and_then(|s| s.parse::<u64>().ok())
            };
            if let Some(kb) = kb("MemAvailable:") {
                return Some(kb as f64 / 1024.0);
            }
            if let Some(kb) = kb("MemTotal:") {
                total = Some(kb);
            }
        }
        if let Some(kb) = total {
            return Some(kb as f64 / 1024.0);
        }
    }
    // macOS: `vm_stat` — free + inactive pages × the page size its header
    // prints. Falling back to the `hw.memsize` total (a big Mac writing the
    // baseline is rarely the machine at risk).
    if let Ok(out) = std::process::Command::new("vm_stat").output() {
        if let Ok(text) = String::from_utf8(out.stdout) {
            let page = text
                .lines()
                .next()
                .and_then(|l| l.split("page size of ").nth(1))
                .and_then(|s| s.split_whitespace().next())
                .and_then(|s| s.parse::<u64>().ok());
            let field = |name: &str| {
                text.lines().find_map(|l| {
                    l.trim()
                        .strip_prefix(name)
                        .and_then(|rest| rest.trim_end_matches('.').trim().parse::<u64>().ok())
                })
            };
            if let (Some(page), Some(free), Some(inactive)) =
                (page, field("Pages free:"), field("Pages inactive:"))
            {
                return Some((free + inactive) as f64 * page as f64 / (1024.0 * 1024.0));
            }
        }
    }
    if let Some(bytes) = std::process::Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
    {
        return Some(bytes as f64 / (1024.0 * 1024.0));
    }
    None
}

/// The TOOL-207 memory gate, decided BEFORE anything is built: each scale's
/// predicted peak RSS is compared against the machine's AVAILABLE RAM, and a
/// scale that cannot fit is skipped wholesale — its rows are never built, so
/// the OOM IDEA-250 measured (exit 143 at the 8192² exact mesh) never
/// starts. One skip line per gated scale names the prediction and the limit.
///
/// The prediction is a measured peak, keyed to the pinned formula
/// (`heightfield::predicted_heap_mb`, the one place the heap estimate
/// exists):
///
/// * `predicted_heap_mb(n, 1)` prices the exact-mesh retained set (the
///   scale's peak) — grid + f32 upload + f64 `PickMesh`. This is the
///   formula's job, and it answers the column the baseline prints.
/// * The fixture's PEAK RSS is larger than that priced heap — the exact
///   mesh is built twice (the fixture's own, then the timed closure's),
///   beside the strided families the same block holds. IDEA-250 measured
///   the 8192² row's peak at ~10.7 GB RSS against a 5.6 GB priced heap.
///   Deriving that factor would be a second, softer estimate; the gate
///   instead pins the measured peaks below, one per scale, conservative
///   (rounded up) so a machine is never admitted into a row that kills it.
///
/// The gate is per-SCALE, not per-row, because the whole 8192² family
/// (subs/normal/project/tess, the strides, snap, pick) hangs off that one
/// fixture peak; gating the peak gates every row in it. The solid/codec
/// families carry no prediction (`heap_mb` unset, fixtures in megabytes) and
/// are never gated.
///
/// What a skip does next is deliberate in both modes (the brief: never
/// silently pass):
///
/// * `--check` fails LOUDLY: the skipped scale's records are re-measured by
///   no fresh row, so `baseline::diff` errors "baseline record ... was not
///   re-measured" and the run exits non-zero. A skipped comparison never
///   reads as a pass.
/// * `--write-baseline` writes the fitting rows and exits 0 — the machine
///   could not have produced the gated rows, and the print below names what
///   is missing. A full-table refresh belongs to a machine that fits every
///   scale (TOOL-244).
///
/// When no RAM figure is available the gate cannot judge and admits every
/// scale — the pre-TOOL-207 behaviour, so a machine the seam does not read
/// loses nothing but the guard.
fn heightfield_rows_gated(available_ram_mb: Option<f64>) -> Vec<bench::Row> {
    /// The scales `heightfield::probes_at` walks, each with the peak RSS
    /// (MiB) IDEA-250's measurement pins for its fixture — the number the
    /// gate compares against the machine's AVAILABLE RAM. 8192² is the
    /// measured 10.7 GB (the exact mesh, built twice, plus the strided
    /// families); the smaller scales are their exact mesh's double-build,
    /// priced by `predicted_heap_mb(n, 1)` ×2 and rounded up — never a live
    /// measurement of THIS machine, so conservative by construction.
    const SCALES: [(usize, f64); 3] = [(512, 512.0), (2048, 4096.0), (8192, 11_264.0)];
    let admitted: Vec<usize> = match available_ram_mb {
        None => SCALES.iter().map(|&(n, _)| n).collect(),
        Some(limit) => SCALES
            .iter()
            .filter(|&&(n, peak)| {
                if peak <= limit {
                    true
                } else {
                    eprintln!(
                        "perf-baseline: SKIP heightfield {n}x{n} — predicted peak {peak:.0} MiB RSS over this machine's {limit:.0} MiB available RAM; its rows are not built"
                    );
                    false
                }
            })
            .map(|&(n, _)| n)
            .collect(),
    };
    heightfield::probes_at(&admitted)
}

/// Run every probe once and return the whole fresh table, in the baseline
/// file's row order: heightfield, solid, codec — the order `perf:core` runs
/// the binaries, so the diff table reads like three v1 tables concatenated.
fn fresh_rows() -> Vec<bench::Row> {
    let mut rows = heightfield_rows_gated(available_ram_mb());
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
            // TOOL-238: the stamp is COMPARED, not just written. The 30%
            // band absorbs intra-machine load noise, not inter-machine drift
            // — measured 2026-08-15, an unattributed ~4 Mtri/s sidecar from
            // a different 16 GB machine against 5.1 fresh gives ratio 0.78,
            // a wolf-cry about the CODE when the cause is the MACHINE.
            // Advisory like the thresholds it protects (a warn, not a
            // refusal): this binary is wired into nothing that gates, so the
            // line below is what a CI red cites to say "code, not runner"
            // (TOOL-239's consumer).
            let running = hardware();
            if stamp_mismatch(baseline::hardware_stamp(&text).as_deref(), &running) {
                eprintln!(
                    "perf-baseline: WARNING — {} was measured on a different machine ({}) than this one ({running}); \
                     the 30% band absorbs load noise on ONE machine, not inter-machine drift — \
                     refresh with --write-baseline or read any regression as hardware, not code",
                    BASELINE_PATH,
                    baseline::hardware_stamp(&text).as_deref().unwrap_or("<no hardware stamp>"),
                );
            }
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

#[cfg(test)]
mod tests {
    //! The TOOL-238 stamp comparison's arms, exercised by INJECTED stamps —
    //! the brief's own design: a string needs no second machine. `render` and
    //! `hardware_stamp` are round-tripped for real so the reader the check
    //! runs is the one under test, never a hand-built lookalike. The Cargo.toml
    //! stanza flips `test = true` on this example — without it this module
    //! compiles under nothing (measured 2026-08-12, `check`'s stanza comment).

    use super::*;

    const MACHINE: &str = "Apple M4 Pro (Darwin arm64)";

    /// The minimum well-formed table `render` round-trips, as one string the
    /// tests share. It needs no content rows: `hardware_stamp` reads comments
    /// and the comparison never parses records.
    fn stamped_table(hardware_line: Option<&str>) -> String {
        match hardware_line {
            Some(hw) => baseline::render(&[], hw),
            None => "# aurora perf baseline (TOOL-133)\n# columns: (omitted)\n".to_string(),
        }
    }

    #[test]
    fn stamp_round_trip() {
        let text = stamped_table(Some(MACHINE));
        assert_eq!(baseline::hardware_stamp(&text).as_deref(), Some(MACHINE));
        let unstamped = stamped_table(None);
        assert_eq!(baseline::hardware_stamp(&unstamped), None);
    }

    #[test]
    fn same_machine_is_silent() {
        let text = stamped_table(Some(MACHINE));
        assert!(!stamp_mismatch(
            baseline::hardware_stamp(&text).as_deref(),
            MACHINE
        ));
    }

    #[test]
    fn different_machine_warns() {
        // The brief's own wolf-cry: the 16 GB sidecar's numbers judged
        // against the M4 Pro's file. CPU different, OS different.
        let text = stamped_table(Some(MACHINE));
        let sidecar = "AMD Custom CPU 1772 (Linux x86_64)";
        assert!(stamp_mismatch(
            baseline::hardware_stamp(&text).as_deref(),
            sidecar
        ));
        // Same CPU family, different OS generation — the OS half is part of
        // the stamp on purpose, so a mismatch there warns too.
        let newer_os = "Apple M4 Pro (Darwin25 arm64)";
        assert!(stamp_mismatch(
            baseline::hardware_stamp(&text).as_deref(),
            newer_os
        ));
    }

    #[test]
    fn unstamped_baseline_warns() {
        // A file without the line makes no machine claim; the band protects
        // nothing it cannot attribute.
        let text = stamped_table(None);
        assert!(stamp_mismatch(
            baseline::hardware_stamp(&text).as_deref(),
            MACHINE
        ));
    }

    #[test]
    fn unreadable_cpu_never_cries_wolf() {
        // A host `hardware()` cannot read (neither macOS nor Linux above)
        // cannot be told apart from another — warning there would be the
        // false positive the check exists to stop, on exactly the machines
        // that can least investigate it.
        let text = stamped_table(Some(MACHINE));
        let unknown = "unknown CPU (SunOS sparc)";
        assert!(!stamp_mismatch(
            baseline::hardware_stamp(&text).as_deref(),
            unknown
        ));
        let unstamped_side = stamped_table(Some("unknown CPU (SunOS sparc)"));
        assert!(!stamp_mismatch(
            baseline::hardware_stamp(&unstamped_side).as_deref(),
            MACHINE
        ));
        let both_unknown = stamped_table(Some("unknown CPU (SunOS sparc)"));
        assert!(!stamp_mismatch(
            baseline::hardware_stamp(&both_unknown).as_deref(),
            "unknown CPU (Plan9 mips)"
        ));
    }
}
