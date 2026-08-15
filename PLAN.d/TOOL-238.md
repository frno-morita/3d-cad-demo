### TOOL-238 -- perf-baseline: compare the stamped hardware against the running machine at --check time and loudly warn (or refuse) on mismatch -- the header stamps hardware (`crate/examples/perf/baseline_driver.rs#fn hardware`: 'only meaningful against the machine that measured it') and never READS it; a foreign-machine comparison fires on hardware, not code (measured 2026-08-15: an unattributed ~4 Mtri/s sidecar vs 5.1 fresh would have cried wolf at ratio 0.78); the cheapest change that makes the 30% band honest again ... done 2026-08-15

Filed by kimik3.20260815-051246-2c2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The 2026-08-15 Performance evaluation panel (Measurement
& gates seat). `crate/examples/perf/baseline_driver.rs#fn hardware` stamps
the hardware in the baseline header and states the file "is only meaningful
against the machine that measured it" — and **never reads it back**. The
30% band (baseline.rs:44-52) exists to absorb *intra*-machine load noise; it
does not absorb *inter*-machine drift. Measured 2026-08-15 on an Apple M4
Pro (byte-identical to baseline.tsv's header): recorded 5.5 Mtri/s → fresh
5.15 Mtri/s on identical silicon, ratio 0.935, inside the band. But an
unattributed ~4 Mtri/s sidecar (IDEA-240, from a different 16 GB machine)
against 5.1 fresh gives ratio 0.78 — outside the band, a wolf-cry about the
*code* when the cause is the *machine*. The chair made exactly that
misjudgement before the Measurement seat recomputed it.

**What done looks like.** At `--check` time the driver compares the stamped
hardware string against the running machine and, on mismatch, prints a loud
"baseline was measured on a different machine — refresh or expect drift"
line (or refuses, per the implementer's read of how loud is honest). A
same-machine run prints nothing new. A host test or selftest leg exercises
both arms (matching / mismatching stamp) without needing two machines (the
stamp is a string — inject it).

**What it must not do.** Not a per-machine sidecar (`baseline.<host>.tsv`) —
considered and rejected by the panel: the checked-in file's whole value is a
*stable* reference, and a sidecar every agent rewrites is the drift file
IDEA-240 accidentally created. Not ratio-based self-normalising probes from
the existing set — the only same-algorithm pair (tess vs tess-stride k=1)
is a self-test, not a normaliser; if self-normalisation is wanted it is
designed as *new* probes, a separate row. Ordered after TOOL-207 (same
baseline_driver.rs): the scale gate lands first so the hardware check does
not have to reason about skipped rows.

**The extension it leaves room for (D12).** TOOL-239's CI advisory job is
the consumer: on the pinned runner the stamp is approximately constant, so
the mismatch warning is precisely what makes a CI-recorded red mean "code",
not "runner changed". The stamp comparison is the seam that CI job cites.
