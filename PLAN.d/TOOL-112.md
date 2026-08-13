### TOOL-112 — ModelIssue implements Display for human-readable error reporting — done 2026-08-13

**Evidence.**
`crate/src/model/document.rs` `ModelIssue` derives `Debug` but not `Display`. Two callers print it at humans:
- `crate/src/persist/error.rs#Self::InvalidDocument(issue)` already ships `"the document is inconsistent: DanglingLevel(ElementId(EntityId { index: 3, generation: 0 }))"` as a user-facing `LoadError` string
- `crate/examples/check.rs` (F8a) had to do the same from outside the crate

This is exactly the shape of **IDEA-185** (`GeometryError`), which was promoted to **F4d** and fixed by adding `impl fmt::Display`. `export/mod.rs` states the rule both violate: "an error a user cannot locate in their own model is one they cannot act on."

**A third caller, added 2026-08-12 by `lodestar.20260812-193023-161` (TOOL-115).**
`crate-service/src/input.rs` — the headless validation service — is now the
second consumer *outside* the kernel to print `{issue:?}`, and the first to put
it in a machine-readable body: every `model` finding in an `aurora-service` JSON
report currently reads `DanglingHost(ElementId(EntityId { index: 3, generation:
0 }))`, next to `topology` findings that read as English because `Defect` has a
`Display`. Two consumers formatting the same enum by hand, in two packages, is
the evidence that the sentence belongs on the type. The service needs no change
when this lands: it interpolates the issue and nothing else, so swapping `{:?}`
for `{}` there is one character.

**What done looks like.**
- `ModelIssue` gains `impl fmt::Display` beside its `Debug` derive
- `crate/src/persist/error.rs#Self::InvalidDocument(issue)` replaces the Debug interpolation with `Display`
- The F8a example is updated to use `Display` if it still prints `ModelIssue`
- `crate-service/src/input.rs` likewise — it is outside this row's `files`
  column, so it is the service's own follow-up rather than this row's edit
- A test asserts the output contains the element class and a human-friendly description, not the raw `EntityId` dump

**What it must not do.**
- Add or remove `ModelIssue` variants — this is a formatting-only change
- Change the load/save semantics or error handling paths

**Extension it leaves room for.**
None.
