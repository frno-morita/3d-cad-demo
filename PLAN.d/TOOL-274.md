### TOOL-274 -- curve_bounds reads Document::curve_is_stale beside curve_is_drawn: TOOL-272 landed the draw/pick/marquee half of the stale-contour treatment (hide outright), but the frame walk's filter in curve_bounds is document.rs-owned and still frames a stale contour into zoom-extents. One filter line plus the host test TOOL-272's draw.rs test module names the agreement for

Filed by solstice.20260815-144238-f13 on 2026-08-15 via `task.sh file` (TOOL-98),
as TOOL-272's recorded leftover: the brief named four walks and the row's
files column owned three of them — the fourth is the document's own.

**The evidence.** `TOOL-272` (this session) added the `curve_is_stale` check
to `draw_curves` (`crate/src/geometry/draw.rs`), `App::curve_at` and
`App::marquee_catch` (`crate-wasm/src/wasm_api/pointer.rs`) — hide outright,
the treatment the brief left to the row and this row recorded. The fourth
walk the brief names, `Document::curve_bounds`
(`crate/src/model/document.rs#fn curve_bounds`), still filters on
`curve_is_drawn` alone, so a stale contour — invisible on the other three
walks — still widens Zoom Extents: the exact "a contour the user cannot see
must not silently frame" the brief's consistency rule refuses. `document.rs`
was under a live claim when TOOL-272 landed (TOOL-203, sections
persistence), and the files column is the ownership contract, so the frame
walk's one-line filter is this row.

**What done looks like.** `curve_bounds` skips a curve for which
`self.curve_is_stale(id)` holds, beside the existing `curve_is_drawn` skip —
one predicate, every consumer, the seam TOOL-142 set and TOOL-272 followed.
The host test TOOL-272's draw.rs test module already names the agreement:
restore the full assertion in
`a_re_minted_contour_is_fresh_on_every_walks_predicate`'s shape — a parented
contour translated to where it decides the box frames before
`bump_heightfield_generation`, is absent after, and frames again after a
re-minting `set_curve_site` — moved into `document.rs`'s own test module
where the walk lives (the draw.rs pin was scoped to the predicate agreement
because the filter line was not this row's to land).

**What it must not do.** Do not widen: no sweep-on-read, no new field, no
change to the model's stamp or predicate (TOOL-196 owns those, landed). Do
not touch `draw.rs` or `pointer.rs` — TOOL-272's half is landed and green.
Deps are the four `document.rs` owners live at filing (TOOL-203, TOOL-206,
TOOL-216, TOOL-217) so this row cannot be scheduled against any of them.

**The extension it leaves room for (D12).** None named — the regenerate
command TOOL-272's brief already names is the follower this seam exists for,
and it needs no more from the frame walk than agreement. The simpler design
wins: one filter line.
