### TOOL-154 -- Reconcile the heightfield z convention to ABSOLUTE samples (IDEA-234): tess::grid_point, the volume fan and shell_origin treat samples as relative to origin.z while Surface::subs, the validator and TOOL-137 treat them as absolute -- a grid with origin.z != 0 validates and tessellates 2*origin.z apart. Gates every terrain-volume consumer ... done 2026-08-14

Filed by polaris.20260813-234030-0aa on 2026-08-13 via `task.sh file` (TOOL-98),
promoting IDEA-234 to a task row on the user's explicit order, with the
convention settled: **absolute**. Filed from a user-ordered Innovation
evaluation that flagged the split as a gating defect masquerading as an idea
row.

**The evidence.** IDEA-234 (filed by mirage.20260813-225752-adc, the TOOL-137
session): "`Surface::subs` treats samples as ABSOLUTE z (validator, picking);
`tess::grid_point`, the volume fan and `shell_origin` treat them as RELATIVE
to `origin.z` — a grid with `origin.z != 0` (any DEM tile at altitude)
validates 2*origin.z away from the surface that tessellates and measures."
The three readers disagree in the tree today: `carrier.rs:270–288` documents
samples as absolute ("`subs` returns `height` as the point's z and never adds
`origin.z`"); `ops/terrain.rs` documents the disagreement and follows
`subs`; `tess.rs` (`grid_point`, the volume fan, `shell_origin`)
reads them relative. Latent today because `persist/import/dem.rs`'s
`into_heightfield` builds with `origin.z = 0` — but the first consumer that
bakes a vertical datum into the grid origin (TOOL-138's datum resolution may)
trips it silently, and every terrain-volume consumer (TOOL-144's import
policy, TOOL-149's tiling, any cut/fill) prices or measures on top of it.
That is why this row is ordered behind the whole terrain chain that touches
`tess.rs` (TOOL-145/146) and ahead of nothing it does not need to be: claim it
as soon as its deps land, before anyone writes a volume against a heightfield.

**What done looks like.** One convention, stated once, enforced everywhere:
samples ARE absolute z. Concretely — (a) `tess::grid_point`, the volume fan
and `shell_origin` stop adding `origin.z` to samples (the sample's own value
is the z), matching `subs`, the validator's on-surface checks and
`ops/terrain.rs`; (b) a grid with `origin.z != 0` validates clean, tessellates
onto the same surface the validator checked, and `solid_volume` on a
heightfield-topped solid matches the terrain integral to `Tolerance` — the
mirage session's "will measure wrong" case, now asserted right; (c) the three
disagreeing comments (`carrier.rs`, `ops/terrain.rs`, `tess.rs`) are folded
into one statement at the type, with the two former dissenters pointing at
it — three comments and two conventions is how the drift re-enters through
documentation; (d) `try_transform_grid`'s re-anchoring math (carrier.rs, the
"elevations are absolute z values here" paragraph) still holds — it was
written against the absolute contract and is the row's regression net, not
its subject. Every existing heightfield test passes unchanged or is named in
the write-up with the reason it changed; IDEA-234 is marked settled.

**What it must not do.** Do not reconcile to relative-to-`origin.z` instead:
the user settled the direction (absolute is the contract the validator
measures and TOOL-137 builds against — flipping those is the larger,
wrong-direction change). Do not touch the model-origin offset (invariant 3):
that offset lives at the f32 boundary and is orthogonal — this row is about
what a *sample* means inside the kernel, in f64. Do not resample, re-quantize
or otherwise mutate stored DEM data on import or load: a grid already in a
document keeps its numbers; only their interpretation is unified. And do not
"fix" `subs` to match tess to balance the diff size — the validator is the
authority, by design and by the user's call.

**The extension it leaves room for (D12).** Named: cut/fill earthworks
quantities and any heightfield-hosted boolean (the pad workflow, a Phase 6b
candidate) — the first consumers that *measure* across this contract. They
are unbuildable until the convention is one thing; landing this row is what
makes them fileable. No API change is reserved beyond the unified contract
itself — the simpler design (one documented meaning) IS the room.
