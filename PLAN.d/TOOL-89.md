### TOOL-89 — doc comments that describe code which no longer exists — done 2026-08-11

Promoted from **IDEA-191**, **IDEA-200**, **IDEA-204** and **IDEA-199** by the
ideas pass of 2026-08-11 (`keogram2.20260811-185129-179`). They are one job:
every one of them is a doc comment that a reader will believe and be wrong.
They were four rows only because, when each was filed, the files belonged to a
dozen different live rows; the board is now entirely done, so a single sweep
can own them without a foreign-claim collision — which is exactly the blocker
IDEA-191 named ("No single row can fix it").

**Evidence** (re-measured 2026-08-11 against the tree, read-only):

1. **`wasm_api.rs` does not exist** — neither `crate/src/wasm_api.rs` nor
   `crate/src/wasm_api/`. TOOL-64 split it; the boundary is
   `crate-wasm/src/wasm_api/` (`mod.rs`, `commands.rs`, `objects.rs`,
   `document.rs`, …). **38** doc comments across **17** files still name the
   dead path, 30 of them in `crate/src` and `crate-wasm/src`. They are
   *pointers*, not history: "`wasm_api.rs`'s `DEFAULT_COLOR` grey"
   (`crate/src/model/element.rs#pub const fn color_override`,
   `crate/src/geometry/objects.rs#pub fn from_element`), "Mirrored in
   `wasm_api.rs` for the JS boundary" (`crate/src/camera.rs#pub enum
   Projection`), "`wasm_api.rs` builds the scene from here"
   (`crate/src/geometry/seed.rs`, module header), "`draw_curves` in
   `wasm_api.rs`" (`crate/src/model/curve.rs#pub fn segments`).
 2. **Two headers instruct the reader to call functions 2.13 deleted.**
    `crate/src/geometry/seed.rs` documents BOX and PRISM by their signatures —
    `crate/src/geometry/seed.rs#pub const BOX` reads "`addBox(x, y, z, width,
    depth, height)`" and `crate/src/geometry/seed.rs#pub const PRISM` reads
    "`addPrism(x, y, z, radius, sides, height)`", with the module header naming
    both again; `crate-wasm/src/wasm_api/mod.rs`'s D30 paragraph names
    `addExtrusion`'s footprint as "a `Float64Array`" — the boundary takes no
    coordinate slice at all now. cite:unchecked -- 2026-08-18, TOOL-414
    (ljosbaku): the reseed deleted both constants, so the two anchors no
    longer resolve; they are quoted here as the evidence this row was filed
    on, and the row's point stands — the headers they cite were the defect.
3. **`crate-wasm/src/wasm_api/commands.rs#fn follow_the_model` states a
   limitation 4.11 lifted**: it says "Document exposes no in-place curve
   mutation, so a moved curve is a new `DrawnCurveId`". `Document::curve_mut`
   and `DrawnCurve::transform` exist. The prune that paragraph justifies is
   dead for Move (still correct for undo). IDEA-204's consequence is the sharp
   one: the next editor reading it rebuilds a curve rather than transforming
   one, which is the defect 4.11 existed to fix.
4. **`crate/src/persist/export/mod.rs`** — the "Which format to reach
   for" table in its module header. The glTF row carries "names, class, IFC type, property sets,
   per-object nodes" and the IFC row "spatial structure, classes, psets,
   georef, stable GlobalIds". Both writers now export
   `Element::color_override` (F4a as materials, F6c as styles) and neither row
   says colour, so the one page you read to pick a format for a colour-coded
   delivery says the two formats that carry colour do not.

**What done looks like.**

1. Every citation of the dead `wasm_api.rs` path names a file that exists, or
   names the boundary without a path. Prefer the precise module
   (`wasm_api/objects.rs`) over the directory where the sentence is about one
   thing.
2. **History is left alone.** Some mentions are deliberately about the
   deleted file and are still true: `crate-wasm/src/wasm_api/mod.rs`'s header
   ("named `crate/src/wasm_api.rs` in their `files:` column, and the task
   graph"),
   `crate/tests/purity.rs#fn boundary_modules_are_exactly_the_modules_lib_rs_gates`
   ("`TOOL-64` split `wasm_api.rs` into ten such")
   — and in `crate-wasm/src/wasm_api/objects.rs` the paragraph that says the
   module "used to export three — `addBox`, `addExtrusion` and `addPrism`".
   A sentence in the past tense about a deletion is the record of that
   deletion. Read each site; do not run a blind replace.
   `crate/tests/purity.rs` is **excluded from this row's `files`** for that
   reason and because TOOL-90 owns it.
3. `seed.rs`'s BOX/PRISM headers and `wasm_api/mod.rs`'s D30 paragraph
   describe the boundary as it is. The `addBox`/`addExtrusion` strings inside
   `purity.rs` fixtures and `registry_reachability.rs`'s roster comment are
   test *data* and historical roster prose — judge them by rule 2, not by the
   name.
4. `crate-wasm/src/wasm_api/commands.rs#fn follow_the_model` states what is
   true after 4.11, and says why the prune it guards is still right for undo.
5. Both changed table rows in `export/mod.rs` name colour.
6. `pnpm test:core` and `pnpm lint:core` green. This row changes **no code**:
   a diff line that is not inside a comment or a doc string is out of scope.

**Must not.** Do not rename anything, do not move a module, do not "improve"
prose that is accurate, and do not widen `files`. Doc-only means the compiled
artefact is unchanged except for `///` and `//!` text and `//` asides.

**Ordering.** `deps: SETUP-3,F4d,4.11` is not decoration and not a retroactive
edge onto a done row: 18 files is a wide `files` column, it shares a path with
**51** other rows, and those three ancestors' transitive closure orders the
sweep against all 51 — so the graph needed no waiver at all. The reason it is
safe to hold a lock this wide is that every one of those 51 rows is already
done and the board is empty; it would not have been safe a day earlier, which
is the whole reason IDEA-191 sat unpromoted. Claim it while the board is quiet,
land it in one session, and do not let it sit open across other sessions'
filings — a wide lock's cost is measured in the tasks.d README (TOOL-68 made
two defect rows unfileable and burned TOOL-70/71/72).

**Room left (D12).** IDEA-191's real complaint is that nothing *sees* this:
`scripts/check_citations.sh` gates `PLAN.md` and `PLAN.d/` only, so 38
instances accumulated unobserved and the same class already happened once
(archived IDEA-113). Extending that checker to source doc comments is the
durable fix and is **not** this row — it needs its own row, owns
`scripts/check_citations.sh`, and would want this sweep landed first so it can
start green. Leave the sweep's result greppable (a citation of a real path) so
that row is a mechanical follow-on rather than a second archaeology.
