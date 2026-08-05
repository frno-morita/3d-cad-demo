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
printf '%s\n' \
  '# Synthetic graph for scripts/task_selftest.sh. Not the real board.' \
  '' \
  "A	0	-	crate/src/lib.rs	Alpha, no dependencies" \
  "B	0	A	crate/src/b.rs	Beta, waits on A" \
  "C	1	-	crate/src/c.rs	Gamma, an independent leaf" \
  "RECUR-X	1	-	.aurora/ideas.tsv	RECURRING -- never done" \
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

section "next -> exit 3 when nothing is available (a meaningful code:"
echo    "flattening it to 0 makes an idle board look like work)"

reset_state
"$TASK" claim A a1 >/dev/null 2>&1
"$TASK" claim C a2 >/dev/null 2>&1
"$TASK" claim RECUR-X a3 >/dev/null 2>&1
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
expect_out "A         0     done" "status shows the task done"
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

# ------------------------------------------------------------------ report

printf '\n%s\n' "-----------------------------------------------------------"
if [[ "$FAILURES" -eq 0 ]]; then
  printf 'task.sh selftest: %d checks passed, %d skipped\n' "$CHECKS" "$SKIPPED"
  exit 0
fi
printf 'task.sh selftest: %d of %d checks FAILED (%d skipped)\n' \
  "$FAILURES" "$CHECKS" "$SKIPPED"
exit 1
