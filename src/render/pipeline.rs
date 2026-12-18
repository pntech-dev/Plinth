//! `wgpu` two-pass technical illustration and `R32Uint` GPU picking pipeline.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, ScreenDescriptor};
use egui::PaintCallbackInfo;
use glam::Mat4;
use wgpu::util::DeviceExt;

use super::ViewportPalette;
use super::culling::Frustum;
use super::instancing::{
    PartInstance, PrototypeGroup, build_instanced_scene, collect_instanced_draws,
};
use super::mesh::{PartGpuData, SceneMesh};
use super::picking::{encode_geom_pass, run_picking_readback};
use super::pipeline_builders::{
    CameraUniform, PaletteUniform, build_uniform_bg, create_edge_bgl, create_edge_pipeline,
    create_gbuffer_views, create_geom_pipeline, create_pick_pipeline, create_target_tex,
    create_uniform_bgl,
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
    pub(super) ghost_geom_pipeline: wgpu::RenderPipeline,
    pub(super) section_cap: super::section_cap::SectionCapPipelines,
    edge_pipeline: wgpu::RenderPipeline,
    pub(super) pick_pipeline: wgpu::RenderPipeline,
    pub(super) uniform_bind_group: wgpu::BindGroup,
    pub(super) ghost_uniform_bind_group: wgpu::BindGroup,
    edge_bind_group_layout: wgpu::BindGroupLayout,
    camera_buffer: wgpu::Buffer,
    ghost_camera_buffer: wgpu::Buffer,
    palette_buffer: wgpu::Buffer,
    uniform_bgl: wgpu::BindGroupLayout,
    parts_buffer: wgpu::Buffer,
    parts_capacity: usize,
    pub(super) pick_staging: wgpu::Buffer,
    pub(super) vertex_buffer: wgpu::Buffer,
    pub(super) index_buffer: wgpu::Buffer,
    pub(super) instance_buffer: wgpu::Buffer,
    instance_capacity: usize,
    prototype_groups: Vec<PrototypeGroup>,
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
        let ghost_camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ghost_camera_uniform_buffer"),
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

        let uniform_bgl = create_uniform_bgl(device);
        let uniform_bind_group = build_uniform_bg(
            device,
            &uniform_bgl,
            &camera_buffer,
            &palette_buffer,
            &parts_buffer,
        );
        let ghost_uniform_bind_group = build_uniform_bg(
            device,
            &uniform_bgl,
            &ghost_camera_buffer,
            &palette_buffer,
            &parts_buffer,
        );

        let edge_bgl = create_edge_bgl(device);

        let geom_pipeline = create_geom_pipeline(device, &illust_shader, &uniform_bgl, true);
        let ghost_geom_pipeline = create_geom_pipeline(device, &illust_shader, &uniform_bgl, false);
        let section_cap =
            super::section_cap::SectionCapPipelines::new(device, &illust_shader, &uniform_bgl);
        let edge_pipeline = create_edge_pipeline(
            device,
            &illust_shader,
            &uniform_bgl,
            &edge_bgl,
            target_format,
        );
        let pick_pipeline = create_pick_pipeline(device, &pick_shader, &uniform_bgl);

        let instanced = build_instanced_scene(mesh);
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene_vertex_buffer"),
            contents: bytemuck::cast_slice(&instanced.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene_index_buffer"),
            contents: bytemuck::cast_slice(&instanced.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let instance_capacity = (mesh.parts.len() * 2).max(256);
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene_instance_buffer"),
            size: (instance_capacity * std::mem::size_of::<PartInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            geom_pipeline,
            ghost_geom_pipeline,
            section_cap,
            edge_pipeline,
            pick_pipeline,
            uniform_bind_group,
            ghost_uniform_bind_group,
            edge_bind_group_layout: edge_bgl,
            camera_buffer,
            ghost_camera_buffer,
            palette_buffer,
            uniform_bgl,
            parts_buffer,
            parts_capacity,
            pick_staging,
            vertex_buffer,
            index_buffer,
            instance_buffer,
            instance_capacity,
            prototype_groups: instanced.groups,
            targets: None,
        }
    }

    /// Replaces GPU vertex/index buffers with a newly loaded scene mesh.
    pub fn upload_mesh(&mut self, device: &wgpu::Device, mesh: &SceneMesh) {
        let instanced = build_instanced_scene(mesh);
        self.vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene_vertex_buffer"),
            contents: bytemuck::cast_slice(&instanced.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        self.index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene_index_buffer"),
            contents: bytemuck::cast_slice(&instanced.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        self.prototype_groups = instanced.groups;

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
            self.ghost_uniform_bind_group = build_uniform_bg(
                device,
                &self.uniform_bgl,
                &self.ghost_camera_buffer,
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

        let gbuf = create_gbuffer_views(device, &self.edge_bind_group_layout, w, h, "gbuffer");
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

        let pick_view = pick_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let pick_depth_view = pick_depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        self.targets = Some(OffscreenTargets {
            width: w,
            height: h,
            shade_view: gbuf.shade_view,
            normal_id_view: gbuf.normal_id_view,
            depth_view: gbuf.depth_view,
            pick_tex,
            pick_view,
            pick_depth_view,
            edge_bind_group: gbuf.edge_bind_group,
        });
    }
}

/// Per-frame `egui_wgpu` callback payload for rendering and GPU picking.
pub struct ViewportCallback {
    pub view_proj: Mat4,
    pub palette: ViewportPalette,
    pub shaded_mode: bool,
    pub section_plane: [f32; 4],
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
            light_dir: [0.55, 0.80, 0.45, if self.shaded_mode { 2.0 } else { 0.0 }],
            section_plane: self.section_plane,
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

        let frustum = Frustum::from_view_proj(self.view_proj);
        let (instances, solid_cmds, ghost_cmds) =
            collect_instanced_draws(&res.prototype_groups, &self.parts_data, &frustum);
        if instances.len() > res.instance_capacity {
            res.instance_capacity = instances.len().next_power_of_two();
            res.instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("scene_instance_buffer"),
                size: (res.instance_capacity * std::mem::size_of::<PartInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !instances.is_empty() {
            queue.write_buffer(&res.instance_buffer, 0, bytemuck::cast_slice(&instances));
        }
        if !ghost_cmds.is_empty() {
            let ghost_cam = CameraUniform {
                view_proj: self.view_proj.to_cols_array_2d(),
                light_dir: [0.55, 0.80, 0.45, 1.0],
                section_plane: self.section_plane,
            };
            queue.write_buffer(&res.ghost_camera_buffer, 0, bytemuck::bytes_of(&ghost_cam));
        }

        if let Some(t) = &res.targets {
            let section_active = self.section_plane[0].abs()
                + self.section_plane[1].abs()
                + self.section_plane[2].abs()
                > 0.5;
            encode_geom_pass(
                egui_encoder,
                res,
                t,
                &solid_cmds,
                &ghost_cmds,
                section_active,
            );

            if let Some([cx, cy]) = self.cursor_px
                && cx < t.width
                && cy < t.height
            {
                let id = run_picking_readback(device, queue, res, t, &solid_cmds, cx, cy);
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
