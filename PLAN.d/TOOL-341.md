### TOOL-341 -- Heal-before-you-file: the evaluation filing step amends what its own premises touched, never files a row to amend a row ... done 2026-08-17

Filed by saros.20260816-120114-5a1 on 2026-08-16 via `task.sh file` (TOOL-98),
executing the 2026-08-16 board-refinement synthesis's delivery-seat habit
row (the panel's answer to "is the evaluation->filing pipeline
self-correcting": not fast enough, and the correction belongs in the
filing step, not as another advisory row).

**The evidence.** The 2026-08-16 filing burst produced the misrouting
twice in one day, with the correct route recorded between them.
zodiacal's math pass amended TOOL-305's deps in-line during its Do-now
and recorded the rationale in the row itself (`.aurora/tasks.d/
TOOL-305.tsv`'s "DEPS AMENDED 2026-08-16" note) -- the freshest context
for the amendment did the amending. Hours later the same class of edit
(TOOL-319's dep on TOOL-304) was filed as a whole claimable row,
TOOL-327, which TOOL-300's sweep then had to kill and absorb -- a full
session's claim/gate/log cycle to delete one dep token, and its own
brief cited TOOL-247 to justify the route. TOOL-247 (done 2026-08-15)
governs *claimless* edits to shared coordination files on a quiet tree;
a Do-now session healing rows it just filed is the sole writer of the
premise, and the 305 route was already the convention. A second
self-frozen defect the same day: TOOL-338's tripwire row whose own
evidence line miscounted the sessions and commits it exists to report.

**What done looks like.** Two doc edits, one rule stated once in each
place the behaviour is steered. (1) `.opencode/agent/evaluate.md`'s
filing step (where the chair's brief becomes rows): a pass that files N
rows must first amend the rows its own premises touched in-session --
dep edges, evidence lines, files columns of rows this pass filed or
re-judged -- recording the amendment in the row, and may NOT file a new
claimable row whose entire scope is amending such a row. (2)
`.opencode/run-mode.md`'s Do-now branch: the same sentence in the branch
the session actually executes, naming the TOOL-305 in-row route as the
precedent and TOOL-327 as the anti-precedent. Both name TOOL-247's
scope explicitly (quiet-tree claimless safety) so the boundary does not
have to be re-derived. No scripts change: the tripwire (TOOL-338) and
this habit are complementary -- habit first, advisory as backstop.

**What it must not do.** Do not turn the habit into a gate -- D90's
posture is habit-over-gate for evaluation behaviour, and a lint leg that
parses "amends a row this pass filed" is not buildable honestly. Do not
forbid amending rows from *previous* passes in-session (that is the 305
route working as intended). Do not touch the ideas queue or the
task-proposal skill's route -- this rule binds evaluation filings only.

**The extension it leaves room for (D12).** None -- a convention edit to
two prose files. If measured parking later shows the habit ignored, the
upgrade path is TOOL-338's tripwire firing, not this rule growing teeth.
