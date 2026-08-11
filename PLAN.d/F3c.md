### F3c — an opened document autosaves under its OWN identity (promoted from `IDEA-167`, 2026-08-11) — done 2026-08-11

**Evidence.** `src/lib/aurora/state.svelte.ts#mintStorageId` says it in its own
doc comment: "the boundary has no `documentId()` accessor, and parsing the
bytes to find it would make the chrome a second parser", so every *opened*
document is keyed in the store by sixteen random bytes minted at open time.
Three call sites do it — `openDocument` (the picker), `openBytes` (drag-drop)
and `#openOnBoot`'s `restore` hook — each `#rekeyStorage(mintStorageId(), 1)`
straight after `#adopt`. `crate-wasm/src/wasm_api/document.rs` holds the true
id in `App::head.document` and exports no reader for it; `newDocument` is the
one path where the store key and the identity inside the bytes agree, because
the chrome minted both.

Three consequences, all in `F3`'s own machinery:

1. Two opens of one file are two lineages, so the recovery offer
   (`src/lib/aurora/persistence.ts#findRecovery`, newest-autosave-per-`documentId`) can offer
   the *older* of two sessions' work on the same drawing.
2. The Web Lock is taken on the surrogate
   (`src/lib/aurora/state.svelte.ts#acquireDocumentLock` via `#rekeyStorage`), so two tabs
   with the same file open both believe they are the single writer — the guard
   `F3` installed cannot fire for the case it most matters in.
3. The store key diverges from the §4.3.6 identity in the bytes, which §7.3
   names as the key a future document service is addressed by.

**What done looks like.** `Aurora::documentId()` crosses the boundary and the
three open paths key storage by it, so opening a file twice reaches one
lineage and one lock. The **revision must continue that lineage**, not restart
at 1: `findRecovery` skips a candidate whose newest explicit save outranks its
newest autosave, so an opened document writing revision 1 into a store that
already holds revisions 1..7 for that id both overwrites a stored revision and
makes its own work unrecoverable. Take the newest revision the store lists for
the key and mint after it, the way `#recoverFromStore` already does. The stale
sentences in `src/lib/aurora/state.svelte.ts#mintStorageId` and
`src/lib/aurora/persistence.ts#interface RevisionStamp` go with the gap they describe.

**Sixteen bytes cross, not text.** `newDocument(id: &[u8], now_ms)` already
takes the identity as bytes; handing it back as bytes keeps one representation
at the boundary, keeps `hexId`'s existing key format byte-identical (so no
lineage born before this row is orphaned by it), and leaves the canonical
dashed text where it is tested and belongs — `DocumentId`'s `Display`, for
logs and people (§7.3). A boundary returning text would force the chrome to
un-parse it to get bytes back for a future content-addressed key. `undefined`
for a document with no identity yet: `App::head` starts at `DocumentId::NIL`
(`crate-wasm/src/wasm_api/app.rs`) and `encode` refuses that, so the accessor must be able to say so
rather than hand out sixteen zeros.

**Must not.** Do not parse the bytes in TypeScript — layer C's rule
(PERSISTENCE.md §7.1), and the whole reason this is a boundary getter. Do not
change the store's key *format* (lowercase 32-char hex, `hexId`): documents
born in this app are already keyed that way and must keep their lineages. Do
not touch autosave semantics (`F3a`: an autosave is not a save), the
adopt-as-modified argument (`F3b`), retention or eviction policy. Do not add a
`#[cfg(test)]` module in the wasm-gated file (D40) — what is testable here is
pure: the correspondence between `DocumentId::as_bytes` and the canonical text
the log prints, which is what makes the OPFS directory name and the log line
identifiably the same document. Leave the surrogate mint in place as the
honest fallback for the one case with no answer (no core attached, or the
store cannot be listed) rather than keying a document by a guess.

**D12 room.** The accessor is the read half of §7.2/§7.3's content-addressed
future: a service that addresses documents by id needs exactly this fact at
exactly this boundary, and bytes are the form that can still become either
canonical text or a binary key. Nothing else claimed.

**Shipped as `Option<Vec<u8>>`, which is `Uint8Array | undefined` in the
chrome.** `crate-wasm/src/wasm_api/document.rs#pub fn document_id` reads
`App::head.document` and answers `undefined` for `DocumentId::NIL`, so the one
document that has no identity — the empty `App` before boot finishes — is
distinguishable from one that has, rather than being handed sixteen zeros the
format reserves. The file's existing byte-checker was renamed
`checked_document_id` in the same breath: with a read half beside it, two
functions called `document_id` in one file is a sentence a reader has to
disambiguate.

**The continuation, not just the key, is what makes it a fix.** All three
opening doors —
`src/lib/aurora/state.svelte.ts#async openDocument`,
`openBytes` and `#openOnBoot`'s `restore` hook — now call
`#rekeyToOpenDocument`, which keys by `documentId()` and mints
`newestRevision(...) + 1`. Keying by the true id *without* that would have
been a regression: a file re-opened into a store that already holds its
revisions 1..n would overwrite revision 1 and then lose the recovery race in
`findRecovery`, which skips a lineage whose newest explicit save outranks its
newest autosave. `newestRevision` is `persistence.ts`'s so that
`#recoverFromStore` — which was already doing exactly this, inline — and the
three new callers cannot drift.

**Each door lists the store BEFORE it adopts**, so no `await` sits between the
document changing and its key following: an autosave landing in that window
would write the new document's bytes into the previous document's lineage.
`fileBusy` and the boot ordering both already close that window; the statement
order means neither has to be relied on.

**No Rust test covers the accessor, and cannot** — `App` is behind
`#[cfg(target_arch = "wasm32")]`, where D40 bars a `#[cfg(test)]` module. Two
host gates do cover its edges: `crate/tests/registry_reachability.rs`
(`TOOL-53`) fails if the export has no chrome caller, and
`crate/src/persist/head.rs`'s new
`a_document_id_prints_the_bytes_it_carries` pins the correspondence the chrome
now depends on — the storage key is the hex of `as_bytes`, every log line and
§7.3 address is `Display`, and nothing else in the repo compares the two. The
browser behaviour itself — two opens of one file reaching one lineage and one
lock — is argued from the code, not observed; this repo has no runner that
could observe it.
