### TOOL-311 -- Write down the two load-bearing proofs in offset (two-corner miter reach; IndeterminateCrossing's double duty)

Filed by ordinate.20260816-090521-454 on 2026-08-16 via `task.sh file` (TOOL-98),
from the 2026-08-16 mathematical/algorithmic-soundness evaluation (Operations &
guarantees seat, V1(b) and V2).

**The evidence.** Two proof obligations the code silently depends on, written
nowhere:

(1) **The two-corner miter reach argument.** `check_collapse`'s signed-length
refusal and `check_self_intersection`'s non-adjacent crossing check are JOINTLY
necessary-and-sufficient for polyline inputs: corner k's miter reach along
segment k is d·tan(θ/2), so `reach_in + reach_out > len` is exactly when the
signed length goes non-positive (adjacent fold ⇒ collapse catches, proved for
the two-corner case; a longer-range fold needs a spiral through a third corner,
which the non-adjacent crossing check sees). offset.rs:664-666 already SAYS the
pair is jointly the guarantee; the reach algebra proving it exists nowhere.
Without it, a future "optimisation" of either half cannot see what it broke.

(2) **IndeterminateCrossing carries every non-crossing self-touch.** Extrude's
rejection of ring self-touch (the "kiss") rests entirely on the obligation
"every non-crossing self-touch has some corner or edge within join", discharged
by `IndeterminateCrossing` doing double duty (extrude.rs:274-292 documents
"graze, run along, meet end-on" but not the proof obligation). A weakening of
the band silently re-opens the kiss class.

**What done looks like.** Doc blocks: the reach argument at `check_collapse`
(with a spiral-shaped near-miss test — three corners, alternating turns, both
projections positive), and the double-duty obligation at extrude's
`check_crossing_segments`/intersect.rs's `IndeterminateCrossing`. Doc-plus-one-
test; no behaviour change. Folded in from the 2026-08-16 math-soundness panel
(Operations & guarantees seat): the signed==Euclidean clause — both endpoints
of every result segment sit at signed distance `d` from their carrier (the
miter invariant, offset.rs:591-592,604-628), so the step component along the
segment is `d − d ≡ 0` identically for arbitrary turn angles, Cauchy-Schwarz
is saturated by construction, and TOOL-303's guarantee is certified on the
Euclidean channel extrude measures with NO residual sliver case. If this row
lands a consolidated proof section, TOOL-324's clause should sit inside it
(TOOL-324 deps this row for exactly that reason).

**What it must not do.** Must not change the collapse or crossing logic
(TOOL-303 already moved the collapse threshold; this row records proofs about
the resulting code). intersect.rs's own doc line is TOOL-304's; this row owns
the offset.rs blocks and the extrude.rs obligation note.

**The extension it leaves room for (D12).** The miter-limit/round/bevel join
row named in offset.rs's own header (D12) — the reach argument is the bound
that row's design will need.
