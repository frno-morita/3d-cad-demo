#!/usr/bin/env bash
#
# Permanent selftest for scripts/task.sh (TOOL-2).
#
# Why this exists: TOOL-1 fixed `task.sh`'s exit codes, TOOL-3 and TOOL-4 each
# extended `done`, and none of the three left a test that runs `done` green end
# to end. That is how a one-character `mktemp` template shipped and refused
# EVERY task on GNU coreutils for a whole session (TOOL-5). A suite that only
# exercised the refusal path would still have missed it, because refusal is
# exactly what that bug looked like -- so the success path is asserted here
# first and hardest.
#
# How the isolation works: `task.sh` derives ROOT from BASH_SOURCE, so copying
# it into a temp directory beside a synthetic `.aurora/tasks.tsv` and a synthetic
# two-file crate gives a completely isolated task graph. The real `.aurora/`
# state and the real crate are never touched, and no env-var overrides for
# TASKS/CLAIMS/DONE are needed (deliberately: they would widen the interface).
#
# Usage:
#   scripts/task_selftest.sh [path/to/task.sh]
#
# The optional argument runs the suite against a DIFFERENT copy of the script,
# which is how the suite itself is verified: point it at a deliberately broken
# copy and watch the relevant checks go red. A suite nobody has seen fail is
# not evidence.
#
# Exit codes: 0 all checks passed, 1 at least one check failed.
#
# Assertions are on exit codes, marker-file contents and stable anchor strings
# only. Do NOT assert on full message wording: `done`'s prose belongs to
# task.sh's owner and rewording it must not turn this suite red.

set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SCRIPT_UNDER_TEST="${1:-$REPO_ROOT/scripts/task.sh}"

[[ -f "$SCRIPT_UNDER_TEST" ]] || {
  echo "error: no script to test at $SCRIPT_UNDER_TEST" >&2
  exit 1
}

# ------------------------------------------------------------------ sandbox

SANDBOX="$(mktemp -d "${TMPDIR:-/tmp}/aurora-selftest.XXXXXX")"
trap 'rm -rf "$SANDBOX"' EXIT

TASK="$SANDBOX/scripts/task.sh"
CLAIMS="$SANDBOX/.aurora/claims"
DONE_DIR="$SANDBOX/.aurora/done"

mkdir -p "$SANDBOX/scripts" "$SANDBOX/.aurora" "$SANDBOX/crate/src"
cp "$SCRIPT_UNDER_TEST" "$TASK"
chmod +x "$TASK"

# Synthetic graph. Deliberately small, and shaped to cover every state:
#   A        available, and B's only dependency
#   B        blocked until A is done
#   C        a second available task, so a foreign claim can be held live while
#            another task is being verified (TOOL-3 lost three sessions to a
#            test that expected a claim on a task it had just completed --
#            completing a task releases its claim)
#   RECUR-X  recurring: `done` must refuse it outright
#   D        owns A's file, so `claim` has a live-claim file collision to warn
#            about (TOOL-7). Deliberately unordered against A: this graph is a
#            fixture for the CLAIM checks, not a specimen of a coherent graph --
#            `lint` is exercised against its own fixtures further down, and
#            against the real board.
printf '%s\n' \
  '# Synthetic graph for scripts/task_selftest.sh. Not the real board.' \
  '' \
  "A	0	-	crate/src/lib.rs	Alpha, no dependencies" \
  "B	0	A	crate/src/b.rs	Beta, waits on A" \
  "C	1	-	crate/src/c.rs	Gamma, an independent leaf" \
  "RECUR-X	1	-	.aurora/ideas.tsv	RECURRING -- never done" \
  "D	1	-	crate/src/lib.rs	Delta, shares Alpha's file on purpose" \
  > "$SANDBOX/.aurora/tasks.tsv"

cat > "$SANDBOX/crate/Cargo.toml" <<'EOF'
[package]
name = "selftest-fixture"
version = "0.0.0"
edition = "2021"
publish = false
EOF

# The fixture crate has no dependencies on purpose: `done` shells out to cargo
# four times per invocation, and a dependency-free crate keeps that near-instant
# and network-free.
#
# Each mode fails exactly one leg of the gate and passes the others, so a check
# that asserts "clippy failed" cannot be satisfied by an accidental test break.
write_crate() { # write_crate green|test_fail|clippy_fail|fmt_fail|wasm_fail
  local lib="$SANDBOX/crate/src/lib.rs"
  case "$1" in
    green)
      cat > "$lib" <<'EOF'
//! Fixture crate for scripts/task_selftest.sh.

pub fn two() -> u32 {
    2
}

#[cfg(test)]
mod tests {
    use super::two;

    #[test]
    fn two_is_two() {
        assert_eq!(two(), 2);
    }
}
EOF
      ;;
    test_fail)
      cat > "$lib" <<'EOF'
//! Fixture crate for scripts/task_selftest.sh.

pub fn two() -> u32 {
    2
}

#[cfg(test)]
mod tests {
    use super::two;

    #[test]
    fn two_is_three() {
        assert_eq!(two(), 3);
    }
}
EOF
      ;;
    clippy_fail)
      # `ptr_arg` is warn-by-default, so it only bites under -D warnings -- and
      # it reports `--> src/lib.rs:L:C`, which is the form offending_files parses.
      cat > "$lib" <<'EOF'
//! Fixture crate for scripts/task_selftest.sh.

pub fn count(v: &Vec<String>) -> usize {
    v.len()
}
EOF
      ;;
    fmt_fail)
      cat > "$lib" <<'EOF'
//! Fixture crate for scripts/task_selftest.sh.

pub fn two() -> u32 {
        2
}
EOF
      ;;
    wasm_fail)
      # The TOOL-4 shape: an error the host build cannot see because it is
      # behind #[cfg(target_arch = "wasm32")], exactly like renderer.rs,
      # scene.rs and wasm_api.rs.
      cat > "$lib" <<'EOF'
//! Fixture crate for scripts/task_selftest.sh.

pub fn two() -> u32 {
    2
}

#[cfg(target_arch = "wasm32")]
pub fn broken() -> u32 {
    let n: u32 = "not a number";
    n
}
EOF
      ;;
    *) echo "internal error: unknown crate mode '$1'" >&2; exit 1 ;;
  esac
}

reset_state() {
  rm -rf "$CLAIMS" "$DONE_DIR"
  mkdir -p "$CLAIMS" "$DONE_DIR"
}

WASM_READY=0
if command -v rustup >/dev/null 2>&1 &&
   rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
  WASM_READY=1
fi

# ------------------------------------------------------------------ assertions

CHECKS=0
FAILURES=0
SKIPPED=0
OUT=""
STATUS=0

# Note the calls below spell it `run "done"`: unquoted, `done` reads as the
# loop keyword and shellcheck flags it (SC1010). Quoting is the documented fix.
run() { # run <args...>   -- captures merged output in OUT, exit code in STATUS
  OUT="$("$TASK" "$@" 2>&1)"
  STATUS=$?
}

pass() {
  CHECKS=$((CHECKS + 1))
  printf '  ok    %s\n' "$1"
}

fail() {
  CHECKS=$((CHECKS + 1))
  FAILURES=$((FAILURES + 1))
  printf '  FAIL  %s\n' "$1"
  printf '        ---- last output (exit %s) ----\n' "$STATUS"
  printf '%s\n' "$OUT" | sed 's/^/        /'
  printf '        ---- end ----\n'
}

skip() {
  SKIPPED=$((SKIPPED + 1))
  printf '  skip  %s\n' "$1"
}

expect_status() { # expect_status <want> <description>
  if [[ "$STATUS" -eq "$1" ]]; then
    pass "$2 -> exit $1"
  else
    fail "$2 -> expected exit $1, got $STATUS"
  fi
}

expect_out() { # expect_out <fixed-string> <description>
  if printf '%s\n' "$OUT" | grep -qF -- "$1"; then
    pass "$2"
  else
    fail "$2 (missing: $1)"
  fi
}

expect_out_re() { # expect_out_re <ERE> <description>
  if printf '%s\n' "$OUT" | grep -qE -- "$1"; then
    pass "$2"
  else
    fail "$2 (no line matching: $1)"
  fi
}

expect_no_out() { # expect_no_out <fixed-string> <description>
  if printf '%s\n' "$OUT" | grep -qF -- "$1"; then
    fail "$2 (unexpectedly present: $1)"
  else
    pass "$2"
  fi
}

expect_file() { # expect_file <path> <description>
  if [[ -e "$1" ]]; then pass "$2"; else fail "$2 (missing: $1)"; fi
}

expect_no_file() { # expect_no_file <path> <description>
  if [[ -e "$1" ]]; then fail "$2 (unexpectedly exists: $1)"; else pass "$2"; fi
}

section() { printf '\n%s\n' "$1"; }

# ------------------------------------------------------------------ the suite

echo "task.sh selftest -- script under test: $SCRIPT_UNDER_TEST"
echo "sandbox: $SANDBOX"

section "usage and unknown input (TOOL-1 shipped a regression here precisely"
echo    "because it asserted the exit code and never the OUTPUT)"

reset_state
run bogus-subcommand
expect_status 2 "unknown subcommand"
expect_out "Usage:" "unknown subcommand prints usage"
expect_out "scripts/task.sh claim <id> [who]" "usage lists claim"
expect_out "Exit codes:" "usage documents exit codes"
expect_out "3  \`next\` found nothing available" "usage documents exit 3"
expect_no_out "#!/usr/bin/env bash" "usage does not bleed the shebang"
expect_no_out "set -euo pipefail" "usage does not bleed source lines"

run claim
expect_status 2 "claim with no id"
run show
expect_status 2 "show with no id"
run "done"
expect_status 2 "done with no id"
run release
expect_status 2 "release with no id"
run show NO-SUCH-TASK
expect_status 2 "show unknown id"
run claim NO-SUCH-TASK
expect_status 2 "claim unknown id"
run "done" NO-SUCH-TASK
expect_status 2 "done unknown id"

section "read-only subcommands"

run status
expect_status 0 "status on a clean board"
expect_out "available" "status shows an available task"
expect_out "blocked" "status shows a blocked task"
expect_out "waiting on: A" "status names the unmet dependency"

run next
expect_status 0 "next with work available"
expect_out "A  --  Alpha" "next lists the available task"
expect_no_out "B  --  Beta" "next hides the blocked task"
expect_out "files: crate/src/lib.rs" "next prints file ownership"

run show A
expect_status 0 "show a known task"
expect_out "state: available" "show reports state"
run show B
expect_out "unmet: A" "show reports unmet deps"

run mine
expect_status 0 "mine with no claims (TOOL-1: this used to report failure)"
expect_out "no active claims" "mine says so when nothing is claimed"

section "claim / release"

run claim A tester
expect_status 0 "claim an available task"
expect_out "CLAIMED A by tester" "claim confirms ownership"
expect_file "$CLAIMS/A.lock/owner" "claim writes the lock"

run claim A someone-else
expect_status 1 "claim a task another agent holds"

run claim B tester
expect_status 1 "claim a blocked task"

run claim C tester
expect_status 0 "claim a second task with the same owner"
expect_out "already holds" "claim warns about a duplicate owner name"

run mine tester
expect_status 0 "mine with live claims"
expect_out "A " "mine lists the first claim"
expect_out "C " "mine lists the second claim"

run mine nobody-by-that-name
expect_status 0 "mine for an owner with nothing"
expect_out "no active claims" "mine filters by owner"

run release C
expect_status 0 "release a held claim"
run release C
expect_status 0 "release an already-released claim is not an error"
expect_no_file "$CLAIMS/C.lock" "release removes the lock"

section "claim warns when a LIVE claim owns a file you are about to edit (TOOL-7:"
echo    "a dep edge orders the ROWS, not the SESSIONS)"

reset_state
"$TASK" claim A neighbour >/dev/null 2>&1

# Stderr is captured SEPARATELY here on purpose. `claim` ends by calling `show`,
# whose stdout already contains "files: crate/src/lib.rs" -- so a merged capture
# would pass the "names the shared file" assertion whether or not the warning
# said anything, and the check would be vacuous. This also pins the requirement
# that the warning goes to stderr.
CLAIM_ERR="$SANDBOX/claim-stderr"

OUT="$("$TASK" claim D tester 2>"$CLAIM_ERR")"; STATUS=$?
expect_status 0 "claim with a colliding live claim still succeeds (warn, not refuse)"
expect_out "CLAIMED D by tester" "the claim itself goes through"

OUT="$(cat "$CLAIM_ERR")"; STATUS=0
expect_out "shares files with a LIVE claim" "claim warns about the collision, on stderr"
expect_out "crate/src/lib.rs" "the warning names the shared file"
expect_out "neighbour" "the warning names the other owner"

# Non-vacuity: the warning must be caused by the shared FILE, not merely by
# another claim existing. C owns a file nobody else does.
OUT="$("$TASK" claim C tester2 2>"$CLAIM_ERR")"; STATUS=$?
expect_status 0 "claim a task with no shared files"
expect_out "CLAIMED C by tester2" "the claim goes through"
OUT="$(cat "$CLAIM_ERR")"; STATUS=0
expect_no_out "shares files with a LIVE claim" "no collision warning when files are disjoint"

# And it must be the LIVE claim that matters, not the static graph: with nothing
# else claimed, the same row on the same graph must be silent.
reset_state
OUT="$("$TASK" claim D tester 2>"$CLAIM_ERR")"; STATUS=$?
expect_status 0 "claim D with nothing else live"
OUT="$(cat "$CLAIM_ERR")"; STATUS=0
expect_no_out "shares files with a LIVE claim" "no warning when the overlapping row is unclaimed"

section "next -> exit 3 when nothing is available (a meaningful code:"
echo    "flattening it to 0 makes an idle board look like work)"

reset_state
"$TASK" claim A a1 >/dev/null 2>&1
"$TASK" claim C a2 >/dev/null 2>&1
"$TASK" claim RECUR-X a3 >/dev/null 2>&1
"$TASK" claim D a4 >/dev/null 2>&1
run next
expect_status 3 "next with everything claimed or blocked"
expect_out "NOTHING AVAILABLE" "next says so explicitly"
expect_out "Do NOT invent work" "next warns against inventing work"

section "done, success path, end to end -- the check TOOL-5's mktemp bug"
echo    "would have failed on before any verification leg even ran"

reset_state
write_crate green
"$TASK" claim A tester >/dev/null 2>&1
run "done" A
expect_status 0 "done on a green tree"
expect_out "tests      OK" "done ran the test leg"
expect_out "clippy     OK" "done ran the clippy leg"
expect_out "fmt        OK" "done ran the fmt leg"
expect_out "DONE A" "done confirms completion"
if [[ "$WASM_READY" -eq 1 ]]; then
  expect_out "wasm       OK" "done ran the wasm32 leg"
else
  skip "wasm32 target not installed: wasm leg reports SKIPPED"
fi
expect_file "$DONE_DIR/A" "done writes the completion marker"
expect_no_file "$CLAIMS/A.lock" "done releases the claim"

if [[ -f "$DONE_DIR/A" ]]; then
  OUT="$(cat "$DONE_DIR/A")"; STATUS=0
  expect_out "owner: tester" "marker records the owner"
  expect_out "finished: " "marker records the finish time"
  expect_no_out "forced: yes" "a clean completion is not marked forced"
fi

run status
# A regex, not a fixed string: this used to hard-code the exact column padding,
# so widening the id column for RECUR-IDEAS (IDEA-7) turned it red for a reason
# that has nothing to do with what it is checking.
expect_out_re '^A +0 +done' "status shows the task done"
expect_no_out "FORCED" "a clean completion carries no FORCED flag"

run next
expect_status 0 "next after a completion"
expect_out "B  --  Beta" "completing A unblocked B"

run "done" A
expect_status 0 "done on an already-done task is a no-op"

run claim A tester
expect_status 1 "claim a completed task"

section "done, refusal paths -- one per verification leg"

for mode in test_fail clippy_fail fmt_fail; do
  reset_state
  write_crate "$mode"
  "$TASK" claim A tester >/dev/null 2>&1
  run "done" A
  expect_status 1 "done refuses on $mode"
  expect_out "REFUSING to mark 'A' done" "$mode refusal is explicit"
  expect_no_file "$DONE_DIR/A" "$mode writes no completion marker"
  expect_file "$CLAIMS/A.lock" "$mode keeps the claim (the work is not finished)"
done

section "done names the offending file (TOOL-5) and the other live claims"
echo    "(TOOL-3), so a refusal caused by a neighbour is attributable"

reset_state
write_crate clippy_fail
"$TASK" claim A tester >/dev/null 2>&1
run "done" A
expect_out "Files named in the output:" "refusal lists offending files"
expect_out "crate/src/lib.rs" "offending file is repo-relative, not manifest-relative"
expect_out "No other claims are live" "solo refusal is attributed to the reader"

# The trap TOOL-3 hit three times: a completed task's claim is gone, so the
# foreign claim must be on a DIFFERENT, still-claimed task.
"$TASK" claim C neighbour >/dev/null 2>&1
run "done" A
expect_out "Other agents hold claims right now:" "refusal names concurrent claims"
expect_out "neighbour" "refusal names the other owner"
expect_out "crate/src/c.rs" "refusal names the other owner's files"

section "wasm32 leg: host-green, wasm-red must still refuse (without this the"
echo    "check could be silently inert, which is TOOL-4's non-vacuity proof)"

if [[ "$WASM_READY" -eq 1 ]]; then
  reset_state
  write_crate wasm_fail
  if cargo test --manifest-path "$SANDBOX/crate/Cargo.toml" >/dev/null 2>&1; then
    pass "host cargo test passes on the wasm-only breakage"
  else
    fail "host cargo test passes on the wasm-only breakage"
  fi
  "$TASK" claim A tester >/dev/null 2>&1
  run "done" A
  expect_status 1 "done refuses a breakage only the wasm32 build can see"
  expect_out "wasm32 build" "refusal identifies the wasm leg"
  expect_no_file "$DONE_DIR/A" "wasm-only breakage writes no marker"
else
  skip "wasm32 target not installed: cannot test the wasm leg"
fi

section "--force: an escape hatch that cannot be used quietly"

reset_state
write_crate test_fail
"$TASK" claim A tester >/dev/null 2>&1

run "done" A --force
expect_status 2 "--force without a reason"
expect_no_file "$DONE_DIR/A" "--force without a reason writes no marker"

run "done" A --nonsense
expect_status 2 "done with an unexpected argument"

run "done" A --force "neighbour holds the failing file"
expect_status 0 "--force with a reason completes"
expect_out "FORCED" "forced completion is announced loudly"
expect_file "$DONE_DIR/A" "forced completion writes a marker"

if [[ -f "$DONE_DIR/A" ]]; then
  OUT="$(cat "$DONE_DIR/A")"; STATUS=0
  expect_out "forced: yes" "marker records that it was forced"
  expect_out "reason: neighbour holds the failing file" "marker records the reason"
  expect_out "forced_failure: " "marker records which leg failed"
fi

run status
expect_out "[FORCED past a failing verify]" "status flags a forced completion"

section "recurring tasks are never done (a marker is permanent, so one done"
echo    "would silently retire the row for good)"

reset_state
write_crate green
"$TASK" claim RECUR-X tester >/dev/null 2>&1
run "done" RECUR-X
expect_status 2 "done on a RECUR- task"
expect_no_file "$DONE_DIR/RECUR-X" "RECUR- task gets no completion marker"
expect_file "$CLAIMS/RECUR-X.lock" "RECUR- claim survives the refusal"
expect_out "release RECUR-X" "refusal points at release instead"

run "done" RECUR-X --force "trying to sneak past"
expect_status 2 "--force cannot override a RECUR- task"
expect_no_file "$DONE_DIR/RECUR-X" "forced RECUR- attempt still writes no marker"

# ------------------------------------------------------------------ lint
#
# A second sandbox, because every lint check needs a DIFFERENT graph and the
# fixture above is shared by the claim/done checks. Same isolation trick: task.sh
# derives ROOT from BASH_SOURCE, so a copy beside a .aurora/tasks.tsv is a
# complete graph.

LINTBOX="$SANDBOX/lintbox"
mkdir -p "$LINTBOX/scripts" "$LINTBOX/.aurora"
cp "$SCRIPT_UNDER_TEST" "$LINTBOX/scripts/task.sh"
chmod +x "$LINTBOX/scripts/task.sh"

# Fixtures are written with '|' where a TAB belongs. A literal tab in this source
# is invisible, and a fixture whose field count is wrong by accident would pass
# the field-count check for the wrong reason.
lint_graph() { # lint_graph <line>...
  printf '%s\n' "$@" | tr '|' '\t' > "$LINTBOX/.aurora/tasks.tsv"
  OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"
  STATUS=$?
}

section "lint: the real board must pass (the measurement TOOL-7 is accepted on)"

cp "$REPO_ROOT/.aurora/tasks.tsv" "$LINTBOX/.aurora/tasks.tsv"
OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"; STATUS=$?
expect_status 0 "lint on the real .aurora/tasks.tsv"
expect_out "OK:" "real board reports OK"
expect_no_out "FINDING" "real board has no unwaived finding"
# The real board's three findings are waived, so a lint that silently waived
# EVERYTHING would also pass above. Pin the count.
#
# This deliberately couples one assertion to the live graph: adding a fourth
# `# lint-waive:` line to .aurora/tasks.tsv turns this red. That is the intent --
# a waiver should cost a conversation -- but the cost lands in a file the
# waiver-adder may not own, so if you are here because of that: the honest fix is
# to remove the waiver you just added by ordering the rows, and if the waiver is
# genuinely right, update the number here and say why in PLAN.md.
expect_out "3 finding(s) waived" "real board's historical overlaps are waived, not invisible"

section "lint: an unordered overlap must FAIL (a pass-only test would accept a"
echo    "lint that can never fail -- TOOL-2's lesson, and TOOL-1's bug class)"

lint_graph \
  '# fixture' \
  'A|0|-|crate/src/x.rs|Alpha' \
  'B|1|-|crate/src/x.rs|Beta'
expect_status 1 "two rows own one file with no dep edge"
expect_out "FINDING  overlap" "the finding is tagged overlap"
expect_out "A + B" "the finding names both rows"
expect_out "crate/src/x.rs" "the finding names the file"
expect_out "1 finding(s)" "exactly one finding"

lint_graph \
  '# fixture' \
  'A|0|-|crate/src/x.rs|Alpha' \
  'B|1|A|crate/src/x.rs|Beta'
expect_status 0 "the same overlap with a direct dep edge is fine"
expect_out "OK:" "an ordered overlap is not a finding"

# The whole point of the task: the dep path is COMPUTED, not eyeballed. An
# adjacent-pairs or direct-edge-only check passes the fixture above and fails
# this one.
lint_graph \
  '# fixture' \
  'A|0|-|crate/src/x.rs|Alpha' \
  'B|1|A|crate/src/mid.rs|Beta, the middle of the path' \
  'C|2|B|crate/src/x.rs|Gamma, ordered against A only transitively'
expect_status 0 "an overlap ordered only TRANSITIVELY is fine"
expect_out "OK:" "the dep path is computed through B"

section "lint: directory containment counts as an overlap in either direction"
echo    "(the hand-run snippet compared exact strings and could not see this)"

lint_graph \
  '# fixture' \
  'A|0|-|crate/src/model|Alpha owns the directory' \
  'B|1|-|crate/src/model/element.rs|Beta owns a file inside it'
expect_status 1 "a directory and a file inside it, unordered"
expect_out "crate/src/model <> crate/src/model/element.rs" "containment is reported as such"

lint_graph \
  '# fixture' \
  'A|0|-|crate/src/model/element.rs|Alpha owns the file' \
  'B|1|-|crate/src/model|Beta owns the directory containing it'
expect_status 1 "containment is symmetric: file first, directory second"

lint_graph \
  '# fixture' \
  'A|0|-|crate/src/model|Alpha owns the directory' \
  'B|1|A|crate/src/model/element.rs|Beta owns a file inside it'
expect_status 0 "an ordered containment is fine"

# A sibling directory must NOT read as containment: a prefix match without the
# path separator would make crate/src/model overlap crate/src/model_test.rs.
lint_graph \
  '# fixture' \
  'A|0|-|crate/src/model|Alpha owns the directory' \
  'B|1|-|crate/src/model_test.rs|Beta owns a sibling with a shared prefix'
expect_status 0 "a shared path PREFIX is not containment"

section "lint: waivers are explicit, reasoned, and go stale"

lint_graph \
  '# fixture' \
  '# lint-waive: overlap B A  -- historical, both done' \
  'A|0|-|crate/src/x.rs|Alpha' \
  'B|1|-|crate/src/x.rs|Beta'
expect_status 0 "a waived overlap passes"
expect_out "1 finding(s) waived" "the waiver is counted, not hidden"
expect_no_out "FINDING" "a waived finding is not also printed"

lint_graph \
  '# fixture' \
  '# lint-waive: overlap A B' \
  'A|0|-|crate/src/x.rs|Alpha' \
  'B|1|-|crate/src/x.rs|Beta'
expect_status 1 "a waiver with no reason is refused"
expect_out "FINDING  waiver" "the malformed waiver is itself a finding"

lint_graph \
  '# fixture' \
  '# lint-waive: ovarlap A B  -- typo in the check name' \
  'A|0|-|crate/src/x.rs|Alpha' \
  'B|1|-|crate/src/x.rs|Beta'
expect_status 1 "a waiver naming an unknown check is refused"
expect_out "unknown check" "the typo is named rather than silently waiving nothing"
expect_out "FINDING  overlap" "and the overlap it failed to waive is still reported"

lint_graph \
  '# fixture' \
  '# lint-waive: overlap A B  -- nothing to waive any more' \
  'A|0|-|crate/src/x.rs|Alpha' \
  'B|1|A|crate/src/x.rs|Beta'
expect_status 1 "a waiver that matches nothing is stale"
expect_out "stale waiver" "a stale waiver is reported so it can be deleted"

section "lint: rows themselves -- fields, ids, deps, waves, cycles"

lint_graph \
  '# fixture' \
  'A|0|-|crate/src/x.rs|Alpha' \
  'B|1|-|only four fields'
expect_status 1 "a row with the wrong field count"
expect_out "expected 5" "the field-count finding says what it wanted"

lint_graph \
  '# fixture' \
  'A|0|-|crate/src/x.rs|Alpha' \
  'A|1|-|crate/src/y.rs|Alpha again'
expect_status 1 "a duplicate id"
expect_out "duplicate id A" "the duplicate is named with both line numbers"

lint_graph \
  '# fixture' \
  'A|0|GHOST|crate/src/x.rs|Alpha depends on a row that does not exist'
expect_status 1 "a dep naming a row that does not exist"
expect_out "not a row in the graph" "the missing dep is named"

lint_graph \
  '# fixture' \
  'A|3|-|crate/src/x.rs|Alpha in wave 3' \
  'B|1|A|crate/src/y.rs|Beta in wave 1 depends on it'
expect_status 1 "a row in a lower wave than its dependency"
expect_out "FINDING  wave" "the wave inversion is tagged wave"

lint_graph \
  '# fixture' \
  'A|0|B|crate/src/x.rs|Alpha' \
  'B|0|A|crate/src/y.rs|Beta'
expect_status 1 "a dependency cycle"
expect_out "FINDING  cycle" "the cycle is reported"

lint_graph \
  '# fixture' \
  'A|0|A|crate/src/x.rs|Alpha depends on itself'
expect_status 1 "a self-dependency"
expect_out "FINDING  cycle" "a self-dep is a cycle"

section "lint: a coherent graph with no overlaps at all is silent"

lint_graph \
  '# fixture' \
  'A|0|-|crate/src/x.rs|Alpha' \
  'B|1|A|crate/src/y.rs|Beta' \
  'C|2|B|-|Gamma owns no files'
expect_status 0 "a coherent graph"
expect_out "0 finding(s)" "and it says so numerically"

# ------------------------------------------------------- lint: the idea queue
#
# TOOL-8. Everything above ran with NO .aurora/ideas.tsv in the lintbox, which is
# also the assertion that the second half is skipped cleanly when the file is
# absent -- every check above would have gone red otherwise.
#
# From here the lintbox gains an ideas.tsv and a PLAN.md, so a fixture must
# supply all three files. The graph and the decision log are synthetic and
# minimal for the same reason the graph fixtures are: a fixture that borrows the
# real board silently changes meaning every time somebody edits the board.

lint_ideas() { # lint_ideas <line>...
  printf '%s\n' \
    '# Synthetic graph for the ideas fixtures.' \
    'A|0|-|crate/src/x.rs|Alpha, the task a promoted row may name' \
    | tr '|' '\t' > "$LINTBOX/.aurora/tasks.tsv"
  printf '%s\n' \
    '# Synthetic PLAN.md.' \
    '| ID | Decision | Why |' \
    '| D7 | A decision a settled row may cite | because |' \
    > "$LINTBOX/PLAN.md"
  printf '%s\n' "$@" | tr '|' '\t' > "$LINTBOX/.aurora/ideas.tsv"
  OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"
  STATUS=$?
}

section "lint: the real .aurora/ideas.tsv must pass (TOOL-8's acceptance is a"
echo    "measurement -- ZERO findings, and unlike the graph this file has no"
echo    "historical waiver, so the number is zero rather than zero-after-waivers)"

cp "$REPO_ROOT/.aurora/tasks.tsv" "$LINTBOX/.aurora/tasks.tsv"
cp "$REPO_ROOT/.aurora/ideas.tsv" "$LINTBOX/.aurora/ideas.tsv"
cp "$REPO_ROOT/PLAN.md" "$LINTBOX/PLAN.md"
OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"; STATUS=$?
expect_status 0 "lint on the real .aurora/ideas.tsv"
expect_out "ideas lint:" "the ideas section runs at all"
expect_out "0 finding(s) waived, 0 finding(s)" "no ideas finding, and none waived either"
expect_out "idea queue:" "the queue depth is reported"
expect_out "next up" "the topmost open row is named (IDEA-31: file order is the priority signal)"
expect_out "decide row(s)" "decide rows are surfaced"
expect_out "QUESTION:" "a decide row prints its QUESTION, not just its id (D18)"
expect_out "AGENTS.md, D18" "and points at the duty it is the backstop for"

section "lint: an id GAP must FAIL -- the load-bearing check, because it is the"
echo    "only trace the IDEA-24 append/rewrite race leaves behind"

lint_ideas \
  '# fixture' \
  'IDEA-1|open|tester|first|-' \
  'IDEA-3|open|tester|third, with IDEA-2 gone|-'
expect_status 1 "a hole in the IDEA-<n> sequence"
expect_out "FINDING  idea-gap" "the gap is tagged idea-gap"
expect_out "IDEA-2 is missing" "the missing id is named"
expect_out "IDEA-24" "and the race it points to is cited, so it does not read as a numbering nit"
expect_out "ideas lint: 2 rows" "the surviving rows are still counted"

lint_ideas \
  '# fixture' \
  'IDEA-1|open|tester|first|-' \
  'IDEA-2|open|tester|second|-' \
  'IDEA-3|open|tester|third|-'
expect_status 0 "a contiguous sequence passes"
expect_out "0 finding(s) waived, 0 finding(s)" "a gapless file is silent"

section "lint: the rest of the ideas.tsv row checks, each shown FAILING (a"
echo    "pass-only suite would accept a checker that was never wired up -- every"
echo    "one of these passes against the real file today whether or not it exists)"

lint_ideas \
  '# fixture' \
  'IDEA-1|open|tester|only four fields'
expect_status 1 "an ideas row with the wrong field count"
expect_out "FINDING  idea-fields" "the field-count finding is tagged idea-fields"
expect_out "expected 5 (id/status/raised-by/idea/outcome)" "and says what it wanted"

lint_ideas \
  '# fixture' \
  'IDEA-1|open|tester|first|-' \
  'IDEA-1|open|tester|first again|-'
expect_status 1 "a duplicate idea id"
expect_out "duplicate id IDEA-1" "the duplicate is named with both line numbers"

lint_ideas \
  '# fixture' \
  'IDEA-1|open|tester|first|-' \
  'NOTE-2|open|tester|not an IDEA-<n>|-'
expect_status 1 "an id outside the IDEA-<n> form"
expect_out "FINDING  idea-id" "a malformed id is tagged idea-id"
expect_out "gap check" "and says why the form matters"

lint_ideas \
  '# fixture' \
  'IDEA-1|opne|tester|status typo|-'
expect_status 1 "a status outside the five-word vocabulary"
expect_out "FINDING  idea-status" "the typo is tagged idea-status"
expect_out "open|promoted|rejected|decide|settled" "the vocabulary is spelled out"

lint_ideas \
  '# fixture' \
  'IDEA-1|open|tester|an open row that already has an outcome|TOOL-9'
expect_status 1 "an open row whose outcome is not '-'"
expect_out "FINDING  idea-outcome" "tagged idea-outcome"

lint_ideas \
  '# fixture' \
  'IDEA-1|rejected|tester|a rejection with no reason|-'
expect_status 1 "a rejected row with an empty outcome"
expect_out "FINDING  idea-outcome" "the reasonless rejection is a finding"

lint_ideas \
  '# fixture' \
  'IDEA-1|promoted|tester|promoted to a task that does not exist|GHOST -- and a note'
expect_status 1 "a promoted row naming a task id that is not in the graph"
expect_out "FINDING  idea-promoted" "tagged idea-promoted"
expect_out "'GHOST'" "the bad token is quoted"

lint_ideas \
  '# fixture' \
  'IDEA-1|promoted|tester|promoted to a real row|A -- and a note about it'
expect_status 0 "a promoted row naming a real task passes"

lint_ideas \
  '# fixture' \
  'IDEA-1|settled|tester|settled citing a decision that does not exist|D99 -- answered'
expect_status 1 "a settled row citing a D<n> that is not in PLAN.md's log"
expect_out "FINDING  idea-settled" "tagged idea-settled"
expect_out "IDEA-26" "and names the failure mode: an answer recorded only in a TSV column"

lint_ideas \
  '# fixture' \
  'IDEA-1|settled|tester|settled citing a real decision|D7 -- answered'
expect_status 0 "a settled row citing a real decision passes"

# D23's shape, one file over: a check whose input is missing must REFUSE, not
# quietly pass. A skipped settled check is indistinguishable from a clean one.
lint_ideas \
  '# fixture' \
  'IDEA-1|settled|tester|settled, but the decision log is gone|D7 -- answered'
rm -f "$LINTBOX/PLAN.md"
OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"; STATUS=$?
expect_status 1 "a settled row with no PLAN.md to check it against"
expect_out "PLAN.md was not found" "the missing decision log refuses rather than skipping"

section "lint: the queue report is unconditional (D18), and TOOL-7's waiver"
echo    "syntax is reused rather than a second dialect being invented (D12)"

lint_ideas \
  '# fixture' \
  'IDEA-1|decide|tester|a question with no owner|QUESTION: (a) this or (b) that'
expect_status 0 "a decide row is not itself a finding"
expect_out "1 decide row(s)" "it is counted"
expect_out "QUESTION: (a) this or (b) that" "and its question is printed in full, not its id alone"

# Independent of the 15-row open threshold: D18 makes the decide half
# unconditional, and one open row is well under it.
lint_ideas \
  '# fixture' \
  'IDEA-1|open|tester|the only open row|-' \
  'IDEA-2|decide|tester|a question|QUESTION: (a) or (b)'
expect_out "decide row(s)" "decide rows print even with the open count far below 15"
expect_no_out "at or over the 15" "and the 15-row nudge stays quiet below the threshold"
expect_out "next up   IDEA-1" "the top open row is the first one in FILE order"

lint_ideas \
  '# fixture' \
  'IDEA-1|open|tester|r1|-'  'IDEA-2|open|tester|r2|-'  'IDEA-3|open|tester|r3|-' \
  'IDEA-4|open|tester|r4|-'  'IDEA-5|open|tester|r5|-'  'IDEA-6|open|tester|r6|-' \
  'IDEA-7|open|tester|r7|-'  'IDEA-8|open|tester|r8|-'  'IDEA-9|open|tester|r9|-' \
  'IDEA-10|open|tester|r10|-' 'IDEA-11|open|tester|r11|-' 'IDEA-12|open|tester|r12|-' \
  'IDEA-13|open|tester|r13|-' 'IDEA-14|open|tester|r14|-' 'IDEA-15|open|tester|r15|-'
expect_status 0 "fifteen open rows is not a finding"
expect_out "at or over the 15" "but it does trigger the RECUR-IDEAS nudge AGENTS.md asks for"

lint_ideas \
  '# fixture' \
  '# lint-waive: idea-gap IDEA-2  -- allocated and withdrawn before it was ever a row' \
  'IDEA-1|open|tester|first|-' \
  'IDEA-3|open|tester|third|-'
expect_status 0 "an ideas finding can be waived with TOOL-7's existing syntax"
expect_out "1 finding(s) waived, 0 finding(s)" "the waiver is counted in the ideas summary, not hidden"
expect_no_out "FINDING" "and the waived finding is not also printed"

lint_ideas \
  '# fixture' \
  '# lint-waive: idea-gap IDEA-2  -- nothing to waive any more' \
  'IDEA-1|open|tester|first|-' \
  'IDEA-2|open|tester|second|-'
expect_status 1 "an ideas waiver that matches nothing is stale"
expect_out "stale waiver" "so a licence nobody remembers granting cannot accumulate here either"
expect_out "ideas.tsv line 2" "and the stale waiver names its own file, not just a line number"

lint_ideas \
  '# fixture' \
  '# lint-waive: idea-gpa IDEA-2  -- typo in the check name' \
  'IDEA-1|open|tester|first|-' \
  'IDEA-3|open|tester|third|-'
expect_status 1 "an ideas waiver naming an unknown check is refused"
expect_out "unknown check" "the typo is named rather than silently waiving nothing"
expect_out "FINDING  idea-gap" "and the gap it failed to waive is still reported"

section "lint: the two sections are independent -- a broken graph must not"
echo    "suppress the ideas report, and vice versa"

printf '%s\n' \
  '# fixture' \
  'A|0|-|crate/src/x.rs|Alpha' \
  'B|1|-|crate/src/x.rs|Beta, unordered against Alpha' \
  | tr '|' '\t' > "$LINTBOX/.aurora/tasks.tsv"
printf '%s\n' \
  '# fixture' \
  'IDEA-1|open|tester|a perfectly good row|-' \
  | tr '|' '\t' > "$LINTBOX/.aurora/ideas.tsv"
printf '%s\n' '| D7 | A decision | because |' > "$LINTBOX/PLAN.md"
OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"; STATUS=$?
expect_status 1 "a graph finding alone still fails the run"
expect_out "FINDING  overlap" "the graph finding is reported"
expect_out "ideas lint: 1 rows, 0 waiver line(s), 0 finding(s) waived, 0 finding(s)" \
  "and the clean ideas file is reported clean in its own summary"

# ------------------------------------------------------------------ report

printf '\n%s\n' "-----------------------------------------------------------"
if [[ "$FAILURES" -eq 0 ]]; then
  printf 'task.sh selftest: %d checks passed, %d skipped\n' "$CHECKS" "$SKIPPED"
  exit 0
fi
printf 'task.sh selftest: %d of %d checks FAILED (%d skipped)\n' \
  "$FAILURES" "$CHECKS" "$SKIPPED"
exit 1
