//! `perf-snap` — the snap broad phase at traced-site-plan scale (`TOOL-236`).
//!
//! ```text
//! cargo run --release --example perf_snap
//! ```
//!
//! The probes are [`bench::snap_probes`]'s, in the shared harness file, for
//! the reason its trailer states: `crate/examples/perf/` needs a Cargo
//! stanza per target and this row owns no manifest, while this file is
//! found by cargo's example auto-discovery exactly as `dump` is — the
//! `perf_` prefix keeps the grouping the stanzas buy the TOOL-131 probes.

#[path = "perf/bench.rs"]
#[allow(dead_code)]
mod bench;

fn main() {
    crate::bench::report(&crate::bench::snap_probes());
}
