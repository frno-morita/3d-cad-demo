### TOOL-54 — `lint`'s mint landed-filter inverts at repo scale (filed from the 2026-08-09 orchestration evaluation) … done 2026-08-09

**Evidence.** The mint scan in `scripts/task.sh` decides "this reservation
landed" with `printf '%s\n' "$srcs" | grep -qE …` — directly under the comment
promising "doubt must stay silent rather than accuse a landed id". `grep -q`
exits at its first match and closes the pipe; `$srcs` measures ~1.1 MB (PLAN.md
alone is 11k+ lines), so `printf`'s subshell dies of SIGPIPE (rc 141), and
under `set -o pipefail` the `if` reads FALSE — a *filed* id is kept as an
unlanded reservation. Measured 2026-08-09: `TOOL-53`, filed two minutes after
its mint (commit 0279057), still printed under "unfiled reservation(s) from
today, mid-flight or about to burn". From the next UTC midnight the same
record trips the mint-stale branch and `lint` exits 1 in **every** session,
pasting a false accusation into every D18 queue block forever — mint records
are never deleted, so each future filed row adds one more. The selftest missed
it because its fixtures fit inside the 64 KB pipe buffer, where `printf`
completes before `grep` exits. Same latent shape in `row_owns_web_input`:
`( cd … && find … ) | grep -q .` silently skips the typecheck leg the moment
`find`'s output exceeds the buffer.

**What done looks like.** The landed check reads `$srcs` without a pipe — a
herestring (`grep -qE … <<< "$srcs"`) or equivalent — and `row_owns_web_input`
loses its `find | grep -q` the same way. A selftest case whose scanned sources
exceed 64 KB pins the failure: red against the piped form, green after. On
this tree, `lint` then lists no unfiled reservation for a filed id — TOOL-54
and TOOL-55 themselves are the live fixtures.

**Must not.** Do not weaken the asymmetry: an id genuinely absent from every
source (a truly burned number) must still be reported, today's behaviour. Do
not delete or hand-edit `.aurora/ids/` records to make the finding go away. Do
not touch the graph half of `lint` or the waiver machinery.

