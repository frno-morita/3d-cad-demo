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

// ---------------------------------------------------------------------------
// `TOOL-236`'s snap probe lives here, not in a probe file of its own:
// `crate/examples/perf/` needs a Cargo stanza per target and this row owns
// no manifest, while this file is already every probe's shared module — so
// the probe is one more function in it, and `crate/examples/perf_snap.rs`
// (auto-discovered, stanza-less by the same rule `dump` uses) is the thin
// binary that calls it. Same discipline as the other probes: the fixture is
// asserted before timing, and the steady-state rows are not charged the
// reindex the first move after an edit pays — that cold query is its own
// `once` row, so the spike is visible rather than amortised away.
// ---------------------------------------------------------------------------

/// The snap broad phase at traced-site-plan scale (`TOOL-236`): one
/// pointer-move snap query over a document whose drawn curves hold 5 000
/// and 20 000 segments, which is what `3.12` made O(all segments) per move.
///
/// | probe | what it answers |
/// | --- | --- |
/// | `snap/linear` | the query as [`Snapper::snap_cached`] runs it: every segment's box derived and its radius resolved, per move |
/// | `snap/indexed` | the same query through [`Snapper::snap_indexed`]: the segment boxes remembered against the document's revision |
/// | `snap/reindex` | the cold query the first move after an edit pays — the O(segments) rebuild plus the query, `once` |
///
/// Not in `perf-baseline`'s row set: the driver is TOOL-186's file, and
/// adding these rows to it is a one-line change its owner makes.
#[allow(dead_code)] // called from `perf_snap.rs`, not from the TOOL-131 probes
pub fn snap_probes() -> Vec<Row> {
    use aurora::camera::{OrbitCamera, Projection, Ray};
    use aurora::kernel::tol::Tolerance;
    use aurora::kernel::topo::Topology;
    use aurora::model::{Document, DrawnCurve};
    use aurora::snap::{BoundsCache, SnapKindSet, Snapper};
    use glam::DVec3;

    /// A traced site plan of `segments` segments: many short polylines, as
    /// a DXF import produces — one per 50 segments, the runs 50 m apart in
    /// plan, so a pointer over one run is metres from the next. That is the
    /// case the index exists for: most of the plan is provably out of
    /// reach, and the query should pay for the run it is over, not for the
    /// whole document. Real extent on every axis, because the broad phase's
    /// depth derivation is the cost being measured.
    fn site_plan(segments: usize) -> Document {
        let tol = Tolerance::default();
        let mut document = Document::default();
        let mut remaining = segments;
        let mut row = 0usize;
        while remaining > 0 {
            let n = remaining.min(50);
            remaining -= n;
            let base_y = row as f64 * 50.0;
            row += 1;
            let points: Vec<DVec3> = (0..=n)
                .map(|i| {
                    let t = i as f64;
                    DVec3::new(t * 0.37, base_y + t * 0.61, (t * 0.7).sin() * 2.0)
                })
                .collect();
            document.add_curve(DrawnCurve::polyline(points, &tol).expect("a usable trace"));
        }
        document
    }

    /// The camera the probes use: a perspective orbit 500 m out on +X, its
    /// aim into the middle of the plan — far enough out that the capture
    /// radius is metres wide (the case the broad phase's depth derivation
    /// exists for).
    fn camera() -> OrbitCamera {
        OrbitCamera {
            target: DVec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            distance: 500.0,
            fov_y: 60.0_f64.to_radians(),
            projection: Projection::Perspective,
            z_near: 0.1,
            z_far: 5_000.0,
        }
    }

    let tol = Tolerance::default();
    // The empty topology is the shell half's floor: this probe is about the
    // curve side, and a site plan with nothing built on it yet is the case
    // the brief names.
    let topo = Topology::new();
    let camera = camera();
    // The aim is on the first run — the hover that leaves the other runs
    // provably out of reach, which is the case the two paths must price
    // differently. (`snap/miss` below is the other everyday case: the
    // pointer over empty ground, where the whole plan rejects at the
    // curve level.)
    let ray =
        Ray::new(camera.eye(), DVec3::new(0.0, 1.0, 0.0) - camera.eye()).expect("a direction");
    // `Near` only: the probe prices the segment machinery itself — the box
    // derivations and radius resolutions the index remembers. `End`s are
    // corners: never culled by either path (module docs), so under ALL they
    // would charge both rows the same per-corner push and drown the
    // difference the probe exists to show.
    let snapper = Snapper::new(SnapKindSet::EMPTY.with(aurora::snap::SnapKind::Near));
    let mut rows = Vec::new();
    for segments in [5_000usize, 20_000, 100_000] {
        let document = site_plan(segments);
        // The fixture asserted before timing, per this file's own
        // discipline: a probe measuring a broken fixture prints a confident
        // wrong number.
        let counted: usize = document
            .curves()
            .map(|(_, curve)| match curve {
                DrawnCurve::Polyline(polyline) => polyline.segment_count(),
            })
            .sum();
        assert_eq!(counted, segments, "the fixture is not the plan");
        let scale = format!("{segments} segments");

        // Warm the index exactly as a session's first query warms it — the
        // rebuild belongs to the edit, and the steady-state move is what
        // the timed rows measure.
        let mut cache = BoundsCache::new();
        let warm = snapper.snap_indexed(
            &topo,
            &[],
            document.curves(),
            &ray,
            &camera,
            900.0,
            None,
            &tol,
            &mut cache,
            document.document_revision(),
        );
        assert!(warm.is_some(), "the aim is over the plan");

        rows.push(run(
            "snap/linear",
            scale.clone(),
            None,
            Some("seg/s"),
            || {
                let hit = snapper.snap_cached(
                    &topo,
                    &[],
                    document.curves(),
                    &ray,
                    &camera,
                    900.0,
                    None,
                    &tol,
                    &mut cache,
                );
                black_box(&hit);
                segments as u64
            },
        ));

        rows.push(run(
            "snap/indexed",
            scale.clone(),
            None,
            Some("seg/s"),
            || {
                let hit = snapper.snap_indexed(
                    &topo,
                    &[],
                    document.curves(),
                    &ray,
                    &camera,
                    900.0,
                    None,
                    &tol,
                    &mut cache,
                    document.document_revision(),
                );
                black_box(&hit);
                segments as u64
            },
        ));

        rows.push(once(
            "snap/reindex",
            scale.clone(),
            None,
            Some("seg/s"),
            || {
                let mut cold = BoundsCache::new();
                let hit = snapper.snap_indexed(
                    &topo,
                    &[],
                    document.curves(),
                    &ray,
                    &camera,
                    900.0,
                    None,
                    &tol,
                    &mut cold,
                    document.document_revision(),
                );
                black_box(&hit);
                segments as u64
            },
        ));

        // The hover *between* the runs: nothing snaps here, and the whole
        // question is what proving that costs — the linear path boxes every
        // segment to reject it, the indexed path rejects each curve at its
        // own box and walks nothing.
        let between = Ray::new(camera.eye(), DVec3::new(0.0, -15.0, 0.0) - camera.eye())
            .expect("a direction");
        assert!(
            snapper
                .snap_cached(
                    &topo,
                    &[],
                    document.curves(),
                    &between,
                    &camera,
                    900.0,
                    None,
                    &tol,
                    &mut cache,
                )
                .is_none(),
            "the gap between the runs snaps nothing"
        );
        rows.push(run(
            "snap/miss-linear",
            scale.clone(),
            None,
            Some("seg/s"),
            || {
                let hit = snapper.snap_cached(
                    &topo,
                    &[],
                    document.curves(),
                    &between,
                    &camera,
                    900.0,
                    None,
                    &tol,
                    &mut cache,
                );
                black_box(&hit);
                segments as u64
            },
        ));
        rows.push(run(
            "snap/miss-indexed",
            scale.clone(),
            None,
            Some("seg/s"),
            || {
                let hit = snapper.snap_indexed(
                    &topo,
                    &[],
                    document.curves(),
                    &between,
                    &camera,
                    900.0,
                    None,
                    &tol,
                    &mut cache,
                    document.document_revision(),
                );
                black_box(&hit);
                segments as u64
            },
        ));
    }
    rows
}

// ---------------------------------------------------------------------------
// `TOOL-240`'s upload probe is a browser-side measurement (the GPU half the
// host cannot see), so its home is the boundary — but its **fixture shape
// and byte-accounting are pure `aurora` geometry**, stated here so the
// discipline is recorded beside every other probe's and the arithmetic is
// the one `bench.rs`'s own header demands: asserted, never estimated. The
// boundary (`crate-wasm/src/wasm_api/perf.rs#uploadProbe`) builds the same
// shape inline — a `cols × 2` `GridMesh` at 64 / 128 / 256 MiB — and this
// block is the record that shape answers to, kept here rather than in a
// kernel module because `lib.rs` is SETUP-1's closed registration point and
// one probe's scaffolding does not reopen it.
//
// **The shape, stated for both sides.** The probe uploads a
// [`GridMesh`](aurora::geometry::GridMesh) of `cols × 2` kept samples —
// two rows, so its triangulation is a real quad strip rather than the
// degenerate `rows == 1` walk whose shared indices are empty. `cols` is the
// byte budget halved for the second row, rounded down to a whole vertex
// (36 B); the printed scale is the fixture's own `size_of_val`, NOT the
// request. The shared index buffer is out of the count: it is one upload
// per *shape* (`TOOL-147`), already amortised, and the brief prices the
// vertex half. The fixture is dropped before the answer is returned, so the
// WASM heap peak is one fixture plus the two GPU buffers (~1.1×), nowhere
// near the 10.7 GB RSS the 8192² `perf-baseline` row was OOM-killed at on
// the 16 GB machine (IDEA-250).
//
// **Memory discipline, stated where a later editor looks.** The three sizes
// (64 / 128 / 256 MiB) run sequentially, each fixture dropped before the
// next builds: the process peak is ~300 MiB at the largest, never the sum.
// Nothing builds the *indexed* mesh the fixture's shape implies; the vertex
// buffer is the whole heap cost, and the index buffer is generated only by
// the GPU side, which uploads it once per shape and keeps no copy.
// ---------------------------------------------------------------------------
