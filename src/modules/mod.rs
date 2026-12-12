pub mod batch_processing;
pub mod camera;
pub mod common;
pub mod data_manager;
pub mod hardware;
pub mod hardware_logs;
pub mod motor_control;
pub mod overview;
pub mod placeholders;
pub mod plugin_manager;
pub mod scanner;
pub mod serial_monitor;
pub mod settings;
pub mod slicer;
pub mod viewer3d;

use crate::core::error::AppError;
use crate::core::module_registry::ModuleRegistry;

/// Registers all built-in modules in deterministic navigation order.
/// Future dynamic plugin loaders can append modules to the same registry.
pub fn register_builtin_modules(registry: &mut ModuleRegistry) -> Result<(), AppError> {
    // Core Workspace
    registry.register(Box::new(overview::OverviewModule::default()))?;
    registry.register(Box::new(scanner::ScannerModule::default()))?;
    registry.register(Box::new(viewer3d::Viewer3DModule::default()))?;
    registry.register(Box::new(slicer::SlicerModule::default()))?;
    registry.register(Box::new(data_manager::DataManagerModule::default()))?;

    // Image Processing
    registry.register(Box::new(camera::CameraModule::default()))?;
    registry.register(Box::new(placeholders::laser_detection_module()))?;
    registry.register(Box::new(placeholders::calibration_module()))?;
    registry.register(Box::new(placeholders::reconstruction_module()))?;
    registry.register(Box::new(placeholders::mesh_generator_module()))?;

    // Hardware
    registry.register(Box::new(hardware::HardwareManagerModule::default()))?;
    registry.register(Box::new(serial_monitor::SerialMonitorModule::default()))?;
    registry.register(Box::new(motor_control::MotorControlModule::default()))?;
    registry.register(Box::new(placeholders::device_configuration_module()))?;
    registry.register(Box::new(hardware_logs::HardwareLogsModule::default()))?;

    // Advanced Tools
    registry.register(Box::new(placeholders::measurement_module()))?;
    registry.register(Box::new(placeholders::point_cloud_editor_module()))?;
    registry.register(Box::new(batch_processing::BatchProcessingModule::default()))?;
    registry.register(Box::new(plugin_manager::PluginManagerModule::default()))?;

    // Shell utility view
    registry.register(Box::new(settings::SettingsModule::default()))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::navigation::module_ids;

    #[test]
    fn registers_all_planned_navigation_modules() {
        let mut registry = ModuleRegistry::new();
        register_builtin_modules(&mut registry).expect("all builtin modules should register");

        let expected_ids = [
            module_ids::OVERVIEW,
            module_ids::SCANNER,
            module_ids::VIEWER_3D,
            module_ids::SLICE_STUDIO,
            module_ids::DATA_MANAGER,
            module_ids::CAMERA,
            module_ids::LASER_DETECTION,
            module_ids::CALIBRATION,
            module_ids::RECONSTRUCTION,
            module_ids::MESH_GENERATOR,
            module_ids::HARDWARE_MANAGER,
            module_ids::SERIAL_MONITOR,
            module_ids::MOTOR_CONTROL,
            module_ids::DEVICE_CONFIGURATION,
            module_ids::HARDWARE_LOGS,
            module_ids::MEASUREMENT,
            module_ids::POINT_CLOUD_EDITOR,
            module_ids::BATCH_PROCESSING,
            module_ids::PLUGIN_MANAGER,
            module_ids::SETTINGS,
        ];

        for id in expected_ids {
            assert!(registry.contains(id), "missing module id: {id}");
        }
        assert_eq!(registry.nav_items().len(), expected_ids.len());
    }

    #[test]
    fn activating_and_dispatching_events_works_offline_for_all_modules() {
        use crate::core::app_state::AppState;
        use crate::core::config::AppConfig;
        use crate::core::events::{AppEvent, EventBus};
        use crate::core::module_interface::ModuleContext;
        use crate::core::task_manager::TaskManager;
        use crate::services::Services;

        let mut state = AppState::from_config(AppConfig::default(), None);
        let mut events = EventBus::new();
        let mut tasks = TaskManager::new().expect("task manager init");
        let mut services = Services::new();
        let mut registry = ModuleRegistry::new();
        register_builtin_modules(&mut registry).expect("register builtin modules");
        services.registered_modules = registry.descriptors();

        let ids: Vec<String> = registry.nav_items().into_iter().map(|n| n.id).collect();
        for id in ids {
            let module = registry.get_mut(&id).expect("module exists");
            let mut ctx = ModuleContext {
                state: &mut state,
                events: &mut events,
                tasks: &mut tasks,
                services: &mut services,
                render_state: None,
            };
            module.on_activate(&mut ctx);
        }

        let sample_event = AppEvent::PointCloudLoaded {
            name: "sample.ply".to_string(),
            point_count: 1024,
        };
        let mut ctx = ModuleContext {
            state: &mut state,
            events: &mut events,
            tasks: &mut tasks,
            services: &mut services,
            render_state: None,
        };
        registry.dispatch_event(&sample_event, &mut ctx);
        assert!(!state.hardware_status.is_connected());
    }
}
