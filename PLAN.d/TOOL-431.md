### TOOL-431 -- Named views: NamedView list persisted in the ancillary view chunk (outside identity, D8), save/restore/list via wasm_api/view.rs -- typed-first; toolbox exposure and render queue named as extensions

Filed by prism.20260818-052040-9e4 on 2026-08-18 via `task.sh file` (TOOL-98).
User-ordered (D101 / TOOL-429's programme). Rhino's NamedView is the
parity target: compose a view once, return to it by name, and hand the
list to a batch renderer.

**The evidence.** Exactly one camera survives a session: the ancillary
view chunk stores it (`crate/src/persist/view.rs#where the camera was
left` -- target/yaw/pitch/distance/fov/projection/near/far, one tuple, no
list, no names). The restore-by-shape door already exists for *standard*
views (`crate-wasm/src/wasm_api/view.rs#pub fn set_standard_view`), so
the boundary pattern is proven; what is missing is the user-named list.
An architect setting up presentation angles today re-orbits by hand every
time, and TOOL-430's snapshot can only ever shoot the live camera.

**What done looks like.** A `NamedView` value type (name + exactly the
tuple the view chunk already stores) in `crate/src/camera.rs`, pure and
host-tested; a list of them persisted beside the current camera in the
ancillary view chunk (`crate/src/persist/view.rs`), under the chunk's own
contract -- ancillary, outside identity (D8/P4): saving or deleting a
view never marks the document modified, never moves the revision hash,
and an unreadable list costs the views, never the document. Boundary
doors in `crate-wasm/src/wasm_api/view.rs`: save current camera under a
name, restore by name, delete, list. Typed-first: the doors are the
deliverable; chrome exposure belongs to the toolbox-era rows and is
explicitly not here (the components dir stays untouched, which is what
keeps this row's `files:` clean of the 413/415 chrome set beyond
view.rs itself).

**What it must not do.** Views do not enter `model/document.rs` or the
DOC chunk -- D8's model/view split is the design, and the view chunk's
header states the consequence this row must preserve (a camera move
never forks identity). No new chunk kind unless the existing view
chunk's decode-to-None posture cannot absorb the list -- extend the
chunk it names first. No command-registry registration (registry.rs is
TOOL-419's file; a `NamedView` command can arrive later through the
normal tool route). Restoring a view with a projection the document
never had is still just a camera set -- no validation theatre.

**The extension it leaves room for (D12).** TOOL-430's batch render
queue iterates exactly this list (shoot every named view at print
resolution -- the architect's deliverable set); and D96's paper-space
viewports may one day reference a named view rather than a raw camera,
which is why `NamedView` stays a plain value type with a name key rather
than an arena entity.
