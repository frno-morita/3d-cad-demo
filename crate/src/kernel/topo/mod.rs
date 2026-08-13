//! B-rep topology: `Vertex`/`Edge`/`Loop`/`Face`/`Shell`/`Solid` held in
//! generational arenas and referenced by typed handles over [`id::EntityId`],
//! never by index or `Rc<RefCell<>>` (`AGENTS.md` invariant 7).
//!
//! Owned by task `0.4`, except [`id`] which is task `0.3`. `0.4` is
//! **single-agent by design** — splitting it produces exactly the inconsistent
//! invariants [`validate`] exists to catch.
//!
//! | Module | Contents |
//! | --- | --- |
//! | [`id`] | `EntityId`, `FeatureId`, `PersistentName` (task `0.3`) |
//! | [`name_index`] | [`name_index::NameIndex`]: `PersistentName` -> entity (task `0.3a`) |
//! | [`handle`] | `VertexId` … `SolidId`: one id space per arena |
//! | [`store`] | [`store::Arena`], the typed generational arena |
//! | [`carrier`] | [`carrier::Curve`] / [`carrier::PCurve`] / [`carrier::Surface`], the geometry an entity carries |
//! | [`entity`] | the six entity records and [`entity::Orientation`] |
//! | [`topology`] | [`topology::Topology`]: the arenas, the builders, the traversals |
//! | [`validate`] | every invariant, and the [`validate::Defect`] list |
//!
//! # The shape of it
//!
//! [`topology::Topology`] owns everything; an entity is reached through a
//! handle. Entities are **dumb records** — an entity cannot resolve its own
//! handles, so it cannot check itself, and every invariant therefore lives in
//! one place instead of being spread over six constructors.
//!
//! ```text
//! Solid -> outer Shell + void Shells -> Faces -> Loops -> EdgeUses -> Edges -> Vertices
//! ```
//!
//! # Conventions
//!
//! These are assumed by the builders and checked by [`validate`]; the three that
//! are easy to get backwards are stated once here rather than at each use.
//!
//! 1. **Face normals point away from material.** So an outer shell encloses
//!    positive signed volume and a void encloses negative, and a solid's volume
//!    is the plain sum over its shells.
//! 2. **A face's outer loop winds anticlockwise about its *surface's* normal,
//!    and its inner loops clockwise.** About the surface's normal, not the
//!    face's: [`entity::Face`] carries a sense flag so that two faces can share
//!    one surface, and flipping that flag must not silently reverse every loop's
//!    meaning.
//! 3. **An edge use's direction is relative to the edge's own curve.** The
//!    direction it is walked *in space* is that composed with the owning face's
//!    sense — which is what [`topology::Topology::edge_adjacency`] returns, and
//!    what "each edge is walked once in each direction" is asserted about.

pub mod carrier;
pub mod entity;
pub mod handle;
pub mod id;
pub mod name_index;
pub mod store;
#[cfg(test)]
pub mod test_shapes;
pub mod topology;
pub mod validate;

pub use carrier::{Curve, Heightfield, PCurve, Surface};
pub use entity::{Edge, EdgeUse, Face, Loop, Orientation, Shell, Solid, Vertex};
pub use handle::{EdgeId, FaceId, LoopId, ShellId, SolidId, TopoHandle, VertexId};
pub use name_index::{Collision, NameIndex};
pub use topology::Topology;
pub use validate::{validate_shell, validate_solid, Defect, EntityRef};
