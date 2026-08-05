//! WebGPU renderer. Owns the surface, the depth and multisample targets, and
//! the mesh/grid pipelines.
//!
//! Notable choices:
//! * A real **depth buffer** — mandatory once more than one solid is on screen.
//! * **4x MSAA** with a resolve to the surface, since unantialiased edges look
//!   unacceptable in architectural views. Falls back to 1x if unsupported.
//! * Per-object uniforms via a **dynamic-offset** uniform buffer.

use glam::{Mat4, Vec3};
use web_sys::HtmlCanvasElement;

use crate::camera::OrbitCamera;
use crate::geometry::primitives;
use crate::scene::{vertex_layout, GpuMesh, Scene};
use crate::uniforms::{align_to, Globals, ObjectData};

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const PREFERRED_SAMPLE_COUNT: u32 = 4;
/// Half-extent of the ground plane the grid is drawn on, in metres.
const GROUND_HALF_EXTENT: f32 = 2_000.0;
/// Grid line spacing: 1 m minor, 10 m major.
const GRID_MINOR_M: f32 = 1.0;
const GRID_MAJOR_M: f32 = 10.0;
/// How many objects the per-object uniform buffer can hold before it grows.
const INITIAL_OBJECT_CAPACITY: u64 = 256;

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,

    sample_count: u32,
    depth_view: wgpu::TextureView,
    /// `None` when MSAA is unavailable and we render straight to the surface.
    msaa_view: Option<wgpu::TextureView>,

    mesh_pipeline: wgpu::RenderPipeline,
    grid_pipeline: wgpu::RenderPipeline,

    globals_buffer: wgpu::Buffer,
    globals_bind_group: wgpu::BindGroup,

    object_buffer: wgpu::Buffer,
    object_bind_group: wgpu::BindGroup,
    object_bind_group_layout: wgpu::BindGroupLayout,
    object_stride: u64,
    object_capacity: u64,

    /// Ground quad carrying the procedural grid.
    ground: GpuMesh,
}

impl Renderer {
    pub async fn new(canvas: HtmlCanvasElement) -> Result<Self, String> {
        let width = canvas.width().max(1);
        let height = canvas.height().max(1);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| format!("create_surface failed: {e}"))?;

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                ..Default::default()
            })
            .await
            .map_err(|e| format!("request_adapter failed: {e}"))?;

        // Use the full WebGPU default limits rather than the WebGL2 downlevel
        // set: the latter zeroes every compute and storage-buffer limit, which
        // would rule out GPU compute entirely.
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("aurora-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                experimental_features: wgpu::ExperimentalFeatures::default(),
                memory_hints: wgpu::MemoryHints::default(),
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(|e| format!("request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let sample_count = if adapter
            .get_texture_format_features(format)
            .flags
            .sample_count_supported(PREFERRED_SAMPLE_COUNT)
        {
            PREFERRED_SAMPLE_COUNT
        } else {
            log::warn!("aurora: {PREFERRED_SAMPLE_COUNT}x MSAA unsupported, falling back to 1x");
            1
        };

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Srgb,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let depth_view = create_depth_view(&device, width, height, sample_count);
        let msaa_view = create_msaa_view(&device, format, width, height, sample_count);

        // --- Bind group 0: per-frame globals ---
        let globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aurora-globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aurora-globals-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("aurora-globals-bind-group"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buffer.as_entire_binding(),
            }],
        });

        // --- Bind group 1: per-object, addressed by dynamic offset ---
        let object_stride = align_to(
            std::mem::size_of::<ObjectData>() as u64,
            device.limits().min_uniform_buffer_offset_alignment as u64,
        );

        let object_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("aurora-object-layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<ObjectData>() as u64
                        ),
                    },
                    count: None,
                }],
            });

        let (object_buffer, object_bind_group) = create_object_buffer(
            &device,
            &object_bind_group_layout,
            object_stride,
            INITIAL_OBJECT_CAPACITY,
        );

        // --- Pipelines ---
        let mesh_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aurora-mesh-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/mesh.wgsl").into()),
        });
        let grid_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aurora-grid-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/grid.wgsl").into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aurora-pipeline-layout"),
            bind_group_layouts: &[Some(&globals_layout), Some(&object_bind_group_layout)],
            immediate_size: 0,
        });

        let mesh_pipeline = create_pipeline(
            &device,
            "aurora-mesh-pipeline",
            &pipeline_layout,
            &mesh_shader,
            format,
            sample_count,
            // Opaque: write depth, cull backfaces.
            PipelineOptions {
                blend: Some(wgpu::BlendState::REPLACE),
                depth_write: true,
                cull_back: true,
            },
        );

        let grid_pipeline = create_pipeline(
            &device,
            "aurora-grid-pipeline",
            &pipeline_layout,
            &grid_shader,
            format,
            sample_count,
            // Blended overlay: depth-tested so solids occlude it, but it must
            // not write depth. Double-sided so it is visible from below.
            PipelineOptions {
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                depth_write: false,
                cull_back: false,
            },
        );

        let ground = GpuMesh::upload(
            &device,
            "aurora-ground",
            &primitives::ground_quad(GROUND_HALF_EXTENT),
        );

        Ok(Self {
            surface,
            device,
            queue,
            config,
            sample_count,
            depth_view,
            msaa_view,
            mesh_pipeline,
            grid_pipeline,
            globals_buffer,
            globals_bind_group,
            object_buffer,
            object_bind_group,
            object_bind_group_layout,
            object_stride,
            object_capacity: INITIAL_OBJECT_CAPACITY,
            ground,
        })
    }

    pub fn aspect(&self) -> f32 {
        self.config.width as f32 / self.config.height.max(1) as f32
    }

    /// Reconfigure the surface and rebuild size-dependent attachments. Without
    /// this the surface config goes stale after any canvas resize and the view
    /// never recovers.
    pub fn resize(&mut self, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if width == self.config.width && height == self.config.height {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth_view = create_depth_view(&self.device, width, height, self.sample_count);
        self.msaa_view = create_msaa_view(
            &self.device,
            self.config.format,
            width,
            height,
            self.sample_count,
        );
    }

    /// Grow the per-object uniform buffer when the scene outgrows it.
    fn ensure_object_capacity(&mut self, needed: u64) {
        if needed <= self.object_capacity {
            return;
        }
        let capacity = needed.next_power_of_two();
        let (buffer, bind_group) = create_object_buffer(
            &self.device,
            &self.object_bind_group_layout,
            self.object_stride,
            capacity,
        );
        self.object_buffer = buffer;
        self.object_bind_group = bind_group;
        self.object_capacity = capacity;
    }

    /// Draw one frame.
    pub fn render(&mut self, scene: &Scene, camera: &OrbitCamera) -> Result<(), RenderError> {
        let aspect = self.aspect();

        // Ground quad occupies slot 0; scene objects follow.
        let object_count = scene.objects.len() as u64 + 1;
        self.ensure_object_capacity(object_count);

        let globals = Globals::new(
            camera.view_projection(aspect),
            camera.eye(),
            // Key light from above and to one side.
            Vec3::new(0.35, -0.55, 0.75),
            [
                GRID_MINOR_M,
                GRID_MAJOR_M,
                camera.distance * 4.0,
                camera.distance * 14.0,
            ],
        );
        self.queue
            .write_buffer(&self.globals_buffer, 0, bytemuck::bytes_of(&globals));

        // Slot 0: the ground plane, identity transform.
        self.queue.write_buffer(
            &self.object_buffer,
            0,
            bytemuck::bytes_of(&ObjectData::new(Mat4::IDENTITY, [1.0; 4])),
        );
        for (i, object) in scene.objects.iter().enumerate() {
            let offset = (i as u64 + 1) * self.object_stride;
            self.queue.write_buffer(
                &self.object_buffer,
                offset,
                bytemuck::bytes_of(&ObjectData::new(object.transform, object.color)),
            );
        }

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            // Transient: skip this frame.
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(())
            }
            // Reconfigure with the *current* config, then skip.
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Lost => return Err(RenderError::SurfaceLost),
            wgpu::CurrentSurfaceTexture::Validation => return Err(RenderError::Validation),
        };

        let surface_view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("aurora-encoder"),
            });

        {
            // With MSAA we render into the multisampled target and resolve into
            // the surface; without it we draw to the surface directly.
            let (target_view, resolve_target) = match &self.msaa_view {
                Some(msaa) => (msaa, Some(&surface_view)),
                None => (&surface_view, None),
            };

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aurora-main-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.043,
                            g: 0.047,
                            b: 0.063,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            pass.set_bind_group(0, &self.globals_bind_group, &[]);

            // Opaque solids first so the blended grid can depth-test against them.
            pass.set_pipeline(&self.mesh_pipeline);
            for (i, object) in scene.objects.iter().enumerate() {
                let Some(mesh) = scene.meshes.get(object.mesh_id) else {
                    continue;
                };
                if mesh.index_count == 0 {
                    continue;
                }
                let offset = ((i as u64 + 1) * self.object_stride) as u32;
                pass.set_bind_group(1, &self.object_bind_group, &[offset]);
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }

            // Ground grid last: alpha-blended, no depth write.
            pass.set_pipeline(&self.grid_pipeline);
            pass.set_bind_group(1, &self.object_bind_group, &[0]);
            pass.set_vertex_buffer(0, self.ground.vertex_buffer.slice(..));
            pass.set_index_buffer(
                self.ground.index_buffer.slice(..),
                wgpu::IndexFormat::Uint32,
            );
            pass.draw_indexed(0..self.ground.index_count, 0, 0..1);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        // `Queue::present` is required: dropping a `SurfaceTexture` discards it.
        self.queue.present(frame);
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderError {
    SurfaceLost,
    Validation,
}

impl core::fmt::Display for RenderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::SurfaceLost => write!(f, "surface lost"),
            Self::Validation => write!(f, "surface validation error"),
        }
    }
}

struct PipelineOptions {
    blend: Option<wgpu::BlendState>,
    depth_write: bool,
    cull_back: bool,
}

fn create_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    sample_count: u32,
    options: PipelineOptions,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: &[Some(vertex_layout())],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: options.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: if options.cull_back {
                Some(wgpu::Face::Back)
            } else {
                None
            },
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            // `format` is a depth format, so both of these must be `Some`.
            // The grid keeps depth *testing* (Less) while disabling depth
            // writes, so solids occlude it but it never occludes them.
            depth_write_enabled: Some(options.depth_write),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}

fn create_depth_view(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    sample_count: u32,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("aurora-depth"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn create_msaa_view(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
    sample_count: u32,
) -> Option<wgpu::TextureView> {
    if sample_count <= 1 {
        return None;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("aurora-msaa-color"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    Some(texture.create_view(&wgpu::TextureViewDescriptor::default()))
}

fn create_object_buffer(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    stride: u64,
    capacity: u64,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("aurora-objects"),
        size: stride * capacity,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("aurora-object-bind-group"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size: wgpu::BufferSize::new(std::mem::size_of::<ObjectData>() as u64),
            }),
        }],
    });
    (buffer, bind_group)
}
