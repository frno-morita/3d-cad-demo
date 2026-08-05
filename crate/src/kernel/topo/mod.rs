//! B-rep topology: `Vertex`/`Edge`/`Loop`/`Face`/`Shell`/`Solid` held in
//! generational arenas and referenced by [`id::EntityId`], never by index or
//! `Rc<RefCell<>>` (`AGENTS.md` invariant 7).
//!
//! Owned by task `0.4`, except [`id`] which is task `0.3`. `0.4` is
//! **single-agent by design** — splitting it produces exactly the inconsistent
//! invariants [`validate`] exists to catch.

pub mod id;
pub mod validate;
