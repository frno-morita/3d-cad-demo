### TOOL-9 — a task cannot see what other sections say about it (promoted from `IDEA-30`, done 2026-08-07)

**What landed**, so the design below reads as the record it now is:
`show` prints three blocks, each silent when empty — `PLAN.md` sections grouped by
heading, `ideas.tsv` rows naming the id, and `ideas.tsv` rows naming one of the
task's files and no id at all — and `lint --waivers` names every waiver in force.
The session-log entry for 2026-08-07 carries the measurements, the six mutation
runs and the two decisions the brief below left open (how a prose row actually
names a file, and what to do about a basename several rows share).

`task.sh show <id>` prints the row and then one sentence: "Design notes for `<id>`
are in `PLAN.md`." That is true and incomplete. Design notes *addressed to* an id
are scattered across other ids' sections, and nothing points at them.

**Four instances, in both files and both directions.**

1. `PLAN.d/2.2.md#2.2 — CPU pick geometry` — the `2.2` section is where `RECUR-IDEAS` is told how to
   judge `IDEA-8` ("`RECUR-IDEAS` should judge `IDEA-8` against what `2.2`
   actually lands"). Two passes found it only by grepping for an unrelated reason;
   a pass that did not think to look would have judged the top row blind. It cost
   three passes and was closed only when this pass rejected the row.
2. `PLAN.d/TOOL-9.md#no depth ordering in` — "`geometry/mod.rs`, so whoever takes it will need that file
   too", which is a **file-ownership** fact living outside the `files` column of
   the row it constrains.
3. `IDEA-7`, `IDEA-29` and `IDEA-31` each end with a correction addressed to
   whoever next edits a file — widen `%-9s` to `%-11s`, fix the
   `Capabilities::default()` comment at `crate-wasm/tests/shaders.rs#fn parse_and_validate`, print the top open
   row — parked inside a **`rejected`** `ideas.tsv` row. `IDEA-31`'s own outcome
   says so: it is "`IDEA-30`'s shape one level down". Three deliberate decisions
   are currently stored where nothing will read them.
4. The volume is not marginal: `2.1` is named **32** times in `PLAN.md`, `1.2` 19,
   `TOOL-7` 16, `0.4c` 11. Counted this pass, and it is what decides the output
   shape below.

**Why this is worth a row when the repair of a single stale citation is not**
(`IDEA-13`, `IDEA-26`). Those two ask for `PLAN.md` to be *edited*, and no row can
declare `PLAN.md` in `files` without nominally forbidding the session-log duty
every agent has. This row edits `scripts/`, reads `PLAN.md`, and changes nothing
in it — so the ownership objection that blocks both of those does not apply here.
It is the same move `TOOL-8` made for `ideas.tsv`: buy the read, not the write.

**What makes it cheap is that `cmd_claim` already calls `cmd_show`**
(`scripts/task.sh#cmd_next()`), so anything added to `show` prints at the exact moment an agent
takes the task and has not yet read anything. One function, two consumers.

**What done looks like.** `show <id>` gains two sections after the row and before
the "Design notes" line, both silent when empty:

- **`PLAN.md` cross-references.** Every `PLAN.md` section, identified by its
  heading, that mentions `<id>` and is not `<id>`'s own section. One line per
  section: the heading text, the count, and the first line number. **Group by
  section; do not list every line** — 32 lines for `2.1` is a wall nobody reads,
  8 headings is a map. A section "is `<id>`'s own" when its heading begins with
  `<id>` after the `###` marker; ids with more than one section (`0.5b` has one,
  `2.1` has one, but do not assume) must all be suppressed, so match every
  heading, not the first. **Some tasks have no id-prefixed section at all and that
  is not a defect** — id-prefixed sections belong to tasks that are done or were
  promoted from an idea, while original phase-plan tasks keep their notes under
  their Phase heading (`1.1` and `4.0` are the two, established in the 2026-08-06
  `keogram` entry). For those, every match is a cross-reference and the list *is*
  the pointer to their real notes, which is the behaviour to want: do not special-
  case them, and do not report a missing section as a finding.
- **`ideas.tsv` rows.** Every row whose idea text or outcome names `<id>`, with
  its status, `open` rows first. This is the half that discharges `IDEA-33`: five
  `open` rows name `2.1` (`IDEA-19`, `-20`, `-27`, `-32`, `-33`), which is the
  integration backlog that row says nothing sums. Print `rejected` and `promoted`
  matches too — instance 3 above is entirely inside rejected rows.
- **`ideas.tsv` rows naming one of the task's `files`, not just its id** (folded
  in from `IDEA-55`, `RECUR-IDEAS` 2026-08-07). A row that names a *file* and no
  id is invisible to an id-keyed scan, and that is the majority case, because an
  agent who cannot find an owner writes down the file it could not place. Measured
  this pass, each with an **available** row on the other side: `crate/src/wasm_api.rs`
  is named by six `open` rows (`IDEA-20`, `-32`, `-40`, `-42`, `-43`, `-84`) while
  `0.7b` owns it and is claimable now; `crate/src/kernel/topo/validate.rs` by four
  (`IDEA-57`, `-58`, `-67`, `-69`) while `0.4f` is claimable and its brief covers
  exactly one of them; `crate/src/kernel/tess.rs` by two (`IDEA-38`, `-39`) while
  `0.5c` is claimable. The row's own founding case is already **spent** — it named
  `topology.rs` and `0.4e`, and `0.4e` is done, so the agent it was written to warn
  came and went unwarned. Match a declared path as a **substring of the row text**,
  and match a declared *directory* against paths beneath it (`0.4g` declares
  `crate/src/kernel/ops`), which is the containment case `lint` already handles.

**The token match is the one place this can go quietly wrong.** Ids are not
prefix-free: `0.4` is a prefix of `0.4b`, `0.4c`, `0.4d`; `0.8` of `0.8a`; `2.1`
of `2.10` if one ever exists; `TOOL-1` of `TOOL-12`. A naive `grep 0.4` reports
every mention of four other tasks, and — worse — `.` is a regex metacharacter, so
`grep 0.4` also matches `0x4` and `0-4`. Match the id as a **delimited literal**
(escape `.`, require a non-`[0-9A-Za-z._-]` boundary either side) and cover it in
`task_selftest.sh`: a fixture where `0.4b`'s section mentions `0.4c` must not
report a cross-reference for `0.4`. That test is the reason to write this row
carefully rather than in one `grep -c`.

**Non-vacuous selftest, per `TOOL-2`.** `task_selftest.sh` copies `task.sh` into a
sandbox `ROOT` (`scripts/task_selftest.sh#SCRIPT_UNDER_TEST=`), so a synthetic `PLAN.md` and
`ideas.tsv` fixture belong there — not assertions against the real files, which
would encode today's line numbers and rot exactly as `IDEA-26` describes. Two
cases at minimum: a fixture where a cross-reference exists must report it, and
the prefix case above must not.

**You inherit a red suite; fix it here, and not by bumping the number** (folded
in from `IDEA-47`, `RECUR-IDEAS` 2026-08-07). `scripts/task_selftest.sh#3 finding(s) waived`
asserts the real board's waiver **total**, and `0.3b` added a fourth
(`.aurora/waivers#lint-waive: overlap 0.3b 0.4c`), so the selftest exits 1 at
1 of 212 checks and `.github/workflows/ci.yml#./scripts/task_selftest.sh` runs it.
That waiver is uncommitted as of 2026-08-07, so CI goes red on the next push
rather than now. `IDEA-47` predicted this exact failure before it fired and named
the robust form: **give `lint` a flag that prints the waiver LIST**, so the test
asserts *which* pairs are waived — the property it wants, that a lint cannot
silently waive everything — instead of pinning a count that any future waiver
reddens. Changing `3` to `4` re-arms the same trap and is the staleness `TOOL-8`'s
own brief refuses to repeat ("deliberately no expected row tally here"). The cost
lands here because this row already owns both files; it is `IDEA-68` one step
upstream, since the waiver exists only because `0.3b` asserted a blast radius that
was false. The 2026-08-07 `airglow` pass reached the same disposition and wrote it
into a session-log paragraph — which is instance 1 of this row's own defect, and
why it is restated here instead.

**What it must not do.**

- **Do not write `PLAN.md` or `ideas.tsv`.** Read-only, for `TOOL-8`'s reason:
  `RECUR-IDEAS` owns one and every agent writes the other, and a tool that
  repairs its own input destroys the evidence.
- **Do not add this to `lint`.** `lint` is a pass/fail gate and a cross-reference
  is not a defect — an id mentioned in nine sections is normal. Non-zero exit
  here would make `lint` fail permanently on a healthy repo, which is how a gate
  gets ignored. `show` is advisory output; keep it advisory.
- **Do not verify that citations point at the right lines.** That is `IDEA-26`,
  still `decide`, and it needs an answer from the user about what a citation
  checker may assume. This row surfaces *which sections* talk about you; it makes
  no claim about whether their `file:line` refs are current.
- **Do not reformat or reorder either file** to make scanning easier. Row order in
  `ideas.tsv` is the priority signal (D13); heading order in `PLAN.md` is history.

**Ownership.** `deps: TOOL-8` alone, mirroring `TOOL-8`'s own reasoning: it is the
minimum that gives a dep path to every other owner of both files, since
`TOOL-8 -> TOOL-7` and `TOOL-7` already chains to `TOOL-1`, `TOOL-5 -> TOOL-4 ->
TOOL-3` for `scripts/task.sh` and to `TOOL-2` for `scripts/task_selftest.sh`. So
this row must **not** raise `TOOL-7`'s overlap-finding count, which its section
pins at exactly one (`TOOL-1 + TOOL-3`) — check that, do not trust it. Wave 4,
behind `TOOL-8` at 3. (**The pinned number was wrong: it is three, all waived.**
Verified 2026-08-06 — this row still adds none. Run `lint`.)

**Room left (D12):** the section-scanning helper this needs — "which `PLAN.md`
section does line *N* belong to" — is the same primitive a citation checker needs
if `IDEA-26` is ever answered in favour of option (a) or (b), and the same one a
`show` that printed a task's own section inline would need. Write it as a helper
that maps line to heading, not as a single-purpose `grep` pipeline.

