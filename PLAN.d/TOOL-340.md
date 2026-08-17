### TOOL-340 -- Derive the board wave from the dep graph on read; delete the stored wave column from tasks.d rows

Filed by saros.20260816-120114-5a1 on 2026-08-16 via `task.sh file` (TOOL-98),
executing the 2026-08-16 board-refinement synthesis's P5 (its strongest
consensus: three seats strongly agree, none dispute). Deps TOOL-300 (sweep
first, so the schema change lands on a clean wave leg), TOOL-328/329/338
(live scripts/task.sh owners the overlap leg orders it behind), and
TOOL-346 (added 2026-08-17 by ember.20260817-075552-faa, user-ordered
quiet-tree hygiene via TOOL-341's in-row route: both own scripts/task.sh
unordered, and the citations-leg correctness row lands first); it
**supersedes TOOL-301 and TOOL-329** -- both shrink to deletion of the
column they were filed to police. (TOOL-301's supersession EXECUTED
2026-08-16, user-directed: done-superseded by
borealis.20260816-184929-88d; this row now supersedes TOOL-329 alone.)

**The evidence.** The stored wave column is the D41 failure shape in pure
form: derivable data, stored, drifting, then read back as premise.
Measured three times in two days: (1) TOOL-287 printed "wave 36" in
`status` while *available*, and an evaluation proposed a user pin against
that false premise (PLAN.d/TOOL-329.md records the incident); (2) the
wave leg fired six inversions the day the perf-panel rows were filed;
(3) TOOL-300's sweep recomputed eight rows and the correction cascaded
46 rows / 13 passes down the live longest chain before quiescing -- one
hand-filed numeral wrong at the head re-lies the whole column. Waves are
already derived twice: `file` derives max(dep wave)+1 at filing
(scripts/task.sh#cmd_file) and never asks the filer; `ordered_rows` sorts
by the same column the derivation wrote. The stored numeral is a cache of
a pure function of the graph with no invalidation. Every reader is
in-repo and enumerable (the 2026-08-16 critical-path seat counted):
`wave_of` (task.sh), the lint wave leg, `status`/`next` printing,
`describe`/`show`, the `file` derivation, and the selftest fixtures
(scripts/task_selftest.sh wave-inversion and derived-wave cases).

**What done looks like.** `.aurora/tasks.d/*.tsv` rows no longer carry a
wave field (four TSV columns: id, deps, files, title -- the column
DELETE is the schema change, taken once, pre-1.0, per the synthesis).
`status`/`next` print a wave computed on read as max(dep wave)+1 over the
live graph (longest-path depth), identical for every row whose deps are
unchanged -- the sort order D70 derives must not move for any row. The
lint wave leg is replaced, not lost: the stored-leg's job becomes "no
stored column exists"; the same-wave-as-dep class TOOL-301 was filed to
flag cannot exist under derivation. `file` derives-and-compares against
nothing (the write of the column disappears). Selftest fixtures assert
the derived value, including the TOOL-287 case (a row with deep deps
prints its depth, not a stored numeral). TOOL-329 is marked
done-superseded by this row's completion (its subject no longer exists);
TOOL-301 already is (2026-08-16, user-directed, see its own brief). Docs that name the column (task-proposal SKILL.md's row-format
section) are updated in the same commit.

**What it must not do.** Do not keep the column as a cache "for
performance" -- the derivation is an O(edges) awk walk over 460 rows,
already run for the sort on every status call. Do not change the D70
sort semantics (dependent-count desc, then derived wave, then id). Do
not renumber any id or touch any row's deps/files/title -- the migration
rewrites the schema mechanically and a content edit riding it is
unreviewable. The 23 live overlap findings are pre-existing and not this
row's to fix (TOOL-328 owns the lint-leg class).

**The extension it leaves room for (D12).** Any future scheduling field
(effort estimates, model-routing hints) arrives as a NEW column under a
derived-not-stored convention this row establishes -- the schema absorbs
it without a second breaking change, and the lint leg pattern (computed
invariant asserted on read) is the template.
