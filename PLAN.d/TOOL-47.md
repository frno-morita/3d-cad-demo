### TOOL-47 — `done` cannot say whose breakage it is refusing (filed by `TOOL-31`, 2026-08-08) — done 2026-08-08

**Shipped: `--wait`, with exit 4 as the thing it reports.** The brief asked for
one of two shapes and the answer is both halves of one mechanism, because the
smaller one is a strict part of the larger. `--wait` cannot poll without first
knowing whose break it is — polling blind would spin on your own red code — so
the attribution the brief calls "no new logic" had to be written either way; and
having written it, a wait that expires still has to *say* it expired without the
reader parsing prose. That is the exit code. Picking the exit code alone would
have left the measured cost — twenty tool calls, forty-five minutes, a context
window full of somebody else's build errors — entirely unpaid, since re-running
`done` by hand on a distinct exit code is exactly what those twenty calls already
were.

**The attribution, in `scripts/task.sh#foreign_breakage`.** It answers yes only
when *every* file `offending_files` named is outside the finishing row's `files:`
column **and** inside some other **live** claim's. Three refusals to answer, each
of which is a case where a confident wrong answer is worse than none:

- **no file named** — a failing assertion prints a panic line, not a `-->` span,
  so most `cargo test` failures land here;
- **one named file is yours** — one is enough, whoever else also owns it;
- **one named file is in no live claim** — a stale edit by an agent that has
  since released, or `0.4l`'s deleted path, is not evidence of anything.

Ownership goes through `shared_files`, so a row owning a directory owns the files
under it, exactly as `lint` and `claim` already read the column.

**The `citations` warning above is honoured by leg, not by hope**
(`scripts/task.sh#leg_is_attributable`). Attribution is computed for `tests`,
`clippy`, `fmt` and `wasm` and for nothing else, because those four are the only
legs whose output is in a form `offending_files` parses. On the others the
refusal now *says* it cannot attribute, rather than staying silent in a way that
reads as guilt.

**`--wait [secs]`** re-runs the **whole** gate, not the leg that went red:
`TOOL-31` watched a neighbour break `tests` → `clippy` → `rustfmt` → `tests` →
`clippy` in sequence, and a completion has to be backed by one full green pass
whichever attempt produced it. It costs no more than the manual retry it
replaces. Default 300 s, ceiling 3600 s, 15 s between attempts; the loop stops
the moment a failure names a file the row owns, which is what makes the flag safe
to pass by habit. `--wait` with `--force` is a **usage error** — accepting the
pair would let it mean "wait, then spend the overrode-a-red-gate marker on bad
timing anyway", which is the outcome this row exists to prevent.

**Non-vacuity, both directions** (`scripts/task_selftest.sh`, 439 checks): the
suite was run against two mutants. Making `leg_is_attributable` always refuse
fails 11 checks (the feature goes inert); dropping the own-files guard fails 5,
led by *"a breakage in a file the row OWNS still refuses exactly as before"* —
the check the brief demanded. The `--wait` success case is real, not simulated:
a background writer greens the fixture crate five seconds in and `done` completes
on attempt 2.

**Left for whoever wants it, not done here.** `blame_context`'s output is still
printed in full on a foreign refusal — the verdict moved to the first line, the
detail did not move anywhere. Trimming it is a readability change with no
measurement behind it yet.

**The evidence, measured while finishing `TOOL-31`, 2026-08-08.** That row owns
`scripts/task.sh` and `.github/workflows/ci.yml` and **not one line of Rust**.
Its `done` was refused about twenty times across roughly forty-five minutes. Not
once did a refusal name a file it owned: every one named `crate/src/persist/*`,
`crate/src/kernel/topo/*`, `crate/src/model/*` or `crate/src/geometry/objects.rs`
— the live claims of `F1`, `2.3` and `1.5`, mid-edit in the shared tree. The
refusals walked the gate as those agents worked: `tests` → `clippy` → `rustfmt`
→ `tests` → `clippy`. The row completed only when its three neighbours happened
to finish. Nothing about the change under test ever failed.

**The sharp part is that `done` already knows.** `scripts/task.sh#Files named in the output:`
prints `offending_files`, `blame_context` then prints the live claims and their
`files:` lists, and the text under them reads *"If the failure above is in a file
you do NOT own, it is not your break."* The tool computes the attribution,
prints it — and then refuses in exactly the same words, with exactly the same
exit code, as it would for your own broken code. The diagnosis is there and the
behaviour ignores it.

**What done looks like.** `done` distinguishes the two cases it already
separates in its output. When **every** file named in the failing leg is outside
the finishing row's `files:` and inside some other **live** claim's, the refusal
says so in its first line rather than its fifth, and there is a supported way
through that is not `--force`. `--wait`/`--retry`, polling the failing leg until
it clears or a timeout expires, is the cheapest shape and needs no new
attribution logic; a plain "this is not your break" exit code that a wrapper can
loop on is a smaller alternative. Pick one, record which and why. A selftest case
per direction: a breakage in a file the row **owns** must keep refusing exactly
as it does today.

**What it must not do.**

- **Do not weaken the gate, and specifically do not skip the Rust legs for a row
  that owns no Rust.** That was the first idea and it is wrong: it would let a
  row complete against a tree it never compiled, and `TOOL-11`'s scoping
  precedent does not extend here — it scoped the shell and web legs, which are
  *inputs* the row owns, not the tree the row lands in.
- **`--force` is not the answer already present.** It writes `forced: yes` into
  the marker and is visible in review forever (see `2.0`'s), which is correct for
  overriding a real failure and wrong for waiting out a neighbour. Using it here
  would make the one signal that means "someone overrode a red gate" mean
  "someone was unlucky with timing".
- Do not touch `next`/`status` output (`IDEA-105`, `IDEA-117`), and do not add a
  checker.

**Why it is worth a row rather than patience.** The cost is not one session's
bad luck: it falls on exactly the rows that cannot cause it. Every non-Rust row
pays it whenever any Rust agent is mid-flight, which with four to six parallel
agents is most of the time — `TOOL-46` (`AGENTS.md`), `TOOL-40` and `TOOL-30`
(`scripts/`) are all queued into it right now.

**The prediction above came true within the hour** (`TOOL-40`, 2026-08-08, a
shell-only row). Three refusals over ~17 minutes, every one attributable to
`3.5` alone and none to a file `TOOL-40` owned: first the `command/tools` build
(`boxes.rs`, `extrude_crv.rs`, `mint.rs`, `runner.rs`), then — once that
compiled — `rustfmt` on three more of the same directory's files, then the
citations leg, on four `PLAN.md` anchors orphaned by that row moving
`command/tools/curve.rs` to `model/curve.rs`. That third one widens the row's
evidence rather than repeating it: **the failing leg was not a Rust leg at all**,
so a design that keys on "the finishing row owns no Rust" would still have
refused. Attribution has to be per-failure, against the live claim that owns the
named file, which is what the brief above already asks for. Polling `cargo
check`, then `cargo fmt --check`, then `check_citations.sh` by hand between
attempts is the `--wait` loop this row proposes, run manually.

**The `citations` leg breaks the attribution you are about to write (added by
`0.4l`, 2026-08-08).** Its findings name **`PLAN.md` lines**, not source files, so
comparing "files named in the output" against the row's `files:` list decides
nothing there: `0.4l`'s `done` passed tests, clippy, fmt and wasm and was refused
on four anchors pointing at `crate/src/command/tools/curve.rs`, a file `3.5` had
just moved — `done` duly printed the deleted path under "Files named in the
output", which belongs to nobody's claim because it no longer exists. Whatever
shape you pick, the leg that must answer "is this mine" from a `PLAN.md`
line number is this one; the source-path comparison is only sound for the four
Rust legs.

