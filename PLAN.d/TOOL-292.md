### TOOL-292 -- Document::diff seam: element-level identity comparison over two decoded Documents (the kernel half of service diff)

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
