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
- Report the pass's own cost against what it resolved (panel, 2026-08-14):
  the closing block names the session's model and `cost_est` from
  `./scripts/task.sh stats <ses_id> <your id>` beside the resolved count
  (promoted/rejected/settled) and the queue depth left. The pass is claimless,
  so the row's `task` is `-` and its `session_kind` derives to `ideas` from the
  template's own text in the session's parts (TOOL-164) — that derived kind,
  never a claimed id, is what names the pass in the corpus. A pass that resolves
  ZERO rows is reported as a finding, not a routine close — on a flat-rate
  seat the scarce resource is user attention and wall-clock, not dollars, so
  there is no dollar threshold; the zero-resolution flag is the whole test.
- A verdict edits ONE row's own file (`.aurora/ideas.d/IDEA-<n>.tsv`, D69);
  a promotion also creates the task's row file AND its brief
  (`PLAN.d/<id>.md`, D71). Touch no other row; `./scripts/task.sh lint` must
  be clean after.
- End with the normal session ritual: session-log fragment (`./scripts/task.sh
  log path <your id>`, D68), the commit, and the D18 queue block in your final
  message. Committing is the step this pass does differently: claimless means
  no workspace, and no id for `task.sh commit|land|finish` to take, so commit
  by hand in the PRIMARY checkout with the two typed git commands the repo
  allows — read `git status --short` first (dirt you did not make is another
  session's; leave it), `git add` the files you touched, which takes the
  untracked row, brief and fragment a promotion creates, then
  `git commit -m "ideas pass: …"`. Publish with `./scripts/task.sh sync`: it
  fast-forwards the board to this checkout, so the next workspace sees your
  rows. Divergence there means a session landed mid-pass — report it, do not
  reconcile.

This pass is the session's one task. Claim nothing, and stop after it.
