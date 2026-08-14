# perf-heightfield baseline — TOOL-145 display stride, 2026-08-14

Full `cargo run --release --example perf-heightfield` table, captured by
zodiacal.20260814-090028-808 on the TOOL-145 land (commit 60c715f, primary
checkout, 12-core x86_64 Linux, 15 GB RAM). 21 probe rows: the pre-existing
`subs`/`normal`/`project`/`tess` rows plus the six new `tess-stride` rows
(k=1, 8, 64 per scale) that TOOL-145 added.

**The numbers the terrain chain reads from this file:**

- **TOOL-146 (camera-driven LOD)** — the error-bound column per stride. At
  8192² the `sin·cos` synthetic surface coarsens to **0.001 m at k=8** and
  **0.068 m at k=64**; at 2048², 0.017 m and 1.050 m. The hysteresis deadband
  the camera rule needs is the stride whose bound crosses the screen-pixel
  threshold — this file is where those bounds are printed, and where a real
  Stockholm tile's own run would be compared. Note the surface is smooth
  analytic terrain; a real DEM with measurement noise will bound higher —
  re-run the probe against imported terrain before pinning the band.
- **TOOL-147 (indexed terrain mesh)** — the heap column. Exact 8192² mesh is
  **2560 MB** held (flat-shaded, unshared vertices: 32 B × ~80 M verts), plus
  the 512 MB grid. k=8 drops the mesh to 544 MB, k=64 to 512.5 MB. The MB
  column is grid + vertices only — indices (~6.4 GB at 8192² k=1) are on top.
- **Kernel tessellation throughput** is flat at **~4.0 Mtri/s** across every
  scale and every stride — the strided mesh is proportionally cheaper to
  build, so the wall the chain attacks is triangle count and upload, not
  meshing time (k=8 at 8192² builds in 2.6 s against the exact mesh's 33 s).
- **Query probes** at 8192²: `subs` 214 ns, `normal` 228 ns, `project` 305 ns
  (~3.3–4.7 Mpoint/s each).

Regenerate with `cargo run --release --example perf-heightfield`; the
scales (512²/2048²/8192²) and the stride set (1/8/64) live in
`crate/examples/perf/heightfield.rs#pub fn probes`.
