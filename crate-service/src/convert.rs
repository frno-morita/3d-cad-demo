//! Operation two: read an upload and write it back out in another format.

use aurora::persist::{
    encode, export_dxf, export_glb, export_ifc, export_obj, export_stl, DocumentFile, DxfOptions,
    LayerPolicy,
};

use crate::format::{InputFormat, OutputFormat};
use crate::input;
use crate::refusal::Refusal;
use crate::request::Request;

/// The export options a conversion answers with.
///
/// Today: which fact names an IFC presentation layer. `Option<LayerPolicy>`
/// rather than the enum itself so the default stays the core's — a caller
/// that never names a policy converts byte-identically to one from before the
/// flag existed, which is the compatibility the CLI's narrow surface promises
/// (`--layers` joined the accepted flags in TOOL-283; adding an accepted form
/// is backwards-compatible, removing one is not).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConvertOptions {
    layers: Option<LayerPolicy>,
}

impl ConvertOptions {
    /// Which fact names an IFC presentation layer: `per-level` (the core's
    /// default) or `per-class`.
    ///
    /// The spellings are the CLI's (`--layers per-class`), kept beside the
    /// field they set so the parse and the refusal's roster cannot drift.
    /// Exact and lower case, like `OutputFormat::parse`: a spelling is the
    /// step that cannot be taken back.
    #[must_use]
    pub fn parse_layers(name: &str) -> Option<Self> {
        let layers = match name {
            "per-level" => LayerPolicy::PerLevel,
            "per-class" => LayerPolicy::PerClass,
            _ => return None,
        };
        Some(Self {
            layers: Some(layers),
        })
    }

    /// The spellings `--layers` accepts, for a refusal that lists them.
    pub const LAYERS_ALL: [&'static str; 2] = ["per-level", "per-class"];
}

/// One converted document, and what it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversion {
    format: OutputFormat,
    bytes: Vec<u8>,
}

impl Conversion {
    /// What was written.
    #[must_use]
    pub const fn format(&self) -> OutputFormat {
        self.format
    }

    /// The media type a transport should send with the body.
    #[must_use]
    pub const fn media_type(&self) -> &'static str {
        self.format.media_type()
    }

    /// The bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The bytes, taken.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

/// Convert one upload to `to`.
///
/// Bytes for every format, so a caller has one response path: the three text
/// formats are UTF-8 by construction and turning them into their bytes loses
/// nothing.
///
/// **A document is checked before it is written.** Putting a model that failed
/// its own validators through a writer produces damage in a second file, in a
/// format that cannot describe it — so a document with findings is
/// [`Refusal::Unsound`] and the caller is sent to [`validate`](crate::validate)
/// for the list. That check is not redundant with `decode`'s: `decode` stops at
/// the first fault because a loader only decides whether to open the file, and
/// the day either gate is relaxed this is the one that did not move.
///
/// **`.aurora` to `.aurora` is a conversion, not a no-op.** It re-encodes the
/// document through the same writer the app saves with, which is the canonical
/// form for a given document: equal input, identical bytes, on every host
/// (§4.3.1). That is what a store hashes for revision identity, so normalising
/// an upload before hashing it is the one conversion a sync service needs first.
///
/// # Errors
///
/// Every refusal is typed and every one is about the input: a body that is
/// empty, oversized, of unknown or unreadable type, from a newer Aurora,
/// damaged, unsound, or in a format pair this build has no path for.
pub fn convert(request: &Request<'_>, to: OutputFormat) -> Result<Conversion, Refusal> {
    convert_with(request, to, ConvertOptions::default())
}

/// Convert one upload to `to`, with the export options the caller named
/// (`TOOL-283`).
///
/// `convert`'s body with the defaults explicit rather than implied: a caller
/// that answers nothing (`ConvertOptions::default()`) gets byte-identical
/// output to `convert`, which is what makes the flag a pure addition.
///
/// # Errors
///
/// [`convert`]'s, unchanged: the options choose among outputs, they do not
/// add refusals.
pub fn convert_with(
    request: &Request<'_>,
    to: OutputFormat,
    options: ConvertOptions,
) -> Result<Conversion, Refusal> {
    let from = input::resolve(request)?;
    match from {
        InputFormat::Aurora => {
            let file = input::open(request.bytes())?;
            let findings = input::findings(&file);
            if !findings.is_empty() {
                return Err(Refusal::Unsound {
                    findings: findings.len(),
                });
            }
            Ok(Conversion {
                format: to,
                bytes: write(&file, to, &options)?,
            })
        }
        // `import_dxf` yields a neutral drawing — model-space f64 linework — and
        // a *document* is what every writer below takes. Assembling one is a
        // modelling step (levels, elements, a history entry) that lives above
        // `persist`, so there is nothing here to call and nothing to fake.
        InputFormat::Dxf => Err(Refusal::NoPipeline { from, to }),
        InputFormat::Ifc => Err(Refusal::NotReadable { format: from }),
    }
}

/// Write `file` as `to`.
///
/// The refusals are the writers' own, wrapped and not modified: this function
/// adds no rule, which is what keeps a sixth format a one-line change.
fn write(
    file: &DocumentFile,
    to: OutputFormat,
    options: &ConvertOptions,
) -> Result<Vec<u8>, Refusal> {
    let snapshot = &file.snapshot;
    Ok(match to {
        OutputFormat::Aurora => encode(file).map_err(Refusal::Save)?,
        OutputFormat::Dxf => export_dxf(
            snapshot,
            &snapshot.document.sections().collect::<Vec<_>>(),
            &DxfOptions::default(),
        )
        .map_err(Refusal::Export)?
        .into_bytes(),
        OutputFormat::Glb => export_glb(snapshot).map_err(Refusal::Export)?,
        OutputFormat::Ifc => export_ifc(
            snapshot,
            file.head.document,
            options.layers.unwrap_or_default(),
        )
        .map_err(Refusal::Export)?
        .into_bytes(),
        OutputFormat::Obj => export_obj(snapshot).map_err(Refusal::Export)?.into_bytes(),
        OutputFormat::Stl => export_stl(snapshot).map_err(Refusal::Export)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aurora::kernel::tol::Tolerance;
    use aurora::persist::{DocumentId, ExportError, LoadError};

    /// The frozen v1 fixture — see `validate.rs` for why the tests here read the
    /// kernel's own bytes rather than building a document to suit themselves.
    const FIXTURE_V1: &[u8] = include_bytes!("../../crate/src/persist/fixtures/v1.aurora");

    fn convert_fixture(to: OutputFormat) -> Result<Conversion, Refusal> {
        convert(&Request::new(FIXTURE_V1), to)
    }

    /// Every format on the roster writes its own thing from one real document.
    /// A roster entry wired to the wrong writer would otherwise stay invisible
    /// until somebody opened the file.
    #[test]
    fn every_output_format_writes_its_own_format() {
        let mut written: Vec<Vec<u8>> = Vec::new();
        for (_, format) in OutputFormat::ALL {
            let conversion =
                convert_fixture(format).unwrap_or_else(|refusal| panic!("{format}: {refusal}"));
            assert_eq!(conversion.format(), format);
            assert!(!conversion.bytes().is_empty(), "{format} wrote nothing");
            assert!(
                !written.contains(&conversion.bytes().to_vec()),
                "{format} wrote another format's bytes"
            );
            written.push(conversion.into_bytes());
        }
        let of = |format: OutputFormat| {
            let index = OutputFormat::ALL
                .iter()
                .position(|(_, candidate)| *candidate == format)
                .expect("every format is in ALL");
            written[index].clone()
        };
        assert!(of(OutputFormat::Aurora).starts_with(b"AURORA\0"));
        assert!(of(OutputFormat::Glb).starts_with(b"glTF"));
        assert!(of(OutputFormat::Ifc).starts_with(b"ISO-10303-21;"));
        assert!(of(OutputFormat::Obj).starts_with(b"# Wavefront OBJ"));
        assert!(of(OutputFormat::Dxf).starts_with(b"999\n"));
        // Binary STL: 84 bytes of header and count, then 50 per triangle.
        assert_eq!((of(OutputFormat::Stl).len() - 84) % 50, 0);
    }

    /// Re-encoding is the canonical form, byte for byte. That is what makes
    /// `hash(bytes)` a revision identity (§7.2) and what a sync service would
    /// normalise an upload for before storing it.
    #[test]
    fn re_encoding_a_document_reproduces_it_exactly() {
        let conversion = convert_fixture(OutputFormat::Aurora).expect("the fixture converts");
        assert_eq!(conversion.bytes(), FIXTURE_V1);
        assert_eq!(conversion.media_type(), "application/octet-stream");
        // ...and the output is itself an input this service accepts.
        let again = convert(&Request::new(conversion.bytes()), OutputFormat::Aurora)
            .expect("the round trip converts");
        assert_eq!(again.bytes(), FIXTURE_V1);
    }

    /// A document with no identity never reaches a writer at all: the loader
    /// refuses it, because a nil id means a zeroed buffer rather than a document
    /// (§4.3.6, "identity is from birth").
    ///
    /// So the IFC writer's [`ExportError::NoDocumentIdentity`] — the refusal a
    /// caller would expect here, since every `GlobalId` derives from that id —
    /// is **unreachable through this service**, and that is the stronger
    /// property: an uploaded file either carries an identity or is not opened,
    /// and no conversion this binary performs can produce IFC with invented
    /// ids. The refusal stays typed and mapped (`export-refused`, exit 4) for
    /// the writers' own rules that a sound document can still trip — a curved
    /// edge, a triangle budget.
    #[test]
    fn a_document_with_no_identity_is_refused_before_any_writer_sees_it() {
        let mut file = input::open(FIXTURE_V1).expect("the fixture opens");
        file.head.document = DocumentId::NIL;
        let bytes = encode(&file).expect("the writer trusts its caller for the id");

        for (_, to) in OutputFormat::ALL {
            let refusal = convert(&Request::new(&bytes), to).expect_err("no identity, no open");
            assert_eq!(
                refusal,
                Refusal::Damaged(LoadError::NilDocumentId),
                "{to}: {refusal}"
            );
            assert!(!refusal.is_malformed_request(), "the request was fine");
        }

        // ...and the writers' refusals stay a separate class from a damaged
        // file, because the next action differs: this sound model cannot be
        // said in that format.
        let export = Refusal::Export(ExportError::NoDocumentIdentity);
        assert_eq!(export.code(), "export-refused");
        assert_ne!(export.code(), Refusal::Damaged(LoadError::BadMagic).code());
    }

    /// Every refusal [`validate`](crate::validate) can report, `convert` refuses
    /// with — one door, one vocabulary. A file that will not open is not
    /// converted into anything, and neither is a request that is wrong.
    #[test]
    fn what_will_not_validate_will_not_convert() {
        let cases: [(&[u8], Refusal); 3] = [
            (b"", Refusal::Empty),
            (b"%PDF-1.7\n", Refusal::UnknownFormat),
            (
                b"ISO-10303-21;\nHEADER;\n",
                Refusal::NotReadable {
                    format: InputFormat::Ifc,
                },
            ),
        ];
        for (bytes, expected) in cases {
            assert_eq!(
                convert(&Request::new(bytes), OutputFormat::Glb).expect_err("refused"),
                expected
            );
        }
        assert!(matches!(
            convert(&Request::new(FIXTURE_V1).with_limit(4), OutputFormat::Glb),
            Err(Refusal::TooLarge { .. })
        ));
        assert!(matches!(
            convert(
                &Request::new(&FIXTURE_V1[..64]).declaring(InputFormat::Aurora),
                OutputFormat::Glb
            ),
            Err(Refusal::Damaged(_))
        ));
    }

    /// The `--layers` answer reaches the IFC writer (`TOOL-283`): per-class
    /// grouping writes an `IfcPresentationLayerAssignment` named by class,
    /// per-level by storey, and an unnamed option is byte-identical to the
    /// default the service always passed. The fixture holds one wall, so the
    /// two layer names are both present to be looked for.
    #[test]
    fn the_layers_flag_reaches_the_ifc_writer() {
        for spelling in ConvertOptions::LAYERS_ALL {
            assert!(
                ConvertOptions::parse_layers(spelling).is_some(),
                "the roster lists what parse accepts: {spelling}"
            );
        }
        for rejected in ["perlevel", "PerClass", "class", ""] {
            assert_eq!(
                ConvertOptions::parse_layers(rejected),
                None,
                "accepted {rejected:?}"
            );
        }

        let request = Request::new(FIXTURE_V1);
        let level = convert_with(
            &request,
            OutputFormat::Ifc,
            ConvertOptions::parse_layers("per-level").expect("accepted"),
        )
        .expect("per-level converts");
        let class = convert_with(
            &request,
            OutputFormat::Ifc,
            ConvertOptions::parse_layers("per-class").expect("accepted"),
        )
        .expect("per-class converts");
        let level_text = String::from_utf8(level.into_bytes()).expect("IFC is text");
        let class_text = String::from_utf8(class.into_bytes()).expect("IFC is text");
        assert_ne!(level_text, class_text, "the option changed the output");
        assert!(
            class_text.contains("IFCPRESENTATIONLAYERASSIGNMENT('Wall'"),
            "per-class names the class: {}",
            class_text
                .lines()
                .find(|line| line.contains("LAYERASSIGNMENT"))
                .unwrap_or("<none>")
        );
        assert!(
            !level_text.contains("IFCPRESENTATIONLAYERASSIGNMENT('Wall'"),
            "per-level names the storey, not the class"
        );

        // The default is the core's own: no flag, the same bytes as ever.
        let unnamed = convert_with(&request, OutputFormat::Ifc, ConvertOptions::default())
            .expect("the default converts");
        let plain = convert(&request, OutputFormat::Ifc).expect("convert converts");
        assert_eq!(unnamed, plain, "an unnamed option changes nothing");
    }

    /// A drawing is refused for every output, by name and with the reason —
    /// including `.aurora`, which is the conversion somebody will actually want
    /// and the one this build cannot do. Refusing it now is what leaves the name
    /// free for the day an importer assembles a document (D12).
    #[test]
    fn a_drawing_is_refused_for_every_output_and_says_why() {
        let text = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nGrid\n10\n0\n20\n0\n11\n1\n21\n1\n\
                    0\nENDSEC\n0\nEOF\n";
        for (_, to) in OutputFormat::ALL {
            let request = Request::new(text.as_bytes()).with_tolerance(Tolerance::default());
            let refusal = convert(&request, to).expect_err("no path from a drawing");
            assert_eq!(
                refusal,
                Refusal::NoPipeline {
                    from: InputFormat::Dxf,
                    to
                }
            );
            assert!(refusal.is_malformed_request(), "{refusal:?}");
            assert!(refusal.to_string().contains("linework"), "{refusal}");
        }
    }
}
