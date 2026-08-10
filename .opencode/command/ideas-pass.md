---
description: >-
  Recurring ideas pass — triage .aurora/ideas.d/ on a Fable-family model
  (D42/D55). Invoking this command IS the user ordering the pass.
model: anthropic/claude-fable-5
---

Run a triage pass over `.aurora/ideas.d/` now. D42 says the user orders these
passes; this invocation is that order. D55's model gate is satisfied — this
command pins a Fable-family model.

The authoritative rules are `.aurora/ideas.d/README.md` and PLAN.md decisions
D13/D14/D41/D42/D55, plus the `idea-capture` and `task-proposal` skills for row
and promotion mechanics. Read them; in brief:

- Mint a session id first (`./scripts/task.sh session <unused stem>`). The
  pass runs claimless.
- Judge every open row; never a row your own session raised. Reject on the
  row's own text where it suffices; re-measure only what you promote.
- Promote at most three (D55), cheap outcomes first (D14), each promotion with
  full task-proposal rigor (ordering, `files:` overlap, `task.sh lint` clean).
- `decide` rows belong to the user: re-report them verbatim, never answer
  them.
- A verdict edits ONE row's own file (`.aurora/ideas.d/IDEA-<n>.tsv`, D69);
  a promotion also creates the task's row file AND its brief
  (`PLAN.d/<id>.md`, D71). Touch no other row; `./scripts/task.sh lint` must
  be clean after.
- End with the normal session ritual: session-log fragment (`./scripts/task.sh
  log path <your id>`, D68), D54/D56 pathspec commit of exactly the files you
  touched, and the D18 queue block in your final message.

This pass is the session's one task. Claim nothing, and stop after it.
