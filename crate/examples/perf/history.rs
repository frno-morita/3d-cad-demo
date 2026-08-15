//! `perf-history` — the measurement `TOOL-144`'s size policy was justified
//! by, **and** the one `TOOL-242`'s copy-on-write grid is justified by: what
//! a **2048 × 2048 terrain import costs the Authored route's undo ring**, in
//! resident memory per snapshot.
//!
//! ```text
//! cargo run --release --example perf-history
//! ```
//!
//! D88 priced the codec — the bytes a 2048² grid costs to *save*. It did not
//! price the history ring, and `TOOL-144` closed that gap by measuring the
//! old cost: a `Snapshot` is the whole `Document` + `Topology`,
//! `History::push` clones it per record, and the `Heightfield` inside the
//! terrain solid was cloned with its `Vec<f64>` every time — 32 MB of grid
//! *per undo record*. **`TOOL-242` changed what that clone costs**: the grid
//! is now behind an `Arc` (`crate::kernel::topo::Heightfield`), so a clone of
//! the ring *shares* an unchanged grid instead of copying it. This probe now
//! prints **both** numbers — the ring's own `heightfield_bytes` (distinct
//! grids, the bound TOOL-242 states) beside resident memory — so the gain is
//! read off the same run the old cost was, not asserted from hope
//! (TOOL-145's rule: the gain is printed, not assumed).
//!
//! # What it is, and what it is not
//!
//! **A measurement, not a throughput probe.** `bench.rs`'s calibrated loop
//! answers "what does one call cost in ns" — the wrong shape for "how much
//! bigger is the heap after N pushes". This probe builds the fixture a real
//! import produces (a 2048² `Heightfield` sealed under a boundary, exactly
//! `build_terrain_solid`'s shape), pushes it into a `History` a stated number
//! of times, and prints resident memory — from `/proc/self/status`'s `VmHWM`
//! (peak RSS) and `VmRSS`, with cgroup v2's `memory.current` /
//! `memory.peak` when the kernel exposes them — before the import and after
//! each push. The *delta per record* is the policy's number.
//!
//! **Not a CI gate, and not in the baseline.** The repo's perf probes are
//! opt-in (`pnpm perf:core`); this one is not even a `bench::Row` table,
//! because its output is a memory series, not `ns/op`. A machine's absolute
//! RSS is machine-relative; the *slope* — MB per undo record of a known
//! grid — is the portable number the threshold comment cites.
//!
//! The fixture is the smallest thing that is honestly "a 2048² import": the
//! heightfield surface the terrain solid's top face carries, not the parsed
//! `DemGrid` (which the scan frees) and not a tessellated mesh (which the
//! GPU, not the undo ring, holds). What rides the ring is the `Topology`'s
//! `Surface::Heightfield` with its `Vec<f64>` — that is what this clones.

// Standalone (`--example perf-history`) this file is the crate root, so the
// `#[path]` module below IS `crate::bench`. See `heightfield.rs`'s header for
// the pattern and why; this probe uses `bench::report` only for its header
// constant, and otherwise prints its own table — the memory series is not a
// throughput `Row`.
#[path = "bench.rs"]
#[allow(dead_code)]
mod bench;

use aurora::command::history::{History, Snapshot};
use aurora::kernel::ops::terrain::build_terrain_solid;
use aurora::kernel::tol::Tolerance;
use aurora::kernel::topo::id::FeatureId;
use aurora::kernel::topo::{Heightfield, Topology};
use aurora::model::{Document, ElementClass};
use glam::{DVec2, DVec3};

/// The grid side the brief names: 2048 × 2048 samples is D88's 32 MB tile.
const N: usize = 2048;

/// How many undo records to push. Six is enough to read the per-record slope
/// off the printed series without the probe itself dominating a dev machine's
/// memory: 1 + 6 snapshots of a 32 MB grid is ~224 MB of elevations alone.
const RECORDS: usize = 6;

/// A synthetic 2048² terrain. **Flat**, and the reason is the probe's own:
/// the number being measured is the clone's *size* — `N × N` f64 elevations,
/// which is data-independent — and `build_terrain_solid` refuses a boundary
/// whose chords leave the bilinear interpolant. A relief surface at 2048 m
/// spans deviates a long boundary chord off the surface
/// (`TerrainError::ChordOffSurface`); a flat tile at a constant height has
/// every chord exactly on it, so the fixture builds. The clone cost the ring
/// pays is identical either way — `Vec<f64>` clones by length, not by value.
fn terrain() -> Heightfield {
    let span = (N - 1) as f64; // 1 m cells, so the tile is 2047 m square
    let dx = span / (N - 1) as f64;
    Heightfield::new(DVec3::ZERO, dx, dx, N, N, vec![2.0; N * N]).expect("a finite grid of n>=2")
}

/// The snapshot a 2048² import leaves behind: one `Site` element whose solid
/// is the terrain, in an otherwise empty document. This is what
/// `History::push` clones per record — the `Topology` carrying the
/// `Surface::Heightfield` and its `Vec<f64>`.
fn imported_terrain(tol: &Tolerance) -> Snapshot {
    let grid = terrain();
    let span = (N - 1) as f64; // matches `terrain`'s 1 m cell span
    let boundary = [
        DVec2::new(0.0, 0.0),
        DVec2::new(span, 0.0),
        DVec2::new(span, span),
        DVec2::new(0.0, span),
    ];
    let mut topology = Topology::new();
    // `Some` base: the builder seals the closed solid a metre under the flat
    // tile's z = 2, matching `import_terrain_core`'s `None => lowest - 1`.
    let solid = build_terrain_solid(
        &mut topology,
        &grid,
        &boundary,
        Some(1.0),
        FeatureId::new(1),
        tol,
    )
    .expect("the fixture terrain solid builds");
    let mut document = Document::new();
    let element = document.add_element(ElementClass::Site);
    document
        .element_mut(element)
        .expect("just added")
        .set_solid(Some(solid))
        .expect("an authored element accepts a solid");
    Snapshot { document, topology }
}

/// Resident memory, best available, in bytes. The process's own RSS is the
/// honest answer to "how much heap is this process holding"; `VmHWM` is its
/// peak, which a series of pushes moves monotonically and is the number a
/// per-record slope reads cleanest off.
///
/// Read from `/proc/self/status` — Linux's per-process answer, no dependency
/// (D22). Returns `(rss, peak)`. On a non-Linux host both are `None` and the
/// probe says so rather than printing a wrong number from another field.
fn process_memory() -> (Option<u64>, Option<u64>) {
    let status = std::fs::read_to_string("/proc/self/status").ok();
    let kb = |key: &str| -> Option<u64> {
        let line = status.as_ref()?.lines().find(|l| l.starts_with(key))?;
        line.split_whitespace()
            .nth(1)?
            .parse::<u64>()
            .ok()
            .map(|v| v * 1024)
    };
    (kb("VmRSS:"), kb("VmHWM:"))
}

/// The cgroup v2 memory figure, when the kernel exposes it: `memory.current`
/// is the cgroup's resident set (what an OOM-kill would judge),
/// `memory.peak` its high-water mark. In a container this is the number the
/// *limit* is enforced against — closer to "what the tab can afford" than
/// the process RSS — so the probe prints it beside the process figure when
/// present. `None` on cgroup v1 or a non-Linux host.
fn cgroup_memory() -> (Option<u64>, Option<u64>) {
    let read = |name: &str| {
        std::fs::read_to_string(format!("/sys/fs/cgroup/{name}"))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
    };
    (read("memory.current"), read("memory.peak"))
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn main() {
    let tol = Tolerance::default();

    println!("perf-history — the undo-ring cost of a {N}x{N} terrain import");
    println!(
        "grid: {} samples x 8 B = {:.1} MB of elevations per snapshot",
        N * N,
        mb((N * N * 8) as u64)
    );
    println!();

    // Baseline: the process before the fixture exists. The numbers below
    // read as deltas from this.
    println!(
        "{:<22} {:>12} {:>12} {:>12} {:>12}",
        "state", "VmRSS MB", "VmHWM MB", "cgroup MB", "cpeak MB"
    );
    println!("{}", "-".repeat(74));
    let print = |label: &str| {
        let (rss, hwm) = process_memory();
        let (cur, peak) = cgroup_memory();
        let f = |o: Option<u64>| o.map_or("-".to_string(), |b| format!("{:.1}", mb(b)));
        println!(
            "{:<22} {:>12} {:>12} {:>12} {:>12}",
            label,
            f(rss),
            f(hwm),
            f(cur),
            f(peak)
        );
        rss
    };
    let before = print("before import");

    // The fixture, then the ring. `History::new` takes the first clone;
    // each `push` takes another, so the ring holds `1 + RECORDS` snapshots
    // when the loop ends.
    let snapshot = imported_terrain(&tol);
    print("after import (1 copy)");

    let mut history = History::new(&snapshot);
    print("History::new (2 copies)");
    for record in 1..=RECORDS {
        history.push(&snapshot);
        print(&format!("push {record} ({} copies)", 2 + record));
    }
    let after = process_memory().0;

    // The two numbers TOOL-242's choice rests on, side by side. The ring's
    // own `heightfield_bytes` counts *distinct* grids (the bound it states);
    // resident memory is what the process actually holds. The shared grid
    // makes the first stay at one grid while the second's per-record slope
    // collapses from "one grid per record" to the arenas minus the grid.
    println!();
    println!(
        "heightfield_bytes over the retained ring: {:.1} MB ({:.1} grid(s) of \
         {:.1} MB) -- distinct grids, the bound TOOL-242 states",
        mb(history.heightfield_bytes() as u64),
        history.heightfield_bytes() as f64 / (N * N * 8) as f64,
        mb((N * N * 8) as u64),
    );
    if let (Some(b), Some(a)) = (before, after) {
        let held = a.saturating_sub(b);
        println!(
            "resident growth over the same ring: {:.1} MB, {:.1} MB per record \
             -- against {:.1} MB for the grid alone, which the OLD deep-clone \
             ring paid per record",
            mb(held),
            mb(held) / RECORDS as f64,
            mb((N * N * 8) as u64),
        );
    }
    println!();
    println!(
        "Read: the first number is the ring's terrain bound (one distinct grid \
         for an unchanged terrain, however deep the records run). The second \
         is the resident memory the process actually grew by -- small beside \
         the grid, because the clone shares it. That gap IS TOOL-242's gain, \
         printed rather than asserted."
    );
}
