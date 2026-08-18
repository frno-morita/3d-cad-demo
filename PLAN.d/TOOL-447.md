### TOOL-447 -- Replay determinism contract (creates crate/tests/replay_determinism.rs): same document plus command stream yields byte-identical topology and mesh host vs wasm; inventory transcendental sites (arc.rs cos/sin/atan2 -- libm last-ULP divergence breaks cross-target byte-diff), pin software impls there, record/replay byte-diff fixture in CI ... done 2026-08-18 (`zenith.20260818-080507-e15`)

Filed by svalbard.20260818-060709-493 on 2026-08-18 via `task.sh file` (TOOL-98).
Sections filled by the claimer from the measured inventory, 2026-08-18.

**The evidence.** IEEE 754 requires exact rounding of `+ − × ÷ sqrt` and of
decimal parsing, and of nothing transcendental: `f64::sin/cos/atan2` reach
whichever libm the target links (glibc host, compiled libm in wasm), which
legitimately differ in the last ULP — so identical command streams produce
divergent coordinate BITS across targets wherever an angle passes libm. The
kernel-wide inventory (rg over `crate/src`, 2026-08-18): the byte-bearing
sites were `crate/src/kernel/geom/arc.rs#fn wrapped_angle_of` (atan2, hypot)
and the three trait evaluators (`subs`/`der`/`der2`, sin+cos) — every arc
coordinate and every tess sample of an arc flows through them, and
production `tess.rs` carries NO direct trig (its six hits are test code;
curvature probes route through `der2`). Byte-bearing sites OUTSIDE this
row's file, left routed through libm and named for follow-up:
`crate/src/command/tools/circle.rs#fn ring` (atan2 + sin/cos mint vertex
coordinates), the rotate tool's `crate/src/command/tools/transform.rs#fn apply`
(`DAffine3::from_axis_angle` — the trig is inside glam), and
`crate/src/model/georef.rs#fn with_rotation` (construction-time sin/cos
become the stored abscissa/ordinate pair). Verdict-only sites (no bytes,
margins far above last-ULP): the `crate/src/kernel/geom/contain.rs` winding
sums (the band pass keeps totals near 0/±2π),
`crate/src/kernel/topo/validate.rs#fn triangle_solid_angle` (±4π vs 0), and
`crate/src/model/element.rs#fn srgb_to_linear` (colour is STORED as sRGB
bytes; the powf is display-side). Also measured: `persist` reserves the arc
carrier both ways (`SaveError::ReservedCurve`,
`crate/src/persist/topo.rs#fn put_curve`), so no arc coordinate can reach
`.aurora` bytes today — the codec arm is missing from the arc-unreserving
chain.

**What done looks like.** Landed. `crate/src/kernel/geom/arc.rs#fn subs`,
`der`, `der2` and `wrapped_angle_of` route through
`crate/src/kernel/geom/arc.rs`'s `pinned` module — `sin_cos` (three-term
Cody–Waite over the fdlibm kernels, ≤2 ulp for |t| ≤ 1e6), `atan2`
(half-angle reduction ×3 + Taylor to w¹³, remainder provably < 1 ulp by the
alternating-series bound, full IEEE special ladder), `hypot` (scaled, IEEE
ladder) — all built from the five exactly-rounded operations only, so their
output bits are target-invariant; the evaluation order is documented as
part of the contract. `crate/tests/replay_determinism.rs` is the fixture:
one full build (extrude, piercing subtract, the transform.rs quarter-arc
segment, a rotation whose matrix is built from `pinned::sin_cos` components
rather than glam trig) run twice from nothing must yield byte-identical
`.aurora` output and byte-identical mesh bytes; plus golden-BIT pins on the
pinned kernels (recorded once, reproducible on every conforming target —
the cross-target anchor a future wasm runner asserts unchanged). Accuracy
and routing are unit-pinned in arc.rs's tests (libm agreement ≤1e-15/2e-15,
circle identity, bit-exact evaluator routing).

**What it must not do.** No libm fallback anywhere in `pinned` (a fallback
reintroduces the divergence exactly where it matters); no reassociation of
the pinned expressions (bit contract); no new Cargo dependency (rule 2 —
the kernels are hand-built for that reason). Do not route `circle.rs`,
`transform.rs` or `georef.rs` here — files this row does not own; their
rows carry the routing. The fixture must not decode-validate the arc
segment or encode it (`ReservedCurve` refuses; the mesh half carries the
arc bytes until the codec arm lands). `WriterVersion::CURRENT` in the head
is per-build constant — fine for replay equality, not a cross-build claim.

**The extension it leaves room for (D12).** Three named consumers: (1) the
follow-up routing rows point command-layer byte-bearing trig at
`arc::pinned` (pub for exactly that reason); (2) a wasm test runner, when
CI grows one, asserts the same golden bits with no new fixture — the
constants are the contract; (3) the persist arc arm joins the
arc-unreserving chain (TOOL-478's ladder) so arc coordinates reach
`.aurora` bytes under the same pinned guarantee.
