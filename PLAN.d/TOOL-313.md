### TOOL-313 -- Compile-guard audit: every DrawnCurve consumer holds either the irrefutable-match type guard or a named runtime refusal -- done 2026-08-16 (`zodiacal.20260816-185550-64d`)

Filed by ordinate.20260816-090521-454 on 2026-08-16 via `task.sh file` (TOOL-98),
from the 2026-08-16 mathematical/algorithmic-soundness evaluation (Geometry &
predicates seat, finding A / T-C).

**The evidence.** The arc guard is a TYPE in some consumers and a runtime `Err`
in others. trim.rs:339-343 is the honest pattern: an irrefutable
`let DrawnCurve::Polyline(...)` destructure whose own comment says "the day
`DrawnCurve::Arc` is minted this stops compiling — the engine walks *segments*".
The same destructure sits in wall.rs:472, circle.rs:343, rectangle.rs:273,
drape.rs:152, transform.rs:625, contour_label.rs:236, line.rs:122,
extrude_crv.rs:198,511, regen.rs:247-250. But `Profile` is an OPEN struct of
`Curve` rings — the arc enters `extrude` through the VALUE channel, guarded by
the runtime `CurvedProfileEdge` refusal (extrude.rs:807) that a future author
lifting it removes without any compile error anywhere downstream. The Profile
value-channel is the one arc entry point with NO compile tripwire.

**What done looks like.** The audit, stated in ONE place (curve.rs's enum docs
or the extrude module header): every DrawnCurve consumer listed with which
guard it holds — compile (irrefutable match) or runtime (named refusal) — so
the day `DrawnCurve::Arc` is minted the compile-guarded set breaks the build
and the runtime-guarded set is a written checklist. Doc/audit only; if the
audit finds a consumer with NEITHER guard, that finding becomes a code row the
claimer files.

**What it must do.** Must not mint `DrawnCurve::Arc`. Must not change any
guard's kind (type-vs-runtime is each call site's design; this row makes the
asymmetry VISIBLE, not uniform). Depends on TOOL-304 (the chord-precondition
doc lines name the predicates this audit's consumers feed).

**The extension it leaves room for (D12).** `DrawnCurve::Arc` itself — the
audit is the checklist its minter works through.
