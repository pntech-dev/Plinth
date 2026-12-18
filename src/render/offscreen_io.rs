//! Step GPU buffer packing, RGBA downsampling, and PNG file output helpers.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use anyhow::{Context, Result};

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
