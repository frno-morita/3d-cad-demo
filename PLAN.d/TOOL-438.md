### TOOL-438 -- Hydrate derived elements on load: a decoded parametric element arrives with solid() == None (7.2 stores the recipe, never the geometry), and adopt_file never regenerates, so a loaded parametric wall renders empty until the first replace_recipe -- TOOL-295's run already hydrates through Document::regenerate_element before replaying (its Unhydrated refusal), and the seat should do the same in adopt_file; a NoRecipe element (every v1 file) stays empty by design

Filed by umbra.20260818-054405-8aa on 2026-08-18 via `task.sh file` (TOOL-98)
while finishing TOOL-295, which hit the same hole from the headless side and
had to close it for itself.

**The evidence.** `crate-wasm/src/wasm_api/document.rs#fn adopt_file` installs
the decoded snapshot and calls `adopt_document_solids`, which draws "exactly
what the loaded document references" — and a decoded derived element
references nothing: `persist/doc.rs` stores the *recipe* inside the
provenance arm and never the geometry (TOOL-437 is the encoder half of that
rule). `grep regenerate crate-wasm/src` finds no call to
`Document::regenerate_element`, so a loaded parametric element renders empty
until the first `replace_recipe` rebuilds it. TOOL-295's
`crate-service/src/run.rs` closes exactly this hole for a headless consumer
before replaying — filter derived-and-solidless, `regenerate_element` each,
skip `NoRecipe` (every v1 file decodes to it), refuse the rest by name — and
its comment names this row.

**What done looks like.** `adopt_file` regenerates every derived element
carrying no solid after adopting the snapshot, before the scene scan, so a
loaded parametric wall renders at load. A `NoRecipe` element stays empty (the
v1 decode state — there is nothing to replay, and inventing geometry would
be a solid the document never held). A rebuild refusal surfaces through the
usual error channel naming the element; it does not abort the load — the
rest of the document is still the user's work.

**What it must not do.** Do not regenerate unconditionally: a derived
element *with* a solid (a mid-session state, a `replace_recipe` product) is
already current, and a blind rebuild doubles the load cost of every save.
Do not move the hole: the fix is the seat-side mirror of run.rs's hydration,
not a shared helper — one caller is wasm-gated, the other is a service, and
the shared shape is two lines long. TOOL-437 (the encoder) is a dep because
a load-then-save cycle writes what this row rebuilt, and the encoder must
not write it back.

**The extension it leaves room for (D12).** None — defect repair. The
performance question it raises (a load regenerating a thousand parametric
elements) is the tess-cache's to answer when parametric documents are common,
not a reason to load geometry-less elements today.
