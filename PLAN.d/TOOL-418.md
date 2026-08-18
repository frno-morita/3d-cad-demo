### TOOL-418 -- Re-point dispatch's two document-fact pushes at Session::set_document_facts (TOOL-290): commands.rs:996-1005 sets display unit and georef by hand, so a third fact wired at the kernel constructor would reach the headless driver and silently not the seat … done 2026-08-18

Filed by moonbow.20260817-194449-0ed on 2026-08-17 via `task.sh file` (TOOL-98),
finishing TOOL-290. Deps: TOOL-358 — the ordering edge for `commands.rs`, whose
other two claimants (TOOL-343, TOOL-358) this row must be sequenced behind; it
is not a functional dependency.

**The evidence.** `App::dispatch` pushes the two document facts input
resolution needs by hand, one setter each, on the one path that hands text to
the parser: `set_display_unit(self.state.document.display_unit())` then
`set_georef(self.state.document.georef().cloned())`
(`crate-wasm/src/wasm_api/commands.rs`, adjacent statements at the head of
`dispatch`, around lines 996-1005 as of cf26ce6). TOOL-290 landed the kernel's
one-call form of exactly those two lines —
`crate/src/command/session.rs#fn set_document_facts`, which
`Session::from_document` is built on — so the *set* of facts is now written
down in the kernel AND, separately, at the boundary. A third fact (a document
angle convention, a second georef leg) added to the kernel call reaches the
headless driver of TOOL-295 and silently not the seat, which is a 1000x-class
mis-resolution in the surface the user actually types into.

**What done looks like.** `dispatch`'s two setter statements are one
`self.session.set_document_facts(&self.state.document);` — same position, same
per-event timing, the surrounding comment kept and re-pointed at the kernel
function (the comment carries the load-bearing reason: per event, not cached,
because undo/load/newDocument/`Units`/`SiteLocation` each change the fact).
Every existing test stays green; nothing in the kernel changes.

**What it must not do.** Do not move the call: `App::answer` deliberately does
NOT wire facts (a click arrives already resolved, with no text and no unit to
read it in — the comment says so). Do not switch the seat to
`Session::from_document`: the session is constructed once in
`crate-wasm/src/wasm_api/app.rs#fn create` and the document is replaced by undo
and by loads,
so per-event telling is the seat's correct shape. Do not touch the active
CPlane here — it is session state (D38), not a document fact, and
`set_document_facts` deliberately leaves it alone.

**The extension it leaves room for (D12).** The point of the row *is* the
extension: one call site for "every document fact resolution reads", so the
next fact is wired once. No new API — the kernel function already exists and is
tested.
