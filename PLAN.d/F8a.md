### F8a — `aurora-check`: the kernel's own validator as a headless binary (done 2026-08-12)

Shipped as `crate/examples/check.rs`, eleven tests. **The brief below is kept
because it is the rationale; the three decisions it left open, and the one
place the implementation departs from the row title, are recorded at the end
of this section.**

Filed 2026-08-11 by `aurorae.20260811-203908-c7b` from the user-ordered
innovation evaluation, which ranked it first of five proposals: it is the
cheapest row on the board that adds a product property rather than a fix, and
it owns exactly one new file, so it is parallel-safe against everything else.

**Evidence — nearly all of it already exists.**

The pure crate host-builds with no GPU stack (invariant 1), which is what makes
a native binary trivial: there is nothing to strip. The precedent is
`crate/examples/dump.rs#fn main` — 46 lines, arg parsing straight from
`std::env::args_os`, and an exit-code contract stated in its own header (0
dumped, 1 unreadable file, 2 wrong args). Its choice of an *example* over a
`[[bin]]` is argued in that header too; follow it.

The checks are library calls already:
`crate/src/model/document.rs#pub fn validate` returns the model issues, and
`crate/src/kernel/topo/validate.rs#pub fn validate_solid` returns the defects,
with the invariant catalogue and the known blind spots written out in that
file's module header. The loader is
`crate/src/persist/file.rs#pub fn decode`, which already runs both validators
as its last gate — so `check` is largely a matter of *reporting* what `decode`
already computes, plus running the solid check over a document that loaded.

Every exporter is a one-call function over a snapshot:
`crate/src/persist/export/dxf.rs#pub fn export_dxf`,
`crate/src/persist/export/gltf.rs#pub fn export_glb`,
`crate/src/persist/export/ifc.rs#pub fn export_ifc`,
`crate/src/persist/export/obj.rs#pub fn export_obj` and
`crate/src/persist/export/stl.rs#pub fn export_stl`.

The claim this makes purchasable is measured, not marketing: the IFC exporter's
volumes provably equal the kernel's own divergence-theorem volumes, asserted in
`crate/src/persist/export/ifc.rs` — the check and the deliverable are the same
math.

**What done looks like.**

1. `cargo run --example check -- model.aurora` prints the findings and exits
   with a code a CI job can gate on. Zero findings, zero exit.
2. `--export <ifc|glb|obj|stl|dxf>` writes the deliverable from the same load.
3. A **damaged** file is reported, not panicked on.
   `crate/src/persist/dump.rs#pub fn dump` walks hostile bytes reporting damage
   in place, and `crate/examples/dump.rs#fn main` exits 0 even for a document
   the loader refuses, because dumping succeeded. Decide the equivalent for
   `check` and **write the contract in the file header**, as `dump.rs` does.
4. Tested. An example is still code, and the exit-code mapping is the thing
   that will silently rot, so assert it. A frozen fixture already exists under
   `crate/src/persist/fixtures/`.

**What it must not do.**

- **No new dependency** — not for arg parsing, not for coloured output. D22 is
  absolute, and the parallel-development rules say the pure crate stays glam +
  bytemuck + log. `crate/examples/dump.rs#fn main` parses its args with the
  standard library and that is the whole precedent you need.
- **Do not turn it into a `[[bin]]`** without saying why; `dump.rs` already
  argued the other way, and a second front door to the same crate is a
  packaging decision, not a convenience.
- **Do not change any library it calls.** The row owns
  `crate/examples/check.rs` and nothing else. If
  `crate/src/model/document.rs#pub fn validate` needs a wider return type to
  say something useful, that is a finding to report and a row to file — not an
  edit in this one.
- **Version the output early.** The moment anyone scripts it, the flag names
  and the exit codes are a compatibility surface (invariant 8): reject a form
  you are unsure of now rather than accept it and be unable to remove it.

**The extension it leaves room for (D12).** `PERSISTENCE.md`'s **P10** names a
native translation service reusing `persist/` compiled natively; this binary is
its seed, and IFC *import* — still unfiled — becomes another input to the same
loop. Keep the load, the check and the export three separable steps and that
stays additive.

#### What shipped, and the four decisions the brief left open

`crate/examples/check.rs`, plus a four-line `[[example]]` stanza in
`crate/Cargo.toml` — the second file was **added to this row and waived against
`SETUP-3`/`TOOL-6`** rather than edited quietly, because it is the only way the
brief's "Tested" requirement can be met (see 2 below). `load`, `findings` and
`export` are three functions with no pipeline between them, which is the P10
seam above.

1. **A damaged file is exit 3, the opposite of `dump`.** `dump.rs` exits 0 for a
   document the loader refuses because *dumping* succeeded; `check`'s product is
   the verdict, so a model that will not open must turn a CI step red. The full
   contract — 0 sound, 1 unreadable/unwritable, 2 wrong arguments, 3 findings,
   4 sound-but-export-refused — is the table in the file header, as the brief
   asked.
2. **The row title's "exits with the finding count" is not implemented, and the
   brief is why.** Its own "done looks like" says "exits with a code a CI job can
   gate on. Zero findings, zero exit", and the count cannot be the status: an exit
   status is eight bits, so 256 findings would exit **0** (the wrap
   `persist::wire::put_count` refuses a long list to avoid), and counts 1 and 2
   would collide with "cannot read the file" and "wrong arguments". The count is
   printed on the last line instead — where `dump.rs` puts its verdict.
   Cargo's `test` flag for an example **defaults to false**, so a
   `#[cfg(test)] mod tests` in `examples/*.rs` is compiled by nothing and
   silently does not exist — D40's failure mode arriving through a cargo
   default. Measured 2026-08-12 with a probe example whose test panicked and
   never ran. Hence the stanza; the alternative was a `crate/tests/` file, which
   is a *wider* ownership reach for the same result.
3. **Reserved rather than accepted** (invariant 8, and the brief's last bullet):
   `--export <fmt>` and `--out <path>` are given together or not at all — there
   is no derived output name, so nothing overwrites a file nobody typed;
   `--out -` (binary to stdout) is refused; `--export=obj` is refused so that
   accepting the joined form later stays compatible; an **existing** `--out` path
   is refused rather than clobbered, with `--force` named as the extension that
   would relax it. `gltf` is not an alias for `glb` — different files.
4. **The export runs only over a document with zero findings**, so damage is
   never laundered into a second format that cannot describe it.

**What the next agent should know.** `Document::validate` returns `ModelIssue`,
which has **no `Display`** — the report prints it with `Debug`, which is the only
thing available from outside the crate. That is the "finding to report" the brief
predicted, filed as **`IDEA-213`** rather than a task row: the fix is one `impl`
beside the enum, but `crate/src/model/document.rs` is owned by ten done rows and
by live `5.2`, so it is nobody's to slip in.
`crate/src/persist/error.rs#impl fmt::Display for LoadError` already ships the
same arena dump inside a user-facing message. And note the standing
redundancy: because `persist::file::decode` already runs both validators as its
last gate, a file that opens at all reports zero findings today. `findings()`
earns its place by reporting **all** of them where `decode` stops at the first,
and by being the check that does not move the day a document arrives from
somewhere other than `decode` (P10, an importer).
