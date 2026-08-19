//! The `DOC ` chunk: the semantic [`Document`]. Task `F1`, PERSISTENCE.md §4.2.
//!
//! ```text
//! tolerance          linear | angular | join
//! display unit       tag
//! georef             flag [ crs name | eastings | northings | height | ax | ay | scale | datum flag [datum name] ]
//! levels             arena of { name | elevation }
//! elements           arena of Element
//! curves             arena of { kind tag | closed | corners }
//! relations          forward half | backward half
//! curve owners       count | { curve | site } ...        (v3+, always present)
//! contour settings   index cadence | interval            (v4+, always present)
//! sections           count | { name | origin | x | y | z } ...   (v5+, always present)
//! params             count | { name | tag | value } ...        (v6+, always present)
//! stored frames      [ count | { name | origin | x | y | z } ... ]   (may be absent)
//! ```
//!
//! ## Why the tolerance is first
//!
//! Not tidiness: an element's [`Placement`] is a [`CPlane`], and rebuilding one
//! exactly needs a tolerance to check its axes against (`F1a`'s
//! `crate/src/cplane.rs#pub(crate) fn from_parts`). The document's own tolerance
//! is the honest band — it is the one every other operation on this document
//! uses (invariant 4) — so it has to be readable before the first element is.
//! Any other order needs either a second pass or a literal tolerance in a
//! decoder, and invariant 4 exists to forbid the second.
//!
//! ## Why every value goes back through its own constructor
//!
//! [`Tolerance::new`], [`Level::new`], [`MapConversion::new`],
//! `CPlane::from_parts`, [`PropertyValue::area`] — the decoder calls all of them
//! rather than assembling structs. §4.3.3 asks that a save/load cycle not be how
//! an invariant-violating state enters the app, and the only way to keep that
//! true *after* somebody changes a rule is to ask the type rather than to copy
//! the rule. Each refusal comes back as [`LoadError::Refused`] naming the
//! [`Part`].
//!
//! It works because every type here **stores what it was given** — a property
//! measured before this row was written and recorded in `PLAN.md` under `F1`.
//! Two types in the crate do not: `CPlane` and `Arc` normalise. `F1a` landed the
//! verbatim rebuild for the first; the second is reserved rather than accepted
//! (see [`topo`](super::topo)).
//!
//! ## A drawn curve carries a kind tag, and tag `1` is spent on the arc
//!
//! The curve arena is written like the other two — raw parts, so slot index,
//! generation and free list survive (§4.3.5) — but each curve is prefixed by a
//! **kind tag** rather than being a bare list of corners. `0` is
//! [`DrawnCurve::Polyline`]; `1` is the arc [`curve`](crate::model::curve)
//! reserves, and [`take_drawn_curve`] refuses it with [`LoadError::ReservedCurve`],
//! the same refusal [`topo`](super::topo) makes for a
//! [`Curve::Arc`](crate::kernel::topo::Curve::Arc).
//!
//! This is the one decision here that cannot be taken back later. A point list
//! with no tag cannot grow a second kind without a schema bump, so the tag is
//! spent now while spending it is free (**D12**, `AGENTS.md` invariant 8:
//! accepting a form is additive, withdrawing one is not). Nothing can *write* an
//! arc — [`put_drawn_curve`] has one arm because the type has one variant, and
//! the day a second lands, that `match` is a compile error rather than a curve
//! written as a polygon.
//!
//! ## A derived element's recipe rides *inside* the provenance tag (`7.2`)
//!
//! An element record carries its [`Recipe`] — the feature id, the profile
//! source and the sweep vector — and carries it only when the provenance tag
//! says `Derived`. An authored element writes the tag and nothing after it,
//! exactly as `F1` wrote it.
//!
//! **That is the version answer this row owes §4.3.2, and it is the
//! reserved-field one**: [`SchemaVersion::CURRENT`](super::SchemaVersion) stays
//! at 1, `fixtures/v1.aurora` is untouched, and both fixture tests still pass —
//! `the_frozen_v1_fixture_still_decodes` because no byte position that exists
//! in a v1 file changed meaning, and `this_build_still_writes_the_frozen
//! _fixture` because a document with no derived element encodes to the same
//! bytes it did yesterday. The option is available only because of what
//! [`put_element`]'s own note recorded when the tag was reserved: **no file
//! written before this row can contain a derived element at all**, since
//! nothing in the crate could put one into a [`Document`]. So the new bytes sit
//! at a position no existing file reaches, and a v1 reader and a v1 file never
//! disagree about one. A bump would have been the other honest choice and it
//! costs a new frozen fixture, a widened support window and a migration arm —
//! all of which P6 says to spend when a *released* file's bytes change meaning,
//! which is not this.
//!
//! One consequence is worth stating because it is a property rather than a
//! check: `Element`'s "a recipe implies [`Provenance::Derived`]" is
//! **unrepresentable otherwise** here. An authored element has nowhere in the
//! byte stream to put one, so no hand-edited file can produce the state
//! [`Element::derived_from`](crate::model::Element::derived_from) exists to
//! make impossible in memory.
//!
//! The recipe itself is tagged twice, per **D12** and for [`DrawnCurve`]'s
//! reason above: an **operation** tag (`0` = extrusion, the one
//! [`Recipe::extrusion`] mints) and a **profile source** tag (`0` = a drawn
//! curve, the one variant [`ProfileSource`] has). Both refuse an unknown tag
//! rather than taking it for the variant they know, so a revolution written by
//! a later Aurora is refused here instead of being rebuilt as an extrusion.
//! The profile source's payload is a [`DrawnCurveId`] stored whole (§4.3.5, no
//! remapping) and **not** resolved on load: a recipe may legitimately name a
//! curve the user has since deleted — `Document::remove_curve` cascades
//! nothing, and [`regenerate`](crate::model::regenerate) reports that as
//! `RegenError::MissingCurve` with the id in it — so a decoder that refused a
//! dangling handle would refuse a document the app can hold.
//!
//! ## The stored named frames ride at the **end**, and an empty map writes
//! nothing (`TOOL-106`)
//!
//! A document carries named construction planes that are not levels — a saved
//! wall face, a section plane
//! ([`Document::stored_frames`](crate::model::Document::stored_frames), **D83**).
//! They are written last, as a count and that many `name | origin | x | y | z`
//! entries, and **a document with none writes no bytes at all**.
//!
//! ## The georef's vertical datum took the schema bump `7.2` avoided (`F9c`)
//!
//! `MapConversion` gained an optional [`VerticalDatum`] after the format
//! froze, and `7.2`'s reserved-field answer was considered and **rejected**:
//! it is available only where the new bytes sit at a position no existing
//! file reaches, and a georeferenced document is the format's ordinary case
//! — its next bytes after `scale` are the level arena's header, whose first
//! byte (a slot count of 2 or 3, or an arena count) is a valid optional-flag
//! value. A v1 reader handed v2 bytes would misread the datum flag as arena
//! data; a v2 reader handed v1 bytes would misread the arena as a datum. So
//! [`SchemaVersion::CURRENT`](super::SchemaVersion) moved to **2**, the
//! georef record carries `datum flag [datum name]` after `scale` at v2, and
//! a v1 file decodes the datum as *absent* — the honest reading of a file
//! that never recorded one. The class tag's bound moved with it (`Site` is
//! tag 8): a v1 walk uses the v1 bound, and a `Site` written at v1 degrades
//! to `Generic`, which is the tag table's own spelling of "a class this
//! format does not know". `fixtures/v1.aurora` stands and decodes forever;
//! `fixtures/v2.aurora` landed beside it.
//!
//! **That is the version answer this row owes §4.3.2**, and it is `7.2`'s
//! answer applied to a whole block rather than to a field:
//! [`SchemaVersion::CURRENT`](super::SchemaVersion) stays at 1,
//! `fixtures/v1.aurora` is untouched, and both fixture tests still pass —
//! `the_frozen_v1_fixture_still_decodes` because no byte position that exists
//! in a v1 file changed meaning, and `this_build_still_writes_the_frozen_fixture`
//! because that document has no stored frame, so it encodes to the bytes it
//! encoded to yesterday. As with the recipe, the option is available only
//! because **no file written before this row can contain one**: nothing in the
//! crate could put a stored frame into a [`Document`], so the new bytes sit at a
//! position no existing file reaches.
//!
//! Absence, rather than a `0` count, is what "no stored frames" looks like, and
//! the decoder refuses a count of `0` for the reason [`put_element`]'s presence
//! flags are tags: two byte strings that encode one document make
//! `hash(bytes)`-as-identity (§7.2) answer differently for the same content.
//! The entries are also required to be in **strictly ascending name order** —
//! the order [`Document::stored_frames`](crate::model::Document::stored_frames)
//! iterates in — which refuses a repeated name in the same check. A repeat has
//! no defined reading (a `BTreeMap` would silently keep the last), and guessing
//! now is exactly the unwithdrawable acceptance `AGENTS.md` invariant 8 warns
//! about.
//!
//! **Why in `DOC ` and not in a chunk of its own.** A stored frame is document
//! content: `Document`'s own [`PartialEq`] compares it, so P4's critical-chunk
//! identity hash and `F3b`'s "is this modified?" must cover it, and only a
//! critical chunk qualifies. A *new* critical chunk would say so more loudly to
//! an older build — `UnknownCritical` names the chunk, where a trailing block in
//! `DOC ` reports [`LoadError::TrailingBytes`] — but a chunk id is
//! `crate/src/persist/file.rs`'s to add and that file is not this row's. Both
//! are refusals, and an older build can no more carry a stored frame than it can
//! name one, so what differs is the sentence, not the outcome.
//!
//! ## The contour view settings ride at v4, always written (`TOOL-263`)
//!
//! A document carries the two numbers the draw producer weighs contour
//! curves against — the index cadence and the interval the most recent
//! `Contour` run minted at
//! ([`Document::contour_index`](crate::model::Document::contour_index),
//! `TOOL-175`). They are **view settings, not geometry**, and for two schema
//! versions they deliberately rode only the undo ring: the `TOOL-175` seam
//! [`Document::from_parts`](crate::model::Document::from_parts) recorded was
//! a save-and-reload resetting them to `(5, 1.0)`, which recomputes every
//! index weight against an interval the contours were not minted at. Twelve
//! bytes — `index_every: u32 | interval: f64` — between the curve-owner
//! block and the stored-frames tail, **always present at v4**: the version
//! itself disambiguates, so a `(5, 1.0)` default is the ordinary spelling of
//! "contours were never run", and the two-optional-tail ambiguity
//! [`SchemaVersion::CURRENT`](super::SchemaVersion)'s note states is why
//! this could not share the stored frames' absent-when-empty rule. A file
//! below v4 decodes the settings as the default — the honest "the format had
//! nowhere to put it" reading, the same shape as the v1 georef datum arm —
//! and a contour never re-run keeps the weight its own z derives.
//!
//! Both numbers go back through [`Document::set_contour_index`] like every
//! other handover here, and the **interval is refused when not finite and
//! positive**: the setter documents positivity as the kernel's own floor
//! (the `Contour` run's own check, `1e3 · linear()`, stays the run's — a
//! value below it is stored fine and refused by the next run, exactly as a
//! stored tolerance is stored as given). A `NaN` in the pair would make the
//! document's own `PartialEq` answer `false` to itself, which is the refusal
//! a *value* owes §4.3.3, not a re-stated kernel rule.
//!
//! ## The sections ride at v5, always written (`TOOL-203`)
//!
//! A document carries its stored section cuts — a name and a `CPlane` per
//! cut ([`Document::sections`](crate::model::Document::sections),
//! `TOOL-152`) — as a count and that many `name | origin | x | y | z`
//! entries between the contour settings and the stored-frames tail, **always
//! present at v5**: the version itself disambiguates, so a `0` count is the
//! ordinary "no sections stored" spelling, and the two-optional-tail
//! ambiguity `head.rs`'s CURRENT note states is why this block could not
//! share the stored frames' absent-when-empty rule one tail later. A file
//! below v5 decodes the list as empty — the honest "the format predates a
//! persistable section" reading, the same shape as the v1 georef datum arm —
//! and a section made before the save reads exactly as one made before
//! `sections` existed did.
//!
//! The four vectors go out **verbatim**, in the list's own insertion order,
//! and that order is where this block differs from the stored frames' on
//! purpose: [`Document::sections`](crate::model::Document::sections) is a
//! `Vec`, not a map — two sections may legitimately share a name, and the
//! insertion order is the export's — so a repeated name is **content**, not
//! the no-defined-reading the `BTreeMap` half refuses, and "unsorted" is not
//! a spelling of the same document either. The one refusal that survives is
//! the frame check every `CPlane` on the wire owes §4.3.3, and the verbatim
//! rule is `F1a`'s unchanged: a frame rebuilt through `CPlane::new` would
//! re-normalise, and 94% of rotated frames — every section plane worth
//! storing — would come back unequal, making `decode(encode(s)) == s`
//! (§4.3.4) false of exactly the documents this block exists for.
//!
//! **Why a bump and not `7.2`'s reserved-field answer.** The block sits at a
//! position a v4 file *can* reach — the stored-frames tail after it is
//! optional and may be absent entirely, so a v4 reader handed v5 bytes would
//! misread the section count as a frame count, and a v5 reader handed v4
//! bytes would misread the frame count (or the chunk's end) as the section
//! count. `head.rs`'s CURRENT note carries the same sentence for v3 and v4:
//! two optional count-prefixed tail blocks cannot share one version number,
//! so the number moves — to **5** — and `fixtures/v5.aurora` lands beside
//! the four that stand.
//!
//! ## The params ride at v6, always written (`TOOL-449`)
//!
//! A document carries named typed scalars — the parameters a parametric
//! recipe's expression slots (`TOOL-450`) and a script's `Param` verbs
//! reference by name ([`Document::params`](crate::model::Document::params)) —
//! as a count and that many `name | tag | value` entries between the sections
//! and the stored-frames tail, **always present at v6**: the version itself
//! disambiguates, so a `0` count is the ordinary "no params" spelling, and
//! the two-optional-tail ambiguity [`SchemaVersion::CURRENT](super::SchemaVersion)'s
//! note states is why this could not share the stored frames'
//! absent-when-empty rule one tail later. A file below v6 decodes the map as
//! empty — the honest "the format predates a persistable parameter" reading,
//! the same shape as the v1 georef datum arm — and a param never set keeps
//! the map the document was decoded with.
//!
//! Names go out in **strictly ascending order** — the order
//! [`Document::params`] iterates its `BTreeMap` in, which is what makes equal
//! documents encode to identical bytes (§4.3.1) — and the read requires the
//! same, which refuses a repeated name in the same check
//! (`take_stored_frames`' exact pair: a repeat has no defined reading, and
//! unsorted entries are a second encoding of the same map).
//!
//! **Why a bump and not `7.2`'s reserved-field answer.** The block sits at a
//! position a v5 file *can* reach — the stored-frames tail after it is
//! optional and may be absent entirely, so a v5 reader handed v6 bytes would
//! misread the param count as a frame count, and a v6 reader handed v5 bytes
//! would misread the frame count (or the chunk's end) as the param count.
//! `7.2`'s answer is available only where no earlier file reaches the
//! position, and a v5 file holding stored frames has them at exactly this
//! one — two optional count-prefixed tail blocks cannot share one version
//! number, which is the sentence `head.rs`'s CURRENT note carries for v3,
//! v4 and v5. So the number moves — to **6** — and `fixtures/v6.aurora`
//! lands beside the five that stand.
//!
//! The value's **tag table is this file's own** ([`unit_tag`]'s precedent:
//! the table is the thing that must not move, written out beside it rather
//! than read off a type's declaration order): `0` length (metres), `1` angle
//! (radians), `2` number, `3` boolean, `4` text, and an unknown tag refuses
//! rather than guessing. The scalars go back through
//! [`ParamValue`](crate::model::ParamValue)'s own constructors — a non-finite
//! length, angle or number is refused (§4.3.3, a file is not a way past a
//! check, the same refusal the model's [`ParamError::InvalidValue`] makes) —
//! and the entries go back through [`Document::add_param`] one at a time, the
//! model's door rather than a second copy of its rule (the curve owners'
//! precedent).
//!
//! ## Both halves of the relation store are written
//!
//! [`Document::relations`] reads the forward half, which is the *definition* of
//! the edge set — but the backward half is state the document's own `PartialEq`
//! compares, and for a kind bounded `Any` at both ends (`0.6d` names
//! `IfcRelConnectsPathElements`) its per-endpoint order is not derivable from
//! the forward half. Writing both costs a few bytes and is **checked rather than
//! trusted**: [`Document::validate`] proves the two agree and the file is
//! refused if they do not. Deriving one from the other would make a corrupt file
//! quietly loadable, and would have to be revisited by whoever adds that kind.

use std::collections::BTreeMap;

use super::bytes::{put_dvec3, put_f64, put_i64, put_present, put_raw, put_u32, put_u8, Reader};
use super::error::{LoadError, Part, SaveError};
use super::head::SchemaVersion;
use super::wire::{
    put_arena, put_count, put_entity, put_text, take_arena, take_entity, take_len, take_text,
};
use crate::cplane::CPlane;
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::id::{EntityId, FeatureId};
use crate::kernel::topo::{SolidId, TopoHandle, Topology};
use crate::model::document::Direction;
use crate::model::store::Arena;
use crate::model::{
    Document, DrawnCurve, DrawnCurveId, Element, ElementClass, ElementId, GeometryError, Level,
    LevelId, MapConversion, ModelIssue, Operation, ParamValue, Placement, ProfileSource,
    ProjectedCrs, PropertySet, PropertyValue, Provenance, Recipe, RelationKind, Unit,
    VerticalDatum,
};

/// Bytes a generational handle occupies.
const ENTITY_BYTES: usize = 4 + 4;

/// Fewest bytes one relation entry can occupy: a kind tag, an endpoint handle
/// and a counterpart count.
const RELATION_ENTRY_BYTES: usize = 1 + ENTITY_BYTES + 4;

/// Fewest bytes a property set can occupy: a name length and a property count.
const PROPERTY_SET_BYTES: usize = 4 + 4;

/// Fewest bytes one property can occupy: a key length and a value tag.
const PROPERTY_BYTES: usize = 4 + 1;

/// Bytes one curve corner occupies: three `f64`s.
const POINT_BYTES: usize = 3 * 8;

/// Encode a document, at the schema version the file's head declares.
///
/// `schema` is normally [`SchemaVersion::CURRENT`]; an *older* one is the
/// migration-writer's case — a build re-encoding a v1 document as a v1 file
/// (the check example's round trip is exactly that) must not write the v2
/// georef tail into a file whose head says 1, or the file it produces reads
/// its own level arena as a datum. Writing at an older schema than the model
/// carries is lossy in exactly one field: a declared vertical datum is
/// **dropped** — v1 has nowhere to put it — which is the honest reading of
/// "save as the old format": the format cannot hold the fact, and the
/// alternative, refusing to save a v1 document at v1, strands the migration
/// window P6 promises.
///
/// `topology` is the arena the document's [`SolidId`]s resolve into — the
/// save-path quarantine (`TOOL-439`). Every element whose solid fails
/// [`Document::validate_geometry`] is written **with the handle absent**: the
/// element, its name, level, placement, properties and recipe survive, the
/// defective geometry does not — and each quarantine is warned, never silent
/// (see [`put_element`]). The document in memory is untouched: the quarantine
/// lives in the bytes, which is the difference between protecting the file and
/// editing the user's session. A clean document pays one validator walk and
/// encodes byte-identical to before this row — no format change.
///
/// [`encode`] is this function with the empty quarantine: it exists because
/// the codec's own test module (a file this row does not own) calls it at 21
/// sites that predate the seam, none of which carries a defective solid. The
/// **save path goes through [`encode_checked`]** — `file::encode` does — and a
/// new caller asking for `encode` is asked, by the name, whether it really has
/// nothing to check.
pub(super) fn encode_checked(
    document: &Document,
    topology: &Topology,
    schema: SchemaVersion,
) -> Result<Vec<u8>, SaveError> {
    // The quarantine set, computed once: the solids whose geometry must not
    // reach the file, keyed by handle because the arena walk below hands
    // `put_element` the element, not its `ElementId` — and a solid handle is
    // what the element carries. Two elements sharing one defective solid are
    // both quarantined, which is the honest outcome: both point at geometry
    // that failed.
    let quarantined: std::collections::BTreeSet<SolidId> = document
        .validate_geometry(topology)
        .into_iter()
        .map(|defect| {
            log::warn!(
                "aurora: not saving the solid of {}: validate_solid reports {} defect(s); the \
                 element is kept, its geometry is quarantined (TOOL-439)",
                element_label(document, defect.element),
                defect.defects,
            );
            defect.solid
        })
        .collect();
    encode_with_quarantine(document, schema, &quarantined)
}

/// [`encode_checked`] with the empty quarantine — see its note for who may
/// ask for that and why this signature is the one a no-topology caller gets.
/// `#[cfg(test)]` because the codec's test module (a file this row does not
/// own) is its only caller: the save path checks, and a non-test caller
/// reaching for this is asked to reach for [`encode_checked`] instead.
#[cfg(test)]
pub(super) fn encode(document: &Document, schema: SchemaVersion) -> Result<Vec<u8>, SaveError> {
    encode_with_quarantine(document, schema, &std::collections::BTreeSet::new())
}

/// The walk both encoders share: `quarantined` names the solids written as
/// absent, and is empty exactly when nothing was checked.
fn encode_with_quarantine(
    document: &Document,
    schema: SchemaVersion,
    quarantined: &std::collections::BTreeSet<SolidId>,
) -> Result<Vec<u8>, SaveError> {
    let mut out = Vec::new();

    let tolerance = document.tolerance();
    put_f64(&mut out, tolerance.linear());
    put_f64(&mut out, tolerance.angular());
    put_f64(&mut out, tolerance.join());

    put_u8(&mut out, unit_tag(document.display_unit()));
    put_georef(&mut out, document.georef(), schema)?;

    let levels = document.level_arena();
    put_arena(
        &mut out,
        Part::Levels,
        levels.slots(),
        levels.free_list(),
        put_level,
    )?;

    let elements = document.element_arena();
    put_arena(
        &mut out,
        Part::Elements,
        elements.slots(),
        elements.free_list(),
        |out, element| put_element(out, element, schema, quarantined),
    )?;

    let curves = document.curve_arena();
    put_arena(
        &mut out,
        Part::Curves,
        curves.slots(),
        curves.free_list(),
        put_drawn_curve,
    )?;

    for direction in [Direction::Forward, Direction::Backward] {
        let half: Vec<_> = document.relation_half(direction).collect();
        put_count(&mut out, Part::Relations, half.len())?;
        for (kind, endpoint, counterparts) in half {
            put_u8(&mut out, relation_kind_tag(kind));
            put_entity(&mut out, endpoint.entity());
            put_count(&mut out, Part::Relations, counterparts.len())?;
            for counterpart in counterparts {
                put_entity(&mut out, counterpart.entity());
            }
        }
    }

    // The curve owners ride at v3 only (`head.rs`'s CURRENT note): at an
    // older schema the block does not exist, which is the migration-writer's
    // case `encode`'s own doc states — writing v3 bytes under a v2 head would
    // make the file misread its own frame tail as owners. A parented contour
    // saved as v2 is **detached** — the v2 format has nowhere to put the
    // parentage — the honest lossiness of "save as the old format", matching
    // the datum note above.
    if schema.get() >= 3 {
        put_curve_owners(&mut out, document)?;
    }
    // The contour settings ride at v4 only (`head.rs`'s CURRENT note): at an
    // older schema the block does not exist — writing v4 bytes under a v3
    // head would make the file misread its own frame tail as the settings,
    // the misread the bump exists to prevent (see the module header). A
    // document whose contours were never run writes the `(5, 1.0)` default,
    // which is the ordinary spelling, and a setting saved as v3 is **dropped**
    // — the v3 format has nowhere to put it — the honest lossiness of "save
    // as the old format", matching the datum note above.
    if schema.get() >= 4 {
        put_contour_settings(&mut out, document);
    }
    // The sections ride at v5 only (`head.rs`'s CURRENT note): at an older
    // schema the block does not exist — writing v5 bytes under a v4 head
    // would make the file misread its own frame tail as the section count,
    // the same misread the v3 and v4 bumps exist to prevent. A document
    // with no stored cut writes a `0` count, and a section saved as v4 is
    // **dropped** — the v4 format has nowhere to put it — the honest
    // lossiness of "save as the old format", matching the datum note above.
    if schema.get() >= 5 {
        put_sections(&mut out, document)?;
    }
    // The params ride at v6 only (`head.rs`'s CURRENT note): at an older
    // schema the block does not exist — writing v6 bytes under a v5 head
    // would make the file misread its own frame tail as the param count,
    // the same misread the v3, v4 and v5 bumps exist to prevent. A document
    // with no params writes a `0` count (always present at v6, the version
    // itself disambiguates), and a param saved as v5 is **dropped** — the
    // v5 format has nowhere to put it — the honest lossiness of "save as
    // the old format", matching the datum note above.
    if schema.get() >= 6 {
        put_params(&mut out, document)?;
    }
    put_stored_frames(&mut out, document)?;
    Ok(out)
}

/// Decode a document, structurally. [`file`](super::file) runs
/// [`Document::validate`] over the result, which is where consistency — live
/// endpoints, symmetric halves, legal classes, cardinality — is decided.
///
/// `schema` is the file's own version, read off its head: the georef record
/// and the element-class tag both changed at v2 (`F9c`), and the only honest
/// reading of a v1 file is the v1 walk — a reader that applied the v2 walk
/// would misread the level arena as a datum, which is the failure the bump
/// exists to prevent (see the module header's georef note).
pub(super) fn decode(payload: &[u8], schema: SchemaVersion) -> Result<Document, LoadError> {
    let mut reader = Reader::new(payload);

    let tolerance =
        Tolerance::new(reader.f64()?, reader.f64()?, reader.f64()?).ok_or(LoadError::Refused {
            part: Part::Tolerance,
        })?;
    let display_unit = take_unit(&mut reader)?;
    let georef = take_georef(&mut reader, schema)?;

    let (level_slots, level_free) = take_arena(&mut reader, Part::Levels, take_level)?;
    let levels = Arena::from_raw_parts(level_slots, level_free)
        .ok_or(LoadError::MalformedArena { part: Part::Levels })?;

    // An element's level is applied *after* the document exists, through
    // `Document::assign_level` — the checked, public path. `Element`'s own level
    // setter is crate-private to `model` on purpose (an edge cannot be
    // maintained from one end), and routing the decoder through the document
    // means a file naming a level that is not there is refused by the model's
    // own rule rather than by a second copy of it here.
    let (element_slots, element_free) = take_arena(&mut reader, Part::Elements, |reader| {
        take_element(reader, &tolerance, schema)
    })?;
    let mut assignments = Vec::new();
    let element_slots = element_slots
        .into_iter()
        .enumerate()
        .map(|(index, (generation, held))| {
            let held = held.map(|(element, level)| {
                if let Some(level) = level {
                    // Sound: the slot count came through `take_count`, which
                    // bounds it by `u32::MAX`, so no index reaches this cast.
                    assignments.push((EntityId::new(index as u32, generation), level));
                }
                element
            });
            (generation, held)
        })
        .collect();
    let elements =
        Arena::from_raw_parts(element_slots, element_free).ok_or(LoadError::MalformedArena {
            part: Part::Elements,
        })?;

    // The document's own tolerance, decoded first, is what checks each curve —
    // the same band `Document::add_curve`'s caller used to build one, so a file
    // this build wrote is a file this build accepts.
    let (curve_slots, curve_free) = take_arena(&mut reader, Part::Curves, |reader| {
        take_drawn_curve(reader, &tolerance)
    })?;
    let curves = Arena::from_raw_parts(curve_slots, curve_free)
        .ok_or(LoadError::MalformedArena { part: Part::Curves })?;

    // The relation halves are BUFFERED, not yet linked: `from_parts` takes
    // the stored-frame map, and that block is read from the *end* of the
    // payload (`TOOL-106`) — the layout that keeps a file written before the
    // block existed readable byte for byte — so the document cannot exist
    // until the tail has been read past. Linking needs the document, so the
    // halves wait in a `Vec` exactly as an element's level assignment did
    // above, and are applied through the same checked door afterwards.
    let mut halves = Vec::new();
    for direction in [Direction::Forward, Direction::Backward] {
        let entries = take_len(&mut reader, Part::Relations, RELATION_ENTRY_BYTES)?;
        for _ in 0..entries {
            let kind = take_relation_kind(&mut reader)?;
            let endpoint = ElementId::from_entity(take_entity(&mut reader)?);
            let count = take_len(&mut reader, Part::Relations, ENTITY_BYTES)?;
            let mut counterparts = Vec::with_capacity(count);
            for _ in 0..count {
                counterparts.push(ElementId::from_entity(take_entity(&mut reader)?));
            }
            halves.push((direction, kind, endpoint, counterparts));
        }
    }

    // The curve owners (`TOOL-142`) sit between the relation halves and the
    // stored frames at v3 — the order `encode` writes them, which is the only
    // order this walk may take. The version is the disambiguation
    // `head.rs`'s CURRENT note states: a v3 file always carries the block (a
    // `0` count is "no contours"), and a v1/v2 file predates it, so the
    // honest reading of both is *no owners*.
    let curve_owners = match schema.get() >= 3 {
        true => take_curve_owners(&mut reader)?,
        false => Vec::new(),
    };

    // The contour settings (`TOOL-263`) sit between the curve owners and the
    // stored frames at v4 — the order `encode` writes them, which is the only
    // order this walk may take. The version is the disambiguation
    // `head.rs`'s CURRENT note states: a v4 file always carries the block,
    // and a v1/v2/v3 file predates it, so the honest reading of all three is
    // the `(5, 1.0)` default — the migration arm the module header states.
    let contour_index = match schema.get() >= 4 {
        true => take_contour_settings(&mut reader)?,
        false => (5, 1.0),
    };

    // The sections (`TOOL-203`) sit between the contour settings and the
    // stored frames at v5 — the order `encode` writes them, which is the only
    // order this walk may take. The version is the disambiguation `head.rs`'s
    // CURRENT note states: a v5 file always carries the block (a `0` count is
    // "no sections stored"), and a file below v5 predates a persistable
    // section entirely, so the honest reading of all four is the empty list.
    let sections = match schema.get() >= 5 {
        true => take_sections(&mut reader, &tolerance)?,
        false => Vec::new(),
    };

    // The params (`TOOL-449`) sit between the sections and the stored frames
    // at v6 — the order `encode` writes them, which is the only order this
    // walk may take. The version is the disambiguation `head.rs`'s CURRENT
    // note states: a v6 file always carries the block (a `0` count is "no
    // params"), and a file below v6 predates a persistable parameter
    // entirely, so the honest reading of all five is the empty map.
    let params = match schema.get() >= 6 {
        true => take_params(&mut reader)?,
        false => Vec::new(),
    };

    let stored = take_stored_frames(&mut reader, &tolerance)?;

    // What a decoder did not read, it did not check. The container refuses bytes
    // after `END` for the same reason, and a chunk is no different.
    if reader.remaining() != 0 {
        return Err(LoadError::TrailingBytes {
            part: Part::Document,
            extra: reader.remaining(),
        });
    }

    // The map arrives whole: the block reads in strictly ascending name order,
    // so collecting it can never replace — a duplicate name was refused before
    // it could overwrite — and assembling it here is no second copy of the
    // model's rule, because there is nothing to rule on: a name is a string
    // and a `CPlane` is checked by construction (`Document::store_frame`'s own
    // words). What the handover must NOT skip is the stamp: a stored frame is
    // a mutation that lands, so the map goes BACK through the model's door one
    // entry at a time — to keep "the edges a decoder then writes bump it like
    // any other landed mutation" true of every byte of the tail.
    let stored: BTreeMap<String, CPlane> = stored.into_iter().collect();
    // The sections arrive whole in the same call: the list is handed over as
    // read rather than replayed through `Document::add_section` one entry at
    // a time, because there is nothing for the model's door to rule on —
    // a name is a string and a `CPlane` is checked by construction (the
    // `CPlane::from_parts` arm in `take_sections` is a file not being a way
    // past it), and a repeated name is *legal* content here, not a corrupt
    // map to refuse — while the stored frames' handover above exists to land
    // the bump one entry at a time. `add_section` is still the only door a
    // user action takes; this is the decode path, which `from_parts`'s own
    // doc calls the value-already-checked handover.
    let mut document = Document::from_parts(
        elements,
        levels,
        curves,
        stored,
        sections,
        BTreeMap::new(),
        contour_index,
        // The params wait outside like the curve owners did: handing them
        // back needs the document to exist, and `add_param` below is the
        // checked door — `from_parts`'s parameter is the compile guard
        // against a *forgotten* field (`F1b`'s bug), not a licence to skip
        // the bump a landed mutation owes.
        BTreeMap::new(),
        tolerance,
        display_unit,
        georef,
    );
    // ... and the owners go BACK through the model's checked door, one entry
    // at a time, for the relation halves' own reason: a dangling handle —
    // a file naming a curve or a Site that is not there — is refused by the
    // model's rule rather than by a second copy of it here, and the bump
    // lands like any other mutation.
    for (curve, site) in curve_owners {
        let curve = DrawnCurveId::from_entity(curve);
        let site = ElementId::from_entity(site);
        if !document.set_curve_site(curve, Some(site)) {
            return Err(LoadError::Refused { part: Part::Curves });
        }
    }
    // The params go back through the model's door one entry at a time, for
    // the curve owners' own reason: a refusal — a duplicate name, a value no
    // constructor would mint — is the model's rule rather than a second copy
    // of it here, and the bump lands like any other mutation. Both refusals
    // are unreachable on a block `take_params` accepted (ascending repeat-free
    // names, constructed values), so a `ParamError` surfacing is a bug in
    // this file, reported as a refusal.
    for (name, value) in params {
        document
            .add_param(name, value)
            .map_err(|_| LoadError::Refused { part: Part::Level })?;
    }
    let handed_over: Vec<(String, CPlane)> = document
        .stored_frames()
        .map(|(name, frame)| (name.to_owned(), frame))
        .collect();
    for (name, frame) in handed_over {
        document.store_frame(name, frame);
    }

    for (element, level) in assignments {
        let element = ElementId::from_entity(element);
        if !document.assign_level(element, Some(LevelId::from_entity(level))) {
            return Err(LoadError::InvalidDocument(ModelIssue::DanglingLevel(
                element,
            )));
        }
    }

    for (direction, kind, endpoint, counterparts) in halves {
        if !document.link_half_unchecked(direction, kind, endpoint, counterparts) {
            return Err(LoadError::Refused {
                part: Part::Relations,
            });
        }
    }

    Ok(document)
}

// -- document-wide settings ---------------------------------------------------

/// Tags for [`Unit`], written out rather than taken from [`Unit::ALL`]'s order.
///
/// That array is documented as a convention that does not enforce itself, so a
/// variant inserted in the middle of it would silently reinterpret every stored
/// document — millimetres becoming centimetres in files already on disk. A tag
/// table is the thing that must not move, and it says so by existing.
const fn unit_tag(unit: Unit) -> u8 {
    match unit {
        Unit::Millimetre => 0,
        Unit::Centimetre => 1,
        Unit::Metre => 2,
        Unit::Kilometre => 3,
        Unit::Inch => 4,
        Unit::Foot => 5,
    }
}

fn take_unit(reader: &mut Reader<'_>) -> Result<Unit, LoadError> {
    Ok(match reader.tag(Part::DisplayUnit, 6)? {
        0 => Unit::Millimetre,
        1 => Unit::Centimetre,
        2 => Unit::Metre,
        3 => Unit::Kilometre,
        4 => Unit::Inch,
        _ => Unit::Foot,
    })
}

/// Write the georeference **as stored**.
///
/// The axis pair goes out with the length it came in with rather than
/// normalised: IFC's `XAxisAbscissa`/`XAxisOrdinate` are components, a file may
/// legitimately carry `(3, 4)`, and `crate/src/model/georef.rs` keeps them
/// verbatim precisely so an export writes back what an import read.
/// [`ProjectedCrs`] is its name alone, because its EPSG code is *derived* from
/// the name — storing both would store one fact twice and invite the two to
/// disagree, which is the failure that type was built to make unrepresentable.
fn put_georef(
    out: &mut Vec<u8>,
    georef: Option<&MapConversion>,
    schema: SchemaVersion,
) -> Result<(), SaveError> {
    put_present(out, georef.is_some());
    let Some(georef) = georef else {
        return Ok(());
    };
    put_text(out, Part::Georef, georef.target_crs().name())?;
    put_f64(out, georef.eastings());
    put_f64(out, georef.northings());
    put_f64(out, georef.orthogonal_height());
    put_f64(out, georef.x_axis_abscissa());
    put_f64(out, georef.x_axis_ordinate());
    put_f64(out, georef.scale());
    // The vertical datum (task `F9c`, schema v2): an optional text riding
    // *after* the seven IFC4 fields. A v1 write stops at `scale` — the
    // reserved-field trick `7.2` used is not available where the next bytes
    // (the level arena's header) are a valid optional-flag pair, which is
    // why this field took the bump: see the module header.
    if schema < SchemaVersion::new(2) {
        return Ok(());
    }
    put_present(out, georef.vertical_datum().is_some());
    if let Some(datum) = georef.vertical_datum() {
        put_text(out, Part::Georef, datum.name())?;
    }
    Ok(())
}

fn take_georef(
    reader: &mut Reader<'_>,
    schema: SchemaVersion,
) -> Result<Option<MapConversion>, LoadError> {
    if !reader.present(Part::Optional)? {
        return Ok(None);
    }
    let crs = ProjectedCrs::named(take_text(reader)?);
    let georef = MapConversion::new(
        crs,
        reader.f64()?,
        reader.f64()?,
        reader.f64()?,
        reader.f64()?,
        reader.f64()?,
        reader.f64()?,
    )
    .ok_or(LoadError::Refused { part: Part::Georef })?;
    // A v1 file's georef ends at `scale` — its next bytes are the level
    // arena, and reading a datum flag here would misread them (that
    // ambiguity is exactly why the field took a schema bump rather than
    // `7.2`'s reserved-field trick; see the module header). The honest
    // reading of a file that predates the field is *no datum recorded*.
    if schema < SchemaVersion::new(2) {
        return Ok(Some(georef));
    }
    // Declared through the model's own builder, not assembled — the module
    // header's rule that a save/load cycle is not how an invariant-violating
    // state enters. `VerticalDatum` itself is a verbatim carrier with no
    // invariant to violate (see `georef.rs`: the name is stored as given,
    // and it is the *resolution rule* that interprets), so there is no
    // refusal here to route through a constructor.
    let georef = match reader
        .present(Part::Optional)?
        .then(|| take_text(reader))
        .transpose()?
    {
        Some(datum) => georef.with_vertical_datum(VerticalDatum::named(datum)),
        None => georef,
    };
    Ok(Some(georef))
}

// -- levels -------------------------------------------------------------------

fn put_level(out: &mut Vec<u8>, level: &Level) -> Result<(), SaveError> {
    put_text(out, Part::Level, level.name())?;
    put_f64(out, level.elevation());
    Ok(())
}

fn take_level(reader: &mut Reader<'_>) -> Result<Level, LoadError> {
    let name = take_text(reader)?;
    Level::new(name, reader.f64()?).ok_or(LoadError::Refused { part: Part::Level })
}

// -- elements -----------------------------------------------------------------

/// The class tag this schema writes. `Site` is v2 (`F9c`): a v1 file has no
/// tag for it, and the v1 spelling of "a class this format does not know" is
/// `Generic` — the same answer `take_class` gives a tag past its bound, so
/// the write and the read agree about what a downgrade means. `Door` and
/// `Window` (task `TOOL-216`) are 9 and 10 at **every** v2+ schema, the
/// reserved-field answer `7.2` set and the module header records: no file
/// written before this row can carry a filling element — nothing in the crate
/// could mint one — so the new tags sit at values no existing file reaches,
/// and `SchemaVersion::CURRENT` stays at 5.
const fn class_tag(class: ElementClass, schema: SchemaVersion) -> u8 {
    match class {
        ElementClass::Wall => 0,
        ElementClass::Slab => 1,
        ElementClass::Column => 2,
        ElementClass::Beam => 3,
        ElementClass::Roof => 4,
        ElementClass::Opening => 5,
        ElementClass::Space => 6,
        ElementClass::Generic => 7,
        ElementClass::Site => {
            if schema.get() < 2 {
                7 // Generic: v1 cannot hold the class (see above)
            } else {
                8
            }
        }
        // A v1 file's read bound is 8, so a Door/Window written at v1 (the
        // migration-writer's lossy case, `encode`'s own note) decodes as
        // `Generic` — the tag table's own spelling of "a class this format
        // does not know", the same downgrade `Site` takes.
        ElementClass::Door => {
            if schema.get() < 2 {
                7
            } else {
                9
            }
        }
        ElementClass::Window => {
            if schema.get() < 2 {
                7
            } else {
                10
            }
        }
    }
}

fn take_class(reader: &mut Reader<'_>, schema: SchemaVersion) -> Result<ElementClass, LoadError> {
    // The bound moved from 8 to 9 with `ElementClass::Site` (task `F9c`,
    // schema v2), and widens to 11 with `Door`/`Window` (task `TOOL-216`) at
    // **no** bump — see `class_tag`'s note. The fallback rule is unchanged:
    // `take_class` never refused an unknown tag, because `Generic` exists
    // precisely to receive a class a reader does not know — a file written by
    // a later build carrying a class this build does not have reads as
    // `Generic`, the honest answer for "classified as nothing this build
    // knows". A v1 file is read with its own bound, 8: the tag it wrote means
    // the same thing either way, but the walk must match the writer's.
    let bound = if schema < SchemaVersion::new(2) {
        8
    } else {
        11
    };
    Ok(match reader.tag(Part::ElementClass, bound)? {
        0 => ElementClass::Wall,
        1 => ElementClass::Slab,
        2 => ElementClass::Column,
        3 => ElementClass::Beam,
        4 => ElementClass::Roof,
        5 => ElementClass::Opening,
        6 => ElementClass::Space,
        8 => ElementClass::Site,
        9 => ElementClass::Door,
        10 => ElementClass::Window,
        _ => ElementClass::Generic,
    })
}

fn put_element(
    out: &mut Vec<u8>,
    element: &Element,
    schema: SchemaVersion,
    quarantined: &std::collections::BTreeSet<SolidId>,
) -> Result<(), SaveError> {
    put_u8(out, class_tag(element.class(), schema));

    put_present(out, element.name().is_some());
    if let Some(name) = element.name() {
        put_text(out, Part::Elements, name)?;
    }

    put_present(out, element.level().is_some());
    if let Some(level) = element.level() {
        put_entity(out, level.entity());
    }

    // The quarantine (`TOOL-439`): a solid `validate_geometry` reported red is
    // written as **absent**, so the defective geometry never reaches the file.
    // The element survives whole otherwise — name, level, placement, recipe,
    // properties — which is what makes this a quarantine and not a deletion.
    // The handle-absent spelling is one the format already has
    // (`put_present(false)`), so this is no format change and no schema bump.
    let solid = element.solid().filter(|solid| !quarantined.contains(solid));
    put_present(out, solid.is_some());
    if let Some(solid) = solid {
        put_entity(out, solid.entity());
    }

    // D25's one distinction, and — since `7.2` — what rebuilds the geometry it
    // hands to regeneration. The recipe is written **inside the derived arm**:
    // an authored element's record ends at this tag exactly as it did in `F1`,
    // which is what leaves every file written before this row byte-identical
    // and the schema version where it is (see the module header). `Some`
    // implying `Provenance::Derived` is therefore a property of the format and
    // not a check anybody has to remember.
    put_u8(
        out,
        match element.provenance() {
            Provenance::Authored => 0,
            Provenance::Derived => 1,
        },
    );
    if element.provenance().is_derived() {
        // A derived element with **no** recipe is a real state, not a gap:
        // `Element::derived` mints one, and a v1 file's derived element is
        // honestly "derived, and this file does not say from what". The flag is
        // what tells that apart from a recipe the encoder forgot.
        put_present(out, element.recipe().is_some());
        if let Some(recipe) = element.recipe() {
            put_recipe(out, recipe);
        }
    }

    // The frame's four vectors, verbatim. `CPlane::from_parts` (`F1a`) puts them
    // back bit for bit; rebuilding through `CPlane::new` would re-normalise, and
    // `decode(encode(s)) == s` would be false for every rotated placement.
    let frame = element.placement().frame();
    put_dvec3(out, frame.origin());
    put_dvec3(out, frame.x_axis());
    put_dvec3(out, frame.y_axis());
    put_dvec3(out, frame.z_axis());

    put_present(out, element.color_override().is_some());
    if let Some(color) = element.color_override() {
        put_raw(out, &color);
    }

    put_count(out, Part::Elements, element.property_sets().len())?;
    for set in element.property_sets() {
        put_property_set(out, set)?;
    }
    Ok(())
}

/// Decode one element, and the level it claims — which the caller applies once
/// the document exists.
fn take_element(
    reader: &mut Reader<'_>,
    tolerance: &Tolerance,
    schema: SchemaVersion,
) -> Result<(Element, Option<EntityId>), LoadError> {
    let class = take_class(reader, schema)?;
    let name = reader
        .present(Part::Optional)?
        .then(|| take_text(reader))
        .transpose()?;
    let level = reader
        .present(Part::Optional)?
        .then(|| take_entity(reader))
        .transpose()?;
    let solid = reader
        .present(Part::Optional)?
        .then(|| take_entity(reader))
        .transpose()?;
    let derived = reader.tag(Part::Provenance, 2)? == 1;
    // Only a derived element carries one, and only a derived element has
    // anywhere to put one — see the module header.
    let recipe = derived
        .then(|| reader.present(Part::Optional))
        .transpose()?
        .unwrap_or(false)
        .then(|| take_recipe(reader))
        .transpose()?;

    let frame = CPlane::from_parts(
        reader.dvec3()?,
        reader.dvec3()?,
        reader.dvec3()?,
        reader.dvec3()?,
        tolerance,
    )
    .ok_or(LoadError::Refused {
        part: Part::Placement,
    })?;

    let color = reader
        .present(Part::Optional)?
        .then(|| reader.array::<4>())
        .transpose()?;

    let sets = take_len(reader, Part::Elements, PROPERTY_SET_BYTES)?;
    let mut property_sets = Vec::with_capacity(sets);
    for _ in 0..sets {
        property_sets.push(take_property_set(reader)?);
    }

    // Provenance chooses the constructor, because `Element` has no setter for it
    // and must not grow one: D25 fixes it at birth and `explode` is the one-way
    // exit. The recipe chooses between the two derived constructors for the same
    // reason — `derived_from` is the door, and a `set_recipe` for the decoder's
    // convenience is exactly what `element.rs` refuses to grow.
    let mut element = match (derived, recipe) {
        (true, Some(recipe)) => Element::derived_from(class, recipe),
        (true, None) => Element::derived(class),
        (false, _) => Element::new(class),
    };
    element.set_name(name);
    element.set_placement(Placement::from_frame(frame));
    element.set_color_override(color);
    for set in property_sets {
        element.add_property_set(set);
    }
    if let Some(solid) = solid {
        // `set_solid` refuses a derived element's geometry, and the decoder does
        // **not** work around that: a derived solid is regeneration's to write,
        // and the setter that will write one is Phase 7's to add. Nothing can
        // write such a file today (see `put_element`), so this refuses no
        // document anyone has — it refuses a hand-edited one, which is exactly
        // the input §4.3.3 is about.
        element
            .set_solid(Some(SolidId::from_entity(solid)))
            // `NotASite` is `replace_site_solid`'s refusal (`TOOL-196`),
            // unreachable through `set_solid` — matched so a future reachable
            // variant is decided here, not absorbed.
            .map_err(|error| match error {
                GeometryError::Derived => LoadError::DerivedGeometry,
                GeometryError::NotASite => unreachable!("set_solid refuses only Derived"),
            })?;
    }

    Ok((element, level))
}

/// Write what rebuilds a derived element's solid: operation tag, feature id,
/// profile source, sweep vector (task `7.2`).
///
/// Infallible, like the recipe itself: every field is fixed-width, there is no
/// counted list in it, and `Recipe` validates nothing (`element.rs` argues why —
/// the replay is where a bad recipe is diagnosed, with the measurement
/// attached). A `SaveError` here would have nothing to report.
///
/// **The operation tag is `match`ed on [`Recipe::operation()`]** — the
/// discriminant TOOL-158 added ([`Operation`]) — so the day
/// `Recipe::revolution` lands, this function stops compiling until the new
/// variant's arm picks the tag it saves as. `Operation::Extrusion` is tag `0`
/// today; a second variant is additive bytes while the schema version is
/// unbumped, and its arm lands beside this one — that row is TOOL-294. The
/// format's numbering stays this file's own: `EXTRUSION` is the byte
/// [`Operation::Extrusion`] spends, not the type's discriminant.
fn put_recipe(out: &mut Vec<u8>, recipe: &Recipe) {
    match recipe.operation() {
        Operation::Extrusion => put_u8(out, EXTRUSION),
    }
    put_u32(out, recipe.feature().get());
    match recipe.profile() {
        // One arm, and the guard `put_drawn_curve` relies on: a second
        // `ProfileSource` — the literal footprint a box tool sweeps, or the hole
        // rings `extrude` already takes — is a compile error here rather than a
        // profile written as somebody else's curve.
        ProfileSource::Curve { outer } => {
            put_u8(out, CURVE_PROFILE);
            put_entity(out, outer.entity());
        }
    }
    put_dvec3(out, recipe.sweep());
}

/// The tag byte [`Operation::Extrusion`] spends on the wire. The format's
/// numbering is this file's own — the type's discriminant is not a byte —
/// and a second [`Operation`] variant's constant lands beside this one.
const EXTRUSION: u8 = 0;

/// The [`ProfileSource`] a recipe sweeps. One today.
const CURVE_PROFILE: u8 = 0;

/// Read a recipe back, through [`Recipe`]'s own constructor.
///
/// The [`DrawnCurveId`] is adopted **as stored** and not resolved: §4.3.5
/// forbids remapping ids on load, and a recipe naming a curve the user deleted
/// is a document the app can hold — [`regenerate`](crate::model::regenerate)
/// answers `RegenError::MissingCurve` for it, which is a diagnosis this decoder
/// must not pre-empt by refusing the file.
///
/// The [`FeatureId`] is adopted as stored for a stronger reason: it is what
/// every [`PersistentName`](crate::kernel::topo::id::PersistentName) a rebuild
/// mints is derived from, so a decoder that reissued it would rename every
/// face, edge and vertex of the solid the next regeneration produced.
fn take_recipe(reader: &mut Reader<'_>) -> Result<Recipe, LoadError> {
    reader.tag(Part::Recipe, EXTRUSION + 1)?;
    let feature = FeatureId::new(reader.u32()?);

    reader.tag(Part::ProfileSource, CURVE_PROFILE + 1)?;
    let outer = DrawnCurveId::from_entity(take_entity(reader)?);

    Ok(Recipe::extrusion(
        feature,
        ProfileSource::Curve { outer },
        reader.dvec3()?,
    ))
}

fn put_property_set(out: &mut Vec<u8>, set: &PropertySet) -> Result<(), SaveError> {
    put_text(out, Part::PropertyValue, set.name())?;
    put_count(out, Part::PropertyValue, set.len())?;
    for (key, value) in set.iter() {
        put_text(out, Part::PropertyValue, key)?;
        put_property_value(out, value)?;
    }
    Ok(())
}

/// How a quarantine warning names an element (`TOOL-439`): its user-facing
/// name when it carries one, falling back to the slot handle — the same
/// shape `ModelIssue`'s report writes (`element 3v1`), so the two read as one
/// vocabulary in a log. Never empty: an unnamed element reads as its handle.
fn element_label(document: &Document, id: ElementId) -> String {
    let named = document
        .element(id)
        .and_then(|element| element.name())
        .filter(|name| !name.is_empty());
    match named {
        Some(name) => format!("'{name}'"),
        None => {
            let e = id.entity();
            format!("element {}v{}", e.index(), e.generation())
        }
    }
}

fn take_property_set(reader: &mut Reader<'_>) -> Result<PropertySet, LoadError> {
    let mut set = PropertySet::new(take_text(reader)?);
    let count = take_len(reader, Part::PropertyValue, PROPERTY_BYTES)?;
    for _ in 0..count {
        let key = take_text(reader)?;
        set.set(key, take_property_value(reader)?);
    }
    Ok(set)
}

fn put_property_value(out: &mut Vec<u8>, value: &PropertyValue) -> Result<(), SaveError> {
    match value {
        PropertyValue::Number(magnitude) => {
            put_u8(out, 0);
            put_f64(out, *magnitude);
        }
        PropertyValue::Length(magnitude) => {
            put_u8(out, 1);
            put_f64(out, *magnitude);
        }
        PropertyValue::Area(magnitude) => {
            put_u8(out, 2);
            put_f64(out, *magnitude);
        }
        PropertyValue::Volume(magnitude) => {
            put_u8(out, 3);
            put_f64(out, *magnitude);
        }
        PropertyValue::Count(count) => {
            put_u8(out, 4);
            put_i64(out, *count);
        }
        PropertyValue::Boolean(flag) => {
            put_u8(out, 5);
            put_present(out, *flag);
        }
        PropertyValue::Text(text) => {
            put_u8(out, 6);
            put_text(out, Part::PropertyValue, text)?;
        }
    }
    Ok(())
}

fn take_property_value(reader: &mut Reader<'_>) -> Result<PropertyValue, LoadError> {
    let refused = LoadError::Refused {
        part: Part::PropertyValue,
    };
    Ok(match reader.tag(Part::PropertyValue, 7)? {
        0 => PropertyValue::number(reader.f64()?).ok_or(refused)?,
        1 => PropertyValue::length(reader.f64()?).ok_or(refused)?,
        2 => PropertyValue::area(reader.f64()?).ok_or(refused)?,
        3 => PropertyValue::volume(reader.f64()?).ok_or(refused)?,
        4 => PropertyValue::count(reader.i64()?),
        5 => PropertyValue::boolean(reader.present(Part::Boolean)?),
        _ => PropertyValue::text(take_text(reader)?),
    })
}

// -- drawn curves -------------------------------------------------------------

/// Write one drawn curve: kind tag, then the variant's own fields.
///
/// One arm, because [`DrawnCurve`] has one variant — and that is the guard, not
/// a gap: the day an arc variant lands this stops compiling, which is the whole
/// reason the model type is an enum (see [`curve`](crate::model::curve)). Tag
/// `1` is the arc's and is **reserved**; the module header says why it is spent
/// today.
fn put_drawn_curve(out: &mut Vec<u8>, curve: &DrawnCurve) -> Result<(), SaveError> {
    match curve {
        DrawnCurve::Polyline(polyline) => {
            put_u8(out, 0);
            // Closedness is a flag and the first corner is stored **once**
            // (`3.6`): a ring written with its first corner repeated reads back
            // as a curve `Polyline::new` refuses.
            put_present(out, polyline.is_closed());
            put_count(out, Part::DrawnCurve, polyline.points().len())?;
            for &point in polyline.points() {
                put_dvec3(out, point);
            }
            Ok(())
        }
    }
}

/// Read one drawn curve, through [`DrawnCurve`]'s own constructors.
///
/// §4.3.3 again: a file is not a way past a check. Two corners a hair apart, a
/// `NaN` coordinate or a two-corner "ring" are refused here exactly as the
/// drawing tool that minted the curve would have refused them, and the band is
/// the document's own tolerance rather than a literal.
fn take_drawn_curve(
    reader: &mut Reader<'_>,
    tolerance: &Tolerance,
) -> Result<DrawnCurve, LoadError> {
    if reader.tag(Part::DrawnCurve, 2)? == 1 {
        return Err(LoadError::ReservedCurve);
    }
    let closed = reader.present(Part::Boolean)?;
    let count = take_len(reader, Part::DrawnCurve, POINT_BYTES)?;
    let mut points = Vec::with_capacity(count);
    for _ in 0..count {
        points.push(reader.dvec3()?);
    }

    let curve = match closed {
        true => DrawnCurve::closed_polyline(points, tolerance),
        false => DrawnCurve::polyline(points, tolerance),
    };
    curve.map_err(|_| LoadError::Refused {
        part: Part::DrawnCurve,
    })
}

// -- relations ----------------------------------------------------------------

const fn relation_kind_tag(kind: RelationKind) -> u8 {
    match kind {
        RelationKind::Voids => 0,
        RelationKind::Fills => 1,
    }
}

/// Tag `1` is `Fills` (task `TOOL-216`), spent at **no** schema bump — the
/// same reserved-field answer `7.2` set for the recipe: no file written before
/// this row can carry a filling relation — nothing in the crate could mint
/// one — so the tag sits at a value no existing file reaches. The tag count
/// stays what refuses a third kind from a newer Aurora rather than taking it
/// for one of these.
fn take_relation_kind(reader: &mut Reader<'_>) -> Result<RelationKind, LoadError> {
    Ok(match reader.tag(Part::RelationKind, 2)? {
        0 => RelationKind::Voids,
        _ => RelationKind::Fills,
    })
}

// -- stored named frames (`TOOL-106`) -----------------------------------------

/// Fewest bytes one stored frame can occupy: a name length — the empty string is
/// a name — and the frame's four vectors.
const FRAME_ENTRY_BYTES: usize = 4 + 4 * (3 * 8);

/// Write the frames the document stores by name, and **write nothing when it
/// stores none** — the module header says why absence rather than a zero count
/// is what an empty map looks like.
///
/// The four vectors go out verbatim, exactly as an element's placement does: a
/// frame rebuilt through `CPlane::new` would re-normalise, and `F1a` measured
/// what that costs — 94% of rotated frames come back unequal, so
/// `decode(encode(s)) == s` (§4.3.4) would be false for a document whose section
/// plane is not axis-aligned, which is every section plane worth storing.
fn put_stored_frames(out: &mut Vec<u8>, document: &Document) -> Result<(), SaveError> {
    let count = document.stored_frames().count();
    if count == 0 {
        return Ok(());
    }

    put_count(out, Part::NamedFrame, count)?;
    // `Document::stored_frames` iterates a `BTreeMap`, so this is ascending name
    // order — which `take_stored_frames` requires, and which is what makes equal
    // documents encode to identical bytes (§4.3.1).
    for (name, frame) in document.stored_frames() {
        put_text(out, Part::NamedFrame, name)?;
        put_dvec3(out, frame.origin());
        put_dvec3(out, frame.x_axis());
        put_dvec3(out, frame.y_axis());
        put_dvec3(out, frame.z_axis());
    }
    Ok(())
}

/// Read the stored frames, or none at all when the chunk ends here.
///
/// **Ending here is the v1 case and not an error**: a file written before this
/// block existed stops after the relation halves, and the trailing-bytes check
/// in [`decode`] is what keeps that permissiveness honest — anything left over
/// that is not a well-formed block still refuses the file.
///
/// Refused, in order: a count of `0` (absence is the empty map's spelling, and
/// two encodings of one document would break §7.2's content addressing), a name
/// that does not sort strictly after the one before it (a repeat has no defined
/// reading, and unsorted entries are a second encoding of the same map), and an
/// axis triple `CPlane::from_parts` will not accept in the document's own
/// tolerance band — §4.3.3, a file is not a way past a check.
fn take_stored_frames(
    reader: &mut Reader<'_>,
    tolerance: &Tolerance,
) -> Result<Vec<(String, CPlane)>, LoadError> {
    if reader.remaining() == 0 {
        return Ok(Vec::new());
    }

    let refused = LoadError::Refused {
        part: Part::NamedFrame,
    };
    let count = take_len(reader, Part::NamedFrame, FRAME_ENTRY_BYTES)?;
    if count == 0 {
        return Err(refused);
    }

    let mut frames: Vec<(String, CPlane)> = Vec::with_capacity(count);
    for _ in 0..count {
        let name = take_text(reader)?;
        if frames.last().is_some_and(|(previous, _)| *previous >= name) {
            return Err(refused);
        }
        let frame = CPlane::from_parts(
            reader.dvec3()?,
            reader.dvec3()?,
            reader.dvec3()?,
            reader.dvec3()?,
            tolerance,
        )
        .ok_or(refused)?;
        frames.push((name, frame));
    }
    Ok(frames)
}

// -- curve owners (`TOOL-142`) ------------------------------------------------

/// Write the curve → Site parentage map. Called only at v3 (`encode` gates
/// on the schema), where the block is **always present** — a `0` count is
/// the ordinary "no contours" spelling, legal here because the schema
/// version itself tells the reader the block exists, which is what the bump
/// bought. The two-optional-tail ambiguity `head.rs`'s CURRENT note states
/// is exactly why this does not share the stored frames' absent-when-empty
/// rule.
///
/// Each entry is the two handles whole (§4.3.5, no remapping), in ascending
/// curve-handle order — the order the `BTreeMap` iterates in — which is what
/// makes equal documents encode to identical bytes, the determinism argument
/// the map's own field doc makes. Read back by [`take_curve_owners`] and
/// handed to [`Document::set_curve_site`] one entry at a time, so a dangling
/// handle is the model's refusal, not a second copy of its rule.
fn put_curve_owners(out: &mut Vec<u8>, document: &Document) -> Result<(), SaveError> {
    let owners: Vec<(DrawnCurveId, ElementId)> = document
        .curves()
        .filter_map(|(id, _)| document.curve_site(id).map(|site| (id, site)))
        .collect();
    put_count(out, Part::Curves, owners.len())?;
    for (curve, site) in owners {
        put_entity(out, curve.entity());
        put_entity(out, site.entity());
    }
    Ok(())
}

/// Read the curve → Site parentage map. Called only at v3, where the block
/// is always present — see [`put_curve_owners`] for why a `0` count is
/// legal here and would not be under an absent-when-empty rule.
///
/// Refused: a curve handle that does not sort strictly after the one before
/// it (a repeat has no defined reading — the `BTreeMap` would silently keep
/// one — and unsorted entries are a second encoding of the same map,
/// §4.3.1). The handles themselves are not resolved here: that is
/// [`Document::set_curve_site`]'s refusal, applied at the handover.
fn take_curve_owners(reader: &mut Reader<'_>) -> Result<Vec<(EntityId, EntityId)>, LoadError> {
    let refused = LoadError::Refused { part: Part::Curves };
    let count = take_len(reader, Part::Curves, 2 * ENTITY_BYTES)?;
    let mut owners: Vec<(EntityId, EntityId)> = Vec::with_capacity(count);
    for _ in 0..count {
        let curve = take_entity(reader)?;
        let site = take_entity(reader)?;
        if owners
            .last()
            .is_some_and(|(previous, _)| *previous >= curve)
        {
            return Err(refused);
        }
        owners.push((curve, site));
    }
    Ok(owners)
}

// -- contour view settings (`TOOL-263`) ---------------------------------------

/// Write the contour view settings: the index cadence and the interval the
/// draw producer weighs the contours against. Called only at v4 (`encode`
/// gates on the schema), where the block is **always present** — the `(5,
/// 1.0)` default is the ordinary "contours were never run" spelling, legal
/// here because the schema version itself tells the reader the block exists,
/// which is what the bump bought (the same answer the curve-owner count took
/// at v3, for the same two-optional-tail reason).
///
/// Twelve fixed bytes in a fixed position, so the determinism invariant
/// (§4.3.1: equal documents encode to identical bytes) is kept by
/// construction — there is no count, no flag and no order to get wrong. The
/// weight is **never** stored per curve: it is derived from each contour's
/// own z at draw time (`TOOL-175`'s design), and what this block persists is
/// only the two numbers the derivation needs.
fn put_contour_settings(out: &mut Vec<u8>, document: &Document) {
    let (index_every, interval) = document.contour_index();
    put_u32(out, index_every);
    put_f64(out, interval);
}

/// Read the contour view settings. Called only at v4, where the block is
/// always present — see [`put_contour_settings`] for why the default is a
/// legal value here and not an absence to detect.
///
/// Refused: an interval that is not finite and positive
/// ([`LoadError::Refused`] naming [`Part::ContourIndex`]). A `NaN` would
/// make the document's own `PartialEq` answer `false` to itself — the
/// refusal a value owes §4.3.3 — and a zero or negative interval is outside
/// the kernel's floor [`Document::set_contour_index`] documents, which the
/// loader enforces at the value rather than re-stating the run's own `1e3 ·
/// linear()` band (a tighter interval than that is stored fine and refused
/// by the next `Contour` run, exactly as a stored tolerance is stored as
/// given).
fn take_contour_settings(reader: &mut Reader<'_>) -> Result<(u32, f64), LoadError> {
    let index_every = reader.u32()?;
    let interval = reader.f64()?;
    if !(interval.is_finite() && interval > 0.0) {
        return Err(LoadError::Refused {
            part: Part::ContourIndex,
        });
    }
    Ok((index_every, interval))
}

// -- sections (`TOOL-203`) ------------------------------------------------------

/// Write the document's stored section cuts. Called only at v5 (`encode`
/// gates on the schema), where the block is **always present** — a `0` count
/// is the ordinary "no sections stored" spelling, legal here because the
/// schema version itself tells the reader the block exists, which is what the
/// bump bought (the same answer the curve-owner count took at v3 and the
/// contour settings took at v4, for the same two-optional-tail reason).
///
/// Each entry is a name and the frame's four vectors, written **verbatim** in
/// the list's own insertion order — the stored frames' verbatim rule (`F1a`:
/// 94% of rotated frames come back unequal when re-normalised) with one
/// deliberate difference: the order is *content* here, not determinism
/// scaffolding. [`Document::sections`] is a `Vec` because two sections may
/// share a name and the order is the export's, so the file keeps it exactly
/// — which is also what makes equal documents encode to identical bytes
/// (§4.3.1): there is no map order to normalise into.
fn put_sections(out: &mut Vec<u8>, document: &Document) -> Result<(), SaveError> {
    let sections: Vec<(&str, CPlane)> = document.sections().collect();
    put_count(out, Part::Section, sections.len())?;
    for (name, frame) in sections {
        put_text(out, Part::Section, name)?;
        put_dvec3(out, frame.origin());
        put_dvec3(out, frame.x_axis());
        put_dvec3(out, frame.y_axis());
        put_dvec3(out, frame.z_axis());
    }
    Ok(())
}

/// Read the stored section cuts. Called only at v5, where the block is
/// always present — see [`put_sections`] for why a `0` count is legal here
/// and would not be under the stored frames' absent-when-empty rule.
///
/// Refused, one way only: an axis triple `CPlane::from_parts` will not accept
/// in the document's own tolerance band — §4.3.3, a file is not a way past a
/// check. The stored frames' *other* two refusals do not apply, by design: a
/// repeated name is legal content ([`Document::sections`] is a `Vec`, and
/// `remove_sections_named` exists precisely because two cuts may share a
/// name), and insertion order is content, so there is no "unsorted" spelling
/// of the same list to refuse.
fn take_sections(
    reader: &mut Reader<'_>,
    tolerance: &Tolerance,
) -> Result<Vec<(String, CPlane)>, LoadError> {
    let refused = LoadError::Refused {
        part: Part::Section,
    };
    let count = take_len(reader, Part::Section, FRAME_ENTRY_BYTES)?;
    let mut sections = Vec::with_capacity(count);
    for _ in 0..count {
        let name = take_text(reader)?;
        let origin = reader.dvec3()?;
        let x = reader.dvec3()?;
        let y = reader.dvec3()?;
        let z = reader.dvec3()?;
        let frame = CPlane::from_parts(origin, x, y, z, tolerance).ok_or(refused)?;
        sections.push((name, frame));
    }
    Ok(sections)
}

// -- params (`TOOL-449`) --------------------------------------------------------

/// Write the document's named parameters. Called only at v6 (`encode` gates
/// on the schema), where the block is **always present** — a `0` count is
/// the ordinary "no params" spelling, legal here because the schema version
/// itself tells the reader the block exists, which is what the bump bought
/// (the same answer the curve-owner count took at v3, the contour settings
/// took at v4 and the section count took at v5, for the same
/// two-optional-tail reason).
///
/// Each entry is `name | tag | value`, the names in **strictly ascending
/// order** — the order [`Document::params`] iterates its `BTreeMap` in, which
/// is what makes equal documents encode to identical bytes (§4.3.1) and what
/// [`take_params`] requires. The tag table is written out beside
/// [`param_value_tag`] rather than read off the enum's declaration order,
/// `unit_tag`'s precedent: the table is the thing that must not move.
fn put_params(out: &mut Vec<u8>, document: &Document) -> Result<(), SaveError> {
    put_count(out, Part::Level, document.params().count())?;
    for (name, value) in document.params() {
        put_text(out, Part::Level, name)?;
        put_param_value(out, value)?;
    }
    Ok(())
}

/// The tag byte each [`ParamValue`] variant spends on the wire. The format's
/// numbering is this file's own — the type's discriminant is not a byte —
/// and a new variant's constant lands beside these (`TOOL-482` names a
/// datum-binding kind): additive tag space, never a moved byte.
const PARAM_LENGTH: u8 = 0;
const PARAM_ANGLE: u8 = 1;
const PARAM_NUMBER: u8 = 2;
const PARAM_BOOLEAN: u8 = 3;
const PARAM_TEXT: u8 = 4;

fn param_value_tag(value: &ParamValue) -> u8 {
    match value {
        ParamValue::Length(_) => PARAM_LENGTH,
        ParamValue::Angle(_) => PARAM_ANGLE,
        ParamValue::Number(_) => PARAM_NUMBER,
        ParamValue::Boolean(_) => PARAM_BOOLEAN,
        ParamValue::Text(_) => PARAM_TEXT,
    }
}

fn put_param_value(out: &mut Vec<u8>, value: &ParamValue) -> Result<(), SaveError> {
    put_u8(out, param_value_tag(value));
    match value {
        ParamValue::Length(metres) | ParamValue::Angle(metres) | ParamValue::Number(metres) => {
            put_f64(out, *metres);
        }
        ParamValue::Boolean(value) => put_present(out, *value),
        ParamValue::Text(value) => put_text(out, Part::Level, value)?,
    }
    Ok(())
}

/// Read the params block. Called only at v6, where the block is always
/// present — see [`put_params`] for why a `0` count is legal here and would
/// not be under the stored frames' absent-when-empty rule.
///
/// Refused, in order: a name that does not sort strictly after the one
/// before it (a repeat has no defined reading, and unsorted entries are a
/// second encoding of the same map), an unknown value tag, and a non-finite
/// scalar — every one through [`ParamValue`]'s own constructors, §4.3.3.
fn take_params(reader: &mut Reader<'_>) -> Result<Vec<(String, ParamValue)>, LoadError> {
    let refused = LoadError::Refused { part: Part::Level };
    let count = take_len(reader, Part::Level, PARAM_ENTRY_BYTES)?;

    let mut params: Vec<(String, ParamValue)> = Vec::with_capacity(count);
    for _ in 0..count {
        let name = take_text(reader)?;
        if params
            .last()
            .is_some_and(|(previous, _)| previous.as_str() >= name.as_str())
        {
            return Err(refused);
        }
        let value = match reader.tag(Part::Level, PARAM_TEXT + 1)? {
            PARAM_LENGTH => ParamValue::length(reader.f64()?).ok_or(refused)?,
            PARAM_ANGLE => ParamValue::angle(reader.f64()?).ok_or(refused)?,
            PARAM_NUMBER => ParamValue::number(reader.f64()?).ok_or(refused)?,
            PARAM_BOOLEAN => ParamValue::boolean(reader.present(Part::Boolean)?),
            _ => ParamValue::text(take_text(reader)?),
        };
        params.push((name, value));
    }
    Ok(params)
}

/// Fewest bytes one param entry can occupy: a name length, a value tag.
const PARAM_ENTRY_BYTES: usize = 4 + 1;

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    /// The axes of a frame turned 30° about Z, as **stored** — not
    /// reconstructed. `F1a` measured that re-normalising loses 94% of rotated
    /// frames bit for bit, so a codec that rebuilt through `CPlane::new` would
    /// make `decode(encode(s)) == s` false for exactly the planes worth storing.
    fn turned() -> [DVec3; 4] {
        let (sin, cos) = (30.0f64).to_radians().sin_cos();
        [
            DVec3::new(1.5, -2.0, 3.25),
            DVec3::new(cos, sin, 0.0),
            DVec3::new(-sin, cos, 0.0),
            DVec3::Z,
        ]
    }

    /// A document with a level *and* two stored frames, one of them oblique —
    /// the shape `TOOL-106` adds, and the shape a v1 file cannot contain.
    fn with_stored_frames() -> Document {
        let mut document = Document::new();
        let tolerance = *document.tolerance();
        document.add_level(Level::new("Ground Floor", 0.0).expect("a finite elevation"));

        let [origin, x, y, z] = turned();
        document.store_frame(
            "Section A",
            CPlane::from_parts(origin, x, y, z, &tolerance).expect("orthonormal within tolerance"),
        );
        // The empty string is a name and not an absence — `put_text` writes it,
        // and it sorts first, so it also pins the ordering rule's lower end.
        document.store_frame("", CPlane::world());
        document
    }

    /// The same document with nothing stored: the byte prefix every file written
    /// before this block existed stops at.
    fn without_stored_frames() -> Document {
        let mut document = with_stored_frames();
        document.remove_stored_frame("Section A");
        document.remove_stored_frame("");
        assert_eq!(document.stored_frames().count(), 0);
        document
    }

    /// §4.3.4 for the sections block (`TOOL-203`): the list comes back whole —
    /// insertion order kept, both cuts under one name kept, and each frame's
    /// axes the `f64` triples that were written rather than re-derived ones
    /// (`F1a`'s rule, which is exactly the stored frames' above).
    #[test]
    fn sections_survive_the_round_trip() {
        let mut document = with_stored_frames();
        let tolerance = *document.tolerance();
        let [origin, x, y, z] = turned();
        let oblique =
            CPlane::from_parts(origin, x, y, z, &tolerance).expect("orthonormal within tolerance");
        // Two cuts under ONE name, at different frames: the case a map could
        // not carry, which is the whole of why the list is a `Vec`
        // (`Document::sections`'s own words) — and why the codec keeps
        // insertion order rather than sorting.
        document.add_section("A", oblique);
        document.add_section("A", CPlane::world());

        let back = decode(
            &encode(&document, SchemaVersion::CURRENT).expect("a small document"),
            SchemaVersion::CURRENT,
        )
        .expect("its own bytes");
        assert_eq!(back, document);

        let sections: Vec<(&str, CPlane)> = back.sections().collect();
        assert_eq!(sections.len(), 2, "both cuts under one name survive");
        assert_eq!(sections[0].0, "A");
        assert_eq!(sections[1].0, "A");
        assert_eq!(sections[0].1.origin(), origin);
        assert_eq!(sections[0].1.x_axis(), x, "axes must not be re-derived");
        assert_eq!(sections[0].1.y_axis(), y, "axes must not be re-derived");
        assert_eq!(sections[0].1.z_axis(), z, "axes must not be re-derived");
        assert_eq!(sections[1].1, CPlane::world(), "insertion order is content");
    }

    /// Every way the sections block can be a thing this build would never
    /// write is a refusal, not a repair (§4.3.3): an axis triple no `CPlane`
    /// constructor accepts, and the trailing byte a well-formed tail must not
    /// be followed by. What is deliberately NOT here is the stored frames'
    /// repeat-and-order pair — a repeated name and any insertion order are
    /// content in a `Vec`, which `sections_survive_the_round_trip` pins by
    /// carrying both. The zero count is legal here — the version itself says
    /// the block exists, which is the whole of what the bump bought and why
    /// this block does not share the frames' absent-when-empty rule — so
    /// `without_stored_frames` above, which stores no cut, is the standing
    /// witness for it.
    #[test]
    fn a_sections_block_this_build_would_not_write_is_refused() {
        // The v5 prefix: everything up to the section count, with the block
        // itself absent. `without_stored_frames` holds no sections either, so
        // its v5 encoding ends exactly at the count this block rewrites.
        let mut prefix =
            encode(&without_stored_frames(), SchemaVersion::new(5)).expect("no sections");
        prefix.truncate(prefix.len() - 4); // drop the `0` section count
        let world = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z];
        let entry = |out: &mut Vec<u8>, name: &str, axes: [DVec3; 4]| {
            put_text(out, Part::Section, name).expect("a short name");
            for axis in axes {
                put_dvec3(out, axis);
            }
        };
        // A block ends the chunk: at v5 the stored-frames tail is
        // absent-when-empty, so the *last* entry's four vectors are the
        // prefix that tail's absence is read against — and a truncation
        // there would read as a damaged count rather than as the cut's own
        // damage. One well-formed frame rides behind the block under test
        // so a refusal lands on the cut, where the reader looking for it
        // will find it.
        let block = |entries: &[(&str, [DVec3; 4])]| {
            let mut out = prefix.clone();
            put_count(&mut out, Part::Section, entries.len()).expect("a short list");
            for (name, axes) in entries {
                entry(&mut out, name, *axes);
            }
            put_count(&mut out, Part::NamedFrame, 1).expect("one frame");
            entry(&mut out, "frame", world);
            out
        };
        let at = SchemaVersion::new(5);

        // An axis triple no `CPlane` constructor would accept: a file is not
        // a way past a check.
        let skewed = [DVec3::ZERO, DVec3::X, DVec3::X, DVec3::Z];
        assert_eq!(
            decode(&block(&[("A", skewed)]), at),
            Err(LoadError::Refused {
                part: Part::Section
            })
        );

        // A well-formed block ends where the frames begin, and what a
        // decoder did not read it did not check: the one byte appended to
        // the frame block's end is trailing damage, not a second spelling.
        let mut trailing = block(&[("A", world)]);
        assert!(
            decode(&trailing, at).is_ok(),
            "the block itself is fine: {:?}",
            decode(&trailing, at).err()
        );
        trailing.push(0);
        assert_eq!(
            decode(&trailing, at),
            Err(LoadError::TrailingBytes {
                part: Part::Document,
                extra: 1,
            })
        );
    }

    /// §4.3.4 for the new block, and `F1a`'s verbatim rule with it: the frames
    /// come back as the document's own `PartialEq` compares them, and each axis
    /// is the `f64` triple that was written rather than a re-derived one.
    #[test]
    fn stored_frames_survive_the_round_trip() {
        let document = with_stored_frames();
        let back = decode(
            &encode(&document, SchemaVersion::CURRENT).expect("a small document"),
            SchemaVersion::CURRENT,
        )
        .expect("its own bytes");
        assert_eq!(back, document);

        let (_, frame) = back
            .stored_frames()
            .find(|(name, _)| *name == "Section A")
            .expect("the oblique frame");
        let [origin, x, y, z] = turned();
        assert_eq!(frame.origin(), origin);
        assert_eq!(frame.x_axis(), x, "axes must not be re-derived");
        assert_eq!(frame.y_axis(), y, "axes must not be re-derived");
        assert_eq!(frame.z_axis(), z, "axes must not be re-derived");
    }

    /// **An empty map costs only the frame block's own bytes**, which is the
    /// whole of the version answer (§4.3.2): at v3 the curve-owner count is
    /// always present (`head.rs`'s CURRENT note), so a no-frame document's
    /// payload ends with that count and a document with frames appends the
    /// frame block after it — no byte position that exists in a v1 file
    /// changed meaning, and a payload that stops where a v1 payload stops
    /// still decodes — as a document with no stored frames.
    #[test]
    fn a_document_with_no_stored_frames_writes_no_block_at_all() {
        let document = without_stored_frames();
        let without = encode(&document, SchemaVersion::CURRENT).expect("no stored frames");
        let with =
            encode(&with_stored_frames(), SchemaVersion::CURRENT).expect("two stored frames");

        // At v3 the shared prefix ends at the owner count (always written);
        // the frame block — count and entries — is what `with` adds.
        assert_eq!(
            &with[..without.len()],
            &without[..],
            "everything before the frame block is shared"
        );
        assert!(
            without.len() < with.len(),
            "and the frames cost their bytes"
        );

        let back = decode(&without, SchemaVersion::CURRENT).expect("the shape every v1 file has");
        assert_eq!(back, document);
        assert_eq!(back.stored_frames().count(), 0);
    }

    /// Every way the block can be a thing this build would never write is a
    /// refusal, not a repair (§4.3.3) — and each one is a document that would
    /// otherwise have had two encodings, or a name with two answers, or a frame
    /// no `CPlane` constructor accepts.
    #[test]
    fn a_stored_frame_block_this_build_would_not_write_is_refused() {
        let refused = Err(LoadError::Refused {
            part: Part::NamedFrame,
        });
        let prefix =
            encode(&without_stored_frames(), SchemaVersion::CURRENT).expect("no stored frames");
        let entry = |out: &mut Vec<u8>, name: &str, axes: [DVec3; 4]| {
            put_text(out, Part::NamedFrame, name).expect("a short name");
            for axis in axes {
                put_dvec3(out, axis);
            }
        };
        let block = |entries: &[(&str, [DVec3; 4])]| {
            let mut out = prefix.clone();
            put_count(&mut out, Part::NamedFrame, entries.len()).expect("a short list");
            for (name, axes) in entries {
                entry(&mut out, name, *axes);
            }
            out
        };

        let world = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z];
        // A block that declares nothing: absence is how an empty map is spelt,
        // and a second spelling is a second encoding of one document.
        assert_eq!(decode(&block(&[]), SchemaVersion::CURRENT), refused);
        // A repeated name has no defined reading, and a `BTreeMap` would keep
        // the last silently.
        assert_eq!(
            decode(
                &block(&[("A", world), ("A", world)]),
                SchemaVersion::CURRENT
            ),
            refused
        );
        // Descending — or merely unsorted — entries are the same map written a
        // second way, which §4.3.1's determinism cannot have.
        assert_eq!(
            decode(
                &block(&[("B", world), ("A", world)]),
                SchemaVersion::CURRENT
            ),
            refused
        );
        // An axis triple no `CPlane` constructor would accept: a file is not a
        // way past a check.
        let skewed = [DVec3::ZERO, DVec3::X, DVec3::X, DVec3::Z];
        assert_eq!(
            decode(&block(&[("A", skewed)]), SchemaVersion::CURRENT),
            refused
        );

        // A well-formed block still ends the chunk: what a decoder did not read,
        // it did not check.
        let mut trailing = block(&[("A", world)]);
        assert!(
            decode(&trailing, SchemaVersion::CURRENT).is_ok(),
            "the block itself is fine"
        );
        trailing.push(0);
        assert_eq!(
            decode(&trailing, SchemaVersion::CURRENT),
            Err(LoadError::TrailingBytes {
                part: Part::Document,
                extra: 1,
            })
        );
    }

    /// A document with parameters of every kind — the shape `TOOL-449` adds,
    /// and the block's determinism case: insertion out of name order, so the
    /// round trip's byte-identity pins the `BTreeMap`'s ascending iteration
    /// rather than the caller's order.
    fn with_params() -> Document {
        let mut document = Document::new();
        document
            .add_param("Width", ParamValue::length(0.45).expect("finite"))
            .expect("a fresh name");
        document
            .add_param("Angle", ParamValue::angle(0.5).expect("finite"))
            .expect("a fresh name");
        document
            .add_param("Storeys", ParamValue::number(3.0).expect("finite"))
            .expect("a fresh name");
        document
            .add_param("External", ParamValue::boolean(true))
            .expect("a fresh name");
        // The empty string is a name and not an absence — `put_text` writes
        // it, and it sorts first, so it also pins the ordering rule's lower
        // end (the stored frames' own witness).
        document
            .add_param("", ParamValue::text("north wing"))
            .expect("a fresh name");
        document
    }

    /// §4.3.4 for the params block (`TOOL-449`): the map comes back whole —
    /// every kind, every value — and the round trip is byte-identical out of
    /// insertion order, which is what the ascending-name rule exists for.
    #[test]
    fn params_survive_the_round_trip() {
        let document = with_params();
        let bytes = encode(&document, SchemaVersion::CURRENT).expect("a small document");
        let back = decode(&bytes, SchemaVersion::CURRENT).expect("its own bytes");
        assert_eq!(back, document);
        assert_eq!(
            encode(&back, SchemaVersion::CURRENT).expect("the same document"),
            bytes,
            "equal documents encode to identical bytes (§4.3.1)"
        );
    }

    /// **No params cost only the count**, which is the whole of the version
    /// answer (§4.3.2): the block is always present at v6 (the version itself
    /// disambiguates, what the bump bought), so a no-param document writes a
    /// `0` count where a v5 file wrote nothing — and a v5 read of the same
    /// document writes no block at all, the honest "the format predates a
    /// persistable parameter" spelling the georef datum arm set.
    #[test]
    fn a_document_with_no_params_writes_only_the_count_at_v6() {
        let document = Document::new();
        let at_v6 = encode(&document, SchemaVersion::CURRENT).expect("v6 is current");
        let at_v5 = encode(&document, SchemaVersion::new(5)).expect("v5 still writes");

        assert_eq!(at_v6.len(), at_v5.len() + 4, "the whole cost is the count");
        let back = decode(&at_v6, SchemaVersion::CURRENT).expect("its own bytes");
        assert_eq!(back, document);
        assert_eq!(back.params().count(), 0);
        // And the v5 spelling still decodes as the empty map: a file that
        // predates the block carries no params, the honest reading.
        let back_v5 = decode(&at_v5, SchemaVersion::new(5)).expect("a v5 file");
        assert_eq!(back_v5.params().count(), 0);
    }

    /// Every way the block can be a thing this build would never write is a
    /// refusal, not a repair (§4.3.3) — a second spelling of the empty map, a
    /// name with two answers, a tag nobody spends, a scalar no constructor
    /// accepts.
    #[test]
    fn a_params_block_this_build_would_not_write_is_refused() {
        let refused = Err(LoadError::Refused { part: Part::Level });
        // The prefix is a no-param document's bytes **up to the param
        // count**: the v6 walk ends an empty document with the `0` count,
        // and the block under test rewrites from exactly there — the
        // position `take_params` meets, after the sections and before the
        // frames tail.
        let mut prefix = encode(&Document::new(), SchemaVersion::CURRENT).expect("no params");
        prefix.truncate(prefix.len() - 4); // drop the `0` param count
                                           // A well-formed params block, then the stored-frames tail that must
                                           // follow it — the section-block test's own shape: a block does not
                                           // end the chunk here (the frames tail is where the chunk ends), so a
                                           // refusal must land on the param, where the reader looking for it
                                           // will find it, rather than read as a damaged frame count. One
                                           // well-formed frame rides behind the block under test.
        let frame_tail = {
            let mut out = Vec::new();
            put_count(&mut out, Part::NamedFrame, 1).expect("one frame");
            put_text(&mut out, Part::NamedFrame, "frame").expect("a short name");
            for axis in [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z] {
                put_dvec3(&mut out, axis);
            }
            out
        };
        let block = |entries: &[(&str, u8, &[u8])]| {
            let mut out = prefix.clone();
            put_count(&mut out, Part::Level, entries.len()).expect("a short list");
            for (name, tag, payload) in entries {
                put_text(&mut out, Part::Level, name).expect("a short name");
                put_u8(&mut out, *tag);
                out.extend_from_slice(payload);
            }
            out.extend_from_slice(&frame_tail);
            out
        };
        let metres = |v: f64| v.to_le_bytes();

        // The zero count is LEGAL here — the version itself says the block
        // exists, which is the whole of what the bump bought and why this
        // block does not share the frames' absent-when-empty rule — so the
        // standing witnesses are the three refusals below. A repeated name
        // has no defined reading, and a `BTreeMap` would keep the last
        // silently.
        assert_eq!(
            decode(
                &block(&[
                    ("A", PARAM_NUMBER, &metres(1.0)),
                    ("A", PARAM_NUMBER, &metres(2.0))
                ]),
                SchemaVersion::CURRENT
            ),
            refused
        );
        // Descending entries are the same map written a second way, which
        // §4.3.1's determinism cannot have.
        assert_eq!(
            decode(
                &block(&[
                    ("B", PARAM_NUMBER, &metres(1.0)),
                    ("A", PARAM_NUMBER, &metres(2.0))
                ]),
                SchemaVersion::CURRENT
            ),
            refused
        );
        // A tag no variant spends: guessing the nearest kind is exactly the
        // unwithdrawable acceptance invariant 8 warns about. The reader's own
        // refusal names the tag, the same answer `take_class`'s bound gives.
        assert_eq!(
            decode(
                &block(&[("A", PARAM_TEXT + 1, &metres(1.0))]),
                SchemaVersion::CURRENT
            ),
            Err(LoadError::UnknownVariant {
                part: Part::Level,
                tag: PARAM_TEXT + 1,
            })
        );
        // A scalar no constructor accepts: a file is not a way past a check,
        // and a NaN param would make `Document::eq` answer false to itself.
        assert_eq!(
            decode(
                &block(&[("A", PARAM_LENGTH, &metres(f64::NAN))]),
                SchemaVersion::CURRENT
            ),
            refused
        );

        // A well-formed block still ends the chunk: what a decoder did not
        // read, it did not check (the stored frames' own last witness).
        let mut good = block(&[("A", PARAM_NUMBER, &metres(1.0))]);
        assert_eq!(
            decode(&good, SchemaVersion::CURRENT)
                .expect("a well-formed block")
                .param("A"),
            Some(&ParamValue::Number(1.0))
        );
        good.push(0);
        assert_eq!(
            decode(&good, SchemaVersion::CURRENT),
            Err(LoadError::TrailingBytes {
                part: Part::Document,
                extra: 1,
            })
        );
    }

    /// A param block ahead of a stored frame: both optional tails present, in
    /// the only order the writer produces — params first, frames after — and
    /// each read by its own walk. This is the case the one-writer argument
    /// covers: the position disambiguates because nothing else could write
    /// bytes there.
    #[test]
    fn params_and_stored_frames_survive_the_round_trip_together() {
        let mut document = with_params();
        let tolerance = *document.tolerance();
        let [origin, x, y, z] = turned();
        document.store_frame(
            "Section A",
            CPlane::from_parts(origin, x, y, z, &tolerance).expect("orthonormal within tolerance"),
        );

        let bytes = encode(&document, SchemaVersion::CURRENT).expect("a small document");
        let back = decode(&bytes, SchemaVersion::CURRENT).expect("its own bytes");
        assert_eq!(back, document);
        assert_eq!(back.params().count(), 5);
        assert_eq!(back.stored_frames().count(), 1);
    }

    /// §4.3.4 for the door/window contract (task `TOOL-216`): the two new
    /// class tags (9, 10) and the filling relation's tag (1) ride inside the
    /// v5 layout — the reserved-field answer `7.2` set, which `class_tag`'s
    /// note states — so the document comes back whole and `SchemaVersion::
    /// CURRENT` never moved.
    #[test]
    fn a_filling_door_and_window_survive_the_round_trip() {
        let mut document = Document::new();
        let wall = document.add_element(ElementClass::Wall);
        let opening = document.add_element(ElementClass::Opening);
        document.void(wall, opening).expect("legal void");
        let door = document.add_element(ElementClass::Door);
        let window_opening = document.add_element(ElementClass::Opening);
        document
            .void(wall, window_opening)
            .expect("a wall holds two voids");
        let window = document.add_element(ElementClass::Window);
        document.fill(opening, door).expect("legal fill");
        document.fill(window_opening, window).expect("legal fill");

        let back = decode(
            &encode(&document, SchemaVersion::CURRENT).expect("a small document"),
            SchemaVersion::CURRENT,
        )
        .expect("its own bytes");
        assert_eq!(back, document);
        // The relations came back as the kinds they were written as, not
        // degraded to the one kind a v1 file knows.
        assert_eq!(back.filling_of(opening), Some(door));
        assert_eq!(back.filling_of(window_opening), Some(window));
        assert_eq!(back.host_of(opening), Some(wall));
        assert!(back.validate().is_empty());
    }

    // -- the save-path quarantine (`TOOL-439`) --------------------------------

    /// One wall over one solid whose topology has been damaged into a red
    /// verdict — the state `move_element`'s TOOL-427 class leaves in memory:
    /// the document coherent, the solid it points at not. Built with the
    /// topology's own test-only remover, which is exactly how
    /// `persist::tests`'s whole-file refusal fixture builds the same class.
    fn wall_over_a_damaged_solid() -> (Document, Topology, ElementId) {
        use crate::kernel::topo::test_shapes;
        use crate::kernel::topo::validate::EntityRef;

        let (mut topology, solid) = test_shapes::box_solid(4.0, 0.3, 2.7);
        let mut document = Document::new();
        let wall = document.add_element(ElementClass::Wall);
        document
            .element_mut(wall)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("an authored wall may carry a solid");
        // Damage arrives AFTER the handle is stored — the point: nothing the
        // document did was wrong, and the seam that lets it through is the
        // mutation that never re-validated.
        let face = topology.faces().ids().next().expect("a box has faces");
        topology.remove_for_test(EntityRef::Face(face));
        assert!(
            !crate::kernel::topo::validate_solid(&topology, solid, document.tolerance()).is_empty(),
            "the fixture must actually be red, or the tests below prove nothing"
        );
        (document, topology, wall)
    }

    /// The seam itself: `validate_geometry` names the element pointing at the
    /// defective solid, and leaves a clean document and an orphaned solid
    /// alone — the two things it must not report, because an orphan is the
    /// whole-file sweep's verdict, not the document's.
    #[test]
    fn validate_geometry_names_only_the_element_pointing_at_a_red_solid() {
        let (document, topology, wall) = wall_over_a_damaged_solid();
        let report = document.validate_geometry(&topology);
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].element, wall);
        assert!(report[0].defects > 0);

        // A clean document reports nothing, and pays the walk — the happy
        // path the save takes almost always.
        let (clean_topology, clean_solid) =
            crate::kernel::topo::test_shapes::box_solid(4.0, 0.3, 2.7);
        let mut clean = Document::new();
        let clean_wall = clean.add_element(ElementClass::Wall);
        clean
            .element_mut(clean_wall)
            .expect("just added")
            .set_solid(Some(clean_solid))
            .expect("an authored wall may carry a solid");
        assert!(clean.validate_geometry(&clean_topology).is_empty());

        // An orphaned defective solid — present in the arena, pointed at by
        // nothing — is NOT this report's: `file::decode`'s whole-arena sweep
        // owns the file's verdict on it.
        let orphan = Document::new();
        assert!(orphan.validate_geometry(&topology).is_empty());
    }

    /// What "quarantine" means in bytes: the save **succeeds**, the element
    /// decodes with its solid handle absent, and everything else about it —
    /// class, level, properties — survives. The defective geometry never
    /// reaches a file.
    #[test]
    fn a_defective_solid_is_quarantined_out_of_the_save() {
        let (mut document, topology, wall) = wall_over_a_damaged_solid();
        let ground = document.add_level(Level::new("Ground Floor", 0.0).expect("finite"));
        assert!(document.assign_level(wall, Some(ground)));
        document
            .element_mut(wall)
            .expect("live")
            .add_property_set(PropertySet::new("Pset_WallCommon"));

        let bytes = encode_checked(&document, &topology, SchemaVersion::CURRENT)
            .expect("a red verdict must not fail the save — that is the whole point");
        let back = decode(&bytes, SchemaVersion::CURRENT).expect("its own bytes");

        let element = back.element(wall).expect("the element survives");
        assert_eq!(
            element.solid(),
            None,
            "the defective geometry is quarantined"
        );
        assert_eq!(element.class(), ElementClass::Wall);
        assert_eq!(element.level(), Some(ground));
        assert_eq!(element.property_sets().len(), 1, "its properties survive");
        // And the document in memory was never edited: the quarantine lives
        // in the bytes, not in the session.
        assert_eq!(
            document.element(wall).expect("live").solid(),
            element_over_solid(&topology),
            "the session keeps its state; only the file is protected"
        );
    }

    /// The solid the fixture's wall points at — the assertion above's way of
    /// saying "unchanged" without hard-coding a handle.
    fn element_over_solid(topology: &Topology) -> Option<SolidId> {
        topology.solids().ids().next()
    }

    /// The determinism the save-path check must not cost: a clean document
    /// encodes byte-identical through the checked and the unchecked door —
    /// the quarantine is invisible until it fires, and no byte position a
    /// clean document reaches changed meaning.
    #[test]
    fn a_clean_document_encodes_identically_through_both_doors() {
        let (topology, solid) = crate::kernel::topo::test_shapes::box_solid(4.0, 0.3, 2.7);
        let mut document = Document::new();
        let wall = document.add_element(ElementClass::Wall);
        document
            .element_mut(wall)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("an authored wall may carry a solid");

        let checked =
            encode_checked(&document, &topology, SchemaVersion::CURRENT).expect("a clean document");
        let unchecked = encode(&document, SchemaVersion::CURRENT).expect("a clean document");
        assert_eq!(checked, unchecked);
    }

    /// The label the warning prints: a named element reads as its name, an
    /// unnamed one as its handle — never empty, and one vocabulary with
    /// `ModelIssue`'s report.
    #[test]
    fn the_quarantine_label_prefers_the_elements_name() {
        let mut document = Document::new();
        let named = document.add_element(ElementClass::Wall);
        document
            .element_mut(named)
            .expect("just added")
            .set_name(Some("Party wall".to_string()));
        assert_eq!(element_label(&document, named), "'Party wall'");

        let unnamed = document.add_element(ElementClass::Wall);
        let label = element_label(&document, unnamed);
        assert!(label.starts_with("element "), "{label}");
        assert!(!label.is_empty());
    }
}
