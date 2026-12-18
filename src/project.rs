//! Pure project data structures (`.plinth` schema, step states, and dirty tracking).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// 3D camera transform stored per assembly step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraState {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    pub fov_deg: f32,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            eye: [250.0, 200.0, 250.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: 45.0,
        }
    }
}

/// Per-part translation offset in millimeters (`ΔX, ΔY, ΔZ`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct PartOffset {
    pub dx: f32,
    pub dy: f32,
    pub dz: f32,
}

/// Leader line style for 2D callouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CalloutStyle {
    Plain,
    #[default]
    Shelf,
}

/// Principal axis for a GPU section cut plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SectionAxis {
    #[default]
    X,
    Y,
    Z,
}

/// Real-time GPU section cut plane stored per assembly step.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SectionPlane {
    pub enabled: bool,
    pub axis: SectionAxis,
    pub offset_mm: f32,
    pub flip: bool,
}

impl Default for SectionPlane {
    fn default() -> Self {
        Self {
            enabled: false,
            axis: SectionAxis::Y,
            offset_mm: 0.0,
            flip: false,
        }
    }
}

impl SectionPlane {
    /// Converts to GPU uniform `[nx, ny, nz, offset_along_normal]` (`[0; 4]` when disabled).
    #[must_use]
    pub fn to_gpu_vec4(self) -> [f32; 4] {
        if !self.enabled {
            return [0.0; 4];
        }
        let s = if self.flip { -1.0 } else { 1.0 };
        match self.axis {
            SectionAxis::X => [s, 0.0, 0.0, s * self.offset_mm],
            SectionAxis::Y => [0.0, s, 0.0, s * self.offset_mm],
            SectionAxis::Z => [0.0, 0.0, s, s * self.offset_mm],
        }
    }
}

/// Saved circular detail / section callout view, displayed in viewport and exported to PDF.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionDetailView {
    pub id: u64,
    pub title: String,
    pub camera: CameraState,
    #[serde(default)]
    pub section: Option<SectionPlane>,
    #[serde(default)]
    pub anchor: [f32; 3],
    #[serde(default = "default_detail_pos")]
    pub pos_norm: [f32; 2],
    #[serde(default = "default_detail_radius")]
    pub radius_norm: f32,
    #[serde(default = "default_detail_zoom")]
    pub zoom: f32,
}

fn default_detail_pos() -> [f32; 2] {
    [0.78, 0.66]
}

fn default_detail_radius() -> f32 {
    0.16
}

fn default_detail_zoom() -> f32 {
    1.8
}

impl SectionDetailView {
    /// Builds a temporary [`AssemblyStep`] with this detail view's focused/zoomed camera and section.
    #[must_use]
    pub fn to_render_step(&self, base: &AssemblyStep) -> AssemblyStep {
        let mut s = base.clone();
        let eye = glam::Vec3::from(self.camera.eye);
        let target = glam::Vec3::from(self.camera.target);
        let anchor = glam::Vec3::from(self.anchor);
        let dist = ((eye - target).length() / self.zoom.max(0.25)).max(10.0);
        let dir = (eye - target).normalize_or(glam::Vec3::Z);
        s.camera.target = anchor.to_array();
        s.camera.eye = (anchor + dir * dist).to_array();
        s.camera.fov_deg = self.camera.fov_deg;
        s.section = self.section;
        s
    }
}

/// 3D-anchored 2D callout / annotation badge attached to an assembly step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepCallout {
    pub id: u64,
    pub part_id: Option<u32>,
    /// Anchor point in part-local/assembled coordinates (mm).
    pub anchor: [f32; 3],
    /// Normalized 2D offset from projected anchor (`[-1..1]` of viewport size).
    pub label_offset_norm: [f32; 2],
    pub text: String,
    #[serde(default)]
    pub style: CalloutStyle,
}

/// Single step in the assembly manual.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblyStep {
    pub id: u64,
    pub title: String,
    pub instructions: String,
    pub camera: CameraState,
    pub hidden_part_ids: Vec<u32>,
    pub highlighted_part_ids: Vec<u32>,
    pub part_offsets: HashMap<u32, PartOffset>,
    #[serde(default)]
    pub callouts: Vec<StepCallout>,
    #[serde(default)]
    pub section: Option<SectionPlane>,
    #[serde(default)]
    pub detail_views: Vec<SectionDetailView>,
    #[serde(default)]
    pub camera_aspect: CameraAspect,
}

impl AssemblyStep {
    /// Creates a new step with default camera state.
    #[must_use]
    pub fn new(id: u64, title: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            instructions: String::new(),
            camera: CameraState::default(),
            hidden_part_ids: Vec::new(),
            highlighted_part_ids: Vec::new(),
            part_offsets: HashMap::new(),
            callouts: Vec::new(),
            section: None,
            detail_views: Vec::new(),
            camera_aspect: CameraAspect::default(),
        }
    }
}

/// Product metadata stored in `.plinth` files.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectMetadata {
    pub title: String,
    pub author: String,
    pub created_at: String,
}

fn default_identity_quat() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

/// Camera / export frame aspect ratio (`16:9` widescreen or `4:3` standard).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CameraAspect {
    #[default]
    Ratio16x9,
    Ratio4x3,
}

impl CameraAspect {
    #[must_use]
    pub const fn aspect_f32(self) -> f32 {
        match self {
            Self::Ratio16x9 => 16.0 / 9.0,
            Self::Ratio4x3 => 4.0 / 3.0,
        }
    }

    #[must_use]
    pub const fn export_dimensions(self) -> (u32, u32) {
        match self {
            Self::Ratio16x9 => (1920, 1080),
            Self::Ratio4x3 => (1600, 1200),
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ratio16x9 => "16:9",
            Self::Ratio4x3 => "4:3",
        }
    }

    #[must_use]
    pub const fn ratio_tuple(self) -> (u32, u32) {
        match self {
            Self::Ratio16x9 => (16, 9),
            Self::Ratio4x3 => (4, 3),
        }
    }
}

/// Root `.plinth` project document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub schema_version: u32,
    pub source_step_path: Option<PathBuf>,
    pub source_step_sha256: Option<String>,
    #[serde(default = "default_identity_quat")]
    pub model_rotation: [f32; 4],
    pub metadata: ProjectMetadata,
    pub steps: Vec<AssemblyStep>,
    #[serde(skip)]
    pub file_path: Option<PathBuf>,
    #[serde(skip)]
    pub dirty: bool,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            schema_version: 1,
            source_step_path: None,
            source_step_sha256: None,
            model_rotation: default_identity_quat(),
            metadata: ProjectMetadata {
                title: String::from("Untitled Assembly"),
                author: String::new(),
                created_at: String::new(),
            },
            steps: vec![AssemblyStep::new(1, "Step 01")],
            file_path: None,
            dirty: false,
        }
    }
}

#[allow(dead_code)]
impl Project {
    /// Serializes and writes the project to disk as JSON.
    pub fn save_to_path(&mut self, path: &Path) -> Result<()> {
        let json =
            serde_json::to_string_pretty(self).context("failed to serialize project to JSON")?;
        std::fs::write(path, json)
            .with_context(|| format!("failed to write project file {}", path.display()))?;
        self.file_path = Some(path.to_path_buf());
        self.dirty = false;
        Ok(())
    }

    /// Reads and deserializes a `.plinth` project file from disk.
    pub fn load_from_path(path: &Path) -> Result<Self> {
        let content = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read project file {}", path.display()))?;
        let mut project: Self = serde_json::from_str(&content)
            .with_context(|| format!("failed to parse project JSON {}", path.display()))?;
        project.file_path = Some(path.to_path_buf());
        project.dirty = false;
        Ok(project)
    }

    /// Returns the display filename for the top bar.
    #[must_use]
    pub fn display_name(&self) -> String {
        self.file_path
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .map_or_else(|| String::from("untitled.plinth"), ToOwned::to_owned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_project_roundtrips_json() -> Result<()> {
        let project = Project::default();
        let json = serde_json::to_string(&project)?;
        let decoded: Project = serde_json::from_str(&json)?;
        assert_eq!(decoded.steps.len(), 1);
        assert_eq!(decoded.metadata.title, "Untitled Assembly");
        Ok(())
    }
}
