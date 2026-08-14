### TOOL-190 -- validate.rs: restate EulerCounts::genus as necessary-not-sufficient in docstring and the 'one global check' test comment -- a vertex-pinched shell (two tetra sharing one vertex: V7,E12,F8, chi=2, Some(0)) and a disconnected sphere+torus shell (chi=2, Some(0)) both pass; sufficiency comes only from pairing with NonManifoldEdge + (after TOOL-188) connectedness. Also replace literal EulerCounts fixtures with counts derived from an independent walk, per the invariants-over-shapes testing convention. 2026-08-14 math committee ... done 2026-08-14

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
