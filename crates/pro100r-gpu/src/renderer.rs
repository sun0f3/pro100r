//! The P1 renderer: a real `RenderScene` drawn into an offscreen target with
//! reversed depth, then blitted into egui's pass.
//!
//! Depth is reversed (the projection maps near to 1 and far to 0, the buffer
//! is cleared to 0, and opaque depth tests compare with `Greater`). Opaque
//! faces are biased away from the eye so grid lines and panel edges are not
//! buried; translucent decals are biased toward the eye.

use std::mem::size_of;

use bytemuck::{Pod, Zeroable};
use pro100r_core::decor;
use pro100r_core::geometry::Vec3;
use pro100r_core::scene::render::RenderScene;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CubeVertex {
    position: [f32; 3],
    normal: [f32; 3],
}

/// A room surface, a line or a decal: a world position and an sRGB colour.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FlatVertex {
    position: [f32; 3],
    color: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuPanelInstance {
    center: [f32; 3],
    half: [f32; 3],
    color: [u8; 4],
    flags: u32,
    axes: u32,
    decor: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuLineInstance {
    from: [f32; 3],
    to: [f32; 3],
    color: [u8; 4],
    width: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    light: [f32; 4],
    selection: [f32; 4],
    selection_fill: [f32; 4],
    viewport: [f32; 4],
    tile: [f32; 4],
}

/// Pushing opaque faces away from the eye (reversed depth: smaller is farther).
const FACE_BIAS: wgpu::DepthBiasState = wgpu::DepthBiasState {
    constant: -8,
    slope_scale: -1.0,
    clamp: 0.0,
};

/// Pulling translucent decals toward the eye.
const DECAL_BIAS: wgpu::DepthBiasState = wgpu::DepthBiasState {
    constant: 8,
    slope_scale: 1.0,
    clamp: 0.0,
};

const CUBE_VERTEX_COUNT: u32 = 36;

/// A growable vertex buffer; reallocates only when the frame outgrows it.
struct DynamicBuffer {
    buffer: wgpu::Buffer,
    capacity: u64,
    usage: wgpu::BufferUsages,
}

impl DynamicBuffer {
    fn new(device: &wgpu::Device, label: &str, usage: wgpu::BufferUsages) -> Self {
        let capacity = 256;
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: capacity,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            capacity,
            usage,
        }
    }

    fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if bytes.len() as u64 > self.capacity {
            self.capacity = (bytes.len() as u64).next_power_of_two();
            self.buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pro100r-gpu dynamic"),
                size: self.capacity,
                usage: self.usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        queue.write_buffer(&self.buffer, 0, bytes);
    }
}

struct Targets {
    size: [u32; 2],
    color: wgpu::Texture,
    color_view: wgpu::TextureView,
    msaa_view: Option<wgpu::TextureView>,
    depth_view: wgpu::TextureView,
    blit_bind_group: wgpu::BindGroup,
}

/// The renderer. It owns every wgpu object but the device/queue handles, which
/// are cloned from `egui_wgpu::RenderState`.
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target_format: wgpu::TextureFormat,
    samples: u32,

    uniform: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,
    _decor_texture: wgpu::Texture,
    decor_bind_group: wgpu::BindGroup,
    cube: wgpu::Buffer,
    room_buffer: DynamicBuffer,
    instance_buffer: DynamicBuffer,
    line_buffer: DynamicBuffer,
    decal_buffer: DynamicBuffer,
    contact_buffer: DynamicBuffer,
    contact_rim_buffer: DynamicBuffer,

    panel_pipeline: wgpu::RenderPipeline,
    room_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    decal_pipeline: wgpu::RenderPipeline,
    contact_fill_pipeline: wgpu::RenderPipeline,
    contact_rim_pipeline: wgpu::RenderPipeline,
    blit_pipeline: wgpu::RenderPipeline,
    blit_bind_group_layout: wgpu::BindGroupLayout,
    blit_sampler: wgpu::Sampler,

    targets: Option<Targets>,
}

impl Renderer {
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        target_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let samples = samples.max(1);

        let uniform_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("pro100r-gpu uniform"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("pro100r-gpu uniforms"),
            contents: bytemuck::bytes_of(&Uniforms::zeroed()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pro100r-gpu uniforms"),
            layout: &uniform_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let decor_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("pro100r-gpu decor"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
        let mips = decor::wood_mip_chain();
        let decor_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pro100r-gpu wood"),
            size: wgpu::Extent3d {
                width: mips[0].0,
                height: mips[0].0,
                depth_or_array_layers: 1,
            },
            mip_level_count: mips.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, (side, data)) in mips.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &decor_texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(side * 4),
                    rows_per_image: Some(*side),
                },
                wgpu::Extent3d {
                    width: *side,
                    height: *side,
                    depth_or_array_layers: 1,
                },
            );
        }
        let decor_view = decor_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let decor_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("pro100r-gpu wood"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            lod_min_clamp: 0.0,
            lod_max_clamp: 32.0,
            compare: None,
            anisotropy_clamp: 8,
            border_color: None,
        });
        let decor_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pro100r-gpu decor"),
            layout: &decor_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&decor_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&decor_sampler),
                },
            ],
        });
        let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pro100r-gpu scene"),
            bind_group_layouts: &[&uniform_bind_group_layout, &decor_bind_group_layout],
            push_constant_ranges: &[],
        });

        let cube = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("pro100r-gpu cube"),
            contents: bytemuck::cast_slice(&cube_vertices()),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let panel_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pro100r-gpu panel"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/panel.wgsl").into()),
        });
        let flat_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pro100r-gpu flat"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/flat.wgsl").into()),
        });
        let line_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pro100r-gpu lines"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/line.wgsl").into()),
        });

        let panel_pipeline = scene_pipeline(
            &device,
            &scene_layout,
            ScenePipeline {
                label: "pro100r-gpu panel",
                module: &panel_module,
                vertex_entry: "vs",
                fragment_entry: "fs",
                buffers: &[cube_layout(), instance_layout()],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull: Some(wgpu::Face::Back),
                compare: wgpu::CompareFunction::Greater,
                depth_write: true,
                bias: FACE_BIAS,
                blend: None,
                format: target_format,
                samples,
            },
        );
        let room_pipeline = scene_pipeline(
            &device,
            &scene_layout,
            ScenePipeline {
                label: "pro100r-gpu room",
                module: &flat_module,
                vertex_entry: "vs",
                fragment_entry: "fs",
                buffers: &[flat_layout()],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull: None,
                compare: wgpu::CompareFunction::Greater,
                depth_write: true,
                bias: FACE_BIAS,
                blend: None,
                format: target_format,
                samples,
            },
        );
        let line_pipeline = scene_pipeline(
            &device,
            &scene_layout,
            ScenePipeline {
                label: "pro100r-gpu lines",
                module: &line_module,
                vertex_entry: "vs",
                fragment_entry: "fs",
                buffers: &[line_instance_layout()],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull: None,
                compare: wgpu::CompareFunction::GreaterEqual,
                depth_write: false,
                bias: DECAL_BIAS,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                format: target_format,
                samples,
            },
        );
        let decal_pipeline = scene_pipeline(
            &device,
            &scene_layout,
            ScenePipeline {
                label: "pro100r-gpu decals",
                module: &flat_module,
                vertex_entry: "vs",
                fragment_entry: "fs",
                buffers: &[flat_layout()],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull: None,
                compare: wgpu::CompareFunction::GreaterEqual,
                depth_write: false,
                bias: DECAL_BIAS,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                format: target_format,
                samples,
            },
        );

        let contact_fill_pipeline = scene_pipeline(
            &device,
            &scene_layout,
            ScenePipeline {
                label: "pro100r-gpu contact fill",
                module: &flat_module,
                vertex_entry: "vs",
                fragment_entry: "fs",
                buffers: &[flat_layout()],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull: None,
                compare: wgpu::CompareFunction::Always,
                depth_write: false,
                bias: wgpu::DepthBiasState::default(),
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                format: target_format,
                samples,
            },
        );
        let contact_rim_pipeline = scene_pipeline(
            &device,
            &scene_layout,
            ScenePipeline {
                label: "pro100r-gpu contact rim",
                module: &line_module,
                vertex_entry: "vs",
                fragment_entry: "fs",
                buffers: &[line_instance_layout()],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull: None,
                compare: wgpu::CompareFunction::Always,
                depth_write: false,
                bias: wgpu::DepthBiasState::default(),
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                format: target_format,
                samples,
            },
        );

        let blit_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pro100r-gpu blit"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/blit.wgsl").into()),
        });
        let blit_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("pro100r-gpu blit"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
        let blit_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pro100r-gpu blit"),
            bind_group_layouts: &[&blit_bind_group_layout],
            push_constant_ranges: &[],
        });
        let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pro100r-gpu blit"),
            layout: Some(&blit_layout),
            vertex: wgpu::VertexState {
                module: &blit_module,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &blit_module,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview: None,
            cache: None,
        });
        let blit_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("pro100r-gpu blit"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            lod_min_clamp: 0.0,
            lod_max_clamp: 0.0,
            compare: None,
            anisotropy_clamp: 1,
            border_color: None,
        });

        Self {
            target_format,
            samples,
            uniform,
            uniform_bind_group,
            _decor_texture: decor_texture,
            decor_bind_group,
            cube,
            room_buffer: DynamicBuffer::new(
                &device,
                "pro100r-gpu room",
                wgpu::BufferUsages::VERTEX,
            ),
            instance_buffer: DynamicBuffer::new(
                &device,
                "pro100r-gpu instances",
                wgpu::BufferUsages::VERTEX,
            ),
            line_buffer: DynamicBuffer::new(
                &device,
                "pro100r-gpu lines",
                wgpu::BufferUsages::VERTEX,
            ),
            decal_buffer: DynamicBuffer::new(
                &device,
                "pro100r-gpu decals",
                wgpu::BufferUsages::VERTEX,
            ),
            contact_buffer: DynamicBuffer::new(
                &device,
                "pro100r-gpu contact fill",
                wgpu::BufferUsages::VERTEX,
            ),
            contact_rim_buffer: DynamicBuffer::new(
                &device,
                "pro100r-gpu contact rim",
                wgpu::BufferUsages::VERTEX,
            ),
            panel_pipeline,
            room_pipeline,
            line_pipeline,
            decal_pipeline,
            contact_fill_pipeline,
            contact_rim_pipeline,
            blit_pipeline,
            blit_bind_group_layout,
            blit_sampler,
            targets: None,
            device,
            queue,
        }
    }

    pub const fn sample_count(&self) -> u32 {
        self.samples
    }

    pub fn size(&self) -> Option<[u32; 2]> {
        self.targets.as_ref().map(|targets| targets.size)
    }

    pub fn color_texture(&self) -> Option<&wgpu::Texture> {
        self.targets.as_ref().map(|targets| &targets.color)
    }

    /// Encodes one scene pass into `encoder`.
    pub fn render(
        &mut self,
        scene: &RenderScene,
        encoder: &mut wgpu::CommandEncoder,
        size: [u32; 2],
        pixels_per_point: f32,
    ) {
        let max = self.device.limits().max_texture_dimension_2d;
        let size = [size[0].clamp(1, max), size[1].clamp(1, max)];
        self.ensure_targets(size);

        let ppp = pixels_per_point.max(0.1);
        let logical = [size[0] as f32 / ppp, size[1] as f32 / ppp];
        let aspect = size[0] as f32 / size[1] as f32;
        let view_proj = reversed(
            scene
                .camera
                .view_projection(f64::from(aspect), &scene.bounds)
                .to_f32(),
        );
        let eye = scene.camera.position();
        let uniforms = Uniforms {
            view_proj,
            eye: [eye.x as f32, eye.y as f32, eye.z as f32, 1.0],
            light: [0.3, -0.3, 1.0, 0.0],
            selection: scene.selection,
            selection_fill: selection_fill(scene.selection, room_color(scene)),
            viewport: [logical[0], logical[1], 0.0, 0.0],
            tile: [decor::TILE_MM[0], decor::TILE_MM[1], 0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniforms));

        let mut room = Vec::with_capacity(scene.room.len() * 6);
        for quad in &scene.room {
            push_quad(&mut room, quad.corners, quad.color);
        }
        let panels: Vec<GpuPanelInstance> = scene
            .panels
            .iter()
            .map(|panel| GpuPanelInstance {
                center: panel.center,
                half: panel.half,
                color: panel.color,
                flags: panel.flags,
                axes: u32::from(panel.length_axis) | (u32::from(panel.width_axis) << 2),
                decor: u32::from(panel.decor),
            })
            .collect();
        let perspective = !scene.camera.is_orthographic();
        let forward = scene.camera.view_direction();
        let near = scene.camera.clip(&scene.bounds).0 + 0.01;
        let mut lines = Vec::with_capacity(scene.lines.len());
        for line in &scene.lines {
            let from = world(line.from);
            let to = world(line.to);
            let (from, to) = if perspective {
                match clip_near(from, to, eye, forward, near) {
                    Some(clipped) => clipped,
                    None => continue,
                }
            } else {
                (from, to)
            };
            lines.push(GpuLineInstance {
                from: f32_vec(from),
                to: f32_vec(to),
                color: line.color,
                width: line.width,
            });
        }
        let mut decals = Vec::with_capacity(scene.decals.len() * 6);
        for quad in &scene.decals {
            push_quad(&mut decals, quad.corners, quad.color);
        }

        let mut contact_fill = Vec::with_capacity(scene.contacts.len() * 6);
        let mut contact_rim = Vec::with_capacity(scene.contacts.len() * 4);
        for contact in &scene.contacts {
            push_quad(&mut contact_fill, contact.corners, contact.fill);
            for (from, to) in quad_edges(contact.corners) {
                let (from, to) = if perspective {
                    match clip_near(from, to, eye, forward, near) {
                        Some(clipped) => clipped,
                        None => continue,
                    }
                } else {
                    (from, to)
                };
                contact_rim.push(GpuLineInstance {
                    from: f32_vec(from),
                    to: f32_vec(to),
                    color: contact.rim,
                    width: contact.rim_width,
                });
            }
        }

        self.room_buffer
            .write(&self.device, &self.queue, bytemuck::cast_slice(&room));
        self.instance_buffer
            .write(&self.device, &self.queue, bytemuck::cast_slice(&panels));
        self.line_buffer
            .write(&self.device, &self.queue, bytemuck::cast_slice(&lines));
        self.decal_buffer
            .write(&self.device, &self.queue, bytemuck::cast_slice(&decals));
        self.contact_buffer.write(
            &self.device,
            &self.queue,
            bytemuck::cast_slice(&contact_fill),
        );
        self.contact_rim_buffer.write(
            &self.device,
            &self.queue,
            bytemuck::cast_slice(&contact_rim),
        );

        let Some(targets) = self.targets.as_ref() else {
            return;
        };
        let background = scene.background;
        let (view, resolve) = match targets.msaa_view.as_ref() {
            Some(msaa) => (msaa, Some(&targets.color_view)),
            None => (&targets.color_view, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("pro100r-gpu scene pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: f64::from(background[0]) / 255.0,
                        g: f64::from(background[1]) / 255.0,
                        b: f64::from(background[2]) / 255.0,
                        a: f64::from(background[3]) / 255.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_bind_group(0, &self.uniform_bind_group, &[]);
        pass.set_bind_group(1, &self.decor_bind_group, &[]);

        if !room.is_empty() {
            pass.set_pipeline(&self.room_pipeline);
            pass.set_vertex_buffer(0, self.room_buffer.buffer.slice(..));
            pass.draw(0..room.len() as u32, 0..1);
        }
        if !panels.is_empty() {
            pass.set_pipeline(&self.panel_pipeline);
            pass.set_vertex_buffer(0, self.cube.slice(..));
            pass.set_vertex_buffer(1, self.instance_buffer.buffer.slice(..));
            pass.draw(0..CUBE_VERTEX_COUNT, 0..panels.len() as u32);
        }
        if !decals.is_empty() {
            pass.set_pipeline(&self.decal_pipeline);
            pass.set_vertex_buffer(0, self.decal_buffer.buffer.slice(..));
            pass.draw(0..decals.len() as u32, 0..1);
        }
        if !lines.is_empty() {
            pass.set_pipeline(&self.line_pipeline);
            pass.set_vertex_buffer(0, self.line_buffer.buffer.slice(..));
            pass.draw(0..6, 0..lines.len() as u32);
        }
        // Contact patches are always-on-top: depth Always, no depth write.
        if !contact_fill.is_empty() {
            pass.set_pipeline(&self.contact_fill_pipeline);
            pass.set_vertex_buffer(0, self.contact_buffer.buffer.slice(..));
            pass.draw(0..contact_fill.len() as u32, 0..1);
        }
        if !contact_rim.is_empty() {
            pass.set_pipeline(&self.contact_rim_pipeline);
            pass.set_vertex_buffer(0, self.contact_rim_buffer.buffer.slice(..));
            pass.draw(0..6, 0..contact_rim.len() as u32);
        }
    }

    /// Draws the resolved scene into egui's pass. egui has already set the
    /// viewport to the callback rectangle.
    pub fn paint(&self, pass: &mut wgpu::RenderPass<'static>, _info: &egui::PaintCallbackInfo) {
        let Some(targets) = self.targets.as_ref() else {
            return;
        };
        pass.set_pipeline(&self.blit_pipeline);
        pass.set_bind_group(0, &targets.blit_bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn ensure_targets(&mut self, size: [u32; 2]) {
        if self
            .targets
            .as_ref()
            .is_some_and(|targets| targets.size == size)
        {
            return;
        }
        let color = create_texture(
            &self.device,
            "pro100r-gpu color",
            size,
            self.target_format,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
        let depth = create_texture(
            &self.device,
            "pro100r-gpu depth",
            size,
            wgpu::TextureFormat::Depth32Float,
            self.samples,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let msaa_view = (self.samples > 1).then(|| {
            create_texture(
                &self.device,
                "pro100r-gpu msaa",
                size,
                self.target_format,
                self.samples,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            )
            .create_view(&wgpu::TextureViewDescriptor::default())
        });
        let blit_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pro100r-gpu blit"),
            layout: &self.blit_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.blit_sampler),
                },
            ],
        });
        self.targets = Some(Targets {
            size,
            color,
            color_view,
            msaa_view,
            depth_view,
            blit_bind_group,
        });
    }
}

struct ScenePipeline<'a> {
    label: &'static str,
    module: &'a wgpu::ShaderModule,
    vertex_entry: &'static str,
    fragment_entry: &'static str,
    buffers: &'a [wgpu::VertexBufferLayout<'a>],
    topology: wgpu::PrimitiveTopology,
    cull: Option<wgpu::Face>,
    compare: wgpu::CompareFunction,
    depth_write: bool,
    bias: wgpu::DepthBiasState,
    blend: Option<wgpu::BlendState>,
    format: wgpu::TextureFormat,
    samples: u32,
}

fn scene_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    spec: ScenePipeline<'_>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(spec.label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: spec.module,
            entry_point: Some(spec.vertex_entry),
            buffers: spec.buffers,
            compilation_options: Default::default(),
        },
        primitive: wgpu::PrimitiveState {
            topology: spec.topology,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: spec.cull,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: spec.depth_write,
            depth_compare: spec.compare,
            stencil: wgpu::StencilState::default(),
            bias: spec.bias,
        }),
        multisample: wgpu::MultisampleState {
            count: spec.samples,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: spec.module,
            entry_point: Some(spec.fragment_entry),
            targets: &[Some(wgpu::ColorTargetState {
                format: spec.format,
                blend: spec.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        multiview: None,
        cache: None,
    })
}

fn create_texture(
    device: &wgpu::Device,
    label: &'static str,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    sample_count: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn cube_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
    wgpu::VertexBufferLayout {
        array_stride: size_of::<CubeVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRS,
    }
}

fn instance_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
        2 => Float32x3, 3 => Float32x3, 4 => Unorm8x4, 5 => Uint32, 6 => Uint32, 7 => Uint32
    ];
    wgpu::VertexBufferLayout {
        array_stride: size_of::<GpuPanelInstance>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &ATTRS,
    }
}

fn flat_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];
    wgpu::VertexBufferLayout {
        array_stride: size_of::<FlatVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRS,
    }
}

fn quad_edges(corners: [Vec3; 4]) -> [(Vec3, Vec3); 4] {
    [
        (corners[0], corners[1]),
        (corners[1], corners[2]),
        (corners[2], corners[3]),
        (corners[3], corners[0]),
    ]
}

fn line_instance_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Float32];
    wgpu::VertexBufferLayout {
        array_stride: size_of::<GpuLineInstance>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &ATTRS,
    }
}

fn world(point: [f32; 3]) -> Vec3 {
    Vec3::new(
        f64::from(point[0]),
        f64::from(point[1]),
        f64::from(point[2]),
    )
}

/// Clips a perspective segment against the camera's near plane so the
/// screen-space quad expansion never divides by a non-positive `w`.
fn clip_near(from: Vec3, to: Vec3, eye: Vec3, forward: Vec3, near: f64) -> Option<(Vec3, Vec3)> {
    let depth_from = (from - eye).dot(forward);
    let depth_to = (to - eye).dot(forward);
    if depth_from <= near && depth_to <= near {
        return None;
    }
    let cut = |a: Vec3, b: Vec3, da: f64, db: f64| {
        let t = ((near - da) / (db - da)).clamp(0.0, 1.0);
        a + (b - a) * t
    };
    if depth_from <= near {
        return Some((cut(from, to, depth_from, depth_to), to));
    }
    if depth_to <= near {
        return Some((from, cut(to, from, depth_to, depth_from)));
    }
    Some((from, to))
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(value: f32) -> f32 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// egui's `Color32::from_rgba_unmultiplied` premultiplies in linear space and
/// stores gamma bytes. Reproduce the final tone of a selection fill over the
/// room.
fn selection_fill(selection: [f32; 4], room: [f32; 4]) -> [f32; 4] {
    let alpha = selection[3].clamp(0.0, 1.0);
    let mut out = [1.0_f32; 4];
    for (slot, (&value, &base)) in out
        .iter_mut()
        .zip(selection.iter().zip(room.iter()))
        .take(3)
    {
        let premultiplied = linear_to_srgb(srgb_to_linear(value) * alpha);
        *slot = (premultiplied + base * (1.0 - alpha)).clamp(0.0, 1.0);
    }
    out
}

/// The room colour the selection is blended over, taken from the scene's own
/// first room quad (the palette is chosen when the scene is built).
fn room_color(scene: &RenderScene) -> [f32; 4] {
    let quad = scene
        .room
        .first()
        .map_or([0xed, 0xed, 0xe6, 0xff], |quad| quad.color);
    [
        f32::from(quad[0]) / 255.0,
        f32::from(quad[1]) / 255.0,
        f32::from(quad[2]) / 255.0,
        1.0,
    ]
}

fn reversed(vp: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    vp.map(|column| [column[0], column[1], column[3] - column[2], column[3]])
}

fn f32_vec(value: pro100r_core::geometry::Vec3) -> [f32; 3] {
    [value.x as f32, value.y as f32, value.z as f32]
}

fn push_quad(
    out: &mut Vec<FlatVertex>,
    corners: [pro100r_core::geometry::Vec3; 4],
    color: [u8; 4],
) {
    let points = corners.map(f32_vec);
    for index in [0, 1, 2, 0, 2, 3] {
        out.push(FlatVertex {
            position: points[index],
            color,
        });
    }
}

fn cube_vertices() -> Vec<CubeVertex> {
    const FACE_BASIS: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
    ];
    let mut out = Vec::with_capacity(CUBE_VERTEX_COUNT as usize);
    for (normal, tangent, bitangent) in FACE_BASIS {
        let center = normal;
        let corner = |su: f32, sv: f32| CubeVertex {
            position: [
                center[0] + tangent[0] * su + bitangent[0] * sv,
                center[1] + tangent[1] * su + bitangent[1] * sv,
                center[2] + tangent[2] * su + bitangent[2] * sv,
            ],
            normal,
        };
        let corners = [
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ];
        for index in [0, 1, 2, 0, 2, 3] {
            out.push(corners[index]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_clipping_keeps_the_front_part() {
        let eye = Vec3::ZERO;
        let forward = Vec3::new(0.0, 1.0, 0.0);
        let (from, to) = clip_near(
            Vec3::new(0.0, -5.0, 0.0),
            Vec3::new(0.0, 20.0, 0.0),
            eye,
            forward,
            10.0,
        )
        .expect("the segment crosses the near plane");
        assert!((from.y - 10.0).abs() < 1e-9, "cut at the near plane");
        assert_eq!(to.y, 20.0);
    }

    #[test]
    fn near_clipping_drops_a_segment_entirely_behind() {
        assert!(clip_near(
            Vec3::new(0.0, -5.0, 0.0),
            Vec3::new(0.0, -1.0, 0.0),
            Vec3::ZERO,
            Vec3::new(0.0, 1.0, 0.0),
            10.0,
        )
        .is_none());
    }

    #[test]
    fn near_clipping_keeps_a_front_segment_unchanged() {
        let (from, to) = clip_near(
            Vec3::new(0.0, 20.0, 0.0),
            Vec3::new(0.0, 30.0, 0.0),
            Vec3::ZERO,
            Vec3::new(0.0, 1.0, 0.0),
            10.0,
        )
        .expect("a front segment");
        assert_eq!((from.y, to.y), (20.0, 30.0));
    }
}
