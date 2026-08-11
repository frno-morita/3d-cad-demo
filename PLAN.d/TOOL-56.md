### TOOL-56 — split `wasm_api.rs`: the pure half moves out (filed from the 2026-08-09 general evaluation pass) — done 2026-08-11

**Evidence.** `crate/src/wasm_api.rs` is ~3,700 lines and named by seven of
the eight rows in the current blocked chain — the chain *is* file contention,
not logic (measured in the 2026-08-09 evaluation). It is also the one module
no host runner compiles (D40), so its logic accumulates untested: `IDEA-162`
(save-head composition) and `IDEA-164` (`draw_curves`' closing side) both name
specific stranded lines. `2.1b` set the precedent and the destination pattern:
pure bookkeeping moved to `crate/src/geometry/objects.rs`, `scene.rs` kept the
GPU half, callers changed by zero lines.

**What done looks like.** `App`'s geometry-shaped pure logic — the overlay
producers (`crate-wasm/src/wasm_api/draw.rs#fn rebuild_overlay` and the three `draw_*`
functions' math), the `DocumentSolid` sync/adoption bookkeeping, selection
resolution — lives in a host-compiled module under `crate/src/geometry`
(claimer names the file; `lib.rs` stays closed, so the module registers
through `geometry/mod.rs`), with `#[cfg(test)]` beside it and `IDEA-164`'s
closing-side rule pinned by a test. `wasm_api.rs` keeps `#[wasm_bindgen]`
shims, the `RefCell` plumbing, and everything that genuinely names the
DOM/GPU. Future wasm_api rows shrink their footprint accordingly.

**Must not.** Do not move persistence-shaped logic (`IDEA-162`'s head
composition) into `geometry/` — wrong layer; it stays put and its idea row
stays open until `crate/src/persist` is uncontended. Do not re-open `lib.rs`
(that is `SETUP-3`'s alone). Do not change any exported signature — this is a
move, and the chrome must not notice it. `SETUP-3`'s crate split is
complementary, not this row: it moves the *manifest* boundary; this row moves
*logic* across the existing one, and doing it first shrinks what SETUP-3 must
carry.

**D12 room.** The named extension is `PERF-1`: the skip-on-revision-stamp
logic lands in the moved producers, host-testable, instead of in the monolith.

**Dep widened 2026-08-09 (usability evaluation, user-directed):** `2.11`
added — the usability tranche (`F6b`, `2.9`, `2.10`, `4.5`, `2.8`, `2.11`)
lands on `wasm_api.rs` before this split so the move carries the finished
producers, and `F6b` no longer waits on `PERF-1`. Contention order only.

**Layout note added by `TOOL-64`, 2026-08-11.** The file this row was written
against no longer exists: the boundary is `crate-wasm/src/wasm_api/`, ten per-domain
modules, and this row now owns the whole directory. That makes the work
narrower rather than wider — the pure half this row extracts is already
gathered: every overlay producer (`sync_scene`, `rebuild_overlay`, the four
`draw_*`) is in `crate-wasm/src/wasm_api/draw.rs`, which names **no** GPU or DOM
symbol at all today (it reaches the stack only through `scene`), so it is the
one boundary file that could move behind the purity line more or less whole.
The state it reads is `crate-wasm/src/wasm_api/app.rs`'s `App`, whose fields are
`pub(super)`; whatever moves out needs those as arguments, not as field
access. Do not re-partition the directory — that was `TOOL-64`'s call, and the
dep prune (`TOOL-68`) is keyed to it.

**Dep audit 2026-08-11 (`TOOL-68`), the prune that layout note anticipated.**
This row's own edges are unchanged and all three are **kept** by construction:
owning `crate-wasm/src/wasm_api/` whole means every row under it overlaps this one,
so `2.8`, `2.11` and `2.12` are file locks, and the transitive reach they carry
now covers `1.9`, `2.9`, `2.10`, `4.5`, `4.6`, `4.7`, `0.7d`, `3.11`, `F6b` and
`F7a` — checked, not assumed. The 2026-08-09 "Contention order only" rider on
`2.11` is therefore obsolete in its reasoning and right in its conclusion. One
edge arrived: `1.10` now depends on this row directly, having depended on
`PERF-1` for the same `wasm_api.rs` ordering.

**A helper was duplicated inside the directory you own (left by `1.9`,
2026-08-11; hoisted 2026-08-11 by this row).** `pointer.rs`'s `set_value` was a
byte-for-byte copy of `objects.rs`'s, and it had to be: plain objects need a
writer, `objects.rs`'s was private to its module (`TOOL-64` gave each domain its
own), and the name is not free to change either —
`crate/tests/purity.rs#PLAIN_OBJECT_WRITERS` is the literal list the
interface-versus-builder gate scans for, so a writer called anything else makes
every key it sets read as declared-but-never-written. It now lives once, at
`crate-wasm/src/wasm_api/mod.rs#fn set_value`, as `pub(super)` beside the shared
refusal helper.

## What shipped (2026-08-11)

The pure half is `crate/src/geometry/draw.rs`, registered through
`geometry/mod.rs` with `lib.rs` untouched. It holds `DocumentSolid` and its
display mirror, `solid_placement`, `document_bounds`/`retarget_origin`, the
adoption scan, `sync_objects`, the two outline producers (as `Frame`, so the
pair that must agree is one walk with a predicate), `draw_curves`, and the
selection resolution the entry list answers (`entry_for`, `holds_object`,
`entry_corners`) — with **18 host tests** beside them, including the frame-level
pin `IDEA-164` asked for (a closed polyline draws four sides, not three).

Everything is generic over `ObjectStore<M>` rather than `Scene`, and the one
line a host cannot run — the mesh upload — is a closure the boundary supplies
as `Scene::add_mesh` closed over the wgpu device. `wasm_api/draw.rs` keeps the
frame composition, the two pointer/widget producers (`draw_preview`,
`draw_gumball`, which reach `command::acquire`'s screen helpers — `geometry`
sits below `command`, and `pick` already depends on `geometry`, so importing
back would make the layering a cycle), and one `App` destructure per producer.
`crate-wasm/src/wasm_api/` went 7,532 -> 6,991 lines.

**One edit outside this row's `files:`, and it is disclosed rather than
silent.** `crate-wasm/src/scene.rs` re-exported `ObjectDesc` for the boundary's one
consumer, which is now on the pure side; a private module's unused `pub use` is
a warning, and the wasm clippy leg is `-D warnings`, so the name was dropped
from that list (the same maintenance its own doc comment already prescribes for
`Object`). `SETUP-3` owns the file and depends on this row, so it cannot have
been in flight. No other file outside `crate-wasm/src/wasm_api/` and
`crate/src/geometry/` was touched, `PLAN.d` citation repairs aside.

**Left for `PERF-1` deliberately**: the producers now take their inputs
explicitly, so the revision stamp gates `Frame::outline` and `sync_objects`
from the pure side, host-testable, exactly as the D12 note above reserved.
