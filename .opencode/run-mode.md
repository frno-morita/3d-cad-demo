# Aurora run-mode menu (opencode sessions only)

A fresh top-level opencode session in this repo starts by OFFERING A CHOICE,
not by claiming work. The trigger is either:

- an automatic `[auto: session start]` message injected by
  `.opencode/plugins/run-mode-menu.ts` (so `opencode .` alone is enough), or
- a first user message that names no concrete work ("go", "hi", "next",
  "what should I do", or similar).

Skip the menu entirely when:

- you are a subagent (spawned via the task tool) or the `evaluate` agent;
- the session already carries a real user instruction — a named task, bug,
  question, or slash command. Follow it instead; if the auto-trigger and a
  real instruction both arrived, answer the instruction and do not mention
  the menu;
- the menu was already presented once in this session.

Before presenting, gather two facts (one command each; claim nothing, write
nothing):

- live claims: `ls .aurora/claims/` — any `<id>.lock` directory is another
  agent mid-task;
- queue depth: the `idea queue:` line of `./scripts/task.sh lint`.

Recommendation rule, deterministic:

1. any live claim -> recommend option 1 (the evaluation pass wants a quiet
   tree, and an ideas pass rewrites coordination files under live sessions);
2. else open count >= 15 -> recommend option 2;
3. else -> recommend option 3 (the evaluation pass is meant for exactly this:
   no other agent running).

Present with the question tool — these rows, this order, appending
"(Recommended — <one short reason>)" to the single row the rule picked:

1. Normal run — claim one task via task-coordination and follow AGENTS.md end
   to end
2. Recurring ideas pass — triage .aurora/ideas.tsv (D42/D55: user-ordered,
   Fable-family model only)
3. Evaluation pass — read-only project review on the `evaluate` agent (Fable):
   performance, future-proofing, architect usability, orchestration

The question tool's own "type your own answer" row covers custom input; add no
catch-all option. Presenting this menu counts as the user ordering whichever
pass they pick.

On the answer:

- **Normal run** -> load the `task-coordination` skill and proceed exactly per
  AGENTS.md.
- **Recurring ideas pass** -> D55 gates this pass to Fable-family models. If
  your system prompt names a Fable-family model, read
  `.opencode/command/ideas-pass.md` and follow its template as your
  instructions. Otherwise decline per D55 and tell the user to run
  `/ideas-pass`, which pins the model.
- **Evaluation pass** -> the area choice happens here, the analysis on the
  Fable-pinned agent:
  1. quick scan — PLAN.md head, SESSIONS.md tail, `./scripts/task.sh status`
     — just enough to pick a recommendation, no deep reading;
  2. ask with the question tool, these rows, this order, appending
     "(Recommended — <one short reason>)" to exactly one:
     1. General evaluation
     2. Performance
     3. Real world usability
     4. Task orchestration pipeline
     (custom typing stays enabled — that is the "type your area to evaluate"
     row);
  3. spawn the `evaluate` subagent via the task tool, passing the chosen area
     and whether live claims exist, asking it to return the full report; relay
     that report to the user in full, not summarized.
  Direct route, any time: `/evaluate [area]`.
- **A typed custom answer** -> treat it as the session's instruction.

The menu itself claims no task, edits no file, and never counts as the
session's one task.
