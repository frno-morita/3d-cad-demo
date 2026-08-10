### TOOL-5 — `done` refused every task on GNU coreutils (fixed 2026-08-05)

**Fixed**, along with the two messaging items in `TOOL-5`'s original brief. The
diagnosis is kept in full because the *shape* of the bug is the lesson, not the
typo.

`./scripts/task.sh done <id>` failed for **all** tasks, on any machine with GNU
`mktemp`, from the moment `TOOL-3` introduced the verification log:

```
$ ./scripts/task.sh done 0.7
Verifying before marking '0.7' done...
mktemp: too few X's in template 'aurora-verify'
$ echo $?
1
```

`scripts/task.sh#awk_lint_body()` was `log="$(mktemp -t aurora-verify)"`. GNU `mktemp`
requires at least three trailing `X`s in the template; BSD/macOS `mktemp -t`
takes a bare prefix and appends them itself. With `set -euo pipefail` (line 30)
the failure aborted the whole function **before any check ran**, so no task could
be marked done and the state stayed `claimed`. Now
`mktemp "${TMPDIR:-/tmp}/aurora-verify.XXXXXX"`: an explicit template works on
both platforms and drops `-t`, which GNU documents as deprecated.

Three things this exposes beyond the typo:

- **It is not a verification failure but looks adjacent to one**, and the message
  says nothing about which stage failed. An agent that trusts the tool concludes
  its own work is red.
- **The done markers cannot date the regression.** Every file in `.aurora/done/`
  shares the checkout mtime, so there is no evidence about which tasks were
  completed before `TOOL-3` landed and which used another route. Worth knowing
  whether `TOOL-4` marked itself done through a path that never hit this line.
- **`TOOL-2`'s selftest is the real remedy.** `TOOL-1` fixed exit codes, `TOOL-3`
  and `TOOL-4` each extended `done`, and none of them left a test that runs
  `done` end-to-end on a passing task. That is exactly the permanent exit-code
  selftest `TOOL-2` is specified to add, and it would have caught this.

`scripts/task.sh` belongs to `TOOL-5`, so `0.7` did not edit it: the work is
verified and the claim is held until the marker can be written.

**Resolved 2026-08-05: folded into `TOOL-5`**, which owns `scripts/task.sh`
already, rather than given its own row — a second row against the same file would
just be two agents queueing for one lock. `TOOL-5` moved to the head of wave 1 and
its title now leads with the fix.

#### What `TOOL-5` shipped

1. **The `mktemp` fix**, above. `done`'s success path was then exercised end to
   end against a synthetic green task in a throwaway repo — `task.sh` derives
   `ROOT` from `BASH_SOURCE`, so copying it beside a synthetic `.aurora/` is
   enough. It prints `tests / clippy / fmt / wasm OK` and writes the marker.
2. **`offending_files()`, and the failure block now names files.** rustfmt says
   `Diff in <abs path>:<line>:`; cargo and clippy say
   `--> <manifest-relative path>:<line>:<col>`. Both are normalised to
   **repo-relative** form, so the list reads straight against the `files:` column
   in `tasks.tsv` and against `blame_context`'s output. Verified with a
   neighbour-breaks-the-build scenario: the named file matched the other agent's
   claim exactly, which is the case the feature exists for.
3. **The `fmt` advice no longer says `cargo fmt`.** It now reads
   `rustfmt --edition 2021 <your files>  (NOT crate-wide cargo fmt)`, because
   `cargo fmt` takes no path argument and rewrites every file in the crate,
   including whatever a neighbour is holding — which had already caused damage
   once.

Ordering note: the file list prints *between* the log and `blame_context`.
"Which file broke" is what makes "is this mine?" answerable, so it must arrive
before the list of other claimants, not after.

**Left for `TOOL-2`, deliberately** — `scripts/task_selftest.sh` is its file. The
selftest must run `done` **end to end on a task whose checks pass**, not merely
assert exit codes around it. Note that a test exercising only the *refusal* path
would still have missed this bug, because refusal is exactly what the bug looked
like.

### TOOL-5 — name the file, and stop advising the destructive fix

Prompted by two real incidents in the `0.6` session, not by speculation. The script
is currently a *cause* of cross-agent damage rather than merely a passive witness to
it.

**1. The `fmt` remedy text is actively harmful.** `scripts/task.sh#awk_lint_body()` prints:

```
failed="rustfmt -- run 'cargo fmt --manifest-path crate/Cargo.toml' to fix"
```

`cargo fmt` takes no path and rewrites **the whole crate**, including files other
agents are editing. An agent followed that instruction and reformatted `arc.rs` and
`line.rs` while `borealis` held them. It also flatly contradicts `blame_context`,
which prints "Do NOT revert or 'fix' their work" about twenty lines later. Replace it
with the path-scoped form — `rustfmt --edition 2021 crate/src/<your files>` — and say
why the crate-wide one is wrong, since the whole point is that the agent reading it
is mid-refusal and looking for the shortest way out.

**2. Attribution exists but is imprecise.** `blame_context` already runs on every
failing leg (`cmd_done` calls it unconditionally), so the gap is not *whether* other
claims are named but *which file* failed. Both remaining legs hand it over for free:
`cargo fmt --check` emits `Diff in <path>:<line>:` per file, and clippy emits
`--> <path>:<line>`. Extract those, print the distinct list **above** `show_log`, and
cross-reference against the `files` column of live claims so a foreign file is called
out as foreign rather than left for the reader to correlate.

The ordering matters: `show_log` truncates to `head -30` / `tail -20` past 60 lines,
and a multi-file rustfmt diff clears that easily — so the one file that matters can
be inside the omitted middle. Printing the file list before the log is what makes the
truncation harmless.

**Scope discipline.** Do not touch the four verification legs themselves; this task
changes only what is *reported*. And `task.sh` edits must run while the board is idle
(see the collision table): editing the script in place while another agent is
mid-`done` can corrupt its running parse.

**Sequencing against `TOOL-2`.** `TOOL-2` owns `scripts/task_selftest.sh` and is
meant to make the exit-code suite permanent. `TOOL-5` changes `done`'s *output*, not
its exit codes, so the two do not strictly conflict — but if `TOOL-2` lands first, it
should assert on exit codes and not on message wording, or `TOOL-5` will have to edit
a file it does not own. If `TOOL-5` lands first, `TOOL-2` gets the finished messages
to test against, which is the better order.

**That ordering is now forced, not merely preferred:** `TOOL-5` also carries the
`mktemp` fix that unblocks `done` for the whole repo, so it goes first regardless
of what else is on the board.

