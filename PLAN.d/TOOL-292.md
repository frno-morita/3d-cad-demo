### TOOL-292 -- Document::diff seam: element-level identity comparison over two decoded Documents (the kernel half of service diff) ... done 2026-08-16

Filed by the 2026-08-16 Innovation evaluation pass (sequencing referee new task
1; P5's kernel half — invariant 4's `&Tolerance` cannot be taken honestly from
the service crate's side without re-deriving document rules, the exact drift
TOOL-115's lib.rs header warns against).

**The evidence.** Diff SEMANTICS — generational-id/name pairing, relation-aware
change classification (added / removed / geometry-changed / property-changed /
level-moved), tolerance use — belong beside `Document::validate` in the kernel,
not in crate-service. The property/level/placement facts live in the DOC chunk
(`persist/doc.rs` module header layout), NOT the TOPO chunk — so the chair's original "byte-
compare of solid chunks" mechanism covers only two of the four advertised
categories; this row owns the DOC-side field-wise compare that covers the rest.
Geometry comparison keys on body PersistentName via TOOL-291's name-keyed
re-encode (the deletion-shift counterexample refutes ElementId keying: an
unchanged wall shifting arena slots after a neighbour's delete+re-mint must
report unchanged).

**What done looks like.** A pure `Document::diff(&self, other: &Document,
tol: &Tolerance) -> Vec<...>` (or free function beside validate) classifying
elements between two decoded documents, host-tested over: unchanged pair,
delete+re-mint shift pair (unchanged reported), geometry edit (geometry-changed),
property edit (property-changed), level move (level-moved).

**What it must not do.** Read-only over decoded documents — it must not mutate
either Document and must not know crate-service exists (invariant 1: pure
kernel). Lineage checking (refusing forked inputs) is the SERVICE's policy, not
this row's.

**The lineage contract (2026-08-16 soundness panel, P3 — stated so the
signature does not implicitly promise what only the service can check).** The
name-keying this diff stands on is sound **provided both documents descend from
one lineage** (FeatureId unique per lineage — enforced by construction on the
save/load path via `Head.parent: RevisionHash` and the feature-counter
cross-check `LoadError::FeatureCounterBehind`, but unverifiable by the kernel
from two decoded documents alone). `Document::diff`'s signature/doc must SAY
SO: "both documents descend from one lineage; lineage refusal is the caller's
— see TOOL-296." State the positive direction too: within one lineage,
name-keying is *total* — every body carries exactly one body name, minted once,
adopted on load, collision-reported by `NameIndex` (proved at
`crate/src/model/regen.rs#fn names_are_unambiguous_after_a_rebuild`) — so a name missing from one side is added/removed with NO
fallback identity. The content-hash-key alternative was evaluated and refuted:
it cannot distinguish "edited within one lineage" from "independently forked"
(silent exactly when forked bodies diverge — the case that matters), widens the
frozen 48-byte `Copy` key by 67%, and forces the canonical-form-vs-bytes
decision D27 deferred.

**The extension it leaves room for (D12).** TOOL-296 (aurora-service diff) is
the driver; BCF issue export later renders its classifications as issues.

**What landed (2026-08-16).** `Document::diff(&self, other, tol) ->
Vec<ElementDiff>` beside `validate` in `crate/src/model/document.rs`, with
`ElementDiff { body: Option<PersistentName>, fate }`, `ElementFate::{Added,
Removed, Paired { before, after, changes }}` and `ChangeKind::{GeometryChanged,
PropertyChanged, LevelMoved, AttributeChanged}` — plus `Display` for the last
two, in `ModelIssue`'s house style (lower case, no stop, `element 3v0`, never an
arena dump). Eleven host tests; `check:core` green on all four legs, 2018 lib
tests passing (2 ignored), 2184 across the workspace.

Three decisions the brief left open, and one correction:

1. **The report is TOTAL — one row per element on either side, unchanged ones
   included.** The brief's own test list says "unchanged reported", and the
   reason is structural rather than cosmetic: TOOL-291's byte comparison and
   TOOL-296's driver need the *pairing* to know which two bodies to compare,
   and the pair whose verdict their geometry check can still change is exactly
   the one this report calls unchanged. Rows come in key order (named elements
   by `PersistentName`, then handle-keyed ones), so the order is independent of
   both arenas' slot layout.
2. **`ChangeKind` carries a fourth kind beyond the brief's three.**
   `AttributeChanged` covers class, display name, visibility, colour override
   and provenance. A diff that silently dropped a Wall-to-Slab class change
   would be a false negative in the DOC-side compare this row owns; one variant
   for the five keeps a new `Element` field from being a breaking change here.
   `GeometryChanged` absorbs the placement frame (the DOC-side "where it sits"),
   and is the only leg measured against `tol` — profile corners, sweep and frame
   through `same_point`/`same_dir`. Properties are compared EXACTLY on purpose: a
   `PropertyValue` is a recorded number, and the tolerance bundle is
   dimensionally a length, so banding an `Area` with it is arithmetic on
   mismatched units.
3. **Handle keying is the honest v1 for authored elements, and is stated as
   such.** A body name is readable from a `Document` alone only for a DERIVED
   element (its `Recipe` carries the `FeatureId` every name it mints derives
   from); an authored element's name lives on `Solid::name` in the `Topology`
   *beside* the document — `Document` holds no topology (a `Snapshot` holds the
   pair). So `DiffKey::Handle` keys the rest, sound under the row's stated
   lineage precondition and documented as no wider. The named D12 extension is a
   topology-taking variant that widens `DiffKey` and fills in
   `ElementDiff::body` for those rows; it changes no row's meaning. `LevelMoved`
   compares handle-OR-level-name for the same reason a handle alone is not
   enough and a name alone is not either.
4. **Correction to the evidence paragraph above and to TOOL-291's: a
   delete+re-mint does NOT shift any other element's slot, and a save does not
   renumber.** `crate/src/model/store.rs`'s `Arena::remove` tombstones the slot
   in place and pushes its index to a LIFO free list; `crate/src/persist/wire.rs`'s
   `put_arena` writes every slot (empty ones included) and the free list, which
   is PERSISTENCE.md §4.3.5's requirement. So "A's wall at slot 7, B's identical
   wall at slot 8" is not reachable through two saves of one lineage, and
   `ElementId` keying is in fact sound for that case. What it is NOT sound for is
   the case that does happen: the same feature re-seated into a different slot by
   a rebuild or a replay — a new generation on the same index, or a different
   index entirely. That is the counterexample the shipped test
   (`a_body_name_pairs_a_wall_the_arena_re_seated`) constructs, and the reason
   name keying is still the right key. TOOL-291's claimer should read this before
   building the deletion-shift fixture its brief mandates (filed as IDEA-283).
