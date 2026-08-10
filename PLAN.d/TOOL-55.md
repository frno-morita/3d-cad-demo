### TOOL-55 — `task.sh commit`: the finishing commit stops sweeping live claims (D59, promoted from `IDEA-163`; absorbs `IDEA-157`) — done 2026-08-09

**Evidence.** D59's: fe095c8 (F2) swept `1.4`'s half-written
`state.svelte.ts` to HEAD **8 minutes** after F2's `done`, both sessions fully
compliant — the window between marker and commit is built into the ending
ritual, because dependents unblock the instant the marker hits disk. Prose
cannot close it (D35 and D56 are the precedents for prose failing under load);
a helper can, at the only moment the pathspec exists.

**What done looks like.** `./scripts/task.sh commit <id> [<caller>] -m "<msg>"`
(exact surface decided in-row, recorded here): builds the pathspec from the
claim's `files:` list plus whichever of PLAN.md / SESSIONS.md / the TSVs
actually changed; checks every **source** path against other live claims'
`files` and refuses — or drops and reports; decide and record which, D53's
refuse precedent applies — any path a live foreign claim holds; runs the D56
`git add` of exactly `.aurora/done/<id>`; writes a `finished-by:` line into
the marker when the resolved caller's stem differs from the lock owner's
(`IDEA-157`); then `git commit -m … -- <paths>`. Selftest: the refusal fires
on a live foreign claim's source file, does not fire on your own files or the
shared docs, the marker gets staged, `finished-by:` appears on a takeover and
only then. AGENTS.md's "Commit your work" section is rewritten to name the
helper as the recipe — this row owns AGENTS.md for exactly that edit.

**Must not.** The shared docs stay committed whole under D45's name-the-sweep
duty — the refusal is for source files only. No `git add` beyond the marker
(D54/D56 stand); the helper runs nothing `opencode.json` does not already
allow (`git add`, `git commit`). No push/amend/rebase. No commit lock — D54
already rejected serialising the window (its option (b)).

**Decided in-row (2026-08-09): DROP AND REPORT, not refuse.** D59 left the
choice here and named D53's refuse precedent; the invariant D56 protects
settles it the other way. A whole-commit refusal would leave `.aurora/done/<id>`
uncommitted — the board's ground truth, so finished work reads as claimable in
every clone — and would send the agent back to hand-rolling the command this
row replaces, which is the mechanism D59 rejected as option (a). D53's
precedent is about a *durable record naming nobody*; here the durable damage is
publishing a neighbour's half-written file, and dropping the path prevents that
just as completely while the marker, the session log and the rest of the claim
still land. The cost is the one D59 named at decision time and is now printed
at the moment it applies: a `HELD BACK` block naming the path, the live claim
and its owner, and telling the agent to name it in the session report.

Two seams the implementation found and did not widen. **Untracked paths are
dropped too**: `git commit -- <path>` fails outright on a path git has never
seen (measured), so a row that CREATES a file — `TOOL-53`'s new test file is
the next one — would otherwise strand the marker and the session log with it.
They are reported in a `NOT COMMITTED` block, because staging them is exactly
the `git add` the Must-not above forbids; `TOOL-58` proposes the extension.
**The shared docs are exempt from the drop by id, not by convention**: a row
may own one (`RECUR-*` owns `.aurora/ideas.tsv`), and dropping it would hold
every session's idea-capture hostage to a live claim.

**D12 room.** The session log's parallel-agent ceiling (one shared working
tree; worktrees break `.aurora/claims/`) is recorded under "Parallel
development" — if worktrees or a commit-at-done reordering ever land, they
land inside this one command without retraining any agent.

**Fixed first, in the same row — the id lookup matched the wrong row**
(measured by `3.10`'s session, 2026-08-09; folded into this brief before the
work started). `scripts/task.sh#field()` and `scripts/task.sh#exists()`
selected with awk `$1 == id`, where **both** sides are *strnum*, so awk
compared them NUMERICALLY: `"3.1" == "3.10"` is true, and every purely numeric
id whose neighbour differs by a trailing zero collides (`1.1`/`1.10`,
`2.1`/`2.10` arrive as the phases fill). Measured effect: `claim 3.10` printed
`3.1`'s title, wave, deps and **files** interleaved with `3.10`'s, i.e. it told
an agent it owned `crate/src/command/constraint.rs`. This row could not ship
without it — `commit <id>` derives its pathspec from exactly this lookup, so
`commit 3.10` would have named a *different* task's source files and committed
whatever a neighbour had dirty in them, which is the sweep D59 exists to stop.
Both comparisons are now `$1 "" == id ""`, and so is the cycle check's
`dep == id`, which read `3.10 depends on 3.1` as a self-dependency. Covered by
an id-lookup fixture box in `scripts/task_selftest.sh` carrying `2.1`, `3.1`
and `3.10`: `show`/`claim` must print only the asked-for row's file, `2.10`
must be an unknown task although `2.1` exists, and the dep must not read as a
cycle.

