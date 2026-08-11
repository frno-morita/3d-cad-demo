### TOOL-90 — purity.rs's own self-test is perturbed with a token the boundary can hold — done 2026-08-11

Promoted from **IDEA-194** and **IDEA-205** by the ideas pass of 2026-08-11
(`keogram2.20260811-185129-179`). One file, one reviewer, two defects in the
gate that guards invariant 1 — and the first has already been paid for once, in
the wrong currency.

**Evidence** (re-measured 2026-08-11 against the tree, read-only):

1. `crate/tests/purity.rs#fn the_gate_would_catch_a_rename_in_the_real_boundary`
   proves the drift check
   works by perturbing the **real** boundary source: it replaces
   `readonly label: string;` with `readonly name: string;` and asserts the
   renamed field is then reported as not written. That assertion holds only
   while **no** boundary object writes a key called `name`. It is not a
   hypothetical: 1.8 added one, the test went red with
   `"a renamed real interface field was not reported"` — a message that names
   neither the perturbation nor the offending field — and the tree was returned
   to green by spelling a Level's name `label`. **A boundary field is currently
   named after a test fixture, and the source says so in as many words.** The
   doc comment on `crate-wasm/src/wasm_api/commands.rs#export interface
   LevelSummary`'s field reads: "`label` rather than `name`, for the boundary's
   own vocabulary … and because `crate/tests/purity.rs`'s rename self-test
   perturbs `label` into `name` on the real source, so a boundary key spelled
   `name` turns that test red without saying anything about this file." A
   second declaration matches the perturbed string too
   (`crate-wasm/src/wasm_api/objects.rs#export interface ObjectSummary`), and
   `str::replace` rewrites both, so the fixture is also perturbing more than it
   describes.
2. `crate/tests/purity.rs`'s module header argues *why* the f32-export scan is scoped to
   exported signatures, and does it over a worked example that no longer
   exists: "`wasm_api/draw.rs` holds `DEFAULT_COLOR: [f32; 4]` and a per-object
   color field". TOOL-56 moved both to `crate/src/geometry/draw.rs`, which the
   f32-export scan does not read at all. The check itself is unaffected; the
   *argument* for its scope now cites a file with no f32 in it, so the next
   reader of that header cannot verify the claim before changing the scope.

**What done looks like.**

1. The perturbation uses a token **no boundary key can ever hold**, so the
   self-test cannot be turned red by an honest boundary edit. A key that is not
   a valid identifier, or one carrying an obvious fixture marker, both work;
   what matters is that the property "no written key equals this" is
   structural, not a fact about today's boundary.
2. The self-test still fails for the right reason if the drift check is broken,
   and it is **watched fail** — perturb the checker, see the assertion fire —
   not merely observed to pass.
3. Its assertion messages name the perturbation and the field, so the next
   red is diagnosable from the output alone. The existing "the interface is no
   longer written the way this fixture perturbs" guard (`assert_ne!`) is the
   right idea and stays: keep an anchor check that fails loudly if the fixture
   stops matching real source.
4. **The boundary field named for the test is freed.** `LevelSummary`'s doc
   comment gives two reasons for `label` — the boundary's own vocabulary
   (`ObjectSummary.label` is already "what the model calls this thing") *and*
   this fixture. Once the perturbation cannot be tripped by a real key, the
   second reason is void and the comment must stop citing it, or it will keep
   constraining a file it has no business constraining. That edit is in
   `crate-wasm`, which this row does **not** own — `files` is one path on
   purpose — so **file a follow-up row** saying the fixture no longer
   constrains the name. Do not leave the finding unrecorded: it is the whole
   cost this defect charged.
5. The module header's worked example cites a file that actually holds the
   f32 it describes (`crate/src/geometry/draw.rs`), or the argument is restated
   without a worked example. Either way a reader can check it.
6. `pnpm test:core` and `pnpm lint:core` green.

**Must not.** Do not weaken the drift check to make the self-test easier — the
self-test exists to prove the check bites, and a fixture that passes against a
broken checker is worse than no fixture. Do not edit `crate-wasm` or any other
file: `files` is one path on purpose, and TOOL-89 is sweeping the neighbouring
doc comments. Do not delete the self-test.

**Room left (D12).** The failure mode here is a fixture whose validity depends
on a fact about production source. Where this file perturbs real source
elsewhere, the same trap is set; prefer perturbations whose invalidity is
provable from the fixture alone, and where that is impossible, say in the
assertion message which production fact the fixture is betting on.
