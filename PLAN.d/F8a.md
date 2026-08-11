### F8a — `aurora-check`: the kernel's own validator as a headless binary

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
