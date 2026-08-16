### TOOL-244 -- perf-baseline: refresh baseline.tsv to the current probe set (the six tess-stride rows TOOL-145 added are absent, so --check exits 2 'no baseline record' on a clean tree TODAY) -- re-record on a quiet machine AFTER TOOL-189 lands (a false-passing chord_deviation gate rubber-stamps the very regressions the refresh exists to catch) and with TOOL-238's hardware-mismatch warning in place; advisory-only posture unchanged (baseline.rs:44-52: a busy machine makes a hard gate a liar) ... done 2026-08-16

Filed by kimik3.20260815-051246-2c2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The 2026-08-15 Performance evaluation panel (chair's D4,
confirmed independently by the Measurement seat on the recorded hardware).
`cargo run --release --example perf-baseline -- --check` fails on a clean
tree today, exit 2, `no baseline record for heightfield/tess-stride/512x512,
k=1` — TOOL-145 (60c715f) added the six `tess-stride` probe rows and
baseline.tsv's last refresh (TOOL-133 47cd674 / TOOL-176 fee4f6b) predates
them. `diff()`'s own design (baseline.rs:226-229: a row with no record is
an error) means **every added probe silently breaks the file until someone
refreshes it** — so the check being red is not a regression, it is an
unrefreshed baseline, and it will recur on every new probe until this row
and TOOL-239's cadence exist.

**What done looks like.** baseline.tsv re-recorded on a quiet machine so
`perf:core:check` exits 0 on a clean tree, with the six tess-stride rows
present. Two orderings, both deliberate: **after TOOL-189** (a false-passing
chord_deviation gate rubber-stamps the very tess regressions this refresh
exists to catch — land the correctness fix first, all four panel seats
agreed) and **with TOOL-238's hardware-stamp check in place** (so the
re-recorded file's machine is on record and a foreign-machine comparison
warns instead of crying wolf). The refresh machine is named in the commit
message.

**What it must not do.** Advisory-only posture unchanged — baseline.rs:44-52
is explicit that a busy machine makes a hard gate a liar; this row refreshes
the file, it does not change the band or wire any gate (TOOL-239 owns the
CI wiring, `task.sh done` stays perf-free per that row's evidence). Do not
refresh on a loaded machine or a different machine than the one the file
will be checked against without TOOL-238's warning in place. Ordered after
TOOL-207 so the 8192² rows are scale-gated before they are re-recorded (the
refresh must not itself OOM on a 16 GB machine).

**The extension it leaves room for (D12).** TOOL-239's CI advisory job is
the consumer — a green baseline on the pinned runner is what that job
diffs against. TOOL-240's upload probe adds a browser-side row later; its
print format is designed to append without reshaping this file.
