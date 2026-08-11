### TOOL-81 — waive the TOOL-70/71/72 mint-stale findings (burned 2026-08-11) … done 2026-08-11, NO EDIT

**Evidence.** airglow.20260811-082751-87a (the 1.8 session) minted TOOL-70,
TOOL-71 and TOOL-72 at 08:44:39-40Z for two wasm_api defect rows it could not
file: a new row owning a `crate-wasm/src/wasm_api/*` file needed dep edges added
into TOOL-56/SETUP-3's row files while `.aurora/tasks.d` sat inside TOOL-68's
live claim. The content landed as IDEA-194/195 instead; the ids burned
(`SESSIONS.d/20260811-084413Z-airglow.20260811-082751-87a.md`). A burn cannot
be waived on its own day — a waiver matching no finding is itself
stale-waiver red — so from 2026-08-12 lint reports three `mint-stale`
findings to whichever session runs it first (2026-08-11 orchestration
evaluation, F1: the fix would land on an uninvolved agent with no context;
this row carries the context instead).

**What done looks like.** Claim on/after 2026-08-12, when the findings are
live. Append to `.aurora/waivers` exactly:

```
# lint-waive: mint-stale TOOL-70  -- burned 2026-08-11 by airglow.20260811-082751-87a (1.8): row unfileable under wasm_api dir locks + TOOL-68's tasks.d claim; content landed as IDEA-194/195
# lint-waive: mint-stale TOOL-71  -- burned 2026-08-11, same session and reason as TOOL-70
# lint-waive: mint-stale TOOL-72  -- burned 2026-08-11, same session and reason as TOOL-70
```

`./scripts/task.sh lint` then ends `0 finding(s)` in both sections.

**Must not.** Do not file rows for the burned ids and never reuse the
numbers (TOOL-52). Touch no other waiver line. If TOOL-80's burn-recording
mechanism landed first and lint is already green without these lines, verify
that and complete this row with no edit, saying so — do not paste waivers a
green lint does not need. If the findings are live, this paste is the fix
regardless of TOOL-80's state.

**Outcome (2026-08-11): the "no edit" branch, verified.** TOOL-80 landed first
and recorded all three burns — `refs/aurora/burns/TOOL-70|71|72`, written by
keogram.20260811-121604-e8f, reasons naming airglow's 1.8 — so `.aurora/waivers`
is untouched and the three lines above were never pasted. Verified at the code,
not from the queue block: `scripts/task.sh#lint` tests `gid in burnby` BEFORE
the same-day check and before the `mint-stale` finding, and `continue`s, so a
burn answers at **any** age — 2026-08-12 included, which was the date this row
was waiting for. Both passes read `0 finding(s)` and the three ids print as
queue-block notes. Nothing here is owed later: had the waiver lines existed,
that same branch keeps them legal (`bkeep`) and flags them redundant rather
than turning them stale-waiver red.
