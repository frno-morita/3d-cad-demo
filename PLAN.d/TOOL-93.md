### TOOL-93 — a boundary field is still documented as named after a test fixture — done 2026-08-11

Filed by `abisko.20260811-193306-be2` while finishing **TOOL-90**, which the
brief for that row required: TOOL-90 owns `crate/tests/purity.rs` and one path
only, so it could fix the fixture but not the comment the fixture had already
cost.

**Evidence** (read 2026-08-11, after TOOL-90 landed the fixture change).
`crate-wasm/src/wasm_api/commands.rs#export interface LevelSummary` documents
its first field with two reasons:

> `label` rather than `name`, for the boundary's own vocabulary —
> `ObjectSummary.label` is already "what the model calls this thing" — and
> because `crate/tests/purity.rs`'s rename self-test perturbs `label` into
> `name` on the real source, so a boundary key spelled `name` turns that test
> red without saying anything about this file.

The second reason is now false. `the_gate_would_catch_a_rename_in_the_real_boundary`
no longer perturbs `label` into `name`: it renames into a marker built by
`unwritten_marker` from the keys the boundary actually writes, extended until
it collides with none of them, so **no** legal boundary key can turn that test
red — including `name`. Watched in that session: setting the marker's stem to
`label`, a key the boundary really writes, left the test green.

Leaving the clause costs what it cost `1.8`: the comment reads as a standing
constraint from a test file onto this file's vocabulary, so the next agent
naming a field here believes `name` is unavailable, and the reason they are
given is one they cannot check without reading a test in the other crate.

**What done looks like.**

1. The fixture clause is gone from `LevelSummary.label`'s doc comment. The
   *first* reason stays and is sufficient on its own — `ObjectSummary.label`
   is the boundary's existing word for "what the model calls this thing", and
   one vocabulary across the boundary is the real argument for the name.
2. The field is **not renamed.** `label` is right for reason one, the chrome
   reads it, and a rename would churn the TypeScript, the builder and the
   panel for nothing. This row is about a comment that lies, not about a name
   that is wrong.
3. If the comment is to say anything about the test, it says the current truth
   in one clause at most — that the gate checks the interface against the keys
   the builder writes (`every_hand_written_interface_matches_the_object_the_boundary_builds`),
   which is a fact about *this* file's correctness and worth knowing. Do not
   restate TOOL-90's fixture mechanics here: that is the trap this row exists
   to close.
4. `pnpm test:core` and `pnpm lint:core` green. The purity gate reads this
   file, so a comment edit is not a no-op to it — comments are stripped for
   the key scan but the interface reader runs over raw source.

**Must not.** Do not edit `crate/tests/purity.rs` (TOOL-90's file, done — its
fixture is correct as it stands), and do not weaken or re-point the gate. Do
not widen this row to the other stale citations in `crate-wasm`: assertion-message
strings still carrying `crate/src/wasm_api` are TOOL-92's to find.

**Room left (D12).** None needed: this is a comment deletion. The general rule
it illustrates is recorded at `RENAME_FIXTURE_STEM` in `crate/tests/purity.rs`
— a fixture whose validity depends on a fact about production source will
eventually send production a bill, so perturb with something the fixture can
prove invalid on its own.
