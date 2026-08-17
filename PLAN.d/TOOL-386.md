### TOOL-386 -- Add a claimless 'Show roadmap' option to the run-mode start menu: loads a new show-roadmap skill that renders a well-formatted roadmap graph (phases, F-track, live board) plus a short blocking-chains summary (the transitive critical path, what each available row unblocks, what the pins gate), derived from task.sh's own graph walk -- the insight the user needs to order the next action. New read-only subcommand emits the graph data; claimless per D90 (no claim held while the user reads) ... done 2026-08-17

Filed by zephyr.20260817-082328-ad4 on 2026-08-17 via `task.sh file` (TOOL-98).
Raised at the user's direction: a menu row "Show roadmap" after the autostart
rows, giving "a VERY NICE formatted graph about the current roadmap ahead …
the insights the user needs to order the next actions … a short comprehensive
summary of blocking chains."

**The evidence.** Today the roadmap's shape is knowable only by reading
several artefacts at once: `./scripts/task.sh status`/`next` give the derived
order and what is claimable, PLAN.md holds the phases and the F-track, and the
blocking structure lives only implicitly in `.aurora/tasks.d/`'s dep edges —
nothing renders it. `task.sh` already computes the load-bearing piece: since
D70 its `status`/`next` sort not-done rows by **transitive not-done dependents,
most first** (scripts/task.sh:123-124, the Kahn walk at `derived_waves`,
scripts/task.sh:608-613), so "what unblocks the most" is already derived, not
hand-kept. But that number never reaches the user as a *picture*, and the
critical chain (the longest serial path that bounds the schedule) is nowhere
surfaced. An agent answering "what should I do next" re-derives this by hand
each session. The user wants it as a first-class, readable artefact at the
menu, before ordering work.

The design is fixed by three existing shapes, none of which this row reinvents:
- **A new start-menu row** — `.opencode/run-mode.md` "Present with the question
  tool" lists rows 1-3 (Normal run / Recurring ideas pass / Evaluation pass);
  this adds a fourth, **"Show roadmap"**, presented in the same shape. The
  auto-trigger lives in `.opencode/plugins/run-mode-menu.ts` (TOOL-377's
  stand-down latch); the menu doc is the authoritative row list.
- **A new skill `show-roadmap`** (`.opencode/skill/show-roadmap/SKILL.md`,
  currently a stub so this row's `files:` resolves) — loaded on that menu
  pick, on the `task-coordination` / `eval-*` precedent. It renders the graph
  and the summary; it does not compute them by hand.
- **A new read-only `task.sh` subcommand** (e.g. `task.sh roadmap`) that emits
  the graph data the skill formats — the SAME Kahn/derived-waves walk `status`
  already runs, surfaced as structured rows (id, title, wave, dep edges,
  not-done-dependent count, done/available/blocked/claimed state, pins) rather
  than re-parsed by the skill. One derivation, two surfaces (`status` and the
  graph), exactly the TOOL-385 "one parser" rule. Claimless per D90: the user
  reads the graph with NO claim held, so the pass sits beside the evaluation
  pass as a claimless menu branch — it mints a session id, cuts a stats row
  (`session_kind` derives, TOOL-164), files nothing.

**What done looks like.**
1. The run-mode start menu shows a "Show roadmap" row; picking it loads the
   `show-roadmap` skill (recommendation rule updated in run-mode.md; the menu
   stays claim-free).
2. `task.sh roadmap` (read-only) prints the graph dataset from the existing
   derived-waves walk — no second graph computation.
3. The skill renders a genuinely readable map: the phases and F-track from
   PLAN.md, the live board rows grouped/placed by wave and dependency, done
   vs available vs blocked vs claimed distinguished, pins marked — ASCII, not
   a new renderer dependency.
4. A short **blocking-chains summary**: the transitive critical path (the
   serial chain bounding the schedule), each *available* row's un-block count
   (what claiming it frees), and what the current pins gate — the three
   numbers the user orders work by.
5. A selftest pin in `scripts/task_selftest.sh` for the subcommand's output
   on a fixture graph (a known diamond/chain yields the exact expected rows
   and critical path).
6. AGENTS.md's Commands table gains the `task.sh roadmap` line.

**What it must not do.** No new dependency, no graph-image library, no Graphviz
— the rendering is ASCII and the derivation reuses `derived_waves`. Do not hold
a claim while the user reads (D90; the evaluation pass is the precedent).
Do not fork the graph logic into the skill or the plugin — it stays in
`task.sh`, surfaced by the subcommand. Do not disturb the existing menu rows
1-3 or the end-of-run menus (the run-mode.md edit is additive). Do not touch
`done`'s gate or the derived-order computation itself — this *surfaces* it.
Respect the five live `scripts/task.sh` rows it depends on
(TOOL-340/342/346/347/350) and TOOL-385 (`scripts/task.sh` + `task_selftest.sh`
+ AGENTS.md, ordered ahead of it).

**The extension it leaves room for (D12).** Once `task.sh roadmap` emits the
structured dataset, the same surface feeds: a `status --graph` ASCII view for
agents, the evaluation pass's roadmap seat (eval-roadmap reads the same
derivation today by hand), and a future "what-if I pin X" query (the dataset
already carries dependent counts) — each an additive caller, none a re-derivation.
The skill's graph layout is the part most likely to be revisited for polish;
keeping the *data* in `task.sh` and the *rendering* in the skill means a layout
rewrite touches one file, not the derivation.
