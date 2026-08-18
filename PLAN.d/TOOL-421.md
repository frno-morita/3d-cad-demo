### TOOL-421 -- Explode kernel GATE (single-agent, do not split): sheet bodies -- Shell::open, a second Root kind, nameable shells, an open-shell validate arm, a lifted-face FaceRole, Plan's per-piece fresh-FeatureId face copy, persist codec arms ... done 2026-08-18 (`penumbra.20260818-075630-789`)

Filed by zenith.20260817-192517-ffe on 2026-08-17 (user-ordered: the Explode
roadmap arc). Third of four, and the big one — this row is the kernel
substrate for TOOL-422's solid->sheets Explode.

**SINGLE-AGENT, DO NOT SPLIT — 0.4's rule, for 0.4's reason.** Every leg
below touches the same invariants (reachability, naming injectivity,
validation vocabulary, codec round-trip), and splitting them across agents
produces exactly the inconsistent half-invariants `validate.rs` exists to
catch. One claimer, sequential legs, one landing. The legs are ordered so the
tree compiles green between them, but they are one task.

**The evidence.** Every piece is a named, reserved extension the kernel wrote
down and never built:

- `crate/src/kernel/topo/entity.rs`: "`Open shells` (a wall's surface, an
  imported patch) are the extension this leaves room for, and adding
  `Shell::open` alongside `Shell::new` is additive (D12)".
- `crate/src/kernel/topo/topology.rs#enum Root` has one variant
  (`Solid(SolidId)`); its doc reserves the second: an open shell outside any
  solid is a root with no SolidId — one variant and one match arm. Until it
  exists, mark-and-sweep keyed on solid roots SWEEPS a parentless shell as
  garbage, so a face-only body cannot survive.
- `crate/src/kernel/topo/name_index.rs`: shells carry no name; "a shell
  nameable, this module gains a `fifth map` and EntityRef already has" the
  variant.
- `crate/src/kernel/topo/id.rs#enum FaceRole` has Cap/Sweep/Boolean; none
  says "lifted out of another body". The enum's own doc states adding a
  variant is additive and invalidates nothing stored — FaceRole::Boolean
  (TOOL-108/D86) is the precedent.
- `crate/src/kernel/ops/transform.rs#pub fn copy_solid`'s Plan is the
  subgraph-copy machinery (plan/remint/build, memoised walk, nothing built
  until everything checks); its header names the exact extension: reminting
  is injective only while no two entities of one kind share a role, and "the
  day the copy is handed one fresh feature *per* source feature, or NameRole
  gains the `disambiguating ordinal` it already reserves (D27), this input
  starts being accepted and no stored name changes meaning."
- `crate/src/persist/topo.rs` encodes topologies rooted at solids only; an
  open-shell root is new bytes (PERSISTENCE.md's P6 window governs).

**What done looks like.** Six legs, in order. (1) `Shell::open` beside
`Shell::new` in entity.rs — a shell that states it does not close, carried as
data. (2) `Root::Shell(ShellId)` in topology.rs: `roots()`, mark-and-sweep,
`remove_*` and adjacency walks handle both variants; an open shell added as a
root is reachable and survives sweeps; a closed shell under a Solid behaves
exactly as today. (3) Shells become nameable: `add_shell` (or an
`add_open_shell` sibling) takes a PersistentName, NameIndex gains the fifth
map, collisions report as they do for the other four. (4) validate.rs arms
open shells: orientation consistency and the <=2-manifold edge rule HOLD,
closure is EXEMPT (that is what open means), and the closed-shell defect
vocabulary is untouched — an open shell under a Solid is still the defect it
is today; only a shell ROOT is validated under the relaxed rules. (5) A
face-scoped copy in transform.rs: `copy_face_as_shell(topo, face,
fresh_feature, tol)` (name free) — Plan's walk scoped to one face, reminted
under the caller's fresh FeatureId, built as an open shell root; N calls with
N distinct features produce N sheet bodies with zero name collisions, which
is the per-piece-feature extension the header reserves. (6) persist/topo.rs
codec arms for shell roots + a round-trip test. Tests assert the invariants:
reachability across both root kinds, name injectivity after an N-piece copy,
validate's arm split (closed rules unchanged — pin one closed-shell defect
before/after), codec round-trip.

**What it must not do.** No Element/Document/tess/draw/pick work — that is
TOOL-422, which depends on this row; the kernel gate lands with the model
layer untouched and every existing test green. No arc-aware anything
(TOOL-323's lane). Do not relax any closed-shell validation rule. Do not
touch `crate/src/lib.rs` (module registration happened once). Deps
TOOL-323/TOOL-291/TOOL-325 order the shared files (topology.rs;
name_index.rs + persist/topo.rs; validate.rs) — the lint's ordering, not
design.

**The extension it leaves room for (D12).** TOOL-422 consumes the face copy
1:1. Beyond it: imported open patches (IFC surface models, DXF meshes) land
as shell roots — the import matrix's "counted skip" rows become buildable —
and a wall's face-level surface queries get a body type to answer with. The
blocks/groups flavour stays out (no aggregate exists; its explode arrives
with its phase).

**Outcome (2026-08-18, penumbra.20260818-075630-789): all six legs landed,
one session, 2113 tests green.** The shapes, and the four decisions the brief
left open:

1. **Openness is data, and it is coupled to the name at birth**
   (`crate/src/kernel/topo/entity.rs`): `Shell` gained `closed: bool` and
   `name: Option<PersistentName>`; `Shell::new` stays closed+anonymous
   (byte-for-byte today's meaning), `Shell::open(faces, name)` is open+named
   under the existing `Body` role — no new `NameRole` invented, because a
   sheet body IS a body. The fields stay independent in the representation so
   a future named-closed or anonymous-open shell is a constructor, not a
   migration.
2. **A root is every solid plus every OPEN shell**
   (`crate/src/kernel/topo/topology.rs#fn roots`): one variant
   (`Root::Shell`) and one match arm, exactly as the D12 note promised.
   `add_open_shell` mirrors `add_shell`'s refusals; `remove_shell` is the
   sheet's `remove_solid` (same mark-and-sweep, shared `sweep` helper) and
   REFUSES closed shells — interior structure dies by its solid's cascade.
   An open shell defectively referenced by a solid stays a root: a defect
   must not change who owns whom.
3. **The validate arm split keys on what the shell STATES, not where it
   stands** (`crate/src/kernel/topo/validate.rs#fn validate_shell_root`): a
   closed shell root delegates to `validate_shell` whole; an open root runs
   every per-face check, the ≤2-manifold rule (>2 uses still refuses),
   orientation consistency at 2-use edges, connectedness, coincident
   vertices, and the link condition read as manifold-with-boundary — the one
   shared-traversal change is a private `EdgePairing` policy under which a
   1-use edge pairs nothing instead of voiding the premise, so the closed
   walk is bit-identical. Exempt, with the reasons in the fn doc: closure,
   volume/inversion, Euler genus (closed-surface statements), and the
   edge/vertex name-adjacency checks — a lifted piece's names record source
   derivations its own adjacency cannot witness. `validate_solid` is
   untouched: an open shell under a solid is still the defect it was,
   pinned by test from both sides of the split.
4. **The lift is the third operation on the one entity walk**
   (`crate/src/kernel/ops/transform.rs#pub fn copy_face_as_shell`): `Plan`'s
   four maps and its plan/remint/build methods were extracted verbatim into a
   shared `PlannedGraph` (the solid plan wraps it; handle issue order is
   unchanged), and the face copy is that walk scoped to one face under the
   identity transform. The face's role is rewritten to
   `FaceRole::Lifted { source_face: 0 }` BEFORE the remint (D84's argument:
   the fresh feature performed a lift, not the source's sweep/cut), edges and
   vertices keep their source roles under the fresh feature, and the shell
   takes `(feature, Body)`. Aliasing refuses on the plan
   (`TransformError::AliasedName`), untouched-on-`Err` holds, and the
   N-pieces test lifts all six faces of a box under six features with zero
   collisions.
5. **Persist rides a shell-root tail, absent when empty**
   (`crate/src/persist/topo.rs`): shell records keep their old bytes; open
   shells are announced by a `(handle, name)` tail after the solids arena,
   written only when one exists — so a closed-only document still encodes to
   yesterday's bytes (TOOL-108's property), every old file decodes, and a
   sheet-carrying file refuses on a pre-TOOL-421 build as `TrailingBytes`
   rather than silently closing the sheets. `FaceRole::Lifted` is face-role
   tag 3 (ceiling 3→4). Recorded cost: this spends the TOPO chunk's ONE
   optional tail — the next TOPO extension pays the schema bump this row
   avoided (the doc.rs v3 lesson, written into the module header).
   `highest_feature` walks shell names so the feature-counter cross-check
   cannot be ridden past on a sheet's name.
6. **NameIndex grew the fifth map** (`crate/src/kernel/topo/name_index.rs`):
   only NAMED shells index (a solids-only document indexes exactly what it
   did); `Body` now names two arenas, and `resolve` refuses cross-kind
   presence rather than guessing (presence, not uniqueness — an aliased
   solid name does not hand the verdict to a unique shell), while the typed
   `shell()`/`shells_named()` lookups answer each side.

**Follow-ups filed while landing:** TOOL-506 (file.rs decode never validates
open shell roots — the load gate's rule-3 gap) and TOOL-507
(`canonical_bodies` walks solids only, so Document::diff silently omits
sheet bodies).
