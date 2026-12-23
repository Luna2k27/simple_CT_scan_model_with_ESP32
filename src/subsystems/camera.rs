use std::io::Read;
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct CameraDeviceInfo {
    pub device_id: String,
    pub index: i32,
    pub name: String,
    pub backend: String,
    pub backend_id: i32,
    pub vid: Option<u32>,
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct CameraControlValue {
    pub supported: bool,
    pub value: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CameraControls {
    pub brightness: CameraControlValue,
    pub contrast: CameraControlValue,
    pub exposure: CameraControlValue,
    #[serde(default)]
    pub focus: CameraControlValue,
    #[serde(default)]
    pub autofocus: CameraControlValue,
}

#[derive(Debug, Clone)]
pub struct CameraSettings {
    pub resolution: (u32, u32),
    pub fps: u32,
}

impl Default for CameraSettings {
    fn default() -> Self {
        Self {
            resolution: (1280, 720),
            fps: 30,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CameraPreviewFrame {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TargetLockState {
    #[serde(default)]
    pub enabled: bool,
    pub locked: bool,
    pub bbox: Option<[f32; 4]>,
    pub confidence: f32,
    pub status: String,
}

impl Default for TargetLockState {
    fn default() -> Self {
        Self {
            enabled: true,
            locked: false,
            bbox: None,
            confidence: 0.0,
            status: "unlocked".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct PolyhedronFaceInfo {
    pub face_index: usize,
    pub color_name: String,
    pub rgb: [u8; 3],
    pub area_ratio: f32,
    pub centroid: [f32; 2],
    #[serde(default)]
    pub polygon: Vec<[f32; 2]>,
    pub confidence: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct SeenLateralFaceInfo {
    pub global_id: usize,
    pub color_name: String,
    pub rgb: [u8; 3],
    #[serde(default)]
    pub observations: usize,
    #[serde(default)]
    pub captured_views: usize,
    #[serde(default)]
    pub currently_visible: bool,
}

fn default_expected_lateral_faces() -> usize {
    4
}

#[derive(Debug, Clone, Deserialize)]
pub struct PolyhedronLiveState {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub detected: bool,
    #[serde(default)]
    pub bbox: Option<[f32; 4]>,
    #[serde(default)]
    pub face_count: usize,
    #[serde(default)]
    pub faces: Vec<PolyhedronFaceInfo>,
    #[serde(default = "default_expected_lateral_faces")]
    pub expected_lateral_faces: usize,
    #[serde(default)]
    pub seen_face_count: usize,
    #[serde(default)]
    pub estimated_angle_deg: f32,
    #[serde(default)]
    pub cycle_progress: f32,
    #[serde(default)]
    pub cycle_completed: bool,
    #[serde(default)]
    pub should_auto_capture: bool,
    #[serde(default)]
    pub rotation_hint: String,
    #[serde(default)]
    pub seen_faces: Vec<SeenLateralFaceInfo>,
}

impl Default for PolyhedronLiveState {
    fn default() -> Self {
        Self {
            enabled: false,
            detected: false,
            bbox: None,
            face_count: 0,
            faces: Vec::new(),
            expected_lateral_faces: default_expected_lateral_faces(),
            seen_face_count: 0,
            estimated_angle_deg: 0.0,
            cycle_progress: 0.0,
            cycle_completed: false,
            should_auto_capture: false,
            rotation_hint: String::new(),
            seen_faces: Vec::new(),
        }
    }
}

impl PolyhedronLiveState {
    pub fn reset_detection(&mut self) {
        self.detected = false;
        self.bbox = None;
        self.face_count = 0;
        self.faces.clear();
        self.seen_face_count = 0;
        self.estimated_angle_deg = 0.0;
        self.cycle_progress = 0.0;
        self.cycle_completed = false;
        self.should_auto_capture = false;
        self.rotation_hint.clear();
        self.seen_faces.clear();
    }
}

/// Manages camera discovery metadata, active connection state, target lock, and TCP frame reception.
pub struct CameraSubsystem {
    devices: Vec<CameraDeviceInfo>,
    pub selected_device_id: Option<String>,
    pub active_device_name: Option<String>,
    pub settings: CameraSettings,
    pub actual_resolution: Option<(u32, u32)>,
    pub actual_fps: Option<u32>,
    pub controls: CameraControls,
    pub target_lock: TargetLockState,
    pub polyhedron: PolyhedronLiveState,
    pub expanded_preview_open: bool,
    /// `0.0` means Fit-to-View; positive values (1.0, 1.5, 2.0) mean explicit pixel zoom scale.
    pub preview_zoom: f32,
    pub last_error: Option<String>,
    pub measured_fps: f32,
    latest_frame: Arc<Mutex<Option<CameraPreviewFrame>>>,
    fps_counter: Arc<Mutex<f32>>,
    stop_flag: Option<Arc<AtomicBool>>,
    stream_thread: Option<JoinHandle<()>>,
}

impl Default for CameraSubsystem {
    fn default() -> Self {
        Self::new()
    }
}

impl CameraSubsystem {
    pub fn new() -> Self {
        Self {
            devices: Vec::new(),
            selected_device_id: None,
            active_device_name: None,
            settings: CameraSettings::default(),
            actual_resolution: None,
            actual_fps: None,
            controls: CameraControls::default(),
            target_lock: TargetLockState::default(),
            polyhedron: PolyhedronLiveState::default(),
            expanded_preview_open: false,
            preview_zoom: 0.0,
            last_error: None,
            measured_fps: 0.0,
            latest_frame: Arc::new(Mutex::new(None)),
            fps_counter: Arc::new(Mutex::new(0.0)),
            stop_flag: None,
            stream_thread: None,
        }
    }

    pub fn devices(&self) -> &[CameraDeviceInfo] {
        &self.devices
    }

    pub fn set_devices(&mut self, devices: Vec<CameraDeviceInfo>) {
        let keep_selected = self
            .selected_device_id
            .as_ref()
            .is_some_and(|id| devices.iter().any(|d| &d.device_id == id));

        if !keep_selected {
            self.selected_device_id = devices.first().map(|d| d.device_id.clone());
        }
        self.devices = devices;
    }

    pub fn selected_device(&self) -> Option<&CameraDeviceInfo> {
        let id = self.selected_device_id.as_deref()?;
        self.devices.iter().find(|d| d.device_id == id)
    }

    pub fn start_stream(&mut self, host: &str, port: u16, egui_ctx: Option<egui::Context>) {
        self.stop_stream();

        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);
        let latest_frame = Arc::clone(&self.latest_frame);
        let fps_counter = Arc::clone(&self.fps_counter);
        let addr = format!("{host}:{port}");

        let handle = thread::Builder::new()
            .name("scanner-frame-rx".to_string())
            .spawn(move || {
                let Ok(mut stream) = TcpStream::connect(&addr) else {
                    return;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));

                let mut header = [0u8; 12];
                let mut frame_count: u32 = 0;
                let mut window_start = Instant::now();

                while !stop_clone.load(Ordering::Relaxed) {
                    if let Err(err) = read_exact_or_timeout(&mut stream, &mut header, &stop_clone) {
                        if err == ReadState::Disconnected {
                            break;
                        }
                        continue;
                    }

                    let width = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
                    let height = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
                    let byte_len = u32::from_le_bytes([header[8], header[9], header[10], header[11]]) as usize;

                    // Guard against corrupt framing (e.g. > 32 MB single RGB frame).
                    if width == 0 || height == 0 || byte_len != width * height * 3 || byte_len > 32 * 1024 * 1024 {
                        break;
                    }

                    let mut rgb = vec![0u8; byte_len];
                    if read_exact_or_timeout(&mut stream, &mut rgb, &stop_clone) != Ok(()) {
                        break;
                    }

                    if let Ok(mut guard) = latest_frame.lock() {
                        *guard = Some(CameraPreviewFrame { width, height, rgb });
                    }

                    frame_count += 1;
                    let elapsed = window_start.elapsed().as_secs_f32();
                    if elapsed >= 0.5 {
                        if let Ok(mut fps_guard) = fps_counter.lock() {
                            *fps_guard = frame_count as f32 / elapsed;
                        }
                        frame_count = 0;
                        window_start = Instant::now();
                    }

                    if let Some(ctx) = &egui_ctx {
                        ctx.request_repaint();
                    }
                }
            })
            .ok();

        self.stop_flag = Some(stop);
        self.stream_thread = handle;
    }

    pub fn stop_stream(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(handle) = self.stream_thread.take() {
            let _ = handle.join();
        }
        if let Ok(mut guard) = self.latest_frame.lock() {
            *guard = None;
        }
        if let Ok(mut fps_guard) = self.fps_counter.lock() {
            *fps_guard = 0.0;
        }
        self.measured_fps = 0.0;
        self.actual_resolution = None;
        self.actual_fps = None;
        self.active_device_name = None;
        self.controls = CameraControls::default();
        self.target_lock.locked = false;
        self.target_lock.bbox = None;
        self.target_lock.confidence = 0.0;
        self.target_lock.status = "unlocked".to_string();
        self.polyhedron.reset_detection();
    }

    /// Non-blocking poll for the newest received RGB24 frame.
    pub fn take_latest_frame(&mut self) -> Option<CameraPreviewFrame> {
        if let Ok(fps_guard) = self.fps_counter.try_lock() {
            self.measured_fps = *fps_guard;
        }
        let Ok(mut guard) = self.latest_frame.try_lock() else {
            return None;
        };
        guard.take()
    }
}

impl Drop for CameraSubsystem {
    fn drop(&mut self) {
        self.stop_stream();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ReadState {
    Timeout,
    Disconnected,
}

fn read_exact_or_timeout(
    stream: &mut TcpStream,
    mut buf: &mut [u8],
    stop: &AtomicBool,
) -> Result<(), ReadState> {
    while !buf.is_empty() {
        if stop.load(Ordering::Relaxed) {
            return Err(ReadState::Disconnected);
        }
        match stream.read(buf) {
            Ok(0) => return Err(ReadState::Disconnected),
            Ok(n) => buf = &mut buf[n..],
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut =>
            {
                if buf.len() == 12 {
                    return Err(ReadState::Timeout);
                }
            }
            Err(_) => return Err(ReadState::Disconnected),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn receives_rgb_frame_over_local_tcp_stream() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local listener");
        let port = listener.local_addr().unwrap().port();

        let (w, h) = (4u32, 2u32);
        let payload: Vec<u8> = (0..(w * h * 3) as u8).collect();
        let payload_clone = payload.clone();

        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().expect("accept client");
            let mut packet = Vec::new();
            packet.extend_from_slice(&w.to_le_bytes());
            packet.extend_from_slice(&h.to_le_bytes());
            packet.extend_from_slice(&(payload_clone.len() as u32).to_le_bytes());
            packet.extend_from_slice(&payload_clone);
            sock.write_all(&packet).expect("write frame");
            thread::sleep(Duration::from_millis(300));
        });

        let mut cam = CameraSubsystem::new();
        cam.start_stream("127.0.0.1", port, None);

        let start = Instant::now();
        let mut received = None;
        while start.elapsed() < Duration::from_secs(3) {
            if let Some(frame) = cam.take_latest_frame() {
                received = Some(frame);
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }

        cam.stop_stream();
        let _ = server.join();

        let frame = received.expect("should receive one frame");
        assert_eq!((frame.width, frame.height), (4, 2));
        assert_eq!(frame.rgb, payload);
    }

    #[test]
    fn keeps_valid_selection_and_defaults_to_first_device() {
        let mut cam = CameraSubsystem::new();
        let dev = |id: &str| CameraDeviceInfo {
            device_id: id.to_string(),
            index: 0,
            name: id.to_string(),
            backend: "DirectShow".to_string(),
            backend_id: 700,
            vid: None,
            pid: None,
        };
        cam.set_devices(vec![dev("dshow:0"), dev("dshow:1")]);
        assert_eq!(cam.selected_device_id.as_deref(), Some("dshow:0"));

        cam.selected_device_id = Some("dshow:1".to_string());
        cam.set_devices(vec![dev("dshow:0"), dev("dshow:1")]);
        assert_eq!(cam.selected_device_id.as_deref(), Some("dshow:1"));
    }
}
