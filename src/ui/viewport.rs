//! 3D viewport widget: input event collection and `egui_wgpu` paint callback scheduling.

use eframe::egui_wgpu;
use egui::{Key, PointerButton, Sense, Ui};

use crate::render::ViewportPalette;
use crate::render::camera::OrbitCamera;
use crate::render::mesh::BoundingBox;
use crate::render::pipeline::ViewportCallback;
use crate::ui::theme::Theme;

/// Renders the interactive 3D viewport inside the central panel.
pub fn render_viewport(
    ui: &mut Ui,
    theme: &Theme,
    camera: &mut OrbitCamera,
    scene_bounds: BoundingBox,
    fit_requested: bool,
) {
    let available = ui.available_size();
    let (rect, response) = ui.allocate_exact_size(available, Sense::click_and_drag());

    let pixels_per_point = ui.ctx().pixels_per_point();
    let width_px = ((rect.width() * pixels_per_point).round() as u32).max(1);
    let height_px = ((rect.height() * pixels_per_point).round() as u32).max(1);
    let aspect = (rect.width() / rect.height().max(1.0)).max(0.1);

    if fit_requested || (!ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::F))) {
        camera.fit_to_bounds(scene_bounds, aspect);
    }

    handle_pointer_navigation(ui, &response, camera, rect.height());

    let callback = egui_wgpu::Callback::new_paint_callback(
        rect,
        ViewportCallback {
            view_proj: camera.view_proj_matrix(aspect),
            palette: ViewportPalette::from(&theme.colors),
            active_part_id: 2, // Highlight the stepped cover on the test assembly
            viewport_size_px: [width_px, height_px],
        },
    );

    ui.painter().add(callback);
}

fn handle_pointer_navigation(
    ui: &Ui,
    response: &egui::Response,
    camera: &mut OrbitCamera,
    viewport_height: f32,
) {
    if response.dragged() {
        let delta = response.drag_delta();
        let (shift, alt, primary, middle, secondary) = ui.input(|i| {
            (
                i.modifiers.shift,
                i.modifiers.alt,
                i.pointer.button_down(PointerButton::Primary),
                i.pointer.button_down(PointerButton::Middle),
                i.pointer.button_down(PointerButton::Secondary),
            )
        });

        if (middle && shift) || secondary {
            camera.pan(delta.x, delta.y, viewport_height);
        } else if middle || (primary && alt) {
            camera.orbit(delta.x, delta.y);
        }
    }

    if response.hovered() {
        let scroll_y = ui.input(|i| i.raw_scroll_delta.y);
        if scroll_y.abs() > f32::EPSILON {
            camera.zoom(scroll_y);
        }
    }
}
