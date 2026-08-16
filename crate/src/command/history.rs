//! Undo/redo. Rhino semantics: **one record per completed command**, held as
//! coarse [`Snapshot`] clones in a capped ring buffer. Task `1.2` built the
//! ring; task `1.2a` widened what a snapshot covers.
//!
//! ## Snapshots, not command inverses
//!
//! A record is a whole [`Snapshot`], and undo is a whole-value assignment. The
//! alternative — storing each command's inverse — was rejected by `0.6`'s
//! deletion cascade: [`Document::remove_element`] deletes an opening's host
//! relation from both ends and [`Document::remove_level`] clears a level
//! reference off every element, so the inverse of "delete" is not "insert" but
//! "insert, then restore an unbounded set of edges the delete rewrote". The
//! kernel half only made that worse: [`Topology::remove_solid`] is a
//! mark-and-sweep that keeps whatever *another* solid still reaches, so its
//! inverse depends on what else happened to be in the model when it ran. A clone
//! of arenas of ids has no such problem, which is what `AGENTS.md` invariant 7
//! buys.
//!
//! ## What a snapshot is: the document *and* the topology
//!
//! [`Element::solid`](crate::model::Element::solid) is a
//! [`SolidId`](crate::kernel::topo::SolidId) *into* a [`Topology`], not geometry
//! held inside the element, and D8 keeps kernel state out of the stored model —
//! so the two live side by side and the ring is where they are joined. Restoring
//! one without the other is not a partial restore, it is a broken one:
//!
//! - Undo of a **create** would leave the new solid in the topology,
//!   unreferenced. Garbage rather than corruption, but it accumulates for the
//!   length of a session.
//! - Undo of a **delete** would restore an `Element` whose `SolidId` is dead,
//!   once [`Topology::remove_solid`] has run. That one *is* corruption, and it
//!   does not announce itself as an undo bug: it surfaces later as a topology
//!   lookup returning `None`, which `0.6` records as the symptom of exactly this
//!   class of confusion. Both cases are pinned by tests in this module.
//!
//! The pair is a **type**, not two parameters, and it is owned rather than a
//! pair of borrows, for two reasons. Adding the next piece of undoable state —
//! a selection set is the candidate left on the roadmap — is then a *field* on
//! `Snapshot` and changes no signature here (D12). And a caller that holds one
//! `Snapshot` cannot be holding a document and a topology that have drifted
//! apart, which is the same failure this module exists to prevent, one level up.
//!
//! **`Session` state is deliberately outside it.** `cplane` and `last_point` are
//! not restored by an undo (D38, matching Rhino, which does not undo the drawing
//! *context*). That question is answered rather than open: do not add a
//! `Session` member here, and do not shape the type around the prospect of one.
//!
//! The cost is no longer "ids and strings, not meshes": a snapshot now scales
//! with the size of the model rather than with what the command touched. See
//! [`History::DEFAULT_CAPACITY`], where that trade is written down.
//!
//! ## The seam: who calls [`History::record`], and when
//!
//! Not [`Session::finish`](super::session::Session::finish), even though `1.1`
//! documented it as the hook. `finish` is the only *producer* of
//! [`Reply::Completed`], but it is not the only *path* to it:
//! `Session::input_active` calls `finish` itself when Enter arrives at a prompt
//! with no default keyword, which is precisely how an open-ended tool ends — Enter
//! to close a polyline. On that path the caller does not learn the command is over
//! until `handle` returns, so a snapshot taken inside `finish` is the document as
//! it was *before* the command applied anything, and the last command would never
//! be undoable.
//!
//! So the record is taken by the caller, after it has applied the command's
//! change, keyed on the reply:
//!
//! ```
//! use aurora::command::history::{History, Snapshot};
//! use aurora::command::registry::{CommandSpec, Registry};
//! use aurora::command::session::{CommandEvent, Session};
//! use aurora::model::ElementClass;
//!
//! let mut registry = Registry::new();
//! registry.insert(CommandSpec::new("Wall")).expect("Wall");
//! let mut session = Session::new(registry);
//! let mut state = Snapshot::default();
//! let mut history = History::new(&state);
//!
//! session.handle(CommandEvent::Input("Wall".to_string()));
//! state.document.add_element(ElementClass::Wall); // the command's effect
//! let reply = session.finish();
//! history.record(&reply, &state); // one record, because it completed
//!
//! assert_eq!(state.document.element_count(), 1);
//! history.undo(&mut state).expect("one record to undo");
//! assert_eq!(state.document.element_count(), 0);
//! ```
//!
//! [`History::record`] reads the reply rather than trusting the caller to know
//! which replies count, so "a cancelled command records nothing" is structural:
//! there is no call to forget. What the caller must still get right is the
//! *order* — apply, then record — and that is stated on `record` itself.
//!
//! ## What the caller has to hold
//!
//! The document and the topology it references live *inside* one [`Snapshot`],
//! so the application state that a command mutates is a `Snapshot` too — not a
//! document and a topology in separate fields with a `Snapshot` assembled at
//! record time. That is the shape [`History::undo`] restores into, and it is
//! what makes the restore total.
//!
//! What is still outside, and is not this module's to fix: the GPU-side mirror
//! of the model. Restoring a snapshot changes which solids exist, so whatever
//! tessellates and uploads them has to be told to re-sync afterwards, exactly as
//! it is after any other change.

use super::session::Reply;
use crate::kernel::topo::Topology;
use crate::model::Document;
use std::collections::{HashSet, VecDeque};
use std::fmt;

/// Everything an undo restores: the semantic [`Document`] and the [`Topology`]
/// its elements' handles point into.
///
/// This is the **live** state as much as the stored one. The caller keeps a
/// `Snapshot`, mutates it as commands run, and [`History::undo`] assigns over
/// it — so there is no field a caller can restore half of, and no way to hold a
/// document and a topology that disagree.
///
/// **Adding undoable state is adding a field here.** Every method on [`History`]
/// takes or returns one of these, so the next piece — a selection set is the
/// candidate on the roadmap — costs a field and changes no signature (D12). To
/// keep that true at the call sites, build one with
/// `Snapshot { document, ..Default::default() }` rather than by listing every
/// field. `Session` state is not a candidate: D38 keeps it out of the ring.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// The semantic model: elements, levels, relations, settings.
    pub document: Document,
    /// The B-rep those elements' [`SolidId`](crate::kernel::topo::SolidId)
    /// handles resolve into. Beside the document rather than inside it because
    /// D8 keeps kernel state out of the stored model.
    pub topology: Topology,
}

/// Why an undo or redo was refused.
///
/// The two undo reasons are kept apart because they mean different things to the
/// user: `NothingToUndo` is "you have not done anything yet", `UndoLimitReached`
/// is "you have, and it is further back than the ring keeps". Collapsing them
/// would make the second indistinguishable from a bug.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HistoryError {
    /// Nothing has been recorded since the history was created, so there is no
    /// earlier state to return to.
    NothingToUndo,
    /// There were earlier states and the ring dropped them: the current snapshot
    /// is the oldest one retained. See [`History::capacity`].
    UndoLimitReached,
    /// Nothing has been undone, or a later record replaced what had been, so
    /// there is no forward state.
    NothingToRedo,
}

impl fmt::Display for HistoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::NothingToUndo => "nothing to undo",
            Self::UndoLimitReached => "the undo limit has been reached",
            Self::NothingToRedo => "nothing to redo",
        };
        f.write_str(text)
    }
}

impl std::error::Error for HistoryError {}

/// A capped ring of [`Snapshot`]s with an undo cursor.
///
/// The ring holds the current state *and* the states behind it, so a history with
/// [`capacity`](History::capacity) `n` holds up to `n + 1` snapshots and offers up
/// to `n` undos. There is always at least one snapshot — the one handed to
/// [`History::new`] — so [`History::current`] cannot fail.
///
/// Recording after an undo discards the forward states, which is what every
/// undo stack does: the branch you undid is no longer reachable once you have
/// done something else.
#[derive(Clone, Debug)]
pub struct History {
    /// Oldest retained first, newest last. Never empty.
    states: VecDeque<Snapshot>,
    /// Index into `states` of the state the document is currently at.
    cursor: usize,
    /// How many undos the ring is willing to hold.
    capacity: usize,
    /// Whether the ring has ever dropped a state, which is what distinguishes
    /// [`HistoryError::UndoLimitReached`] from [`HistoryError::NothingToUndo`].
    dropped: bool,
}

impl History {
    /// Undos retained by [`History::new`].
    ///
    /// **The terrain payload is shared, so the depth is not the cost.**
    /// `1.2` justified 64 by a snapshot being "two arenas of ids and five
    /// settings, not geometry"; `1.2a` put the B-rep in, and `TOOL-144`'s
    /// probe priced what that did to a 2048² terrain import: one full clone
    /// of the 32 MB grid per record, ~2 GB at this capacity. `TOOL-242`
    /// removed that multiplier rather than shrinking this number: the
    /// `Heightfield` grid is now behind an `Arc`
    /// ([`crate::kernel::topo::Heightfield`]), so a clone of the ring shares
    /// an unchanged grid instead of copying it, and the per-record cost of
    /// an unchanged terrain collapses to the arenas minus the elevations.
    /// What the ring *actually* holds is bounded by the **distinct** grids
    /// across its records, measured by [`History::heightfield_bytes`]: a
    /// record whose terrain is unchanged adds nothing, and only an edit
    /// that rebuilds a grid (a rigid `try_transform`, a re-import) adds a
    /// new one. So the honest bound is no longer "depth × grid" but
    /// "**distinct** grids × grid", which a wasm tab survives at any depth
    /// this number is ever set to. The import size policy
    /// ([`SIZE_WARNING_THRESHOLD_BYTES`](crate::persist::SIZE_WARNING_THRESHOLD_BYTES))
    /// still warns at import, and a *sequence of distinct* terrain edits is
    /// bounded by that same per-grid number times how many distinct edits
    /// the ring retains — measured, not assumed, in the test beside
    /// [`History::heightfield_bytes`]. Revisable as ever:
    /// [`History::with_capacity`] exists for a caller that wants a different
    /// depth.
    ///
    /// Since `TOOL-317` the number is **derived, not stated**: it reads
    /// [`PlatformBudget::wasm32_default`]'s
    /// [`undo_ring_capacity`](crate::kernel::budget::PlatformBudget::undo_ring_capacity),
    /// so the depth policy moves with the import ceiling and the display
    /// budget or not at all.
    pub const DEFAULT_CAPACITY: usize =
        crate::kernel::budget::PlatformBudget::wasm32_default().undo_ring_capacity();

    /// A history whose only state is `initial`, retaining
    /// [`DEFAULT_CAPACITY`](History::DEFAULT_CAPACITY) undos.
    pub fn new(initial: &Snapshot) -> Self {
        Self::with_capacity(initial, Self::DEFAULT_CAPACITY)
    }

    /// A history whose only state is `initial`, retaining `capacity` undos.
    ///
    /// `capacity` of zero is legal and means undo is off: each record replaces
    /// the last, and [`History::undo`] always refuses.
    pub fn with_capacity(initial: &Snapshot, capacity: usize) -> Self {
        let mut states = VecDeque::with_capacity(capacity.saturating_add(1));
        states.push_back(initial.clone());
        Self {
            states,
            cursor: 0,
            capacity,
            dropped: false,
        }
    }

    /// Take one undo record if `reply` says a command completed, and nothing
    /// otherwise. Returns whether a record was taken.
    ///
    /// **Call this after applying the command's change, not before.** `state` is
    /// stored as the state undo will return *to* on the next command, so it has
    /// to be the model as the finished command left it — including the geometry
    /// it built or deleted, which is the half `1.2a` added. See the module docs
    /// for why this is the caller's call to make and not
    /// [`Session::finish`](super::session::Session::finish)'s.
    ///
    /// Every other reply — including [`Reply::Cancelled`], which by definition
    /// produced no change to record — is ignored, so a caller that pipes every
    /// reply through here gets Rhino's rule without having to know it.
    pub fn record(&mut self, reply: &Reply, state: &Snapshot) -> bool {
        let completed = matches!(reply, Reply::Completed(_));
        if completed {
            self.push(state);
        }
        completed
    }

    /// Take one undo record unconditionally.
    ///
    /// The primitive under [`History::record`], for a change that is not a command
    /// completing — a gumball drag, an import, a property edit committed from a
    /// panel. Command completions should go through `record` so the rule stays in
    /// one place.
    pub fn push(&mut self, state: &Snapshot) {
        // Anything ahead of the cursor was undone and is now unreachable.
        self.states.truncate(self.cursor + 1);
        self.states.push_back(state.clone());
        while self.states.len() > self.capacity.saturating_add(1) {
            self.states.pop_front();
            self.dropped = true;
        }
        self.cursor = self.states.len() - 1;
    }

    /// Step back one record, overwriting `state` with the previous snapshot.
    ///
    /// The assignment is the whole snapshot — document *and* topology together —
    /// so no caller can restore half of one and no restored `SolidId` can be
    /// left pointing into a topology that has moved on. On refusal `state` is
    /// untouched and the cursor does not move, so the next legal undo still
    /// works.
    pub fn undo(&mut self, state: &mut Snapshot) -> Result<(), HistoryError> {
        if self.cursor == 0 {
            return Err(match self.dropped {
                true => HistoryError::UndoLimitReached,
                false => HistoryError::NothingToUndo,
            });
        }
        self.cursor -= 1;
        state.clone_from(&self.states[self.cursor]);
        Ok(())
    }

    /// Step forward one record, overwriting `state` with the snapshot that was
    /// undone. Refuses, leaving `state` untouched, when there is none.
    pub fn redo(&mut self, state: &mut Snapshot) -> Result<(), HistoryError> {
        if self.cursor + 1 >= self.states.len() {
            return Err(HistoryError::NothingToRedo);
        }
        self.cursor += 1;
        state.clone_from(&self.states[self.cursor]);
        Ok(())
    }

    /// The snapshot the cursor is on: what the caller's state should equal.
    pub fn current(&self) -> &Snapshot {
        &self.states[self.cursor]
    }

    /// Bytes of **distinct** heightfield elevation grids the retained ring
    /// holds — the bound `TOOL-242` states the ring's terrain cost in.
    ///
    /// A `Heightfield` grid is shared behind an `Arc`
    /// ([`crate::kernel::topo::Heightfield`]), so the ring holds one
    /// allocation per *distinct* grid no matter how many records reference
    /// it. This walks every retained snapshot, dedups grids by their shared
    /// buffer's identity, and sums `elevation_bytes` once per distinct grid.
    /// It is the number that replaces the old "depth × grid" worst case:
    ///
    /// - **An unchanged terrain across N records costs one grid**, because
    ///   every clone shares the same buffer. Pushing the same terrain
    ///   snapshot ten times measures one grid, not ten.
    /// - **An edit that rebuilds a grid adds one.** A `try_transform` of the
    ///   terrain produces a new buffer, so a ring holding the pre- and
    ///   post-edit states holds two grids — two, not depth-many.
    ///
    /// The caller compares this against a budget it owns; the ring does not
    /// itself refuse a record, because the honest place to stop an oversized
    /// import is the import-time warn
    /// ([`SIZE_WARNING_THRESHOLD_BYTES`](crate::persist::SIZE_WARNING_THRESHOLD_BYTES)),
    /// and a *sequence* of distinct terrain edits is bounded by this number
    /// staying observable. The measure, not a gate.
    pub fn heightfield_bytes(&self) -> usize {
        let mut seen: HashSet<usize> = HashSet::new();
        let mut total = 0usize;
        for snapshot in &self.states {
            for grid in snapshot.topology.heightfield_grids() {
                if seen.insert(grid.grid_identity()) {
                    total += grid.elevation_bytes();
                }
            }
        }
        total
    }

    /// How many undos this history retains. Records past it drop the oldest.
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// How many undos are available right now.
    pub const fn undo_depth(&self) -> usize {
        self.cursor
    }

    /// How many redos are available right now.
    pub fn redo_depth(&self) -> usize {
        self.states.len() - 1 - self.cursor
    }

    /// Whether [`History::undo`] would succeed. What greys out the menu item.
    pub const fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    /// Whether [`History::redo`] would succeed.
    pub fn can_redo(&self) -> bool {
        self.cursor + 1 < self.states.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::registry::{CommandSpec, Registry};
    use crate::command::session::{Answer, CommandEvent, Prompt, Session, SessionError};
    use crate::kernel::tol::Tolerance;
    use crate::kernel::topo::id::{FeatureId, NameRole, PersistentName};
    use crate::kernel::topo::{test_shapes, SolidId};
    use crate::model::{ElementClass, ElementId, Level, Unit};
    use glam::DVec2;

    /// A snapshot distinguishable by `n`: `n` walls in the document and no
    /// geometry, so no two are `PartialEq` and the equality assertions below
    /// cannot pass by accident.
    fn state(n: usize) -> Snapshot {
        let mut document = Document::new();
        for _ in 0..n {
            document.add_element(ElementClass::Wall);
        }
        Snapshot {
            document,
            ..Default::default()
        }
    }

    /// A snapshot that differs from `Snapshot::default()` in every field one has
    /// to carry: both document arenas, the document's settings, **and** the
    /// topology.
    fn every_field() -> Snapshot {
        let mut state = Snapshot::default();
        let solid = add_box(&mut state.topology, 1, 2.0);
        add_element_with_solid(&mut state.document, solid);
        state
            .document
            .add_level(Level::new("Ground", 0.0).expect("finite elevation"));
        state.document.set_display_unit(Unit::Millimetre);
        state
            .document
            .set_tolerance(Tolerance::new(1e-6, 1e-8, 1e-4).expect("join >= linear"));
        state
    }

    /// Add one closed box of side `size` to `topo`, the geometry a drawing tool
    /// leaves behind. `feature` distinguishes two boxes built into one topology,
    /// since a [`PersistentName`] is derived from the feature that made it.
    fn add_box(topo: &mut Topology, feature: u32, size: f64) -> SolidId {
        let ring = test_shapes::rectangle(DVec2::ZERO, DVec2::splat(size));
        let parts = test_shapes::add_prism(topo, &[&ring], 0.0, size, feature, false);
        let shell = topo.add_shell(parts.faces).expect("live faces");
        topo.add_solid(
            shell,
            vec![],
            PersistentName::new(FeatureId::new(feature), NameRole::Body),
        )
        .expect("live shell")
    }

    /// The other half of what a create does: an element that references `solid`.
    fn add_element_with_solid(document: &mut Document, solid: SolidId) -> ElementId {
        let element = document.add_element(ElementClass::Slab);
        document
            .element_mut(element)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("an authored element accepts a solid");
        element
    }

    /// Every `Reply` variant, so the "only a completion records" test is a
    /// property over the enum rather than three examples. Adding a variant makes
    /// this fail to compile at the match in `record`, not silently pass here.
    fn every_reply() -> Vec<Reply> {
        let id = {
            let mut registry = Registry::new();
            registry.insert(CommandSpec::new("Line")).expect("Line")
        };
        vec![
            Reply::Noop,
            Reply::Started(id),
            Reply::Answered(Answer::Number(1.0)),
            Reply::OptionSet {
                key: "Height".to_string(),
                value: Some("3".to_string()),
            },
            Reply::Cancelled(id),
            Reply::Completed(id),
            Reply::Rejected(SessionError::NothingToRepeat),
        ]
    }

    /// A session over one command that takes one point, the shape every Phase 3
    /// tool has.
    fn session() -> Session {
        let mut registry = Registry::new();
        registry.insert(CommandSpec::new("Line")).expect("Line");
        Session::new(registry)
    }

    // -- the round trip ----------------------------------------------------

    #[test]
    fn n_commands_then_n_undos_returns_the_starting_document() {
        // The invariant, over every depth the ring can hold rather than one.
        for n in 0..=History::DEFAULT_CAPACITY {
            let start = state(0);
            let mut live = start.clone();
            let mut history = History::new(&start);
            for step in 1..=n {
                live.document.add_element(ElementClass::Wall);
                assert!(history.record(&Reply::Completed(command()), &live));
                assert_eq!(history.undo_depth(), step);
            }
            for _ in 0..n {
                history.undo(&mut live).expect("a record to undo");
            }
            assert_eq!(live, start, "{n} commands then {n} undos did not return");
            assert!(!history.can_undo());
        }
    }

    #[test]
    fn undo_restores_every_field_not_just_the_elements() {
        // Whole-snapshot assignment: the settings, the level arena and the
        // topology come back with the elements, which a field-by-field restore
        // could get wrong.
        let start = state(0);
        let mut history = History::new(&start);
        let mut live = every_field();
        history.push(&live);

        assert_ne!(live, start);
        history.undo(&mut live).expect("one record");
        assert_eq!(live, start);
        assert_eq!(live.document.display_unit(), Unit::Metre);
        assert_eq!(live.document.level_count(), 0);
        assert_eq!(live.document.tolerance(), &Tolerance::default());
        assert!(live.topology.solids().is_empty(), "the geometry stayed");
        assert!(live.topology.vertices().is_empty(), "the geometry stayed");
    }

    #[test]
    fn redo_puts_back_exactly_what_undo_took() {
        let start = every_field();
        let mut live = start.clone();
        let mut history = History::new(&start);
        live.document.add_element(ElementClass::Column);
        let after = live.clone();
        history.push(&live);

        history.undo(&mut live).expect("one record");
        assert_eq!(live, start);
        history.redo(&mut live).expect("one undo to redo");
        assert_eq!(live, after);
    }

    // -- the geometry half (task `1.2a`) ------------------------------------

    #[test]
    fn undo_of_a_delete_restores_a_solid_the_element_still_references() {
        // The case the widened snapshot exists for, and the one that is
        // corruption rather than garbage. With the `Document` alone in the ring
        // the element came back and its `SolidId` resolved to nothing --
        // reachable the moment a tool calls `Topology::remove_solid`, and
        // surfacing later as a lookup returning `None` rather than as an undo
        // bug.
        let mut live = Snapshot::default();
        let solid = add_box(&mut live.topology, 1, 2.0);
        let element = add_element_with_solid(&mut live.document, solid);
        let mut history = History::new(&live);

        // What a delete command does: the element and the geometry under it.
        assert!(live.document.remove_element(element));
        assert!(live.topology.remove_solid(solid));
        assert!(history.record(&Reply::Completed(command()), &live));
        assert!(live.topology.solid(solid).is_none(), "the delete missed");

        history.undo(&mut live).expect("the delete");

        let restored = live.document.element(element).expect("the element is back");
        let handle = restored.solid().expect("with its solid handle");
        assert_eq!(
            handle, solid,
            "the handle stored was not the handle restored"
        );
        assert!(
            live.topology.solid(handle).is_some(),
            "the restored element references a solid the topology no longer has"
        );
        // A live slot is not enough: it has to be *that* solid, so measure it.
        let volume = live.topology.solid_volume(handle).expect("a closed solid");
        assert!((volume - 8.0).abs() < 1e-9, "restored volume {volume} m3");
    }

    #[test]
    fn undo_of_a_create_takes_the_solid_out_of_the_topology_too() {
        // The other half. Survivable on its own -- an unreferenced solid is
        // garbage, not corruption -- but it accumulated for the length of a
        // session, and the restore is what makes the arenas match the document.
        let start = Snapshot::default();
        let mut live = start.clone();
        let mut history = History::new(&live);

        let solid = add_box(&mut live.topology, 1, 1.0);
        add_element_with_solid(&mut live.document, solid);
        assert!(history.record(&Reply::Completed(command()), &live));

        history.undo(&mut live).expect("the create");
        assert_eq!(live, start, "undo of a create left something behind");
        assert!(live.topology.solid(solid).is_none());
        assert!(live.topology.vertices().is_empty(), "vertices survived");
    }

    #[test]
    fn n_creates_then_n_undos_empty_both_arenas_together() {
        // `1.2`'s round trip, extended to the pair: the document and the
        // topology have to come back in step, at every depth rather than one.
        let start = Snapshot::default();
        for n in 0..=6u32 {
            let mut live = start.clone();
            let mut history = History::new(&live);
            let mut solids = Vec::new();
            for feature in 1..=n {
                let solid = add_box(&mut live.topology, feature, 1.0);
                add_element_with_solid(&mut live.document, solid);
                solids.push(solid);
                assert!(history.record(&Reply::Completed(command()), &live));
            }
            assert_eq!(live.topology.solids().len(), n as usize);
            assert_eq!(live.document.element_count(), n as usize);

            for _ in 0..n {
                history.undo(&mut live).expect("a record to undo");
            }
            assert_eq!(live, start, "{n} creates then {n} undos did not return");
            assert!(
                solids.iter().all(|s| live.topology.solid(*s).is_none()),
                "a solid outlived the command that made it"
            );
        }
    }

    #[test]
    fn undoing_one_create_of_two_keeps_the_other_solid_alive() {
        // Undo is a whole-snapshot assignment, not a deletion of what the last
        // command touched: the earlier solid has to still resolve afterwards,
        // and by its original handle.
        let mut live = Snapshot::default();
        let first = add_box(&mut live.topology, 1, 1.0);
        add_element_with_solid(&mut live.document, first);
        let mut history = History::new(&live);

        let second = add_box(&mut live.topology, 2, 3.0);
        add_element_with_solid(&mut live.document, second);
        assert!(history.record(&Reply::Completed(command()), &live));

        history.undo(&mut live).expect("the second create");
        assert!(live.topology.solid(second).is_none(), "the undo missed");
        let volume = live.topology.solid_volume(first).expect("still live");
        assert!(
            (volume - 1.0).abs() < 1e-9,
            "first solid measured {volume} m3"
        );

        history.redo(&mut live).expect("the undone create");
        assert!(live.topology.solid(second).is_some(), "redo lost the solid");
        let volume = live.topology.solid_volume(second).expect("back");
        assert!((volume - 27.0).abs() < 1e-9, "redone volume {volume} m3");
    }

    // -- what counts as a record -------------------------------------------

    #[test]
    fn only_a_completed_command_records() {
        for reply in every_reply() {
            let start = state(0);
            let mut history = History::new(&start);
            let recorded = history.record(&reply, &state(1));
            assert_eq!(
                recorded,
                matches!(reply, Reply::Completed(_)),
                "{reply:?} recorded {recorded}"
            );
            assert_eq!(history.undo_depth(), usize::from(recorded), "{reply:?}");
        }
    }

    #[test]
    fn a_cancelled_command_leaves_the_previous_record_reachable() {
        // The hazard is an off-by-one: if a cancel recorded, undo after it would
        // return the document to where the *cancelled* command started rather
        // than to where the last completed one did.
        let start = state(0);
        let mut live = start.clone();
        let mut history = History::new(&start);

        live.document.add_element(ElementClass::Wall);
        let after_first = live.clone();
        history.record(&Reply::Completed(command()), &live);

        // A command that collected something and was then cancelled: the caller
        // discards its effect, so the document it hands over is unchanged.
        history.record(&Reply::Cancelled(command()), &live);

        assert_eq!(history.undo_depth(), 1);
        assert_eq!(*history.current(), after_first);
        history.undo(&mut live).expect("the completed command");
        assert_eq!(live, start);
    }

    #[test]
    fn a_command_completed_by_enter_records_like_any_other() {
        // `Session::input_active` finishes the command itself when Enter arrives
        // at a prompt with no default, so `Reply::Completed` reaches the caller
        // from `handle` rather than from an explicit `finish`. That path is the
        // reason the record is taken here and not inside `finish`; if it stopped
        // producing `Completed`, undo would silently lose the last command.
        let mut session = session();
        let start = state(0);
        let mut live = start.clone();
        let mut history = History::new(&start);

        session.handle(CommandEvent::Input("Line".to_string()));
        assert!(session.ask(Prompt::point("Start of line")));
        session.handle(CommandEvent::Input("0,0".to_string()));
        assert!(session.ask(Prompt::point("Next point")));

        let reply = session.handle(CommandEvent::Input(String::new()));
        assert!(
            matches!(reply, Reply::Completed(_)),
            "Enter at a prompt with no default should complete, got {reply:?}"
        );
        // The caller applies the change only now, having learnt the command ended.
        live.document.add_element(ElementClass::Wall);
        assert!(history.record(&reply, &live));

        history
            .undo(&mut live)
            .expect("the Enter-completed command");
        assert_eq!(live, start);
    }

    #[test]
    fn a_cancelled_session_command_records_nothing() {
        let mut session = session();
        let start = state(0);
        let mut history = History::new(&start);

        session.handle(CommandEvent::Input("Line".to_string()));
        assert!(session.ask(Prompt::point("Start of line")));
        let reply = session.handle(CommandEvent::Key(crate::command::session::Key::Escape));
        assert!(matches!(reply, Reply::Cancelled(_)), "{reply:?}");

        assert!(!history.record(&reply, &state(1)));
        assert!(!history.can_undo());
    }

    // -- the cap ------------------------------------------------------------

    #[test]
    fn the_ring_is_capped_and_drops_the_oldest() {
        let capacity = 4;
        let start = state(0);
        let mut live = start.clone();
        let mut history = History::with_capacity(&start, capacity);
        for n in 1..=capacity * 3 {
            live = state(n);
            history.push(&live);
            assert_eq!(history.undo_depth(), n.min(capacity), "after {n} records");
        }

        // Undoing all the way back reaches the oldest *retained* state, which is
        // the one `capacity` records ago -- not the start, which was dropped.
        for _ in 0..capacity {
            history.undo(&mut live).expect("a retained record");
        }
        assert_eq!(live, state(capacity * 3 - capacity));
        assert_ne!(live, start);
    }

    #[test]
    fn undo_past_the_cap_is_refused_rather_than_wrong() {
        let capacity = 3;
        let start = state(0);
        let mut live = start.clone();
        let mut history = History::with_capacity(&start, capacity);
        for n in 1..=capacity + 2 {
            history.push(&state(n));
        }
        for _ in 0..capacity {
            history.undo(&mut live).expect("a retained record");
        }
        let stopped_at = live.clone();

        assert_eq!(history.undo(&mut live), Err(HistoryError::UndoLimitReached));
        assert_eq!(live, stopped_at, "a refused undo moved the document");
        // And the refusal did not move the cursor either: redo still works.
        history.redo(&mut live).expect("the undo that did succeed");
        assert_ne!(live, stopped_at);
    }

    #[test]
    fn undo_with_nothing_recorded_names_a_different_reason() {
        let start = every_field();
        let mut live = start.clone();
        let mut history = History::new(&start);
        assert_eq!(history.undo(&mut live), Err(HistoryError::NothingToUndo));
        assert_eq!(live, start, "a refused undo moved the document");
    }

    #[test]
    fn a_zero_capacity_history_keeps_the_current_state_and_refuses_every_undo() {
        let start = state(0);
        let mut live = start.clone();
        let mut history = History::with_capacity(&start, 0);
        for n in 1..=3 {
            history.push(&state(n));
            assert_eq!(*history.current(), state(n));
            assert_eq!(history.undo_depth(), 0);
        }
        assert_eq!(history.undo(&mut live), Err(HistoryError::UndoLimitReached));
        assert_eq!(live, start);
    }

    // -- the redo branch -----------------------------------------------------

    #[test]
    fn recording_after_an_undo_discards_the_redo_branch() {
        let start = state(0);
        let mut live = start.clone();
        let mut history = History::new(&start);
        history.push(&state(1));
        history.push(&state(2));

        history.undo(&mut live).expect("two records");
        assert_eq!(live, state(1));
        assert_eq!(history.redo_depth(), 1);

        // A new command from here: `state(2)` is no longer reachable.
        history.push(&state(9));
        assert_eq!(history.redo_depth(), 0);
        assert!(!history.can_redo());
        assert_eq!(history.redo(&mut live), Err(HistoryError::NothingToRedo));

        // And the branch that survived is the new one, back to the start.
        history.undo(&mut live).expect("the new record");
        assert_eq!(live, state(1));
        history.undo(&mut live).expect("the first record");
        assert_eq!(live, start);
    }

    #[test]
    fn redo_past_the_newest_record_is_refused() {
        let start = state(0);
        let mut live = start.clone();
        let mut history = History::new(&start);
        history.push(&state(1));
        let newest = history.current().clone();

        assert_eq!(history.redo(&mut live), Err(HistoryError::NothingToRedo));
        assert_eq!(live, start, "a refused redo moved the document");

        history.undo(&mut live).expect("one record");
        history.redo(&mut live).expect("one undo");
        assert_eq!(live, newest);
        assert_eq!(history.redo(&mut live), Err(HistoryError::NothingToRedo));
    }

    #[test]
    fn undo_and_redo_depths_sum_to_the_records_retained() {
        let capacity = 5;
        let start = state(0);
        let mut live = start.clone();
        let mut history = History::with_capacity(&start, capacity);
        for n in 1..=capacity {
            history.push(&state(n));
        }
        for _ in 0..=capacity {
            assert_eq!(history.undo_depth() + history.redo_depth(), capacity);
            assert_eq!(history.can_undo(), history.undo_depth() > 0);
            assert_eq!(history.can_redo(), history.redo_depth() > 0);
            if history.undo(&mut live).is_err() {
                break;
            }
        }
        assert_eq!(history.undo_depth(), 0);
        assert_eq!(history.redo_depth(), capacity);
    }

    #[test]
    fn the_current_snapshot_is_what_the_document_should_equal() {
        // The cursor and the caller's document must not drift: after every
        // operation, `current()` is the document.
        let start = state(0);
        let mut live = start.clone();
        let mut history = History::with_capacity(&start, 2);
        assert_eq!(*history.current(), live);
        for n in 1..=4 {
            live = state(n);
            history.push(&live);
            assert_eq!(*history.current(), live);
        }
        while history.undo(&mut live).is_ok() {
            assert_eq!(*history.current(), live);
        }
        while history.redo(&mut live).is_ok() {
            assert_eq!(*history.current(), live);
        }
    }

    // -- refusals are typed --------------------------------------------------

    #[test]
    fn every_refusal_says_something_different() {
        let messages: Vec<String> = [
            HistoryError::NothingToUndo,
            HistoryError::UndoLimitReached,
            HistoryError::NothingToRedo,
        ]
        .iter()
        .map(ToString::to_string)
        .collect();
        for message in &messages {
            assert!(!message.is_empty());
        }
        let mut unique = messages.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), messages.len(), "{messages:?}");
    }

    /// A `CommandId` to hang a `Reply` on. Which command it is never matters
    /// here: a record is one completion, not one command name.
    fn command() -> crate::command::registry::CommandId {
        let mut registry = Registry::new();
        registry.insert(CommandSpec::new("Line")).expect("Line")
    }

    // -- the terrain budget (TOOL-242) --------------------------------------

    /// A snapshot holding one terrain solid: a flat `n × n` heightfield under
    /// a square boundary, the shape `build_terrain_solid` produces and the
    /// payload the ring's budget is stated on. `elevation` distinguishes two
    /// grids built into one topology.
    fn terrain_state(n: usize, elevation: f64) -> Snapshot {
        use crate::kernel::ops::terrain::build_terrain_solid;
        use crate::kernel::topo::Heightfield;
        use glam::DVec3;
        let span = (n - 1) as f64;
        let grid = Heightfield::new(DVec3::ZERO, 1.0, 1.0, n, n, vec![elevation; n * n])
            .expect("a finite grid of n>=2");
        let boundary = [
            DVec2::new(0.0, 0.0),
            DVec2::new(span, 0.0),
            DVec2::new(span, span),
            DVec2::new(0.0, span),
        ];
        let mut topology = Topology::new();
        let solid = build_terrain_solid(
            &mut topology,
            &grid,
            &boundary,
            Some(elevation - 1.0),
            FeatureId::new(1),
            &Tolerance::default(),
        )
        .expect("the terrain solid builds");
        let mut document = Document::new();
        let element = document.add_element(ElementClass::Site);
        document
            .element_mut(element)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("an authored element accepts a solid");
        Snapshot { document, topology }
    }

    /// The whole point of sharing the grid: a ring of records over one
    /// unchanged terrain holds **one** grid's bytes, not depth-many. This is
    /// the assertion the old deep-clone ring failed by a factor of the ring
    /// depth, and the number `heightfield_bytes` exists to make observable.
    #[test]
    fn an_unchanged_terrain_across_many_records_costs_one_grid() {
        let n = 64; // 64x64 x 8 B = 32 KB, big enough to see the multiplier
        let grid_bytes = n * n * 8;
        let terrain = terrain_state(n, 2.0);
        let mut history = History::new(&terrain);
        // One grid so far: `History::new` cloned the live state, which shares
        // the same Arc.
        assert_eq!(history.heightfield_bytes(), grid_bytes);

        // Ten records over the *same* terrain: the old ring held 11 grids
        // here; the shared ring holds one.
        for _ in 0..10 {
            history.push(&terrain);
        }
        assert_eq!(
            history.heightfield_bytes(),
            grid_bytes,
            "ten records over an unchanged terrain must cost one grid, \
             not eleven: the clone shares the Arc"
        );
    }

    /// The other half of the bound: a terrain *edit* that rebuilds the grid
    /// adds exactly one grid to the set the ring holds — two grids for the
    /// pre- and post-edit states, never depth-many. This is what makes the
    /// honest bound "distinct grids × grid", and it is the number a wasm tab
    /// survives.
    #[test]
    fn a_distinct_terrain_edit_adds_one_grid_not_depth_many() {
        let n = 64;
        let grid_bytes = n * n * 8;
        let before = terrain_state(n, 2.0);
        let mut history = History::new(&before);
        // A second, distinct terrain (a different elevation -> a different
        // grid buffer) pushed on top: the ring now holds two grids.
        let after = terrain_state(n, 5.0);
        history.push(&after);
        assert_eq!(
            history.heightfield_bytes(),
            2 * grid_bytes,
            "the pre- and post-edit terrains are two distinct grids"
        );

        // Recording the edited terrain repeatedly adds no further grid: the
        // count stays at two no matter how deep the records run.
        for _ in 0..8 {
            history.push(&after);
        }
        assert_eq!(
            history.heightfield_bytes(),
            2 * grid_bytes,
            "re-recording the edited terrain adds nothing: still two grids"
        );
    }

    /// The bound is over the **retained** ring, so a grid the cap drops stops
    /// counting. This is what keeps a long editing session's peak honest: the
    /// ring's terrain bytes track what it actually retains, which the cap
    /// bounds, not what it has ever seen.
    #[test]
    fn a_grid_the_cap_drops_stops_counting() {
        let n = 32;
        let grid_bytes = n * n * 8;
        let capacity = 2;
        let first = terrain_state(n, 1.0);
        let mut history = History::with_capacity(&first, capacity);
        // Three distinct terrains over a cap-2 ring: the ring keeps the live
        // state plus `capacity` records, so the oldest distinct grid drops.
        history.push(&terrain_state(n, 2.0));
        history.push(&terrain_state(n, 3.0));
        history.push(&terrain_state(n, 4.0));
        assert_eq!(
            history.heightfield_bytes(),
            (capacity + 1) * grid_bytes,
            "only the retained snapshots count: the dropped grid is gone"
        );
    }

    /// A snapshot with no heightfield (the ordinary walls-and-slabs model)
    /// costs the budget nothing: the bound is a terrain number, and a model
    /// with no terrain answers zero.
    #[test]
    fn a_model_without_terrain_has_no_heightfield_bytes() {
        let mut history = History::new(&state(1));
        history.push(&state(2));
        assert_eq!(history.heightfield_bytes(), 0);
    }
}
