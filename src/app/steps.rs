//! Step state synchronization, timeline mutations, and step thumbnail caching.

use crate::project::{AssemblyStep, CameraState};
use crate::render::ViewportPalette;
use crate::render::camera::OrbitCamera;
use crate::render::offscreen::OffscreenStepRenderer;
use crate::ui::timeline::TimelineAction;

use super::{PlinthApp, THUMB_HEIGHT, THUMB_WIDTH};

impl PlinthApp {
    pub(super) fn ensure_initial_thumbnails(&mut self, ctx: &egui::Context) {
        for idx in 0..self.project.steps.len() {
            let step_id = self.project.steps[idx].id;
            if !self.step_thumbnails.contains_key(&step_id) {
                self.render_thumbnail_for_step(idx, ctx);
            }
        }
    }

    pub(super) fn render_thumbnail_for_step(&mut self, idx: usize, ctx: &egui::Context) {
        let Some(renderer) = &self.thumb_renderer else {
            return;
        };
        let Some(step) = self.project.steps.get(idx) else {
            return;
        };
        if let Ok(rgba) = renderer.render_step_to_rgba(step, &self.scene_mesh.parts) {
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [THUMB_WIDTH as usize, THUMB_HEIGHT as usize],
                &rgba,
            );
            let tex = ctx.load_texture(
                format!("step_thumb_{}", step.id),
                img,
                egui::TextureOptions::LINEAR,
            );
            self.step_thumbnails.insert(step.id, tex);
        }
    }

    pub(super) fn rebuild_thumb_renderer(&mut self, frame: &eframe::Frame) {
        if let Some(render_state) = frame.wgpu_render_state() {
            self.thumb_renderer = Some(OffscreenStepRenderer::new(
                render_state.device.clone(),
                render_state.queue.clone(),
                &self.scene_mesh,
                ViewportPalette::from(&self.theme.colors),
                THUMB_WIDTH,
                THUMB_HEIGHT,
            ));
            self.step_thumbnails.clear();
        }
    }

    pub(super) fn is_active_step_dirty(&self) -> bool {
        let Some(step) = self.project.steps.get(self.active_step_idx) else {
            return false;
        };
        let cam_now = camera_to_state(&self.camera);
        let cam_changed = (cam_now.eye[0] - step.camera.eye[0]).abs() > 1e-2
            || (cam_now.eye[1] - step.camera.eye[1]).abs() > 1e-2
            || (cam_now.eye[2] - step.camera.eye[2]).abs() > 1e-2
            || (cam_now.target[0] - step.camera.target[0]).abs() > 1e-2
            || (cam_now.target[1] - step.camera.target[1]).abs() > 1e-2
            || (cam_now.target[2] - step.camera.target[2]).abs() > 1e-2;

        let mut hidden_sorted: Vec<u32> = self.hidden_parts.iter().copied().collect();
        hidden_sorted.sort_unstable();
        let mut step_hidden_sorted = step.hidden_part_ids.clone();
        step_hidden_sorted.sort_unstable();

        cam_changed
            || hidden_sorted != step_hidden_sorted
            || self.part_offsets != step.part_offsets
            || self.selected_parts != step.highlighted_part_ids
    }

    pub(super) fn commit_active_step(&mut self, ctx: &egui::Context) {
        if let Some(step) = self.project.steps.get_mut(self.active_step_idx) {
            step.camera = camera_to_state(&self.camera);
            step.hidden_part_ids = self.hidden_parts.iter().copied().collect();
            step.hidden_part_ids.sort_unstable();
            step.highlighted_part_ids = self.selected_parts.clone();
            step.part_offsets = self.part_offsets.clone();
            self.project.dirty = true;
        }
        self.render_thumbnail_for_step(self.active_step_idx, ctx);
    }

    pub(super) fn load_step(&mut self, idx: usize) {
        if let Some(step) = self.project.steps.get(idx) {
            self.active_step_idx = idx;
            self.camera.set_from_eye_target(
                step.camera.eye,
                step.camera.target,
                step.camera.fov_deg,
            );
            self.hidden_parts = step.hidden_part_ids.iter().copied().collect();
            self.selected_parts = step.highlighted_part_ids.clone();
            self.part_offsets = step.part_offsets.clone();
            self.viewport_interaction.mark_parts_dirty();
        }
    }

    pub(super) fn handle_timeline_action(&mut self, action: TimelineAction) {
        match action {
            TimelineAction::None => {}
            TimelineAction::Select(idx) => self.load_step(idx),
            TimelineAction::Add => {
                let next_id = self.project.steps.iter().map(|s| s.id).max().unwrap_or(0) + 1;
                let title = format!("Step {:02}", self.project.steps.len() + 1);
                let mut step = AssemblyStep::new(next_id, title);
                step.camera = camera_to_state(&self.camera);
                step.hidden_part_ids = self.hidden_parts.iter().copied().collect();
                step.highlighted_part_ids = self.selected_parts.clone();
                step.part_offsets = self.part_offsets.clone();
                self.project.steps.push(step);
                self.active_step_idx = self.project.steps.len() - 1;
                self.project.dirty = true;
            }
            TimelineAction::Duplicate => {
                if let Some(src) = self.project.steps.get(self.active_step_idx).cloned() {
                    let next_id = self.project.steps.iter().map(|s| s.id).max().unwrap_or(0) + 1;
                    let mut copy = src;
                    copy.id = next_id;
                    copy.title = format!("{} (Copy)", copy.title);
                    let insert_idx = self.active_step_idx + 1;
                    self.project.steps.insert(insert_idx, copy);
                    self.load_step(insert_idx);
                    self.project.dirty = true;
                }
            }
            TimelineAction::MoveLeft if self.active_step_idx > 0 => {
                let idx = self.active_step_idx;
                self.project.steps.swap(idx, idx - 1);
                self.active_step_idx = idx - 1;
                self.project.dirty = true;
            }
            TimelineAction::MoveRight if self.active_step_idx + 1 < self.project.steps.len() => {
                let idx = self.active_step_idx;
                self.project.steps.swap(idx, idx + 1);
                self.active_step_idx = idx + 1;
                self.project.dirty = true;
            }
            TimelineAction::Delete if self.project.steps.len() > 1 => {
                self.project.steps.remove(self.active_step_idx);
                let next_idx = self
                    .active_step_idx
                    .min(self.project.steps.len().saturating_sub(1));
                self.load_step(next_idx);
                self.project.dirty = true;
            }
            TimelineAction::MoveLeft | TimelineAction::MoveRight | TimelineAction::Delete => {}
        }
    }
}

pub(super) fn camera_to_state(camera: &OrbitCamera) -> CameraState {
    CameraState {
        eye: camera.eye().to_array(),
        target: camera.target.to_array(),
        up: [0.0, 1.0, 0.0],
        fov_deg: camera.fov_deg,
    }
}
