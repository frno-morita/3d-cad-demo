### TOOL-211 -- Round-trip test for persisted sections preserving insertion order and duplicate names: decode(encode(d)) == d with two same-named sections stored out of alphabetical order -- pins the Vec semantics that distinguish the sections arm from stored_frames, so a later tidy-the-two-arms refactor cannot silently impose BTreeMap order on sections (eval panel 2026-08-14, kernel N2)

Filed by skyfire on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-206 persists `Document::sections` with semantics that
deliberately diverge from stored_frames: Vec insertion order preserved,
duplicate names encoded verbatim
(`crate/src/model/document.rs#fn sections`), where stored_frames is a
`BTreeMap` refusing repeats (`crate/src/persist/doc.rs#fn put_stored_frames`).
A later "tidy the two codec arms into one helper" refactor could silently
impose BTreeMap order on sections and break the export's layer order with no
test noticing.
duplicate names encoded verbatim (`crate/src/model/document.rs#fn sections`),
where stored_frames is a `BTreeMap` refusing repeats
(`crate/src/persist/doc.rs#fn put_stored_frames`). A later "tidy the two codec arms into
one helper" refactor could silently impose BTreeMap order on sections and
break the export's layer order with no test noticing.

**What done looks like.** A `persist/tests.rs` representative-document case
stores two same-named sections out of alphabetical order and asserts
`decode(encode(d)) == d`. The test fails if either arm's ordering or
duplicate handling is unified with the other's.

**What it must not do.** Test-only row: no codec changes (TOOL-206 owns
those), no new document API. If TOOL-206's encoding changes shape, this test
changes with it — the pin is the *semantics*, not the byte layout.

**The extension it leaves room for (D12).** None — a regression pin. The
simpler design wins.
