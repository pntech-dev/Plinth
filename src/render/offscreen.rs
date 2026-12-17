//! Headless offscreen 1920x1080 technical illustration PNG renderer (no UI/gizmos).

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, anyhow};
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use super::ViewportPalette;
use super::camera::OrbitCamera;
use super::mesh::{PART_FLAG_HIDDEN, PART_FLAG_SELECTED, PartGpuData, PartInfo, SceneMesh};
use super::pipeline_builders::{
    create_edge_pipeline, create_geom_pipeline, create_target_tex, storage_ro_entry, texture_entry,
    uniform_entry,
};
use crate::project::AssemblyStep;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    light_dir: [f32; 4],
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

/// Offscreen `wgpu` renderer for generating WYSIWYG step illustrations.
pub struct OffscreenStepRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
    geom_pipeline: wgpu::RenderPipeline,
    edge_pipeline: wgpu::RenderPipeline,
    uniform_bind_group: wgpu::BindGroup,
    edge_bind_group: wgpu::BindGroup,
    camera_buffer: wgpu::Buffer,
    parts_buffer: wgpu::Buffer,
    parts_capacity: usize,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    shade_view: wgpu::TextureView,
    normal_id_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    output_tex: wgpu::Texture,
    output_view: wgpu::TextureView,
    staging_buffer: wgpu::Buffer,
}

impl OffscreenStepRenderer {
    /// Initializes offscreen GPU targets and pipelines at `(width, height)`.
    #[must_use]
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        mesh: &SceneMesh,
        palette: ViewportPalette,
        width: u32,
        height: u32,
    ) -> Self {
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

        let pal_uniform = PaletteUniform {
            viewport_bg: palette.viewport_bg,
            part_lit: palette.part_lit,
            part_shaded: palette.part_shaded,
            edge_line: palette.edge_line,
            part_highlight: palette.part_highlight,
        };
        let palette_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("offscreen_palette_buf"),
            contents: bytemuck::bytes_of(&pal_uniform),
            usage: wgpu::BufferUsages::UNIFORM,
        });

        let max_part_id = mesh.parts.iter().map(|p| p.id as usize).max().unwrap_or(0);
        let parts_capacity = (max_part_id + 1).max(256);
        let parts_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("offscreen_parts_buf"),
            size: (parts_capacity * std::mem::size_of::<PartGpuData>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let uniform_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("offscreen_uniform_bgl"),
            entries: &[uniform_entry(0), uniform_entry(1), storage_ro_entry(2)],
        });
        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("offscreen_uniform_bg"),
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
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: parts_buffer.as_entire_binding(),
                },
            ],
        });

        let edge_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("offscreen_edge_bgl"),
            entries: &[
                texture_entry(0, wgpu::TextureSampleType::Float { filterable: false }),
                texture_entry(1, wgpu::TextureSampleType::Float { filterable: false }),
                texture_entry(2, wgpu::TextureSampleType::Depth),
            ],
        });

        let out_format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let geom_pipeline = create_geom_pipeline(&device, &shader, &uniform_bgl);
        let edge_pipeline =
            create_edge_pipeline(&device, &shader, &uniform_bgl, &edge_bgl, out_format);

        let shade_tex = create_target_tex(
            &device,
            "offscreen_shade",
            width,
            height,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::empty(),
        );
        let normal_tex = create_target_tex(
            &device,
            "offscreen_normal",
            width,
            height,
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::empty(),
        );
        let depth_tex = create_target_tex(
            &device,
            "offscreen_depth",
            width,
            height,
            wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::empty(),
        );
        let output_tex = create_target_tex(
            &device,
            "offscreen_output",
            width,
            height,
            out_format,
            wgpu::TextureUsages::COPY_SRC,
        );

        let shade_view = shade_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let normal_id_view = normal_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let output_view = output_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let edge_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("offscreen_edge_bg"),
            layout: &edge_bgl,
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

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("offscreen_vb"),
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("offscreen_ib"),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        let unpadded = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded.div_ceil(align) * align;

        let staging_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("offscreen_staging"),
            size: u64::from(padded_bytes_per_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        Self {
            device,
            queue,
            width,
            height,
            padded_bytes_per_row,
            geom_pipeline,
            edge_pipeline,
            uniform_bind_group,
            edge_bind_group,
            camera_buffer,
            parts_buffer,
            parts_capacity,
            vertex_buffer,
            index_buffer,
            index_count: mesh.indices.len() as u32,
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

        let cam_uniform = CameraUniform {
            view_proj: cam.view_proj_matrix(aspect).to_cols_array_2d(),
            light_dir: [0.55, 0.80, 0.45, 0.0],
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

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("offscreen_step_encoder"),
            });

        self.encode_passes(&mut encoder);

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.output_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.staging_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_bytes_per_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );

        self.queue.submit(Some(encoder.finish()));

        let slice = self.staging_buffer.slice(..);
        let ready = Arc::new(AtomicBool::new(false));
        let ready_flag = Arc::clone(&ready);
        slice.map_async(wgpu::MapMode::Read, move |res| {
            if res.is_ok() {
                ready_flag.store(true, Ordering::Release);
            }
        });
        self.device.poll(wgpu::Maintain::Wait);

        if !ready.load(Ordering::Acquire) {
            return Err(anyhow!("failed to map offscreen staging buffer"));
        }

        let mapped = slice.get_mapped_range();
        let row_bytes = (self.width * 4) as usize;
        let stride = self.padded_bytes_per_row as usize;
        let mut pixels = Vec::with_capacity(row_bytes * (self.height as usize));
        for y in 0..(self.height as usize) {
            let start = y * stride;
            pixels.extend_from_slice(&mapped[start..start + row_bytes]);
        }
        drop(mapped);
        self.staging_buffer.unmap();

        Ok(pixels)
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

    fn encode_passes(&self, encoder: &mut wgpu::CommandEncoder) {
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
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.geom_pipeline);
            pass.set_bind_group(0, &self.uniform_bind_group, &[]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.index_count, 0, 0..1);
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

fn build_step_gpu_parts(step: &AssemblyStep, parts: &[PartInfo]) -> Vec<PartGpuData> {
    let max_id = parts.iter().map(|p| p.id).max().unwrap_or(0) as usize;
    let mut data = vec![PartGpuData::default(); max_id + 1];
    for part in parts {
        let off = step.part_offsets.get(&part.id).copied().unwrap_or_default();
        let mut flags = 0_u32;
        if step.highlighted_part_ids.contains(&part.id) {
            flags |= PART_FLAG_SELECTED;
        }
        if step.hidden_part_ids.contains(&part.id) {
            flags |= PART_FLAG_HIDDEN;
        }
        data[part.id as usize] = PartGpuData {
            offset: [off.dx, off.dy, off.dz],
            flags,
        };
    }
    data
}

fn write_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    let file =
        File::create(path).with_context(|| format!("failed to create PNG {}", path.display()))?;
    let writer = BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut png_writer = encoder
        .write_header()
        .context("failed to write PNG header")?;
    png_writer
        .write_image_data(rgba)
        .context("failed to write PNG pixel data")?;
    Ok(())
}
