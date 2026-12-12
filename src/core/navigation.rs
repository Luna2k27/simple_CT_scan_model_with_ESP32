/// Well-known built-in module identifiers.
/// String IDs allow future plugins to register new modules without modifying core.
pub mod module_ids {
    // Core Workspace
    pub const OVERVIEW: &str = "overview";
    pub const SCANNER: &str = "scanner";
    pub const VIEWER_3D: &str = "viewer3d";
    pub const SLICE_STUDIO: &str = "slicer";
    pub const DATA_MANAGER: &str = "data_manager";

    // Image Processing
    pub const CAMERA: &str = "camera";
    pub const LASER_DETECTION: &str = "laser_detection";
    pub const CALIBRATION: &str = "calibration";
    pub const RECONSTRUCTION: &str = "reconstruction";
    pub const MESH_GENERATOR: &str = "mesh_generator";

    // Hardware
    pub const HARDWARE_MANAGER: &str = "hardware_manager";
    pub const SERIAL_MONITOR: &str = "serial_monitor";
    pub const MOTOR_CONTROL: &str = "motor_control";
    pub const DEVICE_CONFIGURATION: &str = "device_configuration";
    pub const HARDWARE_LOGS: &str = "hardware_logs";

    // Advanced Tools
    pub const MEASUREMENT: &str = "measurement";
    pub const POINT_CLOUD_EDITOR: &str = "point_cloud_editor";
    pub const BATCH_PROCESSING: &str = "batch_processing";
    pub const PLUGIN_MANAGER: &str = "plugin_manager";

    // Top-level utility module
    pub const SETTINGS: &str = "settings";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleCategory {
    CoreWorkspace,
    ImageProcessing,
    Hardware,
    AdvancedTools,
}

impl ModuleCategory {
    pub const ALL_SIDEBAR: [Self; 4] = [
        Self::CoreWorkspace,
        Self::ImageProcessing,
        Self::Hardware,
        Self::AdvancedTools,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CoreWorkspace => "CORE WORKSPACE",
            Self::ImageProcessing => "IMAGE PROCESSING",
            Self::Hardware => "HARDWARE",
            Self::AdvancedTools => "ADVANCED TOOLS",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavItem {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub category: Option<ModuleCategory>,
}
