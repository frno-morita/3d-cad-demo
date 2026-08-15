#!/usr/bin/env bash
# `perf:web:check` (TOOL-176) — the browser-side perf baseline check:
# re-run the /perf page's probes and compare the counters against the
# recorded baseline in `crate/examples/perf/baseline_web.tsv`.
#
# # What it checks, and what it cannot
#
# The /perf page (TOOL-134) measures the GPU half of the frame — frame
# time, draw calls, mesh upload bytes/ms — which `perf:core`'s host probes
# cannot see. This script is the tripwire for a regression in that half:
# the half TOOL-134 exists to see.
#
# # No headless driver IN THIS REPO, and that is stated, not worked around
#
# This repo has NO browser-automation dependency (D22; D91 decided the
# headless capture harness lives in its OWN repository — TOOL-245 — so this
# repo's pnpm-only guard posture never has to admit a browser-driver tree).
# WebGPU under a headless driver is also driver-dependent in a way a CI
# image cannot promise. So this script does not drive a browser: it checks
# the recorded baseline file's FORMAT (every line parses, every threshold is
# a ratio), then prints the exact procedure for refreshing it, and exits 0 —
# advisory by posture, matching TOOL-133's first landing. A regression is
# caught by running the capture repo (or the manual `pnpm perf:web` page)
# against the printed rows, the same way `perf:core` was checked before
# TOOL-133 landed. The capture repo's run produces a NUMBER artifact; a
# later CI advisory job (TOOL-239) diffs the artifact, it does not run
# WebGPU.
#
# The `mesh_upload_ms` caveat is repeated on every run because the counter
# is the one this file records: it times the CPU queue-submission only
# (`create_buffer_init` returns before the GPU copy completes), so the
# number UNDERSTATES the true upload wall (the renderer seat's limit).

set -euo pipefail

BASELINE="$(cd "$(dirname "$0")/.." && pwd)/crate/examples/perf/baseline_web.tsv"

if [[ ! -f "$BASELINE" ]]; then
    echo "perf:web:check: no baseline at $BASELINE" >&2
    echo "run 'pnpm perf:web', click 'Run probes', and record the rows there" >&2
    exit 2
fi

# Format gate: every data line has 5 tab-separated fields, a numeric value,
# and a threshold that is '-' or a ratio >= 1.0. A malformed row fails
# loudly here rather than misjudging a comparison later.
line_no=0
while IFS= read -r line; do
    line_no=$((line_no + 1))
    case "$line" in
        ''|\#*) continue ;;
    esac
    fields=$(awk -F'\t' '{print NF}' <<<"$line")
    if [[ "$fields" -ne 5 ]]; then
        echo "perf:web:check: $BASELINE:$line_no: want 5 tab-separated fields, got $fields" >&2
        exit 1
    fi
    value=$(cut -f4 <<<"$line")
    threshold=$(cut -f5 <<<"$line")
    if ! [[ "$value" =~ ^[0-9]+(\.[0-9]+)?$ ]]; then
        echo "perf:web:check: $BASELINE:$line_no: value '$value' is not a number" >&2
        exit 1
    fi
    if [[ "$threshold" != "-" ]] && ! [[ "$threshold" =~ ^[0-9]+(\.[0-9]+)?$ ]]; then
        echo "perf:web:check: $BASELINE:$line_no: threshold '$threshold' is not a ratio" >&2
        exit 1
    fi
done <"$BASELINE"

rows=$(grep -cv '^\s*\(#\|$\)' "$BASELINE" || true)
echo "perf:web:check: $rows baseline rows parse (advisory — no headless driver, D22)"
echo
echo "NOTE: mesh_upload_ms times the CPU queue-submission only"
echo "      (create_buffer_init returns before the GPU copy completes),"
echo "      so the counter UNDERSTATES the true upload wall."
echo
echo "To check the live numbers against this baseline, either:"
echo "  headless (TOOL-245/D91) — the capture harness is its OWN repository"
echo "  (sibling 'aurora-perf-capture', depends on this repo, never the"
echo "  reverse; a browser-driver tree never enters this repo's package.json):"
echo "  1. (there)  pnpm install && pnpm build   # vite build of THIS repo"
echo "  2. (there)  pnpm capture                  # drives /perf.html?autorun=1,"
echo "                                            # writes captures/<stamp>.tsv"
echo "  3. compare the artifact against $BASELINE"
echo "or manually:"
echo "  1. pnpm perf:web            # builds the WASM and opens /perf"
echo "  2. click 'Run probes'       # the rows print in the page and its log"
echo "     (or open /perf.html?autorun=1: the page runs itself and exposes the"
echo "     rows on window.__auroraPerf — the seam the capture harness reads)"
echo "  3. compare against $BASELINE"
echo "Refresh the file from a run on THIS machine when the probe set"
echo "changes on purpose (numbers are machine-relative)."
exit 0
