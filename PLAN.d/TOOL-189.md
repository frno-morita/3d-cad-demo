### TOOL-189 -- terrain.rs chord_deviation: sample the exact quadratic vertex per span, not the midpoint. Chord-minus-bilinear on one span is exactly quadratic in the chord parameter, so three samples determine it; the midpoint sample under-reads the true vertex by a measured 1.25-1.33x (exhaustive over admissible sample triples; committee-corrected constants 2x/4x/9-8 were all family-dependent over/underestimates), so a chord whose true deviation is in (join, ~1.3*join] false-passes the terrain builder's on-surface gate. Evaluate the vertex t* in closed form from the three samples already computed, clamp into the span, evaluate when interior. Fixture: an asymmetric span whose true vertex is 1.3e-5 while the midpoint reads 9.75e-6 (must refuse; today accepts). 2026-08-14 math committee (numerics seat)

Filed by parhelion.20260814-175830-542 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

**What done looks like.** The observable condition, not a vibe.

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.
