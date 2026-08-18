#!/usr/bin/env bash
#
# Aurora task coordination for parallel agents. Run with no arguments for the
# board, or an unknown subcommand for usage (see usage() below -- the help text
# lives in a heredoc, NOT in this comment, so it cannot drift out of sync).
#
# Deriving state from named single-writer paths rather than a status column in
# a shared file is deliberate: two agents claiming different tasks touch
# different paths, so there is nothing to merge and no column to drift out of
# sync. Since D73 (Stage C of MIGRATION.md) the LIVE coordination state --
# claims, minted ids, session records -- lives in the ref database of a git
# remote called `board` (refs/aurora/*), because a ref create is the same
# atomic compare-and-swap a `mkdir` was, and it stays atomic when the agents
# are in different worktrees or on different machines, where a gitignored
# directory silently stops being shared at all. Completion markers stay files
# in-tree: they are project history and merge cleanly.

# Exit-code hazard (TOOL-1). A bash function returns the status of its LAST
# command, so ending a cmd_* function with `[[ cond ]] && echo ...` makes the
# exit code mean the opposite of what a caller expects: non-zero on the normal
# path, zero only in the edge case. `set -e` then aborts at the *call site* in
# the case statement below, not at the conditional itself. This shipped in both
# `done` and `mine`, where it made a successful run report failure.
#
# Two defences, deliberately redundant:
#   1. Terminal conditionals are written as `if ... fi`, which yields 0 when the
#      condition is false.
#   2. Every cmd_* function ends with an explicit `return 0`, so appending a
#      trailing conditional later cannot reintroduce the bug.
#
# Exit codes are part of this script's contract: 0 = success, 2 = usage error,
# 3 = `next` found nothing available (meaningful -- do not flatten it to 0),
# 4 = `done` refused a failure that is provably NOT the finishing row's
# (TOOL-47 -- distinct from 1 so a wrapper can loop on it without parsing prose).
#
# Target is bash 3.2 (the macOS system bash this shebang resolves to), so no
# bash-4 idioms.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# The task graph, one row per file (D69, Stage A2/A3 of MIGRATION.md):
# .aurora/tasks.d/<id>.tsv holds exactly the row whose first field is <id>.
# One row per file is what makes two sessions' filings path-disjoint -- nothing
# rewrites a shared list, so nothing is dropped by a stale whole-file write and
# nothing conflicts under merge. The whole-file .aurora/tasks.tsv is history.
TASKS_D="$ROOT/.aurora/tasks.d"
DONE="$ROOT/.aurora/done"
# The board remote (D63/D73): live claims, minted ids and session records are
# refs under refs/aurora/* on the git remote named `board` -- on one machine a
# bare repository at ../aurora.git beside the clone, on many machines a real
# remote. Everything below talks to it through `git push`/`fetch`/`ls-remote`
# ONLY, never through a filesystem path, which is what makes the two
# topologies one protocol. `task.sh board init` bootstraps it.
BOARD_REMOTE="board"
BOARD_DEFAULT_PATH="$ROOT/../aurora.git"
# The tracking namespace one fetch per invocation refreshes. A READ BUFFER,
# never authoritative: every command re-fetches before reading, and a fetch
# failure is a refusal, not a fall-back to whatever is cached here -- reading
# stale local refs and calling them the board is exactly the split-brain
# Stage C exists to remove.
BOARD_TRACK="refs/aurora-board"
# Claims older than this many seconds get a STALE? marker in `status` and
# `claims` output. Advisory: the documented takeover (release, then re-claim)
# is unchanged, and 24h is over double the longest claim ever measured here.
STALE_AFTER_SECS=86400
# Pre-D73 scratch directories, read ONLY by `board init` when it migrates
# their contents onto the board, and deleted by it afterwards.
LEGACY_CLAIMS="$ROOT/.aurora/claims"
LEGACY_IDS="$ROOT/.aurora/ids"
# Read-only inputs to `lint` (TOOL-8). IDEAS_D is the queue the task graph is
# fed from, fragmented like the graph itself (D69); PLAN is read for its
# decision log alone, so a `settled` idea can be checked against the D<n> it
# cites. ARCH is the frozen 2026-08-08 queue (D42), read for its IDS alone so
# the gapless check spans the freeze. None is ever written here -- a lint that
# repairs its own input destroys the evidence.
IDEAS_D="$ROOT/.aurora/ideas.d"
ARCH="$ROOT/.aurora/ideas-archive.tsv"
PLAN="$ROOT/PLAN.md"
# The per-task briefs, one file per id since D71 (Stage A4 of MIGRATION.md):
# PLAN.d/<id>.md holds the design notes PLAN.md used to hold as `### <id>`
# sections, so two sessions writing two briefs touch two files. PLAN.md keeps
# the decision log and the narrative whole; briefs for a handful of pre-D71
# done rows remain as `####` subsections there (Wave 2.5), which is why the
# PLAN.md scans below still run beside the fragment lookups.
PLAN_D="$ROOT/PLAN.d"
# The lint waivers, in ONE file since D69: `# lint-waive:` lines used to live
# as comments inside the two TSVs, and a fragment directory has no shared
# header to hold them -- `overlap` waivers name TWO rows and `idea-gap`
# waivers name a row that never existed, so neither can live in a row's own
# file. Rare-append, like the decision log; the syntax is unchanged.
WAIVERS="$ROOT/.aurora/waivers"
# The user's ordering override (D70): task ids, one per line, promoted to the
# top of the not-done block in this file's order. Read by ordered_rows and
# checked by `lint`; agents do not write it unless the user orders a pin.
PINS="$ROOT/.aurora/pins"
# Where `session` records the id it minted, so `claim` can be handed a real one
# in a harness where an exported AURORA_AGENT does not survive to the next
# command (TOOL-28, D53). One file per STEM, written whole, never appended to.
# Created on demand by record_session rather than here: `status` and `next` are
# read-only and must stay that way.
SESSIONS="$ROOT/.aurora/session"
# The session log, one COMMITTED file per session (D68): SESSIONS.md is frozen
# history, and a write-up that used to prepend there is now a fragment whose
# filename carries its own session id -- which is what lets `commit` stage
# yours and leave a neighbour's. Created on demand by cmd_log, same reason.
SESSIONS_D="$ROOT/SESSIONS.d"

mkdir -p "$DONE"

# Usage text. A heredoc rather than a comment block printed by line number:
# `sed -n '2,25p'` used to do this job and broke the moment TOOL-1 added a
# comment above line 25, bleeding four lines of unrelated text into the help
# output. Never couple output to source line numbers.
usage() {
  cat <<'EOF'
Aurora task coordination for parallel agents.

Task graph:  .aurora/tasks.d/<id>.tsv   (ONE row per file -- ids, deps, file
             ownership; filing a row is creating its file, D69)
Idea queue:  .aurora/ideas.d/IDEA-<n>.tsv   (same shape, D69)
Board order: DERIVED (D70): pins first (.aurora/pins, the user's override),
             then not-done rows by how much each unblocks (transitive
             not-done dependents desc, derived wave asc, id natural asc),
             done last. Waves are DERIVED, never stored (TOOL-340).
Waivers:     .aurora/waivers   (`# lint-waive:` lines, same syntax as ever)
Claims:      refs/aurora/claims/<id> on the `board` remote (D73) -- a ref
             create is atomic exactly as mkdir was, and stays atomic across
             worktrees and machines. `task.sh board init` bootstraps the
             remote (a bare ../aurora.git on one machine, D63). An
             unreachable board is a REFUSAL: no command falls back to local
             state and calls it the board.
Completions: .aurora/done/<id>   (a FILE, still in-tree: it is history)
Agent id:    <stem>.<session tag>, e.g. corona.20260807-124512-1f3
             Ownership keys on the STEM, so a claim survives a new session.
             The suffix is optional for a vocabulary name, and ANY other
             stem is legal once `session` has minted it (D53) -- the six
             names are a convenience, not a closed set.
             `claim` REFUSES an owner that is neither (D53) -- there is no
             whoami fallback, because it recorded owners naming nobody.
             `done` and `release` only WARN on a stem mismatch (TOOL-40):
             taking over a stale claim is the documented recovery, and it
             is performed by definition by an agent that does not own it.
Session ids: .aurora/session/<stem> (local identity, written by `session`,
             read by `claim`/`done`/`release` when AURORA_AGENT did not
             survive to the next command) -- and refs/aurora/sessions/<id>
             on the board (D74), so a session is visible to agents that do
             not share this working tree. `mine` lists today's, claimless
             ones included, and `claim` warns when one shares your stem
             (TOOL-65): a session holding no claim is invisible to every
             guard that keys on claims, which is how two agents once ran
             one stem for a whole session.
Minted ids:  refs/aurora/ids/<id> on the board, allocated by `mint` as a
             ref-CAS create (D67: sequential ids survive multi-machine).
             Read back as the floor of the next mint and by `lint`, which
             lists today's unfiled reservations in its queue block and
             reports abandoned ones. A reservation that will never be filed
             is recorded burned at refs/aurora/burns/<id> by `mint burn`
             (TOOL-80) -- a record beside the reservation, never an edit of
             it: lint then says burned instead of finding, on the day it
             happens, and the number is still never reused. A DECISION
             reservation (refs/aurora/ids/D<n>) is never reissued at all,
             landed or not (TOOL-126): its filing is a PLAN.md row a later
             session writes, so the ref is the only record between mint and
             land -- `mint decision` walks past a landed-but-reserved
             number, while a queue id whose row already landed may be
             retaken (its row discharged the reservation with the filer).
Session log: SESSIONS.d/<utc>-<session id>.md -- ONE file per session (D68),
             minted by `log path`, rendered newest-first by `log`.
             SESSIONS.md is frozen history and takes no new entries.

Workspaces:  ../aurora-work/<id> -- each session works in its OWN worktree
             (D75), detached at the integration line's board tip: private
             tree, private index, private build cache. `done` -> `commit`
             (whole tree) -> `land` (fast-forward push; rebase-and-regate on
             a lost race). A rebase that CONFLICTS stops in the workspace
             for you to resolve, and `land --continue` finishes it --
             `--abort` undoes it (TOOL-67); no `git rebase` is ever typed
             by an agent, which is denied to it anyway (D58). The
             conflicts worth having are narrowed by .gitattributes:
             PLAN.d/*.md and SESSIONS.d/*.md merge=union, because two
             sessions appending distinct blocks is the normal case there.
             The primary checkout is the user's; `sync`
             fast-forwards it to the landed line and SWEEPS landed, clean,
             claim-free workspaces (TOOL-66) -- each holds ~1GB of build
             cache, so reclamation is the default, not a chore.
Fused ends:  `start <id> <who>` = session + claim + workspace; `finish <id>
             <who> -m "..."` = commit + land + the D18 queue block (TOOL-76).
             Thin sequencers over the commands below, whose refusals and exit
             codes they keep exactly; the split forms stay for every step
             that is not a whole opening or close. `done` is never fused --
             its value is the fix-and-re-run loop -- and neither is
             `land --continue`, which is a conversation with your editor.

Usage:
  scripts/task.sh session [stem]            # mint this session's AURORA_AGENT
  scripts/task.sh mint <task|idea> [who]    # allocate the next TOOL-<n> / IDEA-<n>
  scripts/task.sh mint burn <id> <who> -- <why>  # an id that will never be filed (TOOL-80)
  scripts/task.sh file <task|idea> <who> --deps <csv|-> --files <csv|-> -- <title>
                                            # mint+write row/brief+lint in ONE call (TOOL-98)
  scripts/task.sh status                    # the board, done rows collapsed to a count
  scripts/task.sh status --full             # ...every done row listed too (TOOL-73)
  scripts/task.sh next                      # tasks claimable right now
  scripts/task.sh next --full               # ...and on an idle board, the full table
  scripts/task.sh roadmap                   # the graph dataset the show-roadmap skill
                                            # renders (TOOL-386): counts, pins, critical
                                            # path, per-row unblock closures -- read-only
  scripts/task.sh start <id> <who>          # session+claim+workspace in ONE call (TOOL-76)
  scripts/task.sh claim <id> [who]          # atomically claim a task
  scripts/task.sh workspace <id> [who]      # create/attach the task's worktree (D75)
  scripts/task.sh workspace list            # every workspace and its state
  scripts/task.sh workspace remove <id>     # retire a landed, clean, unclaimed workspace
  scripts/task.sh workspace sweep           # retire ALL such workspaces at once (TOOL-66)
  scripts/task.sh done <id> [who]           # verify (D23-scoped legs) then complete
  scripts/task.sh done <id> --wait [secs]   # re-verify while the break is outside your claim
  scripts/task.sh done <id> --force <why>   # complete despite failing verify
  scripts/task.sh release <id> [who]        # abandon a claim
  scripts/task.sh finish <id> [who] -m "..." # commit+land+queue block in ONE call (TOOL-76)
  scripts/task.sh commit <id> [who] -m "..." # the finishing commit (whole tree, D75)
  scripts/task.sh land <id> [who]           # publish to the integration line (D75)
  scripts/task.sh land <id> --continue      # a conflicted land, resolved in place (TOOL-67)
  scripts/task.sh land <id> --abort         # ...or undone; nothing lands
  scripts/task.sh sync                      # fast-forward the primary to the line
  scripts/task.sh log [n]                   # render the session log, newest first (D68)
  scripts/task.sh log path [who]            # mint the path for THIS session's entry
  scripts/task.sh stats <ses_id> [who]      # cut THIS session's telemetry row (D76;
                                            # ses_id from the session_info tool)
  scripts/task.sh stats --backfill|--report # regenerate/summarize .aurora/stats.d/
  scripts/task.sh report                    # attention/wall report over stats.d (TOOL-163)
  scripts/task.sh show <id>                 # deps, files, title, state
  scripts/task.sh test-total <logfile>      # the ONE parser's total for a saved
                                            # cargo test log (TOOL-385; done's
                                            # own sentence, reachable mid-session)
  scripts/task.sh cargo-test -- <args>      # cargo test with the TTY-gated
                                            # binary counter (TOOL-392); piped,
                                            # indistinguishable from cargo
  scripts/task.sh mine [who]                # claims held + today's sessions (D74)
  scripts/task.sh claims                    # every live claim on the board
  scripts/task.sh events [done|land]        # gate/land telemetry rows + summary (D77)
  scripts/task.sh events clear --yes        # wipe the telemetry namespace
  scripts/task.sh board init [path]         # bootstrap the board remote (D63/D73)
  scripts/task.sh lint                      # check the task graph and idea queue
  scripts/task.sh lint --waivers            # ...and name every waiver in force
  scripts/task.sh selftest [path/to/task.sh] # run scripts/task_selftest.sh

Exit codes:
  0  success
  1  refused (verification failed, task blocked, claim lost, lint findings)
  2  usage error
  3  `next` found nothing available
  4  `done` refused, but the break is NOT yours: every file named by the
     failing leg belongs to another LIVE claim. Wait it out with --wait, or
     loop on this code. Never --force it -- that marker means an overridden
     red gate, not bad timing (TOOL-47). PRIMARY/shared tree only: in a
     workspace no neighbour's edit is in your tree, so every red is yours
     to read and --wait is refused (D75).
  5  `done` refused red in NOBODY'S files: every file the failing leg names
     is outside your claim AND outside every live claim, so it is either a
     neighbour's in-flight tree or your own cross-file break -- read the
     log. --wait covers the first; --force covers neither (TOOL-63).
     Primary/shared tree only, like exit 4.
EOF
  return 0
}

[[ -d "$TASKS_D" ]] || { echo "error: $TASKS_D not found" >&2; exit 1; }

# ---------------------------------------------------------------- graph access

# The fragment files, one path per line. An unquoted glob so an empty
# directory yields nothing rather than a literal pattern; *.tsv only, so the
# directory's README is never parsed as a row.
task_fragments() {
  local f
  for f in "$TASKS_D"/*.tsv; do
    [[ -e "$f" ]] || continue
    printf '%s\n' "$f"
  done
  return 0
}

idea_fragments() {
  local f
  for f in "$IDEAS_D"/*.tsv; do
    [[ -e "$f" ]] || continue
    printf '%s\n' "$f"
  done
  return 0
}

# The brief fragments (D71), one path per line, lexicographic -- briefs have
# no order semantics, the id in the filename is the whole key. *.md minus the
# README, for task_fragments' reason: the README is documentation, and reading
# it as a brief would attribute its prose to a task named "README".
plan_fragments() {
  local f
  for f in "$PLAN_D"/*.md; do
    [[ -e "$f" ]] || continue
    case "$f" in */README.md) continue ;; esac
    printf '%s\n' "$f"
  done
  return 0
}

# The idea fragments in NUMERIC id order -- the only order the queue has left
# (D69): filing order. The glob's lexicographic order would put IDEA-141
# before IDEA-44, so `lint`'s oldest-open row and the decide listing would
# both report the wrong end of the queue.
idea_fragments_sorted() {
  idea_fragments | awk -F'/' '
    {
      num = $NF
      sub(/^IDEA-/, "", num)
      sub(/\.tsv$/, "", num)
      if (num ~ /^[0-9]+$/) printf "%012d\t%s\n", num, $0
      else printf "999999999999\t%s\n", $0
    }
  ' | LC_ALL=C sort -t'	' -k1,1 | cut -f2-
  return 0
}

# Emit "id<TAB>deps<TAB>files<TAB>title" for every real row, in the
# DERIVED board order (D70) -- see ordered_rows below. Cached per process:
# `status` asks for the board once per row indirectly (state_of -> unmet_deps
# -> deps_of), and the ordering pass reads every fragment plus the done
# markers, so recomputing it per lookup would turn one command into hundreds
# of directory scans. Claims and done markers written by THIS process after
# the first call do not reorder the already-emitted board, which is the same
# one-command snapshot the whole-file read used to give.
#
# ordered_rows' emission leads with ONE `# graph: <nid> ...` comment line
# (TOOL-400, the closure input size) -- metadata, not a row, so rows() strips
# it here and graph_header() below surfaces it to the one caller that prints
# it. Keeping the strip in ONE place is what keeps every `< <(rows)` consumer
# blind to the line without each growing its own skip.
ROWS_CACHE=""
rows() {
  if [[ -z "$ROWS_CACHE" ]]; then
    ROWS_CACHE="$(ordered_rows)"
  fi
  if [[ -n "$ROWS_CACHE" ]]; then printf '%s\n' "$ROWS_CACHE" | grep -v '^#'; fi
  return 0
}

# The `# graph: <nid> rows (<live> live, <done> done)` header ordered_rows
# computed, with the comment prefix already removed -- or nothing when the
# board is empty (nid 0 prints nothing: there is no closure to size).
graph_header() {
  if [[ -z "$ROWS_CACHE" ]]; then
    ROWS_CACHE="$(ordered_rows)"
  fi
  printf '%s\n' "$ROWS_CACHE" | sed -n 's/^# //p'
  return 0
}

# Row lookup by id: the FILENAME is the key (D69), so no id ever compares
# against another and the strnum trap field() used to document -- awk reading
# `3.1 == 3.10` as one number, measured serving `3.1`'s files to `3.10`'s
# claim in 2026-08-09 -- cannot arise here at all. The lint's own id
# comparisons still carry the `""` concatenations; keep them there.
#
# The shape guard is not decoration: `field "$1"` is handed user input by
# `show`/`claim`, and a slash would read outside the fragment directory.
# NR==1 keeps a malformed multi-row fragment from answering twice; `lint`
# reports that fragment rather than this lookup guessing.
frag_path() { # frag_path <id> -> path, or exit 1 on a shape no id has
  local id="${1:-}"
  case "$id" in
    ''|*/*|.*) return 1 ;;
  esac
  printf '%s\n' "$TASKS_D/$id.tsv"
  return 0
}

field() { # field <id> <n>
  local f
  f="$(frag_path "$1")" || return 1
  [[ -f "$f" ]] || return 1
  awk -F'\t' -v n="$2" 'NR == 1 { print $n }' "$f"
}

exists() {
  local f
  f="$(frag_path "$1")" || return 1
  [[ -f "$f" ]]
}

# ------------------------------------------- a row is in ONE tree (TOOL-97)
#
# Since D75 there are several working trees -- the primary checkout and one
# workspace per live claim -- and a row FILE is ordinary tree content, so an
# uncommitted row exists only in the tree it was typed in. A workspace is cut
# at the board tip, so a row filed in the primary after that cut is not in the
# workspace at all, and every `exists` check there answers no for an id the
# agent can see on screen. Measured twice: TOOL-69 on 2026-08-11 (IDEA-192)
# and PERF-3 on 2026-08-12, both of which spent the session hunting a bare
# "unknown task" whose real cause was which tree they were standing in.
#
# The rule this pair enforces, in prose because TOOL-98 inherits it: ROWS ARE
# WRITTEN IN THE TREE THAT HOLDS THE CLAIM. The refusal below says which tree
# it looked in; `carry_claim_files` (in the workspaces section) moves the
# claimed id's own row and brief into the workspace at cut time so the ordinary
# path never reaches this message at all.

# Which OTHER tree holds a row for this id, as "<label><TAB><tree root>", or
# nothing (exit 1). Deliberately cheap and deliberately narrow: the primary
# from a workspace, the workspaces from the primary, and nothing recursive.
row_elsewhere() { # row_elsewhere <id>
  local id="$1" prim base d
  case "$id" in ''|*/*|.*) return 1 ;; esac
  if in_linked_worktree; then
    prim="$(primary_root)" || return 1
    [[ -f "$prim/.aurora/tasks.d/$id.tsv" ]] || return 1
    printf 'the primary checkout\t%s\n' "$prim"
    return 0
  fi
  base="$(work_base)" || return 1
  for d in "$base"/*; do
    [[ -d "$d" && -f "$d/.aurora/tasks.d/$id.tsv" ]] || continue
    printf "the workspace for '%s'\t%s\n" "${d##*/}" "$d"
    return 0
  done
  return 1
}

# The refusal every `exists` check makes, in ONE place so all eight say the
# same thing. Exit 2 (usage), unchanged -- what is new is the second half.
die_unknown_task() { # die_unknown_task <id>
  local id="$1" hit="" label tree
  echo "error: unknown task '$id'" >&2
  echo "  no row at .aurora/tasks.d/$id.tsv -- looked in THIS tree: $ROOT" >&2
  if hit="$(row_elsewhere "$id")"; then
    label="${hit%%$'\t'*}"
    tree="${hit##*$'\t'}"
    echo "  The row IS in $label:" >&2
    echo "    $tree/.aurora/tasks.d/$id.tsv" >&2
    if in_linked_worktree; then
      echo "  This tree is a D75 workspace, cut at the board tip, so a row written" >&2
      echo "  in the primary and never committed is not here at all (TOOL-97)." >&2
      echo "  Rows live in the tree that holds the claim: MOVE it here and re-run." >&2
      echo "    mv $tree/.aurora/tasks.d/$id.tsv $ROOT/.aurora/tasks.d/" >&2
      if [[ -f "$tree/PLAN.d/$id.md" ]]; then
        echo "    mv $tree/PLAN.d/$id.md $ROOT/PLAN.d/" >&2
      fi
      echo "  MOVE, not copy: the copy left behind is untracked in the primary," >&2
      echo "  which makes 'task.sh sync' refuse there, and it rides no commit." >&2
      echo "  ('task.sh workspace <id> <who>' carries this across by itself, but" >&2
      echo "  only for the CLAIMED id whose workspace it builds -- never for a" >&2
      echo "  row you filed for somebody else.)" >&2
    else
      echo "  That tree holds the claim, so the row belongs there (TOOL-97): it" >&2
      echo "  reaches this checkout when that session lands and you 'task.sh sync'." >&2
    fi
  fi
  exit 2
}

# The board order, DERIVED instead of maintained (D70). The whole-file board
# was its own priority list ("not-done rows lead, ordered by how much they
# unblock" -- D41) and that order rotted measurably in a file every filer had
# to re-sort by hand: on the day this landed, a leaf row sat above a row
# unblocking eight, and done rows headed the file. Fragments have no file
# order at all, so the documented rule becomes the computed key:
#
#   pinned not-done rows        (.aurora/pins, the USER's override, its order)
#   -> not-done rows            by direct NOT-done dependents, most first
#      ties by kind             (PRODUCT rows before coordination-only, TOOL-342)
#      ties by derived wave      (dependency depth, lower first)
#      ties by id               (natural order, so 1.7 sorts before 1.11)
#   -> done rows                id order, at the bottom
#
# The emission leads with ONE `# graph: <nid> rows (<live> live, <done> done)`
# comment line (TOOL-400): nid is the closure's input size, and the 27G wedge
# of 2026-08-17 was invisible precisely because no output named it -- a stale
# snapshot feeding ~12x the live board read exactly like the live board until
# `ps` said otherwise. The line rides the comment prefix every reader below
# already skips (`/^#/ { next }` here, `grep -v '^#'` at the other call site),
# so no consumer of row lines sees it; rows() passes it through verbatim.
#
# Dependents are counted among not-done rows only: a done row needs no
# unblocking. The count is DIRECT dependents (immediate dependents in the
# live subgraph), not the transitive closure the Warshall pass used to
# compute here (TOOL-395): on a DAG the direct count is monotone in the
# transitive one (every direct dependent is a transitive one), so the
# relative order the board prints is preserved while the O(n^3)
# reach[ii,jj] pass -- which ate 27G/20G/11G of resident memory on a stale
# ~500-row workspace snapshot on 2026-08-17 when its parent shell died and
# orphaned sorts buffered a pipe forever -- is gone from the hot path
# entirely. The key is emitted as a fixed-width
# prefix and sorted bytewise, because BSD sort has no -V and bash 3.2 is
# still the floor.
#
# The kind key (TOOL-342): a row whose files column touches ONLY coordination
# paths sorts below one touching any product path, within the same
# dependent-count class -- the 2026-08-16 burst put ~15 tooling/doc rows in
# the wave-0 band and `next` read board-maintenance first on a filing day.
# The classification is path-prefix matching on the files column the row
# already carries (D41: a stored kind: field would be derivable data stored
# -- TOOL-340's whole subject), display-only (next's availability logic is
# untouched), and pins still lead everything (TOOL-300 was exactly a pinned
# coordination row). COORD_PREFIXES is THE classification -- one constant,
# shared by the awk below; any future row-kind (a probes/measurements class)
# lands as one more prefix set, one more sort key, no schema change (D12).
# Coordination-only path prefixes (TOOL-342): a row whose every files: entry
# falls under one of these sorts below product rows at equal dependent count.
# This constant IS the classification -- add a future row-kind here, never a
# per-row field. Matching is by path prefix at a boundary: `PLAN.md` matches
# itself only, a trailing `X/` matches the whole subtree, so `.opencode/`
# covers `.opencode/skill/...` and `scripts/task.sh` never catches
# `scripts/task.sh.bak`.
COORD_PREFIXES='.aurora/ PLAN.d/ PLAN.md .opencode/ scripts/task.sh scripts/task_selftest.sh SESSIONS.d/'

ordered_rows() {
  local -a files=()
  local f done_list="" pins_list=""
  while IFS= read -r f; do
    [[ -n "$f" ]] || continue
    files+=("$f")
  done < <(task_fragments)
  if [[ "${#files[@]}" -eq 0 ]]; then return 0; fi
  for f in "$DONE"/*; do
    [[ -e "$f" ]] || continue
    done_list="$done_list ${f##*/}"
  done
  if [[ -f "$PINS" ]]; then
    pins_list="$(grep -v -e '^#' -e '^[[:space:]]*$' "$PINS" | tr '\n' ' ')" || pins_list=""
  fi
  awk -F'\t' -v done_list="$done_list" -v pins_list="$pins_list" -v coord_prefixes="$COORD_PREFIXES" '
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
    BEGIN {
      nd = split(done_list, dl, /[ \t]+/)
      for (i = 1; i <= nd; i++) if (dl[i] != "") done[dl[i]] = 1
      npl = split(pins_list, pl, /[ \t]+/)
      np = 0
      for (i = 1; i <= npl; i++) if (pl[i] != "") { np++; pin[pl[i]] = np }
      ncp = split(coord_prefixes, cp, /[ \t]+/)
    }
    # 1 when EVERY files: entry sits under a coordination prefix (TOOL-342);
    # 0 for a product row, and for the "-" placeholder (no files named --
    # never demoted on a technicality). Prefix match at a boundary: "PLAN.md"
    # matches only itself, a trailing-slash prefix covers its whole subtree.
    function iskind(files_csv,   nf, f, k, p, one, i) {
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
    FNR == 1 { took = 0 }
    /^#/ { next }
    /^[ \t]*$/ { next }
    took == 1 { next }   # one row per fragment; extras are lint findings
    {
      took = 1
      nid++; ids[nid] = $1; deps[$1] = $2; filescol[$1] = $3; line[$1] = $0
    }
    END {
      # Direct-dependent counting (TOOL-395): dcnt[dep]++ per live edge
      # id->dep, one pass, O(e) -- no closure is built anywhere in this
      # program. The old reach[] seeding loop died with the Warshall below.
      for (i = 1; i <= nid; i++) {
        id = ids[i]
        if (id in done) continue
        if (deps[id] == "-" || deps[id] == "") continue
        n = split(deps[id], d, ",")
        for (j = 1; j <= n; j++) {
          dep = d[j]
          gsub(/^[ \t]+/, "", dep); gsub(/[ \t]+$/, "", dep)
          if (dep == "" || dep == "-" || (dep in done) || !(dep in deps)) continue
          # `""` for field()s old reason: strnum operands compare numerically.
          if (dep "" == id "") continue
          dcnt[dep]++
        }
      }
      # The wave is the depth of the row THROUGH DONE HISTORY: max(dep wave)+1
      # over the whole graph, done rows included (TOOL-340). The sort walks
      # the not-done subgraph only, so a not-done row sorts at its depth among
      # LIVE rows -- 1 + the depth of its deepest not-done dependency, exactly
      # the semantics the deleted stored column was filed against. A DAG of n
      # rows converges in at most n relaxation passes (each settles one more
      # depth band); a pass beyond that means a cycle, which lint owns -- the
      # walk stops there with the cycle rows shallow rather than hang the
      # board. (No apostrophes in these comments: the program is a
      # single-quoted shell string.)
      nnotdone = 0
      for (i = 1; i <= nid; i++) {
        id = ids[i]
        if (id in done) continue
        dwv[id] = 0
        nnotdone++
      }
      changed = 1; passes = 0
      while (changed && passes < nnotdone) {
        passes++
        changed = 0
        for (i = 1; i <= nid; i++) {
          id = ids[i]
          if (id in done) continue
          if (deps[id] == "-" || deps[id] == "") continue
          n = split(deps[id], d, ",")
          for (j = 1; j <= n; j++) {
            dep = d[j]
            gsub(/^[ \t]+/, "", dep); gsub(/[ \t]+$/, "", dep)
            if (dep == "" || dep == "-" || (dep in done) || !(dep in deps)) continue
            if (dep "" == id "") continue
            if (dwv[dep] + 1 > dwv[id]) { dwv[id] = dwv[dep] + 1; changed = 1 }
          }
        }
      }
      # TOOL-400: the closure input size, ahead of every row line. Comment
      # prefixed, so every row consumer skips it; rows() passes it through.
      printf "# graph: %d rows (%d live, %d done)\n", nid, nnotdone, nid - nnotdone
      for (i = 1; i <= nid; i++) {
        id = ids[i]
        if (id in done) { printf "3~%s\t%s\n", natkey(id), line[id]; continue }
        if (id in pin) { printf "1~%05d\t%s\n", pin[id], line[id]; continue }
        printf "2~%05d~%d~%05d~%s\t%s\n", 99999 - (dcnt[id] + 0), iskind(filescol[id]), dwv[id] + 0, natkey(id), line[id]
      }
    }
  ' "${files[@]}" | LC_ALL=C sort -t'	' -k1,1 | cut -f2-
  return 0
}

# The file-ownership overlap rule, in awk, written ONCE and shared by `lint`
# (which checks every pair of ROWS in the graph) and `claim` (which checks the
# pair of live SESSIONS). Two copies of one rule is how the two commands end up
# disagreeing about what "shares a file" means; the crate half of this repo is
# carrying two open tasks (0.1a, 0.2a) that exist only because a rule was written
# twice, so it is not a hypothetical cost.
#
# A row may own a DIRECTORY (`crate/src/model`, `crate/src/kernel/topo`), so
# equality is not enough: containment in either direction is an overlap too, and
# exact-string comparison is what made the hand-run awk snippet in the
# task-proposal skill blind to `0.6` vs `0.6a`.
awk_overlap_fns() {
  cat <<'AWK'
function overlaps(fa, fb) {
  if (fa == "-" || fb == "-" || fa == "" || fb == "") return 0
  if (fa == fb) return 1
  if (substr(fb, 1, length(fa) + 1) == fa "/") return 1
  if (substr(fa, 1, length(fb) + 1) == fb "/") return 1
  return 0
}

# Human-readable description of how two comma-separated `files:` columns
# overlap, or "" when they are disjoint. `a <> b` marks directory containment.
function shared_desc(csv_a, csv_b,   a, b, na, nb, i, j, out, one) {
  na = split(csv_a, a, ",")
  nb = split(csv_b, b, ",")
  out = ""
  for (i = 1; i <= na; i++) {
    for (j = 1; j <= nb; j++) {
      if (!overlaps(a[i], b[j])) continue
      if (a[i] == b[j]) one = a[i]; else one = a[i] " <> " b[j]
      if (out == "") out = one; else out = out ", " one
    }
  }
  return out
}
AWK
}

# Shared files between two `files:` columns, "" when disjoint.
shared_files() { # shared_files <csv-a> <csv-b>
  awk -v a="$1" -v b="$2" "$(awk_overlap_fns)"'BEGIN { print shared_desc(a, b) }' </dev/null
  return 0
}

# awk_locals_scan_program: the awk-local-list discipline guard (TOOL-389), as
# a program text the selftest (and any future lint leg) runs against a FILE
# holding awk source -- scripts/task.sh, whose `function name(args,   locals)`
# convention is the only thing keeping awk's all-variables-are-global rule
# from silently coupling two loops. Measured 2026-08-17: `iskind()` omitted
# its loop index `i` from the local list, its inner `for (i = 1; ...)` RESET
# the caller's END-loop counter on every call, and `status` printed one row
# in an infinite loop (30,358 duplicates, ~443 MB, downstream sort/cut wedged
# on a pipe that never closed). BSD awk gives no warning: the program is
# syntactically valid and runs forever.
#
# The guard scans a file for `function name(params...)` lines whose parameter
# list ends `,   name, name)` -- a parameter after the awk-doc two/three-space
# gap is a LOCAL by the file's own convention, never passed. Every
# single-word loop variable (`for (i = ...`) or split target
# (`split(x, arr, ...)`) that body assigns must appear in that list. The
# discipline is scoped to those two site shapes ON PURPOSE: assignment to a
# declared local is the observed bug class, and scanning every assignment
# would flag the file's deliberate globals (`ncp`, `cp` in ordered_rows's
# BEGIN; the lint body's known[]/vocab[] tables) -- which are correct,
# because a variable a function READS without being given is exactly how awk
# reaches the enclosing program's data, and the trap is only ever a
# loop/split scratch variable that silently BECAME one of those.
#
# A function with NO local gap is skipped: its author declared no discipline
# to check against, and `overlaps(fa, fb)` -- which assigns nothing but
# temporaries in expressions -- is the common case. A check that skipped
# nothing would force a local list onto every one-liner, and a discipline
# that costs a line per function dies at the next function written.
#
# Output: one `OFFENDER file: function name(...) assigns undeclared X` line
# per finding, exit 1 when any; silent and 0 otherwise. The OFFENDER text is
# what the selftest greps for. The scanner's own locals are the
# doubly-primed q''/w'' set, documented at its awk_locals_scan entry.
awk_locals_scan_program() {
  cat <<'AWK'
{
  line = $0
  sub(/^[ \t]+/, "", line)
  # A function definition is recognized by shape, not keyword position, so a
  # one-line `function f(...) { ... }` and a header split across lines both
  # count; anything without the closing paren on one line is not a header
  # this guard reads (multi-line headers do not occur in the scanned files).
  if (line ~ /^function[ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*\([^)]*\)/) {
    if (open_fn != "") check_body(open_fn, open_locals)
    header = line
    sub(/^function[ \t]+/, "", header)
    fname = header
    sub(/[ \t]*\(.*/, "", fname)
    params = header
    sub(/^[^(]*\(/, "", params)
    sub(/\).*/, "", params)
    open_fn = ""
    open_locals = ""
    # The local-list convention: the parameter list ends with a gap of two or
    # more spaces followed by names that are locals, never passed. No gap, no
    # declared discipline, nothing to check (see awk_locals_scan_program).
    if (params ~ /,[ \t][ \t]+/) {
      sub(/.*,[ \t][ \t]+/, "", params)
      nloc = split(params, pa, /,[ \t]*/)
      locals_csv = ""
      for (li = 1; li <= nloc; li++) {
        gsub(/^[ \t]+/, "", pa[li]); gsub(/[ \t]+$/, "", pa[li])
        if (pa[li] != "") locals_csv = locals_csv " " pa[li]
      }
      open_fn = fname
      open_locals = locals_csv " "
      # A one-line function (trim/first_token shape: the header line ALSO
      # carries the closing brace) is checked at once. The test is a `}` AFTER
      # the header's own `{`: every header line has the opening brace, so
      # testing for `{` alone would misread every multi-line function as
      # one-line and never scan its body -- the shape that made the first cut
      # of this guard vacuous.
      if (index(line, "{") > 0) {
        body = line
        sub(/^[^{]*\{/, "", body)
        if (index(body, "}") > 0) {
          scan_body(body, open_fn, open_locals)
          open_fn = ""
        }
      }
    }
    next
  }
  if (open_fn != "") {
    if (index(line, "}") > 0) {
      sub(/\}.*/, "", line)
      scan_body(line, open_fn, open_locals)
      check_body(open_fn, open_locals)
      open_fn = ""
    } else {
      scan_body(line, open_fn, open_locals)
    }
  }
}
END {
  if (open_fn != "") check_body(open_fn, open_locals)
  if (nbad > 0) exit 1
}
# Record the single-word variables a body line assigns at the two shapes the
# discipline covers: a `for (v = ...` loop index and a `split(x, v, ...)`
# target. `for (k in arr)` is excluded by the `=` anchor; a compound name
# (arr[i], obj.field) is excluded by the identifier character class.
function scan_body(text, fn, locals,   rest, vname) {
  rest = text
  while (match(rest, /for[ \t]*\([ \t]*[A-Za-z_][A-Za-z0-9_]*[ \t]*=/)) {
    vname = substr(rest, RSTART, RLENGTH)
    sub(/[ \t]*=$/, "", vname)
    sub(/.*\([ \t]*/, "", vname)
    if (vname != "") seen[fn SUBSEP vname] = 1
    rest = substr(rest, RSTART + RLENGTH)
  }
  rest = text
  # The trailing comma is stripped FIRST: `sub(/.*,/)` is greedy and would
  # otherwise run to a comma INSIDE the separator argument
  # (split(x, f, ",")), leaving an empty name -- the phantom OFFENDER the
  # first cut of this scanner printed on every split call.
  while (match(rest, /split[ \t]*\([^,]+,[ \t]*[A-Za-z_][A-Za-z0-9_]*[ \t]*,/)) {
    vname = substr(rest, RSTART, RLENGTH)
    sub(/,$/, "", vname)
    sub(/.*,[ \t]*/, "", vname)
    sub(/^[ \t]+/, "", vname); sub(/[ \t]+$/, "", vname)
    if (vname != "") seen[fn SUBSEP vname] = 1
    rest = substr(rest, RSTART + RLENGTH)
  }
}
function check_body(fn, locals,   key, vname) {
  for (key in seen) {
    if (index(key, fn SUBSEP) != 1) continue
    vname = substr(key, length(fn) + 2)
    if (index(locals, " " vname " ") == 0) {
      printf "OFFENDER %s: function %s assigns undeclared %s (not in its parameter local-list)\n", FILENAME, fn, vname
      nbad++
    }
    delete seen[key]
  }
}
ENDFILE { if (nbad > 0) exit 1 }
AWK
}

# awk_locals_scan <file>... -- run the TOOL-389 guard over awk source files.
# Silent and exit 0 when clean; one OFFENDER line per finding and exit 1
# otherwise. A file holding no awk functions is trivially clean. The scanner
# above is itself awk, so ITS functions carry the doubly-primed local lists
# (q''/w'' style would read as noise in the OFFENDER text; the suffixes are
# ordinary names): the discipline this file enforces is the discipline it
# keeps -- scan_body/check_body declare every variable they assign, and this
# wrapper's own scan of scripts/task.sh is what proves it green.
awk_locals_scan() { # awk_locals_scan <file>...
  local prog rc=0
  prog="$(awk_locals_scan_program)"
  awk "$prog" "$@" || rc=$?
  return "$rc"
}

deps_of()  { field "$1" 2; }
files_of() { field "$1" 3; }
title_of() { field "$1" 4; }

# A row's wave is its DEPENDENCY DEPTH -- max(dep wave)+1 over the whole graph
# (roots 0) -- computed on read. There is no stored column (TOOL-340 deleted
# it): the numeral was a cache of exactly this pure function of the graph,
# written at filing and never invalidated. TOOL-287 filed at 36 while its own
# dep chain already derived 38, and the drifted numeral later read as "blocked
# at wave 36" steered an evaluation into proposing a user pin against a
# premise that was false; TOOL-300's sweep re-trued the column at a cost of
# 46 rows and 13 passes. Derived, the class cannot exist.
#
# Done rows take part (a not-done row's depth runs through its done
# ancestors; the depth IS history taken seriously). Cycles bottom out at
# depth 0: lint owns reporting the cycle; display must not loop on one.
#
# The whole graph is derived in ONE awk pass, cached per process -- a bash
# recursion would memoize inside $( ) subshells whose writes never reach the
# parent, re-deriving every subtree per row (measured: cmd_status on the
# 478-row board did not finish in 120 s). awk is the same pattern
# ordered_rows already uses for its closure, and the derivation is a pure
# function of the fragments, so a Kahn topological walk computes every depth
# in O(rows + edges). Cycles are impossible to loop on: the walk emits only
# rows whose in-degree drains, and anything left over (a dep cycle) stays
# depth 0 -- lint owns reporting the cycle, display must not hang on it.
DERIVED_WAVES=""
derived_waves() {
  if [[ -z "$DERIVED_WAVES" ]]; then
    local -a frags=()
    local f
    while IFS= read -r f; do
      [[ -n "$f" ]] || continue
      frags+=("$f")
    done < <(task_fragments)
    if [[ "${#frags[@]}" -eq 0 ]]; then DERIVED_WAVES=" "; else
    DERIVED_WAVES="$(awk -F'\t' '
      FNR == 1 { took = 0 }
      /^#/ { next }
      /^[ \t]*$/ { next }
      took == 1 { next }
      {
        took = 1
        id = $1; nid++; ids[nid] = id
        deps[id] = $2
        nd[id] = 0
        dw[id] = 0
      }
      END {
        # In-degree over EXISTING deps only: a dep naming a missing row is a
        # lint finding, and counting it here would wedge the walk forever.
        for (i = 1; i <= nid; i++) {
          id = ids[i]
          if (deps[id] == "-" || deps[id] == "") continue
          n = split(deps[id], d, ",")
          for (j = 1; j <= n; j++) {
            dep = d[j]
            gsub(/^[ \t]+/, "", dep); gsub(/[ \t]+$/, "", dep)
            if (dep == "" || dep == "-" || !(dep in nd)) continue
            if (dep == id) continue
            nd[id]++
            use[dep] = use[dep] " " id
          }
        }
        # Kahn: seed the roots, drain, recording max(dep depth)+1 as each row
        # becomes ready. A row entered by two deps keeps the LARGER depth --
        # the same max the stored column is a stale cache of.
        head = 1; tail = 0
        for (i = 1; i <= nid; i++) if (nd[ids[i]] == 0) { tail++; q[tail] = ids[i] }
        emitted = 0
        while (head <= tail) {
          id = q[head++]; emitted++
          printf "%s %d\n", id, dw[id]
          nu = split(use[id], u, /[ \t]+/)
          for (j = 1; j <= nu; j++) {
            v = u[j]
            if (v == "") continue
            if (dw[id] + 1 > dw[v]) dw[v] = dw[id] + 1
            nd[v]--
            if (nd[v] == 0) { tail++; q[tail] = v }
          }
        }
        # Anything un-emitted sits on a dependency cycle: print it at depth 0
        # rather than hang -- the cycle is a lint finding, not a display hang.
        # (No apostrophes in these comments: the program is a single-quoted
        # shell string, and one apostrophe ends it -- a BALANCED pair split it
        # into program-plus-file-arguments once, which awk reported only as
        # "END OF FILE" at the cut, with the board printing every wave as 0.)
        for (i = 1; i <= nid; i++) {
          id = ids[i]
          if (nd[id] > 0) printf "%s 0\n", id
        }
      }
    ' "${frags[@]}")"
    fi
  fi
  printf '%s\n' "$DERIVED_WAVES"
  return 0
}

# The table, loaded once into one shell variable per id, so a lookup is O(1)
# and -- the part that matters -- the loading happens in the PARENT shell.
# The first cut recursed in bash and memoized inside $( ) command
# substitutions, whose variable writes die with the subshell: every row
# re-derived its whole dep subtree and `status` did not finish in 120 s on
# the 478-row board. cmd_status/cmd_next prime BEFORE their loops for the
# same reason: a $( ) inside the loop inherits the primed table instead of
# re-deriving it per row.
#
# bash 3.2 is the floor (no associative arrays), so the id is mangled into a
# variable name. Everything outside [A-Za-z0-9_] becomes _, which also keeps
# the eval injection-proof against a hostile fragment filename; a collision
# ("0.1a" vs "0-1a") would merely share a display value, and no such id pair
# exists.
DW_PRIMED=0
derived_waves_prime() {
  if [[ "$DW_PRIMED" -eq 1 ]]; then return 0; fi
  local id depth
  # shellcheck disable=SC2034 # depth is consumed inside the eval string below
  while read -r id depth; do
    [[ -n "$id" ]] || continue
    eval "DW_${id//[!A-Za-z0-9_]/_}=\$depth"
  done <<< "$(derived_waves)"
  DW_PRIMED=1
  return 0
}

# The derived wave of ONE row; 0 for an id the table does not know.
derived_wave() { # derived_wave <id>
  derived_waves_prime
  eval "printf '%s\n' \"\${DW_${1//[!A-Za-z0-9_]/_}:-0}\""
  return 0
}

# First-sentence-or-200-chars form of a title (D41, from IDEA-117). Titles are
# BRIEFS -- folding an instruction into an unclaimed row's title is the one
# channel that reaches its claimer (D36) -- so `status` and `next` printing them
# in full made a session read thousands of characters before any code. The full
# text still prints in `show`, which `claim` runs at the moment the brief
# becomes the reader's business.
brief_of() { # brief_of <title>
  local t="$1"
  if [[ "${#t}" -le 200 ]]; then printf '%s\n' "$t"; return 0; fi
  local head="${t:0:200}" cut
  cut="${head%%. *}"
  # Cut at the first sentence when one ends inside the budget and is not
  # degenerately short (an id like "0.4b." would otherwise be the whole brief).
  if [[ "$cut" != "$head" && "${#cut}" -ge 40 ]]; then
    printf '%s. [...]\n' "$cut"
  else
    printf '%s [...]\n' "$head"
  fi
  return 0
}

# ----------------------------------------------------------- the board remote
#
# Stage C of MIGRATION.md (D73). The primitive throughout is the ref database
# as a distributed compare-and-swap: `git push board <sha>:refs/aurora/...`
# CREATES a ref atomically and is REJECTED when the ref already exists,
# because a blob target has no ancestry for a fast-forward -- measured: eight
# concurrent creates of one ref left exactly one winner. Two rules fall out of
# the measurements and are load-bearing:
#
#   * Every metadata blob carries a NONCE. Two byte-identical blobs share a
#     sha, and pushing the sha a ref already holds succeeds as a no-op for
#     BOTH racers ("Everything up-to-date") -- the one hole in the CAS, closed
#     by making identical claims impossible to express.
#   * A fetch failure is a REFUSAL, never a fall-through to the tracking refs
#     left by an earlier sync. Cached refs presented as the board is the
#     split-brain this stage exists to remove (MIGRATION.md section 5).
#
# One fetch per invocation: board_sync is memoized in BOARD_SYNCED, and $( )
# subshells inherit the parent's snapshot, so a command's many readers share
# one fetch. The snapshot is rebuilt after every write this process makes.

BOARD_SYNCED=0
# One line per live claim: <id>\t<owner>\t<started-iso>\t<epoch>.
CLAIM_TABLE=""
# The claimed ids as " id1 id2 " for a spawn-free membership test: `status`
# asks is_claimed once per row, and 169 rows must not cost 169 processes.
CLAIM_IDS=" "
# One line per mint reservation: <id>\t<by>\t<at-iso>.
MINT_TABLE=""
# One line per BURN record (TOOL-80): <id>\t<by>\t<at-iso>\t<reason>. A burn is
# a record ABOUT a reservation -- its own ref beside it, never an edit of it --
# so an id that could not be filed says so on the DAY it burned. Before this,
# the only way to say it was a lint waiver, which is stale-waiver red until the
# finding it waives exists, i.e. never on the day of the mint.
BURN_TABLE=""

board_url() {
  git -C "$ROOT" config --get "remote.$BOARD_REMOTE.url" 2>/dev/null || true
}

# The refusal every board reader and writer shares. Loud, and it names the
# recovery: nothing below it ever runs against local state instead.
board_die() { # board_die <what failed> [git stderr file]
  echo "error: cannot reach the board remote '$BOARD_REMOTE' -- $1" >&2
  if [[ -n "${2:-}" && -s "${2:-}" ]]; then
    sed 's/^/  git: /' "$2" >&2
  fi
  local url; url="$(board_url)"
  if [[ -z "$url" ]]; then
    echo "  No remote named '$BOARD_REMOTE' is configured in this clone." >&2
    echo "  Bootstrap it (creates ../aurora.git on one machine, D63):" >&2
    echo "    ./scripts/task.sh board init" >&2
  else
    echo "  Configured URL: $url" >&2
    echo "  If that path/host is gone, restore it or re-bootstrap:" >&2
    echo "    ./scripts/task.sh board init" >&2
  fi
  echo "  Claims, mints and sessions live ONLY on the board (D73); this" >&2
  echo "  command will not guess at them from local leftovers." >&2
  exit 1
}

# Read one board namespace's blobs with a single `cat-file --batch`, emitting
# <id>\t<field1>\t<field2>... per ref (TOOL-103). Field values keep only their
# first line; the caller applies the character-class filters, which are
# per-field and must not be weakened. Batch output records are separated by
# blank lines, so blob bodies themselves must not contain one -- the writers
# (claim, mint, burn) emit single-line fields only, and a blob that does
# contain a blank line truncates at it, which the old per-ref loop would have
# silently read the same way (sed -n/head -1 read the same first lines).
board_read_namespace() { # <ns> <field...> : one \t row per ref, fields in order
  local ns="$1"; shift
  # Pair each batch header's object id with the ref id it came from. The
  # for-each-ref list and the cat-file answer stream are in the same order,
  # so awk reads the mapping first (map file), then the stream.
  local map
  map="$(mktemp "${TMPDIR:-/tmp}/aurora-board.XXXXXX")"
  git -C "$ROOT" for-each-ref "$BOARD_TRACK/$ns/*" \
      --format='%(objectname) %(refname)' > "$map"
  git -C "$ROOT" cat-file --batch 2>/dev/null <<< "$(cut -d' ' -f1 "$map")" \
    | awk -v ns="$BOARD_TRACK/$ns/" -v fields="$*" -v mapfile="$map" '
        BEGIN {
          n = split(fields, want, " ")
          while ((getline line < mapfile) > 0) {
            split(line, a, " ")
            sub(ns, "", a[2]); idof[a[1]] = a[2]
          }
        }
        function flush(   i, v, line) {
          if (out_id == "") return
          line = out_id
          for (i = 1; i <= n; i++) {
            v = f[want[i]]
            sub(/\n.*/, "", v)
            line = line "\t" v
          }
          print line
          delete f; out_id = ""
        }
        /^[0-9a-f]{40,} blob [0-9]+$/ {
          flush()
          split($0, h, " "); out_id = idof[h[1]]
          next
        }
        /^[0-9a-f]{40,} missing$/ { flush(); next }
        {
          i = index($0, ": ")
          if (i > 1) { f[substr($0, 1, i - 1)] = substr($0, i + 2); prev = substr($0, 1, i - 1) }
          else f[prev] = f[prev] "\n" $0
        }
        END { flush() }
      '
  rm -f "$map"
}

# Fetch the whole refs/aurora/* namespace into the tracking buffer and build
# the in-memory tables. --prune, so a claim released elsewhere disappears
# here; without it a deleted ref would survive in the buffer forever and a
# finished task would look claimed for good.
board_sync() {
  [[ "$BOARD_SYNCED" -eq 1 ]] && return 0
  command -v git >/dev/null 2>&1 || board_die "git is not installed"
  [[ -n "$(board_url)" ]] || board_die "no remote configured"
  local err sha ref id owner started epoch by at why tries=0
  err="$(mktemp "${TMPDIR:-/tmp}/aurora-board.XXXXXX")"
  # Retried, because CONCURRENT syncs contend: two task.sh invocations against
  # one .git update the same tracking refs, and git's per-ref locks make the
  # loser's fetch fail transiently (measured: four concurrent mints left three
  # dead at the first fetch). Five attempts spans any plausible pile-up; a
  # board that is actually gone still dies, just 2s later.
  # Two refspecs, one fetch: the coordination namespace, and the board's copy
  # of every branch -- the integration line workspaces base on and land into
  # (D75). The remote holds no refs/aurora/heads/*, so the two mappings cannot
  # collide inside the tracking buffer.
  while ! git -C "$ROOT" fetch --quiet --prune "$BOARD_REMOTE" \
      "+refs/aurora/*:$BOARD_TRACK/*" \
      "+refs/heads/*:$BOARD_TRACK/heads/*" 2>"$err"; do
    tries=$(( tries + 1 ))
    if [[ "$tries" -ge 5 ]]; then
      # board_die exits, so it removes its own evidence file first (TOOL-388).
      rm -f "$err"
      board_die "fetch failed" "$err"
    fi
    sleep 0.4
  done
  rm -f "$err"
  CLAIM_TABLE=""; CLAIM_IDS=" "; MINT_TABLE=""; BURN_TABLE=""
  # One `cat-file --batch` per namespace, parsed by one awk each (TOOL-103):
  # the fetch already brought every blob into the tracking buffer, so this is
  # three git processes where the per-ref loops spawned ~95 on a live board.
  # One function per namespace (D12): the reader is what a board with
  # hundreds of live refs needs, so it stays reusable rather than inlined.
  local claims mints burns
  claims="$(board_read_namespace claims owner started epoch)"
  while IFS=$'\t' read -r id owner started epoch; do
    [[ -n "$id" ]] || continue
    case "$epoch" in *[!0-9]*|'') epoch=0 ;; esac
    CLAIM_TABLE="$CLAIM_TABLE$id	${owner:-unknown}	${started:-unknown}	$epoch
"
    CLAIM_IDS="$CLAIM_IDS$id "
  done <<< "$claims"
  mints="$(board_read_namespace ids by at)"
  while IFS=$'\t' read -r id by at; do
    [[ -n "$id" ]] || continue
    by="${by//[^A-Za-z0-9._:-]/}"; at="${at//[^A-Za-z0-9._:-]/}"
    MINT_TABLE="$MINT_TABLE$id	${by:-unknown}	${at:-unknown}
"
  done <<< "$mints"
  # Burn records (TOOL-80), read exactly like the reservations beside them.
  # `by`/`at` are allowlisted as above; the REASON keeps its spaces and its
  # punctuation but loses the two characters lint packs its records with -- a
  # reason may not smuggle a separator into that list, which is the corruption
  # TOOL-99's `evil,name;here` fixture measures for `by`.
  burns="$(board_read_namespace burns burned-by burned-at reason)"
  while IFS=$'\t' read -r id by at why; do
    [[ -n "$id" ]] || continue
    by="${by//[^A-Za-z0-9._:-]/}"; at="${at//[^A-Za-z0-9._:-]/}"
    why="${why//[,;]/ }"; why="${why//[^A-Za-z0-9 ._:()#@\/+-]/}"
    BURN_TABLE="$BURN_TABLE$id	${by:-unknown}	${at:-unknown}	${why:--}
"
  done <<< "$burns"
  BOARD_SYNCED=1
  load_board_done_ids
  return 0
}

# The one soft entry point: `lint` (whose mint block is advisory and must run
# in CI, where no board exists) and `session`'s record guard use this; every
# other reader hard-requires the board via board_sync. Distinguishes ABSENT
# (no remote configured -- a fresh clone or CI; return 1, caller says so) from
# UNREACHABLE (configured but failing -- a real fault; die exactly like
# board_sync, because a laptop whose board vanished must not quietly pass).
board_soft_sync() {
  [[ "$BOARD_SYNCED" -eq 1 ]] && return 0
  if ! command -v git >/dev/null 2>&1 || [[ -z "$(board_url)" ]]; then
    return 1
  fi
  board_sync
}

# Force the next board_sync to really fetch: a claim writer re-reads the board
# to name the winner it lost to, and stale tables would name nobody.
board_resync() {
  BOARD_SYNCED=0
  board_sync
}

# Push one metadata blob to one ref, create-only. stdin is the blob body.
# Returns 0 created, 1 REJECTED (the ref exists -- a lost race, or a walk
# collision in mint), 2 anything else, with git's stderr relayed. It does not
# die itself: it usually runs as the tail of a pipeline, where an exit only
# leaves the subshell and the caller would misread the survival -- each caller
# maps 2 to its own refusal instead.
board_create_ref() { # board_create_ref <refname>  (blob body on stdin)
  local ref="$1" sha err rc=0
  git check-ref-format "$ref" 2>/dev/null || {
    echo "error: '$ref' is not a valid ref name" >&2; return 2; }
  sha="$(git -C "$ROOT" hash-object -w --stdin)" || return 2
  err="$(mktemp "${TMPDIR:-/tmp}/aurora-board.XXXXXX")"
  if ! git -C "$ROOT" push --quiet "$BOARD_REMOTE" "$sha:$ref" 2>"$err"; then
    # A lost race has TWO spellings, both measured: `! [rejected] (fetch
    # first)` when the winner landed before this push started (client-side
    # check), and `! [remote rejected] (reference already exists)` when the
    # two pushes were in flight together and the server's ref lock decided.
    # Anything else is the board itself failing, which must reach the caller
    # as a different answer than "someone else won".
    if grep -Eq '\[(remote )?rejected\]' "$err"; then
      rc=1
    else
      rc=2
      sed 's/^/  git: /' "$err" >&2
    fi
  fi
  rm -f "$err"
  return "$rc"
}

# Delete one ref. Deleting a ref that is already gone succeeds (measured, git
# 2.55): double-release stays benign exactly as `rm -rf` kept it.
board_delete_ref() { # board_delete_ref <refname>
  local err
  err="$(mktemp "${TMPDIR:-/tmp}/aurora-board.XXXXXX")"
  if ! git -C "$ROOT" push --quiet "$BOARD_REMOTE" ":$1" 2>"$err"; then
    # board_die exits, so it removes its own evidence file first (TOOL-388).
    rm -f "$err"
    board_die "ref delete failed" "$err"
  fi
  rm -f "$err"
  return 0
}

# ------------------------------------------------------ orchestration telemetry
#
# One tiny blob per done-gate outcome and per land outcome, pushed create-only
# to refs/aurora/stats/<kind>/<task>-<epoch>-<pid>-<rand> on the board (D77,
# the orchestration slice of IDEA-187). These are the numbers MIGRATION.md
# section 10 says the Stage-D-or-stop call needs -- gate red->green retries
# with their refusal reasons, landing races, regate durations -- recorded
# where every checkout and machine can read them, with zero working-tree
# writes (a committed event file would need its own land, which recurses).
#
# Telemetry, not state, and the distinction is load-bearing:
#   * NEVER fatal and NEVER blocking. A failed push is one note line and the
#     ritual continues -- an agent must not fail to finish a task because a
#     measurement could not be recorded. Contrast board_create_ref's claim
#     callers, where a failed push IS the answer.
#   * Nothing anywhere reads these refs to decide anything. `events` prints
#     them for analysis; deleting the whole namespace is always safe
#     (`task.sh events clear --yes`, or any git push of :refs/aurora/stats/*).
#   * Uniqueness lives in the REF NAME (epoch + pid + $RANDOM), where claim
#     blobs put a nonce in the body: create-only pushes cannot collide, so
#     there is no retry loop to get wrong.
stats_event() { # stats_event <kind> <task>   (body lines on stdin)
  local kind="$1" task="$2" ref rc=0
  ref="refs/aurora/stats/$kind/${task}-$(date +%s)-$$-${RANDOM}"
  { cat
    printf 'at: %s\n' "$(date -u +"%Y-%m-%dT%H:%M:%SZ")"
  } | board_create_ref "$ref" >/dev/null 2>&1 || rc=$?
  if [[ "$rc" -ne 0 ]]; then
    echo "note: telemetry event $kind/$task was not recorded (board push failed);" >&2
    echo "  telemetry only (D77) -- nothing about the task is affected." >&2
  fi
  return 0
}

# The done-gate event (D77). Called at every terminal outcome of cmd_done's
# verification phase -- green, red-refused (own / foreign / unheld), forced --
# so "how many red runs preceded the green one, and why" is a query over
# events rather than a memory. Pre-gate refusals (usage, RECUR, already-done)
# record nothing: no gate ran, so there is no outcome to measure.
record_done_event() { # <id> <by> <owner> <result> <verdict> <attempts> <wait> <secs> <leg> <failed>
  local flow=primary
  in_linked_worktree && flow=workspace
  printf 'kind: done\ntask: %s\nby: %s\nowner: %s\nresult: %s\nverdict: %s\nattempts: %s\nwait: %s\nsecs: %s\nflow: %s\nleg: %s\nfailed: %s\nepoch: %s\n' \
      "$1" "${2:-unknown}" "${3:-unknown}" "$4" "$5" "$6" "$7" "$8" "$flow" \
      "${9:--}" "${10:--}" "$(date +%s)" \
    | stats_event "done" "$1"
  return 0
}

# The land event (D77): one per cmd_land outcome, carrying the race count,
# rebase count and summed regate seconds the attempt loop measured.
record_land_event() { # <id> <by> <result> <flow> <attempts> <races> <rebases> <regate-secs> <secs> <marker>
  printf 'kind: land\ntask: %s\nby: %s\nresult: %s\nflow: %s\nattempts: %s\nraces: %s\nrebases: %s\nregate_secs: %s\nsecs: %s\nmarker: %s\nepoch: %s\n' \
      "$1" "${2:-unknown}" "$3" "$4" "$5" "$6" "$7" "$8" "$9" "${10}" "$(date +%s)" \
    | stats_event land "$1"
  return 0
}

# ------------------------------------------- workspaces + the integration line
#
# Stage B of MIGRATION.md (D75). Each agent session works in its OWN worktree
# under ../aurora-work/<id>, detached at the integration branch's board tip.
# That gives it a private working tree and a private index, which is what
# retires the whole shared-mutable-state protocol: D35 (crate-wide fmt bans),
# D45 (shared-doc sweeps), D54 (index races), D56/D59 (the pathspec commit
# apparatus) all existed only because every agent edited one checkout.
#
# The integration line is the branch the PRIMARY checkout has checked out
# (`migration` during the migration, `main` after the user merges). Since a
# branch cannot be checked out in two worktrees, workspace commits happen on
# detached HEADs and reach the integration line by LANDING: a fast-forward-only
# push of the workspace HEAD to the board's copy of the branch. The push's own
# fast-forward rule is the compare-and-swap (D65): it succeeds only if the
# workspace HEAD contains the board tip, so a lost race is a rejected push --
# rebase onto the new tip, re-run the gate on the result, push again.
#
# The board's copy of the branch is the one every workspace bases on and lands
# into; the primary's local branch is a FOLLOWER, fast-forwarded by `sync` when
# the user wants the landed work in their checkout. Landing never moves the
# local branch ref: moving a ref that is checked out elsewhere leaves that
# checkout comparing its tree against a commit it never saw -- phantom diffs,
# and a user commit made on top would silently revert landed work.

# The shared .git directory every worktree hangs off. In the primary checkout
# this is .git itself; in a linked worktree it is the primary's .git.
git_common_dir() {
  git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir 2>/dev/null
}

# Is ROOT a linked worktree (an agent workspace), as opposed to the primary?
in_linked_worktree() {
  local common gitdir
  common="$(git_common_dir)" || return 1
  gitdir="$(git -C "$ROOT" rev-parse --path-format=absolute --git-dir 2>/dev/null)" || return 1
  [[ -n "$common" && -n "$gitdir" && "$common" != "$gitdir" ]]
}

# The primary checkout's root -- the directory holding the shared .git.
primary_root() {
  local common; common="$(git_common_dir)" || return 1
  [[ -n "$common" ]] || return 1
  dirname "$common"
}

# Where agent workspaces live: a sibling of the primary checkout, beside the
# board (../aurora.git, D63). Outside every working tree, so no checkout's
# `git status` ever lists another agent's workspace.
work_base() {
  local prim; prim="$(primary_root)" || return 1
  printf '%s/aurora-work\n' "$(dirname "$prim")"
}

workspace_path() { # workspace_path <id>
  local base; base="$(work_base)" || return 1
  printf '%s/%s\n' "$base" "$1"
}

# One spelling for a path that EXISTS, for string equality between a git
# answer and $ROOT (TOOL-255). git physicalizes every path it reports --
# rev-parse, worktree list -- while $ROOT keeps the logical spelling the
# shell invoked (a symlinked repo path, macOS's /var -> /private/var). Two
# spellings of one directory compare unequal as strings, which is exactly
# the comparison cmd_file's workspace guard makes. `cd` + `pwd -P` is the
# spelling git itself uses, and a path that does not exist answers empty so
# the caller can skip the compare rather than refuse on a missing workspace.
canonical_path() { # canonical_path <path-that-exists>
  (cd "$1" 2>/dev/null && pwd -P)
}

# The integration branch: whatever the PRIMARY checkout has checked out. Read
# from the shared .git's own HEAD, so the answer is the same asked from any
# worktree. Empty (and return 1) when the primary is detached -- landing then
# refuses rather than guessing at a branch nobody is on.
integration_branch() {
  local common head
  common="$(git_common_dir)" || return 1
  head="$(git --git-dir="$common" symbolic-ref --quiet --short HEAD 2>/dev/null)" || return 1
  [[ -n "$head" ]] || return 1
  printf '%s\n' "$head"
}

# The board's copy of the integration branch, from the tracking buffer the
# last board_sync refreshed. Empty when the board has never been seeded.
board_branch_tip() { # board_branch_tip <branch>
  git -C "$ROOT" rev-parse --quiet --verify "$BOARD_TRACK/heads/$1" 2>/dev/null
}

# Make the board's branch AT LEAST the local branch: seed it when absent,
# fast-forward it when the local branch is ahead, leave it alone when the
# board is ahead, and REFUSE on divergence -- reconciling two histories is the
# user's call, never an agent's. Requires a fresh board_sync first.
#
# Four cases, tested in order and each one terminal, because the first version
# nested them cleverly and shipped a lie: the local-ahead case fell into a
# branch whose comment said "unreachable" and returned without pushing, so
# `sync` printed "the board is fast-forwarded" while ls-remote still showed
# the old tip (measured on this repo's own S5 finishing sync -- the selftest
# had covered seeding but not local-ahead-of-EXISTING-board).
ensure_board_branch() { # ensure_board_branch <branch>
  local branch="$1" ltip btip err
  ltip="$(git -C "$ROOT" rev-parse --quiet --verify "refs/heads/$branch" 2>/dev/null)" || ltip=""
  btip="$(board_branch_tip "$branch")" || btip=""
  if [[ -z "$ltip" && -z "$btip" ]]; then
    echo "error: neither this clone nor the board has a branch '$branch'" >&2
    return 1
  fi
  # Board equal, or strictly ahead, or the only copy: nothing to push.
  if [[ -n "$btip" ]]; then
    if [[ -z "$ltip" || "$ltip" == "$btip" ]] ||
       git -C "$ROOT" merge-base --is-ancestor "$ltip" "$btip" 2>/dev/null; then
      return 0
    fi
  fi
  # Board absent (seed) or strictly behind the local branch: push it up. A
  # plain push is fast-forward-only for an existing ref, which is the CAS.
  if [[ -z "$btip" ]] ||
     git -C "$ROOT" merge-base --is-ancestor "$btip" "$ltip" 2>/dev/null; then
    err="$(mktemp "${TMPDIR:-/tmp}/aurora-board.XXXXXX")"
    if ! git -C "$ROOT" push --quiet "$BOARD_REMOTE" "$ltip:refs/heads/$branch" 2>"$err"; then
      # board_die exits, so it removes its own evidence file first (TOOL-388).
      rm -f "$err"
      board_die "seeding branch '$branch' failed" "$err"
    fi
    rm -f "$err"
    board_resync
    # stderr, deliberately: workspace's contract is "the path is the only
    # stdout line", and this note can precede it.
    echo "board branch '$branch' fast-forwarded to the local tip $(git -C "$ROOT" rev-parse --short "$ltip")" >&2
    return 0
  fi
  echo "error: local '$branch' and the board's copy have DIVERGED:" >&2
  echo "  local  $(git -C "$ROOT" rev-parse --short "$ltip")" >&2
  echo "  board  $(git -C "$ROOT" rev-parse --short "$btip")" >&2
  echo "  Landed work and local commits disagree; reconciling them rewrites one" >&2
  echo "  side's history, which is the user's call. Rebase the local branch onto" >&2
  echo "  the board's tip (or vice versa) by hand, then re-run." >&2
  return 1
}

# Every task done ON THE BOARD BRANCH, one id per line: the markers at the
# board tip's .aurora/done/. What makes a checkout that is BEHIND the
# integration line stop offering landed tasks as claimable -- the marker may
# not be in this tree yet, but it is on the line every workspace bases on.
BOARD_DONE_IDS=" "
load_board_done_ids() { # requires board_sync to have run; safe to re-run
  local branch tip id
  BOARD_DONE_IDS=" "
  branch="$(integration_branch)" || return 0
  tip="$(board_branch_tip "$branch")" || return 0
  [[ -n "$tip" ]] || return 0
  while IFS= read -r id; do
    [[ -n "$id" ]] || continue
    BOARD_DONE_IDS="$BOARD_DONE_IDS$id "
  done < <(git -C "$ROOT" ls-tree --name-only "$tip" -- .aurora/done/ 2>/dev/null |
             sed 's|^\.aurora/done/||')
  return 0
}

# ----------------------------------------------------------------- state logic

# Done is a UNION since D75: the marker file in THIS tree, or a marker at the
# board branch tip (a task landed by a workspace this checkout has not synced
# yet). Without the second half a stale primary re-offers a landed task as
# claimable -- the split-brain shape Stage C removed for claims, reopened for
# completions the moment landing exists. The board half only answers after a
# board_sync has run; read-only local paths (lint in CI) keep the local answer.
is_done() {
  if [[ -f "$DONE/$1" ]]; then return 0; fi
  case "$BOARD_DONE_IDS" in *" $1 "*) return 0 ;; *) return 1 ;; esac
}
is_claimed() {
  board_sync
  case "$CLAIM_IDS" in *" $1 "*) return 0 ;; *) return 1 ;; esac
}

# One field of one claim's metadata, from the snapshot. `unknown` when the
# claim is gone or the blob lacks the field, exactly as the lock-file readers
# answered for a missing file.
claim_field() { # claim_field <id> <2=owner|3=started|4=epoch>
  local id="$1" col="$2" line
  board_sync
  while IFS= read -r line; do
    case "$line" in
      "$id	"*) printf '%s\n' "$line" | cut -f"$col"; return 0 ;;
    esac
  done <<< "$CLAIM_TABLE"
  echo "unknown"
  return 0
}

# ------------------------------------------------------------- agent sessions
#
# `AURORA_AGENT` names an AGENT; `raised-by` in .aurora/ideas.d/ rows and the
# session log need to name a SESSION (D33). Six vocabulary names serve dozens of
# sessions, so reuse is the norm rather than the accident: two `corona` sessions
# and two `borealis` sessions ran on 2026-08-07 alone, and 18 ideas rows are
# filed under `corona` against 14 under `borealis` with nothing distinguishing
# which run wrote which.
#
# The shape is `<stem>.<tag>`, e.g. `corona.20260807-124512-1f3`:
#   stem  one of the six vocabulary names -- and STILL the ownership key.
#   tag   UTC date, UTC time, and three hex digits of the minting process's pid.
#
# Why all three parts of the tag, none of them decoration:
#   date  so a reader of an idea row can place it without cross-referencing.
#   time  because the failure being fixed is SAME-DAY reuse, measured above -- a
#         bare date would not have separated either of those two pairs.
#   pid   because two agents launched together start in the same second, which is
#         D28's four-agent trigger and a real launch pattern rather than a
#         lottery: two live processes cannot share a pid, so this separates them
#         deterministically instead of probabilistically.
#
# The dot is RESERVED as the separator, which is why every vocabulary name is a
# single word carrying none.

# The ownership half of an agent string: everything before the first dot.
#
# This is the load-bearing half of D33 and it is not a formatting detail. Every
# owner comparison in this script goes through here, because comparing the FULL
# string -- which is what `owner_other_claims` did before D33 -- makes
# `airglow.<tagA>` and `airglow.<tagB>` two different agents to the only
# duplicate-name guard the repo has. Introducing the suffix without this would
# therefore DELETE the warning the suffix was chosen to preserve.
#
# A bare `airglow` is its own stem, so a name with no suffix keeps behaving
# exactly as it did before D33: no existing claim, done marker or PLAN.md entry
# is reinterpreted, and the suffix stays optional.
stem_of() { # stem_of <agent-string>
  local s="${1:-}"
  printf '%s\n' "${s%%.*}"
}

# A session tag: unique per invocation, minted with no state of any kind.
#
# No file, no counter and no claim -- deliberately. The `idea-capture` duty runs
# claimless by design, which is exactly why `claim`'s duplicate warning stayed
# silent while a second `corona` appended rows during the pass that re-reported
# this problem, so a session id reachable only through `claim` would miss the
# duty that most needs it.
session_tag() {
  # `$$` is this script's pid, not a subshell's, so two concurrent invocations
  # get different values. Masked to 12 bits to keep the string readable; the
  # time fields carry the rest of the separation. Bound to a plain name first so
  # the arithmetic carries no `$`.
  local pid=$$ stamp
  stamp="$(date -u +%Y%m%d-%H%M%S)"
  printf '%s-%03x\n' "$stamp" "$(( pid % 4096 ))"
}

# The aurora vocabulary, in ONE place. `session`'s hint, `claim`'s refusal and
# the shape check below all read this variable instead of spelling the six names
# again -- a rule written twice is how `claim` and `lint` came to disagree about
# what "shares a file" means (see awk_overlap_fns), and this one is now load
# bearing rather than advisory.
AURORA_STEMS="borealis australis corona airglow substorm keogram"

# The shape `session` mints: <stem>.<8 digits>-<6 digits>-<3 hex>.
#
# In a variable because bash 3.2 requires the right-hand side of `=~` to be
# UNQUOTED, and an inline brace-heavy regex there reads badly. Quoting it would
# silently turn the match into a literal-string comparison, which is exactly the
# class of failure this check exists to catch, so do not "tidy" it.
SESSION_ID_RE='^[A-Za-z][A-Za-z0-9_-]*\.[0-9]{8}-[0-9]{6}-[0-9a-f]{3}$'

# Does this owner string name SOMEBODY? (TOOL-28, D53.)
#
# Two accepted shapes, deliberately independent of each other:
#   1. a vocabulary name, bare or suffixed -- D33 keeps the suffix OPTIONAL, so
#      `airglow` stays as legal as `airglow.20260807-101500-1f3`;
#   2. anything carrying a minted session tag, whatever its stem -- because
#      `session <stem>` mints for any stem, and a `claim` that refused what
#      `session` had just printed would be a tool arguing with itself. A minted
#      id also names a RUN, which is the property the owner column needs.
#
# What is left over is the target: `deck-397636`, `me`, `agent`, `tester` --
# strings that identify nobody and that nothing in this script refused before.
# The vocabulary is therefore a convenience, not a cage: a seventh name is one
# `session seventh` away from being claimable.
owner_names_somebody() { # owner_names_somebody <owner-string>
  local who="${1:-}" stem s
  [[ -n "$who" ]] || return 1
  [[ "$who" =~ $SESSION_ID_RE ]] && return 0
  stem="$(stem_of "$who")"
  for s in $AURORA_STEMS; do
    [[ "$stem" == "$s" ]] && return 0
  done
  return 1
}

# Record the id `session` just minted, so a later `claim` can be handed a real
# one without an environment variable surviving in between (TOOL-28, D53).
#
# The measurement this exists for, now made three times:
# `export AURORA_AGENT="$(./scripts/task.sh session <stem>)"` in one tool call
# reads EMPTY in the next (2026-08-07 twice, under australis and borealis;
# 2026-08-08 again under borealis, with `env` showing no AURORA variable and the
# shell pid changed between calls). The documented idiom cannot be complied with
# in some harnesses, so the id has to survive on disk instead.
#
# One file per STEM, overwritten: the file count is bounded by the vocabulary
# instead of growing with sessions, and two agents are required to use different
# stems, so no two ever write the same path and there is no append race.
#
# The directory ignores ITSELF -- a `.gitignore` holding `*`, written when it is
# created. A session record is per-working-tree scratch exactly like a claim
# lock, which the repo's own .gitignore already excludes; but that file belongs
# to no task's `files:` column, so this directory carries its own rather than
# leaving every agent an untracked path in `git status` forever.
#
# EXCEPT when the record it would overwrite is still load bearing (IDEA-158's
# sibling `IDEA-151`, folded into TOOL-49). "Two agents must use different
# stems" is a rule, not a mechanism, and it was broken on 2026-08-08: `session
# substorm` clobbered the record of `substorm.20260808-164746-5d5` **while that
# id held `F1` live**, destroying the one thing that lets a holder recover its
# own id when the harness drops AURORA_AGENT -- the exact recovery D53 built
# this directory for. It was restored by hand; nothing would have noticed
# otherwise, and the next ownerless `claim` would have credited the wrong agent.
#
# So: when the stem's current record names a DIFFERENT id, and that id's stem is
# holding a live claim, the record stands and the caller is told. Warn rather
# than refuse -- an agent that died and came back under its own stem is a
# documented case (AGENTS.md, "ownership keys on the stem"), and refusing to
# mint would leave it unable to name a new run without abandoning ownership of
# its own claim. The mint still happens; only the shortcut is withheld, and the
# id is usable exactly as AGENTS.md says to use it: passed explicitly.
#
# Returns 1 -- not an error -- when it preserved instead of writing, because
# `session`'s closing hint promises the record and must stop promising it.
record_session() { # record_session <session-id>  -> 1 if the record was preserved
  local id="${1:-}" stem prior held hid howner
  [[ -n "$id" ]] || return 0
  mkdir -p "$SESSIONS" 2>/dev/null || return 0
  [[ -f "$SESSIONS/.gitignore" ]] || printf '*\n' > "$SESSIONS/.gitignore"
  stem="$(stem_of "$id")"

  if [[ -f "$SESSIONS/$stem" ]]; then prior="$(cat "$SESSIONS/$stem")"; else prior=""; fi
  if [[ -n "$prior" && "$prior" != "$id" ]]; then
    # Whether $prior holds claims is a BOARD question since D73, and with no
    # board the answer is unknown -- so preserve, which is the direction that
    # cannot destroy a holder's recovery record (the F1 incident this guard
    # exists for). A configured-but-unreachable board dies loudly inside
    # board_soft_sync instead, like every reader.
    if ! board_soft_sync; then
      echo >&2
      echo "warning: NOT overwriting .aurora/session/$stem: it names $prior," >&2
      echo "  and with no board remote nothing can check whether that session" >&2
      echo "  still holds a claim (D73). Preserving it is the safe side." >&2
      return 1
    fi
    # Keyed on the STEM, like every other ownership question here (D33): the
    # recorded id and the lock's owner are two sessions of one agent whenever
    # they share one, and it is the stem that `mine` and `release` will use.
    held="$(owner_other_claims "" "$prior")"
    if [[ -n "$held" ]]; then
      echo >&2
      echo "warning: NOT overwriting .aurora/session/$stem." >&2
      echo "  It names $prior, which is holding:" >&2
      while IFS=$'\t' read -r hid howner; do
        [[ -n "$hid" ]] || continue
        printf '    %-11s %s\n' "$hid" "$howner" >&2
      done <<< "$held"
      echo "  That record is how the holder recovers its id when the harness drops" >&2
      echo "  AURORA_AGENT (D53), so overwriting it destroys live data." >&2
      echo "  If $prior is NOT you, two agents are on one stem -- which AGENTS.md" >&2
      echo "  forbids because every guard here keys on it. Mint under an unused name." >&2
      return 1
    fi
  fi

  printf '%s\n' "$id" > "$SESSIONS/$stem"
  return 0
}

# Session ids recorded TODAY (UTC), one per line. No ordering is claimed, and
# none is needed: every caller either finds exactly one or refuses to choose.
#
# "Today" is a STRING comparison against the date the id already carries. An age
# in hours would need `date -d` (GNU) or `date -j -f` (BSD) and this script has
# never needed time arithmetic; bash 3.2 on macOS is the portability floor, so it
# does not start needing it here. The cost is that crossing UTC midnight
# mid-session drops back to passing the id explicitly -- which is what AGENTS.md
# tells an agent to do anyway. It never degrades to a WRONG owner.
live_sessions() {
  local today f id
  today="$(date -u +%Y%m%d)"
  # An unquoted glob, so a directory that does not exist yields the literal
  # pattern and the -f test below skips it. Dotfiles are not matched, which is
  # how the .gitignore this directory carries stays out of the list.
  for f in "$SESSIONS"/*; do
    [[ -f "$f" ]] || continue
    id="$(cat "$f")"
    case "$id" in
      *".$today-"*) printf '%s\n' "$id" ;;
    esac
  done
  return 0
}

# ------------------------------------------------ the sessions namespace (D74)
#
# The BOARD's answer to "which sessions exist right now?", which live_sessions
# above cannot give: `.aurora/session/` is one file per stem in ONE working
# tree, so a session in another worktree (D75) or on another machine is
# invisible to it -- and since D75 every session works in its own worktree, so
# that is now the NORMAL case rather than the multi-machine one.
#
# That invisibility is what IDEA-147 measured: two agents ran under the stem
# `airglow` undetected, because the guards key on live CLAIMS and the second
# session held none (it had just released F1), and a whole session's
# measurement was re-derived from scratch.
#
# Read from the REF NAMES alone -- no cat-file, no blob parse. The id IS the
# ref name and already carries its stem and its UTC date, so the whole table
# costs one for-each-ref over refs the sync already fetched. That matters
# because nothing prunes this namespace: D74 ships visibility, not lifecycle,
# so the ref count grows by one per mint forever and a per-ref blob read would
# make every guard below scale with the repo's entire history of sessions.
#
# TODAY (UTC), by the same string comparison live_sessions uses and for the
# same reason: an age in hours needs `date -d` (GNU) or `date -j -f` (BSD) and
# bash 3.2 is this script's portability floor. Here the glob does the filtering
# inside git, so the cost is bounded at the source.
#
# "Recorded today" is as close to RUNNING as this namespace gets, and every
# message built on it says so instead of pretending otherwise: there is no
# session END event by design (D74, and TOOL-65's brief forbids inventing
# one), so a session that finished an hour ago still appears. The asymmetry is
# deliberate -- over-reporting a finished session costs one line of warning,
# under-reporting a live one cost the session IDEA-147 is written from.
SESSIONS_TODAY=""
SESSIONS_TODAY_LOADED=0
board_sessions_today() {
  local today ref
  if [[ "$SESSIONS_TODAY_LOADED" -eq 0 ]]; then
    SESSIONS_TODAY_LOADED=1
    # Soft: a boardless checkout (CI, a fresh clone) has no sessions to report
    # and must not die for asking, exactly like `lint`'s mint block. A
    # CONFIGURED but unreachable board still dies inside board_soft_sync, like
    # every other reader (D73) -- no guard here guesses from local leftovers.
    if board_soft_sync; then
      today="$(date -u +%Y%m%d)"
      while IFS= read -r ref; do
        [[ -n "$ref" ]] || continue
        SESSIONS_TODAY="$SESSIONS_TODAY${ref##*/}
"
      done < <(git -C "$ROOT" for-each-ref --format='%(refname)' \
                 "$BOARD_TRACK/sessions/*.$today-*" 2>/dev/null)
    fi
  fi
  if [[ -n "$SESSIONS_TODAY" ]]; then printf '%s' "$SESSIONS_TODAY"; fi
  return 0
}

# Today's sessions sharing <who>'s stem, minus <who>'s own id. One per line.
#
# Keyed on the stem for the reason every ownership question here is (D33): the
# stem is what `mine`, `release` and stale-claim takeover split on, so two
# sessions sharing one are one agent to all of them -- which is precisely why
# two agents must not share a stem, and why this is worth a warning.
#
# A caller who claimed under a BARE stem excludes nothing, because no session
# id equals a bare name; the warning says so rather than hiding the list.
other_sessions_on_stem() { # other_sessions_on_stem <who>
  local who="${1:-}" stem sid
  stem="$(stem_of "$who")"
  [[ -n "$stem" ]] || return 0
  while IFS= read -r sid; do
    [[ -n "$sid" ]] || continue
    [[ "$sid" != "$who" ]] || continue
    [[ "$(stem_of "$sid")" == "$stem" ]] || continue
    printf '%s\n' "$sid"
  done < <(board_sessions_today)
  return 0
}

# The task ids one SESSION holds, comma separated, empty when it holds none.
#
# EXACT match on the owner string, not the stem: the question every caller
# asks is "does this session, the one on this line, hold anything?" -- and a
# stem match would credit an earlier run's claim to a session that never made
# it, which is the misattribution the whole session-id scheme exists to end.
session_claim_ids() { # session_claim_ids <session-id>
  local sid="${1:-}" id owner out=""
  board_sync
  while IFS=$'\t' read -r id owner _started _epoch; do
    [[ -n "$id" ]] || continue
    [[ "$owner" == "$sid" ]] || continue
    out="$out, $id"
  done <<< "$CLAIM_TABLE"
  printf '%s\n' "${out#, }"
  return 0
}

# How a session is labelled wherever one is listed. One copy: `claim`'s warning
# and `mine`'s listing must not drift into disagreeing about what "no claim"
# looks like.
session_label() { # session_label <session-id>
  local held; held="$(session_claim_ids "$1")"
  if [[ -n "$held" ]]; then printf 'holds %s\n' "$held"; else printf 'no claim\n'; fi
  return 0
}

# How many, without a pipeline whose exit status `set -e` would inspect.
count_lines() { # count_lines <text>
  if [[ -z "${1:-}" ]]; then echo 0; else printf '%s\n' "$1" | wc -l | tr -d ' '; fi
}

# The advice both owner refusals end with. One copy: the two cases differ in
# what went wrong, never in what to do about it.
agent_id_help() {
  local live id
  echo "  Mint an id -- it needs no claim and creates none:" >&2
  echo "    ./scripts/task.sh session <stem>" >&2
  echo "  then pass the printed id to claim EXPLICITLY:" >&2
  echo "    ./scripts/task.sh claim <id> <that id>" >&2
  echo "  A bare vocabulary name is also accepted: $AURORA_STEMS." >&2
  echo "  Two concurrent agents must not share one stem." >&2
  live="$(live_sessions)"
  if [[ -n "$live" ]]; then
    echo "  Sessions recorded today (yours is one of these):" >&2
    while IFS= read -r id; do
      echo "    $id" >&2
    done <<< "$live"
  fi
  return 0
}

owner_of()   { claim_field "$1" 2; }
claimed_at() { claim_field "$1" 3; }

# Is this claim older than STALE_AFTER_SECS? Advisory, printed by `status` and
# `claims` (MIGRATION.md section 5 requires staleness to be VISIBLE, since a
# ref cannot be inspected the way a lock directory could). Epoch 0 -- a blob
# without the field, e.g. one seeded from a pre-D73 lock -- reads as stale,
# which errs toward prompting a human to look.
claim_is_stale() { # claim_is_stale <id>
  local epoch now
  epoch="$(claim_field "$1" 4)"
  case "$epoch" in *[!0-9]*|'') epoch=0 ;; esac
  now="$(date +%s)"
  [[ $(( now - epoch )) -gt "$STALE_AFTER_SECS" ]]
}

# Keep the snapshot truthful after this process's own writes, without paying a
# second fetch: claim adds its row, done/release drop theirs. Subshells
# inherit the result; nothing propagates back, which is fine -- every command
# that WRITES does so from the parent shell.
claim_table_add() { # claim_table_add <id> <owner> <started> <epoch>
  CLAIM_TABLE="$CLAIM_TABLE$1	$2	$3	$4
"
  CLAIM_IDS="$CLAIM_IDS$1 "
}
claim_table_drop() { # claim_table_drop <id>
  local line rebuilt=""
  while IFS= read -r line; do
    [[ -n "$line" ]] || continue
    case "$line" in "$1	"*) continue ;; esac
    rebuilt="$rebuilt$line
"
  done <<< "$CLAIM_TABLE"
  CLAIM_TABLE="$rebuilt"
  CLAIM_IDS="${CLAIM_IDS/ $1 / }"
}

# Who is running this command -- resolved the way `claim` resolves it, but
# WITHOUT ever refusing (TOOL-40).
#
# The three sources and their order are `claim`'s: the explicit argument, then
# $AURORA_AGENT, then the one session recorded today. The refusal is where the
# two part company, and deliberately. `claim` must refuse an unresolvable caller
# (D53), because the string it cannot resolve is about to become a lock's owner
# and a lock owned by nobody defeats `mine`, the duplicate-stem warning and
# stale-claim takeover at once. `done` and `release` act on a claim that ALREADY
# has an owner: failing to name the caller costs one advisory warning, so
# refusing would block a completion over an environment variable the harness
# dropped.
#
# Empty output means "unknown", and every caller must treat that as silence.
resolve_caller() { # resolve_caller [explicit]
  local who="${1:-${AURORA_AGENT:-}}" live
  if [[ -z "$who" ]]; then
    live="$(live_sessions)"
    # Exactly one, or nothing. Two recorded sessions is this repo's normal
    # state and nothing on disk says which is yours, so picking one would
    # invent a mismatch as readily as it would hide one -- and this caller has
    # no user to ask, unlike `claim`, which stops and lists them.
    if [[ "$(count_lines "$live")" -eq 1 ]]; then
      who="$live"
    fi
  fi
  printf '%s\n' "$who"
  return 0
}

# Say so when `done` or `release` is about to finish or hand back a claim that
# belongs to a DIFFERENT agent (TOOL-40). Advisory in every case: it reports,
# and never changes what happens.
#
# The gap it closes: since D53 `claim` checks identity, while these two read no
# owner at all, so a mistyped id silently completes another agent's task --
# their lock disappears, a completion marker lands, and the first they hear of
# it is `done` telling them the row is already finished.
#
# Why it must never refuse: stale-claim takeover is the repo's ONLY documented
# recovery from an agent that died mid-task (AGENTS.md and the
# task-coordination skill both say "confirm with the user, then release and
# re-claim"), and it is performed by definition by an agent that does not hold
# the lock. A refusal here would trade the recovery path for the typo.
#
# Why the STEM and not the session id (D33): an agent that died and came back
# holds its previous session's claim, and keeping that working is exactly why
# `mine`, `release` and `done` split at the first dot. Comparing full ids would
# fire on every one of those, and a warning that fires on the normal case is a
# warning nobody reads.
#
# The owner is passed in rather than read here, because both callers destroy the
# lock and only one of them can warn before doing so.
warn_foreign_claim() { # warn_foreign_claim <id> <lock-owner> <caller> <gerund>
  local id="$1" owner="$2" who="$3" gerund="$4"
  # An unknown caller says NOTHING. Resolution fails whenever the harness
  # dropped AURORA_AGENT and two or more sessions were recorded today, which is
  # the common case here; a "who are you?" note on every completion would train
  # the reader to skip exactly the lines below.
  [[ -n "$who" ]] || return 0
  [[ -n "$owner" && "$owner" != "unknown" ]] || return 0
  if [[ "$(stem_of "$owner")" == "$(stem_of "$who")" ]]; then
    return 0
  fi
  echo >&2
  echo "warning: '$id' is claimed by $owner, not by you." >&2
  echo "  You are $who -- stem '$(stem_of "$who")', theirs is '$(stem_of "$owner")'." >&2
  echo "  $gerund it anyway: taking over a stale claim is the documented" >&2
  echo "  recovery in AGENTS.md, so this is a warning and never a refusal." >&2
  echo "  If you meant a different id, that agent has just lost their claim" >&2
  echo "  and nothing else will tell them -- say so on the board." >&2
  return 0
}

# Unmet dependencies, space separated. Empty means ready.
unmet_deps() {
  local deps; deps="$(deps_of "$1")"
  # Not the TOOL-1 hazard: this conditional is not terminal. When it is false
  # execution deliberately falls through to the loop below.
  [[ "$deps" == "-" ]] && return 0
  local d out=""
  IFS=',' read -ra arr <<< "$deps"
  for d in "${arr[@]}"; do
    is_done "$d" || out="$out $d"
  done
  echo "${out# }"
}

state_of() {
  local id="$1"
  if is_done "$id"; then echo "done"
  elif is_claimed "$id"; then echo "claimed"
  elif [[ -z "$(unmet_deps "$id")" ]]; then echo "available"
  else echo "blocked"
  fi
}

# One line, printed LAST (D41: warnings last), when this tree does not contain
# the integration line's tip -- landed work exists that this checkout cannot
# see except through the BOARD_DONE_IDS union. Advice differs by tree: the
# primary fast-forwards with `sync`; a workspace rebases at `land` and needs
# nothing now.
warn_if_behind() {
  local branch tip head n
  branch="$(integration_branch)" || return 0
  tip="$(board_branch_tip "$branch")" || tip=""
  [[ -n "$tip" ]] || return 0
  head="$(git -C "$ROOT" rev-parse --quiet --verify HEAD 2>/dev/null)" || return 0
  if git -C "$ROOT" merge-base --is-ancestor "$tip" "$head" 2>/dev/null; then
    return 0
  fi
  n="$(git -C "$ROOT" rev-list --count "$head..$tip" 2>/dev/null)" || n="?"
  echo >&2
  echo "note: the integration line ('$branch' on the board) has $n commit(s) this" >&2
  if in_linked_worktree; then
    echo "  tree does not contain. Nothing to do now: 'task.sh land' rebases" >&2
    echo "  across them when you finish." >&2
  else
    echo "  checkout does not contain. Fast-forward when convenient:" >&2
    echo "    ./scripts/task.sh sync" >&2
  fi
  return 0
}

# A task completed with --force despite failing verification. Surfaced on the
# board so a forced completion cannot quietly look like a clean one.
#
# PREDICATE: the trailing status IS the return value, so do NOT "fix" this by
# appending `return 0` the way the cmd_* functions do -- that would make every
# completed task report as forced. Same applies to is_done / is_claimed above.
was_forced() { [[ -f "$DONE/$1" ]] && grep -q '^forced: yes$' "$DONE/$1"; }

# --------------------------------------------------------------------- actions

# The board, with the DONE MAJORITY collapsed to one line (TOOL-73).
#
# Why the default flipped: completed rows only accumulate -- 154 of 174 when
# this landed -- and printing them cost a measured 32.8 KB (~8 k tokens) per
# call, re-billed as cache-read on every later turn of the session that ran
# it. That is the largest single trimmable slice of fixed agent context, and
# it grows with every task anyone finishes, forever. Nothing READS a done row
# to decide anything: `next` already filters to available, `show <id>` answers
# for one id, and the completion markers are the history. So the rows a
# session acts on print, and the rest becomes a count plus how to get them.
#
# `--full` restores the old dump verbatim -- it is the audit view, and the
# summary line names it so nobody has to know it exists beforehand. A FORCED
# completion (an overridden red gate) is deliberately not lost in the
# collapse: the ids are named inline, which is more visible than the flagged
# row ever was among 154 siblings.
cmd_status() {
  local full=0
  while [[ "$#" -gt 0 ]]; do
    case "$1" in
      --full) full=1; shift ;;
      *)
        echo "usage: scripts/task.sh status [--full]" >&2
        echo "  --full  list every done row too (default: one collapsed count)" >&2
        return 2 ;;
    esac
  done
  # The board first, is_done second: state_of consults the done UNION (local
  # markers plus markers at the board branch tip), and the union is empty
  # until a sync has run -- a stale checkout would otherwise print a landed
  # task as claimable in the rows above the first claimed one.
  board_sync
  # In the parent shell, before the loop: a $( ) around derived_wave inside
  # the loop would otherwise re-derive the whole table once per row (TOOL-329).
  derived_waves_prime
  # Ids are padded to 11, not 9: `RECUR-IDEAS` is 11 characters and used to break
  # every column to its right (IDEA-7, which was rejected as too small for a row
  # and delegated to whoever next edited this file). Widen this again, in all six
  # places at once, if a longer id ever appears.
  # The graph header (TOOL-400): nid is the closure input size ordered_rows
  # walked, printed because the 27G wedge was invisible for three hours
  # precisely because no output named it.
  graph_header
  printf '%-11s %-4s %-10s %s\n' "ID" "WAVE" "STATE" "DETAIL"
  printf '%-11s %-4s %-10s %s\n' "-----------" "----" "----------" "------"
  local id state detail
  local done_total=0 done_hidden=0 forced_ids=""
  while IFS=$'\t' read -r id _deps _files title; do
    state="$(state_of "$id")"
    case "$state" in
      done)
        done_total=$((done_total + 1))
        if was_forced "$id"; then
          forced_ids="${forced_ids:+$forced_ids, }$id"
          detail="[FORCED past a failing verify] $(brief_of "$title")"
        else
          detail="$(brief_of "$title")"
        fi
        # The collapse, and the ONLY place a row is withheld. Derived order
        # (D70) already sorts done rows last, so this is a truncation of the
        # tail rather than a re-sort: everything above prints untouched.
        if [[ "$full" -eq 0 ]]; then
          done_hidden=$((done_hidden + 1))
          continue
        fi ;;
      claimed)
        detail="[$(owner_of "$id") since $(claimed_at "$id")] $(brief_of "$title")"
        # Visible staleness (D73): a ref cannot be listed the way lock
        # directories could, so the board itself says when a claim has
        # outlived every claim ever measured here. Takeover is unchanged:
        # confirm with the user, `release`, re-claim.
        if claim_is_stale "$id"; then detail="[STALE? >24h] $detail"; fi ;;
      blocked)   detail="waiting on: $(unmet_deps "$id")" ;;
      available) detail="$(brief_of "$title")" ;;
    esac
    printf '%-11s %-4s %-10s %s\n' "$id" "$(derived_wave "$id")" "$state" "$detail"
  done < <(rows)
  # The count is the TRUE done total, not the number withheld: a reader who
  # wants "how far along is this board" must not have to add two numbers, and
  # under --full the two differ.
  if [[ "$done_hidden" -gt 0 ]]; then
    local noun="done rows"
    if [[ "$done_total" -eq 1 ]]; then noun="done row"; fi
    if [[ -n "$forced_ids" ]]; then
      echo "... plus $done_total $noun, FORCED past a failing verify: $forced_ids -- ./scripts/task.sh status --full lists them all"
    else
      echo "... plus $done_total $noun -- ./scripts/task.sh status --full lists them"
    fi
  fi
  warn_if_behind
  return 0
}

cmd_next() {
  local full=0
  while [[ "$#" -gt 0 ]]; do
    case "$1" in
      --full) full=1; shift ;;
      *)
        echo "usage: scripts/task.sh next [--full]" >&2
        echo "  --full  when nothing is available, list the done rows too" >&2
        return 2 ;;
    esac
  done
  # Same reason as cmd_status: the done union answers only after a sync.
  board_sync
  # Parent-shell prime, cmd_status's reason (TOOL-329).
  derived_waves_prime
  local id found=0
  while IFS=$'\t' read -r id _deps files title; do
    if [[ "$(state_of "$id")" == "available" ]]; then
      found=1
      # The wave printed is the depth derived on read (TOOL-340): there is no
      # stored numeral -- the column already drifted once into a false
      # "blocked at wave 36" premise -- so the pick list prints the recomputed
      # depth, which is the number the claiming session is claiming against.
      echo "$id (wave $(derived_wave "$id"))  --  $(brief_of "$title")"
      echo "        files: $files"
    fi
  done < <(rows)
  if [[ "$found" -eq 0 ]]; then
    echo "NOTHING AVAILABLE"
    echo
    echo "Every task is done, claimed by another agent, or blocked on unfinished"
    echo "dependencies. Do NOT invent work and do NOT take a claimed task."
    echo "Report the board to the user and ask what to do next."
    echo
    # The frontier, not the archive (TOOL-73): this fallback is what an idle
    # board prints, which is most of the time, and it used to re-print the
    # whole table -- the done majority twice in one command when `status`
    # followed. Collapsed, it shows exactly the rows that can change state:
    # who holds what, and what each blocked row waits on.
    if [[ "$full" -eq 1 ]]; then cmd_status --full; else cmd_status; fi
    return 3
  fi
  warn_if_behind
  return 0
}

# -------------------------------------------------------------------- roadmap
#
# The structured roadmap dataset (TOOL-386): ONE emission of everything the
# show-roadmap skill renders — the graph rows (id, wave, state, dependent
# count, unblocking edges), the pins, the counts, and the critical path.
# The derivation is the one this script already owns: the wave table is
# derived_waves (the same Kahn walk status prints), the states are state_of,
# and the dependents/unblocking edges come from the same dep fields
# ordered_rows reads — no second graph computation lives anywhere else, which
# is the whole TOOL-385 one-parser rule applied to a new surface. The skill
# formats; it never re-derives.
#
# Blocks, in order, each introduced by a `## <name>` header so the renderer
# splits on a stable anchor rather than on blank lines:
#   ## counts      done/notdone/available/blocked/claimed totals
#   ## pins        the pins file verbatim (minus comments), in its own order
#   ## critical-path   the longest serial chain among NOT-done rows (below)
#   ## unblock     each available row and the not-done rows doing it frees
#   ## rows        every row, board order, with its live unblocking edges
#
# The critical path is the transitive chain bounding the schedule: the
# longest dep chain through not-done rows, each link chosen as the dep with
# the greatest downstream depth. Computed HERE, not in the skill, because it
# is a pure function of the same graph the waves already walk. Cost is
# O(rows × deps) against the primed wave table — the same number status
# derives in one awk pass.
cmd_roadmap() {
  while [[ "$#" -gt 0 ]]; do
    case "$1" in
      *) echo "usage: scripts/task.sh roadmap" >&2
         echo "  Read-only: the graph dataset the show-roadmap skill renders." >&2
         return 2 ;;
    esac
  done
  # Same order as cmd_status: the board first so state_of's done union and the
  # claim table are this command's snapshot, then the wave table primed in the
  # PARENT shell (TOOL-329) rather than re-derived per row.
  board_sync
  derived_waves_prime
  # The done union the awk pass classifies with is BOTH halves of is_done's
  # union: BOARD_DONE_IDS (the board tip's markers, primed by board_sync)
  # plus THIS tree's marker directory. status gets the union for free by
  # asking is_done per row; the single awk pass needs it as data, and a
  # board-only list would re-offer every locally-done row as available --
  # the same split-brain D75 closed for completions, one surface over.
  local done_list="$BOARD_DONE_IDS" f
  for f in "$DONE"/*; do
    [[ -e "$f" ]] || continue
    done_list="$done_list${f##*/} "
  done

  # The WHOLE dataset in ONE awk pass over the cached `rows` emission (one
  # graph read per process, by design): states counted, reachability closed
  # once with the same Warshall pass ordered_rows sorts with, and the
  # critical path walked by max-wave descent. Doing it in awk rather than a
  # per-row bash loop is the TOOL-329 lesson verbatim: a $( ) subshell per
  # row re-reads every fragment per row, and the 478-row board made that
  # shape cost minutes where one pass costs nothing.
  #
  # Inputs handed to awk as -v so the shell never re-quotes row data:
  #   done_list   the done union (board tip's markers + this tree's, above)
  #   claim_ids   the CLAIM_IDS snapshot, so claimed beats blocked the way
  #               state_of answers it
  #   pins_list   the pins file verbatim minus comments, its own order
  # The wave table is fed as a FILE, not a -v: a -v value cannot carry a
  # literal newline (BSD awk refuses "newline in string"), and the table is
  # one "<id> <depth>" line per row. /dev/stdin before the process
  # substitution is the same pipe rows() feeds after it.
  local waves pins_list=""
  waves="$(derived_waves)"
  if [[ -f "$PINS" ]]; then
    pins_list="$(grep -v -e '^#' -e '^[[:space:]]*$' "$PINS" | tr '\n' ' ')" || pins_list=""
  fi
  printf '%s\n' "$waves" | awk -F'\t' \
    -v done_list="$done_list" \
    -v claim_ids="$CLAIM_IDS" \
    -v pins_list="$pins_list" '
    # Two inputs: FILENAME "-" is the wave table (space-separated
    # "<id> <depth>"), the process substitution is the rows emission,
    # tab-separated. FS is tab for rows() sake, so the wave lines are
    # split on the space by hand.
    FILENAME == "-" {
      split($0, w, /[ \t]+/)
      wave[w[1]] = w[2] + 0
      next
    }
    BEGIN {
      ndn = split(done_list, dl, /[ \t]+/)
      for (i = 1; i <= ndn; i++) if (dl[i] != "") done[dl[i]] = 1
      ncl = split(claim_ids, cl, /[ \t]+/)
      for (i = 1; i <= ncl; i++) if (cl[i] != "") claimed[cl[i]] = 1
      npl = split(pins_list, pl, /[ \t]+/)
      np = 0
      for (i = 1; i <= npl; i++) if (pl[i] != "") { np++; pinorder[np] = pl[i] }
    }
    {
      id = $1; nid++; ids[nid] = id
      deps[id] = $2; title[id] = $4
      if (id in done) state[id] = "done"
      else if (id in claimed) state[id] = "claimed"
      else {
        # state_of says available exactly when every dep is done. unmet_deps
        # skips deps naming missing rows silently (a lint finding, not a
        # blocker); this pass does the same so the two surfaces agree.
        unmet = 0
        if (deps[id] != "-" && deps[id] != "") {
          n = split(deps[id], d, ",")
          for (j = 1; j <= n; j++) {
            dep = d[j]
            gsub(/^[ \t]+/, "", dep); gsub(/[ \t]+$/, "", dep)
            if (dep == "" || dep == "-") continue
            if (!(dep in done)) unmet = 1
          }
        }
        state[id] = unmet ? "blocked" : "available"
      }
      cnt[state[id]]++
    }
    END {
      # Reverse adjacency over the NOT-done subgraph (TOOL-395: this was the
      # ordered_rows Warshall pass "verbatim"; the board order no longer
      # builds any closure, so the comment that made this a deliberate copy
      # is obsolete -- what matters is that "what claiming X frees" is the
      # true transitive dependent set, which the reverse BFS below computes
      # in O(n*e) with one visited-set per source, linear memory, instead of
      # an O(n^3) reach[ii,jj] array that does not shrink).
      for (i = 1; i <= nid; i++) {
        id = ids[i]
        if (id in done) continue
        if (deps[id] == "-" || deps[id] == "") continue
        n = split(deps[id], d, ",")
        for (j = 1; j <= n; j++) {
          dep = d[j]
          gsub(/^[ \t]+/, "", dep); gsub(/[ \t]+$/, "", dep)
          if (dep == "" || dep == "-" || (dep in done) || !(dep in deps)) continue
          if (dep == id) continue
          radj[dep] = radj[dep] " " id
        }
      }
      # dependents[x]: the not-done rows that transitively depend on x, in
      # board order (the order ids[] arrived in -- rows() IS the board).
      # One reverse BFS per live source x over radj[]; membership is recorded
      # in indep[] and the emission walks ids[] so the order matches the
      # board exactly as the old reach-matrix scan did.
      for (i = 1; i <= nid; i++) {
        id = ids[i]
        if (id in done) continue
        delete indep
        qh = 1; qt = 0
        nr = split(radj[id], rl, /[ \t]+/)
        for (r = 1; r <= nr; r++) if (rl[r] != "" && !(rl[r] in indep)) { indep[rl[r]] = 1; que[++qt] = rl[r] }
        while (qh <= qt) {
          cur = que[qh++]
          nr = split(radj[cur], rl, /[ \t]+/)
          for (r = 1; r <= nr; r++) if (rl[r] != "" && !(rl[r] in indep)) { indep[rl[r]] = 1; que[++qt] = rl[r] }
        }
        for (j = 1; j <= nid; j++) {
          o = ids[j]
          if ((o in done) || o == id) continue
          if (o in indep) {
            dependents[id] = dependents[id] " " o
            frees[id]++
          }
        }
        sub(/^ /, "", dependents[id])
      }

      print "## counts"
      # The input size FIRST, as a comment (TOOL-400): nid is the graph this
      # walk read, and the 27G wedge was invisible because no output named it.
      # A `#` line is presentation the renderer already skips, never a field
      # of the row schema -- the dataset contract (TOOL-386) is untouched.
      printf "# graph: %d rows (%d live, %d done)\n", nid, nid - cnt["done"], cnt["done"] + 0
      printf "done\t%d\n", cnt["done"] + 0
      printf "notdone\t%d\n", cnt["available"] + cnt["blocked"] + cnt["claimed"]
      printf "available\t%d\n", cnt["available"] + 0
      printf "blocked\t%d\n", cnt["blocked"] + 0
      printf "claimed\t%d\n", cnt["claimed"] + 0
      print ""

      print "## pins"
      for (i = 1; i <= np; i++) print pinorder[i]
      print ""

      # The critical path: the longest serial chain among NOT-done rows.
      # The derived wave IS longest-path depth through the whole graph
      # (TOOL-340), so the chain is read off by starting at the deepest
      # not-done row and descending, each step the not-done dep with the
      # greatest wave. No relaxation of its own -- the wave table already
      # paid for the longest-path computation once.
      print "## critical-path"
      start = ""; maxw = -1
      for (i = 1; i <= nid; i++) {
        id = ids[i]
        if (id in done) continue
        if (wave[id] + 0 > maxw) { maxw = wave[id] + 0; start = id }
      }
      cur = start
      while (cur != "") {
        print cur
        best = ""; bestw = -1
        if (deps[cur] != "-" && deps[cur] != "") {
          n = split(deps[cur], d, ",")
          for (j = 1; j <= n; j++) {
            dep = d[j]
            gsub(/^[ \t]+/, "", dep); gsub(/[ \t]+$/, "", dep)
            if (dep == "" || dep == "-" || (dep in done) || !(dep in deps)) continue
            if (wave[dep] + 0 > bestw) { bestw = wave[dep] + 0; best = dep }
          }
        }
        cur = best
      }
      print ""

      print "## unblock"
      for (i = 1; i <= nid; i++) {
        id = ids[i]
        if (state[id] == "available") printf "%s\t%s\n", id, dependents[id]
      }
      print ""

      print "## rows"
      print "id\twave\tstate\tfrees\tdependents\ttitle"
      for (i = 1; i <= nid; i++) {
        id = ids[i]
        t = title[id]
        # brief_of is a shell function; the brief rule duplicated here
        # would be a second copy of one rule. Print the FULL title -- the
        # skill truncates for display, and the dataset stays lossless.
        gsub(/\t/, " ", t)
        printf "%s\t%d\t%s\t%d\t%s\t%s\n", \
          id, wave[id] + 0, state[id], frees[id] + 0, dependents[id], t
      }
    }
  ' - <(rows)
  warn_if_behind
  return 0
}

# ------------------------------------------------------------------------ lint
#
# Nothing used to check the graph itself (TOOL-7). The task-proposal skill asked
# every filing agent to run two awk one-liners by hand; all three problems with
# that were measured against the live file rather than assumed:
#
#   1. The overlap snippet was adjacent-pairs-only. It sorted `file<TAB>id` and
#      compared each line with the previous one, so for a file owned by n rows it
#      reported n-1 of the n(n-1)/2 pairs. That is not an academic gap: `TOOL-1`
#      is unordered against THREE other owners of this very file, and the
#      hand-audit that promoted this task found only one of them.
#   2. It compared exact strings, so a row owning a directory was invisible.
#   3. It proved nothing on its own -- it printed 18 overlaps and left a human to
#      trace a dep path for each, which is the step that gets skipped.
#
# So the dep path is computed TRANSITIVELY here and every pair is checked. What
# this deliberately does NOT do: gate `done` (graph incoherence is usually not
# the finishing agent's doing -- IDEA-17 is the open question there), and it does
# not look at row ORDER, which is the priority signal and a human judgement.
#
# TOOL-8 added the second half: `.aurora/ideas.d/`, the queue task rows come
# from (one row per file since D69, like the graph itself), which until then
# nothing in scripts/ or .github/ read at all -- the only
# check that existed was an awk one-liner the idea-capture skill asked agents to
# run by hand, which is the exact arrangement TOOL-7 was promoted to end.
#
# Scoped to DETECTION, not prevention. IDEA-24 names a write race (finishing
# agents append holding no claim while RECUR-IDEAS rewrites columns holding one),
# and a shell script cannot prevent an agent writing a whole file from a stale
# buffer -- a lock only helps if the writer opts in, which is what the skill
# already asks for. But ids are never reused, so a dropped row leaves a HOLE, and
# the hole is still there tomorrow. `idea-gap` is therefore the load-bearing
# check here: it is the only one that catches the failure IDEA-24 is about.
#
# The three input files are read in ONE awk pass so the waiver mechanism is
# shared rather than reimplemented (D12, and TOOL-7's own note names "any later
# ideas.tsv field check" as the intended second consumer of its syntax). PLAN.md
# is read for its decision log only, and deliberately never parsed for waivers:
# it contains a literal `# lint-waive:` line inside a fenced example block.
awk_lint_body() {
  cat <<'AWK'
BEGIN {
  FS = "\t"
  nrow = 0; nid = 0; nfind = 0; nwaive = 0
  nirow = 0; nidea = 0; nopen = 0; ndecide = 0; maxidea = 0; topopen = ""
  # Waivable check names. A typo in a waiver would otherwise silently waive
  # nothing, which is the same broken-window failure the waiver exists to avoid.
  known["overlap"]  = 1   # two rows own the same file with nothing ordering them
  known["fields"]   = 1   # not FOUR tab-separated fields (TOOL-340: no wave column)
  known["id"]       = 1   # duplicate id
  known["dep"]      = 1   # deps names a row that does not exist
  known["cycle"]    = 1   # dependency cycle
  known["waiver"]   = 1   # a malformed waiver line
  known["fragment"] = 1   # fragment file and its row disagree (D69)
  known["pin"]      = 1   # .aurora/pins names a done or unknown row (D70)
  # idea checks, prefixed on purpose: a waiver keys on the check name plus its
  # args, and `fields`/`id` would otherwise mean two different things in two
  # different queues -- both directories hold a fragment named by one id.
  known["idea-fields"]   = 1   # not five tab-separated fields
  known["idea-id"]       = 1   # duplicate id, or one that is not IDEA-<n>
  known["idea-gap"]      = 1   # a hole in the id sequence: a row lost to IDEA-24
  known["idea-status"]   = 1   # status outside the five-word vocabulary
  known["idea-outcome"]  = 1   # outcome contradicts status
  known["idea-promoted"] = 1   # promoted to a task id that does not exist
  known["idea-settled"]  = 1   # settled citing a decision that does not exist
  known["idea-fragment"] = 1   # fragment file and its row disagree (D69)
  known["mint-stale"]    = 1   # a minted id abandoned without a row (TOOL-51's case)

  # Burn-block display cap (TOOL-347). The records are permanent by design
  # (TOOL-52/80) and ALL are still read -- the cap is on how many the queue
  # block PRINTS, because the block rides the D18 report every session pastes.
  # A named constant, not an inline literal: the queue's growth rate is the
  # thing being tuned, so the next adjustment is a one-line edit (D12).
  BURN_PRINT_MAX = 20

  vocab["open"]     = 1
  vocab["promoted"] = 1
  vocab["rejected"] = 1
  vocab["decide"]   = 1
  vocab["settled"]  = 1

  # Mint records nothing has landed, `id,by,at` joined by ';' (TOOL-52); the
  # landed ones were dropped before packing, so membership in mintby MEANS
  # never-filed. Comma and semicolon are single-character LITERAL separators
  # to every awk -- unlike `|`, which some split() implementations read as a
  # regex alternation (see bad_correction). Declaration order is kept in
  # mintids, exactly as wlist keeps waiver order: `for (k in ...)` walks an
  # awk hash in an unspecified order, and a diagnostic that reorders itself
  # between runs is one nobody can diff.
  nmintids = 0
  nmint = split(minted, marr, ";")
  for (i = 1; i <= nmint; i++) {
    if (split(marr[i], mp, ",") >= 3 && mp[1] != "") {
      nmintids++
      mintids[nmintids] = mp[1]
      mintby[mp[1]] = mp[2]
      mintat[mp[1]] = mp[3]
    }
  }

  # Burn records (TOOL-80), `id,by,at,reason` joined by ';' -- the same packing
  # and the same separator reasoning as the mint records above, one field
  # longer. A burn is the agent SAYING a reservation was abandoned on purpose,
  # so the blocks below report it as burned instead of finding against it. That
  # is what makes the burn recordable on the day it happens: a lint-waive line
  # written then matches no finding and is itself stale-waiver red, so before
  # this the burn was always owed to a later, uninvolved session (measured
  # 2026-08-11 on TOOL-70/71/72; TOOL-81 exists to absorb that one by hand).
  nb = split(burned, barr, ";")
  for (i = 1; i <= nb; i++) {
    if (split(barr[i], bp, ",") >= 4 && bp[1] != "") {
      burnby[bp[1]] = bp[2]
      burnat[bp[1]] = bp[3]
      burnwhy[bp[1]] = bp[4]
    }
  }

  # Done markers. Two readers, and only two: the stale-pin check (D70), where a
  # pin on a done row is dead weight only this pass can report, and the overlap
  # pair loop (TOOL-96), which skips a pair either of whose rows is done --
  # such a pair can no longer put two agents in one file, so its finding is
  # noise. Every other row check is state-blind on purpose: a done row's
  # fields, id and deps lint like any other row's, because a malformed
  # row that nobody will claim again is still a row every reader must parse.
  ndn = split(done_list, dna, /[ \t]+/)
  for (i = 1; i <= ndn; i++) if (dna[i] != "") donemap[dna[i]] = 1
}

# Key a finding so a waiver can name it. `overlap` is symmetric, so its two ids
# are sorted: a waiver must not depend on which order the lint happened to walk
# the rows in.
function fkey_of(check, args,   a, b, n, m, i, t, s) {
  n = split(args, a, /[ \t]+/)
  # Compact first. split() on a string with leading whitespace yields an empty
  # first token, which would leave `overlap B A` at three tokens and silently
  # skip the sort below -- so the waiver would only match the order the lint
  # happened to print. The selftest caught exactly that.
  m = 0
  for (i = 1; i <= n; i++) if (a[i] != "") { m++; b[m] = a[i] }
  if (check == "overlap" && m == 2 && b[1] > b[2]) { t = b[1]; b[1] = b[2]; b[2] = t }
  s = check
  for (i = 1; i <= m; i++) s = s " " b[i]
  return s
}

# Findings are buffered, not printed: waiver lines may appear anywhere in the
# file, including after the row a finding is about. GRP is the reporting section
# ("graph" or "ideas"), set by the file dispatch below and by END before each
# block of cross-row checks, so the two summary lines can count their own.
function add(check, args, msg) {
  nfind++
  fchk[nfind] = check
  fgrp[nfind] = GRP
  fkey[nfind] = fkey_of(check, args)
  fmsg[nfind] = msg
}

function trim(s) { gsub(/^[ \t]+/, "", s); gsub(/[ \t]+$/, "", s); return s }

function abbrev(s) { gsub(/\t/, "<TAB>", s); return substr(s, 1, 60) }

function clip(s, n) { if (length(s) <= n) return s; return substr(s, 1, n) " [...]" }

# D34's correction form, as one predicate so `open` and non-`open` rows cannot
# drift apart on what a correction looks like.
#
# An outcome is ' || '-separated segments. `all_must_be` selects which rows are
# being judged: an open row has no verdict, so EVERY segment must be a
# correction; a row that left the queue keeps segment 1 as its verdict, because
# the `promoted` and `settled` checks read the first token of the outcome and a
# leading correction would hide the task id or the D<n> from them.
#
# A correction is `corrected <YYYY-MM-DD> by <agent>: <what changed>`. The date
# and the agent are not decoration -- D33 established that a bare stem cannot say
# WHICH run wrote something, and a correction whose author and date are unknown
# is exactly the unattributable claim the form exists to replace. The text after
# the colon must be non-empty for the same reason a rejection may not be blank.
#
# Returns "" when the outcome is well formed, or a human sentence naming the
# first bad segment. Never returns a finding itself -- the caller decides which
# check name it belongs to.
function bad_correction(s, all_must_be,   n, seg, i, start, part, rest, at, pos) {
  # Split on the LITERAL ' || ' with index(), never split()/regex: `|` is the
  # alternation metacharacter, so `split(s, seg, " || ")` reads as "space, or
  # empty, or space" and cuts the outcome at every word. Measured, not feared --
  # it did exactly that on the first run and reported 32 segments for IDEA-3.
  # Same reasoning `count_token` records for `.` a few hundred lines down.
  n = 0; at = 1
  while (1) {
    pos = index(substr(s, at), " || ")
    if (pos == 0) { seg[++n] = substr(s, at); break }
    seg[++n] = substr(s, at, pos - 1)
    at = at + pos + 3
  }
  start = all_must_be ? 1 : 2
  for (i = start; i <= n; i++) {
    part = trim(seg[i])
    if (part == "")
      return "segment " i " of " n " is empty"
    if (substr(part, 1, 10) != "corrected ")
      return "segment " i " of " n " does not begin `corrected ` (" clip(part, 40) ")"
    rest = substr(part, 11)
    if (rest !~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9] by /)
      return "segment " i " of " n " does not carry `<YYYY-MM-DD> by ` after `corrected ` (" clip(part, 40) ")"
    if (rest !~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9] by [^:]+: *[^ ]/)
      return "segment " i " of " n " names no agent, or says nothing after the colon (" clip(part, 40) ")"
  }
  return ""
}

function first_token(s,   a) { split(trim(s), a, /[ \t]+/); return a[1] }

# Word-wrap for the decide questions. They run to several hundred characters and
# a terminal-width dump is what makes a reader skip them, which is the whole
# failure D18 exists to correct.
function wrap(s, indent, width,   n, w, i, line, out) {
  n = split(s, w, /[ \t]+/)
  line = ""; out = ""
  for (i = 1; i <= n; i++) {
    if (line == "") line = w[i]
    else if (length(line) + 1 + length(w[i]) <= width) line = line " " w[i]
    else { out = out indent line "\n"; line = w[i] }
  }
  if (line != "") out = out indent line "\n"
  return out
}

# `--waivers`: name every waiver that actually suppressed a finding, in
# declaration order (IDEA-47, folded into TOOL-9).
#
# This exists so a test can assert WHICH findings are waived instead of HOW MANY.
# `task_selftest.sh` used to pin the real board's total at 3; `0.3b` waived a
# fourth overlap and the suite went red at 1 of 212 checks, in CI, for a change
# that was correct -- and the obvious repair, bumping 3 to 4, re-arms the same
# trap for the next legitimate waiver. A count cannot distinguish "one more
# reasoned waiver" from "the lint now waives everything"; a list can, because
# every entry names its key, its reason and the line that granted it.
#
# Only waivers in `used` are listed: a waiver matching nothing is stale, which is
# already a finding of its own, and calling it "in force" would be a lie.
function print_waivers(grp, label,   i, k, n) {
  if (show_waivers + 0 == 0) return
  n = 0
  for (i = 1; i <= nwlist; i++) {
    k = wlist[i]
    if (wgrp[k] != grp || !(k in used)) continue
    if (n == 0) printf "\n%s waivers in force:\n", label
    n++
    printf "  WAIVED  %s\n            granted at %s line %d -- %s\n",
      k, wsrc[k], wline[k], waiver[k]
  }
  if (n == 0) printf "\n%s waivers in force: none\n", label
  return
}

# Which section a finding belongs to, and -- for a fragment -- the short name
# findings report, computed once per file. Not a `next`: every rule below
# still runs. A file is a queue fragment when it sits under the matching
# directory (D69); everything else is graph-side except the idea fragments.
FNR == 1 {
  ISTASKF = (index(FILENAME, TASKSD) == 1)
  ISIDEAF = (index(FILENAME, IDEASD) == 1)
  FSHORT = FILENAME
  sub(/.*\//, "", FSHORT)
  if (ISTASKF) FSHORT = "tasks.d/" FSHORT
  if (ISIDEAF) FSHORT = "ideas.d/" FSHORT
  FROWS = 0
}
{ GRP = ISIDEAF ? "ideas" : "graph" }

# PLAN.md, for its decision log and nothing else. Dispatched FIRST and always
# `next`: PLAN.md documents the waiver syntax in a fenced code block, so letting
# it reach the rule below would report the example as a waiver naming the unknown
# check `<check>`.
FILENAME == PLANF {
  # `| D18 | ...` -- match/substr rather than split() on "|", because a
  # single-character split separator is treated as a literal by some awks and as
  # a regex (here, an empty alternation) by others. CI runs mawk, this machine
  # runs BSD awk, and a portability difference in a lint is a check that quietly
  # stops checking.
  if (match($0, /^\| D[0-9]+ \|/)) {
    dnum = substr($0, 3, RLENGTH - 4)
    gsub(/[ \t]/, "", dnum)
    dlog[dnum] = 1
  }
  next
}

# .aurora/ideas-archive.tsv (D42): the frozen queue. IDS ONLY, so the gapless
# check keeps the archive's ceiling as its floor -- a live row dropped by a
# stale whole-file write still leaves a hole. No other check runs here: the
# archive is history, and linting history re-reads what it was frozen to stop
# re-reading.
FILENAME == ARCHF {
  if ($0 ~ /^#/ || $0 ~ /^[ \t]*$/) next
  if ($1 ~ /^IDEA-[0-9]+$/) {
    anum = substr($1, 6) + 0
    iseen[anum] = 1
    if (anum > maxidea) maxidea = anum
  }
  next
}

# Waiver syntax, deliberately generic so a later check reuses it rather than
# inventing a second dialect (D12):
#     # lint-waive: <check> <args...>  -- reason
# Since D69 the lines live in .aurora/waivers, one file for both sections, so
# a waiver's SECTION comes from its check name (idea-* is the ideas queue's
# namespace) rather than from which file declared it.
/^#[ \t]*lint-waive:/ {
  src = "waivers"
  body = $0
  sub(/^#[ \t]*lint-waive:[ \t]*/, "", body)
  sep = index(body, "--")
  if (sep == 0) {
    add("waiver", src " " FNR, src " line " FNR ": lint-waive has no '-- <reason>'. A waiver nobody can date or justify is indistinguishable from a bug: " abbrev(body))
    next
  }
  args = trim(substr(body, 1, sep - 1))
  reason = trim(substr(body, sep + 2))
  if (args == "") { add("waiver", src " " FNR, src " line " FNR ": lint-waive names no check"); next }
  if (reason == "") { add("waiver", src " " FNR, src " line " FNR ": lint-waive for '" args "' has an empty reason"); next }
  split(args, wa, /[ \t]+/)
  if (!(wa[1] in known)) {
    add("waiver", src " " FNR, src " line " FNR ": lint-waive names unknown check '" wa[1] "' (a typo here waives nothing)")
    next
  }
  wg = (substr(wa[1], 1, 5) == "idea-") ? "ideas" : "graph"
  key = fkey_of(wa[1], substr(args, length(wa[1]) + 1))
  # Declaration order, so `--waivers` prints a stable list. `for (k in waiver)`
  # walks an awk hash in an unspecified order, and a diagnostic that reorders
  # itself between runs is one nobody can diff.
  if (!(key in waiver)) { nwlist++; wlist[nwlist] = key }
  waiver[key] = reason
  wline[key] = FNR
  wsrc[key] = src
  wgrp[key] = wg
  if (wg == "ideas") niwaive++; else nwaive++
  next
}

/^#/ { next }
/^[ \t]*$/ { next }

# A non-comment line in the waivers file is a waiver that lost its leading
# `#` -- it would otherwise be skipped in silence, which is a waiver that
# quietly waives nothing.
FILENAME == WAIVERSF {
  add("waiver", "waivers " FNR, "waivers line " FNR " is neither a comment nor blank -- a waiver is a '# lint-waive: ...' line: " abbrev($0))
  next
}

ISTASKF {
  FROWS++
  if (FROWS > 1) {
    add("fragment", FSHORT, FSHORT " holds more than one row -- one row per fragment (D69); every row past the first is invisible to the board")
    next
  }
  nrow++
  if (NF != 4) {
    add("fields", FSHORT, FSHORT " has " NF " tab-separated field(s), expected 4 (id/deps/files/title) -- the wave column is DERIVED on read since TOOL-340, so a row must not carry one: " abbrev($0))
    next
  }
  stem = FSHORT
  sub(/^tasks\.d\//, "", stem)
  sub(/\.tsv$/, "", stem)
  if ($1 "" != stem "")
    add("fragment", FSHORT, FSHORT " holds the row '" $1 "' -- the filename is the id every lookup reads (D69), so one of the two is wrong; rename the file or fix the row")
  if ($1 in seen) {
    add("id", $1, "duplicate id " $1 " in fragments " line[$1] " and " FSHORT)
    next
  }
  nid++
  ids[nid] = $1
  seen[$1] = 1; deps[$1] = $2; files[$1] = $3; line[$1] = FSHORT
  next
}

# .aurora/ideas.d/IDEA-<n>.tsv:  id <TAB> status <TAB> raised-by <TAB> idea <TAB> outcome
#
# The per-row checks only. Everything that needs another row or another file --
# id gaps, `promoted` naming a real task, `settled` citing a real decision --
# waits for END, so the check does not depend on the order the files were given.
ISIDEAF {
  FROWS++
  if (FROWS > 1) {
    add("idea-fragment", FSHORT, FSHORT " holds more than one row -- one row per fragment (D69); every row past the first is invisible to the queue")
    next
  }
  nirow++
  if (NF != 5) {
    add("idea-fields", FSHORT, FSHORT " has " NF " tab-separated field(s), expected 5 (id/status/raised-by/idea/outcome): " abbrev($0))
    next
  }
  iid = $1; ist = $2; ioc = $5
  if (iid !~ /^IDEA-[0-9]+$/) {
    add("idea-id", iid, FSHORT ": id '" iid "' is not IDEA-<n>, so the gap check that catches a lost row cannot see it")
    next
  }
  stem = FSHORT
  sub(/^ideas\.d\//, "", stem)
  sub(/\.tsv$/, "", stem)
  if (iid "" != stem "")
    add("idea-fragment", FSHORT, FSHORT " holds the row '" iid "' -- the filename is the id every lookup reads (D69), so one of the two is wrong; rename the file or fix the row")
  if (iid in iline) {
    add("idea-id", iid, "duplicate id " iid " in fragments " iline[iid] " and " FSHORT)
    next
  }
  iline[iid] = FSHORT
  nidea++
  iorder[nidea] = iid
  inum = substr(iid, 6) + 0
  iseen[inum] = 1
  if (inum > maxidea) maxidea = inum
  istat[iid] = ist
  iout[iid] = ioc
  itext[iid] = $4

  if (!(ist in vocab)) {
    add("idea-status", iid, iid " has status '" ist "', which is not one of open|promoted|rejected|decide|settled -- a typo here makes the row invisible to every grep, including the queue-depth count AGENTS.md asks every session to report")
    next
  }
  icount[ist]++
  if (ist == "open") {
    nopen++
    if (topopen == "") topopen = iid
    # D34: an open row MAY carry corrections, and nothing else. The old rule was
    # `must be '-'`, which is why a pass that found a row's premise spent had to
    # eject the row to say so -- and why every later pass re-measured the same
    # rot. What that rule was really protecting against is a half-filled VERDICT
    # reading as triaged, so the narrowing keeps the verdict illegal and lets the
    # correction through. `bad_correction` returns "" when every segment is well
    # formed; an unstructured note is still a finding, on purpose.
    if (ioc != "-") {
      why = bad_correction(ioc, 1)
      if (why != "")
        add("idea-outcome", iid, iid " is open but its outcome is neither '-' nor a correction: " why ". An open row has no verdict yet, and a half-filled one reads as triaged -- a correction is `corrected <YYYY-MM-DD> by <agent>: <what changed>`, several joined by ' || ' (" abbrev(ioc) ")")
    }
  } else if (ioc == "-" || ioc == "") {
    add("idea-outcome", iid, iid " is '" ist "' with an empty outcome -- a " ist " row carrying no reason is the one shape that brings the idea straight back next quarter")
  } else {
    # A row that LEFT the queue keeps any corrections it collected while open,
    # but the verdict comes first: `promoted` and `settled` are checked by their
    # outcome's FIRST token, so corrections may only trail.
    why = bad_correction(ioc, 0)
    if (why != "")
      add("idea-outcome", iid, iid " is '" ist "' and its outcome carries a malformed correction: " why ". Corrections trail the verdict, never lead it -- the promoted/settled checks read the first token (" abbrev(ioc) ")")
  }
  if (ist == "decide") { ndecide++; decides[ndecide] = iid }
  next
}

END {
  # Direct edges, plus the two checks that only need one edge at a time.
  for (i = 1; i <= nid; i++) {
    id = ids[i]
    if (deps[id] == "-" || deps[id] == "") continue
    n = split(deps[id], d, ",")
    for (j = 1; j <= n; j++) {
      dep = trim(d[j])
      if (dep == "") continue
      if (!(dep in seen)) {
        add("dep", id " " dep, id " depends on " dep ", which is not a row in the graph")
        continue
      }
      # `"" ==`, for field()'s reason: both sides are strnum, so a plain
      # comparison would read `3.10 depends on 3.1` as a self-dependency and
      # report a cycle that is not there.
      if (dep "" == id "") { add("cycle", id, id " depends on itself"); continue }
      reach[id, dep] = 1
    }
  }

  # Transitive closure (Floyd-Warshall), BOUNDED (TOOL-395). This pass runs
  # over the FULL graph -- done rows included, unlike the board-order sites
  # -- because a cycle through done history is still a cycle and the
  # redundant-edge advisory queries reachability between direct deps. The
  # old "nid is a few dozen, so cubic is free" comment died on 2026-08-17,
  # when a stale ~500-row workspace snapshot made the unbounded sibling of
  # this pass eat 27 GB: awk associative arrays do not shrink, and the
  # reach[ii,jj] pair-keying is the memory. The bound is the
  # ordered_rows wave loop's own idiom: a pair-count ceiling checked per
  # pass, refusing loudly instead of computing forever. The refusal cites
  # the check name "cycle" so the row stays waivable; it exists to keep a
  # wedged graph from taking the machine, not to gate honest boards (the
  # ceiling is ~40x the live board's pair count).
  CEIL_PAIRS = 2000000
  for (k = 1; k <= nid; k++) {
    kk = ids[k]
    npairs = 0
    for (i = 1; i <= nid; i++) {
      ii = ids[i]
      if (!((ii, kk) in reach)) continue
      for (j = 1; j <= nid; j++) {
        jj = ids[j]
        if ((kk, jj) in reach) {
          if (!((ii, jj) in reach)) {
            reach[ii, jj] = 1
            if (++npairs > CEIL_PAIRS) {
              add("cycle", "<graph>", "the transitive-closure pair count exceeded " CEIL_PAIRS " on a " nid "-row graph -- a stale snapshot or a runaway graph, and lint refuses to compute it (TOOL-395)")
              k = nid; i = nid
              break
            }
          }
        }
      }
    }
  }

  for (i = 1; i <= nid; i++)
    if ((ids[i], ids[i]) in reach)
      add("cycle", ids[i], ids[i] " is in a dependency cycle (it transitively depends on itself), so nothing can ever be claimed on that path")

  # -------------------------------------------------- redundant edges, END
  #
  # TOOL-160, the guard that keeps TOOL-159's one-off sweep from ever needing
  # a re-run: the sweep measured 30 direct dep edges, across 14 rows, already
  # implied TRANSITIVELY through the row's other direct deps (TOOL-155 alone
  # carried 8, 11 declared where 3 were load-bearing). Each misstates what the
  # row waits on -- `status`/`next` print it in `waiting on:` -- and the graph
  # re-accumulates them with every bulk filing. A direct dep is redundant when
  # it is reachable from the row's OTHER direct deps; the closure above is
  # exactly the reachability the cycle and overlap checks already computed,
  # so the cost is one loop over edges, not a second closure.
  #
  # Advisory, DELIBERATELY never a finding: an implied edge is still a true
  # edge (the dependency is real -- it is merely recorded twice), three edges
  # on the live board are KEPT this way on purpose because a brief makes the
  # dependency design intent (TOOL-143->TOOL-144, TOOL-144->TOOL-154,
  # TOOL-155->TOOL-153; TOOL-159's log names them), and an advisory that can
  # fail the build is just a finding with worse wording. So: no add() call,
  # no waiver interaction, no exit-code change -- a listing, printed after
  # the findings in the shape of the burned-reservations block, whose steady
  # state IS those three lines. The selftest pins one kept-but-implied edge
  # so a future tightening to a finding is a deliberate, reviewed change.
  #
  # Done rows are never listed (their deps are the record of what the row
  # waited on -- history, like the TOOL-96 overlap skip). Malformed rows
  # (duplicate id, wrong field count) were `next`-ed before their deps were
  # recorded, so no row here can name one. Edges onto a DONE dep are listed
  # when implied -- an edge is no prerequisite record once another edge
  # already records it -- and `unmet_deps`/`next` are untouched: this reports
  # on the graph, it does not alter it.
  nred = 0
  for (i = 1; i <= nid; i++) {
    id = ids[i]
    if (id in donemap) continue
    if (deps[id] == "-" || deps[id] == "") continue
    n = split(deps[id], d, ",")
    for (j = 1; j <= n; j++) {
      dep = trim(d[j])
      if (dep == "" || !(dep in seen)) continue
      for (k = 1; k <= n; k++) {
        if (k == j) continue
        other = trim(d[k])
        if (other == "" || !(other in seen)) continue
        if ((other, dep) in reach) {
          nred++
          redrow[nred] = id
          reddep[nred] = dep
          redvia[nred] = other
          break
        }
      }
    }
  }

  # Every pair of NOT-DONE rows, both directions of containment (TOOL-96).
  #
  # The rule exists so that two rows claimable at the SAME MOMENT cannot both
  # be editing one file -- the damage the task-proposal skill names: both
  # agents edit it at once and the first to reach `done` compiles the other's
  # half-written code. A done row is never claimable again (`claim` refuses
  # it, `done` says "already marked done"), so a pair with a done side can
  # produce no such collision and its finding is noise by construction.
  #
  # Measured on the 2026-08-12 board, at 221 rows: 529 of 538 dep edges point
  # at a done row -- 360 of them naming a row they share a file with, i.e.
  # written to satisfy this check rather than to record a prerequisite -- and
  # every one of the 33 `lint-waive: overlap` lines then in .aurora/waivers
  # read "X is DONE". That file grew 18 -> 33 in 28 hours and had no ceiling:
  # the cost is (new row x done owners of its files), paid by every filing
  # session over a long-lived file (state.svelte.ts had 34 prior owners,
  # scripts/task.sh 30).
  #
  # What this does NOT do: stop a filer RECORDING lineage. A dep onto a done
  # row that is a genuine prerequisite (6.0 -> 0.4b, because extrusion must
  # exist first) stays valid and stays written; only the obligation to invent
  # one is gone. Nor does it touch the cycle, unknown-id or field
  # checks, for which a done dep is still an ordinary dep.
  for (i = 1; i <= nid; i++) {
    for (j = i + 1; j <= nid; j++) {
      a = ids[i]; b = ids[j]
      # Before shared_desc, which is the expensive half of the pair loop.
      if ((a in donemap) || (b in donemap)) continue
      desc = shared_desc(files[a], files[b])
      if (desc == "") continue
      # A pair whose ONLY shared file is PLAN.md orders nothing (TOOL-328):
      # every edit the coordination flow makes to it is append-only by
      # convention (a new decision-log `### D<n>` entry, a new phase row, a
      # new `### <id>` task heading -- never a rewrite of another row's
      # section), .gitattributes gives PLAN.md merge=union, and the land
      # replay re-runs the done gate on the combined tree, so two appenders
      # landing the same day merge cleanly and the residual case -- two rows
      # rewriting ONE existing section -- is caught there, never silently.
      # The leg cannot see sections, only paths, so the rule is: PLAN.md-only
      # is exempt, and a row rewriting an existing section must still declare
      # a dep on that section's other live editors -- which is what the
      # finding asks for anyway, making the exemption self-limiting. Measured
      # 2026-08-16: the leg minted TOOL-300->TOOL-288 over two disjoint
      # append-only sections, idling 300 and TOOL-316 behind it -- the second
      # measured instance of the class, and every D-entry row touches PLAN.md,
      # so the leg kept minting phantom edges. ANY other file keeps the full
      # rule: the path overlap is the board's one real protection against two
      # agents in one file.
      if (desc == "PLAN.md") continue
      if ((a, b) in reach || (b, a) in reach) continue
      add("overlap", a " " b, a " + " b " both own " desc " with no dependency path either way, so nothing orders them")
    }
  }

  # ------------------------------------------------------- mint records, END
  #
  # Reservations nothing has landed (TOOL-52; the landed ones were dropped
  # before packing). A same-day record is the open mint-to-append window: it
  # fills its slot in the gap check below and is LISTED after the queue
  # report, visible without being a finding. Anything older is a reservation
  # abandoned without a row -- TOOL-51's case -- reported, not silently
  # forgiven. For an IDEA-<n> under the filed ceiling the gap check reports
  # it with the sequence context, so this pass covers what that one cannot
  # see: every TOOL-<n>, and an IDEA-<n> beyond the ceiling. GRP is the
  # graph section: the records are task.sh's own state, not rows of either
  # queue, and the graph section prints whether or not the ideas queue exists.
  GRP = "graph"
  npend = 0; nburn = 0
  for (i = 1; i <= nmintids; i++) {
    gid = mintids[i]
    # Burned on purpose (TOOL-80), and tested FIRST: a burn is an answer at any
    # age, including the mint's own day, where the alternative reading --
    # "mid-flight, about to burn" -- is exactly the thing the record denies.
    if (gid in burnby) {
      # Insertion-sorted by burnat, OLDEST FIRST (TOOL-347): burnat is the
      # record's own ISO-8601 `burned-at`, whose zero-padded fixed-width fields
      # sort lexicographically in chronological order, and the queue block
      # below prints the TAIL of this list -- the most recent burns, which are
      # the ones a reader can still act on -- then summarises the head.
      burnat_g = burnat[gid]
      j = nburn
      while (j >= 1 && burnat[burnlist[j]] > burnat_g) {
        burnlist[j + 1] = burnlist[j]
        j--
      }
      burnlist[j + 1] = gid
      nburn++
      # A lint-waive line naming a burned id now matches nothing. It was legal
      # when it was written -- it is the only mechanism that existed before
      # this one -- so it is kept legal rather than flipped to stale-waiver red
      # the day this lands (TOOL-81's three lines are precisely that case). The
      # queue note below says it is redundant; nothing deletes it for you.
      bkeep[fkey_of("mint-stale", gid)] = 1
      bkeep[fkey_of("idea-gap", gid)] = 1
      continue
    }
    if (substr(mintat[gid], 1, 10) == today) { npend++; pend[npend] = gid; continue }
    if (gid ~ /^IDEA-[0-9]+$/ && substr(gid, 6) + 0 <= maxidea) continue
    add("mint-stale", gid, gid " was minted by " mintby[gid] " at " mintat[gid] " and no coordination file names it -- a reservation abandoned without a row (TOOL-51's case; TOOL-52). If it burned, record that: task.sh mint burn " gid " <who> -- <reason> (TOOL-80). The number is never reused either way")
  }

  # ------------------------------------------------------- pins, END (D70)
  #
  # The pins file is the user's ordering override, so a pin that no longer
  # matches a claimable row is misdirection: an unknown id orders nothing,
  # and a done row sinks regardless -- the stale line survives only to
  # confuse the next reader of the file.
  npl = split(pins_list, plarr, /[ \t]+/)
  for (i = 1; i <= npl; i++) {
    p = plarr[i]
    if (p == "") continue
    if (p in pinseen) {
      add("pin", p, ".aurora/pins names " p " twice; the first line already orders it")
      continue
    }
    pinseen[p] = 1
    if (!(p in seen))
      add("pin", p, ".aurora/pins names '" p "', which is not a row in .aurora/tasks.d/ -- an unknown pin orders nothing; delete the line or fix the id")
    else if (p in donemap)
      add("pin", p, ".aurora/pins still names " p ", which is done -- a done row sinks regardless (D70), so the pin is stale; delete the line")
  }

  # Fragments holding no row at all (D69) -- an empty file is a filing that
  # never happened, invisible to every lookup, and nothing else would report
  # it. Detected by the caller (awk never dispatches a file with no lines)
  # and reported here so the waiver mechanism covers it like everything else.
  nef = split(empty_frags, efa, /[ \t]+/)
  for (i = 1; i <= nef; i++) {
    if (efa[i] == "") continue
    if (substr(efa[i], 1, 8) == "ideas.d/") continue
    add("fragment", efa[i], efa[i] " holds no row -- the fragment exists but the board cannot see a task in it; write the row or delete the file")
  }

  # The wave-inversion leg is GONE, not waived (TOOL-340): a wave is a pure
  # function of the graph derived on read, so "wave below a dependency's wave"
  # cannot exist to flag. What remains of the old leg is the `fields` arity
  # check above -- the stored column's last job becomes "no stored column
  # exists".

  # ------------------------------------------------------------- ideas, END
  #
  # Everything here needs a row other than the one being judged, or a second
  # file, so none of it could run during the scan.
  GRP = "ideas"
  if (have_ideas) {
    # THE load-bearing check (IDEA-24). Ids are never reused, so IDEA-<n>
    # missing while IDEA-<max> exists is a row that a whole-file rewrite from a
    # stale buffer dropped -- not a numbering nit, and the only durable trace
    # that failure leaves. Since TOOL-52 a hole can also be a MINT: a same-day
    # record COUNTS AS FILLING ITS SLOT, because the mint-to-append window is
    # open and a red lint inside it would punish exactly the workflow the
    # subcommand exists for -- it is listed after the queue report instead.
    # An older record is TOOL-51's case, and the finding says so rather than
    # sending the reader to git history for a row that never existed.
    for (n = 1; n <= maxidea; n++) {
      if (n in iseen) continue
      gid = "IDEA-" n
      # Burned (TOOL-80): the hole is accounted for, and the mint block above
      # already listed it and kept any waiver of it legal. Never a finding here
      # either -- one record, one reading, in both checks that can see it.
      if (gid in burnby) continue
      if (gid in mintby) {
        if (substr(mintat[gid], 1, 10) == today) continue
        add("idea-gap", gid, gid " is missing from .aurora/ideas.d/ while IDEA-" maxidea " exists, but .aurora/ids/ records it minted by " mintby[gid] " at " mintat[gid] " and never filed -- TOOL-51's case (TOOL-52). If it burned, record that: task.sh mint burn " gid " <who> -- <reason> (TOOL-80); if the filing is somehow still in flight, it clears when the row lands. Never renumber, and never reuse the id")
      } else
        add("idea-gap", gid, gid " is missing from .aurora/ideas.d/ while IDEA-" maxidea " exists. Ids are never reused, so a hole is a row lost to a dropped fragment (IDEA-24's race, now a whole missing file) -- recover it from git history rather than renumbering, and if it was never allocated, say so in a lint-waive line")
    }

    # Empty idea fragments, the queue's half of the D69 check above.
    for (i = 1; i <= nef; i++) {
      if (efa[i] == "" || substr(efa[i], 1, 8) != "ideas.d/") continue
      add("idea-fragment", efa[i], efa[i] " holds no row -- the fragment exists but the queue cannot see an idea in it; write the row or delete the file")
    }

    for (i = 1; i <= nidea; i++) {
      iid = iorder[i]
      if (istat[iid] == "promoted") {
        tok = first_token(iout[iid])
        if (!(tok in seen))
          add("idea-promoted", iid, iid " is promoted but its outcome starts with '" tok "', which is not a row in .aurora/tasks.d/ -- a promotion that names no task is a row that left the queue without becoming work")
      } else if (istat[iid] == "settled") {
        tok = first_token(iout[iid])
        if (!have_plan)
          add("idea-settled", iid, iid " is settled but PLAN.md was not found, so the decision it cites cannot be checked")
        else if (tok !~ /^D[0-9]+$/ || !(tok in dlog))
          add("idea-settled", iid, iid " is settled but its outcome starts with '" tok "', which is not a decision in PLAN.md's log -- one TSV column cannot hold a design rule, and recording it only here is IDEA-26's failure mode")
      }
    }
  }

  # ------------------------------------------------------------------ report

  gshown = 0; gwaived = 0; ishown = 0; iwaived = 0
  for (i = 1; i <= nfind; i++) {
    if (fkey[i] in waiver) {
      used[fkey[i]] = 1
      if (fgrp[i] == "ideas") iwaived++; else gwaived++
      continue
    }
    if (fgrp[i] == "ideas") continue
    gshown++
    printf "FINDING  %-8s %s\n", fchk[i], fmsg[i]
  }

  # A waiver that no longer matches anything is stale, and a stale waiver is a
  # licence nobody remembers granting. Except one: a waiver whose finding is
  # gone because the id is now BURNED on the board (TOOL-80) waived a real
  # finding until this mechanism existed, and turning those lines red the day
  # it lands would punish the sessions that did the right thing with the only
  # tool they had.
  for (key in waiver) {
    if (key in used || key in bkeep || wgrp[key] == "ideas") continue
    gshown++
    printf "FINDING  %-8s %s line %d: stale waiver -- nothing matches '%s' any more, so delete it\n", "waiver", wsrc[key], wline[key], key
  }

  # TOOL-400: the summary names what the walk READ. nrow is the input size
  # (nid's lint-pass twin), the live/done split is what made the 27G stale
  # snapshot wedge invisible for three hours, and the board-tip count (when
  # the board is reachable) says how much done history this tree has not
  # synced -- the exact gap a stale workspace shows. Observability only:
  # TOOL-395's cap owns governance; no threshold here.
  if (board_done_n + 0 >= 0)
    printf "\ngraph lint: %d rows (%d live, %d done; board tip holds %d done), %d waiver line(s), %d finding(s) waived, %d finding(s)\n",
      nrow, nrow - ndn, ndn, board_done_n + 0, nwaive, gwaived, gshown
  else
    printf "\ngraph lint: %d rows (%d live, %d done), %d waiver line(s), %d finding(s) waived, %d finding(s)\n",
      nrow, nrow - ndn, ndn, nwaive, gwaived, gshown
  if (gshown == 0)
    print "OK: fields, ids and deps check out, and every overlapping file pair is ordered by a dependency path."

  # The redundant-edge listing (its rationale sits with the pass above).
  # Printed whether or not there were findings, counted, and nothing else:
  # not a FINDING line, nothing .aurora/waivers could match, no exit-code
  # change. `via` names the FIRST other direct dep that reaches it -- the
  # one the inner loop happened to find -- so a several-path edge shows one
  # witness, enough to act on, and the fix named is the row edit, never a
  # waiver: there is nothing to waive, an implied edge is legal by design.
  if (nred > 0) {
    printf "\nredundant-edge advisory: %d direct dep edge(s) already implied through the row's\n", nred
    printf  "other deps. Advisory ONLY -- an implied edge is legal by design (TOOL-159 kept\n"
    printf  "three where a brief makes the intent), the fix is deleting it from the row, and\n"
    printf  "there is nothing to waive:\n"
    for (i = 1; i <= nred; i++)
      printf "    %-10s -> %-10s implied via %s\n", redrow[i], reddep[i], redvia[i]
  }

  print_waivers("graph", "graph")

  if (have_ideas) {
    print ""
    for (i = 1; i <= nfind; i++) {
      if (fgrp[i] != "ideas" || fkey[i] in waiver) continue
      ishown++
      printf "FINDING  %-13s %s\n", fchk[i], fmsg[i]
    }
    for (key in waiver) {
      if (key in used || key in bkeep || wgrp[key] != "ideas") continue
      ishown++
      printf "FINDING  %-13s %s line %d: stale waiver -- nothing matches '%s' any more, so delete it\n", "waiver", wsrc[key], wline[key], key
    }

    printf "ideas lint: %d rows, %d waiver line(s), %d finding(s) waived, %d finding(s)\n",
      nirow, niwaive + 0, iwaived, ishown
    if (ishown == 0)
      print "OK: five fields, ids unique and gapless, statuses in vocabulary, outcomes matching, and every promotion and decision cited exists."
    print_waivers("ideas", "ideas")

    # The queue report. NOT gated on there being zero findings, and NOT gated on
    # the 15-row threshold: D18 makes the decide half unconditional, and this is
    # the mechanical backstop for a duty that lives in AGENTS.md. It does not
    # discharge that duty -- this prints to an agent's terminal, and what matters
    # is what reaches the user.
    printf "\nidea queue: %d open, %d decide, %d promoted, %d rejected, %d settled\n",
      nopen, ndecide, icount["promoted"] + 0, icount["rejected"] + 0, icount["settled"] + 0
    if (nopen >= 15)
      printf "  %d open is at or over the 15 AGENTS.md asks you to flag: recommend a triage pass to the user in your final message (D42: no standing task runs one).\n", nopen
    if (topopen != "") {
      # File order is the priority signal (D13) and eyeballing five interleaved
      # statuses to find the top open row is how a pass silently violates it.
      printf "  next up   %s  %s\n", topopen, clip(itext[topopen], 96)
    }
    if (npend > 0) {
      # Same-day mint reservations (TOOL-52): slots the gap check treats as
      # filled while the filing is presumed mid-flight. Listed here, in the
      # block D18 has every session paste, so an id about to become TOOL-51's
      # case is seen the day it happens and not the day it goes stale.
      printf "  unfiled reservation(s) from today, mid-flight or about to burn:\n"
      for (i = 1; i <= npend; i++)
        printf "    %-9s minted by %s at %s\n", pend[i], mintby[pend[i]], mintat[pend[i]]
    }
    if (nburn > 0) {
      # Burned reservations (TOOL-80): recorded, so never a finding and never
      # owed a waiver -- but never silent either. The number stays taken for
      # good (TOOL-52), and a reader who cannot see the burn cannot tell it
      # from a reservation nobody has got to yet.
      #
      # Bounded (TOOL-347): the block rides the D18 report every session
      # pastes, and print-all-forever scales linearly against it. burnlist is
      # sorted oldest-first above, so the printed window is the TAIL -- the
      # BURN_PRINT_MAX most recent burns, the ones a reader can still act
      # on -- and a burn older than the window has already been seen by every
      # session that will ever act on it. The records themselves are
      # untouched, still all read above, and stay queryable on the board
      # (git ls-remote <board> 'refs/aurora/burns/*'); only the PRINT is
      # capped. The same-day unfiled-reservation block above is unaffected:
      # it is the mid-flight signal, not the history.
      nshow = (nburn <= BURN_PRINT_MAX) ? nburn : BURN_PRINT_MAX
      if (nburn > nshow)
        printf "  burned reservation(s), recorded on the board and never reused (%d total, most recent %d shown):\n",
          nburn, nshow
      else
        printf "  burned reservation(s), recorded on the board and never reused:\n"
      for (i = nburn - nshow + 1; i <= nburn; i++) {
        gid = burnlist[i]
        printf "    %-9s burned by %s at %s -- %s\n",
          gid, burnby[gid], burnat[gid], clip(burnwhy[gid], 60)
        if (fkey_of("mint-stale", gid) in waiver || fkey_of("idea-gap", gid) in waiver)
          printf "              a lint-waive line for it is redundant now (kept legal; delete it when convenient)\n"
      }
      if (nburn > nshow) {
        printf "    +%d older burn(s) recorded on the board (refs/aurora/burns/*); the count is the record's,\n", nburn - nshow
        printf "      the window is the display's -- query the whole set with: git ls-remote <board> 'refs/aurora/burns/*'\n"
      }
    }

    if (ndecide > 0) {
      printf "\n%d decide row(s) -- ONLY THE USER CAN ANSWER THESE, and nothing else in the\nrepo repeats them. Every one goes in your final message (AGENTS.md, D18):\n", ndecide
      for (i = 1; i <= ndecide; i++) {
        iid = decides[i]
        printf "\n  %s  %s\n", iid, clip(itext[iid], 92)
        q = iout[iid]
        p = index(q, "QUESTION:")
        if (p > 0) q = substr(q, p)
        printf "%s", wrap(clip(q, 400), "      ", 72)
      }
    }
  }

  if (gshown + ishown == 0) exit 0
  exit 1
}
AWK
}

cmd_lint() {
  local rc=0 have_ideas=0 have_plan=0 show_waivers=0
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --waivers) show_waivers=1; shift ;;
      *)
        echo "error: unknown lint option '$1'" >&2
        echo "usage: task.sh lint [--waivers]" >&2
        exit 2 ;;
    esac
  done
  # The inputs, in an order the awk depends on only twice: the waivers file
  # may sit anywhere (findings are buffered and matched at END), the idea
  # fragments must arrive in NUMERIC id order because filing order is the
  # queue's only order left (D69: `next up` is the oldest open row, and the
  # decide list prints oldest first), and the archive/PLAN.md come last as
  # before. Task fragments ride the glob's lexicographic order -- the graph
  # has no file order at all since D70.
  #
  # A fragment holding no row never reaches the awk's per-line rules (a file
  # with no lines is never dispatched), so the empties are collected here and
  # passed in as names.
  local -a inputs
  local f n empty_frags=""
  inputs=()
  if [[ -f "$WAIVERS" ]]; then inputs+=("$WAIVERS"); fi
  while IFS= read -r f; do
    [[ -n "$f" ]] || continue
    if grep -q -v -e '^#' -e '^[[:space:]]*$' "$f" 2>/dev/null; then
      inputs+=("$f")
    else
      empty_frags="$empty_frags tasks.d/${f##*/}"
    fi
  done < <(task_fragments)
  if [[ -d "$IDEAS_D" ]]; then
    have_ideas=1
    while IFS= read -r f; do
      [[ -n "$f" ]] || continue
      if grep -q -v -e '^#' -e '^[[:space:]]*$' "$f" 2>/dev/null; then
        inputs+=("$f")
      else
        empty_frags="$empty_frags ideas.d/${f##*/}"
      fi
    done < <(idea_fragments_sorted)
    if [[ -f "$ARCH" ]]; then inputs+=("$ARCH"); fi
    if [[ -f "$PLAN" ]]; then have_plan=1; inputs+=("$PLAN"); fi
  fi
  # The pins and the done markers, for the D70 stale-pin check.
  local pins_list="" done_list=""
  if [[ -f "$PINS" ]]; then
    pins_list="$(grep -v -e '^#' -e '^[[:space:]]*$' "$PINS" | tr '\n' ' ')" || pins_list=""
  fi
  for f in "$DONE"/*; do
    [[ -e "$f" ]] || continue
    done_list="$done_list ${f##*/}"
  done
  # The board tip's done-marker count, for the graph-lint header (TOOL-400):
  # the summary names what the walk READ, and the live/done split is the
  # number that made the 27G stale-snapshot wedge visible only under `ps`.
  # The board is authoritative for done history (this tree's marker dir is a
  # window onto it): the integration branch tip's .aurora/done/ tree, counted
  # the way load_board_done_ids reads it. No board (CI, fresh clone) is not an
  # error -- lint already runs board-soft for the mint block; the header
  # prints the local count alone there.
  local board_done_n=-1 tip=""
  if board_soft_sync; then
    tip="$(board_branch_tip "$(integration_branch)")" || tip=""
    if [[ -n "$tip" ]]; then
      board_done_n=$(git -C "$ROOT" ls-tree --name-only "$tip" -- .aurora/done/ 2>/dev/null | wc -l | tr -d ' ')
      board_done_n=${board_done_n:-0}
    fi
  fi
  # Mint records that NO coordination file has landed (TOOL-52). Only those:
  # a record whose id any scanned source names is history, and reporting
  # history is the archive mistake again. What survives the filter is either
  # a filing in its mint-to-append window -- same-day, the slot the brief
  # says must not read as a gap -- or TOOL-51's case, a reservation abandoned
  # without a row, which is reported rather than silently forgiven.
  #
  # The records live on the board since D73 (refs/aurora/ids/*), which makes
  # this the one lint input that is not in the tree. Soft-required: in CI and
  # a fresh clone no board exists and the block says so in the queue report
  # instead of silently passing -- reservations are checkable only where
  # minting happens, and pretending otherwise would hide TOOL-51's case
  # everywhere. A board that IS configured but unreachable still dies loudly
  # inside board_soft_sync, exactly like every other reader.
  #
  # Flattened to one variable of `id,by,at` records joined by ';' rather than
  # more positional inputs: the records are refs, so they cannot ride the
  # FILENAME dispatch, and the payload is a handful of short lines. Comma
  # and semicolon are safe in every field: ids are shape-checked below, and
  # `by`/`at` are allowlisted to [A-Za-z0-9._:-] on the way in (board_sync).
  local minted="" burned="" srcs="" have_srcs=0 line rid rby rat mint_unchecked=0
  local bid bby bat bwhy
  if board_soft_sync; then
    while IFS=$'\t' read -r rid rby rat; do
      [[ -n "$rid" ]] || continue
      case "$rid" in
        *[!A-Za-z0-9-]*) continue ;; # not a minted-id shape, so not ours to report
      esac
      # ROWS and markers only (TOOL-60). scan_landed_ids emits one id per line
      # and reads no prose, so a brief that merely names a reservation neither
      # lands it nor forgives its burn -- and the lint-waive exclusion this
      # branch used to need is structural there rather than a filter step here.
      if [[ "$have_srcs" -eq 0 ]]; then
        srcs="$(scan_landed_ids)"
        have_srcs=1
      fi
      # Whole-line match, which is what "the id IS the row" means; -F because an
      # id is a literal, never a pattern. It also keeps the boundary property
      # the old token regex was written for -- TOOL-5 does not land on the
      # strength of TOOL-51, in either direction -- without depending on what
      # characters happen to sit beside a mention.
      #
      # Herestring, NEVER `printf '%s\n' "$srcs" | grep -q`: -q exits at the
      # first match and closes the pipe, so past the 64 KB pipe buffer the
      # writer dies of SIGPIPE and pipefail turns the whole test FALSE -- a
      # FILED id then reads as an unfiled reservation, and from the day after
      # its mint as a false mint-stale FINDING (TOOL-54; measured rc=141 with
      # the id present three times). Row anchoring made $srcs small today; it
      # is one board's growth from being large again, and the fix is free.
      if grep -qxF -- "$rid" <<< "$srcs"; then
        continue
      fi
      minted="$minted${minted:+;}${rid},${rby:-unknown},${rat:-unknown}"
    done <<< "$MINT_TABLE"
    # Burn records (TOOL-80), packed the same way with the reason as a fourth
    # field. Passed whole, unfiltered by the landed scan above: the awk reads
    # them only for ids that are still unfiled reservations, so a burn whose id
    # somehow acquired a row later is simply never mentioned -- and no burn can
    # silence a reservation the landed filter did not already silence.
    while IFS=$'\t' read -r bid bby bat bwhy; do
      [[ -n "$bid" ]] || continue
      case "$bid" in
        *[!A-Za-z0-9-]*) continue ;; # not a minted-id shape, so not ours to report
      esac
      burned="$burned${burned:+;}${bid},${bby:-unknown},${bat:-unknown},${bwhy:--}"
    done <<< "$BURN_TABLE"
  else
    mint_unchecked=1
  fi
  awk -v TASKSD="$TASKS_D/" -v IDEASD="$IDEAS_D/" -v WAIVERSF="$WAIVERS" \
      -v ARCHF="$ARCH" -v PLANF="$PLAN" \
      -v have_ideas="$have_ideas" -v have_plan="$have_plan" \
      -v show_waivers="$show_waivers" -v minted="$minted" -v burned="$burned" \
      -v pins_list="$pins_list" -v done_list="$done_list" \
      -v board_done_n="$board_done_n" \
      -v empty_frags="$empty_frags" \
      -v today="$(date -u +%Y-%m-%d)" \
      "$(awk_overlap_fns)$(awk_lint_body)" "${inputs[@]}" </dev/null || rc=$?
  # Said, not silent (D73): mint reservations live only on the board, so
  # where none exists -- CI, a fresh clone -- this lint checked none, and a
  # green run must not read as "no abandoned mints" there. After the awk so
  # it lands beside the queue block, which is what D18 has sessions paste.
  if [[ "$mint_unchecked" -eq 1 ]]; then
    echo "  mint reservations NOT checked: no board remote here (normal in CI;"
    echo "  on an agent machine run ./scripts/task.sh board init)."
    echo "  The live-claim check below is skipped for the same reason (TOOL-65)."
  fi
  lint_claims_blocked
  if [[ "$rc" -ne 0 ]]; then
    echo >&2
    echo "Fix the ROW, not the lint:" >&2
    echo "  overlap  add the dep edge in the direction the work must happen, or" >&2
    echo "           narrow one row's files: column. Both rows are still to be" >&2
    echo "           done -- a pair with a DONE side is not reported at all" >&2
    echo "           (TOOL-96), so no dep and no waiver is owed for history." >&2
    echo "  waiver   an overlap between two live rows that genuinely cannot be" >&2
    echo "           ordered is recorded in .aurora/waivers, as a comment the" >&2
    echo "           lint reads (D69):" >&2
    echo "             # lint-waive: overlap <idA> <idB>  -- why" >&2
    echo "  fragment a row and its filename disagree (D69): the filename is the" >&2
    echo "           id every lookup reads, so rename the file or fix the row." >&2
    echo "  pin      .aurora/pins names a done or unknown row (D70): delete the" >&2
    echo "           stale line -- pins are the user's, so say so in your report." >&2
    echo "  idea-gap a HOLE in the IDEA-<n> sequence is a fragment that was" >&2
    echo "           dropped or never landed (IDEA-24). Recover it from git" >&2
    echo "           history; do NOT renumber, which destroys the evidence." >&2
    echo "           One attributed to a mint record (TOOL-52) never landed:" >&2
    echo "           record the burn (below), and never reuse the number." >&2
    echo "  mint-stale" >&2
    echo "           a minted id no coordination file names, older than today:" >&2
    echo "           abandoned (TOOL-51's case). File the row it was reserved" >&2
    echo "           for, or say the id burned -- on the day it burns, which is" >&2
    echo "           what a waiver could never do (TOOL-80):" >&2
    echo "             ./scripts/task.sh mint burn <id> <who> -- <reason>" >&2
    echo "  idea-*   the rest are typos in .aurora/ideas.d/ rows. A triage pass" >&2
    echo "           owns that queue -- this lint never writes it." >&2
    echo >&2
    echo "This is advisory: 'done' deliberately does not gate on it, because a" >&2
    echo "graph defect is usually not the finishing agent's doing." >&2
    return 1
  fi
  return 0
}

# A dep added to a row somebody is INSIDE (TOOL-65, the second shape IDEA-147
# measured): F1 was claimed, and about six minutes later a finishing session
# added a dep to its row, flipping a held task to blocked with nothing anywhere
# saying so. `status` cannot say it either -- state_of ranks claimed above
# blocked, so such a row prints as a plain `claimed`.
#
# Detected as STATE, not as an edit, and the narrowing is honest rather than
# convenient: any LIVE claim whose row has unmet deps. `claim` refuses a
# blocked row, so a held-and-blocked row means the graph moved under its holder
# (or a stale claim was taken over on an already-blocked row -- also worth the
# line). What that cannot do is name the session that added the edge, or fire
# at the moment of the edit. It fires for whoever runs `lint`, which the
# task-proposal skill requires immediately after filing a row and AGENTS.md's
# D18 duty requires once a session -- so the filer sees it, and so does
# everyone else until it is resolved.
#
# A WARNING, never a finding: the new edge is usually CORRECT and the fix is a
# conversation with the holder rather than a revert, and a finding would redden
# `lint` -- and with it every session's D18 queue report -- until an unrelated
# agent released a claim.
lint_claims_blocked() {
  local cid cowner cunmet warned=0
  while IFS=$'\t' read -r cid cowner _started _epoch; do
    [[ -n "$cid" ]] || continue
    exists "$cid" || continue
    cunmet="$(unmet_deps "$cid")"
    [[ -n "$cunmet" ]] || continue
    if [[ "$warned" -eq 0 ]]; then
      warned=1
      echo
      echo "live claims on BLOCKED rows (a dep was added under the holder --"
      echo "IDEA-147's second shape; 'status' prints these as plain 'claimed'):"
    fi
    printf '  %-11s held by %-28s waiting on: %s\n' "$cid" "$cowner" "$cunmet"
  done <<< "$CLAIM_TABLE"
  if [[ "$warned" -eq 1 ]]; then
    echo "  Not a finding, and 'lint' stays green on it: the edge is usually right"
    echo "  and the fix is to TELL the holder, whose row silently stopped being"
    echo "  claimable. If the edge is wrong, drop it before they finish."
  fi
  return 0
}

# --------------------------------------------------------------- cross-references
#
# `show` used to print the row and then one sentence: "Design notes for <id> are
# in PLAN.md." True and incomplete (TOOL-9). Design notes ADDRESSED TO an id are
# scattered across other ids' sections and across ideas.tsv, and nothing pointed
# at them. Measured instances: the `2.2` section is where RECUR-IDEAS is told how
# to judge IDEA-8; a file-ownership fact for one row lives in another row's prose;
# three deliberate corrections are parked inside `rejected` ideas rows, where
# nothing will ever read them.
#
# `cmd_claim` calls `cmd_show`, so this prints at the exact moment an agent takes
# a task and has not yet read anything. One function, two consumers.
#
# READ-ONLY, and that is the whole reason this row could be written at all: no
# task may declare PLAN.md in its `files:` column without nominally forbidding the
# session-log duty every agent has, so this buys the read and never the write.
# It is also NOT wired into `lint`: a cross-reference is not a defect -- an id
# named in nine sections is normal -- and a gate that fails permanently on a
# healthy repo is a gate that gets ignored.

awk_xref_fns() {
  cat <<'AWK'
# A token is delimited by anything OUTSIDE this set. Task ids are not prefix-free
# -- `0.4` prefixes `0.4b`/`0.4c`/`0.4d`, `0.8` prefixes `0.8a`, `TOOL-1`
# prefixes `TOOL-12` -- so a plain substring match reports four other tasks'
# mentions as yours.
#
# Matching is done with index() and this predicate rather than with a regex,
# because `.` is a regex metacharacter: `grep 0.4` also matches `0x4` and `0-4`.
# Escaping it portably across mawk (CI), BSD awk (macOS) and gawk is more fragile
# than not needing to, and a lint that quietly stops checking is this repo's
# recurring failure shape.
#
# `/` is deliberately NOT in the set, and that is what lets one predicate serve
# file paths too: a declared DIRECTORY `crate/src/kernel/ops` matches inside
# `crate/src/kernel/ops/extrude.rs` (containment -- wanted, and the case `0.4g`
# needs) but not inside `crate/src/kernel/ops_test.rs` or `ops.rs` (siblings --
# not wanted). That is the same rule overlaps() applies to the `files:` column.
function is_tokchar(c) { return (c != "" && c ~ /^[0-9A-Za-z._-]$/) }

# Delimited occurrences of `tok` in `s`. Occurrences, not lines: "2.1 is named 32
# times in PLAN.md" is the number that decides whether a section is worth opening.
function count_token(s, tok,   n, at, pos, L, before) {
  L = length(tok)
  if (L == 0) return 0
  n = 0; at = 1
  while (1) {
    pos = index(substr(s, at), tok)
    if (pos == 0) return n
    pos = at + pos - 1
    before = (pos == 1) ? "" : substr(s, pos - 1, 1)
    if (!is_tokchar(before) && !is_tokchar(substr(s, pos + L, 1))) n++
    at = pos + 1
  }
}

# "Which PLAN.md section does line N belong to" (D12). Written as a line->heading
# primitive rather than a single-purpose grep pipeline because two other readers
# already want it: a citation checker that has to say which section a bad ref sits
# in, and a `show` that printed a task's own section inline.
#
# Level of a heading line, 0 when it is not one. `#` alone, or `#x`, is not a
# heading -- ATX requires the space, and without that rule every `#!/bin/sh` and
# `# comment` in a fenced example block becomes a section.
function heading_level(s,   n, c) {
  n = 0
  while (substr(s, n + 1, 1) == "#") n++
  if (n == 0 || n > 6) return 0
  c = substr(s, n + 1, 1)
  if (c != " " && c != "\t") return 0
  return n
}

function heading_text(s,   t) {
  t = s
  sub(/^#+[ \t]+/, "", t)
  sub(/[ \t]+$/, "", t)
  return t
}

# A section is <id>'s OWN when its heading begins with <id> as a delimited token.
# Match every heading, not the first: an id may have more than one section, and
# `### 0.4b` must not read as `0.4`'s.
function heading_is_own(t, id,   L) {
  L = length(id)
  if (substr(t, 1, L) != id) return 0
  return !is_tokchar(substr(t, L + 1, 1))
}

function squash(s, n) {
  gsub(/[ \t]+/, " ", s)
  if (length(s) <= n) return s
  return substr(s, 1, n) " [...]"
}

# The forms a prose row might name one declared path by, longest first.
#
# Matching the declared path verbatim finds almost nothing, which was measured
# rather than assumed: of the four open rows about
# `crate/src/kernel/topo/validate.rs`, one writes `kernel/topo/validate.rs` and
# two write `validate.rs`. Nobody types a repo-relative path into a one-line
# note. So every suffix at a COMPONENT boundary is a form.
#
# Two limits keep that from matching prose:
#   - a bare last component with no dot (`ops`, `model`) is an ordinary English
#     word, so a directory is never matched by its own name alone;
#   - a bare BASENAME is a form only when it names exactly one distinct path in
#     the whole graph. Five different rows declare a `mod.rs` and three a
#     `SKILL.md`; `validate.rs` and `task.sh` name exactly one file each. A
#     basename five paths share identifies no row, and attributing every mention
#     of `mod.rs` to all five is worse than missing one.
function path_forms(path, uniq_basename,   n, p, i, j, s) {
  n = split(path, p, "/")
  nform = 0
  for (i = 1; i <= n; i++) {
    s = p[i]
    for (j = i + 1; j <= n; j++) s = s "/" p[j]
    if (i == n) {
      if (index(s, ".") == 0) continue
      if (!uniq_basename) continue
    }
    nform++
    formv[nform] = s
  }
  return nform
}

# `open` rows first, then the rest, each in the order the fragments arrived --
# numeric id order, i.e. filing order, the only order the queue has since D69.
function emit_rows(n, rid, rst, rtx, rvia, want_open, showvia,   i, isopen) {
  for (i = 1; i <= n; i++) {
    isopen = (rst[i] == "open")
    if (want_open != isopen) continue
    printf "  %-9s %-8s %s\n", rst[i], rid[i], squash(rtx[i], 74)
    # Only worth a line when the task owns several files and the reader has to
    # know WHICH one the row is about. For a single-file task it would repeat
    # the block header once per row and double the height for no information.
    if (showvia && rvia[i] != "") printf "  %-9s %-8s via %s\n", "", "", rvia[i]
  }
}
AWK
}

awk_xref_body() {
  cat <<'AWK'
BEGIN {
  FS = "\t"
  nf = 0
  if (XFILES != "" && XFILES != "-") {
    nraw = split(XFILES, raw, ",")
    for (i = 1; i <= nraw; i++) {
      f = raw[i]
      gsub(/^[ \t]+/, "", f); gsub(/[ \t]+$/, "", f)
      if (f != "" && f != "-") { nf++; xfile[nf] = f }
    }
  }
  # Section 0 is whatever precedes the first heading, so no mention is lost.
  nsec = 0; cur = 0
  sechead[0] = "(before the first heading)"
  secown[0] = 0; seccnt[0] = 0; secfirst[0] = 0
  nid = 0; nfl = 0; infence = 0; built = 0; stackn = 0; npf = 0
}

# The task fragments, read for ONE thing: which basenames name exactly one
# path in the graph. Passed first so path_forms() below has the answer before
# the first idea row arrives. No row check happens here -- that is `lint`'s.
index(FILENAME, TASKSD) == 1 {
  if ($0 ~ /^#/ || $0 ~ /^[ \t]*$/ || NF != 4) next
  n = split($3, dp, ",")
  for (i = 1; i <= n; i++) {
    d = dp[i]
    gsub(/^[ \t]+/, "", d); gsub(/[ \t]+$/, "", d)
    if (d == "" || d == "-" || (d in seenpath)) continue
    seenpath[d] = 1
    m = split(d, comp, "/")
    basecount[comp[m]]++
  }
  next
}

FILENAME == PLANF {
  # Fenced blocks are prose about syntax, not structure: PLAN.md documents the
  # waiver syntax in a fence whose body starts with `#`, and treating that as a
  # level-1 heading would split a live section in two.
  if ($0 ~ /^[ \t]*```/) infence = 1 - infence
  lvl = infence ? 0 : heading_level($0)
  if (lvl > 0) {
    txt = heading_text($0)
    own = heading_is_own(txt, XID)
    # Ownership is INHERITED by deeper headings: a `####` inside `### <id> -- ...`
    # is still <id>'s own section, and reporting it back as a cross-reference
    # would tell an agent to go and read itself.
    #
    # An explicit stack of enclosing headings rather than a level-indexed array:
    # the array form has to INVALIDATE deeper levels when a shallower heading
    # arrives, or `## Other` followed by `####` inherits from a `###` that closed
    # two sections ago. Popping is the same rule with nothing to forget -- and it
    # needs no `delete`, which is a gawk/mawk extension the one-true-awk this
    # script targets does not have.
    while (stackn > 0 && slvl[stackn] >= lvl) stackn--
    if (!own && stackn > 0) own = sown[stackn]
    stackn++
    slvl[stackn] = lvl; sown[stackn] = own
    nsec++
    sechead[nsec] = txt; secown[nsec] = own
    seccnt[nsec] = 0; secfirst[nsec] = 0
    cur = nsec
  }
  c = count_token($0, XID)
  if (c > 0) {
    seccnt[cur] += c
    if (secfirst[cur] == 0) secfirst[cur] = FNR
  }
  next
}

# A brief fragment (D71): PLAN.d/<id>.md. The filename is the ownership key,
# exactly as in the row queues -- XID's own brief is its notes block, printed
# whole by own_section_of, so counting it here would tell an agent to go and
# read itself (the same rule inherited headings enforce for PLAN.md above).
# Any OTHER id's brief that names XID is a cross-reference. The guard on PLAND
# is load-bearing: stale_ideas passes "" (briefs are prose about tasks, not
# claims a finishing task can falsify), and index(s, "") is not portable.
PLAND != "" && index(FILENAME, PLAND) == 1 {
  if (FILENAME != pf_name) {
    pf_name = FILENAME
    pf_id = FILENAME
    sub(/.*\//, "", pf_id)
    sub(/[.]md$/, "", pf_id)
    npf++
    pfile[npf] = "PLAN.d/" pf_id ".md"
    pfown[npf] = (pf_id == XID)
    pfcnt[npf] = 0
    pfhead[npf] = ""
  }
  if (pfhead[npf] == "" && heading_level($0) > 0) pfhead[npf] = heading_text($0)
  c = count_token($0, XID)
  if (c > 0) pfcnt[npf] += c
  next
}

# An idea fragment: id <TAB> status <TAB> raised-by <TAB> idea <TAB> outcome.
# Malformed rows are skipped in silence -- reporting them is `lint`'s job, and a
# second opinion here would be a second place to keep in sync.
index(FILENAME, IDEASD) == 1 {
  if ($0 ~ /^#/ || $0 ~ /^[ \t]*$/ || NF < 5) next
  if (!built) {
    built = 1
    for (i = 1; i <= nf; i++) {
      m = split(xfile[i], comp, "/")
      nfm[i] = path_forms(xfile[i], basecount[comp[m]] + 0 <= 1)
      for (k = 1; k <= nfm[i]; k++) fform[i, k] = formv[k]
    }
  }
  body = $4 "\t" $5
  if (count_token(body, XID) > 0) {
    nid++
    idr[nid] = $1; ids[nid] = $2; idt[nid] = $4; idv[nid] = ""
    next
  }
  # The majority case, and the one an id-keyed scan cannot see (IDEA-55): an
  # agent who cannot find an owner writes down the FILE it could not place. Six
  # open rows name wasm_api.rs; four name validate.rs; two name tess.rs. The
  # row's own founding case is already spent -- it named topology.rs and 0.4e,
  # and 0.4e came and went unwarned.
  #
  # Longest form first, and stop at the first hit, so `via` reports the most
  # specific way the row actually named the file rather than the vaguest.
  via = ""
  for (i = 1; i <= nf; i++) {
    for (k = 1; k <= nfm[i]; k++) {
      if (count_token(body, fform[i, k]) == 0) continue
      via = (via == "") ? fform[i, k] : via ", " fform[i, k]
      break
    }
  }
  if (via != "") {
    nfl++
    flr[nfl] = $1; fls[nfl] = $2; flt[nfl] = $4; flv[nfl] = via
  }
  next
}

END {
  # ONLYOPEN is `done`'s view of the same scan (D34, TOOL-25). `claim` asks
  # "what has been written about the row I am taking?" and wants everything;
  # `done` asks the narrower question "whose premise did I just spend?", where
  # only OPEN rows can still be wrong and a triaged one is noise at the worst
  # possible moment. Same collection pass, two presentations -- the token and
  # path rules are not written twice.
  if (ONLYOPEN) {
    # Count the OPEN rows per block, not the rows: emit_rows filters to open and
    # a block gated on the unfiltered count prints a header with nothing under
    # it. `0.4e` did exactly that on the first run -- every row naming its file
    # was already triaged.
    nid_open = 0; nfl_open = 0
    for (i = 1; i <= nid; i++) if (ids[i] == "open") nid_open++
    for (i = 1; i <= nfl; i++) if (fls[i] == "open") nfl_open++
    nopen = nid_open + nfl_open
    if (nopen == 0) exit 0
    printf "\n%d open idea(s) may have just gone stale -- you are the last reader with the context to say:\n", nopen
    if (nid_open > 0) {
      printf "\n  naming %s:\n", XID
      emit_rows(nid, idr, ids, idt, idv, 1, 0)
    }
    if (nfl_open > 0) {
      printf "\n  naming a file %s owns (%s):\n", XID, squash(XFILES, 60)
      emit_rows(nfl, flr, fls, flt, flv, 1, nf > 1)
    }
    print  ""
    print  "  If one is now WRONG rather than merely done, append a correction to its"
    print  "  outcome column and leave the status `open` (D34):"
    print  ""
    print  "    corrected <YYYY-MM-DD> by $AURORA_AGENT: what changed, and what is now true"
    print  ""
    print  "  Several are joined by ' || '. This is NOT triage -- do not set a status;"
    print  "  a later triage pass still decides. You are recording a fact only you know."
    exit 0
  }

  nx = 0; total = 0
  for (i = 0; i <= nsec; i++) {
    if (secown[i] || seccnt[i] == 0) continue
    nx++; xsec[nx] = i; total += seccnt[i]
  }
  if (nx > 0) {
    printf "\nPLAN.md sections about %s (%d section(s), %d mention(s)), excluding its own:\n",
      XID, nx, total
    for (k = 1; k <= nx; k++) {
      i = xsec[k]
      printf "  line %-5d x%-3d %s\n", secfirst[i], seccnt[i], squash(sechead[i], 72)
    }
  }

  # The briefs (D71), same exclusion rule as the sections above: the id's own
  # brief is its notes block, never a cross-reference to itself.
  npx = 0; ptotal = 0
  for (i = 1; i <= npf; i++) {
    if (pfown[i] || pfcnt[i] == 0) continue
    npx++; pxs[npx] = i; ptotal += pfcnt[i]
  }
  if (npx > 0) {
    printf "\nPLAN.d briefs about %s (%d brief(s), %d mention(s)), excluding its own:\n",
      XID, npx, ptotal
    for (k = 1; k <= npx; k++) {
      i = pxs[k]
      printf "  %-24s x%-3d %s\n", pfile[i], pfcnt[i], squash(pfhead[i], 58)
    }
  }

  if (nid > 0) {
    printf "\nidea rows naming %s:\n", XID
    emit_rows(nid, idr, ids, idt, idv, 1, 0)
    emit_rows(nid, idr, ids, idt, idv, 0, 0)
  }

  if (nfl > 0) {
    printf "\nidea rows naming a file %s owns (%s):\n", XID, squash(XFILES, 60)
    emit_rows(nfl, flr, fls, flt, flv, 1, nf > 1)
    emit_rows(nfl, flr, fls, flt, flv, 0, nf > 1)
  }
}
AWK
}

# Cross-references for <id>, or nothing at all when there are none. Silence is
# the correct output for a task nobody has written about, and some tasks have no
# id-prefixed PLAN.md section either -- `1.1` and `4.0` keep their notes under
# their Phase heading, so for them every match IS the pointer to their real notes.
# Neither case is a defect and neither is reported as one.
xref_of() { # xref_of <id>
  local id="$1" files f
  files="$(files_of "$id")"
  local -a inputs
  # Task fragments first: the basename-ambiguity table must be complete before
  # the first idea row is judged, and awk reads its arguments in order. The
  # idea fragments come sorted so the blocks print in filing order (D69).
  inputs=()
  while IFS= read -r f; do
    [[ -n "$f" && -s "$f" ]] || continue
    inputs+=("$f")
  done < <(task_fragments)
  local ntask="${#inputs[@]}"
  if [[ -f "$PLAN" ]]; then inputs+=("$PLAN"); fi
  # The briefs (D71): another id's fragment that names XID is a cross-reference
  # exactly as another id's PLAN.md section was; XID's own fragment is its
  # notes block (own_section_of prints it) and is skipped in the dispatch.
  while IFS= read -r f; do
    [[ -n "$f" && -s "$f" ]] || continue
    inputs+=("$f")
  done < <(plan_fragments)
  while IFS= read -r f; do
    [[ -n "$f" && -s "$f" ]] || continue
    inputs+=("$f")
  done < <(idea_fragments_sorted)
  if [[ "${#inputs[@]}" -le "$ntask" ]]; then return 0; fi
  awk -v XID="$id" -v XFILES="$files" -v TASKSD="$TASKS_D/" -v PLANF="$PLAN" -v PLAND="$PLAN_D/" -v IDEASD="$IDEAS_D/" \
    "$(awk_xref_fns)$(awk_xref_body)" "${inputs[@]}" </dev/null
  return 0
}

# The OPEN ideas rows that name <id> or one of its files, for `done` (D34).
#
# `xref_of` answers "what has been written about this row?" at claim time.
# This answers the question only the FINISHING agent can: "which of those
# premises did I just spend?" 41 of 45 open rows keyed a premise to a task id
# when this was written, and the moment a premise dies -- that task reaching
# done -- was a moment this script already owned and said nothing about, so the
# rot surfaced weeks later in a triage pass that had to re-derive the session
# that caused it. Since D42 the queue is small by rule, so most runs print
# nothing.
#
# PLAN.md is deliberately NOT an input: its sections are prose about the task,
# not claims that this task can falsify, and reading it here would cost the
# scan's whole runtime for output nobody can act on.
stale_ideas() { # stale_ideas <id>
  local id="$1" files f
  [[ -d "$IDEAS_D" ]] || return 0
  files="$(files_of "$id")"
  local -a inputs
  inputs=()
  while IFS= read -r f; do
    [[ -n "$f" && -s "$f" ]] || continue
    inputs+=("$f")
  done < <(task_fragments)
  local ntask="${#inputs[@]}"
  while IFS= read -r f; do
    [[ -n "$f" && -s "$f" ]] || continue
    inputs+=("$f")
  done < <(idea_fragments_sorted)
  if [[ "${#inputs[@]}" -le "$ntask" ]]; then return 0; fi
  awk -v XID="$id" -v XFILES="$files" -v TASKSD="$TASKS_D/" -v PLANF="" -v PLAND="" -v IDEASD="$IDEAS_D/" \
    -v ONLYOPEN=1 "$(awk_xref_fns)$(awk_xref_body)" "${inputs[@]}" </dev/null
  return 0
}

# The task's OWN design notes, printed in full (D42). `xref_of` prints what
# OTHERS wrote about an id; this prints the id's own brief, which is what lets
# a NEW row's title stay one line -- the brief still reaches the claimer,
# because `claim` runs `show` at the exact moment the notes become the
# reader's business. Since D71 the brief is the FILE PLAN.d/<id>.md; the
# PLAN.md scan below still runs after it, because a handful of pre-D71 done
# rows keep `####` briefs inside PLAN.md narrative (Wave 2.5) and an id may
# legitimately have notes in both. Ownership there is inherited by deeper
# headings, exactly as in awk_xref_fns, and a fenced block never opens or
# closes a section. Prints nothing for a task with no brief anywhere, which
# is not a defect -- `4.0` keeps its notes under its Phase heading.
own_section_of() { # own_section_of <id>
  local id="${1:-}" frag
  case "$id" in
    ''|*/*|.*) return 0 ;; # same shape guard as frag_path: `show` hands this user input
  esac
  frag="$PLAN_D/$id.md"
  if [[ -f "$frag" ]]; then
    printf '\n---- PLAN.d/%s.md -- the brief for %s (D71) ----\n' "$id" "$id"
    cat "$frag"
    printf -- '---- end PLAN.d/%s.md (%s line(s)) ----\n' "$id" "$(wc -l < "$frag" | tr -d ' ')"
  fi
  [[ -f "$PLAN" ]] || return 0
  awk -v XID="$1" "$(awk_xref_fns)"'
    { if ($0 ~ /^[ \t]*```/) infence = 1 - infence
      lvl = infence ? 0 : heading_level($0)
      if (lvl > 0) {
        txt = heading_text($0)
        own = heading_is_own(txt, XID)
        while (stackn > 0 && slvl[stackn] >= lvl) stackn--
        if (!own && stackn > 0) own = sown[stackn]
        stackn++; slvl[stackn] = lvl; sown[stackn] = own
        inown = own
      }
      if (inown) {
        if (nl == 0) printf "\n---- PLAN.md notes for %s ----\n", XID
        nl++
        print
      }
    }
    END { if (nl > 0) printf "---- end PLAN.md notes for %s (%d line(s)) ----\n", XID, nl }
  ' "$PLAN"
  return 0
}

# ------------------------------------------- claim / done / release / show / mine

# Whether `claim` ends by telling the reader to build a workspace next. Always
# 1 except under `start` (TOOL-76), which has just done it: an instruction to
# perform the step the same command already performed reads as a failure of the
# fusion, and it is the ONLY line of claim's output that stops being true there.
# Every warning claim prints stays printed in both paths.
CLAIM_NEXT_HINT=1

cmd_claim() {
  local id="${1:-}" who="${2:-${AURORA_AGENT:-}}"
  [[ -n "$id" ]] || { echo "usage: task.sh claim <id> [owner]" >&2; exit 2; }
  exists "$id" || die_unknown_task "$id"

  # ------------------------------------------------ who is claiming? (TOOL-28)
  #
  # In priority order: the explicit argument, then $AURORA_AGENT, then the ONE
  # session recorded today. There is deliberately NO `$(whoami)-$$` fallback any
  # more -- that is what wrote `deck-397636` into the owner column, a string
  # naming no agent, which nothing anywhere refused (D37). A claim whose owner
  # identifies nobody is worse than no claim: `mine` cannot find it, the
  # duplicate-stem warning cannot fire on it, and stale-claim takeover has
  # nobody to ask.
  local live n
  if [[ -z "$who" ]]; then
    live="$(live_sessions)"
    n="$(count_lines "$live")"
    if [[ "$n" -eq 1 ]]; then
      # The solo case, and the whole point of recording the mint: the agent ran
      # `session`, the export did not survive, and there is exactly one id it
      # could mean. Announced rather than assumed, so a misattribution is
      # visible in the output instead of only in the lock file.
      who="$live"
      echo "note: no owner argument and AURORA_AGENT is unset; using the session" >&2
      echo "      recorded today by 'task.sh session': $who" >&2
    else
      if [[ "$n" -eq 0 ]]; then
        echo "error: no owner given, AURORA_AGENT is not set, and no session was" >&2
        echo "  recorded today, so this claim would record nobody." >&2
      else
        echo "error: no owner given, AURORA_AGENT is not set, and $n sessions were" >&2
        echo "  recorded today -- choosing between them would attribute your claim" >&2
        echo "  to another agent, so name yours." >&2
      fi
      agent_id_help
      exit 2
    fi
  fi

  # The check itself (D53: REFUSE, not warn). It runs before the lock is created,
  # so a refused claim leaves the board untouched.
  if ! owner_names_somebody "$who"; then
    echo "error: '$who' names no agent, so this claim would record nobody." >&2
    echo "  An owner is either a name from the aurora vocabulary -- a bare stem" >&2
    echo "  is fine, D33 keeps the suffix optional -- or an id minted by" >&2
    echo "  'task.sh session', whose shape is <stem>.<date>-<time>-<pid>." >&2
    agent_id_help
    exit 2
  fi

  # Synced BEFORE the done check, not after (D75): is_done is a union of this
  # tree's markers and the markers at the board branch tip, and the union is
  # what stops a checkout that has not synced a landed task from re-claiming
  # it -- the duplicate-work window measured as IDEA-147's cousin.
  board_sync

  if is_done "$id"; then
    if [[ ! -f "$DONE/$id" ]]; then
      echo "error: '$id' is already done -- LANDED on the integration line, though" >&2
      echo "  this checkout has not synced it yet (./scripts/task.sh sync)" >&2
    else
      echo "error: '$id' is already done" >&2
    fi
    exit 1
  fi

  local unmet; unmet="$(unmet_deps "$id")"
  if [[ -n "$unmet" ]]; then
    echo "error: '$id' is blocked on unfinished dependencies: $unmet" >&2; exit 1
  fi

  # The ref create is atomic (D73): whichever agent's push lands first owns the
  # ref, and the loser's push is rejected because a blob target can never fast-
  # forward. The pre-check gives the common case a message without a push; the
  # push itself is the lock, so losing a race between the two still refuses.
  local started epoch
  if is_claimed "$id"; then
    echo "error: '$id' is already claimed by $(owner_of "$id") since $(claimed_at "$id")" >&2
    echo "hint: if that claim is stale, 'task.sh release $id' then re-claim" >&2
    exit 1
  fi
  started="$(date -u +"%Y-%m-%dT%H:%M:%SZ")"
  epoch="$(date +%s)"
  # The nonce is load-bearing: byte-identical blobs share a sha, and pushing
  # the sha a ref already holds "succeeds" for both racers (measured). Two
  # claims that can never be byte-identical close that hole.
  local rc=0
  printf 'task: %s\nowner: %s\nstarted: %s\nepoch: %s\nnonce: %s-%s\n' \
      "$id" "$who" "$started" "$epoch" "$$" "$RANDOM" \
    | board_create_ref "refs/aurora/claims/$id" || rc=$?
  if [[ "$rc" -eq 1 ]]; then
    board_resync
    if is_claimed "$id"; then
      echo "error: '$id' is already claimed by $(owner_of "$id") since $(claimed_at "$id")" >&2
      echo "  (you lost the race for it -- the winner's push landed first)" >&2
      echo "hint: if that claim is stale, 'task.sh release $id' then re-claim" >&2
    else
      # Rejected, yet nobody holds the ref now: the winner released within the
      # round trip, or the remote rejected for a policy reason. Either way the
      # claim did NOT happen; retrying is safe and the honest advice.
      echo "error: the board rejected the claim for '$id' and no current holder is" >&2
      echo "  visible -- re-run the claim; if this repeats, inspect the board:" >&2
      echo "  git ls-remote $BOARD_REMOTE 'refs/aurora/claims/*'" >&2
    fi
    exit 1
  elif [[ "$rc" -ne 0 ]]; then
    board_die "claim push failed"
  fi
  claim_table_add "$id" "$who" "$started" "$epoch"

  echo "CLAIMED $id by $who"
  echo
  cmd_show "$id"

  # The workspace step (D75): the claim is board state, but the WORK happens in
  # a worktree of your own -- private tree, private index, crate-wide commands
  # safe. Printed as the next action because it is the next action.
  if [[ "$CLAIM_NEXT_HINT" -eq 1 ]]; then
    echo
    echo "Next: create your workspace and work THERE, not in this checkout --"
    echo "  ./scripts/task.sh workspace $id $who"
    echo "  (prints the path; cd there for the whole session, then finish with"
    echo "   done -> commit -> land as usual)"
    echo "  Or do both in one call next time: ./scripts/task.sh start $id $who"
  fi

  # The two warnings below print AFTER cmd_show (IDEA-107, D41): show writes up
  # to ~45 lines to stdout, so warnings printed first scrolled off the top of a
  # merged terminal at exactly the moment they mattered. Last is what a reader
  # actually sees.

  # Duplicate owner names are the failure mode that cost real time once already:
  # two agents both defaulted to the same name, so a collision was
  # indistinguishable from the reader's own earlier claim, and `mine` and
  # stale-claim detection were both useless.
  #
  # Matched on the STEM (D33), so a session suffix does not slip past it, and
  # each holder is printed with its FULL session id so the reader can tell which
  # of the two cases below applies without guessing.
  local dup did downer
  dup="$(owner_other_claims "$id" "$who")"
  if [[ -n "$dup" ]]; then
    echo >&2
    echo "warning: '$(stem_of "$who")' already holds:" >&2
    while IFS=$'\t' read -r did downer; do
      printf '  %-11s claimed by %s\n' "$did" "$downer" >&2
    done <<< "$dup"
    echo "  You are claiming as: $who" >&2
    echo "  If those are your own earlier sessions, prefer one task at a time --" >&2
    echo "  the critical path wants undivided attention and a second claim blocks" >&2
    echo "  another agent." >&2
    echo "  If a DIFFERENT agent is using your stem, stop and pick another name:" >&2
    echo "  ownership, 'mine' and stale-claim takeover all key on the stem, so a" >&2
    echo "  shared one makes all three meaningless however the suffixes differ." >&2
  fi

  # The same question's other half, and the half nothing could answer before
  # D74 (TOOL-65, promotes IDEA-147): a session holding NO claim is invisible
  # to the warning above, which reads live claims and nothing else. Two agents
  # ran under `airglow` for a whole session that way -- the second had just
  # released F1, so it owned nothing -- and one session's work was re-derived
  # from scratch. The sessions namespace is what makes them visible; this is
  # the guard that reads it.
  #
  # Warned, never refused, for the reason the block above warns: an agent that
  # died and came back under its own stem is the documented recovery
  # (AGENTS.md, "ownership keys on the stem"), and from here it is
  # indistinguishable from a second agent. A refusal would trade the recovery
  # for the collision.
  local runmates sid
  runmates="$(other_sessions_on_stem "$who")"
  if [[ -n "$runmates" ]]; then
    echo >&2
    echo "warning: another session under stem '$(stem_of "$who")' was recorded on" >&2
    echo "  the board TODAY (D74):" >&2
    while IFS= read -r sid; do
      printf '  %-30s %s\n' "$sid" "$(session_label "$sid")" >&2
    done <<< "$runmates"
    echo "  You are claiming as: $who" >&2
    if [[ "$who" != *.* ]]; then
      echo "  You claimed under a BARE stem, so your own session -- if you minted" >&2
      echo "  one -- is in that list too and cannot be told apart from it." >&2
    fi
    echo "  A session holding NO claim is invisible to every other guard here:" >&2
    echo "  the duplicate-owner warning keys on claims, and that gap is what let" >&2
    echo "  two agents share one stem for a whole session (IDEA-147)." >&2
    echo "  Your own earlier runs today land here too, and there is no session" >&2
    echo "  END event (D74 ships visibility, not lifecycle), so a session that" >&2
    echo "  has already finished still appears. If that is all this is, read on." >&2
    echo "  If a DIFFERENT agent is on your stem: stop, mint under an unused name" >&2
    echo "  ('task.sh session <stem>'), and re-claim -- every guard keys on the" >&2
    echo "  stem, so a shared one blinds all of them at once." >&2
  fi

  # A dep edge orders the ROWS, not the SESSIONS. `lint` proves the static graph
  # is ordered; it cannot see that two agents are inside overlapping rows RIGHT
  # NOW, which is when the damage happens (D11): the neighbour is mid-edit, the
  # shared tree is red, and whoever reaches `done` first compiles the other's
  # half-written code. A warning rather than a refusal, because the dep edge may
  # make it legitimate and the agent may be taking over a stale claim -- the
  # point is that the collision is visible at the moment it starts instead of at
  # a `done` refusal an hour later.
  local conflicts cid cowner cfiles
  conflicts="$(claim_file_conflicts "$id")"
  if [[ -n "$conflicts" ]]; then
    echo >&2
    echo "warning: '$id' shares files with a LIVE claim:" >&2
    # Owner and files on separate lines rather than in adjacent columns: a
    # session id is around twenty characters longer than a bare name (D33), so a
    # padded owner column would push the files off the right of the terminal --
    # and the files are the half the reader has to act on.
    while IFS=$'\t' read -r cid cowner cfiles; do
      printf '  %-11s claimed by %s\n' "$cid" "$cowner" >&2
      printf '  %-11s files: %s\n' "" "$cfiles" >&2
    done <<< "$conflicts"
    echo "  A dependency edge orders the ROWS, not the SESSIONS. Your workspaces" >&2
    echo "  are isolated (D75), so neither tree carries the other's half -- the" >&2
    echo "  collision moves to LAND time: whoever lands second rebases across the" >&2
    echo "  first's changes to the same files, and a textual conflict stops the" >&2
    echo "  land until it is resolved by hand." >&2
    echo "  Talk to that owner before starting, or wait for their land." >&2
    echo "  If their claim is stale: 'task.sh release <id>' then re-claim." >&2
  fi

  warn_if_behind
  return 0
}

# Print the tail AND head of a log. Compile errors appear at the top of cargo
# output; test-failure summaries appear at the bottom. A plain `tail` would hide
# the first, a plain `head` the second, so show both ends when the log is long.
show_log() {
  local log="$1" lines
  lines="$(wc -l < "$log" | tr -d ' ')"
  echo "--- verification output ($lines lines: $log) ---" >&2
  if [[ "$lines" -le 60 ]]; then
    cat "$log" >&2
  else
    head -30 "$log" >&2
    echo "  [...$((lines - 50)) lines omitted...]" >&2
    tail -20 "$log" >&2
  fi
  echo "--- end verification output ---" >&2
  return 0
}

# Files named in a verification log, repo-relative and de-duplicated (TOOL-5).
#
# rustfmt reports "Diff in <abs path>:<line>:"; cargo and clippy report
# "  --> <path relative to the manifest>:<line>:<col>". Both are normalised to
# repo-relative form here so the list can be compared directly against the
# `files:` column of the task graph and against blame_context's output.
#
# Why this exists: `done` compiles the whole shared working tree, so a failure is
# frequently in a file the reader neither owns nor may edit. blame_context says
# *who else is live*; this says *which file*, which is the half that was missing.
offending_files() { # offending_files <log>
  local log="$1" path root_phys
  # Strip ANSI colour first: rustfmt colours its diff even when redirected.
  sed 's/\x1b\[[0-9;]*[mK]//g' "$log" \
    | sed -n \
        -e 's|^Diff in \(.*\):[0-9]\{1,\}:$|\1|p' \
        -e 's|^Diff in \(.*\) at line [0-9]\{1,\}:$|\1|p' \
        -e 's|^[[:space:]]*--> \([^: ]*\):[0-9]\{1,\}:[0-9]\{1,\}.*$|\1|p' \
    | while IFS= read -r path; do
        path="${path#"$ROOT"/}"
        # rustfmt reports the PHYSICAL path; ROOT is logical (cd/pwd is -L).
        # On macOS TMPDIR lives under /var, a symlink to /private/var, so a
        # sandboxed crate's `Diff in /private/var/...` line never prefix-matched
        # ROOT=/var/... -- the file read as unheld and a fmt red exited 5 for a
        # break in the claim's own file (TOOL-174, measured on macOS 26).
        if [[ "$path" == /* ]]; then
          root_phys="$(cd "$ROOT" && pwd -P)"
          path="${path#"$root_phys"/}"
        fi
        # cargo reports a span relative to the directory it ran in. At the
        # WORKSPACE root (SETUP-3) that is already repo-relative -- `crate/src/…`
        # or `crate-wasm/src/…` -- but a leg run against a member manifest, or an
        # older log, starts at `src/`. Resolve it by asking the tree rather than
        # by assuming either: a bare `src/…` is the chrome when it exists, and
        # the kernel's when it does not. Guessing the other way is what would
        # attribute a Svelte file to the crate.
        if [[ "$path" == src/* && ! -e "$ROOT/$path" && -e "$ROOT/crate/$path" ]]; then
          path="crate/$path"
        fi
        printf '%s\n' "$path"
      done \
    | sort -u
  return 0
}

# Live claims other than <id> whose files overlap <id>'s, one per line:
#   <other-id><TAB><owner><TAB><shared files>
claim_file_conflicts() { # claim_file_conflicts <id>
  local self="$1" own id other_files shared
  own="$(files_of "$self")"
  if [[ "$own" == "-" ]]; then return 0; fi
  while IFS=$'\t' read -r id _d other_files _t; do
    if [[ "$id" != "$self" ]] && is_claimed "$id"; then
      shared="$(shared_files "$own" "$other_files")"
      if [[ -n "$shared" ]]; then
        printf '%s\t%s\t%s\n' "$id" "$(owner_of "$id")" "$shared"
      fi
    fi
  done < <(rows)
  return 0
}

# Other live claims whose owner shares <who>'s STEM, excluding <exclude-id>.
# One per line: <id><TAB><full owner string>.
#
# Keyed on the stem and DISPLAYED in full, and both halves are required (D33).
# Comparing the full string would make two sessions of one agent read as two
# different agents, which is the opposite of what this guard is for; printing
# only the stem would hide the one thing that lets the reader tell "me, an hour
# ago" from "somebody else using my name", which is the other thing it is for.
owner_other_claims() { # owner_other_claims <exclude-id> <who>
  local self="$1" stem id owner
  stem="$(stem_of "$2")"
  while IFS=$'\t' read -r id _d _f _t; do
    if [[ "$id" != "$self" ]] && is_claimed "$id"; then
      owner="$(owner_of "$id")"
      if [[ "$(stem_of "$owner")" == "$stem" ]]; then
        printf '%s\t%s\n' "$id" "$owner"
      fi
    fi
  done < <(rows)
  return 0
}

# On a failed verification, say who else is mid-flight. In a shared working tree
# `cargo test` sees EVERY agent's uncommitted edits, so a refusal is not proof
# the claiming agent broke anything. Naming the other owners and their files lets
# the reader attribute the failure instead of "fixing" someone else's work.
#
# <foreign> is 1 when the caller has already PROVEN the break is a neighbour's
# (TOOL-47). The closing advice differs by that one bit and must: pointing a
# timing collision at `--force` is exactly the misuse that would make the one
# marker meaning "someone overrode a red gate" mean "someone was unlucky".
#
# [blamed-files] is the one filter the caller applies (TOOL-256, IDEA-255), and
# it is set ONLY for the citations leg: that leg's findings open with their
# file (`FINDING anchor PLAN.d/TOOL-205.md:21: ...`), no `-->` span for
# offending_files to read, and its red is landed work by construction -- the
# checker reads committed text and every tree shares one PLAN.md -- so a claim
# not covering a finding's file cannot be its cause. Measured 2026-08-14 on
# TOOL-229: six innocent live claims printed beside such a red. Passed, the
# block is FILTERED to the claims whose files: column intersects the list; an
# empty intersection says "landed work, not a neighbour" in one line instead
# of naming nobody relevant. Empty [blamed-files] keeps the old unfiltered
# block -- the attributable legs pass it always (a break in your own file can
# still be a neighbour's edit to a file you both share, and TOOL-5's list is
# who to coordinate with, not who is guilty), and a filter with no input would
# read six live claims as zero.
blame_context() { # blame_context <id> [foreign] [blamed-files]
  local self="$1" foreign="${2:-0}" blamed="${3:-}"
  local id files any=0 live=0 relevant
  while IFS=$'\t' read -r id _d files _t; do
    if [[ "$id" != "$self" ]] && is_claimed "$id"; then
      live=1
      relevant=1
      if [[ -n "$blamed" ]]; then
        relevant=""
        local b_path
        while IFS= read -r b_path; do
          [[ -n "$b_path" ]] || continue
          if [[ -n "$(shared_files "$b_path" "$files")" ]]; then
            relevant=1
            break
          fi
        done <<< "$blamed"
      fi
      if [[ -n "$relevant" ]]; then
        if [[ "$any" -eq 0 ]]; then
          echo >&2
          if [[ -n "$blamed" ]]; then
            echo "Other agents hold claims on files this leg's findings name:" >&2
          else
            echo "Other agents hold claims right now:" >&2
          fi
        fi
        any=1
        printf '  %-11s %s since %s\n' "$id" "$(owner_of "$id")" "$(claimed_at "$id")" >&2
        echo "            files: $files" >&2
      fi
    fi
  done < <(rows)
  echo >&2
  if [[ "$any" -eq 0 ]]; then
    if [[ -n "$blamed" && "$live" -eq 1 ]]; then
      # The finding names files, and no live claim's column covers any of them.
      # Naming the claims anyway is the measured defect this branch exists for.
      echo "No live claim owns a file this leg's findings name -- this is" >&2
      echo "landed work, not a neighbour's in-flight edit. Read the findings" >&2
      echo "above as the tree's own state, not as something to wait out." >&2
    else
      echo "No other claims are live, so this failure is almost certainly yours." >&2
    fi
  elif [[ "$foreign" -eq 1 ]]; then
    echo "Coordinate with that owner if you like. Do NOT revert or 'fix' their work," >&2
    echo "and do NOT --force: see the way through printed above." >&2
  else
    echo "If the failure above is in a file you do NOT own, it is not your break:" >&2
    echo "a shared tree means their in-flight edits are compiled with yours." >&2
    echo "Coordinate with that owner. Do NOT revert or 'fix' their work." >&2
    echo "If you are genuinely finished, re-run with: --force <reason>" >&2
  fi
  return 0
}

# offending_files parses `-->` spans and rustfmt diffs -- the forms the RUST
# legs print (TOOL-5). The citations leg's findings name their file differently:
# `FINDING  anchor   PLAN.d/TOOL-205.md:21: ...` opens with the repo-relative
# path and a line number, which is all the attribution above needs. Extracted
# here rather than by widening offending_files, whose every caller keys on the
# Rust forms and whose grammar a second shape would only loosen.
citation_finding_files() { # citation_finding_files <log>
  sed -n 's/^FINDING  *[a-z]*  *\([^: ][^: ]*\):[0-9][0-9]*:.*$/\1/p' "$1" | sort -u
  return 0
}

# ------------------------------------------------- done: whose break is it?
#
# TOOL-47. `done` has printed the two halves of this answer since TOOL-5 and
# TOOL-3 -- which files the failing leg named, and which other claims are live --
# and then refused in identical words whether the reader broke something or a
# neighbour did. Measured on TOOL-31 (a row owning NO Rust): ~20 refusals over
# ~45 minutes, every one naming a file belonging to F1, 2.3 or 1.5, never one it
# owned. TOOL-40 repeated it within the hour. The cost falls on exactly the rows
# that cannot cause it, so the diagnosis is turned into behaviour here.
#
# The bar is deliberately high -- EVERY named file outside your claim AND inside
# a live one -- because the only wrong answer that matters is telling an agent
# its own break is somebody else's.

# The first live claim other than <self> whose `files:` covers <path>:
#   <id><TAB><owner>, or nothing and exit 1 when no live claim owns it.
claim_owning_path() { # claim_owning_path <self> <path>
  local self="$1" path="$2" id files
  while IFS=$'\t' read -r id _d files _t; do
    if [[ "$id" != "$self" ]] && is_claimed "$id"; then
      if [[ -n "$(shared_files "$path" "$files")" ]]; then
        printf '%s\t%s\n' "$id" "$(owner_of "$id")"
        return 0
      fi
    fi
  done < <(rows)
  return 1
}

# Exits 0, printing "<path><TAB><other-id><TAB><owner>" per line, only when the
# whole breakage is provably somebody else's. Exits 1 -- say nothing, refuse as
# before -- the moment any of these does not hold:
#
#   * the log named no file at all (a failing assertion prints a panic line, not
#     a `-->` span, so `cargo test` failures usually land here);
#   * one of the named files is inside <self>'s own `files:` column;
#   * one of the named files is in no LIVE claim -- an uncommitted edit by an
#     agent that has since released, or a path that no longer exists, is not
#     evidence of anything and must not read as "not mine".
#
# Ownership uses shared_files, so a row owning a DIRECTORY owns the files under
# it, exactly as `lint` and `claim` already treat the column.
foreign_breakage() { # foreign_breakage <id> <blamed-files>
  local self="$1" blamed="$2" own path hit out=""
  [[ -n "$blamed" ]] || return 1
  own="$(files_of "$self")"
  while IFS= read -r path; do
    [[ -n "$path" ]] || continue
    if [[ "$own" != "-" && -n "$(shared_files "$path" "$own")" ]]; then return 1; fi
    hit="$(claim_owning_path "$self" "$path")" || return 1
    out="$out$path	$hit
"
  done <<< "$blamed"
  [[ -n "$out" ]] || return 1
  printf '%s' "$out"
  return 0
}

# Exits 0, printing the blamed paths one per line, only when the breakage lies
# in files NOBODY holds: the log named at least one file, none is inside
# <self>'s own column, and none is inside any LIVE claim. TOOL-63's rider,
# measured on F4a: its gate went red in `crate/tests/registry_reachability.rs`
# -- a DONE row's file -- while the cause was F5b's live in-flight edit to
# wasm_api.rs. `foreign_breakage` above rightly refused the attribution (a file
# in no live claim must never read as "not mine"), but the refusal then fell
# through to the same words as "your own work is red", whose printed recovery
# is `--force` -- a marker that means an overridden red gate forever, spent on
# bad timing.
#
# This function does NOT claim the break is somebody else's -- your own edit
# can break a test file you do not own, and a released agent's abandoned edit
# sits in no claim at all. It claims exactly what it checks: no file the leg
# names is yours to fix, and none can be attributed to a live neighbour. The
# caller says so distinctly and offers the wait; the moment any named file is
# <self>'s own, this returns 1 and the refusal stays the plain "your work is
# red" one.
unheld_breakage() { # unheld_breakage <id> <blamed-files>
  local self="$1" blamed="$2" own path out=""
  [[ -n "$blamed" ]] || return 1
  own="$(files_of "$self")"
  while IFS= read -r path; do
    [[ -n "$path" ]] || continue
    if [[ "$own" != "-" && -n "$(shared_files "$path" "$own")" ]]; then return 1; fi
    if claim_owning_path "$self" "$path" >/dev/null; then return 1; fi
    out="$out$path
"
  done <<< "$blamed"
  [[ -n "$out" ]] || return 1
  printf '%s' "$out"
  return 0
}

# ------------------------------------------------- done: leg selection (D23)
#
# `done`'s gate is SCOPED to the finishing row's own `files:` column: the Rust
# legs always, plus a non-Rust leg only when the row owns that leg's inputs.
# D23 records why both simpler answers were refused. The short version: running
# everything CI runs would pull Node, `node_modules` and a built `pkg/` into the
# completion of a pure-Rust task, contradicting the boundary `ci.yml` splits its
# jobs along; running only the Rust legs leaves the tool that implements `done`
# ungated, which is how TOOL-1's exit codes and TOOL-5's `mktemp` template both
# shipped. For a pure-Rust row the scoped gate is the Rust-only gate.
#
# Selection reads the DECLARED files, never the diff. `files:` is what `claim`
# printed and what `lint` orders the graph by; a diff-driven gate would quietly
# change which checks ran whenever an agent edited less than it claimed.

# The row's declared paths, one per line. `-` (owns nothing) yields nothing.
owned_paths() { # owned_paths <id>
  files_of "$1" | awk -F',' '{
    for (i = 1; i <= NF; i++) {
      p = $i
      gsub(/^[ \t]+/, "", p)
      gsub(/[ \t]+$/, "", p)
      if (p != "" && p != "-") print p
    }
  }'
  return 0
}

# Shell scripts the row owns: a declared `*.sh`, plus any `*.sh` under a declared
# DIRECTORY. The directory case is handled because the `files:` column already
# uses directory ownership elsewhere (`crate/src/kernel/ops`, `crate/src/model`)
# and `overlaps()` treats containment as ownership -- a row declaring `scripts`
# owns every script in it, and a suffix-only test would silently gate nothing.
owned_shell_scripts() { # owned_shell_scripts <id>
  local path
  while IFS= read -r path; do
    if [[ "$path" == *.sh ]]; then
      printf '%s\n' "$path"
    elif [[ -d "$ROOT/$path" ]]; then
      ( cd "$ROOT" && find "$path" -type f -name '*.sh' )
    fi
  done < <(owned_paths "$1") | sort -u
  return 0
}

# True when the row owns an input to `pnpm typecheck`: a Svelte component, a
# TypeScript file, or a tsconfig. Same directory rule as above.
row_owns_web_input() { # row_owns_web_input <id>
  local path
  while IFS= read -r path; do
    case "$path" in
      *.svelte|*.ts|tsconfig*|*/tsconfig*) return 0 ;;
    esac
    if [[ -d "$ROOT/$path" ]]; then
      # Substitution-and-test, NEVER `find | grep -q .`: the same SIGPIPE
      # shape as the mint landed-filter (TOOL-54) -- past the pipe buffer,
      # grep's match-and-exit kills find and pipefail reads the hit as a
      # miss, which here silently SKIPS the typecheck leg.
      if [[ -n "$(cd "$ROOT" && find "$path" -type f \
             \( -name '*.svelte' -o -name '*.ts' -o -name 'tsconfig*' \) )" ]]; then
        return 0
      fi
    fi
  done < <(owned_paths "$1")
  return 1
}

# The sanctioned install command for a missing tool, on THIS machine.
#
# Never an npm package, and this is the one place the temptation is real: the
# `npx shellcheck@latest` form looks like an answer and is the exact command
# that caused D22 -- it reads none of pnpm's guards (quarantine, build
# allowlist, lockfile pinning) and the binary is not even in the package. A
# system package manager the user controls is the only route (D22, D23).
#
# A comment line here must never OPEN with the tool's name: shellcheck parses
# `# shellcheck ...` as a directive, so a wrapped sentence that happens to break
# there is a parse error in this file rather than prose. Measured, on this very
# paragraph -- which is why the mention above is mid-line.
install_advice() { # install_advice <tool>
  case "$1" in
    shellcheck)
      if command -v brew >/dev/null 2>&1; then
        echo "brew install shellcheck"
      elif command -v apt-get >/dev/null 2>&1; then
        echo "sudo apt-get install -y shellcheck"
      elif command -v pacman >/dev/null 2>&1; then
        echo "sudo pacman -S --needed shellcheck"
      elif command -v dnf >/dev/null 2>&1; then
        echo "sudo dnf install -y ShellCheck"
      else
        echo "install shellcheck with your SYSTEM package manager"
      fi
      echo "Never from npm: that package ships no binary and reads none of pnpm's guards (D22)"
      ;;
    pnpm)
      echo "corepack enable pnpm    # or your usual node toolchain"
      ;;
    wasm-pack)
      echo "cargo install wasm-pack --locked"
      ;;
    node_modules)
      echo "pnpm install            # quarantined + lockfile-pinned; never npm install"
      ;;
    *) echo "install $1 with your system package manager" ;;
  esac
  return 0
}

# How to record <id> as done, naming the convention that EXISTS for THIS id
# (IDEA-97). The old text recited both conventions and left the reader to
# guess: a third of the board is `TOOL-*` rows, which have no checkbox at all --
# PLAN.md's only unticked boxes are phase bullets and GATE acceptance criteria --
# so "tick the checkbox" was an instruction with no referent.
#
# This reports what is in the files; it does NOT decide which convention is
# right. Since D71 a row's own heading normally lives in its PLAN.d/<id>.md
# brief; a checkbox (phase bullet) still lives in PLAN.md, and so do the few
# pre-D71 `####` briefs. A row with several markers gets a line for each; one
# with none is told so plainly rather than sent looking for a marker that is
# not there.
plan_done_convention() { # plan_done_convention <id>
  local id="$1" frag have_frag=0
  case "$id" in ''|*/*|.*) return 0 ;; esac
  frag="$PLAN_D/$id.md"
  if [[ -f "$frag" ]]; then
    have_frag=1
    awk -v XID="$id" "$(awk_xref_fns)"'
      { if ($0 ~ /^[ \t]*```/) infence = 1 - infence
        if (infence) next
        if (!headn && heading_level($0) > 0) {
          t = heading_text($0)
          if (heading_is_own(t, XID)) { headn = FNR; headt = squash(t, 64) }
        }
      }
      END {
        if (headn) {
          printf "  append \"... done %s\" to the heading at PLAN.d/%s.md:%d\n", DATE, XID, headn
          printf "    %s\n", headt
        } else {
          printf "  PLAN.d/%s.md exists but has no \"### %s\" heading -- fix the brief.\n", XID, XID
        }
      }
    ' DATE="$(date -u +%Y-%m-%d)" "$frag"
  fi
  [[ -f "$PLAN" ]] || return 0
  awk -v XID="$id" -v HAVEFRAG="$have_frag" "$(awk_xref_fns)"'
    { if ($0 ~ /^[ \t]*```/) infence = 1 - infence
      if (infence) next
      if (!boxn && $0 ~ /^[ \t]*- \[[ ]\]/ && count_token($0, XID) > 0) {
        boxn = FNR; boxt = squash($0, 64)
      }
      if (!headn && heading_level($0) > 0) {
        t = heading_text($0)
        if (heading_is_own(t, XID)) { headn = FNR; headt = squash(t, 64) }
      }
    }
    END {
      if (boxn) {
        printf "  tick the checkbox at PLAN.md:%d\n", boxn
        printf "    %s\n", boxt
      }
      if (headn) {
        printf "  append \"... done %s\" to the heading at PLAN.md:%d\n", DATE, headn
        printf "    %s\n", headt
      }
      if (!boxn && !headn && !HAVEFRAG)
        printf "  Neither a checkbox in PLAN.md nor a PLAN.d/%s.md brief exists for this id (D71: a brief is one file, named by the id).\n", XID
    }
  ' DATE="$(date -u +%Y-%m-%d)" "$PLAN"
  return 0
}

# ------------------------------------------------------- done: the gate itself
#
# One function rather than a straight line through cmd_done, because TOOL-47's
# `--wait` has to run the whole thing again. Re-running ALL the legs, not just
# the one that went red, is the point: a neighbour mid-edit breaks legs in any
# order (measured on TOOL-31: tests -> clippy -> rustfmt -> tests -> clippy), and
# a completion must be backed by a full green pass whichever attempt produced it.
# It costs no more than the manual re-run it replaces, which was already the
# whole gate.
#
# Results come back in four globals rather than a return code, because there
# are four of them and bash has one:
#   V_FAILED  the human sentence, "" when everything passed
#   V_ADVICE  printed INSTEAD of the log, set only by missing-prerequisite legs
#   V_LEG     which leg, as a stable key -- the one thing attribution keys on
#   V_TESTS   the tests leg's own totals (TOOL-49), "" when it did not produce any
V_FAILED=""
V_ADVICE=""
V_LEG=""
V_TESTS=""

# The test total D41 makes mandatory, read out of the log the tests leg ALREADY
# wrote (TOOL-49).
#
# Why parse instead of re-running: `done` demanded an absolute figure in the
# session log and printed only "tests OK", so a session either ran the whole
# suite a second time -- for a number that can differ from the one that gated
# the completion, in a tree several agents are editing -- or copied one from
# somewhere else. `TOOL-47`'s session is the case that settles it: its gate ran
# green, `F1b` broke the build seconds later, and the correct number was
# unrecoverable at any price.
#
# Output is one sentence in the session log's own house style ("1129 tests pass
# (1060 lib, 7 gate, ...)"), so it is copied rather than transcribed.
#
# Zero-count targets are KEPT in the breakdown. It is one word of noise against
# the failure TOOL-18 exists for: a test binary that silently stops containing
# tests reads as green everywhere else, and "0 shaders" is the only place it
# would ever show. They are counted from the `running N tests` headers, which
# quiet mode keeps when it drops the `Running` lines -- so the label falls
# back to "?" there while the COUNTS stay exact (TOOL-392 measured: a quiet
# log answered "0 aurora" because the zero-count entry borrowed a stale
# label, and 2211 was printed where the real total was 2043).
#
# Prints nothing at all when no `test result:` line is found. A parse that has
# lost the format must not answer "0" -- that number would go straight into
# the session log as fact.
test_totals() { # test_totals <log>  -> one sentence, or nothing
  awk '
    /^[[:space:]]*(Running|Exec)[[:space:]]/ {
      t = $0
      sub(/^[[:space:]]*(Running|Exec)[[:space:]]+/, "", t)
      sub(/[[:space:]]*\(.*$/, "", t)
      if (t ~ /^unittests /) {
        label = "lib"
      } else {
        label = t
        sub(/^tests\//, "", label)
        sub(/\.rs$/, "", label)
      }
      next
    }
    /^[[:space:]]*Doc-tests / { label = "doc"; next }
    /^[[:space:]]*running [0-9]+ tests/ {
      # A fresh "running N tests" header means the current binary is about to
      # print its FIRST result. A second (third, ...) header without one --
      # the shape quiet mode leaves when it drops the Running line -- means
      # the previous binary reported ZERO tests, and it counts: a binary
      # that silently stops containing tests reads as green everywhere else,
      # and "0 shaders" is exactly the signal the breakdown exists to keep.
      if (seen && !reported) {
        n += 1
        if (label == "") label = "?"
        part = part (part == "" ? "" : ", ") "0 " label
      }
      seen = 1; reported = 0
      next
    }
    /^test result:/ {
      passed = -1
      ignored = 0
      for (i = 2; i <= NF; i++) {
        if ($i ~ /^passed;?$/) passed = $(i - 1) + 0
        if ($i ~ /^ignored;?$/) ignored = $(i - 1) + 0
      }
      if (passed < 0) next
      n += 1
      total += passed
      ign += ignored
      reported = 1
      if (label == "") label = "?"
      part = part (part == "" ? "" : ", ") passed " " label
      label = ""
    }
    END {
      if (seen && !reported) {
        n += 1
        if (label == "") label = "?"
        part = part (part == "" ? "" : ", ") "0 " label
      }
      if (n == 0) exit 0
      if (total == 1) printf "1 test passes"; else printf "%d tests pass", total
      if (ign > 0) printf ", %d ignored", ign
      printf " (%s)\n", part
    }
  ' "$1"
}

# ---------------------------------------------------------------------------
# Progress indication (TOOL-392).
#
# The user's ask, verbatim: "so I can see the progress" -- a selftest that sits
# silent for minutes, a cargo test run that prints nothing until the first
# binary answers, and a finish whose three steps are indistinguishable. Every
# byte of it obeys one hard rule, because the selftest greps captured output
# in ~100 places and CI diffs logs:
#
#   NOTHING new appears on a non-terminal stream. A piped run -- an OUT=
#   capture, a `2>&1 | tail`, a CI log -- is byte-identical to before this
#   row, and the selftest pins that property (grep the capture, find zero).
#
# `aurora_progress` is the one gate every emission point tests, hoisted to a
# single [[ -t 2 ]] per point so the piped path pays nothing measurable.
# AURORA_PROGRESS=1 forces it on (the selftest's seam and the CI-wedge
# debugging tool -- the 2026-08-17 awk wedge would have named its chunk);
# AURORA_PROGRESS=0 forces it off.
aurora_progress() { # aurora_progress  -> 0 when a progress byte may be emitted
  case "${AURORA_PROGRESS:-auto}" in
    1|on|yes|true|force) return 0 ;;
    0|off|no|false)      return 1 ;;
  esac
  [[ -t 2 ]]
}

# The denominator for "binary k/M": the workspace's test-bearing targets from
# cargo metadata (lib/bin/test kinds only -- examples are compiled, never run,
# and counting them would end every run at "11 of 14"). Cargo is already the
# tool being run, so this adds no dependency; a failure answers 0 and the
# runner prints plain "binary k" -- the position, not the denominator, is the
# user's ask. Python is used only when present (it is not a dependency either):
# the fallback awk reads the same JSON with the cheap regex for cargo's
# own-format "kind":[...] arrays.
cargo_test_target_count() { # cargo_test_target_count <manifest>  -> N (0 when unknowable)
  local manifest="$1" md=""
  md="$(cargo metadata --no-deps --manifest-path "$manifest" \
        --format-version=1 2>/dev/null)" || md=""
  [[ -n "$md" ]] || { echo 0; return 0; }
  if command -v python3 >/dev/null 2>&1; then
    printf '%s' "$md" | python3 -c '
import json, sys
try:
    m = json.load(sys.stdin)
except Exception:
    print(0); raise SystemExit(0)
n = 0
for p in m.get("packages", []):
    for t in p.get("targets", []):
        if not t.get("test", False):
            continue
        kinds = set(t.get("kind", []))
        if kinds & {"lib", "test", "bin"}:
            n += 1
print(n)
' 2>/dev/null || echo 0
  else
    printf '%s' "$md" | awk '
      { while (match($0, /"kind":\[[^]]*\]/)) {
          s = substr($0, RSTART, RLENGTH)
          if (s ~ /"(lib|test|bin)"/) n += 1
          $0 = substr($0, RSTART + RLENGTH)
        } }
      END { print n + 0 }
    '
  fi
}

# cargo test with its stream TEE'd: the full output still lands byte-for-byte
# in <log> (V_TESTS is parsed from it, a red leg still dumps it), while a
# TTY-only count of `test result:` lines goes to stderr. It is the same ONE
# stream read the totals parse makes, never a second run of cargo.
run_cargo_test_with_progress() { # ... <manifest> <log>  -> cargo's exit status
  local manifest="$1" log="$2" total rc
  if ! aurora_progress; then
    cargo test --manifest-path "$manifest" --workspace >"$log" 2>&1
    return $?
  fi
  total="$(cargo_test_target_count "$manifest")"
  echo "[aurora] cargo tests: streaming (binary counter on stderr; the full log is captured)" >&2
  # tee forks the merged stream: one copy to the log (the gate's artefact --
  # V_TESTS is parsed from it, a red leg dumps it), one to awk which emits the
  # counter and NOTHING else. The awk's stdout is discarded so the counter
  # lines can never contaminate the log; they go to stderr via /dev/stderr.
  cargo test --manifest-path "$manifest" --workspace 2>&1 \
    | tee "$log" \
    | awk -v total="$total" '
        /^test result:/ {
          n += 1
          if (total > 0) {
            printf "\r[aurora] cargo tests: binary %d of %d", n, total > "/dev/stderr"
          } else {
            printf "\r[aurora] cargo tests: binary %d", n > "/dev/stderr"
          }
          next
        }
        { next }
        END {
          if (n > 0) {
            if (total > 0) {
              printf "\r[aurora] cargo tests: binary %d of %d -- ran to completion\n", n, total > "/dev/stderr"
            } else {
              printf "\r[aurora] cargo tests: binary %d -- ran to completion\n", n > "/dev/stderr"
            }
            if (total > 0 && n < total) {
              printf "[aurora] cargo tests: %d of %d targets reported; the missing %d failed to build or were skipped\n", n, total, total - n > "/dev/stderr"
            }
          } else {
            printf "[aurora] cargo tests: no test binary reported -- the build failed before tests ran\n" > "/dev/stderr"
          }
        }
      ' >/dev/null
  rc="${PIPESTATUS[0]}"
  return "$rc"
}

# ---------------------------------------------------------------------------
# The shell-leg green cache (TOOL-102).
#
# The evidence and the full contract are in PLAN.d/TOOL-102.md. Short form:
# the selftest's result is a PURE FUNCTION of the four scripts it copies in
# (TOOL-60/D41 cut its last read of the real board; the accounting comment at
# scripts/task_selftest.sh#lint: waiver ACCOUNTING is why that is so), and the
# linter's of its file list -- yet `done` re-paid both on every script-owning
# row (109.6s + 6.86s of a 168s median gate) and `land`'s regate paid them
# again after a rebase that touched neither. So a GREEN run records a content
# key, and a later run with the same key skips the leg and says it skipped.
#
# The contract, enforced below rather than remembered:
#
#   * GREEN only. A failure always re-runs; only a green outcome is a fact
#     about the inputs. A red leg never writes, so a cache can never make a
#     red tree look green.
#   * NEVER in CI. CI's `scripts` job is the gate that keeps the suite honest
#     and the only place the concurrency soaks run often enough for a flake to
#     surface; a cached pass there would hide exactly that class of defect.
#   * CONTENT, never mtime: the key is a hash of the input files plus a
#     fingerprint of the capabilities the suite branches on (shellcheck,
#     rustup + the wasm32 target, sqlite3, git and bash versions) -- the suite
#     skips or flips cases on those, so a toolchain change is an input change.
#   * OUTSIDE the tree (default ~/.cache/aurora/gate-cache/), so a fresh D75
#     workspace inherits the warm entry instead of paying a cold 109.6s on its
#     first gate, and so nothing cacheable is ever committed. Overridable with
#     AURORA_GATE_CACHE_HOME -- which is how the selftest points its sandbox
#     task.sh at a disposable home without touching the real one, and how a
#     user wipes it (delete the directory).
#   * NEVER load-bearing. A missing, unreadable, corrupt or mismatched entry
#     means "run the suite", never an error; a write that fails is silent.
#
# D12: the key derivation is ONE function so the future parallel runner (which
# skips whole boxes on the same key) and a cached citations leg (if it ever
# grows expensive) reuse it rather than re-deriving it.

# gate_cache_available -> 0 when reading the cache is allowed here.
gate_cache_available() {
  # CI=true is the de-facto standard every CI system sets (GitHub Actions
  # included); both are checked because `CI` alone is also exported by some
  # local tooling.
  [[ -z "${CI:-}" && -z "${GITHUB_ACTIONS:-}" ]] || return 1
  # OPT-OUT, not opt-in: an empty/unset variable leaves the cache ON. An
  # opt-in flag would leave every existing session uncached, which is the
  # 129s this row exists to remove.
  [[ "${AURORA_GATE_CACHE_DISABLE:-}" != "1" ]] || return 1
  command -v shasum >/dev/null 2>&1 || return 1
  return 0
}

# gate_cache_dir -- one line, echoed; mkdir -p'd by the WRITER only.
gate_cache_dir() {
  printf '%s\n' "${AURORA_GATE_CACHE_HOME:-$HOME/.cache/aurora/gate-cache}"
}

# gate_cache_key <input-file>... -- echo one hex line: the content hash of the
# given files PLUS the capability fingerprint. Absolute paths are passed but
# only basenames are keyed, so the same tree under a different workspace path
# (every D75 worktree) derives the SAME key. Prints nothing and returns 1 when
# an input is unreadable -- the caller then simply runs the leg.
gate_cache_key() {
  local f base
  {
    for f in "$@"; do
      [[ -r "$f" ]] || return 1
      base="$(basename "$f")"
      printf 'input %s ' "$base"
      shasum -a 256 "$f" || return 1
    done
    printf 'cap shellcheck %s\n' \
      "$(command -v shellcheck >/dev/null 2>&1 && shellcheck --version 2>/dev/null | shasum -a 256 | cut -d' ' -f1 || echo absent)"
    if command -v rustup >/dev/null 2>&1; then
      printf 'cap rustup %s\n' "$(rustup --version 2>/dev/null || echo unknown)"
      printf 'cap wasm32-target %s\n' \
        "$(rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown && echo installed || echo absent)"
    else
      printf 'cap rustup absent\n'
    fi
    printf 'cap sqlite3 %s\n' \
      "$(command -v sqlite3 >/dev/null 2>&1 && sqlite3 --version 2>/dev/null | cut -d' ' -f1 || echo absent)"
    printf 'cap git %s\n' "$(git --version 2>/dev/null || echo absent)"
    printf 'cap bash %s\n' "$BASH_VERSION"
  } | shasum -a 256 | cut -d' ' -f1
}

# gate_cache_read <leg> <key> -> 0 when a valid green entry exists.
# Entries are per-leg files named <key> holding the fixed string GREEN; a leg
# name is used only to pick a SUBDIRECTORY, so a corrupt or hostile key can
# never resolve outside the cache home (the key is a locally-derived hex hash,
# but the containment is by construction, not by trust in that).
gate_cache_read() { # gate_cache_read <leg> <key>
  local leg="$1" key="$2" dir entry
  dir="$(gate_cache_dir)/$leg"
  entry="$dir/$key"
  [[ -n "$key" && -f "$entry" ]] || return 1
  [[ "$(cat "$entry" 2>/dev/null)" == "GREEN" ]] || return 1
  return 0
}

# gate_cache_write <leg> <key> -- record a green outcome. Silent on any
# failure: the cache is an optimisation, never a prerequisite.
gate_cache_write() { # gate_cache_write <leg> <key>
  local leg="$1" key="$2" dir
  [[ -n "$key" ]] || return 0
  dir="$(gate_cache_dir)/$leg"
  mkdir -p "$dir" 2>/dev/null || return 0
  printf 'GREEN\n' > "$dir/$key" 2>/dev/null || true
  return 0
}

run_verification() { # run_verification <id> <log>
  # The WORKSPACE root manifest since SETUP-3, and `--workspace` beside it on
  # every cargo leg: the crate is two packages now (`aurora-kernel` in crate/,
  # `aurora-wasm` in crate-wasm/), and a gate pointed at either one alone would
  # be a gate that cannot see half the tree -- the boundary package is exactly
  # where a green host run is least informative.
  local id="$1" log="$2" manifest="$ROOT/Cargo.toml"
  V_FAILED=""
  V_ADVICE=""
  V_LEG=""
  V_TESTS=""

  # PLAN.md's citations (D24), and the ONE leg here that is deliberately NOT
  # scoped by `files:`. The document it protects is PLAN.md, which every row
  # edits (the session-log duty) and no row owns, so ownership cannot select it;
  # worse, the citing prose and the cited symbol are in different files by
  # construction, so a scoped version would be blind in exactly the case that
  # matters. Measured 2026-08-07: `0.6a`'s `done` printed four OKs while a
  # mid-flight rename in `id.rs` had already broken an anchor, and only CI --
  # after the push -- could see it.
  #
  # Free by D23's own test: pure awk/grep over files already on disk, ~0.1 s, no
  # Node. A pure-Rust task keeps the property item 3 protects.
  #
  # FIRST, since TOOL-74, and the ordering is evidence rather than taste. Of the
  # 16 gate runs the D77 telemetry had recorded by 2026-08-11, four went red and
  # ALL FOUR were this leg -- each discovered only after the Rust legs had
  # already been paid, at 64 s (`0.4n`) and 71 s (`TOOL-69`) cold, for a check
  # that itself costs ~2 s. Roughly a quarter of all gate runs bought a second
  # full gate cycle for an anchor typo. Cheapest check, worst observed red rate:
  # it goes at the front, and the Rust legs keep their order behind it (this
  # row's evidence says nothing about THEIR relative order, so it moved nothing
  # else). `V_TESTS` still comes out of the tests leg's own log, which is why
  # that read stays where the tests run rather than following the leg order.
  if [[ -z "$V_FAILED" ]]; then
    local citations="$ROOT/scripts/check_citations.sh"
    if [[ ! -x "$citations" ]]; then
      V_FAILED="citations -- scripts/check_citations.sh is missing or not executable"
      V_LEG=citations
      V_ADVICE="This leg is not optional and has no scoped form (D23): it is the only
gate that sees a rename break a PLAN.md anchor before the push. Restore
the script rather than working around it."
    elif "$citations" >"$log" 2>&1; then
      echo "  citations  OK"
      # The fill-time hook (TOOL-299): re-run the `frozen` leg scoped to the
      # CLAIMED task's own brief, so a frozen citation filled in THIS session
      # is named with its exact file -- and a pre-existing finding in a brief
      # no live claim owns is never attributed to this done. The full-tree leg
      # above still guards every anchor; this is the per-brief frozen net.
      local tbrief="$PLAN_D/$id.md"
      if [[ -n "$id" && -f "$tbrief" ]]; then
        if brief_frozen_gate "$tbrief" "${tbrief#"$ROOT"/}"; then
          echo "  citations (own brief, frozen)  OK"
        else
          V_FAILED="own-brief citations -- ${tbrief#"$ROOT"/} cites a line number in a live section (D24, TOOL-299)"
          V_LEG=citations
        fi
      fi
    else
      V_FAILED="PLAN.md citations -- an anchor no longer resolves, or a live section has gone back to citing a line number (D24)"
      V_LEG=citations
    fi
  fi

  if [[ -z "$V_FAILED" ]]; then
    if run_cargo_test_with_progress "$manifest" "$log"; then
      # Read the totals HERE, not later: every leg below writes the same $log,
      # and the success path deletes it. This is the only moment they exist.
      #
      # The `|| V_TESTS=""` is not decoration: `set -e` aborts a function when a
      # command substitution in an assignment fails, so without it a broken awk
      # would kill a GREEN gate outright -- a reporting line must never be able
      # to refuse a completion. The empty case already has a message.
      V_TESTS="$(test_totals "$log")" || V_TESTS=""
      if [[ -n "$V_TESTS" ]]; then
        echo "  tests      OK  -- $V_TESTS"
      else
        echo "  tests      OK  (no 'test result:' line in the output; no total to report)"
      fi
    else
      V_FAILED="tests (pnpm test:core)"; V_LEG=tests
    fi
  fi

  if [[ -z "$V_FAILED" ]]; then
    if cargo clippy --manifest-path "$manifest" --workspace --all-targets -- -D warnings >"$log" 2>&1; then
      echo "  clippy     OK"
    else
      V_FAILED="clippy (pnpm lint:core)"; V_LEG=clippy
    fi
  fi

  if [[ -z "$V_FAILED" ]]; then
    # `--all` is not decoration at a workspace root: without it `cargo fmt`
    # formats "the current package", and a VIRTUAL manifest has none -- it exits
    # non-zero with "Failed to find targets", which would read here as a
    # rustfmt failure on a clean tree (measured while writing SETUP-3).
    if cargo fmt --manifest-path "$manifest" --all --check >"$log" 2>&1; then
      echo "  fmt        OK"
    else
      # Crate-wide `cargo fmt` is the RIGHT advice since D75: a session's tree
      # is its own (a workspace, or a primary with no co-tenant), so there is
      # no neighbour's dirty file for a crate-wide run to rewrite. D35's
      # leaf-file rule -- written after crate-wide runs damaged in-flight work
      # in the shared tree, twice -- is superseded with the shared tree itself.
      #
      # ONE line, deliberately: this string is also written into the done marker
      # as `forced_failure:`, which is a line-per-field file.
      V_FAILED="rustfmt -- run: cargo fmt --manifest-path Cargo.toml --all  (workspace-wide is safe since D75: this tree carries no other session's work)"
      V_LEG=fmt
    fi
  fi

  # The wasm32 build (TOOL-4). Host `cargo test` compiles neither renderer.rs,
  # scene.rs nor wasm_api/ -- all three are #[cfg(target_arch = "wasm32")] in
  # `aurora-wasm`, whose GPU dependencies are target-gated with them (SETUP-3) --
  # so a task can turn the application into rubble with a fully green host gate.
  # 0.7 (f64 camera) is exactly that shape: it changes signatures those three
  # files call. Skipped rather than failed when the toolchain cannot do it, so a
  # machine without the target is not blocked from completing work.
  #
  # `clippy`, not `check` (TOOL-31). The host clippy leg above runs where those
  # three files DO NOT EXIST, so until this line said clippy no lint had ever
  # read the whole JS boundary -- `2.1a` shipped a plain redundant_static_lifetimes
  # through a green `pnpm lint:core`. Clippy implies a check, so this is a strict
  # widening: every breakage the old `cargo check` caught still fails here, under
  # the same label and the same "wasm32 build" refusal.
  #
  # Deliberately NOT `--all-targets`: the `tests/` of both members are host
  # tests and nothing
  # builds #[cfg(test)] on this target anyway (D39), so it would buy nothing and
  # cost seconds. The clippy COMPONENT needs no probe of its own -- the host
  # clippy leg above runs first and refuses when it is missing.
  if [[ -z "$V_FAILED" ]]; then
    if ! command -v rustup >/dev/null 2>&1; then
      echo "  wasm       SKIPPED (no rustup; cannot confirm the wasm32 target)"
    elif ! rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
      echo "  wasm       SKIPPED (target wasm32-unknown-unknown not installed)"
      echo "             install it with: rustup target add wasm32-unknown-unknown" >&2
    elif cargo clippy --manifest-path "$manifest" --workspace \
           --target wasm32-unknown-unknown -- -D warnings >"$log" 2>&1; then
      echo "  wasm       OK"
    else
      V_FAILED="wasm32 build or lint -- crate-wasm's renderer.rs / scene.rs / wasm_api/ are cfg-gated, so neither host tests nor host clippy ever read them"
      V_LEG=wasm
    fi
  fi

  # The shell legs, scoped: they fire only when the finishing row owns a script.
  # `task_selftest.sh` is checked alongside the row's own scripts even when the
  # row does not declare it, because it is the harness that proves the others
  # work -- a change to `task.sh` that breaks the suite is exactly the failure
  # this leg exists for, and CI's `scripts` job is otherwise the only gate on the
  # coordination mechanism.
  local shell_scripts sc_list sc_one sc_shown sc_missing
  local selftest="$ROOT/scripts/task_selftest.sh"
  shell_scripts="$(owned_shell_scripts "$id")"

  if [[ -z "$V_FAILED" && -n "$shell_scripts" ]]; then
    # Every DECLARED script must be on disk. Checking only the ones that happen
    # to exist would be the same silent skip this leg refuses to do, one level
    # down: a row whose `files:` column has drifted would gate on its neighbours
    # and report OK.
    sc_missing=""
    while IFS= read -r sc_one; do
      if [[ ! -f "$ROOT/$sc_one" ]]; then sc_missing="$sc_missing $sc_one"; fi
    done <<< "$shell_scripts"

    sc_list=()
    sc_shown=""
    while IFS= read -r sc_one; do
      if [[ -f "$ROOT/$sc_one" ]]; then
        sc_list+=("$ROOT/$sc_one")
        sc_shown="$sc_shown $sc_one"
      fi
    done < <(printf '%s\n' "$shell_scripts" "scripts/task_selftest.sh" | sort -u)

    V_LEG=shellcheck
    if [[ -n "$sc_missing" ]]; then
      V_FAILED="shellcheck -- '$id' declares a script that is not on disk:$sc_missing"
      V_ADVICE="Either the file moved, or the row's files: column is wrong. Fix one.
Gating on the scripts that happen to exist would report OK for a row
whose declared ownership no longer matches the tree."
    elif ! command -v shellcheck >/dev/null 2>&1; then
      # REFUSES; never SKIPPED. TOOL-4's wasm leg printed SKIPPED when the target
      # was absent, and PLAN.md records the consequence: every task marked done
      # before that session was verified with the gate silently disabled. A leg a
      # task OWNS must not be optional on the machine that owns it.
      V_FAILED="shellcheck is not installed, and '$id' owns a shell script"
      V_ADVICE="$(printf 'This machine can install it with:\n  %s\n' "$(install_advice shellcheck)")"
    elif [[ "${#sc_list[@]}" -eq 0 ]]; then
      V_FAILED="shellcheck -- '$id' owns no script that is on disk"
      V_ADVICE="Nothing to check, which for a row that declares a script is a defect."
    else
      # Cache consult happens AFTER every REFUSE path above: a missing input
      # or a missing tool is a defect about TODAY, and a stale green key must
      # never paper over it (TOOL-102; the capability fingerprint makes a
      # removed tool a key change anyway, but the ordering is what guarantees
      # it). A hit SKIPS; a miss or any cache problem runs the leg.
      local sc_key=""
      if gate_cache_available; then
        sc_key="$(gate_cache_key "${sc_list[@]}")" || sc_key=""
      fi
      if [[ -n "$sc_key" ]] && gate_cache_read shellcheck "$sc_key"; then
        echo "  shellcheck OK  --$sc_shown  (cached: inputs unchanged since the last green run)"
        V_LEG=""
      elif shellcheck "${sc_list[@]}" >"$log" 2>&1; then
        echo "  shellcheck OK  --$sc_shown"
        [[ -n "$sc_key" ]] && gate_cache_write shellcheck "$sc_key"
        V_LEG=""
      else
        V_FAILED="shellcheck --$sc_shown"
      fi
    fi
  fi

  if [[ -z "$V_FAILED" && -n "$shell_scripts" ]]; then
    if [[ ! -x "$selftest" ]]; then
      V_FAILED="selftest -- scripts/task_selftest.sh is missing or not executable"
      V_LEG=selftest
      V_ADVICE="'$id' owns a shell script, so the suite that drives it end to end must run.
It is the check TOOL-5's mktemp bug -- which refused EVERY task for a whole
session -- would have failed on before any verification leg ran."
    else
      # Same treatment, with the suite's full input set: the four scripts it
      # copies in (itself, task.sh, agent_stats.sh, check_citations.sh). This
      # leg and the shellcheck one derive from ONE function on purpose (D12):
      # a future parallel runner skipping whole boxes and a cached citations
      # leg are the same "green result of a pure function" shape.
      local st_key=""
      if gate_cache_available; then
        st_key="$(gate_cache_key \
          "$selftest" \
          "$ROOT/scripts/task.sh" \
          "$ROOT/scripts/agent_stats.sh" \
          "$ROOT/scripts/check_citations.sh")" || st_key=""
      fi
      if [[ -n "$st_key" ]] && gate_cache_read selftest "$st_key"; then
        echo "  selftest   OK  (cached: inputs unchanged since the last green run)"
      elif aurora_progress; then
        # TTY only: the suite's chunk counter must survive to the terminal, so
        # its stderr is NOT captured into $log (a capture is exactly the pipe
        # that would gate the lines off, and the red-leg log dump would then
        # replay them into an OUT capture). Piped runs take the branch below
        # and keep their byte-identical log.
        if "$selftest" >"$log"; then
          echo "  selftest   OK"
          [[ -n "$st_key" ]] && gate_cache_write selftest "$st_key"
        else
          V_FAILED="task_selftest.sh -- the coordination suite is red"
          V_LEG=selftest
        fi
      elif "$selftest" >"$log" 2>&1; then
        echo "  selftest   OK"
        [[ -n "$st_key" ]] && gate_cache_write selftest "$st_key"
      else
        V_FAILED="task_selftest.sh -- the coordination suite is red"
        V_LEG=selftest
      fi
    fi
  fi

  # The web leg, scoped, and the only one that costs minutes. `pnpm typecheck`
  # builds nothing: svelte-check reads the GENERATED pkg/*.d.ts that
  # tsconfig.app.json includes, so running it bare compares the chrome against
  # whatever WASM surface happens to be on disk. Both directions of that are
  # wrong and were measured on 0.7c: widening addExtrusion to f64 is a TYPE
  # ERROR against a stale .d.ts (a correct change refused), and a Rust-only
  # signature change PASSES against it (a green leg that compared nothing).
  # CI's web job already does the two steps in this order and says why.
  #
  # `pnpm install` is NOT run for you: it is a network fetch with a three-day
  # quarantine to honour, and a gate that installs packages behind an agent's
  # back is the shape D22 exists to prevent. Missing deps refuse, like any other
  # missing prerequisite.
  if [[ -z "$V_FAILED" ]] && row_owns_web_input "$id"; then
    V_LEG=web
    if ! command -v pnpm >/dev/null 2>&1; then
      V_FAILED="pnpm is not installed, and '$id' owns a .svelte/.ts/tsconfig file"
      V_ADVICE="$(printf 'This machine can install it with:\n  %s\n' "$(install_advice pnpm)")"
    elif [[ ! -d "$ROOT/node_modules" ]]; then
      V_FAILED="node_modules is absent, and '$id' owns a .svelte/.ts/tsconfig file"
      V_ADVICE="$(printf 'svelte-check cannot run without it:\n  %s\n' "$(install_advice node_modules)")"
    elif ! command -v wasm-pack >/dev/null 2>&1; then
      V_FAILED="wasm-pack is not installed, so pkg/*.d.ts cannot be regenerated"
      V_ADVICE="$(printf 'typecheck without a fresh pkg/ compares nothing:\n  %s\n' "$(install_advice wasm-pack)")"
    else
      if aurora_progress; then
        echo "[aurora] web leg: pnpm build:wasm:dev (regenerating pkg/*.d.ts)..." >&2
      fi
      if ! ( cd "$ROOT" && pnpm build:wasm:dev ) >"$log" 2>&1; then
        V_FAILED="pnpm build:wasm:dev -- typecheck reads the GENERATED pkg/*.d.ts, so this must succeed first"
      else
        if aurora_progress; then
          echo "[aurora] web leg: pnpm typecheck (svelte-check)..." >&2
        fi
        if ( cd "$ROOT" && pnpm typecheck ) >"$log" 2>&1; then
          echo "  typecheck  OK"
          V_LEG=""
        else
          V_FAILED="pnpm typecheck (svelte-check) -- the chrome does not agree with the WASM surface just built"
        fi
      fi
    fi
  fi

  if [[ -z "$V_FAILED" ]]; then V_LEG=""; fi
  return 0
}

# Whether a failure on <leg> can be attributed to a file at all (TOOL-47).
#
# ONLY the four Rust legs. This is the sharpest edge in the row and it is not a
# conservatism: `offending_files` parses rustc/clippy `--> path:l:c` spans and
# rustfmt `Diff in path:l:` headers, and nothing else in this script produces
# either. The citations leg is the measured counter-example -- 0.4l's `done`
# was refused on four anchors naming `crate/src/command/tools/curve.rs`, a path
# 3.5 had just DELETED, so it belonged to no live claim's tree at all while the
# breakage was entirely 3.5's. Answering "is this mine?" from a PLAN.md line
# number needs evidence this comparison does not have, and a confident wrong
# answer there is worse than no answer. shellcheck ("In file line N:"),
# svelte-check and the selftest are excluded for the same reason: their output
# is not in either parsed form, so a silent empty list would read as "no files
# named" rather than "not understood".
leg_is_attributable() { # leg_is_attributable <leg>
  case "$1" in
    tests|clippy|fmt|wasm) return 0 ;;
    *) return 1 ;;
  esac
}

# How long `--wait` waits when given no number, and how long it sleeps between
# attempts. Five minutes is not a guess at how long a neighbour takes -- the
# measured collisions ran 17 and 45 minutes -- it is a bound that keeps the
# blocking call inside a tool-call timeout an agent can plausibly raise. Expiry
# is not a failure: it exits 4, having said how to ask for longer, and the next
# attempt costs one command instead of reading a full refusal again.
WAIT_DEFAULT_SECS=300
WAIT_MAX_SECS=3600
WAIT_POLL_SECS=15

cmd_done() {
  local id="${1:-}"
  [[ -n "$id" ]] || { echo "usage: task.sh done <id> [who] [--force <reason>] [--wait [secs]]" >&2; exit 2; }
  exists "$id" || die_unknown_task "$id"
  is_done "$id" && { echo "'$id' already marked done"; return 0; }

  # Recurring tasks (RECUR-*) are standing work and must never carry a done
  # marker: markers are permanent and committed, so one `done` would retire the
  # row for good and the mechanism would die silently -- the exact failure shape
  # this repo keeps meeting. Checked before --force is even parsed, because
  # "forcing" is not a meaningful answer to "this task does not end".
  if [[ "$id" == RECUR-* ]]; then
    echo "error: '$id' is a recurring task; it is never done." >&2
    echo "  A done marker is permanent, so this would retire the row for good." >&2
    echo "  Finish your pass and hand it back to the board instead:" >&2
    echo "    ./scripts/task.sh release $id" >&2
    exit 2
  fi

  # Optional escape hatch: --force <reason>. The reason is mandatory and is
  # recorded in the (committed) done marker, so forcing is visible in review.
  #
  # The optional bare word is the caller (TOOL-40), mirroring `claim <id> [who]`
  # so the two commands are typed the same way. Anything starting with `-` is
  # still a flag, and an unknown one is still a usage error: a mistyped flag
  # must not become an owner by falling through, which is the one way this
  # addition could weaken an existing check.
  local force=0 reason="" who="" wait_mode=0 wait_secs="$WAIT_DEFAULT_SECS"
  shift || true
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --force)
        force=1
        reason="${2:-}"
        if [[ -z "$reason" ]]; then
          echo "error: --force requires a reason, e.g. --force '0.7 has camera.rs mid-refactor'" >&2
          exit 2
        fi
        shift 2 ;;
      --wait)
        # The seconds argument is OPTIONAL, so the next word is only consumed
        # when it is all digits. `done A --wait corona` must still name a
        # caller, which is the same position `claim <id> [who]` uses.
        wait_mode=1
        if [[ "${2:-}" =~ ^[0-9]+$ ]]; then
          wait_secs="$2"
          if [[ "$wait_secs" -gt "$WAIT_MAX_SECS" ]]; then
            echo "error: --wait $wait_secs exceeds the $WAIT_MAX_SECS-second ceiling" >&2
            echo "  A wait longer than an hour is a typo far more often than an intention," >&2
            echo "  and this call BLOCKS. Re-run when it expires; exit 4 says it is still" >&2
            echo "  not your break." >&2
            exit 2
          fi
          shift 2
        else
          shift
        fi ;;
      -*)
        echo "error: unexpected option '$1'" >&2
        echo "usage: task.sh done <id> [who] [--force <reason>] [--wait [secs]]" >&2
        exit 2 ;;
      *)
        if [[ -n "$who" ]]; then
          echo "error: unexpected argument '$1' (the caller is already '$who')" >&2
          echo "usage: task.sh done <id> [who] [--force <reason>] [--wait [secs]]" >&2
          exit 2
        fi
        who="$1"
        shift ;;
    esac
  done

  # Mutually exclusive, and the refusal is the row's whole thesis in two lines
  # (TOOL-47). `--force` records `forced: yes` in a marker that is committed and
  # read in review forever; `--wait` exists so that waiting out a neighbour never
  # needs that marker. Accepting both would let the combination mean "wait, then
  # forge the signal anyway", which is the outcome the row is trying to prevent.
  if [[ "$force" -eq 1 && "$wait_mode" -eq 1 ]]; then
    echo "error: --wait and --force are alternatives, not a pair." >&2
    echo "  --wait  a neighbour's in-flight edit is red; the gate is doing its job." >&2
    echo "  --force a REAL failure you are overriding, recorded in the done marker." >&2
    exit 2
  fi

  # In a workspace there is no neighbour to wait out (D75): this tree holds
  # exactly one session's work, so every red is either yours or was already
  # red at the base you started from -- and the base was gated at its own
  # land. Waiting cannot turn either green.
  if [[ "$wait_mode" -eq 1 ]] && in_linked_worktree; then
    echo "error: --wait waits out a NEIGHBOUR's in-flight edit in a shared tree," >&2
    echo "  and this is an isolated workspace (D75): no neighbour's edits are in" >&2
    echo "  it, so a red gate here is yours to read, not to wait on." >&2
    exit 2
  fi

  # Mid-replay the tree is git's half-applied merge, not the work: a gate run
  # over it measures nothing, and the marker it might write would be committed
  # by the replay's own continue (TOOL-67). Refused before the gate, so the
  # 20-second cargo leg is not spent proving that.
  if rebase_in_progress; then
    echo "error: a land replay is stopped in this workspace -- the tree is" >&2
    echo "  git's half-applied merge, so gating it measures nothing. Resolve" >&2
    echo "  and finish, or undo it, then re-run done:" >&2
    echo "    ./scripts/task.sh land $id ${who:-<your session id>} --continue" >&2
    echo "    ./scripts/task.sh land $id ${who:-<your session id>} --abort" >&2
    exit 1
  fi

  # Whose claim is this? (TOOL-40.) Checked HERE, before the verification legs,
  # for two reasons that outweigh D41's "warnings print last" finding: this is
  # the last moment at which the completion can still be interrupted, and a
  # refusal path exits further down without reaching any closing block, which
  # is precisely when an agent is about to go and edit another task's files.
  local lock_owner="" d_by=""
  d_by="$(resolve_caller "$who")"
  if is_claimed "$id"; then
    lock_owner="$(owner_of "$id")"
    warn_foreign_claim "$id" "$lock_owner" "$d_by" "Completing"
  else
    echo "warning: '$id' was never claimed; marking done anyway" >&2
  fi

  echo "Verifying before marking '$id' done..."
  # shellcheck disable=SC1091
  [[ -f "$HOME/.cargo/env" ]] && source "$HOME/.cargo/env"

  # Deliberately outside the repo: no .gitignore entry needed and no `git status`
  # noise for the next agent.
  #
  # `mktemp -t <prefix>` is a BSD spelling: GNU requires the template to carry at
  # least three trailing X's and treats `-t` as deprecated. Passing an explicit
  # template works on both, and getting this wrong is not a small bug --
  # `set -euo pipefail` aborts the function before the first check runs, so every
  # task on a GNU system refused with a message that looked like a check failure.
  #
  # `advice` is set INSTEAD of a log dump, and only by the missing-prerequisite
  # branches: when the tool never ran there is no output to show, and `$log`
  # still holds the PREVIOUS leg's -- printing that would attribute a green
  # leg's text to a refusal nobody can act on.
  local log failed="" advice="" leg=""
  log="$(mktemp "${TMPDIR:-/tmp}/aurora-verify.XXXXXX")"

  # The gate runs once -- or repeatedly under --wait, for as long as the failure
  # names NO file this row owns (TOOL-47; widened by TOOL-63's rider). Two
  # verdicts qualify: every blamed file inside a live neighbour's claim
  # (PROVABLY theirs), and every blamed file inside no live claim at all --
  # which is how a neighbour's in-flight edit breaks a shared test owned by a
  # DONE row, the case F4a measured. The attribution is recomputed on every
  # attempt because it is the loop's own condition and the answer changes as
  # neighbours land; and because it gates the sleep, `--wait` can never spin on
  # a failure in a file this row owns. That property is why the flag is safe to
  # pass by habit: on your own break it costs one extra line of output and
  # refuses exactly as it does today.
  local blamed="" foreign="" unheld="" attempt=0 started elapsed
  started="$(date +%s)"

  while :; do
    attempt=$(( attempt + 1 ))
    if [[ "$attempt" -gt 1 ]]; then
      echo "  -- attempt $attempt, $(( $(date +%s) - started ))s into a ${wait_secs}s wait --"
      # A fresh board snapshot per retry (D73): the attribution below is the
      # loop's own exit condition and the answer changes as neighbours land,
      # which the memoized entry-time snapshot would never show.
      board_resync
    fi

    run_verification "$id" "$log"
    failed="$V_FAILED"
    advice="$V_ADVICE"
    leg="$V_LEG"
    [[ -n "$failed" ]] || break

    blamed="$(offending_files "$log")"
    foreign=""
    unheld=""
    # Attribution to a live neighbour is a SHARED-TREE inference (TOOL-47/
    # TOOL-63): "their claim owns the file, so their in-flight edit broke it".
    # In a workspace no neighbour's edit is in this tree, so the same
    # inference would blame an innocent claim for a break that is entirely
    # this session's cross-file effect -- skipped there, not softened (D75).
    if [[ -z "$advice" ]] && leg_is_attributable "$leg" && ! in_linked_worktree; then
      foreign="$(foreign_breakage "$id" "$blamed")" || foreign=""
      if [[ -z "$foreign" ]]; then
        unheld="$(unheld_breakage "$id" "$blamed")" || unheld=""
      fi
    fi

    if [[ "$wait_mode" -eq 0 ]] || [[ -z "$foreign" && -z "$unheld" ]]; then break; fi
    elapsed=$(( $(date +%s) - started ))
    if [[ "$elapsed" -ge "$wait_secs" ]]; then break; fi
    echo "  waiting ${WAIT_POLL_SECS}s -- $leg is red only in files you do not own"
    sleep "$WAIT_POLL_SECS"
  done

  if [[ -n "$failed" ]]; then
    echo >&2

    # The verdict goes FIRST, on the first line, and that placement is the whole
    # of TOOL-47's complaint: this attribution was already printed, five lines
    # down, under the other claims -- after the reader had spent the refusal
    # deciding whether to go and "fix" a file it does not own.
    local is_foreign=0 is_unheld=0 f_path f_id f_owner u_path
    if [[ -n "$foreign" ]]; then
      is_foreign=1
      echo "NOT YOUR BREAK -- every file the failing leg names is outside '$id'" >&2
      echo "and inside a live claim that is not yours:" >&2
      while IFS=$'\t' read -r f_path f_id f_owner; do
        [[ -n "$f_path" ]] || continue
        printf '  %-40s %s  (%s)\n' "$f_path" "$f_id" "$f_owner" >&2
      done <<< "$foreign"
      echo >&2
    elif [[ -n "$unheld" ]]; then
      is_unheld=1
      echo "RED OUTSIDE EVERY LIVE CLAIM -- no file the failing leg names is" >&2
      echo "'$id''s to fix, and none is a live neighbour's either (TOOL-63):" >&2
      while IFS= read -r u_path; do
        [[ -n "$u_path" ]] || continue
        printf '  %-40s %s\n' "$u_path" "(no live claim)" >&2
      done <<< "$unheld"
      echo "Either a neighbour's in-flight tree broke a file it does not hold" >&2
      echo "(measured: F4a went red in a DONE row's test while F5b's live edit was" >&2
      echo "the cause), or your own change broke a file you do not own. Read the" >&2
      echo "failure above before picking a recovery." >&2
      echo >&2
    fi

    echo "FAILED: $failed" >&2
    if [[ -n "$advice" ]]; then
      echo >&2
      printf '%s\n' "$advice" >&2
    else
      show_log "$log"
    fi

    # The file set the rest of this refusal talks about (TOOL-256). For the
    # attributable legs it is `blamed`, the offending_files parse, and it feeds
    # ONLY the FILES-NAMED block below: in a shared tree a break in your own
    # file can still be a neighbour's edit to a file you both share, so those
    # legs keep the UNFILTERED neighbour list they have always printed
    # (TOOL-5's contract -- hiding a live neighbour there is worse than naming
    # an innocent one, and TOOL-47's verdict line above already answers "is it
    # mine?"). For the citations leg -- whose findings carry no `-->` span but
    # still open with their file -- it is citation_finding_files, and it feeds
    # BOTH the block and the blame filter: a doc gate's red is landed work by
    # construction (the checker reads committed text, and every tree shares one
    # PLAN.md), so a claim not covering a finding's file cannot be its cause,
    # and naming six innocent claims beside it was the measured defect
    # (IDEA-255). A leg whose findings carry no path at all leaves the list
    # empty, and both consumers fall back to their old behaviour: no files
    # block, and the unfiltered neighbour list.
    local blamed_files="$blamed" blame_files=""
    if [[ "$leg" == "citations" ]]; then
      blame_files="$(citation_finding_files "$log")"
      [[ -z "$blamed_files" ]] && blamed_files="$blame_files"
    fi

    # Name the files before naming the other claimants: "which file broke" is
    # what makes "is it mine?" answerable (TOOL-5).
    local blamed_file
    if [[ -n "$blamed_files" ]]; then
      echo >&2
      echo "Files named in the output:" >&2
      while IFS= read -r blamed_file; do
        printf '  %s\n' "$blamed_file" >&2
      done <<< "$blamed_files"
      echo >&2
      echo "Compare these against your claim's 'files:' list. Touch only yours." >&2
    fi

    # The one leg whose findings CANNOT be attributed, said out loud rather than
    # left as silence that reads like "so it must be yours" (0.4l, 2026-08-08:
    # refused on four PLAN.md anchors naming a path 3.5 had just deleted).
    if [[ -z "$foreign" && -z "$advice" ]] && ! leg_is_attributable "$leg"; then
      echo >&2
      echo "Note: this leg reports PLAN.md lines or its own format, not source spans," >&2
      echo "so '$id' cannot be cleared or blamed automatically here. Read the output." >&2
    fi

    blame_context "$id" "$(( is_foreign || is_unheld ))" "$blame_files"

    if [[ "$force" -eq 0 && ( "$is_foreign" -eq 1 || "$is_unheld" -eq 1 ) ]]; then
      echo >&2
      if [[ "$wait_mode" -eq 1 ]]; then
        echo "WAITED $(( $(date +%s) - started ))s over $attempt attempts and it is still red." >&2
        echo "Ask for longer -- the ceiling is ${WAIT_MAX_SECS}s:" >&2
        echo "  ./scripts/task.sh done $id --wait $WAIT_MAX_SECS" >&2
        if [[ "$is_unheld" -eq 1 ]]; then
          echo "A wait no live claim can end is evidence in itself: if nobody is" >&2
          echo "mid-flight, the break is real -- your own cross-file edit, or debris" >&2
          echo "someone left. Fix your own files, or stop and REPORT it. Do not edit" >&2
          echo "the named file, which is not yours, and do not --force." >&2
        fi
      else
        echo "Wait it out instead of retyping this command (TOOL-47):" >&2
        echo "  ./scripts/task.sh done $id --wait            # up to ${WAIT_DEFAULT_SECS}s" >&2
        echo "  ./scripts/task.sh done $id --wait 1800       # or name your own budget" >&2
        echo "It re-runs the WHOLE gate until it goes green, and stops waiting the" >&2
        echo "moment a failure names a file you do own." >&2
      fi
      echo >&2
      echo "Do NOT --force this. That marker means 'someone overrode a red gate' and" >&2
      echo "spending it on bad timing is what makes the signal useless." >&2
      echo >&2
      if [[ "$is_foreign" -eq 1 ]]; then
        echo "REFUSING to mark '$id' done -- exit 4, not your break." >&2
        record_done_event "$id" "$d_by" "$lock_owner" red foreign \
          "$attempt" "$wait_mode" "$(( $(date +%s) - started ))" "$leg" "$failed"
        # The refusal printed the log already; it must not outlive the
        # command (TOOL-388).
        rm -f "$log"
        exit 4
      fi
      echo "REFUSING to mark '$id' done -- exit 5, red in files no live claim holds." >&2
      record_done_event "$id" "$d_by" "$lock_owner" red unheld \
        "$attempt" "$wait_mode" "$(( $(date +%s) - started ))" "$leg" "$failed"
      rm -f "$log"
      exit 5
    fi

    if [[ "$force" -eq 0 ]]; then
      echo >&2
      echo "REFUSING to mark '$id' done." >&2
      record_done_event "$id" "$d_by" "$lock_owner" red own \
        "$attempt" "$wait_mode" "$(( $(date +%s) - started ))" "$leg" "$failed"
      rm -f "$log"
      exit 1
    fi
    echo >&2
    echo "!! FORCED: marking '$id' done despite the failure above." >&2
    echo "!! reason: $reason" >&2
    echo "!! This is recorded in $DONE/$id and is visible in review." >&2
    rm -f "$log"
  else
    rm -f "$log"
  fi

  # The gate's terminal outcome, as telemetry (D77): green, or forced past the
  # failure printed above. The refusal paths recorded theirs before exiting.
  local d_result=green d_verdict=-
  if [[ -n "$failed" ]]; then
    d_result=forced
    d_verdict=own
    [[ "${is_foreign:-0}" -eq 1 ]] && d_verdict=foreign
    [[ "${is_unheld:-0}" -eq 1 ]] && d_verdict=unheld
  fi
  record_done_event "$id" "$d_by" "$lock_owner" "$d_result" "$d_verdict" \
    "$attempt" "$wait_mode" "$(( $(date +%s) - started ))" "${leg:--}" "${failed:--}"

  {
    echo "owner: $(is_claimed "$id" && owner_of "$id" || echo unknown)"
    echo "finished: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
    if [[ "$force" -eq 1 ]]; then
      echo "forced: yes"
      echo "forced_failure: ${failed:-none}"
      echo "reason: $reason"
    fi
  } > "$DONE/$id"

  # The claim is NOT released here (D75). It ends at `land`, when the marker
  # written above is actually visible on the integration line -- between this
  # moment and that one, a released claim plus an unlanded marker would read
  # as claimable from every other checkout, and the duplicated session is
  # exactly what the claim exists to prevent. `release` still drops it
  # explicitly when the work is being abandoned.
  echo "DONE $id  (the claim stays yours until 'land' publishes the marker)"
  echo
  echo "Now: record $id as done in the plan --"
  plan_done_convention "$id"
  echo "-- and write your session-log fragment (~10 lines, D42/D68): what shipped,"
  echo "what the next agent must know, and the test total from THIS run, never a"
  echo "delta. ONE file of your own, never SESSIONS.md (frozen); mint the path:"
  echo "  ./scripts/task.sh log path ${who:-<your session id>}"
  # That total, beside the instruction that demands it (TOOL-49). Measured by
  # the gate above and by nothing else: do not re-run the suite for it, and do
  # not reach for another session's figure if this run did not produce one.
  echo
  if [[ -n "$V_TESTS" ]]; then
    echo "The total, as this run measured it -- copy the line, do not re-run cargo test:"
    echo "  $V_TESTS"
  else
    echo "This run produced NO test total: the tests leg did not pass (forced), or"
    echo "its output could not be parsed. Say that in your session-log fragment. A"
    echo "number from another run, or another tree, is worse than no number."
  fi
  # The next steps of the ritual, printed where the agent is looking (TOOL-55).
  echo
  echo "Then write up PLAN.md and your session log, cut your stats row, and finish:"
  echo "  ./scripts/task.sh finish $id ${who:-<your session id>} -m \"<what shipped, one line>\""
  if in_linked_worktree; then
    echo "finish commits this whole workspace tree (it is yours alone, D75), lands"
    echo "it -- rebasing and re-running this gate first if a neighbour landed since"
    echo "-- releases the claim, and prints the D18 queue block your report owes"
    echo "(TOOL-76). The two acts are still separate commands when you need them"
    echo "one at a time: commit $id, then land $id."
  else
    echo "finish commits your work here on the integration branch itself, pushes"
    echo "the branch to the board so workspaces base on it, releases the claim,"
    echo "and prints the D18 queue block your report owes (TOOL-76). The split"
    echo "commands remain: commit $id, then land $id."
  fi
  stale_ideas "$id"
  echo
  echo "Newly unblocked:"
  local id2 any=0
  while IFS=$'\t' read -r id2 _d _f t; do
    if [[ "$(state_of "$id2")" == "available" ]]; then any=1; echo "  $id2  --  $(brief_of "$t")"; fi
  done < <(rows)
  if [[ "$any" -eq 0 ]]; then
    echo "  (nothing -- ask the user what to do next)"
  fi
  return 0
}

cmd_release() {
  local id="${1:-}" owner wpath
  [[ -n "$id" ]] || { echo "usage: task.sh release <id> [who]" >&2; exit 2; }
  if is_claimed "$id"; then
    owner="$(owner_of "$id")"
    echo "released $id (was $owner since $(claimed_at "$id"))"
    board_delete_ref "refs/aurora/claims/$id"
    claim_table_drop "$id"
    # After the release, not before (TOOL-40): a stale-claim takeover is a
    # legitimate use of exactly this path, so the warning is a note about what
    # just happened rather than a question about whether it should.
    warn_foreign_claim "$id" "$owner" "$(resolve_caller "${2:-}")" "Releasing"
  else
    echo "'$id' was not claimed"
  fi
  # A released task's workspace is NOT removed (D75): it holds the abandoned
  # work-in-progress, which is exactly what the next holder -- or the user --
  # may want to inspect or salvage. Removal is a deliberate act.
  wpath="$(workspace_path "$id" 2>/dev/null)" || wpath=""
  if [[ -n "$wpath" && -d "$wpath" ]]; then
    echo "note: the workspace for '$id' still exists and keeps its work:" >&2
    echo "  $wpath" >&2
    echo "  Inspect or salvage there. Remove it only deliberately:" >&2
    echo "    ./scripts/task.sh workspace remove $id        # refuses unlanded work" >&2
    echo "    git worktree remove --force $wpath            # destroys it, by hand" >&2
  fi
  return 0
}

# ------------------------------------------------------ commit (D75; was D59)
#
# The finishing commit, as a command instead of a recipe an agent retypes.
#
# What this section USED to be: D54 made commits go by pathspec because the
# index was ONE object shared by every agent; D56 and TOOL-58 grew staging
# exceptions for paths git had never seen (the marker, new source files,
# coordination rows, briefs, the session-log fragment -- five classes of
# `git add`); D59 and TOOL-63 dropped paths a live neighbour held, after
# fe095c8 published another agent's half-written file at HEAD from inside a
# fully compliant ritual; and every write was retried around a shared
# `index.lock`. All of it guarded one configuration: many sessions, one
# working tree, one index.
#
# D75 retires that configuration, so the machinery is GONE, not gated off. A
# session works in its own workspace -- or, for the user's solo flow, in a
# primary checkout no other session shares -- so everything dirty in this tree
# is this session's own work by construction, and the finishing commit is the
# whole tree: `git add -A`, one commit, no pathspec. The five staging classes
# collapse into the add; the index retry dies because no other session can
# hold this tree's index; the held-path drop dies because a neighbour's
# half-written work cannot be IN this tree.
#
# One guard survives, in the primary only: a dirty path that a LIVE foreign
# claim owns is evidence the configurations have been mixed -- an old-style
# session still sharing this checkout, or an edit across a claim boundary --
# and publishing it under this session's message is exactly the fe095c8 smear.
# The commit refuses whole. In a workspace the same evidence cannot exist, so
# the guard does not run there.

commit_usage() {
  echo 'usage: task.sh commit <id> [who] -m "<what shipped, one line>"' >&2
  echo "  The finishing commit (D75): records this tree WHOLE -- a workspace" >&2
  echo "  holds nothing but this session's work, so there is no pathspec to" >&2
  echo "  build and nothing to hold back. Then publish it:" >&2
  echo "    ./scripts/task.sh land <id> [who]" >&2
  return 0
}

# Coordination files an agent filed in the PRIMARY while working in a
# workspace (TOOL-97). A whole-tree commit records THIS tree, so such a file
# is in no commit of this session's: it does not land, the row it holds is
# invisible to every workspace, and as an untracked path it makes the
# primary's own `task.sh sync` refuse until someone deals with it.
#
# A WARNING, never a refusal, for the reason the primary-tree guard above is
# the opposite: that guard fires on this tree, which the caller owns; this one
# reports another tree, where the file may belong to a session doing its own
# filing (an ideas pass commits in the primary by design). Refusing would let
# a neighbour's untracked row block this session's finish.
#
# The four coordination directories only. A general untracked-file report from
# the primary would be noise -- the user's scratch, a half-written note -- and
# noise is what makes a warning unread.
warn_stranded_rows() {
  in_linked_worktree || return 0
  local prim line path listed=""
  prim="$(primary_root)" || return 0
  [[ -n "$prim" && "$prim" != "$ROOT" ]] || return 0
  while IFS= read -r line; do
    case "$line" in '??'*) ;; *) continue ;; esac
    path="${line#?? }"
    [[ -n "$path" ]] || continue
    listed="$listed    $path"$'\n'
  done < <(git -C "$prim" status --porcelain --untracked-files=all \
             -- .aurora/tasks.d .aurora/ideas.d PLAN.d SESSIONS.d 2>/dev/null)
  [[ -n "$listed" ]] || return 0
  echo "note: the PRIMARY checkout holds UNCOMMITTED coordination files:" >&2
  printf '%s' "$listed" >&2
  echo "  Rows are written in the tree that holds the claim (TOOL-97). If any" >&2
  echo "  of those are yours, move them here BEFORE committing -- this commit" >&2
  echo "  records this tree alone, so a row left there lands nowhere, and it" >&2
  echo "  makes the primary's own 'task.sh sync' refuse:" >&2
  echo "    mv $prim/<path> $ROOT/<path>" >&2
  echo "  If another session is filing in the primary, this is not yours." >&2
  return 0
}

cmd_commit() {
  local id="${1:-}" who="" msg="" have_msg=0
  [[ -n "$id" ]] || { commit_usage; exit 2; }
  case "$id" in -*) commit_usage; exit 2 ;; esac
  exists "$id" || die_unknown_task "$id"
  shift || true

  # Same shape as `done <id> [who] [--flag]`: a bare word is the caller, and an
  # unknown flag is a usage error rather than something that falls through into
  # the caller slot.
  while [[ $# -gt 0 ]]; do
    case "$1" in
      -m|--message)
        msg="${2:-}"
        have_msg=1
        if [[ -z "$msg" ]]; then
          echo "error: -m requires a message" >&2
          commit_usage
          exit 2
        fi
        shift 2 ;;
      -*)
        echo "error: unexpected option '$1'" >&2
        commit_usage
        exit 2 ;;
      *)
        if [[ -n "$who" ]]; then
          echo "error: unexpected argument '$1' (the caller is already '$who')" >&2
          commit_usage
          exit 2
        fi
        who="$1"
        shift ;;
    esac
  done

  if [[ "$have_msg" -eq 0 ]]; then
    echo "error: a commit message is required -- the convention is '<id>: <what shipped>'" >&2
    commit_usage
    exit 2
  fi

  if ! git -C "$ROOT" rev-parse --git-dir >/dev/null 2>&1; then
    echo "error: $ROOT is not a git repository, so there is nothing to commit to" >&2
    exit 1
  fi

  # A stopped replay owns the index (TOOL-67): `git commit` there would fold
  # the resolution into a rebase git is still driving, which is how a replay
  # turns into a history nobody meant. The two ways out are land's, and this
  # is where an agent hits the wall -- so it is where they are named.
  if rebase_in_progress; then
    echo "REFUSING: a land replay is stopped in this workspace, so the index is" >&2
    echo "  git's, not yours -- committing on top of it would fold your" >&2
    echo "  resolution into a rebase still in flight. Finish it, or undo it:" >&2
    echo "    ./scripts/task.sh land $id ${who:-<your session id>} --continue" >&2
    echo "    ./scripts/task.sh land $id ${who:-<your session id>} --abort" >&2
    exit 1
  fi

  # One board snapshot: the primary-tree guard below asks claim_owning_path
  # per dirty file, and each of those runs in a $( ) subshell, which inherits
  # this parent-shell sync instead of re-fetching.
  board_sync

  # Advisory, exactly as in `done` (TOOL-40): an unresolvable caller costs the
  # finished-by line below and nothing else.
  who="$(resolve_caller "$who")"

  # ------------------------------------------------------------- the marker
  #
  # `finished-by:` (IDEA-157). The marker records the LOCK's owner, so a
  # stale-claim takeover -- the recovery AGENTS.md documents -- credits the
  # agent that ABANDONED the row, permanently and in the committed record.
  # Written here rather than in `done` because the marker's own `owner:` line
  # is what survives to compare against.
  local marker="$DONE/$id" marker_owner="" credited=""
  if [[ -f "$marker" ]]; then
    marker_owner="$(sed -n 's/^owner: //p' "$marker" | head -1)"
    if [[ -n "$who" && -n "$marker_owner" && "$marker_owner" != "unknown" ]] &&
       [[ "$(stem_of "$marker_owner")" != "$(stem_of "$who")" ]] &&
       ! grep -q '^finished-by: ' "$marker"; then
      printf 'finished-by: %s\n' "$who" >> "$marker"
      credited="$who"
    fi
  else
    echo "warning: '$id' has no completion marker, so this is not a finishing" >&2
    echo "  commit. Run 'task.sh done $id' first unless you meant to commit" >&2
    echo "  work in progress." >&2
  fi

  # ------------------------------------------------ the primary-tree guard
  #
  # Kept from the old world, and the ONLY survivor of it: in the primary, a
  # dirty path a live foreign claim owns means two sessions' work may be in
  # one tree -- the fe095c8 configuration -- and a whole-tree commit would
  # publish theirs under this message. Refused outright: unlike the old
  # pathspec drop there is no marker to strand (`done` keeps the claim until
  # `land` now), so refusal costs a re-run after the human sorts it out,
  # not a board lie.
  local dirty_path hit held=""
  if ! in_linked_worktree; then
    while IFS= read -r dirty_path; do
      [[ -n "$dirty_path" ]] || continue
      if hit="$(claim_owning_path "$id" "$dirty_path")"; then
        held="$held  $dirty_path -- $hit"$'\n'
      fi
    done < <(git -C "$ROOT" status --porcelain --untracked-files=all 2>/dev/null |
               sed -e 's/^...//' -e 's/^.* -> //')
    if [[ -n "$held" ]]; then
      echo "REFUSING: this is the PRIMARY checkout and the tree carries changes" >&2
      echo "inside a LIVE foreign claim's files -- a whole-tree commit would" >&2
      echo "publish another session's work in progress under your message:" >&2
      printf '%s' "$held" >&2
      echo "  If that agent is working in this checkout, it must move to a" >&2
      echo "  workspace (task.sh workspace <their id>). If the edit is yours," >&2
      echo "  it crosses a claim boundary: talk to the holder. Nothing was" >&2
      echo "  committed." >&2
      exit 1
    fi
  fi

  # ------------------------------------- rows stranded in the primary (TOOL-97)
  #
  # The mirror of the primary-tree guard above, and the reason it is a WARNING
  # rather than a refusal: what it reports may be another session's filing, in
  # a tree this command does not own and must not write to. Said BEFORE the
  # commit so moving a row and re-running is the whole recovery.
  warn_stranded_rows

  # ------------------------------------------------------------- the commit
  if [[ -z "$(git -C "$ROOT" status --porcelain --untracked-files=all 2>/dev/null)" ]]; then
    echo "error: nothing to commit for '$id' -- the tree matches HEAD." >&2
    exit 1
  fi

  # The whole tree, including new files: this tree is this session's work and
  # nothing else (D75), which is the invariant the workspace model buys.
  if ! git -C "$ROOT" add -A 2>&1; then
    echo "REFUSING: git add failed, so nothing was committed." >&2
    exit 1
  fi

  # The message convention, applied rather than remembered.
  case "$msg" in
    "$id:"*) ;;
    *) msg="$id: $msg" ;;
  esac

  if ! git -C "$ROOT" commit --quiet -m "$msg" 2>&1; then
    echo "REFUSING: git commit failed, so nothing landed. The tree is staged;" >&2
    echo "  re-running this command retries the commit." >&2
    exit 1
  fi

  echo "COMMITTED $(git -C "$ROOT" rev-parse --short HEAD)  $msg"
  echo
  git -C "$ROOT" show --name-status --format= HEAD | sed 's/^/  /'
  echo
  echo "READ THE LIST. Every path above is now recorded under your message;"
  echo "a whole-tree commit stages scratch files as readily as work, and this"
  echo "tree being yours alone is what makes that safe -- and yours to check."
  if [[ -n "$credited" ]]; then
    echo
    echo "finished-by: $credited -- the marker credited $marker_owner, who held the"
    echo "lock; you finished it. Both names are now in the committed record."
  fi

  if [[ -f "$marker" ]]; then
    echo
    echo "Now publish it to the integration line -- this is what releases the"
    echo "claim and lets dependents see the marker:"
    echo "  ./scripts/task.sh land $id ${who:-<your session id>}"
  fi

  # PLAN.md's citations, re-run here because `done`'s leg ran BEFORE this
  # session wrote its PLAN.md section (TOOL-58; the rider is IDEA-181's fix).
  # The ritual is done-then-write-up, so an anchor added in the write-up is
  # first checked by the NEXT session's gate -- which goes red for a line that
  # agent did not write and cannot attribute. Measured twice on 2026-08-09.
  #
  # WARNS, and only after the commit has landed: the point is that the author
  # sees the broken anchor while the section is still theirs, not that the
  # commit becomes a second gate. A brief carries anchors exactly as PLAN.md
  # does (D71), so either path in the commit re-runs the checker.
  local citations="$ROOT/scripts/check_citations.sh" clog
  if git -C "$ROOT" show --name-only --format= HEAD 2>/dev/null |
       grep -qE '^PLAN\.md$|^PLAN\.d/'; then
    if [[ ! -x "$citations" ]]; then
      echo >&2
      echo "citations NOT CHECKED -- scripts/check_citations.sh is missing or not" >&2
      echo "  executable, so the plan prose you just committed is unread." >&2
    elif ! clog="$("$citations" 2>&1)"; then
      echo >&2
      echo "PLAN CITATIONS are RED, and this commit landed anyway (D24):" >&2
      printf '%s\n' "$clog" | grep -F FINDING | sed 's/^/  /' >&2 || true
      echo "  done ran this leg BEFORE you wrote your section, so an anchor added" >&2
      echo "  in the write-up is first seen here. Fix it NOW and re-run this" >&2
      echo "  command: left alone it refuses the NEXT agent's done, for a line" >&2
      echo "  they did not write and cannot attribute." >&2
    fi
    # The fill-time hook (TOOL-299): the same re-check `done` runs, scoped to
    # the claimed task's brief, so a frozen citation in the brief being
    # committed is named with its file rather than lost in the full-tree
    # output above (which cannot attribute it either).
    local tbrief="$PLAN_D/$id.md"
    if [[ -n "$id" && -f "$tbrief" ]]; then
      brief_frozen_gate "$tbrief" "${tbrief#"$ROOT"/}" || true
    fi
  fi

  return 0
}

# ----------------------------------------------- workspace / land / sync (D75)

# How many times `land` re-fetches, rebases and retries a rejected push before
# giving up. A rejection means someone landed in the window; five losses in a
# row is not bad luck but the signal that too many agents are landing at once,
# and D65 wants that reported rather than spun on.
LAND_MAX_ATTEMPTS=5

# The claimed id's OWN row and brief, carried into the workspace being cut --
# and nothing else (TOOL-97, promotes IDEA-192).
#
# The case this exists for is the documented "Add a task" path: file the row,
# claim it, work on it. The row file is untracked in the tree it was written
# in, the workspace is cut at the BOARD TIP, so the workspace's own `show`,
# `lint`, `done` and `commit` never see it -- and, because the finishing
# commit records the workspace whole, the row never lands either. Both halves
# were measured (TOOL-69, PERF-3), and both were recovered by hand.
#
# Scope is the whole safety here. D75's value is that a workspace holds this
# session's work and NOTHING else, so a general sync of untracked paths from
# the primary would reintroduce exactly the shared-tree contamination the
# stage exists to end. Two paths move, both named by the claimed id:
# `.aurora/tasks.d/<id>.tsv` and `PLAN.d/<id>.md`.
#
# MOVE when the source is untracked, copy when it is tracked. An untracked
# copy left behind makes the primary's `task.sh sync` refuse (a dirty tree is
# a refusal there, and rightly), and two divergent copies of one row is the
# worse failure -- while a TRACKED file belongs to the tree's history and is
# never this command's to delete.
#
# Nothing moves for an UNCLAIMED id, and that is the rule stated exactly:
# rows live in the tree that holds the claim, so with no claim there is no
# such tree. A workspace may be built speculatively and never worked -- the
# suite builds twenty in one pass -- and taking the primary's only copy of a
# row into a tree nobody has claimed would strand it there and make the tree
# unreclaimable. Claim first, then the workspace, which is what `start` does;
# a workspace cut before the claim carries the row when it is re-attached.
carry_claim_files() { # carry_claim_files <id> <workspace-path>
  local id="$1" path="$2" rel src dst carried=0 moved=0
  is_claimed "$id" || return 0
  for rel in ".aurora/tasks.d/$id.tsv" "PLAN.d/$id.md"; do
    src="$ROOT/$rel"
    dst="$path/$rel"
    [[ -f "$src" ]] || continue
    [[ -e "$dst" ]] && continue
    mkdir -p "$(dirname "$dst")"
    cp "$src" "$dst" || continue
    carried=$(( carried + 1 ))
    if [[ -z "$(git -C "$ROOT" ls-files -- "$rel" 2>/dev/null)" ]]; then
      rm -f "$src"
      moved=$(( moved + 1 ))
      echo "  carried into the workspace: $rel (MOVED -- untracked in $ROOT)" >&2
    else
      echo "  carried into the workspace: $rel (copied -- tracked here, so this" >&2
      echo "    tree keeps its own; the workspace's base predates the commit)" >&2
    fi
  done
  if [[ "$carried" -gt 0 ]]; then
    echo "  A row filed here is untracked and absent from the board tip this" >&2
    echo "  workspace is cut at, so leaving it behind is what made 'done' inside" >&2
    echo "  a workspace refuse 'unknown task' for an id on screen (TOOL-97)." >&2
    if [[ "$moved" -gt 0 ]]; then
      echo "  Rows live in the tree that holds the claim, so there is now exactly" >&2
      echo "  ONE copy -- in the workspace, where it rides your finishing commit." >&2
    fi
  fi
  return 0
}

cmd_workspace() {
  local sub="${1:-}"
  case "$sub" in
    "")
      echo "usage: task.sh workspace <id> [who]   # create/attach the task's worktree" >&2
      echo "       task.sh workspace list         # every workspace and its state" >&2
      echo "       task.sh workspace remove <id>  # remove a landed, clean workspace" >&2
      echo "       task.sh workspace sweep        # remove EVERY landed, clean," >&2
      echo "                                      # unclaimed workspace (TOOL-66)" >&2
      exit 2 ;;
    list)
      cmd_workspace_list; return 0 ;;
    remove)
      shift; cmd_workspace_remove "${1:-}"; return 0 ;;
    sweep)
      cmd_workspace_sweep; return 0 ;;
  esac

  local id="$sub" who="${2:-}"
  exists "$id" || die_unknown_task "$id"

  command -v git >/dev/null 2>&1 || { echo "error: git is not installed" >&2; exit 1; }
  board_sync

  if is_done "$id"; then
    echo "error: '$id' is already done -- a workspace for it would have nothing to do" >&2
    exit 1
  fi

  local branch
  if ! branch="$(integration_branch)"; then
    echo "error: the primary checkout is not on a branch, so there is no" >&2
    echo "  integration line to base a workspace on. Check out the working" >&2
    echo "  branch there first." >&2
    exit 1
  fi

  # The board's copy of the branch is what workspaces base on (D75): it is
  # where lands go, so it is the only tip guaranteed to contain every landed
  # task -- the primary may lag it. Seed or fast-forward it from the local
  # branch first, so the first workspace after a cutover needs no special case.
  ensure_board_branch "$branch" || exit 1
  local tip; tip="$(board_branch_tip "$branch")"
  if [[ -z "$tip" ]]; then
    echo "error: the board has no '$branch' branch even after seeding" >&2
    exit 1
  fi

  local path
  path="$(workspace_path "$id")" || { echo "error: cannot locate the primary checkout" >&2; exit 1; }

  if [[ -d "$path" ]]; then
    # Attach, idempotently: the workspace survives across sessions of one
    # claim, and a re-run must hand back the same path rather than fail.
    if git -C "$path" rev-parse --git-dir >/dev/null 2>&1 &&
       [[ "$(git -C "$path" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" == "$(git_common_dir)" ]]; then
      echo "$path"
      echo >&2
      echo "workspace for '$id' already exists -- attached, not recreated." >&2
      if ! git -C "$path" merge-base --is-ancestor "$tip" HEAD 2>/dev/null; then
        echo "  Its base is BEHIND the integration line; 'task.sh land' from" >&2
        echo "  inside it will rebase across the landed work when you finish." >&2
      fi
      # On the ATTACH path too (TOOL-97): a row filed after the workspace was
      # cut is the same stranding, and re-running this command is then the
      # whole recovery -- which is what "never copy a row by hand" needs.
      carry_claim_files "$id" "$path"
      return 0
    fi
    echo "error: $path exists but is not a worktree of this repository." >&2
    echo "  Move it aside, or remove it by hand, then re-run." >&2
    exit 1
  fi

  mkdir -p "$(work_base)"
  if ! git -C "$ROOT" worktree add --quiet --detach "$path" "$tip"; then
    echo "error: git worktree add failed for $path" >&2
    exit 1
  fi

  # The build cache is PER-WORKTREE -- cargo's default, left alone -- and that
  # is a measured decision, not an omission (D75). A shared target dir was
  # built first and looked good (11s first gate vs 20s cold, 2s steady), and
  # then served the PRIMARY a stale test binary compiled from a REMOVED
  # workspace's sources: cargo's freshness is mtime-based and its artifact
  # slot is last-writer-wins, so trees whose files are older than another
  # tree's build run that other tree's code -- 16 invariant-gate tests failed
  # reading a deleted path, and a green gate over the WRONG tree's sources is
  # the unacceptable version of the same accident. ~20s and ~857MB once per
  # workspace (measured) buys gates that only ever test the tree they run in.
  # sccache is the recorded upgrade path if the cold build ever matters.

  # This session's identity records travel with it (D53/D74): resolve_caller
  # in the workspace reads the workspace's own .aurora/session/, and an agent
  # who minted an id in the primary would otherwise arrive nameless. `/.` so
  # the dotfiles come too -- the directory ignores ITSELF via its .gitignore,
  # and a copy that drops it leaves the records untracked-visible, which
  # blocks `workspace remove` (same measurement).
  if [[ -d "$SESSIONS" ]]; then
    mkdir -p "$path/.aurora/session"
    cp -R "$SESSIONS/." "$path/.aurora/session/" 2>/dev/null || true
  fi

  echo "$path"
  echo >&2
  echo "WORKSPACE for '$id' at $(git -C "$path" rev-parse --short HEAD) (board '$branch' tip)" >&2
  # The claimed row and its brief, if this tree is the only place they exist
  # (TOOL-97). Printed here, inside the workspace block, because it changes
  # which tree the agent's own row is in and that is not a detail.
  carry_claim_files "$id" "$path"
  if ! is_claimed "$id"; then
    echo "  note: '$id' has no live claim -- claim it before working:" >&2
    echo "    ./scripts/task.sh claim $id ${who:-<your session id>}" >&2
    # The row is in THIS tree only, and nothing carried it: the carry runs for
    # a claimed id alone (TOOL-97), so say what the re-run is for rather than
    # leaving the agent to meet `unknown task` inside the workspace.
    if [[ -f "$TASKS_D/$id.tsv" && -z "$(git -C "$ROOT" ls-files -- ".aurora/tasks.d/$id.tsv" 2>/dev/null)" ]]; then
      echo "    ./scripts/task.sh workspace $id ${who:-<your session id>}   # then re-run THIS:" >&2
      echo "  '$id' is filed here and committed nowhere, so the workspace above does" >&2
      echo "  not have its row yet; the re-run carries the row and brief across." >&2
    fi
  else
    warn_foreign_claim "$id" "$(owner_of "$id")" "$(resolve_caller "$who")" "Building a workspace for"
  fi
  echo "  Work THERE for the whole session:" >&2
  echo "    cd $path" >&2
  echo "  Everything runs as usual from inside it (pnpm test:core, done, commit)." >&2
  echo "  Its build cache is its own (D75: a shared one served stale binaries" >&2
  echo "  across trees), so the FIRST gate pays a one-time cold build (~20s" >&2
  echo "  measured; ~2s after) -- and crate-wide cargo fmt is safe: the tree" >&2
  echo "  is yours alone." >&2
  echo "  Rows owning .svelte/.ts files: pnpm install --offline --frozen-lockfile" >&2
  echo "  (store-linked, measured 0.3s) before pnpm typecheck." >&2
  echo "  FILE HERE, not in the primary (TOOL-97): a task row, an idea row, a" >&2
  echo "  PLAN.d brief or your session-log fragment written in the primary is" >&2
  echo "  invisible to this tree's show/lint/done and rides no commit of yours." >&2
  echo "  Finish with: done -> write-up -> stats -> finish (commit+land+the D18" >&2
  echo "  queue block, TOOL-76), then from the primary:" >&2
  echo "    ./scripts/task.sh sync   # sweeps this workspace once it is landed" >&2
  echo "                             # and the claim released (TOOL-66)" >&2
  return 0
}

cmd_workspace_list() {
  local base wt_path wt_head line id state tip branch synced=0
  base="$(work_base)" || { echo "error: cannot locate the primary checkout" >&2; exit 1; }
  branch="$(integration_branch)" || branch=""
  # Soft, so the list still renders beside an absent board (CI); claim
  # liveness is annotated only when the board actually answered, because a
  # guess about a claim is the D73 sin.
  if board_soft_sync >/dev/null 2>&1; then synced=1; fi
  tip=""
  if [[ -n "$branch" && "$synced" -eq 1 ]]; then
    tip="$(board_branch_tip "$branch")" || tip=""
  fi
  wt_path=""; wt_head=""
  local any=0
  while IFS= read -r line; do
    case "$line" in
      worktree\ *)  wt_path="${line#worktree }" ;;
      HEAD\ *)      wt_head="${line#HEAD }" ;;
      "")
        if [[ -n "$wt_path" ]] && [[ "$wt_path" == "$base"/* ]]; then
          any=1
          id="${wt_path##*/}"
          state=""
          if [[ -n "$(git -C "$wt_path" status --porcelain 2>/dev/null)" ]]; then
            state="dirty"
          else
            state="clean"
          fi
          if [[ -n "$tip" ]] && git -C "$wt_path" merge-base --is-ancestor HEAD "$tip" 2>/dev/null; then
            state="$state, landed"
          else
            state="$state, UNLANDED work"
          fi
          # The sweep's dry run (TOOL-66): "clean, landed" with no live claim
          # is exactly what `workspace sweep` will reclaim.
          if [[ "$synced" -eq 1 ]] && is_claimed "$id"; then
            state="$state, claim live"
          fi
          printf '%-11s %s  (%s)  %s\n' "$id" "$(git -C "$wt_path" rev-parse --short "$wt_head" 2>/dev/null || echo '?')" "$state" "$wt_path"
        fi
        wt_path=""; wt_head="" ;;
    esac
  done < <(git -C "$ROOT" worktree list --porcelain 2>/dev/null; echo)
  if [[ "$any" -eq 0 ]]; then
    echo "no workspaces under $base"
  fi
  return 0
}

cmd_workspace_remove() {
  local id="${1:-}" path tip branch
  [[ -n "$id" ]] || { echo "usage: task.sh workspace remove <id>" >&2; exit 2; }
  path="$(workspace_path "$id")" || { echo "error: cannot locate the primary checkout" >&2; exit 1; }
  if [[ ! -d "$path" ]]; then
    echo "no workspace at $path"
    return 0
  fi
  if [[ "$(cd "$path" 2>/dev/null && pwd)" == "$(cd "$ROOT" && pwd)" ]]; then
    echo "error: you are INSIDE this workspace; cd to the primary checkout first:" >&2
    echo "  cd $(primary_root)" >&2
    exit 1
  fi
  # Two refusals before the destructive step, so `remove` is safe to type:
  # visible work (tracked edits or untracked non-ignored files), and commits
  # the integration line does not contain. Ignored residue -- node_modules,
  # .cargo, a private target/ -- is expected and is what the --force below is
  # for, ONLY once both checks have passed.
  if [[ -n "$(git -C "$path" status --porcelain 2>/dev/null)" ]]; then
    echo "error: the workspace for '$id' has uncommitted work:" >&2
    git -C "$path" status --porcelain 2>/dev/null | sed 's/^/  /' >&2
    echo "  Commit and land it, or discard it by hand:" >&2
    echo "    git worktree remove --force $path" >&2
    exit 1
  fi
  board_sync
  branch="$(integration_branch)" || branch=""
  tip=""
  if [[ -n "$branch" ]]; then tip="$(board_branch_tip "$branch")" || tip=""; fi
  if [[ -z "$tip" ]] || ! git -C "$path" merge-base --is-ancestor HEAD "$tip" 2>/dev/null; then
    echo "error: the workspace for '$id' holds commits the integration line does" >&2
    echo "  not contain. Land them first ('task.sh land $id' from inside it), or" >&2
    echo "  discard them by hand: git worktree remove --force $path" >&2
    exit 1
  fi
  # Third refusal (TOOL-66): a LIVE claim means a session still calls this
  # tree its base -- a WIP land leaves exactly this state (clean, landed,
  # claim kept, D75), and removing it takes a working directory out from
  # under a running agent. Checked after the content guards so the message
  # names the most actionable problem first.
  if is_claimed "$id"; then
    echo "error: '$id' holds a LIVE claim ($(owner_of "$id")) -- its workspace is" >&2
    echo "  that session's base, not residue (a WIP land keeps the claim, D75)." >&2
    echo "  If the claim is genuinely dead, release it first:" >&2
    echo "    ./scripts/task.sh release $id" >&2
    echo "  or discard the tree by hand: git worktree remove --force $path" >&2
    exit 1
  fi
  if ! git -C "$ROOT" worktree remove --force "$path" 2>&1; then
    echo "error: git worktree remove failed" >&2
    exit 1
  fi
  echo "removed workspace $path (its commits are on the integration line)"
  return 0
}

# KiB -> a human figure ("861M", "1.7G"): the sweep's receipts are the point
# of TOOL-66 -- a reclaimed workspace is ~1GB back (D75 measured the build
# cache alone at ~865MB), and "swept 3" with no size would hide exactly the
# number the user asked for.
human_kb() { # human_kb <kib>
  awk -v v="${1:-0}" 'BEGIN {
    split("K M G T", u, " "); i = 1
    while (v >= 1024 && i < 4) { v /= 1024; i++ }
    fmt = (v >= 10 || i == 1) ? "%.0f%s" : "%.1f%s"
    printf fmt, v, u[i]
  }'
}

# One reclamation pass over every workspace (TOOL-66, promotes IDEA-188):
# remove each tree that is CLEAN, fully LANDED and UNCLAIMED -- the state the
# finishing ritual walks away from, since `land` releases the claim only once
# the completion marker is on the integration line. The refusals are the
# feature ("safe by construction"): a dirty or unlanded tree holds work, a
# claimed id's tree is a live session's base even when clean and landed (a
# WIP land keeps the claim, D75), and the tree this command runs from cannot
# be removed out from under it. Requires a prior board_sync (tip + claim
# table). $2 picks the report: `verbose` (the standalone subcommand) names
# every kept tree and why; `quiet` (sync's auto-run) prints removals only,
# because an in-flight fleet's dirty workspaces are sync's normal
# surroundings, not news.
workspace_sweep() { # workspace_sweep <branch> <verbose|quiet>
  local branch="${1:-}" verbose="${2:-quiet}" base tip own
  base="$(work_base)" || { echo "error: cannot locate the primary checkout" >&2; return 1; }
  tip=""
  if [[ -n "$branch" ]]; then tip="$(board_branch_tip "$branch")" || tip=""; fi
  if [[ -z "$tip" ]]; then
    if [[ "$verbose" == verbose ]]; then
      echo "the board has no '${branch:-?}' branch tip, so nothing is provably"
      echo "landed -- sweeping nothing."
    fi
    return 0
  fi
  own="$(cd "$ROOT" && pwd)"
  local line wt_path="" id why kb swept=0 kept=0 seen=0 freed_kb=0
  while IFS= read -r line; do
    case "$line" in
      worktree\ *) wt_path="${line#worktree }" ;;
      "")
        if [[ -n "$wt_path" && "$wt_path" == "$base"/* ]]; then
          seen=$(( seen + 1 ))
          id="${wt_path##*/}"
          why=""
          if [[ "$(cd "$wt_path" 2>/dev/null && pwd)" == "$own" ]]; then
            why="the tree this command runs from"
          elif [[ -n "$(git -C "$wt_path" status --porcelain 2>/dev/null)" ]]; then
            why="uncommitted work in the tree"
          elif ! git -C "$wt_path" merge-base --is-ancestor HEAD "$tip" 2>/dev/null; then
            why="commits the integration line does not contain"
          elif is_claimed "$id"; then
            why="live claim held by $(owner_of "$id")"
          fi
          if [[ -n "$why" ]]; then
            kept=$(( kept + 1 ))
            if [[ "$verbose" == verbose ]]; then
              echo "  kept  '$id' -- $why"
            fi
          else
            kb="$(du -sk "$wt_path" 2>/dev/null | cut -f1)" || kb=0
            case "$kb" in *[!0-9]*|'') kb=0 ;; esac
            if git -C "$ROOT" worktree remove --force "$wt_path" >/dev/null 2>&1; then
              swept=$(( swept + 1 ))
              freed_kb=$(( freed_kb + kb ))
              echo "  swept '$id' -- landed, clean, unclaimed ($(human_kb "$kb") freed)"
            else
              kept=$(( kept + 1 ))
              echo "  kept  '$id' -- git worktree remove failed; inspect by hand" >&2
            fi
          fi
        fi
        wt_path="" ;;
    esac
  done < <(git -C "$ROOT" worktree list --porcelain 2>/dev/null; echo)
  if [[ "$swept" -gt 0 ]]; then
    echo "reclaimed $swept workspace(s), $(human_kb "$freed_kb") freed"
  elif [[ "$verbose" == verbose ]]; then
    if [[ "$seen" -eq 0 ]]; then
      echo "no workspaces under $base"
    else
      echo "nothing to sweep ($kept workspace(s) kept)"
    fi
  fi
  return 0
}

# The standalone entry point: `task.sh workspace sweep`. Callable from the
# primary or from inside a workspace (its own tree is skipped by name); the
# board is REQUIRED, because without the branch tip and the claim table
# neither "landed" nor "unclaimed" is provable, and guessing is the D73 sin.
cmd_workspace_sweep() {
  command -v git >/dev/null 2>&1 || { echo "error: git is not installed" >&2; exit 1; }
  board_sync
  local branch
  if ! branch="$(integration_branch)"; then
    echo "error: the primary checkout is not on a branch, so nothing is" >&2
    echo "  provably landed and there is nothing safe to sweep." >&2
    exit 1
  fi
  ensure_board_branch "$branch" || exit 1
  workspace_sweep "$branch" verbose
  return 0
}

# ------------------------------------------------- a CONFLICTED land (TOOL-67)
#
# A rebase conflict at `land` used to abort and print `git rebase <tip>` as the
# recovery -- a command the agent reading it cannot run. Three things were
# measured the day that stranded a finished task (IDEA-189): opencode.json
# denies `git rebase*` (D58); flipping that deny mid-session changes nothing,
# because the permission map is read once at session start; and the by-hand
# run stops again at the commit-message editor on a machine with no vim. The
# tool's own advice was the dead end.
#
# What an agent CAN do is the interesting half -- reading two hunks and keeping
# both. So a conflict now STOPS IN THE TREE (conflicted paths for editing, the
# rest staged) and `land --continue` stages the resolution, finishes the
# rebase, RE-GATES (D65 is not optional: a resolved tree is one nobody has
# tested) and pushes. `land --abort` puts the tree back exactly where the old
# abort left it. No git verb is typed by the agent in either path -- driving
# git from inside task.sh is D63, and this closes the last hole in it.

# Telemetry counters for one land attempt (D77). Script-level rather than
# local, because the flow spans cmd_land and the two functions below, and each
# terminal outcome records the same row.
L_T0=0
L_RACES=0
L_REBASES=0
L_REGATE_SECS=0
L_MARKER=no

# Is a rebase in progress in THIS worktree? The state directory hangs off the
# per-worktree git dir, not the shared common dir, so a neighbour's stopped
# rebase never reads as ours.
rebase_in_progress() {
  local gd
  gd="$(git -C "$ROOT" rev-parse --path-format=absolute --git-dir 2>/dev/null)" || return 1
  [[ -n "$gd" ]] || return 1
  [[ -d "$gd/rebase-merge" || -d "$gd/rebase-apply" ]]
}

# The paths git stopped on: unmerged index entries, one per line.
unmerged_paths() {
  git -C "$ROOT" diff --name-only --diff-filter=U 2>/dev/null
  return 0
}

# Of the paths on stdin, those still holding conflict markers. BOTH the
# opening and the closing marker must be present, deliberately: a bare line of
# seven '=' is legal prose, and a resolution that keeps one side verbatim must
# not read as unresolved. -I skips binaries, which markers cannot express at
# all -- there, staging the checked-out side is the only resolution git offers.
conflict_marked_paths() {
  local p
  while IFS= read -r p; do
    [[ -n "$p" ]] || continue
    [[ -f "$ROOT/$p" ]] || continue
    if LC_ALL=C grep -Iq '^<<<<<<< ' "$ROOT/$p" 2>/dev/null \
       && LC_ALL=C grep -Iq '^>>>>>>> ' "$ROOT/$p" 2>/dev/null; then
      printf '%s\n' "$p"
    fi
  done
  return 0
}

# The regate debt a conflicted land leaves behind. Once a replay has started,
# the tree this workspace will publish is one NO gate has seen -- and the agent
# may well need two or three commands to get there (resolve, commit the extra
# file, land again), so the debt cannot live in a shell variable. It is a file
# in the per-worktree git dir: untracked by construction, invisible to
# `git status`, and removed with the workspace. Cleared by a green regate,
# by --abort, and by nothing else -- skipping it would land an untested
# combination, which is precisely what D65 exists to prevent.
land_regate_flag() {
  local gd
  gd="$(git -C "$ROOT" rev-parse --path-format=absolute --git-dir 2>/dev/null)" || return 1
  [[ -n "$gd" ]] || return 1
  printf '%s/aurora-land-regate\n' "$gd"
}

land_regate_mark() {
  local f; f="$(land_regate_flag)" || return 0
  : > "$f" 2>/dev/null || true
  return 0
}

land_regate_owed() {
  local f; f="$(land_regate_flag)" || return 1
  [[ -f "$f" ]]
}

land_regate_clear() {
  local f; f="$(land_regate_flag)" || return 0
  rm -f "$f" 2>/dev/null || true
  return 0
}

indent_lines() { # indent_lines <text>   -- to stderr, four spaces, skipping blanks
  local l
  while IFS= read -r l; do
    [[ -n "$l" ]] && echo "    $l" >&2
  done <<< "${1:-}"
  return 0
}

# Stop AT the conflict and hand the tree to the agent. Never returns.
land_conflict_stop() { # land_conflict_stop <id> <who> <onto> <attempt>
  local id="$1" who="$2" onto="$3" attempt="$4" files n caller
  caller="${who:-<your session id>}"
  files="$(unmerged_paths)"
  n="$(count_lines "$files")"
  land_regate_mark
  echo >&2
  echo "CONFLICT: replaying your commits onto $onto stopped on $n file(s) that" >&2
  echo "  your work and the landed work both changed. The rebase is STOPPED IN" >&2
  echo "  THIS WORKSPACE -- not aborted -- because resolving it is yours to do," >&2
  echo "  and this is where the files are:" >&2
  echo >&2
  indent_lines "$files"
  echo >&2
  echo "  1. Edit each file. Keep BOTH sides where they are independent" >&2
  echo "     additions (two sessions appending to one brief is the common" >&2
  echo "     case); read before dropping either side in source -- a silent" >&2
  echo "     pick is how two green changes become one broken tree." >&2
  echo "  2. ./scripts/task.sh land $id $caller --continue" >&2
  echo "     stages what you resolved, finishes the replay, RE-RUNS the gate" >&2
  echo "     on the result (D65) and pushes." >&2
  echo >&2
  echo "  Giving up instead -- tree back as it was, board untouched, commits" >&2
  echo "  intact:" >&2
  echo "    ./scripts/task.sh land $id $caller --abort" >&2
  echo >&2
  echo "  Do not run 'git rebase' yourself: it is denied to agents (D58), and" >&2
  echo "  this flow is what replaces it (TOOL-67)." >&2
  record_land_event "$id" "$who" conflict workspace "$attempt" \
    "$L_RACES" "$L_REBASES" "$L_REGATE_SECS" "$(( $(date +%s) - L_T0 ))" "$L_MARKER"
  exit 1
}

# Finish a stopped rebase: stage what the agent resolved, continue, and repeat
# for every later commit that conflicts. Returns 0 with the replay complete;
# every other outcome exits, saying which way out applies.
land_resume_rebase() { # land_resume_rebase <id> <who>
  local id="$1" who="$2" caller left marked err rc rounds=0 p
  caller="${who:-<your session id>}"
  while :; do
    rounds=$(( rounds + 1 ))
    if [[ "$rounds" -gt 100 ]]; then
      echo "REFUSING: 100 continue rounds without finishing the replay -- that" >&2
      echo "  is a loop, not a big rebase. Undo it and report:" >&2
      echo "    ./scripts/task.sh land $id $caller --abort" >&2
      exit 1
    fi
    left="$(unmerged_paths)"
    if [[ -n "$left" ]]; then
      marked="$(printf '%s\n' "$left" | conflict_marked_paths)"
      if [[ -n "$marked" ]]; then
        echo "REFUSING: conflict markers are still in $(count_lines "$marked") file(s):" >&2
        indent_lines "$marked"
        echo "  Resolve each one -- keeping both sides where both are additions" >&2
        echo "  -- then re-run:" >&2
        echo "    ./scripts/task.sh land $id $caller --continue" >&2
        echo "  or undo the whole replay:" >&2
        echo "    ./scripts/task.sh land $id $caller --abort" >&2
        exit 1
      fi
      # Staging is mechanical once the markers are gone; the RESOLUTION was
      # the agent's, which is the half a tool must not do for it.
      while IFS= read -r p; do
        [[ -n "$p" ]] || continue
        git -C "$ROOT" add -- "$p" >/dev/null 2>&1 || true
      done <<< "$left"
      echo "-- staged $(count_lines "$left") resolved file(s)"
    fi

    err="$(mktemp "${TMPDIR:-/tmp}/aurora-rebase.XXXXXX")"
    rc=0
    # No editor, at all: `rebase --continue` opens the commit message by
    # default, and this machine has no vim -- measured, from a human shell.
    GIT_EDITOR=true GIT_SEQUENCE_EDITOR=true \
      git -C "$ROOT" -c core.editor=true rebase --continue >/dev/null 2>"$err" || rc=$?
    if [[ "$rc" -eq 0 ]]; then
      rm -f "$err"
      rebase_in_progress || break
      continue
    fi
    if [[ -n "$(unmerged_paths)" ]]; then
      rm -f "$err"
      echo "-- a LATER commit conflicts too"
      land_conflict_stop "$id" "$who" "the integration line" 1
    fi
    if grep -qiE 'no changes|did you forget|nothing to commit' "$err"; then
      # The resolution left this commit with nothing to add: its content is
      # already on the line. Skipping is git's own advice here and is not a
      # silent pick -- there is no change left to apply.
      rm -f "$err"
      echo "-- that commit is empty after the resolution (already on the line); skipping it"
      if ! GIT_EDITOR=true GIT_SEQUENCE_EDITOR=true \
           git -C "$ROOT" -c core.editor=true rebase --skip >/dev/null 2>&1; then
        echo "REFUSING: git could not skip the emptied commit. Undo the replay" >&2
        echo "  and report it: ./scripts/task.sh land $id $caller --abort" >&2
        exit 1
      fi
      rebase_in_progress || break
      continue
    fi
    echo "REFUSING: git could not continue the replay:" >&2
    indent_lines "$(cat "$err")"
    rm -f "$err"
    echo "  Nothing was pushed. The way out, either way:" >&2
    echo "    ./scripts/task.sh land $id $caller --continue   # after fixing the above" >&2
    echo "    ./scripts/task.sh land $id $caller --abort      # tree back as it was" >&2
    exit 1
  done
  echo "-- replay finished: your commits now sit on top of the integration line"
  return 0
}

# Undo a stopped replay. The state the old abort-on-conflict left behind, now
# reached on purpose rather than imposed.
land_abort() { # land_abort <id> <who>
  local id="$1" who="$2" err rc=0
  if ! rebase_in_progress; then
    echo "error: no replay is in progress in this workspace, so there is" >&2
    echo "  nothing to abort. Plain 'task.sh land $id' is what publishes your" >&2
    echo "  commits." >&2
    exit 2
  fi
  err="$(mktemp "${TMPDIR:-/tmp}/aurora-rebase.XXXXXX")"
  git -C "$ROOT" rebase --abort >/dev/null 2>"$err" || rc=$?
  if [[ "$rc" -ne 0 ]]; then
    echo "error: git refused to undo the replay:" >&2
    indent_lines "$(cat "$err")"
    rm -f "$err"
    exit 1
  fi
  rm -f "$err"
  # The tree is back at the commits the gate already saw, so the debt the
  # stopped replay recorded is settled by undoing it.
  land_regate_clear
  git -C "$ROOT" cat-file -e "HEAD:.aurora/done/$id" 2>/dev/null && L_MARKER=yes
  record_land_event "$id" "$who" aborted workspace 0 \
    "$L_RACES" "$L_REBASES" "$L_REGATE_SECS" "$(( $(date +%s) - L_T0 ))" "$L_MARKER"
  echo "ABORTED: the replay is undone -- this workspace is back at $(git -C "$ROOT" rev-parse --short HEAD),"
  echo "  the board did not move, and nothing landed. Your commits are intact."
  echo "  Re-running 'task.sh land $id' hits the same conflict until the two"
  echo "  versions of those files are reconciled; resolving in place is the"
  echo "  shorter road (task.sh land $id --continue, TOOL-67)."
  return 0
}

# The publish half of a land: replay onto the integration tip, gate the result,
# push, retry the race. A named function rather than the body of cmd_land
# because a future `land --queue` (MIGRATION.md Stage D, deferred by D78) needs
# exactly this -- one session's commits, replayed, regated, published -- and a
# second copy of it is how the two would drift (D12).
land_replay_and_push() { # land_replay_and_push <id> <who> <branch> <regate-pending 0|1>
  local id="$1" who="$2" branch="$3" regate_pending="${4:-0}"
  local tip attempt=0 rebased="$regate_pending" resolved="$regate_pending"

  # A debt recorded by an earlier conflicted land outlives the command that
  # incurred it: resolve, commit an extra file, land again -- that last land
  # still owes the gate a run on the combination.
  if land_regate_owed; then regate_pending=1; rebased=1; resolved=1; fi

  if git -C "$ROOT" cat-file -e "HEAD:.aurora/done/$id" 2>/dev/null; then
    L_MARKER=yes
  else
    echo "note: HEAD carries no completion marker for '$id', so this lands work" >&2
    echo "  in progress: the claim stays live and the task stays yours. Run" >&2
    echo "  'task.sh done $id' before the finishing land." >&2
  fi

  while :; do
    attempt=$(( attempt + 1 ))
    if aurora_progress; then
      # Position, not a bar (TOOL-392): the attempt number is the only count
      # a land has, and it is what a watching user asks for after a lost race.
      if [[ "$attempt" -gt 1 ]]; then
        echo "== land attempt $attempt of $LAND_MAX_ATTEMPTS (replaying onto the moved tip) ==" >&2
      else
        echo "== land attempt 1 of $LAND_MAX_ATTEMPTS ==" >&2
      fi
    fi
    if [[ "$attempt" -gt "$LAND_MAX_ATTEMPTS" ]]; then
      echo "REFUSING after $LAND_MAX_ATTEMPTS attempts: every push lost its race." >&2
      echo "  That many landings in a row is the too-many-agents-landing signal" >&2
      echo "  (D65) -- wait a moment and re-run 'task.sh land $id'. Your commits" >&2
      echo "  are safe on this workspace's HEAD." >&2
      record_land_event "$id" "$who" max-attempts workspace "$LAND_MAX_ATTEMPTS" \
        "$L_RACES" "$L_REBASES" "$L_REGATE_SECS" "$(( $(date +%s) - L_T0 ))" "$L_MARKER"
      exit 1
    fi

    tip="$(board_branch_tip "$branch")" || tip=""
    if [[ -z "$tip" ]]; then
      ensure_board_branch "$branch" || exit 1
      tip="$(board_branch_tip "$branch")"
    fi

    if ! git -C "$ROOT" merge-base --is-ancestor "$tip" HEAD 2>/dev/null; then
      # The integration line moved since this workspace based (or last tried):
      # rebase onto it, then RE-GATE, because two green gates over disjoint
      # files can still be red combined and the gate must test what will
      # actually be at the tip (D65).
      echo "-- integration line moved: rebasing onto $(git -C "$ROOT" rev-parse --short "$tip")"
      local rberr
      rberr="$(mktemp "${TMPDIR:-/tmp}/aurora-rebase.XXXXXX")"
      if ! git -C "$ROOT" rebase --quiet "$tip" >/dev/null 2>"$rberr"; then
        if rebase_in_progress; then
          rm -f "$rberr"
          land_conflict_stop "$id" "$who" "$(git -C "$ROOT" rev-parse --short "$tip")" "$attempt"
        fi
        # Not a conflict: git refused the replay outright and left nothing in
        # progress. Say which it was rather than print the conflict recipe at
        # a tree that has no conflict to resolve.
        echo "REFUSING: git could not start the replay onto the integration" >&2
        echo "  tip, and left nothing in progress -- this workspace's HEAD is" >&2
        echo "  untouched and the board did not move:" >&2
        indent_lines "$(head -20 "$rberr")"
        rm -f "$rberr"
        record_land_event "$id" "$who" replay-failed workspace "$attempt" \
          "$L_RACES" "$L_REBASES" "$L_REGATE_SECS" "$(( $(date +%s) - L_T0 ))" "$L_MARKER"
        exit 1
      fi
      rm -f "$rberr"
      rebased=1
      L_REBASES=$(( L_REBASES + 1 ))
      regate_pending=1
    fi

    if [[ "$regate_pending" -eq 1 ]]; then
      echo "-- re-running the gate on the REBASED result (D65)"
      local relog regate_t0
      relog="$(mktemp "${TMPDIR:-/tmp}/aurora-verify.XXXXXX")"
      regate_t0="$(date +%s)"
      run_verification "$id" "$relog"
      L_REGATE_SECS=$(( L_REGATE_SECS + $(date +%s) - regate_t0 ))
      if [[ -n "$V_FAILED" ]]; then
        echo >&2
        echo "REFUSING: the gate is RED on the rebased result -- your work and" >&2
        echo "  the landed work are individually green but broken COMBINED:" >&2
        echo "  FAILED: $V_FAILED" >&2
        show_log "$relog"
        echo "  The rebased commits stay on this workspace's HEAD and NO replay" >&2
        echo "  is left in progress; fix the combination here, re-run done," >&2
        echo "  commit, then land again." >&2
        record_land_event "$id" "$who" regate-red workspace "$attempt" \
          "$L_RACES" "$L_REBASES" "$L_REGATE_SECS" "$(( $(date +%s) - L_T0 ))" "$L_MARKER"
        # The refusal printed the log already (TOOL-388).
        rm -f "$relog"
        exit 1
      fi
      rm -f "$relog"
      regate_pending=0
      # Green on the combination: the debt a conflicted land recorded is paid.
      land_regate_clear
    fi

    # The push IS the compare-and-swap (D65): fast-forward-only for an
    # existing branch, so it succeeds only if HEAD still contains the tip the
    # loop just checked. A rejection means someone landed in between.
    local err rc=0
    err="$(mktemp "${TMPDIR:-/tmp}/aurora-board.XXXXXX")"
    git -C "$ROOT" push --quiet "$BOARD_REMOTE" "HEAD:refs/heads/$branch" 2>"$err" || rc=$?
    if [[ "$rc" -eq 0 ]]; then
      rm -f "$err"
      break
    fi
    if grep -Eq '\[(remote )?rejected\]' "$err"; then
      rm -f "$err"
      echo "-- lost the landing race (someone landed first); refetching"
      L_RACES=$(( L_RACES + 1 ))
      board_resync
      continue
    fi
    # board_die exits, so it removes its own evidence file first (TOOL-388).
    rm -f "$err"
    board_die "landing push failed" "$err"
  done

  board_resync
  record_land_event "$id" "$who" landed workspace "$attempt" \
    "$L_RACES" "$L_REBASES" "$L_REGATE_SECS" "$(( $(date +%s) - L_T0 ))" "$L_MARKER"
  land_release_claim "$id" "$branch"

  echo "LANDED $id at $(git -C "$ROOT" rev-parse --short HEAD) on board '$branch'"
  if [[ "$resolved" -eq 1 ]]; then
    echo "  (a conflict you resolved in place, re-gated, then pushed -- TOOL-67)"
  elif [[ "$rebased" -eq 1 ]]; then
    echo "  (rebased across landed work and re-gated first)"
  fi
  echo
  echo "The primary checkout is now behind the integration line; from there:"
  echo "  ./scripts/task.sh sync    # fast-forward it -- also sweeps landed, claim-free"
  echo "                            # workspaces, this one included after a finishing land"
  echo "  (or target just this tree: ./scripts/task.sh workspace remove $id)"
  return 0
}

land_usage() {
  echo "usage: task.sh land <id> [who]              # publish to the integration line" >&2
  echo "       task.sh land <id> [who] --continue   # finish a conflicted land (TOOL-67)" >&2
  echo "       task.sh land <id> [who] --abort      # undo it; nothing lands" >&2
  return 0
}

cmd_land() {
  local id="" who="" mode=start a
  for a in "$@"; do
    case "$a" in
      --continue) mode="continue" ;;
      --abort)    mode="abort" ;;
      -*)
        echo "error: unknown flag '$a'" >&2
        land_usage
        exit 2 ;;
      *)
        if [[ -z "$id" ]]; then id="$a"
        elif [[ -z "$who" ]]; then who="$a"
        else
          echo "error: too many arguments ('$a') -- the caller slot is single" >&2
          land_usage
          exit 2
        fi ;;
    esac
  done
  [[ -n "$id" ]] || { land_usage; exit 2; }
  exists "$id" || die_unknown_task "$id"
  command -v git >/dev/null 2>&1 || { echo "error: git is not installed" >&2; exit 1; }
  board_sync
  who="$(resolve_caller "$who")"

  # Telemetry counters (D77): the numbers the Stage-D-or-stop accounting reads.
  L_T0="$(date +%s)"; L_RACES=0; L_REBASES=0; L_REGATE_SECS=0; L_MARKER=no

  local branch
  if ! branch="$(integration_branch)"; then
    echo "error: the primary checkout is not on a branch; there is no" >&2
    echo "  integration line to land on." >&2
    exit 1
  fi

  if [[ "$mode" == abort ]]; then
    land_abort "$id" "$who"
    return 0
  fi

  # Landing from the PRIMARY is the solo flow: the commits are already on the
  # integration branch locally, so landing is pushing the branch to the board
  # -- where every workspace bases on it -- and releasing the claim.
  if ! in_linked_worktree; then
    if [[ "$mode" == continue ]]; then
      echo "error: --continue belongs to the WORKSPACE flow -- it finishes a" >&2
      echo "  conflicted replay (TOOL-67), and the primary never replays: it" >&2
      echo "  pushes the branch it is already on." >&2
      exit 2
    fi
    if rebase_in_progress; then
      echo "error: a rebase is in progress in this checkout, so HEAD is a" >&2
      echo "  half-replayed history nobody should publish. Finish or abort it" >&2
      echo "  first, then land." >&2
      exit 1
    fi
    if [[ -n "$(git -C "$ROOT" status --porcelain 2>/dev/null)" ]]; then
      echo "note: uncommitted changes in this checkout stay local -- landing" >&2
      echo "  publishes COMMITS. Run 'task.sh commit $id' first if they are" >&2
      echo "  part of the finish." >&2
    fi
    ensure_board_branch "$branch" || exit 1
    git -C "$ROOT" cat-file -e "HEAD:.aurora/done/$id" 2>/dev/null && L_MARKER=yes
    record_land_event "$id" "$who" landed primary 1 0 0 0 \
      "$(( $(date +%s) - L_T0 ))" "$L_MARKER"
    land_release_claim "$id" "$branch"
    echo "LANDED: board '$branch' is at $(git -C "$ROOT" rev-parse --short "refs/heads/$branch") -- workspaces will base on it."
    return 0
  fi

  # The workspace flow.
  local pending_regate=0
  if [[ "$mode" == continue ]]; then
    if ! rebase_in_progress; then
      echo "error: no replay is in progress in this workspace, so there is" >&2
      echo "  nothing to continue. Plain 'task.sh land $id' publishes your" >&2
      echo "  commits (and stops here again if it conflicts)." >&2
      exit 2
    fi
    land_resume_rebase "$id" "$who"
    pending_regate=1
  elif rebase_in_progress; then
    echo "REFUSING: this workspace is mid-replay from an earlier land that hit" >&2
    echo "  a conflict (TOOL-67). Landing on top of that would publish a" >&2
    echo "  half-replayed history. Files still to resolve:" >&2
    indent_lines "$(unmerged_paths)"
    echo "  Finish it, or undo it:" >&2
    echo "    ./scripts/task.sh land $id ${who:-<your session id>} --continue" >&2
    echo "    ./scripts/task.sh land $id ${who:-<your session id>} --abort" >&2
    exit 1
  fi

  # Everything to land must be committed: the replay rewrites the working
  # tree, and a dirty tree turns that into a mess no retry fixes. Checked
  # AFTER a --continue too -- a resolution that also edited an unrelated file
  # leaves work nobody committed.
  if [[ -n "$(git -C "$ROOT" status --porcelain 2>/dev/null)" ]]; then
    echo "error: uncommitted changes in this workspace. Commit first:" >&2
    echo "  ./scripts/task.sh commit $id ${who:-<your session id>} -m \"...\"" >&2
    exit 1
  fi

  land_replay_and_push "$id" "$who" "$branch" "$pending_regate"
  return 0
}

# Release the claim iff the marker is actually ON the landed line -- the
# moment D75 moves the release to. Landing WIP keeps the claim; landing the
# finish clears it, and a claim left behind by a crashed session clears at
# the next sync.
land_release_claim() { # land_release_claim <id> <branch>
  local id="$1" branch="$2" tip
  tip="$(board_branch_tip "$branch")" || tip=""
  [[ -n "$tip" ]] || return 0
  if git -C "$ROOT" cat-file -e "$tip:.aurora/done/$id" 2>/dev/null; then
    if is_claimed "$id"; then
      board_delete_ref "refs/aurora/claims/$id"
      claim_table_drop "$id"
      echo "claim on '$id' released -- the marker is on the integration line."
    fi
  else
    if is_claimed "$id"; then
      echo "note: the claim on '$id' stays live -- no completion marker is on" >&2
      echo "  the integration line yet ('task.sh done $id', commit, land)." >&2
    fi
  fi
  return 0
}

cmd_sync() {
  if in_linked_worktree; then
    echo "error: sync is the PRIMARY checkout's command -- a workspace converges" >&2
    echo "  at 'task.sh land' (it rebases across the integration line there)." >&2
    exit 2
  fi
  command -v git >/dev/null 2>&1 || { echo "error: git is not installed" >&2; exit 1; }
  local branch
  if ! branch="$(integration_branch)"; then
    echo "error: this checkout is not on a branch; check out the integration" >&2
    echo "  branch first." >&2
    exit 1
  fi
  board_sync
  local tip ltip
  tip="$(board_branch_tip "$branch")" || tip=""
  ltip="$(git -C "$ROOT" rev-parse --quiet --verify "refs/heads/$branch" 2>/dev/null)" || ltip=""
  if [[ -z "$tip" ]]; then
    ensure_board_branch "$branch" || exit 1
    echo "board '$branch' seeded from this checkout."
    sync_reclaim "$branch"
    return 0
  fi
  if [[ "$tip" == "$ltip" ]]; then
    echo "in sync: '$branch' and the board agree at $(git -C "$ROOT" rev-parse --short "$tip")"
    sync_reclaim "$branch"
    return 0
  fi
  if git -C "$ROOT" merge-base --is-ancestor "$tip" "$ltip" 2>/dev/null; then
    ensure_board_branch "$branch" || exit 1
    echo "local '$branch' was ahead; the board is fast-forwarded to it."
    sync_reclaim "$branch"
    return 0
  fi
  if ! git -C "$ROOT" merge-base --is-ancestor "$ltip" "$tip" 2>/dev/null; then
    ensure_board_branch "$branch" || exit 1   # prints the divergence refusal
    exit 1
  fi
  # Board strictly ahead: fast-forward the checkout. Refused on a dirty tree:
  # an FF rewrites the working copies of every file the landed commits touch,
  # and mixing that into uncommitted local edits is how work gets mangled.
  if [[ -n "$(git -C "$ROOT" status --porcelain 2>/dev/null)" ]]; then
    echo "error: this checkout has uncommitted changes; commit or stash them," >&2
    echo "  then re-run sync. Fast-forwarding rewrites working files, and doing" >&2
    echo "  that under local edits mangles them." >&2
    exit 1
  fi
  if ! git -C "$ROOT" merge --ff-only --quiet "$tip" >/dev/null 2>&1; then
    echo "error: fast-forward failed unexpectedly; inspect by hand:" >&2
    echo "  git -C $ROOT merge --ff-only $tip" >&2
    exit 1
  fi
  echo "fast-forwarded '$branch' to $(git -C "$ROOT" rev-parse --short HEAD) ($(git -C "$ROOT" rev-list --count "$ltip..$tip") landed commit(s))"
  sync_reclaim "$branch"
  return 0
}

# Sync's reclamation tail (TOOL-66), on every successful exit: clear landed
# claims FIRST, then sweep workspaces, in that order deliberately -- a claim
# this run just proved landed is residue, and clearing it first lets the same
# run's sweep take the workspace it was holding. The sweep is quiet about
# kept trees: an in-flight fleet's dirty workspaces are sync's normal
# surroundings, and only reclamation is news here.
sync_reclaim() { # sync_reclaim <branch>
  sync_clear_landed_claims
  workspace_sweep "$1" quiet
  return 0
}

# Claims whose tasks are proven done on the integration line are residue -- a
# session that landed but crashed before its release, or released by this very
# sync's fast-forward bringing the marker in. Cleared here because sync is
# where the primary reconciles with the line; said out loud, never silent.
sync_clear_landed_claims() {
  local line cid
  while IFS= read -r line; do
    [[ -n "$line" ]] || continue
    cid="$(printf '%s\n' "$line" | cut -f1)"
    [[ -n "$cid" ]] || continue
    if is_done "$cid"; then
      board_delete_ref "refs/aurora/claims/$cid"
      claim_table_drop "$cid"
      echo "cleared stale claim on '$cid' -- its marker is on the integration line."
    fi
  done <<< "$CLAIM_TABLE"
  return 0
}

# ------------------------------------------------------- session stats (D76)
#
# One telemetry row per opencode session under .aurora/stats.d/, derived from
# the harness's own SQLite database by scripts/agent_stats.sh -- tokens, cost,
# generation/tool/stall/idle time, subagent burn. The heavy lifting (and the
# measured timing model) lives in that script; this wrapper adds what only
# task.sh knows: the caller's claim, so the row records WHICH task the burn
# belongs to. The step runs after `done` and before `commit`, so the row lands
# inside the session's own commit; the tail it misses (the final report) is
# trued up by any later `stats --backfill --update`.
#
# The board is GARNISH here, not a gate: an unreachable board omits the claim
# fields and says so, because a stats row with task '-' is still a stats row,
# while refusing would teach agents to skip the step. Omission is not the D73
# sin -- nothing local is presented as board state.
cmd_stats() {
  local first="${1:-}"
  case "$first" in
    --backfill|--report)
      exec "$ROOT/scripts/agent_stats.sh" "$@"
      ;;
    "")
      echo "usage: task.sh stats <opencode-session-id> [<who>]   (the id comes from the session_info tool)" >&2
      echo "       task.sh stats --backfill [--update] | --report" >&2
      exit 2
      ;;
  esac
  local ses="$first" who="${2:-${AURORA_AGENT:-}}" stem="" task="-" at="-"
  if [[ -n "$who" ]] && ! owner_names_somebody "$who"; then
    echo "warning: '$who' names nobody (D53); the row keeps it verbatim" >&2
  fi
  stem="$(stem_of "$who")"
  if [[ -n "$stem" ]]; then
    if git -C "$ROOT" ls-remote --exit-code "$BOARD_REMOTE" >/dev/null 2>&1; then
      board_sync
      local cid cowner cwhen
      while IFS=$'\t' read -r cid cowner cwhen _epoch; do
        [[ -n "$cid" ]] || continue
        if [[ "$(stem_of "$cowner")" == "$stem" ]]; then
          if [[ "$task" == "-" ]]; then task="$cid"; at="$cwhen"; else task="$task,$cid"; fi
        fi
      done <<< "$CLAIM_TABLE"
    else
      echo "note: board unreachable -- stats row written without claim metadata" >&2
    fi
  fi
  exec "$ROOT/scripts/agent_stats.sh" "$ses" --aurora "${who:--}" --task "$task" --claimed-at "$at"
}

# --------------------------------------------------------------- session log
#
# D68 (Stage A1 of MIGRATION.md): the session log is per-session FRAGMENTS, so
# no two sessions ever write one file -- SESSIONS.md's top-of-file prepend was
# the one guaranteed conflict under parallel landing, and it is frozen. `log`
# renders the fragments newest-first with the frozen file as the tail of
# history; `log path` mints the one path THIS session may write. The filename
# embeds the session id deliberately: it is what lets `commit` stage yours and
# leave a neighbour's, with no file content to parse and nothing to misread.
cmd_log() {
  local sub="${1:-}"

  if [[ "$sub" == "path" ]]; then
    shift
    local who
    who="$(resolve_caller "${1:-}")"
    if [[ -z "$who" ]]; then
      echo "error: no session id to name the fragment after -- pass yours, or" >&2
      echo "  run './scripts/task.sh session <stem>' first. The filename is what" >&2
      echo "  attributes the entry (D68), so an anonymous one cannot exist." >&2
      agent_id_help
      exit 2
    fi
    if ! owner_names_somebody "$who"; then
      echo "error: '$who' names no agent (D53), so a fragment filed under it is" >&2
      echo "  attributed to nobody -- D37's defect, moved into a filename." >&2
      echo "  Mint a real id first: ./scripts/task.sh session <stem>" >&2
      agent_id_help
      exit 2
    fi
    # Created here rather than at the top of the script: `status`/`next` are
    # read-only and must stay that way (same rule as SESSIONS and IDS).
    mkdir -p "$SESSIONS_D"
    printf 'SESSIONS.d/%s-%s.md\n' "$(date -u +%Y%m%d-%H%M%SZ)" "$who"
    echo >&2
    echo "  Write THIS session's entry there (~10 lines, D41/D42): what shipped," >&2
    echo "  what the next agent must know, and the test total from your own" >&2
    echo "  'done' run -- the absolute number, never a delta. 'task.sh commit'" >&2
    echo "  stages it with your finishing commit (stem match, D68); render the" >&2
    echo "  merged log with './scripts/task.sh log'." >&2
    return 0
  fi

  local n=0
  if [[ -n "$sub" ]]; then
    if [[ "$sub" =~ ^[0-9]+$ ]]; then n="$sub"; else
      echo "usage: task.sh log [n]   |   task.sh log path [who]" >&2
      exit 2
    fi
  fi

  # Reverse-lexicographic IS newest-first: every entry name starts with a UTC
  # stamp. The digit anchor keeps README.md (and any other prose) out of the
  # render without a registry of exclusions.
  local f printed=0 shown=0
  if [[ -d "$SESSIONS_D" ]]; then
    while IFS= read -r f; do
      [[ -n "$f" ]] || continue
      if [[ "$n" -gt 0 && "$shown" -ge "$n" ]]; then break; fi
      echo "-- SESSIONS.d/$f"
      cat "$SESSIONS_D/$f"
      echo
      shown=$((shown + 1))
      printed=1
    done < <(for f in "$SESSIONS_D"/[0-9]*.md; do
               [[ -e "$f" ]] || continue
               printf '%s\n' "${f##*/}"
             done | sort -r)
  fi
  if [[ "$printed" -eq 0 ]]; then
    echo "(no session fragments in SESSIONS.d yet)"
  fi
  echo "-- older history: SESSIONS.md (frozen 2026-08-10, D68; newest first there too)"
  return 0
}

cmd_show() {
  local id="${1:-}"
  [[ -n "$id" ]] || { echo "usage: task.sh show <id>" >&2; exit 2; }
  exists "$id" || die_unknown_task "$id"
  echo "id:    $id"
  echo "title: $(title_of "$id")"
  # Derived on read (TOOL-340): there is no stored numeral to disagree with.
  echo "wave:  $(derived_wave "$id")"
  echo "state: $(state_of "$id")"
  echo "deps:  $(deps_of "$id")"
  echo "files: $(files_of "$id")"
  local unmet; unmet="$(unmet_deps "$id")"
  if [[ -n "$unmet" ]]; then
    echo "unmet: $unmet"
  fi
  if is_claimed "$id"; then
    echo "owner: $(owner_of "$id") since $(claimed_at "$id")"
  fi
  own_section_of "$id"
  xref_of "$id"
  echo
  echo "Design notes for $id live in PLAN.d/$id.md (D71; printed above when one exists -- a few pre-D71 rows keep theirs in PLAN.md). Read AGENTS.md before editing."
  return 0
}

# The ONE parser, made reachable mid-session (TOOL-385). `done` already reads
# test_totals off its own $log; until this subcommand existed an agent that
# hand-ran the suite had no way to ask for the same total and re-derived it,
# badly -- measured: an awk summed $4 and printed 2211 where the true total
# was 2041, because `test result:` line shapes differ across binaries.
# Read-only by construction: it never writes, never touches board state.
cmd_test_total() {
  local log="${1:-}"
  [[ -n "$log" ]] || { echo "usage: task.sh test-total <logfile>" >&2; exit 2; }
  if [[ ! -f "$log" ]]; then
    echo "error: $log: no such file" >&2
    exit 2
  fi
  # test_totals exits 0 with NO output when the log holds no 'test result:'
  # line; the subcommand prints nothing then either -- it must not answer "0"
  # for a log that never ran tests (the brief's own refusal).
  test_totals "$log"
}

# The companion entry point (TOOL-392): `task.sh cargo-test -- <args>` runs
# cargo test with the same TTY-gated binary counter the done gate emits.
# Stream faithfulness is the whole design: cargo's STDOUT passes through awk
# line-for-line (awk's `print` reproduces the line it read -- the counter only
# ADDS stderr writes), and cargo's STDERR is never redirected at all, so a
# caller's own `2>&1 | tee` (test:core:quiet's shape) sees exactly the bytes
# it always saw. With stderr not a terminal this is a plain `cargo test "$@"`
# -- indistinguishable from typing it.
cmd_cargo_test() {
  [[ "${1:-}" == "--" ]] && shift
  if ! aurora_progress; then
    cargo test "$@"
    return $?
  fi
  local manifest=""
  local prev=""
  local a
  for a in "$@"; do
    if [[ "$prev" == "--manifest-path" ]]; then manifest="$a"; fi
    prev="$a"
  done
  local total=0
  if [[ -n "$manifest" ]]; then
    total="$(cargo_test_target_count "$manifest")"
  fi
  echo "[aurora] cargo tests: streaming (binary counter on stderr; cargo's own streams untouched)" >&2
  cargo test "$@" \
    | awk -v total="$total" '
        { print }
        /^test result:/ {
          n += 1
          if (total > 0) {
            printf "\r[aurora] cargo tests: binary %d of %d", n, total > "/dev/stderr"
          } else {
            printf "\r[aurora] cargo tests: binary %d", n > "/dev/stderr"
          }
        }
        END {
          if (n > 0) {
            if (total > 0) {
              printf "\r[aurora] cargo tests: binary %d of %d -- ran to completion\n", n, total > "/dev/stderr"
            } else {
              printf "\r[aurora] cargo tests: binary %d -- ran to completion\n", n > "/dev/stderr"
            }
            if (total > 0 && n < total) {
              printf "[aurora] cargo tests: %d of %d targets reported; the missing %d failed to build or were skipped\n", n, total, total - n > "/dev/stderr"
            }
          } else {
            printf "[aurora] cargo tests: no test binary reported -- the build failed before tests ran\n" > "/dev/stderr"
          }
        }
      '
  return "${PIPESTATUS[0]}"
}

# Filters on the STEM, prints the SESSION (D33). An agent that died and came back
# under a fresh session id is the case this exists for: it must still be able to
# find -- and then `release` or `done` -- the claim its previous session made.
# Since TOOL-40 those two compare the caller's stem against the lock's, so they
# accept that case by the same rule this function uses rather than by comparing
# nothing at all; `mine` is still the one place it could have been hidden.
cmd_mine() {
  local who="${1:-${AURORA_AGENT:-}}"
  local stem; stem="$(stem_of "$who")"
  local id any=0 owner unmet
  while IFS=$'\t' read -r id _d _f t; do
    if is_claimed "$id"; then
      owner="$(owner_of "$id")"
      if [[ -z "$stem" || "$(stem_of "$owner")" == "$stem" ]]; then
        any=1; printf '%-11s %s (%s)\n' "$id" "$t" "$owner"
        # A row you HOLD that is nonetheless blocked (TOOL-65). `claim`
        # refuses a blocked row, so this can only mean the graph moved under
        # you -- the F1 shape IDEA-147 measured, where a finishing session
        # added a dep six minutes into someone else's claim. Said here
        # because `status` cannot say it: state_of ranks claimed above
        # blocked, so such a row prints as a plain `claimed`.
        unmet="$(unmet_deps "$id")"
        if [[ -n "$unmet" ]]; then
          printf '%-11s ^ BLOCKED since you claimed it -- a dep was added: %s\n' \
            "" "$unmet"
        fi
      fi
    fi
  done < <(rows)
  if [[ "$any" -eq 0 ]]; then
    echo "no active claims${who:+ for $who}"
  fi
  mine_sessions "$stem"
  return 0
}

# "Is somebody else on my stem right now?" -- answerable by tool rather than by
# incident (TOOL-65, promotes IDEA-147).
#
# In `mine` rather than `claims` because `claims` answers one question that the
# run-mode menu and the evaluate agent both parse -- which TASKS are held, one
# row each -- and a session printed among those rows would be read as a claim.
# `claims` gets a one-line pointer instead (claims_session_note below).
mine_sessions() { # mine_sessions <stem>
  local stem="${1:-}" sid n=0 scope=""
  # Built with printf rather than inline: `${stem:+ (stem '$stem')}` inside a
  # double-quoted string DOES expand, but shellcheck reads the inner quotes as
  # literal and emits SC2016 -- an info-level finding, which is still a
  # non-zero exit and therefore a red `done` leg for every future row owning
  # this file (TOOL-30's shape).
  if [[ -n "$stem" ]]; then scope="$(printf " (stem '%s')" "$stem")"; fi
  while IFS= read -r sid; do
    [[ -n "$sid" ]] || continue
    [[ -z "$stem" || "$(stem_of "$sid")" == "$stem" ]] || continue
    if [[ "$n" -eq 0 ]]; then
      echo
      echo "sessions recorded on the board today$scope -- D74:"
    fi
    n=$(( n + 1 ))
    printf '  %-30s %s\n' "$sid" "$(session_label "$sid")"
  done < <(board_sessions_today)
  if [[ "$n" -eq 0 ]]; then
    echo
    echo "no sessions recorded on the board today$scope"
    return 0
  fi
  echo "  A session holding no claim is still an agent at work -- an ideas pass,"
  echo "  an evaluation, or a session between claims -- and is invisible in every"
  echo "  claim-keyed guard here (IDEA-147). There is no session END event (D74"
  echo "  ships visibility, not lifecycle), so a finished session still appears."
  echo "  Two concurrent agents must not share a stem: every guard splits on it."
  return 0
}

# Every live claim on the board, whoever holds it -- the one-command answer to
# "is another agent mid-task right now?", which used to be `ls
# .aurora/claims/` and stopped meaning anything the moment claims left the
# working tree (D73). The run-mode menu and the evaluate agent read this.
cmd_claims() {
  local id owner started
  board_sync
  if [[ -z "${CLAIM_TABLE//[[:space:]]/}" ]]; then
    echo "no live claims"
  else
    while IFS=$'\t' read -r id owner started _epoch; do
      [[ -n "$id" ]] || continue
      if claim_is_stale "$id"; then
        printf '%-11s %s since %s [STALE? >24h -- confirm with the user, then release + re-claim]\n' \
          "$id" "$owner" "$started"
      else
        printf '%-11s %s since %s\n' "$id" "$owner" "$started"
      fi
    done <<< "$CLAIM_TABLE"
  fi
  claims_session_note
  return 0
}

# One line, and only when it has something to say: how many of today's sessions
# hold no claim at all (TOOL-65). That count is the IDEA-147 gap stated in the
# exact command the run-mode menu reads to decide whether another agent is at
# work -- a claimless session appears in none of the rows above, and the menu
# would call the tree quiet.
#
# A COUNT and a pointer, deliberately, not a listing: the rows above are a
# contract ("every listed row is another agent mid-task"), and this note is
# prose that cannot be mistaken for one. It prints in the no-live-claims branch
# too, which is the case that most needs it.
claims_session_note() {
  local sid n=0
  while IFS= read -r sid; do
    [[ -n "$sid" ]] || continue
    [[ -z "$(session_claim_ids "$sid")" ]] || continue
    n=$(( n + 1 ))
  done < <(board_sessions_today)
  [[ "$n" -gt 0 ]] || return 0
  echo "note: $n session(s) recorded today hold NO claim, so none of them appears"
  echo "  above -- an ideas pass, an evaluation or a session between claims is"
  echo "  still an agent at work (D74, IDEA-147). List them, with the claims each"
  echo "  session holds:"
  echo "    ./scripts/task.sh mine [stem]"
  return 0
}

# The telemetry events the done/land hooks recorded (D77), as rows plus a
# summary -- the read side of stats_event. This is analysis output, not board
# state: nothing gates on it, and `events clear --yes` may wipe the namespace
# at any time (the refs are the only storage; nothing in the tree mirrors
# them). The full red-gate sentence is in each blob's `failed:` line for
# anyone who needs more than the leg key:
#   git ls-remote board 'refs/aurora/stats/*'   # then git cat-file blob <sha>
cmd_events() {
  local sub="${1:-}" want="" rows
  case "$sub" in
    "")        ;;
    done|land) want="$sub" ;;
    clear)
      board_sync
      local refs n
      refs="$(git -C "$ROOT" ls-remote "$BOARD_REMOTE" 'refs/aurora/stats/*' 2>/dev/null | awk '{print $2}')"
      n="$(count_lines "$refs")"
      if [[ "$n" -eq 0 ]]; then echo "no telemetry events to clear"; return 0; fi
      if [[ "${2:-}" != "--yes" ]]; then
        echo "This deletes all $n telemetry event refs from the board (history" >&2
        echo "nothing re-creates). Nothing reads them to decide anything (D77)," >&2
        echo "but the analysis they feed loses its past. Confirm with:" >&2
        echo "  ./scripts/task.sh events clear --yes" >&2
        exit 2
      fi
      # Chunked: one push can carry many deletions, but not unboundedly many.
      local chunk=()
      while IFS= read -r sub; do
        [[ -n "$sub" ]] || continue
        chunk+=(":$sub")
        if [[ "${#chunk[@]}" -ge 100 ]]; then
          git -C "$ROOT" push --quiet "$BOARD_REMOTE" "${chunk[@]}" || board_die "event clear failed"
          chunk=()
        fi
      done <<< "$refs"
      if [[ "${#chunk[@]}" -gt 0 ]]; then
        git -C "$ROOT" push --quiet "$BOARD_REMOTE" "${chunk[@]}" || board_die "event clear failed"
      fi
      echo "cleared $n telemetry event refs"
      return 0 ;;
    *)
      echo "usage: task.sh events [done|land]      # rows + summary" >&2
      echo "       task.sh events clear --yes      # wipe the namespace" >&2
      exit 2 ;;
  esac

  board_sync
  # One `cat-file --batch` for every blob: the fetch already brought the
  # namespace into the tracking buffer, so this reads local objects only.
  rows="$(git -C "$ROOT" for-each-ref "$BOARD_TRACK/stats" --format='%(objectname)' \
    | git -C "$ROOT" cat-file --batch 2>/dev/null \
    | awk -v want="$want" '
        function flush() {
          if (f["kind"] == "") return
          if (want != "" && f["kind"] != want) { delete f; return }
          detail = "flow=" nz(f["flow"])
          if (f["kind"] == "done") {
            detail = detail " verdict=" nz(f["verdict"]) " leg=" nz(f["leg"])
            if (f["wait"] == "1") detail = detail " wait"
            printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\t-\t-\t-\t%s\t%s\n",
              nz(f["epoch"]), nz(f["at"]), f["kind"], nz(f["task"]), nz(f["by"]),
              nz(f["result"]), nz(f["attempts"]), nz(f["secs"]), detail
          } else {
            detail = detail " marker=" nz(f["marker"])
            printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n",
              nz(f["epoch"]), nz(f["at"]), f["kind"], nz(f["task"]), nz(f["by"]),
              nz(f["result"]), nz(f["attempts"]), nz(f["races"]), nz(f["rebases"]),
              nz(f["regate_secs"]), nz(f["secs"]), detail
          }
          delete f
        }
        function nz(v) { return v == "" ? "-" : v }
        /^[0-9a-f]{40,} blob [0-9]+$/ { flush(); next }
        /^[0-9a-f]{40,} missing$/     { flush(); next }
        {
          i = index($0, ": ")
          if (i > 1) f[substr($0, 1, i - 1)] = substr($0, i + 2)
        }
        END { flush() }
      ' \
    | sort -n)"

  if [[ -z "$rows" ]]; then
    echo "no telemetry events recorded${want:+ of kind $want}"
    echo "  (done/land record them automatically since D77; this board predates"
    echo "   that, or the namespace was cleared)"
    return 0
  fi

  printf '%-20s %-5s %-9s %-30s %-12s %4s %5s %4s %7s %5s  %s\n' \
    "AT" "KIND" "TASK" "BY" "RESULT" "ATT" "RACES" "REB" "REGATE_S" "SECS" "DETAIL"
  local _epoch at kind task by result att races reb regs secs detail
  while IFS=$'\t' read -r _epoch at kind task by result att races reb regs secs detail; do
    [[ -n "$kind" ]] || continue
    printf '%-20s %-5s %-9s %-30s %-12s %4s %5s %4s %7s %5s  %s\n' \
      "$at" "$kind" "$task" "$by" "$result" "$att" "$races" "$reb" "$regs" "$secs" "$detail"
  done <<< "$rows"

  echo
  awk -F'\t' '
    $3 == "done" {
      dn += 1
      if ($6 == "green") dg += 1
      else if ($6 == "forced") df += 1
      else { dr += 1
             leg = $12; sub(/.* leg=/, "", leg); sub(/ .*/, "", leg)
             red[leg] += 1 }
    }
    $3 == "land" {
      ln_ += 1; lsum += $11
      if ($6 == "landed") ll += 1; else lo[$6] += 1
      races += $8 == "-" ? 0 : $8
      rebs  += $9 == "-" ? 0 : $9
      regs  += $10 == "-" ? 0 : $10
      if (($7 + 0) > maxatt) maxatt = $7 + 0
    }
    END {
      if (dn > 0) {
        printf "done: %d gate runs -- %d green, %d red, %d forced", dn, dg, dr, df
        first = 1
        for (l in red) { printf "%s %s x%d", (first ? "; red legs:" : ","), l, red[l]; first = 0 }
        printf "\n"
      }
      if (ln_ > 0) {
        printf "land: %d -- %d landed", ln_, ll
        for (o in lo) printf ", %d %s", lo[o], o
        printf "; races %d, rebases %d, regate %ds, max attempts %d, mean land %.1fs\n",
          races, rebs, regs, maxatt, lsum / ln_
      }
    }
  ' <<< "$rows"
  return 0
}

# Bootstrap (or verify) the board remote -- the ONE place task.sh creates
# anything outside the working tree, and the one migration door from the
# pre-D73 scratch directories. Idempotent: run it again and it reports rather
# than re-creates. It refuses to invent a NETWORK remote: pointing `board` at
# a real host is the user's provisioning decision, made with `git remote add`;
# this command only ever builds the single-machine default (D63) or adopts a
# path/URL it is handed.
cmd_board() {
  local sub="${1:-}" target="${2:-}" url created=0 seeded=0 d rid rby rat
  if [[ "$sub" != "init" && "$sub" != "url" ]]; then
    echo "usage: task.sh board init [path]   # create/adopt the board remote (D63/D73)" >&2
    echo "       task.sh board url           # print the configured board URL" >&2
    exit 2
  fi
  command -v git >/dev/null 2>&1 || { echo "error: git is not installed" >&2; exit 1; }
  url="$(board_url)"
  if [[ "$sub" == "url" ]]; then
    if [[ -n "$url" ]]; then echo "$url"; return 0; fi
    echo "no remote named '$BOARD_REMOTE' is configured (run: task.sh board init)" >&2
    exit 1
  fi

  if [[ -z "$url" ]]; then
    url="${target:-$BOARD_DEFAULT_PATH}"
    case "$url" in
      *://*|*@*:*)
        if [[ ! -e "$url" ]]; then
          echo "error: '$url' looks like a network remote. Provision it yourself and" >&2
          echo "  register it -- this command only builds local boards (D63):" >&2
          echo "    git remote add $BOARD_REMOTE <url>" >&2
          exit 1
        fi ;;
    esac
    if [[ ! -d "$url" ]]; then
      git init --quiet --bare "$url" || { echo "error: could not create $url" >&2; exit 1; }
      created=1
    fi
    git -C "$ROOT" remote add "$BOARD_REMOTE" "$url"
    if [[ "$created" -eq 1 ]]; then
      echo "board remote '$BOARD_REMOTE' -> $url (created)"
    else
      echo "board remote '$BOARD_REMOTE' -> $url (adopted existing)"
    fi
  else
    if [[ -n "$target" && "$target" != "$url" ]]; then
      echo "error: remote '$BOARD_REMOTE' already points at $url" >&2
      echo "  Re-pointing it is a user decision: git remote set-url $BOARD_REMOTE <where>" >&2
      exit 1
    fi
    # Re-init after loss: a configured URL whose local path vanished. Claims
    # were the only unrecoverable state and they are ephemeral by design --
    # every holder simply re-claims; say so rather than hide it.
    if [[ "$url" == /* && ! -d "$url" ]]; then
      git init --quiet --bare "$url" || { echo "error: could not re-create $url" >&2; exit 1; }
      echo "board remote '$BOARD_REMOTE' -> $url (RE-CREATED EMPTY: any live claims" >&2
      echo "  were lost with the old board; holders must re-claim)" >&2
      created=1
    else
      echo "board remote '$BOARD_REMOTE' -> $url (already configured)"
    fi
  fi

  # Prove the round trip BEFORE migrating anything into it.
  git -C "$ROOT" ls-remote --quiet "$BOARD_REMOTE" >/dev/null 2>&1 \
    || board_die "just-configured remote does not answer ls-remote"

  # Harden a LOCAL bare board against non-fast-forward pushes (D75): the
  # landing CAS is the client's own fast-forward rule, and this server-side
  # config is the belt to that suspender -- a stray `push --force` cannot
  # rewrite the integration line. Deletes stay allowed: releasing a claim IS
  # a ref delete. Best-effort by construction: a network remote's config is
  # not ours to set, and the client-side rule still holds there.
  if [[ "$url" == /* && -d "$url" ]]; then
    git --git-dir="$url" config receive.denyNonFastForwards true 2>/dev/null || true
  fi

  # Seed the integration line (D75): workspaces base on the BOARD's copy of
  # the branch the primary has checked out, so a board without it would make
  # the first `workspace` after a bootstrap carry the special case instead.
  # Skipped quietly when the primary is detached or the branch is unborn.
  local seed_branch
  if seed_branch="$(integration_branch)" &&
     git -C "$ROOT" rev-parse --quiet --verify "refs/heads/$seed_branch" >/dev/null 2>&1; then
    board_resync
    ensure_board_branch "$seed_branch" || true
  fi

  # Migrate pre-D73 scratch: mint reservations first (they carry history the
  # lint still reads), then any claim locks (normally none -- the migration
  # runs on a quiet tree). Each becomes the same blob a fresh mint/claim
  # writes; a ref that already exists is left alone, so re-running after a
  # partial seed completes it instead of failing.
  local rc
  if [[ -d "$LEGACY_IDS" ]]; then
    for d in "$LEGACY_IDS"/*; do
      [[ -d "$d" ]] || continue
      rid="${d##*/}"
      case "$rid" in *[!A-Za-z0-9-]*) continue ;; esac
      rby="unknown"; rat="unknown"
      [[ -f "$d/by" ]] && rby="$(tr -cd 'A-Za-z0-9._:-' < "$d/by")"
      [[ -f "$d/at" ]] && rat="$(tr -cd 'A-Za-z0-9._:-' < "$d/at")"
      rc=0
      printf 'id: %s\nby: %s\nat: %s\nnonce: seed-%s\n' \
          "$rid" "${rby:-unknown}" "${rat:-unknown}" "$$" \
        | board_create_ref "refs/aurora/ids/$rid" || rc=$?
      case "$rc" in
        0) seeded=$(( seeded + 1 )) ;;
        1) ;; # already on the board: a re-run completing a partial seed
        *) board_die "seeding refs/aurora/ids/$rid failed" ;;
      esac
    done
    rm -rf "$LEGACY_IDS"
    echo "migrated $seeded mint reservation(s) from .aurora/ids/ (directory removed)"
  fi
  if [[ -d "$LEGACY_CLAIMS" ]]; then
    seeded=0
    for d in "$LEGACY_CLAIMS"/*.lock; do
      [[ -d "$d" ]] || continue
      rid="${d##*/}"; rid="${rid%.lock}"
      rby="unknown"; rat="unknown"
      [[ -f "$d/owner" ]] && rby="$(tr -cd 'A-Za-z0-9._:-' < "$d/owner")"
      [[ -f "$d/started" ]] && rat="$(tr -cd 'A-Za-z0-9._:-' < "$d/started")"
      # epoch 0: unknown age reads as stale, which prompts a human -- right
      # for a lock old enough to predate the board.
      rc=0
      printf 'task: %s\nowner: %s\nstarted: %s\nepoch: 0\nnonce: seed-%s\n' \
          "$rid" "${rby:-unknown}" "${rat:-unknown}" "$$" \
        | board_create_ref "refs/aurora/claims/$rid" || rc=$?
      case "$rc" in
        0) seeded=$(( seeded + 1 )) ;;
        1) ;;
        *) board_die "seeding refs/aurora/claims/$rid failed" ;;
      esac
    done
    rm -rf "$LEGACY_CLAIMS"
    echo "migrated $seeded claim lock(s) from .aurora/claims/ (directory removed)"
  fi

  board_resync
  echo "board OK: $(count_lines "${CLAIM_TABLE%$'\n'}") live claim(s), $(count_lines "${MINT_TABLE%$'\n'}") mint reservation(s) visible"
  return 0
}

# Mint (or echo) this session's agent id. Creates NO claim state, and that is a
# requirement rather than a happy accident -- see session_tag above. It DOES
# record the id under .aurora/session/ (record_session), which is a different
# directory for a different purpose: a claim says a task is taken, a record says
# only "this id was minted here", and nothing reads it but `claim`'s
# no-owner path and `session` itself.
#
# The value goes to STDOUT alone so all three uses work:
#   ./scripts/task.sh session corona          # read it, hint on stderr
#   ./scripts/task.sh session                 # read it BACK, later, no env
#   export AURORA_AGENT="$(./scripts/task.sh session corona)"   # if it survives
cmd_session() {
  local stem="${1:-}" current="${AURORA_AGENT:-}" live n id
  if [[ -z "$stem" ]]; then
    if [[ -z "$current" ]]; then
      # No argument and no environment is EXACTLY the harness this row exists
      # for, so read back what an earlier call recorded instead of refusing
      # outright (TOOL-28, D53). Only when there is one: `live_sessions` never
      # picks between two, here or in `claim`.
      live="$(live_sessions)"
      n="$(count_lines "$live")"
      if [[ "$n" -eq 1 ]]; then
        printf '%s\n' "$live"
        echo "note: AURORA_AGENT is unset; echoed the one session recorded today" >&2
        echo "      rather than minting a second. Pass it to claim explicitly." >&2
        return 0
      fi
      echo "error: no stem given and AURORA_AGENT is not set." >&2
      if [[ "$n" -gt 1 ]]; then
        echo "  $n sessions were recorded today and nothing here can tell which" >&2
        echo "  is yours. Copy your own, or name a stem to mint a new one:" >&2
        while IFS= read -r id; do
          echo "    $id" >&2
        done <<< "$live"
      fi
      echo "usage: task.sh session [stem]" >&2
      echo "  Pick any UNUSED single-word stem -- the aurora vocabulary is a" >&2
      echo "  convenience, not a closed set: $AURORA_STEMS" >&2
      echo "  -- and mint from it:" >&2
      echo "    ./scripts/task.sh session corona" >&2
      exit 2
    fi
    # Already a session: echo it unchanged rather than minting a second one. A
    # session id that changes when you ask for it twice identifies nothing, and
    # an agent re-reading its own name mid-session is the ordinary case.
    if [[ "$current" == *.* ]]; then
      printf '%s\n' "$current"
      # `|| true`: preserving another live session's record is a warning, not a
      # failure, and `set -e` would otherwise abort after the id was printed.
      record_session "$current" || true
      echo "note: AURORA_AGENT already names a session; echoed unchanged." >&2
      return 0
    fi
    stem="$current"
  fi

  # An explicit argument is a request to MINT, so a suffixed one is reduced to
  # its stem rather than echoed -- otherwise `session corona.<old>` would hand
  # back a stale session id.
  stem="$(stem_of "$stem")"
  if [[ -z "$stem" ]]; then
    echo "error: '${1:-$current}' has no stem before its first '.'" >&2
    exit 2
  fi

  local value recorded=0
  value="$stem.$(session_tag)"
  printf '%s\n' "$value"
  if record_session "$value"; then recorded=1; fi
  # The board half (D74): a session is an event other agents may need to see
  # -- IDEA-147 measured a whole session duplicated because a RUNNING
  # claimless session was invisible outside its own working tree -- so the
  # mint is recorded at refs/aurora/sessions/<id> beside claims and ids. The
  # local file above stays the IDENTITY shortcut (whose session am I?); the
  # ref is VISIBILITY (what sessions exist?). Soft, warn-and-continue: the
  # identity mint must work before the board is bootstrapped, and a session
  # that cannot be advertised can still claim -- claim itself requires the
  # board, so the degradation cannot compound silently.
  if board_soft_sync; then
    if ! printf 'session: %s\nstem: %s\nat: %s\n' \
        "$value" "$stem" "$(date -u +"%Y-%m-%dT%H:%M:%SZ")" \
        | board_create_ref "refs/aurora/sessions/$value"; then
      echo "warning: could not record refs/aurora/sessions/$value on the board;" >&2
      echo "  the id works, but other machines cannot see this session (D74)." >&2
    fi
  else
    echo "warning: no board remote configured, so this session is recorded" >&2
    echo "  locally only (D74). Bootstrap: ./scripts/task.sh board init" >&2
  fi
  echo >&2
  echo "  ./scripts/task.sh claim <id> $value" >&2
  echo >&2
  echo "  Pass it EXPLICITLY, like that. An export is optional and in some" >&2
  echo "  harnesses impossible: 'export AURORA_AGENT=\$(... session ...)' in one" >&2
  echo "  tool call has been measured EMPTY in the next, three times (D37)." >&2
  if [[ "$recorded" -eq 1 ]]; then
    echo "  This id is also recorded in .aurora/session/$stem, so a later 'claim'" >&2
    echo "  with no owner picks it up when it is the only session recorded today." >&2
  else
    # The promise above would be false, and a false one here is worse than none:
    # it is read by an agent deciding whether it can leave the owner off.
    echo "  This id is NOT recorded (see the warning): .aurora/session/$stem still" >&2
    echo "  names the live session it belongs to. Passing this id explicitly is the" >&2
    echo "  ONLY way it reaches claim/done/release -- a bare 'session' or an" >&2
    echo "  ownerless 'claim' will read the OTHER id, not this one." >&2
  fi
  echo "  Keep it for the whole session: it is what 'raised-by' in" >&2
  echo "  .aurora/ideas.d/ rows and the session log record, and a name alone" >&2
  echo "  cannot tell two runs apart." >&2
  echo "  Ownership still keys on the stem '$stem', so 'mine', 'release' and" >&2
  echo "  stale-claim takeover keep working on a claim an earlier session made." >&2
  echo "  'done' and 'release' take the id in the same position and WARN when" >&2
  echo "  the claim you name is another agent's -- never refuse (TOOL-40), so" >&2
  echo "  a takeover still works. Pass it there too, or that check cannot fire." >&2
  echo "  Stems are free-form; the aurora vocabulary is a convenience --" >&2
  echo "  $AURORA_STEMS -- and this id is minted whatever stem you named." >&2
  echo "  Two concurrent agents must not share one." >&2
  return 0
}

# ------------------------------------------------------------------ id minting
#
# Task and idea ids were READ, not allocated: "next free TOOL-<n>" was whatever
# the filer's own read of the files said, so two agents filing concurrently took
# one number -- TOOL-33 landed as two rows, of which `claim` could reach only the
# first; TOOL-36/-37/-40 collided again within minutes and one filer jumped to
# TOOL-45 -- and a number chosen but never filed burned in silence (TOOL-51,
# whose only surviving trace is session-log prose). `mint` closes both with the
# primitive `claim` already wins races with: mkdir on .aurora/ids/<id> is
# atomic, so whichever filer wins a number owns it and the loser is bumped to
# the next (TOOL-52, promotes IDEA-148).
#
# The ceiling scan is deliberately GENEROUS -- every source an id can outlive
# the board in: task and idea fragments, the frozen archive (D42), the
# whole of PLAN.md (D41 removed six rows that own no completion marker, and a
# withdrawn id's only trace is prose), completion markers, and prior mint
# records. A substring or prose mention over-counts on purpose: over-counting
# burns a number, which costs nothing; under-counting reissues one, which is
# the defect this exists to end.
#
# The records are per-tree scratch (gitignored), like claims: the shared tree
# is where the race lives. A fresh clone therefore forgets mints that were
# never filed ANYWHERE -- and only those, because a number that reached any
# committed file is in the scan. Reissuing a number nothing references
# collides with nothing, so scratch is sound.

# Every place a FILED or completed id can appear, concatenated -- the CEILING
# scan, and only that. Globs rather than `ls`, matching live_sessions:
# dotfiles are skipped either way, which keeps stray dotfiles out of the scan.
# Split from the mint records on purpose: `mint` treats a prior record as
# floor exactly like a filed id, and a record grepped against a source list
# containing its own directory name would clear every mint against itself.
#
# Whole lines, prose included, because over-counting is what this direction
# wants: a mention burns a number, which costs nothing. `lint`'s landed check
# wants the opposite and reads scan_landed_ids below (TOOL-60) -- do not point
# it back here.
scan_filed_sources() {
  local f
  local -a frags=()
  while IFS= read -r f; do
    [[ -n "$f" && -s "$f" ]] || continue
    frags+=("$f")
  done < <(task_fragments; idea_fragments)
  # One awk over the lot, not a cat: a fragment missing its trailing newline
  # would splice into the next file's first line under cat and hide both ids
  # from the scan; awk emits every line whole.
  if [[ "${#frags[@]}" -gt 0 ]]; then awk '1' "${frags[@]}" </dev/null; fi
  if [[ -f "$ARCH" ]]; then cat "$ARCH"; fi
  if [[ -f "$PLAN" ]]; then cat "$PLAN"; fi
  # The briefs (D71), README included -- generous on purpose, like PLAN.md
  # itself: D41-era rows survive only as prose, and after the A4 split that
  # prose lives here. A brief moved out of this scan's reach would make its id
  # look unfiled, and an unfiled-looking id can be re-minted.
  local -a briefs=()
  for f in "$PLAN_D"/*.md; do
    [[ -e "$f" && -s "$f" ]] || continue
    briefs+=("$f")
  done
  if [[ "${#briefs[@]}" -gt 0 ]]; then awk '1' "${briefs[@]}" </dev/null; fi
  for f in "$DONE"/*; do
    if [[ -e "$f" ]]; then printf '%s\n' "${f##*/}"; fi
  done
  return 0
}

# The ids a coordination file has actually LANDED, one per line: the first
# field of a row in tasks.d/, ideas.d/ or the frozen archive, plus every
# completion marker name. Nothing else -- and specifically not PLAN.md, and
# not a token inside another row's title or idea text (TOOL-60, promotes
# IDEA-180).
#
# `lint` asks two questions of a mint record, and prose answers neither. Does
# this reservation still need filing? A brief that NAMES the id is not the row
# it is waiting for, yet one such token flipped a pending listing into a false
# `idea-gap` FINDING the moment the id was written down -- measured twice on
# 2026-08-09, the second time while TOOL-60's own brief was being drafted.
# And: did this number burn? One passing reference in a session log used to
# forgive it silently, which is exactly the accounting TOOL-51/TOOL-52 exist
# to keep. A row is a filing and a marker is a completion; prose is neither,
# so it can no longer land an id nor absolve one.
#
# Row anchoring also retires a hazard the old form needed a guard for: a
# `# lint-waive: mint-stale TOOL-99` line is a comment, so waiving a finding
# can no longer make its own record read as landed and report the waiver
# stale. That is structural here, not a filter step that can be dropped.
#
# The comment/blank skip and the "$1 is the id" convention are the awk lint
# body's own (`/^#/ { next }`, `FILENAME == TASKSF { ... $1 ... }`): one
# reading of what a row is, so the landed check and the checks it feeds cannot
# disagree about which lines carry ids.
scan_landed_ids() {
  local f
  local -a srcs=()
  while IFS= read -r f; do
    [[ -n "$f" && -s "$f" ]] || continue
    srcs+=("$f")
  done < <(task_fragments; idea_fragments)
  if [[ -f "$ARCH" ]]; then srcs+=("$ARCH"); fi
  if [[ "${#srcs[@]}" -gt 0 ]]; then
    awk -F'\t' '
      /^#/ { next }
      /^[ \t]*$/ { next }
      $1 != "" { print $1 }
    ' "${srcs[@]}" </dev/null
  fi
  # A DECISION lands as a `| D<n> |` row of PLAN.md's decision log (D72) --
  # that table row is the filing, structurally, exactly as a queue row is: the
  # matcher is the lint's own dlog matcher, so the two readers cannot disagree
  # about which lines carry decisions. Prose naming a D-number still lands
  # nothing, per TOOL-60.
  if [[ -f "$PLAN" ]]; then
    awk '
      match($0, /^\| D[0-9]+ \|/) {
        d = substr($0, 3, RLENGTH - 4)
        gsub(/[ \t]/, "", d)
        print d
      }
    ' "$PLAN"
  fi
  for f in "$DONE"/*; do
    if [[ -e "$f" ]]; then printf '%s\n' "${f##*/}"; fi
  done
  return 0
}

# Which coordination file has LANDED an id, or nothing (exit 1) when none has.
# The same notion of "landed" scan_landed_ids uses -- a ROW whose first field
# is the id, a decision-log row of PLAN.md (D72), a completion marker -- but it
# names the FILE, because `mint burn`'s refusal is only actionable if the
# reader is told where the filing it did not know about is (TOOL-80).
filing_source_of() { # filing_source_of <id>
  local id="$1" f
  local -a srcs=()
  while IFS= read -r f; do
    [[ -n "$f" && -s "$f" ]] || continue
    srcs+=("$f")
  done < <(task_fragments; idea_fragments)
  if [[ -f "$ARCH" ]]; then srcs+=("$ARCH"); fi
  for f in "${srcs[@]+"${srcs[@]}"}"; do
    if awk -F'\t' -v id="$id" '
          /^#/ { next }
          /^[ \t]*$/ { next }
          $1 == id { found = 1; exit }
          END { exit(found ? 0 : 1) }
        ' "$f" </dev/null; then
      printf '%s\n' "${f#"$ROOT"/}"
      return 0
    fi
  done
  if [[ -f "$PLAN" ]] && awk -v id="$id" '
        match($0, /^\| D[0-9]+ \|/) {
          d = substr($0, 3, RLENGTH - 4)
          gsub(/[ \t]/, "", d)
          if (d == id) { found = 1; exit }
        }
        END { exit(found ? 0 : 1) }
      ' "$PLAN" </dev/null; then
    printf '%s\n' "${PLAN#"$ROOT"/}"
    return 0
  fi
  if [[ -e "$DONE/$id" ]]; then
    printf '.aurora/done/%s\n' "$id"
    return 0
  fi
  return 1
}

# One reservation record as `<by>\t<at>`, or nothing (exit 1). Requires a
# board_sync first, like every other reader of the tables.
mint_record_of() { # mint_record_of <id>
  local rid rby rat
  while IFS=$'\t' read -r rid rby rat; do
    [[ -n "$rid" && "$rid" == "$1" ]] || continue
    printf '%s\t%s\n' "$rby" "$rat"
    return 0
  done <<< "$MINT_TABLE"
  return 1
}

# Does the board hold a LIVE reservation for <id> owned by a DIFFERENT session
# under <stem> than <who> (TOOL-248)? A reservation is "live" while no
# coordination row has discharged it -- once the row lands the number is filed,
# not reserved, and a later mint may take it by the normal CAS walk. The owner
# is the `by` field of the mint record. Two records sharing a stem are one
# agent to every ownership guard here (D33), so a mint must not hand a number
# to a session whose same-stem runmate is about to file the same number -- the
# collision 2026-08-15 measured between two kimik3 sessions over IDEA-260.
#
# Own-session records do not count: a session re-minting after a refusal holds
# no LIVE reservation for the number (it never filed one), so the exclusion
# keys on "a DIFFERENT session id under the same stem", not the stem alone.
same_stem_reservation_exists() { # <id> <stem> <who>
  local id="$1" stem="$2" who="$3" rec rby
  rec="$(mint_record_of "$id")" || return 1
  rby="${rec%%	*}"
  [[ -n "$rby" && "$rby" != "unknown" ]] || return 1
  # A reservation by the SAME session is this mint's own prior record, not a
  # runmate's -- re-minting after a refusal must not trip on itself.
  [[ "$rby" != "$who" ]] || return 1
  # The exclusion keys on the STEM (D33): a different session id whose stem
  # matches is a runmate, and its live reservation excludes this mint.
  [[ "$(stem_of "$rby")" == "$stem" ]] || return 1
  # Live means unfiled: if a coordination row already names this id, the
  # reservation is discharged and the number is filed, not reserved.
  if filing_source_of "$id" >/dev/null 2>&1; then return 1; fi
  return 0
}

# One burn record as `<by>\t<at>\t<reason>`, or nothing (exit 1).
burn_record_of() { # burn_record_of <id>
  local bid bby bat bwhy
  while IFS=$'\t' read -r bid bby bat bwhy; do
    [[ -n "$bid" && "$bid" == "$1" ]] || continue
    printf '%s\t%s\t%s\n' "$bby" "$bat" "$bwhy"
    return 0
  done <<< "$BURN_TABLE"
  return 1
}

# What `mint` must clear: everything filed, plus every prior mint record --
# the latter from the board since D73, so a number reserved on another machine
# (or in another worktree) raises this machine's floor exactly as a local
# directory used to. The CAS create is still the allocation; this floor only
# spares the walk from colliding upward through taken numbers.
#
# For the DECISION family (D72) the board floor is not an optimisation but the
# reservation itself (TOOL-126): a `| D<n> |` filing is a PLAN.md row written
# by a later session, so between mint and land the ONLY record the number
# exists at all is refs/aurora/ids/D<n> -- a task row lands with its filer, a
# decision row does not. That ref must therefore hold the number whether or
# not its row ever lands: `mint decision` walks PAST a landed-but-reserved
# number (cmd_mint's D<n> branch) where `mint task`/`mint idea` may take it --
# a filed queue row discharges its reservation in the same commit, so the ref
# is history and a later mint that lands on the number retires it by CAS. The
# asymmetry is why the window IDEA-223 measured (D85 minted twice in one hour,
# caught only by an adjacent-row conflict) is shut for D and stays shut: the
# floor starts above every minted number, and the walk never descends into one
# either. The landed-table half of the floor remains, and is what floors
# numbers whose rows predate minting (D72) or whose refs predate this change.
scan_id_sources() {
  local line
  scan_filed_sources
  board_sync
  while IFS= read -r line; do
    [[ -n "$line" ]] || continue
    printf '%s\n' "${line%%	*}"
  done <<< "$MINT_TABLE"
  return 0
}

# max+1 over every PREFIX-<digits> token in the sources -- or, for the bare
# prefix `D` (D72), every WORD equal to D<digits>: a decision id carries no
# dash, and matching `D[0-9]+` as a substring would read `ID37` as `D37`.
# Splitting the line on non-alphanumerics is the boundary check; it cannot be
# used for the dashed prefixes, whose ids the split would cut in half.
next_free_number() { # next_free_number <TOOL|IDEA|D>
  local max bare=0
  if [[ "$1" == "D" ]]; then bare=1; fi
  max="$(scan_id_sources | awk -v P="$1" -v BARE="$bare" '
    BARE == 1 {
      gsub(/[^A-Za-z0-9]/, " ")
      for (i = 1; i <= NF; i++) {
        if ($i ~ ("^" P "[0-9]+$")) {
          n = substr($i, length(P) + 1) + 0
          if (n > max) max = n
        }
      }
      next
    }
    {
      s = $0
      while (match(s, P "-[0-9]+") > 0) {
        n = substr(s, RSTART + length(P) + 1, RLENGTH - length(P) - 1) + 0
        if (n > max) max = n
        s = substr(s, RSTART + RLENGTH)
      }
    }
    END { print max + 0 }
  ')"
  echo $((max + 1))
}

mint_burn_usage() {
  echo "usage: task.sh mint burn <id> <who> -- <reason>" >&2
  echo "  Record that a minted id BURNED: reserved, never filed, never to be" >&2
  echo "  reused (TOOL-80). lint then reports it as burned instead of" >&2
  echo "  mint-stale, from the day it happens -- which is the day a waiver" >&2
  echo "  could not do it, because a waiver matching no finding is itself a" >&2
  echo "  finding. The reason is not decoration: it is the only trace of why" >&2
  echo "  a number nobody may reuse exists." >&2
  return 0
}

# `mint burn <id> <who> -- <reason>` (TOOL-80). The eighth instance of one
# shape: an agent mints an id, cannot file the row (an ownership lock, a dep
# edge into a claimed file), and has nowhere to SAY the number burned. lint
# treats a same-day record as pending and an older one no coordination file
# names as a mint-stale FINDING, while a lint-waive line written on the mint's
# own day matches nothing and is stale-waiver red -- so the burn was always
# owed to a later, uninvolved session (measured 2026-08-11: TOOL-70/71/72 burned
# by airglow, absorbed by hand in TOOL-81; five `idea-gap` burn waivers before
# that).
#
# The record is its OWN ref BESIDE the reservation -- refs/aurora/burns/<id>,
# a create-only CAS push exactly like every other board write (D67/D73) --
# rather than an edit of refs/aurora/ids/<id>. That is the mechanism choice the
# brief asked to be made and noted:
#
#   * every board writer here is create-only; a read-modify-write force-push
#     would be the single exception, and the one place a concurrent writer
#     could silently lose an update;
#   * the burn is a record ABOUT the reservation, which must survive untouched
#     so the number stays taken for good (TOOL-52) -- deleting or rewriting it
#     is how a burned number gets reissued;
#   * create-only makes a double burn benign (the second reports the first),
#     the same way a double release is.
cmd_mint_burn() {
  local id="${1:-}" who="" reason="" rec="" brec="" src="" by="" at=""
  if [[ -z "$id" || "$id" == "--" ]]; then
    if [[ -n "$id" ]]; then echo "error: mint burn names no id" >&2; fi
    mint_burn_usage
    exit 2
  fi
  shift
  if [[ $# -gt 0 && "$1" != "--" ]]; then who="$1"; shift; fi
  if [[ "${1:-}" != "--" ]]; then
    echo "error: mint burn wants '--' before the reason" >&2
    mint_burn_usage
    exit 2
  fi
  shift
  # One line, trimmed: the record is a `key: value` blob, so a newline in the
  # reason would truncate it into a field nothing reads.
  reason="$(printf '%s' "$*" | tr '\n\r\t' '   ' | sed 's/^ *//; s/ *$//')"
  if [[ -z "$reason" ]]; then
    echo "error: mint burn needs a reason after '--'" >&2
    echo "  A burned number is permanent and its record is the only thing that" >&2
    echo "  will ever explain it -- 'burned' alone says nothing the absence of" >&2
    echo "  a row did not already say. Name what could not be filed and why." >&2
    exit 2
  fi

  # Advisory, exactly as in `mint` (TOOL-40): filing -- and un-filing -- is
  # claimless by design, so an unresolvable caller records 'unknown' and is
  # told, never refused.
  who="$(resolve_caller "$who")"

  # The board is required: a burn against local state alone is a record no
  # other checkout can read, which is the split-brain D73 closed.
  board_sync

  # Filed FIRST, because it is the more specific answer and the only one that
  # can name a file: an id a coordination file landed is not a burn whatever
  # the board says about its reservation.
  if src="$(filing_source_of "$id")"; then
    echo "error: $id is FILED -- $src names it" >&2
    echo "  A filed id is not a burn: the reservation was discharged when that" >&2
    echo "  row landed, and lint has been silent about it ever since. Recording" >&2
    echo "  a burn here would say the opposite of what the file says. If the" >&2
    echo "  row itself is wrong, that is a row to fix or withdraw." >&2
    exit 2
  fi

  if ! rec="$(mint_record_of "$id")"; then
    echo "error: the board holds no reservation for '$id'" >&2
    echo "  A burn is a record ABOUT a reservation (refs/aurora/ids/$id), and" >&2
    echo "  this one does not exist -- so there is nothing to burn and nothing" >&2
    echo "  lint would ever have reported. Ids are allocated by:" >&2
    echo "    ./scripts/task.sh mint <task|idea|decision> [who]" >&2
    echo "  What the board does hold: git ls-remote $BOARD_REMOTE 'refs/aurora/ids/*'" >&2
    exit 2
  fi
  by="${rec%%	*}"; at="${rec#*	}"

  if brec="$(burn_record_of "$id")"; then
    echo "$id was ALREADY recorded as burned -- nothing to do."
    printf '  by: %s  at: %s\n' "${brec%%	*}" "$(printf '%s' "$brec" | cut -f2)"
    printf '  reason: %s\n' "$(printf '%s' "$brec" | cut -f3-)"
    echo "  A burn is permanent and single: re-recording it would rewrite"
    echo "  history nobody asked to rewrite. The number stays taken (TOOL-52)."
    return 0
  fi

  local rc=0
  printf 'id: %s\nburned-by: %s\nburned-at: %s\nreason: %s\nminted-by: %s\nminted-at: %s\nnonce: %s-%s\n' \
      "$id" "${who:-unknown}" "$(date -u +"%Y-%m-%dT%H:%M:%SZ")" "$reason" \
      "${by:-unknown}" "${at:-unknown}" "$$" "$RANDOM" \
    | board_create_ref "refs/aurora/burns/$id" || rc=$?
  if [[ "$rc" -eq 1 ]]; then
    # Someone recorded the same burn between the read above and this push.
    # The same answer, by another session: benign, like a double release.
    board_resync
    brec="$(burn_record_of "$id")" || brec="unknown	unknown	-"
    echo "$id was recorded as burned by another session while this one was writing."
    printf '  by: %s  at: %s\n' "${brec%%	*}" "$(printf '%s' "$brec" | cut -f2)"
    return 0
  fi
  [[ "$rc" -eq 0 ]] || board_die "burn push failed"

  echo "BURNED $id -- recorded at refs/aurora/burns/$id on the board"
  printf '  reserved by %s at %s\n' "${by:-unknown}" "${at:-unknown}"
  printf '  burned by   %s -- %s\n' "${who:-unknown}" "$reason"
  echo
  echo "  lint reports it as burned from now on -- never mint-stale, never an"
  echo "  idea-gap -- so no waiver is owed today and none is owed tomorrow."
  echo "  The reservation itself is untouched and the number is never reused"
  echo "  (TOOL-52): a later mint still walks past it."
  if [[ -z "$who" ]]; then
    echo
    echo "  No session id resolved, so the record says 'unknown' and the burn"
    echo "  names nobody. Next time pass yours:"
    echo "    ./scripts/task.sh mint burn $id <stem>.<session tag> -- <reason>"
  fi
  return 0
}

cmd_mint() {
  local kind="${1:-}" prefix who n id
  case "$kind" in
    task|tool) prefix="TOOL" ;;
    idea)      prefix="IDEA" ;;
    decision)  prefix="D" ;;
    burn)      shift; cmd_mint_burn "$@"; return 0 ;;
    *)
      if [[ -n "$kind" ]]; then echo "error: unknown kind '$kind'" >&2; fi
      echo "usage: task.sh mint <task|idea|decision> [who]" >&2
      echo "       task.sh mint burn <id> <who> -- <reason>" >&2
      echo "  task (or tool) allocates the next TOOL-<n> for a tasks.d/ row;" >&2
      echo "  idea allocates the next IDEA-<n> for an ideas.d/ row;" >&2
      echo "  decision allocates the next D<n> for PLAN.md's decision log (D72)." >&2
      echo "  burn records an allocated id that will never be filed (TOOL-80)." >&2
      echo "  Phase-style ids (3.4, F5, 0.4b) are read off the roadmap, not" >&2
      echo "  minted -- a duplicate there is a lint finding, not a race." >&2
      exit 2 ;;
  esac

  # Advisory, exactly as in `done`/`release` (TOOL-40): the record's `by` feeds
  # lint's gap attribution, but filing is claimless by design, so an
  # unresolvable caller must never block a mint.
  who="$(resolve_caller "${2:-}")"

  # A decision id is `D<n>` bare; the queue ids carry a dash (D72).
  local sep="-"
  if [[ "$prefix" == "D" ]]; then sep=""; fi

  # The board is required BEFORE a number is printed: an id minted against
  # local state alone is TOOL-52's race reopened one machine wider.
  board_sync

  n="$(next_free_number "$prefix")"
  id="$prefix$sep$n"
  # The ref create is atomic (D67/D73): whichever filer wins this number keeps
  # it, and the loser advances to the next -- the same walk the mkdir loop
  # made, now multi-machine. Only a REJECTED create (the number is taken)
  # advances the walk; a board failure refuses outright, because walking past
  # it would mint against a board nobody can see. The bound exists for the
  # pathological board where hundreds are taken unfiled.
  #
  # A DECISION number (D72) is never reissued at all (TOOL-126), so before
  # the CAS the walk advances past any number the board already reserves --
  # landed or not, exactly what `lint`'s landed filter must NOT do (a landed
  # D ref is silence there, history here). TOOL/IDEA keep the cheaper rule:
  # their row lands with the filer, so a number whose ref still exists but
  # whose ROW is already filed is history, and this mint taking it by CAS
  # retires the stale ref with a fresh record. The landed scan is memoized
  # outside the loop: one read per mint, not one per try.
  #
  # The same-stem exclusion (TOOL-248): ownership keys on the STEM, so a mint
  # by one session under a stem must exclude a concurrent mint by ANOTHER
  # session under the SAME stem, regardless of either's claim state. The CAS
  # below excludes a concurrent mint of the same NUMBER; it does NOT exclude
  # two same-stem sessions racing to mint the next free number, because both
  # see the number as free and one's ref create wins while the other walks to
  # the next -- and 2026-08-15 measured exactly that: two kimik3 sessions each
  # believed they held IDEA-260. So before the CAS we re-sync and check the
  # reservations the board ALREADY holds for a live same-stem session: if one
  # exists, this mint advances past it (re-mints the next number) rather than
  # produce two same-stem holders of adjacent live reservations. The check
  # rides the same fresh board read the CAS uses; it is not a separate
  # read-then-write (TOOL-52's double-land is what that split caused).
  local tries=0 rc dlanded=""
  if [[ "$prefix" == "D" ]]; then
    dlanded="$(scan_landed_ids)"
  fi
  local m_stem
  m_stem="$(stem_of "${who:-}")"
  while :; do
    # Same-stem exclusion: advance past any number whose live reservation a
    # DIFFERENT session under this stem already holds. A reservation's owner
    # is the `by` field of its mint record; two records sharing a stem are
    # one agent to every ownership guard here (D33), so this mint may not
    # take a number a same-stem runmate is about to file.
    if [[ -n "$m_stem" ]] && same_stem_reservation_exists "$id" "$m_stem" "${who:-}"; then
      n=$((n + 1))
      id="$prefix$sep$n"
      tries=$((tries + 1))
    elif [[ "$prefix" == "D" ]] \
        && mint_record_of "$id" >/dev/null 2>&1 \
        && grep -qxF -- "$id" <<< "$dlanded"; then
      n=$((n + 1))
      id="$prefix$sep$n"
      tries=$((tries + 1))
    else
      rc=0
      printf 'id: %s\nby: %s\nat: %s\nnonce: %s-%s\n' \
          "$id" "${who:-unknown}" "$(date -u +"%Y-%m-%dT%H:%M:%SZ")" "$$" "$RANDOM" \
        | board_create_ref "refs/aurora/ids/$id" || rc=$?
      [[ "$rc" -eq 0 ]] && break
      [[ "$rc" -eq 1 ]] || board_die "mint push failed"
      # Lost the CAS for this number: the board moved under us. Re-sync so the
      # same-stem exclusion and the next number's floor read the state that
      # just beat us -- the exclusion must see a runmate's reservation the
      # moment it lands, not the snapshot from before the walk.
      board_resync
      n=$((n + 1))
      id="$prefix$sep$n"
      tries=$(( tries + 1 ))
    fi
    if [[ "$tries" -ge 200 ]]; then
      echo "error: 200 consecutive ids already reserved on the board -- not a" >&2
      echo "  race at any plausible agent count. Inspect: git ls-remote $BOARD_REMOTE 'refs/aurora/ids/*'" >&2
      exit 1
    fi
  done

  printf '%s\n' "$id"
  echo >&2
  echo "  Minted and recorded at refs/aurora/ids/$id on the board -- no" >&2
  echo "  concurrent mint anywhere can be" >&2
  if [[ "$prefix" == "D" ]]; then
    echo "  handed the same number. Append the '| $id | ... |' row to PLAN.md's" >&2
    echo "  decision log NOW, in this same session -- that table row is what" >&2
    echo "  clears this reservation (D72):" >&2
  else
    echo "  handed the same number. File the row NOW, in this same session:" >&2
  fi
  echo "  today lint lists this reservation in its queue block; from tomorrow," >&2
  echo "  unfiled, it is a FINDING (TOOL-51's case). If the row cannot be" >&2
  echo "  filed after all, say so TODAY -- a burn is recordable the day it" >&2
  echo "  happens (TOOL-80), which is what a waiver never was:" >&2
  echo "    ./scripts/task.sh mint burn $id ${who:-<who>} -- <what could not be filed>" >&2
  echo "  Ids are never reused, so an abandoned number stays burned for good." >&2
  if [[ -z "$who" ]]; then
    echo "  No session id resolved, so the record says 'unknown' and a gap this" >&2
    echo "  mint leaves cannot be attributed to you. Next time pass yours:" >&2
    echo "    ./scripts/task.sh mint $kind <stem>.<session tag>" >&2
  fi
  return 0
}

# ------------------------------------------------- filing in one call (TOOL-98)
#
# Filing a follow-up row used to be four turns: `mint`, the row file, the
# brief, `lint` -- run at the end of a session, when the window is fullest,
# and the read-back between them burned ids (2026-08-12: TOOL-70/71/72/85/87,
# one "minted twice in a row while reading the id back out"). `file` is the
# same shape as the ritual fusions (TOOL-76): one call that mints, writes,
# and lints. It is deliberately NOT a sequencer over cmd_mint/cmd_lint --
# cmd_mint's id is buried mid-paragraph and cmd_lint prints the D18 queue
# block, which belongs to `finish` and to `lint` itself, never to a
# mid-session command. What survives is the act order and the refusals: the
# CAS create is still the allocation, a finding never rolls the row back,
# and a refusal before the write burns the mint it just made so no path
# leaves a reservation nothing will file (TOOL-80).
#
# Which tree is decided AT THE WRITE, since TOOL-255: every path is still
# built from $ROOT, but a filer whose stem holds a live claim from the WRONG
# tree -- the claimed-shell-in-the-primary shape, whose rows used to strand
# there untracked (measured on TOOL-69, PERF-3, and re-hit by
# parhelion.20260814-175830-542 as IDEA-242) -- is refused and pointed at
# the claim's workspace, resolved from the board rather than guessed from
# cwd. A claimless run (an ideas pass, an evaluation follow-up) files in
# whichever tree it stands in, exactly as before.

# Filing-rate tripwire (TOOL-338): advisory when many rows are filed between
# product commits. A product commit is any commit that touches at least one
# file outside .aurora/, PLAN.d/ and SESSIONS.d/ -- the three directories
# that are exclusively coordination. The count reads MINT_TABLE (already
# loaded by board_sync before the mint in cmd_file) so the walk is free.
# The git log scan is bounded to 200 commits; beyond that, "today" is used.
# Threshold is 10: a single evaluation panel typically files 3-8 rows; more
# than 10 without an intervening product commit is a burst worth a printed
# line, consistent with the 35 rows vs 1 commit that motivated TOOL-338.
# Advisory only -- never a gate, never non-zero exit (brief: "must not do").
filing_rate_advisory() { # <just-filed-id>
  # Find the date (YYYY-MM-DD UTC) and short hash of the last product commit.
  # A product commit has at least one changed file outside the coordination
  # directories; a pure coordination commit has none.
  local last_sha="" last_date="" today
  today="$(date -u +%Y-%m-%d)"
  local _fa_done=0
  while IFS= read -r _fa_line; do
    case "$_fa_line" in
      COMMIT\ *)
        # Seeing a new COMMIT header: check the previous commit first.
        if [[ -n "$last_sha" && "$_fa_done" -eq 0 ]]; then
          # is_coord=0 means we found a product file; _fa_done signals found.
          [[ "$_fa_is_coord" -eq 0 ]] && { _fa_done=1; break; }
        fi
        # Start a new commit.
        read -r _ _fa_sha _fa_date <<< "$_fa_line"
        last_sha="${_fa_sha:0:7}"; last_date="$_fa_date"
        _fa_is_coord=1
        ;;
      "")
        # Blank line between header and file list: skip.
        ;;
      *)
        # File path: mark product if outside coordination directories.
        case "$_fa_line" in
          .aurora/*|PLAN.d/*|SESSIONS.d/*) ;;
          *) _fa_is_coord=0 ;;
        esac
        ;;
    esac
  done < <(git -C "$ROOT" log --format="COMMIT %H %as" --name-only -200 2>/dev/null)
  # Handle the last commit from the loop (loop ends at EOF, not at next COMMIT).
  if [[ "$_fa_done" -eq 0 && -n "$last_sha" && "${_fa_is_coord:-1}" -eq 0 ]]; then
    _fa_done=1
  fi
  # If no product commit found in the last 200, fall back to today.
  local since_date="${last_date:-$today}"
  local since_sha="${last_sha}"
  if [[ "$_fa_done" -eq 0 ]]; then
    since_date="$today"
    since_sha=""
  fi

  # Count TOOL-* and IDEA-* mint records with at: >= since_date.
  # MINT_TABLE format: id TAB by TAB at (e.g. 2026-08-16T11:45:19Z).
  # The date is the first 10 characters of the at field.
  local count=0 _rid _rby _rat _rat_date
  while IFS=$'\t' read -r _rid _rby _rat; do
    [[ -n "$_rid" ]] || continue
    case "$_rid" in TOOL-*|IDEA-*) ;; *) continue ;; esac
    _rat_date="${_rat:0:10}"
    [[ "$_rat_date" > "$since_date" || "$_rat_date" == "$since_date" ]] && count=$((count + 1))
  done <<< "$MINT_TABLE"

  # Threshold: 10 (reasoning in the header comment above).
  local threshold=10
  if [[ "$count" -gt "$threshold" ]]; then
    if [[ -n "$since_sha" ]]; then
      echo "advisory: $count row(s) filed since last product commit ($since_sha on $since_date) -- no gate (TOOL-338)"
    else
      echo "advisory: $count row(s) filed since $since_date with no product commit in last 200 -- no gate (TOOL-338)"
    fi
  fi
}

file_usage() {
  echo "usage: task.sh file <task|idea> <who> --deps <csv|-> --files <csv|-> [--land] -- <title>" >&2
  echo "  Mint the id, write the row (and a task's PLAN.d/<id>.md stub), and" >&2
  echo "  run lint on the result, in ONE call (TOOL-98) -- the measured saving" >&2
  echo "  is the mint and lint round trips, not the writing: the brief and the" >&2
  echo "  idea text are still yours." >&2
  echo "  --deps/--files are required for a TASK, and refused rather than" >&2
  echo "  guessed: a wrong files: column is the one field that can put two" >&2
  echo "  agents in one file. An idea names neither -- a triage pass shapes it." >&2
  echo "  File in the tree that holds your claim (TOOL-97): with a live claim" >&2
  echo "  anywhere else, this REFUSES before minting and names the workspace" >&2
  echo "  resolved from the board (TOOL-255). Claimless, file where you stand." >&2
  echo "  --land (TOOL-246): the CLAIMLESS route -- atomically commit EXACTLY" >&2
  echo "  the artifacts this filing created (the new row + a task's brief)" >&2
  echo "  and land them on the integration line, so a filing by a run with no" >&2
  echo "  claim (an evaluation or ideas pass) never strands uncommitted." >&2
  echo "  --land works under a BUSY board (TOOL-423): the artifacts are NEW," >&2
  echo "  path-disjoint files (enforced -- a path already in HEAD refuses), so" >&2
  echo "  landing them collides with no claim, and a lost push race retries" >&2
  echo "  itself. Two refusals remain: a dirty tree (work in flight no land" >&2
  echo "  may sweep up or publish past), and a filer HOLDING a live claim (a" >&2
  echo "  claimed filing rides its session's finishing commit instead)." >&2
  echo "  AMENDING an existing coordination file (another task's brief, a dep" >&2
  echo "  edge, PLAN.md) is a shared-file edit and is NOT covered: an ordering" >&2
  echo "  amendment YOUR filing needs takes the guarded hand route in AGENTS.md" >&2
  echo "  ('Claimless filings and the busy board'); anything wider needs a claim." >&2
  return 0
}

# The tree `cmd_file` may write in, given the caller it resolved (TOOL-255).
# Answer is $ROOT, echoed, and the refusal is the whole function -- printing
# it keeps the message one reader from the rule, the way die_unknown_task's
# is.
#
# A filer whose STEM holds a live claim anywhere on the board must be standing
# in that claim's workspace: a row written anywhere else strands untracked
# where the claim's own show/lint/done/commit can never see it (TOOL-97's
# failure mode, re-hit 2026-08-14 as IDEA-242). The workspace is resolved
# FROM THE BOARD'S CLAIM, not from cwd: guessing from the invocation's
# directory is the shape that stranded rows in the first place. The claim's
# task id names the workspace directory, because D75 gives each claim exactly
# one.
#
# Claimless callers file wherever they stand: an ideas pass or an evaluation
# follow-up in the primary is a legal filing mode (idea-capture's own route),
# and inventing a workspace for them would be worse than the stranding this
# exists to end. --land (TOOL-246) is untouched: it stays claimless-only by
# its own assertion, and this helper answers $ROOT for the caller it serves.
#
# The cwd compare is CANONICALISED on both sides: git reports physical paths
# and $ROOT keeps the logical one, so a filer who reached their own workspace
# through a symlinked path is not refused for it.
file_target_tree() { # file_target_tree <who> -> echoes $ROOT, or refuses (exit 1)
  local who="${1:-}"
  [[ -n "$who" ]] || { printf '%s\n' "$ROOT"; return 0; }
  # The claim table is what this decision reads, and cmd_file's own sync comes
  # later, at its mint -- which is exactly the order that stranded rows: the
  # refusal has to know about a claim BEFORE the mint below it runs.
  board_sync
  local stem cid owner ws ws_canon root_canon
  stem="$(stem_of "$who")"
  for cid in $CLAIM_IDS; do
    [[ -n "$cid" ]] || continue
    owner="$(owner_of "$cid")"
    [[ -n "$owner" && "$owner" != "unknown" ]] || continue
    [[ "$(stem_of "$owner")" == "$stem" ]] || continue
    ws="$(workspace_path "$cid")" || { printf '%s\n' "$ROOT"; return 0; }
    if [[ ! -d "$ws" ]]; then
      # The claim is real and the workspace is gone (removed under a live
      # claim, or never built): there is no tree to point at, and refusing
      # here would make the recovery -- attach, then file -- impossible.
      # carry_claim_files at the attach is the documented carry (TOOL-97).
      printf '%s\n' "$ROOT"
      return 0
    fi
    ws_canon="$(canonical_path "$ws")"
    root_canon="$(canonical_path "$ROOT")"
    [[ -n "$ws_canon" ]] || { printf '%s\n' "$ROOT"; return 0; }
    if [[ "$root_canon" == "$ws_canon" ]]; then
      printf '%s\n' "$ROOT"
      return 0
    fi
    echo "error: '$stem' holds the live claim on '$cid' (owner $owner), so this" >&2
    echo "  filing's tree is the claim's WORKSPACE -- and this command's tree is" >&2
    echo "  $root_canon" >&2
    echo "  A row written here strands untracked where '$cid's show/lint/done/" >&2
    echo "  commit never see it (TOOL-255; measured on TOOL-69 and PERF-3, whose" >&2
    echo "  sessions hunted 'unknown task' for ids on screen)." >&2
    echo "  File from inside the workspace instead:" >&2
    # $ws_canon, not $ws: the guard compared canonical spellings ($root_canon
    # above) because git physicalizes every path it reports while the shell
    # keeps the logical one (macOS's /tmp -> /private/tmp), and a refusal
    # that prints the UNcanonical spelling sends the agent to a path string
    # the board never computed (TOOL-387's second red, measured 2026-08-17).
    echo "    $ws_canon/scripts/task.sh file <task|idea> $who --deps <csv> --files <csv> -- <title>" >&2
    echo "  (or 'task.sh workspace $cid $who' re-attaches it when it is missing)." >&2
    echo "  NOTHING was minted: this refusal happens before the mint, so no id" >&2
    echo "  burned for it. A claimless run -- an ideas pass, an evaluation" >&2
    echo "  follow-up -- files where it stands; this refusal is for a live claim." >&2
    return 1
  done
  printf '%s\n' "$ROOT"
  return 0
}

# The at-filing citations hook (TOOL-299): run the D24 `frozen` leg against
# ONE brief, scoped so a pre-existing finding in a neighbouring brief no live
# claim owns can never refuse this one. Prints the findings and a header;
# returns the checker's exit. Never blocks on `anchor` (a fresh stub has
# none, and a moved anchor is the author's signal, not this gate's).
brief_frozen_gate() { # brief_frozen_gate <brief-path> <where-string>
  local brief="$1" where="$2" citations="$ROOT/scripts/check_citations.sh" out rc=0
  [[ -f "$brief" ]] || return 0
  if [[ ! -x "$citations" ]]; then
    echo "citations NOT CHECKED -- scripts/check_citations.sh is missing or not executable" >&2
    return 0
  fi
  out="$("$citations" --only-frozen "$brief" 2>&1)" || rc=$?
  if [[ "$rc" -ne 0 ]]; then
    echo "PLAN CITATIONS (frozen, D24) are RED in $where --" >&2
    echo "  a live section cites a line number. The findings:" >&2
    printf '%s\n' "$out" | grep -F FINDING | sed 's/^/  /' >&2 || true
    echo "  Cite the enclosing item (\`file.rs#fn thing\`), or the file alone." >&2
  fi
  return "$rc"
}

cmd_file() {
  local kind="${1:-}"
  case "$kind" in
    task|idea) ;;
    *) file_usage; exit 2 ;;
  esac
  shift

  local who="" deps="" files="" have_deps=0 have_files=0 do_land=0
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --deps)
        [[ $# -ge 2 ]] || { echo "error: --deps wants a value ('-' for none)" >&2; exit 2; }
        deps="$2"; have_deps=1; shift 2 ;;
      --files)
        [[ $# -ge 2 ]] || { echo "error: --files wants a value ('-' for none)" >&2; exit 2; }
        files="$2"; have_files=1; shift 2 ;;
      --land)
        do_land=1; shift ;;
      --)
        shift; break ;;
      -*)
        echo "error: unexpected option '$1'" >&2
        file_usage
        exit 2 ;;
      *)
        if [[ -n "$who" ]]; then
          echo "error: unexpected argument '$1' (the caller is already '$who')" >&2
          file_usage
          exit 2
        fi
        who="$1"
        shift ;;
    esac
  done
  local title="$*"

  if [[ "$kind" == "task" ]]; then
    if [[ "$have_deps" -eq 0 || "$have_files" -eq 0 ]]; then
      echo "error: a task row is filed with BOTH --deps and --files ('-' for none)." >&2
      echo "  Neither is ever guessed: a wrong files: column is the one field that" >&2
      echo "  can let two agents edit one file, and a guessed dep edge serialises" >&2
      echo "  two agents for nothing (task-proposal). An idea names neither." >&2
      file_usage
      exit 2
    fi
    # A files: column that resolves to no path is a row that owns nothing, so
    # lint's overlap check can never fire on it -- TOOL-115 shipped with
    # `service` there and was invisible to exactly the guard it needed. The
    # directories are exempt on purpose: tasks.d/ and PLAN.d/ are where the
    # graph's own rows live, and ideas.d/ holds rows whose text is the point.
    local p bad=""
    local -a farr=()
    IFS=',' read -ra farr <<< "$files"
    for p in ${farr[@]+"${farr[@]}"}; do
      [[ -n "$p" && "$p" != "-" ]] || continue
      if [[ ! -e "$ROOT/$p" ]]; then
        case "$p" in
          .aurora/tasks.d/*|.aurora/ideas.d/*|PLAN.d/*) ;;
          *) bad="$bad    $p"$'\n' ;;
        esac
      fi
    done
    if [[ -n "$bad" ]]; then
      echo "error: files: entries resolve to no path in this tree ($ROOT):" >&2
      printf '%s' "$bad" >&2
      echo "  The column owns files the task may EDIT (task-proposal): name real" >&2
      echo "  paths, or '-' when the task edits no source. Nothing was minted." >&2
      exit 2
    fi
  else
    if [[ "$have_deps" -eq 1 || "$have_files" -eq 1 ]]; then
      echo "error: an idea row names no --deps/--files -- it is a defect, a" >&2
      echo "  blocker or a requirement, and a triage pass shapes it (D42)." >&2
      echo "  The FILES go in the text, which is what a later reader judges." >&2
      file_usage
      exit 2
    fi
  fi
  if [[ -z "$title" ]]; then
    echo "error: file wants a title after '--'" >&2
    file_usage
    exit 2
  fi
  who="$(resolve_caller "$who")"

  # The claimed-shell-in-the-primary refusal (TOOL-255): rows are written in
  # the tree that holds the claim, so a filer whose stem holds one from the
  # WRONG tree is stopped BEFORE the mint -- the strand this exists to end
  # was silent because nothing refused at write time. The helper's stdout is
  # the same $ROOT either way; its refusal is the whole decision.
  if ! file_target_tree "${who:-}" >/dev/null; then
    exit 1
  fi

  # Filing-time overlap advisory (TOOL-350): when the new row's files:
  # column overlaps another live (not-done) row with no dep edge declared
  # against it, say so HERE -- the wave-derivation pass computed the owner
  # list and discarded it, and the filer otherwise discovers the class
  # seconds later in the lint dump, mixed with pre-existing findings
  # (measured 2026-08-16: 19 standing overlaps, all filed through
  # cmd_file). Advisory only -- never a refusal, and deliberately narrower
  # than the lint leg: it walks the new row against each live row (one
  # shared_desc per live row, the shape claim_file_conflicts already
  # pays), not the leg's every-pair loop, and Floyd-Warshall stays the
  # leg's -- a direct-edge report naming the missing edge is exactly the
  # suggestion, and "implied through another dep" is the lint's
  # redundant-edge advisory's job, not this line's. An IDEA row names no
  # files and is never walked.
  if [[ "$kind" == "task" && "$files" != "-" ]]; then
    local _oa_id _oa_deps _oa_files _oa_title _oa_shared _oa_adv=""
    while IFS=$'\t' read -r _oa_id _oa_deps _oa_files _oa_title; do
      [[ -n "$_oa_id" ]] || continue
      is_done "$_oa_id" && continue
      _oa_shared="$(shared_files "$files" "$_oa_files")"
      if [[ -n "$_oa_shared" ]]; then
        if [[ "$deps" != "-" && ",$deps," == *",$_oa_id,"* ]]; then
          continue # the dep is declared: lint orders the pair, nothing to advise
        fi
        _oa_adv="$_oa_adv    $_oa_id shares: $_oa_shared"$'\n'
      fi
    done < <(while IFS= read -r _oa_f; do
        [[ -n "$_oa_f" ]] && cat "$_oa_f"
      done < <(task_fragments))
    if [[ -n "$_oa_adv" ]]; then
      echo "advisory: this row's files: overlap live row(s) it declares no dep on (TOOL-350):"
      printf '%s' "$_oa_adv"
      echo "  add the dep in the direction the work must happen, or narrow one row's"
      echo "  files: column -- unordered, lint's overlap leg prints the same pair as a"
      echo "  finding below. Advisory only: the filing proceeds either way."
    fi
  fi

  # ------------------------------------------------------------------ mint
  # cmd_mint's body, minus its prose: the id must land in a variable here, not
  # inside a paragraph an agent then reads back off the screen (the shape that
  # burned five ids in one day).
  board_sync
  local prefix sep="-" n id rc tries=0
  case "$kind" in
    task) prefix="TOOL" ;;
    idea) prefix="IDEA" ;;
  esac
  n="$(next_free_number "$prefix")"
  id="$prefix$sep$n"
  # The same-stem exclusion rides this CAS exactly as in cmd_mint (TOOL-248):
  # a DIFFERENT session under this stem holding a live reservation for the
  # number excludes this mint, which advances past it. The 2026-08-15
  # collision came through THIS loop (both kimik3 sessions ran `task.sh
  # file`), so the guard belongs here, not only in cmd_mint.
  local f_stem
  f_stem="$(stem_of "${who:-}")"
  while :; do
    if [[ -n "$f_stem" ]] && same_stem_reservation_exists "$id" "$f_stem" "${who:-}"; then
      n=$((n + 1))
      id="$prefix$sep$n"
      tries=$((tries + 1))
    else
      rc=0
      printf 'id: %s\nby: %s\nat: %s\nnonce: %s-%s\n' \
          "$id" "${who:-unknown}" "$(date -u +"%Y-%m-%dT%H:%M:%SZ")" "$$" "$RANDOM" \
        | board_create_ref "refs/aurora/ids/$id" || rc=$?
      [[ "$rc" -eq 0 ]] && break
      [[ "$rc" -eq 1 ]] || board_die "mint push failed"
      board_resync
      n=$((n + 1))
      id="$prefix$sep$n"
      tries=$((tries + 1))
    fi
    if [[ "$tries" -ge 200 ]]; then
      echo "error: 200 consecutive ids already reserved on the board -- not a" >&2
      echo "  race at any plausible agent count. Inspect: git ls-remote $BOARD_REMOTE 'refs/aurora/ids/*'" >&2
      exit 1
    fi
  done

  # From here to the write, a refusal BURNS the mint in the same call (brief
  # point 4): no path through this command may leave a reservation nothing
  # will ever file. Once the row exists the reservation is discharged by it.
  #
  # Not cmd_mint_burn: it re-syncs the board and re-reads its tables, but
  # this process synced BEFORE the mint, so the reservation it just made is
  # in no table of ours yet and cmd_mint_burn would refuse "no reservation".
  # The burn is recorded with the same CAS create and the same blob shape
  # instead, against the id this process still holds in a variable -- which
  # is also exactly why the whole command exists: nothing is read back.
  file_burn() { # file_burn <why>
    printf 'id: %s\nburned-by: %s\nburned-at: %s\nreason: %s\nminted-by: %s\nminted-at: %s\nnonce: %s-%s\n' \
        "$id" "${who:-unknown}" "$(date -u +"%Y-%m-%dT%H:%M:%SZ")" "$1" \
        "${who:-unknown}" "this call" "$$" "$RANDOM" \
      | board_create_ref "refs/aurora/burns/$id" >/dev/null 2>&1 || true
    echo "  (the minted id $id was burned in the same call: $1)" >&2
  }
  local field2 field3 field4 brief=""
  if [[ "$kind" == "task" ]]; then
    # A task row carries NO wave (TOOL-340): the numeral is a pure function of
    # the graph, derived on read, and a stored copy was an uninvalidated cache
    # that drifted twice into a false premise. The deps validation below is
    # what survives of the filing-time derivation -- and it is the first
    # REFUSAL, because a dep that does not exist orders nothing.
    local d
    if [[ "$deps" != "-" ]]; then
      local -a darr=()
      IFS=',' read -ra darr <<< "$deps"
      for d in ${darr[@]+"${darr[@]}"}; do
        [[ -n "$d" && "$d" != "-" ]] || continue
        if ! exists "$d"; then
          file_burn "refused before the write: dep '$d' names no row"
          echo "error: dep '$d' names no row in this tree ($ROOT/.aurora/tasks.d)." >&2
          echo "  Deps are real ordering constraints (task-proposal), and lint" >&2
          echo "  would find against the row the moment it existed. Nothing is" >&2
          echo "  reserved, so a corrected retry mints fresh:" >&2
          echo "    ./scripts/task.sh file task $who --deps <csv> --files <csv> -- <title>" >&2
          exit 2
        fi
      done
    fi
    field2="$deps"; field3="$files"; field4="$title"
    brief="$PLAN_D/$id.md"
  else
    # The idea text is the only prose this command writes whole (an idea has
    # no brief -- idea-capture), so it gets the row's only hygiene checks:
    # the shape that breaks a line, and the ~500 characters the queue's only
    # scannable surface keeps.
    if [[ "$title" == *$'\n'* || "$title" == *$'\r'* || "$title" == *$'\t'* ]]; then
      file_burn "refused before the write: the idea text breaks the line"
      echo "error: an idea text is ONE LINE -- no newlines or tabs; the row is" >&2
      echo "  five tab-separated fields, and what breaks the line breaks it." >&2
      echo "  Retry with the text joined." >&2
      exit 2
    fi
    if [[ "${#title}" -gt 500 ]]; then
      file_burn "refused before the write: idea text past 500 chars"
      echo "error: the idea column is ~500 characters at most (idea-capture):" >&2
      echo "  it is the queue's only scannable surface, and the argument" >&2
      echo "  belongs in the row that promotes it. This one is ${#title}." >&2
      echo "  Retry shorter." >&2
      exit 2
    fi
    field2="open"; field3="${who:-unknown}"; field4="$title"
  fi

  # ------------------------------------------------------------------ write
  # Fields 2..3 are flag-supplied or fixed here, so a tab in one is a bug in
  # this command, not user input; the title is taken whole and can hold one,
  # and the row is TAB-separated fields (four for a task, five for an idea),
  # so it is refused rather than silently writing a five-field task row.
  local row="$id"$'\t'"$field2"$'\t'"$field3"$'\t'"$field4"
  if [[ "$kind" != "task" ]]; then row="$row"$'\t'"-"; fi
  if [[ "$row" == *$'\n'* || "$row" == *$'\r'* ]]; then
    file_burn "refused before the write: the title breaks the line"
    echo "error: the title must be one line (a row is one line of" >&2
    echo "  tab-separated fields). Retry with the title joined." >&2
    exit 2
  fi
  local rowpath
  if [[ "$kind" == "task" ]]; then
    rowpath="$TASKS_D/$id.tsv"
  else
    mkdir -p "$IDEAS_D"
    rowpath="$IDEAS_D/$id.tsv"
  fi
  printf '%s\n' "$row" > "$rowpath"
  if [[ -n "$brief" ]]; then
    mkdir -p "$PLAN_D"
    cat > "$brief" <<EOF
### $id -- $title

Filed by ${who:-unknown} on $(date -u +%Y-%m-%d) via \`task.sh file\` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

**What done looks like.** The observable condition, not a vibe.

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.
EOF
  fi
  echo "FILED $id"
  echo "  row:    ${rowpath#"$ROOT"/}"
  if [[ -n "$brief" ]]; then
    echo "  brief:  ${brief#"$ROOT"/}  (a stub: fill the four sections)"
    # At-filing (TOOL-299): the stub's own template lines are compliant, so a
    # green filing stays one call -- but the hook is here so the class is
    # caught in the FILING session, not the next one.
    brief_frozen_gate "$brief" "the brief just written" || true
    echo "  When the brief is filled, re-run the same check BEFORE done:" >&2
    echo "    scripts/check_citations.sh --only-frozen ${brief#"$ROOT"/} || echo FROZEN-RED" >&2
  fi
  filing_rate_advisory "$id"

  # ------------------------------------------------------------------ lint
  # The third measured turn. A finding is reported with the row STILL WRITTEN
  # (brief point 3): a filer fixing a dep edge edits a file that exists, and
  # the mint must not be silently un-minted either. Stdout only, exit code
  # observed, never fatal here.
  local qout="" qrc=0
  qout="$(cmd_lint 2>/dev/null)" || qrc=$?
  # Everything up to the D18 queue block, which is NOT this command's to
  # print (brief, must-not): the block is the session's standing report and
  # belongs to `finish` and to a bare `lint` (TOOL-76).
  printf '%s\n' "$qout" | sed -n '/^idea queue:/q; p'
  if [[ "$qrc" -ne 0 ]]; then
    echo
    echo "lint reports finding(s) ABOVE -- the row stays on disk and the id" >&2
    echo "  stays minted: edit the row (a dep edge, a narrowed files: column)" >&2
    echo "  and re-run ./scripts/task.sh lint until it is clean. Do NOT" >&2
    echo "  delete-and-refile: the id is this filing's record." >&2
  fi

  # A filing that is written is not yet a filing that EXISTS (the fjell rider
  # on the brief): TOOL-115 was minted, written and lint-clean -- and never
  # committed, so every other checkout saw nothing and only a dirty
  # `git status` saved it. lint runs above regardless, so the check rides
  # this command, the one the filer is already running. Said here, in this
  # tree, because this is the tree the row went into.
  local strays="" line path
  while IFS= read -r line; do
    case "$line" in '??'*) ;; *) continue ;; esac
    path="${line#?? }"
    [[ -n "$path" ]] || continue
    strays="$strays    $path"$'\n'
  done < <(git -C "$ROOT" status --porcelain --untracked-files=all \
             -- .aurora/tasks.d .aurora/ideas.d PLAN.d 2>/dev/null)
  if [[ -n "$strays" && "$do_land" -eq 0 ]]; then
    echo
    echo "note: UNTRACKED coordination file(s) in this tree -- written is not"
    echo "  yet committed (TOOL-115 was lint-clean and invisible to every other"
    echo "  checkout for exactly this):"
    printf '%s' "$strays"
    echo "  They ride the session's finishing commit whole. Filing in a tree"
    echo "  that never commits -- an ad-hoc tree, a scratch checkout -- strands"
    echo "  them the same way, so file where the claim lives (TOOL-97). A"
    echo "  claimless run (evaluation/ideas pass) has no finishing commit: its"
    echo "  route is --land (TOOL-246), which lands the filing in this call."
  fi
  # ------------------------------------------------------------- land (TOOL-246)
  # The CLAIMLESS route: publish the artifacts this filing just created, in
  # this same call, so a filing by a run with no claim (an evaluation or an
  # ideas pass) never outlives its command uncommitted. The claimed path is
  # unchanged and still rides the finishing commit -- this leg refuses while
  # the filer holds a claim, so the two never cross.
  #
  # It runs even when the ambient board lint is red ($qrc != 0): lint's
  # findings here are about PRE-EXISTING rows (this board carries standing
  # idea-gap findings no filing caused), and holding a clean new row
  # hostage to a defect it did not cause would strand exactly the claimless
  # filing this route exists to save. The row's OWN hygiene was enforced
  # before the write; the land's job is only that the filing not strand.
  if [[ "$do_land" -eq 1 ]]; then
    local -a artifacts=("$rowpath")
    [[ -n "$brief" ]] && artifacts+=("$brief")
    file_land_artifacts "$id" "$kind" "${who:-unknown}" "${artifacts[@]}" || return 1
  fi
  if [[ "$qrc" -ne 0 ]]; then return 1; fi
  return 0
}

# Atomically commit and land EXACTLY the coordination artifacts a `file`
# call created (TOOL-246). The claimed path keeps its whole-tree finishing
# commit; this is the claimless counterpart, and it is narrow by design:
#
#   * only ever the paths handed in -- the new row and, for a task, its
#     brief stub. Never a whole-tree commit (the fe095c8 configuration the
#     primary commit guard refuses), never source. A brand-new row is
#     path-disjoint by construction (D69), so it cannot collide with
#     another filing; what a claimless run lacks is not isolation but a
#     LANDING path.
#   * refused while the filer holds a live claim -- a claimed filing rides
#     its session's finishing commit, and this route must not become a way
#     to lift one artifact out of that commit.
#   * refused on a dirty tree -- uncommitted work in the tree means
#     something in flight that a coordination land must not sweep up or
#     publish past.
#   * no done-gate, ever: a coordination row carries no buildable code, so
#     the gate that guards two green landings combining red has nothing to
#     run on. lint already ran in cmd_file; the land replays and pushes.
file_land_artifacts() { # <id> <kind> <who> <abspath...>
  local id="$1" kind="$2" who="$3"; shift 3
  command -v git >/dev/null 2>&1 || { echo "error: git is not installed" >&2; return 1; }

  # Claims are board refs: a live claim ANYWHERE under this stem refuses,
  # from this tree or another -- the same keying claim/mine/release use.
  # CLAIM_TABLE is a newline-delimited string, so the owner comes from
  # owner_of, not an array subscript.
  local c_stem="${who%%.*}" cid cowner
  for cid in $CLAIM_IDS; do
    [[ -n "$cid" ]] || continue
    cowner="$(owner_of "$cid")"
    [[ -n "$cowner" && "$cowner" != "unknown" ]] || continue
    if [[ "${cowner%%.*}" == "$c_stem" ]]; then
      echo "error: --land is the CLAIMLESS route, and '$c_stem' holds the live" >&2
      echo "  claim on '$cid' (owner $cowner). A claimed filing rides its" >&2
      echo "  session's finishing commit instead -- file without --land." >&2
      echo "  The row is written: ${id} is on disk and its id stays minted." >&2
      return 1
    fi
  done

  # NO quiet-board leg any more (TOOL-423; it was TOOL-247's leg 1). The
  # refusal it carried -- "no live claims exist on the board under ANY stem" --
  # guarded against a filing re-basing a claimed workspace across a commit it
  # never saw. But that is what EVERY land does to every workspace, claimed or
  # not, and the claimed flow already absorbs it: `land` replays the workspace
  # onto the moved tip and re-gates. What made a coordination filing special
  # was never the rebase; it is that the artifacts are path-disjoint NEW files
  # (D69), so the replay cannot even conflict -- enforced below by refusing
  # any artifact already in HEAD, so this route cannot quietly widen into
  # amending shared files. The measured cost of the old leg: on a busy board
  # (2026-08-17 held a live claim nearly continuously) every claimless filer
  # fell back to hand commits on the primary, and one landed main/board
  # DIVERGED with no agent-legal exit. TOOL-247 still governs claimless
  # shared-file EDITS -- that rule is untouched; this route never makes one.

  # One rebase in the shared git dir is visible work in flight -- refuse it
  # before reading anything else.
  if rebase_in_progress; then
    echo "error: a rebase is in progress in this checkout. Finish or abort it" >&2
    echo "  before landing a coordination filing; the row stays on disk." >&2
    return 1
  fi

  # Resolve the artifacts FIRST -- the dirty-tree leg below needs to know
  # which untracked paths are the filing's own. Path-disjointness is
  # ENFORCED here, not assumed (TOOL-423): an artifact whose path already
  # exists in HEAD is an amendment to a shared file, which is exactly what
  # this claimless route must never land -- that is what made dropping the
  # quiet-board leg safe. cmd_file always mints fresh ids, so this refusal
  # is unreachable through the CLI today; it is the invariant a future edit
  # trips loudly instead of widening the route silently.
  local p rel
  local -a rels=()
  for p in "$@"; do
    [[ -f "$p" ]] || continue
    rel="${p#"$ROOT"/}"
    if git -C "$ROOT" cat-file -e "HEAD:$rel" 2>/dev/null; then
      echo "error: --land only lands NEW files, and '$rel' already exists in" >&2
      echo "  HEAD -- amending a shared coordination file is not this route" >&2
      echo "  (AGENTS.md 'Claimless filings and the busy board' has the hand" >&2
      echo "  route for an ordering amendment; anything wider needs a claim)." >&2
      echo "  The filing stays on disk uncommitted." >&2
      return 1
    fi
    rels+=("$rel")
  done
  if [[ "${#rels[@]}" -eq 0 ]]; then
    echo "error: nothing of ${id}'s filing is on disk to land." >&2
    return 1
  fi

  # The quiet-tree assertion (TOOL-247), leg 2: the tree the land commits
  # from must be CLEAN -- apart from the filing's own artifacts, which are
  # ON DISK by the time this runs (cmd_file writes the row, then lands it).
  # The unfiltered form of this check refused --land on its own row+brief
  # every time, which is why the route had never once landed anything and
  # every claimless filer fell back to hand commits (found mid-TOOL-423).
  # Anything in status that is NOT the filing is foreign work in flight no
  # coordination land may sweep up or publish past, and still refuses.
  local sline spath foreign=""
  while IFS= read -r sline; do
    [[ -n "$sline" ]] || continue
    spath="${sline:3}"
    for rel in "${rels[@]}"; do
      [[ "$spath" == "$rel" ]] && { spath=""; break; }
    done
    [[ -n "$spath" ]] && foreign="$foreign    $sline"$'\n'
  done < <(git -C "$ROOT" status --porcelain 2>/dev/null)
  if [[ -n "$foreign" ]]; then
    echo "error: --land refuses a dirty tree (TOOL-247's quiet-primary leg) --" >&2
    echo "  the land is exactly the new coordination row and brief, and" >&2
    echo "  uncommitted work in the tree is something in flight it must not" >&2
    echo "  sweep up or publish past:" >&2
    printf '%s' "$foreign" >&2
    echo "  Commit or stash it, or file without --land and let the session's" >&2
    echo "  own finish carry the row. ${id} is on disk and its id stays minted." >&2
    return 1
  fi

  local branch
  if ! branch="$(integration_branch)"; then
    echo "error: the primary checkout is not on a branch; there is no" >&2
    echo "  integration line to land the filing on. The row stays on disk." >&2
    return 1
  fi

  # Stage EXACTLY the artifacts and commit them on HEAD. The tree is clean
  # of everything foreign and every path is one this filing created, so the
  # commit holds nothing else -- not the whole-tree shape the primary guard
  # exists to refuse.
  if ! git -C "$ROOT" add -- "${rels[@]}" 2>/dev/null; then
    echo "error: could not stage the filing's artifacts; the row stays on disk." >&2
    return 1
  fi
  if ! git -C "$ROOT" commit --quiet -m "$id: file $kind row (claimless land, TOOL-246)" -- "${rels[@]}" 2>/dev/null; then
    echo "error: the filing's commit failed; the row stays on disk (staged)." >&2
    return 1
  fi
  echo "committed ${id}'s filing at $(git -C "$ROOT" rev-parse --short HEAD)"

  # Land that commit on the integration line: fast-forward-only, the push's
  # own rule the compare-and-swap (D65). A moved line is replayed across and
  # re-pushed -- coordination rows are path-disjoint, so a replay cannot
  # conflict -- and there is deliberately NO regate: the gate guards two
  # green builds combining red, and a row+brief has no build to break.
  local tip attempt=0 err rc=0
  while :; do
    attempt=$(( attempt + 1 ))
    if [[ "$attempt" -gt "$LAND_MAX_ATTEMPTS" ]]; then
      echo "REFUSING after $LAND_MAX_ATTEMPTS attempts: every land push lost its race." >&2
      echo "  That many landings in a row is the too-many-agents-landing signal" >&2
      echo "  (D65). ${id}'s commit stays on this tree's HEAD -- recover it with" >&2
      echo "  a later land, or reset and let the filing ride a session commit." >&2
      return 1
    fi
    tip="$(board_branch_tip "$branch")" || tip=""
    if [[ -z "$tip" ]]; then
      ensure_board_branch "$branch" || return 1
      tip="$(board_branch_tip "$branch")"
    fi
    if ! git -C "$ROOT" merge-base --is-ancestor "$tip" HEAD 2>/dev/null; then
      echo "-- integration line moved: rebasing the filing onto $(git -C "$ROOT" rev-parse --short "$tip")"
      if ! git -C "$ROOT" rebase --quiet "$tip" 2>/dev/null; then
        # A path-disjoint filing cannot conflict; if git still stopped, leave
        # the replay for the user rather than guess.
        echo "REFUSING: the replay onto the integration tip stopped (measured" >&2
        echo "  impossible for a path-disjoint filing). ${id}'s commit is on" >&2
        echo "  this tree's HEAD; finish or abort the rebase by hand." >&2
        return 1
      fi
    fi
    err="$(mktemp "${TMPDIR:-/tmp}/aurora-board.XXXXXX")"
    rc=0
    git -C "$ROOT" push --quiet "$BOARD_REMOTE" "HEAD:refs/heads/$branch" 2>"$err" || rc=$?
    if [[ "$rc" -eq 0 ]]; then
      rm -f "$err"
      break
    fi
    if grep -Eq '\[(remote )?rejected\]' "$err"; then
      rm -f "$err"
      echo "-- lost the landing race (someone landed first); refetching"
      board_resync
      continue
    fi
    board_die "landing push failed" "$err"
  done

  board_resync
  echo "LANDED ${id}'s filing on board '$branch' -- the row is visible to every"
  echo "  checkout, and this tree is clean of it. From the primary:"
  echo "    ./scripts/task.sh sync    # fast-forward the user's checkout to it"
  return 0
}

# ------------------------------------------------ the fused ritual (TOOL-76)
#
# The coordination ritual's two ENDS are fixed sequences. AGENTS.md prints them
# as recipes, and between their steps an agent has no decision to make:
# `session -> claim -> workspace` at the start, `commit -> land -> the D18
# queue block` at the finish. Each step is nevertheless one bash round-trip,
# and a round-trip is a whole LLM turn at ~116k of carried context (~11.5s of
# model time, measured across 8,132 recorded bash calls). The floor that made
# this a task: TOOL-69 spent 36 assistant turns, 52 tool calls, 1,052s and
# $5.79 on a three-line diff, of which about twelve calls were ritual.
#
# Both commands below are THIN SEQUENCERS and nothing else. Every step is the
# cmd_* function the split command runs, called in the same order with the same
# arguments; refusals are those functions' own refusals, which `exit` and so
# stop the sequence where it stands. Nothing here re-implements a guard, and
# nothing here can reach a state the split commands refuse today.
#
# What is deliberately NOT fused:
#
#   done   is the verification gate, and its value IS the fix-and-re-run loop
#          (a red gate is a normal event, not an error in the ritual). Folding
#          it into `finish` would hide that loop inside a command whose next
#          step is a push.
#   land --continue / --abort  belong to a replay stopped in the tree
#          (TOOL-67): what happens between them is the agent editing conflicted
#          files, which is not a step in any sequence.
#   the split commands themselves stay, and stay documented: re-attaching a
#          workspace, landing after a `--continue`, or committing work in
#          progress are all single steps of a ritual that is not running end
#          to end.

start_usage() {
  echo "usage: task.sh start <id> [who]" >&2
  echo "  One call for the session's whole opening (TOOL-76): claim the task," >&2
  echo "  print its brief, and create the D75 workspace to work in." >&2
  echo "  A BARE stem ('corona') mints this session's id first, exactly as" >&2
  echo "  'task.sh session <stem>' does, and prints it -- pass THAT id to" >&2
  echo "  every later command, because an export does not survive in every" >&2
  echo "  harness (D37)." >&2
  echo "  The split commands remain for the cases that are not an opening:" >&2
  echo "    ./scripts/task.sh claim <id> <who>" >&2
  echo "    ./scripts/task.sh workspace <id> <who>   # also re-attaches" >&2
  return 0
}

cmd_start() {
  local id="${1:-}" who="${2:-}" extra="${3:-}"
  [[ -n "$id" ]] || { start_usage; exit 2; }
  case "$id" in -*) start_usage; exit 2 ;; esac
  case "$who" in
    -*) echo "error: unexpected option '$who'" >&2; start_usage; exit 2 ;;
  esac
  if [[ -n "$extra" ]]; then
    echo "error: unexpected argument '$extra' (the caller slot is single)" >&2
    start_usage
    exit 2
  fi
  exists "$id" || die_unknown_task "$id"

  # A BARE stem is read here as "mint one", which is the one place this script
  # reads it differently from `claim` -- where D33 keeps a bare vocabulary name
  # a legal owner. The difference is deliberate and it is what makes the fusion
  # whole: `start` is the FIRST command of a session, and the step it replaces
  # is `session <stem>`. An agent that already minted passes the full id, which
  # carries a dot and is used unchanged.
  if [[ -n "$who" && "$who" != *.* ]]; then
    local minted=""
    if ! minted="$(cmd_session "$who")"; then
      echo "error: no session id could be minted from '$who', so nothing was" >&2
      echo "  claimed and no workspace was made." >&2
      exit 2
    fi
    who="$minted"
    echo
    echo "SESSION $who"
    echo "  Minted from stem '$(stem_of "$who")'. This id -- not the bare stem --"
    echo "  is what done, stats, commit, finish and release want (D37)."
  fi

  echo
  CLAIM_NEXT_HINT=0
  cmd_claim "$id" "$who"

  # Only reached when the claim was won: cmd_claim exits on every refusal, so
  # a lost race leaves no workspace behind -- which is the property that makes
  # this order the only possible one.
  echo
  cmd_workspace "$id" "$who"

  local path=""
  path="$(workspace_path "$id" 2>/dev/null)" || path=""
  echo
  echo "START $id -- claimed, and its workspace is ready."
  echo "  session:   ${who:-<unresolved: pass your session id explicitly>}"
  echo "  workspace: ${path:-<see the path above>}"
  echo "  Work THERE, and only in the files the brief above lists. Then:"
  echo "    ./scripts/task.sh done $id ${who:-<your session id>}"
  echo "    ./scripts/task.sh stats <ses_id> ${who:-<your session id>}"
  echo "    ./scripts/task.sh finish $id ${who:-<your session id>} -m \"<what shipped>\""
  echo "  If your harness has a session_title tool, name the window now (TOOL-61)."
  return 0
}

finish_usage() {
  echo 'usage: task.sh finish <id> [who] -m "<what shipped, one line>"' >&2
  echo "  One call for the session's whole close (TOOL-76): the whole-tree" >&2
  echo "  commit, the land that publishes it and releases the claim, and the" >&2
  echo "  D18 idea-queue block your final message owes the user." >&2
  echo "  Run 'done' FIRST -- the gate is a separate command on purpose, and" >&2
  echo "  so is the write-up it lets you make:" >&2
  echo "    ./scripts/task.sh done <id> <who>" >&2
  echo "  A replay stopped on a conflict is finished where it stopped:" >&2
  echo "    ./scripts/task.sh land <id> <who> --continue   # or --abort" >&2
  return 0
}

cmd_finish() {
  local id="${1:-}" who="" msg="" have_msg=0
  [[ -n "$id" ]] || { finish_usage; exit 2; }
  case "$id" in -*) finish_usage; exit 2 ;; esac
  exists "$id" || die_unknown_task "$id"
  shift || true

  # `commit`'s parser, argument for argument: a bare word is the caller, an
  # unknown flag is a usage error rather than something that falls through into
  # the caller slot, and -m is required.
  while [[ $# -gt 0 ]]; do
    case "$1" in
      -m|--message)
        msg="${2:-}"
        have_msg=1
        if [[ -z "$msg" ]]; then
          echo "error: -m requires a message" >&2
          finish_usage
          exit 2
        fi
        shift 2 ;;
      --continue|--abort)
        # Named rather than swallowed: this is the flag an agent mid-conflict
        # reaches for, and the honest answer is that the sequence is the wrong
        # place for it (TOOL-67).
        echo "error: '$1' belongs to 'land', not to 'finish' -- a stopped replay" >&2
        echo "  is resolved in your workspace with your editor, so it is not a" >&2
        echo "  step in a sequence whose next move is a push:" >&2
        echo "    ./scripts/task.sh land $id ${who:-<your session id>} $1" >&2
        exit 2 ;;
      -*)
        echo "error: unexpected option '$1'" >&2
        finish_usage
        exit 2 ;;
      *)
        if [[ -n "$who" ]]; then
          echo "error: unexpected argument '$1' (the caller is already '$who')" >&2
          finish_usage
          exit 2
        fi
        who="$1"
        shift ;;
    esac
  done

  if [[ "$have_msg" -eq 0 ]]; then
    echo "error: a commit message is required -- the convention is '<id>: <what shipped>'" >&2
    finish_usage
    exit 2
  fi

  # Recording and publishing stay two acts (D75); this sequences them, it does
  # not merge them. Each exits on its own refusal, with its own message and its
  # own code -- a red commit guard never reaches the push.
  #
  # The step headers name the position ("step 2 of 3") because each step is
  # seconds, not minutes: what a watching user needs is not a bar but which
  # act is running (TOOL-392). TTY-gated like every progress byte: a piped
  # finish -- and every OUT capture the selftest makes of it -- is
  # byte-identical to before.
  if aurora_progress; then
    echo "== finish step 1 of 3: commit ==" >&2
  fi
  cmd_commit "$id" "$who" -m "$msg"
  echo
  if aurora_progress; then
    echo "== finish step 2 of 3: land ==" >&2
  fi
  cmd_land "$id" "$who"
  echo
  if aurora_progress; then
    echo "== finish step 3 of 3: the D18 idea-queue block ==" >&2
  fi
  finish_queue_block
  return 0
}

# The third step of `finish`, and the one that is not a command fusion: D18
# requires every session to paste lint's idea-queue block into its final
# message, which costs a `lint` run the agent must remember to make. Printing
# it here puts it in front of the reader at the moment the report is written.
#
# Only lint's STDOUT is read, and its exit code is not this command's business:
# graph findings are advisory (`done` does not gate on them either) and are
# usually somebody else's row, so they are reported as one line rather than
# turned into a failed finish.
finish_queue_block() {
  local qout="" qrc=0 block=""
  qout="$(cmd_lint 2>/dev/null)" || qrc=$?
  block="$(printf '%s\n' "$qout" | sed -n '/^idea queue:/,$p')"
  if [[ -z "$block" ]]; then
    echo "note: lint printed no idea-queue block here (no .aurora/ideas.d/), so"
    echo "  there is nothing to paste. Everywhere else D18 wants it verbatim."
    return 0
  fi
  echo "---- the D18 queue block -- PASTE IT IN YOUR FINAL MESSAGE, VERBATIM ----"
  printf '%s\n' "$block"
  echo "---- end of the block ----"
  echo "That is the whole duty: the open count, the next-up row, and every"
  echo "'decide' question, which nothing else in the repo repeats."
  if [[ "$qrc" -ne 0 ]]; then
    echo
    echo "lint ALSO reports findings in the coordination files. They are not"
    echo "printed here and they do not fail this command -- a graph defect is"
    echo "usually not the finishing agent's doing: ./scripts/task.sh lint"
  fi
  return 0
}

case "${1:-status}" in
  # `shift || true`: this is the DEFAULT branch (`${1:-status}` above), so it
  # is reached with zero positional parameters when the script is run bare,
  # and a `shift` past the end returns 1 -- which `set -e` would turn into an
  # abort before the board ever printed.
  status)  shift || true; cmd_status "$@" ;;
  next)    shift; cmd_next "$@" ;;
  roadmap) shift || true; cmd_roadmap "$@" ;;
  start)   shift; cmd_start "$@" ;;
  claim)   shift; cmd_claim "$@" ;;
  workspace) shift; cmd_workspace "$@" ;;
  finish)  shift; cmd_finish "$@" ;;
  done)    shift; cmd_done "$@" ;;
  release) shift; cmd_release "$@" ;;
  commit)  shift; cmd_commit "$@" ;;
  land)    shift; cmd_land "$@" ;;
  sync)    shift; cmd_sync "$@" ;;
  log)     shift; cmd_log "$@" ;;
  stats)   shift; cmd_stats "$@" ;;
  # A thin passthrough by deliberate sequencing (TOOL-163): the report is a
  # sibling script with no board state of its own, so `report` execs it the
  # way `selftest` execs its suite -- which also keeps it clear of TOOL-110's
  # live claim on the selftest chapter (it tests agent_stats.sh, not this).
  report)  shift; exec "$ROOT/scripts/agent_report.sh" "$@" ;;
  show)    shift; cmd_show "$@" ;;
  test-total) shift; cmd_test_total "$@" ;;
  cargo-test) shift; cmd_cargo_test "$@" ;;
  mine)    shift; cmd_mine "$@" ;;
  claims)  shift; cmd_claims "$@" ;;
  events)  shift; cmd_events "$@" ;;
  board)   shift; cmd_board "$@" ;;
  session) shift; cmd_session "$@" ;;
  mint)    shift; cmd_mint "$@" ;;
  file)    shift; cmd_file "$@" ;;
  lint)    shift; cmd_lint "$@" ;;
  # The suite is a sibling script, and the repo's prose has always spelled its
  # invocation `task.sh selftest` -- which printed usage and exited 2 until now
  # (2026-08-11 orchestration evaluation, F4). exec, so the suite's own exit
  # code IS this command's, and its argument (an alternative task.sh to test)
  # passes straight through.
  selftest)
    shift
    if [[ ! -x "$ROOT/scripts/task_selftest.sh" ]]; then
      echo "error: scripts/task_selftest.sh is missing or not executable" >&2
      echo "  It is the suite this command runs; nothing else here can stand in." >&2
      exit 2
    fi
    exec "$ROOT/scripts/task_selftest.sh" "$@" ;;
  *)
    usage
    exit 2 ;;
esac
