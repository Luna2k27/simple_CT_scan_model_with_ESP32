pub mod camera_service;
pub mod hardware_service;
pub mod processing_service;
pub mod serial_service;
pub mod storage_service;

use camera_service::CameraService;
use hardware_service::HardwareService;
use processing_service::ProcessingService;
use storage_service::StorageService;

use crate::core::module_interface::ModuleDescriptor;

/// Aggregate container for shared application services.
pub struct Services {
    pub hardware: HardwareService,
    pub camera: CameraService,
    pub storage: StorageService,
    pub processing: ProcessingService,
    pub registered_modules: Vec<ModuleDescriptor>,
}

impl Default for Services {
    fn default() -> Self {
        Self::new()
    }
}

impl Services {
    pub fn new() -> Self {
        Self {
            hardware: HardwareService::new(),
            camera: CameraService::new(),
            storage: StorageService::new(),
            processing: ProcessingService::new(),
            registered_modules: Vec::new(),
        }
    }
}
