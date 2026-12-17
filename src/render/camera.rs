//! Orbital 3D camera math (`glam`) for CAD viewport navigation.

use glam::{Mat4, Vec3};

use super::mesh::BoundingBox;

const MIN_PITCH: f32 = -1.52;
const MAX_PITCH: f32 = 1.52;
const MIN_DISTANCE: f32 = 10.0;
const MAX_DISTANCE: f32 = 25_000.0;

/// Spherical orbital camera looking at a target point in world-space millimeters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCamera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fov_deg: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: Vec3::new(0.0, 28.0, 0.0),
            yaw: 0.72,
            pitch: 0.48,
            distance: 260.0,
            fov_deg: 40.0,
        }
    }
}

impl OrbitCamera {
    /// Computes the camera eye position in world space.
    #[must_use]
    pub fn eye(&self) -> Vec3 {
        let cos_p = self.pitch.cos();
        let offset = Vec3::new(
            self.distance * cos_p * self.yaw.cos(),
            self.distance * self.pitch.sin(),
            self.distance * cos_p * self.yaw.sin(),
        );
        self.target + offset
    }

    /// Rotates the camera around `target` from pointer drag delta (pixels).
    pub fn orbit(&mut self, delta_x: f32, delta_y: f32) {
        const SENSITIVITY: f32 = 0.008;
        self.yaw += delta_x * SENSITIVITY;
        self.pitch = (self.pitch + delta_y * SENSITIVITY).clamp(MIN_PITCH, MAX_PITCH);
    }

    /// Pans `target` parallel to the camera image plane from pointer drag delta (pixels).
    pub fn pan(&mut self, delta_x: f32, delta_y: f32, viewport_height: f32) {
        let h = viewport_height.max(1.0);
        let half_fov = (self.fov_deg * 0.5).to_radians();
        let world_per_pixel = (2.0 * self.distance * half_fov.tan()) / h;

        let forward = (self.target - self.eye()).normalize_or_zero();
        let right = forward.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = right.cross(forward).normalize_or(Vec3::Y);

        self.target += (-right * delta_x + up * delta_y) * world_per_pixel;
    }

    /// Zooms smoothly toward/away from `target` using scroll delta.
    pub fn zoom(&mut self, scroll_delta: f32) {
        let factor = (1.0 - scroll_delta * 0.0015).clamp(0.5, 1.5);
        self.distance = (self.distance * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Frames the entire bounding box comfortably inside the viewport.
    pub fn fit_to_bounds(&mut self, bounds: BoundingBox, aspect: f32) {
        self.target = bounds.center();
        let radius = bounds.radius().max(1.0);
        let half_fov = (self.fov_deg * 0.5).to_radians();
        let min_half_angle = half_fov.min((half_fov.tan() * aspect.max(0.25)).atan());
        let dist = (radius / min_half_angle.sin()) * 1.25;
        self.distance = dist.clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Restores spherical camera parameters from `eye`, `target`, and `fov_deg`.
    pub fn set_from_eye_target(&mut self, eye: [f32; 3], target: [f32; 3], fov_deg: f32) {
        let eye_v = Vec3::from(eye);
        let target_v = Vec3::from(target);
        let offset = eye_v - target_v;
        let dist = offset.length().clamp(MIN_DISTANCE, MAX_DISTANCE);
        self.target = target_v;
        self.distance = dist;
        self.pitch = (offset.y / dist)
            .clamp(-1.0, 1.0)
            .asin()
            .clamp(MIN_PITCH, MAX_PITCH);
        self.yaw = offset.z.atan2(offset.x);
        self.fov_deg = fov_deg;
    }

    /// Computes the combined `projection * view` matrix for `wgpu` (`[0, 1]` NDC depth).
    #[must_use]
    pub fn view_proj_matrix(&self, aspect: f32) -> Mat4 {
        let eye = self.eye();
        let view = Mat4::look_at_rh(eye, self.target, Vec3::Y);
        let near = (self.distance * 0.01).max(0.5);
        let far = (self.distance * 20.0).max(5_000.0);
        let proj = Mat4::perspective_rh(self.fov_deg.to_radians(), aspect.max(0.1), near, far);
        proj * view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitch_and_distance_stay_clamped() {
        let mut cam = OrbitCamera::default();
        cam.orbit(0.0, 10_000.0);
        assert!(cam.pitch <= MAX_PITCH);
        cam.orbit(0.0, -20_000.0);
        assert!(cam.pitch >= MIN_PITCH);

        cam.zoom(100_000.0);
        assert!(cam.distance >= MIN_DISTANCE);
        cam.zoom(-100_000.0);
        assert!(cam.distance <= MAX_DISTANCE);
    }

    #[test]
    fn fit_to_bounds_centers_target() {
        let mut cam = OrbitCamera::default();
        let bounds = BoundingBox {
            min: Vec3::new(-80.0, 0.0, -55.0),
            max: Vec3::new(80.0, 62.0, 55.0),
        };
        cam.fit_to_bounds(bounds, 16.0 / 9.0);
        assert!((cam.target - bounds.center()).length() < 1e-4);
        assert!(cam.distance > bounds.radius());
    }
}
