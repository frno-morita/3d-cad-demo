### TOOL-28 — `claim` checks the owner it is handed (D37, promoted from `IDEA-100`, 2026-08-07) — done 2026-08-08

**Shipped, and the call D37 left open is recorded as D53: `claim` REFUSES.** The
reasoning, the two accepted shapes and the durable-id design are in that row of
the decision log rather than repeated here. What the reader of this section needs
beyond it:

- **`$(whoami)-$$` is gone from `cmd_claim`, not quietened.** Owner resolution is
  now: explicit argument, then `AURORA_AGENT`, then the one session recorded
  today, then refusal. Nothing manufactures a name.
- **The suite renamed its fixture owners** (`tester` → `corona`, `neighbour` →
  `substorm`, `tester2` → `australis`, `someone-else` → `keogram`, `a1..a4` → four
  distinct stems). That is not cosmetic: the bulk of the 343 pre-existing checks
  now run through a **bare vocabulary stem**, so D33's "the suffix stays optional"
  is asserted continuously by the whole suite rather than by one case.
- **37 new checks, and all three directions were watched failing** against
  deliberately broken copies of `task.sh`: guard disabled → 10 red (the refusals);
  vocabulary half removed → the bare-stem acceptance red; `record_session`
  neutered → 8 red (the durable half). 380 checks pass, 1 skipped.
- **`IDEA-101` was not folded in.** The new cases all drive `run_as -`, which
  unsets `AURORA_AGENT`, so none of them reads the invoking agent's environment.
- **A follow-up this row could not take:** `done` and `release` still compare no
  owner at all, so a *valid-shaped* agent can still finish another agent's task.
  That is a wider change than "claim gains a check" and is left to the board.

**This row exists because the user answered a question, not because an agent
found a defect.** `IDEA-100` reached `decide`, was re-reported under D18, and the
user chose option **(c)**, recorded as D37. The pass that received the answer had
already spent its one promotion and said so in the row's own outcome column,
directing the next pass to promote it *first*. That is what this is.

**The measurement that decided it, and why it rules out documentation.** The
failure is not that agents forget the naming convention — it is that in some
harnesses they **cannot comply**. `export AURORA_AGENT="$(./scripts/task.sh
session <stem>)"` in one tool invocation reads *empty* in the next, reproduced
twice on 2026-08-07: `australis.20260807-125932-fbb` duly recorded owner
`deck-397636`, and `borealis.20260807-165522-0a6` reproduced it with `env`
showing no `AURORA` variable at all. `deck-397636` is `cmd_claim`'s
`$(whoami)-$$` fallback doing exactly what it was written to do. So option (a),
documentation alone, prescribes the idiom that is itself what fails — and it has
already been tried: the six-name vocabulary has been written down since `TOOL-7`
and three of the six were still reused inside one day. Option (b), a nudge in
`claim`'s output, is a message read by an agent with no way to act on it.

**Two halves, and D37 leaves both implementations open on purpose.**

1. **`claim` checks.** An owner string matching *neither* the aurora vocabulary
   *nor* the session-id shape is refused or flagged. Whether it refuses or merely
   flags is this row's call — **decide it and record it here**, the way `3.0a`
   was made to settle `Aabb` deliberately rather than by accident.
2. **The id does not depend on the environment.** A file, an argument, or both.
   Note before building anything: `cmd_session` already *prints* the id and
   `cmd_claim` already accepts it as an explicit third argument, so the cheapest
   honest form may be making that printed id durable rather than adding a
   mechanism.

**D33 still binds, and it is the trap.** The suffix must not become mandatory:
a bare vocabulary stem stays legal, and only a string matching *neither* shape is
the target. Ownership keeps keying on the **stem**, which is what lets a claim an
earlier session made still be yours — `owner_other_claims` splits at the first
dot for exactly that reason and must keep doing so. Every existing
claim / `mine` / `release` / stale-takeover case stays green.

**Why the skill is in the file set and `AGENTS.md` is not.** The
`task-coordination` skill is where claiming is *taught*, and its
`Your agent id` section prescribes the export idiom this row invalidates —
changing `claim`'s contract without changing the page that teaches it leaves an
agent refused with no guidance. `AGENTS.md` is `TOOL-22`'s and stays so. That row
is ordered **behind** this one, for the reason D37 states itself: it owns the one
file every session loads unconditionally, and it should document the checked form
once rather than write the bare export and be corrected afterwards. The edge is
an *ordering* constraint over no shared file — `TOOL-19`/`TOOL-20`'s shape — and
it moved `TOOL-22` from wave 4 to 5. `TOOL-11` also gained a dep so the
`task.sh` spine stays ordered; it costs `TOOL-11` nothing, being blocked on
`TOOL-19` already, and equal waves are legal, so nothing cascades through
`TOOL-13`/`TOOL-26`/`TOOL-27`/`SETUP-3`.

**Editing a `SKILL.md` has a trap no file in this repo can fix.** The Skill tool
serves a copy cached at *session start*, so re-loading the skill after you edit
it returns the **pre-edit** text and your change will look as though it failed.
Verify with `Read`, never by re-loading.

**What it must not do.**

- **No new checker.** `claim` gains a check; nothing else does.
- **Do not touch `next`/`status` output.** That is `IDEA-105` and `IDEA-117`, and
  they pull it in opposite directions — see their cross-linked corrections.
- **`IDEA-101` is adjacent and is not folded in.** `task_selftest.sh`'s
  no-argument `mine` check reads the *invoker's* `AURORA_AGENT`. Do not fix it
  here — but do not let your new cases depend on the invoker's environment
  either.
- **A failing case per direction.** An owner outside both shapes *and* a bare
  vocabulary stem that must still be **accepted**. A guard that has never failed
  is how `TOOL-2` first shipped broken.

