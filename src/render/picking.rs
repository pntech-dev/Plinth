//! Geometry pass and `R32Uint` 1x1 GPU picking readback helpers.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::instancing::InstancedDrawCmd;
use super::pipeline::{OffscreenTargets, TechIllustResources};

pub(super) fn encode_geom_pass(
    encoder: &mut wgpu::CommandEncoder,
    res: &TechIllustResources,
    t: &OffscreenTargets,
    solid_cmds: &[InstancedDrawCmd],
    ghost_cmds: &[InstancedDrawCmd],
    section_active: bool,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("tech_illust_geom_pass"),
        color_attachments: &[
            Some(wgpu::RenderPassColorAttachment {
                view: &t.shade_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            }),
            Some(wgpu::RenderPassColorAttachment {
                view: &t.normal_id_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            }),
        ],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: &t.depth_view,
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

    pass.set_pipeline(&res.geom_pipeline);
    pass.set_bind_group(0, &res.uniform_bind_group, &[]);
    pass.set_vertex_buffer(0, res.vertex_buffer.slice(..));
    pass.set_vertex_buffer(1, res.instance_buffer.slice(..));
    pass.set_index_buffer(res.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
    for cmd in solid_cmds {
        pass.draw_indexed(cmd.index_range.clone(), 0, cmd.instance_range.clone());
    }

    if section_active {
        res.section_cap.encode(&mut pass, solid_cmds);
    }

    if !ghost_cmds.is_empty() {
        pass.set_pipeline(&res.ghost_geom_pipeline);
        pass.set_bind_group(0, &res.ghost_uniform_bind_group, &[]);
        for cmd in ghost_cmds {
            pass.draw_indexed(cmd.index_range.clone(), 0, cmd.instance_range.clone());
        }
    }
}

pub(super) fn run_picking_readback(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    res: &TechIllustResources,
    t: &OffscreenTargets,
    solid_cmds: &[InstancedDrawCmd],
    cx: u32,
    cy: u32,
) -> u32 {
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("picking_encoder"),
    });

    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("picking_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &t.pick_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &t.pick_depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        pass.set_pipeline(&res.pick_pipeline);
        pass.set_bind_group(0, &res.uniform_bind_group, &[]);
        pass.set_vertex_buffer(0, res.vertex_buffer.slice(..));
        pass.set_vertex_buffer(1, res.instance_buffer.slice(..));
        pass.set_index_buffer(res.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        for cmd in solid_cmds {
            pass.draw_indexed(cmd.index_range.clone(), 0, cmd.instance_range.clone());
        }
    }

    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &t.pick_tex,
            mip_level: 0,
            origin: wgpu::Origin3d { x: cx, y: cy, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &res.pick_staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT),
                rows_per_image: Some(1),
            },
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );

    queue.submit(Some(encoder.finish()));

    let slice = res.pick_staging.slice(0..4);
    let ready = Arc::new(AtomicBool::new(false));
    let ready_flag = Arc::clone(&ready);
    slice.map_async(wgpu::MapMode::Read, move |result| {
        if result.is_ok() {
            ready_flag.store(true, Ordering::Release);
        }
    });
    device.poll(wgpu::Maintain::Wait);

    let mut picked = 0_u32;
    if ready.load(Ordering::Acquire) {
        let view = slice.get_mapped_range();
        if view.len() >= 4 {
            picked = u32::from_le_bytes([view[0], view[1], view[2], view[3]]);
        }
        drop(view);
        res.pick_staging.unmap();
    }
    picked
}
