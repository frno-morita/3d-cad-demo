### TOOL-91 — snapping has no broad phase, and F7a is what makes that bite … done 2026-08-11

Promoted from **IDEA-206** by the ideas pass of 2026-08-11
(`keogram2.20260811-185129-179`). It is the one product-side row on an
otherwise empty board, and the culling primitives it needs already exist and
are already pure.

**Evidence** (re-measured 2026-08-11 against the tree, read-only):

- `crate/src/snap.rs#pub fn snap<'c, C>` is, in full, two unguarded loops: one
  over every `ShellId` it is handed, one over every `(DrawnCurveId,
  &DrawnCurve)` in the iterator, each pushing candidates into a single `Vec`,
  then `self.best(&candidates, …)`. Nothing is culled and nothing is bounded.
- Its caller passes the whole document:
  `crate/src/command/acquire.rs#pub fn snap` calls it with
  `state.document.curves()`,
  and the shells are every shell of every solid in `solids`. This runs per
  pointer move while a tool is awaiting a point.
- The primitives are already there and already pure:
  `crate/src/pick.rs#pub struct Aabb` (whose `new` explicitly admits a
  zero-extent slab — "a footprint polyline" is the doc's own example),
  `crate/src/pick.rs#pub fn ray_aabb` returning an `AabbHit` with `t_enter`,
  and `bounds` on both `crate/src/model/curve.rs#impl Polyline` and
  `crate/src/model/curve.rs#impl DrawnCurve`. `snap.rs` uses none of them.
- 3.12 added the curve half. IDEA-88 (archived) named the solid half and was
  not acted on; the curve half scales worse, because F7a imports a DXF site
  plan as document curves — a traced survey is thousands of segments, and each
  one currently gets a full `Near` evaluation on every mouse move.

**What done looks like.**

1. A broad phase in `Snapper::snap` rejects candidates that cannot win before
   the per-candidate work happens, using `pick::Aabb` / `pick::ray_aabb` and
   the existing `bounds` — not a new spatial structure, and not a cached index
   (a cache needs an invalidation story `snap.rs` does not own; leave that to
   whoever finds the cull insufficient).
2. **The cull is conservative, and that is the test.** The chosen hit is
   *identical* with and without the broad phase, for every input — that is the
   invariant this row is judged on, and it is exactly the kind of property
   `pnpm test:core` is for: run the existing snap fixtures through both paths
   and assert equality of `SnapHit`, including kind and priority, not merely of
   position.
3. **The radius the cull uses is screen-space, and the brief will not let you
   forget it.** `best` ranks with `camera` and `viewport_height_px`; a snap is
   admissible when it is within a *pixel* threshold of the pointer, so a
   world-space AABB test must expand each box by the world distance that
   threshold subtends **at that box's depth**, and must be conservative in the
   perspective case. Deriving that bound is the substance of this row. A cull
   that uses a fixed world radius will silently drop far-away snaps that the
   current code finds, and the equality test in (2) is what catches it.
4. Degenerate inputs behave: an empty bounds (a single-point curve), a
   zero-extent slab, a ray whose origin is inside the box (`t_enter` is `0.0`
   by `AabbHit`'s documented contract), and a non-finite bound — `Aabb::new`
   returns `None` there, and `None` must mean "cannot cull", never "cull it".
5. Tolerance stays explicit (invariant 4): the cull takes the `&Tolerance`
   already threaded through `snap`, and adds no global and no default radius.
6. `pnpm test:core` and `pnpm lint:core` green.

**Must not.** No f32 anywhere in the cull (invariant 2 — `Aabb` is `DVec3` and
stays so). Do not change `SnapKind` priorities or `best`'s ranking; the ranking
is 3.x's design and this row is a filter in front of it, nothing more. Do not
widen `files`: if the cull genuinely needs a new method on `Polyline` or `Aabb`,
that is a follow-up row, and the interim is to compute the box locally in
`snap.rs`.

**Room left (D12).** Name the extension: a persistent broad-phase index (grid
or BVH) over document curves, which F7a-scale imports will eventually want.
Write today's code as a *predicate* — "can this curve contain a winning
candidate for this ray?" — kept behind one function, so replacing the linear
scan with an index is a change of caller and not a rewrite of `snap`. Do not
build the index now; leave the seam.

**How it landed (2026-08-11, `sundog.20260811-193350-9a0`).** All of it inside
`crate/src/snap.rs`, as a predicate and not a structure: `CaptureWindow`
(camera + viewport + `radius_px`, built once per `snap`) resolves the pixel
radius into metres **over a box** via the box's deepest corner and the camera's
own `pixels_per_metre_at` — no camera formula is re-derived here — and
`Capture::admits` grows the box by that radius and asks `pick::ray_aabb`.
Three levels, one camera call each: a shell (bounded over its vertices *and*
its edges' carriers, so a vertex only tolerance-close to its edge cannot be
culled), then its edges against the shell's own radius; a drawn curve, then its
segments against the curve's radius. Bare points — `End` from a vertex or a
corner — are deliberately **not** culled: the test costs what `best` already
pays to rank them.

Two things the next reader should not have to rediscover:

- **The radius bound is monotone in depth, which is what makes reuse sound**:
  a part's box is inside its object's, so the object's radius is at least the
  part's. That is the only reason one `pixels_per_metre_at` can serve a whole
  shell or a whole polyline.
- **Measured** (release, 41 pointer moves, a box shell plus 200 drawn curves of
  50 segments — 10 000 segments): 72.7 ms → 1.5 ms with the linework spread
  across the site (**~50x**), and 75.9 ms → 84.6 ms in the degenerate case
  where *every* segment is inside the capture region and nothing can be culled
  (**~11% worse**). The second number is what an index would fix and the cull
  cannot; the seam for it is unchanged.
- No `Tolerance` enters the cull (item 5 above), for `ray_aabb`'s own reason:
  the slab arithmetic has no comparison a tolerance would soften. The only
  fudge is `CAPTURE_SLACK`, four ulps, and its doc comment says which two
  roundings it reconciles.
