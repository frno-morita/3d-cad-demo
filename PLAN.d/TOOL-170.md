### TOOL-170 -- Drop the four redundant dep edges the TOOL-160 advisory listed at landing (TOOL-161: F9d, TOOL-155; TOOL-162: TOOL-110; TOOL-166: TOOL-163) -- each is implied through the row's other deps; verify post-edit that lint's advisory block prints nothing ... done 2026-08-14

Filed by moonbeam.20260814-071623-6d6 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-160's first live run of the `redundant-edge` advisory
(2026-08-14, scripts/task.sh `awk_lint_body`) listed exactly these four edges,
each verified reachable from the row's other direct deps over the full
transitive closure:

- `TOOL-161 -> F9d` (implied via TOOL-155) and `TOOL-161 -> TOOL-155`
  (implied via TOOL-156) -- `.aurora/tasks.d/TOOL-161.tsv` deps field goes
  from `F9d,TOOL-155,TOOL-156` to `TOOL-156`.
- `TOOL-162 -> TOOL-110` (implied via TOOL-157) -- TOOL-162's deps become
  `TOOL-157` alone. Note TOOL-110 is one of TOOL-160's own deps; the overlap
  ordering TOOL-162 actually needs runs through TOOL-157
  (`scripts/agent_stats.sh` vs TOOL-110's `scripts/agent_stats.sh`).
- `TOOL-166 -> TOOL-163` (implied via TOOL-165) -- TOOL-166's deps become
  `TOOL-165` alone.

All four rows were filed AFTER TOOL-159's 2026-08-14 sweep, which is the
accumulation the advisory exists to catch.

**What done looks like.** The four dep fields above read as stated, and
`./scripts/task.sh lint`'s `redundant-edge advisory:` block prints zero
edges (the heading is absent when the count is zero). No wave changes are
needed: every remaining dep sits at or below its row's wave.

**What it must not do.** Do not touch any other edge, and do not touch the
three edges TOOL-159 KEPT deliberately where a brief makes the dependency
design intent (TOOL-143->TOOL-144, TOOL-144->TOOL-154, TOOL-155->TOOL-153) --
they are currently invisible to the advisory only because their target rows
are done; if one re-opens, the advisory will name it and the keep is still
correct. Do not edit the rows' titles, waves or files: columns. Coordination
files only: no source file changes, so `done`'s code gate is a formality --
but run it anyway; the gate is not the place to discover a typo.

**The extension it leaves room for (D12).** None named -- this is the
steady-state maintenance the advisory was built to make cheap. If such
cleanups prove frequent, the recorded upgrade path is promoting the advisory
to a finding (TOOL-160's brief names the three-keeps precedent that decision
must answer first), not automating the edit.
