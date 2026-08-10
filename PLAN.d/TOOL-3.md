### TOOL-3 — make a refusal explain itself (done 2026-08-05)

`done` discarded all verification output to `>/dev/null 2>&1`, so a refusal was
one line — `REFUSING: pnpm test:core fails` — with no diagnostic at all, and the
agent had to re-run the suite manually to learn anything. Combined with the
shared-tree problem above, an agent could not even tell whether the failure was
its own. What landed:

- Verification split into **tests / clippy / fmt** with distinct messages, since
  "lint fails" conflated "run `cargo fmt`" with "think about a clippy lint".
- Output captured to a `mktemp` log, printed on failure with **head *and* tail**
  when long — compile errors come out at the top, test-failure summaries at the
  bottom, so a plain `tail` would hide the former. Deliberately outside the repo:
  no `.gitignore` entry needed, no `git status` noise.
- **Attribution.** On failure, list the *other* live claims with owner, age and
  owned files, and say plainly that a failure in a file you do not own is not
  your break. When no other claim is live it says so too — "this one is yours" is
  equally useful.
- **`done <id> --force <reason>`.** Verification still runs and still logs;
  refusal becomes a loud warning. The reason is mandatory (missing → exit 2) and
  is recorded in `.aurora/done/<id>` as `forced` / `forced_failure` / `reason`,
  which is committed and so visible in review. `status` renders such a task as
  `[FORCED past a failing verify]` so it cannot pass for a clean completion.
  Without this an agent that genuinely finished is stuck behind a neighbour.
- Fixed a regression `TOOL-1` introduced: the `*)` usage branch printed the file
  header with a hardcoded `sed -n '2,25p'`, and `TOOL-1`'s comment pushed the file
  past line 25, so help output bled four lines of unrelated text and truncated
  mid-sentence. Root cause was coupling output to source line numbers, so usage
  now lives in a heredoc `usage()` function. **It escaped because `TOOL-1`
  asserted the exit code of an unknown subcommand but never its output** — and
  `done`'s gate only runs cargo, giving `task.sh` zero self-coverage. That is the
  hole `TOOL-2` closes.

Note `was_forced` is a **predicate**: its trailing status is its return value, so
it must not get the `return 0` that every `cmd_*` carries — that would make every
completed task report as forced. Commented in place; same for `is_done` /
`is_claimed`.

