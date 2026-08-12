//! Operation one: check an upload against the kernel's own validators.

use std::collections::BTreeSet;

use aurora::persist::{import_dxf, DocumentFile, DxfDrawing, DxfEntity};

use crate::format::InputFormat;
use crate::input;
use crate::refusal::Refusal;
use crate::report::{Finding, FindingKind, Report, Summary};
use crate::request::Request;

/// Validate one upload.
///
/// **This function cannot fail.** A file that will not open is a
/// [`Report`] carrying the [`Refusal`] that stopped it, exactly as a file that
/// opens and is broken is a report carrying its findings — one question, one
/// place to read the answer. Nothing here panics on any input: `persist` parses
/// hostile bytes without panicking (§4.3.3), and this crate adds no `unwrap`,
/// no index and no slice on the path an upload reaches.
///
/// What is checked depends on what arrived:
///
/// - **`.aurora`** — the container's integrity and both version gates (that is
///   `decode`'s own work), then [`Document::validate`](aurora::model::Document::validate)
///   and [`validate_solid`](aurora::kernel::topo::validate_solid) over the whole
///   document, reporting every fault rather than the first.
/// - **DXF** — the parse, which is where a foreign file's damage shows up, plus
///   what could not be carried. It needs a tolerance
///   ([`Request::with_tolerance`]); a drawing has none of its own.
/// - **IFC** — refused by name. This build writes IFC and does not read it.
#[must_use]
pub fn validate(request: &Request<'_>) -> Report {
    let format = match input::resolve(request) {
        Ok(format) => format,
        Err(refusal) => return Report::refused(request.declared(), refusal),
    };
    match format {
        InputFormat::Aurora => match input::open(request.bytes()) {
            Ok(file) => Report::checked(format, document_summary(&file), input::findings(&file)),
            Err(refusal) => Report::refused(Some(format), refusal),
        },
        InputFormat::Dxf => match read_drawing(request, format) {
            Ok(drawing) => Report::checked(
                format,
                drawing_summary(&drawing),
                drawing_findings(&drawing),
            ),
            Err(refusal) => Report::refused(Some(format), refusal),
        },
        InputFormat::Ifc => Report::refused(Some(format), Refusal::NotReadable { format }),
    }
}

/// What loaded, in the counts a reader compares against what they expected.
fn document_summary(file: &DocumentFile) -> Summary {
    let snapshot = &file.snapshot;
    let topology = &snapshot.topology;
    Summary::Document {
        document: file.head.document.to_string(),
        schema: file.head.schema.get(),
        writer: file.head.writer.to_string(),
        revision: file.head.revision,
        elements: snapshot.document.element_count(),
        levels: snapshot.document.level_count(),
        curves: snapshot.document.curve_count(),
        solids: topology.solids().len(),
        shells: topology.shells().len(),
        faces: topology.faces().len(),
        edges: topology.edges().len(),
        vertices: topology.vertices().len(),
    }
}

/// Parse a foreign drawing at the tolerance the caller named.
///
/// The tolerance is required rather than defaulted (invariant 4): a DXF carries
/// no tolerance of its own, so there is nothing here to read one from, and a
/// server that picked one would be making a modelling decision on somebody's
/// behalf — at a scale where "is this the same vertex?" decides whether a
/// building outline closes.
fn read_drawing(request: &Request<'_>, format: InputFormat) -> Result<DxfDrawing, Refusal> {
    let tolerance = request
        .tolerance()
        .ok_or(Refusal::ToleranceRequired { format })?;
    import_dxf(request.bytes(), &tolerance).map_err(Refusal::Import)
}

/// What was in a drawing that parsed.
fn drawing_summary(drawing: &DxfDrawing) -> Summary {
    let layers: BTreeSet<&str> = drawing.entities().iter().map(DxfEntity::layer).collect();
    Summary::Drawing {
        // `DxfUnit` has no `Display`; its variant names are the unit names, so
        // `Debug` carries the whole of what can be said from out here.
        unit: drawing.declared_unit().map(|unit| format!("{unit:?}")),
        entities: drawing.entities().len(),
        layers: layers.len(),
        skipped: drawing.skipped().iter().map(|kind| kind.count()).sum(),
    }
}

/// What a drawing that parsed could not carry.
///
/// A skipped entity is a finding and not a footnote: it is the difference
/// between a drawing that came back whole and one that quietly lost a site
/// boundary. The import refuses what it cannot represent and skips what it does
/// not model, **on the record** — this turns that record into the report.
fn drawing_findings(drawing: &DxfDrawing) -> Vec<Finding> {
    drawing
        .skipped()
        .iter()
        .map(|skipped| {
            Finding::new(
                FindingKind::Skipped,
                skipped.kind().to_string(),
                format!(
                    "{} entity(ies) not carried, first at line {}",
                    skipped.count(),
                    skipped.first_line()
                ),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::tests::well_formed;
    use crate::report::Outcome;
    use aurora::kernel::tol::Tolerance;
    use aurora::persist::{encode, DxfImportError};

    /// The oldest file this build can read — one wall with an opening, a camera
    /// pose and a real document id. Frozen: `persist/tests.rs` asserts this
    /// build still writes exactly these bytes, so a service test against it is a
    /// test against a real document rather than one the test built to suit
    /// itself. The path reaches into the kernel's own fixtures on purpose and
    /// breaks loudly at compile time if they move, which is the bet
    /// `crate/examples/check.rs` already made.
    const FIXTURE_V1: &[u8] = include_bytes!("../../crate/src/persist/fixtures/v1.aurora");

    /// A DXF holding exactly `body` as its entities section.
    fn dxf(body: &str) -> String {
        format!("0\nSECTION\n2\nENTITIES\n{body}0\nENDSEC\n0\nEOF\n")
    }

    fn drawing_request(text: &str) -> Request<'_> {
        Request::new(text.as_bytes()).with_tolerance(Tolerance::default())
    }

    /// The green path, on real bytes: a sound document is valid, and the summary
    /// carries what a caller would compare against their expectation.
    #[test]
    fn a_sound_document_validates() {
        let report = validate(&Request::new(FIXTURE_V1));
        assert_eq!(report.outcome(), Outcome::Valid, "{report}");
        assert_eq!(report.format(), Some(InputFormat::Aurora));
        let Some(Summary::Document {
            schema,
            solids,
            elements,
            document,
            ..
        }) = report.summary()
        else {
            panic!("a document summary: {report}");
        };
        assert_eq!(*schema, 1);
        assert!(*solids > 0, "the fixture holds geometry");
        assert!(*elements > 0);
        assert!(!document.is_empty(), "the document id is the store's key");
        assert!(well_formed(&report.to_json()));
    }

    /// §9's hostile-input catalogue, as a service sees it: every damaged upload
    /// is a report with a typed refusal in it, never a panic, never a partial
    /// answer, and never an empty sentence.
    ///
    /// This is the property the whole package rests on — the bytes are somebody
    /// else's and the process must survive them.
    #[test]
    fn hostile_bytes_are_reported_not_panicked_on() {
        let truncated = &FIXTURE_V1[..FIXTURE_V1.len() - 1];
        let corrupt = {
            let mut bytes = FIXTURE_V1.to_vec();
            let last = bytes.len() - 8;
            bytes[last] ^= 0xff;
            bytes
        };
        let head_only = &FIXTURE_V1[..16];
        let cases: [&[u8]; 6] = [
            b"",
            b"not an aurora file at all",
            truncated,
            &corrupt,
            head_only,
            // Declared as a document, and it is not one.
            b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n",
        ];
        for bytes in cases {
            let report = validate(&Request::new(bytes).declaring(InputFormat::Aurora));
            assert_eq!(report.outcome(), Outcome::Refused, "{bytes:?} opened");
            let refusal = report.refusal().expect("a refused report says why");
            assert!(
                refusal.to_string().len() > 20,
                "{refusal:?} prints thinly on {bytes:?}"
            );
            assert!(report.findings().is_empty());
            assert!(well_formed(&report.to_json()));
        }
    }

    /// A body nobody declared and nothing recognises is refused rather than
    /// guessed at, and an oversized one is refused before a parser sees it.
    #[test]
    fn the_request_itself_can_be_the_thing_that_is_wrong() {
        let unknown = validate(&Request::new(b"%PDF-1.7\n"));
        assert_eq!(unknown.refusal(), Some(&Refusal::UnknownFormat));
        assert_eq!(unknown.format(), None, "nothing was decided about it");

        let oversized = validate(&Request::new(FIXTURE_V1).with_limit(16));
        assert_eq!(
            oversized.refusal(),
            Some(&Refusal::TooLarge {
                bytes: FIXTURE_V1.len(),
                limit: 16
            })
        );
        assert_eq!(
            validate(&Request::new(b"")).refusal(),
            Some(&Refusal::Empty)
        );
    }

    /// IFC is refused by name, not by silence. The kernel writes it and does not
    /// read it, and saying so is what makes the day it does a one-line change.
    #[test]
    fn ifc_is_refused_by_name() {
        let ifc = b"ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'');\n";
        let report = validate(&Request::new(ifc));
        assert_eq!(report.format(), Some(InputFormat::Ifc), "{report}");
        assert_eq!(
            report.refusal(),
            Some(&Refusal::NotReadable {
                format: InputFormat::Ifc
            })
        );
    }

    /// A foreign drawing needs a tolerance and says so, rather than being read
    /// at one this service picked.
    #[test]
    fn a_drawing_without_a_tolerance_is_refused_by_name() {
        let text = dxf("0\nLINE\n8\nGrid\n10\n0\n20\n0\n11\n1\n21\n1\n");
        let report = validate(&Request::new(text.as_bytes()));
        assert_eq!(
            report.refusal(),
            Some(&Refusal::ToleranceRequired {
                format: InputFormat::Dxf
            }),
            "{report}"
        );
        // ...and with one, the same bytes read.
        assert!(validate(&drawing_request(&text)).is_valid());
    }

    /// What a drawing could not carry is reported, entity kind by entity kind.
    /// A drawing that came back smaller than it went in, silently, is how
    /// somebody loses a site boundary.
    #[test]
    fn what_a_drawing_could_not_carry_is_on_the_record() {
        let text = dxf("0\nLINE\n8\nGrid\n10\n0\n20\n0\n11\n1\n21\n1\n\
             0\nTEXT\n8\nNotes\n\
             0\nTEXT\n8\nNotes\n\
             0\nPOINT\n8\nSurvey\n");
        let report = validate(&drawing_request(&text));
        assert_eq!(report.outcome(), Outcome::Findings, "{report}");
        let kinds: Vec<&str> = report.findings().iter().map(Finding::subject).collect();
        assert_eq!(kinds, ["TEXT", "POINT"], "in order of first appearance");
        assert!(report.findings()[0].message().contains('2'));
        assert!(report.findings()[0].message().contains("line"));

        let Some(Summary::Drawing {
            entities,
            layers,
            skipped,
            ..
        }) = report.summary()
        else {
            panic!("a drawing summary: {report}");
        };
        assert_eq!((*entities, *layers, *skipped), (1, 1, 3));
    }

    /// A drawing that will not parse is the importer's typed refusal, carried
    /// through rather than re-worded — including the one that says "this is
    /// binary DXF", which only exists because the sniffer recognised it in order
    /// to refuse it well.
    #[test]
    fn a_broken_drawing_carries_the_importers_own_refusal() {
        let report = validate(&drawing_request("0\nSECTION\n2\nTABLES\n0\nEOF\n"));
        assert!(matches!(
            report.refusal(),
            Some(Refusal::Import(DxfImportError::UnclosedSection { .. }))
        ));

        let binary =
            Request::new(b"AutoCAD Binary DXF\r\n\x1a\0rest").with_tolerance(Tolerance::default());
        assert_eq!(
            validate(&binary).refusal(),
            Some(&Refusal::Import(DxfImportError::BinaryDxf))
        );
    }

    /// The checks are the loader's own, and they hold on bytes that never
    /// touched a disk: a sound document re-encoded and re-validated is still
    /// sound. This is the pair that would drift if either side grew its own
    /// rules.
    #[test]
    fn a_round_trip_through_the_writer_still_validates() {
        let file = input::open(FIXTURE_V1).expect("the frozen fixture opens");
        let bytes = encode(&file).expect("a sound document encodes");
        assert!(validate(&Request::new(&bytes)).is_valid());
        assert_eq!(bytes, FIXTURE_V1, "encoding is deterministic (§4.3.1)");
    }

    /// Any prefix of a real file, and any single flipped bit near the front, is
    /// answered rather than crashed on. A fuzzer in one loop: the property is
    /// "no panic, for any input", and a service that fails it once fails it in
    /// production.
    #[test]
    fn no_prefix_and_no_flipped_bit_can_panic_the_service() {
        for len in 0..FIXTURE_V1.len().min(400) {
            let report = validate(&Request::new(&FIXTURE_V1[..len]));
            assert!(well_formed(&report.to_json()), "{len} bytes");
        }
        for byte in 0..FIXTURE_V1.len().min(200) {
            let mut bytes = FIXTURE_V1.to_vec();
            bytes[byte] ^= 0b1000_0000;
            let report = validate(&Request::new(&bytes).declaring(InputFormat::Aurora));
            assert!(
                !report.is_valid(),
                "byte {byte} was flipped and the file still validated: the checksum covers \
                 every byte before END, so this cannot be a legitimate pass"
            );
            assert!(well_formed(&report.to_json()), "byte {byte}");
        }
    }
}
