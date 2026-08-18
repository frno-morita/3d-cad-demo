### TOOL-514 -- Cache the per-stride heightfield error bound against the grid so choose_stride is O(strides) not O(n^2 x strides): TOOL-334 measured choose_stride at ~1.0 s PER FRAME on a 3072^2 tile (the error walk re-reads every sample per candidate stride, every frame, per heightfield solid) -- memoise the bound per (grid, stride) keyed on the grid's revision, so a moving-camera frame pays one multiply per stride instead of a full re-walk

Filed by fimbulvet.20260818-134054-45b on 2026-08-18 via `task.sh file` (TOOL-98).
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
