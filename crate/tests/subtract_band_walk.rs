//! Band-edge walks across `subtract`'s graded refusals (`TOOL-445`).
//!
//! Three of [`SubtractError`]'s variants are **bands, not points**: they refuse
//! a configuration because a measured distance sits inside the tolerance's
//! `join` band, where the underlying question — which side holds material, does
//! this edge cross this face, is this vertex inside — has no answer.
//!
//! | Variant | The in-band question | Where it is measured |
//! | --- | --- | --- |
//! | `CoplanarFaces` | which side of two overlapping parallel faces holds material | `check_coplanar_except`, and `Eruption::detect`'s decided-overlap arm |
//! | `Indeterminate` | is this vertex inside the other solid | `classify` via `Body::holds` / `shell_contains_point` |
//! | `Grazing` | does this edge cross this face | `crossing_decided` via `Body::covers` / `ring_contains` |
//!
//! A graded refusal is only usable if it is **monotone in the geometry**: as a
//! fixture backs away from the boundary, the verdict must flip from refused to
//! accepted exactly once. A band that flickered — accepted at `join/4`, refused
//! at `join/2`, accepted at `join` — would make the diagnostic ("passes 0.2 mm
//! from the wall's face") a lie about what moving the window 0.2 mm buys.
//! `AGENTS.md` invariant 4 says tolerant comparison is not transitive, so this
//! is not free: each site measures its own distance in its own frame, and this
//! harness is what pins that all of them sit on the same side of the same edge.
//!
//! The pattern is `TOOL-303`'s dead-zone walk (offset.rs,
//! `a_result_segment_in_the_linear_join_dead_zone_is_refused_here_not_by_extrude`)
//! applied to the boolean: one fixture family per variant, a single scalar `d`
//! that is the fixture's whole distance-to-the-boundary, stepped across the
//! band edge in **power-of-two multiples of `join`** — `join * 2^k` for
//! `k in -4..=3`. Powers of two are exact binary scalings, so the ladder itself
//! adds no rounding; the floor `join/16 = 6.25e-7` stays above `linear = 1e-7`,
//! so exactly one band edge lies inside the walked range (below `linear` a
//! second family of degeneracies opens, which is `TOOL-303`'s own dead zone and
//! not this walk's).
//!
//! **The knife-edge step `d = join` is constrained only by monotonicity.** The
//! kernel compares a *computed* distance (`4 - fl(4 - join)`, a dot product in
//! a projected frame, …) against `join`, and that computation is an ulp either
//! side of exact; more, several sites measure the same fixture in different
//! frames (the wedge's graze is `d` at the pierce but `d·√1.25` where a host
//! edge crosses the slant plane), so the *first* site to decide moves across
//! the ladder. The walk therefore asserts the **shape** of the verdict
//! sequence — `refused+ accepted+`, exactly one flip — plus the definite steps:
//! every `d <= join/2` refuses with the family's own variant, every
//! `d >= 2*join` accepts. Which side the `d = join` step lands on is the
//! kernel's to decide, once.
//!
//! Beside the verdict, every step asserts the two contracts the refusal family
//! documents:
//!
//! - **a refusal builds nothing** ("nothing is built until everything is
//!   checked"): the operands' volumes and validity are unchanged after every
//!   refused call;
//! - **an acceptance is a sound solid with the closed-form volume**:
//!   `validate_solid` clean, and the volume matches the fixture's own
//!   arithmetic (stated at each fixture) to `1e-11` — three orders below the
//!   smallest material the walks remove (`4e-10 m^3`, the groove at
//!   `d = 2*join`) and two above f64 round-off at 64 m^3 scale.
//!
//! Payload conventions, pinned here so the next reader does not re-derive
//! them: `Grazing`/`CoplanarFaces` carry a distance that is **at most `join`**
//! (the enum's own contract) but *whose* distance depends on the site that
//! fired — `Eruption::detect`'s decided-overlap arm reports `0.0` (the overlap
//! decision, not the stray), and a host-edge graze is measured in the tool
//! face's frame, oblique to the fixture's `d`. The walks assert the band
//! contract, not a specific frame's number.

use aurora::kernel::ops::extrude::{extrude, Profile};
use aurora::kernel::ops::subtract::{subtract, SubtractError};
use aurora::kernel::tol::Tolerance;
use aurora::kernel::topo::id::FeatureId;
use aurora::kernel::topo::{validate_solid, SolidId, Topology};
use glam::DVec3;

/// The tolerance every walk runs under. The ladder is derived from its `join`,
/// so a retuned default moves the walk with it rather than invalidating it.
fn tol() -> Tolerance {
    Tolerance::default()
}

/// `join * 2^k` for `k in -4..=3`: four definite refusals, the knife edge,
/// three definite acceptances.
fn ladder(join: f64) -> Vec<f64> {
    (-4i32..=3).map(|k| join * f64::from(k).exp2()).collect()
}

/// Where a ladder step sits relative to the band edge — by the *ladder's own*
/// exact value, not the kernel's recomputation of it (see the header on the
/// knife edge).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Region {
    /// `d < join`: the verdict must be the family's refusal.
    InBand,
    /// `d == join` exactly: either verdict is legal; monotonicity pins it.
    Edge,
    /// `d > join`: the verdict must be acceptance.
    Clear,
}

fn region(d: f64, join: f64) -> Region {
    if d < join {
        Region::InBand
    } else if d > join {
        Region::Clear
    } else {
        Region::Edge
    }
}

/// An axis-aligned box built the way the application builds one — a rectangle
/// swept along `+Z` — so every fixture carries real `PersistentName`s
/// (`subtract`'s own test module does the same).
fn box_solid(topo: &mut Topology, min: DVec3, size: DVec3, feature: u32) -> SolidId {
    let corners = [
        min,
        min + DVec3::new(size.x, 0.0, 0.0),
        min + DVec3::new(size.x, size.y, 0.0),
        min + DVec3::new(0.0, size.y, 0.0),
    ];
    sweep(topo, &corners, DVec3::Z * size.z, feature)
}

/// A planar profile swept along `direction`.
fn sweep(topo: &mut Topology, corners: &[DVec3], direction: DVec3, feature: u32) -> SolidId {
    extrude(
        topo,
        &Profile::polygon(corners, &[]),
        direction,
        FeatureId::new(feature),
        &tol(),
    )
    .expect("a fixture profile sweeps")
}

/// The 4 m cube every walk subtracts from. Volume 64 m^3; top face at `z = 4`,
/// side faces at `x, y in {0, 4}`.
fn host_cube(topo: &mut Topology) -> SolidId {
    box_solid(topo, DVec3::ZERO, DVec3::splat(4.0), 1)
}

/// One step of one walk, everything the driver needs to judge it.
struct Step {
    d: f64,
    refused: bool,
}

/// Drive one fixture family across the ladder and assert the sequence shape.
///
/// `fixture` builds a fresh topology per step — an accepted subtract mints a
/// result solid, and reusing one arena across steps would let step `k`'s
/// leftovers shadow step `k+1`'s question. `check_refusal` receives only the
/// definitively in-band steps (`d <= join/2`); `expected_volume` only the
/// definitively clear ones (`d >= 2*join`).
fn walk<F, R, V>(family: &str, fixture: F, check_refusal: R, expected_volume: V)
where
    F: Fn(f64) -> (Topology, SolidId, SolidId),
    R: Fn(f64, &Topology, &SubtractError),
    V: Fn(f64) -> f64,
{
    let t = tol();
    let join = t.join();
    assert!(
        join / 16.0 > t.linear(),
        "the ladder floor must stay above the linear band, or the walk crosses \
         two edges at once: join {} linear {}",
        join,
        t.linear()
    );
    let mut steps: Vec<Step> = Vec::new();
    for d in ladder(join) {
        let (mut topo, host, tool) = fixture(d);
        let host_volume = topo.solid_volume(host).expect("the host has a volume");
        let tool_volume = topo.solid_volume(tool).expect("the tool has a volume");
        let result = subtract(&mut topo, host, tool, FeatureId::new(3), &t);
        match &result {
            Err(error) => {
                assert_ne!(
                    region(d, join),
                    Region::Clear,
                    "{family}: d = {d} = {} joins is clear of the band, yet it refused: {error:?}",
                    d / join
                );
                if region(d, join) == Region::InBand {
                    check_refusal(d, &topo, error);
                }
                // A refusal builds nothing: the operands are exactly as the
                // fixture made them. The volumes are recomputed from the same
                // unmutated arena, so bit-identical equality is the assertion.
                assert_eq!(
                    topo.solid_volume(host),
                    Some(host_volume),
                    "{family}: a refusal at d = {d} changed the host's volume"
                );
                assert_eq!(
                    topo.solid_volume(tool),
                    Some(tool_volume),
                    "{family}: a refusal at d = {d} changed the tool's volume"
                );
                assert!(
                    validate_solid(&topo, host, &t).is_empty()
                        && validate_solid(&topo, tool, &t).is_empty(),
                    "{family}: a refusal at d = {d} left an operand invalid"
                );
                // The diagnostic is user-facing prose; it must format.
                let _ = format!("{error}");
            }
            Ok(result) => {
                assert_ne!(
                    region(d, join),
                    Region::InBand,
                    "{family}: d = {d} = {} joins is inside the band, yet it was accepted",
                    d / join
                );
                let defects = validate_solid(&topo, *result, &t);
                assert!(
                    defects.is_empty(),
                    "{family}: the d = {d} result is not a valid solid: {defects:?}"
                );
                if region(d, join) == Region::Clear {
                    let volume = topo.solid_volume(*result).expect("a result volume");
                    let expected = expected_volume(d);
                    assert!(
                        (volume - expected).abs() <= 1e-11,
                        "{family}: d = {d} volume {volume} != closed form {expected} \
                         (difference {})",
                        volume - expected
                    );
                }
            }
        }
        steps.push(Step {
            d,
            refused: result.is_err(),
        });
    }

    // The sequence shape: refused at the deep end, accepted at the clear end,
    // and exactly one flip between them — monotone, wherever the knife-edge
    // step landed.
    assert!(
        steps.first().expect("a nonempty ladder").refused,
        "{family}: the deepest step must refuse — without it there is no band"
    );
    assert!(
        !steps.last().expect("a nonempty ladder").refused,
        "{family}: the clearest step must accept — without it there is no exit"
    );
    let flips = steps
        .windows(2)
        .filter(|pair| pair[0].refused != pair[1].refused)
        .count();
    assert_eq!(
        flips,
        1,
        "{family}: the verdict must flip exactly once across the band edge, \
         monotonically; walked {:?}",
        steps
            .iter()
            .map(|step| (step.d / join, step.refused))
            .collect::<Vec<_>>()
    );
}

/// `CoplanarFaces`: a 1 m tool box sunk `d` below the host's top plane — its
/// base face is parallel to the host's top face at separation `d`, overlapping
/// it in plan. In band that is the undecidable coplanar overlap; past it the
/// cut is an ordinary pocket.
///
/// Closed-form volume: the tool occupies `1 x 1 x d` of host material, so the
/// result is `64 - d`.
///
/// Payload: in band, `Eruption::detect` recognises the base/top pair before
/// `check_coplanar_except` measures it, and its decided-overlap arm reports
/// `distance: 0.0`; the walk asserts the variant and the band contract
/// (`distance <= join`), not which site fired.
#[test]
fn coplanar_faces_band_walk_flips_exactly_once() {
    let join = tol().join();
    walk(
        "CoplanarFaces",
        |d| {
            let mut topo = Topology::new();
            let host = host_cube(&mut topo);
            let tool = box_solid(
                &mut topo,
                DVec3::new(1.5, 1.5, 4.0 - d),
                DVec3::splat(1.0),
                2,
            );
            (topo, host, tool)
        },
        |_, _, error| match error {
            SubtractError::CoplanarFaces { distance, .. } => {
                assert!(
                    distance.is_finite() && *distance <= join,
                    "a coplanar distance must sit in the band: {distance}"
                );
            }
            other => panic!("expected CoplanarFaces inside the band, got {other:?}"),
        },
        |d| 64.0 - d,
    );
}

/// `Indeterminate`: a ridge prism whose apex edge dips `d` below the host's
/// top plane. No tool face is parallel to any host face, so the first band the
/// fixture meets is vertex containment: in band the two apex vertices are
/// within `join` of the host's boundary; past it they are decidedly inside and
/// the cut is a V-groove.
///
/// Closed-form volume: the slant faces rise `1 + d` over a half-width of `1`,
/// so at depth `d` the groove's half-width is `w = d / (1 + d)` and its
/// cross-section is the triangle `w * d`; swept 1 m along `X`, the result is
/// `64 - d^2 / (1 + d)`.
#[test]
fn vertex_indeterminate_band_walk_flips_exactly_once() {
    let join = tol().join();
    walk(
        "Indeterminate",
        |d| {
            let mut topo = Topology::new();
            let host = host_cube(&mut topo);
            let ridge = [
                DVec3::new(1.5, 2.0, 4.0 - d),
                DVec3::new(1.5, 3.0, 5.0),
                DVec3::new(1.5, 1.0, 5.0),
            ];
            let tool = sweep(&mut topo, &ridge, DVec3::X, 2);
            (topo, host, tool)
        },
        |d, topo, error| match error {
            SubtractError::Indeterminate { vertex } => {
                // The named vertex must be the one the fixture parked in the
                // band: an apex corner, `d` below the top plane.
                let point = topo
                    .vertex(*vertex)
                    .expect("the refused vertex resolves")
                    .point();
                assert!(
                    ((4.0 - point.z) - d).abs() <= 1e-12,
                    "the refused vertex sits at z = {}, not d = {d} below the top plane",
                    point.z
                );
                assert!(
                    (4.0 - point.z) <= join,
                    "the refused vertex is outside the band: {}",
                    4.0 - point.z
                );
            }
            other => panic!("expected Indeterminate inside the band, got {other:?}"),
        },
        |d| 64.0 - d * d / (1.0 + d),
    );
}

/// `Grazing`: a triangular prism driven through the whole host, its sharp
/// corner stopping `d` short of the host's `x = 4` side face. In band the
/// corner's contacts are undecidable — the pierce on the top face lands within
/// `join` of that face's ring, and a host edge's crossing of the slant planes
/// measures within `join` of the tool faces' rings; past the band the cut is a
/// clean triangular through-hole.
///
/// Closed-form volume: the profile is a triangle of base 1 and height
/// `1 - d`, swept through the host's full 4 m: the result is
/// `64 - 4 * (1 - d) / 2 = 62 + 2d`.
#[test]
fn grazing_band_walk_flips_exactly_once() {
    let join = tol().join();
    walk(
        "Grazing",
        |d| {
            let mut topo = Topology::new();
            let host = host_cube(&mut topo);
            let wedge = [
                DVec3::new(3.0, 1.5, -1.0),
                DVec3::new(4.0 - d, 2.0, -1.0),
                DVec3::new(3.0, 2.5, -1.0),
            ];
            let tool = sweep(&mut topo, &wedge, DVec3::Z * 6.0, 2);
            (topo, host, tool)
        },
        |_, _, error| match error {
            SubtractError::Grazing { distance, .. } => {
                assert!(
                    distance.is_finite() && *distance > 0.0 && *distance <= join,
                    "a graze distance must sit in the band, measured in the \
                     firing site's own frame: {distance}"
                );
            }
            other => panic!("expected Grazing inside the band, got {other:?}"),
        },
        |d| 62.0 + 2.0 * d,
    );
}
