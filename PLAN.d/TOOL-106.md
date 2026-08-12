### TOOL-106 — the second named-frame source: a stored name-to-`CPlane` map, and the DOC chunk that keeps it

Filed 2026-08-12 by `narvik.20260812-162155-60b`, finishing `5.2`. **D83** is the
decision this row completes: `5.2` built the named-frame lookup as a *derivation*
over the levels and deliberately did not build a stored source, because nothing
could create one and nothing could save one.

**Evidence.**

`crate/src/model/document.rs#pub fn named_frames` yields `(&str, CPlane)` for
every level in elevation-then-name order and says in writing that "a named frame
that is neither a level nor derivable from one — a saved wall face, a section
plane — is a second source appended to this sequence". `PLAN.d/5.2.md` names the
same extension and instructs the row not to build it; `PLAN.d/6.1.md`'s planar
booleans are where a section plane first has a use.

The reason `5.2` could not simply add the field is measured, not aesthetic: a new
field on `Document` cannot reach
`crate/src/model/document.rs#pub(crate) const fn from_parts` without editing
`crate/src/persist/doc.rs`, which `5.2` did not own.
That constructor's own doc comment records what defaulting a field there costs —
`3.5`'s curve arena defaulted empty, and "the consequence was a save/load cycle
that dropped every drawn curve without a word", closed by `F1b`. This row owns
both files, so it can do it the way `F1b` did.

**What done looks like.**

1. `Document` holds named frames that are not levels, and
   [`Document::named_frames`] yields them alongside the level-derived ones
   behind the same lookup — callers of `named_frames`/`frame_named` (`5.1`,
   `5.4`) compile and behave unchanged.
2. The precedence rule for a name held by both sources is **stated and tested**.
   `5.2` left first-match-in-elevation-order; whichever way this row settles it,
   a duplicate must resolve identically after a clone, an undo and a reload.
3. `from_parts` takes the map as a parameter, so a later field is a compile
   error there and not a silent drop.
4. The DOC codec round-trips it: `decode(encode(s)) == s` under `Document`'s own
   `PartialEq` (PERSISTENCE.md §4.3.4), a stored frame rebuilt through
   `crate/src/cplane.rs#pub(crate) fn from_parts` (verbatim axes — `F1a`'s
   measurement is that re-normalising loses 94% of rotated frames), and a
   hostile file refused rather than repaired.
5. `pnpm test:core` green.

**What it must not do.**

- **Do not put a `name` on `CPlane`.** `crate/src/cplane.rs#Room left for Phase 5`
  and D83 both turn on that, and `crate/src/cplane.rs` is not this row's file.
- **Do not make levels stop being a source.** The unification is the point: a
  level is the horizontal special case, and a document with no stored frames must
  still list every level.
- **Do not change what the lookup returns.** `(&str, CPlane)`, exact-match,
  `Option` — a case-insensitive or trimmed form is a separate, additive decision
  (invariant 8).
- **State the schema question before writing bytes**: a new DOC chunk versus a
  record inside the existing document chunk, and what a reader that predates it
  does with a file that has one. PERSISTENCE.md §4.3 is the contract to cite.
- Ownership: `crate/src/model/document.rs` and `crate/src/persist/doc.rs`. The
  command that *creates* a stored frame is `5.1`'s surface (`CPlane` verbs) —
  hence the dependency; if a new verb is needed, that is a `files:` negotiation
  with `5.1`'s successor, not an edit here.

**The extension it leaves room for (D12).** A per-frame provenance — "this named
frame came from that wall face", so moving the wall moves the plane — is Phase 7
regeneration's shape, not this row's. Keep an entry a name plus a frame, and that
stays additive.

**Ordering added 2026-08-12 by `zenith.20260812-162341-60a`** (`7.0`'s session),
because this row and Phase 7's two follow-ons share both files and nothing
ordered them: `7.1` adds `Document::add_derived_element` and a document-level
regeneration to `crate/src/model/document.rs`, and `7.2` puts `7.0`'s `Recipe`
into the element record in `crate/src/persist/doc.rs`. Both go **first** — `7.2`
because `PERSISTENCE.md`'s **P6** window closes at the first release and this row
is blocked behind `5.1` meanwhile, `7.1` because it is unblocked the moment `5.2`
lands. Nothing about this row's design changes; the DOC chunk it adds is a
sibling of the element record, not an edit to it.
