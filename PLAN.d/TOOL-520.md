### TOOL-520 -- Two-face vertex and two-face edge names: NameRole::vertex_of refuses below three generators ('two faces meet in an edge'), but a periodic seam vertex meets exactly TWO faces (wrap + one cap) and a seam edge joining wrap+base+top collapses to one canonical pair -- TOOL-440's fixture names seam vertices Body to stay silent. Generalise NameRole::Vertex to arity 2 (FaceSet already holds it) or record the typed refusal, before Surface::Cylinder mints real seam entities

Filed by zodiacal.20260819-200338-f96 on 2026-08-19 via `task.sh file` (TOOL-98).

**The evidence.** `crate/src/kernel/topo/id.rs#fn vertex_of` returns `None`
below three generators ("Fewer than three is not a vertex: two faces meet in
an edge"). True for every planar B-rep shape, and false for the periodic seam
TOOL-440 pinned: a closed cylinder's seam vertices each meet exactly TWO
faces of the shell (the wrap and one cap — no rim edge starts anywhere but at
its own vertex), so the canonical name for a two-face vertex does not exist.
TOOL-440's fixture works around it by naming the seam vertices
`NameRole::Body` (the zero-generator role, which both name checks read as
silence) and says so at `validate.rs`'s `closed_cylinder_seam_fixture`; the
seam edge itself is named by one canonical pair (`wrap, base_cap`) although
three faces meet along it, because the name records an unordered SET and the
validator's `check_edge_name` compares generator sets — the third face's
presence is invisible to the name scheme. `FaceSet` itself already holds any
arity 1..=4 (`crate/src/kernel/topo/id.rs#impl FaceSet`), so the floor lives
only in the two `vertex_of` / `edge_of` guard clauses, not in the storage.

**What done looks like.** One of two landings, chosen deliberately and
recorded in this brief: (a) `NameRole::vertex_of` accepts arity 2 (the
`FaceSet` storage is unchanged; the doc comment's "fewer than three is not a
vertex" is re-scoped to arity 1, and `check_vertex_name`'s "below three is
not checked here" paragraph is re-read against it), and TOOL-440's fixture
swaps its `Body` placeholder names for the honest two-generator `Vertex`
names, OR (b) a recorded refusal: two-face vertices stay `Body`-named, the
fixture's workaround becomes the documented convention, and
`check_vertex_name`'s silence about it is stated in `validate.rs`. Either
way the seam edge's three-faces-one-set blindness is named in the same
paragraph (it is D27's known limit, not a new hole) so nobody re-discovers
it mid-TOOL-478.

**What it must not do.** No change to `FaceSet`'s storage, `MAX`, or
canonicalisation — the padding-is-not-identity property (D27) is load-bearing
and the arity floor is a guard-clause question only. No change to
`NameRole::Edge`'s arity 2 floor either: one face bounds no edge against
itself, which stays true on a periodic seam (the rim is walked by two faces
through its two sides). Do not mint a `NameRole::SeamVertex` variant — the
generating-face formulation already says what the vertex is; a special role
would be the taxonomy guess `crate/src/kernel/topo/carrier.rs` (its module
header's enum-not-trait-object argument) refused. And do not touch
`validate.rs`'s check *semantics*: option (a) widens what a name can say,
never what the validator accepts.

**The extension it leaves room for (D12).** Option (a) is the extension-aware
one and the reason this row exists before TOOL-478: the periodic ladder
behind the cylinder (cone, revolve, torus — PLAN.md:298's K2 row and beyond)
produces two-face vertices at every pole and seam, so the generalisation is
paid once here rather than re-litigated per variant. If the arity-2 name
turns out to break a consumer (persistence's codec, `NameIndex`'s collision
surface), option (b)'s refusal records that measurement and the fallback is
already green in-tree.
