//! Step GPU buffer packing, RGBA downsampling, and PNG file output helpers.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, anyhow};
use glam::{Mat4, Vec3};

use super::ViewportPalette;
use super::gizmo;
use super::mesh::{PART_FLAG_HIDDEN, PART_FLAG_SELECTED, PartGpuData, PartInfo};
use crate::project::AssemblyStep;

pub(super) fn build_step_gpu_parts(step: &AssemblyStep, parts: &[PartInfo]) -> Vec<PartGpuData> {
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

#[allow(clippy::too_many_arguments)]
pub(super) fn submit_and_readback_rgba(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut encoder: wgpu::CommandEncoder,
    output_tex: &wgpu::Texture,
    staging_buffer: &wgpu::Buffer,
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
) -> Result<Vec<u8>> {
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: output_tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: staging_buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));

    let slice = staging_buffer.slice(..);
    let ready = Arc::new(AtomicBool::new(false));
    let ready_flag = Arc::clone(&ready);
    slice.map_async(wgpu::MapMode::Read, move |res| {
        if res.is_ok() {
            ready_flag.store(true, Ordering::Release);
        }
    });
    device.poll(wgpu::Maintain::Wait);

    if !ready.load(Ordering::Acquire) {
        return Err(anyhow!("failed to map offscreen staging buffer"));
    }

    let mapped = slice.get_mapped_range();
    let row_bytes = (width * 4) as usize;
    let stride = padded_bytes_per_row as usize;
    let mut raw_pixels = Vec::with_capacity(row_bytes * (height as usize));
    for y in 0..(height as usize) {
        let start = y * stride;
        raw_pixels.extend_from_slice(&mapped[start..start + row_bytes]);
    }
    drop(mapped);
    staging_buffer.unmap();
    Ok(raw_pixels)
}

pub(super) fn write_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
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

pub(super) fn downsample_rgba(src: &[u8], dst_w: u32, dst_h: u32, factor: u32) -> Vec<u8> {
    let src_w = (dst_w * factor) as usize;
    let f = factor as usize;
    let samples = (f * f) as u32;
    let mut dst = vec![0_u8; (dst_w * dst_h * 4) as usize];

    for y in 0..(dst_h as usize) {
        for x in 0..(dst_w as usize) {
            let mut sum = [0_u32; 4];
            for sy in 0..f {
                let row = (y * f + sy) * src_w;
                for sx in 0..f {
                    let idx = (row + x * f + sx) * 4;
                    for c in 0..4 {
                        sum[c] += u32::from(src[idx + c]);
                    }
                }
            }
            let out_idx = (y * (dst_w as usize) + x) * 4;
            for c in 0..4 {
                dst[out_idx + c] = (sum[c] / samples) as u8;
            }
        }
    }
    dst
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_step_overlays_rgba(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    supersample: u32,
    step: &AssemblyStep,
    parts: &[PartInfo],
    view_proj: Mat4,
    palette: &ViewportPalette,
) {
    draw_explode_lines_rgba(
        rgba,
        width,
        height,
        supersample,
        step,
        parts,
        view_proj,
        palette,
    );
    draw_callouts_rgba(rgba, width, height, supersample, step, view_proj, palette);
}

#[allow(clippy::too_many_arguments)]
fn draw_explode_lines_rgba(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    supersample: u32,
    step: &AssemblyStep,
    parts: &[PartInfo],
    view_proj: Mat4,
    palette: &ViewportPalette,
) {
    if step.part_offsets.is_empty() {
        return;
    }
    let rect_size = [width as f32, height as f32];
    let scale = supersample.max(1) as f32;
    let dash_px = 8.0 * scale;
    let gap_px = 5.0 * scale;
    let thickness = supersample.max(1) as i32;

    let edge_rgba = rgba_from_linear(palette.edge_line);
    let hl_rgba = rgba_from_linear(palette.part_highlight);

    for part in parts {
        if step.hidden_part_ids.contains(&part.id) {
            continue;
        }
        let Some(off) = step.part_offsets.get(&part.id) else {
            continue;
        };
        let delta = Vec3::new(off.dx, off.dy, off.dz);
        if delta.length() < 0.5 {
            continue;
        }
        let Some(p0) = gizmo::project_point(part.center, view_proj, [0.0, 0.0], rect_size) else {
            continue;
        };
        let Some(p1) = gizmo::project_point(part.center + delta, view_proj, [0.0, 0.0], rect_size)
        else {
            continue;
        };

        let col = if step.highlighted_part_ids.contains(&part.id) {
            hl_rgba
        } else {
            edge_rgba
        };
        rasterize_dashed_segment(rgba, width, height, p0, p1, dash_px, gap_px, thickness, col);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_callouts_rgba(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    supersample: u32,
    step: &AssemblyStep,
    view_proj: Mat4,
    palette: &ViewportPalette,
) {
    if step.callouts.is_empty() {
        return;
    }
    let w = width as f32;
    let h = height as f32;
    let scale = supersample.max(1) as f32;
    let thickness = (1.25 * scale).round().max(1.0) as i32;
    let dot_r = (3.0 * scale).round().max(1.0) as i32;
    let line_rgba = rgba_from_linear(palette.edge_line);

    for callout in &step.callouts {
        if callout
            .part_id
            .is_some_and(|pid| step.hidden_part_ids.contains(&pid))
        {
            continue;
        }
        let off = callout
            .part_id
            .and_then(|pid| step.part_offsets.get(&pid).copied())
            .unwrap_or_default();
        let anchor_world = Vec3::from(callout.anchor) + Vec3::new(off.dx, off.dy, off.dz);
        let Some(p0) = gizmo::project_point(anchor_world, view_proj, [0.0, 0.0], [w, h]) else {
            continue;
        };
        let p1 = [
            (p0[0] + callout.label_offset_norm[0] * w).clamp(24.0 * scale, w - 24.0 * scale),
            (p0[1] + callout.label_offset_norm[1] * h).clamp(18.0 * scale, h - 12.0 * scale),
        ];
        rasterize_dashed_segment(
            rgba, width, height, p0, p1, 10_000.0, 0.0, thickness, line_rgba,
        );
        draw_filled_dot(rgba, width, height, p0, dot_r, line_rgba);
    }
}

fn draw_filled_dot(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    center: [f32; 2],
    r: i32,
    col: [u8; 4],
) {
    let cx = center[0].round() as i32;
    let cy = center[1].round() as i32;
    let r2 = r * r;
    for oy in -r..=r {
        for ox in -r..=r {
            if ox * ox + oy * oy <= r2 {
                let px = cx + ox;
                let py = cy + oy;
                if px >= 0 && py >= 0 && (px as u32) < width && (py as u32) < height {
                    let idx = ((py as u32 * width + px as u32) * 4) as usize;
                    rgba[idx..idx + 4].copy_from_slice(&col);
                }
            }
        }
    }
}

fn rgba_from_linear(c: [f32; 4]) -> [u8; 4] {
    [
        (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        255,
    ]
}

#[allow(clippy::too_many_arguments)]
fn rasterize_dashed_segment(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    p0: [f32; 2],
    p1: [f32; 2],
    dash_px: f32,
    gap_px: f32,
    thickness: i32,
    col: [u8; 4],
) {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let len = (dx * dx + dy * dy).sqrt();
    if len < 2.0 {
        return;
    }
    let steps = len.ceil() as usize;
    let period = dash_px + gap_px;
    let half = thickness / 2;

    for i in 0..=steps {
        let dist = (i as f32 / steps as f32) * len;
        if (dist % period) > dash_px {
            continue;
        }
        let t = i as f32 / steps as f32;
        let cx = (p0[0] + dx * t).round() as i32;
        let cy = (p0[1] + dy * t).round() as i32;
        for oy in -half..=half {
            for ox in -half..=half {
                let px = cx + ox;
                let py = cy + oy;
                if px >= 0 && py >= 0 && (px as u32) < width && (py as u32) < height {
                    let idx = ((py as u32 * width + px as u32) * 4) as usize;
                    rgba[idx..idx + 4].copy_from_slice(&col);
                }
            }
        }
    }
}
