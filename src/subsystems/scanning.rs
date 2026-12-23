use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanMode {
    AutomatedTurntable,
    ManualPhotogrammetry,
    AutoInterval,
    LaserTriangulation,
    StructuredLight,
}

impl ScanMode {
    pub const ALL: [Self; 5] = [
        Self::AutomatedTurntable,
        Self::ManualPhotogrammetry,
        Self::AutoInterval,
        Self::LaserTriangulation,
        Self::StructuredLight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AutomatedTurntable => "Automated 360° Turntable (36 views)",
            Self::ManualPhotogrammetry => "Manual Photogrammetry",
            Self::AutoInterval => "Automatic Interval Capture",
            Self::LaserTriangulation => "Laser Triangulation (Future)",
            Self::StructuredLight => "Structured Light (Future)",
        }
    }

    pub fn protocol_name(self) -> &'static str {
        match self {
            Self::AutomatedTurntable => "automated_turntable",
            Self::ManualPhotogrammetry => "manual_photogrammetry",
            Self::AutoInterval => "auto_interval",
            Self::LaserTriangulation => "laser_triangulation",
            Self::StructuredLight => "structured_light",
        }
    }

    pub fn is_planned_only(self) -> bool {
        matches!(self, Self::LaserTriangulation | Self::StructuredLight)
    }

    pub fn is_implemented(self) -> bool {
        matches!(
            self,
            Self::AutomatedTurntable | Self::ManualPhotogrammetry | Self::AutoInterval
        )
    }
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct CapturedFrameInfo {
    pub frame_id: String,
    pub filename: String,
    pub image_path: String,
    pub thumbnail_path: String,
    pub width: u32,
    pub height: u32,
    pub blur_score: f64,
    pub is_blurry: bool,
    pub mean_brightness: f64,
    pub exposure_status: String,
    pub is_duplicate: bool,
    pub quality_grade: String,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub commanded_angle_deg: Option<f64>,
    #[serde(default)]
    pub actual_angle_deg: Option<f64>,
    #[serde(default)]
    pub segmentation_status: Option<String>,
    #[serde(default)]
    pub mask_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct DatasetValidationReport {
    pub scan_dir: String,
    pub expected_count: usize,
    pub captured_count: usize,
    pub valid_mask_count: usize,
    #[serde(default)]
    pub missing_angles: Vec<f64>,
    #[serde(default)]
    pub blurry_angles: Vec<f64>,
    #[serde(default)]
    pub invalid_mask_angles: Vec<f64>,
    pub complete: bool,
    pub ready_for_visual_hull: bool,
    pub ready_for_reconstruction: bool,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Synchronized state machine for single-axis automated 360° turntable scanning.
#[derive(Debug, Clone, PartialEq)]
pub enum AutoTurntableState {
    Idle,
    WaitingMotorMove {
        step_index: usize,
        target_angle_deg: f32,
    },
    Settling {
        step_index: usize,
        target_angle_deg: f32,
        capture_at: Instant,
    },
    Capturing {
        step_index: usize,
        target_angle_deg: f32,
    },
    Paused {
        step_index: usize,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanSessionStatus {
    Idle,
    Starting,
    Active,
    Completed {
        scan_id: String,
        session_dir: String,
        frame_count: usize,
        good_frame_count: usize,
        ready_for_reconstruction: bool,
    },
}

/// Coordinates multi-view scan session state, auto-interval scheduling, and captured dataset metadata.
pub struct ScanningSubsystem {
    pub selected_mode: ScanMode,
    pub interval_seconds: f32,
    pub target_frames: usize,
    pub blur_threshold: f32,
    // Automated 360° single-axis turntable configuration
    pub rotation_range_deg: f32,
    pub angle_step_deg: f32,
    pub capture_burst_frames: usize,
    pub settle_time_ms: u64,
    pub auto_segmentation: bool,
    pub has_background_reference: bool,
    pub turntable_schedule: Vec<f32>,
    pub turntable_state: AutoTurntableState,
    pub validation_report: Option<DatasetValidationReport>,
    pub status: ScanSessionStatus,
    pub active_scan_id: Option<String>,
    pub active_session_dir: Option<PathBuf>,
    pub frames: Vec<CapturedFrameInfo>,
    pub auto_capture_running: bool,
    pub next_auto_capture_at: Option<Instant>,
    pub last_capture_at: Option<Instant>,
    pub capture_in_flight: bool,
    pub last_error: Option<String>,
}

impl Default for ScanningSubsystem {
    fn default() -> Self {
        Self {
            selected_mode: ScanMode::ManualPhotogrammetry,
            interval_seconds: 2.5,
            target_frames: 24,
            blur_threshold: 80.0,
            rotation_range_deg: 360.0,
            angle_step_deg: 10.0,
            capture_burst_frames: 5,
            settle_time_ms: 500,
            auto_segmentation: true,
            has_background_reference: false,
            turntable_schedule: Vec::new(),
            turntable_state: AutoTurntableState::Idle,
            validation_report: None,
            status: ScanSessionStatus::Idle,
            active_scan_id: None,
            active_session_dir: None,
            frames: Vec::new(),
            auto_capture_running: false,
            next_auto_capture_at: None,
            last_capture_at: None,
            capture_in_flight: false,
            last_error: None,
        }
    }
}

impl ScanningSubsystem {
    pub fn is_active(&self) -> bool {
        matches!(self.status, ScanSessionStatus::Active)
    }

    pub fn is_automated_turntable_running(&self) -> bool {
        matches!(
            self.turntable_state,
            AutoTurntableState::WaitingMotorMove { .. }
                | AutoTurntableState::Settling { .. }
                | AutoTurntableState::Capturing { .. }
        )
    }

    pub fn planned_angles(&self) -> Vec<f32> {
        generate_angle_sequence(self.rotation_range_deg, self.angle_step_deg)
    }

    pub fn good_frame_count(&self) -> usize {
        self.frames
            .iter()
            .filter(|f| f.quality_grade == "good")
            .count()
    }

    pub fn warning_frame_count(&self) -> usize {
        self.frames
            .iter()
            .filter(|f| f.quality_grade != "good")
            .count()
    }

    pub fn reset_to_idle(&mut self) {
        self.status = ScanSessionStatus::Idle;
        self.active_scan_id = None;
        self.active_session_dir = None;
        self.frames.clear();
        self.auto_capture_running = false;
        self.next_auto_capture_at = None;
        self.capture_in_flight = false;
        self.turntable_schedule.clear();
        self.turntable_state = AutoTurntableState::Idle;
        self.validation_report = None;
        self.last_error = None;
    }

    /// Computes the next unused `scan_NNN` identifier inside `scans_dir` without overwriting existing scans.
    pub fn next_scan_id(scans_dir: &Path) -> String {
        let mut max_num: u32 = 0;
        if let Ok(entries) = fs::read_dir(scans_dir) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if let Some(suffix) = name.strip_prefix("scan_") {
                        if let Ok(num) = suffix.parse::<u32>() {
                            max_num = max_num.max(num);
                        }
                    }
                }
            }
        }
        format!("scan_{:03}", max_num + 1)
    }
}

/// Generates the ordered yaw capture angles (default: 0°, 10°, ..., 350° = 36 positions).
pub fn generate_angle_sequence(rotation_range_deg: f32, angle_step_deg: f32) -> Vec<f32> {
    let rot = rotation_range_deg.clamp(10.0, 360.0);
    let step = angle_step_deg.clamp(1.0, 180.0);
    let count = ((rot / step).round() as usize).max(1);
    let mut angles = Vec::with_capacity(count);
    for idx in 0..count {
        let ang = idx as f32 * step;
        if ang >= rot - 1e-4 {
            break;
        }
        angles.push((ang * 100.0).round() / 100.0);
    }
    angles
}

/// Parses a binary P6 PPM thumbnail saved by `scan_manager.py` into an `egui::ColorImage`.
pub fn load_ppm_thumbnail(path: &Path) -> Option<egui::ColorImage> {
    let bytes = fs::read(path).ok()?;
    let mut idx = 0usize;
    let mut tokens: Vec<String> = Vec::with_capacity(4);

    while tokens.len() < 4 && idx < bytes.len() {
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx < bytes.len() && bytes[idx] == b'#' {
            while idx < bytes.len() && bytes[idx] != b'\n' {
                idx += 1;
            }
            continue;
        }
        let start = idx;
        while idx < bytes.len() && !bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if start < idx {
            tokens.push(String::from_utf8_lossy(&bytes[start..idx]).into_owned());
        }
    }

    if tokens.len() != 4 || tokens[0] != "P6" {
        return None;
    }
    // Skip the single whitespace delimiter after maxval.
    if idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }

    let width: usize = tokens[1].parse().ok()?;
    let height: usize = tokens[2].parse().ok()?;
    let maxval: u32 = tokens[3].parse().ok()?;
    if width == 0 || height == 0 || maxval != 255 {
        return None;
    }

    let expected_len = width.checked_mul(height)?.checked_mul(3)?;
    let pixel_slice = bytes.get(idx..idx + expected_len)?;
    Some(egui::ColorImage::from_rgb([width, height], pixel_slice))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_binary_p6_ppm_thumbnail() {
        let tmp = std::env::temp_dir().join("scanner_studio_thumb_test.ppm");
        let mut data = b"P6\n2 2\n255\n".to_vec();
        data.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);
        fs::write(&tmp, &data).expect("write ppm");

        let img = load_ppm_thumbnail(&tmp).expect("ppm should parse");
        let _ = fs::remove_file(&tmp);
        assert_eq!(img.size, [2, 2]);
        assert_eq!(img.pixels[0], egui::Color32::from_rgb(255, 0, 0));
        assert_eq!(img.pixels[3], egui::Color32::from_rgb(255, 255, 255));
    }

    #[test]
    fn generates_monotonic_scan_ids() {
        let dir = std::env::temp_dir().join("scanner_studio_scan_id_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scan_001")).unwrap();
        fs::create_dir_all(dir.join("scan_004")).unwrap();

        let next = ScanningSubsystem::next_scan_id(&dir);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(next, "scan_005");
    }

    #[test]
    fn generates_default_36_angle_sequence() {
        let angles = generate_angle_sequence(360.0, 10.0);
        assert_eq!(angles.len(), 36);
        assert_eq!(angles.first().copied(), Some(0.0));
        assert_eq!(angles.last().copied(), Some(350.0));
    }
}
