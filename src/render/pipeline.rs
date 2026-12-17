//! `wgpu` two-pass technical illustration pipeline integrated with `eframe`/`egui_wgpu`.

use bytemuck::{Pod, Zeroable};
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, ScreenDescriptor};
use egui::PaintCallbackInfo;
use glam::Mat4;
use wgpu::util::DeviceExt;

use super::ViewportPalette;
use super::mesh::{SceneMesh, Vertex};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    light_dir: [f32; 4],
    active_part_id: u32,
    _pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PaletteUniform {
    viewport_bg: [f32; 4],
    part_lit: [f32; 4],
    part_shaded: [f32; 4],
    edge_line: [f32; 4],
    part_highlight: [f32; 4],
}

impl From<ViewportPalette> for PaletteUniform {
    fn from(p: ViewportPalette) -> Self {
        Self {
            viewport_bg: p.viewport_bg,
            part_lit: p.part_lit,
            part_shaded: p.part_shaded,
            edge_line: p.edge_line,
            part_highlight: p.part_highlight,
        }
    }
}

struct GBufferTargets {
    width: u32,
    height: u32,
    shade_view: wgpu::TextureView,
    normal_id_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    edge_bind_group: wgpu::BindGroup,
}

/// Persistent GPU resources for the technical illustration viewport.
pub struct TechIllustResources {
    geom_pipeline: wgpu::RenderPipeline,
    edge_pipeline: wgpu::RenderPipeline,
    uniform_bind_group: wgpu::BindGroup,
    edge_bind_group_layout: wgpu::BindGroupLayout,
    camera_buffer: wgpu::Buffer,
    palette_buffer: wgpu::Buffer,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    gbuffer: Option<GBufferTargets>,
}

impl TechIllustResources {
    /// Creates pipelines and uploads the initial static scene mesh to GPU memory.
    pub fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        mesh: &SceneMesh,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tech_illust_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("tech_illust.wgsl").into()),
        });

        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera_uniform_buffer"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let palette_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("palette_uniform_buffer"),
            size: std::mem::size_of::<PaletteUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let uniform_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tech_illust_uniform_bgl"),
            entries: &[uniform_entry(0), uniform_entry(1)],
        });

        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tech_illust_uniform_bg"),
            layout: &uniform_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: palette_buffer.as_entire_binding(),
                },
            ],
        });

        let edge_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tech_illust_edge_bgl"),
            entries: &[
                texture_entry(0, wgpu::TextureSampleType::Float { filterable: false }),
                texture_entry(1, wgpu::TextureSampleType::Float { filterable: false }),
                texture_entry(2, wgpu::TextureSampleType::Depth),
            ],
        });

        let geom_pipeline = create_geom_pipeline(device, &shader, &uniform_bgl);
        let edge_pipeline =
            create_edge_pipeline(device, &shader, &uniform_bgl, &edge_bgl, target_format);

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene_vertex_buffer"),
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene_index_buffer"),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        Self {
            geom_pipeline,
            edge_pipeline,
            uniform_bind_group,
            edge_bind_group_layout: edge_bgl,
            camera_buffer,
            palette_buffer,
            vertex_buffer,
            index_buffer,
            index_count: mesh.indices.len() as u32,
            gbuffer: None,
        }
    }

    fn ensure_gbuffer(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if let Some(gb) = &self.gbuffer
            && gb.width == w
            && gb.height == h
        {
            return;
        }

        let shade_tex = create_target_tex(
            device,
            "gbuffer_shade",
            w,
            h,
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let normal_tex = create_target_tex(
            device,
            "gbuffer_normal_id",
            w,
            h,
            wgpu::TextureFormat::Rgba16Float,
        );
        let depth_tex = create_target_tex(
            device,
            "gbuffer_depth",
            w,
            h,
            wgpu::TextureFormat::Depth32Float,
        );

        let shade_view = shade_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let normal_id_view = normal_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let edge_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tech_illust_edge_bg"),
            layout: &self.edge_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&shade_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&normal_id_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&depth_view),
                },
            ],
        });

        self.gbuffer = Some(GBufferTargets {
            width: w,
            height: h,
            shade_view,
            normal_id_view,
            depth_view,
            edge_bind_group,
        });
    }
}

/// Per-frame `egui_wgpu` callback payload for rendering the 3D viewport.
pub struct ViewportCallback {
    pub view_proj: Mat4,
    pub palette: ViewportPalette,
    pub active_part_id: u32,
    pub viewport_size_px: [u32; 2],
}

impl CallbackTrait for ViewportCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &ScreenDescriptor,
        egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(res) = callback_resources.get_mut::<TechIllustResources>() else {
            return Vec::new();
        };

        res.ensure_gbuffer(device, self.viewport_size_px[0], self.viewport_size_px[1]);

        let cam_uniform = CameraUniform {
            view_proj: self.view_proj.to_cols_array_2d(),
            light_dir: [0.55, 0.80, 0.45, 0.0],
            active_part_id: self.active_part_id,
            _pad: [0; 3],
        };
        queue.write_buffer(&res.camera_buffer, 0, bytemuck::bytes_of(&cam_uniform));

        let pal_uniform = PaletteUniform::from(self.palette);
        queue.write_buffer(&res.palette_buffer, 0, bytemuck::bytes_of(&pal_uniform));

        if let Some(gb) = &res.gbuffer {
            let mut pass = egui_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tech_illust_geom_pass"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &gb.shade_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &gb.normal_id_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &gb.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            pass.set_pipeline(&res.geom_pipeline);
            pass.set_bind_group(0, &res.uniform_bind_group, &[]);
            pass.set_vertex_buffer(0, res.vertex_buffer.slice(..));
            pass.set_index_buffer(res.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..res.index_count, 0, 0..1);
        }

        Vec::new()
    }

    fn paint(
        &self,
        _info: PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let Some(res) = callback_resources.get::<TechIllustResources>() else {
            return;
        };
        let Some(gb) = &res.gbuffer else {
            return;
        };

        render_pass.set_pipeline(&res.edge_pipeline);
        render_pass.set_bind_group(0, &res.uniform_bind_group, &[]);
        render_pass.set_bind_group(1, &gb.edge_bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

/// Registers GPU render resources inside `eframe`'s `wgpu` render state.
pub fn init_renderer(render_state: &egui_wgpu::RenderState, mesh: &SceneMesh) {
    let res = TechIllustResources::new(&render_state.device, render_state.target_format, mesh);
    render_state.renderer.write().callback_resources.insert(res);
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn texture_entry(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn create_target_tex(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn create_geom_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    uniform_bgl: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("tech_illust_geom_layout"),
        bind_group_layouts: &[uniform_bgl],
        push_constant_ranges: &[],
    });

    let vertex_attrs = [
        wgpu::VertexAttribute {
            offset: 0,
            shader_location: 0,
            format: wgpu::VertexFormat::Float32x3,
        },
        wgpu::VertexAttribute {
            offset: 12,
            shader_location: 1,
            format: wgpu::VertexFormat::Float32x3,
        },
        wgpu::VertexAttribute {
            offset: 24,
            shader_location: 2,
            format: wgpu::VertexFormat::Uint32,
        },
    ];

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("tech_illust_geom_pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_geom"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &vertex_attrs,
            }],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_geom"),
            targets: &[
                Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                }),
            ],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

fn create_edge_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    uniform_bgl: &wgpu::BindGroupLayout,
    edge_bgl: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("tech_illust_edge_layout"),
        bind_group_layouts: &[uniform_bgl, edge_bgl],
        push_constant_ranges: &[],
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("tech_illust_edge_pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_edge"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_edge"),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}
