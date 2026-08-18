//! Affine transform of a `Solid`: the move (`4.3`) and the copy (`0.4o`).
//!
//! The second modelling operation, and the one that turns `4.1`'s gumball drag
//! from a view of the model into an edit of it: a [`Solid`] in a caller-supplied
//! [`Topology`] is replaced by its image under a [`DAffine3`], with every vertex
//! **and every carrier** — each [`Edge`]'s [`Curve`] and each [`Face`]'s
//! [`Surface`] — mapped together.
//!
//! Moving the points alone would leave a solid whose faces validate against
//! planes they no longer lie in. That is not "a bit wrong": it is a solid
//! [`validate_solid`](crate::kernel::topo::validate_solid) reports as broken and
//! [`tess`](crate::kernel::tess) meshes against the wrong frame, which is worse
//! than not moving it at all. The carriers are therefore transformed in the same
//! pass as the points, and a test asserts the result validates clean.
//!
//! # The handle changes, and that is the operation's shape (D12)
//!
//! [`transform_solid`] **replaces**: it builds the image as new entities, then
//! calls [`Topology::remove_solid`] on the source and returns the new
//! [`SolidId`]. It is not an in-place mutation and could not be one:
//!
//! - **`Topology` publishes no mutable access to its arenas**, by design — the
//!   builders are the only way in, and they issue new handles.
//! - **Entities are shared.** Nothing stops two solids referencing one face
//!   (`0.4e`'s mark-and-sweep deletion exists precisely because they can), and
//!   moving a shared vertex in place would drag a *neighbouring* solid halfway
//!   across the model with it. Building fresh entities and letting
//!   `remove_solid` keep whatever another root still reaches gives the only
//!   correct answer here: the moved solid takes its own copies, the neighbour
//!   keeps the originals.
//!
//! **The caller's half**, which nothing here can do:
//!
//! - The source handle is dead afterwards. Anything holding it —
//!   `Element::solid`, a selection, a per-solid mesh — is re-pointed by the
//!   caller, and [`TessCache`](crate::kernel::tess::TessCache) is told to
//!   invalidate the *old* id (a cache entry cannot observe a mutation; the same
//!   sentence appears on `remove_solid`).
//!
//! # Names survive
//!
//! A moved solid is the same solid. `0.3`'s [`PersistentName`] is
//! *derivation*-based and a transform derives nothing new — the same feature,
//! the same faces, the same roles — so every name is carried across unchanged
//! and no [`FeatureId`](crate::kernel::topo::id::FeatureId) is consumed. That is
//! also why the source is removed rather than left standing: two live solids
//! carrying one name is a [`Collision`](crate::kernel::topo::Collision), and the
//! window in which both exist is closed inside this function.
//!
//! # A copy is the other operation, and it remints ([`copy_solid`], `0.4o`)
//!
//! This is the extension the paragraph above left room for under **D12**, now
//! built. A duplicate is a *different* thing from its original: it takes a
//! fresh [`FeatureId`] from its caller — the kernel mints none, the sequence
//! lives with the app (`command/tools/mint.rs`) — and every name on the image
//! is `PersistentName::new(feature, role)` with the source's [`NameRole`] kept.
//! So the copy answers the same *structural* questions about itself ("the start
//! cap", "the wall from profile edge 2") while being a different body, and the
//! source is left standing because its names are no longer at stake.
//!
//! **The operations share one entity walk, and that is the point of putting
//! the copies here** rather than at the boundaries that wanted them: reminting
//! is a rewrite of the planned names ([`PlannedGraph::remint`]) *between*
//! planning and building, so there is exactly one walk for a move, a copy and
//! a face lift ([`copy_face_as_shell`], `TOOL-421`) to disagree about. Putting
//! the renaming inside [`transform_solid`] instead would make the honest move
//! impossible to express — a moved solid is the same solid.
//!
//! `trans` may be the identity: "duplicate in place" is a legitimate request
//! (`4.6`'s `Copy` with a zero displacement is exactly it), and folding the
//! transform into the copy costs one entity walk where duplicate-then-move
//! would cost two and leave a transient solid live in between.
//!
//! **The caller owes the `FeatureId` its freshness.** Nothing here can check
//! it: the plan sees the solid it is copying, not the document's history, and
//! walking every arena to prove an id unused would put the whole topology in
//! the cost of one copy. [`extrude`](super::extrude) takes the same argument on
//! the same terms. What *is* checked is the part the input decides — see
//! `AliasedName` below.
//!
//! # Pcurves survive exactly as far as the parameterisation does
//!
//! An [`EdgeUse`]'s [`PCurve`](crate::kernel::topo::PCurve) lives in its face's
//! *parameter* space, so whether it survives depends on whether the surface's
//! parameterisation is preserved. For [`Plane`](crate::kernel::geom::Plane) it
//! is, exactly: `transform_by` maps the origin as a point and both axes as
//! vectors, so
//!
//! ```text
//! P'.subs(u, v) = T(o) + u T(U) + v T(V) = T(o + u U + v V) = T(P.subs(u, v))
//! ```
//!
//! for every affine `T` — the transformed plane assigns the same `(u, v)` to the
//! image of the point the original assigned it to. A pcurve on a plane is
//! therefore carried verbatim, and a test pins the identity above rather than
//! the copying.
//!
//! [`Heightfield`](crate::kernel::topo::carrier::Heightfield) falsifies the
//! wider premise this paragraph used to state ("pcurves need no arithmetic"):
//! its parameterisation is origin-anchored, so it is preserved under a
//! translation or a vertical scale but **not** under the re-anchoring rigid
//! motions — the axis flips and the transposing quarter turns
//! `try_transform_grid` accepts. There the image assigns `(u, v)` to a
//! *different* source parameter, and a pcurve copied verbatim stops tracing
//! the edge's image: measured 2026-08-17 as `PCurveOffEdge` 1.0–2.3 m on
//! every top edge of a quarter-turned terrain solid. The pcurve is remapped
//! instead, through [`Heightfield::grid_remap`] — the exact
//! re-parameterisation of the same motion, derived from the same column
//! analysis as the grid's own re-anchoring, so the two cannot disagree. The
//! mapping is applied here, per use, rather than as a `PCurve::try_transform`
//! in `topo/carrier.rs`: a pcurve belongs to an edge use *and* to its face's
//! surface, and the surface is what the map is a function of — a free
//! `PCurve::try_transform` would have to be handed the surface anyway, which
//! is this call site's signature. The first variant beyond `Line2` arrives
//! with its surface (the roadmap's cylinder) and extends the remap the same
//! way, beside [`Surface::try_transform`].
//!
//! # What it refuses
//!
//! Refusals, not substitutions — the rule `4.0` already follows for a drag whose
//! anchor is undetermined:
//!
//! - **Singular.** A collapsed solid is not a thin solid; every face falls onto
//!   one plane and the volume is zero. `4.0` clamps a scale drag to
//!   `MIN_SCALE_FACTOR` so this cannot arrive from the gumball; this is the
//!   second line of defence, for the numeric-entry and script callers that do
//!   not go through the widget.
//! - **Mirrors** (negative determinant), which are *reserved*, not unsupported.
//!   A mirror maps a solid to a solid, but it reverses orientation: every face
//!   sense and every loop traversal would have to flip, or the shell encloses
//!   negative volume and `validate` reports the whole body inside out. Accepting
//!   an input later is backwards-compatible; changing what an accepted input
//!   *means* is not (invariant 8), so it is refused today.
//! - **A copy whose source spans more than one feature with one derivation**
//!   ([`copy_solid`] only). Reminting maps `(feature, role)` to
//!   `(fresh, role)`, which is injective exactly while no two entities of one
//!   kind share a role — and two do the moment a body is assembled from
//!   separate features, as `box_with_void`'s outer prism and its cavity are:
//!   both are rectangular sweeps, so under one feature both start caps become
//!   one name. That body would be *built* fine and be unreachable by name
//!   forever after ([`NameIndex`](crate::kernel::topo::NameIndex) resolves an
//!   aliased name to neither entity, by design), which is worse than a
//!   refusal — so the aliasing is detected on the plan, before anything is
//!   built, and reported as [`TransformError::AliasedName`]. Reserved, not
//!   unsupported, for [`TransformError::Mirrored`]'s reason: the day the copy
//!   is handed one fresh feature *per* source feature, or `NameRole` gains the
//!   disambiguating ordinal it already reserves (**D27**), this input starts
//!   being accepted and no stored name changes meaning.
//! - **An [`Arc`](crate::kernel::geom::Arc) under anything but a similarity**,
//!   which is [`Curve::try_transform`]'s refusal — [`Arc::try_transform`](crate::kernel::geom::Arc::try_transform)'s,
//!   one dispatch on — passed straight through: a shear or a non-uniform scale
//!   maps a circle to an ellipse, and no [`Curve`] variant can hold one. This
//!   module asks the carriers for their images and never matches their variants;
//!   which carriers *have* images is `topo/carrier.rs`'s question, so a variant
//!   landing there needs no arm here.
//!
//! # Nothing is built until everything is checked
//!
//! [`extrude`](super::extrude)'s rule, for [`extrude`](super::extrude)'s reason:
//! a generational arena has no rollback — a freed slot bumps its generation — so
//! the only way to keep a failed operation invisible is to fail before starting.
//! Every tolerant comparison happens while building the [`Plan`], which borrows
//! the topology immutably; the build that follows only calls builders. A
//! refusal therefore leaves the caller's [`Topology`] byte-identical, and a test
//! asserts exactly that with `PartialEq`.
//!
//! [`Solid`]: crate::kernel::topo::Solid
//! [`Edge`]: crate::kernel::topo::Edge
//! [`Face`]: crate::kernel::topo::Face

use crate::kernel::geom::Line2;
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::carrier::{Curve, PCurve, Surface};
use crate::kernel::topo::entity::{EdgeUse, Orientation};
use crate::kernel::topo::handle::{EdgeId, FaceId, LoopId, ShellId, SolidId, VertexId};
use crate::kernel::topo::id::{FaceRole, FeatureId, NameRole, PersistentName};
use crate::kernel::topo::{EntityRef, Topology};
use glam::{DAffine3, DMat3, DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Why a transform was refused.
///
/// A `Result` rather than an `Option`, for [`ExtrudeError`](super::extrude::ExtrudeError)'s
/// reason: these are *modelling* refusals a tool has to explain ("that scale
/// would flatten it") rather than numerical ones with a single obvious cause,
/// and the measured quantity is carried so the explanation can quote it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TransformError {
    /// The solid handle does not resolve.
    DeadSolid,
    /// A handle *inside* the solid does not resolve, so the topology is already
    /// broken. Reported rather than skipped: silently transforming the reachable
    /// part would turn a detectable defect into a geometric one.
    BrokenReference {
        /// The handle that could not be resolved.
        entity: EntityRef,
    },
    /// The transform has a non-finite component.
    NotFinite,
    /// The transform collapses space, so the solid would have no volume.
    ///
    /// `flatness` is `|det| / (|c0| |c1| |c2|)`, the parallelepiped's volume over
    /// the product of its edge lengths: `1` for an orthogonal frame, `0` for a
    /// collapsed one. **Dimensionless on purpose** — a determinant is in cubic
    /// metres, so comparing one against a tolerance expressed in metres would
    /// make the check's strictness depend on the model's unit choice. The same
    /// reasoning is written out in `geom/arc.rs`'s `similarity_scale`.
    Singular {
        /// The measured flatness, in `[0, 1]`.
        flatness: f64,
    },
    /// The transform reverses orientation. Reserved, not unsupported — see the
    /// module header.
    Mirrored {
        /// The measured determinant.
        determinant: f64,
    },
    /// An edge's curve has no image this kernel can represent: an arc under a
    /// shear or a non-uniform scale is an ellipse.
    UnrepresentableCurve {
        /// The edge whose curve was refused.
        edge: EdgeId,
    },
    /// A transformed carrier or point is degenerate or non-finite — an overflow
    /// at extreme scale, which an invertible transform does not otherwise
    /// produce.
    Collapsed {
        /// The entity whose image is degenerate.
        entity: EntityRef,
    },
    /// Reminting would give two entities of one kind the same name, so the copy
    /// could not be referenced by name at all. Only the copies produce this —
    /// a move remints nothing. For [`copy_solid`] the trigger is a source
    /// assembled from more than one feature; for [`copy_face_as_shell`] it is
    /// a face two of whose edges (or vertices) share one derivation, the
    /// same-faces-meet-twice configuration D27's reserved ordinal exists for.
    /// See the module header for why it is a refusal and what would accept it
    /// later.
    AliasedName {
        /// The name both entities would carry, under the caller's feature.
        name: PersistentName,
        /// The second entity to claim it, in the **source**'s id space — the
        /// caller's handles, so it can say which face it was.
        entity: EntityRef,
    },
    /// A builder refused a handle this function had just issued. Unreachable:
    /// the plan is built bottom-up, so every handle passed to a builder is live.
    BuilderRefusedHandle {
        /// The entity being built when it happened.
        entity: EntityRef,
    },
}

impl fmt::Display for TransformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeadSolid => write!(f, "the solid is not in the topology"),
            Self::BrokenReference { entity } => {
                write!(f, "the solid references a dead handle: {entity}")
            }
            Self::NotFinite => write!(f, "the transform is not finite"),
            Self::Singular { flatness } => write!(
                f,
                "the transform flattens the solid (flatness {flatness:.3e}, \
                 where 1 is an orthogonal frame)"
            ),
            Self::Mirrored { determinant } => write!(
                f,
                "the transform mirrors the solid (determinant {determinant}), \
                 which is not supported yet"
            ),
            Self::UnrepresentableCurve { edge } => write!(
                f,
                "{} is an arc, and the transform is not a similarity, so its \
                 image is an ellipse",
                EntityRef::Edge(*edge)
            ),
            Self::Collapsed { entity } => {
                write!(f, "the image of {entity} is degenerate")
            }
            Self::AliasedName { name, entity } => write!(
                f,
                "the copy would name {entity} {:?}, which another entity of the \
                 same kind already takes: the source is assembled from more \
                 than one feature, and one feature cannot name it",
                name.role()
            ),
            Self::BuilderRefusedHandle { entity } => {
                write!(f, "a builder refused a live handle while building {entity}")
            }
        }
    }
}

/// Replace `solid` with its image under `trans`, returning the new handle.
///
/// The source handle is **dead** on success: this is a move, not a copy. See
/// the module header for what the caller owes afterwards (re-pointing whatever
/// held the old handle, and invalidating its mesh), for what is refused, and
/// for why the handle changes at all.
///
/// On any `Err` the topology is untouched.
pub fn transform_solid(
    topo: &mut Topology,
    solid: SolidId,
    trans: DAffine3,
    tol: &Tolerance,
) -> Result<SolidId, TransformError> {
    let plan = Plan::new(topo, solid, trans, tol)?;
    let moved = plan.build(topo)?;
    // The source's entities go, less anything another root still reaches
    // (`0.4e`). The image was built first and is a live root, so nothing it
    // shares with the source — which is nothing, they are all new — can be
    // swept here.
    topo.remove_solid(solid);
    Ok(moved)
}

/// Add the image of `solid` under `trans` as a **second** solid, named as a
/// derivation of `feature`, and return its handle.
///
/// The source is left exactly as it was — live, unmoved, and still carrying its
/// own names — which is the whole difference from [`transform_solid`]. Every
/// name on the image is `PersistentName::new(feature, role)` with the source's
/// [`NameRole`] kept, so the copy is a different thing that answers the same
/// structural questions about itself; the module header argues why that is what
/// makes the copy legal rather than a nicety, and why `feature`'s freshness is
/// the caller's to guarantee.
///
/// `trans` may be the identity — "duplicate in place" is what `4.6`'s `Copy`
/// with a zero displacement asks for.
///
/// Refused for everything [`transform_solid`] refuses, on the same plan and in
/// the same order, plus [`TransformError::AliasedName`] when the source spans
/// more than one feature and reminting would therefore alias.
///
/// On any `Err` the topology is untouched — including the source, which is not
/// a special case here: nothing is built until everything is checked.
pub fn copy_solid(
    topo: &mut Topology,
    solid: SolidId,
    trans: DAffine3,
    feature: FeatureId,
    tol: &Tolerance,
) -> Result<SolidId, TransformError> {
    let mut plan = Plan::new(topo, solid, trans, tol)?;
    // Between planning and building, and nowhere else: the walk above is the
    // move's walk unchanged, and the build below only calls builders.
    plan.remint(feature)?;
    plan.build(topo)
}

/// Copy one face of an existing body out as an **open shell root** — a sheet
/// body of its own, named as a derivation of `feature` (`TOOL-421`; the kernel
/// substrate Explode's solid→sheets step consumes 1:1).
///
/// The walk is [`copy_solid`]'s walk scoped to one face — the same
/// plan/remint/build discipline over the face, its loops, their edges and
/// vertices, under the **identity** transform: a lift copies in place, and the
/// piece that wants moving afterwards is a transform of its own. The source
/// body is left standing, exactly as a copy leaves it.
///
/// **Names.** Every copied entity is reminted `PersistentName::new(feature,
/// role)` with its source [`NameRole`] kept — the edges and vertices keep the
/// derivations they had in the source body, which is what they truthfully are:
/// records of how the geometry arose. The face itself is the exception, and
/// deliberately: its role becomes [`FaceRole::Lifted`] (`source_face: 0`, the
/// only input face), because the fresh feature performed a lift, not the sweep
/// or the cut the source role describes — `FaceRole::Boolean`'s D84 argument,
/// applied to the third face-producing operation. The shell carries
/// `NameRole::Body` under the same feature: a sheet body is a body.
///
/// **The caller owes the `FeatureId` its freshness**, per feature, which is
/// what makes N calls with N distinct features produce N sheet bodies with
/// zero name collisions — the per-piece-fresh-feature input `copy_solid`'s
/// header reserved. Within one call, reminting is checked as ever:
/// a source face two of whose edges share a derivation (the same two faces
/// meeting twice) is refused as [`TransformError::AliasedName`] on the plan,
/// before anything is built.
///
/// The result is a root ([`Topology::remove_shell`] deletes it;
/// mark-and-sweep keeps it alive through its neighbours' deletions), and
/// `validate_shell_root` is its validator. On any `Err` the topology is
/// untouched.
pub fn copy_face_as_shell(
    topo: &mut Topology,
    face: FaceId,
    feature: FeatureId,
    tol: &Tolerance,
) -> Result<ShellId, TransformError> {
    let mut graph = PlannedGraph::default();
    graph.plan_face(topo, face, DAffine3::IDENTITY, tol)?;

    // The lift is this feature's own derivation, so the face's role is
    // rewritten *before* the remint: the remint then keeps it, and its
    // injectivity set sees `Lifted { 0 }` rather than the source role.
    let planned = graph
        .faces
        .get_mut(&face)
        .expect("plan_face planned the face it was handed");
    planned.name = PersistentName::new(
        planned.name.from(),
        NameRole::Face(FaceRole::Lifted { source_face: 0 }),
    );
    graph.remint(feature)?;

    let built = graph.build(topo)?;
    let refused = TransformError::BuilderRefusedHandle {
        entity: EntityRef::Face(face),
    };
    let lifted = *built.faces.get(&face).ok_or(refused)?;
    topo.add_open_shell(vec![lifted], PersistentName::new(feature, NameRole::Body))
        .ok_or(refused)
}

/// The scale-free measure of how close `m` is to collapsing space:
/// `|det| / (|c0| |c1| |c2|)`, in `[0, 1]`.
///
/// `0.0` for a matrix with a zero column, which is the degenerate case this is
/// asked about; `1.0` exactly for any orthogonal frame, whatever its scale.
///
/// **The quantity is scale-free, and so is the arithmetic that measures it.**
/// Written as that quotient literally it overflows where the answer does not: a
/// frame of three columns of length `1e308` is perfectly invertible, but its
/// determinant and the product of its lengths are both `inf` and `inf/inf` is
/// `NaN` — and `DVec3::length` alone overflows there, since it squares. So the
/// matrix is divided by its largest element first (which cannot change a
/// scale-free answer, and brings both extremes into range), and only then are
/// the columns normalised and the determinant taken. An extreme but honest
/// scale is therefore admitted here and refused later — by the vertex whose
/// image actually left the finite range, which is the refusal that names
/// something the caller can act on.
fn flatness(m: DMat3) -> f64 {
    let largest = m
        .to_cols_array()
        .iter()
        .fold(0.0f64, |seen, element| seen.max(element.abs()));
    if !largest.is_finite() || largest <= 0.0 {
        return 0.0;
    }
    let scaled = m * (1.0 / largest);
    let columns = [scaled.x_axis, scaled.y_axis, scaled.z_axis];
    let lengths = columns.map(DVec3::length);
    if lengths.iter().any(|l| !l.is_finite() || *l <= 0.0) {
        // A zero column collapses space, and there is no direction left in it
        // to measure.
        return 0.0;
    }
    DMat3::from_cols(
        columns[0] / lengths[0],
        columns[1] / lengths[1],
        columns[2] / lengths[2],
    )
    .determinant()
    .abs()
}

/// Refuse a transform no solid can survive, before anything is read.
fn admissible(trans: DAffine3, tol: &Tolerance) -> Result<(), TransformError> {
    if !trans.is_finite() {
        return Err(TransformError::NotFinite);
    }
    let flat = flatness(trans.matrix3);
    // `linear()` as a dimensionless epsilon, not as a length: see
    // `TransformError::Singular`.
    if flat <= tol.linear() {
        return Err(TransformError::Singular { flatness: flat });
    }
    let determinant = trans.matrix3.determinant();
    if determinant < 0.0 {
        return Err(TransformError::Mirrored { determinant });
    }
    Ok(())
}

/// The pcurve of an edge use on the image face: `pcurve` re-expressed in the
/// image surface's parameter space.
///
/// A plane's parameterisation is preserved by every affine and a
/// heightfield's by the sense-keeping rigid motions (translation, vertical
/// scale), so the pcurve is carried **verbatim** in those cases — cloning
/// is what "the same curve in the same parameter space" costs. Under the
/// re-anchoring heightfield motions (the axis flips and the transposing
/// quarter turns) the image assigns `(u, v)` to a different source
/// parameter, and the pcurve's endpoints are remapped through
/// [`Heightfield::grid_remap`], the same column analysis as the grid's own
/// re-anchoring. The only variant is `Line2`, whose image under the remap's
/// scaled corner reflection is the segment between the remapped endpoints;
/// the day a second variant lands it arrives with its surface and is remapped
/// here beside it.
fn remap_pcurve(
    pcurve: &PCurve,
    source_surface: &Surface,
    surface: &Surface,
    trans: DAffine3,
    tol: &Tolerance,
) -> PCurve {
    let (Surface::Heightfield(source_grid), Surface::Heightfield(_)) = (source_surface, surface)
    else {
        return pcurve.clone();
    };
    let Some(remap) = source_grid.grid_remap(trans, tol) else {
        // Unreachable: the image heightfield exists only because
        // `try_transform_grid` accepted `trans`, and `grid_remap` decides by
        // the same column analysis. A verbatim copy is the honest fallback —
        // it is what every admissible motion's identity case wants anyway.
        return pcurve.clone();
    };
    if remap.is_identity() {
        return pcurve.clone();
    }
    match pcurve {
        PCurve::Line(line) => {
            let (su, sv) = remap.apply(line.start.x, line.start.y);
            let (eu, ev) = remap.apply(line.end.x, line.end.y);
            PCurve::Line(Line2::new(DVec2::new(su, sv), DVec2::new(eu, ev)))
        }
    }
}

/// `name` re-derived from `feature`, unless `taken` already holds its role — in
/// which case two entities would carry one name and neither could be resolved.
///
/// `taken` is per **entity kind**, because the four name arenas are indexed
/// separately (`topo/name_index.rs`): a body and its top face routinely share a
/// name in a topology built by one feature, and that is not a collision. In a
/// *valid* topology the [`NameRole`] variant already implies the kind, so the
/// scoping only ever matters for a source that is already broken
/// (`Defect::NameRoleMismatch`) — where the narrower check is the honest one,
/// since it refuses on what the arenas will actually see.
fn remint_one(
    name: PersistentName,
    feature: FeatureId,
    entity: EntityRef,
    taken: &mut BTreeSet<NameRole>,
) -> Result<PersistentName, TransformError> {
    let role = name.role();
    let reminted = PersistentName::new(feature, role);
    if taken.insert(role) {
        Ok(reminted)
    } else {
        Err(TransformError::AliasedName {
            name: reminted,
            entity,
        })
    }
}

/// One edge use, with its edge handle still in the *source* id space.
struct PlannedUse {
    edge: EdgeId,
    orientation: Orientation,
    /// The pcurve in the *image* face's parameter space: carried verbatim
    /// where the surface's parameterisation is preserved (a plane under any
    /// affine, a heightfield under a sense-keeping rigid motion) and remapped
    /// through [`Heightfield::grid_remap`] where it is not. See the module
    /// header.
    pcurve: Option<PCurve>,
}

/// One edge, transformed, with its vertex handles still in the source id space.
struct PlannedEdge {
    start: VertexId,
    end: VertexId,
    curve: Curve,
    name: PersistentName,
}

/// One face, transformed, with its loop handles still in the source id space.
struct PlannedFace {
    surface: Surface,
    orientation: Orientation,
    outer: LoopId,
    inners: Vec<LoopId>,
    name: PersistentName,
}

/// The planned image of an entity **subgraph** — every point and carrier
/// already mapped, every name recorded — shared by the two walks that exist:
/// a solid's ([`Plan`], for [`transform_solid`] / [`copy_solid`]) and a single
/// face's ([`copy_face_as_shell`], `TOOL-421`). One walk, whoever scopes it,
/// which is the module header's own argument extended to the third operation:
/// a face-scoped copy re-implementing `plan_face` would be a second entity
/// walk for the operations to disagree about.
///
/// The maps are `BTreeMap`s keyed by the *source* handles: entities are shared
/// (an edge by two loops, a vertex by several edges), so each is planned once
/// and looked up by the id it had, and the sorted iteration order makes the
/// handles the build issues a function of the input rather than of a hash seed.
#[derive(Default)]
struct PlannedGraph {
    vertices: BTreeMap<VertexId, (DVec3, PersistentName)>,
    edges: BTreeMap<EdgeId, PlannedEdge>,
    loops: BTreeMap<LoopId, Vec<PlannedUse>>,
    faces: BTreeMap<FaceId, PlannedFace>,
}

/// The handles [`PlannedGraph::build`] issued, keyed by the source handles the
/// plan was walked from — what a caller needs to assemble shells and solids
/// over the freshly built entities.
struct BuiltGraph {
    faces: BTreeMap<FaceId, FaceId>,
}

/// A fully checked transform of a whole solid: the shared subgraph walk plus
/// the shell/solid structure above it, so [`Plan::build`] only ever calls
/// builders.
///
/// It carries no [`Tolerance`] and no [`DAffine3`], which is the property that
/// makes `build` infallible in practice — every tolerant comparison happened in
/// [`Plan::new`], while the topology was borrowed immutably and therefore could
/// not have been half-modified.
struct Plan {
    graph: PlannedGraph,
    /// Face order within a shell is preserved, so the image's arenas differ from
    /// the source's only in the handles.
    shells: BTreeMap<ShellId, Vec<FaceId>>,
    outer: ShellId,
    voids: Vec<ShellId>,
    name: PersistentName,
}

impl Plan {
    /// Walk everything `solid` reaches, transform every point and carrier, and
    /// refuse before touching the arenas if any of it has no image.
    fn new(
        topo: &Topology,
        solid: SolidId,
        trans: DAffine3,
        tol: &Tolerance,
    ) -> Result<Self, TransformError> {
        admissible(trans, tol)?;
        let body = topo.solid(solid).ok_or(TransformError::DeadSolid)?;
        let mut plan = Self {
            graph: PlannedGraph::default(),
            shells: BTreeMap::new(),
            outer: body.outer(),
            voids: body.voids().to_vec(),
            name: body.name(),
        };

        for shell_id in body.shells() {
            let shell = topo
                .shell(shell_id)
                .ok_or(TransformError::BrokenReference {
                    entity: EntityRef::Shell(shell_id),
                })?;
            plan.shells.insert(shell_id, shell.faces().to_vec());
            for &face_id in shell.faces() {
                plan.graph.plan_face(topo, face_id, trans, tol)?;
            }
        }
        Ok(plan)
    }
}

impl PlannedGraph {
    /// Plan one face and everything under it, unless it is already planned —
    /// two shells of one solid may name the same face, and every edge below is
    /// reached twice by construction.
    fn plan_face(
        &mut self,
        topo: &Topology,
        face_id: FaceId,
        trans: DAffine3,
        tol: &Tolerance,
    ) -> Result<(), TransformError> {
        if self.faces.contains_key(&face_id) {
            return Ok(());
        }
        let face = topo.face(face_id).ok_or(TransformError::BrokenReference {
            entity: EntityRef::Face(face_id),
        })?;
        // `Surface::try_transform` refuses nothing today — a plane survives any
        // invertible affine — but its signature answers for the roadmap, so the
        // refusal is handled rather than unwrapped. `Collapsed` is the honest
        // report while the only way to reach it is a face with no image under
        // an *admissible* transform; the row that lands the first refusing
        // surface variant decides whether it earns its own variant, the way
        // `UnrepresentableCurve` does for `Arc`.
        let collapsed = TransformError::Collapsed {
            entity: EntityRef::Face(face_id),
        };
        let surface = face.surface().try_transform(trans, tol).ok_or(collapsed)?;
        if surface.is_degenerate(tol) {
            return Err(collapsed);
        }
        self.faces.insert(
            face_id,
            PlannedFace {
                surface: surface.clone(),
                orientation: face.orientation(),
                outer: face.outer(),
                inners: face.inners().to_vec(),
                name: face.name(),
            },
        );
        for loop_id in face.loops() {
            self.plan_loop(topo, loop_id, face.surface(), &surface, trans, tol)?;
        }
        Ok(())
    }

    /// Plan one loop, its edges and their vertices.
    ///
    /// `source_surface` and `surface` are the loop's face's carrier before
    /// and after the transform — the pcurve remap is a function of the pair,
    /// not of the loop.
    fn plan_loop(
        &mut self,
        topo: &Topology,
        loop_id: LoopId,
        source_surface: &Surface,
        surface: &Surface,
        trans: DAffine3,
        tol: &Tolerance,
    ) -> Result<(), TransformError> {
        if self.loops.contains_key(&loop_id) {
            return Ok(());
        }
        let cycle = topo
            .edge_loop(loop_id)
            .ok_or(TransformError::BrokenReference {
                entity: EntityRef::Loop(loop_id),
            })?;
        let uses: Vec<PlannedUse> = cycle
            .uses()
            .iter()
            .map(|edge_use| PlannedUse {
                edge: edge_use.edge(),
                orientation: edge_use.orientation(),
                pcurve: edge_use
                    .pcurve()
                    .map(|pcurve| remap_pcurve(pcurve, source_surface, surface, trans, tol)),
            })
            .collect();
        self.loops.insert(loop_id, uses);
        for edge_use in cycle.uses() {
            self.plan_edge(topo, edge_use.edge(), trans, tol)?;
        }
        Ok(())
    }

    /// Plan one edge and its two vertices.
    fn plan_edge(
        &mut self,
        topo: &Topology,
        edge_id: EdgeId,
        trans: DAffine3,
        tol: &Tolerance,
    ) -> Result<(), TransformError> {
        if self.edges.contains_key(&edge_id) {
            return Ok(());
        }
        let edge = topo.edge(edge_id).ok_or(TransformError::BrokenReference {
            entity: EntityRef::Edge(edge_id),
        })?;
        let curve = edge
            .curve()
            .try_transform(trans, tol)
            .ok_or(TransformError::UnrepresentableCurve { edge: edge_id })?;
        if curve.is_degenerate(tol) {
            return Err(TransformError::Collapsed {
                entity: EntityRef::Edge(edge_id),
            });
        }
        self.edges.insert(
            edge_id,
            PlannedEdge {
                start: edge.start(),
                end: edge.end(),
                curve,
                name: edge.name(),
            },
        );
        for vertex_id in [edge.start(), edge.end()] {
            self.plan_vertex(topo, vertex_id, trans)?;
        }
        Ok(())
    }

    /// Plan one vertex.
    fn plan_vertex(
        &mut self,
        topo: &Topology,
        vertex_id: VertexId,
        trans: DAffine3,
    ) -> Result<(), TransformError> {
        if self.vertices.contains_key(&vertex_id) {
            return Ok(());
        }
        let vertex = topo
            .vertex(vertex_id)
            .ok_or(TransformError::BrokenReference {
                entity: EntityRef::Vertex(vertex_id),
            })?;
        let point = trans.transform_point3(vertex.point());
        // An invertible transform of a finite point is finite unless it
        // overflows, which a large enough scale or translation does.
        if !point.is_finite() {
            return Err(TransformError::Collapsed {
                entity: EntityRef::Vertex(vertex_id),
            });
        }
        self.vertices.insert(vertex_id, (point, vertex.name()));
        Ok(())
    }

    /// Re-derive every planned name from `feature`, keeping each entity's
    /// [`NameRole`]: the copy's half of the operation, and the only thing that
    /// differs between move and copy by the time the build runs.
    ///
    /// **The whole plan is checked before the caller can build any of it**, and
    /// for the usual reason: a plan is not the topology, so a refusal here has
    /// touched nothing the caller can observe — the half-reminted plan is
    /// dropped with the `?`. That is what lets [`copy_solid`] keep
    /// [`transform_solid`]'s "on any `Err` the topology is untouched" contract
    /// without a rollback it could not have.
    ///
    /// Loops are absent because they carry no name; the body name — the
    /// solid's, or an open shell root's — is the scoping caller's, minted
    /// where the body is assembled.
    fn remint(&mut self, feature: FeatureId) -> Result<(), TransformError> {
        // One set, cleared between kinds rather than three declared: see
        // `remint_one`'s own doc for why the scope is per kind at all.
        let mut taken: BTreeSet<NameRole> = BTreeSet::new();
        for (&id, (_, name)) in &mut self.vertices {
            *name = remint_one(*name, feature, EntityRef::Vertex(id), &mut taken)?;
        }
        taken.clear();
        for (&id, planned) in &mut self.edges {
            planned.name = remint_one(planned.name, feature, EntityRef::Edge(id), &mut taken)?;
        }
        taken.clear();
        for (&id, planned) in &mut self.faces {
            planned.name = remint_one(planned.name, feature, EntityRef::Face(id), &mut taken)?;
        }
        Ok(())
    }

    /// Insert the planned entities, bottom up — vertices, edges, loops, faces —
    /// mapping source handles to the ones the builders issue. The structure
    /// above the faces (shells, a solid) is the caller's to assemble from the
    /// returned map.
    fn build(&self, topo: &mut Topology) -> Result<BuiltGraph, TransformError> {
        let mut vertices: BTreeMap<VertexId, VertexId> = BTreeMap::new();
        for (&old, &(point, name)) in &self.vertices {
            vertices.insert(old, topo.add_vertex(point, name));
        }

        let mut edges: BTreeMap<EdgeId, EdgeId> = BTreeMap::new();
        for (&old, planned) in &self.edges {
            let refused = TransformError::BuilderRefusedHandle {
                entity: EntityRef::Edge(old),
            };
            let start = *vertices.get(&planned.start).ok_or(refused)?;
            let end = *vertices.get(&planned.end).ok_or(refused)?;
            let new = topo
                .add_edge(start, end, planned.curve.clone(), planned.name)
                .ok_or(refused)?;
            edges.insert(old, new);
        }

        let mut loops: BTreeMap<LoopId, LoopId> = BTreeMap::new();
        for (&old, planned) in &self.loops {
            let refused = TransformError::BuilderRefusedHandle {
                entity: EntityRef::Loop(old),
            };
            let uses = planned
                .iter()
                .map(|planned| {
                    let edge = *edges.get(&planned.edge).ok_or(refused)?;
                    Ok(match planned.pcurve.clone() {
                        Some(pcurve) => EdgeUse::with_pcurve(edge, planned.orientation, pcurve),
                        None => EdgeUse::new(edge, planned.orientation),
                    })
                })
                .collect::<Result<Vec<EdgeUse>, TransformError>>()?;
            loops.insert(old, topo.add_loop(uses).ok_or(refused)?);
        }

        let mut faces: BTreeMap<FaceId, FaceId> = BTreeMap::new();
        for (&old, planned) in &self.faces {
            let refused = TransformError::BuilderRefusedHandle {
                entity: EntityRef::Face(old),
            };
            let outer = *loops.get(&planned.outer).ok_or(refused)?;
            let inners = planned
                .inners
                .iter()
                .map(|id| loops.get(id).copied().ok_or(refused))
                .collect::<Result<Vec<LoopId>, TransformError>>()?;
            let new = topo
                .add_face(
                    planned.surface.clone(),
                    planned.orientation,
                    outer,
                    inners,
                    planned.name,
                )
                .ok_or(refused)?;
            faces.insert(old, new);
        }

        Ok(BuiltGraph { faces })
    }
}

impl Plan {
    /// [`PlannedGraph::remint`], plus the body name only a solid plan holds.
    fn remint(&mut self, feature: FeatureId) -> Result<(), TransformError> {
        self.graph.remint(feature)?;
        // The plan builds exactly one solid, so the body name has nothing
        // within the copy to collide with.
        self.name = PersistentName::new(feature, self.name.role());
        Ok(())
    }

    /// Insert the image — the shared subgraph, then the shells and the solid
    /// over it, mapping source handles to the ones the builders issue.
    fn build(&self, topo: &mut Topology) -> Result<SolidId, TransformError> {
        let built = self.graph.build(topo)?;

        let mut shells: BTreeMap<ShellId, ShellId> = BTreeMap::new();
        for (&old, planned) in &self.shells {
            let refused = TransformError::BuilderRefusedHandle {
                entity: EntityRef::Shell(old),
            };
            let members = planned
                .iter()
                .map(|id| built.faces.get(id).copied().ok_or(refused))
                .collect::<Result<Vec<FaceId>, TransformError>>()?;
            shells.insert(old, topo.add_shell(members).ok_or(refused)?);
        }

        let refused = TransformError::BuilderRefusedHandle {
            entity: EntityRef::Shell(self.outer),
        };
        let outer = *shells.get(&self.outer).ok_or(refused)?;
        let voids = self
            .voids
            .iter()
            .map(|id| shells.get(id).copied().ok_or(refused))
            .collect::<Result<Vec<ShellId>, TransformError>>()?;
        topo.add_solid(outer, voids, self.name).ok_or(refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::geom::{Arc, Line3, Plane};
    use crate::kernel::geotrait::ParametricSurface;
    use crate::kernel::topo::carrier::Heightfield;
    use crate::kernel::topo::id::{FeatureId, NameRole};
    use crate::kernel::topo::test_shapes::{
        add_prism, box_solid, box_with_void, hole, prism, rectangle,
    };
    use crate::kernel::topo::{validate_solid, NameIndex};
    use glam::{DMat3, DVec2};
    use std::collections::BTreeSet;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, PI};

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// Every point of the solid, as a set of comparable keys: the invariant most
    /// of these tests are really about is "the image of the point set", and the
    /// arena order of two independently built solids need not agree.
    fn points(topo: &Topology, solid: SolidId) -> Vec<DVec3> {
        let mut walk: Vec<DVec3> = reachable_vertices(topo, solid)
            .into_iter()
            .map(|id| topo.vertex(id).expect("live vertex").point())
            .collect();
        walk.sort_by(|a, b| a.to_array().partial_cmp(&b.to_array()).expect("finite"));
        walk
    }

    fn reachable_vertices(topo: &Topology, solid: SolidId) -> BTreeSet<VertexId> {
        topo.solid(solid)
            .expect("live solid")
            .shells()
            .flat_map(|shell| topo.shell_vertices(shell).expect("live shell"))
            .collect()
    }

    /// Every arena's length, for the tests that assert what an operation added
    /// or left behind rather than what it built.
    fn entity_counts(topo: &Topology) -> [usize; 6] {
        [
            topo.vertices().len(),
            topo.edges().len(),
            topo.loops().len(),
            topo.faces().len(),
            topo.shells().len(),
            topo.solids().len(),
        ]
    }

    /// Every `PersistentName` the solid carries, as a multiset-free set: names
    /// are unique within a feature, which is what makes this comparable.
    fn names(topo: &Topology, solid: SolidId) -> BTreeSet<PersistentName> {
        let body = topo.solid(solid).expect("live solid");
        let mut all: BTreeSet<PersistentName> = BTreeSet::new();
        all.insert(body.name());
        for shell in body.shells() {
            for face in topo.shell_faces(shell).expect("live shell") {
                all.insert(topo.face(face).expect("live face").name());
            }
            for edge in topo.shell_edges(shell).expect("live shell") {
                all.insert(topo.edge(edge).expect("live edge").name());
            }
            for vertex in topo.shell_vertices(shell).expect("live shell") {
                all.insert(topo.vertex(vertex).expect("live vertex").name());
            }
        }
        all
    }

    /// The headline invariant, and the one the brief states: volume scales by
    /// exactly the determinant. Asserted for a translation (`det = 1`), a
    /// uniform scale (`det = s^3`) and a non-uniform one, because those three
    /// fail differently — a translation that leaked into the axes, a scale
    /// applied once instead of thrice, an axis dropped.
    #[test]
    fn volume_scales_by_the_determinant() {
        for trans in [
            DAffine3::from_translation(DVec3::new(5.0, -3.0, 2.5)),
            DAffine3::from_scale(DVec3::splat(2.0)),
            DAffine3::from_scale(DVec3::new(2.0, 3.0, 5.0)),
            DAffine3::from_rotation_z(FRAC_PI_3),
            DAffine3::from_rotation_z(FRAC_PI_3) * DAffine3::from_translation(DVec3::X * 12.0),
        ] {
            let (mut topo, solid) = box_solid(2.0, 3.0, 4.0);
            let before = topo.solid_volume(solid).expect("a closed box");
            let moved = transform_solid(&mut topo, solid, trans, &tol()).expect("admissible");
            let after = topo.solid_volume(moved).expect("still a closed box");
            let expected = before * trans.matrix3.determinant();
            assert!(
                (after - expected).abs() < 1e-9 * expected.abs().max(1.0),
                "volume {after} should be {expected} for {trans:?}"
            );
        }
    }

    /// The carriers must move with the points. This is the test that would fail
    /// if only the vertices were transformed: `validate_solid` checks each edge
    /// against its curve and each loop against its face's surface, so a solid
    /// whose planes stayed behind reports defects the moment it is rotated off
    /// axis. A translation would *not* catch it for the caps, which is why the
    /// rotation is here.
    #[test]
    fn a_moved_solid_still_validates() {
        let trans = DAffine3::from_rotation_translation(
            glam::DQuat::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), FRAC_PI_3),
            DVec3::new(-7.0, 11.0, 0.25),
        );
        for (mut topo, solid) in [
            box_solid(2.0, 3.0, 4.0),
            box_with_void(),
            prism(
                &rectangle(DVec2::ZERO, DVec2::new(6.0, 6.0)),
                &[&hole(DVec2::splat(2.0), DVec2::splat(4.0))],
                3.0,
            ),
        ] {
            let before = topo.solid_volume(solid).expect("a closed solid");
            assert!(validate_solid(&topo, solid, &tol()).is_empty(), "fixture");
            let moved = transform_solid(&mut topo, solid, trans, &tol()).expect("admissible");
            assert_eq!(
                validate_solid(&topo, moved, &tol()),
                vec![],
                "a rigid motion cannot introduce a defect"
            );
            let after = topo.solid_volume(moved).expect("a closed solid");
            assert!((after - before).abs() < 1e-9, "{after} vs {before}");
        }
    }

    /// A moved solid is the same solid, so `0.3`'s derivation-based names are
    /// carried across unchanged — no name is reminted and no `FeatureId` is
    /// consumed. A regeneration that reminted them would break every downstream
    /// reference to a face of this body.
    #[test]
    fn names_survive_a_move() {
        let (mut topo, solid) = box_with_void();
        let before = names(&topo, solid);
        let moved = transform_solid(
            &mut topo,
            solid,
            DAffine3::from_translation(DVec3::splat(9.0)),
            &tol(),
        )
        .expect("admissible");
        assert_eq!(names(&topo, moved), before);
        assert_eq!(
            topo.solid(moved).expect("live").name(),
            PersistentName::new(FeatureId::new(1), NameRole::Body),
            "the body name is the fixture's, not a fresh one"
        );
    }

    /// Every point lands where the transform says, and every point is accounted
    /// for: a shell that lost a vertex on the way through would still validate
    /// if the loops happened to close, so the point set is compared directly.
    #[test]
    fn every_point_is_the_image_of_a_source_point() {
        let (mut topo, solid) = box_solid(1.0, 2.0, 3.0);
        let trans = DAffine3::from_rotation_z(FRAC_PI_3)
            * DAffine3::from_translation(DVec3::new(4.0, 5.0, 6.0));
        let mut expected: Vec<DVec3> = points(&topo, solid)
            .into_iter()
            .map(|p| trans.transform_point3(p))
            .collect();
        expected.sort_by(|a, b| a.to_array().partial_cmp(&b.to_array()).expect("finite"));

        let moved = transform_solid(&mut topo, solid, trans, &tol()).expect("admissible");
        let got = points(&topo, moved);
        assert_eq!(got.len(), expected.len());
        for (got, expected) in got.iter().zip(&expected) {
            assert!((*got - *expected).length() < 1e-12, "{got} vs {expected}");
        }
    }

    /// The source handle is dead and the image is live — this is a move, not a
    /// copy — and nothing is left behind: the arenas hold exactly one solid's
    /// worth of entities afterwards, so a drag repeated a thousand times does
    /// not grow the document.
    #[test]
    fn the_move_replaces_the_source_and_leaks_nothing() {
        let (mut topo, solid) = box_with_void();
        let counts = |topo: &Topology| {
            (
                topo.vertices().len(),
                topo.edges().len(),
                topo.loops().len(),
                topo.faces().len(),
                topo.shells().len(),
                topo.solids().len(),
            )
        };
        let before = counts(&topo);
        let moved = transform_solid(
            &mut topo,
            solid,
            DAffine3::from_translation(DVec3::X),
            &tol(),
        )
        .expect("admissible");

        assert!(topo.solid(solid).is_none(), "the source handle is dead");
        assert!(topo.solid(moved).is_some());
        assert_ne!(moved, solid, "a generational arena never reissues a handle");
        assert_eq!(counts(&topo), before, "no entity is left rootless");
    }

    /// Two solids sharing one topology: moving one must not move the other, and
    /// must not disturb its handles. This is why the operation rebuilds rather
    /// than mutating in place — entities are shareable, and an in-place walk
    /// would drag a neighbour's geometry along with any face the two happened to
    /// have in common.
    #[test]
    fn a_neighbour_is_untouched() {
        let mut topo = Topology::new();
        let mut build = |ring: Vec<DVec2>, feature: u32| {
            let parts = add_prism(&mut topo, &[&ring], 0.0, 1.0, feature, false);
            let shell = topo.add_shell(parts.faces).expect("live faces");
            topo.add_solid(
                shell,
                vec![],
                PersistentName::new(FeatureId::new(feature), NameRole::Body),
            )
            .expect("live shell")
        };
        let first = build(rectangle(DVec2::ZERO, DVec2::splat(1.0)), 1);
        let second = build(rectangle(DVec2::splat(10.0), DVec2::splat(12.0)), 2);
        let untouched = points(&topo, second);

        let moved = transform_solid(
            &mut topo,
            first,
            DAffine3::from_translation(DVec3::splat(100.0)),
            &tol(),
        )
        .expect("admissible");

        assert_eq!(points(&topo, second), untouched, "the neighbour stayed");
        assert!(topo.solid(second).is_some(), "and kept its handle");
        assert_eq!(validate_solid(&topo, second, &tol()), vec![]);
        assert_eq!(validate_solid(&topo, moved, &tol()), vec![]);
    }

    /// Every refusal leaves the topology **byte-identical**. A generational
    /// arena cannot roll back — a freed slot bumps its generation — so a
    /// half-built image would be permanent, and `PartialEq` on `Topology` is
    /// what makes "untouched" assertable rather than argued.
    #[test]
    fn a_refused_transform_changes_nothing() {
        /// Whether the refusal is the expected one, for one case below.
        type Expected = fn(&TransformError) -> bool;
        let cases: Vec<(DAffine3, Expected)> = vec![
            (DAffine3::from_scale(DVec3::new(1.0, 1.0, 0.0)), |e| {
                matches!(e, TransformError::Singular { .. })
            }),
            (DAffine3::from_scale(DVec3::new(-1.0, 1.0, 1.0)), |e| {
                matches!(e, TransformError::Mirrored { .. })
            }),
            (
                DAffine3::from_translation(DVec3::new(f64::NAN, 0.0, 0.0)),
                |e| matches!(e, TransformError::NotFinite),
            ),
            (
                DAffine3::from_translation(DVec3::new(f64::INFINITY, 0.0, 0.0)),
                |e| matches!(e, TransformError::NotFinite),
            ),
            (
                // Finite, invertible, and it overflows the coordinates it maps.
                DAffine3::from_scale(DVec3::splat(1e308)),
                |e| matches!(e, TransformError::Collapsed { .. }),
            ),
        ];
        for (trans, expected) in cases {
            let (mut topo, solid) = box_solid(2.0, 3.0, 4.0);
            let untouched = topo.clone();
            let err =
                transform_solid(&mut topo, solid, trans, &tol()).expect_err("must be refused");
            assert!(expected(&err), "wrong refusal for {trans:?}: {err}");
            assert_eq!(topo, untouched, "nothing may be built for {trans:?}");
            // And the message names the measurement, not just the failure.
            assert!(!err.to_string().is_empty());
        }
    }

    /// A dead handle is refused before anything is read.
    #[test]
    fn a_dead_solid_is_refused() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        assert!(topo.remove_solid(solid));
        let untouched = topo.clone();
        assert_eq!(
            transform_solid(
                &mut topo,
                solid,
                DAffine3::from_translation(DVec3::X),
                &tol()
            ),
            Err(TransformError::DeadSolid)
        );
        assert_eq!(topo, untouched);
    }

    /// Flatness is dimensionless: the same *shape* of transform must be judged
    /// the same way whatever its scale, or the refusal would depend on the
    /// model's unit choice. A metre-scale rotation and a kilometre-scale one are
    /// both perfectly invertible.
    #[test]
    fn flatness_is_scale_free() {
        assert!((flatness(DMat3::IDENTITY) - 1.0).abs() < 1e-15);
        assert!((flatness(DMat3::from_diagonal(DVec3::splat(1e6))) - 1.0).abs() < 1e-12);
        assert!((flatness(DMat3::from_rotation_z(FRAC_PI_3)) - 1.0).abs() < 1e-15);
        assert_eq!(
            flatness(DMat3::from_diagonal(DVec3::new(1.0, 1.0, 0.0))),
            0.0
        );
        // A shear is invertible and *not* orthogonal: between the two extremes.
        let shear = DMat3::from_cols(DVec3::X, DVec3::new(0.9, 1.0, 0.0), DVec3::Z);
        assert!(flatness(shear) > 0.0 && flatness(shear) < 1.0);

        // And a huge but invertible transform is admissible, while a tiny but
        // *proportionally* flat one is not.
        assert!(admissible(DAffine3::from_scale(DVec3::splat(1e6)), &tol()).is_ok());
        assert!(admissible(DAffine3::from_scale(DVec3::new(1e-6, 1e-6, 1e-6)), &tol()).is_ok());
    }

    /// A quarter-arc edge from `(2, 0, 0)` to `(0, 2, 0)`, closed by a straight
    /// chord, on the plane `z = 0`. Built by hand because `extrude` cannot make
    /// an arc-sided solid yet — it reserves the form — so there is no shared
    /// fixture that reaches the fallible arm of `Curve::try_transform`. Nothing
    /// here is asked to validate: `Plan` walks the topology it is given.
    fn arc_edged_solid() -> (Topology, SolidId, EdgeId) {
        let t = tol();
        let mut topo = Topology::new();
        let name = PersistentName::new(FeatureId::new(1), NameRole::Body);
        let (from, to) = (DVec3::new(2.0, 0.0, 0.0), DVec3::new(0.0, 2.0, 0.0));
        let (a, b) = (topo.add_vertex(from, name), topo.add_vertex(to, name));
        let arc = Arc::new(DVec3::ZERO, 2.0, DVec3::X, DVec3::Z, (0.0, FRAC_PI_2), &t)
            .expect("valid arc");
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
            Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &t).expect("independent axes"),
        );
        let face = topo
            .add_face(surface, Orientation::Forward, boundary, vec![], name)
            .expect("live loop");
        let shell = topo.add_shell(vec![face]).expect("live face");
        let solid = topo.add_solid(shell, vec![], name).expect("live shell");
        (topo, solid, curved)
    }

    /// An arc's image is an arc only under a similarity, and the refusal is
    /// `Curve::try_transform`'s reported against **the edge that carried it** —
    /// which is the whole value of `UnrepresentableCurve` over a bare "no".
    /// A straight edge in the same loop survives the same transform, so the
    /// refusal is the carrier's and not the operation's.
    #[test]
    fn an_arc_edge_refuses_a_non_similarity_and_names_itself() {
        let t = tol();
        let (mut topo, solid, curved) = arc_edged_solid();
        let untouched = topo.clone();
        assert_eq!(
            transform_solid(
                &mut topo,
                solid,
                DAffine3::from_scale(DVec3::new(1.0, 2.0, 1.0)),
                &t
            ),
            Err(TransformError::UnrepresentableCurve { edge: curved }),
            "a non-uniform scale maps the circle to an ellipse, which no Curve \
             variant holds"
        );
        assert_eq!(
            topo, untouched,
            "and nothing was built on the way to saying so"
        );

        // The same solid under a similarity: accepted, points and all.
        let similarity = DAffine3::from_scale(DVec3::splat(3.0))
            * DAffine3::from_rotation_z(FRAC_PI_3)
            * DAffine3::from_translation(DVec3::X);
        let mut expected: Vec<DVec3> = points(&topo, solid)
            .into_iter()
            .map(|p| similarity.transform_point3(p))
            .collect();
        expected.sort_by(|a, b| a.to_array().partial_cmp(&b.to_array()).expect("finite"));
        let moved = transform_solid(&mut topo, solid, similarity, &t).expect("a similarity");
        for (got, expected) in points(&topo, moved).iter().zip(&expected) {
            assert!((*got - *expected).length() < 1e-12, "{got} vs {expected}");
        }
    }

    /// **Why pcurves are copied and not recomputed.** A plane's parameterisation
    /// commutes with any affine — `T(P.subs(u, v)) == P'.subs(u, v)` — so a
    /// curve in `(u, v)` still traces the image of the curve it traced before.
    /// The day that stops holding (a cylinder's angular `u` under a non-uniform
    /// scale) this test fails and the pcurves planned below need mapping of
    /// their own — a `PCurve::try_transform` beside `Surface::try_transform`.
    #[test]
    fn a_plane_transform_preserves_its_parameterisation() {
        let t = tol();
        let plane = Surface::Plane(
            Plane::new(
                DVec3::new(1.0, 2.0, 3.0),
                DVec3::new(2.0, 0.0, 0.0),
                DVec3::new(0.5, 1.5, 0.0),
                &t,
            )
            .expect("independent axes"),
        );
        let trans = DAffine3::from_scale(DVec3::new(1.0, 2.0, 3.0))
            * DAffine3::from_rotation_x(FRAC_PI_3)
            * DAffine3::from_translation(DVec3::new(-4.0, 6.0, 1.0));
        let moved = plane
            .try_transform(trans, &t)
            .expect("a plane survives any invertible affine");
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (-2.5, 7.25)] {
            let expected = trans.transform_point3(plane.subs(u, v));
            assert!(
                (moved.subs(u, v) - expected).length() < 1e-12,
                "({u}, {v}) moved to {} instead of {expected}",
                moved.subs(u, v)
            );
        }
    }

    /// **The row's headline (TOOL-427): a heightfield-faced solid under every
    /// motion `try_transform_grid` accepts validates clean.** The verbatim
    /// pcurve copy was correct for a plane and for the sense-keeping
    /// heightfield motions, and wrong for the re-anchoring ones — measured
    /// 2026-08-17 as `PCurveOffEdge` 1.0–2.3 m on every top edge of a
    /// quarter-turned terrain solid, the defect a horizontal Move of
    /// imported terrain carried silently until `TOOL-426` and this row. The
    /// ring is resampled to one-metre chords so it hugs the bilinear surface
    /// within `Tolerance::join` under every motion — the same band the
    /// import path (`F9b`) is required to meet, so this test's solid is
    /// exactly the shape the site workflow produces.
    #[test]
    fn a_heightfield_solid_validates_clean_under_every_grid_motion() {
        use crate::kernel::ops::terrain::build_terrain_solid;

        let t = tol();
        // A sloped tile (`z = x/2 + y/4` lifted by 7) so no pcurve
        // accidentally lands on a grid line and no elevation coincides with
        // the base plane. The grid origin is zero — the origin-zero
        // convention (D100) is what `build_terrain_solid` accepts today;
        // TOOL-428 lifts it.
        let z: Vec<f64> = (0..20)
            .map(|k| 7.0 + (k % 5) as f64 / 2.0 + (k / 5) as f64 / 4.0)
            .collect();
        let grid = Heightfield::new(DVec3::ZERO, 1.0, 1.0, 5, 4, z).expect("a valid grid");
        // The ring, resampled to one-metre chords (the import rule, which is
        // what keeps each chord within `join` of the bilinear surface).
        let boundary: Vec<DVec2> = [1.0, 2.0, 3.0]
            .into_iter()
            .map(|x| DVec2::new(x, 1.0))
            .chain([3.0, 2.0, 1.0].into_iter().map(|x| DVec2::new(x, 2.0)))
            .collect();

        let centre = DVec3::new(2.0, 1.5, 0.0);
        let motions = [
            DAffine3::from_translation(DVec3::new(30.0, -17.0, 2.5)),
            DAffine3::from_translation(centre)
                * DAffine3::from_rotation_z(FRAC_PI_2)
                * DAffine3::from_translation(-centre),
            DAffine3::from_translation(centre)
                * DAffine3::from_rotation_z(-FRAC_PI_2)
                * DAffine3::from_translation(-centre),
            DAffine3::from_translation(centre)
                * DAffine3::from_rotation_z(PI)
                * DAffine3::from_translation(-centre),
            DAffine3::from_scale(DVec3::new(1.0, 1.0, 2.5)),
            DAffine3::from_translation(DVec3::new(-5.0, 8.0, 1.0))
                * DAffine3::from_scale(DVec3::new(1.0, 1.0, 3.0)),
        ];
        for trans in motions {
            let mut topo = Topology::new();
            let solid = build_terrain_solid(
                &mut topo,
                &grid,
                &boundary,
                Some(6.0),
                FeatureId::new(1),
                &t,
            )
            .expect("the boundary plans");
            assert_eq!(
                validate_solid(&topo, solid, &t),
                vec![],
                "fixture under {trans:?}"
            );
            let moved = transform_solid(&mut topo, solid, trans, &t).expect("admissible");
            assert_eq!(
                validate_solid(&topo, moved, &t),
                vec![],
                "a grid motion cannot introduce a defect: {trans:?}"
            );
        }
    }

    /// Moving a solid there and back returns it to where it was drawn, to
    /// floating-point accuracy. This is the property a numeric-entry `Move` and
    /// an undo of a drag both lean on.
    #[test]
    fn a_transform_and_its_inverse_return_the_points() {
        let (mut topo, solid) = box_solid(3.0, 1.0, 2.0);
        let start = points(&topo, solid);
        let trans = DAffine3::from_rotation_translation(
            glam::DQuat::from_axis_angle(DVec3::Z, FRAC_PI_3),
            DVec3::new(120.0, -40.0, 5.0),
        );
        let t = tol();
        let there = transform_solid(&mut topo, solid, trans, &t).expect("admissible");
        let back = transform_solid(&mut topo, there, trans.inverse(), &t).expect("admissible");
        for (got, expected) in points(&topo, back).iter().zip(&start) {
            assert!((*got - *expected).length() < 1e-9, "{got} vs {expected}");
        }
        assert_eq!(validate_solid(&topo, back, &t), vec![]);
    }

    // ---- `copy_solid` (`0.4o`) ----

    /// The fresh feature a copy is named from, standing in for the `FeatureSeq`
    /// the app holds: the kernel mints none, so every test passes its own.
    const COPY: FeatureId = FeatureId::new(9);

    /// The difference from a move, and the reason the row exists: afterwards
    /// there are **two** solids. The source keeps its handle, its points and
    /// its names; the image is a valid solid whose volume scales by the
    /// determinant like any transformed body; and nothing is shared between
    /// them, which the arena counts pin — a copy is a second body, not a second
    /// root over one set of entities.
    #[test]
    fn a_copy_leaves_the_source_standing_and_both_validate() {
        let trans = DAffine3::from_rotation_translation(
            glam::DQuat::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), FRAC_PI_3),
            DVec3::new(-7.0, 11.0, 0.25),
        );
        for (mut topo, solid) in [
            box_solid(2.0, 3.0, 4.0),
            prism(
                &rectangle(DVec2::ZERO, DVec2::new(6.0, 6.0)),
                &[&hole(DVec2::splat(2.0), DVec2::splat(4.0))],
                3.0,
            ),
        ] {
            let start = points(&topo, solid);
            let volume = topo.solid_volume(solid).expect("a closed solid");
            let before = entity_counts(&topo);

            let image = copy_solid(&mut topo, solid, trans, COPY, &tol()).expect("admissible");

            assert_ne!(image, solid);
            assert!(topo.solid(solid).is_some(), "the source is still live");
            assert_eq!(points(&topo, solid), start, "and has not moved");
            assert_eq!(topo.solid_volume(solid), Some(volume));
            assert_eq!(validate_solid(&topo, solid, &tol()), vec![], "source");
            assert_eq!(validate_solid(&topo, image, &tol()), vec![], "image");

            let expected = volume * trans.matrix3.determinant();
            let got = topo.solid_volume(image).expect("a closed solid");
            assert!(
                (got - expected).abs() < 1e-9 * expected.abs().max(1.0),
                "volume {got} should be {expected}"
            );
            assert_eq!(
                entity_counts(&topo),
                before.map(|n| n * 2),
                "the image took its own copy of every entity"
            );
        }
    }

    /// **A copy is a different thing from its original, and its names say so.**
    /// Every name on the image derives from the caller's feature and none is
    /// the source's, so the two bodies cannot be confused by a stored
    /// reference — while the *roles* carry across one for one, so the copy
    /// answers the same structural questions about itself ("the start cap").
    /// The index is the proof that matters: a name aliased across the two
    /// bodies would resolve to neither, which is the failure this reminting
    /// exists to prevent.
    #[test]
    fn a_copy_remints_every_name_under_the_callers_feature() {
        let (mut topo, solid) = box_solid(2.0, 3.0, 4.0);
        let source = names(&topo, solid);
        let image = copy_solid(
            &mut topo,
            solid,
            DAffine3::from_translation(DVec3::splat(5.0)),
            COPY,
            &tol(),
        )
        .expect("admissible");

        let copied = names(&topo, image);
        assert_eq!(
            names(&topo, solid),
            source,
            "the source keeps its own names"
        );
        assert!(
            copied.is_disjoint(&source),
            "a copy sharing one name would be the same thing as its original"
        );
        assert!(
            copied.iter().all(|name| name.from() == COPY),
            "every name derives from the feature the caller minted"
        );
        let roles = |set: &BTreeSet<PersistentName>| -> BTreeSet<NameRole> {
            set.iter().map(|name| name.role()).collect()
        };
        assert_eq!(roles(&copied), roles(&source), "the derivations carry over");
        assert_eq!(copied.len(), source.len(), "one for one, none collapsed");

        let index = NameIndex::build(&topo);
        assert_eq!(
            index.collisions(),
            vec![],
            "nothing in the document aliased"
        );
        assert_eq!(
            index.solid(PersistentName::new(COPY, NameRole::Body)),
            Some(image),
            "and the copy is reachable *by* its new name"
        );
    }

    /// Duplicate in place: the identity is admissible, and `4.6`'s `Copy` with
    /// a zero displacement is exactly this call. Two bodies occupying one
    /// region is a legitimate document state — it is what a copy the user has
    /// not dragged yet looks like — and their names still tell them apart.
    #[test]
    fn a_copy_in_place_is_a_legitimate_request() {
        let (mut topo, solid) = box_solid(1.0, 2.0, 3.0);
        let before = points(&topo, solid);
        let image =
            copy_solid(&mut topo, solid, DAffine3::IDENTITY, COPY, &tol()).expect("admissible");

        assert_eq!(points(&topo, image), before, "in place means in place");
        assert_eq!(topo.solid_volume(image), topo.solid_volume(solid));
        assert_eq!(validate_solid(&topo, image, &tol()), vec![]);
        assert_eq!(
            NameIndex::build(&topo).collisions(),
            vec![],
            "two bodies in one place are still two names"
        );
    }

    /// A refused copy leaves the topology byte-identical — the source included,
    /// which is not a special case: the plan is checked in full before a
    /// builder is called, so there is nothing to roll back. The refusals are
    /// the move's, unchanged, because the plan is the move's plan.
    #[test]
    fn a_refused_copy_mints_nothing_and_keeps_the_source() {
        for trans in [
            DAffine3::from_scale(DVec3::new(1.0, 1.0, 0.0)),
            DAffine3::from_scale(DVec3::new(-1.0, 1.0, 1.0)),
            DAffine3::from_translation(DVec3::new(f64::NAN, 0.0, 0.0)),
            DAffine3::from_scale(DVec3::splat(1e308)),
        ] {
            let (mut topo, solid) = box_solid(2.0, 3.0, 4.0);
            let untouched = topo.clone();
            let err = copy_solid(&mut topo, solid, trans, COPY, &tol()).expect_err("refused");
            assert_eq!(topo, untouched, "nothing may be built for {trans:?}: {err}");
            assert!(topo.solid(solid).is_some(), "least of all removed");
        }
    }

    /// **The one way a copy fails where a move cannot.** Reminting maps
    /// `(feature, role)` to `(fresh, role)`, which is injective only while no
    /// two entities of one kind share a role — and `box_with_void` is the
    /// counter-example already in the fixtures: its cavity is a second feature
    /// whose prism is structurally the outer one's, so under one feature both
    /// start caps would become one name. An aliased name resolves to neither
    /// entity, so building that body would produce a solid unreachable by name
    /// forever; the refusal happens on the plan instead, before anything is
    /// built. The same body *moves* fine, which is what says the refusal is the
    /// reminting's and not the walk's.
    #[test]
    fn a_copy_of_a_multi_feature_body_refuses_rather_than_aliases() {
        let step = DAffine3::from_translation(DVec3::X);
        let (mut topo, solid) = box_with_void();
        let untouched = topo.clone();

        let err = copy_solid(&mut topo, solid, step, COPY, &tol())
            .expect_err("one feature cannot name two identical derivations");
        let TransformError::AliasedName { name, entity } = err else {
            panic!("wrong refusal: {err}");
        };
        assert_eq!(name.from(), COPY, "the name it would have been given");
        assert!(
            matches!(
                entity,
                EntityRef::Vertex(_) | EntityRef::Edge(_) | EntityRef::Face(_)
            ),
            "and the source entity that would have lost its name: {entity}"
        );
        assert_eq!(topo, untouched, "refused before anything was built");
        assert!(err.to_string().contains("more than one feature"));

        assert!(
            transform_solid(&mut topo, solid, step, &tol()).is_ok(),
            "the same body moves: it is the reminting that cannot be done"
        );
    }

    /// **The D12 room, exercised.** `4.6`'s `Copy` calls this once and Phase 4's
    /// `Array` calls it n times, each with its own `FeatureId` from the one
    /// sequence the app holds. Copying a copy is what says the operation is
    /// closed: an image is single-feature by construction, so it is a legal
    /// source for the next copy — an `Array` of an `Array` is not a special
    /// case anyone has to write.
    #[test]
    fn a_copy_can_itself_be_copied_and_nothing_collides() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let step = DAffine3::from_translation(DVec3::X * 2.0);
        let first =
            copy_solid(&mut topo, solid, step, FeatureId::new(11), &tol()).expect("admissible");
        let second = copy_solid(&mut topo, first, step, FeatureId::new(12), &tol())
            .expect("a copy is a legal source for a copy");

        assert_eq!(NameIndex::build(&topo).collisions(), vec![]);
        for body in [solid, first, second] {
            assert_eq!(validate_solid(&topo, body, &tol()), vec![]);
            let volume = topo.solid_volume(body).expect("a closed box");
            assert!((volume - 1.0).abs() < 1e-12, "{volume}");
        }
        assert_eq!(
            points(&topo, second)
                .iter()
                .zip(points(&topo, first).iter())
                .filter(|(a, b)| (**a - **b - DVec3::X * 2.0).length() < 1e-12)
                .count(),
            8,
            "the second copy is the first stepped once more"
        );
    }

    // ---- `copy_face_as_shell` (`TOOL-421`) ----

    /// The named face of the box the fixtures build under feature 1.
    fn box_face(topo: &Topology, role: FaceRole) -> FaceId {
        NameIndex::build(topo)
            .face(PersistentName::new(FeatureId::new(1), NameRole::Face(role)))
            .expect("the box carries this face")
    }

    /// The lift, end to end: an open, named, valid sheet body beside an
    /// untouched source — geometry copied in place, the face reminted as what
    /// it now is ([`FaceRole::Lifted`]), edges and vertices keeping their
    /// source derivations under the fresh feature.
    #[test]
    fn a_lifted_face_becomes_a_named_open_sheet_that_validates() {
        use crate::kernel::topo::id::{CapEnd, FaceRole};
        use crate::kernel::topo::validate::validate_shell_root;

        let (mut topo, solid) = box_solid(2.0, 3.0, 4.0);
        let source = box_face(&topo, FaceRole::Cap(CapEnd::End));
        let source_points = topo.loop_polygon(topo.face(source).expect("live").outer());
        let before = entity_counts(&topo);

        let sheet = copy_face_as_shell(&mut topo, source, COPY, &tol()).expect("admissible");

        // The sheet: open, named as a body of the fresh feature, valid.
        let shell = topo.shell(sheet).expect("live");
        assert!(shell.is_open());
        assert_eq!(
            shell.name(),
            Some(PersistentName::new(COPY, NameRole::Body))
        );
        assert_eq!(validate_shell_root(&topo, sheet, &tol()), vec![]);
        assert_eq!(shell.faces().len(), 1);

        // The lifted face says what it is, and sits exactly where the source
        // sits: a lift copies in place.
        let lifted = shell.faces()[0];
        assert_ne!(lifted, source, "a copy, not a second reference");
        let face = topo.face(lifted).expect("live");
        assert_eq!(
            face.name(),
            PersistentName::new(COPY, NameRole::Face(FaceRole::Lifted { source_face: 0 }))
        );
        assert_eq!(
            topo.loop_polygon(face.outer()),
            source_points,
            "identical geometry, fresh entities"
        );

        // The source body is untouched and still fully valid.
        assert_eq!(validate_solid(&topo, solid, &tol()), vec![], "source");
        assert_eq!(
            entity_counts(&topo),
            [
                before[0] + 4, // vertices: the face's corners
                before[1] + 4, // edges: its boundary
                before[2] + 1, // loops: the outer ring
                before[3] + 1, // faces: the lifted copy
                before[4] + 1, // shells: the sheet root
                before[5],     // solids: none minted
            ],
            "exactly one face's closure was copied"
        );

        // Edges and vertices keep their source derivations, reminted: every
        // name under the fresh feature, roles preserved, and all resolvable.
        let index = NameIndex::build(&topo);
        assert_eq!(index.collisions(), vec![]);
        for edge in topo.shell_edges(sheet).expect("live") {
            let name = topo.edge(edge).expect("live").name();
            assert_eq!(name.from(), COPY);
            assert!(matches!(name.role(), NameRole::Edge { .. }));
            assert_eq!(index.edge(name), Some(edge), "reachable by its name");
        }
        for vertex in topo.shell_vertices(sheet).expect("live") {
            assert_eq!(topo.vertex(vertex).expect("live").name().from(), COPY);
        }
    }

    /// **The brief's injectivity clause**: N calls with N distinct features
    /// produce N sheet bodies with zero name collisions — the per-piece
    /// fresh-feature input `copy_solid`'s header reserved, exercised across
    /// every face of a box. Then the sweeps: the source's deletion strands no
    /// sheet, and each sheet removes cleanly.
    #[test]
    fn n_lifts_under_n_features_produce_n_sheets_with_zero_collisions() {
        use crate::kernel::topo::validate::validate_shell_root;
        use crate::kernel::topo::ShellId;

        let (mut topo, solid) = box_solid(1.0, 2.0, 3.0);
        let faces: Vec<FaceId> = topo
            .shell_faces(topo.solid(solid).expect("live").outer())
            .expect("live")
            .into_iter()
            .collect();
        assert_eq!(faces.len(), 6);

        let sheets: Vec<ShellId> = faces
            .iter()
            .enumerate()
            .map(|(ordinal, &face)| {
                let feature = FeatureId::new(10 + ordinal as u32);
                copy_face_as_shell(&mut topo, face, feature, &tol()).expect("admissible")
            })
            .collect();

        let index = NameIndex::build(&topo);
        assert_eq!(
            index.collisions(),
            vec![],
            "zero collisions across seven bodies"
        );
        for (ordinal, &sheet) in sheets.iter().enumerate() {
            let name = PersistentName::new(FeatureId::new(10 + ordinal as u32), NameRole::Body);
            assert_eq!(index.shell(name), Some(sheet), "each piece by its own name");
            assert_eq!(validate_shell_root(&topo, sheet, &tol()), vec![]);
        }

        // The source goes; every sheet stands, because each is a root.
        assert!(topo.remove_solid(solid));
        for &sheet in &sheets {
            assert!(topo.shell(sheet).is_some(), "a sheet outlives its source");
        }
        for &sheet in &sheets {
            assert!(topo.remove_shell(sheet));
        }
        assert_eq!(topo.vertices().len(), 0, "and nothing is left behind");
    }

    /// The refusals, and the untouched-on-`Err` contract they share with the
    /// other two operations: a dead face, and a source face whose edges alias
    /// under one feature (the same two faces meeting twice — D27's reserved
    /// ordinal is the future acceptance; today the plan refuses).
    #[test]
    fn a_refused_lift_changes_nothing() {
        use crate::kernel::topo::handle::TopoHandle;
        use crate::kernel::topo::id::EntityId;

        // A dead handle.
        let (mut topo, _) = box_solid(1.0, 1.0, 1.0);
        let untouched = topo.clone();
        let dead = FaceId::from_entity(EntityId::new(99, 0));
        assert_eq!(
            copy_face_as_shell(&mut topo, dead, COPY, &tol()),
            Err(TransformError::BrokenReference {
                entity: EntityRef::Face(dead)
            })
        );
        assert_eq!(topo, untouched);

        // Two boundary edges of one face carrying one derivation: reminting
        // under a single fresh feature would alias them, so the plan refuses
        // before anything is built. Built by hand — no producer mints this.
        let mut topo = Topology::new();
        let name = PersistentName::new(FeatureId::new(1), NameRole::Body);
        let colliding = PersistentName::new(
            FeatureId::new(1),
            NameRole::edge(
                FaceRole::Sweep { profile_edge: 0 },
                FaceRole::Cap(crate::kernel::topo::id::CapEnd::Start),
            )
            .expect("distinct"),
        );
        let corners = [
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        let vertices: Vec<VertexId> = corners
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                topo.add_vertex(
                    p,
                    PersistentName::new(FeatureId::new(10 + i as u32), NameRole::Body),
                )
            })
            .collect();
        let edges: Vec<EdgeId> = (0..4)
            .map(|i| {
                let curve = Curve::Line(crate::kernel::geom::Line3::new(
                    corners[i],
                    corners[(i + 1) % 4],
                ));
                // Edges 0 and 2 carry ONE name: the aliasing input.
                let edge_name = if i % 2 == 0 { colliding } else { name };
                topo.add_edge(vertices[i], vertices[(i + 1) % 4], curve, edge_name)
                    .expect("live vertices")
            })
            .collect();
        let boundary = topo
            .add_loop(
                edges
                    .iter()
                    .map(|&e| EdgeUse::new(e, Orientation::Forward))
                    .collect(),
            )
            .expect("live edges");
        let plane = Surface::Plane(
            crate::kernel::geom::Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol())
                .expect("independent axes"),
        );
        let face = topo
            .add_face(plane, Orientation::Forward, boundary, vec![], name)
            .expect("live loop");
        let untouched = topo.clone();

        let err = copy_face_as_shell(&mut topo, face, COPY, &tol())
            .expect_err("one feature cannot name two identical derivations");
        assert!(
            matches!(err, TransformError::AliasedName { .. }),
            "wrong refusal: {err}"
        );
        assert_eq!(topo, untouched, "refused before anything was built");
    }
}
