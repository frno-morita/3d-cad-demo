### TOOL-336 -- snap.rs:553 doc: SnapCandidate::point's 'derived from it later, with the constraints in, by Acquired' names a landed hop -- re-point the citation at command::acquire::project_onto_hit (acquire.rs:600) so the seam contract reads as the implemented rule, not a forward reference (doc-only, one comment) ... done 2026-08-18

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Kernel & invariants seat of the 2026-08-16 General evaluation panel;
the entire truthful residue of the evaluation's withdrawn P3.

**The evidence.** crate/src/snap.rs:553 documents the display-point contract
("derived from it later, with the constraints in, by Acquired" — a forward
reference written before the acquisition hop existed). The hop landed with
TOOL-141: `project_onto_hit` (crate/src/command/acquire.rs:600-619) re-evaluates
the live surface at the constrained footprint through
`snap::surface_display_point`, and acquire.rs:443-467 re-seats Surface hits
after constraint shaping. The seam contract should read as the implemented rule
with a citation to the code that discharges it, not as a promise about the
future.

**What done looks like.** One comment at snap.rs:553 re-pointed at
`command::acquire::project_onto_hit` (acquire.rs:600), wording adjusted from
future to present tense. No code change; no behaviour change.

**What it must not do.** Doc-only. Do not touch the acquisition loop, the
snap kinds, or any test. Do not expand into a comment rewrite beyond the one
citation.

**The extension it leaves room for (D12).** None — a one-comment citation fix;
the simpler design wins.
