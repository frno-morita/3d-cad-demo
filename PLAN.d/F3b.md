### F3b — a recovered autosave adopts as MODIFIED (promoted from `IDEA-177`, 2026-08-09) — done 2026-08-09

**Evidence.** Every byte source funnels through `#adopt` in
`src/lib/aurora/state.svelte.ts`, which calls `loadDocument`;
`crate-wasm/src/wasm_api/document.rs#fn adopt_file` then calls `mark_saved`. Right for the
File-open picker — the on-disk file IS the just-loaded bytes. Wrong for
`#recoverFromStore`: the recovery offer exists precisely because the autosave
is NEWER than the last explicit save (`findRecovery`'s rule), yet the restored
document boots with no dirty dot and a quiet `beforeunload` — the exact
failure `F3a` closed for the live session, reproduced one boot later. The
function already records the half of it it could see: "Restored bytes carry
no writable handle; the next Save asks where to put them" — Save-as works,
but nothing tells the user a Save is owed. Drag-drop (the `#adopt({ name,
bytes })` call in the drop handler) is the secondary case: bytes with no
writable handle either.

**What done looks like.** A recovery-accepted document reports
`isModified() == true` from boot — dot up, `beforeunload` armed — until the
next explicit save. The boundary gains adopt-as-modified: an argument on
`loadDocument`, or a separate `markModified` export; decide and record which
(a new export needs a `src/` caller or `TOOL-53`'s reachability test fails —
the recovery branch IS that caller). `#adopt` takes a per-source flag;
`#recoverFromStore` passes modified; the picker path keeps adopting clean.
Decide the drag-drop source deliberately and record it: no-handle argues
modified, bytes-match-the-dropped-file argues clean — `F2`'s brief holds the
drop semantics.

**Must not.** Do not just skip `mark_saved`: `saved` would then baseline
against the PREVIOUS document's state, and `isModified` must read true for
the honest reason — there is no known-saved state to compare against — not by
diffing garbage; a flag beside the baseline is the likely shape. Do not touch
`#storageId`, the lock, or recovery's newest-wins rule (`IDEA-167`'s
territory, still open). Do not touch `crate/src/persist` or autosave
semantics — both stay `F3a`'s. Ordered ahead of `3.9` (dep edge there), so
the data-integrity fix does not queue behind a HiDPI radius.

**D12 room.** `IDEA-167`'s `documentId()` accessor lands beside this seam
later; keep the adopt path's signature change minimal so a second boundary
fact can cross without a rewrite. Nothing else claimed.

**Shipped as an argument, not a second export.** `loadDocument(bytes, adopt)`
takes a `crate-wasm/src/wasm_api/mirrors.rs#pub enum Adopt` — `Saved` or `Modified` — and
hands it to `crate-wasm/src/wasm_api/document.rs#fn adopt_file`. The brief left the choice
open; the argument won because **adoption and the baseline it leaves are one
fact**, and a `markModified` export beside the load is two calls that can be
half made — a future byte source that loads and forgets the second call
reproduces this exact defect silently. It is an enum rather than a `bool` for
`SnapKind`'s reason: the call site reads `Adopt.Modified` rather than a
positional `true`, and a third arrival with its own answer (a template, an
import that opens untitled) is a variant rather than a second flag every
existing caller must pass. Not a D29 mirror — there is no pure declaration
behind it, because *which* of the two a byte source is is a fact about the
chrome's door, not about the document.

**The baseline became `Option<Snapshot>`, which is stronger than the flag the
brief expected.** `crate-wasm/src/wasm_api/document.rs#fn is_modified` is now
`self.saved.as_ref() != Some(&self.state)`: one comparison, no special case,
and `None` — "no saved state exists" — is unequal to every document, so a
recovered autosave reports modified from boot and keeps reporting it if the
user undoes back to the recovered state, which is correct because no file
holds it either way. A flag beside a retained baseline would have left the
*previous* document's snapshot in the field for any later reader that forgot
the flag; an absent baseline cannot be diffed against garbage at all. The next
explicit save puts a baseline back through `mark_saved`.

**The four byte sources, decided one by one** in
`src/lib/aurora/state.svelte.ts#adopt(picked: PickedFile, adopt: Adopt)`, which
now takes the answer as a required parameter so a new source cannot inherit a
claim nobody made for it:
the File-open picker and the boot `restore` hook adopt `Saved`;
`#recoverFromStore` adopts `Modified`. **Drag-drop adopts `Saved`**, which the
brief asked to be decided and recorded: the no-handle reading is a question
about where the next Save *goes*, and `#files.forget()` already answers it,
while `isModified` answers whether the document differs from the file it came
from — and for an untouched drop it does not. A dirty dot there would prompt
on close for a user who has lost nothing, which is how a close prompt stops
being read.

**No Rust test covers this, and cannot.** `App` lives in the
`#[cfg(target_arch = "wasm32")]` boundary module, where D40 bars a
`#[cfg(test)]` module — the same constraint `TOOL-50`/`TOOL-53` were built
around. What the host does check is that the export still has a chrome caller
(`crate/tests/registry_reachability.rs`), and the arity change is caught by
`svelte-check` against a freshly built `pkg/` — run in this session, 0 errors,
beside 1209 tests, clippy, fmt and the wasm32 check. **Nothing exercised the
browser**: that a recovered document shows the dot and arms `beforeunload` is
argued from `isModified`, not observed, and this repo has no runner that could
observe it.

