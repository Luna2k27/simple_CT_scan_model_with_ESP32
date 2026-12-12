use std::collections::HashMap;

use crate::core::error::AppError;
use crate::core::events::AppEvent;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleDescriptor};
use crate::core::navigation::NavItem;

/// Central registry holding all active feature modules in deterministic order.
/// Designed so future plugin loaders can register modules dynamically at startup.
#[derive(Default)]
pub struct ModuleRegistry {
    modules: Vec<Box<dyn AppModule>>,
    index_by_id: HashMap<String, usize>,
}

impl ModuleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, module: Box<dyn AppModule>) -> Result<(), AppError> {
        let id = module.id().to_string();
        if self.index_by_id.contains_key(&id) {
            return Err(AppError::TaskError(format!(
                "Duplicate module registration attempted for '{id}'"
            )));
        }
        let idx = self.modules.len();
        self.index_by_id.insert(id, idx);
        self.modules.push(module);
        Ok(())
    }

    pub fn contains(&self, id: &str) -> bool {
        self.index_by_id.contains_key(id)
    }

    #[allow(dead_code)]
    pub fn get(&self, id: &str) -> Option<&(dyn AppModule + 'static)> {
        let idx = *self.index_by_id.get(id)?;
        self.modules.get(idx).map(|m| m.as_ref())
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut (dyn AppModule + 'static)> {
        let idx = *self.index_by_id.get(id)?;
        self.modules.get_mut(idx).map(|m| m.as_mut())
    }

    pub fn nav_items(&self) -> Vec<NavItem> {
        self.modules
            .iter()
            .map(|m| NavItem {
                id: m.id().to_string(),
                title: m.title().to_string(),
                icon: m.icon().to_string(),
                category: m.category(),
            })
            .collect()
    }

    pub fn descriptors(&self) -> Vec<ModuleDescriptor> {
        self.modules.iter().map(|m| m.descriptor()).collect()
    }

    pub fn dispatch_event(&mut self, event: &AppEvent, ctx: &mut ModuleContext<'_>) {
        for module in &mut self.modules {
            module.on_event(event, ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::navigation::ModuleCategory;

    struct DummyModule(&'static str);

    impl AppModule for DummyModule {
        fn id(&self) -> &str {
            self.0
        }
        fn title(&self) -> &str {
            "Dummy"
        }
        fn icon(&self) -> &str {
            "D"
        }
        fn category(&self) -> Option<ModuleCategory> {
            Some(ModuleCategory::CoreWorkspace)
        }
        fn description(&self) -> &str {
            "Dummy test module"
        }
        fn ui(&mut self, _ui: &mut egui::Ui, _ctx: &mut ModuleContext<'_>) {}
    }

    #[test]
    fn prevents_duplicate_module_ids() {
        let mut reg = ModuleRegistry::new();
        reg.register(Box::new(DummyModule("overview"))).unwrap();
        let dup = reg.register(Box::new(DummyModule("overview")));
        assert!(dup.is_err());
        assert!(reg.contains("overview"));
    }
}
