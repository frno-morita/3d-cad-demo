### TOOL-271 -- Section command's success message still says a stored cut "is visible nowhere else until" DXF export -- stale since TOOL-209's ObjectPanel listing; reword it to point at the panel (one sentence, commands.rs perform_section) ... done 2026-08-15

Filed by kimik3.20260815-130137-810 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate-wasm/src/wasm_api/commands.rs`, `perform_section`'s
success message: "section `{typed}` stored — cut at (…), drawn on its own
layer by the next DXF export", and the doc comment above it says the cut "is
visible nowhere else until then". True when TOOL-152 wrote it; stale since
TOOL-209 (done 2026-08-15) put a Sections listing in ObjectPanel, which shows
the stored cut's name and origin on the next model change.

**What done looks like.** The success message and the doc comment name the
panel as where the cut is visible now (DXF export stays mentioned as where it
is *drawn*). A `Section Name=A` run's message no longer claims invisibility.

**What it must not do.** One sentence plus its doc comment — no behaviour
change, no new export, no chrome change. The message keeps saying where the
cut sits; only the "nowhere else" claim goes. Do not touch the bare-`Section`
listing (`section_listing`), which is the command-line answer and already
correct.

**The extension it leaves room for (D12).** None claimed — this is a wording
fix; the simpler design wins.
