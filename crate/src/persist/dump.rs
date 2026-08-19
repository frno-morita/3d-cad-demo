//! The `dump` dev command: an `.aurora` file read back out as text. Task `F1c`.
//!
//! PERSISTENCE.md §4.1 spends one clause justifying a binary container —
//! "debuggability is recovered instead by a `dump` dev command that prints a
//! decoded snapshot" — and this is that command. Without it the only way to
//! look at a file that will not open is a hex editor, and every typed refusal
//! the loader can raise ([`FeatureCounterBehind`](super::LoadError), a solid
//! that fails validation) names an entity nobody can see.
//!
//! ```text
//! cargo run --example dump -- path/to/file.aurora
//! ```
//!
//! ## Why it returns a `String` and cannot fail
//!
//! **The whole value is the output on files that do *not* load.** A
//! `Result<String, LoadError>` would hand back the one thing the caller already
//! knew — that the file is bad — and throw away the head, the chunk table and
//! however much of the document decoded before the damage. So [`dump`] takes
//! bytes and returns text: bytes that are not an Aurora file at all still get a
//! report saying so, and every refusal is printed *in place*, with everything
//! decoded before it kept.
//!
//! That shape only holds if nothing here panics. It walks with the loader's own
//! [`Reader`] and [`scan_frame`], which are the hostile-input primitives §4.3.3
//! requires (length-checked, never allocating on a number out of the file), and
//! it treats every decode as a value to report rather than a step to take.
//!
//! ## Why it walks the file itself instead of calling `decode`
//!
//! [`decode`] is all-or-nothing by design: one bad byte in `TOPO` and the
//! document, the head and the chunk table go with it. A dump walks the same
//! layers in the same order and reports each one, so damage costs a reader
//! only what is *after* it.
//!
//! Two things keep that from becoming a second, drifting parser:
//!
//! - **Every layer is decoded by the code that normally decodes it** —
//!   [`Head::decode`], [`doc::decode`], [`topo::decode`], [`view::decode`],
//!   [`Document::validate`], [`validate_solid`]. Nothing here re-implements a
//!   rule, so nothing here can disagree with one.
//! - **The verdict line re-runs [`decode`] on the whole file.** Whether the
//!   file opens is answered by the loader, not by this module's reading of it.
//!
//! ## What it is not
//!
//! Not a wasm export and not an app surface (P1 keeps the boundary `F2`'s, and
//! the user-facing refusal path is `F2`'s typed errors). No new dependency, no
//! serde (P2), and no writing: `dump` reads.
//!
//! **D12 room.** §7's future chunks — an op-log, thumbnails — need nothing here:
//! an id this build has never heard of already prints as a chunk-table row with
//! its length and checksum, which is what a reader wants from a chunk nobody
//! can decode yet.

use super::bytes::Reader;
use super::chunk::{scan_frame, ChunkId};
use super::container::{CONTAINER_VERSION, MAGIC};
use super::crc::crc32;
use super::error::escaped;
use super::file::{decode, highest_recipe_feature, DOC, TOPO, VIEW};
use super::head::{Head, SchemaVersion};
use super::{doc, topo, view};
use crate::cplane::CPlane;
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::id::EntityId;
use crate::kernel::topo::{validate_solid, Topology};
use crate::model::{Document, DrawnCurve};
use glam::DVec3;

/// Read an `.aurora` file out as human-readable text.
///
/// Never fails and never panics: bytes that are not a document at all, a file
/// cut off mid-chunk and a file whose checksums are wrong all produce a report
/// rather than an error, because a reader reaching for this already has bytes
/// something else refused.
///
/// ```
/// use aurora::persist::{dump, encode, DocumentFile, DocumentId, Head, Timestamp};
/// use aurora::command::history::Snapshot;
///
/// let head = Head::new(DocumentId::from_bytes([0x42; 16]), Timestamp::from_millis(0));
/// let bytes = encode(&DocumentFile::new(head, Snapshot::default())).expect("an empty document");
///
/// let report = dump(&bytes);
/// assert!(report.contains("opens"), "{report}");
///
/// // And the case the command exists for: bytes nothing will open.
/// assert!(dump(b"some other format").contains("not an Aurora document"));
/// ```
pub fn dump(bytes: &[u8]) -> String {
    let mut report = Report::new();
    report.line(&format!("aurora dump — {} byte(s)", bytes.len()));

    let framing = container(&mut report, bytes);
    let head = head_section(&mut report, &framing);
    let document = document_section(&mut report, &framing);
    let topology = topology_section(&mut report, &framing, document.as_ref());
    checks(
        &mut report,
        head.as_ref(),
        document.as_ref(),
        topology.as_ref(),
    );
    viewpoint(&mut report, &framing);
    verdict(&mut report, bytes);

    report.finish()
}

// -- the report ----------------------------------------------------------------

/// The text under construction.
///
/// A plain `String` and three writers, rather than [`std::fmt::Write`]: writing
/// to a `String` cannot fail, and a `Result` at every line would be error
/// handling for an error that does not exist.
struct Report {
    out: String,
}

impl Report {
    fn new() -> Self {
        Self { out: String::new() }
    }

    /// A line at the left margin.
    fn line(&mut self, text: &str) {
        self.out.push_str(text);
        self.out.push('\n');
    }

    /// A section heading, with a blank line before it.
    fn section(&mut self, name: &str) {
        self.out.push('\n');
        self.line(name);
    }

    /// A `name  value` row inside a section. The name is truncated to the
    /// 16-column gutter — a name that does not fit would swallow the gutter
    /// between the two and make the row unreadable, so a longer label is
    /// shortened at the call site, not accommodated here.
    fn field(&mut self, name: &str, value: &str) {
        assert!(
            name.len() <= 16,
            "a field name must fit the gutter: {name:?} does not"
        );
        self.line(&format!("  {name:<16}{value}"));
    }

    /// A row of a list under a field: one level, one element, one chunk.
    fn item(&mut self, text: &str) {
        self.line(&format!("    {text}"));
    }

    fn finish(self) -> String {
        self.out
    }
}

// -- the container -------------------------------------------------------------

/// What the frame walk found, in file order, checksums unjudged.
struct Framing<'a> {
    frames: Vec<(usize, super::chunk::Frame<'a>)>,
}

impl<'a> Framing<'a> {
    /// The payload of the first chunk with this id, whatever its checksum said.
    ///
    /// First rather than only: duplicate ids are reported by [`container`] and
    /// refused by [`decode`], and a dump that showed nothing because a file
    /// carries two `DOC ` chunks would be useless in exactly the case it is for.
    fn payload(&self, id: ChunkId) -> Option<&'a [u8]> {
        self.frames
            .iter()
            .find(|(_, frame)| frame.chunk.id() == id)
            .map(|(_, frame)| frame.chunk.payload())
    }
}

/// Magic, container version, the chunk table, and the two structural rules the
/// loader checks before it interprets a byte of payload.
fn container<'a>(report: &mut Report, bytes: &'a [u8]) -> Framing<'a> {
    report.section("container");
    let mut framing = Framing { frames: Vec::new() };

    let mut reader = Reader::new(bytes);
    match reader.take(MAGIC.len()) {
        Ok(found) if found == &MAGIC[..] => report.field("magic", "AURORA\\0"),
        Ok(found) => {
            report.field(
                "magic",
                &format!("{} — not an Aurora document", escaped(found)),
            );
            return framing;
        }
        Err(error) => {
            report.field("magic", &format!("unreadable — {error}"));
            return framing;
        }
    }

    match reader.u16() {
        Ok(version) if version == CONTAINER_VERSION => report.field("version", &version.to_string()),
        Ok(version) => report.field(
            "version",
            &format!("{version} — this build frames version {CONTAINER_VERSION}, so the chunk table below is a guess"),
        ),
        Err(error) => {
            report.field("version", &format!("unreadable — {error}"));
            return framing;
        }
    }

    // The walk stops at the first frame that cannot be *framed* — a length that
    // runs off the end leaves nothing to resynchronise on — but not at one that
    // merely fails its checksum, which is the damage a reader most wants to see
    // past.
    let mut stopped = None;
    while reader.remaining() > 0 {
        let start = reader.position();
        match scan_frame(&mut reader) {
            Ok(frame) => framing.frames.push((start, frame)),
            Err(error) => {
                stopped = Some((start, error));
                break;
            }
        }
    }

    report.field("chunks", &format!("{} framed", framing.frames.len()));
    for (start, frame) in &framing.frames {
        let criticality = if frame.chunk.id().is_critical() {
            "critical"
        } else {
            "ancillary"
        };
        let checksum = if frame.checksum_ok() {
            format!("crc {:#010x} ok", frame.stored)
        } else {
            format!(
                "crc MISMATCH: stores {:#010x}, computes {:#010x}",
                frame.stored, frame.computed
            )
        };
        report.item(&format!(
            "{:<6} at {start:<8} {:>10} byte(s)  {criticality:<9}  {checksum}",
            frame.chunk.id().to_string(),
            frame.chunk.payload().len(),
        ));
    }
    if let Some((start, error)) = stopped {
        report.item(&format!("stopped at byte {start} — {error}"));
    }

    structure(report, &framing);
    file_checksum(report, bytes, &framing);
    framing
}

/// `HEAD` first, `END` last, no id twice — the three rules
/// [`Container::read`](super::Container::read) enforces, reported rather than
/// obeyed.
fn structure(report: &mut Report, framing: &Framing<'_>) {
    let mut faults = Vec::new();
    match framing.frames.first() {
        Some((_, frame)) if frame.chunk.id() == ChunkId::HEAD => {}
        Some(_) => faults.push("the first chunk is not HEAD".to_string()),
        None => faults.push("the file frames no chunks at all".to_string()),
    }
    if let Some((_, frame)) = framing.frames.last() {
        if frame.chunk.id() != ChunkId::END {
            faults.push("the last chunk is not END".to_string());
        }
    }
    for (index, (_, frame)) in framing.frames.iter().enumerate() {
        if framing.frames[..index]
            .iter()
            .any(|(_, earlier)| earlier.chunk.id() == frame.chunk.id())
        {
            faults.push(format!("{} appears more than once", frame.chunk.id()));
        }
    }

    if faults.is_empty() {
        report.field("structure", "HEAD first, END last, every id once");
    } else {
        report.field("structure", &faults.join("; "));
    }
}

/// The whole-file checksum in `END`, which is the only thing covering the
/// framing itself.
fn file_checksum(report: &mut Report, bytes: &[u8], framing: &Framing<'_>) {
    let Some((start, frame)) = framing
        .frames
        .iter()
        .find(|(_, frame)| frame.chunk.id() == ChunkId::END)
    else {
        report.field("file crc", "no END chunk, so the file carries none");
        return;
    };

    let Ok(stored) = <[u8; 4]>::try_from(frame.chunk.payload()) else {
        report.field(
            "file crc",
            &format!(
                "END carries {} byte(s) of payload, not 4",
                frame.chunk.payload().len()
            ),
        );
        return;
    };

    let declared = u32::from_le_bytes(stored);
    let computed = crc32(&bytes[..*start]);
    if declared == computed {
        report.field("file crc", &format!("{declared:#010x} ok"));
    } else {
        report.field(
            "file crc",
            &format!("MISMATCH: stores {declared:#010x}, computes {computed:#010x}"),
        );
    }
}

// -- HEAD ----------------------------------------------------------------------

/// Identity, lineage, schema and the feature counter.
fn head_section(report: &mut Report, framing: &Framing<'_>) -> Option<Head> {
    report.section("head");
    let Some(payload) = framing.payload(ChunkId::HEAD) else {
        report.field("HEAD", "absent");
        return None;
    };

    let head = match Head::decode(payload) {
        Ok(head) => head,
        Err(error) => {
            report.field("HEAD", &format!("refused — {error}"));
            return None;
        }
    };

    report.field("schema", &head.schema.get().to_string());
    report.field(
        "writer",
        &format!(
            "{}.{}.{}",
            head.writer.major, head.writer.minor, head.writer.patch
        ),
    );
    report.field("document id", &uuid(head.document.as_bytes()));
    report.field("revision", &head.revision.to_string());
    report.field(
        "parent",
        &if head.parent.is_none() {
            "none — the first revision".to_string()
        } else {
            hex(head.parent.as_bytes())
        },
    );
    report.field("next feature", &head.next_feature.to_string());
    report.field("created", &format!("{} ms", head.created.millis()));
    report.field("modified", &format!("{} ms", head.modified.millis()));
    Some(head)
}

// -- DOC -----------------------------------------------------------------------

/// The semantic model: tolerance, unit, georeference, levels, elements, curves,
/// relations, and the stored named frames `TOOL-106` added to the chunk (**D85**)
/// — which are reported even when the block carrying them is the reason the
/// document refused, because a file whose stored frames are the problem is the
/// file this command exists to read.
fn document_section(report: &mut Report, framing: &Framing<'_>) -> Option<Document> {
    report.section("document");
    let Some(payload) = framing.payload(DOC) else {
        report.field("DOC", "absent");
        return None;
    };

    // The dump walks at the file's *own* schema, read off the head the
    // section above reported: a v1 file walked at v2 misreads its level
    // arena as a datum flag — the very ambiguity the bump exists to refuse
    // — and a dump that reports a spurious datum where the loader reads none
    // is lying about the file it was opened on. A damaged file whose head
    // will not decode falls back to CURRENT: the walk's purpose then is to
    // read past the damage, and a wrong guess is reported as what it is.
    let schema = framing
        .payload(ChunkId::HEAD)
        .and_then(|head| super::head::Head::decode(head).ok())
        .map(|head| head.schema)
        .unwrap_or(super::head::SchemaVersion::CURRENT);
    let document = match doc::decode(payload, schema) {
        Ok(document) => document,
        Err(error) => {
            report.field("DOC", &format!("refused — {error}"));
            // The refusal may BE the stored-frame block — a repeated name or a
            // skewed axis triple refuses the whole chunk, and a dump that said
            // nothing about those frames would hide the fault it exists to
            // show. Read what is readable, in place, in the tool's style —
            // the sections first: at v5 they are the block ahead of the
            // frames, and the same sentence covers a skewed cut.
            report_wire_sections(report, payload, schema);
            report_wire_stored_frames(report, payload, schema);
            return None;
        }
    };

    let frames = stored_frames_of(&document);

    let tol = document.tolerance();
    report.field(
        "tolerance",
        &format!(
            "linear {:?}  angular {:?}  join {:?}",
            tol.linear(),
            tol.angular(),
            tol.join()
        ),
    );
    report.field("display unit", document.display_unit().abbreviation());
    match document.georef() {
        None => report.field("georef", "none"),
        Some(georef) => {
            let crs = georef.target_crs();
            let named = match crs.epsg() {
                Some(code) => format!("EPSG:{code}"),
                None => crs.name().to_string(),
            };
            report.field(
                "georef",
                &format!(
                    "{named}  E {:?}  N {:?}  H {:?}  axis ({:?}, {:?})  scale {:?}",
                    georef.eastings(),
                    georef.northings(),
                    georef.orthogonal_height(),
                    georef.x_axis_abscissa(),
                    georef.x_axis_ordinate(),
                    georef.scale(),
                ),
            );
        }
    }

    report.field("levels", &document.level_count().to_string());
    for (id, level) in document.levels() {
        report.item(&format!(
            "L{}  {:?}  elevation {:?}",
            address(id.entity()),
            level.name(),
            level.elevation()
        ));
    }

    report.field("elements", &document.element_count().to_string());
    for (id, element) in document.elements() {
        let mut parts = vec![
            format!("E{}", address(id.entity())),
            format!("{:?}", element.class()),
        ];
        if let Some(name) = element.name() {
            parts.push(format!("{name:?}"));
        }
        parts.push(match element.level() {
            Some(level) => format!("level L{}", address(level.entity())),
            None => "level none".to_string(),
        });
        parts.push(match element.solid() {
            Some(solid) => format!("solid S{}", address(solid.entity())),
            None => "solid none".to_string(),
        });
        parts.push(format!("{:?}", element.provenance()).to_lowercase());
        parts.push(
            if element.visible() {
                "visible"
            } else {
                "hidden"
            }
            .to_string(),
        );
        if let Some([r, g, b, a]) = element.color_override() {
            parts.push(format!("colour #{r:02x}{g:02x}{b:02x}{a:02x}"));
        }
        let origin = element.placement().origin();
        if origin != glam::DVec3::ZERO {
            parts.push(format!(
                "at ({:?}, {:?}, {:?})",
                origin.x, origin.y, origin.z
            ));
        }
        if !element.property_sets().is_empty() {
            parts.push(format!("psets {}", element.property_sets().len()));
        }
        report.item(&parts.join("  "));
    }

    report.field("curves", &document.curve_count().to_string());
    for (id, curve) in document.curves() {
        let DrawnCurve::Polyline(line) = curve;
        // An owned contour names its Site (`TOOL-142`) — the one fact about a
        // contour that is not in its own geometry, and the thing a reader
        // checking "hide/show/delete takes the contours with it" needs.
        let owned = match document.curve_site(id) {
            Some(site) => format!("  site E{}", address(site.entity())),
            None => String::new(),
        };
        report.item(&format!(
            "C{}  polyline  {} point(s)  {}{}",
            address(id.entity()),
            line.points().len(),
            if line.is_closed() { "closed" } else { "open" },
            owned,
        ));
    }

    let relations: Vec<_> = document.relations().collect();
    report.field("relations", &relations.len().to_string());
    for relation in relations {
        report.item(&format!(
            "{:?}  E{} -> E{}",
            relation.kind(),
            address(relation.from().entity()),
            address(relation.to().entity())
        ));
    }

    report_sections(report, &sections_of(&document), None);
    report_stored_frames(report, &frames, None);

    Some(document)
}

/// One stored frame as a line, in the per-level / per-element style: the name
/// and enough of the frame to tell two planes apart — where it sits and which
/// way it faces.
fn stored_frame(name: &str, frame: &CPlane) -> String {
    let origin = frame.origin();
    let z = frame.z_axis();
    format!(
        "{name:?}  origin ({:?}, {:?}, {:?})  z ({:?}, {:?}, {:?})",
        origin.x, origin.y, origin.z, z.x, z.y, z.z
    )
}

/// The stored frames as the *document* iterates them: name-ascending, the
/// pairs `TOOL-106` stores.
fn stored_frames_of(document: &Document) -> Vec<(String, CPlane)> {
    document
        .stored_frames()
        .map(|(name, frame)| (name.to_string(), frame))
        .collect()
}

/// The sections as the *document* iterates them: insertion order, the list
/// `TOOL-152` stores — where two rows may share a name, which the stored
/// frames above may never.
fn sections_of(document: &Document) -> Vec<(String, CPlane)> {
    document
        .sections()
        .map(|(name, frame)| (name.to_string(), frame))
        .collect()
}

/// The `sections` field and one row per cut, in [`report_stored_frames`]'s
/// shape and for its reason: a file whose sections are the problem is a file
/// this command exists to read. `note` carries how the list was read when
/// that was not the plain decoded document.
fn report_sections(report: &mut Report, sections: &[(String, CPlane)], note: Option<&str>) {
    match note {
        None => report.field("sections", &sections.len().to_string()),
        Some(note) => report.field("sections", &format!("{}  ({note})", sections.len())),
    }
    for (name, frame) in sections {
        report.item(&stored_frame(name, frame));
    }
}

/// The document section's section rows when `DOC ` was refused: the v5 block
/// is re-emitted by the layout walk and re-read straight off the wire, in
/// place, because the refusal the reader came to understand may live in
/// exactly these entries — a skewed axis triple in a cut refuses the whole
/// chunk, and a dump that said nothing about those cuts would hide it.
fn report_wire_sections(report: &mut Report, payload: &[u8], schema: SchemaVersion) {
    let Some(block) = sections_block(payload, schema) else {
        return;
    };
    let mut reader = Reader::new(block);
    let Ok(declared) = reader.u32() else {
        return;
    };
    let mut sections = Vec::new();
    let mut note = vec!["read off a refused chunk".to_string()];
    let mut index = 0usize;
    while reader.remaining() > 0 {
        index += 1;
        let Ok(name) = reader.text() else {
            note.push(format!("stopped inside entry {index}"));
            break;
        };
        let axes = reader
            .dvec3()
            .and_then(|origin| Ok((origin, reader.dvec3()?, reader.dvec3()?, reader.dvec3()?)));
        let Ok((origin, x, y, z)) = axes else {
            note.push(format!("stopped inside entry {index}"));
            break;
        };
        match CPlane::from_parts(origin, x, y, z, &Tolerance::default()) {
            Some(frame) => sections.push((name.to_string(), frame)),
            None => {
                note.push("an axis triple builds no plane — the codec refuses this".to_string());
                sections.push((
                    format!("{name}  [x {x:?}  y {y:?}  z {z:?}]"),
                    CPlane::from_parts(origin, DVec3::X, DVec3::Y, DVec3::Z, &Tolerance::default())
                        .expect("the world axes build a plane"),
                ));
            }
        }
    }
    if sections.len() != declared as usize {
        note.push(format!("declared {declared}, readable {}", sections.len()));
    }
    report_sections(report, &sections, Some(&note.join("; ")));
}

/// The sections block of a `DOC ` payload, count and entries together,
/// located by [`stored_frame_block`]'s layout walk — which re-emits exactly
/// these bytes at v5, and answers `None` below it: a v4 file's sections are
/// absent, not empty, the same distinction the codec keeps.
fn sections_block(payload: &[u8], schema: SchemaVersion) -> Option<&[u8]> {
    stored_frame_block(payload, schema).ok()?.0
}

/// The `stored frames` field and one row per frame. `note` carries how the
/// list was read when that was not the plain decoded document — "read off a
/// chunk the document refused" or where a damaged block stopped being
/// readable — so a reader comparing the dump against the file knows what the
/// count means.
fn report_stored_frames(report: &mut Report, frames: &[(String, CPlane)], note: Option<&str>) {
    match note {
        None => report.field("stored frames", &frames.len().to_string()),
        Some(note) => report.field("stored frames", &format!("{}  ({note})", frames.len())),
    }
    for (name, frame) in frames {
        report.item(&stored_frame(name, frame));
    }
}

/// The document section's stored-frame rows when `DOC ` was refused: the
/// block is read straight off the wire, in place, because the refusal the
/// reader came to understand may live in exactly these entries.
fn report_wire_stored_frames(report: &mut Report, payload: &[u8], schema: SchemaVersion) {
    let walked = wire_stored_frames(payload, schema);
    let note = if walked.note.is_empty() {
        None
    } else {
        Some(walked.note.join("; "))
    };
    report_stored_frames(report, &walked.frames, note.as_deref());
}

/// What the wire walk found: the frames it could read, and the ways what it
/// read differs from a block the codec would accept — reported, never obeyed.
struct WireFrames {
    frames: Vec<(String, CPlane)>,
    note: Vec<String>,
}

/// The stored frames read straight off the wire, for the chunk that did NOT
/// decode whole: a name out of sort order or an axis triple no plane accepts
/// refuses the whole document, so a refused `DOC ` has no `Document` to
/// iterate — while those frames are exactly what the dump was opened to see.
///
/// Every rule is reported and none is obeyed: a name that repeats prints as a
/// name that repeats; a triple that builds no plane prints its vectors in
/// brackets where the name would stand. What the walk cannot do is
/// resynchronise — an entry is a name and four vectors with no per-entry
/// length, so one unreadable field ends the readable block, and where it
/// ended is reported in the note. The entries are located by walking the
/// chunk's own layout with the codec's own `take_*` primitives
/// (`stored_frame_block`), so this reading drifts from the decoder's only
/// where the layout itself changes.
fn wire_stored_frames(payload: &[u8], schema: SchemaVersion) -> WireFrames {
    let mut out = WireFrames {
        frames: Vec::new(),
        note: vec!["read off a refused chunk".to_string()],
    };

    let entries = match stored_frame_block(payload, schema) {
        Ok((_, entries)) => entries,
        Err(error) => {
            out.note.push(format!("unreadable — {error}"));
            return out;
        }
    };

    let mut reader = Reader::new(entries);
    let mut index = 0usize;
    let mut previous: Option<String> = None;
    while reader.remaining() > 0 {
        index += 1;
        let Ok(name) = reader.text() else {
            out.note.push(format!("stopped inside entry {index}"));
            return out;
        };
        let axes = reader
            .dvec3()
            .and_then(|origin| Ok((origin, reader.dvec3()?, reader.dvec3()?, reader.dvec3()?)));
        let Ok((origin, x, y, z)) = axes else {
            out.note.push(format!("stopped inside entry {index}"));
            return out;
        };
        if previous.as_deref().is_some_and(|previous| previous >= name) {
            out.note
                .push("names out of order or repeated — the codec refuses this".to_string());
        }
        previous = Some(name.to_string());
        match CPlane::from_parts(origin, x, y, z, &Tolerance::default()) {
            Some(frame) => out.frames.push((name.to_string(), frame)),
            None => {
                out.note
                    .push("an axis triple builds no plane — the codec refuses this".to_string());
                out.frames.push((
                    format!("{name}  [x {x:?}  y {y:?}  z {z:?}]"),
                    CPlane::from_parts(origin, DVec3::X, DVec3::Y, DVec3::Z, &Tolerance::default())
                        .expect("the world axes build a plane"),
                ));
            }
        }
    }

    out
}

/// The stored-frame block of a `DOC ` payload, located by walking the chunk's
/// layout: tolerance and unit are fixed-width, then georef, levels, elements,
/// curves and the two relation halves are read with the codec's own `take_*`
/// primitives, values discarded — the walk carries no model types, so it can
/// read past content the model would refuse and stop where the decoder
/// stopped. What is left is the block `take_stored_frames` reads, count and
/// entries together, or the walk's own refusal where the layout itself ran
/// out.
fn stored_frame_block(
    payload: &[u8],
    schema: SchemaVersion,
) -> Result<(Option<&[u8]>, &[u8]), String> {
    let mut reader = Reader::new(payload);
    let mut sections: Option<&[u8]> = None;
    let walk = (|| -> Result<(), super::error::LoadError> {
        use super::error::Part;
        use super::wire::{take_entity, take_len, take_text};

        reader.f64()?;
        reader.f64()?;
        reader.f64()?;
        reader.tag(Part::DisplayUnit, 6)?;
        if reader.present(Part::Optional)? {
            take_text(&mut reader)?;
            for _ in 0..6 {
                reader.f64()?;
            }
            // The v2 georef tail (`F9c`): a datum flag and maybe a name,
            // present only where the file's own schema reaches it — a v1
            // georef ends at `scale`, and reading its level arena as a flag
            // is the misread the bump exists to prevent.
            if schema.get() >= 2 && reader.present(Part::Optional)? {
                take_text(&mut reader)?;
            }
        }

        // An arena is a count of `generation | presence | value` slots, then a
        // count of free-list indices; `take_arena` checks both counts against
        // what remains before a byte is reserved. Levels and elements are
        // skipped field by field — their values are the document's business,
        // and a level name out of the file is exactly what the walk must see
        // past.
        const EMPTY_SLOT: usize = 4 + 1;
        let skip_arena =
            |reader: &mut Reader<'_>,
             value: &mut dyn FnMut(&mut Reader<'_>) -> Result<(), super::error::LoadError>|
             -> Result<(), super::error::LoadError> {
                let count = take_len(reader, Part::Levels, EMPTY_SLOT)?;
                for _ in 0..count {
                    reader.u32()?;
                    if reader.present(Part::Optional)? {
                        value(reader)?;
                    }
                }
                let free = take_len(reader, Part::Levels, 4)?;
                for _ in 0..free {
                    reader.u32()?;
                }
                Ok(())
            };

        skip_arena(&mut reader, &mut |reader| {
            take_text(reader)?;
            reader.f64()?;
            Ok(())
        })?;
        skip_arena(&mut reader, &mut |reader| skip_element(reader, schema))?;
        skip_arena(&mut reader, &mut |reader| {
            reader.tag(Part::DrawnCurve, 2)?;
            reader.present(Part::Boolean)?;
            let points = take_len(reader, Part::DrawnCurve, 3 * 8)?;
            for _ in 0..points {
                reader.dvec3()?;
            }
            Ok(())
        })?;

        for _ in 0..2 {
            let entries = take_len(&mut reader, Part::Relations, 1 + 8 + 4)?;
            for _ in 0..entries {
                reader.tag(Part::RelationKind, 1)?;
                take_entity(&mut reader)?;
                let counterparts = take_len(&mut reader, Part::Relations, 8)?;
                for _ in 0..counterparts {
                    take_entity(&mut reader)?;
                }
            }
        }

        // The v3 curve-owner block (`TOOL-142`): a count and that many
        // curve|site handle pairs, present only where the file's own schema
        // reaches it — a v1/v2 file ends the relation halves into the stored
        // frames (or nothing), and reading those bytes as owners is the
        // misread the bump exists to prevent.
        if schema.get() >= 3 {
            let owners = take_len(&mut reader, Part::Curves, 2 * 8)?;
            for _ in 0..owners {
                take_entity(&mut reader)?;
                take_entity(&mut reader)?;
            }
        }

        // The v4 contour settings (`TOOL-263`): a u32 cadence and an f64
        // interval, always present where the file's own schema reaches them
        // — a file below v4 ends the owner count (or the relation halves)
        // into the stored frames, and reading those bytes as the settings is
        // the misread the bump exists to prevent. The values are the
        // document's business, exactly as a level name is.
        if schema.get() >= 4 {
            reader.u32()?;
            reader.f64()?;
        }

        // The v5 sections block (`TOOL-203`): a count and that many
        // name|frame entries, always present where the file's own schema
        // reaches them — a file below v5 ends the settings (or what precedes
        // them) into the stored frames, and reading those bytes as the
        // section count is the misread the bump exists to prevent. The count
        // is NOT skipped the way the arenas are: the block's own length is
        // what this walk returns, so it is re-emitted verbatim for
        // `wire_stored_frames` to re-read — and it is the check that tells
        // "this v4 file's stored frames" apart from "this v5 file's section
        // count" when the schema lies.
        if schema.get() >= 5 {
            let start = reader.position();
            let entries = take_len(&mut reader, Part::Section, 4 + 4 * (3 * 8))?;
            for _ in 0..entries {
                take_text(&mut reader)?;
                for _ in 0..4 {
                    reader.dvec3()?;
                }
            }
            sections = Some(&payload[start..reader.position()]);
        }

        // The v6 params block (`TOOL-449`): a count and that many
        // name|tag|value entries, always present where the file's own schema
        // reaches it — a file below v6 ends the sections (or what precedes
        // them) into the stored frames, and reading those bytes as the param
        // count is the misread the bump exists to prevent. The values are the
        // document's business, exactly as a level name is; the walk skips
        // them by their tag so the stored-frame count it returns is read at
        // the position the codec reads it.
        if schema.get() >= 6 {
            let entries = take_len(&mut reader, Part::Level, 4 + 1)?;
            for _ in 0..entries {
                take_text(&mut reader)?;
                match reader.tag(Part::Level, 5)? {
                    0..=2 => {
                        reader.f64()?;
                    }
                    3 => {
                        reader.present(Part::Boolean)?;
                    }
                    _ => {
                        take_text(&mut reader)?;
                    }
                }
            }
        }
        Ok(())
    })();

    walk.map_err(|error| format!("the layout before the block — {error}"))?;

    let rest = &payload[reader.position()..];
    if rest.is_empty() {
        // The v1 spelling of "none stored": the block is absent, not zero.
        return Ok((sections, rest));
    }
    // The count stands ahead of the entries and is the codec's own refusal
    // when it declares nothing or more than the block can hold; the walk
    // checks it the same way, because what follows is read as that many
    // entries.
    let mut head = Reader::new(rest);
    let declared = head.u32().map_err(|error| format!("the count — {error}"))?;
    super::wire::take_count(
        &head,
        super::error::Part::NamedFrame,
        declared,
        4 + 4 * (3 * 8),
    )
    .map_err(|error| format!("the count — {error}"))?;
    if declared == 0 {
        return Err(
            "a count of 0 — the codec refuses this (absence is the empty map's spelling)"
                .to_string(),
        );
    }
    Ok((sections, &rest[4..]))
}

/// One element, skipped field by field on the walk to the stored-frame block.
/// Every presence flag is honoured and every counted list is bounded by
/// `take_len`, exactly as `take_element` reads them — but no class, frame or
/// property value is checked, because the walk's only question is where the
/// block starts.
fn skip_element(
    reader: &mut Reader<'_>,
    schema: SchemaVersion,
) -> Result<(), super::error::LoadError> {
    use super::error::Part;
    use super::wire::{take_entity, take_len, take_text};

    // The class tag's bound tracks `doc.rs`'s `take_class` (8 at v1, 9 since
    // `F9c`'s `Site` at v2): the walk checks nothing about the class, but the
    // tag itself is range-checked, and a stale bound here would refuse a file
    // `doc.rs` accepts.
    reader.tag(Part::ElementClass, if schema.get() >= 2 { 9 } else { 8 })?;
    if reader.present(Part::Optional)? {
        take_text(reader)?;
    }
    if reader.present(Part::Optional)? {
        take_entity(reader)?;
    }
    if reader.present(Part::Optional)? {
        take_entity(reader)?;
    }
    if reader.tag(Part::Provenance, 2)? == 1 && reader.present(Part::Optional)? {
        reader.tag(Part::Recipe, 1)?;
        reader.u32()?;
        reader.tag(Part::ProfileSource, 1)?;
        take_entity(reader)?;
        reader.dvec3()?;
    }
    for _ in 0..4 {
        reader.dvec3()?;
    }
    if reader.present(Part::Optional)? {
        reader.array::<4>()?;
    }
    let sets = take_len(reader, Part::Elements, 4 + 4)?;
    for _ in 0..sets {
        take_text(reader)?;
        let properties = take_len(reader, Part::PropertyValue, 4 + 1)?;
        for _ in 0..properties {
            take_text(reader)?;
            match reader.tag(Part::PropertyValue, 7)? {
                0..=3 => {
                    reader.f64()?;
                }
                4 => {
                    reader.i64()?;
                }
                5 => {
                    reader.present(Part::Boolean)?;
                }
                _ => {
                    take_text(reader)?;
                }
            }
        }
    }
    Ok(())
}

// -- TOPO ----------------------------------------------------------------------

/// The B-rep: arena populations, then a line per solid.
///
/// Decoded against the *document's* tolerance when there is one (invariant 4:
/// the band is explicit, never a literal in a decoder), and against the default
/// with that said out loud when `DOC ` did not survive — a dump of a file whose
/// document is damaged is still worth having.
fn topology_section(
    report: &mut Report,
    framing: &Framing<'_>,
    document: Option<&Document>,
) -> Option<Topology> {
    report.section("topology");
    let Some(payload) = framing.payload(TOPO) else {
        report.field("TOPO", "absent");
        return None;
    };

    let tolerance = match document {
        Some(document) => *document.tolerance(),
        None => {
            report.field(
                "tolerance",
                "the document's is unreadable, so the default band is used here",
            );
            Tolerance::default()
        }
    };

    let topology = match topo::decode(payload, &tolerance) {
        Ok(topology) => topology,
        Err(error) => {
            report.field("TOPO", &format!("refused — {error}"));
            return None;
        }
    };

    report.field("vertices", &topology.vertices().len().to_string());
    report.field("edges", &topology.edges().len().to_string());
    report.field("loops", &topology.loops().len().to_string());
    report.field("faces", &topology.faces().len().to_string());
    report.field("shells", &topology.shells().len().to_string());
    report.field("solids", &topology.solids().len().to_string());
    for id in topology.solids().ids() {
        let Some(solid) = topology.solid(id) else {
            continue;
        };
        let faces: usize = solid
            .shells()
            .map(|shell| topology.shell_faces(shell).map_or(0, |set| set.len()))
            .sum();
        let volume = match topology.solid_volume(id) {
            Some(volume) => format!("volume {volume:?} m³"),
            None => "volume not measurable".to_string(),
        };
        report.item(&format!(
            "S{}  outer shell {}  void(s) {}  face(s) {faces}  {volume}",
            address(id.entity()),
            address(solid.outer().entity()),
            solid.voids().len(),
        ));
    }
    // The topology's half only — a document's recipe can name a feature no
    // entity carries (the dump cannot run the recipe without its own
    // regeneration), and the counter verdict in `checks` is the line that
    // composes the two halves the way `decode` does.
    report.field(
        "topo feature",
        &match topo::highest_feature(&topology) {
            Some(feature) => feature.to_string(),
            None => "none — no entity names a feature".to_string(),
        },
    );

    Some(topology)
}

// -- what a load would check ----------------------------------------------------

/// The three checks [`decode`] runs after the structural decode, each reported
/// rather than obeyed: the feature counter, the document's own validator, and
/// the topology's.
///
/// The counter's verdict names the number `decode` refuses on — the largest
/// feature anywhere in the file, composed exactly as the loader composes it
/// ([`topo::highest_feature`] `.max` [`highest_recipe_feature`], `F1d`) — so a
/// document whose only feature lives in an element's [`Recipe`] reads BEHIND
/// here rather than "fine", which is the disagreement this row exists to close.
/// A `DOC ` chunk that did not decode costs the verdict only the recipe half:
/// the topology's number is still reported against the counter, since a damaged
/// `DOC ` is precisely when the dump is the only reader the file gets.
fn checks(
    report: &mut Report,
    head: Option<&Head>,
    document: Option<&Document>,
    topology: Option<&Topology>,
) {
    report.section("checks");

    match (head, topology) {
        (Some(head), Some(topology)) => {
            let found =
                topo::highest_feature(topology).max(document.and_then(highest_recipe_feature));
            report.field(
                "feature counter",
                &match found {
                    Some(found) if head.next_feature <= found => format!(
                        "BEHIND — next is {} and the file already names {found}, so a load is \
                         refused (a duplicate PersistentName is silent corruption)",
                        head.next_feature
                    ),
                    Some(found) => format!("next {} is past {found}", head.next_feature),
                    None => format!("next {}, nothing to be behind", head.next_feature),
                },
            );
        }
        _ => report.field("feature counter", "unchecked — HEAD or TOPO is unreadable"),
    }

    match document {
        None => report.field("document", "unchecked — DOC is unreadable"),
        Some(document) => {
            let issues = document.validate();
            if issues.is_empty() {
                report.field("document", "valid");
            } else {
                report.field("document", &format!("{} issue(s)", issues.len()));
                for issue in issues {
                    report.item(&format!("{issue:?}"));
                }
            }
        }
    }

    match topology {
        None => report.field("topology", "unchecked — TOPO is unreadable"),
        Some(topology) => {
            let tolerance = document.map_or_else(Tolerance::default, |doc| *doc.tolerance());
            let mut reported = 0usize;
            for id in topology.solids().ids() {
                let defects = validate_solid(topology, id, &tolerance);
                if defects.is_empty() {
                    continue;
                }
                if reported == 0 {
                    report.field("topology", "defects, per solid");
                }
                reported += 1;
                report.item(&format!(
                    "S{}  {} defect(s)",
                    address(id.entity()),
                    defects.len()
                ));
                for defect in defects {
                    report.item(&format!("  {defect:?}"));
                }
            }
            if reported == 0 {
                report.field("topology", "every solid valid");
            }
        }
    }
}

// -- view ----------------------------------------------------------------------

/// The saved camera pose, which is ancillary: its absence is not a default and
/// its damage is not a refusal (P4 keeps it out of document identity entirely).
fn viewpoint(report: &mut Report, framing: &Framing<'_>) {
    report.section("view");
    let Some(payload) = framing.payload(VIEW) else {
        report.field("view", "none saved");
        return;
    };

    match view::decode(payload) {
        None => report.field("view", "unreadable — the document opens without it"),
        Some(camera) => {
            report.field(
                "target",
                &format!(
                    "({:?}, {:?}, {:?})",
                    camera.target.x, camera.target.y, camera.target.z
                ),
            );
            report.field("yaw", &format!("{:?}°", camera.yaw.to_degrees()));
            report.field("pitch", &format!("{:?}°", camera.pitch.to_degrees()));
            report.field("distance", &format!("{:?} m", camera.distance));
            report.field("fov y", &format!("{:?}°", camera.fov_y.to_degrees()));
            report.field("projection", &format!("{:?}", camera.projection));
            report.field(
                "clip",
                &format!("near {:?} m  far {:?} m", camera.z_near, camera.z_far),
            );
        }
    }
}

// -- the verdict ----------------------------------------------------------------

/// Whether the file opens, answered by the loader itself.
///
/// This is the one place the dump does not do its own reading, and deliberately:
/// a report that said "opens" about a file [`decode`] refuses would be worse
/// than no report, and the only way to be sure is to ask.
fn verdict(report: &mut Report, bytes: &[u8]) {
    report.section("verdict");
    match decode(bytes) {
        Ok(_) => report.field("decode", "opens"),
        Err(error) => report.field("decode", &format!("refused — {error}")),
    }
}

// -- formatting ------------------------------------------------------------------

/// An arena address as `index:generation`.
///
/// Both halves, always: §4.3.5 makes the generation part of a handle's identity,
/// so a dump that printed the slot alone would show two different entities
/// under one name — which is exactly the confusion a reader opens a dump to
/// resolve.
fn address(id: EntityId) -> String {
    format!("{}:{}", id.index(), id.generation())
}

/// Sixteen bytes in the 8-4-4-4-12 grouping, because that is what the boundary
/// minted: `crypto.randomUUID()` output, and a reader should be able to grep for
/// the string they see in the browser.
fn uuid(bytes: &[u8; 16]) -> String {
    let hex = hex(bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// Lower-case hex, no separators.
fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::OrbitCamera;
    use crate::command::history::Snapshot;
    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::topo::id::FeatureId;
    use crate::model::{Document, DrawnCurve, ElementClass, Level, ProfileSource, Recipe, Unit};
    use crate::persist::{encode, DocumentFile, DocumentId, Head, Timestamp, Writer};
    use glam::DVec3;

    /// A document with one of everything the dump prints: a level, a named and
    /// coloured element, the solid it points at, and a drawn curve.
    fn wall() -> Snapshot {
        let mut topology = Topology::new();
        let solid = extrude(
            &mut topology,
            &Profile::polygon(
                &[
                    DVec3::ZERO,
                    DVec3::new(4.0, 0.0, 0.0),
                    DVec3::new(4.0, 0.3, 0.0),
                    DVec3::new(0.0, 0.3, 0.0),
                ],
                &[],
            ),
            DVec3::Z * 2.7,
            FeatureId::new(1),
            &Tolerance::default(),
        )
        .expect("a closed ring sweeps");

        let mut document = Document::new();
        document.set_display_unit(Unit::Millimetre);
        let level = document.add_level(Level::new("Ground Floor", 0.0).expect("finite"));
        let wall = document.add_element(ElementClass::Wall);
        document.assign_level(wall, Some(level));
        let element = document.element_mut(wall).expect("just added");
        element.set_name(Some("North wall".to_string()));
        element.set_color_override(Some([0xb2, 0x3f, 0x1f, 0xff]));
        element.set_solid(Some(solid)).expect("a live solid");

        let tol = *document.tolerance();
        document.add_curve(
            DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::new(3.0, 0.0, 0.0)], &tol)
                .expect("two points"),
        );

        Snapshot { document, topology }
    }

    /// The header a save composes, with distinguishable values in the fields a
    /// writer does not choose. `next_feature` is past the one feature `wall`
    /// mints, as a real save's would be.
    fn head() -> Head {
        Head {
            revision: 3,
            next_feature: 9,
            ..Head::new(
                DocumentId::from_bytes([
                    0x67, 0xe5, 0x50, 0x44, 0x10, 0xb1, 0x42, 0x6f, 0x9a, 0x47, 0x24, 0x9b, 0xc5,
                    0xf9, 0x53, 0x24,
                ]),
                Timestamp::from_millis(1_775_000_000_000),
            )
        }
    }

    fn file() -> Vec<u8> {
        encode(&DocumentFile::new(head(), wall())).expect("a plain document")
    }

    /// One field's value, by name, so the assertions below do not depend on the
    /// column the values happen to be aligned to.
    fn field_of(report: &str, name: &str) -> String {
        report
            .lines()
            .find_map(|line| line.strip_prefix(&format!("  {name} ")))
            .map(|value| value.trim().to_string())
            .unwrap_or_else(|| panic!("no {name} field in:\n{report}"))
    }

    /// The whole point of the command: a file that opens is read out — head,
    /// chunk table, document contents, topology counts — in one report.
    #[test]
    fn a_document_that_opens_is_read_out_in_full() {
        let report = dump(&file());

        assert_eq!(
            field_of(&report, "document id"),
            "67e55044-10b1-426f-9a47-249bc5f95324"
        );
        assert_eq!(field_of(&report, "revision"), "3");
        assert_eq!(field_of(&report, "next feature"), "9");
        assert_eq!(field_of(&report, "parent"), "none — the first revision");
        assert_eq!(field_of(&report, "display unit"), "mm");
        assert_eq!(field_of(&report, "levels"), "1");
        assert_eq!(field_of(&report, "elements"), "1");
        assert_eq!(field_of(&report, "curves"), "1");
        assert_eq!(field_of(&report, "vertices"), "8");
        assert_eq!(field_of(&report, "faces"), "6");
        assert_eq!(field_of(&report, "solids"), "1");
        assert_eq!(field_of(&report, "topo feature"), "1");
        assert_eq!(field_of(&report, "topology"), "every solid valid");
        assert_eq!(field_of(&report, "decode"), "opens");

        for expected in [
            "\"Ground Floor\"",
            "\"North wall\"",
            "Wall",
            "colour #b23f1fff",
            "polyline",
            "2 point(s)",
            "volume 3.24",
        ] {
            assert!(
                report.contains(expected),
                "the dump does not mention {expected:?}:\n{report}"
            );
        }
    }

    /// Every chunk is named with its length and its checksum verdict, the
    /// ancillary ones included — which is how a reader learns that a newer
    /// Aurora put something in the file this build ignores.
    #[test]
    fn the_chunk_table_names_every_chunk_with_its_checksum() {
        let mut source = DocumentFile::new(head(), wall());
        source.view = Some(OrbitCamera::default());
        let report = dump(&encode(&source).expect("a plain document"));

        assert_eq!(field_of(&report, "chunks"), "5 framed");
        for expected in ["HEAD", "DOC", "TOPO", "view", "END"] {
            assert!(report.contains(expected), "no {expected} row:\n{report}");
        }
        assert!(report.contains("ancillary"), "{report}");
        assert_eq!(
            field_of(&report, "structure"),
            "HEAD first, END last, every id once"
        );
        assert!(field_of(&report, "file crc").ends_with("ok"), "{report}");
        assert!(!report.contains("MISMATCH"), "{report}");
        assert_eq!(field_of(&report, "projection"), "Perspective");
    }

    /// **The case the command exists for.** A file the loader refuses still
    /// dumps everything decodable *before* the refusal, and prints the typed
    /// error where it happened.
    #[test]
    fn a_refused_file_still_dumps_everything_before_the_refusal() {
        let mut damaged = file();
        // The last four bytes are END's own frame checksum. One bit of it and
        // the container refuses before a byte of payload is interpreted — so a
        // `decode`-shaped dump would print nothing at all.
        let last = damaged.len() - 1;
        damaged[last] ^= 0x01;
        assert!(decode(&damaged).is_err(), "the fixture must be refused");

        let report = dump(&damaged);
        assert!(report.contains("crc MISMATCH"), "{report}");
        assert!(
            field_of(&report, "decode").starts_with("refused —"),
            "{report}"
        );
        assert_eq!(
            field_of(&report, "document id"),
            "67e55044-10b1-426f-9a47-249bc5f95324"
        );
        assert!(report.contains("\"North wall\""), "{report}");
        assert_eq!(field_of(&report, "topo feature"), "1");
    }

    /// Damage inside a chunk, where the reader most wants to see past it: the
    /// walk reports the mismatching checksum and keeps framing, so the chunks
    /// after the damaged one are still listed.
    #[test]
    fn a_damaged_chunk_does_not_hide_the_chunks_after_it() {
        let clean = file();
        // Land the flip in the middle of the file, which is inside `TOPO` for
        // this document, and confirm it is not in the last chunk.
        let mut damaged = clean.clone();
        let target = clean.len() / 2;
        damaged[target] ^= 0x40;

        let report = dump(&damaged);
        assert!(report.contains("MISMATCH"), "{report}");
        assert_eq!(field_of(&report, "chunks"), "4 framed");
        assert_eq!(field_of(&report, "levels"), "1");
        assert!(
            field_of(&report, "decode").starts_with("refused —"),
            "{report}"
        );
    }

    /// A refusal the *content* raises rather than the container: a feature
    /// counter behind the file mints a duplicate `PersistentName`, which is
    /// silent corruption, and the dump names both numbers.
    #[test]
    fn a_feature_counter_behind_the_file_is_named_with_both_numbers() {
        let mut source = DocumentFile::new(head(), wall());
        source.head.next_feature = 1;
        let report = dump(&encode(&source).expect("a plain document"));

        assert!(
            field_of(&report, "feature counter").starts_with("BEHIND"),
            "{report}"
        );
        assert!(
            field_of(&report, "decode").starts_with("refused —"),
            "{report}"
        );
        assert_eq!(field_of(&report, "topo feature"), "1");
    }

    /// **The dump and the loader read the same counter.** A document whose only
    /// feature lives in a derived element's [`Recipe`] — no entity names one —
    /// is a file `decode` refuses at `next_feature` 1 (F1d: the recipe's id is
    /// adopted on load, so the first regeneration mints the duplicate), and the
    /// dump's counter line must say BEHIND rather than "fine", or the reader is
    /// sent looking in the wrong chunk. The two are asserted on one file so
    /// they cannot drift again.
    #[test]
    fn a_recipe_only_feature_reads_behind_and_is_refused() {
        let mut document = Document::new();
        let tol = *document.tolerance();
        let outer = document.add_curve(
            DrawnCurve::closed_polyline(
                vec![
                    DVec3::ZERO,
                    DVec3::new(4.0, 0.0, 0.0),
                    DVec3::new(4.0, 0.3, 0.0),
                    DVec3::new(0.0, 0.3, 0.0),
                ],
                &tol,
            )
            .expect("a ring of four"),
        );
        document.add_derived_element(
            ElementClass::Wall,
            Recipe::extrusion(
                FeatureId::new(7),
                ProfileSource::Curve { outer },
                DVec3::Z * 2.7,
            ),
        );

        let mut head = head();
        head.next_feature = 1;
        let bytes = encode(&DocumentFile::new(
            head,
            Snapshot {
                document,
                topology: Topology::new(),
            },
        ))
        .expect("a parametric document");

        // The loader's half of the pin: this file does not open.
        assert!(decode(&bytes).is_err(), "decode must refuse the fixture");

        let report = dump(&bytes);
        assert!(
            field_of(&report, "feature counter").starts_with("BEHIND"),
            "the dump must name the counter the loader refuses on:\n{report}"
        );
        assert!(
            field_of(&report, "decode").starts_with("refused —"),
            "{report}"
        );
        assert_eq!(
            field_of(&report, "topo feature"),
            "none — no entity names a feature",
            "the topology's own half stays visible, labelled as its half:\n{report}"
        );
    }

    /// The oldest file this build can read dumps in **full**, not merely opens.
    /// P6's migration fixture is exactly the shape of file somebody will point
    /// this command at — one written by a build that is no longer running — so
    /// a schema change that leaves `decode` working and the summary lying gets
    /// caught here rather than at a support desk.
    #[test]
    fn the_frozen_v1_fixture_dumps() {
        let report = dump(include_bytes!("fixtures/v1.aurora"));

        assert_eq!(field_of(&report, "decode"), "opens");
        assert_eq!(field_of(&report, "schema"), "1");
        assert_eq!(field_of(&report, "levels"), "2");
        assert_eq!(field_of(&report, "elements"), "3");
        assert_eq!(field_of(&report, "curves"), "2");
        assert_eq!(field_of(&report, "solids"), "2");
        assert_eq!(field_of(&report, "topology"), "every solid valid");
        assert!(report.contains("EPSG:25832"), "{report}");
        assert!(report.contains("Voids"), "{report}");
        assert_eq!(field_of(&report, "projection"), "Perspective");
    }

    /// The frames a document stores are counted and read out with the rest of
    /// the document — the case `TOOL-106` created and this row reports. One
    /// frame is enough to pin the field, and the oblique axes are enough to
    /// tell the plane apart from the world frame beside it.
    #[test]
    fn stored_frames_are_counted_and_read_out() {
        let mut snapshot = wall();
        let tolerance = *snapshot.document.tolerance();
        let (sin, cos) = (30.0f64).to_radians().sin_cos();
        snapshot.document.store_frame(
            "Section A",
            crate::cplane::CPlane::from_parts(
                DVec3::new(1.5, -2.0, 3.25),
                DVec3::new(cos, sin, 0.0),
                DVec3::new(-sin, cos, 0.0),
                DVec3::Z,
                &tolerance,
            )
            .expect("orthonormal within tolerance"),
        );

        let report = dump(&encode(&DocumentFile::new(head(), snapshot)).expect("a plain document"));

        assert_eq!(field_of(&report, "stored frames"), "1");
        assert!(report.contains("\"Section A\""), "{report}");
        assert!(report.contains("origin"), "{report}");
    }

    /// **The case this row exists for.** A file whose stored-frame block is
    /// what the loader refuses — a repeated name — still dumps the frames the
    /// block carries, because those frames are the fault the dump was opened
    /// to find.
    #[test]
    fn a_refused_stored_frame_block_still_dumps_what_it_carried() {
        let mut snapshot = wall();
        snapshot
            .document
            .store_frame("A plane", crate::cplane::CPlane::world());
        let bytes = encode(&DocumentFile::new(head(), snapshot)).expect("a plain document");

        // The DOC payload, lifted out of the container the same way the
        // container section frames it.
        let mut reader = Reader::new(&bytes);
        reader.take(MAGIC.len()).expect("magic");
        reader.u16().expect("version");
        let payload = loop {
            let frame = scan_frame(&mut reader).expect("a framed chunk");
            if frame.chunk.id() == DOC {
                break frame.chunk.payload().to_vec();
            }
        };

        // Duplicate the block's one entry, located the same way the dump
        // locates it. The codec refuses a repeated name — and the whole
        // document with it — and the dump must still say what the block
        // carried.
        let (_, block) =
            stored_frame_block(&payload, SchemaVersion::CURRENT).expect("a locatable block");
        let prefix_len = payload.len() - block.len() - 4; // entries, then their count
        let mut duplicated = payload[..prefix_len].to_vec();
        duplicated.extend_from_slice(&2u32.to_le_bytes());
        duplicated.extend_from_slice(block);
        duplicated.extend_from_slice(block);

        // Re-frame so the chunk's own length and checksums are honest, the
        // way `no_mutation_of_a_payload_can_panic_the_dump` rebuilds.
        let topology = topo::encode(&wall().topology).expect("a topology");
        let mut writer = Writer::new(&head());
        writer.push(DOC, &duplicated).expect("a fresh id");
        writer.push(TOPO, &topology).expect("a fresh id");
        let damaged = writer.finish();

        assert!(decode(&damaged).is_err(), "the fixture must be refused");

        let report = dump(&damaged);
        assert!(
            field_of(&report, "stored frames").starts_with('2'),
            "both entries are read out:\n{report}"
        );
        assert!(
            field_of(&report, "stored frames").contains("out of order or repeated"),
            "the fault is named:\n{report}"
        );
        assert!(report.contains("\"A plane\""), "{report}");
        assert!(
            field_of(&report, "decode").starts_with("refused —"),
            "{report}"
        );
    }

    /// Bytes that are not a document at all say so, rather than reporting
    /// structural confusion about a file they never were.
    #[test]
    fn foreign_bytes_are_named_as_foreign() {
        let report = dump(b"GIF89a and then some");

        assert!(
            field_of(&report, "magic").contains("not an Aurora document"),
            "{report}"
        );
        assert!(
            field_of(&report, "decode").starts_with("refused —"),
            "{report}"
        );
    }

    /// **No input can panic the dump** (§4.3.3 — and the reason the signature
    /// has no `Result` in it). Every prefix of a real file, and every byte of it
    /// flipped two ways.
    #[test]
    fn nothing_a_dump_is_handed_can_panic_it() {
        let clean = file();
        for cut in 0..clean.len() {
            assert!(
                dump(&clean[..cut]).contains("verdict"),
                "the first {cut} byte(s) lost the verdict"
            );
        }
        for byte in 0..clean.len() {
            for bit in [0x01u8, 0x80] {
                let mut damaged = clean.clone();
                damaged[byte] ^= bit;
                assert!(
                    dump(&damaged).contains("verdict"),
                    "byte {byte} bit {bit:#04x} lost the verdict"
                );
            }
        }
        assert!(dump(&[]).contains("verdict"));
    }

    /// And the same sweep **inside** the payloads, where no checksum can help.
    /// This is what reaches the summaries themselves: a count, a length or a
    /// tag out of the file, formatted rather than trusted.
    #[test]
    fn no_mutation_of_a_payload_can_panic_the_dump() {
        let snapshot = wall();
        let document = doc::encode(&snapshot.document, SchemaVersion::CURRENT).expect("a document");
        let topology = topo::encode(&snapshot.topology).expect("a topology");

        let rebuilt = |doc_bytes: &[u8], topo_bytes: &[u8]| {
            let mut writer = Writer::new(&head());
            writer.push(DOC, doc_bytes).expect("a fresh id");
            writer.push(TOPO, topo_bytes).expect("a fresh id");
            writer.finish()
        };

        for byte in 0..document.len() {
            for bit in [0x01u8, 0x40, 0x80] {
                let mut damaged = document.clone();
                damaged[byte] ^= bit;
                assert!(dump(&rebuilt(&damaged, &topology)).contains("verdict"));
            }
        }
        for byte in 0..topology.len() {
            let mut damaged = topology.clone();
            damaged[byte] ^= 0x40;
            assert!(dump(&rebuilt(&document, &damaged)).contains("verdict"));
        }
    }
}
