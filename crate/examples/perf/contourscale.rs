//! `perf-contourscale` — the measurement `TOOL-195` exists to take: what a
//! **`Contour 1` family at Stockholm scale** costs the three systems a minted
//! chain touches, so the minting strategy for the full-tile run is a measured
//! choice rather than a guess.
//!
//! ```text
//! cargo run --release --example perf-contourscale
//! ```
//!
//! # The question
//!
//! `TOOL-142` mints **one `DrawnCurve` per chain**: `place_contour` walks the
//! chains `contour_heightfield` returns and calls `Document::add_curve` on
//! each. At a 1 m interval over an 8192 m square tile the family is O(10³)
//! chains, and the three costs that scale with *chain count* rather than with
//! *corner count* are exactly the ones a strategy decision has to price:
//!
//! - **the arena**: every chain is a separate `DrawnCurve` slot in the
//!   document's generational arena (`AGENTS.md` invariant 7);
//! - **the undo ring**: `History::push` clones the whole `Document` per
//!   record, wholesale, so a family re-run costs a full clone of every curve
//!   the last run minted — there is no `Arc` over the curve arena the way
//!   `TOOL-242` put one over the heightfield grid;
//! - **the file**: `persist`'s `DOC ` chunk writes every curve's slot,
//!   corners and all, and the load re-validates every one through
//!   `Polyline::new`.
//!
//! The two strategies the brief names are minted **synthetically**, over the
//! same corner data:
//!
//! 1. **per-chain** — today's shape: every chain its own `DrawnCurve`;
//! 2. **chunked** — chains concatenated into K open polylines of at most 64
//!    corners each (K chosen so total corners are preserved; the z of the
//!    corners marks the level seam the label/index producers read, so the
//!    concat loses the chain *boundaries* but keeps every corner — see
//!    "what the fixture is honest about" below).
//!
//! # What the fixture is honest about, and what it is not
//!
//! The grid is the **worst case for chain count**, not a Stockholm DEM: a
//! sum of plane waves at incommensurate spatial frequencies, whose level
//! sets are dense, short, wiggling chains at every level — z-range tuned so
//! a 1 m family walks ~64 levels, decimated to 16. A real terrain's chains
//! are longer and fewer. The family is **decimated to every 4th level**
//! (the brief's O(10³–10⁴)-chain regime at the real tile size) and the tile
//! is **strided** (`N` below: the literal 8192² march is not buildable on
//! the dev host), so every measured row scales in the printed chain and
//! corner counts — the per-curve overheads, the strategy decision's actual
//! subject, do not.
//!
//! **Not measured:** the marching itself (that is `perf-heightfield`'s
//! subject), and any rendering cost (the overlay producer is `draw.rs`'s
//! subject, and a pick/draw probe over 10⁴ curves is `TOOL-196`-shaped work
//! if it ever matters). This probe prices **model, undo and file** only.
//!
//! # How to read the table
//!
//! - `chains` rows: what one `contour_heightfield` run at 1 m returns, in
//!   counts and corners — the input to both strategies.
//! - `mint per-chain` / `mint chunked`: building the document the command
//!   leaves behind, ns for the whole family.
//! - `snapshot clone`: one `History::push` of the resulting document — the
//!   undo cost every *later* command pays, per record, for as long as the
//!   curves live.
//! - `persist encode` / `persist decode`: one save / one load of the whole
//!   `DOC ` chunk, with the byte count printed in the scale column.

// Standalone (`--example perf-contourscale`) this file is the crate root, so
// the `#[path]` module below IS `crate::bench` — `history.rs`'s header states
// the pattern and why.
#[path = "bench.rs"]
#[allow(dead_code)]
mod bench;

use aurora::command::history::Snapshot;
use aurora::kernel::ops::contour::contour_heightfield;
use aurora::kernel::tol::Tolerance;
use aurora::kernel::topo::Heightfield;
use aurora::model::{Document, DrawnCurve};
use aurora::persist::{decode, encode, DocumentFile, DocumentId, Head, RevisionHash, Timestamp};
use glam::DVec3;
use std::time::Instant;

/// The grid side the probe runs: **1024 × 1024 at 8 m postings — the 8192 m
/// tile at stride 8**. The literal 8192² march is not buildable on the dev
/// host: it walks 67 M cells and was earlyoom-killed three times on
/// 2026-08-15 (7.7, 8.7, 3.5 GB RSS, machine shared with other agents'
/// runs), and even stride 2 (4096²) marches 200 s into 4.7 M chains — the
/// sine fixture's chain count grows with absolute frequency × grid
/// resolution, so decimation cannot shrink it below ~10⁵ (see
/// `march_flat`). Stride 8 keeps the TILE (chain lengths in metres stay
/// site-scale) and puts the family at ~4.6×10³ chains / 1.4×10⁵ corners —
/// the brief's O(10³–10⁴) regime — at ~2 s of marching. **Every measured
/// row scales in the chain and corner counts the table prints per row**,
/// and the strategy decision reads the *slopes* (per-curve overhead ×
/// count), which the write-up re-reads at the full-tile counts the brief
/// states.
const N: usize = 1024;

/// Corners a chunked polyline is capped at: long enough that the chunk count
/// stays O(10²), short enough that one chunk is still a legible curve. The
/// number itself is arbitrary — the probe prints the resulting count, and the
/// strategy comparison reads the *slope* (per-curve overhead × count), which
/// any K in this range exhibits.
const CHUNK_CORNERS: usize = 64;

/// The one piece of a chain this probe ever reads again after the march:
/// its corners, in mint order, and the `closed` flag. Carrying the corners
/// *flat* — one buffer for the whole family, a `(start, len)` span per chain
/// — is the difference between the march's ~5 GB of `Vec<DVec3>`s and a
/// ~2.3 GB pair of buffers, which is what lets the 8192² run fit on a
/// machine it was OOM-killed on twice (earlyoom at 7.7 and 8.7 GB RSS,
/// 2026-08-15; the machine shares a second benchmark).
#[derive(Clone, Copy)]
struct ChainSpan {
    start: usize,
    len: usize,
    closed: bool,
}

/// The marched family, flattened: every kept chain's corners contiguous in
/// `points`, its span and closedness in `chains`.
struct FlatFamily {
    points: Vec<DVec3>,
    chains: Vec<ChainSpan>,
}

impl FlatFamily {
    fn chain_count(&self) -> usize {
        self.chains.len()
    }
    fn corner_count(&self) -> usize {
        self.points.len()
    }
    fn closed_count(&self) -> usize {
        self.chains.iter().filter(|c| c.closed).count()
    }
    fn mean_corners(&self) -> f64 {
        self.corner_count() as f64 / self.chain_count().max(1) as f64
    }
}

/// March `grid` at `interval` over the levels the decimation keeps, and
/// return the family FLAT. Two peaks are avoided here, both measured as
/// earlyoom kills on this machine (7.7 / 8.7 / 2.7 GB RSS, 2026-08-15):
///
/// - **The full `contour_heightfield` output** is never materialised:
///   marching one level at a time (the public entry point over the kept
///   levels, rather than the whole family at once) bounds the live chain
///   data at "one level's chains + the flat buffers".
/// - **The kept corners are moved, not cloned**: each chain's `Vec` is
///   consumed into the one buffer as it is visited.
///
/// The kept levels are every 4th multiple of `interval` inside the grid's
/// z-range — exactly the family a `Contour 4·interval` run would mint at
/// these levels' values, the brief's O(10³–10⁴)-chain regime at the real
/// tile size, with per-curve overheads unchanged. Re-deriving the level
/// values here (rather than marching all and discarding) is what makes the
/// O(10³–10⁴) chain count a *build* property, not a filter.
fn march_flat(grid: &Heightfield, interval: f64, tol: &Tolerance) -> FlatFamily {
    let nudge = tol.linear();
    let elevations = grid.elevations();
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &z in elevations {
        lo = lo.min(z);
        hi = hi.max(z);
    }
    // The walked band is the NUDGED one: a level at `k·interval` crosses
    // only if `k·interval + nudge` sits strictly inside [lo, hi] — `first`
    // skips a level the nudge leaves at or below the bottom sample (the
    // k=0 miss this guard exists for: lo=0 gives first=1, not 0), and
    // `last` one it pushes above the top.
    let first = ((lo - nudge) / interval).ceil() as i64;
    let last = ((hi - nudge) / interval).floor() as i64;

    let mut points: Vec<DVec3> = Vec::new();
    let mut spans: Vec<ChainSpan> = Vec::new();
    let mut k = first;
    while k <= last {
        let base = k as f64 * interval;
        // One level per call. The family is `base + m·span` for every
        // integer m inside [lo, hi], so `span` must push BOTH neighbours
        // out: m=+1 above the top sample AND m=−1 below the bottom one —
        // `2·(hi − base)` covers only the first, and measured 53 k chains
        // at base 61 where 4.8 k belong: the m=−1 level at 61 − 5.63 ≈ 55
        // marched a real family (and m=−2, −3, … nine more). With
        // `span = 2·max(hi − base, base − lo)`, m=±1 land at
        // `base ± span`, each a full range beyond the nearer sample, so
        // only the m=0 level — `base`, nudged exactly as the full family's
        // own walk nudges it — crosses.
        let up = hi - base;
        let down = base - lo;
        let span_interval = (2.0 * up.max(down)).max(1.0e3 * nudge);
        for chain in contour_heightfield(grid, span_interval, Some(base), tol)
            .expect("a legal interval")
            .into_chains()
        {
            let span = ChainSpan {
                start: points.len(),
                len: chain.points.len(),
                closed: chain.closed,
            };
            points.extend_from_slice(&chain.points);
            spans.push(span);
        }
        k += 4;
    }
    FlatFamily {
        points,
        chains: spans,
    }
}

/// A header a probe is entitled to invent — `codec.rs`'s `head`, verbatim
/// reasoning: the id and clock come from the boundary (`F2`).
fn head() -> Head {
    Head {
        revision: 1,
        parent: RevisionHash::from_bytes([0x5a; 32]),
        next_feature: 1,
        modified: Timestamp::from_millis(1_775_000_999_999),
        ..Head::new(
            DocumentId::from_bytes([0x42; 16]),
            Timestamp::from_millis(1_775_000_000_000),
        )
    }
}

/// The worst-case chain generator: plane waves at incommensurate frequencies
/// with a dc offset, so every 1 m level of the z-range is crossed in dense,
/// short chains. `z(i, j) = 32 + 16·sin(2π·i/13) + 16·sin(2π·j/17)` gives a
/// 64 m range — 64 walked levels at a 1 m interval, 16 kept after
/// decimation — and, at `N`'s stride, ~300 chains per level: the brief's
/// O(10³–10⁴) regime. Amplitudes are metres; the frequencies (13, 17
/// samples) are co-prime with each other and with nothing the grid aligns
/// to. **Chain counts at this fixture scale with grid resolution, not with
/// tile size** — 75 k chains at 512², 1.18 M at 2048², 4.7 M at 4096² —
/// which is why the probe strides (`N` above) rather than decimates harder:
/// the kept-4th-level family at 4096² would still be ~10⁵ chains, and the
/// decision reads per-curve slopes, which resolution does not change.
fn synthetic_tile() -> Heightfield {
    use std::f64::consts::TAU;
    let mut z = Vec::with_capacity(N * N);
    for j in 0..N {
        for i in 0..N {
            z.push(
                32.0 + 16.0 * (TAU * i as f64 / 13.0).sin() + 16.0 * (TAU * j as f64 / 17.0).sin(),
            );
        }
    }
    Heightfield::new(DVec3::ZERO, 8.0, 8.0, N, N, z).expect("a finite grid of n>=2")
}

/// Strategy 1, today's shape: every chain one `DrawnCurve`, minted exactly as
/// `place_contour` mints it (closed rings through `closed_polyline`, open
/// chains through `polyline`). Returns `(minted, degenerate)`: a chain the
/// constructor refuses — adjacent crossings within the join band, the
/// degenerate `place_contour` already logs and skips — is counted, not
/// unwrapped, for the command's own reason (eleven good contours and one
/// degenerate are eleven the user can see).
fn mint_per_chain(document: &mut Document, family: &FlatFamily, tol: &Tolerance) -> (usize, usize) {
    let mut minted = 0;
    let mut degenerate = 0;
    for span in &family.chains {
        let points = family.points[span.start..span.start + span.len].to_vec();
        let curve = if span.closed {
            DrawnCurve::closed_polyline(points, tol)
        } else {
            DrawnCurve::polyline(points, tol)
        };
        match curve {
            Ok(curve) => {
                document.add_curve(curve);
                minted += 1;
            }
            Err(_) => degenerate += 1,
        }
    }
    (minted, degenerate)
}

/// Strategy 2: chains concatenated into open polylines of at most
/// [`CHUNK_CORNERS`] corners. **A model-side quantity probe, not a shipping
/// design**: the concat keeps every corner (the bytes and the arena slots are
/// the real cost) and loses the chain boundaries, which is precisely the
/// information loss the write-up weighs when it picks — the label producer
/// reads one level off a *chain*; a chunk carries several levels' corners.
fn mint_chunked(
    document: &mut Document,
    family: &FlatFamily,
    degenerate: &std::collections::HashSet<usize>,
    tol: &Tolerance,
) -> usize {
    let mut chunk: Vec<DVec3> = Vec::with_capacity(CHUNK_CORNERS);
    let mut minted = 0;
    for (index, span) in family.chains.iter().enumerate() {
        // The degenerate skip `mint_per_chain` applies, shared: a chain the
        // constructor would refuse never enters a chunk, so the two
        // strategies differ ONLY in packing, not in corner data.
        if degenerate.contains(&index) {
            continue;
        }
        for &point in &family.points[span.start..span.start + span.len] {
            chunk.push(point);
            if chunk.len() == CHUNK_CORNERS {
                document.add_curve(
                    DrawnCurve::polyline(std::mem::take(&mut chunk), tol)
                        .expect("grid-distinct corners"),
                );
                minted += 1;
                chunk = Vec::with_capacity(CHUNK_CORNERS);
            }
        }
    }
    // A one-corner tail is not a curve; append it to nothing and drop it —
    // at this fixture's corner counts (10⁶) the loss is below the reading
    // noise of the table, and the write-up says so.
    if chunk.len() >= 2 {
        document.add_curve(DrawnCurve::polyline(chunk, tol).expect("grid-distinct corners"));
        minted += 1;
    }
    minted
}

/// One save+load of the document, timed, with the byte count returned for the
/// scale column. The `Snapshot` carries an empty topology: the costs at issue
/// are the *curve* arena's, and the terrain grid — behind its `Arc` — is not
/// what this probe prices (that was `perf-history`'s question).
fn persist_roundtrip(document: &Document) -> (usize, std::time::Duration, std::time::Duration) {
    let file = DocumentFile::new(
        head(),
        Snapshot {
            document: document.clone(),
            ..Default::default()
        },
    );
    let start = Instant::now();
    let bytes = encode(&file).expect("the fixture encodes");
    let encode_span = start.elapsed();
    let start = Instant::now();
    let back = decode(&bytes).expect("the fixture decodes");
    let decode_span = start.elapsed();
    assert_eq!(back.snapshot.document, *document, "the family round-trips");
    (bytes.len(), encode_span, decode_span)
}

fn main() {
    let tol = Tolerance::default();
    let mut rows = Vec::new();

    println!("perf-contourscale -- TOOL-195: the cost of a 1 m contour family at the 8192 m tile");
    println!(
        "building the tile ({N}x{N} at 8 m postings -- `N` says why not 8192^2) and marching..."
    );
    let (family, march_span) = {
        let grid = synthetic_tile();
        let start = Instant::now();
        let family = march_flat(&grid, 1.0, &tol);
        (family, start.elapsed())
        // The grid drops HERE — 8 MB at this stride — and `march_flat`
        // moves the kept chains into flat buffers as it goes: the probe's
        // peak is the two documents (~700 MB), not the march, which is
        // what the shared machine survived after three earlyoom kills of
        // the literal-8192² build (2026-08-15). The family is DECIMATED to
        // every 4th level inside `march_flat` — the brief's own
        // O(10^3-10^4)-chain regime at the real tile size, per-curve
        // overheads unchanged.
    };
    let chain_count = family.chain_count();
    let corner_count = family.corner_count();
    let closed_count = family.closed_count();
    let mean_corners = family.mean_corners();
    println!(
        "marched in {:.1} s: {chain_count} chains ({closed_count} closed), \
         {corner_count} corners, {mean_corners:.1} corners/chain mean",
        march_span.as_secs_f64()
    );
    // The degenerate set `place_contour` would log, priced ONCE here and
    // shared by both strategies so they differ only in packing.
    let degenerate: std::collections::HashSet<usize> = family
        .chains
        .iter()
        .enumerate()
        .filter_map(|(index, span)| {
            let points = family.points[span.start..span.start + span.len].to_vec();
            let legal = if span.closed {
                DrawnCurve::closed_polyline(points, &tol).is_ok()
            } else {
                DrawnCurve::polyline(points, &tol).is_ok()
            };
            (!legal).then_some(index)
        })
        .collect();
    assert!(
        chain_count >= 1_000,
        "the fixture must sit in the brief's O(10^3-10^4)-plus regime to say anything"
    );

    // -- the two documents, built once, so the clone/persist rows measure a
    // stable fixture rather than a rebuild -----------------------------

    let start = Instant::now();
    let mut per_chain = Document::new();
    let (per_chain_curves, per_chain_degenerate) = mint_per_chain(&mut per_chain, &family, &tol);
    let per_chain_mint = start.elapsed();
    assert_eq!(per_chain_degenerate, degenerate.len());

    let start = Instant::now();
    let mut chunked = Document::new();
    let chunked_curves = mint_chunked(&mut chunked, &family, &degenerate, &tol);
    let chunked_mint = start.elapsed();

    println!(
        "minted: {per_chain_curves} per-chain curves ({} degenerate chains skipped, \
         `place_contour`'s own log-and-skip), {chunked_curves} chunked",
        degenerate.len()
    );
    let scale = format!("{chain_count} chains / {corner_count} corners");

    // Mint: the whole family into an empty document, once per strategy.
    rows.push(bench::Row {
        probe: "contour/mint per-chain",
        scale: format!("{per_chain_curves} curves"),
        iters: 1,
        span: per_chain_mint,
        rate: None,
        heap_mb: None,
    });
    rows.push(bench::Row {
        probe: "contour/mint chunked",
        scale: format!("{chunked_curves} curves"),
        iters: 1,
        span: chunked_mint,
        rate: None,
        heap_mb: None,
    });

    // Snapshot clone: one `History::push` of the minted document — the cost
    // every later command's undo record pays while the family lives. Three
    // pushes each, worst retained: the first clone warms the allocator, the
    // retained span is the per-record floor.
    for (probe, document) in [
        ("contour/snapshot per-chain", &per_chain),
        ("contour/snapshot chunked", &chunked),
    ] {
        let mut worst = std::time::Duration::MAX;
        for _ in 0..3 {
            let start = Instant::now();
            let clone = document.clone();
            let span = start.elapsed();
            std::hint::black_box(&clone);
            worst = worst.min(span);
        }
        rows.push(bench::Row {
            probe,
            scale: format!("{} curves", document.curve_count()),
            iters: 3,
            span: worst,
            rate: None,
            heap_mb: None,
        });
    }

    // Persist: one encode and one decode of each document, bytes in the
    // scale column — the save cost a user waits on, and the file growth a
    // re-run at 1 m commits to.
    for (probe, document) in [
        ("contour/encode per-chain", &per_chain),
        ("contour/encode chunked", &chunked),
    ] {
        let (bytes, encode_span, decode_span) = persist_roundtrip(document);
        let mb = bytes as f64 / (1024.0 * 1024.0);
        let scale = format!("{} curves, {mb:.1} MB", document.curve_count());
        rows.push(bench::Row {
            probe,
            scale: scale.clone(),
            iters: 1,
            span: encode_span,
            rate: None,
            heap_mb: None,
        });
        // The decode row reuses the encode probe name with the prefix swapped,
        // so a reader pairs them; `Row` wants a &'static str, so the pair is
        // spelled out rather than formatted.
        let decode_probe = match probe {
            "contour/encode per-chain" => "contour/decode per-chain",
            _ => "contour/decode chunked",
        };
        rows.push(bench::Row {
            probe: decode_probe,
            scale,
            iters: 1,
            span: decode_span,
            rate: None,
            heap_mb: None,
        });
    }

    // The derived numbers the decision reads, printed as text: per-curve
    // overheads are the slope the strategies differ by.
    println!();
    println!("input: {scale}");
    let per_curve =
        |span: std::time::Duration, curves: usize| span.as_micros() as f64 / curves as f64;
    println!(
        "mint:    {:.0} us/curve per-chain, {:.0} us/curve chunked ({} vs {} curves)",
        per_curve(per_chain_mint, per_chain_curves),
        per_curve(chunked_mint, chunked_curves),
        per_chain_curves,
        chunked_curves,
    );

    bench::report(&rows);
    println!();
    println!(
        "Read: the per-chain rows carry {chain_count}x the curve-count of the chunked rows at \
         the SAME corners, so any row whose span scales with curve count (clone, encode, \
         decode) shows the per-curve overhead directly; the chunked rows bound how much of \
         it a chunked mint could save. The strategy pick and its reasoning live in \
         PLAN.d/TOOL-195.md."
    );
}
