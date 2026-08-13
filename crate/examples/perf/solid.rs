//! `perf-solid` — modelling-kernel throughput over the fixtures this repo
//! measures itself against: `tessellate_solid` on the standard shapes, and
//! `extrude` / `subtract` as an ops rate (task `TOOL-131`).
//!
//! ```text
//! cargo run --release --example perf-solid
//! ```
//!
//! | probe | what it answers |
//! | --- | --- |
//! | `tess/box` | a 4×4×3 box — the polygonal floor: 12 triangles |
//! | `tess/l-plan` | the L-plan prism `GATE` measured the kernel with — a footprint no bounding box describes |
//! | `tess/holed-prism` | a 4×4 prism with a 2×2 through hole — the triangulate-with-holes path |
//! | `ops/extrude` | plan + build of a closed profile sweep, per profile complexity |
//! | `ops/subtract` | cut a pocket out of a block, per tool complexity — the face-pair work made visible |
//!
//! The fixtures are the same shapes and dimensions as
//! `test_shapes::{box_solid, holed_prism}` and `extrude_crv.rs`'s `l_plan`,
//! but built here through `extrude` — `test_shapes` is `#[cfg(test)]`-gated
//! (examples do not see it), and `extrude` is the public door every real
//! caller uses anyway, which makes these numbers the ones a session feels.
//!
//! The ops probes build a fresh `Topology` per iteration **inside** the
//! measured span: an empty arena costs nanoseconds against the op, and the
//! alternative — one topology accumulating solids across iterations — would
//! charge the Nth call the memory and name-index pressure of the previous
//! N−1, which is a document-growth probe, not an ops probe.
//!
//! Every fixture is asserted before timing (triangle counts, closed-form
//! volumes): a probe measuring a broken fixture prints a confident wrong
//! number, which is worse than none.

// Standalone (`--example perf-solid`) this file is the crate root, so the
// `#[path]` module below IS `crate::bench`. Included into `perf-baseline`
// (TOOL-133) the driver is the root, its own `mod bench` is `crate::bench`,
// and this declaration sits unused at `crate::solid::bench`. Every reference
// below goes through the absolute `crate::bench::` path, so both compilations
// measure against the one `Row` type at the root — a sibling-relative
// `bench::Row` would name a second, distinct type under the driver that its
// `Vec<crate::bench::Row>` cannot hold. The `#[allow(dead_code)]` covers the
// driver compile, where only `probes()` is called and `main` is unreachable.
#[path = "bench.rs"]
#[allow(dead_code)]
mod bench;

use aurora::kernel::ops::extrude::{extrude, Profile};
use aurora::kernel::ops::subtract::subtract;
use aurora::kernel::tess::{tessellate_solid, RenderOrigin};
use aurora::kernel::tol::Tolerance;
use aurora::kernel::topo::id::FeatureId;
use aurora::kernel::topo::Topology;
use glam::DVec3;

/// The axis-aligned rectangle from `(0,0)` to `(w,d)` at height `z`, wound
/// counter-clockwise — the box and subtract-host footprint.
fn rectangle(w: f64, d: f64, z: f64) -> Vec<DVec3> {
    vec![
        DVec3::new(0.0, 0.0, z),
        DVec3::new(w, 0.0, z),
        DVec3::new(w, d, z),
        DVec3::new(0.0, d, z),
    ]
}

/// The L-plan footprint `GATE` measured the kernel with, at `z` — a 6×2 leg
/// plus a 2×3 leg, 18 m², a shape no bounding box describes.
fn l_plan(z: f64) -> Vec<DVec3> {
    [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 2.0),
        (2.0, 2.0),
        (2.0, 5.0),
        (0.0, 5.0),
    ]
    .into_iter()
    .map(|(x, y)| DVec3::new(x, y, z))
    .collect()
}

/// A `corners`-sided regular convex profile of `radius` around `(cx, cy)` at
/// height `z`: the ops probes' complexity dial. Convex and wound in order, so
/// the profile is valid at every count.
fn ngon(corners: usize, cx: f64, cy: f64, radius: f64, z: f64) -> Vec<DVec3> {
    (0..corners)
        .map(|i| {
            let t = std::f64::consts::TAU * i as f64 / corners as f64;
            DVec3::new(cx + radius * t.cos(), cy + radius * t.sin(), z)
        })
        .collect()
}

/// Tessellate `solid` once per call and return the triangle count — the
/// closure shape every `tess/*` row shares.
macro_rules! tess_probe {
    ($rows:ident, $name:literal, $scale:expr, $topo:ident, $solid:ident, $tol:ident) => {
        $rows.push(crate::bench::run(
            $name,
            $scale,
            None,
            Some("tri/s"),
            || {
                let mesh = tessellate_solid(&$topo, $solid, RenderOrigin::ZERO, &$tol)
                    .expect("tessellates");
                let triangles = mesh.triangle_count() as u64;
                std::hint::black_box(&mesh);
                triangles
            },
        ));
    };
}

/// Run every fixture and ops probe and return the rows — the driver's entry
/// point as much as `main`'s (see `heightfield.rs`'s `probes`).
pub fn probes() -> Vec<crate::bench::Row> {
    let tol = Tolerance::default();
    let mut rows = Vec::new();
    let mut feature = 0u32;
    let mut next_feature = || {
        feature += 1;
        FeatureId::new(feature)
    };

    // -- tessellate_solid over the standard fixtures ------------------------

    let mut topo = Topology::new();
    let solid = extrude(
        &mut topo,
        &Profile::polygon(&rectangle(4.0, 4.0, 0.0), &[]),
        DVec3::Z * 3.0,
        next_feature(),
        &tol,
    )
    .expect("a box sweeps");
    assert_eq!(topo.solid_volume(solid), Some(48.0));
    let mesh = tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol).expect("a box tessellates");
    assert_eq!(mesh.triangle_count(), 12);
    let scale = format!("4x4x3, {} tri", mesh.triangle_count());
    drop(mesh);
    tess_probe!(rows, "tess/box", scale, topo, solid, tol);

    let mut topo = Topology::new();
    let solid = extrude(
        &mut topo,
        &Profile::polygon(&l_plan(0.0), &[]),
        DVec3::Z * 3.0,
        next_feature(),
        &tol,
    )
    .expect("the L-plan sweeps");
    assert_eq!(topo.solid_volume(solid), Some(54.0));
    let mesh =
        tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol).expect("the L-plan tessellates");
    assert_eq!(mesh.triangle_count(), 20);
    let scale = format!("6-corner L, {} tri", mesh.triangle_count());
    drop(mesh);
    tess_probe!(rows, "tess/l-plan", scale, topo, solid, tol);

    let mut topo = Topology::new();
    let hole = rectangle(2.0, 2.0, 0.0)
        .into_iter()
        .map(|p| p + DVec3::new(1.0, 1.0, 0.0))
        .collect::<Vec<_>>();
    let solid = extrude(
        &mut topo,
        &Profile::polygon(&rectangle(4.0, 4.0, 0.0), &[&hole]),
        DVec3::Z * 2.0,
        next_feature(),
        &tol,
    )
    .expect("a holed prism sweeps");
    assert_eq!(topo.solid_volume(solid), Some(24.0));
    let mesh = tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol)
        .expect("the holed prism tessellates");
    assert!(mesh.triangle_count() > 16);
    let scale = format!("4x4 w/ 2x2 hole, {} tri", mesh.triangle_count());
    drop(mesh);
    tess_probe!(rows, "tess/holed-prism", scale, topo, solid, tol);

    // -- ops throughput ------------------------------------------------------

    for &corners in &[4usize, 16, 64] {
        let profile = ngon(corners, 0.0, 0.0, 2.0, 0.0);
        let mut feature = 0u32;
        let mut acc = 0.0f64;
        rows.push(crate::bench::run(
            "ops/extrude",
            format!("{corners}-corner prism"),
            None,
            Some("face/s"),
            || {
                let mut topo = Topology::new();
                feature += 1;
                let solid = extrude(
                    &mut topo,
                    &Profile::polygon(&profile, &[]),
                    DVec3::Z * 3.0,
                    FeatureId::new(feature),
                    &tol,
                )
                .expect("a convex ring sweeps");
                acc += topo.solid_volume(solid).expect("a solid");
                // An n-gon prism is n walls + 2 caps.
                (corners + 2) as u64
            },
        ));
        assert!(acc > 0.0);
    }

    // The host is a fixed 8×8×4 block; the tool is an n-corner pocket driven
    // through its top face from z = 3.5, well inside the footprint — the same
    // relative placement `subtract.rs`'s own documentation uses, so the cut
    // pierces exactly one face at every corner count.
    let host_profile = rectangle(8.0, 8.0, 0.0);
    for &corners in &[4usize, 8, 16] {
        let tool_profile = ngon(corners, 4.0, 4.0, 1.5, 3.5);
        let mut feature = 0u32;
        let mut acc = 0.0f64;
        rows.push(crate::bench::run(
            "ops/subtract",
            format!("8x8x4 block - {corners}-corner pocket"),
            None,
            Some("op/s"),
            || {
                let mut topo = Topology::new();
                feature += 1;
                let block = extrude(
                    &mut topo,
                    &Profile::polygon(&host_profile, &[]),
                    DVec3::Z * 4.0,
                    FeatureId::new(feature),
                    &tol,
                )
                .expect("the block sweeps");
                feature += 1;
                let tool = extrude(
                    &mut topo,
                    &Profile::polygon(&tool_profile, &[]),
                    DVec3::Z * 2.0,
                    FeatureId::new(feature),
                    &tol,
                )
                .expect("the tool sweeps");
                feature += 1;
                let result = subtract(&mut topo, block, tool, FeatureId::new(feature), &tol)
                    .expect("the pocket pierces the top");
                acc += topo.solid_volume(result).expect("a solid");
                1
            },
        ));
        // 256 less the pocket's half-metre of intersection; the geometric
        // assertions live in subtract.rs's own tests — here only that every
        // iteration really cut something.
        assert!(acc > 0.0 && acc.is_finite());
    }

    rows
}

#[allow(dead_code)] // only `probes()` runs under `perf-baseline`; this is the standalone entry
fn main() {
    crate::bench::report(&probes());
}
