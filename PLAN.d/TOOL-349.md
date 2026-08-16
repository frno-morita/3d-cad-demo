### TOOL-349 -- Order the board per the 2026-08-16 evaluation panel: re-scope TOOL-304 to its two unlanded doc sites (terrain bandless-crossing caveat + sphere/embedding qualification; files: -> terrain.rs+validate.rs; SET-naming yielded to TOOL-322) killing 9 overlap findings; dep TOOL-346 -> TOOL-344 narrowed to its waiver-leg disjunct (5 findings); dep TOOL-335 -> TOOL-334 (1 finding). TOOL-338 needs no edge: TOOL-340's brief supersedes TOOL-301/329

Filed by noctilucent on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The 2026-08-16 evaluation panel (dependency-topology,
kernel-architecture, tooling-infrastructure seats) diagnosed 19 overlap
findings from `./scripts/task.sh lint`. The graph is a mesh, not a chain:
TOOL-340 (wave derivation) supersedes TOOL-301/329, TOOL-344 and TOOL-346 are
duplicates-in-substance on the same 42 frozen citations, and TOOL-304's files:
column was aspirationally wide (7 of 9 doc sites already landed by TOOL-306
WIP `f392f90`, TOOL-201, and the 0.4m header). The lint's own leg rejects
edges into blocked rows as cycles, so a total ordering is impossible without
executing the supersession first.

**What done looks like.** Three row edits land: (1) TOOL-304's files: narrowed
to `crate/src/kernel/ops/terrain.rs,crate/src/kernel/topo/validate.rs` and its
title/brief re-scoped to the two unlanded sites, yielding SET-naming to
TOOL-322; (2) TOOL-346 deps on TOOL-344 and narrows to its waiver-leg
disjunct; (3) TOOL-335 deps on TOOL-334. The remaining 12 findings (TOOL-304
vs 305/306/310/312/321/322/325, TOOL-301/329/338/340/342 vs TOOL-346,
TOOL-340 vs TOOL-349, TOOL-301/329 vs TOOL-338) are the mesh's noise: they
resolve when TOOL-340's supersession of TOOL-301/329 executes, or when the
rows land. No waiver is filed: the overlaps are not "genuinely cannot be
ordered" — they are "ordered by work the board already scheduled."

**What it must not do.** Must not add edges that create cycles (the lint
leg rejects them). Must not waiver overlaps that are merely pending, not
permanent. Must not expand TOOL-304's scope back to nine sites. Must not
touch scripts/task.sh logic — this is a board-hygiene row, not a tooling
change.

**The extension it leaves room for (D12).** The filing-time overlap advisory
(TOOL-349's own filing exposed it: `cmd_file` computes shared-file owners for
wave derivation and discards the information). That is the next evaluation's
ready-to-file row.
