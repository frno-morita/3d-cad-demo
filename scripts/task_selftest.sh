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
# it into a temp directory beside a synthetic `.aurora/tasks.d/` and a synthetic
# two-file crate gives a completely isolated task graph -- and each box gets
# its own bare `board` remote (D73), configured explicitly, so claims and
# mints are isolated the same way. The real `.aurora/` state, the real board
# and the real crate are never touched, and no env-var overrides for
# TASKS/DONE/the board are needed (deliberately: they would widen the
# interface).
#
# Usage:
#   scripts/task_selftest.sh [--jobs N] [--lint-chunks] [path/to/task.sh]
#
#   --jobs N       how many chunks run at once; default one per chunk, capped
#                  by the core count. --jobs 1 runs the file top to bottom,
#                  inline, which is the reference the parallel run must match.
#   --lint-chunks  parse every chunk on its own and report; writes nothing.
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

# `--jobs` caps how many chunks run at once (TOOL-107; see "the chunks" below).
# The default is one worker per chunk, capped by the core count -- and `1` is
# the sequential file, inline, which is both the fallback and the reference the
# parallel run is checked against.
JOBS="${SELFTEST_JOBS:-0}"
LINT_CHUNKS=0
SCRIPT_UNDER_TEST=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    -j|--jobs)     JOBS="${2:-}"; shift 2 ;;
    --jobs=*)      JOBS="${1#*=}"; shift ;;
    --lint-chunks) LINT_CHUNKS=1; JOBS=1; shift ;;
    -h|--help)
      sed -n '22,29p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
      exit 0 ;;
    -*) echo "error: unknown option '$1'" >&2; exit 2 ;;
    *)  SCRIPT_UNDER_TEST="$1"; shift ;;
  esac
done
SCRIPT_UNDER_TEST="${SCRIPT_UNDER_TEST:-$REPO_ROOT/scripts/task.sh}"
case "$JOBS" in
  ''|*[!0-9]*) echo "error: --jobs wants a number, got '$JOBS'" >&2; exit 2 ;;
esac

[[ -f "$SCRIPT_UNDER_TEST" ]] || {
  echo "error: no script to test at $SCRIPT_UNDER_TEST" >&2
  exit 1
}

# ------------------------------------------------------------------ sandbox

SANDBOX="$(mktemp -d "${TMPDIR:-/tmp}/aurora-selftest.XXXXXX")"
trap 'rm -rf "$SANDBOX"' EXIT

TASK="$SANDBOX/scripts/task.sh"
DONE_DIR="$SANDBOX/.aurora/done"
# Where `session` records what it minted (TOOL-28). Sandboxed like everything
# else: task.sh derives it from ROOT, so these cases cannot read or write the
# real repo's records -- and, per IDEA-101's warning, cannot depend on whatever
# the agent running the suite happens to have in its environment either.
SESSIONS_DIR="$SANDBOX/.aurora/session"

mkdir -p "$SANDBOX/scripts" "$SANDBOX/.aurora" "$SANDBOX/crate/src"
# The two DELAY constants, shortened in THIS COPY and nowhere else (TOOL-101,
# widened to the second constant by TOOL-107).
#
# `done --wait` sleeps WAIT_POLL_SECS between attempts, and `board_sync` sleeps
# 0.4s between its five fetch retries. Neither delay has any behaviour attached
# to its LENGTH: the poll exists so a neighbour's landing has time to happen,
# and the backoff exists so two contending fetches do not collide on the same
# tracking-ref lock. In this sandbox the neighbour is a fixer this file runs
# and the board is a bare repo one directory away, so both delays are pure
# idling -- 22.9s of a 119.9s run, measured 2026-08-12 with every `sleep`,
# `git` and `cargo` subprocess of a whole run shimmed and timed:
#
#     sleep 5  x2   the --wait fixers   (now evidence-driven, see the --wait section)
#     sleep 1  x8   the --wait poll     (WAIT_POLL_SECS, rewritten here)
#     sleep 0.4 x12 board_sync's backoff (rewritten here; the unreachable-board
#                   section pays five of them per refusing command)
#
# Rewritten into the copy rather than exposed as environment variables, on
# purpose. The copy has to be made regardless -- it is how the sandbox exists at
# all -- so changing two constants on the way through widens nothing a caller can
# reach, which is the reason the header above gives for refusing TASKS/DONE/board
# overrides. What it must not do is quietly retire the shipped constants, so the
# `--wait` and unreachable-board sections assert BOTH that the script under test
# still declares the production values and that this rewrite changed those two
# lines and nothing else.
SANDBOX_POLL_SECS=0.25
SANDBOX_BACKOFF_SECS=0.02
sed -e "s/^WAIT_POLL_SECS=15\$/WAIT_POLL_SECS=$SANDBOX_POLL_SECS/" \
    -e "s/^    sleep 0\.4\$/    sleep $SANDBOX_BACKOFF_SECS/" \
  "$SCRIPT_UNDER_TEST" > "$TASK"
chmod +x "$TASK"

# The shell-leg green cache (TOOL-102) lives OUTSIDE the tree by design, which
# is exactly what makes a real run of it here dangerous: an entry written by
# this suite would skip the real repo's next `done`, and one written by the
# real repo would skip a leg this suite is trying to prove. So the sandbox
# copy is pointed at a DISPOSABLE home inside the sandbox by rewriting its
# `gate_cache_dir` -- one more rewrite beside the two above, applied to the
# same stream so the --wait section's existing "4 lines and nothing else" diff
# count keeps its meaning by simply becoming 6.
#
# The pattern is anchored on the PREFIX of the line, not its whole text: a
# naive whole-line anchor would have to reproduce both the shell expansion and
# the sed metacharacters literally, and getting either wrong fails SILENTLY
# (no match, no rewrite, suite reads the real cache). A prefix match cannot
# silently miss: if the line moves or is renamed the rewrite vanishes, and the
# count assertion below turns red. The replacement reproduces the target
# line's `\\n` (a literal backslash-n in the file): in sed's replacement `\\`
# is one literal backslash, and this string sits inside shell double quotes
# which consume one more layer -- hence four written backslashes for the one
# the file holds.
sed -e "s|^  printf '%s\\\\n' \"\${AURORA_GATE_CACHE_HOME:-.*\$|  printf '%s\\\\n' \"\${AURORA_GATE_CACHE_HOME:-$SANDBOX/gate-cache}\"|" \
  "$TASK" > "$TASK.cache" && mv "$TASK.cache" "$TASK"
chmod +x "$TASK"
GATE_CACHE_REWRITE="$(diff "$SCRIPT_UNDER_TEST" "$TASK" | grep -c '^[<>]')"
# 6 = TOOL-101's poll + backoff (4) and this one (2). Not wired into the
# --wait section's own diff count on purpose: that assertion pins the
# DELAY constants to each other, this one pins the cache isolation.
# The rewritten line holds the EXPANDED sandbox path -- the sed replacement
# above sits in double quotes, so `$SANDBOX` was expanded on the way in. An
# earlier form of this check grepped for the literal text `$SANDBOX` and so
# could only ever count 0; it was never seen to fail because it ran before
# expect_eq existed (see below). The expansion is also the point: the line
# must name THIS sandbox, so a suite entry can never skip a real gate.
GATE_CACHE_HOME_COUNT="$(grep -cF "AURORA_GATE_CACHE_HOME:-$SANDBOX/gate-cache" "$TASK")"
# The two assertions these values feed sit AFTER expect_eq's definition (see
# "deferred prelude assertions" below): expect_eq is a shell function, and a
# function defined at line ~790 does not exist at line ~150. Called here it
# failed 'command not found' on every chunk worker -- which increments no
# counter, so the prelude's two load-bearing checks ran NOWHERE and printed
# their noise beside every chunk's transcript (measured on macOS, TOOL-174).
# `stats` (D76) execs its collector by ROOT-relative path, so the sandboxed
# task.sh needs the sibling beside it -- taken from beside the script under
# test, so testing an edited task.sh tests its edited collector too.
STATS_UNDER_TEST="$(dirname "$SCRIPT_UNDER_TEST")/agent_stats.sh"
if [[ -f "$STATS_UNDER_TEST" ]]; then
  cp "$STATS_UNDER_TEST" "$SANDBOX/scripts/agent_stats.sh"
  chmod +x "$SANDBOX/scripts/agent_stats.sh"
fi

# ------------------------------------------------------------------ the board
#
# Claims, mint reservations and session records live on the `board` remote
# since D73, so a box that exercises any of them is a git repository with a
# bare board beside its working tree. The board sits INSIDE the box directory
# (one trap cleans both), and the remote is configured explicitly -- the
# default ../aurora.git bootstrap would land every concurrent selftest run on
# the same /tmp path, which is a collision, and it is exercised by its own
# `board init` case against a nested fake root instead.
make_box_board() { # make_box_board <box-dir>
  git -C "$1" init --quiet 2>/dev/null || git init --quiet "$1"
  git init --quiet --bare "$1/board.git"
  git -C "$1" remote add board "$1/board.git"
  return 0
}
make_box_board "$SANDBOX"

# Read helpers. Every one syncs first: the suite must assert what the BOARD
# holds, and a stale tracking ref asserting for it would be exactly the
# split-brain the mechanism exists to prevent.
box_sync() { # box_sync <box>
  git -C "$1" fetch --quiet --prune board '+refs/aurora/*:refs/aurora-board/*' 2>/dev/null
  return 0
}
board_has_ref() { # board_has_ref <box> <ref-under-refs/aurora>  e.g. claims/A
  box_sync "$1"
  git -C "$1" rev-parse --quiet --verify "refs/aurora-board/$2" >/dev/null 2>&1
}
board_blob_field() { # board_blob_field <box> <ref-under-refs/aurora> <field>
  box_sync "$1"
  git -C "$1" cat-file blob "refs/aurora-board/$2" 2>/dev/null \
    | sed -n "s/^$3: //p" | head -1
}
board_ls() { # board_ls <box> <namespace>  -> ref names, one per line
  git -C "$1" ls-remote board "refs/aurora/$2/*" 2>/dev/null | awk '{print $2}'
}
# The id a `file` call minted, out of the merged capture: "FILED <id>" on a
# clean filing, "(the minted id <id> was burned ...)" on a pre-write refusal.
# Defined in the prelude beside board_ls (TOOL-258's rule): the file chapter
# and the TOOL-255 chapter both read it, and a chunk evals on its own.
file_minted_id() { # file_minted_id  -> the id OUT's last FILED/burn named
  printf '%s\n' "$OUT" \
    | sed -n 's/^FILED \([A-Z]*-[0-9]*\).*/\1/p; s/.*(the minted id \([A-Z]*-[0-9]*\) was burned.*/\1/p' \
    | tail -1
}
# Count the events rows of one KIND+TASK+RESULT in the `events` output held in
# $OUT (TOOL-110: two chapters each assert the telemetry they earned, so the
# reader lives up here where both can see it). Field positions in a row:
# 2=KIND 3=TASK 5=RESULT 7=RACES 8=REBASES 9=REGATE_S; the detail tail is
# matched as text. The header and summary lines never match a real KIND+TASK
# pair, so no offset arithmetic can drift here.
ev_n() { # ev_n <kind> <task> <result> [extra-awk-condition]
  printf '%s\n' "$OUT" | awk -v k="$1" -v t="$2" -v r="$3" \
    "\$2==k && \$3==t && \$5==r ${4:+&& $4} {c++} END {print c+0}"
}
# Write helpers, for fixtures: seed or remove a reservation/claim directly.
seed_ref() { # seed_ref <box> <ref-under-refs/aurora> <blob-body...>
  local box="$1" ref="$2" sha
  shift 2
  sha="$(printf '%s\n' "$@" | git -C "$box" hash-object -w --stdin)"
  git -C "$box" push --quiet board "$sha:refs/aurora/$ref"
  return 0
}
drop_ref() { # drop_ref <box> <ref-under-refs/aurora>
  git -C "$1" push --quiet board ":refs/aurora/$2" 2>/dev/null
  return 0
}
wipe_namespace() { # wipe_namespace <box> <claims|ids|sessions>
  local r
  for r in $(board_ls "$1" "$2"); do
    git -C "$1" push --quiet board ":$r" 2>/dev/null
  done
  return 0
}

# Fixture writers (D69): the board is a DIRECTORY of one-row files, so a
# fixture writes fragments -- each row's file is named by its first field.
# `|` stands in for the tab, as everywhere in this suite. The wipe-first
# shape is what the whole-file `>` redirect used to give: a fixture is the
# complete board, never an increment over the previous case's.
write_task_rows() { # write_task_rows <aurora-dir> <row-with-|>...
  local dir="$1/tasks.d" row id
  shift
  rm -rf "$dir"
  mkdir -p "$dir"
  for row in "$@"; do
    id="${row%%|*}"
    printf '%s\n' "$row" | tr '|' '\t' > "$dir/$id.tsv"
  done
  return 0
}

write_idea_rows() { # write_idea_rows <aurora-dir> <row-with-|>...
  local dir="$1/ideas.d" row id
  shift
  rm -rf "$dir"
  mkdir -p "$dir"
  for row in "$@"; do
    id="${row%%|*}"
    printf '%s\n' "$row" | tr '|' '\t' > "$dir/$id.tsv"
  done
  return 0
}

write_waivers() { # write_waivers <aurora-dir> <line>...
  local dir="$1" line
  shift
  : > "$dir/waivers"
  for line in "$@"; do
    printf '%s\n' "$line" >> "$dir/waivers"
  done
  return 0
}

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
#   SH       owns a SHELL SCRIPT, and
#   TS       owns a TYPESCRIPT file, so the two scoped legs D23 added each have a
#            row to fire on (TOOL-11). Both depend on A purely so that they are
#            BLOCKED until the section that needs them unblocks it: the
#            "next -> exit 3" check below claims every available row by name, and
#            an extra available row would have made that assertion mean nothing.
write_task_rows "$SANDBOX/.aurora" \
  'A|-|crate/src/lib.rs|Alpha, no dependencies'\
  'B|A|crate/src/b.rs|Beta, waits on A'\
  'C|-|crate/src/c.rs|Gamma, an independent leaf'\
  'RECUR-X|-|.aurora/waivers|RECURRING -- never done'\
  'D|-|crate/src/lib.rs|Delta, shares Alpha'\''s file on purpose'\
  'SH|A|scripts/fixture.sh|Sigma, owns a shell script on purpose'\
  'TS|A|src/lib/fixture.ts|Tau, owns a TypeScript file on purpose'

cat > "$SANDBOX/crate/Cargo.toml" <<'EOF'
[package]
name = "selftest-fixture"
version = "0.0.0"
edition = "2021"
publish = false
EOF

# The workspace root the real repo has since SETUP-3, mirrored here because
# `run_verification` points every cargo leg at `$ROOT/Cargo.toml --workspace`.
# One member is enough: what the sandbox exercises is that the four legs run,
# attribute and refuse, not how many packages they cover.
cat > "$SANDBOX/Cargo.toml" <<'EOF'
[workspace]
resolver = "2"
members = ["crate"]
EOF

# The fixture crate has no dependencies on purpose: `done` shells out to cargo
# four times per invocation, and a dependency-free crate keeps that near-instant
# and network-free.
#
# Each mode fails exactly one leg of the gate and passes the others, so a check
# that asserts "clippy failed" cannot be satisfied by an accidental test break.
#
# `green` holds exactly ONE test and `green_three` exactly three. That is not
# incidental any more (TOOL-49): the pair is what proves `done`'s printed test
# total is COUNTED from the run it just did, rather than a constant that happens
# to look right. Keep the counts, or move both assertions with them.
write_crate() { # write_crate green|green_three|test_fail|clippy_fail|fmt_fail|wasm_fail
  local lib="$SANDBOX/crate/src/lib.rs"
  STUB_MODE="$1"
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
    green_three)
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

    #[test]
    fn two_is_not_three() {
        assert_ne!(two(), 3);
    }

    #[test]
    fn two_doubles_to_four() {
        assert_eq!(two() + two(), 4);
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

# ---------------------------------------------------------------- cargo stub
#
# TOOL-104. `run_verification` pays four REAL cargo startups per gate -- test,
# clippy, fmt, wasm32 clippy -- and the suite drives ~66 `done`s plus the land
# regates: 390 invocations at ~86 ms each, 33 s of a 110 s run, measured with
# timing shims over a whole run (git ~38 s, the fixer sleeps 10 s, everything
# else ~29 s). That per-call cost is cargo's own startup -- a bare
# `cargo --version` is 9 ms and a no-change clippy is 35 ms -- so no cache or
# target-dir trick removes it; the only lever is calling cargo FEWER times.
#
# Most of those gates are not testing the cargo legs at all: they test claim
# ownership, marker contents, attribution verdicts, --force, --wait and land's
# rebase-and-regate, and each pays four startups to exercise bash. Those cases
# run against the STUB below; the cases where the leg ITSELF is the subject
# keep the real toolchain, and both lists are written down at the install site
# further below so a later editor extends them deliberately.
#
# The stub ASSERTS ITS ARGV, which is the half that makes this a coverage
# improvement rather than a trade. Nothing checked HOW task.sh invokes cargo,
# and the gap already shipped a defect: a virtual workspace manifest without
# `--all` makes `cargo fmt` exit "Failed to find targets", reading at the gate
# as a rustfmt failure on a clean tree (SETUP-3, scripts/task.sh#run_verification).
# A leg handed argv its row does not declare -- a tests leg without
# --workspace, an fmt without --all, a wasm leg without the target -- fails
# here with the stub's name on it.
#
# The failure MODE comes from the same place the real cases choose a fixture:
# the last write_crate mode. The modes carry across because a `done` case
# writes its crate, claims, and runs the gate with no cargo call in between,
# so what the stub answers is always what the case just arranged.
#
# The table is DATA, not one case arm per leg (D12): a future leg -- a
# `cargo deny`, a second target -- gets its invocation form tested by adding a
# row, not another real toolchain run.
CARGO_STUB_DIR="$SANDBOX/cargo-stub"

install_cargo_stub() {
  mkdir -p "$CARGO_STUB_DIR"
  cat > "$CARGO_STUB_DIR/cargo" <<'STUB'
#!/usr/bin/env bash
# cargo stub for scripts/task_selftest.sh (TOOL-104). Answers the four gate
# legs from AURORA_STUB_MODE, asserting each leg's declared argv first. Any
# deviation -- a missing --workspace, a missing --all, a missing wasm target --
# is exit 99 with the stub's name on it, so a gate edit that drops a flag
# fails HERE rather than slipping a silent skip past the suite.
set -uo pipefail

mode="${AURORA_STUB_MODE:-green}"
argv=("$@")
sub="${argv[0]:-}"

has() { local want="$1"; shift
  local w; for w in "$@"; do [[ "$w" == "$want" ]] && return 0; done; return 1; }

die() { echo "cargo-stub: $*" >&2; exit 99; }

# need <leg-name> <required-flags...>: every listed flag must appear in argv.
need() { local leg="$1"; shift
  local f
  for f in "$@"; do
    has "$f" "${argv[@]}" || die "$leg leg invoked WITHOUT $f: ${argv[*]}"
  done
}

case "$sub" in
  test)
    need tests --manifest-path --workspace
    case "$mode" in
      test_fail)
        cat <<'OUT'
     Running unittests src/lib.rs (selftest-fixture)
test result: FAILED. 0 passed; 1 failed; 0 ignored
failures:
    tests::two_is_three
OUT
        exit 1 ;;
      green_three)
        cat <<'OUT'
     Running unittests src/lib.rs (selftest-fixture)
test result: ok. 3 passed; 0 failed; 0 ignored
   Doc-tests selftest-fixture
test result: ok. 0 passed; 0 failed; 0 ignored
OUT
        ;;
      *)
        cat <<'OUT'
     Running unittests src/lib.rs (selftest-fixture)
test result: ok. 1 passed; 0 failed; 0 ignored
   Doc-tests selftest-fixture
test result: ok. 0 passed; 0 failed; 0 ignored
OUT
        ;;
    esac
    ;;
  clippy)
    need clippy --manifest-path --workspace
    if has --target "${argv[@]}"; then
      # The wasm32 leg: --target must NAME wasm32-unknown-unknown.
      prev="" target_val=""
      for w in "${argv[@]}"; do
        [[ "$prev" == "--target" ]] && target_val="$w"
        prev="$w"
      done
      [[ "$target_val" == "wasm32-unknown-unknown" ]] \
        || die "wasm leg's --target is not wasm32-unknown-unknown: ${argv[*]}"
      [[ "$mode" == "wasm_fail" ]] || exit 0
      cat <<'OUT'
error[E0308]: mismatched types
  --> src/lib.rs:9:20
OUT
      exit 1
    fi
    need clippy --all-targets
    case "$mode" in
      clippy_fail)
        cat <<'OUT'
error: writing `&Vec` instead of `&[_]` involves a new object where a slice will do
  --> src/lib.rs:3:17
OUT
        exit 1 ;;
      *) exit 0 ;;
    esac
    ;;
  fmt)
    need fmt --manifest-path --all
    case "$mode" in
      fmt_fail)
        printf 'Diff in %s/crate/src/lib.rs:2:\n' "$PWD"
        exit 1 ;;
      *) exit 0 ;;
    esac
    ;;
  *) die "unexpected subcommand: ${argv[*]}" ;;
esac
exit 0
STUB
  chmod +x "$CARGO_STUB_DIR/cargo"
  return 0
}
install_cargo_stub

# The split, written down so extending it is a deliberate act (the brief's
# item 3). A section opts OUT of the stub by calling `use_real_cargo`, and
# back in
# with `use_stub_cargo` when its real-cargo cases end. The sections that opt
# out, in file order -- the list the brief's item 3 says to write down, so a
# later editor does not quietly stub them too:
#
#   * "done, success path, end to end" through the green_three case
#     (the green path whole, the leg-order assertions, the counted total);
#   * "done, refusal paths -- one per verification leg" through the
#     offending-files cases (one refusal per leg, and the `--> span`
#     parsing `offending_files` attribution depends on);
#   * the wasm32 host-green/wasm-red case;
#   * the two `--wait` fixer cases (their transcript cue must come from a
#     real red gate);
#   * the shell-leg sections from "the shell legs are SCOPED" through the
#     green-cache block (they assert which legs RAN, which a stub would
#     answer for the wrong half of the gate).
#
# Everything else -- claim-ownership warnings, marker contents, the ideas
# report, the NOT YOUR BREAK / RED OUTSIDE verdicts, --force markers, RECUR
# refusals, the PLAN.d message, and every commit-box regate -- runs against
# the stub. Default is STUB ACTIVE so a case added tomorrow starts cheap and
# is opted out deliberately.
CARGO_STUB_ACTIVE=1
use_real_cargo() { CARGO_STUB_ACTIVE=0; }
use_stub_cargo()  { CARGO_STUB_ACTIVE=1; }

# The mode the stub answers with follows the fixture crate the case last
# wrote -- set in write_crate itself, so the two never disagree.
STUB_MODE=green

# stub_env -- echo the env assignments a `done` invocation needs, for the
# helpers below to hand to `env`. Stub mode and PATH scoping in one place, so
# every entry point (run, run_as, run_split, run_waited, and the direct
# `"$TASK" "done"` calls) sees the same cargo. Each word is %q-quoted, which
# is what makes unquoted `$(stub_env)` safe inside an env call.
stub_env() {
  if [[ "$CARGO_STUB_ACTIVE" -eq 1 ]]; then
    printf 'PATH=%q AURORA_STUB_MODE=%q' \
      "$CARGO_STUB_DIR:$PATH" "$STUB_MODE"
  fi
}

reset_state() {
  rm -rf "$DONE_DIR"
  mkdir -p "$DONE_DIR"
  wipe_namespace "$SANDBOX" claims
}

# Session records are NOT cleared by reset_state, deliberately: they outlive a
# claim by design, and folding them in would have every existing case silently
# depend on a thing it never mentions. The TOOL-28 section clears them itself,
# before and after, so nothing downstream inherits one.
reset_sessions() {
  rm -rf "$SESSIONS_DIR"
}

WASM_READY=0
if command -v rustup >/dev/null 2>&1 &&
   rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
  WASM_READY=1
fi

# The shell legs (TOOL-11, D23) are asserted in BOTH directions, and which one
# this machine can prove depends on whether shellcheck is installed:
#
#   present  the legs really run, and a broken script really refuses
#   absent   `done` REFUSES and names the sanctioned install command -- never
#            SKIPPED, which is the failure TOOL-4's wasm leg shipped
#
# CI's `scripts` job apt-installs shellcheck, so the first direction is always
# proved there; agent machines mostly have it absent (checked), so the second is
# proved where it actually bites. Neither direction is ever silently untested:
# the case that cannot run prints `skip` and says which one it was.
SHELLCHECK_READY=0
if command -v shellcheck >/dev/null 2>&1; then
  SHELLCHECK_READY=1
fi

# The commit/workspace/land chapters need a git repository, and said so with one
# `if ... else` wrapping eleven hundred lines. That guard is a READINESS FLAG
# here for the same reason WASM_READY and SHELLCHECK_READY are (TOOL-107): a
# compound command may not span a `# @chunk` boundary, because a chunk is
# `eval`ed on its own, and those chapters are the ones worth cutting apart.
GIT_READY=0
if command -v git >/dev/null 2>&1; then
  GIT_READY=1
fi

# The citations fixture: the real checker, plus a PLAN.md for it to read.
#
# The REAL checker is copied in rather than stubbed. A stub would prove the
# wiring and nothing else, and the wiring is the cheap half -- what has to be
# true is that a broken anchor in this sandbox's PLAN.md actually reddens `done`.
#
# `clean` carries no citation at all, so it passes whatever write_crate last
# wrote; `broken` adds one anchor naming a symbol the fixture crate does not
# contain. Coupling the clean fixture to a real symbol would have made the
# citations leg pass or fail depending on which crate mode a previous case left
# behind, which is a fixture that tests the wrong thing intermittently.
#
# The headings also give the closing message something to name: `A` has BOTH a
# checkbox and its own section (the phase-row shape), `C` has only a section (the
# TOOL-row shape). No section names another row's id as a delimited token, so the
# cross-reference scan stays out of these assertions.
write_sandbox_plan() { # write_sandbox_plan clean|broken
  cat > "$SANDBOX/PLAN.md" <<'EOF'
# Fixture PLAN.md for scripts/task_selftest.sh. Not the real plan.

## Parallel development

Prose with no citation in it, so the always-on leg passes by default.

### A -- alpha, whose completion is recorded by a checkbox

- [ ] **A** -- tick this when alpha lands.

### C -- gamma, whose section carries no checkbox at all

This is the shape every TOOL row has: a dated heading, and no box.
EOF
  if [[ "$1" == "broken" ]]; then
    cat >> "$SANDBOX/PLAN.md" <<'EOF'

A renamed symbol: `crate/src/lib.rs#fn not_a_symbol_in_the_fixture`.
EOF
  fi
}

install_citations_fixture() {
  cp "$REPO_ROOT/scripts/check_citations.sh" "$SANDBOX/scripts/check_citations.sh"
  chmod +x "$SANDBOX/scripts/check_citations.sh"
  write_sandbox_plan clean
}

# ------------------------------------------------------------------ assertions

CHECKS=0
FAILURES=0
SKIPPED=0
OUT=""
STATUS=0

# ---- where a red check LIVES (TOOL-393) -----------------------------------
#
# A red full-suite log used to name the failing check and nothing else, so an
# agent holding eleven FAIL lines could not tell which `SELFTEST_CHUNK=<n>` to
# re-run without first reading the chunk-boundary machinery below (CHUNK_BOUNDS,
# chunk_holding). Measured mid-TOOL-386: a session ran the WHOLE suite twice --
# minutes each, 14-chunk reassembly -- to observe one fixture defect a
# seconds-long chunk run isolates. So every red now says where it lives.
#
# Three variables, all of them cheap:
#
#   CURRENT_SECTION        the chapter heading a check sits under, recorded by
#                          `section` -- one assignment per section, not per check.
#   CHUNK_MANIFEST_READY   0 until CHUNK_BOUNDS exists. The prelude asserts
#                          things ABOVE that point (the sandbox-rewrite pair at
#                          ~line 951 calls expect_eq, hence fail), and under
#                          `set -u` a locator that read the array before it was
#                          built would die instead of reporting the failure it
#                          was called for.
#   FAILED_CHUNKS          the chunks a SEQUENTIAL run found red, in order, so
#                          the `--jobs 1` report can name them too. The parallel
#                          dispatcher does not use this (it reads each worker's
#                          own counts file, which is authoritative even for a
#                          worker that died mid-chunk).
CURRENT_SECTION=""
CHUNK_MANIFEST_READY=0
FAILED_CHUNKS=""

# Note the calls below spell it `run "done"`: unquoted, `done` reads as the
# loop keyword and shellcheck flags it (SC1010). Quoting is the documented fix.
run() { # run <args...>   -- captures merged output in OUT, exit code in STATUS
  # shellcheck disable=SC2046
  OUT="$(env $(stub_env) "$TASK" "$@" 2>&1)"
  STATUS=$?
}

# As `run`, for the two `--wait` cases that need a neighbour's breakage to clear
# WHILE the command is running (TOOL-107). The fixer is driven by the command's
# own transcript rather than by a clock: it makes the tree green as soon as
# `done` has printed the `waiting` line that proves attempt 1 failed, which
# happens inside the poll sleep before attempt 2 reads a single file. So there
# is no margin to tune and no window in which a gate and `write_crate` touch
# lib.rs at once -- and the case costs one poll instead of five seconds.
#
# If `done` exits without ever waiting, the fixer stops with it and the tree
# goes green anyway: the assertions that follow then fail loudly, which is the
# correct outcome for a `--wait` that did not wait.
run_waited() { # run_waited <args...>  -- as run, with a fixer that clears on cue
  local log="$SANDBOX/wait-fixer.log" pid fixer
  : > "$log"
  # shellcheck disable=SC2046
  env $(stub_env) "$TASK" "$@" > "$log" 2>&1 &
  pid=$!
  (
    while kill -0 "$pid" 2>/dev/null; do
      grep -q '^  waiting ' "$log" 2>/dev/null && break
      sleep 0.02
    done
    write_crate green
  ) &
  fixer=$!
  wait "$pid"; STATUS=$?
  wait "$fixer" 2>/dev/null || true
  OUT="$(cat "$log")"
}

# As `run`, with AURORA_AGENT controlled explicitly. `-` unsets it.
#
# The session checks (D33) read AURORA_AGENT, so leaving it to whatever the
# invoking agent happens to have exported would make them pass or fail depending
# on who ran the suite -- and the agent most likely to run it is the one with it
# set.
run_as() { # run_as <agent|-> <args...>
  local agent="$1"; shift
  if [[ "$agent" == "-" ]]; then
    # shellcheck disable=SC2046
    OUT="$(env -u AURORA_AGENT $(stub_env) "$TASK" "$@" 2>&1)"
  else
    # shellcheck disable=SC2046
    OUT="$(env AURORA_AGENT="$agent" $(stub_env) "$TASK" "$@" 2>&1)"
  fi
  STATUS=$?
}

# `session`'s STDOUT alone. Separate from run_as on purpose: the minted value is
# meant to be captured with $(...), so anything that reaches stdout beside it is
# a defect, and a merged capture could not see that.
session_value() { # session_value <agent|-> [stem]
  local agent="$1"; shift
  if [[ "$agent" == "-" ]]; then
    env -u AURORA_AGENT "$TASK" session "$@" 2>/dev/null
  else
    env AURORA_AGENT="$agent" "$TASK" session "$@" 2>/dev/null
  fi
}

expect_eq() { # expect_eq <got> <want> <description>
  if [[ "$1" == "$2" ]]; then
    pass "$3"
  else
    OUT="$1"; STATUS=0
    fail "$3 (wanted: $2)"
  fi
}

expect_ne() { # expect_ne <got> <not-want> <description>
  if [[ "$1" != "$2" ]]; then
    pass "$3"
  else
    OUT="$1"; STATUS=0
    fail "$3 (both were: $2)"
  fi
}

pass() {
  CHECKS=$((CHECKS + 1))
  printf '  ok    %s\n' "$1"
}

# Which chunk the check now failing belongs to, 0 when it cannot be known.
#
# A worker is told its number; a sequential run derives it from the section
# anchor, by ANCHOR rather than by number for TOOL-109's reason -- the same
# reason `chunk_prologue` names its chapters that way. The derivation is one
# awk pass over this file, paid ONLY on a red check and memoised on the section,
# so a chapter going red in twenty checks scans once. A one-entry memo, not an
# associative array: bash 3.2 (macOS) is the portability floor and has none.
fail_chunk() { # fail_chunk  -> chunk number, or 0
  if [[ -n "${SELFTEST_CHUNK:-}" ]]; then
    printf '%s' "$SELFTEST_CHUNK"
    return 0
  fi
  if [[ "${CHUNK_MANIFEST_READY:-0}" -ne 1 || -z "$CURRENT_SECTION" ]]; then
    printf '0'
    return 0
  fi
  if [[ "$CURRENT_SECTION" != "${FAIL_CHUNK_CACHE_KEY:-}" ]]; then
    FAIL_CHUNK_CACHE_KEY="$CURRENT_SECTION"
    FAIL_CHUNK_CACHE_N="$(chunk_holding "section \"$CURRENT_SECTION")"
  fi
  printf '%s' "$FAIL_CHUNK_CACHE_N"
}

# The locator line under a FAIL, printed only when it has something to say.
# Above the manifest with no section recorded it prints NOTHING, which keeps the
# prelude's own output exactly as it was.
fail_locate() { # fail_locate
  local n
  n="$(fail_chunk)"
  if [[ "$n" != "0" ]]; then
    if [[ -n "$CURRENT_SECTION" ]]; then
      printf '        chunk %s of %s -- section "%s"\n' \
        "$n" "${CHUNK_COUNT:-?}" "$CURRENT_SECTION"
    else
      printf '        chunk %s of %s\n' "$n" "${CHUNK_COUNT:-?}"
    fi
    case " $FAILED_CHUNKS " in
      *" $n "*) ;;
      *) FAILED_CHUNKS="$FAILED_CHUNKS $n" ;;
    esac
  elif [[ -n "$CURRENT_SECTION" ]]; then
    printf '        section "%s" (chunk not resolved from the anchor)\n' \
      "$CURRENT_SECTION"
  fi
}

fail() {
  CHECKS=$((CHECKS + 1))
  FAILURES=$((FAILURES + 1))
  printf '  FAIL  %s\n' "$1"
  fail_locate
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

# These four match a captured OUT that can run to many tens of KiB (a refusal
# dump plus a long blame_context list under a busy parallel board). `grep -q`
# exits at its first match and closes the pipe; with OUT past the ~64 KiB pipe
# buffer the still-writing `printf` then dies of SIGPIPE, and this suite's own
# `set -o pipefail` reads that as grep failing -- reddening a check whose needle
# IS present. That is TOOL-54's exact shape, surfacing here as a
# parallel-only flake (OUT is biggest when the most is going on). `grep -c`
# consumes ALL of stdin before answering, so the pipe never closes early and the
# exit status is the match, not a signal. Semantics are identical -- empty OUT,
# needle absent, needle present, and fixed-string vs ERE all behave the same.
expect_out() { # expect_out <fixed-string> <description>
  if [[ "$(printf '%s\n' "$OUT" | grep -cF -- "$1")" -gt 0 ]]; then
    pass "$2"
  else
    fail "$2 (missing: $1)"
  fi
}

expect_out_re() { # expect_out_re <ERE> <description>
  if [[ "$(printf '%s\n' "$OUT" | grep -cE -- "$1")" -gt 0 ]]; then
    pass "$2"
  else
    fail "$2 (no line matching: $1)"
  fi
}

expect_no_out() { # expect_no_out <fixed-string> <description>
  if [[ "$(printf '%s\n' "$OUT" | grep -cF -- "$1")" -gt 0 ]]; then
    fail "$2 (unexpectedly present: $1)"
  else
    pass "$2"
  fi
}

expect_no_out_re() { # expect_no_out_re <ERE> <description>
  if [[ "$(printf '%s\n' "$OUT" | grep -cE -- "$1")" -gt 0 ]]; then
    fail "$2 (a line matches: $1)"
  else
    pass "$2"
  fi
}

# ORDER, which no substring test can assert: TOOL-74 moved the ~2 s citations
# leg ahead of the minute-long cargo legs because every red gate the D77
# telemetry had recorded was that leg, each paid for after the build. "Ran
# first" is a claim about position, so the assertion has to be one too --
# otherwise a later edit could put the leg back at the bottom and every
# existing citations check would stay green.
out_line_no() { # out_line_no <ERE> -> first matching line number in OUT, 0 if none
  local n
  n="$(printf '%s\n' "$OUT" | grep -nE -- "$1" | head -n 1 | cut -d: -f1)" || n=""
  printf '%s' "${n:-0}"
}

expect_out_before() { # expect_out_before <ERE-first> <ERE-second> <description>
  local a b
  a="$(out_line_no "$1")"
  b="$(out_line_no "$2")"
  if [[ "$a" -gt 0 && "$b" -gt 0 && "$a" -lt "$b" ]]; then
    pass "$3"
  else
    fail "$3 (line $a for '$1', line $b for '$2'; 0 means absent)"
  fi
}

expect_file() { # expect_file <path> <description>
  if [[ -e "$1" ]]; then pass "$2"; else fail "$2 (missing: $1)"; fi
}

expect_no_file() { # expect_no_file <path> <description>
  if [[ -e "$1" ]]; then fail "$2 (unexpectedly exists: $1)"; else pass "$2"; fi
}

# The board-shaped pair of expect_file/expect_no_file (D73): a claim's
# existence IS its ref's existence, asserted against the remote itself.
expect_claim() { # expect_claim <box> <id> <description>
  if board_has_ref "$1" "claims/$2"; then pass "$3"; else fail "$3 (no refs/aurora/claims/$2 on the board)"; fi
}

expect_no_claim() { # expect_no_claim <box> <id> <description>
  if board_has_ref "$1" "claims/$2"; then fail "$3 (refs/aurora/claims/$2 unexpectedly on the board)"; else pass "$3"; fi
}

# The heading is RECORDED as well as printed (TOOL-393): it is what a red check
# names itself by, and what the sequential run derives its chunk number from.
# A section spanning two physical lines (`section "first` + `echo "second"`)
# records its first line, which is the same text `chunk_label` reads and the
# same one `chunk_holding` anchors on.
section() { CURRENT_SECTION="$1"; printf '\n%s\n' "$1"; }

# Deferred prelude assertions. The sandbox-rewrite checks above the board
# section run BEFORE expect_eq exists (the prelude is straight-line code and
# the assertion functions are defined only here), so calling expect_eq there
# was 'command not found' on every chunk worker -- an exit no counter sees,
# which made the suite's two isolation guarantees silently inert (measured on
# macOS, TOOL-174: 'expect_eq: command not found' beside every chunk).
#
# The values are captured where the rewrite happens and asserted here, where
# pass/fail exist -- but only in the SEQUENTIAL run and the DISPATCHER: a
# chunk worker re-runs this whole prelude, and a counted assertion per worker
# would inflate the parallel total by 2 x chunks against the --jobs 1
# reference, which must agree check for check. A worker whose rewrite failed
# is not safe to run at all (its gate cache is the REAL one), so there the
# same condition is a hard prelude stop: the dispatcher reports the chunk as
# 'ended without writing its result', which is loud and counted.
if [[ -z "${SELFTEST_CHUNK:-}" ]]; then
  expect_eq "$GATE_CACHE_REWRITE" "6" \
    "the sandbox copy differs by the two delays AND the cache-home rewrite, nothing else"
  expect_eq "$GATE_CACHE_HOME_COUNT" "1" \
    "and its cache home is INSIDE the sandbox, so a suite entry can never skip a real gate"
elif [[ "$GATE_CACHE_REWRITE" != "6" || "$GATE_CACHE_HOME_COUNT" != "1" ]]; then
  echo "chunk worker $SELFTEST_CHUNK: sandbox rewrite wrong" \
    "(diff lines: $GATE_CACHE_REWRITE, cache-home hits: $GATE_CACHE_HOME_COUNT);" \
    "refusing to run against the real gate cache" >&2
  exit 1
fi

# ---- the prelude-expect_ guard (TOOL-258) ---------------------------------
#
# The expect_* assertion helpers are shell functions, defined at lines ~796-1049
# of this file. The prelude above them is straight-line code, so an expect_*
# call placed there is 'command not found' -- an exit no pass/fail counter
# sees, which makes the check silently inert (TOOL-174 found two such, the
# sandbox-rewrite assertions now deferred above; one was unpassable by
# construction). This guard greps the file for exactly that shape and refuses
# it, in the same style as --lint-chunks' parse check: one grep over $SELF,
# any hit naming its line.
#
# The prelude boundary is the first expect_* DEFINITION, discovered at runtime
# rather than hardcoded -- a helper added above the current first one moves
# the boundary with it, and renumbering the file cannot silently re-point the
# guard at the wrong line. BASH_SOURCE, not the SELF the chunks section
# defines further down: this guard runs above that definition.
#
# What counts as a call: a line whose first non-whitespace token is an
# expect_* word, excluding the definitions themselves (`name() {`). Comment
# lines are stripped first, so prose like this comment never matches; a call
# commented out is not a call.
_prelude_boundary="$(grep -nE '^[[:space:]]*expect_[a-z_]+\(\)' "${BASH_SOURCE[0]}" | head -1 | cut -d: -f1)"
_prelude_bad="$(
  sed 's/#.*$//' "${BASH_SOURCE[0]}" \
    | grep -nE '^[[:space:]]*expect_[a-z_]+[[:space:]]' \
    | grep -vE '^[0-9]+:[[:space:]]*expect_[a-z_]+\(\)' \
    | awk -F: -v bound="$_prelude_boundary" '$1 < bound'
)"
if [[ -n "$_prelude_bad" ]]; then
  printf 'FAIL  prelude expect_* call(s) above the helper definitions (line %s):\n' \
    "$_prelude_boundary" >&2
  printf '%s\n' "$_prelude_bad" | sed 's/^/        /' >&2
  printf '%s\n' \
    "        an expect_* there is 'command not found' with NO counter increment" \
    "        (TOOL-174) -- defer the assertion below the definitions instead" >&2
  exit 1
fi
unset _prelude_boundary _prelude_bad

# ---- the awk local-list leg (TOOL-398) ------------------------------------
#
# awk's ONLY scoping mechanism is the parameter list: a loop index or split
# target a function does not declare there is a global it shares with its
# caller. Measured 2026-08-17: `iskind()` in task.sh omitted its loop index
# `i`, its inner `for (i = 1; ...)` reset the caller's END-loop counter, and
# `status` printed one row forever -- 30,358 duplicate lines, ~443 MB, the
# downstream `sort`/`cut` wedged on a pipe that never closed. Nothing warns:
# the program is valid awk and simply does not stop.
#
# The SCANNER for that shape is task.sh's own `awk_locals_scan` (TOOL-389);
# the chapter further down is where its behaviour is asserted, fixture by
# fixture. This is the LEG (TOOL-398): that scanner run over BOTH coordination
# scripts, here in the prelude, so the suite refuses before it runs a single
# command.
#
# The placement is the whole point, not tidiness. The bug class WEDGES, and
# most chunks of this suite call `status` -- so a counted check inside a chunk
# would be unreachable in exactly the run it exists for, and what the reader
# would get instead is AGENTS.md's own description of the incident: the turn
# burned "to the harness timeout with nothing captured". A prelude refusal
# costs ~15 ms (measured, both files) and names the function.
#
# Deliberately-undeclared awk text DOES live in this file: the guard's own red
# fixtures, written into `.awk` files by heredoc. Each such function declares
# itself with `# awk-locals: fixture` on its header line, and the leg drops
# exactly those header lines from the copy it scans -- line-scoped, so the
# exemption covers the one function it sits on. The fixture FILES are still
# scanned raw by the chapter below, which is what keeps the guard's own red
# cases red: the marker is read by this leg, never by the scanner.
AWK_LEG_DIR="$SANDBOX/awk-leg"

# task.sh's guard functions, extracted and sourced. ONE copy of the range rule
# (the chapter below calls this too, against its own copy of the script): the
# program text is a heredoc full of bare `}` lines, so a `,/^}/` sed range ends
# mid-heredoc -- measured as a 67-line extraction that died `unexpected end of
# file`. The range therefore runs from the `awk_locals_scan_program` header to
# the line before the next top-level definition. Answers 1 -- never dies --
# when the script under test is too old to carry the guard at all, because the
# suite accepts any task.sh path.
awk_locals_guard_load() { # awk_locals_guard_load <task.sh> <dest.sh>
  local src="$1" dest="$2" range
  [[ -f "$src" ]] || return 1
  range="$(awk '/^awk_locals_scan_program\(\){?/{s=NR} /^deps_of\(\)/{print s","NR-1; exit}' "$src")"
  [[ "$range" =~ ^[0-9]+,[0-9]+$ ]] || return 1
  sed -n "${range}p" "$src" > "$dest" || return 1
  bash -n "$dest" 2>/dev/null || return 1
  # shellcheck disable=SC1090  # the file is written two lines up
  source "$dest"
  [[ "$(type -t awk_locals_scan)" == "function" ]] || return 1
  return 0
}

# The leg's scan of one or more files: the guard, minus the functions that
# declare themselves fixtures. Findings are the OUTPUT (one OFFENDER line
# each), named against the REAL file rather than the stripped copy actually
# read; empty output is clean. A status is deliberately not the signal -- the
# scan runs per file through a pipe, and callers here test the text.
awk_locals_leg_scan() { # awk_locals_leg_scan <file>...
  local f staged
  mkdir -p "$AWK_LEG_DIR" || return 0
  for f in "$@"; do
    [[ -f "$f" ]] || continue
    staged="$AWK_LEG_DIR/$(basename "$f").scan"
    sed '/^[[:space:]]*function[[:space:]].*#[[:space:]]*awk-locals:[[:space:]]*fixture/d' \
      "$f" > "$staged" || continue
    awk_locals_scan "$staged" 2>&1 | sed "s|^OFFENDER $staged:|OFFENDER $f:|"
  done
  return 0
}

if awk_locals_guard_load "$SCRIPT_UNDER_TEST" "$SANDBOX/awk-guard-fns.sh"; then
  _awk_leg_bad="$(awk_locals_leg_scan "$SCRIPT_UNDER_TEST" "${BASH_SOURCE[0]}")"
  if [[ -n "$_awk_leg_bad" ]]; then
    printf 'FAIL  awk local-list discipline -- the 2026-08-17 wedge shape:\n' >&2
    printf '%s\n' "$_awk_leg_bad" | sed 's/^/        /' >&2
    printf '%s\n' \
      "        awk has no local scope but the parameter list, so an undeclared" \
      "        loop index or split target is SHARED with the caller -- which is" \
      "        how \`status\` came to print one row forever (443 MB, wedged sort)." \
      "        Add the name to that function's local list; or, for awk text that" \
      "        is undeclared ON PURPOSE, put '# awk-locals: fixture' on its" \
      "        header line, the way this file's own red fixtures do." >&2
    exit 1
  fi
  unset _awk_leg_bad
else
  # A leg that cannot run has not passed. The suite takes any task.sh path
  # (that is how it is verified against a broken copy), and one without the
  # guard is not a failure -- it is a leg with nothing to run, said once.
  echo "note: no awk_locals_scan in $SCRIPT_UNDER_TEST -- the awk local-list leg did not run" >&2
fi

# ----------------------------------------------------------------- commit box
#
# TOOL-55 (promotes IDEA-163, absorbs IDEA-157, mechanizes D59): the finishing
# commit is a command, not a recipe. fe095c8 published another agent's
# half-written file at HEAD eight minutes after a compliant `done`, so the
# check has to live where the pathspec is built.
#
# A THIRD box, and a git repository this time: every case below is about what
# git ends up holding, which the other two fixtures cannot express. Identity
# comes from GIT_* environment variables rather than `git config` so the box
# needs no writable global config and inherits none of the runner's.
#
# The BOX ITSELF lives up here, in the prelude, rather than at the top of the
# chapter that first uses it (TOOL-109). Five chunks share it now, and a chunk
# is `eval`ed on its own in a sandbox of its own: what an earlier chunk built,
# `chunk_prologue` has to be able to rebuild. Construction is therefore a
# FUNCTION, and the helpers that read the box are defined beside it -- the
# `COMMITBOX: unbound variable` that killed the first attempt at this boundary
# during TOOL-107 was exactly this code being unreachable from the chunk that
# needed it.

COMMITBOX="$SANDBOX/commitbox"
WORKBASE="$SANDBOX/aurora-work"

# The box's git environment, in one place. Global config is pointed at
# /dev/null and system config is off, so the runner's own ~/.gitconfig --
# commit signing, hooks, a default branch name, an autocrlf setting -- cannot
# decide whether these cases pass. The identity has to come from somewhere
# once global config is gone, so it comes from here rather than from
# `git config`, which writes a file this suite would then own.
#
# NOT a HOME redirect, any more: the workspace/land cases below run the real
# done gate inside worktrees of this box, and rustup resolves its toolchain
# through $HOME -- redirecting it made every cargo leg fail with "could not
# choose a version of cargo to run" (measured). GIT_CONFIG_GLOBAL gives the
# same git isolation without starving rustup.
cenv() { # cenv <command...>
  # shellcheck disable=SC2046
  env -u AURORA_AGENT GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
    GIT_AUTHOR_NAME=selftest GIT_AUTHOR_EMAIL=selftest@example.invalid \
    GIT_COMMITTER_NAME=selftest GIT_COMMITTER_EMAIL=selftest@example.invalid \
    $(stub_env) "$@"
}

# `git -C`, so no case depends on the shell's working directory.
cgit() { cenv git -C "$COMMITBOX" "$@"; }

# task.sh in the commit box, under that same environment: the `commit` path
# shells out to `git commit`, and AURORA_AGENT is stripped for IDEA-101's
# reason -- the agent most likely to run this suite is the one with it set.
cbox() { # cbox <args...>
  OUT="$(cenv "$COMMITBOX/scripts/task.sh" "$@" 2>&1)"
  STATUS=$?
}

# task.sh from INSIDE a workspace tree: same environment as cbox, different
# checkout. $1 is the workspace path.
wbox() { # wbox <workspace-path> <args...>
  local wp="$1"; shift
  OUT="$(cenv "$wp/scripts/task.sh" "$@" 2>&1)"
  STATUS=$?
}

# `workspace <id>` prints the PATH as its only stdout line, with the notes on
# stderr -- which is its contract, and cbox's merged capture would interleave
# them. This variant keeps the streams apart: WS_PATH from stdout, OUT still
# carrying both for the message assertions.
wsp() { # wsp <args...> -> WS_PATH, OUT, STATUS
  local of ef
  of="$(mktemp "${TMPDIR:-/tmp}/aurora-selftest-out.XXXXXX")"
  ef="$(mktemp "${TMPDIR:-/tmp}/aurora-selftest-err.XXXXXX")"
  cenv "$COMMITBOX/scripts/task.sh" "$@" >"$of" 2>"$ef"
  STATUS=$?
  WS_PATH="$(head -1 "$of")"
  OUT="$(cat "$of" "$ef")"
  rm -f "$of" "$ef"
}

# The board's single branch tip (the integration line's remote copy).
btip() {
  cgit ls-remote board 'refs/heads/*' 2>/dev/null | head -1 | awk '{print $1}'
}

# What the tip commit touched, one path per line.
tip_files() { cgit show --name-only --format= HEAD; }

expect_in_tip() { # expect_in_tip <path> <description>
  if tip_files | grep -qx -- "$1"; then pass "$2"; else
    OUT="$(tip_files)"; STATUS=0; fail "$2 (not in the tip commit: $1)"
  fi
}

expect_not_in_tip() { # expect_not_in_tip <path> <description>
  if tip_files | grep -qx -- "$1"; then
    OUT="$(tip_files)"; STATUS=0; fail "$2 (unexpectedly in the tip commit: $1)"
  else pass "$2"; fi
}

# Build the box: its tree, its repository, its board remote. Idempotent, so a
# chunk that calls it after `chunk_prologue` already has is a no-op rather than
# a second fixture on top of the first.
install_commitbox() {
  [[ "$GIT_READY" -eq 1 ]] || return 0
  [[ -d "$COMMITBOX/.git" ]] && return 0

mkdir -p "$COMMITBOX/scripts" "$COMMITBOX/.aurora/done" "$COMMITBOX/crate/src"
cp "$SCRIPT_UNDER_TEST" "$COMMITBOX/scripts/task.sh"
chmod +x "$COMMITBOX/scripts/task.sh"

# One row per case, and two DELIBERATE overlaps (D shares A's file, E shares
# B's) so a live foreign claim can be held over a file the finishing row also
# owns -- which is the whole of D59 in one fixture.
write_task_rows "$COMMITBOX/.aurora" \
  'A|-|crate/src/a.rs|Alpha, the green path'\
  'B|-|crate/src/b.rs|Beta, whose file a live claim also holds'\
  'C|-|crate/src/c.rs|Gamma, finished by another stem'\
  'D|-|crate/src/a.rs|Delta shares Alpha file on purpose'\
  'E|-|crate/src/b.rs|Epsilon shares Beta file on purpose'\
  'F|-|crate/src/f.rs|Phi, finished by its own owner'\
  'N|-|crate/src/new.rs|Nu owns a file that does not exist yet'\
  'S|-|.aurora/waivers|Sigma owns a SHARED doc on purpose'\
  'Z|-|crate/src/z.rs|Zeta, never edited'\
  'DIR|-|crate/src/dir|Delta-dir owns a DIRECTORY git has never seen'\
  'DL|-|crate/src/dir/leaf.rs|Delta-leaf holds one file inside DIR on purpose (TOOL-63)'\
  'DH|-|crate/src/dh|Delta-held owns a directory whose only change is held'\
  'DHL|-|crate/src/dh/held.rs|Delta-held-leaf holds the only changed file inside DH on purpose'\
  'U|-|crate/src/unreadable|Upsilon owns a directory whose new file cannot be added'\
  'P|-|crate/src/p.rs|Pi, whose write-up breaks a PLAN.md anchor'\
  'BR|-|crate/src/br.rs|Rho, whose whole output is a PLAN.d brief (D71)'

for f in a b c f p z; do printf 'original %s\n' "$f" > "$COMMITBOX/crate/src/$f.rs"; done
printf '# plan\n' > "$COMMITBOX/PLAN.md"
printf '# sessions -- FROZEN (D68)\n' > "$COMMITBOX/SESSIONS.md"
printf '# waivers\n' > "$COMMITBOX/.aurora/waivers"
write_idea_rows "$COMMITBOX/.aurora" 'IDEA-1|open|tester|an idea|-'
# NO `.cargo/` entry here, deliberately: `workspace` writes its generated
# .cargo/ as SELF-ignoring (a `*` .gitignore inside it), because a workspace's
# checkout carries the BASE tip's .gitignore, which may predate the tracked
# entry. Leaving it out of this fixture is what makes the isolation case below
# prove the self-ignore actually works -- with it here, the case would pass
# for the wrong reason. `.citations-fail` is the fixture checker's switch:
# ignored so that flipping it between cases is not itself a tree change a
# whole-tree commit picks up.
printf '%s\n' '.aurora/session/' 'board.git/' 'target/' '.citations-fail' \
  > "$COMMITBOX/.gitignore"
# The REAL .gitattributes, taken from beside the script under test for
# SCRIPT_UNDER_TEST's reason: the union-merge case below asserts what the
# repo's own file does at a land, not what a copy of it in this suite would.
# Absent (an older checkout, a bare script under test), the case skips itself.
ATTRS_UNDER_TEST="$(dirname "$SCRIPT_UNDER_TEST")/../.gitattributes"
if [[ -f "$ATTRS_UNDER_TEST" ]]; then
  cp "$ATTRS_UNDER_TEST" "$COMMITBOX/.gitattributes"
fi

# A REAL green crate, unlike the loose .rs fixtures beside it (none of which
# lib.rs declares, so cargo never reads them): the workspace/land cases below
# run the actual done gate and land's REGATE inside worktrees of this box,
# and both shell out to cargo. Kept dependency-free for the same reason the
# main fixture crate is.
cat > "$COMMITBOX/crate/Cargo.toml" <<'EOF'
[package]
name = "commitbox-fixture"
version = "0.0.0"
edition = "2021"
publish = false
EOF
# ...and the workspace root that makes it reachable the way the real repo's is
# (SETUP-3): every cargo leg of `done` runs against `$ROOT/Cargo.toml
# --workspace`, and a worktree of this box with no root manifest would fail the
# tests leg before any of these cases got to say anything.
cat > "$COMMITBOX/Cargo.toml" <<'EOF'
[workspace]
resolver = "2"
members = ["crate"]
EOF
cat > "$COMMITBOX/crate/src/lib.rs" <<'EOF'
//! Fixture crate for the commit/workspace/land selftest cases.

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

# A stand-in for scripts/check_citations.sh, because `commit` re-runs that leg
# whenever PLAN.md is in the pathspec (TOOL-58). The real checker needs a real
# PLAN.md full of real anchors; what these cases assert is what `commit` does
# with a RED result, so the fixture is a switch: red while `.citations-fail`
# exists, green otherwise. Tracked with the other fixtures so the green path is
# the default for every case in this box.
cat > "$COMMITBOX/scripts/check_citations.sh" <<'EOF'
#!/usr/bin/env bash
# Fixture for scripts/task_selftest.sh -- not the real citation checker.
set -uo pipefail
box="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ -f "$box/.citations-fail" ]]; then
  echo "PLAN.md:12  FINDING  anchor: crate/src/p.rs#fn gone -- no such literal"
  exit 1
fi
echo "citation check: 0 findings"
EOF
chmod +x "$COMMITBOX/scripts/check_citations.sh"

cgit init -q . >/dev/null 2>&1
cgit add -A >/dev/null 2>&1
cgit commit -qm "fixtures" >/dev/null 2>&1
# The box's own board (D73): `commit` reads live claims for the D59 held-path
# drop, and the neighbour claims these cases hold are refs now.
git init --quiet --bare "$COMMITBOX/board.git"
cgit remote add board "$COMMITBOX/board.git"
return 0
}

# The one thing the COMMIT chapter leaves behind that the chapters after it
# read: the row BR's brief, tracked, under the box's own PLAN.d directory. The
# commit chapter's brief-only case creates it (D71), and the union-merge case
# two chapters later appends to it from two workspaces at once -- which needs
# it to exist in their checkouts. Re-established here, and here only, because a
# chunk that starts at the workspaces chapter never ran the case that wrote it.
install_commitbox_brief() {
  [[ "$GIT_READY" -eq 1 ]] || return 0
  [[ -f "$COMMITBOX/PLAN.d/BR.md" ]] && return 0
  mkdir -p "$COMMITBOX/PLAN.d"
  printf '### BR -- a brief with an anchor\n' > "$COMMITBOX/PLAN.d/BR.md"
  cgit add -A >/dev/null 2>&1
  cgit commit -qm "BR: brief shipped" >/dev/null 2>&1
  return 0
}

# The soak chapter opens by CLEARING the telemetry every chapter above it
# accumulated, and asserts the clear reported a count -- which is the success
# side of the confirmation guard, and the only place that side is proved. Run
# as a chunk of its own there is nothing on the board to clear and the command
# correctly says so instead, so the prologue puts events back. Blobs, not gate
# runs: what the case reads is the COUNT, and the soak's own assertions further
# down read only the events its ten agents write after the clear.
seed_commitbox_events() {
  [[ "$GIT_READY" -eq 1 ]] || return 0
  local n
  for n in 1 2 3; do
    seed_ref "$COMMITBOX" "stats/done/prologue-$n" \
      "kind: done" "task: PRO$n" "result: green" "leg: -"
  done
  return 0
}

# The reclamation chapter's box, built whole by `chunk_prologue` when the
# chapter runs as a chunk of its own (TOOL-110). The cases there assert what
# `workspace remove` and `workspace sweep` DO to trees in every keep-state at
# once, so the states themselves are the fixture a prologue may build (rule 2)
# -- five workspaces with their claims, lands and dirt, at the tip their own
# WIP lands leave. It doubles the chapter's opening list of what is on the
# floor: a reader should not have to hold two manifests. Sequential runs never
# call it (the two chapters above leave exactly these states), so its guards
# are never tripped there; they are what keeps a worker idempotent on a
# re-exec, and the path assignments are NOT guarded -- every case in the
# chapter needs them set.
install_commitbox_reclaim() { # install_commitbox_reclaim
  [[ "$GIT_READY" -eq 1 ]] || return 0

  # DL: landed FINISHED, claim released at its land, tree clean -- the
  # remove-success case's tree (it is the one tree the cases consume).
  if [[ ! -d "$WORKBASE/DL" ]]; then
    wsp workspace DL corona.20260809-000000-aaa
    WS_DL="$WS_PATH"
    printf 'dl line\n' > "$WS_DL/crate/src/dl_new.rs"
    cbox claim DL corona.20260809-000000-aaa >/dev/null 2>&1
    wbox "$WS_DL" "done" DL corona.20260809-000000-aaa >/dev/null 2>&1 || true
    wbox "$WS_DL" commit DL corona.20260809-000000-aaa -m "dl shipped" \
      >/dev/null 2>&1
    wbox "$WS_DL" land DL corona.20260809-000000-aaa >/dev/null 2>&1
  else
    WS_DL="$WORKBASE/DL"
  fi

  # U: work in progress LANDED, its tree clean -- the chapter re-claims it
  # itself before the live-claim cases (the landing chapter's cleanup
  # releases the claim in a sequential run, and the cases cannot tell a
  # prologue-held claim from a leaked one).
  if [[ ! -d "$WORKBASE/U" ]]; then
    wsp workspace U corona.20260809-000000-aaa
    WS_U="$WS_PATH"
    printf 'U version\n' > "$WS_U/crate/src/f.rs"
    cbox claim U corona.20260809-000000-aaa >/dev/null 2>&1
    wbox "$WS_U" commit U corona.20260809-000000-aaa -m "u wip" >/dev/null 2>&1
    wbox "$WS_U" land U corona.20260809-000000-aaa >/dev/null 2>&1
    cbox release U corona.20260809-000000-aaa >/dev/null 2>&1
  else
    WS_U="$WORKBASE/U"
  fi

  # F: commits the integration line does not contain, landed nowhere -- the
  # unlanded refusal, the sweep's second keep-reason, and a workspace of
  # F's own for the done-in-a-workspace usage error. Its claim stays live
  # (a released-and-unlanded row is a state no real session leaves).
  if [[ ! -d "$WORKBASE/F" ]]; then
    wsp workspace F substorm.20260809-000000-sss
    WS_F="$WS_PATH"
    printf 'F version\n' > "$WS_F/crate/src/f.rs"
    cbox claim F substorm.20260809-000000-sss >/dev/null 2>&1
    wbox "$WS_F" commit F substorm.20260809-000000-sss -m "f wip" \
      >/dev/null 2>&1
  else
    WS_F="$WORKBASE/F"
  fi

  # DH: landed clean and claim-free, then DIRTIED -- the sweep's third
  # keep-reason, and the tree the closing sync reclaims once the dirt is
  # lifted. Done under the real gate: land's regate needs the workspace's
  # `done` event on the board to call its marker the finishing one.
  if [[ ! -d "$WORKBASE/DH" ]]; then
    wsp workspace DH keogram.20260809-000000-eee
    WS_DH="$WS_PATH"
    printf 'dh line\n' > "$WS_DH/crate/src/dh_new.rs"
    cbox claim DH keogram.20260809-000000-eee >/dev/null 2>&1
    wbox "$WS_DH" "done" DH keogram.20260809-000000-eee >/dev/null 2>&1 || true
    wbox "$WS_DH" commit DH keogram.20260809-000000-eee -m "dh shipped" \
      >/dev/null 2>&1
    wbox "$WS_DH" land DH keogram.20260809-000000-eee >/dev/null 2>&1
  else
    WS_DH="$WORKBASE/DH"
  fi
  [[ -e "$WS_DH/scratch.txt" ]] || printf 'dirt\n' > "$WS_DH/scratch.txt"

  return 0
}

# ------------------------------------------------------------------ the chunks
#
# The suite below is cut into CHUNKS, and by default they run at the same time
# (TOOL-107). `done` runs this file for every row that owns a shell script
# (task.sh's selftest leg) -- which is every row that touches the coordination
# tooling, the current head of the board -- so its wall time is paid again for
# every red, by the agent least able to afford the round trip. Measured on a
# twelve-core machine:
#
#   sequential (--jobs 1)   95.5s   the reference, and still what --jobs 1 runs
#   8 chunks  (TOOL-107)    35.6s   chunk 8 alone was 35s of it
#   11 chunks (TOOL-109)    24.1s   the commit-box chapter cut into five
#   13 chunks (TOOL-110)    ~21s    workspaces+landing cut into three
#
# TOOL-109 left the workspaces+landing chapter whole at 16.1s: its telemetry
# section read back the events every case above it produced, so a boundary
# inside it would have had to seed those events instead of earning them --
# which is the assertion, not the fixture. TOOL-110's answer was to move the
# assertions, not the events: each of the three chapters the stretch is now
# (workspaces, landing, reclamation) reads back at its own end exactly the
# events it produced itself, and the summary lines went to the soak, whose
# ten-agent floor is what makes them meaningful.
#
# A chunk is the text between two `# @chunk` marker lines, bounded by
# `# @body-start` and `# @summary`. A worker is this same file re-executed with
# SELFTEST_CHUNK set: it runs the whole prelude -- so it gets its OWN mktemp
# sandbox, its own board, its own fixture crate and its own cargo cache, which
# is what makes the chunks independent at all -- and then `eval`s just its own
# chunk. Nothing is skipped: every chunk of every run executes exactly the text
# it holds, and the transcripts are concatenated in file order, so what a reader
# sees is what the sequential pass printed.
#
# Three rules, all of them load-bearing:
#
#   1. A compound command may not span a marker. A chunk is `eval`ed alone, so
#      an `if` opened in one chunk and closed in another is a syntax error --
#      which is why the git guard around the commit chapters is a GIT_READY flag
#      now. `--jobs 1 --lint-chunks` asserts this for every chunk.
#   2. State an earlier chunk establishes must be re-established by
#      `chunk_prologue`, which is the honest list of what crosses a boundary.
#      Keep it FIXTURE, never assertion: a prologue may build the box a chapter
#      works in, and may not perform the act a case downstream is there to
#      prove. When re-establishing a boundary's state starts needing the second
#      kind, the boundary is in the wrong place -- say so and leave it uncut
#      (TOOL-109, which left the workspaces chapter whole for exactly that).
#   3. `--jobs 1` runs the file top to bottom, inline, exactly as it did before
#      any of this existed -- no eval, no workers, no reassembly. It is the
#      answer to "is the parallel result real?", and the two must agree check
#      for check.
SELF="${BASH_SOURCE[0]}"

CHUNK_BOUNDS=()
while read -r _cb; do CHUNK_BOUNDS+=("$_cb"); done < <(
  grep -nE '^# @(body-start|chunk|summary)$' "$SELF" | cut -d: -f1
)
CHUNK_COUNT=$(( ${#CHUNK_BOUNDS[@]} - 1 ))
# From here down a red check can locate itself (TOOL-393): the manifest exists,
# so `fail_chunk`'s sequential derivation has an array to read. Above this line
# it deliberately answers 0 rather than dying under `set -u`.
CHUNK_MANIFEST_READY=1
if [[ "$JOBS" -eq 0 ]]; then
  JOBS="$(nproc 2>/dev/null || echo 4)"
  [[ "$JOBS" -gt "$CHUNK_COUNT" ]] && JOBS="$CHUNK_COUNT"
fi

# ----------------------------------------------------- chunk progress (TOOL-392)
#
# A watching user (or an agent polling `kill -0`) cannot tell chunk 3-of-N
# from a wedge: the per-chunk times print only at the END, and the measured
# failure mode is AGENTS.md's own -- a wedged fixture "burns the turn to the
# harness timeout with nothing captured". So the suite reports its position
# from its OWN `# @chunk` manifest (never a second copy to drift), with one
# hard rule that the whole of TOOL-392 obeys:
#
#   A piped run -- the dispatcher's own capture mode, CI, `OUT=$(...)`,
#   `2>&1 | tail` -- emits NONE of these lines, byte-identical to before.
#
# The gate is one [[ -t 2 ]] per emission point, hoisted, never per check.
# AURORA_PROGRESS=1 forces the lines on (the test seam the pins below use,
# and the CI-wedge debugging tool); =0 forces them off.
selftest_progress() { # selftest_progress  -> 0 when a progress byte may be emitted
  case "${AURORA_PROGRESS:-auto}" in
    1|on|yes|true|force) return 0 ;;
    0|off|no|false)      return 1 ;;
  esac
  [[ -t 2 ]]
}

# The first section header of chunk <n>, read out of the chunk's own text so
# the label can never drift from what the chunk runs. A section spanning two
# physical lines (`section "first` + `echo "second"`) yields its first line,
# which names the chapter just as well. Empty when the chunk opens with prose
# instead of a section -- the caller prints the number alone then, which
# still names the suspect in a stall.
chunk_label() { # chunk_label <n>
  chunk_text "$1" | grep -m1 '^section "' | cut -d'"' -f2
}

# The red chunks, named, for the TAIL of a failing log -- where an agent reading
# a minutes-long transcript looks first (TOOL-393). Its own function for two
# reasons: the dispatcher and the sequential report both need it, and a format
# in a function can be pinned with synthetic numbers instead of by forcing a
# real chunk red.
chunk_fail_summary() { # chunk_fail_summary <n>...  -> "3 (lint ...), 9 (land ...)"
  local n out=""
  for n in "$@"; do
    [[ "$n" == "0" ]] && continue
    out="$out, $n ($(chunk_label "$n"))"
  done
  printf '%s' "${out#, }"
}

# The next command to type, printed beside that list. The whole point of the
# row: an agent reading a red log should not have to derive this.
chunk_rerun_hint() { # chunk_rerun_hint <n>
  printf 'debug ONE chunk first (seconds, not the whole suite):\n'
  printf '  SELFTEST_CHUNK=%s SELFTEST_COUNTS=/tmp/selftest.counts bash %s\n' \
    "$1" "$SELF"
}

# Dispatcher-side status. The workers append one word per event to
# $CHUNK_DIR/progress (writes of <PIPE_BUF bytes are atomic); this reads the
# file without locks. All of it exists only behind selftest_progress.
_selftest_running() { # _selftest_running  -> "1,3,7" (chunks started, not finished)
  local pf="$1" line started="" done_set="" s d
  [[ -r "$pf" ]] || return 0
  while read -r line; do
    case "$line" in
      start\ *) started="$started ${line#start }" ;;
      done\ *)  done_set="$done_set ${line#done }" ;;
    esac
  done < "$pf"
  local out=""
  for s in $started; do
    local still=1
    for d in $done_set; do
      [[ "$s" == "$d" ]] && still=0
    done
    [[ "$still" -eq 1 ]] && out="$out,$s"
  done
  echo "${out#,}"
}

selftest_progress_snapshot() { # selftest_progress_snapshot <progress-file>
  local pf="$1" started=0 finished=0 line
  [[ -r "$pf" ]] || return 0
  while read -r line; do
    case "$line" in
      start\ *) started=$(( started + 1 )) ;;
      done\ *)  finished=$(( finished + 1 )) ;;
    esac
  done < "$pf"
  echo "finished $finished of $CHUNK_COUNT, started $started, running: $(_selftest_running "$pf")"
}

# The tail's per-event printer, a FUNCTION rather than inline awk because the
# labels come from chunk_label (bash) -- awk cannot call it. The tail subshell
# pipes the event file into this; each event answers one stderr line.
selftest_progress_print_event() { # ... <event> <n> <progress-file>
  local ev="$1" pn="$2" pf="$3"
  case "$ev" in
    start)
      printf '[selftest] chunk %s of %d started: %s\n' \
        "$pn" "$CHUNK_COUNT" "$(chunk_label "$pn")" >&2
      ;;
    done)
      printf '[selftest] chunk %s of %d finished (%s)\n' \
        "$pn" "$CHUNK_COUNT" "$(selftest_progress_snapshot "$pf")" >&2
      ;;
  esac
}

# Read the events appended since the last call and print each. One pass over
# one small file per call, from the dispatcher's own wait loops only; piped,
# it is never called (PROGRESS_SEEN is unset and the gate at the top answers
# before the file is even named).
selftest_progress_drain() { # selftest_progress_drain
  selftest_progress || return 0
  [[ -n "${PROGRESS_FILE:-}" && -r "$PROGRESS_FILE" ]] || return 0
  local _ev _pn _n=0
  # shellcheck disable=SC2094  # the workers append; this pass only reads
  while read -r _ev _pn; do
    _n=$(( _n + 1 ))
    if [[ "$_n" -gt "${PROGRESS_SEEN:-0}" ]]; then
      selftest_progress_print_event "$_ev" "$_pn" "$PROGRESS_FILE"
    fi
  done < "$PROGRESS_FILE"
  PROGRESS_SEEN="$_n"
}

chunk_text() { # chunk_text <n>  -- the lines of chunk n, 1-based
  local n="$1"
  sed -n "$(( CHUNK_BOUNDS[n - 1] + 1 )),$(( CHUNK_BOUNDS[n] - 1 ))p" "$SELF"
}

# Which chunk holds a given line of the suite, by ANCHOR rather than by number
# (TOOL-109). `chunk_prologue` has to name the chunks it seeds, and naming them
# `9`, `10`, `11` would mean that inserting one `# @chunk` marker anywhere above
# silently re-points every arm at the wrong chapter -- a failure that shows up
# as an unrelated case going red. The anchors are section headers, which are
# unique and which nobody renames without reading the case.
chunk_holding() { # chunk_holding <fixed-string>  -> chunk number, or 0
  local ln n
  # Searched from `# @body-start` DOWN, never from the top of the file: the
  # caller below passes these anchors as string literals, so a plain grep finds
  # `chunk_prologue`'s own source first and every arm resolves to chunk 0 --
  # measured, as 205 red checks in chapters whose fixture was never built.
  ln="$(awk -v pat="$1" -v from="${CHUNK_BOUNDS[0]}" \
    'NR > from && index($0, pat) { print NR; exit }' "$SELF")"
  [[ -n "$ln" ]] || { echo 0; return 0; }
  for (( n = 1; n <= CHUNK_COUNT; n++ )); do
    if [[ "$ln" -gt "${CHUNK_BOUNDS[n - 1]}" && "$ln" -lt "${CHUNK_BOUNDS[n]}" ]]; then
      echo "$n"; return 0
    fi
  done
  echo 0
}

# What an earlier chunk would have left behind, and the honest list of what
# crosses a boundary:
#
#   every chunk but the first  the citations checker and its fixture PLAN.md,
#     installed at the top of chunk 2 because the chunk-1 assertions about
#     `show` need a sandbox with no PLAN.md in it. Every chunk after that runs
#     `done`, and `done` runs the checker.
#   the commit-box chapters  the box itself (TOOL-109). It is built by
#     the commit chapter in a sequential run and by this function otherwise --
#     one function call, because the construction was hoisted into
#     `install_commitbox` for exactly this.
#   the landing chapter  plus the tracked PLAN.d brief its union-merge case
#     appends to, which the commit chapter's own BR case is what creates.
#   the reclamation chapter  plus the five workspaces in the keep-states its
#     remove and sweep cases act on (TOOL-110), built by
#     `install_commitbox_reclaim` -- fixture, never the act a case proves.
#   the soak chapter  plus telemetry events for its opening `events clear` to
#     report a count for. The soak reads only the events its own ten agents
#     write, after that clear.
chunk_prologue() { # chunk_prologue <n>
  local n="$1" c_ws c_land c_reclaim c_soak c_fused c_filews
  [[ "$n" -gt 1 ]] && install_citations_fixture
  c_ws="$(chunk_holding 'section "workspace: created detached at the board tip')"
  c_land="$(chunk_holding 'section "land: the RACE')"
  c_reclaim="$(chunk_holding 'section "workspace remove: refuses dirty trees')"
  c_soak="$(chunk_holding 'section "workspace: TWENTY at once')"
  c_fused="$(chunk_holding 'section "start/finish (TOOL-76)')"
  c_filews="$(chunk_holding "section \"file writes in the claim's tree")"
  case "$n" in
    "$c_ws"|"$c_land"|"$c_reclaim"|"$c_soak"|"$c_fused"|"$c_filews") install_commitbox ;;
  esac
  [[ "$n" == "$c_land" ]] && install_commitbox_brief
  [[ "$n" == "$c_reclaim" ]] && install_commitbox_reclaim
  [[ "$n" == "$c_soak" ]] && seed_commitbox_events
  return 0
}

# ---- worker: one chunk, in a sandbox of its own -------------------------
if [[ -n "${SELFTEST_CHUNK:-}" ]]; then
  CHUNK_T0="$SECONDS"
  if [[ -n "${SELFTEST_PROGRESS_FILE:-}" ]]; then
    # The dispatcher's progress feed (TOOL-392): one word per event, appended.
    # This is the ONLY place the worker itself writes position -- the lines a
    # TTY user sees come from the dispatcher tailing this file, so a piped
    # worker (the suite's own mode, where this variable is unset) stays
    # byte-identical.
    echo "start $SELFTEST_CHUNK" >> "$SELFTEST_PROGRESS_FILE"
  fi
  chunk_prologue "$SELFTEST_CHUNK"
  eval "$(chunk_text "$SELFTEST_CHUNK")"
  printf '%d %d %d %d\n' "$CHECKS" "$FAILURES" "$SKIPPED" \
    "$(( SECONDS - CHUNK_T0 ))" > "$SELFTEST_COUNTS"
  if [[ -n "${SELFTEST_PROGRESS_FILE:-}" ]]; then
    echo "done $SELFTEST_CHUNK" >> "$SELFTEST_PROGRESS_FILE"
  fi
  exit 0
fi

# ---- --lint-chunks: rule 1, asserted rather than remembered -------------
if [[ "$LINT_CHUNKS" -eq 1 ]]; then
  echo "task.sh selftest: $CHUNK_COUNT chunk(s)"
  _lc_bad=0
  for _n in $(seq 1 "$CHUNK_COUNT"); do
    if chunk_text "$_n" | bash -n 2>"$SANDBOX/lint.$_n"; then
      printf '  ok    chunk %d parses on its own (%d lines)\n' \
        "$_n" "$(chunk_text "$_n" | grep -c '')"
    else
      _lc_bad=$(( _lc_bad + 1 ))
      printf '  FAIL  chunk %d does not parse on its own\n' "$_n"
      sed 's/^/        /' "$SANDBOX/lint.$_n"
    fi
  done
  [[ "$_lc_bad" -eq 0 ]] && exit 0
  exit 1
fi

# ---- dispatcher: every chunk at once, one transcript out ----------------
if [[ "$JOBS" -gt 1 && "$CHUNK_COUNT" -gt 1 ]]; then
  echo "task.sh selftest -- script under test: $SCRIPT_UNDER_TEST"
  echo "sandbox: $SANDBOX (chunks run in sandboxes of their own)"
  echo "chunks: $CHUNK_COUNT, up to $JOBS at once"
  CHUNK_DIR="$SANDBOX/chunks"
  mkdir -p "$CHUNK_DIR"
  # The TTY-only chunk counter (TOOL-392). Everything it prints rides a tail of
  # ONE file the workers append their start/done events to; when stderr is not
  # a terminal nothing is printed, nothing is tailed, and the workers are not
  # even told where the file is -- the piped run is byte-identical and the pin
  # below greps a piped log for the prefix and finds zero.
  PROGRESS_FILE=""
  if selftest_progress; then
    PROGRESS_FILE="$CHUNK_DIR/progress"
    : > "$PROGRESS_FILE"
    echo "[selftest] chunk progress: 0 of $CHUNK_COUNT chunks started (up to $JOBS at once)" >&2
    # The events are consumed by a POLL, not a `tail -f` follower: one read of
    # the file per second inside the dispatcher's own slot-wait loop, which is
    # where the suite already spends its time. Measured against the follower
    # this replaced: a `tail -f` pipeline subshell plus its EXIT trap tangled
    # with the suite's sandbox trap on kill, and the worker events after it
    # never printed at all. One function, one file, no second process to
    # retire -- and the same "no byte when piped" gate guards every call.
    PROGRESS_SEEN=0
  fi
  # A POOL, not batches (TOOL-109). The loop here used to launch $JOBS workers
  # and then wait for ALL of them before launching any of the next $JOBS, so a
  # single slow chunk left every other worker idle until it finished. Measured
  # when the suite was eleven chunks whose longest was 16s: `--jobs 6` took
  # 33.1s batched, against 24.2s for the same work with every chunk started
  # at once.
  # A free slot is waited for by polling the job table rather than with
  # `wait -n`, which needs bash 4.3 -- the granularity is 50ms against chunks
  # that run for seconds, and it costs no version branch to get wrong.
  for _n in $(seq 1 "$CHUNK_COUNT"); do
    while [[ "$(jobs -rp | grep -c '')" -ge "$JOBS" ]]; do
      selftest_progress_drain
      sleep 0.05
    done
    selftest_progress_drain
    # The env assignments are plain words on the command line: an unquoted
    # ${PROGRESS_FILE:+...} expansion here word-splits and bash then reads
    # the assignment's VALUE as the command name (measured: "SELFTEST_PROGRESS_FILE=...
    # : No such file or directory", every chunk dead on launch).
    if [[ -n "$PROGRESS_FILE" ]]; then
      SELFTEST_CHUNK="$_n" SELFTEST_COUNTS="$CHUNK_DIR/$_n.counts" \
        SELFTEST_PROGRESS_FILE="$PROGRESS_FILE" \
        bash "$SELF" "$SCRIPT_UNDER_TEST" > "$CHUNK_DIR/$_n.out" 2>&1 &
    else
      SELFTEST_CHUNK="$_n" SELFTEST_COUNTS="$CHUNK_DIR/$_n.counts" \
        bash "$SELF" "$SCRIPT_UNDER_TEST" > "$CHUNK_DIR/$_n.out" 2>&1 &
    fi
  done
  while [[ "$(jobs -rp | grep -c '')" -gt 0 ]]; do
    selftest_progress_drain
    sleep 0.1
  done
  wait
    selftest_progress_drain   # the last events, written before the last wait
  if [[ -n "${PROGRESS_FILE:-}" ]]; then
    _snap="$(selftest_progress_snapshot "$PROGRESS_FILE")"
    printf '[selftest] all %d chunks finished (%s)\n' "$CHUNK_COUNT" "$_snap" >&2
  fi

  CHUNK_SECS=""
  CHUNK_RED=""
  for _n in $(seq 1 "$CHUNK_COUNT"); do
    cat "$CHUNK_DIR/$_n.out"
    if [[ -r "$CHUNK_DIR/$_n.counts" ]]; then
      read -r _c _f _s _w < "$CHUNK_DIR/$_n.counts"
      CHECKS=$(( CHECKS + _c )); FAILURES=$(( FAILURES + _f )); SKIPPED=$(( SKIPPED + _s ))
      CHUNK_SECS="$CHUNK_SECS $_n:${_w}s"
      # The counts file is authoritative for WHICH chunks are red -- the
      # per-check locator lines are in the transcript, but the tail needs the
      # list without re-parsing it (TOOL-393).
      [[ "$_f" -gt 0 ]] && CHUNK_RED="$CHUNK_RED $_n"
    else
      # A chunk that died mid-way is a FAILURE, never a quiet shortfall: its
      # transcript is above, and the count it never wrote cannot be inferred.
      printf '\n  FAIL  chunk %d ended without writing its result\n' "$_n"
      CHECKS=$(( CHECKS + 1 )); FAILURES=$(( FAILURES + 1 ))
      CHUNK_RED="$CHUNK_RED $_n"
    fi
  done

  printf '\n%s\n' "-----------------------------------------------------------"
  # The per-chunk wall times, because the total is the SLOWEST chunk and the
  # only useful next question is which one that is.
  printf 'chunks:%s\n' "$CHUNK_SECS"
  if [[ "$FAILURES" -eq 0 ]]; then
    printf 'task.sh selftest: %d checks passed, %d skipped\n' "$CHECKS" "$SKIPPED"
    exit 0
  fi
  printf 'task.sh selftest: %d of %d checks FAILED (%d skipped)\n' \
    "$FAILURES" "$CHECKS" "$SKIPPED"
  # Where to go next, in the two lines a reader of a red log reaches last
  # (TOOL-393). Without this the transcript names 11 red checks and no chunk,
  # and the measured response was to re-run the WHOLE suite to find out.
  if [[ -n "$CHUNK_RED" ]]; then
    # shellcheck disable=SC2086  # deliberate word split: one argument per chunk
    printf 'failing chunk(s): %s\n' "$(chunk_fail_summary $CHUNK_RED)"
    # The FIRST red chunk, not the whole list: the recipe is a command to type,
    # and `SELFTEST_CHUNK=3 9` is not one.
    chunk_rerun_hint "$(printf '%s' "$CHUNK_RED" | awk '{ print $1 }')"
  fi
  exit 1
fi

# ------------------------------------------------------------------ the suite

echo "task.sh selftest -- script under test: $SCRIPT_UNDER_TEST"
echo "sandbox: $SANDBOX"
# @body-start

# The sequential run's chunk counter (TOOL-392): same manifest, same gate.
# Workers never reach this path (they exit above); --jobs 1 prints one line
# per chunk as it enters it, so a wedge names its chunk here too. Piped:
# not one byte.
if selftest_progress; then
  echo "[selftest] chunk 1 of $CHUNK_COUNT: $(chunk_label 1) (sequential, --jobs 1)" >&2
fi

section "the prelude-expect_ guard fails RED on a planted call (TOOL-258)"

# The guard above greps this file for expect_* calls above the first helper
# definition. A guard nobody has seen fail is not evidence (the header's own
# rule), so this case plants one in a COPY and runs it. The copy is taken
# BEFORE the suite below writes anything else into it -- the file on disk is
# the file the guard just cleared, so the planted line is the only difference.
PRELUDE_FIXTURE="$SANDBOX/planted-prelude.sh"
# Plant the call, removing nothing: appended after GATE_CACHE_HOME_COUNT's
# assignment, so the only thing wrong with the copy is the prelude call --
# the red has to come from the guard, not from collateral the sed caused.
# (An earlier form REPLACED the GATE_CACHE_REWRITE line, and the copy died of
# the unbound variable at the deferred assertion before the guard ever ran.)
# The two-line `a\` form, not GNU's one-line `a TEXT`: BSD sed (macOS)
# rejects the one-liner with "command a expects \ followed by text" (the
# IDEA-225 class, TOOL-387), and both seds accept this one -- the shape
# write_fixture_script already uses.
sed '/^GATE_CACHE_HOME_COUNT=/a\
  expect_eq "planted" "planted" "the guard must name this line"' \
  "${BASH_SOURCE[0]}" > "$PRELUDE_FIXTURE"
# The same script-under-test argument this run was given: the fixture lives
# in the sandbox, so its default REPO_ROOT resolves to /tmp and dies at the
# SCRIPT_UNDER_TEST check long before the guard it is there to prove.
if bash "$PRELUDE_FIXTURE" "$SCRIPT_UNDER_TEST" >"$SANDBOX/planted.out" 2>&1; then
  fail "a planted prelude expect_eq call turns the guard red (it ran GREEN)"
else
  pass "a planted prelude expect_eq call turns the guard red"
fi
OUT="$(cat "$SANDBOX/planted.out")"
expect_out "the guard must name this line" \
  "and the red output names the offending line"
unset PRELUDE_FIXTURE

section "the OUT matchers survive a pipe-buffer-crossing OUT (the macOS"
echo    "parallel flake): grep -c, never grep -q, so no SIGPIPE-under-pipefail"

# The needle opens OUT, then ~165 KiB of filler pushes the pipe well past the
# ~64 KiB buffer. Under the old `grep -qF` form the match-and-exit closed the
# pipe while printf was still writing, SIGPIPE killed it, and `set -o pipefail`
# read the check as failed -- the "red only in the full parallel run, green in
# isolation" the macOS reds showed (a busy parallel board inflates refusal OUT
# past the buffer). At this size the OLD form is reliably red (measured 50/50
# runs: 50 SIGPIPE), so this is the non-vacuity proof that the `grep -c` form
# matches on a huge OUT without the race -- and a revert to `grep -q` fails here
# on every platform, not just the one whose scheduling happened to expose it.
BIG_OUT_NEEDLE="pipe-buffer needle, fixed so the case is deterministic"
OUT="$BIG_OUT_NEEDLE"$'\n'"$(seq 1 30000)"
[[ "${#OUT}" -gt 65536 ]] || { fail "the big-OUT fixture actually crosses the pipe buffer (bytes: ${#OUT})"; }
expect_out "$BIG_OUT_NEEDLE" "expect_out finds the needle across the pipe buffer"
expect_no_out "a needle that is not there" "expect_no_out stays correct across the pipe buffer"
expect_out_re "^pipe-buffer needle, fixed" "expect_out_re matches across the pipe buffer"
unset BIG_OUT_NEEDLE

section "usage and unknown input (TOOL-1 shipped a regression here precisely"
echo    "because it asserted the exit code and never the OUTPUT)"

reset_state
run bogus-subcommand
expect_status 2 "unknown subcommand"
expect_out "Usage:" "unknown subcommand prints usage"
expect_out "scripts/task.sh claim <id> [who]" "usage lists claim"
expect_out "scripts/task.sh session [stem]" "usage lists session"
expect_out "scripts/task.sh mint <task|idea> [who]" "usage lists mint (TOOL-52)"
expect_out "Exit codes:" "usage documents exit codes"
expect_out "3  \`next\` found nothing available" "usage documents exit 3"
expect_out "4  \`done\` refused, but the break is NOT yours" "usage documents exit 4 (TOOL-47)"
expect_out "5  \`done\` refused red in NOBODY'S files" "usage documents exit 5 (TOOL-63)"
expect_out "scripts/task.sh done <id> --wait [secs]" "usage lists the wait flag"
expect_out "scripts/task.sh start <id> <who>" "usage lists the fused start (TOOL-76)"
expect_out "scripts/task.sh finish <id> [who] -m" "usage lists the fused finish (TOOL-76)"
expect_out "scripts/task.sh test-total <logfile>" "usage lists test-total (TOOL-385)"
expect_out "scripts/task.sh cargo-test -- <args>" "usage lists cargo-test (TOOL-392)"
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
# The fused pair (TOOL-76). Only the paths that refuse BEFORE doing anything
# are exercised here: this box has no git worktree, and a `start` that got as
# far as claiming would leave one behind for every case after it. The working
# ends are asserted in the commit box, which is a real repository.
run start
expect_status 2 "start with no id"
expect_out "task.sh start <id> [who]" "and says what it wanted"
run start NO-SUCH-TASK corona
expect_status 2 "start of an unknown id"
run start A corona.20260809-000000-aaa extra
expect_status 2 "a second bare word is refused (the caller slot is single)"
run start A --nonsense
expect_status 2 "an unknown flag never falls through into the caller slot"
run finish
expect_status 2 "finish with no id"
expect_out 'task.sh finish <id> [who] -m' "and says what it wanted"
run finish NO-SUCH-TASK -m "x"
expect_status 2 "finish of an unknown id"
run finish A corona.20260809-000000-aaa
expect_status 2 "finish with no message"
expect_out "a commit message is required" "the missing message is named"
run finish A --continue
expect_status 2 "finish never absorbs a conflicted replay's flags (TOOL-67)"
expect_out "belongs to 'land'" "pointing at the command that owns them"

section "read-only subcommands"

run status
expect_status 0 "status on a clean board"
expect_out "available" "status shows an available task"
expect_out "blocked" "status shows a blocked task"
expect_out "waiting on: A" "status names the unmet dependency"

run next
expect_status 0 "next with work available"
expect_out "A (wave 0)  --  Alpha" "next lists the available task, wave annotated (TOOL-329)"
expect_no_out "B (wave 1)  --  Beta" "next hides the blocked task"
expect_out "files: crate/src/lib.rs" "next prints file ownership"

run show A
expect_status 0 "show a known task"
expect_out "state: available" "show reports state"
# This sandbox has no PLAN.md and no ideas.d/. TOOL-9's cross-reference scan
# must be silent rather than erroring, which is also what makes every assertion
# above independent of it.
expect_no_out "PLAN.md sections about" "cross-references are silent with no PLAN.md to read"
run show B
expect_out "unmet: A" "show reports unmet deps"

run mine
expect_status 0 "mine with no claims (TOOL-1: this used to report failure)"
expect_out "no active claims" "mine says so when nothing is claimed"

section "claim / release"

run claim A corona
expect_status 0 "claim an available task"
expect_out "CLAIMED A by corona" "claim confirms ownership"
expect_claim "$SANDBOX" A "claim creates the ref on the board"
expect_eq "$(board_blob_field "$SANDBOX" claims/A owner)" "corona" \
  "and the ref's blob records the owner"

run claim A keogram
expect_status 1 "claim a task another agent holds"

run claim B corona
expect_status 1 "claim a blocked task"

run claim C corona
expect_status 0 "claim a second task with the same owner"
expect_out "already holds" "claim warns about a duplicate owner name"

run mine corona
expect_status 0 "mine with live claims"
expect_out "A " "mine lists the first claim"
expect_out "C " "mine lists the second claim"

run mine nobody-by-that-name
expect_status 0 "mine for an owner with nothing"
expect_out "no active claims" "mine filters by owner"

# test-total (TOOL-385): the ONE parser, reachable mid-session. The fixture is
# a hand-written cargo log with several binaries and a label mix (lib, one
# integration binary, doc) -- the shape a short `tail` mangles and the awk
# one-liner summed the wrong column of (2211 vs the real 2041, measured).
TTLOG="$SANDBOX/cargo-fixture.log"
cat > "$TTLOG" <<'EOF'
     Running unittests src/lib.rs (target/debug/deps/aurora_kernel-abc123)

running 100 tests
test result: ok. 98 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 1.23s

     Running tests/gate.rs (target/debug/deps/gate-def456)

running 10 tests
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

   Doc-tests aurora-kernel

running 5 tests
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.50s
EOF
run test-total "$TTLOG"
expect_status 0 "test-total on a fixture log"
expect_out "113 tests pass, 2 ignored (98 lib, 10 gate, 5 doc)" \
  "the exact TOTAL sentence over several binaries and a label mix"

: > "$TTLOG"
run test-total "$TTLOG"
expect_status 0 "a log with no 'test result:' line is not an error"
expect_no_out "0 test" "but prints NOTHING -- it must not answer '0' for a log that never ran tests"

run test-total "$SANDBOX/no-such.log"
expect_status 2 "a missing logfile is a usage-class error"

run test-total
expect_status 2 "test-total with no logfile"
expect_out "usage: task.sh test-total <logfile>" "and says what it wanted"

run release C
expect_status 0 "release a held claim"
run release C
expect_status 0 "release an already-released claim is not an error"
expect_no_claim "$SANDBOX" C "release removes the ref from the board"

section "two CLONES race one claim (MIGRATION.md section 5's acceptance): the"
echo    "board is the arbiter, so exactly one wins and the loser is told who --"
echo    "the mkdir contract, now holding across working trees and machines"

# A second, fully independent working tree: same rows, same board, no shared
# scratch. This is the two-machine topology in miniature -- nothing below
# reads anything of SANDBOX's except the board remote both configure.
CLONE2="$SANDBOX/clone2"
mkdir -p "$CLONE2/scripts" "$CLONE2/.aurora"
cp "$SCRIPT_UNDER_TEST" "$CLONE2/scripts/task.sh"
chmod +x "$CLONE2/scripts/task.sh"
write_task_rows "$CLONE2/.aurora" \
  'A|-|crate/src/lib.rs|Alpha, no dependencies'\
  'C|-|crate/src/c.rs|Gamma, an independent leaf'
git init --quiet "$CLONE2"
git -C "$CLONE2" remote add board "$SANDBOX/board.git"

reset_state
env -u AURORA_AGENT "$TASK" claim A corona > "$SANDBOX/race1.out" 2>&1 &
env -u AURORA_AGENT "$CLONE2/scripts/task.sh" claim A keogram > "$SANDBOX/race2.out" 2>&1 &
wait
RACE_WON=0; RACE_LOST=0
grep -q "CLAIMED A" "$SANDBOX/race1.out" && RACE_WON=$(( RACE_WON + 1 ))
grep -q "CLAIMED A" "$SANDBOX/race2.out" && RACE_WON=$(( RACE_WON + 1 ))
grep -q "already claimed by" "$SANDBOX/race1.out" && RACE_LOST=$(( RACE_LOST + 1 ))
grep -q "already claimed by" "$SANDBOX/race2.out" && RACE_LOST=$(( RACE_LOST + 1 ))
expect_eq "$RACE_WON/$RACE_LOST" "1/1" \
  "of two racing clones exactly one claims A and the other is refused"
box_sync "$SANDBOX"
RACE_OWNER="$(board_blob_field "$SANDBOX" claims/A owner)"
OUT="$(cat "$SANDBOX/race1.out" "$SANDBOX/race2.out")"; STATUS=0
expect_out "already claimed by $RACE_OWNER" \
  "and the loser's refusal names the actual winner, read back off the board"

# The fresh-clone read (same acceptance): CLONE2 holds no local scratch at
# all, and its status still shows SANDBOX's claim, because the board is the
# only place claims live.
OUT="$(env -u AURORA_AGENT "$CLONE2/scripts/task.sh" status 2>&1)"; STATUS=$?
expect_status 0 "status from the second clone"
expect_out_re "A .*claimed" "shows the claim whoever's tree made it"
expect_out "$RACE_OWNER" "with its owner"

OUT="$(env -u AURORA_AGENT "$CLONE2/scripts/task.sh" claims 2>&1)"; STATUS=$?
expect_status 0 "claims (the run-mode menu's live-claim fact) from the second clone"
expect_out "$RACE_OWNER" "lists the same holder"

section "staleness is VISIBLE (MIGRATION.md section 5): a ref cannot be dated"
echo    "by eyeballing a directory, so status/claims mark a claim older than"
echo    "24h -- the takeover recipe (release, re-claim) is unchanged"

reset_state
seed_ref "$SANDBOX" claims/C \
  'task: C' 'owner: airglow.20260701-000000-abc' 'started: 2026-07-01T00:00:00Z' \
  'epoch: 1782864000' 'nonce: seed-selftest'
run status
expect_out "STALE? >24h" "a month-old claim is flagged on the board listing"
run claims
expect_out "STALE? >24h" "and by claims"
expect_out "release + re-claim" "which names the takeover recipe"
run claim C corona
expect_status 1 "a stale claim still refuses a rival -- flagging is not releasing"
run release C
expect_status 0 "the documented takeover path still works"
expect_no_claim "$SANDBOX" C "and clears the board"

section "an unreachable board REFUSES, never guesses (MIGRATION.md section 5:"
echo    "no command falls back to local state and calls it the board)"

# This section is where `board_sync`'s retry backoff is PAID -- five fetches
# and four sleeps for each of the three refusing commands below -- so it is
# where the other half of the sandbox rewrite (TOOL-107, beside the copy at the
# top of this file) is asserted, exactly as the `--wait` section asserts the
# poll. The retry COUNT is untouched: five attempts is the behaviour, and the
# refusals below still walk all five.
expect_eq "$(grep -c '^    sleep 0\.4$' "$SCRIPT_UNDER_TEST")" "1" \
  "the script under test still declares board_sync's production backoff, sleep 0.4"
expect_eq "$(grep -c "^    sleep $SANDBOX_BACKOFF_SECS\$" "$TASK")" "1" \
  "and the copy these cases drive backs off at ${SANDBOX_BACKOFF_SECS}s instead"

reset_state
run claim A corona
expect_status 0 "a claim exists before the outage"
git -C "$SANDBOX" remote set-url board "$SANDBOX/no-such-board.git"
run status
expect_status 1 "status with the board gone refuses"
expect_out "cannot reach the board remote" "and says exactly that"
expect_no_out_re '^A .*available' "it does NOT present the claimed row as free"
run claim C keogram
expect_status 1 "claim with the board gone refuses"
expect_out "cannot reach the board remote" "with the same message"
run mine
expect_status 1 "mine refuses too: local leftovers are not the board"
git -C "$SANDBOX" remote set-url board "$SANDBOX/board.git"
run status
expect_status 0 "restoring the remote restores every command"
expect_out_re 'A .*claimed' "and the claim was on the board all along, untouched"
run release A
expect_status 0 "cleanup: release the outage-test claim"

section "session ids: raised-by names a SESSION, not an agent (TOOL-21, D33)."
echo    "Six names serve dozens of sessions, so the suffix is what makes a"
echo    "raised-by value mean one run -- while OWNERSHIP still keys on the stem"

reset_state

run_as - session
expect_status 2 "session with no stem and no AURORA_AGENT refuses"
expect_out "aurora vocabulary" "and names the vocabulary rather than inventing a stem"

SESSION_A="$(session_value - corona)"
OUT="$SESSION_A"; STATUS=0
expect_out_re '^corona\.[0-9]{8}-[0-9]{6}-[0-9a-f]{3}$' \
  "session mints <stem>.<utc date>-<utc time>-<pid>"
expect_no_out "export AURORA_AGENT" \
  "the export hint goes to stderr, so \$(task.sh session) captures the value alone"

# The non-vacuity check for the whole row. These two are minted back to back and
# therefore share a UTC second, so the ONLY thing that can separate them is the
# pid field -- which is the same-second case a bare date, and a date plus a
# time, would both have collided on. Two live processes cannot share a pid, so
# this is deterministic rather than a 1-in-N gamble.
SESSION_B="$(session_value - corona)"
expect_ne "$SESSION_A" "$SESSION_B" \
  "two mints in the same second differ (a bare date was measured insufficient: two corona and two borealis sessions ran on 2026-08-07)"

SESSION_ECHO="$(session_value corona.20200101-000000-abc)"
expect_eq "$SESSION_ECHO" "corona.20200101-000000-abc" \
  "an AURORA_AGENT that already names a session is echoed, not re-minted"

OUT="$(session_value airglow)"; STATUS=0
expect_out_re '^airglow\.[0-9]{8}-' "a bare AURORA_AGENT is the stem to mint from"

SESSION_REMINT="$(session_value - corona.20200101-000000-abc)"
OUT="$SESSION_REMINT"; STATUS=0
expect_out_re '^corona\.[0-9]{8}-' "an explicit stem argument is reduced to its stem"
expect_ne "$SESSION_REMINT" "corona.20200101-000000-abc" \
  "and re-minted rather than echoed, so it cannot hand back a stale session id"

# Mintable with NO claim, which is a requirement rather than an accident: the
# idea-capture duty runs claimless by design, so a session id reachable only
# through `claim` would miss the duty that most needs it.
reset_state
session_value - corona >/dev/null
run_as - mine
expect_out "no active claims" "session creates no claim state"
CLAIM_LEFTOVERS="$(board_ls "$SANDBOX" claims)"
if [[ -z "$CLAIM_LEFTOVERS" ]]; then
  pass "session pushes nothing into refs/aurora/claims"
else
  OUT="$CLAIM_LEFTOVERS"; STATUS=0
  fail "session pushes nothing into refs/aurora/claims"
fi
# The D74 half: the session mint IS advertised, in its own namespace.
if [[ -n "$(board_ls "$SANDBOX" sessions)" ]]; then
  pass "session records refs/aurora/sessions/<id> on the board (D74)"
else
  fail "session records refs/aurora/sessions/<id> on the board (D74)"
fi
wipe_namespace "$SANDBOX" sessions

section "the duplicate-owner guard keys on the STEM (D33's load-bearing half:"
echo    "comparing the full owner string would make two sessions of one agent"
echo    "read as two agents, DELETING the warning the suffix exists to preserve)"

reset_state
"$TASK" claim A airglow.20260807-101500-1f3 >/dev/null 2>&1
run_as - claim C airglow.20260807-142200-9ab
expect_status 0 "a second session of one stem still claims (warn, not refuse)"
expect_out "already holds" "two SESSIONS of one stem still trip the duplicate guard"
expect_out "airglow.20260807-101500-1f3" \
  "and the warning names the other SESSION in full, so 'me, earlier' is distinguishable from 'someone else'"

# The migration case, and it is the common one: every existing claim, done marker
# and idea row carries a BARE stem, so a suffixed session must recognise an
# unsuffixed one as itself.
reset_state
"$TASK" claim A airglow >/dev/null 2>&1
run_as - claim C airglow.20260807-142200-9ab
expect_out "already holds" "a bare name and a session of that stem are ONE agent"

# The other direction, and the reason this is a stem match rather than a prefix
# match: two different stems must stay two different agents.
reset_state
"$TASK" claim A airglow.20260807-101500-1f3 >/dev/null 2>&1
run_as - claim C corona.20260807-142200-9ab
expect_status 0 "a different stem claims cleanly"
expect_no_out "already holds" "two different stems are two different agents"

section "claim REFUSES an owner that names nobody (TOOL-28, D53). The owner"
echo    "column has genuinely held 'deck-397636' -- claim's own whoami-and-pid"
echo    "fallback, a string identifying no agent, which nothing ever refused"

reset_state
reset_sessions

# Direction one: the exact string that started this. The exit code is the lesser
# half -- what matters is that NO lock is left behind, because a claim owned by
# nobody is what makes `mine`, the duplicate-stem warning and stale-claim
# takeover useless all at once.
run claim A deck-397636
expect_status 2 "an owner matching neither accepted shape is refused"
expect_no_claim "$SANDBOX" A "and the board is untouched: no ref is created"
expect_out "names no agent" "the refusal says what is wrong"
expect_out "task.sh session" "and how to obtain an id that does name somebody"

# The four names the skill has always told agents to avoid are precisely the ones
# two agents pick independently, so they go the same way. Writing them down was
# tried first and measured insufficient (D37): three of six vocabulary names were
# reused inside one day with the rule in front of everybody.
for bad_owner in me agent opencode tester; do
  run claim A "$bad_owner"
  expect_status 2 "the owner '$bad_owner' is refused"
done

# Direction two, and D33's trap: a BARE vocabulary stem stays legal. The suffix
# must not become mandatory by the back door -- every existing claim, completion
# marker and idea row carries an unsuffixed name, and the migration case is
# the common one, not an edge.
reset_state
run claim A airglow
expect_status 0 "a BARE vocabulary stem is still accepted"
expect_out "CLAIMED A by airglow" "and is recorded as given, not rewritten"

# A minted id is accepted whatever its stem, which is the deliberate half of the
# decision rather than an oversight: `session <stem>` mints for ANY stem, so a
# claim refusing what `session` had just printed would be one tool arguing with
# another -- and a minted id names a RUN, which is the property the owner column
# actually needs. The vocabulary is a convenience, not a closed set.
reset_state
run claim A corona.20260807-124512-1f3
expect_status 0 "a minted session id is accepted"
reset_state
run claim A notinthevocabulary.20260807-124512-1f3
expect_status 0 "a minted id is accepted whatever its stem: it still names a run"

# Non-vacuity for the shape half: something that merely LOOKS like an id is not
# one. Stem unknown and the tag truncated, so neither rule can save it.
reset_state
run claim A nobody.20260807-124512
expect_status 2 "an unknown stem with a malformed tag matches neither shape"
expect_no_claim "$SANDBOX" A "and claims nothing"

# Direction three: nothing to resolve at all. This is the `deck-397636` path
# itself -- no argument, no environment -- and the fallback that used to fill it
# silently is gone rather than quietened.
reset_state
run_as - claim A
expect_status 2 "no owner argument and no AURORA_AGENT is refused, not invented"
expect_no_claim "$SANDBOX" A "and again nothing is claimed"
expect_out "session" "the refusal names the command that mints an id"

section "the id survives WITHOUT an environment variable (D53's second half):"
echo    "'session' records what it mints and 'claim' reads it back. Measured"
echo    "three times now -- an export in one tool call is EMPTY in the next"

reset_state
reset_sessions

MINTED="$(session_value - substorm)"
expect_file "$SESSIONS_DIR/substorm" "session records the id it minted"
expect_eq "$(cat "$SESSIONS_DIR/substorm")" "$MINTED" \
  "and records exactly the string it printed on stdout"

# The record directory ignores ITSELF. Five agents share this working tree; the
# repo's .gitignore already excludes .aurora/claims/, but it belongs to no task's
# `files:` column, so a new scratch path cannot rely on being added to it.
expect_file "$SESSIONS_DIR/.gitignore" "the record directory ignores itself"
OUT="$(cat "$SESSIONS_DIR/.gitignore")"; STATUS=0
expect_out "*" "with a pattern covering everything it holds"

# The claim that could not be made before this row.
run_as - claim A
expect_status 0 "claim with no owner and no environment resolves the record"
expect_out "recorded today" "and says so, so a misattribution is visible in the output"
OUT="$(board_blob_field "$SANDBOX" claims/A owner)"; STATUS=0
expect_eq "$OUT" "$MINTED" "the lock records the minted id, not a whoami fallback"

# But NEVER a guess. Two stems recorded today is this repo's normal state -- five
# agents were live while this was written -- and nothing on disk can say which is
# yours, so claim refuses and lists them instead of attributing your work to
# another agent.
reset_state
session_value - keogram >/dev/null
run_as - claim A
expect_status 2 "with two sessions recorded, claim refuses rather than choose"
expect_out "$MINTED" "and lists the candidates, so the right one can be passed"
expect_no_claim "$SANDBOX" A "nothing is claimed while it is ambiguous"

# Precedence, both directions: the file is the LAST resort, never a new source of
# truth. An explicit argument outranks it, and so does the environment when the
# harness happens to keep one.
run_as - claim A keogram
expect_status 0 "an explicit argument outranks the records"
expect_out "CLAIMED A by keogram" "and is what gets recorded"

reset_state
run_as airglow.20260807-101500-1f3 claim A
expect_status 0 "AURORA_AGENT still wins where it survives"
OUT="$(board_blob_field "$SANDBOX" claims/A owner)"; STATUS=0
expect_eq "$OUT" "airglow.20260807-101500-1f3" "and the records are not consulted"

# `session` reads the record back too: an agent whose export vanished can recover
# its own id without knowing where the file lives.
reset_state
reset_sessions
MINTED_B="$(session_value - borealis)"
expect_eq "$(session_value -)" "$MINTED_B" \
  "session with no stem and no environment echoes the one recorded id"

# ...under the same refuse-rather-than-pick rule as claim, because it is the same
# function answering both.
session_value - keogram >/dev/null 2>&1
run_as - session
expect_status 2 "session refuses to pick between two recorded ids"
expect_out "aurora vocabulary" "and still names the vocabulary rather than inventing one"

# A record is not a claim. `session` creating no claim state is asserted further
# up; this is the other half -- a recorded id must not make a task look taken.
run_as - mine
expect_out "no active claims" "a recorded session is not a claim"
run next
expect_status 0 "and the board still offers the work"
expect_out "A (wave 0)  --  Alpha" "with the recorded stem's task still available"

section "a record a LIVE claim depends on is not overwritten (IDEA-151, folded"
echo    "into TOOL-49): measured on the real board -- a second agent's 'session"
echo    "substorm' destroyed the id that was holding F1, and with it the only"
echo    "recovery path a harness that drops AURORA_AGENT leaves"

reset_state
reset_sessions

HOLDER="$(session_value - substorm)"
run_as - claim A "$HOLDER"
expect_status 0 "the recorded id takes a claim"

# A second mint under the same stem. It still MINTS -- an agent that died and
# came back under its own stem must be able to name the new run -- but the
# record stays with the session that is holding work.
INTRUDER="$(session_value - substorm)"
expect_ne "$INTRUDER" "$HOLDER" "a second mint on a live stem still returns a new id"
expect_eq "$(cat "$SESSIONS_DIR/substorm")" "$HOLDER" \
  "and the record still names the session holding the claim"

run_as - session substorm
expect_status 0 "preserving the record is a warning, not a refusal"
expect_out "NOT overwriting" "the mint says the record was left alone"
expect_out "$HOLDER" "and names the session that owns it"
expect_out_re '^    A +substorm\.' "and the claim that makes it load bearing"
expect_out "NOT recorded" "so the promise that a bare claim finds this id is withdrawn"

# The property all of that exists to protect: the holder can still recover.
expect_eq "$(session_value -)" "$HOLDER" \
  "the holder still recovers its own id from the record"

# The other direction, which must keep working: with no live claim on the stem,
# a record is scratch and a new mint replaces it. A guard that never lets go
# would pin every stem to its first session of the day.
reset_state
FIRST="$(session_value - keogram)"
SECOND="$(session_value - keogram)"
expect_ne "$SECOND" "$FIRST" "a fresh mint on an idle stem is a new id"
expect_eq "$(cat "$SESSIONS_DIR/keogram")" "$SECOND" \
  "and it replaces the record, the ordinary case being untouched"

# Handed back, so nothing below inherits a record.
reset_state
reset_sessions

section "running-session guards on the D74 sessions namespace (TOOL-65, promotes"
echo    "IDEA-147): every guard above keys on live CLAIMS, so a session holding"
echo    "none is invisible -- which is how two agents ran one stem for a whole"
echo    "session and one of them re-derived the other's measurement from scratch"

reset_state
reset_sessions
wipe_namespace "$SANDBOX" sessions

# Seeded rather than minted, because the two properties under test are about
# the DATE the id carries: a mint can only ever produce today's.
TODAY_UTC="$(date -u +%Y%m%d)"
RUNMATE="airglow.$TODAY_UTC-000000-aaa"
OLDMATE="airglow.20200101-000000-bbb"
seed_ref "$SANDBOX" "sessions/$RUNMATE" "session: $RUNMATE" 'stem: airglow' 'at: seeded'
seed_ref "$SANDBOX" "sessions/$OLDMATE" "session: $OLDMATE" 'stem: airglow' 'at: seeded'

run_as - claim A "airglow.$TODAY_UTC-120000-ccc"
expect_status 0 \
  "a claim beside a CLAIMLESS session of the same stem still succeeds (warn, never refuse: an agent that died and came back under its own stem is the documented recovery)"
expect_claim "$SANDBOX" A "and the claim really is on the board"
expect_out "$RUNMATE" \
  "the warning names today's other session on the stem -- which holds nothing, so every claim-keyed guard above it is silent"
expect_out "no claim" "and labels it as holding nothing, which IS the IDEA-147 gap"
expect_no_out "$OLDMATE" \
  "a session from another day is not today's: scope is the DATE inside the id (a string compare -- bash 3.2 has no date arithmetic)"

# The duplicate-owner warning is the one this sits beside, and it must not be
# what fired: no claim existed, so it had nothing to see.
expect_no_out "already holds" \
  "and the pre-existing duplicate-owner guard stayed silent, so this is a NEW signal rather than the old one re-worded"

reset_state
run_as - claim C "corona.$TODAY_UTC-120000-ddd"
expect_status 0 "a claim under a different stem"
expect_no_out "$RUNMATE" "a session on another stem is not reported: the guard keys on the stem, like every other ownership question (D33)"

reset_state
run_as - claim A "$RUNMATE"
expect_status 0 "claiming AS that very session"
expect_no_out "another session under stem" \
  "your own id is excluded, or the warning would fire on every claim any session ever makes"

section "and the same fact is available BY TOOL, not only at claim time:"
echo    "'is somebody else on my stem right now?' is one command"

reset_state
run_as - mine airglow
expect_status 0 "mine for a stem"
expect_out "sessions recorded on the board today" "lists today's sessions beside the claims"
expect_out "$RUNMATE" "including the claimless one no claim listing can show"
expect_no_out "$OLDMATE" "and only today's"
expect_out "no session END event" \
  "saying what 'today' can and cannot mean, since D74 ships visibility and not lifecycle"

"$TASK" claim A "$RUNMATE" >/dev/null 2>&1
run_as - mine airglow
expect_out "holds A" \
  "a session that DOES hold a claim is labelled with it, so 'me, an hour ago' stays distinguishable from 'someone else'"

reset_state
run_as - claims
expect_status 0 "claims with no live claim at all"
expect_out "no live claims" "still leads with its own answer, unchanged"
expect_out "hold NO claim" \
  "and the one command the run-mode menu reads now says how many agents it cannot see"
expect_out "task.sh mine" "pointing at the command that lists them"

"$TASK" claim A "$RUNMATE" >/dev/null 2>&1
run_as - claims
expect_no_out "hold NO claim" \
  "and the note stays quiet when every session today is accounted for by a claim"

section "a dep added to a row a live claim holds (IDEA-147's SECOND shape: F1"
echo    "was flipped to blocked six minutes into someone else's claim, and"
echo    "'status' prints such a row as a plain 'claimed')"

reset_state
# Seeded directly, because `claim` REFUSES a blocked row -- which is the point:
# B was claimable when it was claimed, and the edge to A appeared afterwards.
seed_ref "$SANDBOX" claims/B 'task: B' "owner: $RUNMATE" \
  'started: 2026-08-11T00:00:00Z' "epoch: $(date +%s)" 'nonce: seed-selftest'
run lint
LINT_RC_BLOCKED="$STATUS"
expect_out "live claims on BLOCKED rows" "lint reports the held row that stopped being claimable"
expect_out "waiting on: A" "and names the dependency that flipped it"
expect_out "$RUNMATE" "and the holder nothing else will tell"

drop_ref "$SANDBOX" claims/B
run lint
expect_eq "$LINT_RC_BLOCKED" "$STATUS" \
  "the report is NOT a finding -- same exit code with and without it, because a finding would redden every session's D18 queue report until an unrelated agent released a claim"
expect_no_out "live claims on BLOCKED rows" "and nothing is said when no claim is held at all"

reset_state
"$TASK" claim A "$RUNMATE" >/dev/null 2>&1
run lint
expect_no_out "live claims on BLOCKED rows" \
  "nor when the held row's deps are met: the report is about rows that MOVED, not about claims"

# Handed back, so nothing below inherits a session or a claim.
reset_state
reset_sessions
wipe_namespace "$SANDBOX" sessions

section "no aurora-* temp survives a command (TOOL-388): the board/verify/"
echo    "rebase mktemps were removed at their call sites, including the exit"
echo    "paths that used to strand the very log a refusal printed"

# A PRIVATE TMPDIR per assertion set: the suite's own sandbox trap correctly
# reaps aurora-selftest.* (that half is not the leak), so what these commands
# leave behind in a scratch dir is exactly the board/verify/rebase class --
# and on the pre-fix script this section is red, because every board_sync
# leaked its fetch-error temp and every red `done` stranded the log it printed.
# (-mindepth 1: the scratch dir's own name matches aurora-*, so a bare find
# would count the container itself -- measured red on the FIXED script.)
SCRATCH_TMP="$(mktemp -d "${TMPDIR:-/tmp}/aurora-tmpcheck.XXXXXX")"
trap 'rm -rf "$SCRATCH_TMP"' EXIT

# Read-only commands (each pays board_sync, the ~2-per-invocation leak).
TMPDIR="$SCRATCH_TMP" "$TASK" status >/dev/null 2>&1 || true
TMPDIR="$SCRATCH_TMP" "$TASK" next   >/dev/null 2>&1 || true
TMPDIR="$SCRATCH_TMP" "$TASK" lint   >/dev/null 2>&1 || true
expect_eq "$(find "$SCRATCH_TMP" -mindepth 1 -name 'aurora-*' | wc -l | tr -d ' ')" "0" \
  "status/next/lint leave no aurora-* temp behind (board_sync's fetch temp)"

# A RED done: the refusal path used to exit with the gate log still on disk.
reset_state
write_crate test_fail
"$TASK" claim A corona >/dev/null 2>&1
TMPDIR="$SCRATCH_TMP" "$TASK" "done" A corona >/dev/null 2>&1 || true
expect_eq "$(find "$SCRATCH_TMP" -mindepth 1 -name 'aurora-*' | wc -l | tr -d ' ')" "0" \
  "a refused 'done' removes the verify log its refusal printed"
reset_state

rm -rf "$SCRATCH_TMP"

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 2 of $CHUNK_COUNT: $(chunk_label 2) (sequential, --jobs 1)" >&2; fi

# --------------------------------------------- done: the citations leg (TOOL-11)
#
# `done` runs scripts/check_citations.sh on EVERY completion (D23 item 6), so
# from here on the sandbox needs both the checker and a PLAN.md for it to read.
# It is installed HERE, immediately before the first `done` that reaches a
# verification leg, rather than at sandbox setup: `show`'s cross-reference scan
# is asserted silent with no PLAN.md present, and that assertion would have been
# satisfied for the wrong reason if a fixture plan had existed from the start.
#
# The installer itself lives in the prelude (TOOL-107), because it is also what
# `chunk_prologue` runs for every chunk after this one: under `--jobs` the later
# chunks are separate processes that never execute this line, and `done` is the
# first thing most of them do.
install_citations_fixture

section "mine / release / done accept a claim made by ANOTHER SESSION of the"
echo    "same stem -- an agent that died and came back is the case, not an edge"

reset_state
"$TASK" claim A airglow.20260807-101500-1f3 >/dev/null 2>&1

run_as - mine airglow
expect_status 0 "mine <stem> finds a claim made by a session of that stem"
expect_out "airglow.20260807-101500-1f3" "and prints the SESSION that holds it, not the stem"

run_as - mine airglow.20260807-142200-9ab
expect_out "A " "mine <another session of the stem> finds it too"

run_as - mine corona.20260807-142200-9ab
expect_out "no active claims" "a different stem is still filtered out"

# AURORA_AGENT is read when no argument is given, and it must be split the same
# way -- otherwise the no-argument form, which is the one an agent actually
# types, would be the one place the stem rule did not apply.
run_as airglow.20260807-142200-9ab mine
expect_out "airglow.20260807-101500-1f3" "mine with no argument splits AURORA_AGENT too"

run_as - release A
expect_status 0 "release accepts a claim another session of the stem made"
expect_no_claim "$SANDBOX" A "and the claim ref is gone"

reset_state
write_crate green
"$TASK" claim A airglow.20260807-101500-1f3 >/dev/null 2>&1
run_as - "done" A
expect_status 0 "done accepts a claim another session of the stem made"
if [[ -f "$DONE_DIR/A" ]]; then
  OUT="$(cat "$DONE_DIR/A")"; STATUS=0
  expect_out "owner: airglow.20260807-101500-1f3" \
    "the completion marker records WHICH SESSION finished it (D33's room for IDEA-70/D28)"
fi

section "done and release WARN when the claim is someone else's, and NEVER"
echo    "refuse (TOOL-40): claim has checked identity since D53, these two read"
echo    "no owner at all, so a mistyped id silently finishes another agent's task"

# Stderr is captured SEPARATELY throughout this section, for the reason the
# TOOL-7 section captures it separately: `done` writes the id, the completion
# and the newly-unblocked rows to stdout, so a merged capture could satisfy an
# assertion about the warning's content without the warning existing at all.
# It also pins the requirement that these go to stderr rather than into the
# output an agent pastes into a report.
OWNER_ERR="$SANDBOX/owner-stderr"

run_split() { # run_split <agent|-> <args...>   -- stdout in OUT, stderr in OWNER_ERR
  local agent="$1"; shift
  if [[ "$agent" == "-" ]]; then
    # shellcheck disable=SC2046
    OUT="$(env -u AURORA_AGENT $(stub_env) "$TASK" "$@" 2>"$OWNER_ERR")"
  else
    # shellcheck disable=SC2046
    OUT="$(env AURORA_AGENT="$agent" $(stub_env) "$TASK" "$@" 2>"$OWNER_ERR")"
  fi
  STATUS=$?
}

owner_err() { OUT="$(cat "$OWNER_ERR")"; STATUS=0; }

# Direction one: a different stem. The exit code is the lesser half here --
# what matters is that the lock is really gone, because stale-claim takeover is
# the documented recovery from an agent that died mid-task and is performed BY
# DEFINITION by an agent that does not own the claim.
reset_state
reset_sessions
"$TASK" claim A airglow.20260807-101500-1f3 >/dev/null 2>&1

run_split - release A corona.20260808-090000-abc
expect_status 0 "release by a different stem still succeeds (warn, not refuse)"
expect_no_claim "$SANDBOX" A "and the ref is really gone: takeover is not blocked"
owner_err
expect_out "not by you" "release warns that the claim was another agent's"
expect_out "airglow.20260807-101500-1f3" "the warning names the OWNER in full"
expect_out "corona.20260808-090000-abc" "and the CALLER, so 'which of us is wrong' is answerable"

# Direction two, and the case that must stay green: D33's died-and-came-back
# agent holds its previous session's claim. Ownership keys on the stem
# everywhere else, so comparing full session ids here would warn on every
# recovered agent -- and a warning that fires on the normal case is one nobody
# reads.
reset_state
"$TASK" claim A airglow.20260807-101500-1f3 >/dev/null 2>&1
run_split - release A airglow.20260808-142200-9ab
expect_status 0 "release by another SESSION of the owning stem still succeeds"
owner_err
expect_no_out "not by you" "and says nothing: one stem is one agent, whatever the session (D33)"

# The same pair for `done`, which is the destructive half: it writes a permanent
# marker as well as dropping the lock.
reset_state
write_crate green
"$TASK" claim A airglow.20260807-101500-1f3 >/dev/null 2>&1
run_split - "done" A corona.20260808-090000-abc
expect_status 0 "done by a different stem still completes (warn, not refuse)"
expect_file "$DONE_DIR/A" "and the completion marker is written"
owner_err
expect_out "not by you" "done warns that the claim was another agent's"
expect_out "airglow.20260807-101500-1f3" "naming the owner"
expect_out "corona.20260808-090000-abc" "and the caller"

reset_state
write_crate green
"$TASK" claim A airglow.20260807-101500-1f3 >/dev/null 2>&1
run_split - "done" A airglow.20260808-142200-9ab
expect_status 0 "done by another session of the owning stem completes"
owner_err
expect_no_out "not by you" "and stays silent -- the D33 case asserted above, still green"

# The caller is resolved the way `claim` resolves it: argument, then
# AURORA_AGENT, then the ONE session recorded today. Both fallbacks are checked,
# because the argument form is the one an agent is least likely to type.
reset_state
reset_sessions
"$TASK" claim A airglow.20260807-101500-1f3 >/dev/null 2>&1
run_split corona.20260808-090000-abc release A
expect_status 0 "release with the caller in AURORA_AGENT only"
owner_err
expect_out "not by you" "AURORA_AGENT is read when no argument is given"

reset_state
reset_sessions
MINTED_C="$(session_value - substorm)"
"$TASK" claim A airglow.20260807-101500-1f3 >/dev/null 2>&1
run_split - release A
expect_status 0 "release with neither argument nor environment"
owner_err
expect_out "$MINTED_C" "the one session recorded today is the last resort, exactly as in claim"

# ...and where resolution finds nothing, it says NOTHING. Two sessions recorded
# today is this repo's normal state, and `claim` refuses that ambiguity because
# it is about to write an owner; these two are only reporting, so the ambiguous
# case must cost silence rather than a completion.
reset_state
reset_sessions
session_value - substorm >/dev/null
session_value - keogram >/dev/null
"$TASK" claim A airglow.20260807-101500-1f3 >/dev/null 2>&1
run_split - release A
expect_status 0 "an unresolvable caller does not block the release"
expect_no_claim "$SANDBOX" A "the claim ref is still gone"
owner_err
expect_no_out "not by you" "and nothing is claimed about a caller that could not be resolved"
reset_sessions

# The owner argument must not weaken the argument checking `done` already had:
# a mistyped FLAG must stay a usage error rather than fall through and be read
# as the caller.
reset_state
write_crate green
"$TASK" claim A corona >/dev/null 2>&1
run "done" A --frce "a typo, not a caller"
expect_status 2 "a mistyped option is still a usage error, not an owner"
expect_no_file "$DONE_DIR/A" "and nothing is completed by a typo"
run "done" A corona extra-word
expect_status 2 "two bare words is a usage error: only one of them can be the caller"
expect_no_file "$DONE_DIR/A" "and again nothing is completed"

# An unclaimed row has no owner to compare against, so the only thing said is
# the pre-existing "was not claimed" line.
reset_state
run_split - release C corona.20260808-090000-abc
expect_status 0 "releasing an unclaimed row is still not an error"
expect_out "was not claimed" "and reports exactly that"
owner_err
expect_no_out "not by you" "with no owner to mismatch against, there is nothing to warn about"

section "display keeps the FULL session -- printing only the stem would discard"
echo    "exactly what the suffix was added for"

reset_state
"$TASK" claim A airglow.20260807-101500-1f3 >/dev/null 2>&1
run status
expect_out "airglow.20260807-101500-1f3" "status prints the full session id"
run show A
expect_out "owner: airglow.20260807-101500-1f3" "show prints the full session id"

section "claim warns when a LIVE claim owns a file you are about to edit (TOOL-7:"
echo    "a dep edge orders the ROWS, not the SESSIONS)"

reset_state
"$TASK" claim A substorm >/dev/null 2>&1

# Stderr is captured SEPARATELY here on purpose. `claim` ends by calling `show`,
# whose stdout already contains "files: crate/src/lib.rs" -- so a merged capture
# would pass the "names the shared file" assertion whether or not the warning
# said anything, and the check would be vacuous. This also pins the requirement
# that the warning goes to stderr.
CLAIM_ERR="$SANDBOX/claim-stderr"

OUT="$("$TASK" claim D corona 2>"$CLAIM_ERR")"; STATUS=$?
expect_status 0 "claim with a colliding live claim still succeeds (warn, not refuse)"
expect_out "CLAIMED D by corona" "the claim itself goes through"

OUT="$(cat "$CLAIM_ERR")"; STATUS=0
expect_out "shares files with a LIVE claim" "claim warns about the collision, on stderr"
expect_out "crate/src/lib.rs" "the warning names the shared file"
expect_out "substorm" "the warning names the other owner"

# Non-vacuity: the warning must be caused by the shared FILE, not merely by
# another claim existing. C owns a file nobody else does.
OUT="$("$TASK" claim C australis 2>"$CLAIM_ERR")"; STATUS=$?
expect_status 0 "claim a task with no shared files"
expect_out "CLAIMED C by australis" "the claim goes through"
OUT="$(cat "$CLAIM_ERR")"; STATUS=0
expect_no_out "shares files with a LIVE claim" "no collision warning when files are disjoint"

# And it must be the LIVE claim that matters, not the static graph: with nothing
# else claimed, the same row on the same graph must be silent.
reset_state
OUT="$("$TASK" claim D corona 2>"$CLAIM_ERR")"; STATUS=$?
expect_status 0 "claim D with nothing else live"
OUT="$(cat "$CLAIM_ERR")"; STATUS=0
expect_no_out "shares files with a LIVE claim" "no warning when the overlapping row is unclaimed"

section "next -> exit 3 when nothing is available (a meaningful code:"
echo    "flattening it to 0 makes an idle board look like work)"

reset_state
"$TASK" claim A corona >/dev/null 2>&1
"$TASK" claim C australis >/dev/null 2>&1
"$TASK" claim RECUR-X keogram >/dev/null 2>&1
"$TASK" claim D substorm >/dev/null 2>&1
run next
expect_status 3 "next with everything claimed or blocked"
expect_out "NOTHING AVAILABLE" "next says so explicitly"
expect_out "Do NOT invent work" "next warns against inventing work"

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 3 of $CHUNK_COUNT: $(chunk_label 3) (sequential, --jobs 1)" >&2; fi

section "TOOL-73: status collapses the DONE MAJORITY to one line, --full"
echo    "restores it, and next's idle-board fallback shows no done row at all"

# Markers are written directly here rather than driven through `done`. This is
# a DISPLAY check -- what prints, what is withheld, what the count says -- and
# routing it through the gate would run cargo three times to prove something
# about printf. `is_done` reads exactly this: the marker's existence.
reset_state
marker() { # marker <id> [forced]
  {
    echo "owner: corona"
    echo "finished: 2026-08-11T00:00:00Z"
    if [[ "${2:-}" == "forced" ]]; then
      echo "forced: yes"
      echo "reason: fixture"
    fi
  } > "$DONE_DIR/$1"
}
# C and D, deliberately NOT A: A is B/SH/TS's dependency, and completing it
# would turn the blocked rows available -- leaving no not-done row whose
# detail could prove the collapse touches done rows only.
marker C forced
marker D

run status
expect_status 0 "status with done rows on the board"
expect_out "graph: 7 rows (5 live, 2 done)" "the header names the closure input size (TOOL-400)"
# The wave column prints the derived depth (TOOL-340): B depends on A, so its
# depth is 1; C and D have no deps, so theirs is 0.
expect_out_re '^B +1 +blocked' "a not-done row still prints in full"
expect_out "waiting on: A" "...with its detail intact -- the collapse is of DONE rows only"
expect_no_out_re '^C +0 +done' "a done row does not print"
expect_no_out_re '^D +0 +done' "nor a second one"
expect_out "plus 2 done rows" "the summary line carries the TRUE done count"
expect_out "status --full" "and names the flag that lists them"
expect_out "FORCED past a failing verify: C" "a FORCED completion is named, not swallowed by the collapse"

run status --full
expect_status 0 "status --full"
expect_out_re '^C +0 +done' "--full restores the done rows"
expect_out_re '^D +0 +done' "...all of them"
expect_out_re '^B +1 +blocked' "and still prints the not-done rows"
expect_no_out "plus 2 done rows" "no collapse line when nothing was collapsed"
expect_out "graph: 7 rows (5 live, 2 done)" "--full prints the same header (TOOL-400)"

# Non-vacuity for the count: it is counted, not a constant. One fewer marker
# must move it, or the line is decoration (TOOL-49's lesson, same shape).
rm -f "$DONE_DIR/D"
run status
expect_out "graph: 7 rows (6 live, 1 done)" "the header's live/done split follows the board too (TOOL-400)"
expect_out "plus 1 done row," "the count follows the board"
expect_no_out "1 done rows" "...and agrees with itself grammatically"
expect_no_out "plus 2 done rows" "the earlier figure is gone -- nothing carried over"
marker D

run status --bogus
expect_status 2 "status with an unknown flag is a usage error"
expect_out "usage: scripts/task.sh status [--full]" "...and says what it accepts"

# The idle board is the state this fallback prints in, and it is most of the
# time: every remaining row claimed or blocked. It used to re-print the whole
# table -- the done majority twice over when `status` followed.
"$TASK" claim A corona >/dev/null 2>&1
"$TASK" claim RECUR-X keogram >/dev/null 2>&1

run next
expect_status 3 "next still returns 3 on an idle board (the exit code is unchanged)"
expect_out "NOTHING AVAILABLE" "the banner is unchanged"
expect_no_out_re '^C +0 +done' "the fallback shows no done row"
expect_no_out_re '^D +0 +done' "not one"
expect_out_re '^A +0 +claimed' "it shows the claimed frontier"
expect_out "corona" "...with the owner, which is what a waiting agent needs"
expect_out_re '^B +1 +blocked' "and the blocked rows, which is what unblocks next"

run next --full
expect_status 3 "next --full also returns 3"
expect_out_re '^C +0 +done' "--full restores the whole table under the banner"

run next --bogus
expect_status 2 "next with an unknown flag is a usage error"
expect_out "usage: scripts/task.sh next [--full]" "...and says what it accepts"

reset_state

section "done, success path, end to end -- the check TOOL-5's mktemp bug"
echo    "would have failed on before any verification leg even ran"

# REAL cargo (TOOL-104): the green path whole -- leg order, counted totals,
# the SKIPPED-vs-OK wasm line -- is the subject here.
use_real_cargo
reset_state
write_crate green
"$TASK" claim A corona >/dev/null 2>&1
run "done" A
expect_status 0 "done on a green tree"
expect_out "tests      OK" "done ran the test leg"
expect_out "clippy     OK" "done ran the clippy leg"
expect_out "fmt        OK" "done ran the fmt leg"
expect_out "citations  OK" "done ran the citations leg (D23 item 6: always on)"
expect_out "DONE A" "done confirms completion"

# TOOL-74: the leg order itself, on the GREEN path. The gate's OK lines are the
# only public record of which check ran when, and a green gate must be
# byte-identical to the old one apart from this position.
expect_out_before '^  citations  OK' '^  tests      OK' \
  "the citations leg runs FIRST, before the cargo legs (TOOL-74)"
expect_out_before '^  tests      OK' '^  clippy     OK' \
  "and the Rust legs keep their own order behind it -- tests before clippy"
expect_out_before '^  clippy     OK' '^  fmt        OK' \
  "clippy before fmt"

# The test total D41 makes mandatory in SESSIONS.md, which `done` withheld until
# TOOL-49: it printed "tests OK" and deleted the log, so the figure had to be
# re-measured in a tree several agents are editing, or copied from another run.
# The fixture crate has exactly one test, so the expected sentence is known
# exactly -- including the per-target breakdown, which is the form SESSIONS.md
# entries are written in.
expect_out_re '^  tests      OK  -- 1 test passes \(1 lib' "the tests leg prints the total it just measured, per target"
expect_out "0 doc" "a zero-count target stays in the breakdown -- a binary that stops running tests shows nowhere else"
expect_out "do not re-run cargo test" "the closing block repeats the total beside the SESSIONS.md duty"

# A is a Rust-only row, so the SCOPED legs must not have fired. Asserted on the
# leg labels rather than the words: the closing message and the unblocked list
# both name SH, whose title contains the word "shell".
expect_no_out_re '^  shellcheck ' "a Rust-only row does not run the shellcheck leg"
expect_no_out_re '^  selftest ' "a Rust-only row does not run the selftest leg"
expect_no_out_re '^  typecheck ' "a Rust-only row does not run the typecheck leg"
expect_no_out "node_modules" "a Rust-only completion never mentions Node (D23 item 3)"

# The closing message names the convention that EXISTS for this id (IDEA-97).
# `A` has both a checkbox and a section, so both are named, with their lines.
expect_out "tick the checkbox at PLAN.md:" "closing message names A's checkbox"
expect_out "to the heading at PLAN.md:" "closing message names A's own section"
if [[ "$WASM_READY" -eq 1 ]]; then
  expect_out "wasm       OK" "done ran the wasm32 leg"
else
  skip "wasm32 target not installed: wasm leg reports SKIPPED"
fi
expect_file "$DONE_DIR/A" "done writes the completion marker"
# D75: the claim survives `done` -- it is released at `land`, when the marker
# is actually visible on the integration line. A released claim plus an
# unlanded marker would read as claimable from every other checkout.
expect_claim "$SANDBOX" A "done KEEPS the claim until land (D75)"
expect_out "claim stays yours until 'land'" "and says so beside DONE"

if [[ -f "$DONE_DIR/A" ]]; then
  OUT="$(cat "$DONE_DIR/A")"; STATUS=0
  expect_out "owner: corona" "marker records the owner"
  expect_out "finished: " "marker records the finish time"
  expect_no_out "forced: yes" "a clean completion is not marked forced"
fi

run status --full
# A regex, not a fixed string: this used to hard-code the exact column padding,
# so widening the id column for RECUR-IDEAS (IDEA-7) turned it red for a reason
# that has nothing to do with what it is checking.
#
# `--full` since TOOL-73: the plain view collapses done rows to a count, and
# the row-level assertion belongs to the view that still prints rows. That the
# plain view accounts for the SAME completion is asserted in TOOL-73's own
# section below.
expect_out_re '^A +0 +done' "status --full shows the task done"
expect_no_out "FORCED" "a clean completion carries no FORCED flag"

run next
expect_status 0 "next after a completion"
expect_out "B (wave 1)  --  Beta" "completing A unblocked B"

run "done" A
expect_status 0 "done on an already-done task is a no-op"

run claim A corona
expect_status 1 "claim a completed task"

section "the test total is COUNTED from this run, not a constant (TOOL-49):"
echo    "three tests in the crate must print three, or the figure SESSIONS.md"
echo    "quotes is decoration"

reset_state
write_crate green_three
"$TASK" claim A corona >/dev/null 2>&1
run "done" A
expect_status 0 "done on the three-test crate"
expect_out_re '^  tests      OK  -- 3 tests pass \(3 lib' "the total moved with the crate, and pluralised"
expect_no_out "1 test passes" "the one-test figure is gone -- nothing carried over"
write_crate green
use_stub_cargo   # TOOL-104: the ideas-report cases below test bash, not legs

section "done reports the OPEN ideas rows it may have just falsified (TOOL-25,"
echo    "D34). Every case above ran with NO ideas.d/ in the sandbox, which is"
echo    "also the assertion that the scan is skipped cleanly when the queue is"
echo    "absent -- the whole done suite would have gone red otherwise"

# The sandbox gains an idea queue only for these cases, and gives it back
# after, so nothing below inherits it.
reset_state
write_crate green
write_idea_rows "$SANDBOX/.aurora" \
  'IDEA-1|open|tester|a premise keyed to A, which is about to be done|-' \
  'IDEA-2|rejected|tester|also names A, but has already been triaged|no longer true' \
  'IDEA-3|open|tester|names crate/src/lib.rs, the file A owns|-' \
  'IDEA-4|open|tester|names neither, and must not appear|-'
"$TASK" claim A corona >/dev/null 2>&1
run "done" A
expect_status 0 "done still succeeds with an ideas.d/ present"
expect_out "may have just gone stale" "done reports the rows its completion may have falsified"
expect_out "IDEA-1" "an OPEN row naming the finished id is reported"
expect_out "IDEA-3" "an OPEN row naming a FILE the finished task owns is reported"
expect_no_out "IDEA-2" "a row that has already been triaged is NOT reported -- it cannot go stale"
expect_no_out "IDEA-4" "a row naming neither the id nor its files is not reported"
expect_out "corrected <YYYY-MM-DD>" "and the report states D34's correction form"
expect_out "do not set a status" "and says this is not triage"

# Silence is the correct output, not a cheerful nothing-to-do line: `done`
# already prints four verification legs and the unblocked list, and a fifth
# always-on block is what makes agents stop reading the ones that matter.
reset_state
write_crate green
write_idea_rows "$SANDBOX/.aurora" \
  'IDEA-1|open|tester|names nothing this task owns|-'
"$TASK" claim C corona >/dev/null 2>&1
run "done" C
expect_status 0 "done on a task no open idea names"
expect_no_out "may have just gone stale" "prints nothing at all rather than a nothing-to-do line"

rm -rf "$SANDBOX/.aurora/ideas.d"

section "done, refusal paths -- one per verification leg"

# REAL cargo (TOOL-104): one refusal per leg, and each leg's real output.
use_real_cargo
for mode in test_fail clippy_fail fmt_fail; do
  reset_state
  write_crate "$mode"
  "$TASK" claim A corona >/dev/null 2>&1
  run "done" A
  expect_status 1 "done refuses on $mode"
  expect_out "REFUSING to mark 'A' done" "$mode refusal is explicit"
  expect_no_file "$DONE_DIR/A" "$mode writes no completion marker"
  expect_claim "$SANDBOX" A "$mode keeps the claim (the work is not finished)"
  if [[ "$mode" == "fmt_fail" ]]; then
    # The advice flipped with D75: a session's tree is its own (workspace, or
    # a primary with no co-tenant), so crate-wide `cargo fmt` is exactly right
    # and D35's leaf-file rule died with the shared tree it guarded.
    expect_out "cargo fmt --manifest-path" "the fmt refusal advises crate-wide fmt (safe since D75)"
    expect_no_out "NOT crate-wide" "the shared-tree caveat died with the shared tree"
  fi
done

section "done names the offending file (TOOL-5) and the other live claims"
echo    "(TOOL-3), so a refusal caused by a neighbour is attributable"

reset_state
write_crate clippy_fail
"$TASK" claim A corona >/dev/null 2>&1
run "done" A
expect_out "Files named in the output:" "refusal lists offending files"
expect_out "crate/src/lib.rs" "offending file is repo-relative, not manifest-relative"
expect_out "No other claims are live" "solo refusal is attributed to the reader"

# The trap TOOL-3 hit three times: a completed task's claim is gone, so the
# foreign claim must be on a DIFFERENT, still-claimed task.
"$TASK" claim C substorm >/dev/null 2>&1
run "done" A
expect_out "Other agents hold claims right now:" "refusal names concurrent claims"
expect_out "substorm" "refusal names the other owner"
expect_out "crate/src/c.rs" "refusal names the other owner's files"
use_stub_cargo   # TOOL-104: refusal-per-leg and span coverage ends here

section "wasm32 leg: host-green, wasm-red must still refuse (without this the"
echo    "check could be silently inert, which is TOOL-4's non-vacuity proof)"

if [[ "$WASM_READY" -eq 1 ]]; then
  # REAL cargo (TOOL-104): host-green/wasm-red is the leg itself.
  use_real_cargo
  reset_state
  write_crate wasm_fail
  if cargo test --manifest-path "$SANDBOX/crate/Cargo.toml" >/dev/null 2>&1; then
    pass "host cargo test passes on the wasm-only breakage"
  else
    fail "host cargo test passes on the wasm-only breakage"
  fi
  "$TASK" claim A corona >/dev/null 2>&1
  run "done" A
  expect_status 1 "done refuses a breakage only the wasm32 build can see"
  expect_out "wasm32 build" "refusal identifies the wasm leg"
  expect_no_file "$DONE_DIR/A" "wasm-only breakage writes no marker"
else
  skip "wasm32 target not installed: cannot test the wasm leg"
fi
use_stub_cargo   # TOOL-104: citations cases below refuse before any cargo leg

section "the citations leg is NON-VACUOUS (TOOL-11, D23 item 6): the leg exists"
echo    "because 0.6a's done printed four OKs while a mid-flight rename had"
echo    "already broken a PLAN.md anchor, so it must go red on exactly that"

reset_state
write_crate green
write_sandbox_plan broken
"$TASK" claim C corona >/dev/null 2>&1
run "done" C
expect_status 1 "done refuses when a PLAN.md anchor no longer resolves"
expect_out "citations" "the refusal identifies the citations leg"
expect_no_file "$DONE_DIR/C" "a broken citation writes no completion marker"
expect_claim "$SANDBOX" C "a broken citation keeps the claim"

# TOOL-74's actual saving, asserted where it is observable without a clock: a
# red anchor refuses with NO cargo leg having reported at all. Under the old
# bottom-of-the-chain order this same refusal printed four OK lines above it,
# each one a build the session had paid for and would pay for again.
expect_no_out_re '^  (tests|clippy|fmt|wasm) ' \
  "and refuses before any cargo leg has run -- the ~2s check no longer waits on the ~60s ones (TOOL-74)"

write_sandbox_plan clean
reset_state
write_crate green
"$TASK" claim C corona >/dev/null 2>&1
run "done" C
expect_status 0 "and passes again once the anchor resolves"
# C's fixture section has no checkbox, which is the shape every TOOL row has.
# Naming a checkbox here is the defect IDEA-97 recorded: the instruction had no
# referent for a third of the board.
expect_out "to the heading at PLAN.md:" "closing message names C's dated-heading convention"
expect_no_out "tick the checkbox" "and does NOT invent a checkbox C has not got"

section "done names the PLAN.d brief when the row has one (D71): after the A4"
echo    "split the fragment is the brief's home, and the closing message points"
echo    "at the file the finishing agent must date -- beside any PLAN.md marker"

reset_state
write_crate green
mkdir -p "$SANDBOX/PLAN.d"
printf '%s\n' '### C -- gamma brief, one file per id since D71' 'Brief prose, no citation.' \
  > "$SANDBOX/PLAN.d/C.md"
"$TASK" claim C corona >/dev/null 2>&1
run "done" C
expect_status 0 "done with a PLAN.d brief present"
expect_out "to the heading at PLAN.d/C.md:1" "the fragment heading is the named target"
expect_out "to the heading at PLAN.md:" "and C's pre-D71 PLAN.md section is still named beside it"
rm -rf "$SANDBOX/PLAN.d"

section "a break in a file the row does NOT own, that a LIVE claim DOES, is a"
echo    "different refusal with a different exit code (TOOL-47). Both directions"
echo    "are asserted: the whole risk of this feature is telling an agent that"
echo    "its own broken code is somebody else's problem"

# The shape TOOL-31 and TOOL-40 each measured: C owns crate/src/c.rs and has
# broken nothing; D holds a live claim on crate/src/lib.rs, which is red.
reset_state
write_crate clippy_fail
"$TASK" claim C corona >/dev/null 2>&1
"$TASK" claim D substorm >/dev/null 2>&1
run "done" C
expect_status 4 "a wholly foreign breakage refuses with the distinct code"
expect_out "NOT YOUR BREAK" "and says so"
expect_out_re "^NOT YOUR BREAK" "on the FIRST line -- the complaint was that it came fifth"
expect_out_re "crate/src/lib\.rs +D +\(substorm\)" "naming the file, the row that owns it and its owner"
expect_out "--wait" "and offering the way through"
expect_no_out "re-run with: --force" "and NOT offering --force for a timing collision"
expect_no_file "$DONE_DIR/C" "a foreign breakage writes no completion marker"
expect_claim "$SANDBOX" C "and keeps the claim"

# The converse, and the one that must never regress: A OWNS the broken file.
# D is still live and also owns it, so the only thing separating this case from
# the one above is the finishing row's own files: column.
reset_state
write_crate clippy_fail
"$TASK" claim A corona >/dev/null 2>&1
"$TASK" claim D substorm >/dev/null 2>&1
run "done" A
expect_status 1 "a breakage in a file the row OWNS still refuses exactly as before"
expect_no_out "NOT YOUR BREAK" "and is never excused, even with a live claim over the same file"
expect_out "REFUSING to mark 'A' done" "the refusal is the unchanged one"

# No live claim owns the broken file (TOOL-63's rider): still a refusal --
# absence of a claimant proves nothing, so no marker and no NOT-YOUR-BREAK
# affirmation -- but said DISTINCTLY from "your own work is red", because the
# recovery differs. F4a measured the old shape: red in a DONE row's test file
# while a live neighbour's in-flight edit was the cause, exit 1, and the only
# printed way out was the --force that forges an overridden-gate marker.
reset_state
write_crate clippy_fail
"$TASK" claim C corona >/dev/null 2>&1
run "done" C
expect_status 5 "an unowned breakage refuses with its OWN code -- not excused, not 'yours' either"
expect_out "RED OUTSIDE EVERY LIVE CLAIM" "and says which case this is"
expect_out_re "^RED OUTSIDE EVERY LIVE CLAIM" "on the FIRST line, where TOOL-47 put the verdict"
expect_out_re "crate/src/lib\.rs +\(no live claim\)" "naming the file and its unheld state"
expect_no_out "NOT YOUR BREAK" "and claims no attribution it cannot support"
expect_out "--wait" "the wait is offered -- a neighbour's in-flight tree is one of the two readings"
expect_out "Do NOT --force this" "and the override is refused for it, which was the whole complaint"
expect_no_file "$DONE_DIR/C" "an unheld breakage writes no completion marker"
expect_claim "$SANDBOX" C "and keeps the claim"

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 4 of $CHUNK_COUNT: $(chunk_label 4) (sequential, --jobs 1)" >&2; fi

section "--wait: the supported way through, and it waits on nothing else"

# This section drives the ONE constant the sandbox copy rewrites (TOOL-101; the
# sed sits beside the copy at the top of this file). Both halves of that trade
# are asserted here, because a suite that got faster by quietly ceasing to test
# the shipped value would be the worse bargain -- and because this is where a
# reader wondering why the section is quick will look.
expect_eq "$(grep -c '^WAIT_POLL_SECS=15$' "$SCRIPT_UNDER_TEST")" "1" \
  "the script under test still declares the production poll, WAIT_POLL_SECS=15"
expect_eq "$(grep -c "^WAIT_POLL_SECS=$SANDBOX_POLL_SECS\$" "$TASK")" "1" \
  "and the copy these cases drive polls at ${SANDBOX_POLL_SECS}s instead"
# 6, not 4: the two delay rewrites TOOL-101 pinned PLUS TOOL-102's cache-home
# rewrite beside them (its own assertion, at the rewrite site, says why).
expect_eq "$(diff "$SCRIPT_UNDER_TEST" "$TASK" | grep -c '^[<>]')" "6" \
  "the two differing by the delay lines, the cache-home line, and nothing else"

# On your own break it must refuse at once rather than sleep: this is what makes
# the flag safe to pass by habit.
reset_state
write_crate clippy_fail
"$TASK" claim A corona >/dev/null 2>&1
"$TASK" claim D substorm >/dev/null 2>&1
run "done" A --wait 60
expect_status 1 "--wait on YOUR OWN break refuses immediately"
# Anchored: the dumped cargo log itself contains "waiting for other jobs to
# finish", so a bare substring test here passes or fails on someone else's prose.
expect_no_out_re '^  waiting ' "and never sleeps -- it polls a neighbour, not your code"

# --wait and --force are alternatives: accepting both would let the pair mean
# "wait, then spend the overrode-a-red-gate marker on bad timing anyway".
run "done" A --wait --force "because I say so"
expect_status 2 "--wait with --force is a usage error"
run "done" A --wait 99999
expect_status 2 "--wait beyond the ceiling is a usage error, not an all-day block"
run "done" A --wait
expect_status 1 "a bare --wait still parses (the seconds argument is optional)"

# The whole point, end to end: a foreign breakage that CLEARS completes the task
# from inside one command. The fixer fires on EVIDENCE, not on a clock
# (TOOL-107): it waits for `done` to print its first `waiting` line -- which IS
# the proof that attempt 1 ran and failed -- and only then makes the tree green,
# inside the poll sleep that follows. A clock did the same job with a five
# second margin over a gate that takes under half of one, and the margin was the
# whole cost: two of these cases were 12s of a 120s run. It is also strictly
# safer than the clock was. The old race -- write_crate landing WHILE a gate
# reads lib.rs -- could only be argued away by the size of the margin, and this
# machine gets slower the more chunks run at once (see `--jobs`).
reset_state
write_crate clippy_fail
"$TASK" claim C corona >/dev/null 2>&1
"$TASK" claim D substorm >/dev/null 2>&1
# REAL cargo (TOOL-104): the fixer's transcript cue must come from a real red
# gate's own output, or "waited" could be satisfied against canned prose.
use_real_cargo
run_waited "done" C --wait 120
use_stub_cargo
expect_status 0 "--wait completes the task once the neighbour's tree goes green"
expect_out_re '^  waiting ' "having actually waited rather than passed on the first attempt"
expect_out "attempt 2" "and re-run the WHOLE gate, not just the leg that was red"
expect_out "DONE C" "the completion is an ordinary one"
expect_file "$DONE_DIR/C" "with an ordinary marker"
if [[ -f "$DONE_DIR/C" ]]; then
  OUT="$(cat "$DONE_DIR/C")"; STATUS=0
  expect_no_out "forced: yes" "carrying no forced flag -- waiting is not overriding"
fi

# The same, for a break in NOBODY'S files (TOOL-63's rider): F4a's measured
# case was cleared by the neighbour landing, but `--wait` looped only while
# the attribution was PROVABLE, so it returned immediately and left --force as
# the printed recovery. No claim covers lib.rs here, and the wait must poll
# anyway -- the safety property is unchanged, because it still keys on the
# blamed file being outside the finishing row's own column.
reset_state
write_crate clippy_fail
"$TASK" claim C corona >/dev/null 2>&1
use_real_cargo   # TOOL-104: same transcript-cue reason as the case above
run_waited "done" C --wait 120
use_stub_cargo
expect_status 0 "--wait polls an UNHELD break too, and completes when it clears"
expect_out_re '^  waiting ' "having actually waited on a file no live claim holds"
expect_file "$DONE_DIR/C" "with an ordinary marker"

section "attribution is claimed ONLY where it is sound: the citations leg names"
echo    "PLAN.md lines, and 0.4l was refused on four anchors pointing at a path"
echo    "3.5 had just DELETED -- belonging to no claim while being entirely 3.5's"

write_sandbox_plan broken
reset_state
write_crate green
"$TASK" claim C corona >/dev/null 2>&1
"$TASK" claim D substorm >/dev/null 2>&1
run "done" C
expect_status 1 "a citations failure is never auto-attributed, even with a live neighbour"
expect_no_out "NOT YOUR BREAK" "because a PLAN.md line number cannot answer whose break it is"
expect_out "cannot be cleared or blamed automatically" "and the silence is explained rather than left to read as guilt"

# ...but the finding's FILE is printed, and the neighbour list is filtered by
# it (TOOL-256, IDEA-255). C owns crate/src/c.rs, D crate/src/d.rs; the broken
# fixture's single finding names PLAN.md, which no live claim holds -- so the
# old block naming D anyway is now one line saying "landed work", and the
# 2026-08-14 TOOL-229 shape (six innocent claims under a red none of them
# could cause) cannot recur.
expect_out "Files named in the output:" "the citations leg's findings still name their file"
expect_out "  PLAN.md" "which here is PLAN.md itself"
expect_no_out "Other agents hold claims" "and the unfiltered neighbour list is gone when the findings exclude it"
expect_out "landed work, not a neighbour" "replaced by the one-line verdict the brief fixes"
expect_no_out "  D substorm" "and D is not named as a suspect it could never have been"

# The filter NARROWS, never invents: a neighbour whose files: column covers a
# finding's file is still named, with the block otherwise unchanged (TOOL-47's
# shared-tree attribution is correct when it is true). PLAN.d/ carries no row
# in this sandbox, so `lint` ordering is not at stake in claiming one.
reset_state
write_crate green
write_sandbox_plan broken
"$TASK" claim C corona >/dev/null 2>&1
# A row owning the file the finding names, added as a bare row file -- the
# suite's write_task_rows wipes tasks.d first, and C/D must survive.
printf '%s\n' 'PL|-|PLAN.md|Phi owns the plan file on purpose' | tr '|' '\t' \
  > "$SANDBOX/.aurora/tasks.d/PL.tsv"
"$TASK" claim PL substorm >/dev/null 2>&1
run "done" C
expect_status 1 "a citations red with a claim on the finding's file still refuses"
expect_out "Other agents hold claims on files this leg's findings name:" "and that claim IS named -- the filter keeps true positives"
expect_out "  PLAN.md" "with its files: column beside it as before"
expect_no_out "landed work, not a neighbour" "and the landed-work line does not fire while a suspect is live"
"$TASK" release PL >/dev/null 2>&1
rm -f "$SANDBOX/.aurora/tasks.d/PL.tsv"
"$TASK" claim D substorm >/dev/null 2>&1

run "done" C --wait 60
expect_status 1 "--wait does not poll a leg whose findings cannot be attributed"
expect_no_out_re '^  waiting ' "so an unattributable break is never waited out"
write_sandbox_plan clean

section "the shell legs are SCOPED to the finishing row's own files (TOOL-11,"
echo    "D23). A owns only Rust and must not pay for them; SH owns a script and"
echo    "must not be able to complete without them"

# REAL cargo (TOOL-104) for this whole block, through the green-cache cases:
# these assert WHICH legs ran, and a stub would answer for the cargo half of
# the gate rather than prove it prints beside the shell legs.
use_real_cargo

# The sandbox gains the two scripts the SH row's legs read. The stub stands in
# for the real suite deliberately: `done` on a row owning a script RUNS
# task_selftest.sh, and pointing that at the real one would make this suite
# invoke itself.
#
# Both fixture bodies are written from QUOTED heredocs, the same way write_crate
# writes its Rust: a fixture that must contain an unquoted expansion cannot be
# built out of single-quoted printf arguments without shellcheck reading the
# fixture as a defect in this file.
write_fixture_script() { # write_fixture_script clean|broken
  if [[ "$1" == "clean" ]]; then
    cat > "$SANDBOX/scripts/fixture.sh" <<'EOF'
#!/usr/bin/env bash
# Fixture script for scripts/task_selftest.sh. shellcheck-clean.
set -euo pipefail
echo "${1:-}"
EOF
  else
    cat > "$SANDBOX/scripts/fixture.sh" <<'EOF'
#!/usr/bin/env bash
# Deliberately unclean: the unquoted expansion below is SC2086, a warning
# shellcheck has emitted for as long as it has existed.
set -euo pipefail
target=${1:-}
echo $target
EOF
  fi
  chmod +x "$SANDBOX/scripts/fixture.sh"
}

write_sandbox_selftest() { # write_sandbox_selftest green|red
  local code=1
  if [[ "$1" == "green" ]]; then code=0; fi
  cat > "$SANDBOX/scripts/task_selftest.sh" <<'EOF'
#!/usr/bin/env bash
# Stand-in for the real suite, so the selftest leg has something to run that is
# not this file. Its exit code is the whole fixture.
set -euo pipefail
EOF
  echo "exit $code" >> "$SANDBOX/scripts/task_selftest.sh"
  chmod +x "$SANDBOX/scripts/task_selftest.sh"
}

# SH is blocked on A, so A goes first in every case below.
unblock_sh() {
  reset_state
  write_crate green
  "$TASK" claim A corona >/dev/null 2>&1
  "$TASK" "done" A >/dev/null 2>&1
  "$TASK" claim SH corona >/dev/null 2>&1
}

if [[ "$SHELLCHECK_READY" -eq 1 ]]; then
  write_fixture_script clean
  write_sandbox_selftest green
  unblock_sh
  run "done" SH
  expect_status 0 "done on a row owning a clean script"
  expect_out "shellcheck OK" "the shellcheck leg ran for a row that owns a script"
  expect_out "selftest   OK" "the selftest leg ran for a row that owns a script"
  expect_out "scripts/task_selftest.sh" "the row's own script is checked alongside the suite"

  write_fixture_script broken
  write_sandbox_selftest green
  unblock_sh
  run "done" SH
  expect_status 1 "done refuses when the row's own script is unclean"
  expect_out "shellcheck" "the refusal identifies the shellcheck leg"
  expect_no_file "$DONE_DIR/SH" "an unclean script writes no completion marker"

  write_fixture_script clean
  write_sandbox_selftest red
  unblock_sh
  run "done" SH
  expect_status 1 "done refuses when the coordination suite is red"
  expect_out "task_selftest.sh" "the refusal identifies the selftest leg"

  # The missing-prerequisite path, reachable on a machine that HAS shellcheck:
  # the row declares a script that is not on disk. Same machinery as the
  # missing-tool refusal below -- refuse, explain, dump no log.
  write_sandbox_selftest green
  rm -f "$SANDBOX/scripts/fixture.sh"
  unblock_sh
  run "done" SH
  expect_status 1 "done refuses when a declared script is not on disk"
  expect_out "not on disk" "the refusal says which half is wrong"
  # Anchored on the leg's own label: the wasm leg legitimately prints SKIPPED on
  # a machine without the target, so a bare search for the word would assert
  # something about a different leg entirely.
  expect_no_out_re '^  shellcheck +SKIPPED' "a missing input is REFUSED, never skipped (TOOL-4's failure)"
  write_fixture_script clean
else
  skip "shellcheck not installed: cannot prove the shell legs run"
fi

if [[ "$SHELLCHECK_READY" -eq 0 ]]; then
  # The other direction, and the one D23 calls out by name: a leg the finishing
  # row OWNS must never degrade to SKIPPED. TOOL-4's wasm leg did exactly that,
  # and PLAN.md records the consequence -- every task marked done before it was
  # noticed had been verified with the gate silently disabled.
  write_fixture_script clean
  write_sandbox_selftest green
  unblock_sh
  run "done" SH
  expect_status 1 "done refuses a row owning a script when shellcheck is absent"
  expect_out "shellcheck" "the refusal names the missing tool"
  expect_no_out_re '^  shellcheck +SKIPPED' "a missing tool is REFUSED, never skipped (TOOL-4's failure)"
  expect_out "install" "the refusal names an install route"
  expect_out "D22" "and cites the decision that forbids fetching it from npm"
  expect_no_file "$DONE_DIR/SH" "a missing tool writes no completion marker"
  expect_claim "$SANDBOX" SH "a missing tool keeps the claim"
else
  skip "shellcheck installed: cannot prove the missing-tool refusal here (CI does)"
fi

section "the web leg is scoped the same way, and its prerequisites REFUSE"
echo    "rather than skip: this sandbox has no node_modules, which is exactly"
echo    "the state an agent machine is in until it has paid for one"

mkdir -p "$SANDBOX/src/lib"
echo 'export const two = 2;' > "$SANDBOX/src/lib/fixture.ts"

reset_state
write_crate green
"$TASK" claim A corona >/dev/null 2>&1
"$TASK" "done" A >/dev/null 2>&1
"$TASK" claim TS corona >/dev/null 2>&1
run "done" TS
expect_status 1 "done refuses a row owning a .ts file when the web toolchain is not ready"
expect_out ".svelte/.ts/tsconfig" "the refusal says WHY this row pays for the leg"
expect_out "install" "the refusal names an install route"
# The scoped leg must not degrade to a skip either. Anchored on the leg's own
# label for the same reason as the shellcheck case: the wasm leg legitimately
# prints SKIPPED on a machine without the target.
expect_no_out_re '^  typecheck +SKIPPED' "a missing web prerequisite is REFUSED, never skipped"
expect_no_file "$DONE_DIR/TS" "an unmet web prerequisite writes no completion marker"
expect_claim "$SANDBOX" TS "an unmet web prerequisite keeps the claim"

# A row owning only Rust must still complete on a machine with no shellcheck at
# all, which is the property D23 turns on: scope, not volume.
write_fixture_script clean
write_sandbox_selftest green
reset_state
write_crate green
"$TASK" claim A corona >/dev/null 2>&1
run "done" A
expect_status 0 "a Rust-only row completes regardless of the shell toolchain"

section "--force: an escape hatch that cannot be used quietly"

reset_state
write_crate test_fail
"$TASK" claim A corona >/dev/null 2>&1

run "done" A --force
expect_status 2 "--force without a reason"
expect_no_file "$DONE_DIR/A" "--force without a reason writes no marker"

run "done" A --nonsense
expect_status 2 "done with an unexpected argument"

run "done" A --force "neighbour holds the failing file"
expect_status 0 "--force with a reason completes"
expect_out "FORCED" "forced completion is announced loudly"
expect_file "$DONE_DIR/A" "forced completion writes a marker"

# The crate here is `test_fail`, so the tests leg produced no total at all. A
# completion that says nothing about that is how a figure from another run --
# or another tree -- ends up in SESSIONS.md as fact (TOOL-49).
expect_out "NO test total" "a forced completion says the total is missing"
expect_no_out_re 'tests pass \(' "and invents no number to fill the gap"

if [[ -f "$DONE_DIR/A" ]]; then
  OUT="$(cat "$DONE_DIR/A")"; STATUS=0
  expect_out "forced: yes" "marker records that it was forced"
  expect_out "reason: neighbour holds the failing file" "marker records the reason"
  expect_out "forced_failure: " "marker records which leg failed"
fi

run status --full
expect_out "[FORCED past a failing verify]" "status --full flags a forced completion"

# ...and the flag survives TOOL-73's collapse, which is the point of naming the
# forced ids inline: a completion that overrode a red gate must not be the one
# thing the summary hides. Asserted on the DEFAULT view, where 154 of 174 rows
# are withheld in the real repo.
run status
expect_no_out_re '^A +0 +done' "the collapsed view withholds the done row itself"
expect_out "FORCED past a failing verify: A" "but names the forced id in the summary line"

section "recurring tasks are never done (a marker is permanent, so one done"
echo    "would silently retire the row for good)"

reset_state
write_crate green
"$TASK" claim RECUR-X corona >/dev/null 2>&1
run "done" RECUR-X
expect_status 2 "done on a RECUR- task"
expect_no_file "$DONE_DIR/RECUR-X" "RECUR- task gets no completion marker"
expect_claim "$SANDBOX" RECUR-X "RECUR- claim survives the refusal"
expect_out "release RECUR-X" "refusal points at release instead"

run "done" RECUR-X --force "trying to sneak past"
expect_status 2 "--force cannot override a RECUR- task"
expect_no_file "$DONE_DIR/RECUR-X" "forced RECUR- attempt still writes no marker"

if [[ "$SHELLCHECK_READY" -eq 1 ]]; then
  section "the shell-leg green cache (TOOL-102): a second identical gate"
  echo    "SKIPS the two shell legs, a changed input re-runs them, and a red"
  echo    "run is never recorded. The cache home is the sandbox rewrite above."

  CACHE_HOME="$SANDBOX/gate-cache"

  # The home starts EMPTY, on purpose. Earlier sections ran green SH gates of
  # their own and their entries share this home, which would make every
  # "pays for real" vs "skipped" assertion below a coin flip on which fixture
  # a previous section happened to leave last. A clean home costs nothing --
  # entries are invalidatable, never load-bearing -- and buys assertions that
  # can say "the FIRST run runs, the SECOND skips" outright instead of deltas.
  rm -rf "$CACHE_HOME"

  # First green gate: no entry can exist, so both legs pay full price...
  write_fixture_script clean
  write_sandbox_selftest green
  unblock_sh
  run "done" SH
  expect_status 0 "first gate: green, both legs in full"
  expect_out "shellcheck OK" "shellcheck ran"
  expect_out "selftest   OK" "selftest ran"
  expect_no_out "cached: inputs unchanged" "nothing could have been skipped"
  expect_eq "$(find "$CACHE_HOME" -type f | wc -l | tr -d ' ')" "2" \
    "and it recorded one entry per shell leg"

  # The identical second gate is the case the row exists for: same scripts,
  # same toolchain, so both legs answer from the cache and SAY they skipped.
  # A skip that printed OK without the marker would be indistinguishable from
  # a run -- the wording is what makes a skipped gate auditable after the
  # fact, so it is asserted.
  unblock_sh
  run "done" SH
  expect_status 0 "the repeat gate: green again"
  expect_out "cached: inputs unchanged" "both legs skipped on a cached green"
  expect_no_out_re '^  selftest   OK$' "the selftest leg did NOT re-run"
  expect_no_out_re '^  shellcheck OK  -- scripts/fixture\.sh scripts/task_selftest\.sh$' \
    "nor did shellcheck (a run's line ENDS with its script list; a skip's does not)"
  expect_eq "$(find "$CACHE_HOME" -type f | wc -l | tr -d ' ')" "2" \
    "and a hit writes nothing new"

  # A changed input is a different key, so the leg pays full price again --
  # the "unchanged input skips; changed input runs everything" contract. The
  # selftest stub is the input flipped here; shellcheck's list holds it too,
  # so both legs miss together and the home grows by two. The flip is a
  # comment append, keeping the stub green: what is asserted is that CHANGED
  # CONTENT re-runs, so the leg must still pass when it does.
  printf '# re-written, content changed\n' >> "$SANDBOX/scripts/task_selftest.sh"
  unblock_sh
  run "done" SH
  expect_status 0 "the gate after an input changed: still green"
  expect_out "selftest   OK" "changed input re-runs the selftest leg"
  expect_no_out "cached: inputs unchanged" "and nothing answered from the cache"
  expect_eq "$(find "$CACHE_HOME" -type f | wc -l | tr -d ' ')" "4" \
    "the changed input recorded under its OWN key, beside the old one"

  # A RED leg never records, and its key never exists. The flip is on the
  # SELFTEST stub this time, in the one direction that changes its content
  # hash: `red` and `green` stubs differ, so the red gate's selftest key is
  # one no green run ever wrote. What must not happen is an entry under it --
  # a cached red would answer the next red gate "green". (The shellcheck leg
  # of the same gate DID run green and does record: a green outcome is a fact
  # about its inputs, whatever a later leg did.)
  write_sandbox_selftest red
  unblock_sh
  run "done" SH
  expect_status 1 "a red selftest refuses"
  expect_out "task_selftest.sh" "naming the red leg"
  expect_eq "$(find "$CACHE_HOME" -type f | wc -l | tr -d ' ')" "5" \
    "the red gate's GREEN half (shellcheck) recorded; its red half did not"
  write_sandbox_selftest red
  unblock_sh
  run "done" SH
  expect_status 1 "and the SAME red, run again, refuses again"
  expect_no_out_re '^  selftest   OK  \(cached' \
    "its red key was never written, so the red selftest leg re-RAN"
  expect_eq "$(find "$CACHE_HOME" -type f | wc -l | tr -d ' ')" "5" \
    "and still nothing new: a red writes no entry, ever"

  # Back to green for the remaining cases.
  write_sandbox_selftest green

  # CI never reads the cache: the `scripts` job is the gate that keeps the
  # suite honest and the only place the concurrency soaks run. Simulated by
  # the one variable every CI system exports; the entries on disk stay
  # untouched and the legs run anyway.
  unblock_sh
  OUT="$(CI=true "$TASK" "done" SH 2>&1)"; STATUS=$?
  expect_status 0 "green under CI=true"
  expect_no_out "cached: inputs unchanged" "CI pays for both legs even with warm entries on disk"

  # The kill switch, for a machine whose cache is suspect: same shape, and
  # equally a re-run rather than a refusal -- the cache is never load-bearing.
  unblock_sh
  OUT="$(AURORA_GATE_CACHE_DISABLE=1 "$TASK" "done" SH 2>&1)"; STATUS=$?
  expect_status 0 "green with the cache disabled"
  expect_no_out "cached: inputs unchanged" "AURORA_GATE_CACHE_DISABLE=1 forces full legs"

  # A corrupt entry is a miss, not an error: overwrite the recorded keys with
  # junk and the legs simply run again.
  find "$CACHE_HOME" -type f -exec sh -c 'echo JUNK > "$1"' _ {} \;
  unblock_sh
  run "done" SH
  expect_status 0 "green over a corrupt cache"
  expect_out "selftest   OK" "a corrupt entry means run the suite, never an error"
else
  skip "shellcheck not installed: cannot prove the green cache here"
fi
use_stub_cargo   # TOOL-104: the shell-leg block above was the last real-cargo one

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 5 of $CHUNK_COUNT: $(chunk_label 5) (sequential, --jobs 1)" >&2; fi

# ------------------------------------------------------------------ lint
#
# A second sandbox, because every lint check needs a DIFFERENT graph and the
# fixture above is shared by the claim/done checks. Same isolation trick: task.sh
# derives ROOT from BASH_SOURCE, so a copy beside a .aurora/tasks.d/ is a
# complete graph.

LINTBOX="$SANDBOX/lintbox"
mkdir -p "$LINTBOX/scripts" "$LINTBOX/.aurora"
cp "$SCRIPT_UNDER_TEST" "$LINTBOX/scripts/task.sh"
chmod +x "$LINTBOX/scripts/task.sh"
# The lintbox is a git repo with a board of its OWN (IDEA-230). Without one,
# every `state_of` the fixtures below pay climbs the parent directories to the
# MAIN sandbox's .git -- so a claim an earlier chapter made on id A (the main
# fixture graph and the lint fixtures share the short ids) answers "claimed"
# for the lintbox's row of the same name, and `next` drops it. That is red
# only under `--jobs 1`, where all chapters share the one sandbox: a parallel
# worker's chunk-4 sandbox never holds a claim on A. The D73 fetch is
# memoized per process, so the cost is one `board init` per run.
if [[ "$GIT_READY" -eq 1 ]]; then
  make_box_board "$LINTBOX"
fi

# Fixtures are written with '|' where a TAB belongs. A literal tab in this source
# is invisible, and a fixture whose field count is wrong by accident would pass
# the field-count check for the wrong reason.
#
# A fixture line is dispatched by shape (D69): a `# lint-waive:` line goes to
# the waivers file, a `done: <id>` line writes that row's completion marker
# (TOOL-96 made the overlap check read completion state), any other comment or
# blank is dropped (a fragment board has no shared header to hold one), and
# everything else is a row written to tasks.d/<first-field>.tsv.
# `${arr[@]+...}` is the bash-3.2-safe expansion of a possibly-empty array
# under `set -u`.
lint_graph() { # lint_graph <line>...
  local -a rows=() waivers=() dones=()
  local line id
  for line in "$@"; do
    case "$line" in
      '# lint-waive:'*) waivers+=("$line") ;;
      'done:'*) dones+=("$line") ;;
      '#'*|'') ;;
      *) rows+=("$line") ;;
    esac
  done
  write_task_rows "$LINTBOX/.aurora" ${rows[@]+"${rows[@]}"}
  rm -rf "$LINTBOX/.aurora/ideas.d" "$LINTBOX/PLAN.md"
  rm -f "$LINTBOX/.aurora/waivers"
  # Markers are STATE and they are per-fixture: one left behind by the previous
  # case would silence the next case's overlap finding, which is precisely the
  # failure this suite exists to catch.
  rm -rf "$LINTBOX/.aurora/done"
  if [[ "${#dones[@]}" -gt 0 ]]; then
    mkdir -p "$LINTBOX/.aurora/done"
    for line in "${dones[@]}"; do
      id="$(printf '%s' "${line#done:}" | tr -d '[:space:]')"
      [[ -n "$id" ]] && : > "$LINTBOX/.aurora/done/$id"
    done
  fi
  if [[ "${#waivers[@]}" -gt 0 ]]; then
    write_waivers "$LINTBOX/.aurora" "${waivers[@]}"
  fi
  OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"
  STATUS=$?
}

section "lint: waiver ACCOUNTING -- listed == declared == counted, so a lint"
echo    "that silently waived everything cannot pass"

# This section used to copy the REAL .aurora/tasks.tsv in and assert it passed.
# That gate now lives in CI, as its own `task.sh lint` step (D41), and it is
# the only place it belongs: `done` runs this suite for every row that owns a
# scripts/*.sh (TOOL-11), so an assertion about the CURRENT board made a
# finishing agent's verification depend on data it does not own -- a
# neighbour's same-day mint or a freshly burned id refused an unrelated
# completion twice on 2026-08-09 (TOOL-60, promotes IDEA-178). The section had
# already been patched once for exactly that shape and grown a second copied
# directory; the coupling was the defect, not the missing input. What this
# suite asserts is task.sh's BEHAVIOUR, against fixtures it controls.
#
# The accounting property survives the move, because "the real board passes"
# was never what bought it: a lint that waived EVERYTHING would pass a board
# whose overlaps are all waived. It is asserted here on a fixture with three
# waivers, and DERIVED rather than pinned, which is a scar (IDEA-47). The old
# form was `expect_out "3 finding(s) waived"`; 0.3b waived a fourth overlap on
# the real board -- correct, and reasoned in its session log -- and this suite
# went red in CI in a file 0.3b did not own. Deriving the numbers from the
# file under test is what makes a legitimate fourth waiver a non-event.
#
# What each assertion buys, since they look similar and are not:
#   listed == declared   nothing appears in the list that no `# lint-waive:` line
#                        granted, so the list cannot be padded.
#   waived == declared   every SUPPRESSED FINDING is attributable to one of those
#                        lines. This is the "cannot silently waive everything"
#                        property: a lint waiving findings nobody granted would
#                        report more findings waived than there are waiver lines.
lint_graph \
  '# fixture' \
  '# lint-waive: overlap A B  -- historical, both done' \
  '# lint-waive: overlap C D  -- historical, both done' \
  '# lint-waive: overlap E F  -- historical, both done' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|-|crate/src/x.rs|Beta'\
  'C|-|crate/src/y.rs|Gamma'\
  'D|-|crate/src/y.rs|Delta'\
  'E|-|crate/src/z.rs|Epsilon'\
  'F|-|crate/src/z.rs|Phi'
expect_status 0 "a board whose every overlap is waived passes"
expect_out "OK:" "and reports OK"
expect_no_out "FINDING" "with no unwaived finding"

OUT="$("$LINTBOX/scripts/task.sh" lint --waivers 2>&1)"; STATUS=$?
expect_status 0 "lint --waivers on it"
expect_out "waivers in force" "the waiver list is printed on request"
expect_out "granted at waivers line" "each waiver names the line that granted it"

WAIVE_DECLARED="$(grep -cE '^#[[:space:]]*lint-waive:' "$LINTBOX/.aurora/waivers")"
WAIVE_LISTED="$(printf '%s\n' "$OUT" | grep -c 'WAIVED  ')"
WAIVE_COUNTED="$(printf '%s\n' "$OUT" |
  sed -n 's/^graph lint:.*, \([0-9][0-9]*\) finding(s) waived.*/\1/p')"
# TOOL-400: the summary names what the walk read -- 6 rows, none done in this
# boardless fixture, so the short form prints with no board-tip count.
expect_out "graph lint: 6 rows (6 live, 0 done), 3 waiver line(s)" \
  "the graph-lint header carries the closure input size (TOOL-400)"
# Three, not zero: with no waiver declared the two equalities below hold
# vacuously, and the section would assert nothing at all.
expect_eq "$WAIVE_DECLARED" "3" "the fixture really does declare three waivers"
expect_eq "$WAIVE_LISTED" "$WAIVE_DECLARED" \
  "every waiver the file declares is named in the list, and none is invented"
expect_eq "$WAIVE_COUNTED" "$WAIVE_DECLARED" \
  "and the findings suppressed are exactly those waivers -- nothing is waived unaccounted for"

section "lint: an unordered overlap must FAIL (a pass-only test would accept a"
echo    "lint that can never fail -- TOOL-2's lesson, and TOOL-1's bug class)"

lint_graph \
  '# fixture' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|-|crate/src/x.rs|Beta'
expect_status 1 "two rows own one file with no dep edge"
expect_out "FINDING  overlap" "the finding is tagged overlap"
expect_out "A + B" "the finding names both rows"
expect_out "crate/src/x.rs" "the finding names the file"
expect_out "1 finding(s)" "exactly one finding"

lint_graph \
  '# fixture' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|A|crate/src/x.rs|Beta'
expect_status 0 "the same overlap with a direct dep edge is fine"
expect_out "OK:" "an ordered overlap is not a finding"

# The whole point of the task: the dep path is COMPUTED, not eyeballed. An
# adjacent-pairs or direct-edge-only check passes the fixture above and fails
# this one.
lint_graph \
  '# fixture' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|A|crate/src/mid.rs|Beta, the middle of the path'\
  'C|B|crate/src/x.rs|Gamma, ordered against A only transitively'
expect_status 0 "an overlap ordered only TRANSITIVELY is fine"
expect_out "OK:" "the dep path is computed through B"

section "lint: the overlap check reads STATE -- a pair with a DONE side cannot"
echo    "put two agents in one file, so it is not a finding (TOOL-96)"

# The rule protects rows that are claimable AT THE SAME MOMENT. `claim` refuses
# a done row and `done` refuses to redo one, so a done side makes the collision
# impossible and the finding noise -- 33 of the real board's waiver lines were
# nothing but that noise, and the file grew 18 -> 33 in 28 hours because the
# cost is (new row x done owners of its files).
#
# Both directions, because the pair loop walks ids in one order and a check
# that only tested `a` would pass this suite while half-working on the board.
lint_graph \
  '# fixture' \
  'done: B' \
  'A|-|crate/src/x.rs|Alpha, still to be done'\
  'B|-|crate/src/x.rs|Beta, already done'
expect_status 0 "an unordered overlap whose SECOND row is done"
expect_out "OK:" "is not reported"
expect_no_out "FINDING" "and raises nothing at all"

lint_graph \
  '# fixture' \
  'done: A' \
  'A|-|crate/src/x.rs|Alpha, already done'\
  'B|-|crate/src/x.rs|Beta, still to be done'
expect_status 0 "the same pair with the FIRST row done"
expect_no_out "FINDING" "is equally silent -- the skip is symmetric"

# The half that must NOT weaken. This is the same fixture with no marker, and
# it is asserted HERE as well as in the section above so that a future change
# to the skip cannot go green by simply never reporting an overlap.
lint_graph \
  '# fixture' \
  'A|-|crate/src/x.rs|Alpha, still to be done'\
  'B|-|crate/src/x.rs|Beta, still to be done'
expect_status 1 "two NOT-DONE rows over one file are still a finding"
expect_out "FINDING  overlap" "the rule that matters is untouched"
expect_out "A + B" "and it still names both rows"

# A waiver for a pair the check no longer raises is stale -- which is what
# retired all 32 `overlap` lines from .aurora/waivers when this landed. Asserted
# so that re-adding one is a red suite rather than a silent licence.
lint_graph \
  '# fixture' \
  '# lint-waive: overlap A B  -- B is DONE, the shape TOOL-96 retired' \
  'done: B' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|-|crate/src/x.rs|Beta'
expect_status 1 "a waiver written for a done-side overlap"
expect_out "stale waiver" "is reported as stale, so it gets deleted rather than kept"

# The narrowing is the OVERLAP check's alone. A done row's fields, ids
# and deps still lint like any other row's: a malformed row nobody will claim
# again is still a row every reader must parse.
lint_graph \
  '# fixture' \
  'done: A' \
  'A|GHOST|crate/src/x.rs|Alpha is done and depends on a row that does not exist'
expect_status 1 "a done row with an unknown dependency"
expect_out "FINDING  dep" "is still a dep finding -- only overlap reads state"

section "lint: directory containment counts as an overlap in either direction"
echo    "(the hand-run snippet compared exact strings and could not see this)"

lint_graph \
  '# fixture' \
  'A|-|crate/src/model|Alpha owns the directory'\
  'B|-|crate/src/model/element.rs|Beta owns a file inside it'
expect_status 1 "a directory and a file inside it, unordered"
expect_out "crate/src/model <> crate/src/model/element.rs" "containment is reported as such"

lint_graph \
  '# fixture' \
  'A|-|crate/src/model/element.rs|Alpha owns the file'\
  'B|-|crate/src/model|Beta owns the directory containing it'
expect_status 1 "containment is symmetric: file first, directory second"

lint_graph \
  '# fixture' \
  'A|-|crate/src/model|Alpha owns the directory'\
  'B|A|crate/src/model/element.rs|Beta owns a file inside it'
expect_status 0 "an ordered containment is fine"

# A sibling directory must NOT read as containment: a prefix match without the
# path separator would make crate/src/model overlap crate/src/model_test.rs.
lint_graph \
  '# fixture' \
  'A|-|crate/src/model|Alpha owns the directory'\
  'B|-|crate/src/model_test.rs|Beta owns a sibling with a shared prefix'
expect_status 0 "a shared path PREFIX is not containment"

section "lint: a PLAN.md-ONLY overlap is exempt (TOOL-328) -- every edit the"
echo    "coordination flow makes to PLAN.md is append-only (a new D-entry, a new"
echo    "phase row, a new task heading), .gitattributes gives it merge=union, and"
echo    "the land replay re-gates the combined tree; without the exemption every"
echo    "D-entry row mints a phantom dep on every other (measured: TOOL-300->288"
echo    "idled two rows behind a decision row that was itself available)"

# The TOOL-300/288 shape: two live rows, the ONLY shared file PLAN.md, no dep
# required -- both are appending disjoint sections.
lint_graph \
  '# fixture' \
  'A|-|PLAN.md|Alpha appends a D-entry'\
  'B|-|PLAN.md|Beta appends a disjoint D-entry'
expect_status 0 "two rows sharing ONLY PLAN.md, unordered"
expect_out "OK:" "is not a finding"

# The same shape where PLAN.md is one of several files per row: still exempt
# iff PLAN.md is the ONLY overlap. A second shared file keeps the full rule.
lint_graph \
  '# fixture' \
  'A|-|PLAN.md,crate/src/x.rs|Alpha appends and edits x'\
  'B|-|PLAN.md,crate/src/y.rs|Beta appends and edits y'
expect_status 0 "PLAN.md the only shared file among several"
expect_no_out "FINDING" "stays silent"

lint_graph \
  '# fixture' \
  'A|-|PLAN.md,crate/src/x.rs|Alpha appends and edits x'\
  'B|-|PLAN.md,crate/src/x.rs|Beta appends and edits x too'
expect_status 1 "a real second overlap is still a finding"
expect_out "FINDING  overlap" "PLAN.md-only is the whole exemption"
expect_out "crate/src/x.rs" "and it names the real file"

section "lint: waivers are explicit, reasoned, and go stale"

lint_graph \
  '# fixture' \
  '# lint-waive: overlap B A  -- historical, both done' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|-|crate/src/x.rs|Beta'
expect_status 0 "a waived overlap passes"
expect_out "1 finding(s) waived" "the waiver is counted, not hidden"
expect_no_out "FINDING" "a waived finding is not also printed"

lint_graph \
  '# fixture' \
  '# lint-waive: overlap A B' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|-|crate/src/x.rs|Beta'
expect_status 1 "a waiver with no reason is refused"
expect_out "FINDING  waiver" "the malformed waiver is itself a finding"

lint_graph \
  '# fixture' \
  '# lint-waive: ovarlap A B  -- typo in the check name' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|-|crate/src/x.rs|Beta'
expect_status 1 "a waiver naming an unknown check is refused"
expect_out "unknown check" "the typo is named rather than silently waiving nothing"
expect_out "FINDING  overlap" "and the overlap it failed to waive is still reported"

lint_graph \
  '# fixture' \
  '# lint-waive: overlap A B  -- nothing to waive any more' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|A|crate/src/x.rs|Beta'
expect_status 1 "a waiver that matches nothing is stale"
expect_out "stale waiver" "a stale waiver is reported so it can be deleted"

section "lint --waivers: WHICH findings are suppressed, not how many. The real"
echo    "board is asserted against this above; here is the content, against"
echo    "fixtures, so nothing in it can rot when someone waives a fifth overlap"

lint_graph \
  '# fixture' \
  '# lint-waive: overlap B A  -- historical, both done' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|-|crate/src/x.rs|Beta'
expect_status 0 "a waived overlap passes with the flag off"
expect_no_out "WAIVED" "and the list is silent unless it is asked for"

OUT="$("$LINTBOX/scripts/task.sh" lint --waivers 2>&1)"; STATUS=$?
expect_status 0 "the same graph with --waivers"
# `overlap B A` in the file, `overlap A B` in the list: the key is normalised, so
# a waiver cannot depend on which order the lint happened to walk the rows in --
# and an assertion on the list cannot either.
expect_out "WAIVED  overlap A B" "the waiver is named by its normalised key"
expect_out "historical, both done" "with the reason that granted it"
expect_out "granted at waivers line 1" "and the line it was granted on"

lint_graph \
  '# fixture' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|A|crate/src/x.rs|Beta'
OUT="$("$LINTBOX/scripts/task.sh" lint --waivers 2>&1)"; STATUS=$?
expect_status 0 "a graph with no waiver at all"
expect_out "waivers in force: none" "says so, rather than printing an empty heading"

# A stale waiver suppresses nothing, so calling it "in force" would be a lie --
# and it is the one case where the list and the waiver-line count legitimately
# disagree, which is why the real-board assertion above is only sound on a lint
# that exits 0.
lint_graph \
  '# fixture' \
  '# lint-waive: overlap A B  -- nothing to waive any more' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|A|crate/src/x.rs|Beta'
OUT="$("$LINTBOX/scripts/task.sh" lint --waivers 2>&1)"; STATUS=$?
expect_status 1 "a stale waiver is still a finding with the flag on"
expect_out "waivers in force: none" "and a waiver suppressing nothing is not listed as in force"

OUT="$("$LINTBOX/scripts/task.sh" lint --nonsense 2>&1)"; STATUS=$?
expect_status 2 "an unknown lint option is a usage error, not a silently ignored flag"
expect_out "usage: task.sh lint" "and says what the option should have been"

section "lint: rows themselves -- fields, ids, deps, cycles"

lint_graph \
  '# fixture' \
  'A|-|crate/src/x.rs|Alpha' \
  'B|-|three fields only'
expect_status 1 "a row with the wrong field count"
expect_out "expected 4" "the field-count finding says what it wanted"
expect_out "the wave column is DERIVED on read" "and names why: derived since TOOL-340, never stored"

# A duplicate id under fragments (D69) is a fragment whose ROW names another
# fragment's id -- two files cannot share a name, so the mismatch check and
# the duplicate check fire together.
lint_graph \
  '# fixture' \
  'A|-|crate/src/x.rs|Alpha'
printf 'A\t-\tcrate/src/y.rs\tAlpha again\n' > "$LINTBOX/.aurora/tasks.d/B.tsv"
OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"; STATUS=$?
expect_status 1 "a duplicate id"
expect_out "duplicate id A" "the duplicate is named with both fragments"
expect_out "FINDING  fragment" "and the row/filename mismatch is its own finding (D69)"
expect_out "holds the row 'A'" "which names the row the file misdeclares"

lint_graph \
  '# fixture' \
  'A|GHOST|crate/src/x.rs|Alpha depends on a row that does not exist'
expect_status 1 "a dep naming a row that does not exist"
expect_out "not a row in the graph" "the missing dep is named"

lint_graph \
  '# fixture' \
  'A|3|-|crate/src/x.rs|Alpha filed in the old five-field shape' \
  'B|-|A|crate/src/y.rs|Beta, four fields as they stand since TOOL-340'
expect_status 1 "a row still carrying a stored wave column"
expect_out "expected 4" "the wave column's last job: no stored column exists"

lint_graph \
  '# fixture' \
  'A|B|crate/src/x.rs|Alpha'\
  'B|A|crate/src/y.rs|Beta'
expect_status 1 "a dependency cycle"
expect_out "FINDING  cycle" "the cycle is reported"

lint_graph \
  '# fixture' \
  'A|A|crate/src/x.rs|Alpha depends on itself'
expect_status 1 "a self-dependency"
expect_out "FINDING  cycle" "a self-dep is a cycle"

section "lint: a coherent graph with no overlaps at all is silent"

lint_graph \
  '# fixture' \
  'A|-|crate/src/x.rs|Alpha'\
  'B|A|crate/src/y.rs|Beta'\
  'C|B|-|Gamma owns no files'
expect_status 0 "a coherent graph"
expect_out "0 finding(s)" "and it says so numerically"

section "lint: the redundant-edge advisory (TOOL-160) -- LISTED, never a"
echo    "finding, never waived, never red. The pin is a KEPT-but-implied edge"
echo    "(the board's steady state), so a future tightening to a finding is a"
echo    "deliberate, reviewed change"

# B->C is recorded twice over: directly, and implied through B->A->C. That is
# the shape the live board keeps ON PURPOSE where a brief makes the dependency
# design intent (TOOL-143->TOOL-144, TOOL-144->TOOL-154, TOOL-155->TOOL-153;
# TOOL-159's log names them) -- an advisory that reddened the build for it
# would be a finding with worse wording.
lint_graph \
  '# fixture' \
  'A|C|crate/src/a.rs|Alpha, the middle of the path'\
  'B|A,C|crate/src/b.rs|Beta, whose direct C edge is already implied via A'\
  'C|-|crate/src/c.rs|Gamma'
expect_status 0 "a kept-but-implied edge is NOT a finding"
expect_out "OK:" "and the graph lints clean around it"
expect_out "redundant-edge advisory" "it is LISTED, as information"
expect_out "B          -> C" "naming the row and the redundant edge"
expect_out "implied via A" "with the other direct dep that reaches it"
expect_out "0 finding(s)" "the advisory is not counted among findings"
expect_no_out "FINDING  redundant" "and no FINDING line carries its name"
expect_no_out "stale waiver" "it interacts with no waiver"

# The heading promises a count; the count must be the listing's.
RED_COUNT="$(printf '%s\n' "$OUT" | grep -c 'implied via ')"
expect_eq "$RED_COUNT" "1" "exactly one edge listed, matching the heading's count"

# Edges onto a DONE row are the row's record of what it waited on -- history,
# which the pass does not re-advise on. A done row's own deps may well be
# implied; listing them would read as an instruction to edit history.
lint_graph \
  '# fixture' \
  'done: B' \
  'A|C|crate/src/a.rs|Alpha'\
  'B|A,C|crate/src/b.rs|Beta is done, and its implied C edge is the record'\
  'C|-|crate/src/c.rs|Gamma'
expect_status 0 "a done row's implied edge is not a finding"
expect_no_out "redundant-edge advisory" "and it is not listed either -- done deps are history"

# But an edge ONTO a done dep is not history of the row that holds it: F->D is
# no prerequisite record once F->E->D already records it, so the listing names
# it exactly as it would a live dep.
lint_graph \
  '# fixture' \
  'done: D' \
  'E|D|crate/src/e.rs|Echo, ordered after the done row'\
  'F|E,D|crate/src/f.rs|Foxtrot, whose edge onto the done row is implied'\
  'D|-|crate/src/d.rs|Delta, already done'
expect_status 0 "an edge onto a done dep is still not a finding"
expect_out "F          -> D" "but it IS listed -- the row holding the edge is live"
expect_out "implied via E" "through the live path"

# A diamond reaches the redundant dep by TWO paths; the listing shows the
# first witness found, which is enough to act on, and lists the edge once.
lint_graph \
  '# fixture' \
  'A|D|crate/src/a.rs|Alpha, left of the diamond'\
  'B|D|crate/src/b.rs|Beta, right of the diamond'\
  'C|A,B,D|crate/src/c.rs|Gamma, whose D edge both A and B imply'\
  'D|-|crate/src/d.rs|Delta'
expect_status 0 "a two-path redundancy is not a finding"
expect_out "C          -> D" "the edge is listed"
expect_eq "$(printf '%s\n' "$OUT" | grep -c 'implied via ')" "1" \
  "and listed ONCE, with one witness, not once per path"

# ------------------------------------------------------- board order (D70)
#
# The order is DERIVED, not maintained: pins first, then not-done rows by
# transitive not-done dependents (most first), ties by derived wave then id
# (natural, so 1.7 beats 1.11), done rows last. Asserted on the LINTBOX
# because these cases only need fragments and `status`/`next` -- no crate,
# no git.

order_ids() { # order_ids <status|next output> -> ids, one per line, in order
  printf '%s\n' "$OUT" | awk '
    /^ID |^---/ { next }
    /^[0-9A-Za-z][0-9A-Za-z.-]*  / { print $1 }
  '
}

section "board order: a chain-opener outranks a leaf, done rows sink, and the"
echo    "id tiebreak is natural (D70) -- the file order the old board hand-kept"
echo    "is computed now, so it cannot rot"

lint_graph \
  '1.11|-|crate/src/l11.rs|A leaf with a two-digit minor'\
  '1.7|-|crate/src/l7.rs|A leaf with a one-digit minor'\
  'A|-|crate/src/x.rs|Alpha, unblocking two'\
  'B|A|crate/src/y.rs|Beta, unblocking one'\
  'C|B|crate/src/z.rs|Gamma, a chain leaf'\
  'W|-|crate/src/w.rs|A depth-0 leaf'
OUT="$("$LINTBOX/scripts/task.sh" status 2>&1)"; STATUS=$?
expect_status 0 "status on the ordering fixture"
expect_eq "$(order_ids | tr '\n' ' ' | sed 's/ $//')" "A B 1.7 1.11 W C" \
  "unblock count first (A=2, B=1), then DERIVED wave among the leaves (the 1.x pair=0, W=0, C=2), then NATURAL id (1.7 before 1.11 before W)"

OUT="$("$LINTBOX/scripts/task.sh" next 2>&1)"; STATUS=$?
expect_status 0 "next on the same fixture"
expect_eq "$(printf '%s\n' "$OUT" | sed -n 's/^\([0-9A-Za-z.-]*\) (wave [0-9][0-9]*)  --  .*/\1/p' | tr '\n' ' ' | sed 's/ $//')" \
  "A 1.7 1.11 W" "next keeps the derived order over the available subset (waves annotated since TOOL-329, derived-only since TOOL-340)"

mkdir -p "$LINTBOX/.aurora/done"
: > "$LINTBOX/.aurora/done/A"
# `--full` from here down (TOOL-73): the plain view collapses done rows, and
# an ordering assertion about where a done row LANDS needs the view that
# still prints it. The collapse depends on this order being right -- it is a
# truncation of the tail -- so the two are checked together, not instead.
OUT="$("$LINTBOX/scripts/task.sh" status --full 2>&1)"; STATUS=$?
expect_eq "$(order_ids | tr '\n' ' ' | sed 's/ $//')" "B 1.7 1.11 W C A" \
  "a DONE row sinks to the bottom, and B inherits the top on its own dependent count"
OUT="$("$LINTBOX/scripts/task.sh" status 2>&1)"; STATUS=$?
expect_eq "$(order_ids | tr '\n' ' ' | sed 's/ $//')" "B 1.7 1.11 W C" \
  "and the plain view is that same order with the done tail truncated"

section "board order: pins are the USER's override -- a pinned row leads in the"
echo    "pins file's order, and a stale pin is a lint finding (D70)"

printf '%s\n' '# a comment' '1.11' 'W' > "$LINTBOX/.aurora/pins"
OUT="$("$LINTBOX/scripts/task.sh" status --full 2>&1)"; STATUS=$?
expect_eq "$(order_ids | tr '\n' ' ' | sed 's/ $//')" "1.11 W B 1.7 C A" \
  "pinned rows lead in the pins file's own order, ahead of every derived rank"
OUT="$("$LINTBOX/scripts/task.sh" next 2>&1)"; STATUS=$?
expect_eq "$(printf '%s\n' "$OUT" | sed -n 's/^\([0-9A-Za-z.-]*\) (wave [0-9][0-9]*)  --  .*/\1/p' | head -1)" \
  "1.11" "next's top pick follows the pin"

OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"; STATUS=$?
expect_status 0 "a pin on a live row is not a finding"

printf '%s\n' 'A' 'GHOST' 'W' 'W' > "$LINTBOX/.aurora/pins"
OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"; STATUS=$?
expect_status 1 "a stale, an unknown and a duplicate pin are findings"
expect_out "FINDING  pin" "tagged pin"
expect_out "names 'GHOST'" "the unknown id is quoted"
expect_out "still names A, which is done" "the done row's pin is called stale"
expect_out "names W twice" "and the duplicate is reported"

rm -f "$LINTBOX/.aurora/pins" "$LINTBOX/.aurora/done/A"

section "board order: at equal dependent count and wave a PRODUCT row leads a"
echo    "coordination-only one (TOOL-342) -- a filing day must not read"
echo    "board-maintenance first; pins still outrank the classification"

# Product and coordination rows, all roots (wave 0, zero dependents each):
# absent the kind key the id tiebreak alone would order them 1.8 1.9 C W.
lint_graph \
  'C|-|scripts/task.sh|Coordination row, unblocking one'\
  'D|C|scripts/task_selftest.sh|Its dependent, also coordination'\
  '1.8|-|scripts/task.sh|A coordination leaf with a low id'\
  '1.9|-|crate/src/l9.rs|A product leaf'\
  'W|-|crate/src/w.rs|Another product leaf'
OUT="$("$LINTBOX/scripts/task.sh" status 2>&1)"; STATUS=$?
expect_status 0 "status on the kind-classification fixture"
expect_eq "$(order_ids | tr '\n' ' ' | sed 's/ $//')" "C 1.9 W 1.8 D" \
  "C leads on dependent count; at count 0 the product rows (1.9, W) lead the coordination leaf 1.8 despite the id tiebreak, and D sinks on its derived wave"
OUT="$("$LINTBOX/scripts/task.sh" next 2>&1)"; STATUS=$?
expect_status 0 "next on the same fixture"
expect_eq "$(printf '%s\n' "$OUT" | sed -n 's/^\([0-9A-Za-z.-]*\) (wave [0-9][0-9]*)  --  .*/\1/p' | tr '\n' ' ' | sed 's/ $//')" \
  "C 1.9 W 1.8" "next holds the same kind ordering over the available subset (D is blocked)"

# A PINNED coordination row still leads: the classification is a tiebreak
# INSIDE the unpinned band, never an override of the user's pins.
printf '%s\n' '1.8' > "$LINTBOX/.aurora/pins"
OUT="$("$LINTBOX/scripts/task.sh" status 2>&1)"; STATUS=$?
expect_eq "$(order_ids | tr '\n' ' ' | sed 's/ $//')" "1.8 C 1.9 W D" \
  "a pinned coordination row still leads -- the kind key never overrides the user's pins"
rm -f "$LINTBOX/.aurora/pins"

# A pure-coordination board keeps its old order exactly: the key is 1 for
# every row, so the dependent-count/wave/id tiebreaks decide untouched.
lint_graph \
  'S|-|scripts/task.sh|A scripts leaf'\
  'T|-|.aurora/tasks.d|A tasks.d leaf'
OUT="$("$LINTBOX/scripts/task.sh" status 2>&1)"; STATUS=$?
expect_status 0 "status on a pure-coordination board"
expect_eq "$(order_ids | tr '\n' ' ' | sed 's/ $//')" "S T" \
  "a pure-coordination board is unchanged in order -- same key everywhere, id decides"

# ------------------------------------------------------- graph scale (TOOL-396)
#
# The 2026-08-17 wedge: a stale ~500-row workspace snapshot fed the board-
# order closure 500 active nodes, the O(n^3) reach[ii,jj] array ate 27G/20G/
# 11G in orphaned sorts, and nothing in the suite exercised a graph above
# SIX rows. TOOL-395 deleted the closure from the hot path; this section is
# what keeps it from coming back green. The fixture's expected order is
# DERIVED from the documented sort rule (pins, then direct dependents desc,
# then kind, then wave, then natural id -- the comment block above
# ordered_rows), computed by an independent sort in this file, NOT pinned by
# hand: an expectation copied from observed output rubber-stamps whatever
# the code does, which is the vacuous test this suite exists to forbid.
# The graph is a strict chain (300 rows) over a wide fan (200 leaves): every
# row is an active node -- sparse rows would skip the edge pass and pass
# vacuously. A poisoned-cycle graph then asserts the cycle witness FIRES
# instead of hanging. Wall-clock bounds are SECONDS-based and coarse (an
# order of magnitude over healthy) -- never RSS, which has no portable
# probe on the macOS/bash-3.2 floor.

section "graph scale: a wired ~500-row chain+fan board orders by the"
echo    "documented rule, derived not pinned, and fast (TOOL-396)"

scale_t0=$SECONDS
{
  printf 'CHAIN000|-|crate/src/c000.rs|Chain root\n'
  for i in $(seq 1 299); do
    printf 'CHAIN%03d|CHAIN%03d|crate/src/c%03d.rs|Chain link %d\n' "$i" "$((i - 1))" "$i" "$i"
  done
  printf 'FANROOT|-|crate/src/fan.rs|Fan root\n'
  for i in $(seq 1 200); do
    printf 'FAN%03d|FANROOT|crate/src/f%03d.rs|Fan leaf %d\n' "$i" "$i" "$i"
  done
} > "$LINTBOX/.aurora-scale-rows"
while IFS= read -r line; do scale_rows+=("$line"); done < "$LINTBOX/.aurora-scale-rows"

# The independent reference: recompute each row's key from the sort rule in
# the fixture file itself (dcnt = direct dependents, wave = longest-path
# depth) and emit ids in key order. This duplicates the RULE, never the
# implementation -- a hand-pinned order was tried first and drifted twice in
# one session, which is why the reference is computed.
{
  # dcnt per row: how many rows name this one as a dep.
  awk -F'|' '{ if ($2 != "-") { n = split($2, d, ","); for (i = 1; i <= n; i++) dcnt[d[i]]++ } rows[NR] = $1; dep[NR] = $2 }
    END {
      # longest-path depth by relaxation, the documented wave rule.
      for (i = 1; i <= NR; i++) wave[rows[i]] = 0
      changed = 1; passes = 0
      while (changed && passes < NR) {
        passes++; changed = 0
        for (i = 1; i <= NR; i++) {
          if (dep[i] == "-") continue
          n = split(dep[i], d, ",")
          for (j = 1; j <= n; j++) if (wave[d[j]] + 1 > wave[rows[i]]) { wave[rows[i]] = wave[d[j]] + 1; changed = 1 }
        }
      }
      for (i = 1; i <= NR; i++)
        printf "%010d~%010d~%s\n", 999999999 - (dcnt[rows[i]] + 0), wave[rows[i]], rows[i]
    }' "$LINTBOX/.aurora-scale-rows" | LC_ALL=C sort | cut -d~ -f3
} > "$LINTBOX/.aurora-scale-expected"

lint_graph "${scale_rows[@]}"
unset scale_rows
OUT="$("$LINTBOX/scripts/task.sh" status 2>&1)"; STATUS=$?
expect_status 0 "status on the 501-row wired board"
expect_eq "$(order_ids)" "$(cat "$LINTBOX/.aurora-scale-expected")" \
  "the board order matches an independent derivation of the documented sort rule (direct dependents, wave, id)"
OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"; STATUS=$?
expect_status 0 "lint on the 501-row wired board"
expect_out "0 finding(s)" "and clean -- scale alone finds nothing"
scale_elapsed=$((SECONDS - scale_t0))
expect_eq "$([ "$scale_elapsed" -lt 60 ] && echo under)" "under" \
  "the whole scale chapter (build + derive + status + lint) ran in ${scale_elapsed}s, under the 60s coarse bound -- healthy is seconds"
rm -f "$LINTBOX/.aurora-scale-rows" "$LINTBOX/.aurora-scale-expected"

section "graph scale: a poisoned cycle STOPS at the pass cap -- the witness"
echo    "fires and the command returns, it never hangs (TOOL-396)"

cyc_t0=$SECONDS
lint_graph \
  'X|Y|crate/src/x.rs|One half of the poisoned pair'\
  'Y|X|crate/src/cy.rs|Other half'\
  'Z|-|crate/src/cz.rs|A root beside it'
OUT="$("$LINTBOX/scripts/task.sh" status 2>&1)"; STATUS=$?
expect_status 0 "status survives the cycle (the wave cap bottoms the rows out)"
OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"; STATUS=$?
expect_status 1 "lint reports the cycle"
expect_out "dependency cycle" "tagged as the cycle it is"
cyc_elapsed=$((SECONDS - cyc_t0))
expect_eq "$([ "$cyc_elapsed" -lt 30 ] && echo under)" "under" \
  "and the poisoned chapter returned in ${cyc_elapsed}s -- a wedged closure would burn the harness timeout instead"

section "the printed wave is DERIVED on read (TOOL-340): there is no stored"
echo    "numeral to print -- the 'wave 36' premise that steered an evaluation"
echo    "(TOOL-287) cannot exist as a bare fact because the numeral is computed"

# The derived wave is LONGEST-PATH DEPTH over the whole graph, done rows
# included (roots 0) -- a deep chain prints its true depth, which is the
# number a claiming session claims against and the number the D70 sort
# breaks ties with. A root, then a chain: depths 0, 1, 2, 3 by construction.
lint_graph \
  'M|-|crate/src/m.rs|Root' \
  'N|M|crate/src/n.rs|Depth one' \
  'O|N|crate/src/o.rs|TOOL-287 shape: a deep chain prints its depth, not a stored 36' \
  'P|O|crate/src/p.rs|Depth three'

OUT="$("$LINTBOX/scripts/task.sh" status 2>&1)"; STATUS=$?
expect_status 0 "status on the deep-chain fixture"
expect_eq "$(printf '%s\n' "$OUT" | awk '$1=="N" {print $2}')" "1" \
  "a row one deep prints 1"
expect_eq "$(printf '%s\n' "$OUT" | awk '$1=="O" {print $2}')" "2" \
  "the TOOL-287 shape prints its true depth, derived on read"
expect_eq "$(printf '%s\n' "$OUT" | awk '$1=="P" {print $2}')" "3" \
  "and the chain's end prints three"
expect_eq "$(printf '%s\n' "$OUT" | awk '$1=="M" {print $2}')" "0" \
  "and a root prints 0"

OUT="$("$LINTBOX/scripts/task.sh" show O 2>&1)"; STATUS=$?
expect_eq "$(printf '%s\n' "$OUT" | sed -n 's/^wave:  //p')" "2" \
  "show prints the same derived numeral -- the audit view has one source"

OUT="$("$LINTBOX/scripts/task.sh" next 2>&1)"; STATUS=$?
expect_out "M (wave 0)  --  " "next annotates the derived wave on its pick lines"

# A done row takes part in the derivation (depth runs THROUGH history): with
# M done, N is available at derived depth 1 -- its depth is inherited from
# the chain, not restarted among the live rows.
mkdir -p "$LINTBOX/.aurora/done"
: > "$LINTBOX/.aurora/done/M"
OUT="$("$LINTBOX/scripts/task.sh" status 2>&1)"; STATUS=$?
expect_eq "$(printf '%s\n' "$OUT" | awk '$1=="N" {print $2}')" "1" \
  "a done ancestor still counts toward the derived depth"
rm -f "$LINTBOX/.aurora/done/M"

# A dependency CYCLE must not hang the derivation: the Kahn walk simply never
# emits the cycle's rows, and the leftover loop prints them at depth 0 --
# reporting the cycle is lint's job, not display's.
lint_graph \
  'X|Y|crate/src/cx.rs|Half of a cycle'\
  'Y|X|crate/src/cy.rs|Other half'\
  'Z|-|crate/src/cz.rs|A root beside it'
OUT="$("$LINTBOX/scripts/task.sh" status 2>&1)"; STATUS=$?
expect_status 0 "status survives a dependency cycle without hanging"
expect_eq "$(printf '%s\n' "$OUT" | awk '$1=="X" {print $2}')" "0" \
  "a cycle row bottoms out at depth 0 rather than recursing forever"
expect_eq "$(printf '%s\n' "$OUT" | awk '$1=="Z" {print $2}')" "0" \
  "and the root beside the cycle still prints -- the sort's own derivation is cycle-safe too (TOOL-340)"

section "task.sh roadmap: ONE read-only dataset, derived from the same walk"
echo    "status prints (TOOL-386) -- the show-roadmap skill renders this and"
echo    "never re-derives it, so the pin asserts the exact emission a fixture"
echo    "graph yields: counts, critical path, unblock closures, row states"

# The claimed-state rows need a seeded claim ref, which is a git act -- the
# same readiness split the commit chapters run under. With no git the
# section degrades to the fixture that needs no refs.
if [[ "$GIT_READY" -eq 1 ]]; then

# A diamond-plus-chain fixture with every state represented:
#   A (available, root of the diamond) -> B, C (blocked on A) -> D (blocked
#   on both, the diamond's close) -> E (the chain's tail, deepest row).
#   F is a done root the diamond's history runs through, and G is claimed.
# Waves: A=1 (through done F), B=C=2, D=3, E=4 -- so the critical path is
# E -> D -> one of {B, C} -> A, and the max-wave tie between B and C breaks
# by arrival order in the deps list (D lists B first).
lint_graph \
  'done: F' \
  'F|-|crate/src/f.rs|Foxtrot, the done root the diamond history runs through' \
  'A|F|crate/src/a.rs|Alpha, available root of the diamond' \
  'B|A|crate/src/b.rs|Beta, left of the diamond' \
  'C|A|crate/src/c.rs|Gamma, right of the diamond' \
  'D|B,C|crate/src/d.rs|Delta, closing the diamond' \
  'E|D|crate/src/e.rs|Echo, the chain tail' \
  'G|-|crate/src/g.rs|Hotel, claimed'
seed_ref "$LINTBOX" claims/G \
  'task: G' 'owner: selftest.20260101-000000-00' 'started: 2026-01-01T00:00:00Z' \
  'epoch: 1767225600' 'nonce: roadmap-pin'

OUT="$("$LINTBOX/scripts/task.sh" roadmap 2>&1)"; STATUS=$?
expect_status 0 "roadmap on the diamond/chain fixture"

# TOOL-400: the input size leads ## counts as a comment -- presentation the
# renderer skips, never a field of the row schema.
expect_eq "$(printf '%s\n' "$OUT" | sed -n '/^## counts/,/^$/p' | grep '^# ')" \
  "# graph: 7 rows (6 live, 1 done)" \
  "counts: the header names the closure input size (TOOL-400)"
expect_eq "$(printf '%s\n' "$OUT" | sed -n '/^## counts/,/^$/p' | sed -n 's/^done	//p')" "1" \
  "counts: the one done row"
expect_eq "$(printf '%s\n' "$OUT" | sed -n '/^## counts/,/^$/p' | sed -n 's/^available	//p')" "1" \
  "counts: only A is available"
expect_eq "$(printf '%s\n' "$OUT" | sed -n '/^## counts/,/^$/p' | sed -n 's/^blocked	//p')" "4" \
  "counts: B, C, D, E are blocked"
expect_eq "$(printf '%s\n' "$OUT" | sed -n '/^## counts/,/^$/p' | sed -n 's/^claimed	//p')" "1" \
  "counts: G is claimed"

expect_eq "$(printf '%s\n' "$OUT" | sed -n '/^## critical-path/,/^$/p' | grep -v '^##' | grep -v '^$' | tr '\n' ' ' | sed 's/ $//')" \
  "E D B A" \
  "the critical path walks the diamond's longest chain, deepest first (B wins the 2/2 tie by dep order in D)"

expect_eq "$(printf '%s\n' "$OUT" | sed -n '/^## unblock/,/^$/p' | grep -v '^##' | grep -v '^$')" \
  "A	B C D E" \
  "the unblock block: the one available row frees the whole diamond plus tail, transitively"

# The rows block: states, waves and frees per row, asserted as whole lines.
# Done F carries no dependents (a done row frees nothing still to do);
# claimed G frees nothing and blocks nothing.
expect_eq "$(printf '%s\n' "$OUT" | awk -F'\t' 'NF == 6 && $1=="A" && $3=="available" {print $2, $4}')" "1 4" \
  "rows: A at derived wave 1 (through done F) frees 4"
expect_eq "$(printf '%s\n' "$OUT" | awk -F'\t' 'NF == 6 && $1=="D" {print $2, $3, $4}')" "3 blocked 1" \
  "rows: D is blocked at wave 3 and frees only E"
expect_eq "$(printf '%s\n' "$OUT" | awk -F'\t' 'NF == 6 && $1=="E" {print $2, $3, $4}')" "4 blocked 0" \
  "rows: the chain tail E is blocked at wave 4 and frees nothing"
expect_eq "$(printf '%s\n' "$OUT" | awk -F'\t' 'NF == 6 && $1=="F" {print $3, $5}')" "done " \
  "rows: the done row emits no dependents (history, not a roadmap item)"
expect_eq "$(printf '%s\n' "$OUT" | awk -F'\t' 'NF == 6 && $1=="G" {print $3, $4}')" "claimed 0" \
  "rows: a claimed row reports its state and frees nothing"

# Read-only is the contract (D90): the command holds no claim and writes no
# marker. The done directory it must not have touched is the assertion.
expect_eq "$(find "$LINTBOX/.aurora/done" -type f | wc -l | tr -d ' ')" "1" \
  "roadmap wrote no done marker -- the dataset is read-only"
drop_ref "$LINTBOX" "claims/G"

fi # GIT_READY: the claimed-state fixture above seeds a claim ref

# A two-row fixture needs no refs at all: one blocked row and the available
# row it waits on. Asserts the path/unblock blocks on the smallest graph
# that still has both states, and (under no-git) is the whole section.
lint_graph \
  'P|Q|crate/src/p.rs|Blocked half' \
  'Q|-|crate/src/q.rs|Available half'
OUT="$("$LINTBOX/scripts/task.sh" roadmap 2>&1)"; STATUS=$?
expect_status 0 "roadmap on a two-row fixture"
expect_eq "$(printf '%s\n' "$OUT" | sed -n '/^## critical-path/,/^$/p' | grep -v '^##' | grep -v '^$' | tr '\n' ' ' | sed 's/ $//')" \
  "P Q" \
  "the critical path starts at the deepest row even when that row is blocked"
expect_eq "$(printf '%s\n' "$OUT" | sed -n '/^## unblock/,/^$/p' | grep -v '^##' | grep -v '^$')" \
  "Q	P" \
  "the lone available row's closure is its one dependent"

# ------------------------------------------------------- lint: the idea queue
#
# TOOL-8. Everything above ran with NO .aurora/ideas.d/ in the lintbox, which is
# also the assertion that the second half is skipped cleanly when the queue is
# absent -- every check above would have gone red otherwise.
#
# From here the lintbox gains an ideas.d/ and a PLAN.md, so a fixture must
# supply all three inputs. The graph and the decision log are synthetic and
# minimal for the same reason the graph fixtures are: a fixture that borrows the
# real board silently changes meaning every time somebody edits the board.

lint_ideas() { # lint_ideas <line>...
  local -a rows=() waivers=()
  local line
  for line in "$@"; do
    case "$line" in
      '# lint-waive:'*) waivers+=("$line") ;;
      '#'*|'') ;;
      *) rows+=("$line") ;;
    esac
  done
  write_task_rows "$LINTBOX/.aurora" \
    'A|-|crate/src/x.rs|Alpha, the task a promoted row may name'
  printf '%s\n' \
    '# Synthetic PLAN.md.' \
    '| ID | Decision | Why |' \
    '| D7 | A decision a settled row may cite | because |' \
    > "$LINTBOX/PLAN.md"
  write_idea_rows "$LINTBOX/.aurora" ${rows[@]+"${rows[@]}"}
  rm -f "$LINTBOX/.aurora/waivers"
  if [[ "${#waivers[@]}" -gt 0 ]]; then
    write_waivers "$LINTBOX/.aurora" "${waivers[@]}"
  fi
  OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"
  STATUS=$?
}

# The second half of the coupling TOOL-60 cut. This is where the suite used to
# copy the REAL .aurora/ideas.tsv in -- and, as each false red arrived, the
# frozen archive with it, then `.aurora/ids/` (TOOL-55), then PLAN.md -- and
# assert the live queue linted clean. Four inputs from a directory every other
# session is writing, asserted inside the suite `done` runs for any row owning
# a scripts/*.sh: on 2026-08-09 a neighbour's same-day mint (IDEA-174, minted
# 11:33) reported as a row lost to IDEA-24 and refused a completion that had
# nothing to do with the queue. CI lints the real queue in its own named step
# (D41), where a genuine defect fails under the name of the thing that is
# broken instead of as "1 of N checks FAILED" inside a harness dump.
#
# Nothing was lost with it: `ideas lint:` and its summary counts are asserted
# on fixtures throughout this section, including the two-sections-are-
# independent case below, and the queue block's own content -- next up, decide,
# the 15-row nudge -- was always pinned on fixtures rather than on the live
# file, for the IDEA-47 reason.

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
  'IDEA-3|open|tester|third|-' \
  'IDEA-4|decide|tester|a question only the user can answer|QUESTION: which colour? (a) red (b) blue.'
expect_status 0 "a contiguous sequence passes"
expect_out "ideas lint:" "the ideas section runs at all"
expect_out "0 finding(s) waived, 0 finding(s)" "a gapless file is silent"
expect_out "idea queue:" "and the queue block is printed unconditionally (D18)"
expect_out "next up" "the topmost open row is named (oldest open id since D69)"
expect_out "IDEA-1  first" "and it is the FIRST open row, not the first row"
expect_out "decide row(s)" "decide rows are surfaced"
expect_out "QUESTION: which colour?" "a decide row prints its QUESTION, not just its id (D18)"
expect_out "AGENTS.md, D18" "and points at the duty it is the backstop for"

section "lint: the rest of the idea row checks, each shown FAILING (a"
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
  'IDEA-1|open|tester|first|-'
printf 'IDEA-1\topen\ttester\tfirst again\t-\n' > "$LINTBOX/.aurora/ideas.d/IDEA-2.tsv"
OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"; STATUS=$?
expect_status 1 "a duplicate idea id"
expect_out "duplicate id IDEA-1" "the duplicate is named with both fragments"
expect_out "FINDING  idea-fragment" "and the row/filename mismatch is its own finding (D69)"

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
expect_out "next up   IDEA-1" "the top open row is the oldest open id (D69)"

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
expect_out "waivers line 1" "and the stale waiver names its own file, not just a line number"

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

write_task_rows "$LINTBOX/.aurora" \
  'A|-|crate/src/x.rs|Alpha'\
  'B|-|crate/src/x.rs|Beta, unordered against Alpha'
write_idea_rows "$LINTBOX/.aurora" \
  'IDEA-1|open|tester|a perfectly good row|-'
rm -f "$LINTBOX/.aurora/waivers"
printf '%s\n' '| D7 | A decision | because |' > "$LINTBOX/PLAN.md"
OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"; STATUS=$?
expect_status 1 "a graph finding alone still fails the run"
expect_out "FINDING  overlap" "the graph finding is reported"
expect_out "ideas lint: 1 rows, 0 waiver line(s), 0 finding(s) waived, 0 finding(s)" \
  "and the clean ideas file is reported clean in its own summary"

# --------------------------------------- lint: the D34 correction form (TOOL-25)
#
# `lint_ideas` uses `|` as its tab placeholder, so a fixture cannot type the
# ' || ' correction separator through it. `lint_ideas_raw` takes lines that are
# already tab-separated instead. Two helpers rather than a marker substitution
# because a marker would have to be chosen so as never to appear in a fixture,
# and that is a constraint on every future case rather than on these.
lint_ideas_raw() { # lint_ideas_raw <tab-separated line>...
  local dir="$LINTBOX/.aurora/ideas.d" line id
  write_task_rows "$LINTBOX/.aurora" \
    'A|-|crate/src/x.rs|Alpha, the task a promoted row may name'
  printf '%s\n' '| D7 | A decision a settled row may cite | because |' > "$LINTBOX/PLAN.md"
  rm -rf "$dir"
  rm -f "$LINTBOX/.aurora/waivers"
  mkdir -p "$dir"
  for line in "$@"; do
    case "$line" in '#'*|'') continue ;; esac
    id="${line%%$'\t'*}"
    printf '%s\n' "$line" > "$dir/$id.tsv"
  done
  OUT="$("$LINTBOX/scripts/task.sh" lint 2>&1)"
  STATUS=$?
}

section "lint: D34 lets an OPEN row carry a correction, and nothing else"
echo    "(before TOOL-25 the rule was 'outcome must be -', so a pass that found a"
echo    "premise spent had to EJECT the row to say so -- which is why every later"
echo    "pass re-measured the same rot. Each case is shown in the direction that"
echo    "must FAIL as well as the one that must pass)"

lint_ideas_raw '# fixture' \
  "$(printf 'IDEA-1\topen\ttester\ta row whose premise moved\tcorrected 2026-08-07 by borealis.20260807-165522-0a6: 0.4e shipped remove_solid, so the ownership premise is spent')"
expect_status 0 "an open row carrying one well-formed correction"

lint_ideas_raw '# fixture' \
  "$(printf 'IDEA-1\topen\ttester\tcorrected twice\tcorrected 2026-08-07 by a.1: first || corrected 2026-08-08 by b.2: second')"
expect_status 0 "an open row carrying two corrections joined by ' || '"

# The check this narrows, still firing. If this ever goes green the row is worse
# than useless: a half-filled verdict reads as triaged and the queue loses a row.
lint_ideas_raw '# fixture' \
  "$(printf 'IDEA-1\topen\ttester\ta half-filled verdict\tTOOL-9')"
expect_status 1 "an open row whose outcome is a bare VERDICT is still a finding"
expect_out "FINDING  idea-outcome" "tagged idea-outcome"
expect_out "neither '-' nor a correction" "and says which of the two forms it wanted"

lint_ideas_raw '# fixture' \
  "$(printf 'IDEA-1\topen\ttester\tan undated note\tcorrected by someone: no date at all')"
expect_status 1 "a correction with no ISO date"
expect_out "does not carry" "the finding names the missing part"

lint_ideas_raw '# fixture' \
  "$(printf 'IDEA-1\topen\ttester\tsays nothing\tcorrected 2026-08-07 by a.1:')"
expect_status 1 "a correction that says nothing after the colon"

lint_ideas_raw '# fixture' \
  "$(printf 'IDEA-1\topen\ttester\tone good one bad\tcorrected 2026-08-07 by a.1: fine || just a note')"
expect_status 1 "a second segment that is not a correction"
expect_out "segment 2 of 2" "the finding names WHICH segment is malformed"

# A row that LEFT the queue keeps the corrections it collected, but the verdict
# leads: `promoted` and `settled` are checked by the outcome's FIRST token.
lint_ideas_raw '# fixture' \
  "$(printf 'IDEA-1\tpromoted\ttester\tleft the queue carrying its history\tA -- promoted || corrected 2026-08-07 by a.1: and the premise moved after')"
expect_status 0 "a promoted row whose verdict leads and whose correction trails"

lint_ideas_raw '# fixture' \
  "$(printf 'IDEA-1\tpromoted\ttester\tverdict hidden behind a correction\tcorrected 2026-08-07 by a.1: note || A -- promoted')"
expect_status 1 "a promoted row whose correction LEADS, hiding the task id"
expect_out "never lead it" "the finding says why the order matters"

# ------------------------------------------------ show: cross-references (TOOL-9)
#
# A third sandbox, and SYNTHETIC fixtures rather than assertions against the real
# PLAN.md. Asserting "0.4 is mentioned in eight sections" would encode today's
# headings and line numbers and rot on the next session-log entry -- which is
# IDEA-26's failure mode, and is precisely what this suite must not reintroduce
# while adding a feature that reads PLAN.md.

XREFBOX="$SANDBOX/xrefbox"
mkdir -p "$XREFBOX/scripts" "$XREFBOX/.aurora"
cp "$SCRIPT_UNDER_TEST" "$XREFBOX/scripts/task.sh"
chmod +x "$XREFBOX/scripts/task.sh"

# Two rows own a `mod.rs` on purpose: a basename several declared paths share
# identifies no row, and is the one form that must NOT match.
write_task_rows "$XREFBOX/.aurora" \
  '0.4|-|crate/src/kernel/topo/validate.rs|Topology and validate'\
  '0.4b|0.4|crate/src/kernel/ops|Extrusion, owning a DIRECTORY'\
  '0.9|-|crate/src/kernel/topo/mod.rs|Owns a mod.rs'\
  '1.9|-|crate/src/model/mod.rs|Owns the OTHER mod.rs'\
  'ZZ-1|-|-|A row nothing anywhere mentions'


cat > "$XREFBOX/PLAN.md" <<'EOF'
# Fixture plan

## Session log

An entry mentioning 0.4 exactly once. None of these is a mention of it: 0.4b,
0.4c, 0x4, 0-4, 10.4, v0.4 -- the prefix cases, and the two that a regex would
match because `.` is a metacharacter.

```
# a fenced example whose first line looks like an ATX heading
```

Still inside the session log, after that fence: 0.4 for the second time.

### 0.4 -- the task's own section

Its own section says 0.4 twice: 0.4.

#### a nested heading under it

Nested, so this mention of 0.4 is still the task talking to itself.

### 0.4b -- a different task, which tells 0.4 something

This is where an instruction addressed to 0.4 is parked.
EOF

write_idea_rows "$XREFBOX/.aurora" \
  'IDEA-1|rejected|tester|a rejected row where a correction addressed to 0.4 is parked|closed, and the instruction to 0.4 is still sitting in here' \
  'IDEA-2|open|tester|an open row naming 0.4 by id|-' \
  'IDEA-3|open|tester|a row naming kernel/topo/validate.rs and no id at all|-' \
  'IDEA-4|open|tester|a row naming 0.4b and nothing else|-' \
  'IDEA-5|open|tester|a row naming crate/src/kernel/ops/extrude.rs, a path inside a declared directory|-' \
  'IDEA-6|open|tester|a row naming ops_test.rs and kernel/opsy, siblings sharing a prefix with one|-' \
  'IDEA-7|open|tester|a row naming mod.rs, a basename two declared paths share|-' \
  'IDEA-8|open|tester|a row naming validate.rs, a basename exactly one declared path has|-' \
  'IDEA-9|open|tester|a row naming kernel/topo/mod.rs, that same shared basename with one parent|-'


xref_show() { # xref_show <id>
  OUT="$("$XREFBOX/scripts/task.sh" show "$1" 2>&1)"
  STATUS=$?
}

section "show surfaces what OTHER sections say about a task (TOOL-9): an"
echo    "instruction addressed to one id lives inside another id's section, and"
echo    "until now nothing pointed at it"

xref_show 0.4
expect_status 0 "show with cross-references present"
expect_out "2 section(s)" "only the sections that are not the task's own are counted"
expect_out "4 mention(s)" "and mentions are counted, not lines"
expect_out_re 'x2 +Session log' "a section is one line with a count, not one line per mention"
expect_out "a different task, which tells 0.4 something" \
  "another task's section that mentions this one is reported"

section "...and the suppressions, each of which would be a wrong answer rather"
echo    "than a noisy one"

# Since D42 `show` prints the task's OWN section as a notes block -- that is
# the channel that lets a new row's title stay one line -- so "own" now means:
# in the notes block, and NEVER in the cross-reference LIST, whose lines carry
# the `line N  xM  <heading>` shape asserted against here.
expect_out "PLAN.md notes for 0.4" "the task's own section IS printed, as its notes block (D42)"
expect_out "Its own section says 0.4 twice" "with its body text"
expect_out "Nested, so this mention" "and a nested heading's body -- ownership is inherited into the block"
expect_no_out_re 'x[0-9]+ +0\.4 -- the task' \
  "but the own section is not COUNTED as a cross-reference"
expect_no_out_re 'x[0-9]+ +a nested heading' \
  "nor is a NESTED heading inside it -- inherited ownership suppresses it from the list"
expect_no_out "an ATX heading" \
  "a fenced example whose first line starts with # does not become a section"
expect_no_out "IDEA-4" \
  "0.4b is not 0.4: ids are not prefix-free, and a substring match reports four other tasks"

section "idea rows, including the rejected ones -- three deliberate"
echo    "corrections are parked inside rejected rows today, where nothing reads them"

expect_out "IDEA-2" "an open row naming the id is reported"
expect_out "IDEA-1" "and a REJECTED row naming it is too"
ID_ORDER="$(printf '%s\n' "$OUT" \
  | sed -n '/^idea rows naming 0\.4:$/,/^$/p' \
  | sed -n 's/^ *[a-z][a-z]*  *\(IDEA-[0-9][0-9]*\) .*/\1/p' \
  | tr '\n' ' ' | sed 's/ *$//')"
expect_eq "$ID_ORDER" "IDEA-2 IDEA-1" \
  "open rows come first, and filing order (id order, D69) is kept inside each group"

section "idea rows naming one of the task's FILES and no id at all"
echo    "(IDEA-55) -- the majority case, because an agent who cannot find an owner"
echo    "writes down the file it could not place"

expect_out "IDEA-3" "a row naming the file by a path suffix is found"
expect_out "IDEA-8" "and by a bare basename, when exactly one declared path has it"

# The pair that makes the rule non-vacuous: ONE task, ONE file, two ways of
# naming it. `kernel/topo/mod.rs` resolves to a single row and is found; bare
# `mod.rs` is shared by two declared paths and is found by neither, because
# attributing every mention of it to both is worse than missing one.
xref_show 0.9
expect_out "IDEA-9" "a shared basename still matches once it carries a parent component"
expect_no_out "IDEA-7" \
  "but bare, a basename TWO declared paths share matches neither: it identifies no row"

xref_show 0.4b
expect_out "IDEA-5" "a declared DIRECTORY matches a path beneath it (containment)"
expect_no_out "IDEA-6" \
  "but not a sibling sharing its prefix -- the same rule lint's overlaps() applies"
expect_out "IDEA-4" "and the id half still works for a task whose id is another's prefix"

section "silence is the right answer when there is nothing to say -- some tasks"
echo    "have no id-prefixed PLAN.md section at all and that is not a defect"

xref_show ZZ-1
expect_status 0 "show on a task nothing mentions"
expect_no_out "PLAN.md sections about" "no PLAN.md block"
expect_no_out "idea rows naming" "no ideas block"
expect_out "Design notes for ZZ-1" "and the closing pointer is still printed"

# One function, two consumers: `claim` ends by calling `show`, which is what puts
# this in front of an agent at the moment it takes the task and has read nothing.
OUT="$("$XREFBOX/scripts/task.sh" claim 0.4 corona 2>&1)"; STATUS=$?
expect_status 0 "claim a task in the xref fixture"
expect_out "PLAN.md sections about 0.4" "claim surfaces the cross-references too"

section "the PLAN.d brief is the task's OWN notes (D71): printed whole, never"
echo    "a cross-reference to itself -- while another id's brief naming the"
echo    "task IS one, and the README is neither"

mkdir -p "$XREFBOX/PLAN.d"
printf '%s\n' '### 0.4 -- the brief, split out of PLAN.md by A4' 'Fragment body mentioning 0.4 itself.' \
  > "$XREFBOX/PLAN.d/0.4.md"
printf '%s\n' '### 0.4b -- extrusion brief' 'An instruction addressed to 0.4, parked in a neighbour brief.' \
  > "$XREFBOX/PLAN.d/0.4b.md"
printf '%s\n' 'A README naming 0.4, documentation rather than a brief.' \
  > "$XREFBOX/PLAN.d/README.md"

xref_show 0.4
expect_status 0 "show with briefs present"
expect_out "PLAN.d/0.4.md -- the brief for 0.4" "the own brief is printed as the notes block"
expect_out "Fragment body mentioning 0.4 itself" "with its body"
expect_out "PLAN.d briefs about 0.4" "another id's brief naming the task is a cross-reference"
expect_out_re 'PLAN\.d/0\.4b\.md +x1' "named by file, with a mention count"
expect_no_out_re 'PLAN\.d/0\.4\.md +x[0-9]' "the own brief is not COUNTED as a cross-reference"
expect_no_out "README" "and the README is neither a brief nor a cross-reference"

# The brief and the PLAN.md scan are additive, not either-or: a pre-D71 row
# (Wave 2.5's `####` briefs) keeps notes in PLAN.md, and an id may have both.
expect_out "PLAN.md notes for 0.4" "the PLAN.md own-section block still prints beside the brief"

section "the awk local-list guard (TOOL-389): a function whose loop index is"
echo    "absent from its parameter local-list is NAMED -- the measured 2026-08-17"
echo    "wedge was one such omission (iskind's i) resetting the caller's loop counter"

# The guard lives in task.sh as awk_locals_scan: the program text is
# awk_locals_scan_program(), run against a FILE holding awk source. What is
# under test here is the GUARD's behaviour -- that the exact bug class that
# hung `status` for 3m51s is flagged, and that the file's correct functions
# pass. The fixtures are the two shapes the evidence names: the measured
# offender (iskind without `i`) and the file's own model of the discipline
# (natkey WITH `i`).

AWKBOX="$SANDBOX/awkbox"
mkdir -p "$AWKBOX/scripts"
cp "$SCRIPT_UNDER_TEST" "$AWKBOX/scripts/task.sh"
chmod +x "$AWKBOX/scripts/task.sh"

# The red fixture is the iskind shape VERBATIM, minus the `i` in the local
# list -- the one-word omission whose effect was 30,358 duplicate lines and a
# wedged downstream sort. The guard has to name the function and the variable.
#
# The header carries the `# awk-locals: fixture` marker for the PRELUDE LEG
# (TOOL-398), which scans this whole file and would otherwise read this
# deliberate defect as a real one. The marker is read by the leg only: the
# scanner knows nothing of it, so the fixture written from this heredoc is
# still flagged below -- which is what makes the marker safe to add here.
cat > "$AWKBOX/iskind-undeclared.awk" <<'RED'
function iskind(files_csv,   nf, f, k, p, one) {  # awk-locals: fixture -- undeclared on purpose
  if (files_csv == "-" || files_csv == "") return 0
  nf = split(files_csv, f, ",")
  for (i = 1; i <= nf; i++) {
    one = 0
    for (k = 1; k <= ncp; k++) {
      p = cp[k]
      if (p == "") continue
      if (p == "PLAN.md") { if (f[i] == p) one = 1 }
      else if (substr(f[i], 1, length(p)) == p) one = 1
    }
    if (!one) return 0
  }
  return 1
}
RED
# The two guard functions are extracted by LINE RANGE, not a sed ,/^}/ range:
# awk_locals_scan_program's body is a heredoc whose awk text carries bare `}`
# lines, and a ,/^}/ range ends the extraction mid-heredoc (measured: the
# first cut of this case extracted 67 lines and died `unexpected end of
# file`). That rule has ONE implementation, awk_locals_guard_load in the
# prelude, because the leg up there needs the same extraction and two copies
# of a range would drift the day task.sh's layout moves.
if awk_locals_guard_load "$AWKBOX/scripts/task.sh" "$AWKBOX/guard-fns.sh"; then
  pass "the guard functions extract from the script under test, parse and load"
else
  fail "the guard functions extract from the script under test, parse and load"
fi
OUT="$(awk_locals_scan "$AWKBOX/iskind-undeclared.awk" 2>&1)"; STATUS=$?
expect_status 1 "an undeclared loop index fails the guard"
expect_out "OFFENDER" "the finding is tagged"
expect_out "iskind" "the finding names the function"
expect_out "undeclared i" "and the variable the local-list omitted"

# The green half is the file's own proof the discipline is writable: natkey
# DECLARES `i` (natkey(s, out, i, c, num)), and a guard that reddened it
# anyway would be a lint agents route around, not keep. A split-target
# fixture stands beside the loop one: `split(x, arr, ...)` assigns `arr` the
# same way `for (i ...` assigns `i`, and a guard blind to it misses half the
# scratch-variable class.
cat > "$AWKBOX/natkey-declared.awk" <<'GREEN'
function natkey(s,   out, i, c, num) {
  out = ""; num = ""
  for (i = 1; i <= length(s); i++) {
    c = substr(s, i, 1)
    if (c >= "0" && c <= "9") { num = num c; continue }
    if (num != "") { out = out sprintf("%08d", num + 0); num = "" }
    out = out c
  }
  if (num != "") out = out sprintf("%08d", num + 0)
  return out
}
GREEN
OUT="$(awk_locals_scan "$AWKBOX/natkey-declared.awk" 2>&1)"; STATUS=$?
expect_status 0 "a function declaring every assigned variable passes"
expect_no_out "OFFENDER" "and names nothing"

cat > "$AWKBOX/split-undeclared.awk" <<'SPLITRED'
function fkey_of(check, args,   a, b, n, m, t, s) {  # awk-locals: fixture -- undeclared on purpose
  n = split(check, a, /[ \t]+/)
  for (i = 1; i <= n; i++) { s = s a[i] }
  return s
}
SPLITRED
OUT="$(awk_locals_scan "$AWKBOX/split-undeclared.awk" 2>&1)"; STATUS=$?
expect_status 1 "a split-target omission is the same bug class"
expect_out "undeclared i" "and is caught at the loop half too"

# The load-bearing case: the guard run over the REAL scripts/task.sh is
# green. A guard that cannot pass the file it guards is a false-positive
# machine (the class TOOL-2's pass-only-test warning names), and this is
# also the non-vacuity proof in the other direction -- combined with the
# fixture reds above, green here means the file's own functions all keep the
# discipline the guard enforces.
OUT="$(awk_locals_scan "$AWKBOX/scripts/task.sh" 2>&1)"; STATUS=$?
expect_status 0 "the guard passes scripts/task.sh itself"
expect_no_out "OFFENDER" "no live function trips it (natkey/iskind keep the discipline)"

section "the awk local-list LEG (TOOL-398): the guard runs over BOTH"
echo    "coordination scripts, in the PRELUDE -- and the awk this file is"
echo    "deliberately broken in DECLARES itself rather than being skipped"

# Why the prelude and not a case here: the bug class WEDGES, and most chunks of
# this suite call `status`, so a counted check would be unreachable in exactly
# the run it exists for. What is counted here is the leg's own arithmetic --
# every marker earns its keep, the leg is green once they are subtracted, and
# an UNMARKED omission planted in this very file still refuses the suite.
#
# This file was the second of the two scripts and the reason the leg is a task
# of its own: scanned raw it is RED, because the fixtures above are undeclared
# on purpose. Skipping the file was the alternative, and it would have left
# every awk function anyone adds here unguarded forever.

# (1) The markers are not idle. Each one names a function the RAW guard really
# flags -- so a marker can never sit on a function that is fine and quietly
# widen the exemption. The list comes out of the file, never a second copy, so
# a fixture added or retired moves it.
AWK_LEG_MARKED="$(sed -n 's/^[[:space:]]*function[[:space:]]\{1,\}\([A-Za-z_][A-Za-z0-9_]*\).*#[[:space:]]*awk-locals:[[:space:]]*fixture.*/\1/p' "$SELF")"
AWK_LEG_RAW="$(awk_locals_scan "$SELF" 2>&1)"; AWK_LEG_RAW_RC=$?
OUT="$AWK_LEG_RAW"; STATUS="$AWK_LEG_RAW_RC"
expect_status 1 "the RAW guard over this file is red -- its fixture awk is undeclared on purpose"
expect_eq "$(printf '%s\n' "$AWK_LEG_MARKED" | grep -c '[A-Za-z]')" \
  "$(printf '%s\n' "$AWK_LEG_RAW" | grep -c '^OFFENDER ')" \
  "and it names exactly as many functions as this file marks as fixtures"
AWK_LEG_IDLE=""
while read -r _awk_m; do
  [[ -n "$_awk_m" ]] || continue
  # grep -c, never grep -q: the file's own SIGPIPE-under-pipefail rule.
  if [[ "$(printf '%s\n' "$AWK_LEG_RAW" | grep -c "function $_awk_m ")" -eq 0 ]]; then
    AWK_LEG_IDLE="$AWK_LEG_IDLE $_awk_m"
  fi
done <<< "$AWK_LEG_MARKED"
expect_eq "$AWK_LEG_IDLE" "" "every '# awk-locals: fixture' marker names one of them"

# (2) The leg itself: green over both scripts. The markers are the whole
# difference between this and (1) -- nothing else about the file changed.
OUT="$(awk_locals_leg_scan "$SELF")"; STATUS=0
expect_eq "$OUT" "" "the LEG over this file is clean once the marked fixtures are subtracted"
OUT="$(awk_locals_leg_scan "$AWKBOX/scripts/task.sh")"; STATUS=0
expect_eq "$OUT" "" "and clean over the script under test, which marks nothing"

# (3) The planted fixture, in the shape chunk 1 uses for the prelude-expect_
# guard: plant the omission in a COPY of this file and run it. The target is
# the GREEN natkey fixture -- this file's one awk function with a local list
# and no marker -- because the property under test is that an UNMARKED
# function anywhere in the file is checked. One line differs, so the red can
# only come from the leg.
AWK_LEG_PLANTED="$SANDBOX/planted-awk-locals.sh"
sed 's/^function natkey(s,   out, i, c, num) {$/function natkey(s,   out, c, num) {/' \
  "$SELF" > "$AWK_LEG_PLANTED"
expect_eq "$(diff "$SELF" "$AWK_LEG_PLANTED" | grep -c '^[<>]')" "2" \
  "the plant is one line: natkey's local list, minus its loop index"
if bash "$AWK_LEG_PLANTED" "$SCRIPT_UNDER_TEST" >"$SANDBOX/planted-awk.out" 2>&1; then
  fail "an undeclared loop index planted in THIS file refuses the suite (it ran GREEN)"
else
  pass "an undeclared loop index planted in THIS file refuses the suite"
fi
OUT="$(cat "$SANDBOX/planted-awk.out")"; STATUS=0
expect_out "natkey" "the refusal names the function"
expect_out "undeclared i" "and the variable its local list dropped"
expect_out "awk-locals: fixture" "with the escape hatch for deliberate awk spelled out"
# The refusal happened in the PRELUDE: the banner every mode prints on its way
# into the suite is absent, which is what makes this leg reach a wedge before
# the wedge reaches the harness timeout.
expect_no_out "script under test:" "and it refused BEFORE the suite ran anything"
unset AWKBOX AWK_LEG_MARKED AWK_LEG_RAW AWK_LEG_RAW_RC AWK_LEG_IDLE AWK_LEG_PLANTED

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 6 of $CHUNK_COUNT: $(chunk_label 6) (sequential, --jobs 1)" >&2; fi

# ------------------------------------------------------------------- mint box
#
# TOOL-52 (promotes IDEA-148): task and idea ids were READ off the files, not
# allocated, so two concurrent filings took one number -- TOOL-33 landed as two
# rows -- and a number chosen but never filed burned in silence (TOOL-51).
# `mint` allocates with a ref-CAS create on the board (D67/D73), the primitive
# `claim` wins races with.
#
# A fresh box rather than the main sandbox: the floor scan reads EVERY
# coordination file, so a fixture borrowing state from the cases above would
# change meaning whenever one of them edits a file. AURORA_AGENT is stripped in
# every helper (IDEA-101's lesson): the agent most likely to run this suite is
# the one with it exported, and `mint` falls back to it by design.

MINTBOX="$SANDBOX/mintbox"
mkdir -p "$MINTBOX/scripts" "$MINTBOX/.aurora"
cp "$SCRIPT_UNDER_TEST" "$MINTBOX/scripts/task.sh"
chmod +x "$MINTBOX/scripts/task.sh"
make_box_board "$MINTBOX"

write_task_rows "$MINTBOX/.aurora" \
  'TOOL-7|-|scripts/x.sh|The highest TOOL row on this fixture board'\
  'A|-|crate/src/x.rs|A row whose id carries no number at all'


mint_run() { # mint_run <args...>  -- merged output, like run()
  OUT="$(env -u AURORA_AGENT "$MINTBOX/scripts/task.sh" "$@" 2>&1)"
  STATUS=$?
}

# Stdout alone: the minted id is meant to be captured with $(...), so anything
# beside it on stdout is a defect, and expect_eq on this catches exactly that.
mint_value() { # mint_value <args...>
  env -u AURORA_AGENT "$MINTBOX/scripts/task.sh" "$@" 2>/dev/null
}

section "mint: usage errors refuse before touching anything"

mint_run mint
expect_status 2 "mint with no kind"
expect_out "task.sh mint <task|idea|decision>" "and says what it wanted"
mint_run mint widget
expect_status 2 "mint with an unknown kind"
expect_out "unknown kind 'widget'" "the bad kind is named"
expect_no_file "$MINTBOX/.aurora/ids" "a refused mint creates no local record directory"
if [[ -z "$(board_ls "$MINTBOX" ids)" ]]; then
  pass "and reserves nothing on the board"
else
  fail "and reserves nothing on the board"
fi

section "mint allocates ABOVE every source an id survives in: rows, prior"
echo    "mints, completion markers, PLAN.md prose (TOOL-51's only trace)"

expect_eq "$(mint_value mint task tester.20260808-000000-abc)" "TOOL-8" \
  "the first mint clears the highest task row, and stdout is the bare id"
if board_has_ref "$MINTBOX" ids/TOOL-8; then
  pass "the mint is recorded on the board (refs/aurora/ids/TOOL-8)"
else
  fail "the mint is recorded on the board (refs/aurora/ids/TOOL-8)"
fi
expect_no_file "$MINTBOX/.aurora/ids" "and no local .aurora/ids/ is created (D73: the board is the record)"
expect_eq "$(board_blob_field "$MINTBOX" ids/TOOL-8 by)" "tester.20260808-000000-abc" \
  "the record names the minter"

expect_eq "$(mint_value mint task tester.20260808-000000-abc)" "TOOL-9" \
  "a second mint advances although NO row was filed: a burned number is never reissued"

mkdir -p "$MINTBOX/.aurora/done"
: > "$MINTBOX/.aurora/done/TOOL-30"
expect_eq "$(mint_value mint task tester.20260808-000000-abc)" "TOOL-31" \
  "a completion marker with no surviving row still raises the floor (D41 removed six such rows)"

printf '%s\n' 'Session log: TOOL-51 was filed and withdrawn within minutes.' > "$MINTBOX/PLAN.md"
expect_eq "$(mint_value mint tool tester.20260808-000000-abc)" "TOOL-52" \
  "a PLAN.md prose mention raises it too -- TOOL-51 must never be reissued (and 'tool' aliases 'task')"

section "mint: the two families are independent -- a TOOL mention must not"
echo    "advance the IDEA floor, nor the reverse"

write_idea_rows "$MINTBOX/.aurora" \
  'IDEA-1|open|tester|first|-' \
  'IDEA-2|open|tester|second|-'
printf '%s\n' 'IDEA-5|rejected|tester|an archived row|no' \
  | tr '|' '\t' > "$MINTBOX/.aurora/ideas-archive.tsv"
expect_eq "$(mint_value mint idea tester.20260808-000000-abc)" "IDEA-6" \
  "the frozen archive is a floor (D42), and TOOL-52/51 in the sources moved nothing"
expect_eq "$(mint_value mint task tester.20260808-000000-abc)" "TOOL-53" \
  "and IDEA rows move no TOOL number"

section "mint: an unresolvable caller is recorded as 'unknown' and noted, never"
echo    "refused -- filing is claimless by design, unlike claim (D53)"

mint_run mint idea
expect_status 0 "mint with no who, no AURORA_AGENT and no session recorded"
expect_out "IDEA-7" "the id is still allocated"
expect_out "the record says 'unknown'" "and the attribution loss is said out loud"
expect_eq "$(board_blob_field "$MINTBOX" ids/IDEA-7 by)" "unknown" \
  "the record holds 'unknown' rather than an empty field"

section "mint: CONCURRENT mints cannot share a number, whatever the"
echo    "interleaving -- the ref-CAS create is the arbiter (D67), and each"
echo    "loser advances, so four racers take exactly four contiguous ids"

wipe_namespace "$MINTBOX" ids
for i in 1 2 3 4; do
  env -u AURORA_AGENT "$MINTBOX/scripts/task.sh" mint idea "racer.20260808-00000$i-abc" \
    > "$MINTBOX/m$i.out" 2>/dev/null &
done
wait
RACE_GOT="$(cat "$MINTBOX/m1.out" "$MINTBOX/m2.out" "$MINTBOX/m3.out" "$MINTBOX/m4.out" \
  | sort | tr '\n' ' ' | sed 's/ $//')"
expect_eq "$RACE_GOT" "IDEA-6 IDEA-7 IDEA-8 IDEA-9" \
  "four concurrent mints from a floor of IDEA-5: four distinct contiguous ids"
for MID_REF in IDEA-6 IDEA-7 IDEA-8 IDEA-9; do
  if board_has_ref "$MINTBOX" "ids/$MID_REF"; then
    pass "each winner's record exists on the board: $MID_REF"
  else
    fail "each winner's record exists on the board: $MID_REF"
  fi
done

section "lint + mint (TOOL-52's brief): a SAME-DAY reservation counts as"
echo    "filling its slot -- the mint-to-append window must not read as a gap"
echo    "-- and is listed in the queue block instead of found against"

wipe_namespace "$MINTBOX" ids
rm -f "$MINTBOX/.aurora/ideas-archive.tsv"
write_idea_rows "$MINTBOX/.aurora" \
  'IDEA-1|open|tester|first|-' \
  'IDEA-2|open|tester|second|-'

MID="$(mint_value mint idea tester.20260808-000000-abc)"
NID="$(mint_value mint idea neighbour.20260808-111111-fff)"
expect_eq "$MID" "IDEA-3" "the slower filer's mint"
expect_eq "$NID" "IDEA-4" "the neighbour's mint, one above it"
printf 'IDEA-4\topen\tneighbour.20260808-111111-fff\tthe neighbour filed theirs first\t-\n' \
  > "$MINTBOX/.aurora/ideas.d/IDEA-4.tsv"
mint_run lint
expect_status 0 "a higher id filed over a same-day reservation: NOT a finding"
expect_no_out "FINDING" "no finding of any kind"
expect_out "unfiled reservation(s) from today" "but the open window is listed in the queue block"
expect_out_re 'IDEA-3 +minted by tester\.20260808-000000-abc' "naming the id and its minter"

MTID="$(mint_value mint task tester.20260808-000000-abc)"
expect_eq "$MTID" "TOOL-52" "a TOOL mint in the same tree (floor: the PLAN.md prose mention)"
mint_run lint
expect_status 0 "a same-day TOOL reservation is not a finding either"
expect_out_re 'TOOL-52 +minted by tester\.20260808-000000-abc' "and is listed beside the IDEA one"
drop_ref "$MINTBOX" ids/TOOL-52

section "lint + mint: an ABANDONED reservation -- older than today, no row"
echo    "anywhere -- is reported, not silently forgiven (TOOL-51's case, made"
echo    "visible): idea-gap under the filed ceiling, mint-stale everywhere the"
echo    "gap check cannot see (any TOOL-<n>, an IDEA-<n> beyond the ceiling)"

# Age IDEA-3's reservation: same record, same minter, a 2020 timestamp. A ref
# is create-only, so ageing is drop-and-reseed rather than an in-place write.
drop_ref "$MINTBOX" ids/IDEA-3
seed_ref "$MINTBOX" ids/IDEA-3 \
  'id: IDEA-3' 'by: tester.20260808-000000-abc' 'at: 2020-01-01T00:00:00Z'
for STALE in IDEA-77 TOOL-3; do
  seed_ref "$MINTBOX" "ids/$STALE" \
    "id: $STALE" 'by: tester.20260808-000000-abc' 'at: 2020-01-01T00:00:00Z'
done
# A mangled `by` must not smuggle a separator into the packed id,by,at list
# and corrupt the records after its own.
seed_ref "$MINTBOX" ids/TOOL-99 \
  'id: TOOL-99' 'by: evil,name;here' 'at: 2020-01-01T00:00:00Z'
mint_run lint
expect_status 1 "four aged reservations: red"
expect_out "FINDING  idea-gap" "under the filed ceiling it is the gap check that says it"
expect_out "IDEA-3 is missing" "naming the hole"
expect_out "minted by tester.20260808-000000-abc" "attributed to the minter the record names"
expect_out "TOOL-51's case" "and read as an abandoned reservation, not a lost row"
expect_out "FINDING  mint-stale" "beyond the gap check's sight the new check fires"
expect_out "TOOL-99 was minted by evilnamehere" \
  "separators are stripped on the way in, so one bad record cannot corrupt the rest"
expect_out "IDEA-77 was minted by" "an IDEA beyond the filed ceiling is mint-stale, not a gap"
expect_out "TOOL-3 was minted by" \
  "and TOOL-3 is not landed by TOOL-30's marker: the landed-grep is token-bounded"
expect_no_out "unfiled reservation(s) from today" "an aged record is no longer 'pending'"
expect_no_out_re 'TOOL-52 +(was )?minted' "a record deleted after landing nowhere is simply gone"

printf '%s\n' \
  '# lint-waive: idea-gap IDEA-3  -- burned: minted 2020, never filed' \
  '# lint-waive: mint-stale IDEA-77  -- burned' \
  '# lint-waive: mint-stale TOOL-99  -- burned' \
  '# lint-waive: mint-stale TOOL-3  -- burned' \
  >> "$MINTBOX/.aurora/waivers"
mint_run lint
expect_status 0 "the documented remedy -- waive lines -- clears all four"

rm -f "$MINTBOX/.aurora/waivers"
drop_ref "$MINTBOX" ids/IDEA-77
drop_ref "$MINTBOX" ids/TOOL-99
drop_ref "$MINTBOX" ids/TOOL-3
printf 'IDEA-3\topen\ttester.20260808-000000-abc\tthe filing landed after all\t-\n' \
  > "$MINTBOX/.aurora/ideas.d/IDEA-3.tsv"
mint_run lint
expect_status 0 "a LANDED row silences its record at any age, untouched"
expect_no_out "minted by" "fully silent: a landed mint is history, not a report"

section "lint + mint: the landed filter survives sources past the pipe buffer"
echo    "(TOOL-54): grep -q exits at its first match and closes the pipe, so"
echo    "with printf-into-grep the writer died of SIGPIPE past 64 KB and"
echo    "pipefail read a FILED id as an unfiled reservation (measured rc=141"
echo    "on the real board: TOOL-53, filed two minutes after its mint)"

# TOOL-7 is a row on this box's board -- among the FIRST bytes the landed
# scan reads -- so a match-and-exit grep is done with it while the ballast
# below is still in flight. The record is AGED: an un-landed verdict is then
# not a quiet listing but a mint-stale FINDING, which is exactly how the
# defect presented on the real board.
seed_ref "$MINTBOX" ids/TOOL-7 \
  'id: TOOL-7' 'by: tester.20260808-000000-abc' 'at: 2020-01-01T00:00:00Z'
# ~480 KB of ballast in the archive, four times the 64 KB default pipe buffer
# -- the size every fixture above fits under, which is why no earlier case
# could see this defect. The lines are ROWS, not comments, and that is a
# TOOL-60 correction rather than a style change: the landed scan reads first
# fields now, so comment ballast never reaches it and this case would have
# gone on passing while measuring nothing. No line carries a PREFIX-<digits>
# token, so the mint floor is untouched, and the archive parser takes only
# `IDEA-<n>` first fields, so its ceiling is untouched too.
awk 'BEGIN { line = "ballast:"; for (i = 0; i < 68; i++) line = line " x";
             for (i = 0; i < 3200; i++) print line }' \
  > "$MINTBOX/.aurora/ideas-archive.tsv"
mint_run lint
expect_status 0 "a landed id stays landed past the pipe buffer"
expect_no_out "TOOL-7 was minted" "no mint-stale accusation against a filed row"
expect_no_out "unfiled reservation" "and no pending listing either"
drop_ref "$MINTBOX" ids/TOOL-7
rm -f "$MINTBOX/.aurora/ideas-archive.tsv"

section "lint + mint (TOOL-60): PROSE lands nothing. A row is a filing and a"
echo    "marker is a completion; a brief that merely NAMES an id is neither, so"
echo    "it can neither silence a live reservation nor forgive a burned number"

# Both directions of one filter, and the asymmetry is the point: over-counting
# is correct for `mint`'s floor -- burning a number costs nothing -- and wrong
# here, where it decides whether a reservation is still owed a row. Measured
# 2026-08-09, twice, in the same hour: IDEA-178's brief named the id it was
# about, and that single token flipped the pending listing into a FALSE
# idea-gap FINDING; the second draft did it again with the day's live
# reservation. Prose cannot be written around, which is why the filter moved
# rather than the briefs.
write_idea_rows "$MINTBOX/.aurora" \
  'IDEA-1|open|tester|first|-' \
  'IDEA-2|open|tester|second|-' \
  'IDEA-3|open|tester|third|-' \
  'IDEA-4|open|tester|fourth|-'
PROSE_ID="$(mint_value mint idea tester.20260808-000000-abc)"
expect_eq "$PROSE_ID" "IDEA-5" "a fresh same-day reservation, one above the filed ceiling"

# Now say its name in both places a brief gets written -- the decision log, and
# the text of a row that is NOT it. Written after the mint on purpose: the
# floor scan reads prose too, so a mention that existed first would simply have
# pushed the number up.
printf '%s\n' 'Session log: IDEA-5 is the reservation this brief is about.' \
  >> "$MINTBOX/PLAN.md"
write_idea_rows "$MINTBOX/.aurora" \
  'IDEA-1|open|tester|a row whose TEXT names IDEA-5 without filing it|-' \
  'IDEA-2|open|tester|second|-' \
  'IDEA-3|open|tester|third|-' \
  'IDEA-4|open|tester|fourth|-'

mint_run lint
expect_status 0 "a same-day reservation named only in prose is not a finding"
expect_out "unfiled reservation(s) from today" "it is still PENDING: prose did not land it"
expect_out_re 'IDEA-5 +minted by tester\.20260808-000000-abc' \
  "and the listing still names the id and its minter"

drop_ref "$MINTBOX" ids/IDEA-5
seed_ref "$MINTBOX" ids/IDEA-5 \
  'id: IDEA-5' 'by: tester.20260808-000000-abc' 'at: 2020-01-01T00:00:00Z'
mint_run lint
expect_status 1 "the same record, aged: prose does not forgive a burn either"
expect_out "FINDING  mint-stale" "the abandoned reservation is reported"
expect_out "IDEA-5 was minted by" "by id and minter, so it can be waived or filed"

printf 'IDEA-5\topen\ttester\tthe filing that was owed all along\t-\n' \
  > "$MINTBOX/.aurora/ideas.d/IDEA-5.tsv"
mint_run lint
expect_status 0 "filing the ROW lands it -- the one thing prose was standing in for"
expect_no_out "minted by" "and the record goes quiet at any age, exactly as before"

# The other half of "landed": a completion marker. TOOL ids skip the gap check
# entirely, so this direction has to be shown on its own.
seed_ref "$MINTBOX" ids/TOOL-42 \
  'id: TOOL-42' 'by: tester.20260808-000000-abc' 'at: 2020-01-01T00:00:00Z'
printf '%s\n' 'Session log: TOOL-42 came up and was talked about at length.' \
  >> "$MINTBOX/PLAN.md"
mint_run lint
expect_status 1 "an aged TOOL reservation a session log discusses is still stale"
expect_out "TOOL-42 was minted by" "prose in the decision log lands no task id either"
: > "$MINTBOX/.aurora/done/TOOL-42"
mint_run lint
expect_status 0 "its completion MARKER lands it, with no row anywhere"
expect_no_out "TOOL-42 was minted" "a finished task is not an abandoned reservation"

# Row anchoring retires a guard, and the guard's absence needs its own case.
# The landed scan used to read whole lines, so waiving `mint-stale TOOL-43`
# wrote the id into the queue file, the record read as LANDED, the finding vanished
# -- and the waiver that cleared it was then reported stale. A waive line is a
# comment, so under row anchoring it is structurally not a filing.
seed_ref "$MINTBOX" ids/TOOL-43 \
  'id: TOOL-43' 'by: tester.20260808-000000-abc' 'at: 2020-01-01T00:00:00Z'
mint_run lint
expect_status 1 "a fourth aged reservation, unwaived"
expect_out "TOOL-43 was minted by" "reported first, so the waiver below has something to clear"
printf '%s\n' '# lint-waive: mint-stale TOOL-43  -- burned: minted, never filed' \
  >> "$MINTBOX/.aurora/waivers"
mint_run lint
expect_status 0 "the waiver clears it"
expect_no_out "stale waiver" "and does not eat itself by reading as the filing it waives"
drop_ref "$MINTBOX" ids/TOOL-42
drop_ref "$MINTBOX" ids/TOOL-43
rm -f "$MINTBOX/.aurora/waivers"

section "mint burn (TOOL-80): a reservation that will never be filed is"
echo    "RECORDED as burned, on the day it burns -- which is the day a"
echo    "lint-waive line could not do it, a waiver matching no finding being"
echo    "itself stale-waiver red (measured 2026-08-11: TOOL-70/71/72)"

wipe_namespace "$MINTBOX" ids
wipe_namespace "$MINTBOX" burns
rm -f "$MINTBOX/.aurora/waivers"
write_idea_rows "$MINTBOX/.aurora" \
  'IDEA-1|open|tester|first|-' \
  'IDEA-2|open|tester|second|-'

mint_run mint burn
expect_status 2 "mint burn with no id"
expect_out "task.sh mint burn <id> <who> -- <reason>" "and says what it wanted"
mint_run mint burn TOOL-90 tester.20260808-000000-abc
expect_status 2 "mint burn with no '--' and no reason"
expect_out "wants '--'" "the separator it wanted is named"
mint_run mint burn TOOL-90 tester.20260808-000000-abc --
expect_status 2 "mint burn with an EMPTY reason"
expect_out "needs a reason" "refused: the record is the only trace a burned number leaves"
mint_run mint burn TOOL-90 tester.20260808-000000-abc -- never allocated here
expect_status 2 "mint burn of an id the board never reserved"
expect_out "no reservation for 'TOOL-90'" "named, with nothing invented about it"
if [[ -z "$(board_ls "$MINTBOX" burns)" ]]; then
  pass "and every refusal so far recorded nothing"
else
  fail "and every refusal so far recorded nothing"
fi

# The brief's error case: an id a coordination file already names. TOOL-7 is a
# ROW on this box, so the refusal must name the file rather than the id alone
# -- "it is already filed" is only actionable if the reader is told where.
mint_run mint burn TOOL-7 tester.20260808-000000-abc -- filed long ago
expect_status 2 "mint burn of an id a coordination file names"
expect_out "is FILED" "refused"
expect_out "tasks.d/TOOL-7.tsv" "and the FILE that names it is named"

seed_ref "$MINTBOX" ids/TOOL-90 \
  'id: TOOL-90' 'by: airglow.20260808-000000-fff' 'at: 2020-01-01T00:00:00Z'
mint_run lint
expect_status 1 "an aged, unburned reservation is mint-stale exactly as before"
expect_out "FINDING  mint-stale" "the finding is unchanged"
expect_out "mint burn TOOL-90" "and now names the command that answers it"

mint_run mint burn TOOL-90 keogram.20260808-000000-ddd -- the row needed a dep edge into a locked file
expect_status 0 "the burn is recorded"
expect_out "BURNED TOOL-90" "and says so"
expect_eq "$(board_blob_field "$MINTBOX" burns/TOOL-90 burned-by)" "keogram.20260808-000000-ddd" \
  "the record on the board names the burner"
expect_eq "$(board_blob_field "$MINTBOX" burns/TOOL-90 reason)" \
  "the row needed a dep edge into a locked file" "and carries the reason whole"
if board_has_ref "$MINTBOX" ids/TOOL-90; then
  pass "the RESERVATION is untouched: a burn is a record about it, never its removal"
else
  fail "the RESERVATION is untouched: a burn is a record about it, never its removal"
fi

mint_run lint
expect_status 0 "and lint is green the SAME DAY -- no waiver owed, and none possible"
expect_no_out "FINDING" "no finding of any kind"
expect_out "burned reservation(s)" "the burn is a NOTE in the queue block, never silence"
expect_out_re 'TOOL-90 +burned by keogram\.20260808-000000-ddd' "naming the id and the burner"
expect_out "dep edge into a locked file" "and the reason, which is the number's only explanation"

expect_eq "$(mint_value mint task tester.20260808-000000-abc)" "TOOL-91" \
  "a burned number is never reissued: the next mint still walks past it (TOOL-52)"
drop_ref "$MINTBOX" ids/TOOL-91

# The other check that can see a reservation: the id-GAP under the filed
# ceiling, which reads the same records from the other side. One burn, one
# reading -- a burned hole must not be an idea-gap FINDING either.
write_idea_rows "$MINTBOX/.aurora" \
  'IDEA-1|open|tester|first|-' \
  'IDEA-2|open|tester|second|-' \
  'IDEA-4|open|tester|fourth, so IDEA-3 is a hole under the ceiling|-'
seed_ref "$MINTBOX" ids/IDEA-3 \
  'id: IDEA-3' 'by: airglow.20260808-000000-fff' 'at: 2020-01-01T00:00:00Z'
mint_run lint
expect_status 1 "the aged hole is an idea-gap finding while nothing accounts for it"
expect_out "FINDING  idea-gap" "reported by the gap check, as before"
expect_out "mint burn IDEA-3" "which now names the command too"
mint_run mint burn IDEA-3 keogram.20260808-000000-ddd -- content landed as IDEA-4 instead
expect_status 0 "burning the hole"
mint_run lint
expect_status 0 "clears the gap check as well as the mint-records check"
expect_no_out "FINDING" "one record, both readings"
expect_no_out "IDEA-3 is missing" "the hole is accounted for, not reported"
expect_out_re 'IDEA-3 +burned by' "and listed in the same burned block"

# Same-day behaviour, both halves: an unburned reservation still lists as
# pending (TOOL-52's window is untouched), and a burn is an answer on the
# mint's OWN day -- the case the whole task exists for.
# The id itself is whatever the floor scan hands out (the sections above left
# prose in this box's PLAN.md), so the assertions name the variable: what is
# under test is the same-day WINDOW, not the number.
TODAY_MINT="$(mint_value mint idea tester.20260808-000000-abc)"
expect_ne "$TODAY_MINT" "" "a fresh same-day reservation above the ceiling ($TODAY_MINT)"
mint_run lint
expect_status 0 "still green"
expect_out "unfiled reservation(s) from today" "the unburned same-day mint lists as pending, unchanged"
expect_out_re "$TODAY_MINT +minted by" "by id and minter"
expect_out_re 'IDEA-3 +burned by' "beside the burned one, which is a different fact"
mint_run mint burn "$TODAY_MINT" tester.20260808-000000-abc -- burned within the hour it was minted
expect_status 0 "burning a reservation minted TODAY is allowed"
mint_run lint
expect_status 0 "and lint stays green"
expect_no_out "unfiled reservation(s) from today" \
  "it is no longer 'mid-flight or about to burn': the record says which it was"
expect_out_re "$TODAY_MINT +burned by" "it moved to the burned block"

# The migration case the brief names in its Must-not: a waiver written the old
# way, for an id this mechanism now reports as burned. It waived a real
# finding when it was written, so it must NOT turn stale-waiver red the day
# the mechanism lands (TOOL-81's three lines are exactly this).
write_waivers "$MINTBOX/.aurora" \
  '# lint-waive: mint-stale TOOL-90  -- burned 2026-08-11, waived the only way there was' \
  '# lint-waive: idea-gap IDEA-3  -- burned, same'
mint_run lint
expect_status 0 "a pre-existing waiver for a now-burned id keeps lint green"
expect_no_out "stale waiver" "and is NOT flipped to stale-waiver red by the burn record"
expect_out "redundant now" "the queue note says the line can go, and leaves it alone"
rm -f "$MINTBOX/.aurora/waivers"

mint_run mint burn TOOL-90 someone.20260808-000000-eee -- a second burn of the same id
expect_status 0 "a double burn is benign, like a double release"
expect_out "ALREADY recorded as burned" "and reports the record that stands"
expect_eq "$(board_blob_field "$MINTBOX" burns/TOOL-90 burned-by)" "keogram.20260808-000000-ddd" \
  "the first record is not overwritten -- create-only, so there is no lost update"

wipe_namespace "$MINTBOX" ids
wipe_namespace "$MINTBOX" burns
write_idea_rows "$MINTBOX/.aurora" \
  'IDEA-1|open|tester|first|-' \
  'IDEA-2|open|tester|second|-'

# ------------------------------------------------------------------- file box
#
# TOOL-98: `file <task|idea>` mints, writes the row (and a task's brief), and
# runs lint in ONE call -- the write-path half of TOOL-76's ritual fusion,
# because filing cost four turns and the read-back between them burned ids.
# The suite's cases are the brief's: a clean filing, a filing whose files:
# column collides with a live row (the finding is reported and the row stays
# on disk), the TOOL-350 filing-time overlap advisory in its three shapes
# (undeclared -> advised, declared -> silent, disjoint -> silent), and a
# refusal BEFORE the write leaving no live reservation (the mint burns in
# the same call).
#
# Its own box, for the mint box's reason: the floor scan reads every
# coordination file, so a fixture here must not shift meaning when a case
# above edits one. A seeded row X gives the dep/overlap fixtures something to
# point at.

FILEBOX="$SANDBOX/filebox"
mkdir -p "$FILEBOX/scripts" "$FILEBOX/.aurora"
cp "$SCRIPT_UNDER_TEST" "$FILEBOX/scripts/task.sh"
chmod +x "$FILEBOX/scripts/task.sh"
# The at-filing hook (TOOL-299) runs the REAL check_citations.sh -- a stub
# would not assert the frozen refusal it exists to prove.
cp "$REPO_ROOT/scripts/check_citations.sh" "$FILEBOX/scripts/check_citations.sh"
chmod +x "$FILEBOX/scripts/check_citations.sh"
make_box_board "$FILEBOX"

write_task_rows "$FILEBOX/.aurora" \
  'X|-|scripts/x.sh|a seeded row the file fixtures point at'
: > "$FILEBOX/scripts/x.sh"
# A second real script path nothing owns, so the TOOL-299 filing below lints
# clean (x.sh is the seeded row's file; re-using it would trip the overlap).
: > "$FILEBOX/scripts/y.sh"

# The floor scan reads PROSE too (TOOL-60: over-counting is correct for the
# floor -- burning a number costs nothing), and this box's own brief stubs and
# titles name ids, so the number a `file` mint lands on is not stable to pin.
# What is under test is the BEHAVIOUR, so each case reads the id it was handed
# out of the command's own output and asserts against that -- file_minted_id
# (prelude) reads it out of the merged capture, where `file` prints
# "FILED <id>" on stdout and a refusal says "(the minted id <id> was
# burned ...)" on stderr.
file_run() { # file_run <args...>  -- merged output, like run()
  OUT="$(env -u AURORA_AGENT "$FILEBOX/scripts/task.sh" "$@" 2>&1)"
  STATUS=$?
}

section "file: usage errors refuse before touching anything"

file_run file
expect_status 2 "file with no kind"
expect_out "task.sh file <task|idea>" "and says what it wanted"
file_run file widget tester.20260813-000000-abc -- a title
expect_status 2 "file with an unknown kind"
expect_out "task.sh file <task|idea>" "the bad kind is still shown the shape"
file_run file task tester.20260813-000000-abc --deps - -- a title
expect_status 2 "a task with no --files"
expect_out "BOTH --deps and --files" "refused rather than guessed (the field that can collide)"
file_run file idea tester.20260813-000000-abc --files x.rs -- a title
expect_status 2 "an idea naming --files"
expect_out "names no --deps/--files" "an idea is shaped by a triage pass, not filed with files"
file_run file task tester.20260813-000000-abc --deps - --files scripts/x.sh --
expect_status 2 "a task with an empty title"
expect_out "wants a title after '--'" "named"
if [[ -z "$(board_ls "$FILEBOX" ids)" ]]; then
  pass "every refusal above minted and reserved NOTHING"
else
  fail "every refusal above minted and reserved NOTHING"
fi

section "file task: a clean filing -- mint, row, brief stub, lint, all in one"

file_run file task tester.20260813-000000-abc --deps X --files scripts/task.sh -- a clean filing
expect_status 0 "the clean filing succeeds"
FT="$(file_minted_id)"
expect_ne "$FT" "" "a minted id is printed"
expect_out "FILED $FT" "as FILED <id>"
expect_out "row:    .aurora/tasks.d/$FT.tsv" "and the row's path"
expect_out "brief:  PLAN.d/$FT.md" "and the brief stub's path"
expect_eq "$(cat "$FILEBOX/.aurora/tasks.d/$FT.tsv")" \
  "$(printf '%s\tX\tscripts/task.sh\ta clean filing' "$FT")" \
  "the row is FOUR tab-separated fields -- no wave column since TOOL-340"
expect_eq "$(head -1 "$FILEBOX/PLAN.d/$FT.md")" \
  "### $FT -- a clean filing" "the brief opens with the D71 heading"
expect_out "0 finding(s)" "lint ran inside the call and is clean"
expect_out "UNTRACKED coordination file(s)" \
  "and the written-is-not-committed note fires, the row still uncommitted"
expect_no_out "idea queue:" \
  "the D18 queue block is NOT this command's to print (it belongs to finish/lint)"
expect_eq "$(board_blob_field "$FILEBOX" ids/"$FT" by)" "tester.20260813-000000-abc" \
  "the reservation on the board names the filer"

section "file task: the at-filing frozen-citation hook (TOOL-299) fires at"
echo    "FILL time -- the stub is compliant, but a filled brief carrying a"
echo    "line-number citation is caught in the FILING session, not the next"

file_run file task tester.20260813-000000-abc --deps - --files scripts/y.sh -- hook fires at fill time
expect_status 0 "a filing whose stub is clean still succeeds"
FH="$(file_minted_id)"
expect_ne "$FH" "" "minted"
expect_out "re-run the same check BEFORE done" "and prints the fill-time re-run hint"
# The stub itself must pass the scoped gate (a green filing stays one call).
if "$FILEBOX/scripts/check_citations.sh" --only-frozen "$FILEBOX/PLAN.d/$FH.md" >/dev/null 2>&1; then
  pass "the stub passes the scoped frozen gate"
else
  fail "the stub passes the scoped frozen gate"
fi
# Fill the brief with a line-number citation: the scoped gate must refuse.
printf "\nThe evidence names \`scripts/task.sh:123\` explicitly.\n" >> "$FILEBOX/PLAN.d/$FH.md"
if "$FILEBOX/scripts/check_citations.sh" --only-frozen "$FILEBOX/PLAN.d/$FH.md" >/dev/null 2>&1; then
  fail "a filled line-number citation is refused by the scoped gate"
else
  pass "a filled line-number citation is refused by the scoped gate"
fi
# An ANCHOR citation must NOT trip the frozen gate (never blocks on anchors).
printf "The anchor form \`scripts/task.sh#cmd_file\` is fine.\n" >> "$FILEBOX/PLAN.d/$FH.md"
if "$FILEBOX/scripts/check_citations.sh" --only-frozen "$FILEBOX/PLAN.d/$FH.md" >/dev/null 2>&1; then
  fail "an anchor citation must not trip the frozen gate (only the line number stays red)"
else
  pass "the scoped gate stays red on the line number, unbothered by the anchor"
fi

section "file idea: mint, the row, lint -- and NO brief (an idea has none)"

file_run file idea tester.20260813-000000-abc -- scene.rs raycast has no caller
expect_status 0 "the idea filing succeeds"
FI="$(file_minted_id)"
expect_ne "$FI" "" "a minted id is printed"
expect_eq "$(cat "$FILEBOX/.aurora/ideas.d/$FI.tsv")" \
  "$(printf '%s\topen\ttester.20260813-000000-abc\tscene.rs raycast has no caller\t-' "$FI")" \
  "the row is open/raised-by/text/outcome"
expect_no_out "brief:" "no PLAN.d brief is named for an idea"
expect_no_file "$FILEBOX/PLAN.d/$FI.md" "and none was written for the idea"

section "file: a finding is reported WITH THE ROW STILL WRITTEN, never rolled"
echo    "back (brief point 3): a filer fixing a dep edge edits a file that"
echo    "exists, and the minted id is not silently un-minted"

file_run file task tester.20260813-000000-abc --deps - --files scripts/x.sh -- collides with X
expect_status 1 "the overlap is a finding, so the call exits 1"
FO="$(file_minted_id)"
expect_out "FINDING  overlap" "the finding is printed"
expect_out "$FO + X" "naming both rows"
expect_out "the row stays on disk" "and says the row is NOT rolled back"
expect_eq "$(cat "$FILEBOX/.aurora/tasks.d/$FO.tsv")" \
  "$(printf '%s\t-\tscripts/x.sh\tcollides with X' "$FO")" \
  "the row IS still on disk, ready to be edited"
if [[ -f "$FILEBOX/PLAN.d/$FO.md" ]]; then
  pass "and its brief stub too"
else
  fail "and its brief stub too"
fi
expect_eq "$(board_blob_field "$FILEBOX" ids/"$FO" by)" "tester.20260813-000000-abc" \
  "the reservation stands -- discharged by the row, not un-minted"

section "file task: the filing-time overlap advisory (TOOL-350) -- the owner"
echo    "list the wave derivation computed, named in the session that can fix"
echo    "it cheapest. Advisory, never a refusal, and a DECLARED dep silences it"

# Board state this section runs against: X (scripts/x.sh) and the TOOL-299
# case's row (scripts/y.sh, deps '-') are both live and undeclared against
# the filings below, and the earlier overlap case's row (scripts/x.sh,
# deps '-') is still on disk too -- so the first filing below is itself an
# overlap FINDING (two x.sh owners, nothing ordering them). Expected: the
# advisory does not change that -- it warns early, the leg still enforces.
: > "$FILEBOX/scripts/z.sh"

# No dep declared -> the advisory names the live owners of the shared file.
file_run file task tester.20260813-000000-abc --deps - --files scripts/task.sh,scripts/x.sh -- advisory smoke, no dep
FADV="$(file_minted_id)"
expect_out "advisory: this row's files: overlap live row(s) it declares no dep on (TOOL-350):" \
  "an undeclared overlap is advised at filing time"
expect_out "    X shares: scripts/x.sh" "naming the live owner row and the shared path"
expect_out "Advisory only: the filing proceeds either way." "and it says it never refuses"
expect_out "FILED $FADV" "the filing itself proceeds"
rm -f "$FILEBOX/.aurora/tasks.d/$FADV.tsv" "$FILEBOX/PLAN.d/$FADV.md"

# The dep DECLARED -> lint orders the pair, so there is nothing to advise
# ABOUT THAT PAIR. (The scripts/x.sh-only files: column keeps the walk off
# FH, whose own brief names scripts/task.sh -- the line-absence assertion
# below is exact where a header-absence one would drown in that neighbour.)
file_run file task tester.20260813-000000-abc --deps X --files scripts/x.sh -- declared dep silences it
FSIL="$(file_minted_id)"
expect_no_out "    X shares: scripts/x.sh" \
  "a declared dep silences the advisory for that pair"
expect_out "FILED $FSIL" "and the filing still proceeds"
rm -f "$FILEBOX/.aurora/tasks.d/$FSIL.tsv" "$FILEBOX/PLAN.d/$FSIL.md"

# Disjoint files -> no walk hits, nothing prints.
file_run file task tester.20260813-000000-abc --deps - --files scripts/z.sh -- disjoint files
FCLN="$(file_minted_id)"
expect_no_out "advisory: this row's files: overlap live row(s)" \
  "a clean filing prints no advisory"
expect_out "FILED $FCLN" "filed"
rm -f "$FILEBOX/.aurora/tasks.d/$FCLN.tsv" "$FILEBOX/PLAN.d/$FCLN.md"

section "file: a refusal BEFORE the write burns the mint in the same call"
echo    "(brief point 4) -- no path leaves a reservation nothing will file"

file_run file task tester.20260813-000000-abc --deps NOPE --files scripts/task.sh -- refused
expect_status 2 "a dep naming no row refuses"
expect_out "dep 'NOPE' names no row" "the missing dep is named"
expect_out "was burned in the same call" "and the burn is said out loud"
FB="$(file_minted_id)"
expect_ne "$FB" "" "the burned id is named"
expect_no_file "$FILEBOX/.aurora/tasks.d/$FB.tsv" "no row was written"
expect_eq "$(board_blob_field "$FILEBOX" burns/"$FB" burned-by)" "tester.20260813-000000-abc" \
  "the burn record names the burner"
if board_has_ref "$FILEBOX" ids/"$FB"; then
  pass "the RESERVATION is untouched beside it (a burn is a record about it)"
else
  fail "the RESERVATION is untouched beside it (a burn is a record about it)"
fi
file_run lint
expect_status 1 "and lint sees the unfixed overlap from the case above"
expect_no_out "$FB was minted" "but nothing about the burned id is a finding"

section "file: the idea text's own hygiene -- what breaks the line, and the"
echo    "queue's scannable surface (idea-capture), each burning its mint"

file_run file idea tester.20260813-000000-abc -- "$(printf 'a\tb')"
expect_status 2 "a tab in the idea text"
expect_out "ONE LINE" "refused: the row is five tab-separated fields"
FTAB="$(file_minted_id)"
expect_eq "$(board_blob_field "$FILEBOX" burns/"$FTAB" reason)" \
  "refused before the write: the idea text breaks the line" \
  "and the mint burned rather than reserved"

LONG_TEXT="$(awk 'BEGIN { for (i = 0; i < 501; i++) printf "x" }')"
file_run file idea tester.20260813-000000-abc -- "$LONG_TEXT"
expect_status 2 "a 501-character idea text"
expect_out "500 characters" "refused: the queue's only scannable surface"
FLONG="$(file_minted_id)"
expect_eq "$(board_blob_field "$FILEBOX" burns/"$FLONG" reason)" \
  "refused before the write: idea text past 500 chars" "and burned again"

wipe_namespace "$FILEBOX" ids
wipe_namespace "$FILEBOX" burns

section "task.sh selftest (TOOL-80's rider): the repo's prose has always"
echo    "spelled the suite's invocation this way, and until now it printed"
echo    "usage and exited 2 (2026-08-11 orchestration evaluation, F4)"

SELFBOX="$SANDBOX/selfbox"
mkdir -p "$SELFBOX/scripts" "$SELFBOX/.aurora/tasks.d"
cp "$SCRIPT_UNDER_TEST" "$SELFBOX/scripts/task.sh"
chmod +x "$SELFBOX/scripts/task.sh"
printf 'A\t-\tcrate/src/x.rs\tAlpha\n' > "$SELFBOX/.aurora/tasks.d/A.tsv"
# A STAND-IN suite, never the real one: `task.sh selftest` run from inside the
# real suite is unbounded recursion. What is under test is the DISPATCH -- the
# sibling is exec'd, its arguments reach it, its exit code comes back out.
cat > "$SELFBOX/scripts/task_selftest.sh" <<'STANDIN'
#!/usr/bin/env bash
echo "stand-in suite ran; args: $*"
exit 7
STANDIN
chmod +x "$SELFBOX/scripts/task_selftest.sh"

OUT="$("$SELFBOX/scripts/task.sh" selftest /some/other/task.sh 2>&1)"; STATUS=$?
expect_status 7 "task.sh selftest exits with the SUITE's code, not one of its own"
expect_out "stand-in suite ran" "the sibling script is what ran"
expect_out "args: /some/other/task.sh" "and its argument passed straight through"

chmod -x "$SELFBOX/scripts/task_selftest.sh"
OUT="$("$SELFBOX/scripts/task.sh" selftest 2>&1)"; STATUS=$?
expect_status 2 "a suite that cannot be run is a usage error, not a shell error"
expect_out "task_selftest.sh is missing" "and the file it wanted is named"
chmod +x "$SELFBOX/scripts/task_selftest.sh"

section "mint decision (D72): D-numbers join the mint families. The floor scan"
echo    "matches D<n> as a whole WORD -- ID37 must not read as D37 -- and only"
echo    "the decision-log ROW lands a reservation (TOOL-60's rule, third family)"

wipe_namespace "$MINTBOX" ids
printf '%s\n' 'Session log: decisions D7 and ID37 are discussed here.' > "$MINTBOX/PLAN.md"
expect_eq "$(mint_value mint decision tester.20260808-000000-abc)" "D8" \
  "the floor is the highest D-word in the sources: prose D7 raises it, ID37 does not"
if board_has_ref "$MINTBOX" ids/D8; then
  pass "the mint is recorded like any other"
else
  fail "the mint is recorded like any other"
fi
mint_run lint
expect_status 0 "a same-day decision reservation is not a finding"
expect_out_re 'D8 +minted by tester\.20260808-000000-abc' "and is listed in the queue block"

printf '%s\n' 'Prose that merely SAYS D8 lands nothing.' >> "$MINTBOX/PLAN.md"
drop_ref "$MINTBOX" ids/D8
seed_ref "$MINTBOX" ids/D8 \
  'id: D8' 'by: tester.20260808-000000-abc' 'at: 2020-01-01T00:00:00Z'
mint_run lint
expect_status 1 "aged and only named in prose: an abandoned reservation"
expect_out "D8 was minted by" "reported exactly like a queue id"

printf '%s\n' '| D8 | A decision that landed | evidence |' >> "$MINTBOX/PLAN.md"
mint_run lint
expect_status 0 "the decision-log ROW lands it (D72)"
expect_no_out "D8 was minted" "and the record goes quiet at any age"

expect_eq "$(mint_value mint decision tester.20260808-000000-abc)" "D9" \
  "the next decision mint clears the landed row"
drop_ref "$MINTBOX" ids/D9

section "board init (D63/D73): bootstraps the bare sibling, adopts legacy"
echo    "scratch, and is idempotent -- the one door from the pre-D73 world"

# A nested fake root, so the DEFAULT path ../aurora.git lands inside the
# sandbox rather than in a shared /tmp -- which is also why every other box
# configures its remote explicitly.
BOOTBOX="$SANDBOX/bootroot/repo"
mkdir -p "$BOOTBOX/scripts" "$BOOTBOX/.aurora/tasks.d"
cp "$SCRIPT_UNDER_TEST" "$BOOTBOX/scripts/task.sh"
chmod +x "$BOOTBOX/scripts/task.sh"
printf 'A\t-\tcrate/src/x.rs\tAlpha\n' > "$BOOTBOX/.aurora/tasks.d/A.tsv"
git init --quiet "$BOOTBOX"
# Legacy scratch from the pre-D73 world: one mint reservation, one claim lock.
mkdir -p "$BOOTBOX/.aurora/ids/TOOL-77"
printf '%s\n' 'legacy.20260701-000000-abc' > "$BOOTBOX/.aurora/ids/TOOL-77/by"
printf '%s\n' '2026-07-01T00:00:00Z' > "$BOOTBOX/.aurora/ids/TOOL-77/at"
mkdir -p "$BOOTBOX/.aurora/claims/A.lock"
printf '%s\n' 'legacy.20260701-000000-abc' > "$BOOTBOX/.aurora/claims/A.lock/owner"
printf '%s\n' '2026-07-01T00:00:00Z' > "$BOOTBOX/.aurora/claims/A.lock/started"

BOOT_RUN() { OUT="$(env -u AURORA_AGENT "$BOOTBOX/scripts/task.sh" "$@" 2>&1)"; STATUS=$?; }

BOOT_RUN status
expect_status 1 "before init, a board reader refuses (no remote configured)"
expect_out "board init" "and names the bootstrap"

BOOT_RUN board init
expect_status 0 "board init on a bare-metal clone"
expect_out "created" "creates the default sibling bare repo"
expect_file "$SANDBOX/bootroot/aurora.git" "at ../aurora.git relative to the root (D63)"
expect_out "migrated 1 mint reservation(s)" "adopts the legacy ids scratch"
expect_out "migrated 1 claim lock(s)" "and the legacy claim locks"
expect_no_file "$BOOTBOX/.aurora/ids" "the ids directory is gone after adoption"
expect_no_file "$BOOTBOX/.aurora/claims" "the claims directory is gone after adoption"
if board_has_ref "$BOOTBOX" ids/TOOL-77; then
  pass "the reservation is on the board"
else
  fail "the reservation is on the board"
fi
expect_eq "$(board_blob_field "$BOOTBOX" claims/A owner)" "legacy.20260701-000000-abc" \
  "the claim is on the board with its owner preserved"
BOOT_RUN status
expect_status 0 "and the board readers work"
expect_out "STALE? >24h" "a seeded claim carries no epoch, so it reads stale -- prompting a human"

BOOT_RUN board init
expect_status 0 "board init again is idempotent"
expect_out "already configured" "and says so instead of re-creating"

BOOT_RUN board url
expect_status 0 "board url prints the configured remote"
expect_out "aurora.git" "naming the path"

section "no board, softly (D73/D74): session still mints (identity is local),"
echo    "lint still lints -- and BOTH say what they could not check"

NOBOARD="$SANDBOX/noboard"
mkdir -p "$NOBOARD/scripts" "$NOBOARD/.aurora/tasks.d"
cp "$SCRIPT_UNDER_TEST" "$NOBOARD/scripts/task.sh"
chmod +x "$NOBOARD/scripts/task.sh"
printf 'A\t-\tcrate/src/x.rs\tAlpha\n' > "$NOBOARD/.aurora/tasks.d/A.tsv"
git init --quiet "$NOBOARD"

OUT="$(env -u AURORA_AGENT "$NOBOARD/scripts/task.sh" session corona 2>&1)"; STATUS=$?
expect_status 0 "session works with no board at all"
expect_out_re '^corona\.' "the id is minted"
expect_out "recorded" "and the degradation is said"
expect_out "locally only" "in so many words"

OUT="$(env -u AURORA_AGENT "$NOBOARD/scripts/task.sh" lint 2>&1)"; STATUS=$?
expect_status 0 "lint runs with no board (CI's shape: fresh clone, no remote)"
expect_out "mint reservations NOT checked" "and the unchecked block is named, not silent"

# ------------------------------------------------------------------- id box
#
# Row lookup keys on the FILENAME since D69, which is structurally immune to
# the strnum trap this box was built for -- awk reading `3.1 == 3.10` as one
# number, measured 2026-08-09 serving `3.1`'s files to `claim 3.10`. The box
# stays: the dep/cycle checks and the ordering pass still compare ids inside
# awk (`$1 "" == id ""`, the empty strings being the guard), and these cases
# are what prove a lookup rework has not reintroduced the collision.
#
# Its own box because the ids have to be numeric AND adjacent, which the main
# fixture's A/B/C graph cannot express without changing what every case above
# means.

IDBOX="$SANDBOX/idbox"
mkdir -p "$IDBOX/scripts" "$IDBOX/.aurora"
cp "$SCRIPT_UNDER_TEST" "$IDBOX/scripts/task.sh"
chmod +x "$IDBOX/scripts/task.sh"

write_task_rows "$IDBOX/.aurora" \
  '2.1|-|crate/src/two_one.rs|Two-one, whose 2.10 does not exist'\
  '3.1|-|crate/src/three_one.rs|Three-one, the row that used to answer for 3.10'\
  '3.10|3.1|crate/src/three_ten.rs|Three-ten, a distinct row with a distinct file'


id_run() { # id_run <args...>
  OUT="$(env -u AURORA_AGENT "$IDBOX/scripts/task.sh" "$@" 2>&1)"
  STATUS=$?
}

section "ids are matched as STRINGS: 3.1 must not answer for 3.10 (awk compares"
echo    "two strnum operands numerically, which made one row impersonate another)"

id_run show 3.10
expect_status 0 "show 3.10"
expect_out "crate/src/three_ten.rs" "prints its own file"
expect_no_out "crate/src/three_one.rs" "and NOT 3.1's -- the interleaving that told an agent it owned another row's file"
expect_no_out "Three-one" "nor 3.1's title"

id_run show 3.1
expect_status 0 "show 3.1"
expect_out "crate/src/three_one.rs" "prints its own file"
expect_no_out "crate/src/three_ten.rs" "and not 3.10's, in the other direction"

id_run show 2.10
expect_status 2 "show 2.10, which is not a row although 2.1 is -> unknown task"
expect_out "unknown task" "existence is a string question too"

# 3.10 depends on 3.1 (the fixture's cycle-check bait, below), so 3.1 has to be
# done before the claim is legal -- which also proves the DEP was read as a
# string: a numeric match here would have made 3.10 depend on itself.
mkdir -p "$IDBOX/.aurora/done"
: > "$IDBOX/.aurora/done/3.1"
id_run claim 3.10 corona.20260809-000000-aaa
expect_status 0 "claim 3.10"
expect_out "crate/src/three_ten.rs" "the claim names its own file"
expect_no_out "crate/src/three_one.rs" "and never the neighbour's -- this is the pathspec commit builds from"

id_run lint
expect_no_out "depends on itself" \
  "3.10 depending on 3.1 is not a self-dependency: the cycle check compares as strings too"

# ----------------------------------------------------------------- session log
#
# D68 (Stage A1 of MIGRATION.md): the log is per-session fragments under
# SESSIONS.d/, one COMMITTED file per session, newest first by filename. These
# cases need no git: `log` and `log path` are filesystem-only. The commit-side
# half (stem-matched staging) lives in the commit box below.

section "log: the session log is per-session fragments, rendered newest-first"
echo    "with SESSIONS.md as frozen history (D68)"

reset_sessions
run_as - log path
expect_status 2 "log path with no resolvable session refuses"
expect_out "session <stem>" "and points at task.sh session"
run_as - log path deck-397636
expect_status 2 "an owner naming nobody is refused (D53) -- a filename attributes like a lock"
run_as - log path corona.20260809-121212-abc
expect_status 0 "an explicit session id mints a path"
expect_out "SESSIONS.d/" "under SESSIONS.d"
expect_out "corona.20260809-121212-abc.md" "with the session id IN the filename"

FRAG_DIR="$SANDBOX/SESSIONS.d"
mkdir -p "$FRAG_DIR"
printf 'OLD-ENTRY-MARKER\n' > "$FRAG_DIR/20260101-000000Z-substorm.20260101-000000-aaa.md"
printf 'NEW-ENTRY-MARKER\n' > "$FRAG_DIR/20260202-000000Z-borealis.20260202-000000-bbb.md"
printf 'README-MARKER\n' > "$FRAG_DIR/README.md"
run log
expect_status 0 "log renders the fragments"
expect_out "NEW-ENTRY-MARKER" "the newer entry is shown"
expect_out "OLD-ENTRY-MARKER" "and the older one"
expect_out "SESSIONS.md (frozen" "and the frozen file is pointed at as older history"
expect_no_out "README-MARKER" "README.md is not an entry (the glob is [0-9]*.md)"
run log 1
expect_status 0 "log 1 renders only the newest"
expect_out "NEW-ENTRY-MARKER" "which is the newest by UTC stamp"
expect_no_out "OLD-ENTRY-MARKER" "and not the older -- reverse-lexicographic IS newest-first"
run log nonsense
expect_status 2 "a non-numeric count is a usage error"
rm -rf "$FRAG_DIR"

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 7 of $CHUNK_COUNT: $(chunk_label 7) (sequential, --jobs 1)" >&2; fi

# ---------------------------------------------------------- session stats (D76)
#
# One telemetry row per top-level opencode session, derived read-only from the
# harness's SQLite database by scripts/agent_stats.sh with `task.sh stats` as
# the claim-aware wrapper. The fixture database below is built to EXACT
# arithmetic: a 100 s session whose one assistant message spans 60 s and
# contains 6.4 s of call windows and one 34.9 s uncovered gap, so every derived
# figure (llm 18 s, stall 34 s, idle 40 s, peak 42005) is a computed
# expectation, not a copied observation. Cases skip as a group when sqlite3 is
# not installed -- CI's expected degrade, and exactly what `stats` itself
# reports as exit 3 there.
#
# `ses_statA`'s parts are hand-built spans and stay that way: they pin the
# ARITHMETIC. Three further sessions pin the SHAPE (TOOL-84, re-tiered
# TOOL-162), which is a different claim and the one that failed silently for
# a week -- `ses_statShape` carries tool parts as the harness really writes
# them today (a `state.time` window collapsed to 3 ms at completion, the true
# window in the part row's own columns, and two calls dispatched in
# parallel), `ses_statBlind` carries a source that has stopped measuring at
# all (`time_updated == time_created`), which must degrade to `-` rather than
# sum to zero, and `ses_statFast` carries the measured fast-provider shape
# (Kimi-K3's 14-47 ms medians, TOOL-162's re-measurement), which must READ --
# it sits above the re-tiered 10 ms floor and below nothing the guard
# protects.
#
# `prt_claim` carries the claim receipts TOOL-77's attribution reads, and it
# hangs off the USER message on purpose: every derived figure above is
# measured from `msg_a1`'s parts, so a part added there would move the stall
# gap and the tool counters with it. A single part under `msg_u1` is invisible
# to all of them (one part per message cannot form an intra-message gap) and
# still visible to a query that asks for text.

section "stats: one telemetry row per session, derived from the opencode"
echo    "database (D76) -- refusals, exact arithmetic, subagent fold, backfill"

if ! command -v sqlite3 >/dev/null 2>&1; then
  skip "sqlite3 not installed -- the stats box needs it to build its fixture database"
else
  reset_state
  STATSDB="$SANDBOX/opencode-fixture.db"
  STATS_ROWS="$SANDBOX/.aurora/stats.d"
  rm -f "$STATSDB"
  rm -rf "$STATS_ROWS"
  # Backfill matches the PRIMARY worktree path as git reports it, which on
  # macOS is the realpath of $SANDBOX -- so the fixture asks git rather than
  # assuming the two spellings agree.
  STATS_PRIMARY="$(git -C "$SANDBOX" worktree list --porcelain | awk '/^worktree /{print substr($0,10); exit}')"
  sqlite3 "$STATSDB" \
    "CREATE TABLE session (id TEXT PRIMARY KEY, project_id TEXT, parent_id TEXT,
       directory TEXT, title TEXT, model TEXT, agent TEXT, cost REAL DEFAULT 0,
       tokens_input INTEGER DEFAULT 0, tokens_output INTEGER DEFAULT 0,
       tokens_reasoning INTEGER DEFAULT 0, tokens_cache_read INTEGER DEFAULT 0,
       tokens_cache_write INTEGER DEFAULT 0, time_created INTEGER, time_updated INTEGER);
     CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT,
       time_created INTEGER, time_updated INTEGER, data TEXT);
     CREATE TABLE part (id TEXT PRIMARY KEY, message_id TEXT, session_id TEXT,
       time_created INTEGER, time_updated INTEGER, data TEXT);
     CREATE TABLE session_context_epoch (session_id TEXT, epoch INTEGER);
     INSERT INTO session VALUES
       ('ses_statA', 'p1', NULL, '$STATS_PRIMARY', 'Fixture A',
        '{\"id\":\"claude-test\",\"variant\":\"max\"}', NULL,
        1.5, 10, 500, 5, 40000, 2000, 1786400000000, 1786400100000),
       ('ses_statChild', 'p1', 'ses_statA', '$STATS_PRIMARY', 'Fixture child',
        '{\"id\":\"claude-test\",\"variant\":\"default\"}', 'general',
        0.25, 2, 100, 0, 5000, 300, 1786400010000, 1786400020000),
       ('ses_statB', 'p1', NULL, '$STATS_PRIMARY', 'Fixture B',
         NULL, NULL, 0, 0, 0, 0, 0, 0, 1786400200000, 1786400230000),
       ('ses_statShape', 'p1', NULL, '$STATS_PRIMARY', 'Fixture shape',
         NULL, NULL, 0, 0, 0, 0, 0, 0, 1786400400000, 1786400520000),
        ('ses_statBlind', 'p1', NULL, '$STATS_PRIMARY', 'Fixture blind',
          NULL, NULL, 0, 0, 0, 0, 0, 0, 1786400600000, 1786400700000),
        ('ses_statFast', 'p1', NULL, '$STATS_PRIMARY', 'Fixture fast',
          NULL, NULL, 0, 0, 0, 0, 0, 0, 1786400800000, 1786400900000),
       ('ses_statElse', 'p1', NULL, '/somewhere/else', 'Not ours',
         NULL, NULL, 0, 0, 0, 0, 0, 0, 1786400300000, 1786400330000);
     INSERT INTO message VALUES
       ('msg_u1', 'ses_statA', 1786400001000, 1786400001000,
        '{\"role\":\"user\",\"time\":{\"created\":1786400001000}}'),
       ('msg_a1', 'ses_statA', 1786400002000, 1786400062000,
        '{\"role\":\"assistant\",\"time\":{\"created\":1786400002000,\"completed\":1786400062000},
          \"tokens\":{\"input\":5,\"output\":400,\"reasoning\":5,\"cache\":{\"read\":40000,\"write\":2000}}}'),
       ('msg_s1', 'ses_statShape', 1786400400000, 1786400500000,
        '{\"role\":\"assistant\",\"time\":{\"created\":1786400400000,\"completed\":1786400500000}}'),
        ('msg_x1', 'ses_statBlind', 1786400601000, 1786400661000,
         '{\"role\":\"assistant\",\"time\":{\"created\":1786400601000,\"completed\":1786400661000}}'),
        ('msg_f1', 'ses_statFast', 1786400801000, 1786400861000,
         '{\"role\":\"assistant\",\"time\":{\"created\":1786400801000,\"completed\":1786400861000}}');
     INSERT INTO part VALUES
       ('prt_r', 'msg_a1', 'ses_statA', 1786400002100, 1786400002500,
        '{\"type\":\"reasoning\",\"time\":{\"start\":1786400002100,\"end\":1786400002500}}'),
       ('prt_b', 'msg_a1', 'ses_statA', 1786400004900, 1786400010000,
        '{\"type\":\"tool\",\"tool\":\"bash\",\"state\":{\"status\":\"completed\",\"time\":{\"start\":1786400005000,\"end\":1786400010000}}}'),
       ('prt_q', 'msg_a1', 'ses_statA', 1786400044900, 1786400046000,
        '{\"type\":\"tool\",\"tool\":\"question\",\"state\":{\"status\":\"completed\",\"time\":{\"start\":1786400045000,\"end\":1786400046000}}}'),
       ('prt_p', 'msg_a1', 'ses_statA', 1786400046500, 1786400046500,
        '{\"type\":\"patch\"}'),
       ('prt_e', 'msg_a1', 'ses_statA', 1786400046900, 1786400047100,
         '{\"type\":\"tool\",\"tool\":\"read\",\"state\":{\"status\":\"error\",\"time\":{\"start\":1786400047000,\"end\":1786400047100}}}'),
       ('prt_claim', 'msg_u1', 'ses_statA', 1786400001500, 1786400001500,
         '{\"type\":\"text\",\"text\":\"CLAIMED A by corona.20260810-221400-aaa then CLAIMED B by corona.20260810-200000-bbb then CLAIMED D by tester\"}'),
       ('prt_s1', 'msg_s1', 'ses_statShape', 1786400401000, 1786400441000,
         '{\"type\":\"tool\",\"tool\":\"bash\",\"state\":{\"status\":\"completed\",\"time\":{\"start\":1786400440997,\"end\":1786400441000}}}'),
       ('prt_s2', 'msg_s1', 'ses_statShape', 1786400402000, 1786400431000,
         '{\"type\":\"tool\",\"tool\":\"bash\",\"state\":{\"status\":\"completed\",\"time\":{\"start\":1786400430997,\"end\":1786400431000}}}'),
        ('prt_s3', 'msg_s1', 'ses_statShape', 1786400451000, 1786400461000,
         '{\"type\":\"tool\",\"tool\":\"read\",\"state\":{\"status\":\"completed\",\"time\":{\"start\":1786400460997,\"end\":1786400461000}}}'),
        ('prt_f0', 'msg_f1', 'ses_statFast', 1786400801000, 1786400815000,
         '{\"type\":\"tool\",\"tool\":\"bash\",\"state\":{\"status\":\"completed\",\"time\":{\"start\":1786400801000,\"end\":1786400815000}}}'),
        ('prt_f1', 'msg_f1', 'ses_statFast', 1786400845000, 1786400848000,
         '{\"type\":\"tool\",\"tool\":\"bash\",\"state\":{\"status\":\"completed\",\"time\":{\"start\":1786400845000,\"end\":1786400848000}}}'),
        ('prt_f2', 'msg_f1', 'ses_statFast', 1786400848300, 1786400851300,
         '{\"type\":\"tool\",\"tool\":\"read\",\"state\":{\"status\":\"completed\",\"time\":{\"start\":1786400848300,\"end\":1786400851300}}}'),
        ('prt_f3', 'msg_f1', 'ses_statFast', 1786400851400, 1786400851500,
         '{\"type\":\"tool\",\"tool\":\"bash\",\"state\":{\"status\":\"completed\",\"time\":{\"start\":1786400851400,\"end\":1786400851500}}}'),
        ('prt_f4', 'msg_f1', 'ses_statFast', 1786400851600, 1786400851800,
         '{\"type\":\"tool\",\"tool\":\"question\",\"state\":{\"status\":\"completed\",\"time\":{\"start\":1786400851600,\"end\":1786400851800}}}');
     INSERT INTO session_context_epoch VALUES ('ses_statA', 1);"
  # ses_statBlind: twelve calls whose window is a POINT -- the shape guard's
  # trigger, and the one future this file cannot rule out (a harness that
  # stops bumping time_updated). Generated rather than typed so the count sits
  # visibly above TOOL_SHAPE_MIN_CALLS instead of being counted by hand.
  sqlite3 "$STATSDB" \
    "INSERT INTO part (id, message_id, session_id, time_created, time_updated, data)
     WITH RECURSIVE i(k) AS (SELECT 1 UNION ALL SELECT k + 1 FROM i WHERE k < 12)
     SELECT 'prt_x' || k, 'msg_x1', 'ses_statBlind', 1786400601000 + k * 1000, 1786400601000 + k * 1000,
       '{\"type\":\"tool\",\"tool\":\"bash\",\"state\":{\"status\":\"completed\",\"time\":{\"start\":'
       || (1786400601000 + k * 1000) || ',\"end\":' || (1786400601000 + k * 1000) || '}}}'
      FROM i;"
  # ses_statFast: the measured fast-provider shape (TOOL-162). Seven more
  # calls at 14-22 ms bring the session to 12 calls with a 20 ms median --
  # the middle of the 14-47 ms band the re-measurement found across 20 blind
  # Kimi-K3 sessions, a full 2x over the re-tiered 10 ms floor and a full
  # 2.5x under the old 50 ms one that blinded them. Generated rather than
  # typed for the same reason as the blind fixture: the count sits visibly
  # above TOOL_SHAPE_MIN_CALLS.
  sqlite3 "$STATSDB" \
    "INSERT INTO part (id, message_id, session_id, time_created, time_updated, data)
     WITH RECURSIVE i(k) AS (SELECT 1 UNION ALL SELECT k + 1 FROM i WHERE k < 7)
     SELECT 'prt_fx' || k, 'msg_f1', 'ses_statFast', 1786400852000 + k * 500, 1786400852000 + k * 500 + 14 + (k % 5) * 2,
       '{\"type\":\"tool\",\"tool\":\"bash\",\"state\":{\"status\":\"completed\",\"time\":{\"start\":'
       || (1786400852000 + k * 500) || ',\"end\":' || (1786400852000 + k * 500 + 14 + (k % 5) * 2) || '}}}'
     FROM i;"
  export AURORA_OPENCODE_DB="$STATSDB"
  row_val() { awk -F'\t' -v k="$1" '$1==k{print $2; exit}' "$2"; }

  run_as - stats
  expect_status 2 "stats with no session id is a usage error"
  expect_out "session_info" "and names the tool that provides the id"
  run_as - stats not-a-session-id
  expect_status 2 "an id without the ses_ prefix is refused as usage"
  run_as - stats ses_absent
  expect_status 1 "an id the database does not hold is a refusal"
  expect_out "not in" "naming the database it looked in"
  OUT="$(env -u AURORA_AGENT AURORA_OPENCODE_DB="$SANDBOX/absent.db" "$TASK" stats ses_statA 2>&1)"; STATUS=$?
  expect_status 3 "a missing database is exit 3 -- CI's expected degrade"
  expect_out "no opencode database" "and says which path it wanted"

  run_as - stats ses_statA
  expect_status 0 "a top-level session cuts a row"
  expect_out "session stats: ses_statA" "and prints the report block"
  STATS_ROW="$STATS_ROWS/ses_statA.tsv"
  expect_file "$STATS_ROW" "the row lands under .aurora/stats.d/"
  expect_eq "$(row_val wall_s "$STATS_ROW")" "100" "wall_s: time_updated - time_created"
  expect_eq "$(row_val tool_s "$STATS_ROW")" "6" "tool_s: call windows 5.1 s bash + 1.1 s question + 0.2 s read, floored"
  expect_eq "$(row_val tool_question_s "$STATS_ROW")" "1" "tool_question_s breaks out the user's thinking"
  expect_eq "$(row_val stall_s "$STATS_ROW")" "34" "stall_s: the one >=30 s gap no call window covers"
  expect_eq "$(row_val stall_n "$STATS_ROW")" "1" "stall_n counts it once"
  expect_eq "$(row_val llm_active_s "$STATS_ROW")" "18" "llm_active_s = span 60 - tool 6.4 - stall 34.9, floored"
  expect_eq "$(row_val idle_s "$STATS_ROW")" "40" "idle_s = wall 100 - span 60"
  expect_eq "$(row_val peak_context "$STATS_ROW")" "42005" "peak_context = input + cache read + cache write"
  expect_eq "$(row_val tokens_output "$STATS_ROW")" "500" "session-aggregate tokens come from the session row"
  expect_eq "$(row_val msgs_assistant "$STATS_ROW")" "1" "one assistant message"
  expect_eq "$(row_val tool_calls "$STATS_ROW")" "3" "three tool calls"
  expect_eq "$(row_val tool_errors "$STATS_ROW")" "1" "one of them failed"
  expect_eq "$(row_val patches "$STATS_ROW")" "1" "one patch part"
  expect_eq "$(row_val subagents "$STATS_ROW")" "1" "the child session is counted"
  expect_eq "$(row_val sub_tokens_out "$STATS_ROW")" "100" "and its tokens fold into sub_* fields"
  expect_eq "$(row_val compactions "$STATS_ROW")" "1" "compactions read session_context_epoch"
  expect_eq "$(row_val model "$STATS_ROW")" "claude-test" "model unwraps the JSON id"
  expect_eq "$(row_val variant "$STATS_ROW")" "max" "variant rides along"
  expect_eq "$(row_val task "$STATS_ROW")" "-" "no claim, no task attribution"
  # TOOL-164: the kind is derived, never claimed. ses_statA claimed nothing
  # and its parts carry no kind marker, so it is the honest default. The
  # vocabulary is closed (task|eval|ideas|menu|migration|user-order); a kind
  # that cannot be told from a typed answer is not assigned.
  expect_eq "$(row_val session_kind "$STATS_ROW")" "user-order" \
    "session_kind: claimless with no marker is user-order (the honest default, never a guess)"
  # TOOL-165: no claim, so no gate ran and the refusal count is the sentinel,
  # never a zero that reads as "green first try" -- the field's whole rule.
  expect_eq "$(row_val done_refusals "$STATS_ROW")" "-" \
    "done_refusals: claimless is '-' (no gate ran), never a guessed 0"

  # TOOL-84: the shape, which is a different assertion from the arithmetic
  # above. `ses_statShape` is written the way the harness writes tool parts
  # today -- the `state.time` window collapsed to 3 ms because its start stamp
  # is stamped at completion, the real window in the part row's own columns --
  # and its three calls are laid out so that each wrong derivation gives a
  # different, recognisable number: summing `state.time` gives 0 (the defect
  # this row fixes: 217 live calls summed to 16.9 s), summing the row windows
  # gives 79 (40 + 29 + 10, double-billing the two parallel calls), and the
  # union gives 50.
  SHAPE_ROW="$STATS_ROWS/ses_statShape.tsv"
  run_as - stats ses_statShape
  expect_status 0 "a session in today's part shape cuts a row"
  expect_eq "$(row_val tool_calls "$SHAPE_ROW")" "3" "three calls, two of them dispatched in parallel"
  expect_eq "$(row_val tool_s "$SHAPE_ROW")" "50" \
    "tool_s reads the part row's own window, not state.time (which sums to 0.009 s here)"
  expect_ne "$(row_val tool_s "$SHAPE_ROW")" "79" \
    "and unions the parallel pair rather than billing their overlap twice"
  expect_eq "$(row_val stall_s "$SHAPE_ROW")" "0" \
    "a 29 s call finishing inside a 40 s one opens no gap: the running max covers it"
  expect_eq "$(row_val llm_active_s "$SHAPE_ROW")" "50" \
    "llm_active_s = span 100 - tool 50 - stall 0: execution is no longer billed as generation"
  expect_eq "$(row_val idle_s "$SHAPE_ROW")" "20" "idle_s = wall 120 - span 100, untouched by any of it"

  # TOOL-84, the degrade (D12's room, and TOOL-78's `compactions` precedent):
  # a source that has stopped measuring must say so. Twelve calls whose window
  # is a point is what a harness that stops bumping `time_updated` looks like,
  # and 0 s of tool time is exactly the answer that made this row necessary.
  BLIND_ROW="$STATS_ROWS/ses_statBlind.tsv"
  run_as - stats ses_statBlind
  expect_status 0 "an unreadable part shape still cuts a row"
  expect_eq "$(row_val tool_calls "$BLIND_ROW")" "12" "the calls are counted -- they happened"
  expect_eq "$(row_val tool_s "$BLIND_ROW")" "-" "but tool_s is '-' (absent evidence), never 0"
  expect_eq "$(row_val tool_question_s "$BLIND_ROW")" "-" "and so is the question breakout"
  expect_eq "$(row_val stall_s "$BLIND_ROW")" "-" \
    "and stall_s, which reads the same windows: an unreadable window is not evidence of waiting"
  expect_eq "$(row_val stall_n "$BLIND_ROW")" "-" "and its count"
  expect_eq "$(row_val llm_active_s "$BLIND_ROW")" "-" \
    "and llm_active_s stops subtracting a number that is not there"
  expect_eq "$(row_val wall_s "$BLIND_ROW")" "100" "what the session row measures is unaffected"
  expect_eq "$(row_val idle_s "$BLIND_ROW")" "40" "so is idle_s = wall 100 - span 60"
  expect_out "median window" "the cut says why it degraded"
  expect_out "tool -" "and the pasted summary block shows the sentinel, not 0m00s"

  # TOOL-162: the re-tiered floor's other half. The fast-provider shape this
  # fixture pins was measured blind at 50 ms across 20 of 27 Kimi-K3 sessions
  # (medians 14-47 ms of genuinely-fast warm-cache tool calls) while the
  # collapsed shape the guard exists for sits at 4 ms. The floor moved to
  # 10 ms -- between those two shapes, clearing neither margin's claim -- so
  # a 12-call session with a 20 ms median must READ, not degrade: every
  # figure the blind fixture refuses is real here. The arithmetic is exact,
  # the same way ses_statA's is: windows union to 21.4 s, one 30 s gap no
  # window covers, span 60 s.
  FAST_ROW="$STATS_ROWS/ses_statFast.tsv"
  run_as - stats ses_statFast
  expect_status 0 "a fast-provider session (measured median 20 ms) cuts a row"
  expect_eq "$(row_val tool_calls "$FAST_ROW")" "12" "twelve calls, five typed and seven generated"
  expect_eq "$(row_val tool_s "$FAST_ROW")" "20" \
    "tool_s reads the tiny-but-real windows (14000+3000+3000+100+200+124 ms), floored -- never '-' above the floor"
  expect_eq "$(row_val tool_question_s "$FAST_ROW")" "0" "the 200 ms question window floors to 0 s, present and readable"
  expect_eq "$(row_val stall_s "$FAST_ROW")" "30" "stall_s: the 30 s gap between the 14 s call and the rest"
  expect_eq "$(row_val stall_n "$FAST_ROW")" "1" "counted once"
  expect_eq "$(row_val llm_active_s "$FAST_ROW")" "9" "llm_active_s = span 60 - tool 20.4 - stall 30, floored"
  expect_eq "$(row_val idle_s "$FAST_ROW")" "40" "idle_s = wall 100 - span 60"
  expect_out "session stats: ses_statFast" "and the pasted summary block shows numbers, not the sentinel"

  # TOOL-78: the table is younger than some databases, and its ABSENCE used
  # to reach the row as 0 -- the same value a session that never compacted
  # writes. The two databases here differ in that table and nothing else, so
  # the check cannot pass by accident: one produces the count above, the
  # other must produce '-'. (177 rows all read 0 before this; the field was
  # unreadable, not empty.)
  STATSDB_NOEPOCH="$SANDBOX/opencode-noepoch.db"
  cp "$STATSDB" "$STATSDB_NOEPOCH"
  sqlite3 "$STATSDB_NOEPOCH" "DROP TABLE session_context_epoch;"
  OUT="$(env -u AURORA_AGENT AURORA_OPENCODE_DB="$STATSDB_NOEPOCH" "$TASK" stats ses_statA 2>&1)"; STATUS=$?
  expect_status 0 "a database without session_context_epoch still cuts a row"
  expect_eq "$(row_val compactions "$STATS_ROW")" "-" \
    "and its compactions field is '-' (absent evidence), never 0"
  expect_out "compactions -" "the pasted summary block shows the sentinel too"
  expect_eq "$(row_val wall_s "$STATS_ROW")" "100" "every other field is unaffected by the missing table"
  rm -f "$STATSDB_NOEPOCH"

  seed_ref "$SANDBOX" claims/A \
    'task: A' 'owner: corona.20260811-000000-fff' 'started: 2026-08-11T00:00:00Z' \
    'epoch: 1786406400' 'nonce: stats-selftest'
  run_as - stats ses_statA corona.20260809-121212-abc
  expect_status 0 "stats with a session id and a caller"
  expect_eq "$(row_val aurora_session "$STATS_ROW")" "corona.20260809-121212-abc" "the aurora id is recorded"
  expect_eq "$(row_val task "$STATS_ROW")" "A" "the caller's stem finds its live claim (D33: stem, not tag)"
  expect_eq "$(row_val claimed_at "$STATS_ROW")" "2026-08-11T00:00:00Z" "with the claim's start time"
  expect_eq "$(row_val task_source "$STATS_ROW")" "live" "and records that the live cut is where it came from"
  # TOOL-164: a live claim makes the kind `task` whatever else the session
  # also did -- the task names the work, and no narrower kind outranks it.
  expect_eq "$(row_val session_kind "$STATS_ROW")" "task" \
    "session_kind: a live claim is task, the strongest evidence"

  # TOOL-165: gate-pass-first-try, from the D77 done events the board holds
  # -- never from message text (the privacy rule), and never a guessed 0.
  # Two fixture events on task A, both recorded by this session's stem and
  # inside its window: one red, one green. refusals = events of the session
  # on its claimed tasks, less the finishing green = 1. ses_statA's own
  # parts carry no refusal text, so the count cannot have come from the
  # database; the events are the only source that produces it.
  # The fixture window for ses_statA is 1786400000000..1786400100000 ms, so
  # every in-window `at:` below sits inside 22:13:20Z..22:15:00Z on 08-10 --
  # the count is decided by the rule, not by an accident of an `at:` that
  # fell outside the window and produced the same '-'.
  seed_ref "$SANDBOX" stats/done/A-1786400500-1111-aa \
    "kind: done" "task: A" "by: corona.20260809-121212-abc" "result: red" \
    "leg: test" "at: 2026-08-10T22:14:00Z" "epoch: 1786400040"
  seed_ref "$SANDBOX" stats/done/A-1786400600-1111-bb \
    "kind: done" "task: A" "by: corona.20260809-121212-abc" "result: green" \
    "leg: -" "at: 2026-08-10T22:14:30Z" "epoch: 1786400070"
  # One event that must NOT count: another stem's refusal on the same task,
  # in-window. It is what a neighbour agent's gate run looks like, and the
  # stem match (D33) is the only thing keeping it out of THIS session's count.
  seed_ref "$SANDBOX" stats/done/A-1786400700-2222-cc \
    "kind: done" "task: A" "by: keogram.20260810-000000-zzz" "result: red" \
    "leg: lint" "at: 2026-08-10T22:14:10Z" "epoch: 1786400050"
  run_as - stats ses_statA corona.20260809-121212-abc
  expect_status 0 "stats re-cut with the done events aboard"
  expect_eq "$(row_val done_refusals "$STATS_ROW")" "1" \
    "done_refusals: red+green by this stem in-window is 1 -- the green is the finish, the neighbour stem is out"
  # Green-first-try: only the green aboard, so the count is the measured 0 --
  # asserted only because an outcome IS recorded (the n==0 -> '-' rule).
  drop_ref "$SANDBOX" stats/done/A-1786400500-1111-aa
  run_as - stats ses_statA corona.20260809-121212-abc
  expect_eq "$(row_val done_refusals "$STATS_ROW")" "0" \
    "done_refusals: the green alone is 0 -- gate-pass-first-try, measured not guessed"
  # Restore the red for the rewrite-preservation case below.
  seed_ref "$SANDBOX" stats/done/A-1786400500-1111-aa \
    "kind: done" "task: A" "by: corona.20260809-121212-abc" "result: red" \
    "leg: test" "at: 2026-08-10T22:14:00Z" "epoch: 1786400040"

  # TOOL-164, the derived kinds. Two fixture sessions whose ONLY difference
  # from ses_statB (user-order, above) is one marker part each, so the kind
  # cannot attach by accident: `ses_statMenu` carries the run-mode trigger
  # text in its own parts, `ses_statEval` runs under the harness's `evaluate`
  # agent. The kind rides no claim -- these are claimless by construction.
  sqlite3 "$STATSDB" \
    "INSERT INTO session VALUES
       ('ses_statMenu', 'p1', NULL, '$STATS_PRIMARY', 'Fixture menu',
        NULL, 'build', 0, 0, 0, 0, 0, 0, 1786401000000, 1786401100000),
       ('ses_statEval', 'p1', NULL, '$STATS_PRIMARY', 'Fixture eval',
        NULL, 'evaluate', 0, 0, 0, 0, 0, 0, 1786401200000, 1786401300000);
     INSERT INTO message VALUES
       ('msg_m1', 'ses_statMenu', 1786401001000, 1786401001000,
        '{\"role\":\"user\",\"time\":{\"created\":1786401001000}}'),
       ('msg_v1', 'ses_statEval', 1786401201000, 1786401201000,
        '{\"role\":\"user\",\"time\":{\"created\":1786401201000}}');
     INSERT INTO part VALUES
       ('prt_menu', 'msg_m1', 'ses_statMenu', 1786401001500, 1786401001500,
        '{\"type\":\"text\",\"text\":\"[auto: session start] Present the Aurora run-mode menu now\"}'),
       ('prt_eval', 'msg_v1', 'ses_statEval', 1786401201500, 1786401201500,
        '{\"type\":\"text\",\"text\":\"an evaluation area\"}');"
  run_as - stats ses_statMenu
  expect_eq "$(row_val session_kind "$STATS_ROWS/ses_statMenu.tsv")" "menu" \
    "session_kind: the run-mode trigger in the session's own parts is menu"
  run_as - stats ses_statEval
  expect_eq "$(row_val session_kind "$STATS_ROWS/ses_statEval.tsv")" "eval" \
    "session_kind: the harness's evaluate agent field is eval, read from the record not a text match"

  # TOOL-77: the claim and the working-tree diff are the two things a
  # re-derivation cannot recover -- the board has moved on and the tree is
  # committed. --update used to blank both (it passes '-' for each), which
  # discarded the only attributions the corpus had.
  run_as - stats --backfill --update
  expect_status 0 "--update over a row a live cut wrote"
  expect_eq "$(row_val task "$STATS_ROW")" "A" "a rewrite preserves the live cut's claim"
  expect_eq "$(row_val task_source "$STATS_ROW")" "live" "and keeps it marked live, not re-derived"
  expect_eq "$(row_val claimed_at "$STATS_ROW")" "2026-08-11T00:00:00Z" "and the time it was claimed"
  expect_eq "$(row_val aurora_session "$STATS_ROW")" "corona.20260809-121212-abc" "and the agent that ran it"
  expect_eq "$(row_val diff_files "$STATS_ROW")" "0" "and the working-tree diff only a live cut can see"

  # TOOL-165: a rewrite RE-DERIVES the refusal count from the events, which
  # are board refs -- the database the backfill reads holds none of them.
  # The two fixture events (one red, one green, this stem, in-window) still
  # yield 1. And a rewrite whose fetch finds an UNREACHABLE board must not
  # blank a count the live cut measured: the derivation degrades to '-' and
  # the preserve keeps the measured value, the same rule as the claim above.
  expect_eq "$(row_val done_refusals "$STATS_ROW")" "1" \
    "done_refusals: --update re-derives the same count from the events (idempotent)"
  git -C "$SANDBOX" remote set-url board "$SANDBOX/no-such-board.git"
  run_as - stats --backfill --update
  expect_status 0 "--update with an unreachable board"
  expect_eq "$(row_val done_refusals "$STATS_ROW")" "1" \
    "done_refusals: a rewrite that cannot reach the events preserves the live cut's count, never blanks it to '-' or 0"
  git -C "$SANDBOX" remote set-url board "$SANDBOX/board.git"

  git -C "$SANDBOX" remote set-url board "$SANDBOX/no-such-board.git"
  run_as - stats ses_statA corona.20260809-121212-abc
  expect_status 0 "an unreachable board still cuts the row (garnish, not gate)"
  expect_out "board unreachable" "but says the claim metadata is missing"
  expect_eq "$(row_val task "$STATS_ROW")" "-" "and the row omits rather than guesses (D73)"
  expect_eq "$(row_val done_refusals "$STATS_ROW")" "-" \
    "done_refusals: no claim metadata AND no events is the sentinel, honestly"
  git -C "$SANDBOX" remote set-url board "$SANDBOX/board.git"
  run release A
  expect_status 0 "cleanup: release the garnish claim"

  run_as - stats ses_statChild
  expect_status 1 "a subagent session is refused a row of its own"
  expect_out "folds into the parent" "because its burn is already in the parent's sub_* fields"

  rm -rf "$STATS_ROWS"
  run_as - stats --backfill
  expect_status 0 "backfill over the fixture database"
  expect_out "7 row(s) written" "writes the seven top-level sessions of THIS project"
  expect_file "$STATS_ROWS/ses_statA.tsv" "the full session's row"
  expect_file "$STATS_ROWS/ses_statB.tsv" "the empty session's row"
  expect_no_file "$STATS_ROWS/ses_statChild.tsv" "no row for the subagent"
  expect_no_file "$STATS_ROWS/ses_statElse.tsv" "no row for another project's session"
  expect_eq "$(row_val diff_files "$STATS_ROWS/ses_statA.tsv")" "-" "backfilled rows claim no working-tree diff"

  # TOOL-77, the claim-log source: `CLAIMED <task> by <owner>` in the
  # session's OWN parts is direct evidence, and the three receipts in the
  # fixture are one of each kind -- a tagged owner minted inside the window
  # (taken), one minted long before it, so quoted from elsewhere (dropped),
  # and a pre-D33 bare stem naming a task the board really has (taken).
  expect_out "attribution:" "backfill attributes the rows it wrote"
  expect_eq "$(row_val task "$STATS_ROWS/ses_statA.tsv")" "A,D" \
    "a backfilled row recovers its task from the session's own claim receipts"
  expect_eq "$(row_val task_source "$STATS_ROWS/ses_statA.tsv")" "claim-log" "and names that source"
  expect_eq "$(row_val aurora_session "$STATS_ROWS/ses_statA.tsv")" "corona.20260810-221400-aaa" \
    "and the agent id the receipt named, which the database does not hold"
  expect_eq "$(row_val task "$STATS_ROWS/ses_statB.tsv")" "-" \
    "a session that claimed nothing stays unattributed, honestly"
  run_as - stats --backfill
  expect_out "0 row(s) written, 7 existing kept" "a second backfill rewrites nothing"
  run_as - stats --backfill --update
  expect_out "7 row(s) written" "--update rewrites them"
  expect_eq "$(row_val task "$STATS_ROWS/ses_statA.tsv")" "A,D" \
    "and re-derives the same attribution: --update over an attributed corpus is idempotent"
  # TOOL-164: --update re-derives the kind from the RECOVERED attribution, not
  # the '-' the row was collected with -- ses_statA's backfill task is claim-log,
  # so its kind is task; ses_statMenu's stays menu; ses_statEval's stays eval.
  expect_eq "$(row_val session_kind "$STATS_ROWS/ses_statA.tsv")" "task" \
    "session_kind re-derives to task once the attribution recovers a claim"
  expect_eq "$(row_val session_kind "$STATS_ROWS/ses_statMenu.tsv")" "menu" \
    "and a kind that attached at collect time survives the rewrite"
  expect_eq "$(row_val session_kind "$STATS_ROWS/ses_statEval.tsv")" "eval" \
    "as does the agent-field kind"
  # TOOL-165: the attribution's claim-log recovery gives ses_statA the task
  # AND the agent id the derivation needs, so the refusal count re-derives
  # from the events over a backfilled corpus too -- the count is not a
  # live-cut-only luxury. ses_statB claimed nothing and stays the sentinel.
  expect_eq "$(row_val done_refusals "$STATS_ROWS/ses_statA.tsv")" "1" \
    "done_refusals re-derives over a backfilled corpus once the attribution recovers the claim"
  expect_eq "$(row_val done_refusals "$STATS_ROWS/ses_statB.tsv")" "-" \
    "and a session that claimed nothing keeps the sentinel, honestly"
  run_as - stats --report
  expect_status 0 "the report renders"
  expect_out "7 session(s)" "and totals the rows (subagents folded in)"
  # TOOL-84: a row whose windows were unreadable must not be averaged in as a
  # session that spent no time generating -- the report says how many it left
  # out, which is the same refusal the row file makes.
  expect_out_re "row\(s\) carry no readable call windows" \
    "and names the rows it excluded from the llm total rather than counting them as zero"
  # TOOL-78: the column ORDER is the assertion. Leading with wall reads a
  # session that stalled 9 h on rate limits as nine hours of work, so effort
  # (llm) leads the time block and elapsed (wall) trails it.
  expect_out_re '^started +session +task +llm +tool +wall +out-tok' \
    "the time block leads with llm (effort) and trails with wall (elapsed)"
  expect_out_re 'session\(s\): llm [0-9.]+h effort, wall [0-9.]+h elapsed' \
    "and the totals line names one effort and the other elapsed"
  expect_out "proxy" "and the legend names peak-ctx a proxy, not window occupancy"

  # TOOL-86: a session that has NOT finished must not be backfilled. Its own
  # finish cuts a row at .aurora/stats.d/<its id>.tsv in its own workspace, so
  # a backfill that lands that path first is an add/add conflict on somebody
  # else's rebase -- measured when TOOL-84 rewrote the corpus and had to delete
  # five such rows by hand. The two sessions below are dated RELATIVE to now,
  # which is the whole point of them: every other fixture here is an absolute
  # 2026-08-10 stamp, and a quiet-period rule cannot be exercised by a
  # timestamp that is always old. They also use their own out-dir, so the
  # counts asserted above stay what they were.
  STATS_LIVE_ROWS="$SANDBOX/.aurora/stats-live.d"
  rm -rf "$STATS_LIVE_ROWS"
  NOW_MS=$(( $(date -u +%s) * 1000 ))
  sqlite3 "$STATSDB" \
    "INSERT INTO session VALUES
       ('ses_statLive', 'p1', NULL, '$STATS_PRIMARY', 'Fixture live',
         NULL, NULL, 0, 0, 0, 0, 0, 0, $(( NOW_MS - 120000 )), $NOW_MS),
       ('ses_statSettled', 'p1', NULL, '$STATS_PRIMARY', 'Fixture settled',
         NULL, NULL, 0, 0, 0, 0, 0, 0, $(( NOW_MS - 14400000 )), $(( NOW_MS - 7200000 )));"
  # The collector direct, as the attribution box does: --out is a fixture
  # argument the task.sh wrapper has no business learning.
  run_live_backfill() { # run_live_backfill [--update]
    OUT="$(env -u AURORA_AGENT "$SANDBOX/scripts/agent_stats.sh" --backfill \
      --db "$STATSDB" --out "$STATS_LIVE_ROWS" "$@" 2>&1)"
    STATUS=$?
  }

  run_live_backfill
  expect_status 0 "backfill over a database that holds a session still running"
  expect_no_file "$STATS_LIVE_ROWS/ses_statLive.tsv" \
    "a session updated inside the quiet period is skipped -- it cuts its own row at its finish, and this path landing first is an add/add conflict on its rebase"
  expect_file "$STATS_LIVE_ROWS/ses_statSettled.tsv" \
    "one whose quiet period has passed is written: the test is quiet, not age"
  expect_out "1 still running and skipped" \
    "and the skipped count rides the same line that reports what was written"

  # The live cut is untouched by the rule: cutting mid-session is exactly what
  # `task.sh stats` does, and it is the row the backfill is staying out of.
  OUT="$(env -u AURORA_AGENT "$SANDBOX/scripts/agent_stats.sh" ses_statLive \
    --db "$STATSDB" --out "$STATS_LIVE_ROWS" --quiet 2>&1)"; STATUS=$?
  expect_status 0 "a running session can still cut its OWN row -- the skip is backfill's alone"
  expect_file "$STATS_LIVE_ROWS/ses_statLive.tsv" "which is the path the backfill declined to mint"

  # And once that row exists, --update refreshes it like any other: the hazard
  # is CREATING a path a running session will create, not rewriting one that is
  # already tracked. The stub value proves the rewrite happened.
  printf 'schema\t2\nsession\tses_statLive\nwall_s\t999999\n' > "$STATS_LIVE_ROWS/ses_statLive.tsv"
  run_live_backfill --update
  expect_status 0 "--update over a corpus that already tracks a running session"
  expect_eq "$(row_val wall_s "$STATS_LIVE_ROWS/ses_statLive.tsv")" "120" \
    "an existing row for a running session is still refreshed by --update"
  expect_out "0 still running and skipped" "and nothing is skipped once the row exists"

  unset AURORA_OPENCODE_DB
  rm -rf "$STATS_ROWS" "$STATS_LIVE_ROWS"
  rm -f "$STATSDB"
fi

# --------------------------------------------------- stats attribution (TOOL-77)
#
# The second attribution source: `.aurora/done/<id>` markers joined against the
# session windows the rows already carry. It reads no database at all -- which
# is why it lives OUTSIDE the box above and runs everywhere, CI included, where
# the claim-log source cannot be exercised at all.
#
# The timeline below is laid out so that every case is decided by the rule
# under test and not by an accident of overlap. Windows, and the 15-minute
# tolerance the pass allows past each `ended`:
#
#   one     10:00-10:30 (+slack 10:45)   marker A finishes 10:20  -> unique
#   aband   10:45-10:55 (+slack 11:10)   abandons B at 10:46
#   finish  11:15-11:30 (+slack 11:45)   finishes B at 11:25      -> credited
#   twinA   12:00-12:59 (+slack 13:14)   marker C finishes 12:30  -> two
#   twinB   12:01-12:58 (+slack 13:13)                               candidates
#   named   13:00-13:59  (agent keogram) marker D finishes 13:30  -> stem says
#   plain   13:01-13:58  (no agent)                                  not named

section "stats attribution: the marker/window join (TOOL-77) -- no database,"
echo    "so ambiguity is the interesting case and '-' is a real answer"

if [[ ! -f "$SANDBOX/scripts/agent_stats.sh" ]]; then
  skip "no agent_stats.sh beside the script under test"
else
  ATTR_ROWS="$SANDBOX/attr/stats.d"
  ATTR_DONE="$SANDBOX/attr/done"
  rm -rf "$SANDBOX/attr"
  mkdir -p "$ATTR_ROWS" "$ATTR_DONE"

  # The collector, run directly: `task.sh stats` forwards --backfill and
  # --report but the attribution takes fixture directories, which is an
  # argument the wrapper has no business learning.
  run_attr() { # run_attr   -- the pass over the fixture directories
    OUT="$(env -u AURORA_AGENT AURORA_OPENCODE_DB="$SANDBOX/no-such.db" \
      "$SANDBOX/scripts/agent_stats.sh" --attribute \
      --out "$ATTR_ROWS" --done "$ATTR_DONE" 2>&1)"
    STATUS=$?
  }
  attr_val() { # attr_val <ses> <key>
    awk -F'\t' -v k="$2" '$1==k{print $2; exit}' "$ATTR_ROWS/$1.tsv"
  }
  attr_row() { # attr_row <ses> <started> <ended> [aurora]
    {
      printf 'schema\t2\n'
      printf 'session\t%s\n' "$1"
      printf 'aurora_session\t%s\n' "${4:--}"
      printf 'task\t-\n'
      printf 'task_source\t-\n'
      printf 'started\t%s\n' "$2"
      printf 'ended\t%s\n' "$3"
    } > "$ATTR_ROWS/$1.tsv"
  }
  attr_marker() { # attr_marker <task> <owner> <finished> [finished-by]
    {
      printf 'owner: %s\n' "$2"
      printf 'finished: %s\n' "$3"
      [[ -n "${4:-}" ]] && printf 'finished-by: %s\n' "$4"
    } > "$ATTR_DONE/$1"
    return 0
  }

  attr_row ses_attrOne    2026-08-11T10:00:00Z 2026-08-11T10:30:00Z
  attr_row ses_attrAband  2026-08-11T10:45:00Z 2026-08-11T10:55:00Z
  attr_row ses_attrFinish 2026-08-11T11:15:00Z 2026-08-11T11:30:00Z
  attr_row ses_attrTwinA  2026-08-11T12:00:00Z 2026-08-11T12:59:00Z
  attr_row ses_attrTwinB  2026-08-11T12:01:00Z 2026-08-11T12:58:00Z
  attr_row ses_attrNamed  2026-08-11T13:00:00Z 2026-08-11T13:59:00Z keogram.20260811-130000-k01
  attr_row ses_attrPlain  2026-08-11T13:01:00Z 2026-08-11T13:58:00Z

  attr_marker A corona.20260811-100100-aaa 2026-08-11T10:20:00Z
  attr_marker B corona.20260811-104600-ccc 2026-08-11T11:25:00Z borealis.20260811-111600-ddd
  attr_marker C corona.20260811-120200-bbb 2026-08-11T12:30:00Z
  attr_marker D corona.20260811-130200-eee 2026-08-11T13:30:00Z

  run_attr
  expect_status 0 "the attribution pass runs with no database at all"
  expect_out "3 by marker window" "three markers land on exactly one session each"
  expect_eq "$(attr_val ses_attrOne task)" "A" \
    "a marker whose mint AND finish fall inside one window attributes that session"
  expect_eq "$(attr_val ses_attrOne task_source)" "marker-window" "and says which source spoke"
  expect_eq "$(attr_val ses_attrOne aurora_session)" "corona.20260811-100100-aaa" \
    "and recovers the agent id from the marker's owner"

  expect_eq "$(attr_val ses_attrFinish task)" "B" \
    "finished-by credits the session that ran the gate, not the one that abandoned it"
  expect_eq "$(attr_val ses_attrAband task)" "-" "so the abandoning session claims nothing"

  expect_eq "$(attr_val ses_attrTwinA task)" "-" \
    "two overlapping windows both containing a marker attribute NEITHER (degrade, never guess)"
  expect_eq "$(attr_val ses_attrTwinB task)" "-" "the same from the other side"

  expect_eq "$(attr_val ses_attrPlain task)" "D" \
    "a row that already names a different agent is not a candidate, which resolves the pair"
  expect_eq "$(attr_val ses_attrNamed task)" "-" "and that named row keeps its '-'"

  # Idempotence is the property the brief asks for by name: the pass is a
  # derivation, so running it twice must be indistinguishable from once.
  ATTR_SUM="$(cat "$ATTR_ROWS"/*.tsv | cksum)"
  run_attr
  expect_status 0 "a second pass over an attributed corpus"
  expect_out "0 by marker window" "attributes nothing further"
  expect_eq "$(cat "$ATTR_ROWS"/*.tsv | cksum)" "$ATTR_SUM" "and leaves every row byte-identical"

  # A marker nobody's window contains is not an invitation to pick the
  # nearest session.
  rm -f "$ATTR_DONE"/*
  attr_marker E corona.20260812-090000-fff 2026-08-12T09:30:00Z
  for f in "$ATTR_ROWS"/*.tsv; do
    awk -F'\t' 'BEGIN{OFS="\t"} $1=="task"||$1=="task_source"{print $1,"-"; next} {print}' "$f" > "$f.new"
    mv "$f.new" "$f"
  done
  run_attr
  expect_out "0 by marker window" "a marker outside every window attributes nobody"
  expect_eq "$(attr_val ses_attrOne task)" "-" "and no session is credited with it"

  # The OTHER attribution source is a contract between two files: the
  # collector greps for the receipt `claim` prints, and neither file names
  # the other. So the pattern is read out of the collector and applied to
  # task.sh's real output -- a reword on either side goes red here instead of
  # going quiet for a corpus.
  RECEIPT_RE="$(sed -n "s/^[[:space:]]*| grep -oE '\(CLAIMED .*\)' .*/\1/p" \
    "$SANDBOX/scripts/agent_stats.sh" | head -1)"
  if [[ -z "$RECEIPT_RE" ]]; then
    skip "could not read the claim-receipt pattern out of agent_stats.sh"
  else
    reset_state
    run_as - claim A corona.20260811-100100-aaa
    expect_status 0 "a claim, for the receipt contract"
    if printf '%s\n' "$OUT" | grep -qE "$RECEIPT_RE"; then
      pass "claim's receipt still matches the pattern the collector greps for"
    else
      fail "claim's receipt no longer matches the collector's pattern: $RECEIPT_RE"
    fi
    run_as - release A corona.20260811-100100-aaa
    expect_status 0 "cleanup: release it"
  fi

  rm -rf "$SANDBOX/attr"
fi

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 8 of $CHUNK_COUNT: $(chunk_label 8) (sequential, --jobs 1)" >&2; fi

# ----------------------------------------------------------------- commit box
#
# The box itself -- its tree, its repository, its board remote -- is built by
# `install_commitbox` up in the prelude (TOOL-109). It used to be built right
# here, inline, which is what pinned this whole 33s chapter into ONE chunk:
# the four chapters below are chunks of their own now, and a chunk that starts
# at one of them has to be able to rebuild the box from `chunk_prologue`.

if [[ "$GIT_READY" -eq 0 ]]; then
  section "commit: SKIPPED -- git is not installed, so nothing here can run"
  skip "the whole commit section (TOOL-55) needs a git repository"
fi

if [[ "$GIT_READY" -eq 1 ]]; then

install_commitbox

section "commit: usage errors refuse before touching the repository"

cbox commit
expect_status 2 "commit with no id"
expect_out 'task.sh commit <id> [who] -m' "and says what it wanted"
cbox commit NO-SUCH -m "x"
expect_status 2 "commit of an unknown id"
cbox commit A tester.20260809-000000-aaa
expect_status 2 "commit with no message"
expect_out "a commit message is required" "the missing message is named"
cbox commit A --nonsense -m "x"
expect_status 2 "an unknown flag is a usage error, never a caller"
cbox commit A one two -m "x"
expect_status 2 "a second bare word is refused (the caller slot is single)"

section "commit: the green path is the WHOLE TREE (D75) -- a session's tree"
echo    "holds nothing but its own work, so there is no pathspec to build,"
echo    "and the marker rides with everything else"

printf 'edited by A\n' >> "$COMMITBOX/crate/src/a.rs"
printf 'a plan line\n' >> "$COMMITBOX/PLAN.md"
printf 'scratch notes\n' > "$COMMITBOX/notes.txt"
printf 'owner: corona.20260809-000000-aaa\nfinished: 2026-08-09T00:00:00Z\n' \
  > "$COMMITBOX/.aurora/done/A"
cbox commit A corona.20260809-000000-aaa -m "alpha shipped"
expect_status 0 "the finishing commit lands"
expect_out "COMMITTED" "and says so"
expect_in_tip "crate/src/a.rs" "the claim's own file is committed"
expect_in_tip "PLAN.md" "the write-up rides along"
expect_in_tip ".aurora/done/A" "the marker is committed with everything else"
expect_in_tip "notes.txt" "a stray file lands too -- the tree is committed WHOLE"
expect_out "READ THE LIST" "and the report says to read the list, because of exactly that"
expect_not_in_tip "crate/src/c.rs" "an unchanged file is not in the commit"
expect_not_in_tip ".aurora/waivers" "unchanged coordination files are not in it either"
expect_eq "$(cgit log -1 --format=%s)" "A: alpha shipped" \
  "the id prefixes the subject (the convention, applied not remembered)"

printf 'more from A\n' >> "$COMMITBOX/crate/src/a.rs"
cbox commit A corona.20260809-000000-aaa -m "A: already prefixed"
expect_status 0 "a second commit, message already carrying the id"
expect_eq "$(cgit log -1 --format=%s)" "A: already prefixed" "the prefix is not doubled"

section "commit: the PRIMARY guard -- a dirty path a live foreign claim owns"
echo    "is the fe095c8 configuration (two sessions' work in one tree), and a"
echo    "whole-tree commit REFUSES rather than publish it (D75's one survivor)"

cbox claim E keogram.20260809-000000-eee
expect_status 0 "a neighbour claims E, which owns B's file"
printf 'edited by B\n' >> "$COMMITBOX/crate/src/b.rs"
printf 'owner: corona.20260809-000000-aaa\nfinished: 2026-08-09T00:00:00Z\n' \
  > "$COMMITBOX/.aurora/done/B"
cbox commit B corona.20260809-000000-aaa -m "beta shipped"
expect_status 1 "the commit refuses whole -- nothing lands"
expect_out "REFUSING" "loudly"
expect_out "crate/src/b.rs" "naming the path"
expect_out "E" "and the claim that holds it"
expect_out "keogram.20260809-000000-eee" "and the owner mid-flight"
expect_eq "$(cgit log -1 --format=%s)" "A: already prefixed" \
  "HEAD did not move: refusal means refusal, not a partial land"
OUT="$(cgit status --porcelain -- crate/src/b.rs)"; STATUS=0
expect_out "crate/src/b.rs" "the edit is not lost -- it stays in the working tree"

cbox release E keogram.20260809-000000-eee
expect_status 0 "the neighbour's claim is released"
cbox commit B corona.20260809-000000-aaa -m "beta shipped"
expect_status 0 "with no live claim on the path, the same commit lands"
expect_in_tip "crate/src/b.rs" "and the file is at HEAD"
expect_in_tip ".aurora/done/B" "with its marker"

section "commit: finished-by -- the marker credits the LOCK's owner, so a"
echo    "takeover appends who actually finished (IDEA-157, unchanged by D75)"

printf 'edited by C\n' >> "$COMMITBOX/crate/src/c.rs"
printf 'owner: keogram.20260809-000000-eee\nfinished: 2026-08-09T00:00:00Z\n' \
  > "$COMMITBOX/.aurora/done/C"
cbox commit C corona.20260809-000000-aaa -m "gamma shipped"
expect_status 0 "the takeover commit lands"
expect_out "finished-by" "the takeover is reported"
OUT="$(cat "$COMMITBOX/.aurora/done/C")"; STATUS=0
expect_out "owner: keogram.20260809-000000-eee" "the marker still credits the lock's owner"
expect_out "finished-by: corona.20260809-000000-aaa" "and now names the finisher too"

section "commit: a dead PLAN.md anchor written in the WRITE-UP is caught here,"
echo    "after the commit lands -- done's leg ran before the section existed"

printf 'plan line with a bad anchor\n' >> "$COMMITBOX/PLAN.md"
printf 'owner: corona.20260809-000000-aaa\nfinished: 2026-08-09T00:00:00Z\n' \
  > "$COMMITBOX/.aurora/done/P"
: > "$COMMITBOX/.citations-fail"
cbox commit P corona.20260809-000000-aaa -m "pi shipped"
expect_status 0 "the commit LANDS -- a refusal here would strand the write-up"
expect_out "CITATIONS are RED" "and the broken anchor is reported"
expect_out "crate/src/p.rs#fn gone" "quoting the checker's own finding"
expect_in_tip "PLAN.md" "the section is committed, which is why the author must see this now"
rm -f "$COMMITBOX/.citations-fail"

printf 'a clean plan line\n' >> "$COMMITBOX/PLAN.md"
cbox commit P corona.20260809-000000-aaa -m "pi again"
expect_status 0 "with the anchors clean the commit is silent about citations"
expect_no_out "CITATIONS are RED" "no red block"

section "commit: a PLAN.d brief triggers the citations rider exactly as"
echo    "PLAN.md does (D71) -- anchors live in briefs too"

mkdir -p "$COMMITBOX/PLAN.d"
printf '### BR -- a brief with an anchor\n' > "$COMMITBOX/PLAN.d/BR.md"
printf 'owner: corona.20260809-000000-aaa\nfinished: 2026-08-09T00:00:00Z\n' \
  > "$COMMITBOX/.aurora/done/BR"
: > "$COMMITBOX/.citations-fail"
cbox commit BR corona.20260809-000000-aaa -m "brief shipped"
expect_status 0 "the brief-only commit lands"
expect_in_tip "PLAN.d/BR.md" "the brief is at HEAD"
expect_out "CITATIONS are RED" "a brief in the commit re-runs the citations leg, with PLAN.md untouched"
rm -f "$COMMITBOX/.citations-fail"

section "commit: nothing to commit is refused HERE, not left to git's own"
echo    "message"

cbox commit Z corona.20260809-000000-aaa -m "zeta shipped"
expect_status 1 "a clean tree has nothing to commit"
expect_out "nothing to commit" "said in this script's own words"
expect_no_out "no changes added to commit" "git's advice never reaches the reader"

section "commit: WITHOUT a completion marker it commits work in progress,"
echo    "and says that is what happened"

printf 'zeta wip\n' >> "$COMMITBOX/crate/src/z.rs"
cbox commit Z corona.20260809-000000-aaa -m "zeta wip"
expect_status 0 "the WIP commit lands"
expect_out "not a finishing" "having said it is not a finishing commit"
expect_in_tip "crate/src/z.rs" "and the work is at HEAD"

fi  # git available

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 9 of $CHUNK_COUNT: $(chunk_label 9) (sequential, --jobs 1)" >&2; fi

# THE boundary TOOL-107 could not cut, and TOOL-109 did: everything below
# builds on the commit box the chapter above set up, so the cut needed that
# construction hoisted into `install_commitbox` and called from
# `chunk_prologue` -- which is where it lives now. The two chapters that
# follow were ONE until TOOL-110: what pinned them together was the telemetry
# section, which read back events produced by cases spread across the whole
# stretch. The answer was not seeding (rule 2) but moving the assertions:
# each chapter now reads back, at its own end, exactly the events it produced
# itself -- the workspace chapter asserts its `done N green` and
# `land N marker=yes`, the landing chapter its four, in the same order the
# one section used to assert all six. And the chapters used to run AFTER the
# commit chapter rather than beside it.
if [[ "$GIT_READY" -eq 1 ]]; then

# ------------------------------------------------- workspaces + landing (D75)
#
# The Stage B model end to end, in worktrees of the commit box: create,
# isolation, the full finish (done in the workspace, whole-tree commit, land,
# claim released at land), the landing race with its rebase-and-regate, the
# conflict refusal, removal guards, and the primary's sync. The box's crate is
# REAL and green, so `done` and land's regate run the actual gate.

section "workspace: created detached at the board tip, its build cache its"
echo    "own, idempotent on re-run (D75)"

wsp workspace N corona.20260809-000000-aaa
expect_status 0 "workspace create"
WS_N="$WS_PATH"
# macOS divergence (IDEA-225): mktemp prints the UNresolved /var/folders/...
# spelling of the sandbox while git may answer rev-parse --show-toplevel and
# worktree list with the canonical /private/var/... path, and the reverse is
# possible too depending on git version. The path CONTENT is the assertion,
# not its spelling, so both sides are canonicalised with git before comparing.
expect_eq "$(cenv git -C "$WS_N" rev-parse --show-toplevel)" \
  "$(cenv git -C "$WORKBASE/N" rev-parse --show-toplevel)" \
  "the path is ../aurora-work/<id> beside the primary"
expect_file "$WS_N/scripts/task.sh" "and it is a real checkout"
# Per-worktree build caches are the DECISION, not a default nobody set (D75):
# a shared target dir served the primary a stale binary compiled from a
# REMOVED workspace's sources. Nothing may quietly re-wire this.
expect_no_file "$WS_N/.cargo/config.toml" "no cache-sharing config is written"
expect_eq "$(cenv git -C "$WS_N" rev-parse HEAD)" "$(btip)" \
  "detached exactly at the board's branch tip"
expect_eq "$(btip)" "$(cgit rev-parse HEAD)" \
  "which init/seeding fast-forwarded to the primary's tip"

wsp workspace N corona.20260809-000000-aaa
expect_status 0 "a second create is an attach, not an error"
expect_out "already exists" "and says so"
expect_eq "$(cenv git -C "$WS_PATH" rev-parse --show-toplevel)" \
  "$(cenv git -C "$WORKBASE/N" rev-parse --show-toplevel)" \
  "printing the same path"

section "workspace: ISOLATION -- an edit there is invisible here, which is"
echo    "the whole stage (D75): git status in one tree shows one session's work"

printf 'workspace edit\n' >> "$WS_N/crate/src/a.rs"
OUT="$(cgit status --porcelain)"; STATUS=0
expect_no_out "crate/src/a.rs" "the primary's git status does not see the workspace's edit"
OUT="$(cat "$COMMITBOX/crate/src/a.rs")"; STATUS=0
expect_no_out "workspace edit" "and the primary's file is untouched"
wsp workspace DIR keogram.20260809-000000-eee
WS_DIR="$WS_PATH"
OUT="$(cenv git -C "$WS_DIR" status --porcelain)"; STATUS=0
expect_no_out "crate/src/a.rs" "a second workspace does not see it either"

section "workspace + land: the full finish -- done IN the workspace (real"
echo    "gate), whole-tree commit, land fast-forwards the board, and the claim"
echo    "is released AT LAND, when the marker is actually on the line (D75)"

cbox claim N corona.20260809-000000-aaa
expect_status 0 "the task is claimed"
wbox "$WS_N" "done" N corona.20260809-000000-aaa
expect_status 0 "done runs green inside the workspace (real cargo, shared cache)"
expect_out "DONE N" "and completes"
expect_out "claim stays yours until 'land'" "saying the claim survives until land"
expect_claim "$COMMITBOX" N "and it does"
expect_file "$WS_N/.aurora/done/N" "the marker is in the WORKSPACE tree"
expect_no_file "$COMMITBOX/.aurora/done/N" "not in the primary's"

wbox "$WS_N" commit N corona.20260809-000000-aaa -m "nu shipped"
expect_status 0 "the whole-tree commit lands in the workspace"
OUT="$(cenv git -C "$WS_N" show --name-only --format= HEAD)"; STATUS=0
expect_out "crate/src/a.rs" "carrying the edit"
expect_out ".aurora/done/N" "and the marker"
expect_no_out ".cargo/config.toml" "but never the machine-local cache wiring (ignored)"

BEFORE_LAND="$(btip)"
wbox "$WS_N" land N corona.20260809-000000-aaa
expect_status 0 "land succeeds"
expect_out "LANDED N" "and says so"
expect_eq "$(btip)" "$(cenv git -C "$WS_N" rev-parse HEAD)" \
  "the board branch is fast-forwarded to the workspace HEAD"
expect_no_claim "$COMMITBOX" N "the claim is released AT land"
if [[ "$BEFORE_LAND" == "$(btip)" ]]; then
  fail "the board tip did not move at land"
else
  pass "the board tip moved at land"
fi

section "claim: a LANDED task refuses to be re-claimed from a checkout that"
echo    "has not synced it -- the marker is on the line even though it is not"
echo    "in this tree (the done UNION, D75)"

cbox claim N substorm.20260809-000000-sss
expect_status 1 "claiming the landed task refuses"
expect_out "LANDED on the integration line" "naming the reason"
expect_out "sync" "and the recovery"

# Claim DIR HERE, before the first sync below: sync now sweeps landed, clean,
# UNCLAIMED workspaces (TOOL-66), and DIR's tree -- created above, untouched,
# based on an ancestor of the tip -- is exactly that. The live claim is what
# keeps it for the finish it performs later, which is the keep-claimed guard
# doing its job mid-suite.
cbox claim DIR keogram.20260809-000000-eee
expect_status 0 "DIR is claimed ahead of its finish"

section "sync: the primary fast-forwards to the landed line, a claim left on"
echo    "a landed task is cleared as residue, and the workspace that claim was"
echo    "holding is swept in the same pass (TOOL-66)"

seed_claim_direct() { # seed_claim_direct <id>  (a crashed session's leftover)
  local sha
  sha="$(printf 'task: %s\nowner: ghost.20260809-000000-abc\nstarted: 2026-08-09T00:00:00Z\nepoch: 0\nnonce: fixture-%s\n' "$1" "$$" | cgit hash-object -w --stdin)"
  cgit push --quiet board "$sha:refs/aurora/claims/$1"
}
seed_claim_direct N
cbox sync
expect_status 0 "sync fast-forwards the primary"
expect_out "fast-forwarded" "and says so"
expect_eq "$(cgit rev-parse HEAD)" "$(btip)" "the primary HEAD is at the board tip"
expect_file "$COMMITBOX/.aurora/done/N" "the landed marker is now IN the primary tree"
expect_out "cleared stale claim on 'N'" "the residue claim on the landed task is cleared"
expect_no_claim "$COMMITBOX" N "and really gone"
expect_out "swept 'N'" "the workspace that claim was holding is reclaimed in the same run"
if [[ -d "$WS_N" ]]; then
  OUT=""; STATUS=0; fail "N's workspace directory is gone"
else
  pass "N's workspace directory is gone"
fi
expect_no_out "swept 'DIR'" "while the workspace under a LIVE claim is kept"
if [[ -d "$WS_DIR" ]]; then
  pass "DIR's workspace directory survives"
else
  OUT=""; STATUS=0; fail "DIR's workspace directory survives"
fi

cbox sync
expect_status 0 "sync again is a no-op"
expect_out "in sync" "and says so"

section "sync: LOCAL ahead of an EXISTING board branch pushes it up -- the"
echo    "case the first ensure_board_branch skipped while claiming otherwise"
echo    "(measured: S5's own finishing sync printed the fast-forward line and"
echo    "moved nothing)"

printf 'primary-side work\n' >> "$COMMITBOX/crate/src/p.rs"
cgit add -A >/dev/null 2>&1
cgit commit -qm "primary-side work" >/dev/null 2>&1
cbox sync
expect_status 0 "sync with the local branch ahead"
expect_out "was ahead" "says the direction"
expect_eq "$(btip)" "$(cgit rev-parse HEAD)" \
  "and the board tip REALLY moved -- ls-remote equality, not a printed claim"

section "sync: refused on a dirty tree -- a fast-forward rewrites working"
echo    "files, and doing that under local edits mangles them"

# Land something the primary does not have, so sync would have to move files.
# (DIR's claim was taken further up, before the first sweep-capable sync.)
wbox "$WS_DIR" "done" DIR keogram.20260809-000000-eee >/dev/null 2>&1 || true
wbox "$WS_DIR" commit DIR keogram.20260809-000000-eee -m "dir work"
expect_status 0 "a second workspace commits its work"
wbox "$WS_DIR" land DIR keogram.20260809-000000-eee
expect_status 0 "and lands it"
printf 'uncommitted primary edit\n' >> "$COMMITBOX/crate/src/f.rs"
cbox sync
expect_status 1 "sync refuses while the primary is dirty"
expect_out "uncommitted changes" "naming the reason"
cgit checkout -q -- crate/src/f.rs
cbox sync
expect_status 0 "clean again, sync fast-forwards"
# DIR finished above: its land released the claim, so this sync reclaims its
# workspace too -- the finishing ritual's own epilogue, exercised organically.
expect_out "swept 'DIR'" "and sweeps the finished task's workspace (TOOL-66)"

section "telemetry (D77), what THIS chapter earned: the events the full"
echo    "finish above wrote read back here -- 'events', and the guard half of"
echo    "its clear refusal. The other four outcomes are earned and asserted by"
echo    "the landing chapter below; the summary lines by the soak's ten"

# ev_n lives in the prelude, beside board_ls -- the landing chapter asserts
# its own events with it too (TOOL-110).
cbox events
expect_status 0 "events prints the board's telemetry"
expect_out "DETAIL" "with its header"
expect_eq "$(ev_n "done" N green)" 1 "done N recorded exactly one green gate run"
expect_eq "$(ev_n land N landed '/marker=yes/')" 1 \
  "N's finishing land carries marker=yes"
cbox events clear
expect_status 2 "clear without --yes refuses"
expect_out "--yes" "and names the confirmation it wants"
if [[ "$(board_ls "$COMMITBOX" "stats/done" | grep -c '')" -gt 0 ]]; then
  pass "the refused clear deleted nothing"
else
  OUT=""; STATUS=0; fail "the refused clear deleted nothing"
fi

fi  # git available

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 10 of $CHUNK_COUNT: $(chunk_label 10) (sequential, --jobs 1)" >&2; fi

# The landing half of the old one-chapter stretch (TOOL-110): the race, the
# conflict that stops in the tree, the resolved continue, the union merge --
# each in workspaces based on the tip A's lands left, which a workspace is by
# construction. The chapter's own telemetry assertions close it.
if [[ "$GIT_READY" -eq 1 ]]; then

section "land: the RACE -- the loser rebases onto the winner, re-runs the"
echo    "gate on the result, and lands second (D64/D65 in one case)"

# Two workspaces based at the same tip, editing DIFFERENT files.
wsp workspace DL corona.20260809-000000-aaa
WS_DL="$WS_PATH"
wsp workspace DH keogram.20260809-000000-eee
WS_DH="$WS_PATH"
printf 'dl line\n' > "$WS_DL/crate/src/dl_new.rs"
printf 'dh line\n' > "$WS_DH/crate/src/dh_new.rs"
cbox claim DL corona.20260809-000000-aaa
cbox claim DH keogram.20260809-000000-eee

wbox "$WS_DL" "done" DL corona.20260809-000000-aaa >/dev/null 2>&1 || true
wbox "$WS_DL" commit DL corona.20260809-000000-aaa -m "dl shipped"
wbox "$WS_DL" land DL corona.20260809-000000-aaa
expect_status 0 "the first lander lands clean"
expect_no_out "rebasing onto" "with no rebase -- its base was the tip"
DL_TIP="$(btip)"

wbox "$WS_DH" "done" DH keogram.20260809-000000-eee >/dev/null 2>&1 || true
wbox "$WS_DH" commit DH keogram.20260809-000000-eee -m "dh shipped"
wbox "$WS_DH" land DH keogram.20260809-000000-eee
expect_status 0 "the second lander lands too"
expect_out "rebasing onto" "after rebasing across the first's land"
expect_out "re-running the gate on the REBASED result" "and re-gating the combination (D65)"
expect_no_claim "$COMMITBOX" DH "its claim is released"
TIP_NOW="$(btip)"
OUT="$(cgit ls-tree --name-only "$TIP_NOW" -- crate/src/)"; STATUS=0
expect_out "dl_new.rs" "the first land's file is at the tip"
expect_out "dh_new.rs" "and so is the second's -- nothing was lost"
if cgit merge-base --is-ancestor "$DL_TIP" "$TIP_NOW" 2>/dev/null; then
  pass "history is linear: the first land is an ancestor of the second"
else
  OUT=""; STATUS=0; fail "history is linear: the first land is an ancestor of the second"
fi

section "land: --continue and --abort are usage errors when NO replay is"
echo    "stopped, and an unknown flag never falls through into the caller slot"

wsp workspace U corona.20260809-000000-aaa
WS_U="$WS_PATH"
wsp workspace F substorm.20260809-000000-sss
WS_F="$WS_PATH"
printf 'U version\n' > "$WS_U/crate/src/f.rs"
printf 'F version\n' > "$WS_F/crate/src/f.rs"
cbox claim U corona.20260809-000000-aaa
cbox claim F substorm.20260809-000000-sss

wbox "$WS_U" land U corona.20260809-000000-aaa --continue
expect_status 2 "--continue with nothing in progress"
expect_out "nothing to continue" "says so"
wbox "$WS_U" land U corona.20260809-000000-aaa --abort
expect_status 2 "--abort with nothing in progress"
expect_out "nothing to abort" "says so"
wbox "$WS_U" land U corona.20260809-000000-aaa --nonsense
expect_status 2 "an unknown flag is a usage error"
expect_out "unknown flag" "named as one"

section "land: a CONFLICT STOPS IN THE TREE (TOOL-67) -- the conflicted files"
echo    "are left for the agent to edit, the board does not move, and the way"
echo    "out is two task.sh commands, never the git rebase agents are denied"

wbox "$WS_U" commit U corona.20260809-000000-aaa -m "u wip"
wbox "$WS_U" land U corona.20260809-000000-aaa
expect_status 0 "the first side lands (WIP land: no marker, claim stays)"
expect_out "no completion marker" "saying it landed work in progress"
expect_claim "$COMMITBOX" U "so the claim stays live"

wbox "$WS_F" commit F substorm.20260809-000000-sss -m "f wip"
F_HEAD_BEFORE="$(cenv git -C "$WS_F" rev-parse HEAD)"
TIP_BEFORE="$(btip)"
wbox "$WS_F" land F substorm.20260809-000000-sss
expect_status 1 "the conflicting land refuses"
expect_out "CONFLICT" "naming the conflict"
expect_out "crate/src/f.rs" "and the file that is the agent's to resolve"
expect_out "land F substorm.20260809-000000-sss --continue" "pointing at the flow that finishes it"
expect_out "land F substorm.20260809-000000-sss --abort" "and at the one that undoes it"
expect_out "denied to agents" "saying why git rebase is not the answer"
expect_eq "$(btip)" "$TIP_BEFORE" "the board did not move"
OUT="$(cenv git -C "$WS_F" status --porcelain)"; STATUS=0
expect_out "UU crate/src/f.rs" "the replay is STOPPED, with the file unmerged in the index"
if grep -q '^<<<<<<< ' "$WS_F/crate/src/f.rs" && grep -q '^>>>>>>> ' "$WS_F/crate/src/f.rs"; then
  pass "and both sides are in the working file, where Edit can reach them"
else
  OUT="$(cat "$WS_F/crate/src/f.rs")"; STATUS=0
  fail "and both sides are in the working file, where Edit can reach them"
fi

section "mid-replay, the commands that would make it worse REFUSE and name"
echo    "the two ways out: commit would fold the resolution into git's own"
echo    "rebase, done would gate a half-applied merge, land would publish it"

wbox "$WS_F" commit F substorm.20260809-000000-sss -m "on top of a replay"
expect_status 1 "commit refuses mid-replay"
expect_out "replay" "naming the state"
expect_out "--abort" "and the way out"
wbox "$WS_F" "done" F substorm.20260809-000000-sss
expect_status 1 "done refuses mid-replay, before spending the gate"
expect_out "replay" "naming the state"
wbox "$WS_F" land F substorm.20260809-000000-sss
expect_status 1 "a plain land re-run refuses mid-replay"
expect_out "mid-replay" "naming the state"
expect_out "crate/src/f.rs" "and still listing what is left to resolve"

wbox "$WS_F" land F substorm.20260809-000000-sss --continue
expect_status 1 "--continue refuses while conflict markers remain"
expect_out "conflict markers" "naming exactly that"
expect_out "crate/src/f.rs" "in the file that still holds them"

section "land --abort: the tree goes back where the old abort-on-conflict"
echo    "left it -- HEAD untouched, nothing half-rebased, nothing landed"

wbox "$WS_F" land F substorm.20260809-000000-sss --abort
expect_status 0 "the abort succeeds"
expect_out "ABORTED" "and says so"
expect_eq "$(cenv git -C "$WS_F" rev-parse HEAD)" "$F_HEAD_BEFORE" \
  "the workspace HEAD is back where it was"
expect_eq "$(btip)" "$TIP_BEFORE" "and the board still did not move"
OUT="$(cenv git -C "$WS_F" status --porcelain)"; STATUS=0
expect_eq "$OUT" "" "no half-rebased state is left in the tree"

section "land --continue: a conflict RESOLVED IN PLACE is staged, replayed,"
echo    "RE-GATED (D65) and pushed -- the whole point of TOOL-67, end to end"

wsp workspace D corona.20260809-000000-aaa
WS_D="$WS_PATH"
wsp workspace E keogram.20260809-000000-eee
WS_E="$WS_PATH"
cbox claim D corona.20260809-000000-aaa
cbox claim E keogram.20260809-000000-eee
mkdir -p "$WS_D/notes" "$WS_E/notes"
printf 'D line\n' > "$WS_D/notes/pair.md"
printf 'E line\n' > "$WS_E/notes/pair.md"

wbox "$WS_D" commit D corona.20260809-000000-aaa -m "d wip"
wbox "$WS_D" land D corona.20260809-000000-aaa
expect_status 0 "the first side lands"
wbox "$WS_E" commit E keogram.20260809-000000-eee -m "e wip"
wbox "$WS_E" land E keogram.20260809-000000-eee
expect_status 1 "the second side stops on the conflict"
expect_out "notes/pair.md" "naming the file"

# The resolution an agent performs with Edit: keep both additions.
printf 'D line\nE line\n' > "$WS_E/notes/pair.md"
E_TIP_BEFORE="$(btip)"
wbox "$WS_E" land E keogram.20260809-000000-eee --continue
expect_status 0 "the continue lands"
expect_out "staged 1 resolved" "having staged the resolution itself (git add is all it needs)"
expect_out "re-running the gate on the REBASED result" "and re-gated the result (D65)"
expect_out "LANDED E" "before pushing"
expect_out "resolved in place" "the report says which flow this was"
expect_eq "$(btip)" "$(cenv git -C "$WS_E" rev-parse HEAD)" \
  "the board is at the resolved commit"
OUT="$(cgit show "$(btip):notes/pair.md")"; STATUS=0
expect_out "D line" "the first side's line survived"
expect_out "E line" "and so did the second's -- the resolution is what landed"
OUT="$(cenv git -C "$WS_E" status --porcelain)"; STATUS=0
expect_eq "$OUT" "" "the workspace is clean again: no replay is left in progress"
if [[ "$E_TIP_BEFORE" == "$(btip)" ]]; then
  OUT=""; STATUS=0; fail "the board tip moved at the continue"
else
  pass "the board tip moved at the continue"
fi
# The debt a stopped replay records must be gone, or every later land in this
# workspace would re-run the gate forever.
wbox "$WS_E" land E keogram.20260809-000000-eee
expect_status 0 "a land with nothing to do afterwards"
expect_no_out "re-running the gate" "no regate debt is left behind"

section "the union-merge half (.gitattributes): two sessions APPENDING to one"
echo    "PLAN.d brief do not conflict at all -- which is the shape that"
echo    "stranded the finish TOOL-67 was filed for"

WS_S=""
WS_Z=""
if [[ ! -f "$COMMITBOX/.gitattributes" ]]; then
  skip "no .gitattributes beside the script under test"
else
wsp workspace S corona.20260809-000000-aaa
WS_S="$WS_PATH"
wsp workspace Z keogram.20260809-000000-eee
WS_Z="$WS_PATH"
cbox claim S corona.20260809-000000-aaa
cbox claim Z keogram.20260809-000000-eee
printf 'appended by S\n' >> "$WS_S/PLAN.d/BR.md"
printf 'appended by Z\n' >> "$WS_Z/PLAN.d/BR.md"

wbox "$WS_S" commit S corona.20260809-000000-aaa -m "s brief line"
wbox "$WS_S" land S corona.20260809-000000-aaa
expect_status 0 "the first appender lands"
wbox "$WS_Z" commit Z keogram.20260809-000000-eee -m "z brief line"
wbox "$WS_Z" land Z keogram.20260809-000000-eee
expect_status 0 "the second appender lands too -- no conflict, no human"
expect_out "rebasing onto" "it did rebase across the first"
expect_no_out "CONFLICT" "but the union driver resolved the brief"
OUT="$(cgit show "$(btip):PLAN.d/BR.md")"; STATUS=0
expect_out "appended by S" "the first block is at the tip"
expect_out "appended by Z" "and the second -- both, in order"
fi

section "done: a RED gate is an own-break refusal, and it records its event"
echo    "here, where this chapter's own telemetry assertions can count it"
echo    "(TOOL-110)"

# One RED gate, so the refusal side has an event too: the citations fixture
# switch turns WS_F's gate red at its FIRST leg since TOOL-74, which is the
# own-break refusal (exit 1) -- pre-gate refusals like the --wait usage error
# the chapter below runs must record nothing, and the counts below would catch
# one if it did. The event schema is untouched by that distinction:
# `leg=citations` in a row written before it means exactly what it means in a
# row written after.
: > "$WS_F/.citations-fail"
wbox "$WS_F" "done" F
expect_status 1 "the citations-red done refuses as an own break"
rm -f "$WS_F/.citations-fail"

section "telemetry (D77), what THIS chapter earned: the four outcomes the"
echo    "cases above produced, read back where they were written -- the old"
echo    "single section's remaining assertions, in its order (TOOL-110)"

# ev_n is the prelude's, as in the workspace chapter above.
cbox events
expect_eq "$(ev_n "done" F red)" 1 "the red gate on F recorded exactly one red run"
expect_eq "$(ev_n "done" F red '/leg=citations/ && /verdict=own/')" 1 \
  "naming the failing leg and the own-break verdict"
expect_eq "$(ev_n land DH landed "\$8==1")" 1 \
  "the race loser's land carries rebases=1 (the deterministic rebase above)"
expect_eq "$(ev_n land DH landed "\$9 != \"-\"")" 1 \
  "and a measured regate duration, not a dash"
expect_eq "$(ev_n land U landed '/marker=no/')" 1 \
  "the work-in-progress land carries marker=no"
expect_eq "$(ev_n land F conflict)" 1 "the aborted rebase recorded a conflict event"

cbox events land
expect_status 0 "the kind filter runs"
expect_eq "$(printf '%s\n' "$OUT" | awk '$2=="done" {c++} END {print c+0}')" 0 \
  "and drops every done row"
expect_out "landed" "while keeping the land rows"

# Clean up the fixtures this chapter alone owns, so nothing leaks into the
# chapters beside it. The conflict-resolution and union-merge pairs landed
# work in progress, so their claims are live by design (D75: the claim clears
# at the FINISHING land) -- release them and retire their trees. U, F, DL and
# DH are NOT this chapter's to retire: the reclamation chapter below starts
# from exactly their states (U claim-held, F unlanded, DL/DH landed clean),
# which a sequential run hands it for free and `chunk_prologue` rebuilds for
# a worker. U's CLAIM is released here, though: the chapter below re-claims
# it before its live-claim cases, and a claim left live would leak all the
# way into the soak's floor.
cbox release U corona.20260809-000000-aaa
for tid in D E S Z; do
  cbox release "$tid" corona.20260809-000000-aaa >/dev/null 2>&1 || true
done
for wsp in "$WS_D" "$WS_E" "$WS_S" "$WS_Z"; do
  [[ -n "$wsp" ]] || continue
  cgit worktree remove --force "$wsp" >/dev/null 2>&1 || true
done

fi  # git available

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 11 of $CHUNK_COUNT: $(chunk_label 11) (sequential, --jobs 1)" >&2; fi

# TOOL-255: `file` refuses to write a row anywhere but the live claim's
# workspace. The workspace chapter proves a workspace CAN be built and a
# filing carried; this one proves the write-time guard that made the
# stranding loud rather than silent (IDEA-242). Its own chunk because the
# fixture is the commit box plus one claimed task, and a chunk prologue
# rebuilds exactly that for a worker.
if [[ "$GIT_READY" -eq 1 ]]; then

section "file writes in the claim's tree (TOOL-255): a claimed filer in the"
echo    "primary is refused BEFORE the mint and pointed at the workspace"
echo    "resolved from the board -- the strand made loud at write time"

# The chapter writes its OWN row rather than borrowing one from the box's
# fixture set, and that is not fastidiousness: it used to claim `N`, which the
# landing chapter above FINISHES and lands, so in a `--jobs 1` run this chapter
# opened with `error: 'N' is already done` and took nine cascading checks with
# it. A worker never saw it (its box is rebuilt by chunk_prologue), so the
# suite's own sequential reference was red while the gate was green. One row
# owned by one chapter cannot rot that way in either mode.
#
# The workspace check reads the board, not the done gate, so NG's non-existent
# file is not in play -- and the filings below name the box's REAL
# scripts/task.sh in files: so the column's existence check passes in both
# trees.
printf 'NG\t-\tcrate/src/ng.rs\tNu-guard: the TOOL-255 write-time guard fixture\n' \
  > "$COMMITBOX/.aurora/tasks.d/NG.tsv"
cbox claim NG corona.20260809-000000-aaa
expect_status 0 "NG is claimed, so the filer's stem holds a live claim"
wsp workspace NG corona.20260809-000000-aaa
expect_status 0 "and its workspace exists to be pointed at"
WS_N255="$WS_PATH"

# The guard's compare is against the board's claim, so the caller string
# must resolve to the claim's owner STEM -- which a session id does.
BEFORE_FILE="$(board_ls "$COMMITBOX" ids)"
OUT="$(cenv "$COMMITBOX/scripts/task.sh" file task corona.20260809-000000-aaa \
  --deps - --files scripts/task.sh -- "filed from the wrong tree" 2>&1)"
STATUS=$?
expect_status 1 "the claimed-shell-in-the-primary filing refuses"
expect_out "live claim on 'NG'" "naming the claim it keyed on"
expect_out "WORKSPACE" "and the tree it should have written in"
# The needle is the CANONICAL spelling: the guard prints the path it compared
# (git physicalizes every path it reports; macOS's /tmp -> /private/tmp makes
# the logical $WORKBASE/N a different string for the same directory).
expect_out "$(cd "$WORKBASE/NG" && pwd -P)" "resolved from the board, not guessed from cwd"
expect_out "NOTHING was minted" "and says the refusal preceded the mint"
expect_eq "$(board_ls "$COMMITBOX" ids)" "$BEFORE_FILE" \
  "no reservation was taken: a refusal before the mint burns nothing"
expect_eq "$(find "$COMMITBOX/.aurora/tasks.d/" -name 'TOOL-*.tsv' | grep -c .)" "0" \
  "no task row was written in the primary -- the refusal is total"
expect_eq "$(find "$WS_N255/.aurora/tasks.d/" -name 'TOOL-*.tsv' 2>/dev/null | grep -c .)" "0" \
  "and none in the workspace either"

section "file: the same caller IN the workspace files there -- the guard"
echo    "compares trees, not intentions, so the right tree passes"

wbox "$WS_N255" file task corona.20260809-000000-aaa \
  --deps - --files scripts/task.sh -- "filed from the claim's workspace"
FW255="$(file_minted_id)"
# The filing's OWN outcome is FILED; the exit code is 1 here because the box
# carries four DELIBERATE overlap fixtures (A+D, B+E, DHL+DH, DIR+DL) that
# lint finds against pre-existing rows, not against this one -- and `file`
# propagates lint's exit. Asserting 0 would assert the box, not the guard.
expect_ne "$FW255" "" "the workspace filing minted an id (the guard passed it)"
expect_out "FILED $FW255" "as FILED <id>"
expect_file "$WS_N255/.aurora/tasks.d/$FW255.tsv" \
  "the row is in the WORKSPACE tree, where the claim's done and commit see it"
expect_no_file "$COMMITBOX/.aurora/tasks.d/$FW255.tsv" \
  "and NOT in the primary -- the claim's tree is one tree"

section "file: claimless is untouched -- an ideas pass in the primary still"
echo    "files where it stands, which is the whole of the --land route's base"

OUT="$(cenv "$COMMITBOX/scripts/task.sh" file idea borealis.20260809-000000-bbb \
  -- a claimless idea row 2>&1)"
STATUS=$?
FI255="$(file_minted_id)"
expect_ne "$FI255" "" "a claimless idea filing in the primary minted an id"
expect_out "FILED $FI255" "as FILED <id>"
expect_file "$COMMITBOX/.aurora/ideas.d/$FI255.tsv" \
  "the claimless row is in THIS tree -- no workspace is invented for it"

section "file --land: a filer HOLDING a live claim is refused at the land leg"
echo    "(the claimed route exists; TOOL-423 keeps this refusal)"

# corona holds NG, so the TOOL-255 tree guard requires it to file from its
# claim's workspace -- where the filing itself succeeds and the LAND leg is
# what refuses, naming the finishing commit as the claimed route.
wbox "$WS_N255" file idea corona.20260809-000000-aaa --land \
  -- a landed filing attempted by a live claim holder
FLH423="$(file_minted_id)"
expect_ne "$FLH423" "" "the row was written before the land leg refused"
expect_out "the CLAIMLESS route" \
  "--land refuses the claim HOLDER by name and points at the finishing commit"
expect_file "$WS_N255/.aurora/ideas.d/$FLH423.tsv" \
  "the refusal is the LAND's, not the filing's -- the row stays on disk"

section "file --land: lands under a BUSY board (TOOL-423) -- corona's claim is"
echo    "live, the quiet-board leg is gone, and the filing's own artifacts do"
echo    "not trip the dirty-tree leg (the self-refusal found mid-TOOL-423)"

# The box carries fixture dirt (NG.tsv, FI255's row) that the dirty-tree leg
# must still refuse as FOREIGN -- stash it away for the landing, restore after.
PRE423="$(cgit rev-parse HEAD)"
BR423="$(cgit rev-parse --abbrev-ref HEAD)"
PREBOARD423="$(cenv git -C "$COMMITBOX" ls-remote board "refs/heads/$BR423" | cut -f1)"
S0423="$(cgit stash list 2>/dev/null | wc -l)"
cgit stash push -u -q -m t423-fixture-dirt 2>/dev/null || true
cbox file idea borealis.20260809-000000-bbb --land \
  -- a claimless filing landed beside a live claim
FLB423="$(file_minted_id)"
expect_ne "$FLB423" "" "the filing minted an id with a live claim on the board"
expect_out "committed ${FLB423}'s filing" \
  "the artifacts were committed -- the filing's own row is not 'dirty tree'"
expect_out "LANDED ${FLB423}'s filing" \
  "and LANDED on the integration line, the live claim notwithstanding"
expect_ne "$(cgit rev-parse HEAD)" "$PRE423" \
  "the box HEAD advanced by exactly the filing's commit"

# Put the box back as this chapter found it: HEAD off the landed commit, the
# fixture board branch back to its pre-landing tip (or deleted if it did not
# exist), and the stashed fixture dirt restored -- the chapters below inherit
# this tree under --jobs 1 and expect the same state the chapter set up.
cgit reset --hard "$PRE423" >/dev/null 2>&1
if [[ -n "$PREBOARD423" ]]; then
  cenv git -C "$COMMITBOX" push --quiet --force board "$PREBOARD423:refs/heads/$BR423" 2>/dev/null || true
else
  cenv git -C "$COMMITBOX" push --quiet board ":refs/heads/$BR423" 2>/dev/null || true
fi
if [[ "$(cgit stash list 2>/dev/null | wc -l)" -gt "$S0423" ]]; then
  cgit stash pop -q 2>/dev/null || true
fi

# Clean up EVERYTHING this chapter wrote, and nothing else: the workspaces from
# the workspace chapter stay exactly as it left them, for the reclamation
# chapter's floor.
#
# The rows matter as much as the claim. In a `--jobs 1` run the chapters below
# inherit this working tree, and `sync` refuses a checkout with uncommitted
# changes -- so a fixture row and a filed idea row left lying here reddened the
# reclamation chapter three checks deep for a mess this chapter made. A worker's
# box is thrown away instead, which is why nothing caught it.
cbox release NG corona.20260809-000000-aaa >/dev/null 2>&1 || true
cgit worktree remove --force "$WS_N255" >/dev/null 2>&1 || true
rm -f "$COMMITBOX/.aurora/tasks.d/NG.tsv"
[[ -n "${FI255:-}" ]] && rm -f "$COMMITBOX/.aurora/ideas.d/$FI255.tsv"
# Whatever else the two filings above may have touched in the primary, the
# chapters below need this tree CLEAN, not nearly clean -- and a stray file
# nobody predicted is exactly what this guard is for.
cgit checkout -- . >/dev/null 2>&1 || true
cgit clean -fdq -e board.git -e .aurora/session >/dev/null 2>&1 || true

fi  # git available

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 12 of $CHUNK_COUNT: $(chunk_label 12) (sequential, --jobs 1)" >&2; fi

# The reclamation chapter: remove's three refusals and its success, and the
# sweep, over trees in every keep-state at once. Run as a chunk of its own
# there are no chapters above to leave those states, so `chunk_prologue`
# builds them with `install_commitbox_reclaim` -- the trees are this
# chapter's BOX (rule 2); what their remove and sweep do is its assertion.
# In a sequential run the two chapters above leave exactly the same floor:
# DL/DH landed clean and claim-free, U landed WIP and re-claimable, F
# unlanded.
if [[ "$GIT_READY" -eq 1 ]]; then

section "workspace remove: refuses dirty trees and unlanded commits, removes"
echo    "a landed clean one -- and workspace list tells the states apart"

cbox workspace list
expect_status 0 "workspace list runs"
expect_out "UNLANDED work" "the conflicted workspace shows as unlanded"

printf 'dirt\n' > "$WS_U/scratch.txt"
cbox workspace remove U
expect_status 1 "remove refuses a dirty workspace"
expect_out "uncommitted work" "naming the reason"
rm -f "$WS_U/scratch.txt"

cbox workspace remove F
expect_status 1 "remove refuses unlanded commits"
expect_out "Land them first" "naming the reason"

# N's workspace went to the sweep further up, so the remove-success case runs
# on DL: landed finished, claim released at land, tree clean.
cbox workspace remove DL
expect_status 0 "a landed, clean, unclaimed workspace is removed"
expect_out "removed workspace" "and says so"
if [[ -d "$WS_DL" ]]; then
  fail "the workspace directory is gone"
else
  pass "the workspace directory is gone"
fi

section "workspace remove: refuses while a LIVE claim holds the id -- a WIP"
echo    "land leaves exactly this state, and its tree is a session's base"
echo    "(TOOL-66)"

# U's WIP land above (the landing chapter's, or the prologue's) left the
# claim live by design, and the landing chapter's cleanup released it so the
# claim would not leak further. The state this case and the sweep below act
# on is claim-HELD, so take it back -- idempotently.
cbox claim U corona.20260809-000000-aaa >/dev/null 2>&1 || true
cbox workspace remove U
expect_status 1 "remove refuses the live-claim workspace (clean AND landed)"
expect_out "LIVE claim" "naming the reason"
expect_out "release" "and the recovery"
if [[ -d "$WS_U" ]]; then
  pass "the live-claim workspace survives"
else
  OUT=""; STATUS=0; fail "the live-claim workspace survives"
fi

section "done: --wait is REFUSED in a workspace -- there is no neighbour in"
echo    "this tree to wait out (D75)"

wbox "$WS_F" "done" F --wait
expect_status 2 "--wait in a workspace is a usage error"
expect_out "isolated workspace" "with the reason"

section "workspace sweep: one pass reclaims every landed, clean, unclaimed"
echo    "tree, keeps every other one NAMING WHY, and skips the tree it runs"
echo    "from (TOOL-66, promotes IDEA-188)"

# Two throwaway rows whose workspaces are sweepable the moment they exist:
# created at the board tip, clean, never claimed. The row files are primary
# working-tree fixtures only, removed again below (the W-soak pattern).
printf 'SW1\t-\tnotes/sw1.md\tSweep fixture one\n' > "$COMMITBOX/.aurora/tasks.d/SW1.tsv"
printf 'SW2\t-\tnotes/sw2.md\tSweep fixture two\n' > "$COMMITBOX/.aurora/tasks.d/SW2.tsv"
wsp workspace SW1 corona.20260809-000000-aaa
expect_status 0 "sweep fixture workspace one"
WS_SW1="$WS_PATH"
wsp workspace SW2 corona.20260809-000000-aaa
expect_status 0 "sweep fixture workspace two"
WS_SW2="$WS_PATH"
# The row files have served their one purpose (workspace creation reads the
# graph); drop them NOW -- sync below refuses a dirty primary, untracked
# files included, exactly as the W-soak section handles its own rows.
rm -f "$COMMITBOX/.aurora/tasks.d/SW1.tsv" "$COMMITBOX/.aurora/tasks.d/SW2.tsv"
printf 'dirt\n' > "$WS_DH/scratch.txt"

# From INSIDE a workspace, every keep-reason on the floor at once: SW1 is the
# runner's own tree, U holds a live claim, F holds unlanded commits, DH is
# dirty -- and SW2 is reclaimed.
wbox "$WS_SW1" workspace sweep
expect_status 0 "sweep runs from inside a workspace"
expect_out "swept 'SW2'" "reclaiming the landed, clean, unclaimed tree"
expect_out "the tree this command runs from" "keeping its own tree, saying so"
expect_out "live claim" "keeping the live-claim tree, saying why"
expect_out "commits the integration line does not contain" "keeping the unlanded tree, saying why"
expect_out "uncommitted work" "keeping the dirty tree, saying why"
expect_out "freed" "and printing the disk it returned"
if [[ -d "$WS_SW2" ]]; then
  OUT=""; STATUS=0; fail "SW2's directory is gone"
else
  pass "SW2's directory is gone"
fi
if [[ -d "$WS_SW1" && -d "$WS_U" && -d "$WS_F" && -d "$WS_DH" ]]; then
  pass "every kept tree still exists"
else
  OUT=""; STATUS=0; fail "every kept tree still exists"
fi

cbox workspace sweep
expect_status 0 "sweep runs from the primary"
expect_out "swept 'SW1'" "reclaiming the tree that was the runner's own a moment ago"
if [[ -d "$WS_SW1" ]]; then
  OUT=""; STATUS=0; fail "SW1's directory is gone"
else
  pass "SW1's directory is gone"
fi

cbox workspace sweep
expect_status 0 "an empty sweep still exits 0"
expect_out "nothing to sweep" "and says nothing was reclaimable"

cbox workspace list
expect_status 0 "workspace list runs"
expect_out "claim live" "and shows claim liveness -- the sweep's dry run (TOOL-66)"

section "sync: auto-sweeps after clearing landed claims, so reclamation is"
echo    "the default under fleet use, not a per-id chore (TOOL-66)"

rm -f "$WS_DH/scratch.txt"
cbox sync
expect_status 0 "sync runs"
expect_out "swept 'DH'" "and reclaims the workspace that just became clean"
if [[ -d "$WS_DH" ]]; then
  OUT=""; STATUS=0; fail "DH's directory is gone after sync"
else
  pass "DH's directory is gone after sync"
fi

fi  # git available

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 13 of $CHUNK_COUNT: $(chunk_label 13) (sequential, --jobs 1)" >&2; fi

# A chunk of its own (TOOL-109): the twenty-workspace acceptance and the
# ten-agent land soak are the two heaviest stretches left, they need no state
# from the chapter above beyond the box itself, and the soak deliberately
# clears the telemetry before reading it back.
if [[ "$GIT_READY" -eq 1 ]]; then

section "workspace: TWENTY at once (the Stage B acceptance count) -- each"
echo    "created in well under a second, each isolated by construction"

for i in $(seq 1 20); do
  printf 'W%02d\t-\tcrate/src/w%02d.rs\tWorkspace soak row %02d\n' "$i" "$i" "$i" \
    > "$COMMITBOX/.aurora/tasks.d/W$(printf '%02d' "$i").tsv"
done
W_FAILED=0
for i in $(seq 1 20); do
  cbox workspace "W$(printf '%02d' "$i")" corona.20260809-000000-aaa
  [[ "$STATUS" -eq 0 ]] || W_FAILED=$(( W_FAILED + 1 ))
done
if [[ "$W_FAILED" -eq 0 ]]; then
  pass "20 workspaces created"
else
  OUT=""; STATUS=0; fail "20 workspaces created ($W_FAILED of 20 failed)"
fi
cbox workspace list
expect_status 0 "workspace list over 20"
expect_eq "$(printf '%s\n' "$OUT" | grep -c '^W[0-9]')" "20" "all twenty are listed"
for i in $(seq 1 20); do
  cbox workspace remove "W$(printf '%02d' "$i")"
  [[ "$STATUS" -eq 0 ]] || break
done
expect_status 0 "and all twenty remove cleanly (nothing was dirty, nothing unlanded)"

section "land: TEN agents finish and land CONCURRENTLY (the Stage D soak,"
echo    "measured through D77's own telemetry) -- every land converges inside"
echo    "the retry bound, nothing is lost, and the events are the report"

# The soak reads only its own telemetry: clear the events the boxes above
# accumulated -- which is also the success side of the clear guard.
cbox events clear --yes
expect_status 0 "events clear --yes empties the namespace"
expect_out "cleared" "and says how many refs went"
cbox events
expect_out "no telemetry events recorded" "leaving the reader empty"

# The 20-workspace rows above were fixtures of the PRIMARY's working tree
# only, never committed anywhere; drop them and fast-forward the primary
# across the work the boxes above landed, so the soak rows are committed on
# the true tip rather than diverging from it.
rm -f "$COMMITBOX/.aurora/tasks.d/W"*.tsv
cbox sync
expect_status 0 "the primary fast-forwards to the landed line first"

# Ten rows owning disjoint NON-crate files, committed to the base the
# workspaces will check out (a workspace reads the graph from its own tree).
# Non-crate is deliberate: rebasing a neighbour's landed notes file does not
# invalidate the workspace's cargo cache, so regates measure the landing
# protocol rather than ten cold rebuilds.
for i in $(seq 1 10); do
  printf 'K%02d\t-\tnotes/k%02d.md\tLand soak row %02d\n' "$i" "$i" "$i" \
    > "$COMMITBOX/.aurora/tasks.d/K$(printf '%02d' "$i").tsv"
done
cgit add -A >/dev/null 2>&1
cgit commit -qm "soak rows" >/dev/null 2>&1
cbox sync
expect_status 0 "the soak base (rows committed) reaches the board"

# Bounded per-step retries, because contention is the EXPERIMENT: concurrent
# board fetches share tracking-ref locks (the measured reason board_sync
# itself retries five times), and a land losing every race exits 1 with its
# commits intact, where re-running is the documented recovery.
soak_try() { # soak_try <attempts> <sleep-secs> <cmd...>
  local t="$1" s="$2" i
  shift 2
  for (( i = 1; i <= t; i++ )); do
    "$@" && return 0
    sleep "$s"
  done
  return 1
}

soak_agent() { # soak_agent <n>  -- the whole ritual, claim to land
  local n="$1" id nn who ws log
  nn="$(printf '%02d' "$n")"
  id="K$nn"
  who="soak$nn.20260811-000000-a$nn"
  log="$SANDBOX/soak-$id.log"
  {
    soak_try 3 0.1 cenv "$COMMITBOX/scripts/task.sh" claim "$id" "$who" || exit 1
    ws="$(cenv "$COMMITBOX/scripts/task.sh" workspace "$id" "$who" 2>&1 | head -1)"
    [[ -d "$ws" ]] || { echo "no workspace: $ws"; exit 1; }
    mkdir -p "$ws/notes"
    printf 'soak %s\n' "$id" > "$ws/notes/k$nn.md"
    soak_try 2 0.2 cenv "$ws/scripts/task.sh" "done" "$id" "$who" || exit 1
    soak_try 2 0.2 cenv "$ws/scripts/task.sh" commit "$id" "$who" -m "$id soak" || exit 1
    soak_try 6 0.2 cenv "$ws/scripts/task.sh" land "$id" "$who" || exit 1
    : > "$SANDBOX/soak-$id.ok"
  } >"$log" 2>&1
}

SOAK_BASE="$(btip)"
SOAK_T0="$(date +%s)"
SOAK_PIDS=()
for i in $(seq 1 10); do
  soak_agent "$i" &
  SOAK_PIDS+=($!)
done
for p in "${SOAK_PIDS[@]}"; do wait "$p"; done
SOAK_SECS=$(( $(date +%s) - SOAK_T0 ))

SOAK_OK=0
for i in $(seq 1 10); do
  nn="$(printf '%02d' "$i")"
  if [[ -f "$SANDBOX/soak-K$nn.ok" ]]; then
    SOAK_OK=$(( SOAK_OK + 1 ))
  else
    OUT="$(tail -25 "$SANDBOX/soak-K$nn.log" 2>/dev/null)"; STATUS=1
    fail "soak agent K$nn finished its ritual"
  fi
done
if [[ "$SOAK_OK" -eq 10 ]]; then
  pass "all ten agents finished their ritual (${SOAK_SECS}s wall for the ten)"
fi

TIP_SOAK="$(btip)"
expect_eq "$(cgit ls-tree --name-only "$TIP_SOAK" -- .aurora/done/ | grep -c '^\.aurora/done/K')" \
  10 "all ten completion markers are on the integration line"
expect_eq "$(cgit ls-tree --name-only "$TIP_SOAK" -- notes/ | grep -c '^notes/k')" \
  10 "and all ten payload files -- nothing was lost to any race"
expect_eq "$(cenv git -C "$COMMITBOX" rev-list --count "$SOAK_BASE..$TIP_SOAK")" \
  10 "history is linear: exactly ten commits, no merges, no duplicates"
SOAK_CLAIMS=0
for i in $(seq 1 10); do
  if board_has_ref "$COMMITBOX" "claims/K$(printf '%02d' "$i")"; then
    SOAK_CLAIMS=$(( SOAK_CLAIMS + 1 ))
  fi
done
expect_eq "$SOAK_CLAIMS" 0 "every claim was released at its land"

cbox events
expect_status 0 "the soak's telemetry reads back"
expect_eq "$(printf '%s\n' "$OUT" | awk '$2=="done" && $5=="green" {c++} END {print c+0}')" \
  10 "ten green gate runs"
expect_eq "$(printf '%s\n' "$OUT" | awk '$2=="land" && $5=="landed" {c++} END {print c+0}')" \
  10 "ten landed events"
expect_out "10 landed" "the summary agrees"
SOAK_REB="$(printf '%s\n' "$OUT" | awk '$2=="land" && $8 != "-" {r += $8} END {print r+0}')"
if [[ "$SOAK_REB" -ge 9 ]]; then
  pass "at least nine landers rebased (ten agents based on one tip): $SOAK_REB rebases"
else
  STATUS=0; fail "at least nine landers rebased (ten agents based on one tip): got $SOAK_REB"
fi
# The measured numbers, in the transcript where the ledger can quote them.
printf '%s\n' "$OUT" | awk '/^(done|land):/ {print "        soak  " $0}'

fi  # git available

# @chunk

# Sequential-run position (TOOL-392): one TTY-gated stderr line per chunk,
# printed as the chunk is entered. chunk_label reads THIS chunk's own first
# section header, so the name can never drift from what the chunk runs; a
# piped --jobs 1 run (the reference the parallel transcripts are compared
# against) emits none of these lines.
if selftest_progress; then echo "[selftest] chunk 14 of $CHUNK_COUNT: $(chunk_label 14) (sequential, --jobs 1)" >&2; fi

# A chunk of its own (TOOL-109): the fusion cases build their own fixture rows
# on a fresh commit box and share nothing with the soak above but the box.
if [[ "$GIT_READY" -eq 1 ]]; then

# ---------------------------------------------- the fused ritual (TOOL-76)
#
# `start` = session + claim + workspace, `finish` = commit + land + the D18
# queue block. Both are thin sequencers, so what these cases assert is exactly
# that: the steps really happen, the FIRST refusal stops the sequence with
# nothing after it performed, and every warning the split commands print is
# still printed. A fusion that quietly dropped a warning would be worse than
# the round-trips it saves.

section "start/finish (TOOL-76): the fixture rows, committed and landed so a"
echo    "workspace's own checkout can see them"

cbox sync
expect_status 0 "the primary fast-forwards to the soak's landed line first"
printf 'FT1\t-\tnotes/ft1.md\tFusion fixture: the green start and finish\n' \
  > "$COMMITBOX/.aurora/tasks.d/FT1.tsv"
printf 'FT2\t-\tnotes/ft2.md\tFusion fixture: a contested start\n' \
  > "$COMMITBOX/.aurora/tasks.d/FT2.tsv"
printf 'FT3\t-\tnotes/ft3.md\tFusion fixture: a finish stopped at the commit guard\n' \
  > "$COMMITBOX/.aurora/tasks.d/FT3.tsv"
cgit add -A >/dev/null 2>&1
cgit commit -qm "fusion fixture rows" >/dev/null 2>&1
cbox sync
expect_status 0 "and the rows reach the board, where workspaces base"

section "start: ONE call mints the session, claims, prints the brief and"
echo    "builds the workspace -- and a BARE stem is a request to MINT, so the"
echo    "board records the full id, never the stem (D37)"

cbox start FT1 corona
expect_status 0 "start with a bare stem"
expect_out_re '^SESSION corona\.[0-9]{8}-[0-9]{6}-[0-9a-f]{3}$' \
  "the minted id is printed prominently, on its own line"
expect_out "CLAIMED FT1" "the claim happened"
expect_out "Fusion fixture" "and the brief was printed, exactly as claim prints it"
expect_out "START FT1" "the closing block names the task"
expect_no_out "Next: create your workspace" \
  "without telling the reader to do the step it just did"
expect_claim "$COMMITBOX" FT1 "the claim is on the board"
expect_file "$WORKBASE/FT1/scripts/task.sh" "and the workspace is a real checkout"
FT1_WHO="$(printf '%s\n' "$OUT" | sed -n 's/^SESSION //p' | head -1)"
OUT="$(board_blob_field "$COMMITBOX" claims/FT1 owner)"; STATUS=0
expect_out_re '^corona\.[0-9]{8}-[0-9]{6}-[0-9a-f]{3}$' \
  "the OWNER recorded is the minted id, not the bare stem"
expect_file "$COMMITBOX/.aurora/session/corona" "and the mint was recorded locally too"

section "start: a CONTESTED claim loses cleanly -- claim runs first, so the"
echo    "loser leaves no workspace behind"

cbox claim FT2 keogram.20260809-000000-eee
expect_status 0 "a neighbour claims FT2 first"
cbox start FT2 corona.20260809-000000-aaa
expect_status 1 "start refuses"
expect_out "already claimed" "with claim's own message"
expect_no_out "SESSION " "a full session id is passed through, never re-minted"
expect_no_file "$WORKBASE/FT2" "and NO workspace was created"
expect_eq "$(board_blob_field "$COMMITBOX" claims/FT2 owner)" \
  "keogram.20260809-000000-eee" "the holder's claim is untouched"

section "start: every warning claim prints is still printed -- a fusion that"
echo    "swallowed one would be worse than the round-trips it saves"

cbox start FT3 corona.20260809-000000-aaa
expect_status 0 "a third start, on a stem that already holds FT1"
expect_out "already holds" "claim's duplicate-stem warning survives the fusion"
expect_out "FT1" "naming the task that stem is already on"
expect_out "another session under stem" "and so does the D74 runmate warning"
expect_file "$WORKBASE/FT3/scripts/task.sh" "the workspace is built all the same"

section "finish: the commit guard REFUSES and nothing is landed -- the"
echo    "sequence stops at its first refusal, with that step's own message"

FT3_TIP_BEFORE="$(btip)"
wbox "$WORKBASE/FT3" finish FT3 corona.20260809-000000-aaa -m "nothing here"
expect_status 1 "finish on a clean tree stops at commit"
expect_out "nothing to commit" "with commit's own words"
expect_no_out "LANDED" "and never reached the land"
expect_no_out "idea queue:" "nor the queue block, which is the step after that"
expect_eq "$(btip)" "$FT3_TIP_BEFORE" "the board did not move"
expect_claim "$COMMITBOX" FT3 "and the claim is still live"

section "finish: WITHOUT a completion marker it commits and lands work in"
echo    "progress, saying so twice -- commit's warning and land's note, both"
echo    "unchanged by the fusion"

mkdir -p "$WORKBASE/FT3/notes"
printf 'ft3 in progress\n' > "$WORKBASE/FT3/notes/ft3.md"
wbox "$WORKBASE/FT3" finish FT3 corona.20260809-000000-aaa -m "ft3 wip"
expect_status 0 "the work-in-progress finish succeeds"
expect_out "not a finishing" "commit says the marker is missing"
expect_out "no completion marker" "and land says the claim therefore stays"
expect_claim "$COMMITBOX" FT3 "which it does"
expect_out "idea queue:" "and the D18 block is printed anyway (it is owed either way)"

section "finish: the GREEN path -- commit, land, claim released, and the D18"
echo    "queue block printed where the report is being written"

mkdir -p "$WORKBASE/FT1/notes"
printf 'ft1 shipped\n' > "$WORKBASE/FT1/notes/ft1.md"
wbox "$WORKBASE/FT1" "done" FT1 "$FT1_WHO"
expect_status 0 "done runs green in the workspace first (the gate is NEVER fused)"
wbox "$WORKBASE/FT1" finish FT1 "$FT1_WHO" -m "ft1 shipped"
expect_status 0 "the finish succeeds"
expect_out "COMMITTED" "it committed"
expect_out "LANDED FT1" "it landed"
expect_out "PASTE IT IN YOUR FINAL MESSAGE" "and printed the D18 block, labelled"
expect_out "idea queue:" "with lint's own queue line inside it"
expect_no_claim "$COMMITBOX" FT1 "the claim is released at the land, as ever"
OUT="$(cgit ls-tree --name-only "$(btip)" -- notes/)"; STATUS=0
expect_out "ft1.md" "the work is on the integration line"
OUT="$(cgit ls-tree --name-only "$(btip)" -- .aurora/done/)"; STATUS=0
expect_out ".aurora/done/FT1" "with its completion marker"

section "TOOL-97: FILING and the workspace. A row filed in the primary is"
echo    "carried into the workspace the claim gets, a row filed INSIDE that"
echo    "workspace rides its finishing commit, and a row that reached neither"
echo    "tree is refused with the tree it looked in NAMED (IDEA-192, hit twice)"

# The IDEA-192 shape exactly: the documented "Add a task" path writes the row
# in the checkout the agent is standing in, and never commits it -- so a
# workspace cut at the BOARD TIP does not have it, and `done` there answered
# `unknown task` for an id on screen. Both measured incidents recovered by
# hand (TOOL-69 2026-08-11, PERF-3 2026-08-12).
mkdir -p "$COMMITBOX/PLAN.d"
printf 'FT4\t-\tnotes/ft4.md\tFiled in the primary, before its workspace existed\n' \
  > "$COMMITBOX/.aurora/tasks.d/FT4.tsv"
printf '### FT4 -- a brief filed beside its row\n' > "$COMMITBOX/PLAN.d/FT4.md"
# ...and a row that is NOBODY's business here: containment is the whole safety
# of the carry, so a general untracked sweep would be the D75 violation.
printf 'FT9\t-\tnotes/ft9.md\tAn unrelated filing that must not be dragged along\n' \
  > "$COMMITBOX/.aurora/tasks.d/FT9.tsv"

cbox start FT4 corona.20260809-000000-aaa
expect_status 0 "start on a row that exists only as an UNTRACKED file here"
expect_out "carried into the workspace" "the carry is reported, not silent"
expect_out "MOVED" "and says the untracked row was moved, not copied"
expect_file "$WORKBASE/FT4/.aurora/tasks.d/FT4.tsv" "the row is IN the workspace"
expect_file "$WORKBASE/FT4/PLAN.d/FT4.md" "with its brief beside it"
expect_no_file "$COMMITBOX/.aurora/tasks.d/FT4.tsv" \
  "and NOT left behind here, where it would block the primary's sync"
expect_no_file "$COMMITBOX/PLAN.d/FT4.md" "the brief likewise"
expect_file "$COMMITBOX/.aurora/tasks.d/FT9.tsv" \
  "an unrelated untracked row stays put -- the carry is the CLAIMED id's own"
expect_no_file "$WORKBASE/FT4/.aurora/tasks.d/FT9.tsv" "and never reaches the workspace"

wbox "$WORKBASE/FT4" show FT4
expect_status 0 "the workspace's own show finds the carried row (this exited 2)"
expect_out "a brief filed beside its row" "and prints the brief that came with it"

# The rule the skills now state, exercised: a row filed INSIDE the workspace.
printf 'FT5\t-\tnotes/ft5.md\tFiled from inside the workspace, per TOOL-97\n' \
  > "$WORKBASE/FT4/.aurora/tasks.d/FT5.tsv"
printf '### FT5 -- filed where the claim is\n' > "$WORKBASE/FT4/PLAN.d/FT5.md"
wbox "$WORKBASE/FT4" show FT5
expect_status 0 "a row filed in the workspace is visible to that workspace"
expect_out "filed where the claim is" "brief included"

section "TOOL-97: the refusal NAMES the tree -- a bare 'unknown task' for an"
echo    "id the agent can see on screen is what sent two sessions hunting"

printf 'FT6\t-\tnotes/ft6.md\tFiled in the primary AFTER the cut, so nothing carried it\n' \
  > "$COMMITBOX/.aurora/tasks.d/FT6.tsv"
wbox "$WORKBASE/FT4" show FT6
expect_status 2 "a row that reached only the primary is still unknown in the workspace"
expect_out "unknown task 'FT6'" "the id, as ever"
expect_out "looked in THIS tree" "but now the tree it looked in"
expect_out "the primary checkout" "the tree that HAS it"
expect_out "mv " "and the move that fixes it"
expect_out "MOVE, not copy" "spelling out why a copy is the wrong recovery"
cbox show FT6
expect_status 0 "and from the primary the same row is perfectly findable"

section "TOOL-97: the finishing commit carries what was filed in this tree,"
echo    "and WARNS about coordination files stranded in the primary"

mkdir -p "$WORKBASE/FT4/notes"
printf 'ft4 shipped\n' > "$WORKBASE/FT4/notes/ft4.md"
wbox "$WORKBASE/FT4" "done" FT4 corona.20260809-000000-aaa
expect_status 0 "done runs green for a row that was never committed anywhere"
expect_out "DONE FT4" "and completes"

wbox "$WORKBASE/FT4" commit FT4 corona.20260809-000000-aaa -m "ft4 shipped"
expect_status 0 "the finishing commit succeeds -- the stranding is a WARNING"
expect_out "UNCOMMITTED coordination files" "which it prints"
expect_out ".aurora/tasks.d/FT9.tsv" "naming the stranded row"
expect_out ".aurora/tasks.d/FT6.tsv" "and the other one"
OUT="$(cenv git -C "$WORKBASE/FT4" show --name-only --format= HEAD)"; STATUS=0
expect_out ".aurora/tasks.d/FT5.tsv" "the row filed INSIDE the workspace rides the commit"
expect_out "PLAN.d/FT5.md" "with its brief"
expect_out ".aurora/tasks.d/FT4.tsv" "as does the carried row itself"
expect_out ".aurora/done/FT4" "beside the completion marker"

wbox "$WORKBASE/FT4" land FT4 corona.20260809-000000-aaa
expect_status 0 "and it lands"
OUT="$(cgit ls-tree --name-only "$(btip)" -- .aurora/tasks.d/)"; STATUS=0
expect_out ".aurora/tasks.d/FT5.tsv" "so the filed row is on the integration line"
expect_no_claim "$COMMITBOX" FT4 "with the claim released at the land, as ever"

rm -f "$COMMITBOX/.aurora/tasks.d/FT6.tsv" "$COMMITBOX/.aurora/tasks.d/FT9.tsv"

# Leave nothing claimed or half-landed behind: FT2 was never worked, FT3
# holds work in progress by design.
cbox release FT2 keogram.20260809-000000-eee >/dev/null 2>&1 || true
cbox release FT3 corona.20260809-000000-aaa >/dev/null 2>&1 || true

section "progress indication (TOOL-392): the TTY gate -- a PIPED run emits"
echo    "none of the new lines (the property the whole row exists under),"
echo    "and AURORA_PROGRESS=1 is the seam that forces them"

# The hard rule first, because everything else in the row depends on it and
# this suite is what makes it stick: every capture this file makes (run,
# cbox, wbox -- ~100 of them) is a pipe, so one leaked progress byte anywhere
# upstream reddens a case that never asked about progress. The pin has two
# halves, both cheap:
#
#   1. THE GATE ITSELF, exercised as a function. Sourcing task.sh would run
#      its dispatch (`status` on the real board -- measured, a genuinely bad
#      side effect), so the gate is asserted at its one real entry point
#      instead: the done leg below, piped and forced, through the suite's
#      own `run` capture.
#   2. THE WHOLE SUITE, already piped: THIS run's combined capture is the
#      byte-identity fixture. A single [selftest]/[aurora] byte reaching it
#      would turn one of the ~1,400 expect_ greps in this file red without
#      any dedicated case -- including the grep immediately below, which
#      searches the capture of the piped green done for exactly those
#      prefixes and finds zero.

# task.sh's cargo binary counter: a green forced-on `done` on the fixture
# crate prints it to stderr and nothing to stdout.
reset_state
write_crate green
"$TASK" claim A corona >/dev/null 2>&1
AURORA_PROGRESS=1 "$TASK" "done" A corona >"$SANDBOX/pdone.out" 2>"$SANDBOX/pdone.err"
expect_status 0 "a forced-on done runs green"
DONE_PROGS="$(grep -c '^\[aurora\] cargo tests:' "$SANDBOX/pdone.err" || true)"
if [[ "$DONE_PROGS" -ge 1 ]]; then
  pass "the cargo binary counter printed to stderr ($DONE_PROGS line(s))"
else
  fail "the cargo binary counter printed to stderr (none found)"
fi
expect_eq "$(grep -c '^\[aurora\]' "$SANDBOX/pdone.out")" "0"   "and nothing of it on stdout, where 'DONE A' and the totals live"

# The piped half of the same leg: the identical green done WITHOUT the
# override (this capture is a pipe) emits no counter at all.
#
# `AURORA_PROGRESS=auto` is passed EXPLICITLY rather than left to the ambient
# environment, and that is the difference between pinning the gate and pinning
# whoever launched the suite (TOOL-393). `auto` is the default branch —
# `selftest_progress`/task.sh's gate fall through to `[[ -t 2 ]]` for any value
# outside their two lists — so this asserts exactly the auto path. Measured
# 2026-08-17: a full run under `AURORA_PROGRESS=1`, which AGENTS.md now
# recommends for any backgrounded run you intend to poll, inherited the 1 into
# these three subjects and reddened all three, because "a piped run emits
# nothing" is false when the caller has forced it on. The property under test
# is the TTY gate, so the subject's own setting belongs to the case.
reset_state
"$TASK" claim A corona >/dev/null 2>&1
AURORA_PROGRESS=auto run "done" A corona
expect_status 0 "the piped green done also completes"
expect_eq "$(printf '%s\n' "$OUT" | grep -c '^\[aurora\]')" "0"   "and emits not one [aurora] progress byte into the piped capture"
reset_state

# The cargo-test pass-through entry point (what test:core:quiet now calls):
# piped, its byte stream IS cargo's. Two runs differ in their volatile lines
# (timings, durations, target-dir hashes), so the comparison filters exactly
# those -- everything else must be identical, byte for byte.
(
  cd "$SANDBOX/crate" || exit 1
  # The subject's own gate setting, explicit for the reason above: byte
  # identity against bare cargo is a claim about the AUTO path, and an
  # ambient AURORA_PROGRESS=1 would put counter lines in one stream and not
  # the other, failing a comparison that never asked about forcing.
  AURORA_PROGRESS=auto
  export AURORA_PROGRESS
  cargo test --manifest-path Cargo.toml 2>&1 \
    | grep -vE '^\s*(Finished|Running|Doc-tests)|finished in|/debug/deps/' \
      >"$SANDBOX/direct.out" || true
  "$TASK" cargo-test -- --manifest-path Cargo.toml 2>&1 \
    | grep -vE '^\s*(Finished|Running|Doc-tests)|finished in|/debug/deps/' \
      >"$SANDBOX/via.out" || true
)
if diff -q "$SANDBOX/direct.out" "$SANDBOX/via.out" >/dev/null; then
  pass "piped cargo-test is byte-identical to cargo itself (volatile timing lines filtered)"
else
  fail "piped cargo-test is byte-identical to cargo itself (volatile timing lines filtered)"
fi
OUT="$(cat "$SANDBOX/via.out")"; STATUS=0
expect_out "running 1 test" "and the stream really is the cargo run (the result lines were filtered above as volatile)"
expect_eq "$(grep -c '^\[aurora\]' "$SANDBOX/via.out")" "0" \
  "and a piped cargo-test adds nothing -- the counter is TTY-only"

# The selftest-side machinery, unit-tested against its OWN manifest instead
# of a 75s nested run: chunk_label names each chunk's own first section, and
# the event printer produces the k/N shapes the user reads.
LBL1="$(chunk_label 1)"
expect_eq "$LBL1" "the prelude-expect_ guard fails RED on a planted call (TOOL-258)"   "chunk_label reads the suite's OWN manifest (chunk 1's first section header)"
LBL2="$(chunk_label 2)"
case "$LBL2" in
  "mine / release / done accept a claim made by ANOTHER SESSION"*)
    pass "chunk 2's label tracks its own first section ($LBL2)" ;;
  *) fail "chunk 2's label tracks its own first section (got: $LBL2)" ;;
esac
expect_eq "$(chunk_label "$CHUNK_COUNT" | wc -l | tr -d ' ')" "1"   "and every label is one line (a two-line section header yields its first line)"

PROG_FIX="$SANDBOX/prog-events"
: > "$PROG_FIX"
{
  echo "start 3"
  echo "done 3"
  echo "start 7"
} >> "$PROG_FIX"
AURORA_PROGRESS=1 selftest_progress_print_event start 3 "$PROG_FIX" 2>"$SANDBOX/ev1.err"
OUT="$(cat "$SANDBOX/ev1.err")"; STATUS=0
expect_out_re "^\[selftest\] chunk 3 of $CHUNK_COUNT started: "   "a start event prints the chunk's number against the manifest count"
AURORA_PROGRESS=1 selftest_progress_print_event "done" 3 "$PROG_FIX" 2>"$SANDBOX/ev2.err"
OUT="$(cat "$SANDBOX/ev2.err")"; STATUS=0
expect_out "chunk 3 of $CHUNK_COUNT finished" "a done event names the finished chunk"
expect_out "finished 1 of $CHUNK_COUNT"   "with the snapshot counting only the events the file holds (1 done, 2 started)"
expect_out "running: 7" "and which chunk is still in flight"

# The sequential path's per-chunk lines exist at every marker -- count the
# emission points in THIS file against the manifest's own marker count, so a
# future chunk split that forgets one is red here, not silent in a terminal.
MARKERS="$(grep -c '^# @chunk$' "$SELF")"
# Chunk 1's emission site is the multi-line guard at @body-start; chunks
# 2..N are the one-liners after each marker. Both counts are asserted rather
# than one sum, so a deleted entry point and a deleted marker snippet fail
# apart.
EMIT_MARKED="$(grep -c '^if selftest_progress; then echo "\[selftest\] chunk' "$SELF")"
expect_eq "$EMIT_MARKED" "$MARKERS" \
  "one sequential emission point after every @chunk marker"
EMIT_BODY="$(awk '/^if selftest_progress; then$/ { if (getline nxt && nxt ~ /chunk 1 of/) c++ } END { print c+0 }' "$SELF")"
expect_eq "$EMIT_BODY" "1" "plus the chunk-1 entry point at @body-start"

# And the two runs the outer harness already pays for assert the rest by
# construction: THIS run's capture is piped and its ~1,400 greps stayed
# green, which is the byte-identity property measured where it matters.

section "selftest: a red check names the CHUNK it lives in (TOOL-393)"
echo    "so a red full-suite log yields the next command without reading"
echo    "the chunk-boundary machinery"

# The forced reds run in SUBSHELLS, which is the whole trick: `fail` increments
# CHECKS and FAILURES, and a counted red here would make the suite report itself
# broken. A subshell's assignments die with it, so each transcript is captured
# while this run's counters never move.
#
# All four are captured BEFORE any assertion, and the counters are snapshotted
# on both sides of the capture block: an `expect_*` in between would increment
# CHECKS itself and the untouched-counters assertion would be comparing against
# its own bookkeeping.
LOC_BEFORE_C="$CHECKS"
LOC_BEFORE_F="$FAILURES"

# (1) A WORKER knows its own number from the environment: no derivation at all.
LOC_W="$(
  SELFTEST_CHUNK=7
  CURRENT_SECTION="a scratch chapter that is not in the file"
  OUT="the captured output"
  STATUS=9
  fail "a forced red, worker mode"
)"

# (2) A SEQUENTIAL run has no SELFTEST_CHUNK, so the number is DERIVED from the
# section anchor. Asserted as a round trip through the manifest -- take chunk 2's
# own first heading, hand it back as the current section, and require the
# derivation to answer 2. The label is passed in a VARIABLE, never written here
# as a `section "..."` literal: `chunk_holding` scans this file, and a literal
# copy in this chapter would be found first and resolve to the wrong chunk.
SEQ_N=2
SEQ_LABEL="$(chunk_label "$SEQ_N")"
LOC_S="$(
  unset SELFTEST_CHUNK
  CURRENT_SECTION="$SEQ_LABEL"
  OUT=""
  STATUS=1
  fail "a forced red, sequential mode"
)"

# (3) An unresolvable anchor degrades to the section alone -- it never guesses a
# number, and never dies in place of the failure it was called to report.
LOC_U="$(
  unset SELFTEST_CHUNK
  CURRENT_SECTION="a heading that appears in no chunk of this file"
  OUT=""
  STATUS=1
  fail "a forced red, unresolvable anchor"
)"

# (4) Above the manifest -- the prelude, where the sandbox-rewrite pair asserts
# before CHUNK_BOUNDS exists -- the locator is SILENT. `set -u` plus an unbuilt
# array is how a locator turns a red check into a dead shell.
LOC_P="$(
  unset SELFTEST_CHUNK
  CHUNK_MANIFEST_READY=0
  CURRENT_SECTION=""
  OUT=""
  STATUS=1
  fail "a forced red, above the manifest"
)"

LOC_AFTER_C="$CHECKS"
LOC_AFTER_F="$FAILURES"

OUT="$LOC_W"; STATUS=0
expect_out "FAIL  a forced red, worker mode" \
  "the FAIL line itself is unchanged (every existing grep for it still matches)"
expect_out "chunk 7 of $CHUNK_COUNT" \
  "and a locator line under it names the chunk, against the manifest count"
expect_out 'section "a scratch chapter that is not in the file"' \
  "and the section the check sits under"
expect_out "---- last output (exit 9) ----" \
  "with the output dump still following, in its old shape"

OUT="$LOC_S"; STATUS=0
expect_out "chunk $SEQ_N of $CHUNK_COUNT" \
  "a sequential red derives its chunk from the section anchor ($SEQ_LABEL)"

OUT="$LOC_U"; STATUS=0
expect_out "(chunk not resolved from the anchor)" \
  "an unresolvable anchor says so instead of naming a wrong chunk"
expect_no_out_re "chunk [0-9]+ of " \
  "and prints no chunk number at all there"

OUT="$LOC_P"; STATUS=0
expect_out "FAIL  a forced red, above the manifest" "a prelude red still reports"
expect_no_out "chunk" "and adds no locator line it cannot compute"

expect_eq "$LOC_AFTER_C" "$LOC_BEFORE_C" \
  "and four forced reds moved this run's check count by nothing"
expect_eq "$LOC_AFTER_F" "$LOC_BEFORE_F" \
  "nor its failure count -- the green suite is untouched"

# The tail's own two lines, pinned on synthetic chunk numbers rather than by
# forcing a chunk red: the summary names each chunk WITH its label, and the
# recipe is a single command naming one chunk.
OUT="$(chunk_fail_summary 2 "$CHUNK_COUNT")"; STATUS=0
expect_out "2 ($SEQ_LABEL)" "the failing-chunk summary names each red chunk with its label"
expect_out "$CHUNK_COUNT ($(chunk_label "$CHUNK_COUNT"))" "for every number it is given"
OUT="$(chunk_fail_summary 0)"; STATUS=0
expect_eq "$OUT" "" "and an unresolved 0 contributes no entry"
OUT="$(chunk_rerun_hint 5)"; STATUS=0
expect_out "SELFTEST_CHUNK=5 SELFTEST_COUNTS=" \
  "the re-run hint is the command an agent should type next"
expect_eq "$(printf '%s\n' "$OUT" | grep -cE 'SELFTEST_CHUNK=')" "1" \
  "naming exactly one chunk, because a recipe with two is not a command"

section "commit: outside a git repository it refuses instead of reporting a"
echo    "success nobody can find"

if git -C "$SANDBOX" rev-parse --git-dir >/dev/null 2>&1; then
  skip "the main sandbox is inside a git repository on this machine"
else
  run commit A corona.20260809-000000-aaa -m "x"
  expect_status 1 "commit where there is no repository"
  expect_out "not a git repository" "and says why"
fi

fi  # git available

# @summary

# ------------------------------------------------------------------ report

printf '\n%s\n' "-----------------------------------------------------------"
if [[ "$FAILURES" -eq 0 ]]; then
  printf 'task.sh selftest: %d checks passed, %d skipped\n' "$CHECKS" "$SKIPPED"
  exit 0
fi
printf 'task.sh selftest: %d of %d checks FAILED (%d skipped)\n' \
  "$FAILURES" "$CHECKS" "$SKIPPED"
# The sequential run knows its red chunks from the locators `fail` recorded as
# it went (TOOL-393), so `--jobs 1` ends with the same two lines the dispatcher
# prints -- the two runs must agree, and that includes how they report.
if [[ -n "$FAILED_CHUNKS" ]]; then
  # shellcheck disable=SC2086  # deliberate word split: one argument per chunk
  printf 'failing chunk(s): %s\n' "$(chunk_fail_summary $FAILED_CHUNKS)"
  chunk_rerun_hint "$(printf '%s' "$FAILED_CHUNKS" | awk '{ print $1 }')"
fi
exit 1
