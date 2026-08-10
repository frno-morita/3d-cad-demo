### TOOL-60 — `done` stops gating on the live queue, and the landed filter reads rows (promoted from `IDEA-178` and `IDEA-180`, 2026-08-09) — done 2026-08-09

**Evidence.** Two couplings, one consequence, both measured finishing
`TOOL-55` (2026-08-09: its `done` was refused twice for queue state it did
not own). (1) `scripts/task_selftest.sh` asserts the LIVE coordination files
pass: its "the real board must pass" section copies `.aurora/tasks.tsv` into
the lintbox, and "the real .aurora/ideas.tsv must pass" copies the queue, the
archive, `.aurora/ids` and `PLAN.md` — and `done` runs the selftest for every
row owning a `scripts/*.sh` (`TOOL-11`), so a neighbour's same-day mint or a
freshly burned id refuses an UNRELATED completion. The section has already
been patched once for exactly this shape (`TOOL-55` brought `.aurora/ids`
across after a same-day reservation went false-red; the selftest's own
comment names the id at the copy site); the coupling is the defect, not the
missing directory. CI lints the real board and queue as its own named step
(D41), so the selftest's copy is the redundant half. (2)
`scripts/task.sh#scan_filed_sources` feeds `lint`'s landed filter, which
counts ANY token mention as a filing: a reserved-but-unfiled id flips from
the pending listing to a false `idea-gap` FINDING the moment `PLAN.md` prose
names it (measured 2026-08-09 on `IDEA-178`'s own filing), and a genuinely
burned id is silently forgiven by one passing reference. It fired AGAIN
while this brief was being written: the first draft named today's live
reservation, and that one prose token flipped it to a false `idea-gap`
finding until the token was removed — the filter cannot be prose-proofed,
which is the point. The comment above `scan_filed_sources` already states
the asymmetry: over-counting is CORRECT for `mint`'s floor and wrong for the
landed check.

**What done looks like.** (1) The two real-file sections leave
`task_selftest.sh`; fixture coverage stays, and CI's own step keeps the
real-file gate — after this row, a queue defect raised by another session
cannot red a finishing `done`, because the selftest asserts `task.sh`'s
BEHAVIOUR, never the repo's current data. (2) `lint`'s landed filter — only
it; `next_free_number` and `scan_id_sources` keep over-counting on purpose —
anchors on rows: the first field of a TSV line in tasks/ideas/archive, or a
`.aurora/done/<id>` marker name. Prose neither lands an id nor forgives a
burn. One selftest box per direction: a reserved id named only in fixture
prose stays a pending reservation, and a fixture burn with no waiver is
reported. Expect previously-forgiven real burns to surface at the first live
run — waiving them with the recorded syntax is the filter working, not a
regression.

**Must not.** Do not weaken the waiver-accounting property (listed ==
declared == counted) — re-home those assertions onto fixtures rather than
delete them. Do not touch `mint`'s floor: reissuing a number is the defect
`TOOL-52` ended, and burning one is free. Do not edit the live `.aurora` data
files from this row. `TOOL-58` is ordered behind this row so its claimer
never meets the refusal its brief warns about; if the refusal still fires
after this row, that is a regression here, not queue state to wait out.

