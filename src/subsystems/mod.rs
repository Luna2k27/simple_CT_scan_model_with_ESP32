pub mod camera;
pub mod export;
pub mod hardware;
pub mod ply_loader;
pub mod presets;
pub mod reconstruction;
pub mod rendering;
pub mod scanning;
pub mod storage;
pub mod vision;

use crate::core::module_interface::ModuleDescriptor;
use camera::CameraSubsystem;
use export::ExportSubsystem;
use hardware::HardwareSubsystem;
use presets::PresetsSubsystem;
use reconstruction::ReconstructionSubsystem;
use rendering::RenderingSubsystem;
use scanning::ScanningSubsystem;
use storage::StorageSubsystem;
use vision::VisionSubsystem;

/// Container holding all decoupled domain subsystems.
pub struct Subsystems {
    pub camera: CameraSubsystem,
    pub scanning: ScanningSubsystem,
    pub vision: VisionSubsystem,
    pub reconstruction: ReconstructionSubsystem,
    pub rendering: RenderingSubsystem,
    pub storage: StorageSubsystem,
    pub export: ExportSubsystem,
    pub hardware: HardwareSubsystem,
    pub presets: PresetsSubsystem,
    pub registered_modules: Vec<ModuleDescriptor>,
}

impl Default for Subsystems {
    fn default() -> Self {
        Self::new()
    }
}

impl Subsystems {
    pub fn new() -> Self {
        Self {
            camera: CameraSubsystem::new(),
            scanning: ScanningSubsystem::default(),
            vision: VisionSubsystem::new(),
            reconstruction: ReconstructionSubsystem::default(),
            rendering: RenderingSubsystem::default(),
            storage: StorageSubsystem::new(),
            export: ExportSubsystem::default(),
            hardware: HardwareSubsystem::new(),
            presets: PresetsSubsystem::new(),
            registered_modules: Vec::new(),
        }
    }
}
