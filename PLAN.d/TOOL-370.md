### TOOL-370 -- Rotate command: selection + base point + typed-degrees or two-pick angle through transform_solid (the gumball already proves the kernel path); registration beside Move/Copy + Transform-group button (usability eval P2, user-ordered 2026-08-16)

Filed by vega.20260816-203208-f20 on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Typed/toolbar transforms are Move and Copy only
(`crate-wasm/src/wasm_api/commands.rs`, `src/lib/components/Toolbar.svelte`
Transform group), while the gumball already rotates and scales through the
kernel: full rotate/scale affines in `crate/src/gumball.rs` commit via
`apply_move` -> `transform_solid` (`crate-wasm/src/wasm_api/gumball.rs`). So
rotation exists as an un-typeable gesture with no numeric entry — a
Rhino/AutoCAD user types `ro` in minute five and gets Unknown (2026-08-16
usability evaluation, diagnosis 3; PLAN.md's Phase 3 prose promises
Rotate/Scale/Mirror/Array "as they land").

**What done looks like.** A `Rotate` tool in
`crate/src/command/tools/transform.rs` beside Move/Copy: selection in, base
point, angle as typed degrees or two picks, committed through the same
`transform_solid` path the gumball proves; registered in the command
registry and one line in the Toolbar Transform group. Undo is one record;
refusals are the transform family's existing sentences.

**What it must not do.** Not Scale/Mirror/Array — named follow-ups (Mirror
needs a kernel answer on orientation-reversing transforms, see
`ToolError::Transform`'s doc). No new kernel op: the rotation affine exists.
Do not touch `crate-wasm/src/wasm_api/gumball.rs`.

**The extension it leaves room for (D12).** Scale/Mirror/Array land as
siblings in the same tools module through the same commit path; numeric
entry mid-drag on the gumball (PLAN.md Phase 4 box) reuses the typed-angle
parsing.
