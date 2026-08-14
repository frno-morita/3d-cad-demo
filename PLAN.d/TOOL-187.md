### TOOL-187 -- contour.rs: cell_chords saddle arms inverted (cases 5/10): swap the centre-above conditionals, rewrite the two wrong doc comments (the hugging rule: chords hug the diagonal corners OPPOSITE the centre's side of the level), and pin connectivity by edge identity across all four case x centre-sign configurations plus chain coplanarity -- mutation-checked against the inverted table; refuted unanimously by the 2026-08-14 math evaluation committee, test-invisible today

Filed by parhelion on 2026-08-14 via `task.sh file` (TOOL-98).

**The evidence.** `crate/src/kernel/ops/contour.rs#fn cell_chords`. The 2026-08-14
mathematical/algorithmic soundness evaluation (chair + four independently
recomputing seats) unanimously refuted the saddle table: for a bilinear cell,
the saddle's separatrix passes through the centre, and the correct chords hug
the diagonal corners on the OPPOSITE side of the level from the centre. The
code hugs the same side — inverted for cases 5 and 10 alike. Concrete
counterexample: `Heightfield::new(DVec3::ZERO, 4.0, 3.0, 2, 2, vec![0.0, 1.0,
1.0, 0.0])` (case 10, SE/NW above), `contour_heightfield(&grid, 1.0,
Some(0.5), &tol)` — level 0.5+nudge, centre below; the true level set joins
S–E and N–W (hugging the above corners SE, NW); the code emits W–S and E–N, a
self-crossing X through the cell centre that is non-planar by O(slope·cell) —
a topologically impossible level set. On a 3×3 two-peak grid the wrong
connectivity glues two disjoint components into one chain crossing THROUGH
the above region between the peaks — a contour drawn across a hill. The whole
suite (1820 tests) passes with the bug in place:
`a_saddle_resolves_by_the_centre_sign` (contour.rs:617-646) asserts chain
count + endpoint on-surface-ness, which both diagonals satisfy identically,
and its comment states the correct diagonal in prose while asserting nothing
that distinguishes them. The doc comments at lines 233-234 and 251-254 state
the WRONG rule ("join the corners whose side of the level the centre is on")
and will re-invert the code at the next edit if not rewritten with it.

**What done looks like.** The `centre_above` conditionals inverted for cases
5 and 10 (equivalently the table recomputed from the centre-asymptote
decider, with one line of derivation in the comment: centre above ⇒ chords
hug the below corners). Both doc comments rewritten to the hugging rule.
Tests: for both case parities (z = [0,1,1,0] and [1,0,0,1] per SW,SE,NE,NW
ordering) and both centre signs, assert each chain's endpoints partition over
the NAMED cell edges (S/E/N/W), not coordinates — e.g. case 10, centre below
⇒ chains are exactly {S,E} and {N,W} — each assertion verified RED against
the current (inverted) table. Plus a chain-coplanarity assertion on the
saddle and closed-hill fixtures: every chain's corners coplanar to
`Tolerance::linear` (the wrong X is non-planar by O(slope·cell), a million
times above the band — this guard catches ANY wrong connectivity, not just
the known swap). Gates: `pnpm test:core:quiet`, `pnpm lint:core`,
`task.sh done`.

**What it must not do.** Owns `crate/src/kernel/ops/contour.rs` only.
Ordered after TOOL-152/TOOL-153 (the ops-directory owners) so no two claims
meet in the tree; neither consumes contour connectivity today (TOOL-146 reads
the heightfield, TOOL-152 sections solids, TOOL-153 drapes curves) so the dep
edges are pure sequencing, not interface. Do not change chain assembly,
crossing memoisation, or the level-nudge machinery — all verified sound by
the same committee. Do not "fix" the table by hand without the comment
derivation — a bare swap invites re-inversion. The fix is not a behaviour
change anyone depends on: no consumer of contour chains exists yet
(TOOL-175's labels and TOOL-153's drape are unclaimed), so landing now breaks
nothing downstream.

**The extension it leaves room for (D12).** TOOL-175 (contour labels) reads
chain geometry the moment it ships — connectivity errors would become
user-visible then; landing the edge-identity + coplanarity assertions now is
exactly the net that row will rely on. No new seam is built: the simpler
design (fix + pin) wins because the committee verified every other component
of the module.
