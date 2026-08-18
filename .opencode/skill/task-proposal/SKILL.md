---
name: task-proposal
description: Use at the END of Aurora implementation work — after `task.sh done`, before the final report — to file follow-up rows under .aurora/tasks.d/ for work discovered while doing the task. Also use when asked to "add a task", "put that on the board", "file that as a task", or when you hit a seam, defect, or requirement in a file you do not own and cannot fix. Use ONLY for this repo's task graph, not for TODO comments or general planning.
---

# Proposing new Aurora tasks

You have just finished a task. You know things the board does not: a seam you
had to leave, a defect in a file you could not touch, a requirement the next
agent will trip over. **Write those down as rows, then stop.**

This runs *after* `./scripts/task.sh done <id>` and *before* your final report.
Adding a row is not starting work — you still hold no claim and still end the
session (`AGENTS.md`, one task per agent session).

## The bar: evidence, not ideas

Add a row only for work you **encountered**. If you cannot point at the file,
the line, or the failure that produced it, it does not go on the board.

Qualifies — all four of these are real rows from this repo's history:

- **A seam you were forced to leave.** `0.7` kept `addExtrusion`'s footprint as
  `&[f32]` because widening it would have broken `state.svelte.ts`, a file it did
  not own. Named, with the reason, and left for `GATE`.
- **A defect in a file you do not own.** `0.7` found `done` broken by a `mktemp`
  template; `scripts/task.sh` belonged to `TOOL-5`, so it reported instead of
  editing, and the fix was folded into that row.
- **A requirement you discovered for someone else's task.** `TOOL-5` learned that
  a selftest must exercise `done`'s *success* path, because a refusal-only test
  would have missed the bug it had just fixed. That went into `TOOL-2`'s notes.
- **Roadmap work with no row yet.** `PLAN.md` describes it, the board does not.

Does **not** qualify:

- "While I was in there I noticed we could also…" — refactors for tidiness,
  speculative features, performance work with no measurement.
- Anything already inside an existing row's brief. Extend that row instead.
- Work you want to keep doing. A row is not a way to hold the session open.
- Future-proofing that D12 does not cover. D12 needs a **named** extension
  already on the roadmap, not a hypothetical.

**When in doubt, do not file anything.** The idea queue (`.aurora/ideas.d/`,
see `idea-capture`) takes only a defect, a blocker or a requirement with a
named file and a stated consequence (D41), and no standing task shapes vague
rows into work any more (D42) — a row nobody can act on just costs every
future pass a read. A speculative task row is worse: it costs an agent a whole
session building something nobody needed.

## Prefer editing an existing row

If the work lands in a file another row already owns, **do not add a row** —
add the detail to that row's brief in `PLAN.d/<id>.md` (its claimer reads it:
`show` prints the file at claim time, D42/D71), touching the title only if its
one line is now wrong. Two rows
against one file are two agents queueing for one lock, and neither can be marked
done while the other is mid-flight.

This is what happened with the `mktemp` fix: it went into `TOOL-5` (which already
owned `scripts/task.sh`) rather than becoming its own row, and `TOOL-5` was moved
to the head of its wave because it had become urgent.

A task that has become blocking needs no move under D70: the moment rows
depend on it, its dependent count lifts it — the reorder the old file-order
scheme did by hand happens by construction.

**A doc-only row that shadows live code rows is purchasable only with the
trade recorded in its own brief.** The recorded precedent is TOOL-300: a
parallel doc leaf over files code rows own un-gated a correctness chain,
and the price — the overlaps accepted, the un-gating bought, the narrowing
plan — is written in its brief. File such a row only with the same three
things in yours. An unrecorded shadow is a lint finding; the pattern itself
is not forbidden.

## The normal route: one `file` call

```sh
# ...IN YOUR WORKSPACE, the tree that holds your claim (D75/TOOL-97)
./scripts/task.sh file task <who> --deps <csv|-> --files <csv|-> -- <title>
```

mints the id, writes the row, opens the `PLAN.d/<id>.md` brief stub with the
`### <id> — <title>` heading, and runs `lint` on the result — in **one call**
(TOOL-98). This is the normal route: filing used to be four turns (`mint`,
the row file, the brief, `lint`), and the read-back between them burned ids.
`--deps` and `--files` are required and are **refused rather than guessed**,
because a wrong `files:` column is the one field that can put two agents in
one file. The row carries **no wave** — the numeral is a pure function of the
dep graph, derived on read (TOOL-340), never stored. A finding is reported
**with the row still written** — edit the row and re-run `lint`; a refusal
*before* the write burns the mint in the same call, so nothing is ever
reserved unfilled. The command does **not** invent design notes: filling the
brief's four sections is still your work.

Then fill the brief (below), and stop. **Do not claim what you just filed.**

**Claimless** (no live claim anywhere — an evaluation's filings, follow-ups
after your `land`, user-ordered roadmap work): add `--land`, which lands the
row and brief on the integration line in the same call, and works under a
BUSY board since TOOL-423 — it commits exactly the filing's own new files
and retries a lost push itself. Fill the brief BEFORE a `--land` filing when
you can, or land the brief's flesh with the guarded hand route; and when
lint demands an ordering edge in a row you did not file, that amendment is
NOT `--land`'s to carry — follow "Claimless filings and the busy board" in
`AGENTS.md` (verify tips agree, commit only the enumerated artifacts, land
at once, re-verify).

## Row format (the hand-written route)

A row is ONE FILE: `.aurora/tasks.d/<id>.tsv`, holding a single line of four
**tab**-separated fields whose first field equals the filename's stem (`lint`
checks both — D69). `file` writes exactly this; the hand-written route below
stays documented and stays working for the cases that are not a plain
follow-up (a row whose id is a roadmap phase number like `3.1`, which is
read off the roadmap rather than minted).

```
id <TAB> deps(comma or -) <TAB> files(comma or -) <TAB> title
```

- **id** — `TOOL-<n>` for tooling and process work, and the number is
  **minted, never read off the file**. `file` mints it for you; by hand it is
  `./scripts/task.sh mint task`, which allocates the next `TOOL-<n>`
  atomically (a ref-CAS create, like a claim), so a concurrent filing cannot
  take the same number — read-and-pick is how `TOOL-33` landed as two rows
  and three renumberings raced to a `TOOL-45` jump (TOOL-52). The roadmap's
  phase number (`3.1`, `5.2`) still names implementation work and is not
  minted; a collision there is a duplicate-id lint finding. Never reuse an
  id, including a done one: ids appear in `.aurora/done/` markers and in
  `PLAN.md` section headings. A minted number you end up not filing burns —
  record it the day it happens with
  `./scripts/task.sh mint burn <id> <who> -- <reason>`, whose reason is the
  only trace of why a number nobody may reuse exists, and lint reports it as
  burned rather than `mint-stale` (TOOL-80). So file the row in the same
  breath, and never hand-pick to "save" a number.
- **deps** — real ordering constraints only, comma separated, `-` for none. A dep
  you add "to be safe" serialises two agents for nothing.
- **files** — every file or directory the task may edit, comma separated. A
  directory (`crate/src/model`) covers everything beneath it. `-` means the task
  edits no source (see `GATE`). A row about the graph itself lists the
  specific `.aurora/tasks.d/<id>.tsv` files it edits, **never that
  directory**: a new row's file is path-disjoint by construction, so filing
  must never freeze repo-wide — but a dir lock makes every other session's
  filing a foreign-claim collision for the row's whole life. Measured
  2026-08-11: under TOOL-68's `.aurora/tasks.d` claim, two defect rows went
  unfileable, TOOL-70/71/72 burned, and the defects were demoted to the idea
  queue (IDEA-194/195).
- **title** — one line, imperative, **~200 characters at most** (D42). Say what
  the task *is*; the brief — evidence, definition of done, boundaries — goes in
  `PLAN.d/<id>.md` (D71), which `task.sh show` prints at claim time, so nothing
  is lost by keeping the title short. (Titles written before D42 are longer;
  they stand until their rows die, and are not the example to follow.)

## Which tree the file goes in

**Rows are written in the tree that holds the claim** — since D75 that is your
workspace, the directory `task.sh start` printed and told you to `cd` into. Not
the primary checkout, even if that is where your shell happens to be.

The reason is mechanical. A workspace is a worktree cut at the **board tip**, so
a row file written in the primary and never committed does not exist there at
all: that workspace's `show`, `lint`, `done` and `commit` all answer as though
the row were never filed. Measured twice — `TOOL-69` (2026-08-11) and `PERF-3`
(2026-08-12) each spent a session hunting an `unknown task` for an id they could
see on screen. Worse, the finishing commit records **this tree**, so a row left
in the primary lands nowhere, and as an untracked file it makes the user's
`task.sh sync` refuse afterwards.

So: `.aurora/tasks.d/<new-id>.tsv` and `PLAN.d/<new-id>.md` go **in your
workspace**, beside the code you just changed. They ride your finishing commit
with everything else (`task.sh commit` takes the tree whole).

If you already wrote one in the primary:

- **the id you CLAIMED** — re-run `./scripts/task.sh workspace <your-id> <who>`.
  It carries that row and its brief across for you and deletes the primary's
  untracked copy, and it is safe to re-run (it attaches, it does not recreate).
- **any other row** — move it by hand, both files, and leave no copy behind:

  ```sh
  mv <primary>/.aurora/tasks.d/<new-id>.tsv .aurora/tasks.d/
  mv <primary>/PLAN.d/<new-id>.md PLAN.d/
  ```

  **Move, never copy.** Two divergent copies of one row is the worse failure,
  and the copy left in the primary is what makes `sync` refuse there.

Refusals help you now rather than leaving you to guess: `unknown task '<id>'`
names the tree it looked in and, when the row is in the other tree, says which
and prints the `mv`. `task.sh commit` warns before committing when the primary
holds untracked coordination files (rows, briefs, session-log fragments), so a
stray filing is caught while moving it still costs nothing. `task.sh mint` is
unaffected either way — ids are allocated on the board, not in a tree.

There is no position to choose (D70): `status`/`next` DERIVE the order —
the user's pins first, then not-done rows by how many not-done rows each
transitively unblocks, ties by derived wave (dependency depth, TOOL-340) then
id, done rows last. A leaf is still
the right pick only for a surplus agent; the sort now says so mechanically,
and misplacing a row stopped being possible. If the user wants a row jumped
past the derived order, that is a pin in `.aurora/pins` — the user's file,
not yours to edit unasked.

## The rule that causes real damage

**Overlapping `files` requires a dependency edge between the two rows.** Without
one, both are claimable at the same moment, both agents edit the same file, and
the first to run `done` compiles the other's half-written code.

Do not check this by hand. Run the checker, after every edit to a row:

```sh
./scripts/task.sh lint
```

`lint` (`TOOL-7`) reads the coordination files and tests **every** pair of rows
that shares a file — PLAN.md excepted, whose append-only edits the leg no
longer orders (TOOL-328) — including a directory containing another row's
file, which
no string comparison catches (`crate/src/model` against
`crate/src/model/element.rs`) — and establishes the dependency path
**transitively**, rather than leaving you to trace it. Direct or transitive both
count: `0.2` and `SETUP-2` share `geotrait.rs` and are ordered through
`0.2 -> 0.1 -> SETUP-2`, while `0.8` depends on `0.7` directly because both own
`renderer.rs`. It checks the rest of the row format too — four fields, unique
ids, `deps` naming rows that exist, and cycles. (The wave column is gone since
TOOL-340 — the numeral is derived on read, so "wave below a dependency's" can
no longer exist to check.)

A clean run exits 0 and ends each section with **`0 finding(s)`**:

```
graph lint: 248 rows, 0 waiver line(s), 0 finding(s) waived, 0 finding(s)
OK: fields, ids and deps check out, and every overlapping file pair is ordered by a dependency path.
```

**Read the last number, not the waived one.** Anything other than `0` in the
final position, or any `FINDING` line, is yours; `lint` prints what to do about
each check as it exits. The waived count used to climb with the board and is
now expected to stay put — `TOOL-96` deleted all 32 `overlap` waivers with the
check that raised them — so a graph half that reads anything but
`0 waiver line(s), 0 finding(s) waived` is worth reading rather than background
noise.

`lint` is **advisory**: `done` deliberately does not gate on it, because a graph
defect is usually not the finishing agent's doing. Nothing else will run it for
you.

**Fix the row, not the lint.** Add the dep edge in the direction the work must
happen, or narrow one row's `files` column. A **wave difference is not
enforcement** — `next` merely *prefers* shallower rows, and any available row
can be claimed by anyone. Waiving is for the rare pair of **not-done** rows that
genuinely cannot be ordered: a `# lint-waive: overlap <idA> <idB>  -- why` line
in `.aurora/waivers` (D69). An overlap with a **done** side is not reported at
all since `TOOL-96` — the done row will never be edited again, so it owes
neither a dep edge nor a waiver, and a waiver written for one would itself be
stale. The four properties of that syntax are recorded once, in `PLAN.md`'s
`TOOL-7` section — read them there rather than re-deriving them.

## The `PLAN.d/<id>.md` brief is mandatory

A row with no design notes is a trap: the next agent claims it, cannot tell what
"done" means, and either guesses or releases it. Since D42 the brief IS the
design record — `task.sh show` prints it in full at claim time, which is what
lets the title stay one line — and since D71 it is ONE FILE, `PLAN.d/<id>.md`,
created by the same session that files the row (path-disjoint, like the row
itself; `task.sh commit` stages it for you). Open it with the heading shape
every brief has — `### <id> — one-line summary` — and record:

1. **The evidence.** What you hit, in which file, at which line. This is what
   stops the row being re-litigated as speculation later.
2. **What done looks like.** The observable condition, not a vibe.
3. **What it must not do** — ownership boundaries, invariants in play, and any
   design already ruled out, so the next agent does not re-derive it.
4. **The extension it leaves room for**, if D12 applies, named explicitly.

Also tick nothing. The row is unstarted; the checkbox belongs to whoever does it.

## Sequence

```sh
# ...IN YOUR WORKSPACE, the tree that holds your claim (D75/TOOL-97)
./scripts/task.sh done <your-id>     # first: finish what you were doing
./scripts/task.sh file task <who> --deps <csv|-> --files <csv|-> -- <title>
# ... one call (TOOL-98): mint + row + PLAN.d/<id>.md stub + lint ...
# ... then fill the brief's four sections in PLAN.d/<new-id>.md ...
./scripts/task.sh show <new-id>      # parses? deps, files, and the brief as intended?
./scripts/task.sh next               # appears where you expect in the order?
```

`file` runs `lint` inside the call and prints the result, so the graph check
the hand-written route ran as its own step is already done — a finding is
reported with the row still written, and you fix the row, not the lint. `show
<new-id>` answering `unknown task` means the file went into the other tree —
read its message, which names the tree it looked in.

Creating a fresh file cannot drop a neighbour's row — that is what D69 bought;
the stale-read hazard this step used to warn about is gone with the shared
file. What remains yours to check is the graph itself: `lint` (which `file`
runs for you) after every filing, because your new row's `files:` column is
what orders it against every other row.

`lint` covers the field count of everything you touched, so there is no by-hand
check left to run. Two checks for one property is how the weaker one keeps
getting used.

## Then stop

Report the rows you added, with one line of justification each, and end the
session. **Do not claim what you just filed** — a fresh session reads `PLAN.md`
and `AGENTS.md` from a clean context, which is exactly what the task graph
assumes, and the residue of the task you just finished is the worst possible
starting point for the one you just invented.

The user decides what runs next.
