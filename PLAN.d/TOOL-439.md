### TOOL-439 -- Save/load path runs validate_solid over mutated solids: a red verdict warns and quarantines the element instead of writing silently -- converts the TOOL-427 defect class from silent corruption into a dialog; the validator exists, the seam is the save path (unanimous panel: trust before features) ... done 2026-08-18

Filed by svalbard.20260818-060709-493 on 2026-08-18 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.**

`crate/src/persist/file.rs#pub fn decode` runs `validate_solid` over every
solid in the `TOPO` chunk and refuses the file on a red verdict
(`LoadError::InvalidTopology`). The **encode** side of the same file runs no
validation at all: `file::encode` -> `doc::encode` writes whatever the
in-memory document holds. So a solid corrupted *in memory* — the class TOOL-427
measured (`crate/src/command/tools/transform.rs#fn move_element` re-points the
element straight after `transform_solid` with no `validate_solid` on the
image; a horizontal Move of a heightfield Site corrupts it silently) — saves
**clean** and the user is never told. The corrupted file then either round-trips
back into the session as if nothing happened, or (once TOOL-427's kernel half
lands and the file itself is red) is *refused at the next open* — the user
loses the file with no explanation at save time, which is when they could still
act. The validator exists; the seam the panel named is the save path.

**What done looks like.**

- `doc::encode` takes the `Topology` its elements' `SolidId`s resolve into (the
  one caller, `file::encode`, already holds it in `file.snapshot.topology`).
- Every element whose `solid()` handle is `Some` is validated with
  `validate_solid` at the document's own tolerance **before its bytes are
  written**. A red verdict does NOT fail the save: the element is **quarantined**
  — its record is written with the solid handle absent (the element, its name,
  level, placement, properties and recipe survive) — and each quarantine is
  reported by name through one `log::warn!` line naming the element and the
  first defect. The document in memory is untouched (the wire copy diverges,
  never the session).
- `Document::validate_geometry(&topology)` is the host-tested seam in
  `document.rs` returning the quarantine list (`ElementId` + defect count) so
  `doc.rs` holds no rule of its own and D40 keeps the tests compiling in the
  pure crate.
- Host tests in `document.rs`/`doc.rs` pin: (a) a defective referenced solid is
  quarantined and the save succeeds; (b) the warning text names the element;
  (c) a clean document saves byte-identical to before this row (no cost or
  format change on the happy path); (d) a quarantined element's bytes decode to
  an element with `solid() == None`.
- A unit test constructs the defective state the way `move_element` produces it
  (an authored element pointed at a solid `validate_solid` rejects), which is
  the state no public mint path creates but the transform seam does.

**What it must not do.**

- **Do not refuse the save.** The panel's word was *warn and quarantine*, not
  block: a user who just moved a wall must not lose the whole document to a
  `SaveError`. `file::encode`'s signature and the `SaveError` vocabulary are
  untouched — the seam is `doc.rs`'s, the report is a warning, and a quarantine
  is strictly more honest than the silent write it replaces (today the same
  bytes go out with a defect the next open refuses or re-adopts).
- **Do not validate solids no element references.** Orphan geometry in the
  `TOPO` arena (an undo record's freed solid, mid-edit state) is not this row's
  concern; `file::decode`'s whole-arena sweep already owns the *file's* verdict
  on those. This row checks what the *document* points at, because that is the
  geometry the user believes they saved.
- **Do not mutate the document or the topology.** Quarantine lives in the
  encoded bytes only — no `set_solid(None)` on the live element, no
  `remove_solid`. The session keeps its (defective) state; only the file is
  protected, which is what "converts silent corruption into a dialog" means.
- **No format change.** The wire layout, schema version and both frozen
  fixtures are untouched: a quarantined element is encoded with the handle
  absent, a state the format already expresses (`put_present(false)`), so
  `decode(encode(x))` stays true of clean documents byte for byte.
- **Do not touch `file.rs`, `topo.rs`, `error.rs` or the wasm side.** The
  three-way dialog (keep / quarantine / abort) the panel's word "dialog"
  gestures at is a boundary concern; this row lands the model half that makes
  the middle answer *possible* (a save that can say "this element is
  defective" instead of writing it silently). The wasm seam that surfaces the
  warning is a follow-up filing, not this row.

**The extension it leaves room for (D12).**

`Document::validate_geometry` returning a *list* (not a first-failure refusal)
is the shape the follow-up dialog seam needs: the wasm save path can re-run it,
present the three answers, and on "quarantine" call the same `doc::encode` this
row wires — no second validation rule appears at the boundary (invariant 6:
the JS layer stays thin, the verdict is computed in Rust). TOOL-464 (the
mutation-revalidation invariant) is the *upstream* half — it stops the defect
at the mutation — and consumes the same seam when it decides whether
`move_element` re-validates; this row is the safety net that stays correct even
after 464 lands, because a save-path check is independent of which mutations
learn to re-validate.
