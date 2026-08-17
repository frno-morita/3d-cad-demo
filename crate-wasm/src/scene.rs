//! GPU-resident meshes, and the `wgpu` half of the scene graph. Owned by `0.7`,
//! `2.1`, `2.1b`.
//!
//! **The object id space and the draw walk are not here.** They are pure — no
//! `wgpu`, no device — and they moved to [`aurora::geometry::objects`] so their
//! tests could run (`2.1b`). `lib.rs` gates this module to `wasm32`, and
//! `cargo check` does not compile `#[cfg(test)]` at all, so anything tested from
//! here is tested nowhere. Keep that split: if a thing does not name `wgpu`, it
//! does not belong in this file.
//!
//! What is left is what genuinely needs a device — [`GpuMesh`] and its upload,
//! [`vertex_layout`], and [`Scene::upload_mesh`] — plus the re-exports below,
//! which are why `renderer.rs` and the `wasm_api/` modules did not have to
//! change when the rest moved.
//!
//! `2.2` adds to that list on the same terms. The CPU geometry picking runs
//! against is retained *here*, beside the vertex buffer it is a copy of, because
//! that is where the `&MeshData` exists and where a re-upload replaces both at
//! once. Every line of the intersection is in [`aurora::pick`], which is pure and
//! host-tested; [`Scene::raycast`] is three lines of adapter.

use std::cell::RefCell;

use glam::Vec3;
use wgpu::util::DeviceExt;

use aurora::camera::Ray;
use aurora::geometry::objects::{DrawableMesh, ObjectStore};
use aurora::geometry::{GridMesh, GridShape, MeshData};
use aurora::kernel::tol::Tolerance;
use aurora::pick::{GridPick, ObjectHit, PickMesh};
use aurora::uniforms::{self, MESH_VERTEX_LAYOUT};

/// The names `renderer.rs` and the `wasm_api/` modules import from here, kept
/// working across `2.1b`'s move so neither had to be edited.
///
/// `Object` and `ObjectDesc` are deliberately absent: `mod scene` is
/// **private** (`lib.rs`), so an unused re-export is a warning rather than an
/// API, and nothing outside the pure module names either type — `draw_order`'s
/// consumers destructure `Object`, and since `TOOL-56` the one caller that
/// built an `ObjectDesc` is `geometry::draw::sync_objects`, which is on the
/// pure side and names it directly. Reach for
/// `aurora::geometry::objects::{Object, ObjectDesc}` if that ever changes.
pub use aurora::geometry::objects::{MeshId, ObjectId, RenderPlacement};

/// The scene graph: [`ObjectStore`] holding meshes that live on the GPU, plus
/// the GPU-resident state that is shared *across* those meshes.
///
/// A struct rather than the `2.1b` type alias since `TOOL-147`: the smooth
/// heightfield path's index buffers are keyed by [`GridShape`] and shared by
/// every grid mesh of one shape, so they belong to the scene, not to any one
/// [`GpuMesh`]. The store and the cache are public fields — the pure sync
/// walks the store and the upload closure pairs a store insert with a cache
/// lookup, which is two disjoint borrows of this struct (see
/// [`Scene::upload_mesh`], the one call that does both).
pub struct Scene {
    /// The objects and their meshes — everything `2.1b` moved here.
    pub store: ObjectStore<GpuMesh>,
    /// One index buffer per heightfield grid shape, shared across re-meshes
    /// (`TOOL-147`). See [`GpuMesh::upload_grid`].
    pub grid_indices: std::collections::HashMap<GridShape, wgpu::Buffer>,
}

impl Scene {
    /// An empty scene.
    pub fn new() -> Self {
        Self {
            store: ObjectStore::new(),
            grid_indices: std::collections::HashMap::new(),
        }
    }

    /// Drop every mesh, leaving the objects — and the shared grid-index
    /// buffers, which are keyed by *shape*, not by origin.
    ///
    /// An origin move re-tessellates every mesh but changes no grid's shape,
    /// so the index buffers survive: a re-mesh at a shape it has drawn before
    /// reuses them exactly as [`GpuMesh::upload_grid`] intends. Clearing them
    /// here would re-upload one buffer per shape per origin move for no
    /// change — the opposite of the sharing the field exists for.
    ///
    /// Shadows [`ObjectStore::clear_meshes`], which the deref would otherwise
    /// resolve to and which knows nothing of the cache; the two must move
    /// together where they must move at all, so the method lives on `Scene`.
    pub fn clear_meshes(&mut self) {
        self.store.clear_meshes();
    }

    /// Drop every object, every mesh, **and** the shared grid-index buffers.
    ///
    /// Unlike [`Scene::clear_meshes`], a full clear (a document load) empties
    /// the cache too: the buffers are keyed by shape, and a new document's
    /// grids share no shape with the old one's worth keeping — the cache
    /// would only grow by one entry per shape ever seen.
    pub fn clear(&mut self) {
        self.store.clear();
        self.grid_indices.clear();
    }

    /// The one upload the pure sync's closure cannot express: insert the mesh
    /// into the store, drawing its index buffer from the shared cache when it
    /// is a grid mesh (`TOOL-147`).
    ///
    /// The pure sync hands its upload closure the store alone (a
    /// `&mut ObjectStore<GpuMesh>`), because the kernel must not name this
    /// struct's other half. A grid mesh's upload needs the cache *too*, and
    /// the two are disjoint fields — so the closure splits the borrow at the
    /// call site (`scene.store` / `scene.grid_indices`) and this function
    /// rejoins them. A flat mesh ignores the cache; a grid mesh never builds
    /// its own index buffer, which is the brief's sharing.
    /// Insert one mesh and return its id — the `upload` closure's contract
    /// in `draw.rs`'s sync functions.
    ///
    /// **Eviction-safe by construction (TOOL-178).** The [`MeshData`] /
    /// [`GridMesh`] references borrow the `TessCache` for exactly this call:
    /// the buffers and the [`PickMesh`] are *copies* resident on the GPU and
    /// the WASM heap respectively, so a later TessCache eviction drops the
    /// cached entry and leaves this upload untouched — the [`MeshId`] points
    /// at the buffers, never into the cache. A re-request after eviction
    /// re-tessellates under the same key and uploads again; nothing here
    /// holds a borrow across a cache mutation because Rust's borrow rules
    /// make that unrepresentable.
    #[allow(clippy::too_many_arguments)]
    pub fn upload_mesh(
        store: &mut ObjectStore<GpuMesh>,
        grid_indices: &mut std::collections::HashMap<GridShape, wgpu::Buffer>,
        device: &wgpu::Device,
        label: &str,
        mesh: &MeshData,
        grid: Option<&GridMesh>,
        pick: Option<PickMesh>,
        grid_pick: Option<GridPick>,
    ) -> MeshId {
        match grid {
            Some(grid) => {
                let id = store.insert_mesh(GpuMesh::upload_grid(
                    device,
                    label,
                    grid,
                    grid_indices,
                    pick,
                ));
                if let Some(grid_pick) = grid_pick {
                    store.set_mesh_grid_pick(id, grid_pick);
                }
                id
            }
            None => store.insert_mesh(GpuMesh::upload_with_pick(device, label, mesh, pick)),
        }
    }
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

impl Scene {
    /// The grid-pick geometry of the mesh `object` instances, when it is a
    /// heightfield display (`TOOL-226`) — the boundary's half of the
    /// grid-pick pairing: the store records the [`GridPick`] against the
    /// [`MeshId`], and this resolves the [`ObjectId`] to it. `None` for a
    /// flat mesh, a hidden object's live handle to one, or a dead handle.
    pub fn grid_pick_of(&self, object: ObjectId) -> Option<&GridPick> {
        let mesh = self.store.object_mesh(object)?;
        self.store.grid_pick(mesh)
    }
}

impl std::ops::Deref for Scene {
    type Target = ObjectStore<GpuMesh>;
    fn deref(&self) -> &Self::Target {
        &self.store
    }
}

impl std::ops::DerefMut for Scene {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.store
    }
}

/// Translate one pure [`uniforms::VertexLayout`] into the `wgpu` array a
/// [`wgpu::VertexBufferLayout`] borrows (`TOOL-24`).
///
/// **The direction matters.** The table in `uniforms.rs` is the declaration
/// `crate/tests/shaders.rs` compares every shader against, and a table nothing
/// binds would let that gate report green over a pipeline built from something
/// else — `TOOL-18`'s defect, one level up. So the descriptors are derived from
/// it here rather than written beside it.
///
/// `const` because a `VertexBufferLayout<'static>` borrows its attributes: each
/// call site declares a `const` array of the table's own length and hands over a
/// reference. `N` is asserted against the table rather than trusted, since a
/// call site that wrote the wrong length would otherwise silently drop or invent
/// an attribute.
///
/// It lives in this file because it names `wgpu`, which is the only rule about
/// where anything in this module belongs (D40, module header).
pub const fn vertex_attributes<const N: usize>(
    table: &uniforms::VertexLayout,
) -> [wgpu::VertexAttribute; N] {
    assert!(
        N == table.attributes.len(),
        "the const array length must be the table's attribute count"
    );
    let mut attributes = [wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: 0,
        shader_location: 0,
    }; N];
    let mut i = 0;
    while i < N {
        let attribute = &table.attributes[i];
        attributes[i] = wgpu::VertexAttribute {
            // Exhaustive by hand: adding a format to the pure enum must be a
            // build failure here, not a fallback to a plausible one.
            format: match attribute.format {
                uniforms::VertexFormat::Float32x3 => wgpu::VertexFormat::Float32x3,
                uniforms::VertexFormat::Float32x4 => wgpu::VertexFormat::Float32x4,
            },
            offset: attribute.offset,
            shader_location: attribute.location,
        };
        i += 1;
    }
    attributes
}

/// Vertex buffer layout for [`uniforms::MESH_VERTEX_LAYOUT`] — `geometry::Vertex`,
/// read by `mesh.wgsl` and `grid.wgsl`.
pub fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; MESH_VERTEX_LAYOUT.attributes.len()] =
        vertex_attributes(&MESH_VERTEX_LAYOUT);
    wgpu::VertexBufferLayout {
        array_stride: MESH_VERTEX_LAYOUT.stride,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRS,
    }
}

/// A mesh resident on the GPU, and the CPU copy picking needs.
pub struct GpuMesh {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
    /// Local-space bounds, used for framing the camera.
    pub bounds: (Vec3, Vec3),
    /// Whether this mesh is a terrain (heightfield display) upload
    /// (`TOOL-410`): set by [`GpuMesh::upload_grid`] and by nothing else,
    /// because "went through the grid path" and "is a heightfield display"
    /// are the same fact (`TOOL-147`). The renderer copies it into
    /// [`ObjectData::flags`](aurora::uniforms::ObjectData) so the mesh
    /// shader draws contour rings on terrain and on nothing else.
    ///
    /// A field on the mesh rather than a question asked of the store
    /// (`grid_pick_of`) so the draw walk reads it with no per-object lookup,
    /// and because a re-upload replaces mesh and flag together — the same
    /// replaces-both-at-once argument the pick copy above rests on.
    pub terrain: bool,
    /// The same triangles, kept on the CPU so that picking has something to
    /// intersect (`2.2`) — **`None` for a heightfield display** (`TOOL-226`),
    /// which picks through its grid instead and retains no soup at all.
    ///
    /// **Retained rather than read back.** Both buffers above are created
    /// `VERTEX` / `INDEX` only, so a readback needs `COPY_SRC`, a staging buffer
    /// and an async map — per pick, across the JS boundary, against invariant 6.
    ///
    /// **Retained rather than re-tessellated.** `TessCache` could rebuild it
    /// from the solid, but then a click would pay for tessellation and, worse,
    /// picking and drawing would be two derivations of one solid that can
    /// disagree. Built here, they are one: [`PickMesh::from_mesh`] reads the
    /// same `&MeshData` in the same statement as the upload, and `clear_meshes`
    /// plus re-upload replaces both together when the render origin moves. It
    /// costs ~24 bytes per vertex and 12 per triangle.
    ///
    /// **`None` is the TOOL-226 case.** A `Surface::Heightfield` shell's pick
    /// geometry is the grid itself — shared with the topology, walked by
    /// [`aurora::pick::ray_heightfield_grid`] — recorded beside the mesh in
    /// the store's grid-pick arena ([`ObjectStore::grid_pick`]). At terrain
    /// scale the soup this field would have held is the 8.1 GB f64 copy
    /// IDEA-249 priced, and the 6.4 GB [`PickBoundsCache`] over it; neither
    /// is built. Every reader of this field is a flat-mesh path and skips a
    /// `None` — which is exactly the heightfield's own broad phase never
    /// being needed, not a dropped mesh.
    pub pick: Option<PickMesh>,
}

impl GpuMesh {
    pub fn upload(device: &wgpu::Device, label: &str, mesh: &MeshData) -> Self {
        Self::upload_with_pick(device, label, mesh, Some(PickMesh::from_mesh(mesh)))
    }

    /// [`GpuMesh::upload`] with the pick copy named (`TOOL-182`): the sync's
    /// upload path hands the retained half in — for a strided display the
    /// strided walk's, for a flat mesh the flat mesh itself, which is what
    /// [`GpuMesh::upload`] builds. `None` is a heightfield (`TOOL-226`),
    /// whose pick geometry is the grid recorded in the store, not a soup.
    pub fn upload_with_pick(
        device: &wgpu::Device,
        label: &str,
        mesh: &MeshData,
        pick: Option<PickMesh>,
    ) -> Self {
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label}-vertices")),
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label}-indices")),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        Self {
            vertex_buffer,
            index_buffer,
            index_count: mesh.indices.len() as u32,
            bounds: mesh.bounds().unwrap_or((Vec3::ZERO, Vec3::ZERO)),
            terrain: false,
            pick,
        }
    }

    /// Upload the smooth-shaded half of a heightfield display mesh
    /// (`TOOL-147`): one vertex buffer of `mesh`'s kept samples, and an index
    /// buffer **shared by shape** rather than built per mesh.
    ///
    /// The sharing is the whole point of the [`GridMesh`] representation: the
    /// triangulation of a `cols × rows` walk is a function of the shape key
    /// alone, so a terrain re-meshing at a stride it has drawn before — and,
    /// later, two same-shape tiles — reuses the buffer the first upload of
    /// that shape created. `shared` is the [`Scene`]'s shape-keyed store; a
    /// hit costs a `HashMap` lookup and no upload, a miss generates the
    /// indices once ([`GridMesh::shared_indices`]) and uploads them.
    ///
    /// The index buffer is generated here rather than read from the mesh
    /// because the mesh may never own a copy: `GridMesh::indices` is a lazy
    /// cache for the *test* side, and the GPU side's cache is this map. A
    /// mesh that built its own copy and uploaded it would hold two.
    ///
    /// The pick copy is the **strided walk** (`TOOL-182`) — the uploaded
    /// mesh's own geometry, one position per kept sample over the same
    /// triangulation the shared index buffer draws, handed in by the pure
    /// sync (`draw.rs::stride_pick_mesh`). Before this row the grid upload
    /// retained [`PickMesh::default`], so the ground answered no ray; the
    /// pick set is now the retained render set, triangle for triangle (the
    /// panel's kernel-seat rule), at `24·V + 12·T` over the kept walk
    /// rather than the flat mesh's — which is where the stride's memory
    /// saving becomes real. The bounds are the vertex buffer's own.
    pub fn upload_grid(
        device: &wgpu::Device,
        label: &str,
        mesh: &GridMesh,
        shared: &mut std::collections::HashMap<GridShape, wgpu::Buffer>,
        pick: Option<PickMesh>,
    ) -> Self {
        // `TOOL-231`'s appendix rides the same buffer: the boundary's cut
        // corners are appended after the kept samples, so one vertex buffer
        // holds both halves and the appendix's indices address it directly —
        // a kept-sample corner names the interior's own slot.
        let mut vertices: Vec<aurora::geometry::Vertex> =
            Vec::with_capacity(mesh.vertices.len() + mesh.boundary.len());
        vertices.extend_from_slice(&mesh.vertices);
        vertices.extend_from_slice(&mesh.boundary);
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label}-grid-vertices")),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let shape = mesh.shape();
        let index_buffer = shared.entry(shape).or_insert_with(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("{label}-grid-indices-{shape:?}")),
                contents: bytemuck::cast_slice(&GridMesh::shared_indices(shape)),
                usage: wgpu::BufferUsages::INDEX,
            })
        });
        if mesh.boundary_indices().is_empty() {
            return Self {
                vertex_buffer,
                // The shared buffer is borrowed for the draw, never owned: a
                // `GpuMesh` outliving the scene's map would hold a dead
                // handle, so the mesh keeps a clone of the `wgpu::Buffer` (a
                // cheap reference-counted handle, not a copy of the data).
                index_buffer: index_buffer.clone(),
                index_count: (mesh.triangle_count() * 3) as u32,
                bounds: mesh.bounds().unwrap_or((Vec3::ZERO, Vec3::ZERO)),
                terrain: true,
                pick,
            };
        }
        // A clipped face: the shared grid indices (the interior) and the
        // appendix's own (the boundary fans) concatenate into one buffer —
        // the appendix's indices already address the appended vertex range,
        // so no offset arithmetic reaches the GPU. The interior half keeps
        // its sharing: `shared_indices(shape)` regenerates the same bytes the
        // cache holds, and an *unclipped* face above never builds this.
        let mut indices = GridMesh::shared_indices(shape);
        indices.extend_from_slice(mesh.boundary_indices());
        let index_count = indices.len() as u32;
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label}-grid-indices-{shape:?}-boundary")),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        Self {
            vertex_buffer,
            index_buffer,
            index_count,
            bounds: mesh.bounds().unwrap_or((Vec3::ZERO, Vec3::ZERO)),
            terrain: true,
            pick,
        }
    }
}

/// The two questions [`ObjectStore`] asks of a mesh, answered from the uploaded
/// buffers. Everything else about drawing an object is decided in the pure
/// module, which is what makes it testable.
impl DrawableMesh for GpuMesh {
    fn index_count(&self) -> u32 {
        self.index_count
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        self.bounds
    }
}

/// The two operations on the store that need a `wgpu::Device` or a `GpuMesh`'s
/// CPU copy — everything else about a scene is decided in the pure module.
///
/// **A trait rather than an inherent impl, since `SETUP-3`.** [`ObjectStore`]
/// belongs to `aurora-kernel` now, and Rust does not allow an inherent impl on a
/// type from another package (E0116) — not even through the alias, which defines
/// no new type. The extension trait says exactly what the inherent impl said and
/// costs its callers one `use`: the alternative, a newtype wrapping the store,
/// would have to delegate every method `2.1b` moved out of this file by hand,
/// which is the wrapper that move existed to delete.
///
/// Implemented for `Scene` alone, not for `ObjectStore<M: DrawableMesh>`: both
/// bodies name `GpuMesh`.
pub trait SceneExt {
    /// Nearest object along `ray`, or `None` if it hits nothing. See the impl
    /// below for what space `ray` is in — it is not the camera's.
    ///
    /// `grids` carries, per object in the walk that is a heightfield display,
    /// its [`GridPick`] and model-space placement matrix — the pair the
    /// grid-indexed pick (`TOOL-226`) walks. The pure store cannot name the
    /// document-side solids that pair comes from, so the boundary supplies
    /// it; the impl below states the exact shape. `origin` is the render
    /// origin the flat meshes' retained soups were built against, which the
    /// flat half of the walk converts the ray through. `ray` is in **model**
    /// space (the camera's own) so the grid walk never narrows it.
    fn raycast(
        &self,
        ray: &Ray,
        origin: aurora::kernel::tess::RenderOrigin,
        grids: &dyn Fn(ObjectId) -> Option<(GridPick, glam::DMat4)>,
        tol: &Tolerance,
    ) -> Option<ObjectHit>;
}

impl SceneExt for Scene {
    /// Nearest object along `ray`, or `None` if it hits nothing.
    ///
    /// `ray` is in **model space** — the camera's own space, which
    /// `TOOL-226`'s grid walk needs: a heightfield is picked off its grid,
    /// and the grid lives in model coordinates, so converting the ray into
    /// render space would only have to convert it straight back. The
    /// returned `t` is in model metres — a translation-invariant quantity,
    /// so the flat half's render-space walk below reports the same number
    /// it always has.
    ///
    /// **Two passes, in one walk.** The first pass asks `grids` for each
    /// object's grid-pick geometry: an object that answers is a heightfield
    /// display, and it is walked in model space by
    /// [`aurora::pick::ray_heightfield_grid`] — O(cells the ray crosses),
    /// no retained soup, no [`PickBoundsCache`], the TOOL-226 structural
    /// answer. An object that answers `None` is a flat mesh and falls to
    /// the second pass, which is [`aurora::pick::raycast_cached`] exactly
    /// as `TOOL-124` left it — over the ray converted to render space,
    /// where the flat meshes' retained soups live. The two ranks merge on
    /// `t`: a heightfield hit nearer than a flat hit wins, whichever walk
    /// found it, because both are metres along the same model-space ray
    /// (the render mapping is a translation; `t` is invariant under it).
    ///
    /// The walk is [`ObjectStore::draw_order`] for both halves, so
    /// *pickable* and *drawn* are the same set by construction — `2.3`'s
    /// visibility rule included — and a heightfield object that is hidden
    /// is skipped by the same filter that skips a flat one.
    ///
    /// The grid walk's answers are **bit-identical** to the triangle walk
    /// over the soup it replaces: each crossed cell's two triangles are
    /// tested by the same [`aurora::pick::ray_triangle`], in
    /// [`PickMesh::from_grid`]'s own order, under the same running nearest
    /// bound — asserted in `pick.rs`'s tests at several strides over a
    /// pinned grid, because nothing in this file is compiled by
    /// `cargo test` (D40).
    fn raycast(
        &self,
        ray: &Ray,
        origin: aurora::kernel::tess::RenderOrigin,
        grids: &dyn Fn(ObjectId) -> Option<(GridPick, glam::DMat4)>,
        tol: &Tolerance,
    ) -> Option<ObjectHit> {
        let mut best: Option<ObjectHit> = None;
        let mut nearest = f64::INFINITY;

        // Pass one: the heightfield objects, walked in model space off
        // their grids. `t` is model metres, directly comparable with the
        // flat pass's render-space `t` below.
        for (id, _object, _mesh) in self.draw_order() {
            let Some((grid_pick, model_matrix)) = grids(id) else {
                continue;
            };
            // The grid is model-space, so the *object*'s model-space
            // placement is what moves it — the render origin never enters.
            // A singular placement drops the object, as it does the flat
            // walk (`placed_hit_within`'s own rule).
            let inverse = model_matrix.inverse();
            let Some(local) = Ray::new(
                inverse.transform_point3(ray.origin()),
                inverse.transform_vector3(ray.direction()),
            ) else {
                continue;
            };
            // Model metres per grid-local metre along this ray — 1.0 for
            // the unscaled placements every terrain carries, exact for any.
            let scale = model_matrix.transform_vector3(local.direction()).length();
            if !scale.is_finite() || scale <= 0.0 {
                continue;
            }
            let Some(hit) = aurora::pick::ray_heightfield_grid(
                &local,
                &grid_pick.grid,
                grid_pick.stride,
                grid_pick.flipped,
                tol,
            ) else {
                continue;
            };
            let t = hit.hit().t() * scale;
            if t < nearest {
                nearest = t;
                best = Some(ObjectHit::new(
                    id,
                    hit.triangle(),
                    hit.hit().remapped_for_grid(t),
                ));
            }
        }

        // Pass two: the flat meshes, exactly as `TOOL-124`/`TOOL-208` left
        // them — over the render-space ray, bounded by the best the grids
        // already found.
        let render_ray = Ray::new(origin.to_render(ray.origin()), ray.direction())?;
        if let Some(flat) = aurora::pick::raycast_cached(
            &render_ray,
            self.draw_order().filter_map(|(id, object, mesh)| {
                // A heightfield mesh holds no soup (its pick is the grid,
                // walked above): it answers `None` here and is skipped, as
                // is any object whose mesh carries no pick copy.
                if grids(id).is_some() {
                    return None;
                }
                Some((
                    id,
                    object.placement,
                    mesh.pick.as_ref()?,
                    self.pick_bounds(object.mesh).map(RefCell::borrow_mut),
                ))
            }),
            tol,
        ) {
            if flat.hit().t() < nearest {
                best = Some(flat);
            }
        }
        best
    }
}
