//! Typed handles into the six topology arenas. Task `0.4`.
//!
//! [`EntityId`] is a bare `(u32, u32)` pair by design (`SETUP-2`, **D10**), and
//! this module is the extension its docs left room for: `struct VertexId(EntityId)`
//! rather than a generic `EntityId<T>`.
//!
//! The reason is the same one that made `0.6` wrap `ElementId` / `LevelId`: a
//! vertex handle, a face handle and a solid handle are **all** `(u32, u32)`, so
//! without the newtypes `topology.face(some_vertex_id)` compiles, resolves to a
//! face that happens to occupy that slot, and is undetectable at run time.
//! Counting the model's two arenas there are now **eight** id spaces in the
//! crate; only the type system can keep them apart.
//!
//! [`TopoHandle`] exists so [`super::store::Arena`] can be generic over the
//! handle it issues. It is deliberately not a general "entity" abstraction: it
//! carries no name, no kind tag and no behaviour beyond the wrap/unwrap pair.

use super::id::EntityId;
use std::fmt::Debug;
use std::hash::Hash;

/// A newtype over [`EntityId`] naming one topology arena's id space.
///
/// The supertraits are the ones the arenas and the validator actually need:
/// `Copy` because handles are stored inside every record, `Ord` because
/// validation output and adjacency maps must be deterministic (`BTreeMap`, not
/// `HashMap`), and `Hash` for the caller-side maps that resolve names to ids.
pub trait TopoHandle: Copy + Eq + Ord + Hash + Debug {
    /// Wrap an arena-issued handle. Only arena code should call this: a handle
    /// conjured from an arbitrary [`EntityId`] is exactly the cross-arena
    /// confusion the newtypes exist to prevent.
    fn from_entity(id: EntityId) -> Self;

    /// The untyped handle, for arena lookup.
    fn into_entity(self) -> EntityId;
}

macro_rules! topo_handles {
    ($($(#[$meta:meta])* $name:ident,)*) => {$(
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(EntityId);

        impl $name {
            /// The untyped arena handle this wraps.
            ///
            /// Provided as an inherent method so callers outside this module —
            /// tessellation, snapping, the semantic model's `Element::solid` —
            /// can read the raw id without importing [`TopoHandle`].
            pub const fn entity(self) -> EntityId {
                self.0
            }
        }

        impl TopoHandle for $name {
            fn from_entity(id: EntityId) -> Self {
                Self(id)
            }

            fn into_entity(self) -> EntityId {
                self.0
            }
        }
    )*};
}

topo_handles! {
    /// Handle to a [`Vertex`](super::entity::Vertex).
    VertexId,
    /// Handle to an [`Edge`](super::entity::Edge).
    EdgeId,
    /// Handle to a [`Loop`](super::entity::Loop).
    LoopId,
    /// Handle to a [`Face`](super::entity::Face).
    FaceId,
    /// Handle to a [`Shell`](super::entity::Shell).
    ShellId,
    /// Handle to a [`Solid`](super::entity::Solid).
    SolidId,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::mem::size_of;

    /// The whole reason these types exist: the *bytes* are identical, so only
    /// the type distinguishes a vertex handle from a face handle. If this ever
    /// stopped being true the newtypes would be cosmetic.
    #[test]
    fn handles_from_different_arenas_wrap_byte_identical_ids() {
        let raw = EntityId::new(3, 1);
        let vertex = VertexId::from_entity(raw);
        let face = FaceId::from_entity(raw);
        assert_eq!(vertex.entity(), face.entity());
        assert_eq!(size_of::<VertexId>(), size_of::<EntityId>());
        // `assert_ne!(vertex, face)` would not compile — that is the point.
    }

    #[test]
    fn a_handle_round_trips_through_its_untyped_form() {
        let raw = EntityId::new(7, 2);
        let id = EdgeId::from_entity(raw);
        assert_eq!(id.entity(), raw);
        assert_eq!(id.into_entity(), raw);
        assert_eq!(EdgeId::from_entity(id.into_entity()), id);
    }

    /// Handles key the maps validation builds, so `Eq`/`Hash`/`Ord` must follow
    /// the wrapped id rather than being derived from anything else.
    #[test]
    fn handles_compare_and_hash_by_the_wrapped_id() {
        let a = LoopId::from_entity(EntityId::new(1, 0));
        let b = LoopId::from_entity(EntityId::new(1, 0));
        let c = LoopId::from_entity(EntityId::new(1, 1));
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a < c, "generation must order after index");

        let mut set = HashSet::new();
        assert!(set.insert(a));
        assert!(!set.insert(b));
        assert!(set.insert(c));
        assert_eq!(set.len(), 2);

        let mut ids = [
            ShellId::from_entity(EntityId::new(2, 0)),
            ShellId::from_entity(EntityId::new(1, 9)),
        ];
        ids.sort();
        assert_eq!(ids[0].entity(), EntityId::new(1, 9));
    }
}
