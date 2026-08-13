### TOOL-108 — `FaceRole::Boolean`, so a cut face is named as what it is — done 2026-08-13

Filed 2026-08-12 by `cinder.20260812-164427-5ac` while landing `6.1`, whose
naming compromise this row retires. The decision it revises is **D84**.

**The evidence, in three files.**

- `crate/src/kernel/topo/id.rs#pub enum FaceRole` has two variants, `Cap` and
  `Sweep`, and its own doc names the missing one: "Adding a variant here —
  boolean-derived faces in Phase 6, for instance — is additive and does not
  invalidate names already in a document".
- `crate/src/kernel/topo/validate.rs#fn face_roles` reads an edge's name back
  as the sorted `FaceRole`s of the two faces meeting along it, **dropping the
  `FeatureId`**. So two faces of one shell that share a role make every edge
  between them unnameable — `FaceSet::new` refuses a duplicate, and
  `Defect::NameAdjacencyMismatch` is what the result validates as.
- That collision is the flagship case, not a corner: a wall's
  `Sweep { profile_edge: 0 }` pierced by a window tool's
  `Sweep { profile_edge: 0 }` are two faces of one shell with one role.

`6.1` could not add the variant — `crate/src/kernel/topo/id.rs` is `0.3`'s file
and `6.1` owned neither it nor `validate.rs` — so
`crate/src/kernel/ops/subtract.rs#fn cut_roles` assigns each cut face a
`Sweep { profile_edge }` from a block **above every ordinal the host uses**, in
the tool's canonical role order. That keeps every name input-derived (this
feature, the host's role set, the tool's role order) and collision-free, which
is what `0.3` actually requires — but it says "swept from input curve 7" about
a face nothing swept.

**What done looks like.**

1. `FaceRole` gains a variant for a face produced by a boolean, carrying enough
   to distinguish the cut faces of one operation from each other — the tool
   face's own role is the obvious payload, and it is what `subtract` already
   has in hand. Decide whether it is `Boolean(FaceRole)` (boxing needed: the
   type is `Copy` and recursive) or a flat `Boolean { tool_face: u32 }`
   ordinal; the second is what `cut_roles` computes today.
2. `subtract::Cut::cut_roles` returns the new variant, the ordinal block goes,
   and the module header's compromise paragraph is replaced by a statement of
   the variant.
3. `crate/src/kernel/ops/subtract.rs`'s naming tests still pass unchanged in
   shape: surviving host faces keep their names, cut faces are minted by the
   boolean's own feature, every name in one shell distinct.
4. `pnpm test:core` and `pnpm lint:core` green.

**What it must not do.**

- **Do not change what `Cap` or `Sweep` mean.** `id.rs` states it: "Changing
  what `Sweep { profile_edge }` counts *is* a breaking change to every stored
  name."
- **Do not widen `validate.rs`.** The validator needs no change: it compares
  whatever roles the faces carry, and distinct variants compare distinct. If a
  change there looks necessary, that is evidence the variant's payload is
  wrong, not that the check is.
- **Do not touch the persistence layer as part of this.** A `FaceRole` variant
  is additive to the in-memory scheme; whether `F1`'s codec writes roles at all
  is a separate question, and if it does, the schema change is its own row
  (`PERSISTENCE.md`'s rules apply).
- Names already stored in a saved document keep their meaning, which is the
  whole reason the variant is additive rather than a re-numbering.

**The extension it leaves room for (D12).**

Union and intersection, whenever something on the roadmap wants them: they
produce cut faces from the same pair of operands and want the same name.
Whatever payload this row chooses must not encode "subtract" in it.
