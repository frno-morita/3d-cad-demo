### TOOL-76 — start/finish fuse the ritual's fixed command sequences … done 2026-08-11

**Evidence.** From the 2026-08-11 stats evaluation: bash is 8,132 of ~15,000
recorded tool calls (~46 per session), each round-trip one LLM turn at ~116 k
average context (~11.5 s llm-time). The coordination ritual alone is ~12
fixed round-trips — `session → next → claim → workspace → … → done → stats →
log path → commit → land → lint` — and the measured floor is TOOL-69: 36
assistant turns, 52 tool calls, 1,052 s and $5.79 for a 3-line diff. The
sequences at both ends are fixed by AGENTS.md, so each fusion saves turns
with no decision lost.

**What done looks like.**

1. `task.sh start <id> <who-stem-or-id>` = claim + workspace in one command:
   claims (atomically, with all of claim's warnings), creates/reuses the D75
   workspace, and prints the claim output, the brief (`show`), and the
   workspace path in one block. When `<who>` is a bare stem it mints the
   session id first (today's `session` behaviour) and prints it prominently —
   the caller must still pass the full id to every later command (D37).
2. `task.sh finish <id> <who> -m "<msg>"` = commit + land + the D18 queue
   block: runs `cmd_commit`, then `cmd_land`, then prints `lint`'s idea-queue
   block, stopping at the first refusal with that step's own message. `done`
   stays separate — it is the verification gate, and fusing it would hide
   the fix-and-re-run loop the gate exists for.
3. Both commands are thin sequencers: each step is the existing function,
   refusals are the existing refusals, and nothing becomes reachable that the
   individual commands refuse today. A conflicted land still stops in the
   workspace exactly as TOOL-67 built it — `finish` does not absorb
   `--continue`/`--abort`.
4. AGENTS.md's "Before writing any code" and "Commit, then land" recipes and
   the task-coordination skill teach the fused forms, keeping the split
   commands documented as the recovery/expert path.
5. Selftest: `start` on a contested claim loses cleanly (no workspace made),
   `finish` stops at a red commit guard without landing, and both print the
   same warnings the split commands print.

**Must not.** Do not merge recording and publishing semantics — commit and
land stay separate acts internally (D75) and `finish` merely sequences them.
Do not fold `done` into `finish`. Do not drop or reorder any existing
warning. Do not touch the git permission surface (D58/D63): the fused
commands run the same task.sh-internal git the split ones run.

**Room left.** A later `--stats` flag on `finish` could run the D76 stats cut
between commit and land for sessions whose harness carries the session id in
the environment — named here, not built: today the id comes from a tool the
shell cannot see.

**Shipped 2026-08-11** (`sferic.20260811-103527-c25`), as specified above.
Two commands, both thin sequencers in one new section at the foot of
`scripts/task.sh`:

- `start <id> <who>` → `cmd_session` (only when `<who>` is a BARE stem — the
  one place this script reads a bare stem as "mint one" rather than as an
  owner, because `start` replaces the `session` call that came before it),
  then `cmd_claim`, then `cmd_workspace`, then a four-line tail naming the
  session id, the workspace path and the three commands that follow. Claim
  runs before workspace, so a lost race leaves no worktree behind — asserted.
  The single line of claim's output that stops being true under the fusion
  (`Next: create your workspace …`) is suppressed by `CLAIM_NEXT_HINT`; every
  warning claim prints — duplicate stem, D74 runmate, file overlap — still
  prints, and the selftest asserts two of them by name. Split `claim` gained
  one line pointing at `start`.
- `finish <id> <who> -m "…"` → `cmd_commit`, `cmd_land`, then the D18 queue
  block sliced out of `cmd_lint`'s stdout (`/^idea queue:/,$`) under a
  PASTE-THIS banner. Lint's exit code is deliberately not propagated: graph
  findings are advisory and usually another row's, so they become one line of
  prose. `--continue`/`--abort` are refused by name, pointing at `land`.

The refusal contract is the split commands' own: each step `exit`s, so the
sequence stops where it stands with that step's message and code (a clean
tree stops at commit's `nothing to commit`, having landed nothing — asserted:
board tip unmoved, claim still live).

Docs: AGENTS.md's opening recipe is now `next` + `start`, its closing recipe
is `finish`, the D18 duty says the block is already in front of you, and the
commands table carries both; the task-coordination skill matches, with the
split forms kept as the not-opening/not-closing path. Selftest +30 checks
(1,062 total, 2 skipped); `pnpm test:core` 1,286.
