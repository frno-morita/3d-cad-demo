# Aurora run-mode menu (opencode sessions only)

A fresh top-level opencode session in this repo starts by OFFERING A CHOICE,
not by claiming work. The trigger is either:

- an automatic `[auto: session start]` message injected by
  `.opencode/plugins/run-mode-menu.ts` (so `opencode .` alone is enough —
  and exactly once per process: re-entering an existing session injects
  nothing, the plugin's stand-down latching on the first resume signal,
  TOOL-377), or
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

- live claims: `./scripts/task.sh claims` — every listed row is another agent
  mid-task (claims are board-remote refs since D73; there is no local
  directory to list);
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
2. Recurring ideas pass — triage .aurora/ideas.d/ (D42/D55: user-ordered,
   Fable-family, moonshotai/Kimi-K2.6, or Kimi 3)
3. Evaluation pass — read-only, panel-deliberated project review chaired by
   the `evaluate` agent, which inherits the invoking session's model
   (TOOL-122): general, performance, architect usability, orchestration,
   innovation, board refinement / product roadmap, stats analysis,
   mathematical/algorithmic soundness
4. Show roadmap — claimless, read-only (TOOL-386): loads the `show-roadmap`
   skill, which renders the roadmap graph (phases, live board by wave and
   dependency, states, pins) plus the blocking-chains summary — the
   transitive critical path, what each available row unblocks, what the pins
   gate — from `./scripts/task.sh roadmap`. The recommendation rule above
   never picks this row; it is there for the user to pick
5. Refresh ROADMAP.md — regenerate the dated snapshot file (TOOL-501): loads
   the `roadmap-refresh` skill, which runs as a NORMAL CLAIMED task — it
   edits `ROADMAP.md`, a tracked shared file — following that file's own
   "How to regenerate" procedure and appending one snapshot-history row.
   The recommendation rule never picks this row either; a refresh happens
   on the user's order (that is ROADMAP.md's whole maintenance model)

The question tool's own "type your own answer" row covers custom input; add no
catch-all option. Presenting this menu counts as the user ordering whichever
pass they pick.

On the answer:

- **Normal run** -> load the `task-coordination` skill and proceed exactly per
  AGENTS.md; when the task is finished and the final report is composed,
  present the end-of-run menu (see "End-of-run menus" below).
- **Recurring ideas pass** -> D55 gates this pass to Fable-family, moonshotai/Kimi-K2.6, and Kimi 3 models. If
   your system prompt names one of these models, read
  `.opencode/command/ideas-pass.md` and follow its template as your
  instructions. Otherwise decline per D55 and tell the user to run
  `/ideas-pass`, which pins the model.
- **Evaluation pass** -> the area choice happens here, the analysis on the
  `evaluate` subagent, which runs on the invoking session's own model
  (TOOL-122 — no pin; inheritance per opencode's subagent model rule):
  1. quick scan — PLAN.md head, `./scripts/task.sh log 3` (the session log,
     newest first — D68), `./scripts/task.sh status` — just enough to pick a
     recommendation, no deep reading (the `evaluate` agent runs its own
     context scan when spawned; this one only steers the menu);
  2. ask with the question tool, these rows, this order, appending
     "(Recommended — <one short reason>)" to exactly one:
     1. General evaluation
     2. Performance
     3. Real world usability
     4. Task orchestration pipeline
     5. Innovation
     6. Board refinement / product roadmap
     7. Orchestration stats analysis
     8. Mathematical/algorithmic soundness
     (custom typing stays enabled — that is the "type your area to evaluate"
     row);
  3. **Every area is a panel, chaired for that area** (TOOL-169). Spawn the
     `evaluate` subagent via the task tool, passing the chosen area and
     whether live claims exist. It chairs the area named in
     `.opencode/agent/evaluate.md` and returns a **structured brief**, never
     a finished report: the **diagnosis** (evidence `path:line`, row ids,
     recomputed numbers), the **proposals** (numbered; the area's proposal
     type per that playbook), and a **recommended panel of three to five
     discussion angles appropriate to the area** — the chair's own concern
     leads, and seats that cannot challenge THIS area's proposals stay
     empty (a usability seat on the Performance panel is an empty chair;
     each area's `eval-<area>` skill fixes its default roster — TOOL-378).

     Relay that brief to the user in full, then ask with the question tool
     — a `multiple: true` picker over the proposed panel angles plus every
     proposal, so the user steers both who sits at the table and what is on
     the agenda before any subagent runs. Then convene the panel: spawn one
     `general` subagent per chosen angle IN PARALLEL (a single message with
     one task call per member — the `evaluate` agent stays single-chair;
     panel members are `general` so several can deliberate at once). Each
     member's prompt carries the chosen angle, the full diagnosis, the
     agenda proposals, and the same read-only discipline the evaluate agent
     holds (no claims, no edits, no filings — a member's whole product is
     its position). Ask each member to return: challenges to the proposals,
     the priorities it would set, and any NEW tasks its angle implies (each
     as a ready-to-file row: title + files + deps). Synthesise the positions
     into one plan — consensus and genuine disagreements both stated, never
     smoothed over — and relay it to the user. Filing follows the existing
     rule for evaluation output: nothing is claimed, edited, or filed in
     this pass; the "Do now" menu below is where accepted proposals become
     board rows (filed per `task-proposal`) or roadmap entries.

     **Orchestration stats analysis area** — the same flow, with one extra
     question: before ANY panel runs, ask the user for the seat's pricing
     premise (flat-rate vs metered) if it is not already known — the
      2026-08-14 pass re-ran its whole panel when the premise changed, and
      asking first is one question instead of eight subagents. If a premise
      change arrives mid-pass, re-convene the same seats with their prior
      positions plus the new premise (that pass's pattern) — it worked well.

      **Mathematical/algorithmic soundness area** — the same flow, with the
      panel framed as the user's committee: PhDs in mathematics
      specialising in algorithms and geometry theory, referees for the
      kernel and the algorithms around it. Spawn the panel members with the
      same read-only discipline and ask each for verdicts in the four
      shapes the `eval-soundness` skill fixes (proved / refuted / missing precondition /
      test strengthening) rather than generic challenges; a refuted claim
      must carry the concrete counterexample input.
  4. present the end-of-evaluation menu (see "End-of-run menus" below).
  Direct route, any time: `/evaluate [area]` — the end-of-evaluation menu
  applies there too.
- **Show roadmap** -> load the `show-roadmap` skill and follow it (TOOL-386).
  It renders from `./scripts/task.sh roadmap`, claims nothing, edits nothing,
  files nothing — the user reads the map with the board untouched (D90). When
  the rendering is delivered, present this end question, rows in this order,
  appending "(Recommended — <one short reason>)" to the first:
  1. Order work — the user names what happens next (a Normal run on a named
     task is the usual pick after seeing the map)
  2. Exit — end the session per the Exit branch below
  Exit here runs the same close as the evaluation Exit branch: D18 queue
  block, sign-off when nothing is left waiting, then `opencode_exit` as the
  very last action (same skip rule when the tool is absent).
- **Refresh ROADMAP.md** -> load the `roadmap-refresh` skill and follow it
  (TOOL-501). Unlike Show roadmap this branch DOES claim: the skill files a
  one-off board row owning `ROADMAP.md`, `start`s it, regenerates the
  snapshot in the workspace per ROADMAP.md's own "How to regenerate"
  section, and closes with the full AGENTS.md finishing duties (done,
  write-ups, stats, finish). The refresh is the session's one task; the
  end-of-run menu is the normal-run one below.
- **A typed custom answer** -> treat it as the session's instruction.

The menu itself claims no task, edits no file, and never counts as the
session's one task.

**A claimless session still cuts a stats row (TOOL-164).** Menu, evaluation
and ideas sessions hold no claim, so `task.sh stats` records `task '-'` — and
that is correct: the row's `session_kind` key (`task|eval|ideas|menu|migration|user-order`,
derived, never claimed) is what names the session, not the `task` field. Cut
it the same way everyone does, between the work and the final report:
`./scripts/task.sh stats <ses_id> <your id>` (the `ses_id` comes from the
`session_info` tool; no such tool — headless runs, subagents — means skip,
and `stats --backfill --update` writes the row later). A menu session that
only presented a choice and ended still cuts one before it exits.

## End-of-run menus

The evaluation pass and the normal run both END with a question, not a bare
stop: AGENTS.md's corollary "the user decides what comes next" is, in an
opencode session, an interactive choice presented with the question tool. A
pick counts as the user ordering that work — what is being kept is only the
guard that the agent never *continues on its own*.

**The session ends with a question, never a bare sign-off.** The sign-off
line (`Done for now 🎉 ...`) lives ONLY inside the Exit branch described
below. It is the final action of the Exit branch, and it must never appear
while a menu is open, after a question, or in any other circumstance.

**Guard rule:** if the agent has already signed off, it MUST NOT present a
question afterward. Conversely, if presenting a question, the agent MUST NOT
sign off. These are mutually exclusive end states.

**The end-of-run menu is claim-aware (D90).** A session holding a LIVE claim
presents the Exit/Do-fixes menu only AFTER `finish` has landed (the claim is
released at `land`); before that point it finishes its work. The measured
reason: end-of-run menus presented with a claim live produced 3 of the 4
overnight menu parks in the stats corpus — the question waits, the claim
blocks the board, and the user is asleep. If a user answer is genuinely
needed mid-claim, the AGENTS.md question-placement rule applies: the pause
ends the session, and the typed answer re-opens it.

### After an evaluation pass

Relay the synthesis first (in full, D18 queue block included), then ask —
these rows, this order, appending "(Recommended — <one short reason>)" to
exactly one:

1. Do now — execute the report's recommendations in this session
2. Run another evaluation pass — back to the area menu
3. Exit

Recommend "Do now" when the synthesis names concrete, currently-actionable
work (an available board row, a ready-to-file defect); otherwise recommend
"Exit". Recommend "Run another evaluation pass" only when the synthesis
itself flags another area as urgent. After an **Innovation** pass, "Do now"
means turning the proposals the user accepts into board rows or roadmap
entries (ask which, then file per `task-proposal`) — building one is never
this session's work — so recommend "Exit" unless the user has already named
an acceptance. A **Mathematical/algorithmic soundness** synthesis that
refutes a live algorithm (a concrete counterexample to something the
kernel claims today) is exactly the concrete, actionable work "Do now"
exists for — recommend it there.

On the answer:

- **Do now** -> the report's recommendations become the session's
  instruction. Plan them (todo list), then execute: board work through a
  task-coordination claim with the full AGENTS.md finishing duties, new work
  as task-proposal rows, doc fixes directly. Heal before you file
  (TOOL-341): a pass filing N rows first amends the rows its own premises
  touched in-session — dep edges, evidence lines, files columns of rows this
  pass filed or re-judged — recording the amendment in the row (the TOOL-305
  in-row route is the precedent, TOOL-327's file-a-row-to-amend-a-row the
  anti-precedent), and may NOT file a new claimable row whose entire scope is
  amending such a row. TOOL-247's shared-file rule governs quiet-tree
  claimless edits, not a Do-now session healing its own output. When
  finished, report and present the normal-run end menu below. **Do not sign
  off here** — the normal-run menu owns the eventual exit.
- **Run another evaluation pass** -> repeat the evaluation flow from its area
  question (step 2).
- **Exit** -> close per "Ending a session" in AGENTS.md: the closing message
  carries the D18 queue block (re-paste it if the report is no longer the
  last message) and, when nothing is left waiting, the sign-off. Then — after
  that message, as the session's very last action — call the `opencode_exit`
  tool, which closes the TUI about a second later. Skip the call (and say
  nothing about it) when the tool is not in your toolset: headless runs and
  sessions started before `.opencode/plugins/session-exit.ts` loaded do not
  have it, and ending the turn is then the whole exit.

### After a normal run (and after "Do now" work)

When the session's task is done, committed, and the final report composed —
the point where AGENTS.md says "report the board and stop" — present the stop
as a question. Rows in the order the agent recommends, appending
"(Recommended — <one short reason>)" to the first row; the default order is:

1. Exit — end the session
2. Do fixes/actions — execute the follow-ups this session surfaced (name
   them concretely: rows just filed, defects noticed, the board's next pick)
3. Something else — the user types what should happen instead

Exit leads by default for the one-task rule's own reason: a fresh session
re-reads PLAN.md and AGENTS.md, and a second task started on this session's
residue guesses where a fresh read would check. Put "Do fixes/actions" first
only when the session surfaced follow-up work that is both urgent AND small
(a one-file defect just filed, a doc fix an available task would soon make
expensive); a large or unrelated next task is always better served by Exit.

On the answer:

- **Exit** -> closing message: D18 queue block if it is not already the last
  message, then the sign-off per AGENTS.md — then the `opencode_exit` tool as
  the very last action, exactly as the evaluation Exit branch above describes
  (same skip rule when the tool is absent).
- **Do fixes/actions** -> a user order for the named follow-ups: a fresh
  task-coordination claim per board task, with the same finishing duties
  (done, PLAN.md/session log, commit, queue report) each time. Watch
  context honestly: if the follow-up needs more than the window can carry
  cleanly, say so and recommend Exit instead of starting it.
- **Something else** (or any typed answer) -> treat it as the session's next
  instruction.

### Fallback: when the question tool is unavailable

If the `question` tool is not in your toolset (headless run, subagent, or
other harness limitation), you cannot present the end-of-run menu. In that
case, say: "I should ask you to exit or continue, but I cannot present a
menu in this environment. Please type `exit` or tell me what should happen
next." — and do NOT sign off. The session remains open until the user
replies or the harness ends it.
