### TOOL-120 — `dump` reports no stored named frames … done 2026-08-13

Filed 2026-08-12 by `skyglow.20260812-192757-f1f`, finishing `TOOL-106`.

**The evidence.**

`crate/src/persist/dump.rs` prints the decoded document field by field —
`report.field("levels", …)` then every level, `"elements"` then every element,
`"curves"` then every curve (`crate/src/persist/dump.rs#fn document`). Since
`TOOL-106` the `DOC ` chunk also carries a trailing block of stored named frames
(**D85**), and nothing in the report mentions it: a file whose stored frames are
the problem dumps as though it had none.

That matters more here than in an ordinary reader, because `F1c` built this tool
precisely to read files that **do not open** — the one reader in `persist` that
reports a refusal instead of obeying it. A block that refuses the whole file
(`LoadError::Refused { part: Part::NamedFrame }`, a repeated or unsorted name, a
skewed axis triple) is invisible in the dump that is supposed to explain it.

**What done looks like.**

1. The document section reports a `stored frames` count and, per entry, the name
   and enough of the frame to tell two planes apart — the existing per-level and
   per-element lines are the format to match, not to invent a second one.
2. The dump of a file whose stored-frame block is malformed still says what it
   could read, in the tool's existing style (it reports refusals rather than
   propagating them).
3. A test in `dump.rs`'s own module in the shape of the ones already there
   (`field_of(&report, "levels")`), over a document carrying a stored frame.
4. `pnpm test:core` green.

**What it must not do.**

- **Do not change the codec or the model.** `crate/src/persist/doc.rs` and
  `crate/src/model/document.rs` belong to `TOOL-119` after this row is filed;
  everything this row needs is already public
  (`Document::stored_frames` yields `(&str, CPlane)`).
- Do not make the dump refuse anything: it is the reader that reports rather
  than obeys, and that is the property `F1c` exists for.
- Ownership: `crate/src/persist/dump.rs` alone.

**Ordering.** `F1e` was filed over the same file within the same minute (the
dump still reports the topology-only feature counter), so this row depends on it
— two rows over one file, and this one is the later, smaller edit.
