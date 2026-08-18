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

use std::collections::{HashMap, HashSet};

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
/// the coupling the strided walk exists to remove. So a clipped corner rides
/// the [`boundary`](GridMesh::boundary) appendix (`TOOL-231`): appended to
/// this same vertex buffer after the kept samples, indexed by
/// [`boundary_indices`](GridMesh::boundary_indices) against it, with the
/// grid's central-difference smooth normal at each corner — never welded,
/// never slotted. A face no boundary crosses has an empty appendix, which
/// costs the two empty `Vec`s and nothing else.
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
    /// The boundary-clipped cells' cut corners (`TOOL-231`), one copy per
    /// cell piece exactly as the flat path's fan emits them — appended after
    /// the kept samples, so boundary vertex `b` is buffer vertex
    /// `cols * rows + b`. Each carries the grid's central-difference normal
    /// evaluated at the corner, so a clipped edge shades continuously with
    /// the smooth interior rather than reading flat against it. Empty when
    /// the face's loop cuts no cell (the whole-tile case `heightfield_grid_mesh`
    /// covers before `TOOL-231`).
    pub boundary: Vec<Vertex>,
    /// Triangles over the vertex grid, in the mesh's own winding. `None`
    /// until [`GridMesh::indices`] has run — the mesh may be built and
    /// uploaded through a shared buffer without ever owning a copy.
    indices: Option<Vec<u32>>,
    /// The appendix's own triangulation (the piece fans), indexing
    /// **buffer** vertices — a corner naming kept sample `(iw, jw)` records
    /// `jw * cols + iw`, a cut corner records `cols * rows + b`. Explicit
    /// rather than shape-generated: the clip is data, not a function of the
    /// walk, so no shared key can regenerate it — which is why it lives
    /// beside the lazy `indices` rather than inside it.
    boundary_indices: Vec<u32>,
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

    /// The appendix's triangulation, indexing buffer vertices — see the
    /// field. Empty when [`GridMesh::boundary`] is, so a whole-tile upload
    /// pays one empty-slice borrow and the draw submits nothing extra.
    pub fn boundary_indices(&self) -> &[u32] {
        &self.boundary_indices
    }

    /// Triangle count of the boundary appendix.
    pub const fn boundary_triangle_count(&self) -> usize {
        self.boundary_indices.len() / 3
    }

    /// Axis-aligned bounds as `(min, max)`, or `None` when empty. Covers the
    /// appendix too: a clipped corner can sit metres outside the kept walk's
    /// extent when the stride drops the samples the loop crosses, and a
    /// bounds that misses it culls the mesh with the edge on screen.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let first = self.vertices.first().or(self.boundary.first())?;
        let mut min = Vec3::from_array(first.position);
        let mut max = min;
        for v in self.vertices[1..].iter().chain(&self.boundary) {
            let p = Vec3::from_array(v.position);
            min = min.min(p);
            max = max.max(p);
        }
        Some((min, max))
    }
}

/// The wireframe of a strided heightfield walk, as canonical `[lo, hi]`
/// index pairs sorted for determinism — [`MeshData::edges`]' contract,
/// without its HashMap (`TOOL-180`).
///
/// A `MeshData` built by `kernel::tess`'s heightfield path shares every kept
/// grid sample between the cells meeting at it (the slot table), so the top
/// face's only singly-used edges are:
///
/// * the walk's **outer perimeter** — `2·(cols + rows) − 4` segments over the
///   kept samples; and
/// * **boundary-cut** edges, where the face's loop clips a cell out of its
///   piece fan — present only on a face whose boundary cuts the grid.
///
/// Both halves need to know which mesh index holds which walk sample, and the
/// mesh does not store it: the slot table fills lazily in cell-emission
/// order (measured at 65²: `(0,0), (1,0), (1,1), (0,1), (2,0), (2,1), …`),
/// so walk position `jw·cols + iw` is **not** the vertex's index. The mapping
/// is recovered from the vertex **positions** instead — O(V) once, into flat
/// `Vec`s: the cost this row exists to bound is `edges()`'s HashMap at
/// ~50 B/key over 3T keys, not one pass over the output's own size. A kept
/// sample's render `(x, y)` is `origin + (i·dx, j·dy)` exactly in f32 (the
/// products are small integers times a spacing the f32 represents closely,
/// and the addition is one rounding of the true value — the same narrowing
/// the whole display path performs), so the inverse `(position − origin) /
/// spacing`, rounded, names the sample's grid index, and the walk shape the
/// caller passes identifies it outright: the caller is `Frame::outline`,
/// whose pair is derived from the same grid and stride the mesh was built
/// from. A vertex whose inverse lands off-grid, off the kept walk, or on a
/// sample already claimed is a boundary-cut corner the piece fan emitted
/// per-cell — the histogram half reads those.
///
/// The perimeter is then the four outer runs of the walk over the decoded
/// map, and the boundary-cut half is the count==1 rule read off a per-**point**
/// histogram over the top face's triangles — one `Vec<u32>`, never a map
/// over edge keys. A cut edge's endpoint signature is exact: an interior
/// sample is used by the cells around it (count > 1), a perimeter sample by
/// its two cell runs (count 2), a fan-unique cut corner has count 1, and a
/// doubled point marks the fan's closing side, which repeats the first side
/// and must not emit twice. Walls and base never enter: the top face's
/// indices are the mesh's prefix (`tess.rs` appends faces in shell order and
/// the heightfield carrier is the shell's first face — the same fact
/// `top_xy` in `tess.rs`'s own tests relies on), so a triangle naming an
/// index at or past the decoded top-vertex count is not this producer's
/// face.
///
/// Indices above `u32::MAX` cannot occur: the mesh the walk indexes already
/// passed `TOOL-179`'s vertex-width guard.
pub fn heightfield_wireframe_edges(
    mesh: &MeshData,
    grid: &crate::kernel::topo::Heightfield,
    stride: crate::kernel::tess::DisplayStride,
) -> Vec<[u32; 2]> {
    let (cols, rows) = grid.dimensions();
    let (dx, dy) = grid.spacing();
    let k = stride.get();
    // The walk's kept counts — `DisplayStride::kept`'s length, restated
    // (private there; the arithmetic is two lines and `draw.rs` holds the
    // same restatement for the stride pair it passes here).
    let kept_cols = (cols - 1) / k + 1 + usize::from((cols - 1) % k != 0);
    let kept_rows = (rows - 1) / k + 1 + usize::from((rows - 1) % k != 0);
    let top_len = kept_cols.saturating_mul(kept_rows);
    if kept_cols < 2 || kept_rows < 2 || mesh.vertices.is_empty() {
        return Vec::new();
    }

    // The top face's triangles, identified structurally: the mesh is
    // flat-shaded, so no vertex index is shared across faces — the top's
    // triangles are exactly the connected component of triangle 0 under
    // shared-index adjacency, and a wall's triangle (its own vertex
    // copies, same positions) never joins it. `tess.rs` appends faces in
    // shell order with the heightfield carrier first, so triangle 0 is the
    // top's; union-find is over the buffer once, O(T · α).
    let tri_count = mesh.triangle_count();
    let mut parent: Vec<u32> = (0..tri_count as u32).collect();
    fn find(parent: &mut [u32], mut x: u32) -> u32 {
        while parent[x as usize] != x {
            parent[x as usize] = parent[parent[x as usize] as usize];
            x = parent[x as usize];
        }
        x
    }
    let mut owner: HashMap<u32, u32> = HashMap::new(); // vertex index → first triangle
    for (t, tri) in mesh.indices.chunks_exact(3).enumerate() {
        for &i in tri {
            if let Some(&other) = owner.get(&i) {
                let (ra, rb) = (find(&mut parent, other), find(&mut parent, t as u32));
                if ra != rb {
                    parent[rb as usize] = ra;
                }
            } else {
                owner.insert(i, t as u32);
            }
        }
    }
    let top_root = find(&mut parent, 0);
    let mut top_tris: Vec<[u32; 3]> = Vec::new();
    for (t, tri) in mesh.indices.chunks_exact(3).enumerate() {
        if find(&mut parent, t as u32) == top_root {
            top_tris.push([tri[0], tri[1], tri[2]]);
        }
    }

    // The decode is *relative*, so the unknown render offset cancels:
    // `(p − p₀) / spacing` is the source-grid index delta from vertex 0,
    // the render origin and grid origin both dropping out of the
    // difference. The one rounding the display path applied
    // (`origin.to_render` of the f64 model point) moves a kept sample by
    // far less than half a cell at any site scale f32 reaches, so
    // `.round()` recovers the integer delta. Vertex 0 itself need not be a
    // kept sample — a boundary clip can remove the first cells, leaving a
    // cut corner at the head of the buffer — so the *shift* `(i₀, j₀)`
    // from vertex 0's frame to the grid's is solved separately, and the
    // elevations pin it: a true kept sample's z is the grid's elevation at
    // its index (the f32 narrowing of the f64 value, bit-exact), and the
    // right shift is the one where the most of the top's vertices
    // z-validate. The candidate range is small by construction: the
    // decoded span leaves at most `cols − span` shifts to try, and full
    // coverage leaves none.
    let kc = kept_cols as u32;
    let mut slot = vec![u32::MAX; top_len]; // walk position → mesh index
    let mut decode = vec![u32::MAX; mesh.vertices.len()]; // mesh index → walk position
    let first = Vec3::from_array(mesh.vertices[0].position);
    // The anchor must be a genuine *sample* vertex: vertex 0 can be a cut
    // corner (a clip removing the first cells leaves one at the head of the
    // buffer), and deltas taken from a non-sample are half-off the lattice
    // everywhere. The lattice is recoverable from the top's own vertices:
    // a kept sample's `(p − p₀)/spacing` is an integer whatever p₀ is, so
    // the sample vertices share one fractional part per axis (the anchor's
    // own fraction), and they are the majority — the cut corners scatter.
    // The dominant fraction at 1/64 resolution names the lattice; the
    // first vertex in that bucket anchors.
    let mut exact: Vec<(f64, f64)> = vec![(0.0, 0.0); mesh.vertices.len()];
    let mut frac_votes = [0u32; 64];
    for &[t0, t1, t2] in &top_tris {
        for &n in &[t0, t1, t2] {
            let p = Vec3::from_array(mesh.vertices[n as usize].position);
            let ex = (f64::from(p.x) - f64::from(first.x)) / dx;
            let ey = (f64::from(p.y) - f64::from(first.y)) / dy;
            exact[n as usize] = (ex, ey);
            frac_votes[((ex - ex.floor()) * 64.0) as usize % 64] += 1;
        }
    }
    let bucket = frac_votes
        .iter()
        .enumerate()
        .max_by_key(|&(_, &v)| v)
        .map(|(b, _)| b)
        .unwrap_or(0);
    let anchor = top_tris
        .iter()
        .flat_map(|&[t0, t1, t2]| [t0, t1, t2])
        .find(|&n| {
            let (ex, _) = exact[n as usize];
            let f = (ex - ex.floor()) * 64.0;
            f >= bucket as f64 && f < bucket as f64 + 1.0
        })
        .unwrap_or(0);
    let (ax, ay) = {
        let p = Vec3::from_array(mesh.vertices[anchor as usize].position);
        (f64::from(p.x), f64::from(p.y))
    };
    let mut delta: Vec<(i64, i64)> = vec![(0, 0); mesh.vertices.len()];
    for (n, v) in mesh.vertices.iter().enumerate() {
        let p = Vec3::from_array(v.position);
        delta[n] = (
            ((f64::from(p.x) - ax) / dx).round() as i64,
            ((f64::from(p.y) - ay) / dy).round() as i64,
        );
    }
    let elevations = grid.elevations();
    let (mut min_di, mut min_dj) = (i64::MAX, i64::MAX);
    let (mut max_di, mut max_dj) = (i64::MIN, i64::MIN);
    for &[t0, t1, t2] in &top_tris {
        for &i in &[t0, t1, t2] {
            let (di, dj) = delta[i as usize];
            min_di = min_di.min(di);
            max_di = max_di.max(di);
            min_dj = min_dj.min(dj);
            max_dj = max_dj.max(dj);
        }
    }
    // Every candidate shift keeping the top's decoded span in-grid. A
    // shift is scored by how many of the top's vertices land on a walk
    // sample whose elevation matches their z — a cut corner never
    // validates (its z is bilinear between samples; coincidence is
    // possible but loses the majority vote), and the correct shift
    // validates every kept sample the face holds. Ties go to the
    // lexicographically smallest shift — deterministic, and harmless: a
    // tie means the mesh holds too few samples to tell, which is the
    // empty-perimeter case anyway.
    let mut best: Option<(usize, i64, i64)> = None; // (score, i0, j0)
    let lo_i = -min_di;
    let hi_i = cols as i64 - 1 - max_di;
    let lo_j = -min_dj;
    let hi_j = rows as i64 - 1 - max_dj;
    if lo_i <= hi_i && lo_j <= hi_j {
        for i0 in lo_i..=hi_i {
            for j0 in lo_j..=hi_j {
                let mut score = 0usize;
                for &[t0, t1, t2] in &top_tris {
                    for &n in &[t0, t1, t2] {
                        let (di, dj) = delta[n as usize];
                        let (i, j) = (di + i0, dj + j0);
                        if i < 0 || j < 0 || i >= cols as i64 || j >= rows as i64 {
                            continue;
                        }
                        let (i, j) = (i as usize, j as usize);
                        if i % k != 0 || j % k != 0 {
                            continue;
                        }
                        if mesh.vertices[n as usize].position[2] == elevations[j * cols + i] as f32
                        {
                            score += 1;
                        }
                    }
                }
                let better = match best {
                    None => true,
                    Some((s, bi, bj)) => score > s || (score == s && (i0, j0) < (bi, bj)),
                };
                if better {
                    best = Some((score, i0, j0));
                }
            }
        }
    }
    let (i0, j0) = match best {
        Some((_, i0, j0)) => (i0, j0),
        None => (0, 0),
    };
    if best.is_some() {
        for &[t0, t1, t2] in &top_tris {
            for &n in &[t0, t1, t2] {
                let (di, dj) = delta[n as usize];
                let (i, j) = (di + i0, dj + j0);
                if i < 0 || j < 0 || i >= cols as i64 || j >= rows as i64 {
                    continue;
                }
                let (i, j) = (i as usize, j as usize);
                if i % k != 0 || j % k != 0 {
                    continue;
                }
                // A kept sample must also be *on* the surface: the z check
                // is what keeps a coincident impostor — same (x, y), wrong
                // elevation — from taking the sample's slot.
                if mesh.vertices[n as usize].position[2] != elevations[j * cols + i] as f32 {
                    continue;
                }
                let (wi, wj) = (i / k, j / k);
                let pos = wj * kept_cols + wi;
                // Two vertices can land on one sample: the slot's own copy
                // and a piece fan's, when a cut corner coincides with the
                // sample (`TOOL-129`'s band maps it back to the corner).
                // They are positionally identical, so the perimeter reads
                // the first — and BOTH decode, or the fan's triangle is
                // misclassified as a whole cell's and the pair count
                // prices it.
                if slot[pos] == u32::MAX {
                    slot[pos] = n;
                }
                decode[n as usize] = pos as u32;
            }
        }
    }

    let mut edges = Vec::with_capacity(2 * (kept_cols + kept_rows));
    // The perimeter: south and north rows, west and east columns, each run
    // of the walk's own length — O(perimeter), the far edge's wider stride
    // run appearing exactly as drawn. A sample no surviving cell uses stays
    // `u32::MAX` and contributes nothing; its outline is the cut's own.
    let mut push_run = |a: u32, b: u32| {
        let (ia, ib) = (slot[a as usize], slot[b as usize]);
        if ia != u32::MAX && ib != u32::MAX {
            edges.push(if ia < ib { [ia, ib] } else { [ib, ia] });
        }
    };
    for i in 0..kc - 1 {
        push_run(i, i + 1);
        push_run(
            (kept_rows as u32 - 1) * kc + i,
            (kept_rows as u32 - 1) * kc + i + 1,
        );
    }
    for j in 0..kept_rows as u32 - 1 {
        push_run(j * kc, (j + 1) * kc);
        push_run(j * kc + kc - 1, (j + 1) * kc + kc - 1);
    }

    // The boundary-cut half, over the top's own component (computed
    // above). The count==1 rule, confined to the piece fans and keyed by
    // **index** pair exactly as `edges()` keys it: a boundary-cut corner
    // is emitted per piece (`TOOL-129` shares nothing across cells), and
    // the tests compare positionally (bit-pattern identity — the clip's
    // shared triangle-edge arithmetic is f64 and exact between
    // neighbouring cells, and the narrowing is one rounding, so the same
    // coordinate arrives bit-identical — the property the tests'
    // `positional_top_edge_set` relies on).
    //
    // **Whole cells never enter the map.** A whole cell's triangles are
    // recognisable from the decode alone: all three corners are kept
    // samples of one walk cell (positions `(wi, wj)`, `(wi+1, wj)`,
    // `(wi+1, wj+1)` or the NW triangle's triple) — and its wireframe
    // contribution is already the perimeter's. Only a piece fan's triangle
    // (a clipped cell's) pays the pair count, so the map is O(clipped
    // cells), never O(T): the 10 GB transient the brief names was
    // `edges()`'s map over *every* triangle of an exact terrain mesh, and
    // the perimeter walk plus this confinement is what removes it.
    let mut pos_id: HashMap<[u32; 3], u32> = HashMap::new();
    let mut arena_of = vec![u32::MAX; mesh.vertices.len()];
    let mut arena_count = 0u32;
    // Whole-cell test: the triangle's decoded walk positions are exactly
    // three of one cell's four corners. Cheap and exact: the position set
    // must be a subset of `{sw, se, ne, nw}` for some `(ci, cj)`.
    let whole_cell = |tri: &[u32]| -> bool {
        let mut corners = [u32::MAX; 3];
        for (n, &i) in tri.iter().enumerate() {
            let d = decode[i as usize];
            if d == u32::MAX {
                return false;
            }
            corners[n] = d;
        }
        let (wi, wj) = (corners[0] % kc, corners[0] / kc);
        corners[1..].iter().all(|&d| {
            let (di, dj) = (d % kc, d / kc);
            (di == wi || di == wi + 1) && (dj == wj || dj == wj + 1) && di <= wi + 1 && dj <= wj + 1
        }) && corners.iter().all(|&d| {
            let (di, dj) = (d % kc, d / kc);
            di >= wi && dj >= wj
        })
    };
    let mut fan_tris: Vec<[u32; 3]> = Vec::new();
    // Whole-cell coverage, per walk cell: a whole cell's sides are interior
    // only while the cell across them is whole too — the cell facing a
    // clipped or removed neighbour contributes its side to the outline,
    // which is the piece the perimeter (outer boundary only) and the fan
    // pair count (clipped cells only) both miss.
    let mut whole_cells = vec![false; (kept_cols - 1) * (kept_rows - 1)];
    for &[t0, t1, t2] in &top_tris {
        let tri = [t0, t1, t2];
        if t0 == t1 || t1 == t2 || t0 == t2 {
            continue; // `edges()`'s degenerate-sliver skip
        }
        if whole_cell(&tri) {
            // SW corner of the cell: the smallest walk corner present.
            let ci = [t0, t1, t2]
                .iter()
                .map(|&i| decode[i as usize] % kc)
                .min()
                .unwrap_or(0);
            let cj = [t0, t1, t2]
                .iter()
                .map(|&i| decode[i as usize] / kc)
                .min()
                .unwrap_or(0);
            if (ci as usize) < kept_cols - 1 && (cj as usize) < kept_rows - 1 {
                whole_cells[cj as usize * (kept_cols - 1) + ci as usize] = true;
            }
            continue;
        }
        fan_tris.push(tri);
    }
    // The arena — one id per position — spans EVERY top vertex, the whole
    // cells' slots included, so the `emitted` dedup below can see a fan
    // copy and a slot copy of one point as the same pair.
    for &[t0, t1, t2] in &top_tris {
        for &i in &[t0, t1, t2] {
            let i = i as usize;
            if arena_of[i] == u32::MAX {
                let key = mesh.vertices[i].position.map(f32::to_bits);
                let id = *pos_id.entry(key).or_insert(arena_count);
                if id == arena_count {
                    arena_count += 1;
                }
                arena_of[i] = id;
            }
        }
    }
    // The boundary seam rule, shared by the whole-cell sides and the fan
    // pair count below: a side is the outline exactly when the surface
    // across it is gone. `edges()` reads that as "one triangle owns it"
    // per *index* pair: across a seam the fan's copy and the whole cell's
    // slot copy are positionally identical but index-distinct — except
    // where the slot table's band maps the fan's corner back to the
    // sample (a corner coincident with a kept sample shares the slot, so
    // the side's pair counts 2 and `edges()` draws nothing). The producer
    // must match that picture:
    //
    // * the fan pair count is `edges()`'s own rule, applied to the fans
    //   only: **index** pairs used exactly once. A fan diagonal reuses the
    //   fan's own copies (count 2, dropped); a side where the region
    //   triangulation split the piece re-emits per piece (count 1 per
    //   copy, both drawn — `edges()` draws the doubled seam too, and the
    //   tests' positional parity carries the multiplicity);
    // * a whole cell's side facing a clipped neighbour is **internal**
    //   when the neighbour's fan covers it (the surface is continuous
    //   across the tessellation seam — the band-shared count-2 case
    //   above) — emit it only when no fan reaches it.
    //
    // `fan_covered` is the set of cell sides a fan triangle spans (both
    // endpoints decoded, one step apart).
    let cell_whole = |ci: i64, cj: i64| -> bool {
        ci >= 0
            && cj >= 0
            && (ci as usize) < kept_cols - 1
            && (cj as usize) < kept_rows - 1
            && whole_cells[cj as usize * (kept_cols - 1) + ci as usize]
    };
    // The cell side between walk positions `pa` and `pb` — one when the
    // two are one step apart in i or j, as `(min(wi), min(wj), ew?)`.
    let side_key = |pa: u32, pb: u32| -> Option<(u32, u32, bool)> {
        let (ia, ja) = (pa % kc, pa / kc);
        let (ib, jb) = (pb % kc, pb / kc);
        if ja == jb && ia + 1 == ib {
            Some((ia, ja, true)) // east-west side, adjacent cells (ia, ja−1)/(ia, ja)
        } else if ja == jb && ib + 1 == ia {
            Some((ib, ja, true))
        } else if ia == ib && ja + 1 == jb {
            Some((ia, ja, false)) // north-south side, adjacent cells (ia−1, ja)/(ia, ja)
        } else if ia == ib && jb + 1 == ja {
            Some((ia, jb, false))
        } else {
            None
        }
    };
    let mut pair_uses: HashMap<[u32; 2], u32> = HashMap::new();
    let mut fan_covered: HashSet<(u32, u32, bool)> = HashSet::new();
    for &[t0, t1, t2] in &fan_tris {
        for (a, b) in [(t0, t1), (t1, t2), (t2, t0)] {
            let key = if a < b { [a, b] } else { [b, a] };
            *pair_uses.entry(key).or_insert(0) += 1;
            let (da, db) = (decode[a as usize], decode[b as usize]);
            if da != u32::MAX && db != u32::MAX {
                if let Some(k) = side_key(da, db) {
                    fan_covered.insert(k);
                }
            }
        }
    }
    // The whole-cell boundary sides: a side of a whole cell facing an
    // absent or clipped neighbour is outline — unless the neighbour's fan
    // covers it, in which case the seam is internal (the surface continues;
    // `edges()` sees the band-shared pair count of 2 and draws nothing).
    let push_side = |a_pos: u32, b_pos: u32, edges: &mut Vec<[u32; 2]>| {
        let (ia, ib) = (slot[a_pos as usize], slot[b_pos as usize]);
        if ia != u32::MAX && ib != u32::MAX {
            edges.push(if ia < ib { [ia, ib] } else { [ib, ia] });
        }
    };
    for cj in 0..kept_rows as i64 - 1 {
        for ci in 0..kept_cols as i64 - 1 {
            if !cell_whole(ci, cj) {
                continue;
            }
            let (cu, cv) = (ci as u32, cj as u32);
            let (sw, se, ne, nw) = (
                cv * kc + cu,
                cv * kc + cu + 1,
                (cv + 1) * kc + cu + 1,
                (cv + 1) * kc + cu,
            );
            if !cell_whole(ci, cj - 1) && !fan_covered.contains(&(cu, cv, true)) {
                push_side(sw, se, &mut edges);
            }
            if !cell_whole(ci + 1, cj) && !fan_covered.contains(&(cu + 1, cv, false)) {
                push_side(se, ne, &mut edges);
            }
            if !cell_whole(ci, cj + 1) && !fan_covered.contains(&(cu, cv + 1, true)) {
                push_side(nw, ne, &mut edges);
            }
            if !cell_whole(ci - 1, cj) && !fan_covered.contains(&(cu, cv, false)) {
                push_side(sw, nw, &mut edges);
            }
        }
    }
    // One emission per cut edge: `edges()`'s own count==1 over the fan
    // triangles' index pairs. Coincident copies across pieces are distinct
    // indices here exactly as they are to `edges()`, so a doubled seam
    // stays doubled — the sort+dedup at the end does NOT collapse it, and
    // the tests compare positionally with multiplicity.
    //
    // One refinement, because the count above is over the fans alone while
    // `edges()` counts the whole mesh: a fan pair whose endpoints are two
    // adjacent walk samples of a side a WHOLE cell spans is internal — the
    // whole cell's triangles use the same slot indices, so `edges()` sees
    // a count of 2 and draws nothing. The map never priced the whole cells
    // (that is the O(clipped) point), so the check is structural instead:
    // decode both endpoints, and skip when either adjacent cell is whole.
    for [t0, t1, t2] in fan_tris {
        for (a, b) in [(t0, t1), (t1, t2), (t2, t0)] {
            let key = if a < b { [a, b] } else { [b, a] };
            if pair_uses.get(&key) != Some(&1) {
                continue;
            }
            let (da, db) = (decode[a as usize], decode[b as usize]);
            if da != u32::MAX && db != u32::MAX {
                if let Some((ci, cj, east_west)) = side_key(da, db) {
                    let adjacent_whole = if east_west {
                        cell_whole(ci as i64, cj as i64 - 1) || cell_whole(ci as i64, cj as i64)
                    } else {
                        cell_whole(ci as i64 - 1, cj as i64) || cell_whole(ci as i64, cj as i64)
                    };
                    if adjacent_whole {
                        continue; // the whole cell owns the surface across
                    }
                }
            }
            edges.push(key);
        }
    }
    edges.sort_unstable();
    edges.dedup();
    edges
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
    topo: &crate::kernel::topo::Topology,
    face: crate::kernel::topo::FaceId,
    stride: crate::kernel::tess::DisplayStride,
    reversed: bool,
    origin: crate::kernel::tess::RenderOrigin,
    tol: &crate::kernel::tol::Tolerance,
) -> GridMesh {
    let grid = match topo.face(face).map(|face| face.surface()) {
        Some(crate::kernel::topo::Surface::Heightfield(grid)) => grid,
        // A non-heightfield face never reaches here through the sync passes
        // (`draw.rs::solid_heightfield_face` gates), so this is a caller
        // bug — but panicking in a pure display producer blanks a frame with
        // no error anywhere, where an empty mesh draws nothing legibly.
        _ => return GridMesh::default(),
    };
    let mut mesh = heightfield_grid_mesh_of(grid, stride, reversed, origin);
    // The boundary appendix (`TOOL-231`): the face's clipped cells, emitted
    // by the kernel half that owns the clip — the same walk, the same
    // pieces, smooth normals at the cut corners. Empty when the loop cuts
    // no cell, which is the whole-tile case.
    let (boundary, boundary_indices) =
        crate::kernel::tess::heightfield_boundary_mesh(topo, face, stride, reversed, origin, tol)
            .unwrap_or_default();
    mesh.boundary = boundary;
    mesh.boundary_indices = boundary_indices;
    mesh
}

/// The interior half of [`heightfield_grid_mesh`] — kept samples only, no
/// boundary appendix: the whole-tile mesh `TOOL-147` described, factored out
/// so the face-less tests of the interior's own contract (vertex counts,
/// normals, shape key) build one without a topology fixture.
fn heightfield_grid_mesh_of(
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
        boundary: Vec::new(),
        indices: None,
        boundary_indices: Vec::new(),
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

/// Test-only visibility shim over `grid_smooth_normal` (`TOOL-320`): the
/// kernel's boundary appendix restates this field in f64, and the
/// cross-module pin that the two fields shade one surface alike lives in
/// `kernel/tess.rs`'s tests — `pub(crate)` so that pin reads the production
/// value rather than a second restatement. Never a production caller: the
/// interior path above is the only one the display mesh takes.
#[cfg(test)]
pub(crate) fn grid_smooth_normal_f32(
    z: &[f64],
    cols: usize,
    rows: usize,
    i: usize,
    j: usize,
    dx: f64,
    dy: f64,
) -> Vec3 {
    grid_smooth_normal(z, cols, rows, i, j, dx, dy)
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
    ///
    /// `heightfield: Some((grid, stride))` routes the edge production through
    /// [`heightfield_wireframe_edges`] — the kept-sample walk's O(perimeter)
    /// producer (`TOOL-180`) — instead of [`MeshData::edges`]'s HashMap over
    /// three keys per triangle, whose transient is ~10 GB on an exact
    /// terrain-scale mesh for a ~131 k-segment output. The pair is the grid
    /// the walk runs over and the stride the mesh was built at — the same
    /// pair [`Frame::outline`](crate::geometry::draw::Frame) derives from the
    /// solid and its entry; `None` is every other mesh, whose production is
    /// unchanged.
    pub fn wireframe(
        &mut self,
        mesh: &MeshData,
        heightfield: Option<(
            &crate::kernel::topo::Heightfield,
            crate::kernel::tess::DisplayStride,
        )>,
        placement: RenderPlacement,
        color: [f32; 4],
        depth: OverlayDepth,
    ) {
        let transform = placement.matrix();
        let edges = match heightfield {
            Some((grid, stride)) => heightfield_wireframe_edges(mesh, grid, stride),
            None => mesh.edges(),
        };
        for [a, b] in edges {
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
            None,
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
        lines.wireframe(
            &mesh,
            None,
            RenderPlacement::IDENTITY,
            RGBA,
            OverlayDepth::Tested,
        );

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
        let mesh = heightfield_grid_mesh_of(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
        assert_eq!(mesh.vertices.len(), 20, "one vertex per kept sample");
        assert_eq!(mesh.cols, 5);
        assert_eq!(mesh.rows, 4);
        assert_eq!(mesh.triangle_count(), (5 - 1) * (4 - 1) * 2);

        // Stride 2 keeps indices 0, 2, 4 in x (3 kept) and 0, 2, 3 in y
        // (the far edge appended), so 3 x 3 vertices over 2 x 2 cells.
        let grid = sloped_grid(5, 4);
        let mesh = heightfield_grid_mesh_of(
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
        let mesh = heightfield_grid_mesh_of(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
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
        let mesh = heightfield_grid_mesh_of(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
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
        let mesh = heightfield_grid_mesh_of(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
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
            heightfield_grid_mesh_of(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
        // First call generates.
        let first: *const u32 = mesh.indices().as_ptr();
        let len = mesh.indices().len();
        assert_eq!(len, mesh.triangle_count() * 3);
        // Same shape: no regeneration — the borrow is the same buffer.
        let second: *const u32 = mesh.indices().as_ptr();
        assert_eq!(first, second, "an unchanged shape must not regenerate");

        // A different shape under the same mesh rebuilds. Mutate the key by
        // re-walking at a wider stride.
        let mut coarser = heightfield_grid_mesh_of(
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
            heightfield_grid_mesh_of(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
        let mut reversed =
            heightfield_grid_mesh_of(&grid, DisplayStride::EXACT, true, RenderOrigin::ZERO);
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
            boundary: Vec::new(),
            indices: None,
            boundary_indices: Vec::new(),
        };
        assert_eq!(mesh.indices(), &[0, 1, 3, 0, 3, 2]);
        let mut flipped = GridMesh {
            vertices: Vec::new(),
            cols: 2,
            rows: 2,
            flipped: true,
            boundary: Vec::new(),
            indices: None,
            boundary_indices: Vec::new(),
        };
        assert_eq!(flipped.indices(), &[0, 3, 1, 0, 2, 3]);
    }

    #[test]
    fn a_grid_mesh_bounds_covers_its_vertices() {
        let grid = sloped_grid(3, 3);
        let mesh = heightfield_grid_mesh_of(&grid, DisplayStride::EXACT, false, RenderOrigin::ZERO);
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

    // -- TOOL-180: the kept-sample walk's own wireframe producer -------------

    use crate::kernel::tess::{tessellate_solid_with_stride, ChordBudget, DisplayMesh};

    /// The heightfield-topped solid of `tess.rs`'s own fixture block,
    /// duplicated in miniature: a flat `n × n` heightfield at unit spacing
    /// over the unit square's lateral extent — copied the way
    /// `draw.rs::terrain_entry` copies it, because the fixture is not
    /// importable across modules and the topology is the kernel's to pin.
    fn heightfield_topped_solid(
        cols: usize,
        rows: usize,
    ) -> (Topology, crate::kernel::topo::SolidId) {
        use crate::kernel::geom::{Line2, Line3, Plane};
        use crate::kernel::topo::id::{CapEnd, FaceRole, NameRole, PersistentName};
        use crate::kernel::topo::{EdgeUse, Orientation, PCurve, Surface};

        let tol = Tolerance::default();
        let feature = FeatureId::new(7);
        let name = |role: NameRole| PersistentName::new(feature, role);
        let wall = |j: usize| FaceRole::Sweep {
            profile_edge: j as u32,
        };
        let top_role = FaceRole::Cap(CapEnd::End);
        let base_role = FaceRole::Cap(CapEnd::Start);

        let z: Vec<f64> = (0..rows)
            .flat_map(|j| (0..cols).map(move |i| (i + j) as f64))
            .collect();
        let (dx, dy) = (1.0 / (cols - 1) as f64, 1.0 / (rows - 1) as f64);
        let grid = Heightfield::new(DVec3::ZERO, dx, dy, cols, rows, z).expect("a valid grid");

        let corner = |j: usize| {
            let (x, y) = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)][j];
            DVec3::new(x, y, 0.0)
        };
        let ground = |j: usize| DVec3::new(corner(j).x, corner(j).y, -1.0);

        let mut topo = Topology::new();
        let top_v: Vec<_> = (0..4)
            .map(|j| {
                let role =
                    NameRole::vertex(wall((j + 3) % 4), wall(j), top_role).expect("distinct faces");
                topo.add_vertex(corner(j), name(role))
            })
            .collect();
        let base_v: Vec<_> = (0..4)
            .map(|j| {
                let role = NameRole::vertex(wall((j + 3) % 4), wall(j), base_role)
                    .expect("distinct faces");
                topo.add_vertex(ground(j), name(role))
            })
            .collect();
        let straight = |topo: &Topology, a, b| {
            crate::kernel::topo::Curve::Line(Line3::new(
                topo.vertex(a).expect("just inserted").point(),
                topo.vertex(b).expect("just inserted").point(),
            ))
        };
        let mut top_e = Vec::with_capacity(4);
        let mut base_e = Vec::with_capacity(4);
        let mut side_e = Vec::with_capacity(4);
        for j in 0..4 {
            let next = (j + 1) % 4;
            top_e.push(
                topo.add_edge(
                    top_v[j],
                    top_v[next],
                    straight(&topo, top_v[j], top_v[next]),
                    name(NameRole::edge(wall(j), top_role).expect("distinct faces")),
                )
                .expect("live vertices"),
            );
            base_e.push(
                topo.add_edge(
                    base_v[j],
                    base_v[next],
                    straight(&topo, base_v[j], base_v[next]),
                    name(NameRole::edge(wall(j), base_role).expect("distinct faces")),
                )
                .expect("live vertices"),
            );
            side_e.push(
                topo.add_edge(
                    top_v[j],
                    base_v[j],
                    straight(&topo, top_v[j], base_v[j]),
                    name(NameRole::edge(wall((j + 3) % 4), wall(j)).expect("distinct faces")),
                )
                .expect("live vertices"),
            );
        }
        let pcurve = |topo: &Topology, edge: crate::kernel::topo::EdgeId, sense: Orientation| {
            let (a, b) = topo.edge(edge).expect("live").vertices(sense);
            let pa = topo.vertex(a).expect("live").point();
            let pb = topo.vertex(b).expect("live").point();
            PCurve::Line(Line2::new(pa.truncate(), pb.truncate()))
        };
        let top_loop = topo
            .add_loop(
                (0..4)
                    .map(|j| {
                        EdgeUse::with_pcurve(
                            top_e[j],
                            Orientation::Forward,
                            pcurve(&topo, top_e[j], Orientation::Forward),
                        )
                    })
                    .collect(),
            )
            .expect("live edges");
        let top_face = topo
            .add_face(
                Surface::Heightfield(grid),
                Orientation::Forward,
                top_loop,
                vec![],
                name(NameRole::Face(top_role)),
            )
            .expect("live loop");
        let base_loop = topo
            .add_loop(
                (0..4)
                    .map(|j| EdgeUse::new(base_e[j], Orientation::Forward))
                    .collect(),
            )
            .expect("live edges");
        let base_face = topo
            .add_face(
                Surface::Plane(
                    Plane::new(DVec3::new(0.0, 0.0, -1.0), DVec3::X, DVec3::Y, &tol)
                        .expect("valid plane"),
                ),
                Orientation::Reversed,
                base_loop,
                vec![],
                name(NameRole::Face(base_role)),
            )
            .expect("live loop");
        let mut faces = vec![top_face, base_face];
        for j in 0..4 {
            let next = (j + 1) % 4;
            let wall_loop = topo
                .add_loop(vec![
                    EdgeUse::new(base_e[j], Orientation::Forward),
                    EdgeUse::new(side_e[next], Orientation::Reversed),
                    EdgeUse::new(top_e[j], Orientation::Reversed),
                    EdgeUse::new(side_e[j], Orientation::Forward),
                ])
                .expect("live edges");
            let along = corner(next).truncate() - corner(j).truncate();
            let plane = Plane::new(ground(j), along.extend(0.0), DVec3::Z, &tol)
                .expect("a wall has independent axes");
            faces.push(
                topo.add_face(
                    Surface::Plane(plane),
                    Orientation::Forward,
                    wall_loop,
                    vec![],
                    name(NameRole::Face(wall(j))),
                )
                .expect("live loop"),
            );
        }
        let shell = topo.add_shell(faces).expect("live faces");
        let solid = topo
            .add_solid(shell, vec![], name(NameRole::Body))
            .expect("live shell");
        (topo, solid)
    }

    /// The heightfield grid of the solid's first (top) face — the producer
    /// takes the grid itself, so the test reads it back the way
    /// `draw.rs::solid_heightfield_grid` does.
    fn first_heightfield_grid(
        topo: &Topology,
        solid: crate::kernel::topo::SolidId,
    ) -> &Heightfield {
        let shell = topo
            .shell(topo.solid(solid).expect("live").outer())
            .expect("live");
        topo.face(shell.faces()[0])
            .and_then(|face| match face.surface() {
                crate::kernel::topo::Surface::Heightfield(grid) => Some(grid),
                _ => None,
            })
            .expect("the fixture's first face is the heightfield")
    }

    /// Positional edges of an edge set, from the mesh it indexes — with only
    /// the **heightfield top face's** edges kept. The flat mesh welds the
    /// terrain top's kept samples across cells (the slot table), while the
    /// walls and base stay flat-shaded with coincident per-face corners — so
    /// a set compare over the whole solid would read the walls' lawful
    /// duplication as a difference. The producer exists for the top face's
    /// outline; the walls' wireframe is `edges()`' own, and both are in the
    /// overlay either way. The fixture's terrain rises from `z = 0` with
    /// every non-corner sample strictly above it, so a top-face edge has at
    /// least one endpoint at `z > 0`, and a wall or base edge has both at
    /// `z ≤ 0` — the filter is that disjunction, applied to both sets alike.
    fn positional_top_edge_set(mesh: &MeshData, edges: &[[u32; 2]]) -> Vec<[[u32; 3]; 2]> {
        let mut set: Vec<[[u32; 3]; 2]> = edges
            .iter()
            .map(|&[a, b]| {
                let key = |i: u32| mesh.vertices[i as usize].position.map(f32::to_bits);
                let (ka, kb) = (key(a), key(b));
                if ka <= kb {
                    [ka, kb]
                } else {
                    [kb, ka]
                }
            })
            .filter(|[ka, kb]| f32::from_bits(ka[2]) > 0.0 || f32::from_bits(kb[2]) > 0.0)
            .collect();
        set.sort_unstable();
        set
    }

    #[test]
    fn the_heightfield_wireframe_matches_edges_positionally_on_a_small_grid() {
        // The brief's correctness half: on a grid small enough for `edges()`
        // to be cheap, the two producers must emit the same *positional* set
        // — index identities differ (the flat mesh shares samples across the
        // whole solid; the perimeter walk names the same points), so equality
        // is asked of the points, not the indices.
        let tol = Tolerance::default();
        for stride in [
            DisplayStride::EXACT,
            DisplayStride::new(2).expect("non-zero"),
        ] {
            let (topo, solid) = heightfield_topped_solid(9, 7);
            let mesh = tessellate_solid_with_stride(
                &topo,
                solid,
                RenderOrigin::ZERO,
                DisplayMesh::new(ChordBudget::DEFAULT, stride),
                &tol,
            )
            .expect("a heightfield solid meshes");
            let k = stride.get();
            let grid = first_heightfield_grid(&topo, solid);
            let wire = heightfield_wireframe_edges(&mesh, grid, stride);
            assert_eq!(
                positional_top_edge_set(&mesh, &wire),
                positional_top_edge_set(&mesh, &mesh.edges()),
                "stride {k}: the walk's wireframe is not the mesh's boundary"
            );
        }
    }

    /// Rebuild the fixture's top face on `outline` — `tess.rs`'s
    /// `mesh_with_top_outline` pattern: a fresh face over the same
    /// heightfield surface, swapped into the shell, the rest of the solid
    /// read as a fixed backdrop.
    fn heightfield_mesh_with_top_outline(
        topo: &mut Topology,
        solid: crate::kernel::topo::SolidId,
        outline: &[(f64, f64)],
    ) -> (MeshData, crate::kernel::topo::SolidId) {
        use crate::kernel::geom::{Line2, Line3};
        use crate::kernel::topo::id::{NameRole, PersistentName};
        use crate::kernel::topo::{EdgeUse, Orientation, PCurve};

        let feature = FeatureId::new(9);
        let name = |role: NameRole| PersistentName::new(feature, role);
        let role = NameRole::Face(crate::kernel::topo::id::FaceRole::Cap(
            crate::kernel::topo::id::CapEnd::End,
        ));
        let ring: Vec<DVec3> = outline
            .iter()
            .map(|&(x, y)| DVec3::new(x, y, 0.0))
            .collect();
        let vs: Vec<_> = ring
            .iter()
            .map(|&p| topo.add_vertex(p, name(role)))
            .collect();
        let mut es = Vec::with_capacity(ring.len());
        for j in 0..ring.len() {
            let k = (j + 1) % ring.len();
            let curve = crate::kernel::topo::Curve::Line(Line3::new(ring[j], ring[k]));
            es.push(
                topo.add_edge(vs[j], vs[k], curve, name(role))
                    .expect("live vertices"),
            );
        }
        let uses: Vec<EdgeUse> = (0..ring.len())
            .map(|j| {
                EdgeUse::with_pcurve(
                    es[j],
                    Orientation::Forward,
                    PCurve::Line(Line2::new(
                        ring[j].truncate(),
                        ring[(j + 1) % ring.len()].truncate(),
                    )),
                )
            })
            .collect();
        let loop_id = topo.add_loop(uses).expect("live edges");
        let shell_id = topo.solid(solid).expect("live").outer();
        let old_top = *topo
            .shell(shell_id)
            .expect("live shell")
            .faces()
            .first()
            .expect("the top face is first");
        let old = topo.face(old_top).expect("live face");
        let shrunk = topo
            .add_face(
                old.surface().clone(),
                Orientation::Forward,
                loop_id,
                vec![],
                old.name(),
            )
            .expect("live loop");
        let swapped: Vec<_> = topo
            .shell(shell_id)
            .expect("live shell")
            .faces()
            .iter()
            .map(|&f| if f == old_top { shrunk } else { f })
            .collect();
        let new_shell = topo.add_shell(swapped).expect("live faces");
        let new_solid = topo
            .add_solid(new_shell, vec![], name(NameRole::Body))
            .expect("live shell");
        let mesh = tessellate_solid_with_stride(
            topo,
            new_solid,
            RenderOrigin::ZERO,
            DisplayMesh::EXACT,
            &Tolerance::default(),
        )
        .expect("a clipped heightfield solid meshes");
        (mesh, new_solid)
    }

    #[test]
    fn a_boundary_cut_heightfield_wireframe_matches_edges_positionally() {
        // The partial-coverage half: a top loop that cuts the grid's cells
        // (tess.rs's own shrunken-loop outline — the unit square less its
        // south-west quarter, cutting the corner cells at their centres).
        // The cut corners ride the flat path per-cell (`TOOL-129`), and the
        // producer's histogram half must recover exactly the cut `edges()`
        // reports.
        let (mut topo, solid) = heightfield_topped_solid(6, 5);
        let outline = [
            (0.5, 0.0),
            (1.0, 0.0),
            (1.0, 1.0),
            (0.0, 1.0),
            (0.0, 0.5),
            (0.5, 0.5),
        ];
        let (mesh, new_solid) = heightfield_mesh_with_top_outline(&mut topo, solid, &outline);
        let grid = first_heightfield_grid(&topo, new_solid);
        let wire = heightfield_wireframe_edges(&mesh, grid, DisplayStride::EXACT);
        assert_eq!(
            positional_top_edge_set(&mesh, &wire),
            positional_top_edge_set(&mesh, &mesh.edges()),
            "the producer must recover the boundary cut, not just the perimeter"
        );
    }

    #[test]
    fn the_heightfield_wireframes_allocation_is_o_its_output() {
        // The brief's performance half, asserted on the *producer* rather than
        // on peak RSS: a producer that walks the kept samples allocates its
        // output and one per-vertex histogram — never a map over three keys
        // per triangle. So the emitted edge count is O(perimeter), not O(T),
        // and the only heap the function touches is the output vector plus a
        // `u32` per vertex: at the 8192² exact mesh that is ~131 k edges and
        // a 256 MB histogram against `edges()`'s ~10 GB transient.
        let tol = Tolerance::default();
        let (topo, solid) = heightfield_topped_solid(65, 65);
        let mesh = tessellate_solid_with_stride(
            &topo,
            solid,
            RenderOrigin::ZERO,
            DisplayMesh::EXACT,
            &tol,
        )
        .expect("a heightfield solid meshes");
        let wire = heightfield_wireframe_edges(
            &mesh,
            first_heightfield_grid(&topo, solid),
            DisplayStride::EXACT,
        );
        let triangles = mesh.triangle_count();
        assert!(
            wire.len() < triangles / 10,
            "{} edges against {triangles} triangles: the producer walked triangles",
            wire.len()
        );
        // The walk's outline is exactly the top face's own: 2·(65 + 65) − 4
        // perimeter segments on a full-coverage fixture — and the same set
        // `edges()` reports for it (positionally compared in the test above;
        // here the count is the O(output) statement).
        assert_eq!(wire.len(), 2 * (65 + 65) - 4);
    }
}
