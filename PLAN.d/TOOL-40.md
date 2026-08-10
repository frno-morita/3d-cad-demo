### TOOL-40 — `done` and `release` compare no owner (filed by `TOOL-28`, 2026-08-08) — done 2026-08-08

*Numbered 40 rather than 34–37: four attempts at `max+1` collided with a
concurrent session allocating by the same rule, inside seconds each time. Task
ids need only be unique — gaplessness is an `IDEA-*` rule (`lint`'s ideas
section), because a hole there is a row a whole-file write dropped.*

**The evidence, and it is now an asymmetry rather than a gap.** Since D53
`claim` refuses an owner naming nobody, while `cmd_done` and `cmd_release` in
`scripts/task.sh` read **no owner at all** — neither takes a `who`, neither
compares one. `task_selftest.sh` says so in a comment beside the D33 cases:
*"`release` and `done` compare no owner at all and so accept it already."* That
was deliberate for the case it names (an agent that died and came back under a
fresh session id must still finish its own claim), but the consequence is
unguarded in the other direction: a mistyped id finishes **another agent's**
task, releasing their lock and writing a completion marker under your name, and
nothing says a word. `TOOL-28` could not fix it — its brief reads "No new
checker. `claim` gains a check; nothing else does."

**What done looks like.** `done` and `release` resolve the caller the way `claim`
now does (argument, `AURORA_AGENT`, then the one session recorded today) and
print a warning to stderr when the resolved stem differs from the lock's owner,
naming both. Both still succeed. A selftest case per direction: a different stem
warns, the same stem under a *different session* stays silent (D33's
died-and-came-back case, already asserted — keep it green).

**What it must not do.**

- **Never refuse on a mismatch.** Stale-claim takeover is the documented recovery
  path in `AGENTS.md` and the `task-coordination` skill — "confirm with the user,
  then `release` and re-claim" — and it is by definition performed by an agent
  that does not own the lock. A refusal here breaks the repo's only recovery.
- **No new checker, and do not touch `next`/`status` output** (`IDEA-105`,
  `IDEA-117` pull that in opposite directions).
- **Do not make the owner argument mandatory** on either command. Resolution
  failing is not a reason to block a completion; it is a reason to say nothing.
- `AGENTS.md` is nobody's file; if the warning needs documenting, say so in the
  report rather than editing it.

**Save this file by replacing it, not by rewriting it in place** (measured by
`arcus` while finishing `2.3a`, 2026-08-08). Bash reads a running script
incrementally, by byte offset into the *open file*, so an in-place save while
another agent is mid-`done` re-points that offset into the new text: my `done`
printed `DONE 2.3a`, its PLAN/SESSIONS instructions and the newly-unblocked list,
then died with ``syntax error near unexpected token `)' `` blamed on this file's
very last line — the `esac` closing `scripts/task.sh#case "${1:-status}" in` —
which is nowhere near anything that could have failed. The completion was real and complete; only the
exit was noise, and the next agent to see it will not know that. `mv`ing a
finished temp file over this one swaps the inode instead, and every already-open
reader keeps the version it started with. Applies to `task_selftest.sh` equally.

**Shipped** (`picket.20260808-194704-057`, 2026-08-08). Two functions, both in
`scripts/task.sh`: `scripts/task.sh#resolve_caller` reads the same three sources
`claim` reads and returns **empty** instead of refusing, and
`scripts/task.sh#warn_foreign_claim` prints the mismatch. `done` takes the caller
as an optional bare word after the id (`done <id> [who]`, mirroring
`claim <id> [who]`) and checks **before** the verification legs, not after: that
is the last point at which the completion can still be interrupted, and it is the
only placement that also fires on the *refusal* path, which is precisely when an
agent is about to go and edit files belonging to a task that is not theirs. That
placement is knowingly against D41's "warnings print last" finding, which was
measured on `claim`, where nothing is destroyed and ~45 lines of `show` follow.

Three things a later reader will otherwise re-litigate:

- **The anchor string is `not by you`**, and both directions are asserted against
  it — a different stem prints it, another *session of the owning stem* must not
  (D33). Verified non-vacuous by running the suite against three broken copies:
  warning removed → 8 red; stem compare replaced by full-id compare → exactly the
  2 silence checks red; refuse-instead-of-warn → the 5 "still succeeds" checks red.
- **A mistyped flag must not become an owner.** `-*` is still an unexpected-option
  usage error, and a *second* bare word is one too, so the positional caller
  cannot swallow a typo.
- **It fires less often than it looks.** With `AURORA_AGENT` dropped by the
  harness (measured empty here again) and two or more sessions recorded today —
  this repo's normal state — the caller resolves to nothing and the check is
  silent by design. So it bites only when an agent *passes* its id. `session`'s
  hint now says so; `AGENTS.md` and the `task-coordination` skill still write
  `done <id>` and `release <id>` with no owner, and neither is this row's file.

