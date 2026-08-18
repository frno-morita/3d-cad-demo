#!/usr/bin/env bash
#
# Staleness guard for `pnpm typecheck` (TOOL-339, IDEA-203).
#
# svelte-check reads the GENERATED pkg/*.d.ts, so running `pnpm typecheck`
# against a pkg/ that is missing or older than the newest crate-wasm/src
# source compares the chrome against whatever WASM surface was last built --
# and prints phantom errors naming methods that exist in Rust (measured 23 on
# 2026-08-12, 36 on 2026-08-16). AGENTS.md documents the habit
# ("pnpm build:wasm:dev before that typecheck, every time"); this script makes
# the typecheck script self-defend instead of relying on memory.
#
# Exit codes: 0 pkg/ is fresh (or nothing to compare), 1 pkg/ is missing or
# stale -- printed BEFORE svelte-check emits its phantom list.

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PKG_DTS="$ROOT/pkg/aurora.d.ts"
SRC_DIR="$ROOT/crate-wasm/src"

if [ ! -f "$PKG_DTS" ]; then
  echo "pkg/ is missing; run pnpm build:wasm:dev first -- without it svelte-check" >&2
  echo "compares the chrome against nothing and reports phantom errors (IDEA-203)." >&2
  exit 1
fi

# Newest crate-wasm/src .rs mtime vs the generated .d.ts mtime. GNU stat takes
# -c with a format string, BSD stat takes -f; probe GNU FIRST: BSD stat has no
# -c and fails cleanly (usage error on stderr, nonzero exit), while GNU -f
# means --file-system and prints a block of filesystem PROSE to stdout before
# failing -- prose that poisons every arithmetic test below (TOOL-407).
stat_mtime() {
  stat -c '%Y' "$1" 2>/dev/null || stat -f '%m' "$1" 2>/dev/null
}

newest_src=0
while IFS= read -r -d '' f; do
  m=$(stat_mtime "$f")
  [ "$m" -gt "$newest_src" ] && newest_src=$m
done < <(find "$SRC_DIR" -name '*.rs' -print0)

pkg_mtime=$(stat_mtime "$PKG_DTS")

if [ "$newest_src" -gt "$pkg_mtime" ]; then
  echo "pkg/ is stale against crate-wasm/src; run pnpm build:wasm:dev first --" >&2
  echo "these errors are phantom (IDEA-203)." >&2
  exit 1
fi

exit 0
