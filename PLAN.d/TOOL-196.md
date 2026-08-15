### TOOL-196 -- Derived-data invalidation seam: a contour parented to a Site carries no record of the heightfield generation it was minted from, so re-importing or resampling the grid leaves stale contours that validate clean. Name the seam (a heightfield edit stamp read against curve_owners at draw/pick, or an explicit regenerate) before TOOL-149's tiled import makes re-import routine. 2026-08-14 math committee (topology seat)

Filed by parhelion.20260814-175830-542 on 2026-08-14 via `task.sh file` (TOOL-98).
Done by sundog.20260815-141720-4f7 on 2026-08-15; the seam named is the
**heightfield generation stamp**, landed in the model.

**The evidence.** `TOOL-142` mints a contour as a `DrawnCurve` parented to the
Site through `Document::set_curve_site`
(`crate/src/model/document.rs#fn set_curve_site`), which records **which** Site
in `curve_owners: BTreeMap<DrawnCurveId, ElementId>` — and nothing about
**which heightfield**. A contour is a derived cache of the grid it was marched
from (`crate-wasm/src/wasm_api/commands.rs#fn place_contour` reads the Site's
heightfield face and mints one curve per chain), so a re-import or resample
that swaps the Site's solid leaves the curves reading elevations the terrain
no longer holds — stale linework that `Document::validate` could not see,
because the document held no fact to check it against: the only stamp,
`document_revision`, moves on every landed mutation, and a contour must not go
stale because a wall was renamed. `TOOL-149`'s tiled import makes re-import
routine, which is why the seam was named before it landed.

**What done looks like.** The generation stamp, in the model:

- `Document::heightfield_generation` — a session-scoped `u64` counter, the
  same contract shape as `document_revision` (not persisted, ignored by
  `PartialEq`, starts at 0) but moved by nothing but terrain replacement.
- `Document::bump_heightfield_generation(site)` — the verb that moves it;
  dead handle refused, nothing else changed. The two landed replacement
  routes stamp themselves: `Document::replace_recipe`'s success arm bumps for
  an `ElementClass::Site` rebuild (the derived route `TOOL-149`'s tiled
  re-import and `TOOL-153`'s resample take), and the new
  `Document::replace_site_solid` wraps `Element::set_solid` with the same
  bump (the authored route) — refused `GeometryError::NotASite` for a
  non-Site, which is that error's second variant and the reason its own doc
  comment said a second variant owns the four irrefutable destructuring
  sites (`persist/doc.rs`, `command/tools/transform.rs` ×2, `wasm_api/gumball.rs`;
  each now matches both arms with the unreachable one named).
- `Document::curve_mint_stamps: BTreeMap<DrawnCurveId, u64>` — the mint
  generation recorded beside `curve_owners` (rides the snapshot, compared by
  `eq`, **not persisted**: a decoded document re-derives it through the new
  `Document::note_curve_mint` as its owner edges are restored). Written by
  `set_curve_site`'s `Some` arm — the `Contour` command's only route into
  parentage — swept by `remove_curve` and the `None` detach.
- `Document::curve_mint_stamp` / `Document::curve_is_stale` — the read: a
  parented curve whose stamp differs from the current generation is stale;
  free-standing and unstamped-parented read `false` (the conservative read —
  the decoder mid-restore is the one unstamped state, and its contours are
  definitionally as fresh as the file).
- `ModelIssue::StaleContour { curve, site }`, reported by `validate`'s new
  third pass over the stamp map — stale contours no longer validate clean.
  Unlike every variant above it this is a *finding for the command layer*
  (re-import is a user act the model names), not an invariant the mutators
  broke; the variant's doc says so.
- Tests: mint-fresh at birth; bump → `curve_is_stale` + the exact
  `StaleContour` report (Display string pinned); re-mint clears the report;
  dead-handle refusal moves neither stamp; the decode re-derivation contract;
  `replace_site_solid`'s stamp and both refusals; `replace_recipe` stamping a
  derived Site's rebuild **on success only**; both verbs added to the
  every-mutation revision test and the refusal test.

**What it must not do.** No draw/pick/marquee consumer switched yet: the
predicate is the model's half, and switching the walks (and any user-visible
treatment — dimming, a stale badge, a `Regenerate` verb) is downstream work
the row deliberately leaves, exactly as `TOOL-142` landed the parentage and
left its consumers to follow-up rows. **Derived data is never deleted
implicitly** — no cascade on bump; a contour the user can see is stale is one
they re-run `Contour` against or delete, which is information, where a silent
sweep would be the data loss `remove_element`'s contour arm makes deliberate.
The bump is placed in the model's own terrain verbs, **not** behind an
"every `set_solid`" rule: a wall's solid swap is not terrain movement, a
stamp that fires where nothing derived exists teaches its readers to ignore
it, and the honest price — a bare `element_mut` + `set_solid` swap in a wasm
command would skip the stamp — is stated in
`bump_heightfield_generation`'s own doc. The stamp is not the
`document_revision` (a contour must not stale on a wall rename), not
persisted (`document_revision`'s PERSISTENCE.md §4.3 call), and the codec's
`curve_owners` block is untouched — the decoder re-derives through
`note_curve_mint`, no schema bump. Files owned: `crate/src/model/document.rs`,
`crate/src/model/element.rs`; the four destructuring-site fixes are the
mechanical consequence the enum's own doc predicted, one line each.

**The extension it leaves room for (D12).** Named: the explicit regenerate the
brief offers as the alternative seam — a `RegenerateContours` command that
re-reads `curve_is_stale`, deletes the stale curves and re-runs `place_contour`
— and the draw/pick/marquee consumers reading the same predicate. Both are
additive over exactly this stamp; neither is built here. The stamp generalises
to any future derived curve family parented to replaceable data (a drape over
a resampled Site is the same shape), and the map keyed by curve id — rather
than a widened `curve_owners` value — is what keeps the persisted block and
its schema untouched when that family arrives.
