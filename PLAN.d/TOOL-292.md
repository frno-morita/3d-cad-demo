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

**The extension it leaves room for (D12).** TOOL-296 (aurora-service diff) is
the driver; BCF issue export later renders its classifications as issues.
