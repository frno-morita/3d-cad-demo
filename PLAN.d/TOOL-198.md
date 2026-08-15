### TOOL-198 -- dem.rs: pin the +/-1e4 m model-domain refusal at the band edge for a 16 km window (8192 sq at 2 m postings): if the window's SW corner sits at the model-domain edge the far corner lands at ~2.6e4 m -- past D8's band, where the documented five-order margin under linear() narrows. Assert check_domain refuses (or documents acceptance) at exactly the band edge. 2026-08-14 math committee (numerics seat) ... done 2026-08-15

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
