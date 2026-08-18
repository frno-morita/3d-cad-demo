//! Aurora's headless validation, conversion and replay service. Task `TOOL-115`
//! (the service); [`run`] is `TOOL-295`.
//!
//! Three operations over the pure kernel, and a fourth property that is not an
//! operation at all:
//!
//! 1. [`validate`] — decode an uploaded file, run the kernel's own validators
//!    over all of it, and hand back a [`Report`] naming every fault. A file that
//!    will not open is a report too, carrying the [`Refusal`] that stopped it.
//! 2. [`convert`] — decode, check, and re-emit through one of `persist`'s
//!    writers: `.aurora` (re-encoded canonically), glTF binary, IFC, OBJ, STL or
//!    plan DXF.
//! 3. [`run`] — replay a typed command script (the seat's own command language)
//!    over a document through the real `Session` coroutine, and hand back the
//!    re-run document or a typed refusal naming the failing line. A script
//!    cannot produce a state the app cannot: there is one parser, one session
//!    and one runner, and both seats share them.
//! 4. **The version gate is carried honestly.** A file written by a newer Aurora
//!    is [`Refusal::SchemaTooNew`], not structural confusion — see "Two version
//!    gates" below.
//!
//! ## Why this package exists
//!
//! `crate/Cargo.toml` names the consumer in its own header: *"the PACKAGE is
//! `aurora-kernel` — that is the artifact a second consumer (a CLI, a headless
//! geometry service, a native viewer) would name in its own manifest, and naming
//! it is half of what `SETUP-3` bought."* This package is the other half. Nothing
//! here re-implements a rule: `decode`, [`Document::validate`], [`validate_solid`]
//! and the five writers are the whole of the work, and this crate is a request
//! shape, a report shape and typed refusals around calls that already exist.
//!
//! That is the same discipline `crate/examples/check.rs` states, for the same
//! reason — a second implementation of an invariant drifts from the first, and
//! then the tool that was supposed to catch damage is the thing lying about it.
//! What this package adds over that example is everything a *service* needs and a
//! shell tool does not: a machine-readable report, a declared-or-sniffed input
//! format, an input size limit a transport can read before it buffers, and
//! refusals typed as data rather than printed as sentences.
//!
//! [`Document::validate`]: aurora::model::Document::validate
//! [`validate_solid`]: aurora::kernel::topo::validate_solid
//!
//! ## What it deliberately is not
//!
//! - **No transport.** There is no HTTP server, no queue client and no runtime
//!   here. [`validate`] and [`convert`] are pure functions from bytes to a value;
//!   the caller owns the socket. `src/bin/aurora-service.rs` is one reference
//!   driver over standard input and output, not the interface.
//! - **No GPU, no DOM, no rendering.** Stream *models*, not pixels. A server-side
//!   renderer would violate invariant 1's spirit and invariant 6 outright.
//! - **No auth, tenancy, billing or storage.** Those are a product shell around
//!   this binary, not the kernel's second consumer.
//! - **No parsing of its own.** Nothing outside `persist` parses a document blob
//!   (`PERSISTENCE.md` §7.1). This crate moves blobs and calls `encode`/`decode`,
//!   exactly as the chrome does.
//!
//! ## Hostile input is the normal case
//!
//! `persist` is already written as if the bytes came off a network: the decoder
//! never panics, never indexes unchecked and never allocates on a length it read
//! out of the file, and every refusal is a typed [`LoadError`](aurora::persist::LoadError)
//! (§4.3.3). The DXF importer follows the same posture. So this package inherits
//! the property rather than adding it, and its own contribution is to never
//! *lose* it: no `unwrap`, no `expect`, no `unreachable!` and no indexing on any
//! path an upload can reach. [`validate`] cannot fail — a refusal is part of its
//! return value, not an alternative to it.
//!
//! ## Two version gates, and they are different numbers
//!
//! `container.rs` gates the envelope (`CONTAINER_VERSION`) and `head.rs` gates
//! the schema (`SchemaVersion`), in that order, so that "this document was
//! written by a newer version of Aurora" is reachable before "unknown chunk".
//! Both arrive here as one `LoadError` variant each, and both variants conflate
//! *newer than this build* with *older than the migration window*. [`Refusal`]
//! splits them — [`Refusal::SchemaTooNew`], [`Refusal::SchemaTooOld`],
//! [`Refusal::ContainerTooNew`] — because the next action differs: upgrade the
//! service, or open the file in something old enough to migrate it.
//!
//! ## The extension this leaves room for (D12)
//!
//! `Head` already carries a [`DocumentId`](aurora::persist::DocumentId), a
//! revision counter and its parent's [`RevisionHash`](aurora::persist::RevisionHash)
//! — 56 bytes of lineage in every file ever saved — so compare-and-swap sync
//! needs no migration, only a store and a handler. Server-side regeneration of
//! derived elements is the other roadmap entry this beachhead makes cheap.
//! Neither is built here, and both are named so the next agent does not
//! re-derive the placement.

mod convert;
mod format;
mod input;
mod json;
mod refusal;
mod report;
mod request;
mod run;
mod validate;

pub use convert::{convert, convert_with, Conversion, ConvertOptions};
pub use format::{sniff, InputFormat, OutputFormat};
pub use refusal::Refusal;
pub use report::{Finding, FindingKind, Outcome, Report, Summary};
pub use request::{Request, MAX_INPUT_BYTES};
pub use run::{run, RunError, RunOutcome, MAX_SCRIPT_BYTES};
pub use validate::validate;
