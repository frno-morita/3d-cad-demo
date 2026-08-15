### TOOL-272 -- Read Document::curve_is_stale in the draw/pick/marquee/frame curve walks: TOOL-196's stamp names stale contours in the model but no consumer reads it, so a re-imported Site's old contours still draw, pick and frame as if current ... done 2026-08-15

Filed by sundog.20260815-141720-4f7 on 2026-08-15 via `task.sh file` (TOOL-98),
as TOOL-196's recorded downstream: the model's half of the invalidation seam
landed there and deliberately switched no consumer.

**The evidence.** `TOOL-196` gave the document
`curve_is_stale(curve) -> bool` (`crate/src/model/document.rs`) and a
`ModelIssue::StaleContour` arm of `Document::validate` — but the four scene
walks still gate on `curve_is_drawn` alone
(`crate/src/geometry/draw.rs#fn draw_curves`' filter,
`crate-wasm/src/wasm_api/pointer.rs`'s pick and marquee filters, and
`Document::curve_bounds`'s frame walk). So a Site re-imported through
`replace_site_solid`/`replace_recipe` (both stamp the replacement) keeps its
OLD contours on screen, clickable and framing zoom-extents, while `validate`
already names them stale. The consumer half is this row, and it is ordered
after TOOL-266 because that row is mid-flight adding a *recipe-held* predicate
to the same walks in `draw.rs` — two predicate edits in one file want one
author at a time.

**What done looks like.** The walks apply `curve_is_stale` beside
`curve_is_drawn`, the way TOOL-142 landed visibility: one predicate, every
consumer, so a stale contour is unreachable exactly where its Site's new
terrain is drawn. The treatment decision (hide outright vs. draw dimmed with
a stale badge) is this row's to make and record — TOOL-196's model half is
treatment-neutral on purpose — but pick, marquee and `curve_bounds` must
agree with the draw walk whichever way it goes: a contour the user cannot
see must not be clickable, and a contour the user CAN see as stale must not
silently frame. Host tests in the repo's style: a parented contour drawn
before a `bump_heightfield_generation`, absent (or badged) after, on each
walk; a re-minted contour back to full treatment.

**What it must not do.** Never delete derived data implicitly — no sweep on
read; TOOL-196's brief records why (a stale contour is information the user
acts on; the explicit regenerate is a command-layer row, not this one). Do
not touch the model: the stamp, the predicate and the issue are landed and
owned by TOOL-196; this row reads them. Do not widen to a per-curve cache or
a new visibility field on `DrawnCurve` — the walks share predicates, not
state, which is the seam TOOL-142 set and TOOL-266 is already following.

**The extension it leaves room for (D12).** The explicit regenerate command
(re-run `place_contour` over the stale set) is the named follower: with the
walks reading staleness, a `Regenerate` verb has something visible to point
at. Not built here — a command is `commands.rs`, which this row does not own.
