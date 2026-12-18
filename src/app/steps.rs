//! Step state synchronization, timeline mutations, and step thumbnail caching.

use crate::project::{AssemblyStep, CameraState};
use crate::render::ViewportPalette;
use crate::render::camera::OrbitCamera;
use crate::render::offscreen::OffscreenStepRenderer;
use crate::ui::timeline::TimelineAction;

use super::{PlinthApp, THUMB_HEIGHT, THUMB_WIDTH};

impl PlinthApp {
    pub(super) fn sync_step_previews(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        self.ensure_initial_thumbnails(ctx);
        self.ensure_detail_textures(ctx, frame);
    }

    pub(super) fn ensure_detail_textures(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(step) = self.project.steps.get(self.active_step_idx) else {
            return;
        };
        if step.detail_views.is_empty() {
            return;
        }
        if self.detail_renderer.is_none()
            && let Some(rs) = frame.wgpu_render_state()
        {
            self.detail_renderer = Some(OffscreenStepRenderer::new(
                rs.device.clone(),
                rs.queue.clone(),
                &self.scene_mesh,
                ViewportPalette::from(&self.theme.colors),
                360,
                360,
            ));
        }
        let Some(renderer) = &self.detail_renderer else {
            return;
        };
        for dv in &step.detail_views {
            if self.detail_textures.contains_key(&dv.id) {
                continue;
            }
            let dv_step = dv.to_render_step(step);
            if let Ok(rgba) = renderer.render_step_to_rgba(&dv_step, &self.scene_mesh.parts) {
                let img = egui::ColorImage::from_rgba_unmultiplied([360, 360], &rgba);
                let tex = ctx.load_texture(
                    format!("detail_view_{}", dv.id),
                    img,
                    egui::TextureOptions::LINEAR,
                );
                self.detail_textures.insert(dv.id, tex);
            }
        }
    }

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
            self.detail_renderer = None;
            self.detail_textures.clear();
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

    pub(super) fn auto_sync_active_step(&mut self, is_coalescing: bool, ctx: &egui::Context) {
        if self.is_active_step_dirty() {
            self.sync_active_step_fields();
            self.thumb_dirty = true;
        }
        if self.thumb_dirty && !is_coalescing {
            self.render_thumbnail_for_step(self.active_step_idx, ctx);
            self.thumb_dirty = false;
        }
    }

    pub(super) fn sync_active_step_fields(&mut self) {
        if let Some(step) = self.project.steps.get_mut(self.active_step_idx) {
            step.camera = camera_to_state(&self.camera);
            step.hidden_part_ids = self.hidden_parts.iter().copied().collect();
            step.hidden_part_ids.sort_unstable();
            step.highlighted_part_ids = self.selected_parts.clone();
            step.part_offsets = self.part_offsets.clone();
            self.project.dirty = true;
        }
    }

    pub(super) fn commit_active_step(&mut self, ctx: &egui::Context) {
        self.sync_active_step_fields();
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
            self.thumb_dirty = false;
            self.detail_textures.clear();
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
                self.detail_textures.clear();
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

impl PlinthApp {
    pub(super) fn apply_orient_face_at(
        &mut self,
        cursor: [f32; 2],
        rect_min: [f32; 2],
        rect_size: [f32; 2],
        frame: &eframe::Frame,
    ) {
        let (orig, dir) =
            crate::render::orient::screen_ray(cursor, rect_min, rect_size, &self.camera);
        let Some(normal) = crate::render::orient::pick_face_normal(
            orig,
            dir,
            &self.scene_mesh,
            &self.hidden_parts,
            &self.part_offsets,
        ) else {
            return;
        };

        let delta_rot = crate::render::orient::rotation_to_place_face_down(normal);
        crate::render::orient::rotate_scene_mesh(&mut self.scene_mesh, delta_rot);

        let total_rot =
            (delta_rot * glam::Quat::from_array(self.project.model_rotation)).normalize();
        self.project.model_rotation = total_rot.to_array();
        self.project.dirty = true;

        rotate_offsets(&mut self.part_offsets, delta_rot);
        for step in &mut self.project.steps {
            rotate_offsets(&mut step.part_offsets, delta_rot);
        }

        if let Some(render_state) = frame.wgpu_render_state() {
            crate::render::pipeline::upload_scene_mesh(render_state, &self.scene_mesh);
        }
        self.rebuild_thumb_renderer(frame);
        self.viewport_interaction.mark_parts_dirty();

        let aspect = (rect_size[0] / rect_size[1].max(1.0)).max(0.1);
        self.camera.fit_to_bounds(self.scene_mesh.bounds, aspect);
    }

    pub(super) fn add_callout_at(
        &mut self,
        cursor: [f32; 2],
        rect_min: [f32; 2],
        rect_size: [f32; 2],
    ) {
        let (orig, dir) =
            crate::render::orient::screen_ray(cursor, rect_min, rect_size, &self.camera);
        let Some((pid, hit_world, _)) = crate::render::orient::pick_face_hit(
            orig,
            dir,
            &self.scene_mesh,
            &self.hidden_parts,
            &self.part_offsets,
        ) else {
            return;
        };

        let off = self.part_offsets.get(&pid).copied().unwrap_or_default();
        let local_anchor = hit_world - glam::Vec3::new(off.dx, off.dy, off.dz);
        let part_name = self
            .scene_mesh
            .parts
            .iter()
            .find(|p| p.id == pid)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("Part #{pid}"));

        if let Some(step) = self.project.steps.get_mut(self.active_step_idx) {
            let next_id = step.callouts.iter().map(|c| c.id).max().unwrap_or(0) + 1;
            step.callouts.push(crate::project::StepCallout {
                id: next_id,
                part_id: Some(pid),
                anchor: local_anchor.to_array(),
                label_offset_norm: [0.06, -0.08],
                text: part_name,
                style: crate::project::CalloutStyle::Shelf,
            });
            self.project.dirty = true;
        }
    }

    pub(super) fn handle_section_actions(&mut self, actions: &crate::ui::UiActions) {
        if actions.toggle_camera_aspect
            && let Some(step) = self.project.steps.get_mut(self.active_step_idx)
        {
            step.camera_aspect = match step.camera_aspect {
                crate::project::CameraAspect::Ratio16x9 => crate::project::CameraAspect::Ratio4x3,
                crate::project::CameraAspect::Ratio4x3 => crate::project::CameraAspect::Ratio16x9,
            };
            self.project.dirty = true;
        }
        if actions.toggle_section {
            self.toggle_section();
        }
        if actions.create_detail_view {
            self.create_detail_view();
        }
        if let Some(idx) = actions.apply_detail_view {
            self.apply_detail_view(idx);
        }
        if let Some(idx) = actions.update_detail_view {
            self.update_detail_view(idx);
        }
        if let Some((idx, cursor, rect_min, rect_size)) = actions.drag_detail_anchor {
            self.set_detail_anchor_at(idx, cursor, rect_min, rect_size);
        }
        if let Some(id) = actions.invalidate_detail_id {
            self.detail_textures.remove(&id);
        }
    }

    fn toggle_section(&mut self) {
        let center = self.scene_mesh.bounds.center();
        if let Some(step) = self.project.steps.get_mut(self.active_step_idx) {
            let mut sec = step.section.unwrap_or(crate::project::SectionPlane {
                enabled: false,
                axis: crate::project::SectionAxis::Y,
                offset_mm: center.y,
                flip: false,
            });
            sec.enabled = !sec.enabled;
            step.section = Some(sec);
            self.project.dirty = true;
        }
    }

    pub(super) fn create_detail_view(&mut self) {
        let cam_state = camera_to_state(&self.camera);
        let anchor = self.camera.target.to_array();
        let default_prefix = self.i18n.t("inspector.section_view_default").to_owned();
        if let Some(step) = self.project.steps.get_mut(self.active_step_idx) {
            let next_id = step.detail_views.iter().map(|v| v.id).max().unwrap_or(0) + 1;
            let letter = (b'A' + ((next_id - 1) % 26) as u8) as char;
            let section = step.section.filter(|s| s.enabled);
            let title = if section.is_some() {
                format!("{default_prefix} {letter}-{letter}")
            } else {
                format!("{letter} (2:1)")
            };
            let slot = (step.detail_views.len() % 3) as f32;
            step.detail_views.push(crate::project::SectionDetailView {
                id: next_id,
                title,
                camera: cam_state,
                section,
                anchor,
                pos_norm: [0.80, 0.28 + slot * 0.24],
                radius_norm: 0.16,
                zoom: 1.8,
            });
            self.project.dirty = true;
        }
    }

    fn update_detail_view(&mut self, idx: usize) {
        let cam_state = camera_to_state(&self.camera);
        let anchor = self.camera.target.to_array();
        if let Some(step) = self.project.steps.get_mut(self.active_step_idx)
            && let Some(dv) = step.detail_views.get_mut(idx)
        {
            dv.camera = cam_state;
            dv.section = step.section.filter(|s| s.enabled);
            dv.anchor = anchor;
            self.detail_textures.remove(&dv.id);
            self.project.dirty = true;
        }
    }

    fn set_detail_anchor_at(
        &mut self,
        idx: usize,
        cursor: [f32; 2],
        rect_min: [f32; 2],
        rect_size: [f32; 2],
    ) {
        let (orig, dir) =
            crate::render::orient::screen_ray(cursor, rect_min, rect_size, &self.camera);
        let Some((_, hit_world, _)) = crate::render::orient::pick_face_hit(
            orig,
            dir,
            &self.scene_mesh,
            &self.hidden_parts,
            &self.part_offsets,
        ) else {
            return;
        };
        if let Some(step) = self.project.steps.get_mut(self.active_step_idx)
            && let Some(dv) = step.detail_views.get_mut(idx)
        {
            dv.anchor = hit_world.to_array();
            self.project.dirty = true;
        }
    }

    pub(super) fn apply_detail_view(&mut self, idx: usize) {
        if let Some(step) = self.project.steps.get_mut(self.active_step_idx)
            && let Some(dv) = step.detail_views.get(idx).cloned()
        {
            self.camera
                .set_from_eye_target(dv.camera.eye, dv.camera.target, dv.camera.fov_deg);
            step.section = dv.section;
            self.project.dirty = true;
        }
    }
}

fn rotate_offsets(
    offsets: &mut std::collections::HashMap<u32, crate::project::PartOffset>,
    rot: glam::Quat,
) {
    for off in offsets.values_mut() {
        let v = rot * glam::Vec3::new(off.dx, off.dy, off.dz);
        off.dx = v.x;
        off.dy = v.y;
        off.dz = v.z;
    }
}
