### TOOL-334 -- Perf probe: frame-time under stride-hysteresis orbit at 8192^2 -- walk the camera across >2 stride bands and record per-frame retessellate cost, so the TessCache orbit-churn wall is measured before a user finds it (extends TOOL-244's probe set) ... done 2026-08-18

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Performance & scale seat of the 2026-08-16 General evaluation panel.

**The evidence.** TessCache's 384 MiB budget is ~2.3x the 168 MB charged live
set of a stride-8 8192^2 Site, sized for "the band it sits in plus its
neighbours" (crate/src/kernel/tess.rs:937-940). A camera path orbiting across
more than ~2 stride bands forces evict-and-retessellate churn; the baseline's
stride-8 tess rate (2.7 M tri/s, crate/examples/perf/baseline.tsv) makes each
rebuild frame-visible. The Performance seat ranked this the third wall in
order of biting — jank, not death — and the most PROBABLE of the three in
ordinary use, but it is currently unmeasured: no probe walks the camera across
bands.

**What done looks like.** The perf baseline (crate/examples/perf/baseline.rs,
baseline.tsv) gains a probe that walks a camera path across >2 stride-hysteresis
bands on an 8192^2 heightfield and records per-frame retessellate cost
(evictions, rebuild ms, triangles re-emitted), printed beside the existing
tess-stride rows. The numbers land in baseline.tsv so the wall's size is a
measurement, not an estimate.

**What it must not do.** Probe only — do not change the cache policy, the
budget, or the hysteresis bands in this row. Host-side probe, matching the
existing harness's conventions; no new dependencies.

**The extension it leaves room for (D12).** None — a measurement; the simpler
design wins.
