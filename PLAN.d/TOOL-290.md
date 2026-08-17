### TOOL-290 -- Session::from_document host-wiring: display unit, georef, CPlane for headless drivers ... done 2026-08-17

Filed by the 2026-08-16 Innovation evaluation pass (kernel referee row 4;
TOOL-295's run.rs consumes it). Depends on TOOL-289 (shares `tools/runner.rs`).

**The evidence.** The `Session` coroutine deliberately does not hold the
`Document` — so `set_display_unit`/`set_georef`/`set_cplane` must be fed from
the decoded document by whoever constructs the session (session.rs:19,
685-711). A script runner that constructs `Session::new(registry)` bare and
skips this wiring silently MIS-SCALES unit-suffixed answers — the silent
mis-scale hole the kernel referee named. The driver itself needs no new design:
`ToolRunner::handle`/`answer` (runner.rs:228-328) is the machine-advancer, its
`Bench` (runner.rs:568-663) already drives scripted `input("Line")`/`pick()`
runs in tests, and the doc-test at runner.rs:125-158 compiles and runs on the
host. `Answer::{Point(DVec3), Number(f64), Keyword(String)}` (session.rs:285-297)
is fully resolved and source-agnostic by design (`crate/src/command/tools/mod.rs`, the D12-seam module docs).

**What done looks like.** A pure `Session::from_document` (or builder) that
wires display unit, georef and CPlane from a decoded `Document` at construction,
with a host test proving a unit-suffixed typed answer lands at the same world
coordinate the seat would produce. No wasm anywhere in the path.

**What it must not do.** Do not change the Session's document-less design —
the wiring is at CONSTRUCTION, the document stays caller-owned. Do not add pick
support: `answer_with_pick`/`set_pick` (runner.rs:301-328) reads what was under
a canvas click; scripts have no canvas, and pick-driven runs (Door/Window host
pick, opening.rs:31-38) stay unreachable from scripts by typed refusal.

**The extension it leaves room for (D12).** TOOL-295 is the consumer; any
future host driver (a REPL, a benchmark binary) uses the same constructor.

**What shipped (2026-08-17).** `Session::from_document(registry, &Document)`
plus `Session::set_document_facts(&mut self, &Document)` in
`crate/src/command/session.rs` — the constructor is `new` + that one call, so
the *set* of facts is written down once instead of twice. Two facts are wired:
display unit and georef. **The third is a finding, not an omission**: the
ACTIVE CPlane is session state (D38), so no `Document` holds one — what a
document holds is NAMED frames, and a driver starting on one resolves it with
`Document::frame_named` and calls `set_cplane`, with the not-called-that
refusal worded at the caller (TOOL-289's policy seam). Four host tests in
`crate/src/command/tools/runner.rs` drive the real coroutine: the wired driver
draws exactly what the seat's per-event push draws, an unwired one over a
millimetre document is pinned at 1000x wrong, a survey point resolves wired
and is refused bare, and a script on `Level 2` lands at its elevation. The
seat's own two pushes (`crate-wasm/src/wasm_api/commands.rs`, not this row's
file) are unchanged and are the follow-up TOOL-418 re-points.
