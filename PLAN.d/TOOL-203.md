### TOOL-203 -- Persist Document::sections in .aurora saves: TOOL-152 landed the section list in memory only (from_parts drops it), so a save/reload silently loses every stored cut -- encode name+CPlane pairs beside stored_frames

Filed by flicker.20260814-181205-1e7 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

**What done looks like.** The observable condition, not a vibe.

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.

---

**Note from TOOL-196 (sundog.20260815-141720-4f7, 2026-08-15), landed on the
dep you already carry.** TOOL-196 added `Document::curve_mint_stamps` and
`heightfield_generation` — the contour-staleness seam — and deliberately
**did not persist them**: the stamps are session provenance, not content
(`document_revision`'s PERSISTENCE.md §4.3 call), so `from_parts` starts the
generation at 0 with the stamp map empty, and a decoded document's parented
contours must read *fresh* — exactly the state they were saved in. The
re-derivation is already wired: `set_curve_site`'s `Some` arm stamps at the
current generation, and the decode loop over `curve_owners`
(`take_curve_owners` → `document.set_curve_site(curve, Some(site))`) restores
each edge through that arm — so a decode-at-0 re-stamps every restored
contour at 0 with no codec change needed. What is NOT yet pinned is the
contract itself: add a round-trip test in `crate/src/persist/tests.rs`
(a saved document whose parented contour was fresh decodes with
`curve_is_stale == false` and `validate()` empty), so the day someone moves
the stamp write out of `set_curve_site` the decode path fails a test rather
than silently saving documents whose contours all read stale.
