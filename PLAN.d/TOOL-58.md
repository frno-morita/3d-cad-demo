### TOOL-58 — `task.sh commit` and the file your task CREATED (filed by `TOOL-55`'s session, 2026-08-09) — done 2026-08-09

**Evidence.** Measured while building `TOOL-55`: `git commit -- <path>` fails
outright — `error: pathspec ... did not match any file(s) known to git`, exit 1,
nothing committed — when any named path is untracked. The helper therefore
filters untracked paths out of the pathspec and prints a `NOT COMMITTED` block,
because staging them is the one thing D56 scoped to the marker alone. The
consequence is not hypothetical: `TOOL-53`, available on the board right now,
creates `crate/tests/registry_reachability.rs`, and its finishing session will
be told its whole task is absent from HEAD. The same gap exists in the prose
recipe D54/D56 left behind — this row makes it visible rather than new.

**What done looks like.** A decision, recorded here, between: (a) widen D56's
exception to a path the finishing claim's own `files:` column names, which is
new, content-final, unique to the task, and already refused when a live foreign
claim holds it — the four properties D56 gave for the marker; (b) leave the
staging rule alone and make the report actionable instead (name the exact
two-command remedy, and say who is allowed to run it); (c) something else the
claimer argues for. Whichever wins, `scripts/task_selftest.sh` gains a case for
a row that owns a path git has never seen — the `N` row in the commit box is
already that fixture — and `AGENTS.md`'s "Commit your work" bullet on untracked
files says the same thing as the code.

**Must not.** Do not reach for `git add -A`, `.`, `-u` or a bare `git commit`;
D54's index races are not reopened by this row. Do not stage a path outside the
finishing claim's own `files:` list, and do not stage one a live foreign claim
holds — that is D59's whole point, and `TOOL-55` already computes the answer.
Anything wider than (a) needs a decision-log row, not a helper flag.

**While you are in the file** (found by `TOOL-55`'s own session, which then hit
it committing): the `SHARED DOCS committed WHOLE` caution keys on LIVE claims,
so the neighbour it most needs to name is invisible to it — an agent who has
just run `done` holds no lock, and their doc edits sit uncommitted for minutes
(fe095c8: eight of them). Measured 2026-08-09: `TOOL-55` committed `PLAN.md`,
`SESSIONS.md` and both TSVs carrying `F6`'s entries with no warning printed,
because `F6`'s claim had ended. An untracked `.aurora/done/<id>` for another
row is the available signal, and `git status --porcelain -- .aurora/done` is
the whole query.

**Third rider, from the 2026-08-09 triage pass (`IDEA-181`, rejected as
too-small; this paragraph is its fix):** `done`'s citations leg runs BEFORE
the finishing session writes its `PLAN.md` section — the ritual is
done-then-write-up — so a citation added in the write-up is first checked by
the NEXT session's gate, which goes red for a line it did not write and
cannot attribute (measured 2026-08-09 TWICE: `F6`'s post-done anchor into
`crate/src/persist/export/ifc.rs` failed `TOOL-59`'s verify — one token, one
wasted cycle — and the triage pass that wrote this rider then found a dead
`2.5a` anchor from the previous day's claimless pass, which runs no gate at
all, so the token sat unchecked until the next by-hand run). Since `commit`
already commits `PLAN.md`
whole, re-run the cheap citations leg inside `commit` when `PLAN.md` is in
the pathspec, and WARN rather than refuse on a finding — a refused commit
strands the done marker, which is the exact failure D59's helper exists to
avoid; the point is that the author sees the broken anchor while the section
is still theirs, not that the commit becomes a second gate. A selftest box:
a commit whose `PLAN.md` carries a dead anchor still lands and says so.

**Second while-you-are-in-there, from the 2026-08-09 triage pass
(`IDEA-178` — promoted since into `TOOL-60`, which this row now follows):**
your own `done` runs `scripts/task_selftest.sh`, which asserted the LIVE
`.aurora/ideas.tsv` lints clean — so a neighbour's same-day mint reservation
or a freshly burned id refused an unrelated completion (measured twice
finishing `TOOL-55`, 2026-08-09). `TOOL-60` owns that defect and is a dep of
this row, so by the time this row is claimable the refusal should be
impossible; if you still see it, that is a `TOOL-60` regression to report,
not queue state to wait out. Either way: do not edit `ideas.tsv` to get
through, and do not widen this row to fix the selftest.

**DECIDED (a), and the scope is CONTAINMENT** (`nightglow.20260809-173401-6c7`,
2026-08-09; an agent's call under the delegation this row's "(c) something else
the claimer argues for" grants, which is D36's precedent for recording one).
`commit` now runs a second `git add`, over untracked paths at or under the
finishing claim's own `files:` column and nothing else — implemented as the
second of the ritual's five `git add` classes in `scripts/task.sh`, reported
by name in a `NEW FILES` block. (Historical: D75 later collapsed all five
classes into the whole-tree `git add -A`, so the staged-class code this
paragraph describes is gone from the script.) (b) — keep the rule and make the report actionable — was
refused because the remedy it would have to print is a bare `git add` of a path
outside any pathspec discipline, typed by hand by the one agent in the ritual
who has already been told twice not to hand-roll git; the report would be
teaching the exception rather than taking it, and D59's own argument against
prose-that-names-the-correct-behaviour applies unchanged.

**Why the four properties transfer, checked one at a time rather than asserted.**
*New* — untracked by definition. *Content-final* — the row is `done` before
`commit` runs, and the pathspec commit reads the working tree anyway, so a
staged-new path is no less final than a tracked one in the same commit.
*Unique to the task* — `lint` orders every pair of co-declaring rows by a
dependency path, so two live claims cannot own one path. *Already refused under
a live foreign claim* — the D59 filter runs FIRST, before the untracked scan, so
a new file under a held path is dropped with that path; the selftest pins that
ordering. And D54's index races cannot reach it for D56's own reason: a pathspec
commit reads the working tree for exactly the paths it names and ignores every
other index entry, so nothing staged here can be swept into a neighbour's commit
— sweeping still requires the bare `git commit` that stays banned.

**Containment rather than exact-name matching, decided on live evidence, not
symmetry.** A `files:` column names directories as readily as files, and every
other ownership question in the script already resolves by containment
(`scripts/task.sh#owned_shell_scripts`, `shared_files`, `lint`'s overlap check).
An exact-name rule would have been the narrower reading, and it fails on the
case in the tree while this was being written: `F7` owns `crate/src/persist` and
has created `crate/src/persist/import/mod.rs`, untracked right now — a row
cannot pre-declare files it has not written yet, so an exact-name rule leaves
the whole new module out of HEAD and reports it as though the agent had erred.
The cost is accepted and named: a scratch file left under an owned directory
reaches HEAD too. That is why the staged set is printed by name, and why
`AGENTS.md` says to read it — `untracked_under` gained
`--untracked-files=all` so the report lists files rather than collapsing to
`dir/`, which is the difference between "read this list" and "a directory
appeared".

**A failure to stage is a warning, never a refusal.** The marker's `git add`
refuses the whole commit because a marker that never lands leaves finished work
reading as claimable in every clone; a source file is not that, so an add that
fails (permissions, a filesystem error) drops those paths, keeps the `NOT
COMMITTED` block — now meaning "the add failed, read its output" rather than
"the rule is narrow" — and lets the commit land. Pinned by a selftest case that
chmods a new file unreadable, and skipped rather than inverted when the runner
can read it anyway (root, or a filesystem ignoring the mode bits).

**Both riders shipped with it.** A `recent_finishers` scan in `scripts/task.sh`
read the untracked `.aurora/done/<id>` markers, so the `SHARED DOCS committed
WHOLE` caution named the neighbour whose lock was already gone — the window
`TOOL-55` swept `F6`'s four files in, silently — labelled `done, NOT yet
committed` beside the live claims. (Historical: the shared-doc sweep died with
the shared tree at D75, and the scan with it.) And `commit` re-runs the citations leg
whenever `PLAN.md` is in the pathspec, warning AFTER the commit has landed:
`done` runs that leg before the section exists, so the anchor an agent writes in
its own write-up is otherwise first seen by the next session's gate. It never
refuses, because a refusal here strands the marker.

**What the next agent should know.** The selftest's commit box carries a
fixture `scripts/check_citations.sh` (a switch on `.citations-fail`, not the
real checker), three new rows — `DIR`, `U`, `P` — and a case with no live claim
at all for the finisher warning. All four behaviours were re-verified against
deliberately broken copies of `task.sh`: dropping the widened add, the
finishers list, the citations re-run and `--untracked-files=all` each turns the
suite red, and only the cases that name that behaviour.

