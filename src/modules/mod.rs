pub mod about;
pub mod camera_studio;
pub mod export;
pub mod project_manager;
pub mod scanner;
pub mod settings;
pub mod viewer3d;
pub mod workspace;

use crate::core::error::AppError;
use crate::core::module_registry::ModuleRegistry;

/// Registers all 8 primary studio modules in deterministic sidebar order.
pub fn register_builtin_modules(registry: &mut ModuleRegistry) -> Result<(), AppError> {
    registry.register(Box::new(workspace::WorkspaceModule::default()))?;
    registry.register(Box::new(camera_studio::CameraStudioModule::default()))?;
    registry.register(Box::new(scanner::ScannerModule::default()))?;
    registry.register(Box::new(viewer3d::Viewer3DModule::default()))?;
    registry.register(Box::new(project_manager::ProjectManagerModule::default()))?;
    registry.register(Box::new(export::ExportModule::default()))?;
    registry.register(Box::new(settings::SettingsModule::default()))?;
    registry.register(Box::new(about::AboutModule::default()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::navigation::module_ids;

    #[test]
    fn registers_all_primary_shell_modules() {
        let mut registry = ModuleRegistry::new();
        register_builtin_modules(&mut registry).expect("all studio modules should register");

        let expected_ids = [
            module_ids::WORKSPACE,
            module_ids::CAMERA_STUDIO,
            module_ids::SCANNER,
            module_ids::VIEWER_3D,
            module_ids::PROJECT_MANAGER,
            module_ids::EXPORT,
            module_ids::SETTINGS,
            module_ids::ABOUT,
        ];

        for id in expected_ids {
            assert!(registry.contains(id), "missing module id: {id}");
        }
        assert_eq!(registry.nav_items().len(), expected_ids.len());
    }
}
