### TOOL-286 -- service report: schema version, integer milliunits, quantities + findings + lineage JSON

Filed by the 2026-08-16 Innovation evaluation pass (P4 in the chair's brief;
unanimous panel pick as first or second filing).

**The evidence.** `crate-service/src/report.rs` (TOOL-115, 555 lines) already
holds the `Report{Outcome,Summary,Finding}` envelope with `to_json` — this row
EXTENDS it, it does not build it. Two defects the panel named: (1) the envelope
has no schema version, yet it is about to become a frozen compatibility surface
scripts diff against; (2) `crate-service/src/json.rs` bans floats in reports
("No floats, on purpose") and quantities ARE floats — so quantities must be
emitted as integer milliunits with the unit named per quantity (matches IFC's
"unset unit means project units" posture, `crate/src/persist/export/ifc.rs#fn quantity`). Content:
`document_quantities` grouped by class×level plus per-element
`element_quantities` (the engine exists, `crate/src/model/quantities.rs`),
validator findings, head lineage (`persist/head.rs`: DocumentId, revision,
parent RevisionHash), and the georef.

**What done looks like.** `aurora-service report` (or the extended existing
verb) emits JSON carrying `"schema": 1` in the envelope; quantities as integer
milliunits with named units, zero floats; findings in the existing
`Outcome`/`FindingKind` vocabulary; lineage fields from the head. Host tests
pin the envelope shape and the milliunit encoding.

**What it must not do.** Do not touch `validate.rs` — the findings path is
untouched (sequencing referee, verified). Do not break `json.rs`'s no-floats
rule with a stated exception — milliunits ARE the stated exception. Quantity
NAMES come from TOOL-287's per-class table, not from new names invented here.

**The extension it leaves room for (D12).** The versioned envelope is the
diff (TOOL-296) and BCF-report payloads' rendering half — both are filed and
depend on this row's shape. `schema: 1` exists precisely so their additions
are `schema: 2` rather than a breaking change.
