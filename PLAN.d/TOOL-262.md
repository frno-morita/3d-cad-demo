### TOOL-262 -- ContourLabel command: pick a contour polyline, mint its elevation as a stroke-text label beside it in plan — wires TOOL-175's draw_contour_label producer to a tool; reads the level off the chain via ContourChain::level, places at the picked point ... done 2026-08-15

Filed by bowshock.20260815-110537-0d2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `TOOL-175` shipped the label *producer* but not its trigger.
`draw_contour_label` (`crate/src/geometry/draw.rs#pub fn draw_contour_label`)
lays elevation text out as vector stroke segments in the overlay, reading the
level off a contour chain and placing it in plan. It is host-tested and green,
but **nothing calls it**: a label is minted "beside a picked contour polyline"
(the `TOOL-175` brief's words), and the pick lives behind the app's pointer
path and a registered command, neither of which `TOOL-175` owned. So today the
producer is reachable only from its own tests. The contour seam it reads is
named and shipped: `ContourChain::level`
(`crate/src/kernel/ops/contour.rs#pub fn level`) returns the chain's single
level, and the contour module header states that one chain == one level,
readable off any corner.

**What done looks like.** A `ContourLabel` tool in a new
`crate/src/command/tools/contour_label.rs`, registered like its siblings:
`CommandSpec::new("ContourLabel")`, added to the `pub mod` / `pub use` block
in `tools/mod.rs`, and `runner.register::<ContourLabel>(&mut registry)` beside
`Drape` in `command_registry` (`crate-wasm/src/wasm_api/commands.rs`). The run:
`target_curve`-style resolution of the picked contour (the selected curve, or
the one under the click — `pointer.rs`'s `curve_at`), the level read off the
chain via `ContourChain::level` (no re-marching the grid — the seam, not a
second extraction), the elevation formatted in the display unit like
`format_length` already does, and `draw_contour_label` called at the picked
anchor so the text lands beside the contour in plan. Host tests: a picked
contour at a known level produces label strokes at that anchor; the level is
read off the chain (the seam), not recomputed; a non-contour curve (no single
level) is refused with a sentence, not silently labelled.

**What it must not do.** Not a re-extraction: the label reads
`ContourChain::level`, never re-walks the heightfield — the whole point of the
seam. Not a new curve type: the label is overlay text via the existing
`draw_contour_label`, not a `DrawnCurve::Text` variant (the enum's
irrefutable-match guard exists to stop exactly that) and not a document
object — it is drawn annotation, minted fresh, not a saved entity. Not a
DOM/SVG overlay: invariant 6 keeps per-frame text off the JS/WASM boundary;
the strokes are vector segments in the same `LineList` overlay as the
contours. No font beyond the digits/signs the face already carries (an
elevation is a number). The overlap waivers this row carries are for the
shared registration files (`commands.rs`, `command/tools/`): the commands
registered beside it are independent, not prerequisites — order against them
is a registration-seam artefact, not a real dependency (the same seam
`TOOL-153` and `TOOL-214` landed through).

**The extension it leaves room for (D12).** A label *style* setting — font,
text height, decimal places — and an "index contour every N" default are both
additive options on the same producers; `TOOL-175` already names where the
style record would live (`Document::set_contour_index`'s sibling), and builds
neither. If the label producer ever wants the *nearest* contour rather than a
picked one, that is a pick producer over the same chains, not a change to the
seam — named here so the next agent does not re-derive it.
