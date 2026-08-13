//! `perf-codec` — the `.aurora` topo/document codec measured at document
//! scale (task `TOOL-131`): what a save and a load cost when the document is
//! a building, not a unit-test box.
//!
//! ```text
//! cargo run --release --example perf-codec
//!
//! # scales: 64 256 1024  (elements; override by editing SCALES below)
//! ```
//!
//! | probe | what it answers |
//! | --- | --- |
//! | `codec/encode` | `persist::encode` over the whole `DocumentFile`, bytes/s out |
//! | `codec/decode` | `persist::decode` of those bytes, bytes/s in — the load path, validators included |
//! | `codec/roundtrip` | one full save+load cycle, for the number a "save" button feels |
//!
//! The document is `n` wall elements in a square grid — each a 6×0.3×3 m
//! prism solid in one shared `Topology`, each carrying a distinct feature id
//! exactly as a real session's would — plus one parametric element whose
//! [`Recipe`] traces a drawn curve, so the codec's *both* feature-counting
//! halves (`topo::highest_feature` and the recipe walk) run over real data.
//! `n` spans 64 → 1024 elements (roughly a pavilion to a mid-rise's wall
//! count); the byte sizes print with the rows so the throughput column is
//! checkable by eye.
//!
//! Asserts before timing: the encoded bytes decode, the round-trip is
//! identity under the same `PartialEq` undo relies on, and the decoded
//! topology holds every solid. A codec probe over a fixture that does not
//! round-trip would be timing an error path.

// Standalone (`--example perf-codec`) this file is the crate root, so the
// `#[path]` module below IS `crate::bench`. Included into `perf-baseline`
// (TOOL-133) the driver is the root, its own `mod bench` is `crate::bench`,
// and this declaration sits unused at `crate::codec::bench`. Every reference
// below goes through the absolute `crate::bench::` path, so both compilations
// measure against the one `Row` type at the root — a sibling-relative
// `bench::Row` would name a second, distinct type under the driver that its
// `Vec<crate::bench::Row>` cannot hold. The `#[allow(dead_code)]` covers the
// driver compile, where only `probes()` is called and `main` is unreachable.
#[path = "bench.rs"]
#[allow(dead_code)]
mod bench;

use aurora::command::history::Snapshot;
use aurora::kernel::ops::extrude::{extrude, Profile};
use aurora::kernel::tol::Tolerance;
use aurora::kernel::topo::id::FeatureId;
use aurora::kernel::topo::Topology;
use aurora::model::{Document, DrawnCurve, ElementClass, ProfileSource, Recipe};
use aurora::persist::{decode, encode, DocumentFile, DocumentId, Head, RevisionHash, Timestamp};
use glam::DVec3;

/// Element counts the probes run: a pavilion, a house, a mid-rise floor
/// plate's worth of walls.
const SCALES: &[usize] = &[64, 256, 1024];

/// A header a probe is entitled to invent — the id and the clock come from
/// the boundary (`F2`), so a fixture is exactly as entitled to them as
/// `wasm_api` is. `next_feature` starts high enough to cover every feature
/// the fixture mints (one per wall, plus the recipe's), the same stamp
/// `Head::for_save` writes in a real save.
fn head(features: u32) -> Head {
    Head {
        revision: 1,
        parent: RevisionHash::from_bytes([0x5a; 32]),
        next_feature: features + 1,
        modified: Timestamp::from_millis(1_775_000_999_999),
        ..Head::new(
            DocumentId::from_bytes([0x42; 16]),
            Timestamp::from_millis(1_775_000_000_000),
        )
    }
}

/// The document-scale fixture: `n` walls in a square grid, one shared
/// topology, distinct feature ids, one parametric wall over a drawn curve.
fn document_scale(n: usize, tol: &Tolerance) -> Snapshot {
    let side = (n as f64).sqrt().ceil() as usize;
    let mut topology = Topology::new();
    let mut document = Document::new();

    let mut feature = 0u32;
    for k in 0..n {
        let (gx, gy) = ((k % side) as f64 * 10.0, (k / side) as f64 * 10.0);
        let footprint = [
            DVec3::new(gx, gy, 0.0),
            DVec3::new(gx + 6.0, gy, 0.0),
            DVec3::new(gx + 6.0, gy + 0.3, 0.0),
            DVec3::new(gx, gy + 0.3, 0.0),
        ];
        feature += 1;
        let solid = extrude(
            &mut topology,
            &Profile::polygon(&footprint, &[]),
            DVec3::Z * 3.0,
            FeatureId::new(feature),
            tol,
        )
        .expect("a wall footprint sweeps");
        let element = document.add_element(ElementClass::Wall);
        document
            .element_mut(element)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("an authored element takes a solid");
    }

    // The parametric element: one derived wall whose recipe sweeps a drawn
    // curve, so the decode cross-check walks a real recipe too.
    let curve = document.add_curve(
        DrawnCurve::closed_polyline(
            vec![
                DVec3::new(0.0, -5.0, 0.0),
                DVec3::new(4.0, -5.0, 0.0),
                DVec3::new(4.0, -4.7, 0.0),
                DVec3::new(0.0, -4.7, 0.0),
            ],
            tol,
        )
        .expect("a ring of four"),
    );
    feature += 1;
    document.add_derived_element(
        ElementClass::Wall,
        Recipe::extrusion(
            FeatureId::new(feature),
            ProfileSource::Curve { outer: curve },
            DVec3::new(0.0, 0.0, 2.7),
        ),
    );

    Snapshot { document, topology }
}

/// Run the encode/decode/roundtrip probes at every scale and return the
/// rows — the driver's entry point as much as `main`'s (see
/// `heightfield.rs`'s `probes`).
pub fn probes() -> Vec<crate::bench::Row> {
    let tol = Tolerance::default();
    let mut rows = Vec::new();

    for &n in SCALES {
        let snapshot = document_scale(n, &tol);
        let file = DocumentFile::new(head(n as u32 + 1), snapshot.clone());

        // The fixture must be a document the codec actually accepts, or every
        // number below is the cost of an error path.
        let bytes = encode(&file).expect("the fixture encodes");
        let back = decode(&bytes).expect("the fixture decodes");
        assert_eq!(back.snapshot, snapshot, "the fixture round-trips");
        let mb = bytes.len() as f64 / (1024.0 * 1024.0);
        let scale = format!("{n} elements, {mb:.1} MB");

        let mut moved = 0u64;
        rows.push(crate::bench::run(
            "codec/encode",
            scale.clone(),
            None,
            Some("B/s"),
            || {
                let out = encode(&file).expect("encodes");
                moved += out.len() as u64;
                std::hint::black_box(&out);
                out.len() as u64
            },
        ));
        assert!(moved > 0);

        rows.push(crate::bench::run(
            "codec/decode",
            scale.clone(),
            None,
            Some("B/s"),
            || {
                let back = decode(&bytes).expect("decodes");
                std::hint::black_box(&back);
                bytes.len() as u64
            },
        ));

        rows.push(crate::bench::run(
            "codec/roundtrip",
            scale.clone(),
            None,
            Some("B/s"),
            || {
                let out = encode(&file).expect("encodes");
                let back = decode(&out).expect("decodes");
                std::hint::black_box(&back);
                out.len() as u64
            },
        ));
    }

    rows
}

#[allow(dead_code)] // only `probes()` runs under `perf-baseline`; this is the standalone entry
fn main() {
    crate::bench::report(&probes());
}
