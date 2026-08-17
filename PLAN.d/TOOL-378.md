### TOOL-378 -- Split evaluate.md's eight per-area playbooks into granular eval-<area> skills: chair persona, read list, default panel roster, proposal shape move to .opencode/skill/eval-*/SKILL.md loaded on area choice; the chair core (concurrency check, context scan, three standing questions, brief shape, filing duty) and the deny-permissions stay in the agent file; dedupe the area enumeration so the agent and run-mode point at one canonical list

Filed by twilight on 2026-08-17 via `task.sh file` (TOOL-98), user-ordered in
the same conversation ("file a task, claim it and do #1 ... make it granular
for each persona and evaluation type"). Third claim of a user-ordered
three-claim session (TOOL-348 + TOOL-351 landed first as its dep edges).

**The evidence.** `.opencode/agent/evaluate.md` is 429 lines / 26 KB and every
evaluation session carries all of it, yet the per-area playbooks (lines
151-331: chair persona, read list, default panel roster, proposal shape) are
conditionally needed — a session chairing Performance never reads the
usability playbook. The eight areas are ALSO enumerated twice: the agent
file's step-2 menu (lines 91-98) and `.opencode/run-mode.md`'s interactive
menu — the duplication shape this repo's `0.1a` failure mode names. Skills
are the repo's existing per-concern granular unit (idea-capture,
task-coordination, task-proposal); one eval-<area> skill per area matches
that convention and the load trigger (area chosen -> load that area's
skill). `task.sh file` refuses files that do not exist, which is why the
files column owns the `.opencode/skill` directory rather than eight
not-yet-created SKILL.md paths — and per-persona files (one skill per panel
seat) would mean dozens of empty stubs, so the granularity is per AREA,
each skill carrying its chair persona + panel roster + proposal shape.

**What done looks like.** Eight skills exist —
`.opencode/skill/eval-{general,performance,usability,orchestration,innovation,roadmap,stats,soundness}/SKILL.md`
— each holding exactly that area's playbook: frontmatter description keyed
to the area's load moment, chair persona, read list, default panel roster,
and proposal shape (the soundness skill carries the four verdict shapes;
innovation the five-part proposal; roadmap the re-order/re-scope/promotion/
new-feature types; stats the tooling/ritual/habit classification).
`.opencode/agent/evaluate.md` keeps the chair core (claim-nothing preamble,
concurrency check, context scan, three standing questions, brief shape,
filing duty) and its deny-permissions, and its per-area bullets shrink to
one-line pointers at the skills; the eight-area enumeration lives in ONE
place with the other file pointing at it. `.opencode/run-mode.md` and
`.opencode/command/evaluate.md` keep working with pointers updated. No
evaluation behaviour changes — this is a relocation, and the moved text
survives verbatim except where a pointer replaces a copy.

**What it must not do.** Must not change the permission frontmatter (agent
config, not prompt text — cannot live in a skill). Must not move the chair
core into skills (every area needs it; skills are per-area). Must not split
per persona — dozens of seat files with no independent load trigger is the
over-granular shape the row considered and refused. Must not touch
`scripts/`, `AGENTS.md` (its one-line skills mention stays accurate), or
the ideas-pass command. Must not restate moved content in two places — a
pointer, never a second copy (0.1a).

**The extension it leaves room for (D12).** A ninth evaluation area becomes
one new `eval-<area>` skill directory plus one menu row — no edit to the
agent core — which is exactly the growth the split exists to make cheap.
