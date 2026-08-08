//! The `view` chunk: where the camera was left. Task `F1`, PERSISTENCE.md §4.2.
//!
//! ```text
//! target | yaw | pitch | distance | fov_y | projection | z_near | z_far
//! ```
//!
//! **Ancillary, and outside identity** (P4). A reopened file looks as it was
//! left — the Rhino precedent — but a camera move never marks the document
//! modified and never forks its model-level identity, because the revision hash
//! and every dedup comparison are computed over the critical chunks alone. D8's
//! split between what is model and what is view, kept true in the file rather
//! than only in memory.
//!
//! ## An unreadable `view` costs the viewpoint, never the document
//!
//! [`decode`] returns `None` for **any** payload it cannot interpret, and that
//! is the whole reason this module has its own `decode` rather than sharing the
//! DOC/TOPO one. Chunk criticality is a *case bit* (`crate/src/persist/chunk.rs`),
//! and the promise it makes is that a newer Aurora may add ancillary content
//! without breaking an older reader. A build that refused a file because its
//! `view` carried a projection tag from a later version would have made an
//! ancillary chunk critical in every way that matters to the person whose
//! drawing will not open.
//!
//! Two consequences worth stating, since both are easy to get backwards:
//!
//! - **The bytes are still integrity-checked.** The container verifies this
//!   chunk's CRC like any other, so "unreadable" here means *written* strangely,
//!   not damaged in transit.
//! - **Non-finite fields are unreadable too.** A `NaN` yaw is not a viewpoint;
//!   it is a view matrix full of `NaN` and a blank canvas, and falling back to
//!   the default camera is the only reading that leaves the user somewhere they
//!   can see from. [`OrbitCamera`] has no checked constructor to delegate that
//!   to — its fields are plain and public — so the check is here, and it is the
//!   weakest one that is still honest.

use super::bytes::{put_dvec3, put_f64, put_u8, Reader};
use super::error::Part;
use crate::camera::{OrbitCamera, Projection};

/// Bytes a `view` payload occupies. Fixed, because every field is.
const ENCODED_LEN: usize = 3 * 8 + 4 * 8 + 1 + 2 * 8;

/// Encode a camera pose.
pub(super) fn encode(camera: &OrbitCamera) -> Vec<u8> {
    let mut out = Vec::with_capacity(ENCODED_LEN);
    put_dvec3(&mut out, camera.target);
    put_f64(&mut out, camera.yaw);
    put_f64(&mut out, camera.pitch);
    put_f64(&mut out, camera.distance);
    put_f64(&mut out, camera.fov_y);
    put_u8(
        &mut out,
        match camera.projection {
            Projection::Perspective => 0,
            Projection::Orthographic => 1,
        },
    );
    put_f64(&mut out, camera.z_near);
    put_f64(&mut out, camera.z_far);
    out
}

/// Decode a camera pose, or `None` if this build cannot read it — see the module
/// header for why that is not a [`LoadError`](super::LoadError).
pub(super) fn decode(payload: &[u8]) -> Option<OrbitCamera> {
    if payload.len() != ENCODED_LEN {
        return None;
    }
    let mut reader = Reader::new(payload);

    let camera = OrbitCamera {
        target: reader.dvec3().ok()?,
        yaw: reader.f64().ok()?,
        pitch: reader.f64().ok()?,
        distance: reader.f64().ok()?,
        fov_y: reader.f64().ok()?,
        projection: match reader.tag(Part::Projection, 2).ok()? {
            0 => Projection::Perspective,
            _ => Projection::Orthographic,
        },
        z_near: reader.f64().ok()?,
        z_far: reader.f64().ok()?,
    };

    let finite = camera.target.is_finite()
        && [
            camera.yaw,
            camera.pitch,
            camera.distance,
            camera.fov_y,
            camera.z_near,
            camera.z_far,
        ]
        .iter()
        .all(|value| value.is_finite());

    finite.then_some(camera)
}
