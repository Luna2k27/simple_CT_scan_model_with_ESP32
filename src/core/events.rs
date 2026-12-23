use std::collections::VecDeque;

use crate::core::app_state::{ConfirmAction, ThemeMode};
use crate::subsystems::camera::{CameraDeviceInfo, TargetLockState};
use crate::subsystems::scanning::CapturedFrameInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum NotificationLevel {
    Info,
    Success,
    Warning,
    Error,
}

/// Internal application event type enabling decoupled subsystem and module communication.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum AppEvent {
    NavigateToModule(String),
    ThemeChanged(ThemeMode),
    SaveCurrentProjectRequested,
    ProjectSaved {
        name: String,
    },
    PythonEngineStatusRequested,
    PythonEngineReady {
        python_version: String,
        protocol_version: String,
    },
    PythonEngineFailed(String),
    DetectCamerasRequested,
    CamerasDetected(Vec<CameraDeviceInfo>),
    StartCameraRequested {
        device_id: String,
        width: u32,
        height: u32,
        fps: u32,
    },
    StopCameraRequested,
    UpdateCameraControlsRequested {
        brightness: Option<f64>,
        contrast: Option<f64>,
        exposure: Option<f64>,
        focus: Option<f64>,
        autofocus: Option<f64>,
    },
    CameraStarted {
        device_id: String,
        width: u32,
        height: u32,
        fps: u32,
    },
    CameraStopped,
    CameraDisconnected(String),
    LockTargetPointRequested {
        x: f32,
        y: f32,
    },
    LockTargetBoxRequested {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    ClearTargetRequested,
    TargetLockUpdated(TargetLockState),
    SetPolyhedronRecognitionRequested {
        enabled: bool,
        expected_lateral_faces: Option<usize>,
    },
    StartScanSessionRequested,
    CaptureFrameRequested,
    CaptureBackgroundReferenceRequested,
    ClearBackgroundReferenceRequested,
    CaptureAngleBurstRequested {
        capture_index: usize,
        commanded_angle_deg: f32,
        actual_angle_deg: Option<f32>,
    },
    RetakeAngleRequested {
        angle_deg: f32,
    },
    PauseAutomatedScanRequested,
    ResumeAutomatedScanRequested,
    ValidateScanDatasetRequested {
        scan_dir: String,
    },
    DeleteCapturedFrameRequested {
        frame_id: String,
    },
    FinishScanSessionRequested,
    CancelScanSessionRequested,
    ScanSessionStarted {
        scan_id: String,
        session_dir: String,
    },
    ScanFrameCaptured(CapturedFrameInfo),
    ScanFrameDeleted {
        frame_id: String,
    },
    ScanSessionFinished {
        scan_id: String,
        frame_count: usize,
    },
    ScanSessionCancelled,
    StartReconstructionRequested {
        scan_dir: String,
    },
    CancelReconstructionRequested,
    LoadScanModelRequested {
        scan_id: String,
    },
    LoadPresetModelRequested {
        preset_id: String,
    },
    RefreshSerialPortsRequested,
    ConnectTurntableRequested {
        port: String,
    },
    DisconnectTurntableRequested,
    SetTurntableSpeedRequested {
        speed_pct: f32,
        force: bool,
    },
    SetTurntableDirectionRequested {
        direction: i8,
    },
    SetTurntableRunningRequested {
        running: bool,
    },
    SetTurntableRevDurationRequested {
        rev_ms: u32,
    },
    MoveTurntableDegreesRequested {
        delta_deg: f32,
    },
    PulseTurntableMsRequested {
        ms: u32,
    },
    ZeroTurntablePositionRequested,
    ExportModelRequested,
    HardwareConnected {
        port: String,
        baud_rate: u32,
    },
    HardwareDisconnected {
        reason: Option<String>,
    },
    HardwareError(String),
    TaskStarted {
        task_id: u64,
        label: String,
    },
    TaskProgress {
        task_id: u64,
        progress: Option<f32>,
        message: String,
    },
    TaskCompleted {
        task_id: u64,
        message: String,
    },
    TaskFailed {
        task_id: u64,
        error: String,
    },
    ConfirmActionExecuted(ConfirmAction),
    SettingsUpdated,
    LogMessage {
        level: String,
        source: String,
        message: String,
    },
    Notification {
        level: NotificationLevel,
        message: String,
    },
}

#[derive(Debug, Default)]
pub struct EventBus {
    queue: VecDeque<AppEvent>,
}

impl EventBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn publish(&mut self, event: AppEvent) {
        self.queue.push_back(event);
    }

    pub fn drain(&mut self) -> Vec<AppEvent> {
        self.queue.drain(..).collect()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_bus_preserves_fifo_order() {
        let mut bus = EventBus::new();
        bus.publish(AppEvent::NavigateToModule("scanner".into()));
        bus.publish(AppEvent::ThemeChanged(ThemeMode::Dark));

        let drained = bus.drain();
        assert_eq!(drained.len(), 2);
        assert!(matches!(&drained[0], AppEvent::NavigateToModule(id) if id == "scanner"));
        assert!(matches!(&drained[1], AppEvent::ThemeChanged(ThemeMode::Dark)));
        assert!(bus.is_empty());
    }
}
