# MIGRATION.md — from one shared tree to per-agent workspaces and branches

**This document is out of band. It is not part of the normal agent workflow.**

Nothing in `AGENTS.md`, `PLAN.md`, the `task-coordination` skill or the run-mode
menu points here, and nothing should. An agent reaches this file only when the
user names it explicitly:

> user-override: read `MIGRATION.md` and execute Stage B.

Until that happens, this file is inert. Do not claim from it, do not file its
stages as `tasks.tsv` rows, and do not "helpfully" start a stage because the
board is empty. It is written for **one agent on a high-tier model at a time**,
working a single stage per session, taking as long as that stage takes.

---

## Status ledger (updated per stage-session; the user merges `migration` when done)

The migration runs on the **`migration` branch** (D62); `main` is untouched
until the user's UAT merge. **Stage order is amended to A → C → B → D** (E
rolling per stage): `.aurora/claims/`, `ids/` and `session/` are per-working-
tree scratch, so worktrees (B) without ref-claims (C) would silently break
claim mutual exclusion and id minting — and B absorbs the minimal landing step
(ref-CAS fast-forward + rebase-and-regate) since `main` cannot be checked out
in two worktrees. Details in D62.

| Stage | State | Session / notes |
| --- | --- | --- |
| 0 — decisions | **done 2026-08-10** | Q1→D63 (`../aurora.git` as `board`), Q2→D64 (rebase+FF), Q3→D65 (gate on merge result, ref-CAS), Q4→D66 (overlap lint stays), Q5→D67 (ref-CAS sequential ids); program+order D62 |
| A1 — SESSIONS.md → `SESSIONS.d/` | **done 2026-08-10** | `fjord.20260810-153122-d59`; D68; freeze not migration; `task.sh log`/`log path`; stem-matched staging in `commit` |
| A2 — `ideas.d/` | **done 2026-08-10** | `skerry.20260810-155701-49b`; D69; one row per file, waivers → `.aurora/waivers`, no ordering semantics (oldest open id is `next up`); split scripted in `scripts/migrate_tsv_fragments.sh`, 42 rows byte-identical |
| A3 — `tasks.d/` + ordering | **done 2026-08-10** | same session; D69/D70; 168 rows byte-identical; order derived (pins → unblock-count → wave → natural id → done last), `.aurora/pins` born empty; `next`'s top pick (`1.7`) unchanged across the cutover; lint `fragment`/`pin` checks added; selftest 681 |
| A4 — `PLAN.d/` briefs | **done 2026-08-10** | `floe.20260810-195808-e31`; D71/D72; 160 id-headed sections across 159 ids split by `scripts/migrate_plan_briefs.sh`, manifest rebuild proving the split byte-identical; decision log + narrative + Wave 2.5's `####` briefs stay in PLAN.md; `status`/`next`/`lint` byte-identical and 681 anchors unchanged across the cutover (3 PLAN.md-internal anchors re-pointed at the fragments now holding their literals); all five pre-flight PLAN readers + both `commit` behaviours covered in the selftest (708 checks); `mint decision` allocates `D<n>` atomically, landed by the decision-log row (D72) |
| C — claims/ids → refs on `board` | **done 2026-08-10** | `sundog.20260810-204113-06f`; D73/D74; claims/ids/sessions are `refs/aurora/*` on the `board` remote (bare `../aurora.git`, D63), created by nonce-carrying blob push (create-only CAS, both rejection spellings measured), read via one retried `fetch --prune` per invocation; unreachable board = refusal, no local fallback; `board init` seeded 25 reservations and removed `.aurora/ids/`+`claims/`; sessions-ref question answered YES (D74: local identity file stays, board ref adds visibility; IDEA-147 promoted to TOOL-65); `status`/`next`/`lint` byte-identical across the cutover; selftest 755 incl. two-clone race, fresh-clone status, unreachable-board and `board init` cases; every §5 pre-flight function converted (`is_claimed`/`owner_of`/`claimed_at` re-read the snapshot; `claim_file_conflicts`/`owner_other_claims`/`other_live_claims`/`claim_owning_path` unchanged above the choke points) |
| B — worktrees + micro-land | **done 2026-08-11** | `cirrus.20260810-222408-5d4`; D75; measured first (worktree add 0.065 s / 7.9 MB; private target dir 19.9 s cold + 857 MB per tree vs shared 11.2 s first / 2.1 s steady; warm∥warm gates 2.6/2.8 s, rebuild∥warm 4.3/3.8 s; `pnpm install --offline` 0.3 s / 139 MB store links; supply-chain 8/8 from a worktree) → shared `CARGO_TARGET_DIR` wired, then REVERSED by its own acceptance run: cargo’s last-writer artifact slot + mtime freshness served the primary a stale purity binary from a removed workspace (16 tests red on a dead path), so build caches are PER-WORKTREE and the three scanner tests resolve `CARGO_MANIFEST_DIR` at runtime; `task.sh workspace <id>` (create/attach/list/remove, `../aurora-work/<id>`, detached at board tip, session records copied), `land` (FF-only push of workspace HEAD to the board's copy of the primary's branch = the CAS; rebase-and-REGATE on a lost race, bounded 5; releases the claim only when the marker is on the line — `done` keeps it, closing the claimable-while-unlanded window), `sync` (primary FF both ways + residue-claim clearing); `commit` = whole-tree (`git add -A`), pathspec/`git_locked`/held-path apparatus DELETED, one guard kept (primary refuses on a dirty path inside a live foreign claim); `is_done` = union(local markers, board-tip markers) so a stale checkout cannot re-claim a landed task; exit 4/5 + `--wait` scoped to primary (in a workspace every red is yours; the foreign-claim inference would misattribute); fmt advice flips to crate-wide; D35/D45/D54/D56/D59 superseded in the log; board init seeds the branch + sets `receive.denyNonFastForwards`; selftest 781 (2 skip) incl. isolation, full worktree finish with real gate, race+regate, conflict abort (HEAD and board untouched), remove guards, sync both directions (board-tip equality asserted, not the printed claim), 20-workspace soak; AGENTS.md/skill/PLAN.md rewritten (E rolling) |
| T — session telemetry (added by user order 2026-08-11) | **done 2026-08-11** | `penumbra.20260811-054826-958`; D76; every session cuts a `.aurora/stats.d/` row between `done` and `commit` (`task.sh stats` + `scripts/agent_stats.sh` + `session_info` plugin tool); tokens, cost estimate, measured `llm/tool/stall/idle` split with `question`-tool time broken out; 166 historical top-level sessions backfilled from the harness database in the same commit (168h wall, 102.5h llm-active, 1.73B cache-read tokens, ~$2005 API-equivalent over four days; S5 alone: wall 463m = llm 55m + stall 402m of rate-limit backoff); selftest 831 (50-check stats box, skips as a group without sqlite3) |
| U — orchestration telemetry + the Stage D soak (user-ordered 2026-08-11, instrumentation-first) | **done 2026-08-11** | `parhelion.20260811-061541-c0d`; D77; every done-gate outcome and every land outcome pushes one blob to `refs/aurora/stats/*` on the board (never load-bearing, never blocking); `task.sh events` reads them back with a summary; the 10-agent soak is a PERMANENT selftest box measured through its own events — 10/10 landed in 7 s, linear history, nothing lost, but 40 races / 40 rebase+regate rounds with 4 agents through the 5-attempt bound (details §11); two of D's three ledger items were found already live in B/C; selftest 865 |
| D — branch-per-task landing | **closed 2026-08-11 — not built (D78)** | `rime.20260811-064159-993`; the user delegated the §11 call to the session's recommendation: stop per §9.5. Bounded retries (B) and fetch-before-claim dep revalidation (C+B) were already live and the soak ran under U, so the two unbuilt remainders are DEFERRED BEHIND EVIDENCE, not rejected — a landing queue waits for real `events` rows showing soak-like pile-ups outside a soak, per-task branch refs wait for a visibility need D74's sessions namespace cannot meet. The migration is concluded; `main` merge is the user's UAT act (pure fast-forward, verified: `migration..main` = 0 commits) |
| E — docs | rolling | each stage ships its own doc updates |

---

## 1. What this migrates, and what it must not break

### The goal

Today every agent edits **one working tree, one git index, one set of shared
documents**, on one machine. That model works and has shipped ~143 tasks, but it
pays for itself in protocol: D35, D45, D54, D56 and D59 all exist *only* because
the tree and the index are shared, and each of them was written after a measured
incident, not in advance.

The destination is: **each agent works in its own isolated workspace, claims
against a remote ref, and lands its work as a branch.** That deletes the entire
shared-mutable-state problem class and, as a side effect, makes agents on
different machines possible.

### The hard constraint

**Booting 5, 10 or 20 agents in terminal tabs on one laptop must stay a
one-command-per-tab operation.** If the end state requires provisioning, network
setup, a hosted remote, or more than a few seconds of per-tab startup, the
migration has failed regardless of how elegant the protocol is. Single-machine
ergonomics is the primary requirement; multi-machine is the free consequence.

### The trick that satisfies both

Two substitutions make one protocol serve both topologies:

| Concept | Single machine | Multiple machines |
| --- | --- | --- |
| Agent workspace | `git worktree` off the shared clone | full clone |
| The remote | a local bare repo (`file://` or a plain path) | a real remote |

`git push`, `git fetch` and `git ls-remote` behave identically against a local
bare repository and against a network remote. **Every mechanism in this document
must be written against the remote, never against the local filesystem**, and
must then be tested in both topologies. Get that right and the single-machine
case is not a special case — it is the same code with `origin` pointing at a
directory.

### Non-goals

- **Not** a CI/hosting project. No GitHub Actions redesign, no runners, no
  service to operate. The existing CI stays as it is.
- **Not** a rewrite of the task graph's semantics. Ids, waves, deps and the
  `files:` ownership column all survive unchanged. What changes is where claim
  state lives and how work lands.
- **Not** an excuse to touch kernel or chrome code. This migration owns
  `scripts/`, `.aurora/`, `.opencode/`, `AGENTS.md`, `PLAN.md`'s decision log
  and the coordination docs. Nothing under `crate/src/` or `src/lib/`.
- **Not** a big-bang cutover. See the staging rule below.

### The staging rule, which is the plan's most important property

The four stages below are ordered so that **each one is independently valuable
and independently shippable**, and so that stopping after any of them leaves a
working, coherent repository — not a half-migration.

- Stage A pays off immediately in the *current* single-tree model.
- Stage B deletes four decisions' worth of protocol, still single-tree.
- Stage C makes claims machine-independent without changing how work lands.
- Stage D is the only stage that introduces merges.

If the migration stalls after Stage B, the repo is strictly better than today
and nothing is left dangling. That is deliberate. Do not reorder the stages to
get to branches faster.

---

## 2. Stage 0 — decisions the user must make first

These block Stage C and Stage D respectively. They are the user's to answer, not
the agent's to assume. Record each answer as a numbered decision in `PLAN.md`'s
decision log (next free `D<n>`) before implementing against it.

**Q1 — Where does `origin` live on a single machine?**
(a) a bare repo at `../aurora.git` beside the working clone; (b) a bare repo
inside the repo's own ignored scratch space; (c) the existing clone serves as its
own remote via a `file://` self-reference.
*Recommendation: (a).* It is the only one where "the remote" and "my workspace"
are visibly different objects, which is what stops an agent reasoning about the
board by reading its own working tree.

**Q2 — Does a landed branch get merged, or fast-forwarded?**
(a) merge commit per task, preserving the branch as history; (b) rebase +
fast-forward, linear history. This determines whether `SESSIONS.md`'s narrative
and `git log` agree.
*Recommendation: (b) for a linear log, but only after Stage A — rebasing a
whole-file `tasks.tsv` is exactly the pathological case Stage A removes.*

**Q3 — Who runs the integration gate, and when?**
(a) the landing agent, before it pushes to the integration branch; (b) a
serialized queue drained by whichever agent arrives next; (c) CI, asynchronously.
*Recommendation: (a) with a ref-CAS on the integration branch* — it needs no new
process to babysit, and a failed push means "someone landed first, re-run the
gate", which is a benign retry rather than an error.

**Q4 — Does the `files:` overlap lint survive Stage D?**
Once git merges are doing conflict detection, the overlap lint is partly
redundant. It still catches *semantic* co-ownership that merges silently, and it
is the reason the board has never had a collision.
*Recommendation: keep it. It is cheap and it encodes intent that git cannot see.*

**Q5 — Sequential ids, or not?**
`.aurora/ids/IDEA-185` is a monotonic counter file. Distributed allocation needs
either a ref-CAS loop or a switch to a non-sequential scheme.
*Recommendation: ref-CAS allocation, keeping sequential ids* — every idea and
decision in the repo is cited by short id in prose, and non-sequential ids would
make four days of `PLAN.md` cross-references read worse forever.

---

## 3. Stage A — defragment the shared documents

**Why first:** this is the highest-risk, highest-value piece, it is where the
migration is most likely to fail, and it is worth doing *even if the rest is
never done*. D45 already documents that shared docs are committed whole and
sweep neighbours' in-flight edits; that is a live defect today, on one machine.
Branches only make it fatal.

**The problem, restated concretely.** Four files are touched by every session:

- `SESSIONS.md` (~7.4k lines) — every session appends at the tail. Under merge,
  that is a guaranteed conflict on every single land, forever.
- `.aurora/tasks.tsv` (213 rows) — the worst case. Row *order* is semantically
  load-bearing (the file is the priority list; `status`/`next` are plain greps).
  Sessions therefore **move existing lines**, which is the pathological input for
  three-way merge: conflicts that are textually ambiguous and semantically
  silent.
- `.aurora/ideas.tsv` — appends plus in-place status flips (`open` →
  `promoted` / `settled` / `decide`).
- `PLAN.md` (~12.6k lines) — per-task sections inserted mid-file, plus the
  decision log appended, plus checklist boxes ticked in place.

**The shape of the fix.** `.aurora/done/<id>` already proves the pattern: one
file per task means path-disjoint writes and conflict-free merges. Generalise it.

- `SESSIONS.d/<id>.md` — one fragment per session entry. `SESSIONS.md` becomes
  generated, or becomes an index. Straightforward; do this one first as the
  proof of concept.
- `.aurora/tasks.d/<id>.tsv` — one row per file. **Priority order must move out
  of file order** — this is the substantive design question of Stage A, because
  the current scheme is "the file *is* the priority list" and that cannot survive
  fragmentation. Options: an explicit `rank` field; a separate small `order`
  file that only a board-ordering pass touches; or deriving order from the DAG
  (unblock-count) and retiring hand-ordering entirely. Investigate all three,
  argue one, record it as a decision.
- `.aurora/ideas.d/<id>.tsv` — same treatment, easier: no ordering semantics.
- `PLAN.md` — **the hardest and possibly the one to leave alone.** Its value is
  that it reads as one continuous argument; splitting it into 200 fragments
  destroys that. Consider instead: split only the per-task brief sections into
  `PLAN.d/<id>.md` with `PLAN.md` retaining goal, invariants, decision log and
  phase narrative. The decision log is append-at-tail and will still conflict —
  that may be acceptable, since decisions are rare and the conflict is trivially
  resolvable. Do not force this; if the analysis says leave `PLAN.md` whole and
  serialize its edits, say so and record why.

**Also in scope:** `scripts/task.sh` reads all four files. Every reader
(`status`, `next`, `show`, `mine`, `lint`, `blocked`, `available`) needs to work
over fragments. `check_citations.sh` needs to follow `PLAN.d/` if that split
happens.

**Acceptance.** The board behaves identically before and after — same `next`
output, same `status` ordering, same lint findings — with no session touching a
file another session touches, except by genuine co-ownership. Prove it: capture
`status`/`next`/`lint` output before, replay after, diff.

**Hazards.** A generated `SESSIONS.md` that anyone hand-edits silently diverges.
Migrating 213 rows and 143 done markers is a mechanical transformation that must
be scripted, reviewed and committed in one go, not done by hand. The `lint`
overlap check reads the `files:` column from what is now 213 files; keep it fast.

**A4 pre-flight inventory (added 2026-08-10, from the orchestration evaluation
of the S2 tree).** `PLAN.md` briefs feed five `task.sh` consumers, not just
`check_citations.sh`; A4's acceptance must show each of them working over
`PLAN.d/`, or the ritual degrades silently rather than loudly:

- the ideas lint's settled-decision check — `lint` includes `$PLAN` in the
  inputs it scans for a cited `D<n>`;
- `xref_of` — the cross-reference block `show` and `claim` print;
- `own_section_of` — the brief itself at claim time; miss it and every claim
  prints an empty brief, which re-creates the "row with no design notes" trap
  the sections exist to prevent;
- `plan_done_convention` — the "… done <date>" heading nudge `done` prints;
- `scan_filed_sources` — **the mint ceiling**. It `cat`s `$PLAN` precisely
  because D41-era rows survive only as PLAN.md prose (its own comment says so);
  a brief moved out of the scan's reach makes its id look unfiled, and an
  unfiled-looking id can be re-minted.

Two `commit` behaviours join the list: `PLAN.d` must become a commit-pathspec
class of its own (today's classes are the claim's `files:`, `SHARED_DOCS`,
`COORD_DIRS`, the stem-matched `SESSIONS.d/` fragment and the done marker — a
new brief under `PLAN.d/` matches none of them, so a task-proposal's brief
would sit dirty in the tree with no warning naming it), and the citations
re-run trigger fires on the literal path `PLAN.md` only, so after the split it
goes quiet exactly where the anchors moved. `check_citations.sh` itself
following `PLAN.d/` was already named in §3 above; these seven are the ones
that were not.

---

## 4. Stage B — per-agent workspaces, still one machine

**Why second:** it deletes D35, D45, D54, D56 and D59 in one move, needs no
remote, no branches and no merges, and is reversible by deleting a directory.

**What changes.** Each agent session gets its own `git worktree` off the shared
clone instead of sharing the checkout. That gives it: its own working tree (so a
crate-wide `cargo fmt` can no longer touch a neighbour's dirty file — D35 dies),
its own index (so both index races in D54 die, and with them the pathspec
apparatus in D56/D59), and a shared object store (so creating one is near-instant
and disk cost is small).

**What to build.**

- `task.sh workspace <id> <who>` — create/attach the agent's worktree, print its
  path. Must be idempotent, and must clean up on `done`/`release`.
- A `CARGO_TARGET_DIR` pointing at one shared build directory across worktrees,
  so 20 agents do not each pay a cold Rust + `wasm-pack` build. **Measure this.**
  Concurrent `cargo` invocations against one target dir take a lock and
  serialize; if that turns out to be worse than N cold builds under real
  parallelism, the answer may be per-worktree targets plus `sccache`. Do not
  assume — this is the single biggest ergonomic risk in the whole migration, and
  it lands here rather than in Stage D.
- `pnpm`/`node_modules`: decide whether worktrees share one install (symlink or
  a store-level link) or each gets its own. The supply-chain guards are pnpm
  settings and must hold either way — `pnpm verify:supply-chain` must pass from
  inside a worktree.

**What to delete, and this is the point of the stage.** `task.sh commit`'s
live-claim file-dropping, the `index.lock` retry, the "shared docs are still a
seam" paragraph, the `cargo fmt` warnings in `done`. Mark D35/D45/D54/D56/D59 as
**superseded** in the decision log with a pointer to the new decision — do not
delete them; the incidents they record are why the design is what it is.

**Acceptance.** 20 worktrees created; 20 concurrent `pnpm test:core` runs
complete; a crate-wide `cargo fmt` in one worktree provably cannot touch another;
`git status` in a worktree shows only that agent's work. Startup per tab still
measured in seconds.

**Note:** Stage B does not require Stage A. It is listed second because Stage A
is riskier and benefits from being done while the tree is still shared and easy
to reason about. If Stage A stalls on the `PLAN.md` question, Stage B can
proceed.

---

## 5. Stage C — claims move to remote refs

**Why third:** it is the smallest stage, and it is the one that actually removes
the machine boundary.

**The problem.** `.aurora/claims/<id>.lock/` is atomic because `mkdir` is atomic
*on one filesystem*. In N clones it is just a directory: two machines both
create it, both succeed, both believe they hold the claim. The atomicity is not
weakened, it is entirely absent.

**The replacement.** Git's ref database is a distributed compare-and-swap.
`git push origin <sha>:refs/aurora/claims/<id>` **fails if the ref already
exists**, which is precisely `mkdir`'s contract. Same semantics, now across
machines, with no new infrastructure — and against a local bare repo it works
identically on one laptop.

**What to build.**

- `claim` → ref create, with the losing side reporting the existing ref's holder.
- `release` → ref delete.
- `done` → ref delete plus the `.aurora/done/<id>` marker (which stays a file; it
  merges cleanly and is human-readable in the tree).
- `status` / `mine` / live-claim detection → `git ls-remote refs/aurora/claims/*`.
- Claim metadata (who, when, session id) — carry it in the ref's target object.
  An annotated tag or a tiny blob both work; pick one and document it.
- **Staleness.** Today an abandoned lock is a directory someone can inspect and
  remove. A ref needs the same story: a timestamp in the metadata, a documented
  takeover procedure, and `status` marking claims older than some threshold.
  The `task-coordination` skill's "Abandoning work" section must keep working.

**Hazards.** Every `claim`, `status` and `next` now makes a network call — on one
machine that is a local path and free, across machines it is latency plus a
failure mode that did not exist. Every command must degrade legibly when the
remote is unreachable, and must never fall back to reading local state and
pretending it is the board.

**Acceptance.** Two agents racing the same `claim` from two clones: exactly one
wins, the loser is told who won. Same test on one machine across two worktrees.
`status` from a fresh clone with no local `.aurora/claims/` shows the true board.

**C pre-flight inventory (added 2026-08-10, from the orchestration evaluation
of the S2 tree).** The claims backend inside `task.sh` is wider than the four
commands listed under "What to build"; converting `claim`/`release`/`done` and
leaving any of these reading `.aurora/claims/` ships a split-brain board — the
same "mutual exclusion silently vanishes" shape this stage exists to fix:

- `is_claimed`, `owner_of`, `claimed_at` — every status and guard read;
- `cmd_claim`'s `mkdir` and both `rm -rf` sites (in `done` and in `release`);
- `claim_file_conflicts` — the shares-your-files warning at claim time;
- `owner_other_claims` — called by `record_session`, so **`session` becomes a
  board reader under C too**, not just the four commands;
- `other_live_claims` — `done`'s foreign-red attribution, and the run-mode
  menu's live-claim fact rides the same directory;
- `claim_owning_path` — powers **both** `done`'s foreign-breakage attribution
  (TOOL-47/TOOL-63) and `commit`'s D59 held-path drop. Miss this one and the
  D59 guard reads an empty local directory and silently protects nobody,
  while every visible command works.

The selftest (681 checks at S2) assumes filesystem claims throughout.
Stage C's acceptance therefore includes a bare-remote fixture and a two-clone
race case in `scripts/task_selftest.sh` — the manual race test above is the
demonstration, the selftest case is what keeps it true.

**A Stage-0-style question C must put to the user before its design lands:**
does C add `refs/aurora/sessions/<id>` beside `claims/` and `ids/`?
`IDEA-147` (open; the queue's oldest row) records that a RUNNING claimless
session is invisible to `mine`/`claim` guards and that this cost a duplicated
session on 2026-08-08. A sessions ref namespace is the same primitive C is
already building — nearly free at design time, a third retrofit later. If the
user declines, record that too, so IDEA-147 can be settled rather than parked.

---

## 6. Stage D — work lands as branches

**Why last:** it is the only stage that introduces merges, and it is the only
one that can regress correctness.

**What changes.** A claim implies a branch (`aurora/<id>`). The agent works, runs
`done`'s gate, and lands. Landing is where the design work is.

**The real risk, stated plainly.** Today every agent works at `HEAD` against
everyone's landed work, so `done`'s gate is genuinely testing the integrated
result — the repo has *never performed a merge*. On branches, two rows with
disjoint `files:` can both pass their gate and still break when merged. The
`files:` overlap lint prevents textual collisions; it cannot prevent a signature
change and a new caller landing independently. **This is a genuine regression in
confidence and the stage must address it head-on**, per Q3: the gate has to run
on the *merge result*, not on the branch.

**What to build.**

- `task.sh land <id> <who>` — fetch integration branch, rebase or merge per Q2,
  run the full `done` gate **on the result**, push with a ref-CAS. A rejected
  push means someone landed first: re-fetch, re-run, retry. Bound the retries and
  report clearly when the loop is not converging, which is the signal that too
  many agents are landing at once.
- Dependency correctness under eventual consistency: an agent's view of which
  tasks are `done` is whatever it last fetched. `next` and `claim` must fetch
  first and re-validate deps against the remote at claim time, not at menu time.
- Branch cleanup on `done` and on `release`.
- The `done` gate itself is unchanged — it is already scoped by file type and
  already refuses on missing tools. Do not weaken it here.

**Acceptance.** Ten agents landing concurrently, all serialized correctly, no
lost work, integration branch green after every land. A deliberately conflicting
pair (same file, no dep edge) is caught — by the overlap lint before it starts,
and by the merge if the lint is bypassed.

---

## 7. Stage E — rewrite the documentation the migration invalidated

Not optional, and not a footnote. `AGENTS.md` is the file every agent reads first
and a large fraction of it describes mechanics that Stages B–D delete. A stale
`AGENTS.md` is worse than no migration, because agents will follow it.

- `AGENTS.md` — the commit ritual, the `cargo fmt` rule, the shared-docs seam,
  the claim/done/release commands, the ownership rules. Rewrite against the end
  state, keeping the *reasoning* (each rule has a measured incident behind it and
  those incidents still explain why the new design is shaped as it is).
- `.opencode/skill/task-coordination/SKILL.md` — the whole workflow.
- `.opencode/skill/task-proposal/SKILL.md`, `idea-capture/SKILL.md` — if Stage A
  fragmented the TSVs, the append instructions change.
- `.opencode/run-mode.md` — the live-claim check is `ls .aurora/claims/` today.
- `PLAN.md` "Parallel development (multi-agent)" — the whole section.
- The decision log — new decisions for every choice made, supersede markers on
  D35/D45/D54/D56/D59 and anything else Stage B–D retires.
- `README.md` — whatever it says about running agents.

**Do this incrementally, at the end of each stage, not once at the end of the
migration.** A stage that ships without its doc update has not shipped.

---

## 8. Working rules for the migrating agent

- **One stage per session.** The one-task rule applies with full force: these
  stages are large, and a second one started on the first one's context residue
  is exactly the failure the rule exists to prevent.
- **Claim normally.** Take a claim from the board if the user has filed a row for
  the stage; otherwise work under the user's explicit override and say so in
  `SESSIONS.md`. Either way, follow the finishing duties that are in force *at
  the time you run* — which, mid-migration, may be the ones you are replacing.
- **Every stage ships green.** `pnpm test:core`, `pnpm lint:core`,
  `./scripts/task.sh lint` and the selftest all pass at the end of every session,
  and the board is usable by an ordinary agent who has never read this file.
- **Do the migration on a quiet tree.** Stages A and B rewrite coordination files
  under everyone; check for live claims first and ask the user to drain the board
  rather than working around live sessions.
- **Measure, do not assume.** The shared-target-dir question (Stage B), the merge
  conflict rate (Stage A), the claim race (Stage C) and the landing throughput
  (Stage D) each have a cheap experiment. Run it and record the number. This
  repo's decision log is valuable precisely because its entries cite measurements
  rather than expectations; keep that standard.
- **Rollback.** Each stage must be revertible by a single `git revert` of its
  commit plus, where relevant, deleting a directory (worktrees) or restoring the
  concatenated files (fragments). Say in the session log how to undo the stage
  you just landed.

## 9. Open risks worth naming before starting

1. **`PLAN.md` may not want to be fragmented.** Its continuous-argument quality
   is load-bearing for how agents reason about the project. Stage A must be
   allowed to conclude "leave it whole" and still be considered complete.
2. **Task-graph priority ordering has no obvious fragment-friendly replacement.**
   The current scheme is elegant and free. Whatever replaces it will be less so.
3. **Build cache under 20 concurrent agents is unproven.** This is the constraint
   most likely to make the end state ergonomically worse than today, and it is
   the reason Stage B exists as its own stage rather than as part of Stage D.
4. **Eventual consistency on the board is a new class of bug** — an agent acting
   on a stale view. It will not show up in a two-agent test.
5. **The protocol's complexity may not actually go down**, only move. Stage B and
   Stage C are net deletions. Stage D is a net addition (landing, retries, merge
   queue). If the honest accounting after Stage C says the remaining value of
   Stage D is small, stopping there is a legitimate outcome — multi-machine
   claims work at the end of Stage C, and only *landing* is still serialized
   through one tree.

---

## 10. Addendum T — session telemetry (user-ordered 2026-08-11, done; D76)

Not one of the original stages: added by user order when plan quota was
exhausting fast with nothing recording where it went. Every agent session now
cuts one row under `.aurora/stats.d/` between `done` and `commit` — tokens,
cost estimate, peak per-turn context, and a measured `llm/tool/stall/idle`
time split derived read-only from the opencode harness's own SQLite database
(`scripts/agent_stats.sh`; `task.sh stats` adds claim attribution; the
`session_info` plugin tool tells a session its own id). All 166 historical
top-level sessions were backfilled in the same commit, so the analysis
baseline predates the mechanism.

Why it lives in this document: the numbers exist to tune THIS pipeline. The
orchestration questions the remaining stage must answer — is landing
throughput actually a bottleneck, what does a 10-agent soak cost in tokens
and stalls, how much of a session is startup ritual — stop being matters of
opinion the moment every session leaves a row. Stage D's acceptance should
read its own soak's stats rows as evidence.

---

## 11. Addendum U — orchestration telemetry, and the soak that reframed D (user-ordered 2026-08-11, done; D77)

The harness database (§10) sees tokens and time; it cannot see gate retries,
landing races or regate costs, which are `task.sh`'s own events. D77 records
them as board refs — `refs/aurora/stats/<done|land>/<task>-<epoch>-<pid>-<rand>`,
one small blob per done-gate outcome and per land outcome, pushed create-only
and NEVER load-bearing (a failed push is a note, the ritual continues; a
land-time event cannot ride the finishing commit, and a committed event file
would need a land of its own, which recurses). `task.sh events [done|land]`
prints rows and a summary; `events clear --yes` wipes the namespace. This is
the orchestration slice of `IDEA-187`; its harness-side metrics (per-phase
token bracketing, re-read waste, compaction loss and the rest) remain an
analysis-pass call, unbuilt here.

**The 10-agent soak** (Stage D's acceptance experiment, now a permanent
selftest box: ten concurrent full rituals in real worktrees, real gates,
disjoint non-crate files, read back through the telemetry it just gained):

- 10/10 landed in **7 s wall**; history linear; zero lost work; zero
  leaked claims; ten green gates.
- **40 races and 40 rebase+regate rounds for 10 landings**; 4 of 10 agents
  exhausted the 5-attempt bound at least once and re-ran `land` (the
  documented recovery — 14 land invocations total). Regates were warm
  (~0.2 s); a real-crate pile-up would pay each one at full gate price,
  ~N²/2 gates for N synchronized landers.

**What this does to the D question.** CAS landing is CORRECT under maximum
contention but quadratic when landings synchronize; at realistic rates
(sessions land minutes-to-hours apart) contention is 0–1 rebases per land.
Branch-per-task as §6 sketches it would NOT reduce the contention — every
branch still lands into the same integration ref through the same CAS; what
it adds is in-flight visibility. What WOULD cut a pile-up is a landing queue
(serialize the rebase+regate behind a lock ref), worth building only if real
`events` rows ever show soak-like pile-ups outside a soak. That accounting —
stop here per §9.5, or build the queue, or build branch visibility — is the
user's call, made with these numbers rather than instead of them.
