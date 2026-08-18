### TOOL-513 -- Refresh the stride/orbit-* baseline rows on the 384-MiB-budget machine (the M4 Pro the file is stamped with): TOOL-334's 8 rows are placeholders measured on a 16 GB Linux box (AMD Custom CPU 1772), so the stamped-hardware check warns and the numbers are not the budget machine's own -- re-record just those rows (PERF_HEIGHTFIELD_ONLY_ORBIT=1 keeps it minutes) and drop the placeholder comment

Filed by fimbulvet.20260818-134054-45b on 2026-08-18 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-334 (done 2026-08-18) shipped 8 `stride/orbit-*` rows in
`crate/examples/perf/baseline.tsv`, but measured them on a 16 GB Linux box (AMD
Custom CPU 1772) — the file's `# hardware:` stamp is the M4 Pro, so
`perf-baseline --check`'s TOOL-238 stamped-hardware comparison warns on every
run, and the numbers are not the machine the 384 MiB budget was sized against.
The rows carry a placeholder comment saying exactly this (baseline.tsv, the
comment block above the `stride/orbit-choice` row).

**What done looks like.** The 8 `stride/orbit-*` rows' `span_ns` (and the churn
rows' `rate_count`) are re-recorded on the M4 Pro the file is stamped with, via
`PERF_HEIGHTFIELD_ONLY_ORBIT=1 cargo run --release --example perf-baseline --
--write-baseline` (the hatch keeps it to minutes, not the full table) — or the
rows hand-edited from an `ONLY_ORBIT` run's printed table. The placeholder
comment block is dropped; the per-row thresholds (settle 2.00, churn 5.00)
stay. `--check` then runs with no hardware-mismatch warning on those rows.

**What it must not do.** Re-record the whole table (the other 45 rows are the
M4 Pro's own and must not move). No probe changes — TOOL-334's script, tile and
assertions are done; this is a measurement refresh only. If the M4 Pro cannot
hold the 3072² tile's working set, say so in the row rather than shrinking the
tile (the tile size is the probe's premise).

**The extension it leaves room for (D12).** None — a re-measurement; the
simpler design wins.
