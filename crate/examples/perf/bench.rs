//! The zero-dependency benchmark harness behind `pnpm perf:core` (task
//! `TOOL-131`): release-mode `Instant` timing and a printed table, and nothing
//! else.
//!
//! This file is **not a runner cargo compiles**. It is a shared module each
//! probe example includes with
//!
//! ```rust,ignore
//! #[path = "bench.rs"]
//! mod bench;
//! ```
//!
//! — the one way examples share code today without cargo compiling it as a
//! target of its own. A `mod.rs` in this directory would be auto-discovered as
//! an example named `bench` and fail to build for want of a `main`; moving the
//! shared code into `src/` would put a dev-only timing printer in the shipped
//! kernel; and `harness = false` targets would take over cargo's argument
//! handling to gain nothing over the loop below. The brief's zero-dependency
//! posture is the point, stated plainly because the first move on reaching for
//! a benchmark is always criterion: **criterion is a dependency, D22 forbids
//! new ones without a recorded decision, and the kernel manifest stays at
//! glam + bytemuck + log** (`AGENTS.md` rule "No new Cargo dependencies").
//!
//! # What a probe measures, and how
//!
//! A probe is a question this repo has actually asked, measured over the
//! operation a session would otherwise time once by hand and delete: kernel
//! surface queries, tessellation, the topo codec, modelling ops. The loop is
//! calibrated per probe — run once, then take enough iterations that the
//! measured span is at least [`TARGET_SPAN`], so a 200 ns query and a 2 s
//! tessellation print with the same relative timer noise without either paying
//! ten thousand iterations of the other. Probes are *throughput* probes: the
//! reported `ns/op` is the amortised cost of one call inside a tight loop,
//! which is what every seeded question asks ("what does a 8192² evaluation
//! cost", "what does extrude throughput look like"). A latency question —
//! one cold call, cold caches — is a different harness, and none is seeded.
//!
//! # Reading the table
//!
//! Every row is one probe at one scale, in the columns `TOOL-133`'s baseline
//! format consumes: probe name, scale description, iterations timed, `ns/op`,
//! throughput in `Mop/s` (the label adapts to the unit being cycled), and the
//! heap `MB` the fixture holds when a probe allocates a scale-dependent
//! structure. `ns/op` is the primary column: throughput is its reciprocal,
//! and absolute numbers are machine-relative — the harness is a probe, not a
//! gate, and the checked-in baseline with regression comparison is `TOOL-133`'s
//! additive v2, deliberately not built here (**D12**).
//!
//! # Reducing optimisation artefacts, with the honest limit stated
//!
//! A release-mode loop over a pure function invites the optimiser to delete
//! the call whose result nobody reads, or to hoist a loop-invariant input.
//! The discipline is: inputs vary per iteration where the operation is pure
//! (the query probes walk a deterministic Halton sequence across the surface),
//! every call's result folds into an accumulator asserted finite after the
//! loop, and `std::hint::black_box` — stable since Rust 1.66, no dependency —
//! fences the op's own return inside the timed loop. The limit: an LTO'd
//! const-evaluable call can still fold — every seeded probe works on heap data
//! built at run time, which the compiler cannot see through. If a printed
//! number ever looks impossible, that limit is the first place to look.

use std::hint::black_box;
use std::time::{Duration, Instant};

/// The measured span [`run`] calibrates each probe to. Half a second keeps
/// timer noise (Instant reads are tens of nanoseconds) well under 0.01% of
/// the span while the full table of a probe binary stays a handful of
/// seconds; the calibration call itself is one timed op, then arithmetic.
const TARGET_SPAN: Duration = Duration::from_millis(500);

/// One row of the printed table.
pub struct Row {
    /// The probe's name, stable across runs — `TOOL-133`'s baseline keys on
    /// it, so rename a probe and you have renamed the record.
    pub probe: &'static str,
    /// What the probe ran at: a grid size, a fixture name, a document size.
    pub scale: String,
    /// Iterations the timed loop ran.
    pub iters: u64,
    /// Total span of the timed loop.
    pub span: Duration,
    /// Throughput's unit, e.g. `Mpoint/s`, `Mtri/s`, `MB/s` — printed as the
    /// column label, computed from whatever the probe counted.
    pub rate: Option<Rate>,
    /// Heap megabytes the fixture holds, when the probe allocates one.
    pub heap_mb: Option<f64>,
}

/// A counted throughput: `count` things of `unit` cycled in the span.
pub struct Rate {
    pub count: u64,
    /// A short label — `Mpoint/s`, `Mtri/s`, `Mcall/s`, `MB/s`. Printed
    /// verbatim; the harness does not interpret it.
    pub unit: &'static str,
}

/// Run `op` for long enough to measure it, and return the row.
///
/// Calibrates by timing a single call first, then runs enough iterations that
/// the measured span crosses [`TARGET_SPAN`] — a 200 ns query and a 2 s
/// tessellation both print against a span the timer can resolve, and neither
/// pays ten thousand iterations of the other. `scale` and the optional
/// `rate` describe what ran; `rate.count` is the total number of `unit`
/// things the whole loop cycled (e.g. `iters * samples_per_call`), and the
/// table computes the per-second figure.
///
/// `op` returns the per-call count of the throughput unit (points evaluated,
/// triangles emitted, bytes moved) — returning it, rather than letting the
/// probe keep its own tally, is what makes the counted work a value the
/// compiler must produce. `setup` work belongs **outside** the closure: what
/// runs inside `op` is measured.
pub fn run(
    probe: &'static str,
    scale: impl Into<String>,
    heap_mb: Option<f64>,
    unit: Option<&'static str>,
    mut op: impl FnMut() -> u64,
) -> Row {
    // Calibration: one timed call, to size the measured loop. A probe whose
    // op is slower than the span runs exactly once.
    let start = Instant::now();
    black_box(op());
    let one = start.elapsed();

    let iters = if one >= TARGET_SPAN {
        1u64
    } else {
        // Roughly span/one iterations, clamped so a zero-measured calibration
        // call (timer granularity) still terminates the table — and so a
        // degenerate op (an asserted-no-op that constant-folds to nothing)
        // cannot spin the loop for minutes.
        let guess = (TARGET_SPAN.as_nanos() / one.as_nanos().max(1)) as u64;
        guess.clamp(1, 50_000_000)
    };

    let start = Instant::now();
    let mut count = 0u64;
    for _ in 0..iters {
        count = count.wrapping_add(black_box(op()));
    }
    let span = start.elapsed();
    black_box(count);

    Row {
        probe,
        scale: scale.into(),
        iters,
        span,
        rate: unit.map(|unit| Rate { count, unit }),
        heap_mb,
    }
}

impl Row {
    /// Amortised cost of one call, in nanoseconds. `pub` so `TOOL-133`'s
    /// baseline driver compares a fresh row against a record on exactly the
    /// number the table prints.
    pub fn ns_per_op(&self) -> f64 {
        self.span.as_nanos() as f64 / self.iters as f64
    }
}

/// Time a single pass of `op` and return it as a row with `iters` pinned
/// to 1.
///
/// The latency twin of [`run`]: where `run` amortises an op over a
/// calibrated loop (the right shape for a throughput question — and one
/// that hides exactly the one-off spike a latency question exists to
/// catch), `once` measures ONE occurrence of a cost that happens once per
/// real event — the `PickBoundsCache::sync` rebuild the first hover after
/// a mesh replacement pays on the pointer path (`TOOL-186`). There is
/// nothing to calibrate: the pass IS the measurement, so `iters` is 1 and
/// `ns_per_op` is the pass's own span, which is also what a baseline
/// record stores of it. A probe that wants the DISTRIBUTION of a repeated
/// event times its passes itself and folds each into a row the same way —
/// the harness deliberately does not pick a quantile for it.
///
/// The call site drives the event per pass and keeps every setup's cost
/// outside the measured statement: `TOOL-186`'s probe builds its mesh once
/// up front, then loops — clone the mesh (the re-upload), `once` the sync
/// against the fresh instance, raycast through the warm cache to prove the
/// lazy fill landed inside the timed call, and time the raycast's
/// steady-state twin through the same harness. `op`'s return is the pass's
/// throughput count, `run`'s own contract over one iteration.
pub fn once(
    probe: &'static str,
    scale: impl Into<String>,
    heap_mb: Option<f64>,
    unit: Option<&'static str>,
    mut op: impl FnMut() -> u64,
) -> Row {
    let start = Instant::now();
    let count = black_box(op());
    let span = start.elapsed();
    Row {
        probe,
        scale: scale.into(),
        iters: 1,
        span,
        rate: unit.map(|unit| Rate { count, unit }),
        heap_mb,
    }
}

/// Print the whole table in one go, so interleaved probe output cannot break
/// a row. Header first, one line per row, aligned for a terminal. The
/// `#[allow(dead_code)]` covers `perf-baseline`'s compile (TOOL-133), which
/// includes this module but prints its own comparison table, never this one.
#[allow(dead_code)]
pub fn report(rows: &[Row]) {
    println!(
        "{:<28} {:<18} {:>9} {:>12} {:>12} {:>10}",
        "probe", "scale", "iters", "ns/op", "throughput", "MB"
    );
    println!("{}", "-".repeat(93));
    for row in rows {
        let throughput = match &row.rate {
            Some(rate) => {
                let per_s = rate.count as f64 / row.span.as_secs_f64();
                if per_s >= 1.0e9 {
                    format!("{:.3} G{}", per_s / 1.0e9, rate.unit)
                } else if per_s >= 1.0e6 {
                    format!("{:.3} M{}", per_s / 1.0e6, rate.unit)
                } else if per_s >= 1.0e3 {
                    format!("{:.3} k{}", per_s / 1.0e3, rate.unit)
                } else {
                    format!("{:.1} {}", per_s, rate.unit)
                }
            }
            None => "-".to_string(),
        };
        let mb = row
            .heap_mb
            .map(|mb| format!("{mb:.1}"))
            .unwrap_or_else(|| "-".to_string());
        println!(
            "{:<28} {:<18} {:>9} {:>12.0} {:>12} {:>10}",
            row.probe,
            row.scale,
            row.iters,
            row.ns_per_op(),
            throughput,
            mb,
        );
    }
}

// No `#[cfg(test)]` module here or in any probe: `examples/` targets are not
// built by the host test leg at all (`check.rs`'s `test = true` stanza is the
// one exception, for a tool whose exit codes a test must drive), so a test in
// an example is AGENTS.md D40's failure mode with cargo's defaults instead of
// a `cfg` — it compiles on no runner and silently does not exist. What a
// probe can assert it asserts in `main` before timing: fixture sizes, mesh
// triangle counts, decoded topology sanity. That is the checked arithmetic a
// lying table would hide behind, and it runs on every invocation.
