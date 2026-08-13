### F9c — Model carries terrain: `Site` element class and CRS vertical datum ... done 2026-08-13

**Evidence.** `crate/src/model/element.rs#pub enum ElementClass` — `ElementClass` is a closed,
IFC-aligned set (Wall…Generic) whose docs say "adding a variant later is
additive; that is why the exhaustive checks go through `ElementClass::ALL`".
Terrain is a *site* concern: IFC's own entity is `IfcSite` (already named in
the exporter's spatial-structure comment at `crate/src/persist/export/ifc.rs`), and
an imported ground surface is not a Wall/Slab/Proxy. Two things must land
together because one is meaningless without the other:

1. **A `Site` element class** so imported ground has an honest IFC mapping and
   a real home in the model.
2. **A vertical datum on the georeference** so the *z* of an imported surface
   means something. `MapConversion` (`crate/src/model/georef.rs#pub struct MapConversion`) carries the
   horizontal similarity and `orthogonal_height` but **no vertical CRS**: a
   Lantmäteriet DEM arrives on RH2000 (metres over the Swedish height datum),
   the document sits on its own sea-level convention, and without a recorded
   datum the import would silently offset every elevation by the datum
   difference (~tens of metres). That is the "site in the wrong country"
   failure the georef module's own docs (`crate/src/model/georef.rs#pub struct ProjectedCrs`) exist to prevent —
   in the *vertical*.

**Depends on.** `F9b` — the importer is the datum's first real consumer: it
surfaces a source vertical CRS from the DEM, and `ProjectedCrs` is the type
that must carry it. Nothing else in the crate needs the field yet, so landing
it before the importer would be building the extension before it is needed
(D12 forbids).

**What to build.**

- `ElementClass::Site` — the variant, its `ifc_type()` (`IfcSite`), its place
  in `ALL` and the exhaustive tests, and the `persist` codec mapping. Reuse
  the IFC codec's existing class round-trip machinery (TOO L-108's precedent:
  add the variant the id already reserves by name, migrate onto it). `Site`
  behaves like a physical, non-void element for `is_physical`/`can_host_openings`
  unless a recorded reason says otherwise — state the choice.
- `MapConversion` gains a vertical-datum field: a name/EPSG-like identifier
  (e.g. `"RH2000"`, `EPSG:5613`) recording the height system *projected
  space* z values live in. Additive to the struct per D12 (IFC4.3's own
  vertical-datum handling is the named extension this anticipates). Codec
  round-trip with a default/absent value for existing documents — old files
  must still read.
- The **datum-resolution rule** lives here and is stated precisely: given the
  document's georef datum and the DEM's source datum, either (a) the two are
  declared equal/compatible and z passes through, (b) a known offset applies,
  or (c) they disagree and the import *refuses loudly* rather than guess.
  Silent vertical shifts are the unacceptable outcome.

**Done looks like.** A document with a georef carries a vertical datum
end-to-end (struct → codec → IFC export still green), a `Site` element
round-trips and exports as `IfcSite`, the exhaustive `ElementClass` tests
still pin the closed set, and the datum-mismatch rule is unit-tested in all
three branches. Green `pnpm test:core`, `pnpm lint:core`.

**Must not.** Do not add the importer (F9b) or the chrome (F9d). Do not touch
`Surface` (F9a). The datum field is *metadata plus a resolution rule*, not a
reprojection engine — full vertical-datum transformation grids are a later,
separate concern if ever. Keep f64 and the purity split.

**Extension left room for (D12).** Full IFC4.3 vertical-datum transformation
(datum grids, epoch handling) and additional site subclasses — both additive
on the field and the variant.
