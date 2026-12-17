//! `wgpu` two-pass technical illustration and `R32Uint` GPU picking pipeline.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, ScreenDescriptor};
use egui::PaintCallbackInfo;
use glam::Mat4;
use wgpu::util::DeviceExt;

use super::ViewportPalette;
use super::mesh::{PartGpuData, SceneMesh};
use super::picking::{encode_geom_pass, run_picking_readback};
use super::pipeline_builders::{
    CameraUniform, PaletteUniform, create_edge_pipeline, create_geom_pipeline,
    create_pick_pipeline, create_target_tex, storage_ro_entry, texture_entry, uniform_entry,
};

const MAX_PARTS_CAPACITY: usize = 256;

pub(super) struct OffscreenTargets {
    pub width: u32,
    pub height: u32,
    pub shade_view: wgpu::TextureView,
    pub normal_id_view: wgpu::TextureView,
    pub depth_view: wgpu::TextureView,
    pub pick_tex: wgpu::Texture,
    pub pick_view: wgpu::TextureView,
    pub pick_depth_view: wgpu::TextureView,
    pub edge_bind_group: wgpu::BindGroup,
}

/// Persistent GPU resources for technical illustration and picking.
pub struct TechIllustResources {
    pub(super) geom_pipeline: wgpu::RenderPipeline,
    edge_pipeline: wgpu::RenderPipeline,
    pub(super) pick_pipeline: wgpu::RenderPipeline,
    pub(super) uniform_bind_group: wgpu::BindGroup,
    edge_bind_group_layout: wgpu::BindGroupLayout,
    camera_buffer: wgpu::Buffer,
    palette_buffer: wgpu::Buffer,
    uniform_bgl: wgpu::BindGroupLayout,
    parts_buffer: wgpu::Buffer,
    parts_capacity: usize,
    pub(super) pick_staging: wgpu::Buffer,
    pub(super) vertex_buffer: wgpu::Buffer,
    pub(super) index_buffer: wgpu::Buffer,
    pub(super) index_count: u32,
    targets: Option<OffscreenTargets>,
}

impl TechIllustResources {
    /// Creates pipelines and uploads the initial static scene mesh to GPU memory.
    pub fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        mesh: &SceneMesh,
    ) -> Self {
        let illust_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tech_illust_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("tech_illust.wgsl").into()),
        });
        let pick_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("picking_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("picking.wgsl").into()),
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
        let parts_capacity = MAX_PARTS_CAPACITY.max(mesh.parts.len() + 1);
        let parts_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("parts_storage_buffer"),
            size: (parts_capacity * std::mem::size_of::<PartGpuData>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pick_staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pick_staging_buffer"),
            size: wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let uniform_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tech_illust_uniform_bgl"),
            entries: &[uniform_entry(0), uniform_entry(1), storage_ro_entry(2)],
        });
        let uniform_bind_group = build_uniform_bg(
            device,
            &uniform_bgl,
            &camera_buffer,
            &palette_buffer,
            &parts_buffer,
        );

        let edge_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tech_illust_edge_bgl"),
            entries: &[
                texture_entry(0, wgpu::TextureSampleType::Float { filterable: false }),
                texture_entry(1, wgpu::TextureSampleType::Float { filterable: false }),
                texture_entry(2, wgpu::TextureSampleType::Depth),
            ],
        });

        let geom_pipeline = create_geom_pipeline(device, &illust_shader, &uniform_bgl);
        let edge_pipeline = create_edge_pipeline(
            device,
            &illust_shader,
            &uniform_bgl,
            &edge_bgl,
            target_format,
        );
        let pick_pipeline = create_pick_pipeline(device, &pick_shader, &uniform_bgl);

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
            pick_pipeline,
            uniform_bind_group,
            edge_bind_group_layout: edge_bgl,
            camera_buffer,
            palette_buffer,
            uniform_bgl,
            parts_buffer,
            parts_capacity,
            pick_staging,
            vertex_buffer,
            index_buffer,
            index_count: mesh.indices.len() as u32,
            targets: None,
        }
    }

    /// Replaces GPU vertex/index buffers with a newly loaded scene mesh.
    pub fn upload_mesh(&mut self, device: &wgpu::Device, mesh: &SceneMesh) {
        self.vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene_vertex_buffer"),
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        self.index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene_index_buffer"),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        self.index_count = mesh.indices.len() as u32;

        let max_part_id = mesh.parts.iter().map(|p| p.id as usize).max().unwrap_or(0);
        if max_part_id + 1 > self.parts_capacity {
            self.parts_capacity = (max_part_id + 1).next_power_of_two();
            self.parts_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("parts_storage_buffer"),
                size: (self.parts_capacity * std::mem::size_of::<PartGpuData>()) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.uniform_bind_group = build_uniform_bg(
                device,
                &self.uniform_bgl,
                &self.camera_buffer,
                &self.palette_buffer,
                &self.parts_buffer,
            );
        }
    }

    fn ensure_targets(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if let Some(t) = &self.targets
            && t.width == w
            && t.height == h
        {
            return;
        }

        let shade_tex = create_target_tex(
            device,
            "gbuffer_shade",
            w,
            h,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::empty(),
        );
        let normal_tex = create_target_tex(
            device,
            "gbuffer_normal_id",
            w,
            h,
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::empty(),
        );
        let depth_tex = create_target_tex(
            device,
            "gbuffer_depth",
            w,
            h,
            wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::empty(),
        );
        let pick_tex = create_target_tex(
            device,
            "picking_id",
            w,
            h,
            wgpu::TextureFormat::R32Uint,
            wgpu::TextureUsages::COPY_SRC,
        );
        let pick_depth_tex = create_target_tex(
            device,
            "picking_depth",
            w,
            h,
            wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::empty(),
        );

        let shade_view = shade_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let normal_id_view = normal_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let pick_view = pick_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let pick_depth_view = pick_depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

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

        self.targets = Some(OffscreenTargets {
            width: w,
            height: h,
            shade_view,
            normal_id_view,
            depth_view,
            pick_tex,
            pick_view,
            pick_depth_view,
            edge_bind_group,
        });
    }
}

fn build_uniform_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    camera_buffer: &wgpu::Buffer,
    palette_buffer: &wgpu::Buffer,
    parts_buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("tech_illust_uniform_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: palette_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: parts_buffer.as_entire_binding(),
            },
        ],
    })
}

/// Per-frame `egui_wgpu` callback payload for rendering and GPU picking.
pub struct ViewportCallback {
    pub view_proj: Mat4,
    pub palette: ViewportPalette,
    pub parts_data: Arc<Vec<PartGpuData>>,
    pub viewport_size_px: [u32; 2],
    pub cursor_px: Option<[u32; 2]>,
    pub hovered_part_out: Arc<AtomicU32>,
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

        res.ensure_targets(device, self.viewport_size_px[0], self.viewport_size_px[1]);

        let cam_uniform = CameraUniform {
            view_proj: self.view_proj.to_cols_array_2d(),
            light_dir: [0.55, 0.80, 0.45, 0.0],
        };
        queue.write_buffer(&res.camera_buffer, 0, bytemuck::bytes_of(&cam_uniform));

        let pal_uniform = PaletteUniform::from(self.palette);
        queue.write_buffer(&res.palette_buffer, 0, bytemuck::bytes_of(&pal_uniform));

        let part_count = self.parts_data.len().min(res.parts_capacity);
        if part_count > 0 {
            queue.write_buffer(
                &res.parts_buffer,
                0,
                bytemuck::cast_slice(&self.parts_data[..part_count]),
            );
        }

        if let Some(t) = &res.targets {
            encode_geom_pass(egui_encoder, res, t);

            if let Some([cx, cy]) = self.cursor_px
                && cx < t.width
                && cy < t.height
            {
                let id = run_picking_readback(device, queue, res, t, cx, cy);
                self.hovered_part_out.store(id, Ordering::Relaxed);
            } else {
                self.hovered_part_out.store(0, Ordering::Relaxed);
            }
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
        let Some(t) = &res.targets else {
            return;
        };

        render_pass.set_pipeline(&res.edge_pipeline);
        render_pass.set_bind_group(0, &res.uniform_bind_group, &[]);
        render_pass.set_bind_group(1, &t.edge_bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

/// Registers GPU render resources inside `eframe`'s `wgpu` render state.
pub fn init_renderer(render_state: &egui_wgpu::RenderState, mesh: &SceneMesh) {
    let res = TechIllustResources::new(&render_state.device, render_state.target_format, mesh);
    render_state.renderer.write().callback_resources.insert(res);
}

/// Uploads a newly loaded scene mesh into existing GPU render resources.
pub fn upload_scene_mesh(render_state: &egui_wgpu::RenderState, mesh: &SceneMesh) {
    if let Some(res) = render_state
        .renderer
        .write()
        .callback_resources
        .get_mut::<TechIllustResources>()
    {
        res.upload_mesh(&render_state.device, mesh);
    }
}
