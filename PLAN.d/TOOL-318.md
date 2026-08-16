### TOOL-318 -- Enforce the summed multi-Site retained budget at terrain import: objects.rs warn-only seam becomes refusal-with-advice past the ceiling using estimate_windows_bytes's summed estimate; the TOOL-149 tile path can now accumulate N sub-ceiling tiles over-ceiling

Filed by the 2026-08-16 Innovation evaluation panel (the sequencing seat's N3;
the UNCONDITIONAL half of the chair's P3, split off: it is needed under
wasm32 today). Dep-free, wave 0. Waived-unorderable with TOOL-317
(.aurora/waivers): either order composes.

**The evidence.** TOOL-149 (multi-tile import) landed 2026-08-15. The seam
it anticipated exists but does not enforce: `estimate_windows_bytes`
(`crate/src/persist/import/dem.rs#fn estimate_windows_bytes`) sums the windows
of a multi-Site import, and
`crate-wasm/src/wasm_api/objects.rs#fn import_terrain_core` only WARNS past
the ceiling -- the backstop refusal beside it fires solely when NO
stride admits the import. So a post-TOOL-149 user can accumulate N sub-ceiling
tiles whose sum is over `RETAINED_IMPORT_CEILING_BYTES` (dem.rs:239, 3 GiB)
with no refusal anywhere -- the per-tile guard TOOL-213 built is honest per
tile and silent on the sum. The 8192^2 calibration: whole ~9.0 GB, "three
tab-walls over" (dem.rs:2132-2146); the undo ring clones a DISTINCT grid per
record (post-TOOL-242, history.rs:338), so over-ceiling retained terrain is
also an undo-ring countdown.

**What done looks like.** The warn-only seam at objects.rs:1086 becomes
refusal-with-advice: when `estimate_windows_bytes`'s summed estimate exceeds
the ceiling, the import refuses and the sentence names the sum, the ceiling,
and the advice (drop tiles, raise strides, or import fewer Sites), in the
shape of the existing refusal at objects.rs:1117. The enforcement reads the
SAME constant the per-tile guard reads (or TOOL-317's PlatformBudget if that
has landed -- either order composes; do not wait for it). Host-tested at the
pure layer: the summed-estimate verdict function is kernel arithmetic
(dem.rs), with tests asserting refuse/admit at the boundary values, per the
repo's mathematical-invariant test style. The D88 distinction is preserved:
the size-WARNING threshold (dem.rs:186) stays warn-only; this row changes
the CEILING path, not the warning path.

**What it must not do.** Do not make the ceiling platform-relative -- that is
TOOL-317's constructor set and TOOL-315's record; this row enforces the
ceiling as it exists today. Do not touch the per-tile stride guard
(TOOL-213, dem.rs:1751 `stride_under_retained_ceiling`) -- it stays the
first line; this row is the sum across tiles/Sites. Do not gate on detected
address space (the architect seat: the gate detects the wrong quantity --
RAM, not address space, is the binding constraint on client hardware).
Do not attempt the full-resolution county tier -- the kernel seat's
constraint: the u32 mesh-index format (tess.rs:326-336) bounds one mesh
before any byte budget, and county-scale stride-1 is a tiling problem
(TOOL-149's route), conditional on TOOL-315's trigger and never pre-filed.

**The extension it leaves room for (D12).** Named: the platform-derived
ceiling. When TOOL-315's dual-build column ever lands, this enforcement
reads the derived ceiling unchanged -- the refusal logic is the same, the
number comes from PlatformBudget. Also the conditional county-tier row
(conditional-branch filing: TOOL-315's claimer files it only if the record
lands dual, with deps TOOL-315, TOOL-317 and TOOL-149's index-headroom
gate per the kernel seat).
