//! What arrives, what leaves, and how a body with no declared type is read.
//!
//! Both rosters are compatibility surfaces the moment anyone calls this service
//! (invariant 8): a spelling accepted here can never be removed, so the accepted
//! forms are exact, lower case, and free of aliases. Adding one later is the
//! compatible direction — which is also why [`InputFormat::Ifc`] is *listed and
//! refused* rather than absent. A caller who posts IFC gets
//! [`Refusal::NotReadable`](crate::Refusal::NotReadable), a sentence naming what
//! is missing; the day an `import_ifc` exists, that name is already taken by the
//! right thing.

use core::fmt;

use aurora::persist::MAGIC;

/// A format this service accepts as the body of a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputFormat {
    /// The `.aurora` container — the only format that carries a document.
    Aurora,
    /// ASCII DXF, read by [`import_dxf`](aurora::persist::import_dxf) into a
    /// neutral drawing.
    Dxf,
    /// IFC (STEP physical file). **Reserved, not accepted**: the kernel writes
    /// IFC and does not read it, so declaring this refuses by name instead of
    /// pretending the bytes are something else.
    Ifc,
}

impl InputFormat {
    /// Every accepted spelling, in the order a usage line lists them.
    pub const ALL: [(&'static str, Self); 3] = [
        ("aurora", Self::Aurora),
        ("dxf", Self::Dxf),
        ("ifc", Self::Ifc),
    ];

    /// The format `name` spells, or `None`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(spelling, _)| *spelling == name)
            .map(|(_, format)| *format)
    }

    /// The spelling this service accepts for it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Aurora => "aurora",
            Self::Dxf => "dxf",
            Self::Ifc => "ifc",
        }
    }

    /// Whether this build has a reader for it.
    ///
    /// `false` for [`Self::Ifc`] and for nothing else. This is the one place
    /// that fact is written; every caller asks rather than matching, so adding a
    /// reader is one line here.
    #[must_use]
    pub const fn is_readable(self) -> bool {
        !matches!(self, Self::Ifc)
    }
}

impl fmt::Display for InputFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A format this service can write.
///
/// The roster is `persist`'s writer roster plus the container itself, and cannot
/// be anything else: every name resolves to one function that already exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutputFormat {
    /// The `.aurora` container, re-encoded — see [`convert`](crate::convert) for
    /// why re-emitting a document is a conversion worth having.
    Aurora,
    /// ASCII DXF plan linework — [`export_dxf`](aurora::persist::export_dxf).
    Dxf,
    /// glTF 2.0 binary — [`export_glb`](aurora::persist::export_glb).
    Glb,
    /// IFC4 Reference View — [`export_ifc`](aurora::persist::export_ifc).
    Ifc,
    /// Wavefront OBJ — [`export_obj`](aurora::persist::export_obj).
    Obj,
    /// Binary STL — [`export_stl`](aurora::persist::export_stl).
    Stl,
}

impl OutputFormat {
    /// Every accepted spelling, in the order a usage line lists them.
    pub const ALL: [(&'static str, Self); 6] = [
        ("aurora", Self::Aurora),
        ("dxf", Self::Dxf),
        ("glb", Self::Glb),
        ("ifc", Self::Ifc),
        ("obj", Self::Obj),
        ("stl", Self::Stl),
    ];

    /// The format `name` spells, or `None`.
    ///
    /// No aliases: `gltf` is not accepted for `glb`, because the two are
    /// different files (JSON plus buffers against one binary container) and the
    /// writer behind this name emits the second.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(spelling, _)| *spelling == name)
            .map(|(_, format)| *format)
    }

    /// The spelling this service accepts for it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Aurora => "aurora",
            Self::Dxf => "dxf",
            Self::Glb => "glb",
            Self::Ifc => "ifc",
            Self::Obj => "obj",
            Self::Stl => "stl",
        }
    }

    /// The file extension a transport should offer a download under, without the
    /// dot.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        self.name()
    }

    /// The media type a transport should send with the body.
    ///
    /// Registered types where one exists (`image/vnd.dxf`, `model/gltf-binary`,
    /// `model/obj`, `model/stl`); `application/x-step` for IFC, which is what
    /// STEP physical files are served as in practice and is not registered.
    /// `.aurora` gets `application/octet-stream` on purpose: minting a vendor
    /// media type is a registration decision, not a line in this file, and
    /// naming one here would put an unregistered string on the wire that could
    /// never be taken back.
    #[must_use]
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::Aurora => "application/octet-stream",
            Self::Dxf => "image/vnd.dxf",
            Self::Glb => "model/gltf-binary",
            Self::Ifc => "application/x-step",
            Self::Obj => "model/obj",
            Self::Stl => "model/stl",
        }
    }

    /// Whether the bytes are binary rather than text.
    ///
    /// A driver uses this to refuse spewing a `.glb` at a terminal; nothing in
    /// the library branches on it.
    #[must_use]
    pub const fn is_binary(self) -> bool {
        matches!(self, Self::Aurora | Self::Glb | Self::Stl)
    }
}

impl fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// How far into a text body [`sniff`] looks for a signature.
///
/// A DXF may open with `999` provenance comments — Aurora's own writes two — so
/// the first line is not enough, and reading the whole upload to guess its type
/// is how a service spends a second per request on nothing.
const SNIFF_WINDOW: usize = 512;

/// The format `bytes` look like, or `None` when nothing is certain.
///
/// Sniffing is a **fallback for a caller who declared nothing**, never an
/// override: a declared format wins, because the caller knows what they uploaded
/// and this function only knows what the first few bytes resemble. `None` is a
/// refusal ([`Refusal::UnknownFormat`](crate::Refusal::UnknownFormat)), not a
/// guess — reading a stray upload as a document is how a parser ends up
/// explaining a checksum failure to somebody who posted a PDF.
///
/// Binary DXF is recognised *in order to refuse it well*: the importer has a
/// [`DxfImportError::BinaryDxf`](aurora::persist::DxfImportError) for exactly
/// those bytes, and "this is binary DXF, which this build does not read" beats
/// "I have no idea what this is".
#[must_use]
pub fn sniff(bytes: &[u8]) -> Option<InputFormat> {
    if bytes.starts_with(&MAGIC) {
        return Some(InputFormat::Aurora);
    }
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Some(InputFormat::Dxf);
    }

    let window = &bytes[..bytes.len().min(SNIFF_WINDOW)];
    let head = String::from_utf8_lossy(window);
    let head = head.trim_start_matches('\u{feff}');
    if head.trim_start().starts_with("ISO-10303-21;") {
        return Some(InputFormat::Ifc);
    }
    if head.contains("SECTION") && starts_with_group_code(head) {
        return Some(InputFormat::Dxf);
    }
    None
}

/// Whether `head` opens with a DXF group code: a line holding nothing but
/// digits, optionally indented, which is how every tag in the format starts.
fn starts_with_group_code(head: &str) -> bool {
    head.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .is_some_and(|line| line.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both rosters round-trip through their spellings, and nothing else parses.
    /// The roster is a compatibility surface, so this test is what makes adding
    /// a spelling a deliberate act rather than a typo that shipped.
    #[test]
    fn the_rosters_are_exactly_these_spellings() {
        for (spelling, format) in InputFormat::ALL {
            assert_eq!(InputFormat::parse(spelling), Some(format));
            assert_eq!(format.to_string(), spelling);
        }
        for (spelling, format) in OutputFormat::ALL {
            assert_eq!(OutputFormat::parse(spelling), Some(format));
            assert_eq!(format.to_string(), spelling);
            assert_eq!(format.extension(), spelling);
        }
        for rejected in ["gltf", "DXF", "step", "dwg", "3dm", "", " aurora"] {
            assert_eq!(InputFormat::parse(rejected), None, "accepted {rejected:?}");
            assert_eq!(OutputFormat::parse(rejected), None, "accepted {rejected:?}");
        }
    }

    /// Exactly one input format has no reader, and it is the one the kernel
    /// writes but cannot read.
    #[test]
    fn ifc_is_the_only_reserved_input() {
        let reserved: Vec<InputFormat> = InputFormat::ALL
            .iter()
            .map(|(_, format)| *format)
            .filter(|format| !format.is_readable())
            .collect();
        assert_eq!(reserved, [InputFormat::Ifc]);
    }

    /// Every output names a distinct media type, and the binary ones are the
    /// three a terminal must not be handed.
    #[test]
    fn every_output_declares_how_it_travels() {
        let mut seen: Vec<&str> = Vec::new();
        for (_, format) in OutputFormat::ALL {
            let media = format.media_type();
            assert!(media.contains('/'), "{format}: {media} is not a media type");
            assert!(!seen.contains(&media), "{format} shares a media type");
            seen.push(media);
        }
        let binary: Vec<OutputFormat> = OutputFormat::ALL
            .iter()
            .map(|(_, format)| *format)
            .filter(|format| format.is_binary())
            .collect();
        assert_eq!(
            binary,
            [OutputFormat::Aurora, OutputFormat::Glb, OutputFormat::Stl]
        );
    }

    /// A body with no declared type is recognised by its opening bytes, and
    /// anything unrecognised stays unrecognised rather than becoming a guess.
    #[test]
    fn sniffing_recognises_a_signature_or_nothing() {
        assert_eq!(sniff(&MAGIC), Some(InputFormat::Aurora));
        assert_eq!(
            sniff(b"AutoCAD Binary DXF\r\n\x1a\0rest"),
            Some(InputFormat::Dxf)
        );
        assert_eq!(
            sniff(b"0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n"),
            Some(InputFormat::Dxf)
        );
        // Aurora's own DXF writer opens with `999` provenance comments, so the
        // first line is a comment tag and the signature is further in.
        assert_eq!(
            sniff(b"999\nDXF plan written by Aurora\n0\nSECTION\n2\nHEADER\n"),
            Some(InputFormat::Dxf)
        );
        assert_eq!(
            sniff(b"ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION"),
            Some(InputFormat::Ifc)
        );
        for unknown in [
            &b""[..],
            b"not an aurora file at all",
            b"%PDF-1.7\n",
            b"{\"json\": true}",
            // Text with a section but no group code: a header file, not a DXF.
            b"struct SECTION { int x; };",
        ] {
            assert_eq!(sniff(unknown), None, "guessed at {unknown:?}");
        }
    }

    /// A truncated signature is not a match. Sniffing reads a prefix, so the
    /// case that must not panic is bytes shorter than the prefix.
    #[test]
    fn a_short_body_is_sniffed_without_panicking() {
        for len in 0..MAGIC.len() {
            assert_eq!(sniff(&MAGIC[..len]), None, "{len} bytes matched");
        }
        assert_eq!(sniff(b"AutoCAD"), None);
        assert_eq!(sniff(b"0"), None, "a group code alone is not a drawing");
    }
}
