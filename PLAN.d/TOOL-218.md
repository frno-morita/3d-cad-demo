### TOOL-218 -- Distance command: two points -> distance and delta readout in the prompt (display-unit suffix via the promptUnit badge, CommandLine.svelte:75-79, 1.7-correct). The most-typed query in CAD and the vocabulary has NO read-only query command at all -- a reviewer first move with a model. Pure kernel tool on the existing two-point acquisition pattern; no new boundary shape (eval panel 2026-08-14, usability P9/T-N3) ... done 2026-08-15

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The vocabulary has NO read-only query command: no Distance/Measure anywhere; the only measurement surface is the live readout. In practice a two-point distance is the single most-typed query in any CAD seat and the first thing a reviewer does with a model. The two-point acquisition pattern exists (transform.rs asks two points already); the display-unit suffix renders through the promptUnit badge (CommandLine.svelte:75-79), 1.7-correct by construction.

**What done looks like.** `Distance` (alias decision rides TOOL-212's table -- `di` is the Rhino form) asks two points and answers distance + XYZ deltas in the prompt message, in display units. Pure kernel tool; host tests in crate/; registration in commands.rs. No new boundary shape.

**What it must not do.** Read-only: no minting, no history push. Not a dimension/annotation entity (a drawn dimension is a document object and a different, later row).

**The extension it leaves room for (D12).** The same two-point query shape serves Area/Radius/Angle queries later; the answer-in-prompt pattern is the template for the whole read-only query family.
