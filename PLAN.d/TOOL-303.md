### TOOL-303 -- Align offset's collapse band with extrude's degenerate band: a result segment in (linear, join] passes offset then bounces off extrude as DegenerateProfileEdge

Filed by ordinate.20260816-090521-454 on 2026-08-16 via `task.sh file` (TOOL-98),
from the 2026-08-16 mathematical/algorithmic-soundness evaluation (Operations &
guarantees seat, verdict V1(c)); claimed and implemented by the same session.

**The evidence.** `offset`'s module doc states the guarantee: a curve that comes
back is one `extrude` "will not reject as `SelfIntersectingRing`"
(`crate/src/kernel/ops/offset.rs`, the `# Guarantees`-style comment above
`offset`, ~line 388-393), and `OffsetCollapsed`'s own doc says the check exists
so the user never reads a diagnostic about a profile they never drew. But
`check_collapse` refuses a signed length `<= tol.join()` (offset.rs, in
`check_collapse`'s loop) while `extrude`'s producer-side check refuses a profile
edge at `line.is_degenerate(tol)`, which is `tol.near_zero(len)` — the
**`linear`** band (extrude.rs `ring_corners`, ~line 809; geom/line.rs
`Line::is_degenerate`). Since `Tolerance::new` enforces only `join >= linear`
(tol.rs), a result segment whose length falls in `(linear, join]` passes offset
and is then refused by extrude as `DegenerateProfileEdge` — a diagnostic naming
a segment the user never drew, exactly the outcome `OffsetCollapsed` exists to
prevent, for a different error variant. With the defaults (linear 1e-7, join
1e-5) the dead zone is two decades wide: (1e-7 m, 1e-5 m].

**What done looks like.** Every curve `offset` returns is accepted by `extrude`
as far as degenerate edges go: pinned by a test that offsets a square by
distance `w/2 - d` for `d` inside `(linear, join]` (middle segments collapse to
length `2d`) and asserts `OffsetCollapsed` from offset itself — never a pass
that extrude then refuses as `DegenerateProfileEdge`. Before the fix that test
fails (offset returns `Ok`); after, it passes. Full core suite green.

**What it must not do.** Must not change `Tolerance`, `Line::is_degenerate`, or
extrude's refusal — the `linear` band there is correct for hand-drawn profiles;
the misalignment is offset's, whose result must satisfy the stricter band it
feeds. Must not weaken the collapse check's other role (refusing genuine
fold-throughs at `join`-scale; the signed-length semantics are unchanged — only
the threshold moves to `max(linear, join)` so it is never looser than what
extrude will demand). No behaviour change for any curve whose segments are all
longer than `join`.

**The extension it leaves room for (D12).** None named — this is a threshold
correction inside an existing check, not a new seam. If a future row ever makes
`join < linear` legal or adds a third length band, the `max(linear, join)`
form keeps offset's refusal at least as strict as extrude's by construction.
