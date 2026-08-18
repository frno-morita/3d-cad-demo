//! The replay-determinism contract (`TOOL-447`).
//!
//! **The claim under test:** the same document built by the same command
//! stream yields byte-identical persisted topology and byte-identical display
//! meshes, run to run — and, by construction, target to target.
//!
//! The two halves of that claim are tested differently, and honestly:
//!
//! - **Run-to-run, on this target, is asserted directly.** The whole build —
//!   extrude, subtract, an arc-edged solid, a rotation, tessellation, the
//!   `.aurora` encode — runs twice from nothing, and the bytes must match.
//!   This is what catches a hash-map iteration order, an address leaked into
//!   an id, a clock read mid-encode: every source of nondeterminism *except*
//!   the target's libm.
//! - **Target-to-target rests on the pinned kernels, and is asserted as
//!   golden bits.** libm is the one library boundary where two conforming
//!   targets legitimately differ (last-ULP `sin`/`cos`/`atan2` divergence —
//!   glibc on the host, the compiled libm inside a wasm module), and
//!   `kernel::geom::arc::pinned` (`TOOL-447`) removes it from every arc
//!   evaluation by using only the five IEEE-exact operations. The golden
//!   bits below were recorded once and must reproduce on **every** target;
//!   a wasm test runner, when the repo grows one, asserts these same
//!   constants and needs no new fixture. Until then the cross-target half
//!   is carried by the argument in `pinned`'s module header plus these
//!   pins — recorded scope, not a hidden gap.
//!
//! What this file deliberately does not cover: transcendental call sites
//! outside `arc.rs` (the `TOOL-447` inventory names them — `circle.rs`'s
//! coordinate minting, the command layer's `glam` rotation constructors,
//! `georef.rs`'s construction-time trig). Each is a byte-bearing site only
//! for documents that exercise it, and routing them through `pinned` is
//! follow-up board work; the rotation in this fixture demonstrates the
//! deterministic route a command-layer caller takes today: build the matrix
//! from `pinned::sin_cos` components instead of `from_axis_angle`. The
//! `.aurora` half of the fixture is line-only for a reason the fixture
//! comments name: `persist` reserves the arc carrier
//! (`SaveError::ReservedCurve`), so arc bytes flow through the MESH half
//! until the codec arm is un-reserved alongside the producers.

use aurora::command::history::Snapshot;
use aurora::kernel::geom::arc::{pinned, Arc};
use aurora::kernel::geom::{Line3, Plane};
use aurora::kernel::ops::extrude::{extrude, Profile};
use aurora::kernel::ops::subtract::subtract;
use aurora::kernel::ops::transform::transform_solid;
use aurora::kernel::tess::{RenderOrigin, TessCache};
use aurora::kernel::tol::Tolerance;
use aurora::kernel::topo::id::{FeatureId, NameRole, PersistentName};
use aurora::kernel::topo::{Curve, EdgeUse, Orientation, Surface, Topology};
use aurora::model::Document;
use aurora::persist::{encode, DocumentFile, DocumentId, Head, Timestamp};
use glam::{DAffine3, DMat3, DVec3};
use std::f64::consts::FRAC_PI_2;

/// One full "session": a slab with an opening subtracted, an arc-edged
/// circular segment, and a rotation of that segment — every byte-bearing
/// kernel path the shipped surface has (extrude, boolean, arc carrier,
/// similarity transform, tessellation, encode). Returns the `.aurora` bytes
/// and the concatenated mesh bytes of both solids.
fn one_replay() -> (Vec<u8>, Vec<u8>) {
    let tol = Tolerance::default();
    let mut topo = Topology::new();

    // A 9 m × 6 m × 0.3 m floor slab.
    let slab = extrude(
        &mut topo,
        &Profile::polygon(
            &[
                DVec3::new(0.0, 0.0, 0.0),
                DVec3::new(9.0, 0.0, 0.0),
                DVec3::new(9.0, 6.0, 0.0),
                DVec3::new(0.0, 6.0, 0.0),
            ],
            &[],
        ),
        DVec3::Z * 0.3,
        FeatureId::new(1),
        &tol,
    )
    .expect("a closed rectangle sweeps");

    // A stairwell opening, piercing the slab clear of every face band.
    let stairwell = extrude(
        &mut topo,
        &Profile::polygon(
            &[
                DVec3::new(3.0, 2.0, -0.1),
                DVec3::new(5.0, 2.0, -0.1),
                DVec3::new(5.0, 4.0, -0.1),
                DVec3::new(3.0, 4.0, -0.1),
            ],
            &[],
        ),
        DVec3::Z * 0.5,
        FeatureId::new(2),
        &tol,
    )
    .expect("a closed rectangle sweeps");
    let opened = subtract(&mut topo, slab, stairwell, FeatureId::new(3), &tol)
        .expect("a clean piercing subtract");

    // Encode HERE, on the line-only surface: `persist` deliberately reserves
    // the arc carrier both ways (`SaveError::ReservedCurve` /
    // `LoadError::ReservedCurve`), so a document carrying the segment below
    // cannot reach a file yet — the codec arm is part of the arc-unreserving
    // chain, and this test's scope note names it. The clone is the undo
    // ring's own snapshot shape. The head is fixed because the id and the
    // clock are the CALLER's: a replay hands in the recorded ones, so a live
    // save's timestamp is input, not nondeterminism.
    let file = DocumentFile::new(
        Head::new(
            DocumentId::from_bytes(*b"TOOL-447 replay!"),
            Timestamp::from_millis(1_755_475_200_000),
        ),
        Snapshot {
            document: Document::new(),
            topology: topo.clone(),
        },
    );
    let doc_bytes = encode(&file).expect("the line-only surface encodes");

    // The arc-edged circular segment `transform.rs`'s fixture pins: a
    // radius-2 quarter arc and its chord. Its every coordinate evaluates
    // through `pinned::sin_cos`/`atan2`.
    let name = PersistentName::new(FeatureId::new(4), NameRole::Body);
    let (from, to) = (DVec3::new(2.0, 0.0, 0.0), DVec3::new(0.0, 2.0, 0.0));
    let (a, b) = (topo.add_vertex(from, name), topo.add_vertex(to, name));
    let arc = Arc::new(DVec3::ZERO, 2.0, DVec3::X, DVec3::Z, (0.0, FRAC_PI_2), &tol)
        .expect("a valid quarter arc");
    let curved = topo
        .add_edge(a, b, Curve::Arc(arc), name)
        .expect("live vertices");
    let chord = topo
        .add_edge(b, a, Curve::Line(Line3::new(to, from)), name)
        .expect("live vertices");
    let boundary = topo
        .add_loop(vec![
            EdgeUse::new(curved, Orientation::Forward),
            EdgeUse::new(chord, Orientation::Forward),
        ])
        .expect("live edges");
    let surface = Surface::Plane(
        Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol).expect("independent axes"),
    );
    let face = topo
        .add_face(surface, Orientation::Forward, boundary, vec![], name)
        .expect("live loop");
    let shell = topo.add_shell(vec![face]).expect("live face");
    let segment = topo.add_solid(shell, vec![], name).expect("live shell");

    // Rotate the segment into place. The matrix is built from PINNED
    // components — `DAffine3::from_axis_angle` would reach libm inside glam,
    // which is exactly the divergence this contract exists to remove.
    let (sin, cos) = pinned::sin_cos(0.6);
    let rotation = DAffine3::from_mat3_translation(
        DMat3::from_cols(
            DVec3::new(cos, sin, 0.0),
            DVec3::new(-sin, cos, 0.0),
            DVec3::Z,
        ),
        DVec3::new(12.0, 3.5, 0.0),
    );
    let placed =
        transform_solid(&mut topo, segment, rotation, &tol).expect("a rotation is a similarity");

    // Display meshes for both solids, exact stride, origin at zero.
    let mut cache = TessCache::new(RenderOrigin::new(DVec3::ZERO).expect("a finite origin"));
    let mut mesh_bytes = Vec::new();
    for solid in [opened, placed] {
        let mesh = cache.mesh(&topo, solid, &tol).expect("tessellable");
        assert!(!mesh.is_empty(), "the fixture must exercise tessellation");
        for vertex in &mesh.vertices {
            for f in vertex
                .position
                .iter()
                .chain(vertex.normal.iter())
                .chain(vertex.color.iter())
            {
                mesh_bytes.extend_from_slice(&f.to_bits().to_le_bytes());
            }
        }
        for index in &mesh.indices {
            mesh_bytes.extend_from_slice(&index.to_le_bytes());
        }
    }

    (doc_bytes, mesh_bytes)
}

/// The whole session, twice, from nothing: every byte equal. This is the
/// replay half of the contract — geometry, arena ids, tessellation and the
/// container encode are all pure functions of the stream.
#[test]
fn the_same_stream_yields_the_same_bytes_twice() {
    let (doc_a, mesh_a) = one_replay();
    let (doc_b, mesh_b) = one_replay();
    assert!(doc_a.len() > 200, "the fixture must encode real content");
    assert!(mesh_a.len() > 1000, "the fixture must mesh real content");
    assert_eq!(doc_a, doc_b, "the .aurora bytes changed between replays");
    assert_eq!(mesh_a, mesh_b, "the mesh bytes changed between replays");
}

/// The cross-target anchor: the pinned kernels' outputs, as bits, for a
/// spread of inputs covering all four quadrants, both reduction paths and
/// the large-argument band. These constants were recorded from the pinned
/// implementations once; every conforming IEEE-754 target must reproduce
/// them exactly, because the kernels use only exactly-rounded operations.
/// A failure here is not "slightly off" — it means the target's arithmetic
/// or the kernels' evaluation order changed, and the replay contract with
/// it.
#[test]
fn the_pinned_kernels_hold_their_golden_bits() {
    let sin_cos_pins: &[(f64, u64, u64)] = &[
        (0.5, 0x3FDEAEE8744B05F0, 0x3FEC1528065B7D50),
        (-2.0, 0xBFED18F6EAD1B446, 0xBFDAA22657537205),
        (3.9, 0xBFE6022E2D1FB3CB, 0xBFE73AD66234C8EA),
        (10_000.25, 0xBFE1038700DF810C, 0xBFEB1A2C4DCED4A0),
        (-1_000_000.999, 0xBFE325A78F96F049, 0x3FE9A3BCBD16E47B),
        (1.5707953267948966, 0x3FEFFFFFFFFFEE68, 0x3EB0C6F7A0B46677),
    ];
    for &(t, sin_bits, cos_bits) in sin_cos_pins {
        let (sin, cos) = pinned::sin_cos(t);
        assert_eq!(
            sin.to_bits(),
            sin_bits,
            "sin({t}) bits moved: got {:#018X}",
            sin.to_bits()
        );
        assert_eq!(
            cos.to_bits(),
            cos_bits,
            "cos({t}) bits moved: got {:#018X}",
            cos.to_bits()
        );
    }
    let atan2_pins: &[(f64, f64, u64)] = &[
        (1.0, 2.0, 0x3FDDAC670561BB4F),
        (-3.0, 0.7, 0xBFF5770C39BA330A),
        (0.6, -0.9, 0x40046DC09EC29432),
        (-1.0e-3, -1.0e3, 0xC00921FACE0C7012),
        (7.0, 1.0e-7, 0x3FF921FB506E7826),
    ];
    for &(y, x, bits) in atan2_pins {
        let got = pinned::atan2(y, x);
        assert_eq!(
            got.to_bits(),
            bits,
            "atan2({y}, {x}) bits moved: got {:#018X}",
            got.to_bits()
        );
    }
    let hypot_pins: &[(f64, f64, u64)] = &[
        (3.0, 4.0, 0x4014000000000000),
        (1.0e-8, 2.0e-8, 0x3E580274F468E3CF),
        (6.0e5, -1.0, 0x41224F8000001BF6),
    ];
    for &(x, y, bits) in hypot_pins {
        let got = pinned::hypot(x, y);
        assert_eq!(
            got.to_bits(),
            bits,
            "hypot({x}, {y}) bits moved: got {:#018X}",
            got.to_bits()
        );
    }
}

/// Regenerates the golden tables above. Ignored in the ordinary run; kept in
/// the file so the constants' provenance is one `--ignored` invocation away,
/// never a scratch script.
#[test]
#[ignore = "generator for the golden tables; run with --ignored --nocapture"]
fn print_the_golden_tables() {
    for t in [
        0.5,
        -2.0,
        3.9,
        10_000.25,
        -1_000_000.999,
        1.5707953267948966,
    ] {
        let (s, c) = pinned::sin_cos(t);
        println!("({t:?}, {:#018X}, {:#018X}),", s.to_bits(), c.to_bits());
    }
    for (y, x) in [
        (1.0, 2.0),
        (-3.0, 0.7),
        (0.6, -0.9),
        (-1.0e-3, -1.0e3),
        (7.0, 1.0e-7),
    ] {
        println!("({y:?}, {x:?}, {:#018X}),", pinned::atan2(y, x).to_bits());
    }
    for (x, y) in [(3.0, 4.0), (1.0e-8, 2.0e-8), (6.0e5, -1.0)] {
        println!("({x:?}, {y:?}, {:#018X}),", pinned::hypot(x, y).to_bits());
    }
}
