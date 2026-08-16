### TOOL-317 -- PlatformBudget: pure-kernel budget type whose constructors (wasm32_default today; from_address_space the recorded extension) derive the DEM retained ceiling, SIZE_WARNING, TessCache DISPLAY_BYTE_BUDGET and undo-ring policy; consumes History::heightfield_bytes, never re-prices

Filed by the 2026-08-16 Innovation evaluation panel (P2; kernel seat's row 2,
architect seat's conditional acceptance). Dep-free by the sequencing seat's
correction: the seam does not need the decision; the decision (TOOL-315)
needs the seam -- its outcome lands in this type's constructor set. Wave 0.

**The evidence.** The 4 GiB assumption is scattered, un-owned, and incoherent
if edited piecemeal: `RETAINED_IMPORT_CEILING_BYTES` 3 GiB
(`crate/src/persist/import/dem.rs#const RETAINED_IMPORT_CEILING_BYTES`, "one tab-wall (~4 GB) minus the
document", `crate/src/persist/import/dem.rs#const RETAINED_IMPORT_CEILING_BYTES`), `SIZE_WARNING_THRESHOLD_BYTES` (`crate/src/persist/import/dem.rs#const SIZE_WARNING_THRESHOLD_BYTES`),
`TessCache::DISPLAY_BYTE_BUDGET` 384 MiB (`crate/src/kernel/tess.rs#const DISPLAY_BYTE_BUDGET`,
derived in prose from "wasm32's practical tab ceiling ~2-3.5 GB",
`crate/src/kernel/tess.rs#const DISPLAY_BYTE_BUDGET`), and the undo ring's `History::DEFAULT_CAPACITY = 64`
(`crate/src/command/history.rs#const DEFAULT_CAPACITY`) whose byte cost is platform-dependent
and already measured by `History::heightfield_bytes()` (`crate/src/command/history.rs#pub fn heightfield_bytes`).
Every consumer is already pure-kernel or value-crossing:
`crate/src/geometry/draw.rs#fn fit_stride` does budget arithmetic in the pure crate
(`DISPLAY_BYTE_BUDGET.saturating_sub(grid.elevation_bytes())`); the wasm_api
call sites (`crate-wasm/src/wasm_api/objects.rs#fn import_terrain_core`, `crate-wasm/src/wasm_api/commands.rs#fn place_import_terrain`) enforce a kernel-computed
verdict. The refusal sentence at `crate-wasm/src/wasm_api/objects.rs#fn import_terrain_core` cites numbers derived from
these constants -- if the constants drift apart, the sentence cites a
ceiling the code no longer enforces (the architect seat: "a dishonest
refusal is worse than none").

**What done looks like.** One pure-kernel type (home: a new
`crate/src/kernel/budget.rs` or beside tess.rs, claimer's read of
kernel/mod.rs) with: `wasm32_default()` as the sole inhabitant today;
derived reads for the retained-import ceiling, the size-warning threshold,
and the TessCache display budget; an undo-ring policy read that CONSUMES
`History::heightfield_bytes()` (never re-prices the ring -- TOOL-242's
measured model is the single source). The three named constants' call sites
rewire to the type with ZERO behavior change; host tests assert each derived
value equals the constant it replaced (the repo's mathematical-invariant
test style). No runtime detection, no web-sys, no cfg -- invariant 1: a
platform detected in the browser crosses as a VALUE at session construction,
and this type is that value.

**What it must not do.** CONSTANTS ONLY (the architect seat's condition):
no runtime detection branches, no from_address_space constructor YET -- that
is the recorded extension, and adding it before TOOL-315's record exists is
building the dual-build through the basement. Do not change any enforced
behavior (that is TOOL-318's row, waived-unorderable with this one: either
order composes -- 317 makes the constant platform-derived, 318's enforcement
logic is unchanged either way). Do not touch dem.rs's retained formula
terms (gridx3 + 72.V + 24.T prices f64 data, width-invariant) or
tess.rs's u32 index format (a recorded decision, `crate/src/kernel/tess.rs#fn vertex_headroom`). Do not
touch tess.rs's test module (`crate/src/kernel/tess.rs#mod tests`) or the
ChordBudget/sagitta apparatus: TOOL-307/309/314 own tess.rs's test-only
edits and depend on this row, so 317 keeps its own diff to the
`DISPLAY_BYTE_BUDGET` doc-and-constant region and its consumers (draw.rs,
pick.rs citations) -- a whole-file `cargo fmt` churning the test module is
the realistic collision, and the ordering is exactly what makes it cheap.

**The extension it leaves room for (D12).** Named: `from_address_space(bytes:
u64)` -- the constructor TOOL-315's dual-build column lands, selected at
session construction from a runtime memory64() probe. The type's value-set
IS the decision, so the future diff touches the constructor set only, never
dem.rs/tess.rs/history.rs again. Also the undo-depth-vs-retained-budget
derived policy under a larger address space (kernel seat's row 3).
