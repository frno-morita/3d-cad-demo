### TOOL-266 -- A parametric box's recipe-held footprint curve draws a ghost outline under its own solid and offers a Delete that strands the recipe: the draw/pick/marquee walks draw every live curve, so the curve the recipe's profile resolves against (kept in the document by design, 7.2's codec round-trips it) appears as linework the user never drew. Decide and implement the rule that hides a recipe-held curve from the scene walks -- a predicate beside curve_is_drawn naming 'held by a recipe', so the draw, pick, marquee and Delete walks all agree, exactly as curve_is_drawn is the one predicate those walks share today

Filed by parhelion.20260815-110623-be9 on 2026-08-15 via `task.sh file` (TOOL-98).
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
