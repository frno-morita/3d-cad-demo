### TOOL-335 -- Perf probe: selection-churn and large-model export frame cost -- the two unmeasured candidates in the perf baseline; cheap to add while the probe harness is open, and either retires the worry or files the real row

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Performance & scale seat of the 2026-08-16 General evaluation panel.

**The evidence.** The perf baseline (TOOL-244, complete) carries no probe for
frame-time under selection churn (repeated select/deselect over many objects,
which re-runs the selection-resolution producers each frame) or for large-model
export (DXF/IFC of a big document, which serialises the whole model on the
interaction path). The Performance seat found no measured complaint for either —
they are candidate walls with no number. Measuring them while the probe harness
is open either retires the worry or produces the evidence for a real row.

**What done looks like.** The probe harness gains: (1) a selection-churn probe
— N objects, repeated select/deselect cycles, per-frame cost of the selection
path; (2) an export probe — a large synthetic document through the DXF and IFC
export paths, wall-clock and allocation cost. Numbers recorded in
baseline.tsv / baseline_web.tsv per the harness's existing conventions.

**What it must not do.** Probe only — no optimisation in this row. Follow the
existing harness's shape; no new dependencies, no JS test runner (repo
convention).

**The extension it leaves room for (D12).** None — a measurement; the simpler
design wins.
