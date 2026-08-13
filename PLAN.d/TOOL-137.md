### TOOL-137 -- Terrain solid builder in the kernel: given a Heightfield and a boundary ring, build the validated watertight solid (top face + walls + bottom, pcurves recorded) -- today only test fixtures construct Surface::Heightfield shells; F9d's import path needs this in pure crate code, not in the wasm boundary ... done 2026-08-13

Filed by kimik3 on 2026-08-13 via `task.sh file` (TOOL-98), from a
user-ordered evaluation pass whose full findings are the session's report.

**The evidence.** No production code builds a heightfield-topped solid: every
`Surface::Heightfield` construction outside machinery is in tests (the
`Surface::Heightfield(grid)` literals in the `crate/src/kernel/topo/validate.rs`,
`crate/src/kernel/tess.rs` and `crate/src/kernel/topo/topology.rs` test
modules). F9d must hand-build the shell --
top face (heightfield + pcurve ring), vertical walls, bottom face -- with the
validator's pcurve contract satisfied: pcurves are mandatory on heightfield
faces (`crate/src/kernel/topo/validate.rs#Defect::MissingPCurve`), and winding
is checked exactly through the pcurve ring's shoelace sign (the winding and
containment legs in `crate/src/kernel/topo/validate.rs` that read the recorded
ring).
F9d's row lists only `wasm_api/objects.rs` + `wasm_api/commands.rs`; a pure
builder belongs in `crate/`, so without this row the builder gets squeezed
into the wasm boundary -- an invariant-1 violation.

**What done looks like.** A pure-crate function (suggested home:
`crate/src/kernel/ops/`) that takes a `Heightfield`
(`crate/src/kernel/topo/carrier.rs#pub struct Heightfield`) plus a closed planar boundary ring
and a `&Tolerance`, and returns a validated `Solid` (or a typed refusal):
top face with recorded pcurves, vertical perimeter walls, planar bottom face
at a stated base elevation. `validate_solid` passes on the result; the
boundary ring used for the top face is the one TOOL-129's tessellation clips
against, so the rendered edge is the loop's own edge with no skirt. Tests
assert the invariants, in this repo's style: volume via the divergence
theorem against a hand-computed case, watertightness, outward normals.

**What it must not do.** Not the wasm boundary (`crate-wasm/`) -- invariant 1
makes that a compile error anyway, but the test is that `cargo test` covers
every line of the builder on the host. It does not decide provenance (that is
TOOL-136): the builder returns a `Solid`; what element kind wraps it is
F9d's call under TOOL-136's decision. It does not tessellate -- TOOL-129
already does that. f64 throughout (invariant 2); `&Tolerance` explicit
(invariant 4).

**The extension it leaves room for (D12).** A base-elevation parameter (or a
"no bottom face" option for a pure surface import) leaves room for the
building-pad workflow without a signature break -- but write the code for
today's closed solid; do not build the pad workflow here.
