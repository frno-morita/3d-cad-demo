### TOOL-254 -- georef: state the evidence bar for a KNOWN_DATUM_OFFSETS pair once, deliberately -- declared-identity vs measured-constant lives only in the table's doc comment (crate/src/model/georef.rs#KNOWN_DATUM_OFFSETS), so the second pair (NN2000/EVRS, NAVD88) is judged per-PR otherwise; a comment-and-test row, NOT conversion machinery (IDEA-232, triaged 2026-08-15) … done 2026-08-15

Filed by solstice.20260815-081515-fec on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate/src/model/georef.rs#KNOWN_DATUM_OFFSETS` — `KNOWN_DATUM_OFFSETS`
holds one seeded pair (`RH2000`/`RHB70`, offset 0.0). Every entry must be a
**The evidence.** `crate/src/model/georef.rs#const KNOWN_DATUM_OFFSETS` holds
one seeded pair (`RH2000`/`RHB70`, offset 0.0). Every entry must be a
constant everywhere Aurora reads (it is baked into import records and exported
IFC), but the bar for adding a pair — declared-identity between the two
datums vs a measured constant with an accuracy class — lives only in this
table's doc comment, written for the one pair it seeds. IDEA-232 (triaged
2026-08-15): when a second pair is proposed (NN2000/EVRS, NAVD88), whoever
reviews it inherits an unstated rule and the decision is made per-PR, not
once. TOOL-193 (the dep) rewrites this same comment for the seeded pair's
accuracy class; this row is its continuation, and TOOL-213's brief states
IDEA-232 is orthogonal to the terrain memory guard.

**What done looks like.** The comment above `KNOWN_DATUM_OFFSETS` states, in
one place, the evidence a proposed pair must carry before it may be added:
which of the two kinds it is (a declared identity, recorded as zero — the
seeded pair's shape; or a measured constant, recorded with its accuracy class
and source), who may assert each, and that a pair failing the bar is absent,
never approximate-and-unmarked. A kernel test pins the table's invariants
(symmetry of `known_offset`, one row per pair) so the stated bar is enforced
by construction where it can be. The second pair itself is NOT added here —
there is no proposal on the board today.

**What it must not do.** No conversion machinery, no grid-shift files, no
proj dependency: a constant per pair is the right architecture at site scale
(TOOL-193's brief, math committee 2026-08-14) and this row states the bar for
it, nothing more. Do not touch the datum/CRS guard in
`crate-wasm/src/wasm_api/objects.rs` (TOOL-213's). Do not weaken
`crate-wasm/src/wasm_api/objects.rs#fn import_terrain_core` (TOOL-213's). Do not weaken
invariant 4: any tolerance the comment names is explicit and belongs to the
import record, not to kernel geometry.

**The extension it leaves room for (D12).** The named extension is the second
pair itself: NN2000/EVRS or NAVD88 arrives with a proposal, and the bar this
row writes is what its reviewer applies — the row exists so that review reads
a rule instead of inventing one. A future table that outgrows a const slice
(per-region varying shifts) is out of scope by construction; the bar's text
says so.
