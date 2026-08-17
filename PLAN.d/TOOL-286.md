### TOOL-286 -- service report: schema version, integer milliunits, quantities + findings + lineage JSON … done 2026-08-17 (`streamer.20260817-192735-769`)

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

**What shipped (`streamer.20260817-192735-769`, 2026-08-17).** All of it inside
the row's two files, which decided three things worth recording:

- **`Report::with_document(&DocumentFile)` is the seam**, not a change to
  `Report::checked`. The row must not touch `validate.rs` (above), so the three
  new blocks — `Lineage`, `Georeference`, `Quantities` — are filled by one
  public call a driver makes on the report it already has:
  `validate(&request).with_document(&file)`. That is also the right split on its
  own merits: a summary is counts a decode has in hand, and this walks every
  element and measures its solid, so a caller asking "is this sound?" does not
  pay for a takeoff. **The verb is therefore unwired**: nothing in-crate calls
  it yet, because `validate.rs`, `request.rs` and the bin all sit outside this
  row. TOOL-417 is that wiring (opt-in on the request); TOOL-296 owns
  `lib.rs`/`bin` and is where the CLI flag and the `pub use` of the new types
  land.
- **Group sums keep the engine's field words, element rows keep the standard's.**
  A `Qto_*` name is per class (a wall's plan area is `NetFootprintArea`, a slab's
  is `NetArea`), so naming a `(class, level)` *sum* with one would have needed a
  second copy of TOOL-287's table here — exactly what the row forbids. Group
  rows therefore carry `volume`/`footprintArea`/`wallNetArea`, the same three
  words the boundary's `QuantityRow` already uses
  (`crate-wasm/src/wasm_api/objects.rs#fn quantity_rows`), and per-element rows
  carry the engine's `named` arm verbatim. A class the standard names no base
  set for (`Space`, `Site`) contributes no element row — the empty arm is that
  fact, and the IFC exporter reads the same signal — while its measurements
  still appear in the group sums.
- **The georeference reports where, not how.** CRS, EPSG code, vertical datum
  and the origin in millimetres; the rotation and the scale factor are
  deliberately absent, because at a thousandth of a unit a grid scale factor
  (0.999600) does not survive the encoding, and a transform restated
  approximately is the lossier second answer `quantities.rs` argues against for
  stored quantities. Both are additive keys at `schema` 1 under a scale that
  carries them.

`MeasureUnit::of` reads the kernel's own `PropertyValue::dimension` rather than
matching the variants, so a dimensioned variant the kernel gains needs no edit
here. `json::milliunits` refuses a non-finite or out-of-range value instead of
saturating, and `json::tests::float_free` — a reader that shares no code with the
writer, beside `well_formed` — pins that no floating-point number reaches the
body of a report carrying real measured quantities. 2224 tests pass.
