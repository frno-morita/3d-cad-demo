//! Platform-independent geometry. Deliberately free of `wgpu`/`wasm-bindgen`
//! dependencies so it compiles and unit-tests on the host via `cargo test`.
//!
//! Coordinate system: **Z-up**, right-handed, following architecture/CAD
//! convention (Revit/AutoCAD/Rhino). Footprints are drawn in the XY plane and
//! extruded along +Z. One unit equals **one metre**.

pub mod draw;
pub mod objects;
pub mod overlay;
pub mod primitives;
pub mod seed;
pub mod triangulate;

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};

use self::objects::RenderPlacement;

/// A single vertex. `normal` is required for lighting; faces are flat-shaded,
/// so vertices are not shared between faces with differing normals.
///
/// 3 + 3 + 3 `f32` = 36 bytes with no padding, so `Pod` is sound.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

impl Vertex {
    pub fn new(position: Vec3, normal: Vec3, color: [f32; 3]) -> Self {
        Self {
            position: position.to_array(),
            normal: normal.to_array(),
            color,
        }
    }
}

/// An indexed triangle mesh in local space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshData {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Append a vertex, returning its index.
    pub fn push_vertex(&mut self, v: Vertex) -> u32 {
        let i = self.vertices.len() as u32;
        self.vertices.push(v);
        i
    }

    /// Append a triangle by existing vertex indices.
    pub fn push_indices(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }

    /// Append a flat-shaded quad `(a, b, c, d)` wound counter-clockwise when
    /// viewed from the side the normal points toward. Emits 4 vertices and 2
    /// triangles.
    pub fn push_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, normal: Vec3, color: [f32; 3]) {
        let base = self.vertices.len() as u32;
        for p in [a, b, c, d] {
            self.vertices.push(Vertex::new(p, normal, color));
        }
        self.push_indices(base, base + 1, base + 2);
        self.push_indices(base, base + 2, base + 3);
    }

    /// Merge `other` into `self`, offsetting its indices.
    pub fn merge(&mut self, other: &MeshData) {
        let offset = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices
            .extend(other.indices.iter().map(|i| i + offset));
    }

    /// Axis-aligned bounding box as `(min, max)`, or `None` when empty.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let first = self.vertices.first()?;
        let mut min = Vec3::from_array(first.position);
        let mut max = min;
        for v in &self.vertices[1..] {
            let p = Vec3::from_array(v.position);
            min = min.min(p);
            max = max.max(p);
        }
        Some((min, max))
    }

    /// The mesh's **face-boundary edges**, as canonical `[lo, hi]` index pairs
    /// sorted for determinism.
    ///
    /// An edge is returned when exactly one triangle uses it. That rule is what
    /// makes this usable as a wireframe rather than a triangulation dump:
    ///
    /// * A diagonal inside a face — the shared edge of the two triangles of a
    ///   `push_quad`, or any diagonal `triangulate` introduces inside a polygon
    ///   cap — is used **twice**, so it is dropped. Drawing it would put a line
    ///   across the middle of every wall and slab.
    /// * A real corner between two faces survives, because faces are flat-shaded
    ///   and so do **not** share vertices (see [`Vertex`]). The two faces meeting
    ///   at a corner each contribute their own coincident copy of it, which is
    ///   why a box yields 24 segments over 12 distinct positions.
    /// * A non-manifold edge (three or more triangles) is dropped as well. There
    ///   is no correct single answer for one, and `validate.rs` is where such a
    ///   solid should be caught, not here.
    ///
    /// The corollary is that a **welded** mesh — one sharing vertices across
    /// faces — returns nothing. The one this crate produces is [`GridMesh`]
    /// (`TOOL-147`), which is deliberately a separate type rather than a
    /// [`MeshData`], so this function never sees one: the smooth terrain's
    /// wireframe is its own perimeter producer (`TOOL-180`), not an
    /// `edges()` call. Any future smooth representation that *is* a
    /// `MeshData` needs a normal-angle threshold here rather than a pure
    /// index count; it does not need a different signature.
    ///
    /// Degenerate edges (`a == b`) are skipped: they carry no direction and
    /// would render as nothing anyway.
    pub fn edges(&self) -> Vec<[u32; 2]> {
        let mut uses: HashMap<[u32; 2], u32> = HashMap::new();
        for tri in self.indices.chunks_exact(3) {
            // Skip the whole triangle, not just its zero-length side. A sliver
            // (a, b, b) walks a-b and b-a, which would push a genuine edge's
            // count from 1 to 2 and delete it from the wireframe -- a gap in a
            // neighbouring face caused by a triangle that draws nothing.
            if tri[0] == tri[1] || tri[1] == tri[2] || tri[0] == tri[2] {
                continue;
            }
            for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                // Canonical order, so (a, b) and (b, a) are the same edge.
                let key = if a < b { [a, b] } else { [b, a] };
                *uses.entry(key).or_insert(0) += 1;
            }
        }
        let mut edges: Vec<[u32; 2]> = uses
            .into_iter()
            .filter(|&(_, count)| count == 1)
            .map(|(edge, _)| edge)
            .collect();
        // `HashMap` iteration order is randomised per process. Sorting keeps the
        // overlay vertex buffer byte-identical frame to frame and the tests
        // reproducible.
        edges.sort_unstable();
        edges
    }

    /// Signed volume via the divergence theorem. Positive for a closed mesh
    /// whose triangles are wound counter-clockwise when seen from outside, so
    /// this doubles as an orientation check in tests.
    ///
    /// **The tetrahedra are taken from a mesh-local origin, not from the render
    /// origin** (`0.8c`) — this is
    /// [`Topology::signed_volume`](crate::kernel::topo::Topology::signed_volume)'s
    /// `0.4h` fix one level down and in f32, and the argument is the same one.
    /// The sum is translation-invariant in exact arithmetic, because the offset
    /// terms telescope to zero around a closed mesh, but not in floating point:
    /// with absolute coordinates each triple product is of order `d³` for a mesh
    /// `d` from the origin while the answer is of order the mesh's own size, so
    /// the result is a difference of large near-equal terms. Subtracting a local
    /// origin first costs one subtraction per corner and changes nothing about
    /// the answer — only how much of it survives.
    ///
    /// **Invariant 3 does not already cover this, which is why the fix is needed
    /// here too.** The render origin removes the *document* offset, but it snaps
    /// to a [`RenderOrigin::GRID`](crate::kernel::tess::RenderOrigin::GRID) of
    /// 1024 m and centres on the whole scene, so a small feature at the far end
    /// of a site is still hundreds of metres out in render space — and f32 is a
    /// quarter of the mantissa `0.4h` was working in. Measured before this was
    /// changed, a 5 cm detail 952 m from the render origin came back as
    /// **-7.19e-4 m³** against a truth of 1.25e-4: five times too large and the
    /// wrong *sign*, which `crate/tests/gate.rs` reads as a mesh wound inward —
    /// `mesh.wgsl` culls back faces, so that renders as a hole in the world.
    ///
    /// It must be one origin for the **whole mesh**: translation invariance is a
    /// property of the closed sum, so a per-triangle origin would not cancel and
    /// would return a wrong answer rather than an imprecise one.
    ///
    /// The origin is the first vertex: O(1) and no second pass over the buffer,
    /// where a bounds centre needs one (**D12** — and `0.5c` now refines curved
    /// edges into this mesh, which moves a bounds centre as the chords change
    /// while any vertex of the mesh remains a point of the mesh).
    ///
    /// What is left over is the **input**, not the sum: the vertices are already
    /// f32, so a coordinate at 952 m is quantised to ~6e-5 m before this sees it
    /// and a 5 cm feature keeps ~3 digits whatever is done here. Fixing that
    /// would mean measuring the B-rep instead —
    /// [`Topology::solid_volume`](crate::kernel::topo::Topology::solid_volume) is
    /// the f64 answer and `crate/tests/gate.rs` asserts both.
    pub fn signed_volume(&self) -> f32 {
        let Some(first) = self.vertices.first() else {
            return 0.0;
        };
        let origin = Vec3::from_array(first.position);
        let mut total = 0.0;
        for tri in self.indices.chunks_exact(3) {
            let a = Vec3::from_array(self.vertices[tri[0] as usize].position) - origin;
            let b = Vec3::from_array(self.vertices[tri[1] as usize].position) - origin;
            let c = Vec3::from_array(self.vertices[tri[2] as usize].position) - origin;
            total += a.dot(b.cross(c));
        }
        total / 6.0
    }
}

/// A smooth-shaded heightfield display mesh (`TOOL-147`): one [`Vertex`] per
/// kept grid sample, plus the shape key a shared index buffer is generated
/// from.
///
/// **A sibling of [`MeshData`], not a variant of it.** [`MeshData`]'s flat
/// contract — "vertices are not shared between faces with differing normals" —
/// is what the solid meshes rely on (`signed_volume`'s orientation check, the
/// `edges()` wireframe's corner duplication), and weakening it to admit one
/// welded mesh would put every consumer of both under a conditional. This
/// struct is the second representation the brief allows: it exists beside
/// [`MeshData`], carries exactly what a strided heightfield walk emits, and
/// nothing else in the crate produces or consumes one.
///
/// The two savings against the flat path are the brief's:
///
/// * **Vertices.** A kept sample appears once, with the surface normal at
///   that sample (central differences on the grid — closed-form at interior
///   samples, one-sided at the boundary so no elevation outside the grid is
///   ever read), where the flat path emits the sample once per face meeting
///   there with a face normal. Vertices are in **render space**, like
///   everything [`kernel::tess`](crate::kernel::tess) hands the renderer.
/// * **Indices.** The triangulation of a rectangular walk is a function of
///   its shape alone — `cols` and `rows` (kept-sample counts) and `flipped`
///   (the face's orientation: a reversed heightfield face gets the same
///   triangles wound the other way) — so [`GridMesh::indices`] regenerates
///   only when the key changes, and the GPU side can hold **one index buffer
///   per shape across re-meshes** (and, later, across same-shape tiles; the
///   key is named so a z-only upload layout can carry it — **D12**, the
///   extension named in the brief and deliberately not built here).
///
/// The boundary clip's cut corners are **not** shared across cells — those
/// stay exact per-cell, as `TOOL-129` built them. Sharing clipped corners
/// across a strided cell boundary would require the two cells to agree on
/// which dropped samples the corner interpolates between, which is precisely
/// the coupling the strided walk exists to remove. So a clipped face's
/// triangles ride the flat [`MeshData`], and this struct covers the kept
/// interior samples only — the cells that arrive *whole* (see
/// [`heightfield_grid_mesh`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GridMesh {
    /// One vertex per kept sample, row-major in walk order
    /// (`jw * cols + iw`, matching the grid's own elevation order).
    pub vertices: Vec<Vertex>,
    /// Kept samples along u (grid columns), after the stride walk.
    pub cols: usize,
    /// Kept samples along v (grid rows), after the stride walk.
    pub rows: usize,
    /// `true` when the face is reversed: the triangles are wound clockwise
    /// seen from above, so the index generator must flip the winding.
    pub flipped: bool,
    /// Triangles over the vertex grid, in the mesh's own winding. `None`
    /// until [`GridMesh::indices`] has run — the mesh may be built and
    /// uploaded through a shared buffer without ever owning a copy.
    indices: Option<Vec<u32>>,
}

/// The identity of a [`GridMesh`]'s triangulation: everything
/// [`GridMesh::indices`] is a function of, and nothing it is not. Two meshes
/// with equal keys index identically, which is what the GPU's shared index
/// buffer keys on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GridShape {
    /// Kept samples along u.
    pub cols: usize,
    /// Kept samples along v.
    pub rows: usize,
    /// Whether the winding is flipped (a reversed face).
    pub flipped: bool,
}

impl GridMesh {
    /// The shape key of this mesh's triangulation — what a shared index
    /// buffer is keyed by.
    pub const fn shape(&self) -> GridShape {
        GridShape {
            cols: self.cols,
            rows: self.rows,
            flipped: self.flipped,
        }
    }

    /// The triangulation of this grid shape, generating it only when the key
    /// moved. A re-mesh at an unchanged shape — the common case when a
    /// terrain re-tessellates at a stride it has drawn before — costs the
    /// key comparison and nothing else.
    pub fn indices(&mut self) -> &[u32] {
        if self.indices.is_none() {
            self.indices = Some(generate_grid_indices(self.shape()));
        }
        self.indices.as_deref().unwrap_or(&[])
    }

    /// Take the generated triangulation, generating it first if needed.
    /// The upload path consumes it into a buffer; the mesh keeps none.
    pub fn take_indices(&mut self) -> Vec<u32> {
        if self.indices.is_none() {
            self.indices = Some(generate_grid_indices(self.shape()));
        }
        self.indices.take().unwrap_or_default()
    }

    /// Pre-computed triangulation for a shape, for the side of the upload
    /// seam that holds shared buffers: equal to what [`GridMesh::indices`]
    /// would generate for a mesh of this shape, without a mesh existing.
    pub fn shared_indices(shape: GridShape) -> Vec<u32> {
        generate_grid_indices(shape)
    }

    /// Triangle count of the generated index buffer.
    pub const fn triangle_count(&self) -> usize {
        (self.cols.saturating_sub(1)) * (self.rows.saturating_sub(1)) * 2
    }

    /// Axis-aligned bounds as `(min, max)`, or `None` when empty.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let first = self.vertices.first()?;
        let mut min = Vec3::from_array(first.position);
        let mut max = min;
        for v in &self.vertices[1..] {
            let p = Vec3::from_array(v.position);
            min = min.min(p);
            max = max.max(p);
        }
        Some((min, max))
    }
}

/// The triangulation of a `cols × rows` vertex grid: two triangles per cell,
/// the SW–NE diagonal the exact heightfield path holds, wound
/// counter-clockwise seen from above — or flipped for a reversed face.
///
/// The diagonal is the grid's own convention, bit-for-bit the whole-cell
/// emission of [`kernel::tess`](crate::kernel::tess)'s heightfield walk:
/// `(a, b, c)` and `(a, c, d)` over corners ordered SW, SE, NE, NW. A
/// flipped face emits `(a, c, b)` and `(a, d, c)` — the same two triangles,
/// the other side up — matching the walk's `sign < 0` branch.
fn generate_grid_indices(shape: GridShape) -> Vec<u32> {
    let mut indices = Vec::with_capacity(shape.triangle_count_or_zero() * 3);
    if shape.cols < 2 || shape.rows < 2 {
        return indices;
    }
    let cols = shape.cols as u32;
    for j in 0..(shape.rows as u32 - 1) {
        for i in 0..(shape.cols as u32 - 1) {
            let a = j * cols + i;
            let b = a + 1;
            let d = a + cols;
            let c = d + 1;
            if shape.flipped {
                indices.extend_from_slice(&[a, c, b, a, d, c]);
            } else {
                indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }
    }
    indices
}

impl GridShape {
    const fn triangle_count_or_zero(&self) -> usize {
        if self.cols < 2 || self.rows < 2 {
            0
        } else {
            (self.cols - 1) * (self.rows - 1) * 2
        }
    }
}

/// The display mesh of a heightfield grid **as a [`GridMesh`]** (`TOOL-147`):
/// one vertex per kept sample of `grid`'s stride walk, each with the grid's
/// smooth normal at that sample.
///
/// This is the whole-tile case of a heightfield face's display tessellation:
/// the face is the full grid, so no cell is boundary-clipped and every kept
/// sample is shared. A face whose boundary **does** cut cells keeps its
/// clipped corners exact per-cell (`TOOL-129`) on the flat [`MeshData`] path
/// — those corners are never shared across a strided cell boundary, because
/// the two cells cannot agree on which dropped samples the corner
/// interpolates between. `tess.rs` owns that split; this function is the
/// grid representation the GPU draws when the walk kept the interior whole.
///
/// `stride` is the display walk — every `stride`-th sample in each
/// direction, the far edge always kept — so a stride-1 call is the exact
/// mesh's interior. The kept-walk arithmetic duplicates
/// [`DisplayStride::kept`](crate::kernel::tess::DisplayStride) (private
/// there) rather than reaching into `tess.rs`: the walk is four lines, and
/// the purity split keeps `geometry/` free of `kernel` internals it does not
/// need. Normals are central differences on the elevation grid: the
/// closed-form average of the bilinear partials meeting at an interior
/// sample, one-sided at the boundary (a boundary sample has no neighbour on
/// one side, and reading one would invent elevation — the display mesh is
/// measured-ground-only by the same rule `DisplayStride` documents for its
/// samples). The face's sense flag is *not* applied here — the index
/// buffer's winding carries it ([`GridMesh::flipped`]) — so a reversed
/// face's vertices hold the up-side normal and its triangles wind the other
/// way, which is what the lighting model reads as the same surface from
/// below.
///
/// Positions are narrowed through `origin` exactly once (invariant 3), in
/// f64 until the [`Vertex`] is built (invariant 2). The colour is the
/// heightfield grey the flat path writes, stated beside the vertices rather
/// than imported from `tess.rs` (whose constant is private) — two paths
/// reading one literal is the drift the comment names.
pub fn heightfield_grid_mesh(
    grid: &crate::kernel::topo::Heightfield,
    stride: crate::kernel::tess::DisplayStride,
    reversed: bool,
    origin: crate::kernel::tess::RenderOrigin,
) -> GridMesh {
    let (cols, rows) = grid.dimensions();
    let (dx, dy) = grid.spacing();
    // `DisplayStride::kept`, restated: every `stride`-th index, the far edge
    // always kept so the extent is exact. Kept here because the method is
    // private to `tess.rs` and the walk is the four lines below.
    let k = stride.get();
    let kept_i = kept_walk(cols, k);
    let kept_j = kept_walk(rows, k);
    let z = grid.elevations();
    let grid_origin = grid.origin();

    let mut mesh = GridMesh {
        vertices: Vec::with_capacity(kept_i.len() * kept_j.len()),
        cols: kept_i.len(),
        rows: kept_j.len(),
        flipped: reversed,
        indices: None,
    };
    for (jw, &j) in kept_j.iter().enumerate() {
        for (iw, &i) in kept_i.iter().enumerate() {
            let model = DVec3::new(
                grid_origin.x + i as f64 * dx,
                grid_origin.y + j as f64 * dy,
                z[j * cols + i],
            );
            let normal = grid_smooth_normal(z, cols, rows, i, j, dx, dy);
            let position = origin.to_render(model).as_vec3();
            debug_assert_eq!(mesh.vertices.len(), jw * kept_i.len() + iw);
            mesh.vertices
                .push(Vertex::new(position, normal, TERRAIN_COLOR));
        }
    }
    mesh
}

/// The grey `tess.rs` writes on every heightfield vertex (`VERTEX_COLOR`
/// there, private). Restated rather than imported so `geometry/` stays free
/// of `kernel` internals; the two paths must not drift into two greys.
pub(crate) const TERRAIN_COLOR: [f32; 3] = [1.0, 1.0, 1.0];

/// The kept-sample walk of a `count`-sample dimension at stride `k`: `0, k,
/// 2k, …` and always `count − 1`, the far edge. `DisplayStride::kept`'s
/// arithmetic, restated where `geometry/` can read it.
fn kept_walk(count: usize, k: usize) -> Vec<usize> {
    debug_assert!(
        count >= 2,
        "a heightfield dimension is at least two samples"
    );
    let mut kept: Vec<usize> = (0..count).step_by(k).collect();
    if kept.last().copied() != Some(count - 1) {
        kept.push(count - 1);
    }
    kept
}

/// The smooth normal at grid sample `(i, j)`: central differences on the
/// elevation grid, one-sided at the boundary.
///
/// For a bilinear patch the exact surface normal at a corner is
/// `(-dz/dx, -dz/dy, 1)` normalised, and central differences are the
/// closed-form average of the two patches meeting there — the value the
/// analytic `uder_at`/`vder_at` partials converge to at the sample, computed
/// without a cell query. One-sided at the boundary because the grid's
/// contract is that it *is* the surface: extrapolating past it would invent
/// elevation, and the display mesh is measured-ground-only by the same rule
/// `DisplayStride` documents for its samples.
fn grid_smooth_normal(
    z: &[f64],
    cols: usize,
    rows: usize,
    i: usize,
    j: usize,
    dx: f64,
    dy: f64,
) -> Vec3 {
    let at = |i: usize, j: usize| z[j * cols + i];
    let dzdx = if i == 0 {
        (at(1, j) - at(0, j)) / dx
    } else if i == cols - 1 {
        (at(i, j) - at(i - 1, j)) / dx
    } else {
        (at(i + 1, j) - at(i - 1, j)) / (2.0 * dx)
    };
    let dzdy = if j == 0 {
        (at(i, 1) - at(i, 0)) / dy
    } else if j == rows - 1 {
        (at(i, j) - at(i, j - 1)) / dy
    } else {
        (at(i, j + 1) - at(i, j - 1)) / (2.0 * dy)
    };
    // `(-dz/dx, -dz/dy, 1)` normalised — the heightfield normal's closed form
    // (carrier.rs: `vder × uder`). It never degenerates: z is 1 before
    // normalisation.
    Vec3::new(-dzdx as f32, -dzdy as f32, 1.0).normalize_or(Vec3::Z)
}

/// A vertex of the overlay line list: render-space position plus RGBA.
///
/// Colour is per-vertex rather than per-draw so that every overlay in a frame —
/// wireframe, selection outline, gumball axes, snap marker — batches into one
/// buffer and two draw calls. A per-draw uniform would mean one draw per colour.
///
/// 3 + 4 `f32` = 28 bytes with no padding, so `Pod` is sound.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct LineVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

/// How an overlay segment interacts with the depth buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayDepth {
    /// Occluded by solids in front of it. Wireframes and selection outlines,
    /// which read as wrong when they show through a wall.
    Tested,
    /// Always drawn, whatever is in front. Gumball handles and snap markers,
    /// which are UI: a handle you cannot see is a handle you cannot grab.
    OnTop,
}

/// CPU-side accumulator for one frame of overlay lines.
///
/// Rebuilt every frame by the caller (`clear` then push) and uploaded into a
/// single persistent GPU buffer. The two depth classes are kept in separate
/// vectors so the renderer can upload them back to back and issue one draw per
/// pipeline, rather than sorting or switching pipelines per segment.
///
/// **This is an f64 -> f32 narrowing point** (invariant 2), for the same reason
/// as `ObjectData::new`: WebGPU has no f64, and these positions are headed
/// straight for a vertex buffer. Inputs are `DVec3` so callers never do overlay
/// arithmetic in f32.
///
/// # Overlay positions are in RENDER space (`0.8b`)
///
/// Render space is model space minus the document-origin offset of invariant 3
/// — [`RenderOrigin`](crate::kernel::tess::RenderOrigin) — and it is the space
/// every vertex the renderer receives is already in. The offset is subtracted
/// **exactly once**, and it happens *before* a point reaches this type:
/// [`kernel::tess`](crate::kernel::tess) subtracts it for anything derived from
/// a mesh, and a caller holding model coordinates subtracts it with
/// [`RenderOrigin::to_render`](crate::kernel::tess::RenderOrigin::to_render),
/// which is what `renderer.rs` already does for the camera eye. **Nothing here
/// subtracts it again.** [`RenderPlacement`] is the type that says so at the one
/// call that takes a transform.
///
/// This doc used to reserve the opposite — world-space in, subtracted here, "with
/// no signature change" — and `0.8b` replaced that note rather than leaving it
/// standing, because the first producer could not be written safely under both.
/// Three things chose the direction:
///
/// * `renderer.rs` draws the overlay through a uniform slot whose object
///   transform is the identity, so render space is the only space the GPU
///   accepts from here. Reversing that is a change to a file `0.8` deliberately
///   closed.
/// * Subtracting here means holding a `RenderOrigin`: either as state that can
///   fall out of step with the [`TessCache`](crate::kernel::tess::TessCache)
///   that built the frame's meshes — the exact defect
///   [`TessCache::set_origin`](crate::kernel::tess::TessCache::set_origin)
///   exists to prevent — or as a parameter on every method, which is the
///   signature change the old note promised to avoid.
/// * The meshes a producer reaches for are already render-space. Widening one
///   back to model space so this type could narrow it again is a round trip that
///   is not exact in f64, to reach the value it started from.
///
/// Precision is *why* the offset comes first rather than a cost of it: at the
/// 1e4 m model bound f32 resolves ~1 mm, and at the ~887 m the render origin
/// leaves it resolves ~0.05 mm. A doubly-subtracted overlay is not imprecise —
/// it is a whole offset away from the solid it outlines, with no error anywhere.
#[derive(Clone, Debug, Default)]
pub struct OverlayLines {
    depth_tested: Vec<LineVertex>,
    on_top: Vec<LineVertex>,
}

impl OverlayLines {
    pub fn new() -> Self {
        Self::default()
    }

    /// Drop every segment. Call once per frame before rebuilding.
    pub fn clear(&mut self) {
        self.depth_tested.clear();
        self.on_top.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.depth_tested.is_empty() && self.on_top.is_empty()
    }

    /// Total vertices across both classes; two per segment.
    pub fn vertex_count(&self) -> usize {
        self.depth_tested.len() + self.on_top.len()
    }

    pub fn depth_tested(&self) -> &[LineVertex] {
        &self.depth_tested
    }

    pub fn on_top(&self) -> &[LineVertex] {
        &self.on_top
    }

    /// Append one segment, its endpoints in **render space** (see the type's
    /// docs). A caller holding model coordinates passes them through
    /// [`RenderOrigin::to_render`](crate::kernel::tess::RenderOrigin::to_render)
    /// first.
    pub fn line(&mut self, a: DVec3, b: DVec3, color: [f32; 4], depth: OverlayDepth) {
        let bucket = match depth {
            OverlayDepth::Tested => &mut self.depth_tested,
            OverlayDepth::OnTop => &mut self.on_top,
        };
        for p in [a, b] {
            let p = p.as_vec3();
            bucket.push(LineVertex {
                position: p.to_array(),
                color,
            });
        }
    }

    /// Append `points` — render space, as everywhere here — as a connected run
    /// of segments. Fewer than two points emits nothing.
    pub fn polyline(&mut self, points: &[DVec3], color: [f32; 4], depth: OverlayDepth) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], color, depth);
        }
    }

    /// Append the face-boundary edges of `mesh` (see [`MeshData::edges`]),
    /// placed by `placement`.
    ///
    /// **[`RenderPlacement`], not a bare `DMat4`, is the whole of `0.8b`'s space
    /// decision expressed where it can be checked.** It is the same placement
    /// the object carries, so a wireframe lands on the solid it outlines to the
    /// precision of the shared narrowing — and because the type names render
    /// space, a model-space matrix cannot reach here by being the right shape.
    /// Feeding a render-space mesh through a model-space transform is precisely
    /// what this signature used to allow, and the result draws perfectly at a
    /// zero origin and one full offset away at any other.
    ///
    /// A mesh straight from [`kernel::tess`](crate::kernel::tess) already
    /// carries the offset, so its placement is [`RenderPlacement::IDENTITY`].
    pub fn wireframe(
        &mut self,
        mesh: &MeshData,
        placement: RenderPlacement,
        color: [f32; 4],
        depth: OverlayDepth,
    ) {
        let transform = placement.matrix();
        for [a, b] in mesh.edges() {
            let pa = Vec3::from_array(mesh.vertices[a as usize].position);
            let pb = Vec3::from_array(mesh.vertices[b as usize].position);
            self.line(
                transform.transform_point3(pa.as_dvec3()),
                transform.transform_point3(pb.as_dvec3()),
                color,
                depth,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::tess::{tessellate_solid, RenderOrigin};
    use crate::kernel::tol::Tolerance;
    use crate::kernel::topo::id::FeatureId;
    use crate::kernel::topo::Topology;
    use glam::{DMat4, DVec2};

    const COLOR: [f32; 3] = [0.6, 0.6, 0.6];
    const RGBA: [f32; 4] = [1.0, 0.5, 0.25, 1.0];

    /// A prism over `footprint` (XY metres, rising from `z = 0`), meshed the way
    /// the application meshes model geometry: `kernel::ops::extrude` to a B-rep,
    /// then `kernel::tess`.
    ///
    /// `0.8a` deleted the f32 `geometry::extrude` builders these fixtures used
    /// to call, and this is deliberately the *surviving producer* rather than a
    /// test-only copy of the deleted one — a copy would be the deletion in name
    /// only, and would pin a mesh layout nothing in the application produces.
    /// The two properties the tests below rely on are `tess`'s and were the old
    /// builders' too: one vertex per corner **per face**, so flat-shaded faces
    /// never share a vertex; and cap triangles indexing those shared corners, so
    /// a triangulation diagonal inside a cap is used twice and `edges()` drops
    /// it.
    fn prism_mesh(footprint: &[DVec2], height: f64) -> MeshData {
        prism_mesh_at(footprint, height, RenderOrigin::ZERO)
    }

    /// [`prism_mesh`] against an explicit render origin, for the one test that
    /// is *about* the offset. Everything else takes `RenderOrigin::ZERO`, where
    /// model space and render space coincide and the distinction cannot be
    /// measured.
    fn prism_mesh_at(footprint: &[DVec2], height: f64, origin: RenderOrigin) -> MeshData {
        let tol = Tolerance::default();
        let mut topo = Topology::new();
        let ring: Vec<DVec3> = footprint.iter().map(|p| p.extend(0.0)).collect();
        let solid = extrude(
            &mut topo,
            &Profile::polygon(&ring, &[]),
            DVec3::Z * height,
            FeatureId::new(1),
            &tol,
        )
        .expect("a closed footprint extrudes");
        tessellate_solid(&topo, solid, origin, &tol).expect("a straight-edged solid meshes")
    }

    /// Axis-aligned bounds of a run of overlay vertices, or `None` when empty.
    fn line_bounds(vertices: &[LineVertex]) -> Option<(Vec3, Vec3)> {
        let first = Vec3::from_array(vertices.first()?.position);
        Some(vertices.iter().fold((first, first), |(lo, hi), v| {
            let p = Vec3::from_array(v.position);
            (lo.min(p), hi.max(p))
        }))
    }

    /// The cuboid the deleted `primitives::box_solid` built: centred on the
    /// origin in XY, rising from `z = 0`.
    fn cuboid(width_x: f64, depth_y: f64, height_z: f64) -> MeshData {
        let (hx, hy) = (width_x * 0.5, depth_y * 0.5);
        prism_mesh(
            &[
                DVec2::new(-hx, -hy),
                DVec2::new(hx, -hy),
                DVec2::new(hx, hy),
                DVec2::new(-hx, hy),
            ],
            height_z,
        )
    }

    /// Collapse index edges to *positional* edges, so coincident copies produced
    /// by flat shading can be counted. Positions here are exact small binary
    /// fractions, so bit patterns compare cleanly.
    fn positional_edges(mesh: &MeshData) -> HashMap<[[u32; 3]; 2], u32> {
        let mut counts = HashMap::new();
        for [a, b] in mesh.edges() {
            let key = |i: u32| mesh.vertices[i as usize].position.map(f32::to_bits);
            let (ka, kb) = (key(a), key(b));
            let edge = if ka <= kb { [ka, kb] } else { [kb, ka] };
            *counts.entry(edge).or_insert(0) += 1;
        }
        counts
    }

    /// The absolute-coordinate fan `0.8c` replaced, kept as the *premise guard*
    /// of the far-from-origin test below rather than as history: a fixture that
    /// drifts toward the render origin makes both forms agree, and the test
    /// would then pass while asserting nothing — the vacuity trap
    /// `a_wireframe_coincides_with_its_mesh_under_a_moved_render_origin` names
    /// one function up. Asserting that *this* form still fails is what keeps the
    /// fixture honest.
    fn absolute_origin_signed_volume(mesh: &MeshData) -> f32 {
        let mut total = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_array(mesh.vertices[tri[0] as usize].position);
            let b = Vec3::from_array(mesh.vertices[tri[1] as usize].position);
            let c = Vec3::from_array(mesh.vertices[tri[2] as usize].position);
            total += a.dot(b.cross(c));
        }
        total / 6.0
    }

    #[test]
    fn an_empty_mesh_has_no_edges() {
        assert!(MeshData::new().edges().is_empty());
    }

    #[test]
    fn a_lone_triangle_yields_its_three_sides() {
        let mut mesh = MeshData::new();
        for p in [Vec3::ZERO, Vec3::X, Vec3::Y] {
            mesh.push_vertex(Vertex::new(p, Vec3::Z, COLOR));
        }
        mesh.push_indices(0, 1, 2);
        assert_eq!(mesh.edges(), vec![[0, 1], [0, 2], [1, 2]]);
    }

    #[test]
    fn the_diagonal_of_a_quad_is_not_an_edge() {
        // The whole point of the count == 1 rule: a `push_quad` is two triangles
        // sharing the 0-2 diagonal, and a wireframe must show the 4 sides only.
        let mut mesh = MeshData::new();
        mesh.push_quad(
            Vec3::ZERO,
            Vec3::X,
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::Y,
            Vec3::Z,
            COLOR,
        );
        assert_eq!(mesh.edges(), vec![[0, 1], [0, 3], [1, 2], [2, 3]]);
    }

    #[test]
    fn edges_are_canonical_sorted_and_unique() {
        let mesh = cuboid(2.0, 3.0, 4.0);
        let edges = mesh.edges();
        assert!(edges.iter().all(|[a, b]| a < b), "not canonical: {edges:?}");
        assert!(edges.windows(2).all(|w| w[0] < w[1]), "not sorted/unique");
    }

    #[test]
    fn a_box_wireframe_is_the_twelve_edges_of_a_cuboid() {
        // Faces are flat-shaded and so own their vertices: each of the 12 real
        // corners is contributed once by each of the two faces meeting there.
        let mesh = cuboid(2.0, 3.0, 4.0);
        let counts = positional_edges(&mesh);
        assert_eq!(counts.len(), 12, "a cuboid has 12 edges");
        assert!(counts.values().all(|&c| c == 2), "{counts:?}");
        assert_eq!(mesh.edges().len(), 24);
    }

    #[test]
    fn an_l_shaped_extrusion_shows_no_triangulation_diagonals() {
        // An L needs interior diagonals to triangulate its caps. A correct
        // wireframe has exactly 3n edges for an n-gon prism: n top, n bottom,
        // n vertical -- no more, whatever the triangulator chose.
        let l = [
            DVec2::new(0.0, 0.0),
            DVec2::new(3.0, 0.0),
            DVec2::new(3.0, 1.0),
            DVec2::new(1.0, 1.0),
            DVec2::new(1.0, 3.0),
            DVec2::new(0.0, 3.0),
        ];
        let mesh = prism_mesh(&l, 2.5);
        let counts = positional_edges(&mesh);
        assert_eq!(counts.len(), 18, "6-gon prism: 6 + 6 + 6");
        assert!(counts.values().all(|&c| c == 2), "{counts:?}");
    }

    #[test]
    fn a_non_manifold_edge_is_dropped_rather_than_guessed() {
        // Three triangles on one edge: there is no single right answer, and
        // emitting it once would silently normalise a broken solid.
        let mut mesh = MeshData::new();
        for p in [
            Vec3::ZERO,
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::new(1.0, 1.0, 1.0),
        ] {
            mesh.push_vertex(Vertex::new(p, Vec3::Z, COLOR));
        }
        mesh.push_indices(0, 1, 2);
        mesh.push_indices(0, 1, 3);
        mesh.push_indices(0, 1, 4);
        assert!(!mesh.edges().contains(&[0, 1]));
    }

    #[test]
    fn a_degenerate_triangle_cannot_delete_a_neighbours_edge() {
        // A sliver (0, 1, 1) traverses 0-1 twice. Counting it would take the
        // quad's 0-1 side from 1 use to 3 and, either way, out of the
        // wireframe: a gap in a good face caused by a triangle that draws
        // nothing. The whole degenerate triangle is skipped instead.
        let mut mesh = MeshData::new();
        mesh.push_quad(
            Vec3::ZERO,
            Vec3::X,
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::Y,
            Vec3::Z,
            COLOR,
        );
        let clean = mesh.edges();
        mesh.push_indices(0, 1, 1);
        assert_eq!(mesh.edges(), clean);
    }

    #[test]
    fn signed_volume_keeps_the_sign_and_size_of_a_small_feature_far_from_the_render_origin() {
        // `0.8c`. Three things let this fixture see the defect at all, and each
        // is one of `0.4h`/`0.4i`'s measured traps:
        //
        // * **The origin is derived the way the application derives it**, from a
        //   site's bounds — so what is measured here is what invariant 3 leaves
        //   behind, not a case where nobody applied it. `RenderOrigin` snaps to a
        //   1024 m grid and centres the *whole* site, so a detail at one corner
        //   of a 1.5 x 2.5 km site still sits ~950 m out in render space.
        // * **The feature is small next to that distance** (trap 2): 5 cm at
        //   952 m. A metre-scale body out there still measures to ~1e-5
        //   relative even about the world origin, which is why this went unseen.
        // * **The coordinates are deliberately not round** (trap 1): an exactly
        //   representable base can leave the broken form exact by luck.
        const SIZE: f64 = 0.05;
        let origin = RenderOrigin::for_bounds(
            DVec3::new(12000.0, 8000.0, 0.0),
            DVec3::new(13500.0, 10500.0, 12.0),
        )
        .expect("finite site bounds");
        assert_eq!(
            origin.offset(),
            DVec3::new(12288.0, 9216.0, 0.0),
            "the render coordinates below are stated against this snap"
        );

        let (x, y) = (12288.0 + 702.7714, 9216.0 + 642.1213);
        let footprint = [
            DVec2::new(x, y),
            DVec2::new(x + SIZE, y),
            DVec2::new(x + SIZE, y + SIZE),
            DVec2::new(x, y + SIZE),
        ];
        let mesh = prism_mesh_at(&footprint, SIZE, origin);

        // The fixture is what it claims to be, in render space.
        let (lo, hi) = mesh.bounds().expect("the cube has bounds");
        assert!(
            lo.length() > 500.0,
            "{lo:?} is not far from the render origin, so this test is vacuous"
        );
        assert!(
            (hi - lo).max_element() < 0.1,
            "the feature is not small next to that distance: {:?}",
            hi - lo
        );

        // 5 cm cubed. Within 1%, not exactly: the vertices reach here already
        // narrowed to f32, where one ulp at 952 m is ~6e-5 m, so a 5 cm edge is
        // quantised to ~3 digits before this function sees it. The measured
        // residual is 7e-4 relative and it is the *input*, not the sum.
        let truth = 1.25e-4_f32;
        let measured = mesh.signed_volume();
        assert!(
            measured > 0.0,
            "an outward-wound mesh measured {measured} m3: `gate.rs` reads this sign, \
             and `mesh.wgsl` culls back faces, so a negative one is a hole in the world"
        );
        assert!(
            (measured - truth).abs() <= truth * 0.01,
            "measured {measured} m3 against {truth}"
        );

        // The premise, so the fixture cannot rot into agreement: the world-origin
        // fan this replaced fails one or both of the assertions above. Measured
        // 2026-08-08 it fails both, at **-7.19e-4 m3** — five times the size and
        // the wrong sign.
        let absolute = absolute_origin_signed_volume(&mesh);
        assert!(
            absolute <= 0.0 || (absolute - truth).abs() > truth * 0.01,
            "the world-origin fan measured {absolute} m3, near enough {truth} that \
             this fixture no longer distinguishes the two forms"
        );

        // And the property that makes the subtraction legal, asserted rather than
        // argued: the same cube at a zero origin — where render space is metres
        // from (0, 0, 0) — measures the same. That is the translation invariance
        // the closed sum has in exact arithmetic and the absolute form loses.
        let near = prism_mesh(
            &[
                DVec2::ZERO,
                DVec2::new(SIZE, 0.0),
                DVec2::splat(SIZE),
                DVec2::new(0.0, SIZE),
            ],
            SIZE,
        );
        assert!(
            (near.signed_volume() - measured).abs() <= truth * 0.01,
            "the same cube measured {} at the origin and {measured} at 952 m",
            near.signed_volume()
        );
    }

    #[test]
    fn an_empty_mesh_has_no_volume_rather_than_a_panic() {
        // The local origin is read from the first vertex, so the empty case is
        // now a `None` to answer rather than a loop that never runs.
        assert_eq!(MeshData::new().signed_volume(), 0.0);
    }

    #[test]
    fn the_line_vertex_matches_its_wgsl_layout() {
        // vec3 position + vec4 colour, tightly packed: the vertex buffer layout
        // in renderer.rs hardcodes offsets 0 and 12 against this.
        assert_eq!(std::mem::size_of::<LineVertex>(), 28);
        assert_eq!(std::mem::align_of::<LineVertex>(), 4);
    }

    #[test]
    fn a_segment_lands_in_the_bucket_its_depth_class_names() {
        let mut lines = OverlayLines::new();
        assert!(lines.is_empty());
        lines.line(DVec3::ZERO, DVec3::X, RGBA, OverlayDepth::Tested);
        lines.line(DVec3::ZERO, DVec3::Y, RGBA, OverlayDepth::OnTop);
        assert_eq!(lines.depth_tested().len(), 2);
        assert_eq!(lines.on_top().len(), 2);
        assert_eq!(lines.vertex_count(), 4);
        lines.clear();
        assert!(lines.is_empty());
    }

    #[test]
    fn a_polyline_of_n_points_is_n_minus_one_segments() {
        let mut lines = OverlayLines::new();
        lines.polyline(&[DVec3::ZERO], RGBA, OverlayDepth::Tested);
        assert_eq!(lines.vertex_count(), 0, "one point is not a segment");
        lines.polyline(
            &[DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z],
            RGBA,
            OverlayDepth::Tested,
        );
        assert_eq!(lines.vertex_count(), 6);
    }

    #[test]
    fn a_wireframe_places_every_edge_through_the_object_transform() {
        let mesh = cuboid(2.0, 2.0, 2.0);
        let offset = DVec3::new(10.0, -4.0, 1.0);
        let mut lines = OverlayLines::new();
        lines.wireframe(
            &mesh,
            // A model-space placement at a zero origin, which is what
            // `from_model` reduces to there — the mesh is `RenderOrigin::ZERO`'s,
            // so the two spaces coincide and this stays a pure transform test.
            RenderPlacement::from_model(RenderOrigin::ZERO, DMat4::from_translation(offset)),
            RGBA,
            OverlayDepth::Tested,
        );

        assert_eq!(lines.depth_tested().len(), mesh.edges().len() * 2);

        // The wireframe must bound the same box the solid does, shifted.
        let (lo, hi) = mesh.bounds().expect("box has bounds");
        for v in lines.depth_tested() {
            let p = DVec3::from_array(v.position.map(f64::from)) - offset;
            assert!(
                p.cmpge(lo.as_dvec3() - DVec3::splat(1e-5)).all()
                    && p.cmple(hi.as_dvec3() + DVec3::splat(1e-5)).all(),
                "{p} escaped the mesh bounds"
            );
            assert_eq!(v.color, RGBA);
        }
    }

    #[test]
    fn a_wireframe_coincides_with_its_mesh_under_a_moved_render_origin() {
        // `0.8b`'s invariant: the render origin is subtracted exactly once on the
        // path from a solid to a line vertex. At `RenderOrigin::ZERO` a wireframe
        // that subtracts twice, once, or never all land in the same place, so a
        // fixture at the origin would assert nothing — the vacuity trap `TOOL-2`
        // and `TOOL-18` both hit. This one sits ~15 km out and derives the origin
        // the application would derive for it.
        let footprint = [
            DVec2::new(12345.6789, -9876.54321),
            DVec2::new(12355.6789, -9876.54321),
            DVec2::new(12355.6789, -9866.54321),
            DVec2::new(12345.6789, -9866.54321),
        ];
        let model_lo = DVec3::new(12345.6789, -9876.54321, 0.0);
        let model_hi = DVec3::new(12355.6789, -9866.54321, 3.0);
        let origin = RenderOrigin::for_bounds(model_lo, model_hi).expect("finite bounds");
        assert!(
            origin.offset().length() > 1.0e3,
            "the fixture must actually move the origin, or this test is vacuous"
        );

        let mesh = prism_mesh_at(&footprint, 3.0, origin);
        let mut lines = OverlayLines::new();
        lines.wireframe(&mesh, RenderPlacement::IDENTITY, RGBA, OverlayDepth::Tested);

        let (mesh_lo, mesh_hi) = mesh.bounds().expect("the prism has bounds");
        let (lo, hi) = line_bounds(lines.depth_tested()).expect("the wireframe has bounds");
        // Exactly, not within a tolerance: an identity placement carries an f32
        // mesh position out to f64 and back unchanged, so "the wireframe outlines
        // the solid" is equality here and any drift is a real second operation.
        assert_eq!((lo, hi), (mesh_lo, mesh_hi), "the wireframe left its mesh");

        // ...and the space they share is *render* space. Widening back through
        // the origin lands on the model box, which is what rules out the other
        // failure: an overlay that never had the offset subtracted would sit at
        // the model coordinates already, and one that had it subtracted twice
        // would sit ~15 km the other side of the render origin.
        for (line, model) in [(lo, model_lo), (hi, model_hi)] {
            let widened = origin.to_model(line.as_dvec3());
            assert!(
                (widened - model).length() < 1.0e-3,
                "{widened} is not {model} widened back through the origin"
            );
        }
    }

    // -- TOOL-147: the smooth-shaded heightfield grid mesh -------------------

    use crate::kernel::tess::DisplayStride;
    use crate::kernel::topo::Heightfield;

    /// A grid whose elevations are a plane `z = x + 2y`: every interior
    /// sample's central-difference normal is the plane's normal exactly.
    fn sloped_grid(cols: usize, rows: usize) -> Heightfield {
        let (dx, dy) = (2.0, 3.0);
        let z: Vec<f64> = (0..rows)
            .flat_map(|j| {
                (0..cols).map(move |i| {
                    let (x, y) = (i as f64 * dx, j as f64 * dy);
                    x + 2.0 * y
                })
            })
            .collect();
        Heightfield::new(DVec3::ZERO, dx, dy, cols, rows, z).expect("a sloped grid")
    }

    #[test]
    fn a_grid_mesh_has_one_vertex_per_kept_sample() {
        let grid = sloped_grid(5, 4);
        // Stride 1 keeps everything: 5 x 4 samples, 3 x 2 x 4 x 3 cells.
        let mesh = heightfield_grid_mesh(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
        assert_eq!(mesh.vertices.len(), 20, "one vertex per kept sample");
        assert_eq!(mesh.cols, 5);
        assert_eq!(mesh.rows, 4);
        assert_eq!(mesh.triangle_count(), (5 - 1) * (4 - 1) * 2);

        // Stride 2 keeps indices 0, 2, 4 in x (3 kept) and 0, 2, 3 in y
        // (the far edge appended), so 3 x 3 vertices over 2 x 2 cells.
        let grid = sloped_grid(5, 4);
        let mesh = heightfield_grid_mesh(
            &grid,
            DisplayStride::new(2).expect("non-zero"),
            false,
            RenderOrigin::ZERO,
        );
        assert_eq!(mesh.vertices.len(), 9, "3 kept cols x 3 kept rows");
        assert_eq!(mesh.triangle_count(), 8);
    }

    #[test]
    fn a_grid_mesh_vertex_is_the_grid_sample_narrowed_once() {
        let grid = sloped_grid(3, 3);
        let mesh = heightfield_grid_mesh(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
        // Walk order is row-major: (i, j) = (1, 1) is vertex 1 * 3 + 1 = 4,
        // at model (2, 3, 2 + 2*3) = (2, 3, 8).
        let v = mesh.vertices[4];
        assert_eq!(v.position, [2.0, 3.0, 8.0]);
    }

    #[test]
    fn interior_normals_match_central_differences() {
        // A plane: the central difference at any interior sample is the
        // plane's gradient, so the normal is the closed-form plane normal.
        let grid = sloped_grid(4, 4);
        let mesh = heightfield_grid_mesh(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
        // dz/dx = 1, dz/dy = 2 -> normal = (-1, -2, 1)/sqrt(6).
        let expected = Vec3::new(-1.0, -2.0, 1.0).normalize();
        // Interior samples (i in 1..3, j in 1..3) -> walk positions.
        for j in 1..3usize {
            for i in 1..3usize {
                let n = Vec3::from_array(mesh.vertices[j * 4 + i].normal);
                assert!(
                    (n - expected).length() < 1e-6,
                    "normal at ({i}, {j}) is {n}, expected {expected}"
                );
            }
        }
    }

    #[test]
    fn a_boundary_normal_is_one_sided_not_wrapped() {
        // z = x^2: at the left boundary (i = 0) the one-sided difference is
        // (z(1) - z(0)) / dx; a central difference would need z(-1).
        let (dx, dy) = (1.0, 1.0);
        let z: Vec<f64> = (0..3)
            .flat_map(|_j| (0..3usize).map(move |i| (i as f64 * dx).powi(2)))
            .collect();
        let grid = Heightfield::new(DVec3::ZERO, dx, dy, 3, 3, z).expect("a parabolic grid");
        let mesh = heightfield_grid_mesh(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
        // Left-edge sample (0, 1): one-sided dz/dx = (1 - 0) / 1 = 1, dz/dy = 0.
        let n = Vec3::from_array(mesh.vertices[3].normal);
        let expected = Vec3::new(-1.0, 0.0, 1.0).normalize();
        assert!(
            (n - expected).length() < 1e-6,
            "boundary normal {n} is not the one-sided {expected}"
        );
    }

    #[test]
    fn the_index_buffer_is_regenerated_only_when_the_shape_key_changes() {
        let grid = sloped_grid(4, 3);
        let mut mesh =
            heightfield_grid_mesh(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
        // First call generates.
        let first: *const u32 = mesh.indices().as_ptr();
        let len = mesh.indices().len();
        assert_eq!(len, mesh.triangle_count() * 3);
        // Same shape: no regeneration — the borrow is the same buffer.
        let second: *const u32 = mesh.indices().as_ptr();
        assert_eq!(first, second, "an unchanged shape must not regenerate");

        // A different shape under the same mesh rebuilds. Mutate the key by
        // re-walking at a wider stride.
        let mut coarser = heightfield_grid_mesh(
            &sloped_grid(4, 3),
            DisplayStride::new(3).expect("non-zero"),
            false,
            RenderOrigin::ZERO,
        );
        let third = coarser.indices().as_ptr();
        assert_ne!(first, third, "a new shape generates its own buffer");
        assert_eq!(coarser.indices().len(), coarser.triangle_count() * 3);
    }

    #[test]
    fn winding_flips_for_a_reversed_face() {
        let grid = sloped_grid(3, 3);
        let mut forward =
            heightfield_grid_mesh(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
        let mut reversed =
            heightfield_grid_mesh(&grid, DisplayStride::EXACT, true, RenderOrigin::ZERO);
        let f: Vec<u32> = forward.indices().to_vec();
        let r: Vec<u32> = reversed.indices().to_vec();
        assert_eq!(f.len(), r.len());
        // Each forward triangle (a, b, c) is the reversed (a, c, b): same
        // triangle, other side up.
        for (ft, rt) in f.chunks_exact(3).zip(r.chunks_exact(3)) {
            assert_eq!(ft[0], rt[0]);
            assert_eq!(ft[1], rt[2]);
            assert_eq!(ft[2], rt[1]);
        }
    }

    #[test]
    fn the_generated_indices_match_the_flat_paths_whole_cell_emission() {
        // The contract with `tess.rs`: a whole cell emits (a, b, c) and
        // (a, c, d) over corners SW, SE, NE, NW — the grid's own diagonal.
        let mut mesh = GridMesh {
            vertices: Vec::new(),
            cols: 2,
            rows: 2,
            flipped: false,
            indices: None,
        };
        assert_eq!(mesh.indices(), &[0, 1, 3, 0, 3, 2]);
        let mut flipped = GridMesh {
            vertices: Vec::new(),
            cols: 2,
            rows: 2,
            flipped: true,
            indices: None,
        };
        assert_eq!(flipped.indices(), &[0, 3, 1, 0, 2, 3]);
    }

    #[test]
    fn a_grid_mesh_bounds_covers_its_vertices() {
        let grid = sloped_grid(3, 3);
        let mesh = heightfield_grid_mesh(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
        let (lo, hi) = mesh.bounds().expect("a grid has bounds");
        assert_eq!(lo, Vec3::ZERO);
        assert_eq!(hi, Vec3::new(4.0, 6.0, 16.0));
    }

    #[test]
    fn overlay_positions_stay_finite_at_the_model_bound() {
        // Same narrowing risk as `ObjectData::new`: an inf reaching the vertex
        // buffer blanks the overlay with no error anywhere.
        let mut lines = OverlayLines::new();
        let far = DVec3::splat(1.0e4);
        lines.line(-far, far, RGBA, OverlayDepth::OnTop);
        assert!(lines
            .on_top()
            .iter()
            .all(|v| v.position.iter().all(|c| c.is_finite())));
    }
}
