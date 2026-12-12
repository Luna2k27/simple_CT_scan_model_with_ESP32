#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CameraDeviceInfo {
    pub id: String,
    pub name: String,
    pub backend: String,
    pub is_available: bool,
}

#[derive(Debug, Clone)]
pub struct CameraProviderDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub status: &'static str,
}

/// Foundation service for camera provider discovery and capture orchestration.
/// Does not synthesize fake frames when no camera hardware/backend is present.
#[allow(dead_code)]
pub struct CameraService {
    providers: Vec<CameraProviderDescriptor>,
    devices: Vec<CameraDeviceInfo>,
    selected_device_id: Option<String>,
}

impl Default for CameraService {
    fn default() -> Self {
        Self::new()
    }
}

impl CameraService {
    pub fn new() -> Self {
        Self {
            providers: vec![CameraProviderDescriptor {
                id: "builtin_stub",
                name: "Native Camera Backend (Pending Integration)",
                status: "Ready for provider registration",
            }],
            devices: Vec::new(),
            selected_device_id: None,
        }
    }

    pub fn providers(&self) -> &[CameraProviderDescriptor] {
        &self.providers
    }

    pub fn devices(&self) -> &[CameraDeviceInfo] {
        &self.devices
    }

    #[allow(dead_code)]
    pub fn selected_device_id(&self) -> Option<&str> {
        self.selected_device_id.as_deref()
    }

    pub fn refresh_devices(&mut self) {
        // Real UVC / MediaFoundation / V4L2 backends can populate this list in future versions.
        self.devices.clear();
    }
}
