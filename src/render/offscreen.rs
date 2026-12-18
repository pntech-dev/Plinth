//! Headless offscreen 1920x1080 technical illustration PNG renderer (no UI/gizmos).

use std::path::Path;

use anyhow::Result;
use wgpu::util::DeviceExt;

use super::ViewportPalette;
use super::camera::OrbitCamera;
use super::culling::Frustum;
use super::instancing::{
    InstancedDrawCmd, PartInstance, PrototypeGroup, build_instanced_scene, collect_instanced_draws,
};
use super::mesh::{PartInfo, SceneMesh};
use super::offscreen_io::{
    build_step_gpu_parts, downsample_rgba, draw_step_overlays_rgba, submit_and_readback_rgba,
    write_rgba_png,
};
use super::pipeline_builders::{
    CameraUniform, PaletteUniform, build_uniform_bg, create_edge_bgl, create_edge_pipeline,
    create_gbuffer_views, create_geom_pipeline, create_target_tex, create_uniform_bgl,
};
use crate::project::AssemblyStep;

/// Offscreen `wgpu` renderer for generating WYSIWYG step illustrations.
pub struct OffscreenStepRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
    supersample: u32,
    palette: ViewportPalette,
    render_width: u32,
    render_height: u32,
    padded_bytes_per_row: u32,
    geom_pipeline: wgpu::RenderPipeline,
    ghost_geom_pipeline: wgpu::RenderPipeline,
    section_cap: super::section_cap::SectionCapPipelines,
    edge_pipeline: wgpu::RenderPipeline,
    uniform_bind_group: wgpu::BindGroup,
    ghost_uniform_bind_group: wgpu::BindGroup,
    edge_bind_group: wgpu::BindGroup,
    camera_buffer: wgpu::Buffer,
    ghost_camera_buffer: wgpu::Buffer,
    parts_buffer: wgpu::Buffer,
    parts_capacity: usize,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    instance_buffer: wgpu::Buffer,
    prototype_groups: Vec<PrototypeGroup>,
    shade_view: wgpu::TextureView,
    normal_id_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    output_tex: wgpu::Texture,
    output_view: wgpu::TextureView,
    staging_buffer: wgpu::Buffer,
}

impl OffscreenStepRenderer {
    /// Initializes offscreen GPU targets and pipelines at `(width, height)` with 1x sampling.
    #[must_use]
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        mesh: &SceneMesh,
        palette: ViewportPalette,
        width: u32,
        height: u32,
    ) -> Self {
        Self::new_supersampled(device, queue, mesh, palette, width, height, 1)
    }

    /// Initializes offscreen GPU targets with `supersample` (e.g. `2` for 2x2 SSAA).
    #[must_use]
    pub fn new_supersampled(
        device: wgpu::Device,
        queue: wgpu::Queue,
        mesh: &SceneMesh,
        palette: ViewportPalette,
        width: u32,
        height: u32,
        supersample: u32,
    ) -> Self {
        let supersample = supersample.max(1);
        let render_width = width * supersample;
        let render_height = height * supersample;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("offscreen_tech_illust_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("tech_illust.wgsl").into()),
        });

        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("offscreen_camera_buf"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ghost_camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("offscreen_ghost_camera_buf"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let pal_uniform = PaletteUniform::from(palette);
        let palette_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("offscreen_palette_buf"),
            contents: bytemuck::bytes_of(&pal_uniform),
            usage: wgpu::BufferUsages::UNIFORM,
        });

        let max_part_id = mesh.parts.iter().map(|p| p.id as usize).max().unwrap_or(0);
        let parts_capacity = (max_part_id + 1).max(256);
        let parts_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("offscreen_parts_buf"),
            size: (parts_capacity * std::mem::size_of::<super::mesh::PartGpuData>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let uniform_bgl = create_uniform_bgl(&device);
        let uniform_bind_group = build_uniform_bg(
            &device,
            &uniform_bgl,
            &camera_buffer,
            &palette_buffer,
            &parts_buffer,
        );
        let ghost_uniform_bind_group = build_uniform_bg(
            &device,
            &uniform_bgl,
            &ghost_camera_buffer,
            &palette_buffer,
            &parts_buffer,
        );

        let edge_bgl = create_edge_bgl(&device);

        let out_format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let geom_pipeline = create_geom_pipeline(&device, &shader, &uniform_bgl, true);
        let ghost_geom_pipeline = create_geom_pipeline(&device, &shader, &uniform_bgl, false);
        let section_cap =
            super::section_cap::SectionCapPipelines::new(&device, &shader, &uniform_bgl);
        let edge_pipeline =
            create_edge_pipeline(&device, &shader, &uniform_bgl, &edge_bgl, out_format);

        let gbuf =
            create_gbuffer_views(&device, &edge_bgl, render_width, render_height, "offscreen");
        let output_tex = create_target_tex(
            &device,
            "offscreen_output",
            render_width,
            render_height,
            out_format,
            wgpu::TextureUsages::COPY_SRC,
        );

        let shade_view = gbuf.shade_view;
        let normal_id_view = gbuf.normal_id_view;
        let depth_view = gbuf.depth_view;
        let output_view = output_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let edge_bind_group = gbuf.edge_bind_group;

        let instanced = build_instanced_scene(mesh);
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("offscreen_vb"),
            contents: bytemuck::cast_slice(&instanced.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("offscreen_ib"),
            contents: bytemuck::cast_slice(&instanced.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let inst_cap = (mesh.parts.len() * 2).max(256);
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("offscreen_inst_buf"),
            size: (inst_cap * std::mem::size_of::<PartInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let unpadded = render_width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded.div_ceil(align) * align;

        let staging_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("offscreen_staging"),
            size: u64::from(padded_bytes_per_row) * u64::from(render_height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        Self {
            device,
            queue,
            width,
            height,
            supersample,
            palette,
            render_width,
            render_height,
            padded_bytes_per_row,
            geom_pipeline,
            ghost_geom_pipeline,
            section_cap,
            edge_pipeline,
            uniform_bind_group,
            ghost_uniform_bind_group,
            edge_bind_group,
            camera_buffer,
            ghost_camera_buffer,
            parts_buffer,
            parts_capacity,
            vertex_buffer,
            index_buffer,
            instance_buffer,
            prototype_groups: instanced.groups,
            shade_view,
            normal_id_view,
            depth_view,
            output_tex,
            output_view,
            staging_buffer,
        }
    }

    /// Renders a single [`AssemblyStep`] into a tight RGBA byte buffer (`width * height * 4`).
    pub fn render_step_to_rgba(&self, step: &AssemblyStep, parts: &[PartInfo]) -> Result<Vec<u8>> {
        let mut cam = OrbitCamera::default();
        cam.set_from_eye_target(step.camera.eye, step.camera.target, step.camera.fov_deg);
        let aspect = (self.width as f32) / (self.height.max(1) as f32);

        let section_plane = step.section.map(|s| s.to_gpu_vec4()).unwrap_or([0.0; 4]);
        let view_proj = cam.view_proj_matrix(aspect);
        let cam_uniform = CameraUniform {
            view_proj: view_proj.to_cols_array_2d(),
            light_dir: [0.55, 0.80, 0.45, 0.0],
            section_plane,
        };
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&cam_uniform));

        let parts_data = build_step_gpu_parts(step, parts);
        let count = parts_data.len().min(self.parts_capacity);
        if count > 0 {
            self.queue.write_buffer(
                &self.parts_buffer,
                0,
                bytemuck::cast_slice(&parts_data[..count]),
            );
        }

        let frustum = Frustum::from_view_proj(view_proj);
        let (instances, solid_cmds, ghost_cmds) =
            collect_instanced_draws(&self.prototype_groups, &parts_data, &frustum);
        if !instances.is_empty() {
            self.queue
                .write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(&instances));
        }
        if !ghost_cmds.is_empty() {
            let ghost_cam = CameraUniform {
                view_proj: view_proj.to_cols_array_2d(),
                light_dir: [0.55, 0.80, 0.45, 1.0],
                section_plane,
            };
            self.queue
                .write_buffer(&self.ghost_camera_buffer, 0, bytemuck::bytes_of(&ghost_cam));
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("offscreen_step_encoder"),
            });

        let section_active =
            section_plane[0].abs() + section_plane[1].abs() + section_plane[2].abs() > 0.5;
        self.encode_passes(&mut encoder, &solid_cmds, &ghost_cmds, section_active);

        let mut raw_pixels = submit_and_readback_rgba(
            &self.device,
            &self.queue,
            encoder,
            &self.output_tex,
            &self.staging_buffer,
            self.render_width,
            self.render_height,
            self.padded_bytes_per_row,
        )?;

        draw_step_overlays_rgba(
            &mut raw_pixels,
            self.render_width,
            self.render_height,
            self.supersample,
            step,
            parts,
            view_proj,
            &self.palette,
        );

        if self.supersample <= 1 {
            Ok(raw_pixels)
        } else {
            Ok(downsample_rgba(
                &raw_pixels,
                self.width,
                self.height,
                self.supersample,
            ))
        }
    }

    /// Renders a single [`AssemblyStep`] to an RGBA PNG file on disk.
    pub fn render_step_to_png(
        &self,
        step: &AssemblyStep,
        parts: &[PartInfo],
        out_png_path: &Path,
    ) -> Result<()> {
        let pixels = self.render_step_to_rgba(step, parts)?;
        write_rgba_png(out_png_path, self.width, self.height, &pixels)
    }

    fn encode_passes(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        solid_cmds: &[InstancedDrawCmd],
        ghost_cmds: &[InstancedDrawCmd],
        section_active: bool,
    ) {
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("offscreen_geom_pass"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &self.shade_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &self.normal_id_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Discard,
                    }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.geom_pipeline);
            pass.set_bind_group(0, &self.uniform_bind_group, &[]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            for cmd in solid_cmds {
                pass.draw_indexed(cmd.index_range.clone(), 0, cmd.instance_range.clone());
            }
            if section_active {
                self.section_cap.encode(&mut pass, solid_cmds);
            }
            if !ghost_cmds.is_empty() {
                pass.set_pipeline(&self.ghost_geom_pipeline);
                pass.set_bind_group(0, &self.ghost_uniform_bind_group, &[]);
                for cmd in ghost_cmds {
                    pass.draw_indexed(cmd.index_range.clone(), 0, cmd.instance_range.clone());
                }
            }
        }

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("offscreen_edge_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.output_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.edge_pipeline);
            pass.set_bind_group(0, &self.uniform_bind_group, &[]);
            pass.set_bind_group(1, &self.edge_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
