### TOOL-310 -- Route terrain.rs's survey-boundary crossing check through geom::intersect::segments_cross -- done 2026-08-17 (`twilight.20260817-061141-cec`)

Filed by ordinate.20260816-090521-454 on 2026-08-16 via `task.sh file` (TOOL-98),
from the 2026-08-16 mathematical/algorithmic-soundness evaluation (Geometry &
predicates seat, finding C / T-B).

**The evidence.** terrain.rs:505's `segments_cross(a,b,c,d) = s1*s2 < 0 &&
s3*s4 < 0` is the raw textbook straddle — a TWO-valued float-sign predicate
with no `join` band and no `Crossing::Indeterminate` arm. A survey boundary
nearly touching itself is resolved on float sign noise, in a PRODUCER (it emits
`SelfIntersectingRing`). This is precisely the failure `intersect.rs`'s
three-valued discipline exists to stop, living one module over — and
intersect.rs's own module header (lines 12-23: "three callers… three private
copies of one `join` band is IDEA-15's shape") names the disease while a fourth
case of it stands unmentioned.

**What done looks like.** terrain's survey-boundary crossing check routes
through `geom::intersect::segments_cross`/`edges_cross`, gaining the three-valued
verdict and the `join` band; a near-touching boundary gets the Indeterminate
refusal rather than a coin flip. A test with a boundary self-touching within
the band asserts the deterministic verdict. If a genuine reason exists for a
producer to keep a two-valued predicate the rest of the kernel forbids, the
fallback is stating it in writing at terrain.rs:505 — but the panel found none.

**What it must do.** Must not change the band's semantics or intersect.rs's
predicate (TOOL-304 owns its doc line; the dep orders them). Must not alter
what terrain emits — `SelfIntersectingRing` stays the error; only the decision
behind it becomes deterministic.

**The extension it leaves room for (D12).** None named — a routing fix onto the
existing shared predicate.
