### TOOL-327 -- TOOL-319 deps amend: drop TOOL-304 -- the band port touches topology.rs:1031-1044 and the topology.rs:1004 comment, disjoint from every TOOL-304 doc site; only the .unwrap_or(true) naming shares vocabulary, and 319's brief already states the convention

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Kernel & invariants seat of the 2026-08-16 General evaluation panel.

**The evidence.** TOOL-319 (port the boundary band into `ring_contains`,
topology.rs:1031) carries dep `TOOL-304` (chord-precondition docs, nine sites).
The Kernel seat verified line-by-line: 319's port touches topology.rs:1031-1044
and the comment at topology.rs:1004 — disjoint lines from every doc site
TOOL-304 names. The only overlap is vocabulary: topology.rs:1004's
`.unwrap_or(true)` uses the convention TOOL-304 will name, and TOOL-319's own
brief already states that convention, so the port does not need the doc row to
land first. TOOL-305's filer made the same call (its deps were amended to drop
TOOL-304 and run parallel to 306 — recorded in TOOL-305's row). The lint
redundant-edge advisory already flags `TOOL-319 -> TOOL-304` as implied via
TOOL-306 — deleting it loses no ordering the graph does not already have.
Consequence of leaving it: the validator's second open correctness wound
(doc-promised-but-absent tolerance band in a volume oracle) queues behind nine
documentation sites for no reason.

**What done looks like.** `.aurora/tasks.d/TOOL-319.tsv`'s deps column no longer
names TOOL-304 (TOOL-306 stays if the claimer judges the sampler's vocabulary
genuinely load-bearing — the Kernel seat's reading is that only 304 is dead
weight); PLAN.d/TOOL-319.md records the amendment rationale in one paragraph;
`task.sh lint` shows no new finding.

**What it must not do.** Do not touch TOOL-319's scope (the band port itself,
the inward-bias test, the p==vertex singularity note) — this row edits two
coordination files only. Do not drop the TOOL-306 dep without re-reading both
briefs; the seat verified only the 304 edge. Per TOOL-247, amending an existing
coordination file is a shared-file edit that needs this row's claim — the
evaluation pass could only file it, not do it.

**The extension it leaves room for (D12).** None — a one-edge graph amendment;
the simpler design wins.
