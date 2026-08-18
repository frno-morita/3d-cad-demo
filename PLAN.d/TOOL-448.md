### TOOL-448 -- RecipeEdit + Param grammar verbs: typed command twin of the ObjectPanel replace_recipe edit (address element by Name=, one undo record, refusal relays RegenError) -- MUST land before TOOL-297 freezes the grammar (297 gains this dep); the panel write path becomes the last mutation no script can spell (comp-design seat, 2026-08-18 committee)

Filed by svalbard.20260818-060709-493 on 2026-08-18 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The ObjectPanel's parametric edit —
`crate-wasm/src/wasm_api/objects.rs#fn set_recipe_sweep_z` — was, until this
row, the one mutation the whole app makes that no script can spell. Every
other write is already a typed command: `Box`, `Wall`, `Move`, `Copy`,
`SetProperty`, the `Levels` verbs. The panel edit alone lives behind a
pointer — select a derived element, retype its height, commit — and it is a
real mutation (one undo record through `Document::replace_recipe`,
`7.3`). The 2026-08-18 committee's comp-design seat named this the blocker
for `TOOL-297`'s grammar freeze: a machine-readable grammar that cannot spell
a whole verb family is frozen incomplete. `TOOL-297`'s row records the
committee's exact fallback — "grammar v1 must be able to spell the
RecipeEdit/Param verb family before the freeze, **or version-reserve their
spellings via RESERVED_TOKENS**" — and this row takes both halves of it.

The row's declared `files:` (`registry.rs`, `session.rs`) could not hold the
verb: `crate/src/command/tools/mod.rs` states tools extend those two files
*by consumption and never edit them*, and every typed verb lives as a `Tool`
in a `command/tools/*.rs` file — the one-undo-record structure is the
runner's, not the session's. The user ordered "ship a real RecipeEdit tool"
and then "Register at the boundary too", so the row's `files:` was amended
in-row (TOOL-305 route) to add `command/tools/recipe_edit.rs`,
`command/tools/mod.rs`, and the one-line boundary registration in
`crate-wasm/src/wasm_api/commands.rs` — the last contested only by BLOCKED
rows (TOOL-415/418/419/508) that all already dep on this one.

**What done looks like.** A new tool, `crate/src/command/tools/recipe_edit.rs`
(`RecipeEditTool`), spelling the panel's exact edit: `Name=` addresses the
derived element by prefix (`SetProperty`'s `resolve_element` pattern, IFC
class as the unnamed label, ambiguous prefix a refusal naming candidates),
`Height=` is the new sweep z (a length in the display unit, `1.7`, stored in
metres, D8). One-shot and options-driven (`begin` → `Step::Commit`), so the
runner's one-undo-record rule applies structurally — exactly one Ctrl+Z,
matching the panel. `commit` clones the carried recipe, retypes only the
sweep z (x and y read back, never retyped — the leaning-wall extension stays
editable), and hands it to `Document::replace_recipe`. A refused rebuild
relays `RegenError` whole through a new `ToolError::Regen` variant — the
element keeps the recipe and the solid it had (`7.3`'s totality), nothing is
recorded, nothing needs undoing. An authored element is refused
`NotDerived` by name (D25). The tool is registered at the boundary
(`command_registry`), added to `session.rs`'s `SCRIPT_RUNNABLE` (so a
headless script may drive it), and the registry-reachability gate is green.
The `Param` half — no model exists for it until TOOL-449 — is
version-reserved via a new `RESERVED_TOKENS` entry (`Param`), the committee's
recorded fallback, so `TOOL-297`'s freeze ships without waiting on the
parameter model.

**What it must do.** Own the verb and its registration; the committee's
ordering constraint (this before TOOL-297) is preserved as TOOL-297's dep on
this row, and the `TOOL-295 <> TOOL-448` waiver stands untouched.

**What it must not do.** No `Param` behaviour — there is no parameter model
to edit, and inventing one would pre-empt TOOL-449's own row; the reservation
is the honest placeholder, claimed by TOOL-449 the day the model lands. No
full-sweep-vector edit (x, y, z as three keys): the one recipe the app mints
today sweeps straight along Z, and the vector surface arrives with the
leaning wall it describes — additive then, premature now. No second
addressing scheme: `Name=` by prefix is the one every edit verb uses. No edit
to `7.3`'s model door (`Document::replace_recipe`), which is consumed, never
changed — the same rule `tools/mod.rs` states for `session.rs`.

**The extension it leaves room for (D12).** Named and on the board, not
speculation: (1) the full sweep vector — when `extrude`'s reserved
leaning-wall lands, `Height=` gains `SweepX=`/`SweepY=`/`SweepZ=` siblings,
one option key plus one recipe write each, backwards-compatible; (2) a second
recipe operation — `Recipe::revolution` (TOOL-155's reserved sibling) spells
its own parameters (axis, angle) the same `Name=` + option way; (3) TOOL-449
claims the reserved `Param` token, and the parameter verbs (`add`/`set`/
`list`) extend the same grammar the freeze then covers. The row leaves room
by keeping the parameter surface open (a new slot is one option key) and by
reserving rather than withdrawing the `Param` spelling — accepting a form
later is backwards-compatible, withdrawing one is not (D12).
