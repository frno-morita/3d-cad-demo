### TOOL-264 -- Contour label style settings: text height and decimal-places for draw_contour_label, as additive Document settings beside contour_index — the D12 extension TOOL-175's brief names; ContourLabel Height=/Decimals= options read them

Filed by bowshock.20260815-110537-0d2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The `TOOL-175` brief names this row in its D12 section: "A
label style setting (font, height, decimal places) and an 'index contour
every N' default are both additive options on the same producers — name where
the style record would live, build neither." The where is shipped:
[`Document::set_contour_index`](crate/src/model/document.rs#pub fn set_contour_index)
holds the contour view settings, and `draw_contour_label`
(`crate/src/geometry/draw.rs#pub fn draw_contour_label`) takes a `height`
parameter and formats no decimals yet — both hard-coded today (the label
producer reads a fixed height at the call site, and the elevation text is a
bare number). The style record is the additive sibling the brief pointed at.

**What done looks like.** Two additive `Document` settings beside
`contour_index` — a label text `height` (metres) and a `decimals` count —
with a setter in the same shape (`set_contour_label_style`), read by
`draw_contour_label` so the height is no longer a call-site constant and the
elevation is formatted to the setting's decimal places. The `ContourLabel`
command (TOOL-262, a dependency) gains `Height=` and `Decimals=` options
writing them, in the display unit for the height like every typed length and
as a bare count for the decimals — the same option-reading pattern
`TOOL-175`'s `Index=` uses. Host tests: a changed height changes the label's
stroke extent; a changed decimals changes the formatted text; both ride the
`Snapshot` like `contour_index` does.

**What it must do not.** Not a font face change: the stroke face is
deliberately minimal (digits and signs, an elevation is a number), and adding
a second face is a renderer-sized commitment the user has not ordered — the
"font" in the brief's list is named and *not* built, only the two scalar
settings. Not a persisted setting unless TOOL-263 has landed: this rides the
`Snapshot` exactly as `contour_index` does, and persistence is TOOL-263's
schema arm (a dependency path, not duplicated work here). Not a new producer:
`draw_contour_label` reads the settings; nothing else draws labels. The
overlap waivers are the shared-seam ones TOOL-262/263 already argue:
`commands.rs` registration, the `draw.rs` producer and `document.rs` settings
are shared files, and the sibling rows there are not honest prerequisites —
this row's real prerequisites are TOOL-175 (the producer) and TOOL-262 (the
command), both declared.

**The extension it leaves room for (D12).** A per-Site label style (a site
with two contour sets at different scales) is the same record keyed by the
Site the contours are parented to — additive, and named so the next agent
does not flatten it into a global. If a true font is ever wanted, it is a new
producer over the same settings record, not a change to these two scalars.
