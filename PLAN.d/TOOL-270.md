### TOOL-270 -- A ContourLabel option that fails to parse (Height=tall) is a console log::warn, not a user-facing sentence: ToolError lives in command/tools/mod.rs, which no tool row owns, so a tool cannot compose a refusal in its own terms. Add a generic BadOption{key,typed} ToolError variant so any tool's set_option can refuse audibly … done 2026-08-15

Filed by parhelion.20260815-123526-7f1 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `TOOL-264` gave `ContourLabel` two options (`Height=`,
`Decimals=`). A value that fails to parse — `Height=tall`, `Decimals=few` —
is dropped with a `log::warn` in
[`contour_label.rs`](crate/src/command/tools/contour_label.rs#fn set_option),
so the user who typed it sees the label mint at the old style with no
sentence saying why; the refusal is only in the browser console. The honest
surface is a `ToolError`, and that enum lives in
[`command/tools/mod.rs`](crate/src/command/tools/mod.rs#pub enum ToolError),
which no tool-implementation row owns — `TOOL-264` could not add a variant
without exceeding its `files:` column, so the sentence was never writable.

**What done looks like.** One additive `ToolError::BadOption { key: String,
typed: String }` (or the same shape under a better name) whose `Display`
reads `<key>= expects a <what>, got `<typed>``, produced from
`ContourLabel`'s `set_option`-capture when a parse fails — carried to
`commit`, which returns it instead of minting, so `settle` reports the
sentence the way every other refusal reaches the user. The variant is
generic (not `ContourLabel`-specific) so the next tool with an option
refuses the same way; the `log::warn` drops in `contour_label.rs` go away.
Host test: `Height=tall` refuses the run with the typed text quoted, and no
label mints.

**What it must do not.** Not a per-tool variant — one shape any tool's option
can use, or the enum grows a variant per option. Not a change to
`Tool::set_option`'s signature (the refusal travels inside the tool to
`commit`, the way `ContourLabel` already carries its captured text there).
Not a `session.rs` change: the session's own `set_option` is the registry's
resolver and stays untouched — this is the tool's read of a value the
session already recorded.

**The extension it leaves room for (D12).** Every future tool that takes a
typed option (`Offset Distance=`, a Phase 3 tool's keyword argument) refuses
through this one variant rather than growing its own — named, and the reason
the variant is generic today.
