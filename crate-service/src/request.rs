//! One request shape for both operations.
//!
//! [`validate`](crate::validate) and [`convert`](crate::convert) read the same
//! four things — the body, what the caller says it is, how much of it to accept,
//! and the tolerance a foreign drawing is read at — so they take the same value
//! and `convert` names its output separately. A builder with private fields
//! rather than a literal, following
//! [`DxfOptions`](aurora::persist::DxfOptions): adding a field stays a
//! compatible change, which a public-field struct could not promise (**D12**).

use aurora::kernel::tol::Tolerance;

use crate::format::InputFormat;

/// The largest body [`Request::new`] accepts, in bytes: 64 MiB.
///
/// **A transport should read this before it buffers.** The check inside the
/// service is a backstop and arrives too late to be the whole defence — by then
/// the bytes are already in memory. What the constant is for is the line above
/// that: an HTTP handler sizing its body limit, a queue worker refusing an
/// oversized message, both from the same number the service enforces.
///
/// 64 MiB is chosen against the format rather than the hardware: `persist`
/// refuses an implausible count before allocating on it (§4.3.3), and the
/// documents this build writes are kilobytes. A caller with a different
/// deployment says so with [`Request::with_limit`] rather than patching this.
pub const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;

/// One upload, and what the caller says about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request<'a> {
    bytes: &'a [u8],
    declared: Option<InputFormat>,
    limit: usize,
    tolerance: Option<Tolerance>,
}

impl<'a> Request<'a> {
    /// A request over `bytes`, with the format left to be sniffed and the
    /// default size limit.
    #[must_use]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            declared: None,
            limit: MAX_INPUT_BYTES,
            tolerance: None,
        }
    }

    /// Say what the body is, rather than letting [`sniff`](crate::sniff) guess.
    ///
    /// A declared format **wins**: the caller knows what they uploaded, and the
    /// sniffer only knows what the first bytes resemble. Declaring a format the
    /// bytes are not is a refusal from that format's reader, by name, which is a
    /// better sentence than one from a reader nobody asked for.
    #[must_use]
    pub const fn declaring(mut self, format: InputFormat) -> Self {
        self.declared = Some(format);
        self
    }

    /// Accept at most `bytes` of body, instead of [`MAX_INPUT_BYTES`].
    #[must_use]
    pub const fn with_limit(mut self, bytes: usize) -> Self {
        self.limit = bytes;
        self
    }

    /// The tolerance a **foreign drawing** is read at.
    ///
    /// Required for DXF input and ignored for `.aurora`, which carries its own
    /// (invariant 4: every kernel algorithm takes an explicit `&Tolerance`, and
    /// a document's is the document's). A drawing has no tolerance of its own,
    /// so there is nothing to fall back to and nothing is invented: a DXF body
    /// with no tolerance is
    /// [`Refusal::ToleranceRequired`](crate::Refusal::ToleranceRequired).
    /// Refusing now is the direction that can be relaxed later; a default
    /// baked in today could never be taken back out.
    #[must_use]
    pub const fn with_tolerance(mut self, tolerance: Tolerance) -> Self {
        self.tolerance = Some(tolerance);
        self
    }

    /// The body.
    #[must_use]
    pub const fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// The format the caller declared, if any.
    #[must_use]
    pub const fn declared(&self) -> Option<InputFormat> {
        self.declared
    }

    /// The largest body this request accepts.
    #[must_use]
    pub const fn limit(&self) -> usize {
        self.limit
    }

    /// The tolerance foreign linework is read at, if the caller named one.
    #[must_use]
    pub const fn tolerance(&self) -> Option<Tolerance> {
        self.tolerance
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh request declares nothing, invents no tolerance, and carries the
    /// documented limit. The last two are the ones that would rot silently.
    #[test]
    fn a_new_request_assumes_nothing_but_the_limit() {
        let request = Request::new(b"body");
        assert_eq!(request.bytes(), b"body");
        assert_eq!(request.declared(), None);
        assert_eq!(request.tolerance(), None);
        assert_eq!(request.limit(), MAX_INPUT_BYTES);
        assert_eq!(MAX_INPUT_BYTES, 64 * 1024 * 1024);
    }

    /// Every builder step is independent and none disturbs another — the
    /// property a literal would give for free and a builder has to be shown to
    /// keep.
    #[test]
    fn the_builder_steps_compose_in_any_order() {
        let tol = Tolerance::default();
        let one = Request::new(b"body")
            .declaring(InputFormat::Dxf)
            .with_limit(10)
            .with_tolerance(tol);
        let other = Request::new(b"body")
            .with_tolerance(tol)
            .with_limit(10)
            .declaring(InputFormat::Dxf);
        assert_eq!(one, other);
        assert_eq!(one.declared(), Some(InputFormat::Dxf));
        assert_eq!(one.limit(), 10);
        assert_eq!(one.tolerance(), Some(tol));
    }
}
