### TOOL-302 -- 2D annotation, single-channel slice: text labels naming stored sections on plan DXF output (paper-independent; the sheet row's content precondition)

Filed by panel on 2026-08-16 via `task.sh file` (TOOL-98), on the user’s
decision to hold the first sheet/viewport row: annotation, not paper
frames, is the drafting tier's bottleneck.

**The evidence.** `persist/export/plan.rs` already emits a flat,
layer-tagged plan drawing — levels as layers, element footprints as
polylines, and stored section cuts wired in as its documented third
source (TOOL-152's `Document::sections`, pre-transformed flat at z=0,
which TOOL-288's brief calls "a lucky alignment" for R2000 DXF).
`aurora-service convert` emits this as DXF. So an architect can produce
model -> section planes -> layer-tagged 2D DXF today — but a plan with no
annotation is not a deliverable an architect can issue, and the sheet row
the drafting tier wants has no content story until annotation exists.
The section name is data plan.rs already carries at the cut-source call
site (the `&str` naming the stored section/CPlane); nothing new needs to
be computed, only emitted.

**What done looks like.** Plan DXF output carries MTEXT entities naming
the stored section each section-cut group came from, positioned adjacent
to the cut's linework in model/plan space (the same flat z=0 frame the
linework already uses); a host test asserts the emitted DXF text for a
document with a named section contains that name in an MTEXT group, and
`aurora-service convert` output shows it. The row delivers ONE channel
(section labels) — the shape is the seam, not the vocabulary.

**What it must not do.** No paper space, no layout frames, no scale
semantics, no title blocks — paper placement belongs to the future sheet
row per TOOL-288's frame decision, and this row's brief exists partly so
that row's claimer does not design in flight. No dimensions, no general
text tool, no leader lines — a single channel. Do not touch the IFC arm
or quantities naming (TOOL-287's table is the vocabulary authority for
classes). Do not pre-empt D25's name resolver: labels are emitted from
the section's stored name as-is, and the brief records that annotation
and parametric hosting will one day share that resolver — building the
resolver is not this row.

**The extension it leaves room for (D12).** The extension IS the point:
the first sheet/viewport row (deliberately unfiled until this content
exists) positions exactly this linework+labels on paper per TOOL-288's
frame decision; dimensions and further annotation channels follow the
same single-channel shape. Named so the next agent does not re-derive
why the sheet row is not on the board.
