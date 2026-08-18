### TOOL-508 -- Relay History::truncation() to the chrome after a recording command: the TOOL-326 byte gate (and TOOL-503's snapshot gate after it) leave a typed HistoryTruncation at History::truncation() that nothing reads -- surface its sentence once per truncating command through the notice channel (direct push sites in gumball.rs/objects.rs relay too), so the user learns undo depth shrank when it happens instead of at the next UndoLimitReached

Filed by sundog.20260818-081435-ffe on 2026-08-18 via `task.sh file` (TOOL-98),
out of TOOL-326's one seam left open.

**The evidence.** `History::push` (crate/src/command/history.rs) now evicts
oldest records past the heightfield byte budget and leaves a typed
`HistoryTruncation` at `History::truncation()` — a pull slot, deliberately
not a return value (~24 statement-position `push` call sites; an `Option`
return trips `unused_must_use` in files TOOL-326 did not own). Its own doc
says the reader is "the caller that just recorded a command": today no such
reader exists. `commands.rs` drives dispatch and formats what the user sees;
`crate-wasm/src/wasm_api/gumball.rs#fn end_gumball_drag`, `objects.rs`
(7 sites) and `crate-wasm/src/wasm_api/document.rs#fn adopt_drawing` call
`push` directly for drags, imports and panel edits, which can truncate the
same way. Until something reads the slot, a user whose undo depth shrank learns
it only when a later undo refuses `UndoLimitReached` — the silent-loss shape
TOOL-326's brief called the point of the notice.

**What done looks like.** After any operation that records (command
completion via the runner, or a direct `push` site), a truncation notice is
read from `History::truncation()` and surfaced once through the chrome's
notice channel in the styling the TOOL-275 precedent settles (a notice is
not a record, not an error). No polling loop: the read rides the existing
per-operation reply path. `HistoryTruncation::to_string()` is the sentence —
do not re-derive it in JS (invariant 6: chrome is thin).

**What it must not do.** Must not move the notice into a `push` return value
(the call-site survey above is why the slot is a pull). Must not debounce or
accumulate notices across operations — the slot is overwritten per push by
design, and one sentence per truncating operation is the contract. Must not
edit history.rs (TOOL-503 owns the ring next) beyond reading the public API.
Ordered behind TOOL-503 (its snapshot gate is the volume producer of
truncations; relaying before it lands would wire against half the events)
and behind TOOL-415/TOOL-418 (same file, dispatch refactors land first).

**The extension it leaves room for (D12).** TOOL-503's snapshot-byte gate
reuses the same `HistoryTruncation` slot, so this relay needs no edit when
it lands — that is why the relay reads the slot generically rather than
matching on terrain wording.
