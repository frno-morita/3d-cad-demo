### TOOL-296 -- aurora-service diff: element-level change report between two lineage-related saves (creates crate-service/src/diff.rs)

Filed by the 2026-08-16 Innovation evaluation pass (P5, corrected by the kernel
referee). Deps: TOOL-292 (kernel diff seam) + TOOL-295 (run) + TOOL-286 (report
envelope) + TOOL-287 (vocabulary).

**The evidence.** `aurora-service diff A B`: element-level added / removed /
geometry-changed / property-changed / level-moved between two saves of one
lineage, rendered in TOOL-286's report envelope. The SEMANTICS live in the
kernel (TOOL-292's `Document::diff` seam — this row is the thin driver over it,
plus the lineage policy): refuse forked inputs unless `--any` (the lineage
check reads `head.rs`'s DocumentId + parent RevisionHash chain). CORRECTED
KEYING (the chair's original ElementId+positional-bytes mechanism was REFUTED
with a counterexample: a delete+re-mint in the middle save shifts arena slots,
so an unchanged wall would report removed+added on a LINEAR lineage where
`--any` never fires): geometry comparison keys on body PersistentName via
TOOL-291's name-keyed canonical re-encode; property/level/placement changes
come from the DOC-side compare in TOOL-292 (the TOPO chunk holds geometry only,
`persist/doc.rs` module header layout). This is the child the CAS-sync roadmap entry names as missing
(PLAN.md:689-693) — a READ-ONLY diff needs no merge semantics, so it lands
before the second-writer product decision without violating that gate. Beats:
Speckle's object-hash diff (mesh-level, no B-rep identity), Revit's nothing;
deletes the consultant "overlay two PDFs and squint" workflow. This CREATES
`crate-service/src/diff.rs`.

**What done looks like.** `aurora-service diff A.aurora B.aurora` emits the
report JSON with per-element classifications; forked inputs refuse with a typed
error unless `--any`; tests include the deletion-shift pair (unchanged wall
reported unchanged) and one of each change class.

**What it must not do.** No merge, no three-way, no write-back — read-only
report. Do not re-derive document semantics in the service crate (TOOL-115's
drift warning): classification comes from TOOL-292, names from TOOL-291.

**The extension it leaves room for (D12).** Tolerance-based semantic geometry
compare is the named extension of TOOL-291; BCF issue export (interop seat's
missing-proposal candidate, unfilled) renders this row's classifications as
issues against deterministic IFC GlobalIds.
