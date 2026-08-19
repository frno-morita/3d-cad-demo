### TOOL-464 -- Mutation revalidation invariant: every carrier-rewriting path (transform_solid, move_element) re-runs validate_solid or carries a typed validity-preservation proof at the call site -- rigid transforms qualify, the heightfield pcurve case measurably does not; test that a refused transform leaves the document byte-identical (generalises TOOL-427) … done 2026-08-19

Filed by svalbard.20260818-060709-493 on 2026-08-18 via `task.sh file` (TOOL-98).
Completed by skylark.20260819-200433-4d6 on 2026-08-19.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

TOOL-427 (done 2026-08-18) added `move_element`'s re-validation
(`crate/src/command/tools/transform.rs#fn move_element`: `validate_solid` on
the `transform_solid` image before the element is re-pointed, refusing
`ToolError::InvalidSolid`). Its reasoning — "the op's guarantee is only as
strong as the last variant it was audited against, and the failure mode on
the far side of a gap is silent" — applies unchanged to the file's other
carrier-rewriting path. A survey of the two owned files found:

1. **`copy_element` (`crate/src/command/tools/transform.rs#fn copy_element`)
   never re-validated its `copy_solid` image.** `copy_solid` runs the same entity walk, the same carriers, and the
   same TOOL-427 heightfield pcurve remap as `transform_solid`; the only
   difference is the remint. A defective copy would have stood in the model
   reading as a copy that "just worked" — the same silent-corruption class
   TOOL-427 closed on the move. This was the one production carrier-rewriting
   path in the crate without the invariant.
2. **The byte-identical-after-refusal guarantee was pinned at the kernel but
   loosely at the tool.** The kernel's
   `a_refused_transform_changes_nothing`
   (`crate/src/kernel/ops/transform.rs#fn a_refused_transform_changes_nothing`)
   plus five companions cover 8 of 9 `TransformError` variants with `Topology`
   `PartialEq`. At the tool, four rollback tests asserted
   `Snapshot` equality — but two mis-described their own refusal:
   - `a_refused_rotate_rolls_back_what_it_had_already_done` narrated
     `AliasedName` ("a body assembled from two features cannot be reminted"),
     which is **copy-only**. Measured: the actual refusal is
     `TransformError::DeadSolid` — the multi-feature body moves *clean* (the
     kernel proves it in
     `a_copy_of_a_multi_feature_body_refuses_rather_than_aliases`), and the
     plain block's move then reads a handle the first body's `remove_solid`
     mark-and-sweep took. The rollback was pinned; the mechanism was wrong in
     the comment and the variant unpinned (`matches!(Transform(_))`).
   - `a_refused_copy_rolls_back_what_it_had_already_done` put the refusing
     host **first** in selection order, so the plain block's copy never
     happened and the rollback had nothing to restore — and likewise left the
     variant unpinned.
3. **`ToolError::InvalidSolid` fires in no test anywhere** (it is constructed
   at `move_element`/`mint_extrusion` only). The arm is reachable only when
   the op's own repair has a gap, which no test can drive from the tool
   layer: `transform_solid`/`copy_solid` of a *valid* source do not produce a
   defective image (that is the invariant working, and the kernel pins it in
   `a_copy_leaves_the_source_standing_and_both_validate` and
   `a_copy_in_place_is_a_legitimate_request`), and `Topology` deliberately publishes no
   entity mutation (invariant 7, D26) that would let a test corrupt one
   carrier on the image only. The test-only `remove_for_test` hook produces a
   *dangling* handle, which `transform_solid`'s plan catches as
   `BrokenReference` before building — still not `InvalidSolid`.

**What done looks like.** The observable condition, not a vibe.

- `copy_element` re-validates its `copy_solid` image with `validate_solid`
  before wiring the new element at it, refusing `ToolError::InvalidSolid` and
  sweeping the unreferenced image — `move_element`'s rule (TOOL-427) at the
  copy, so every carrier-rewriting path in the file now either re-runs
  `validate_solid` or (the curves, `place_curve`) is re-validated by the
  model. Done, measured: `command::tools::transform` 29 tests, all pass.
- `a_refused_rotate_rolls_back_what_it_had_already_done` pins the exact
  `TransformError::DeadSolid` variant and its comment states the real
  mechanism (mark-and-sweep under a moved first body), not the copy-only
  `AliasedName` it previously claimed.
- `a_refused_copy_rolls_back_what_it_had_already_done` copies the plain block
  **first** (elements in selection order) so a copy is genuinely mid-flight
  when the host refuses, and pins the `AliasedName` variant — the rollback
  now provably restores a written copy, not merely a refusal that left
  nothing.
- The byte-identical guarantee stays at the kernel where it belongs: a
  refused transform leaves `Topology` `PartialEq`-identical
  (ops/transform.rs), and a refused tool command leaves the whole `Snapshot`
  identical (command/tools/transform.rs). No test drives `InvalidSolid`
  directly — it cannot be driven without weakening `Topology`'s entity
  encapsulation, and the survey recorded *why* rather than leaving the arm
  looking simply untested.

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

- Do **not** add a `#[cfg(test)]`-only pub backdoor to `Topology`
  (`crate/src/kernel/topo/topology.rs` — not this row's file) to force a
  defective image. Invariant 7 keeps entities behind generational handles and
  D26 settled the deletion cascade in `remove_solid`; weakening that to test
  an unrachable-from-valid-input arm inverts the protection. The arm's
  documentation is the deliverable, not a contrived trigger.
- Do **not** widen into the other solid-birthing ops (`ops/extrude.rs`,
  `ops/subtract.rs`, `ops/section.rs`, `ops/terrain.rs`) — those are not the
  row's two files, and their plan-then-build discipline is a separate audit
  (TOOL-444 is the carrier-x-op acceptance-matrix row).
- Do **not** touch `kernel/topo/carrier.rs` (TOOL-426/TOOL-427's ground) or
  the wasm gumball's `apply_copy` delegation (a named follow-up, not this
  row).
- `Mirrored` stays refused (recorded reservation); this row changes nothing
  about which transforms are admissible.

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.

D12 does not pull here — the change is a call-site re-check plus test
narration, not a new type. The "typed validity-preservation proof" the title
names *as the alternative* to re-running `validate_solid` stays with the
kernel's plan-then-build discipline (the `transform.rs` module header's
"Nothing is built until everything is checked"), which is the typed argument the rigid
transform already carries. The named extension the header leaves room for is
the day a *non-rigid* carrier (the roadmap's cylinder, or a resampled
heightfield under an arbitrary-angle rotation) lands: at that point the
per-use remap in ops/transform.rs extends beside `Surface::try_transform`,
and the call-site re-check this row generalises is what catches any gap the
remap does not yet cover. Choosing re-validation at both call sites (over
asserting the ops are self-certifying) is exactly the posture that extension
needs — so the simpler "trust the op" design was rejected, and the re-check
is recorded as the invariant.
