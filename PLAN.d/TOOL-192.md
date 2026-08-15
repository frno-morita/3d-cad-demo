### TOOL-192 -- tess.rs: state in heightfield_stride_error_bound's doc that the bound is EXACT (fine-vs-strided deviation per cell is bilinear-minus-bilinear, extrema at the cell corners -- exactly the samples evaluated), not a conservative estimate; and state the consumer contract for TOOL-146's camera rule: the vertical bound must be amplified by cot(graze angle) for silhouettes -- a 0.068 m vertical bound becomes ~0.7 m plan-view silhouette shift at 6 degrees grazing, so the deadband consumes bound/tan(graze) or ridgelines swim. Doc-only precondition row; TOOL-146 reads it before pinning its deadband. 2026-08-14 math committee (numerics + heightfield seats) ... done 2026-08-15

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
