use std::time::Duration;

use crate::core::app_state::AppState;
use crate::core::config::AppConfig;
use crate::core::error::AppError;
use crate::core::events::{AppEvent, EventBus, NotificationLevel};
use crate::core::module_interface::ModuleContext;
use crate::core::module_registry::ModuleRegistry;
use crate::core::navigation::{module_ids, NavItem};
use crate::core::task_manager::TaskManager;
use crate::modules::register_builtin_modules;
use crate::services::Services;
use crate::ui;

pub struct ScannerStudioApp {
    state: AppState,
    events: EventBus,
    tasks: TaskManager,
    services: Services,
    registry: ModuleRegistry,
    nav_items: Vec<NavItem>,
}

impl ScannerStudioApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: AppConfig,
        startup_warning: Option<String>,
    ) -> anyhow::Result<Self> {
        ui::theme::apply_theme(&cc.egui_ctx);

        let mut state = AppState::from_config(config, startup_warning);
        let mut events = EventBus::new();
        let mut tasks = TaskManager::new()?;
        let mut services = Services::new();

        if let Err(err) = services.storage.ensure_directories(&state.config.paths) {
            tracing::warn!(error = %err, "Unable to verify workspace data directories");
            state.banner = Some((NotificationLevel::Warning, err.user_message()));
        }

        let mut registry = ModuleRegistry::new();
        register_builtin_modules(&mut registry)?;

        services.registered_modules = registry.descriptors();
        let nav_items = registry.nav_items();

        if !registry.contains(&state.active_module_id) {
            let missing = state.active_module_id.clone();
            tracing::warn!(module_id = %missing, "Configured default_module is not registered; falling back to overview");
            state.banner = Some((
                NotificationLevel::Warning,
                format!("Default module '{missing}' is unavailable; opened Overview instead."),
            ));
            state.active_module_id = module_ids::OVERVIEW.to_string();
        }

        let active_id = state.active_module_id.clone();
        if let Some(active_module) = registry.get_mut(&active_id) {
            let mut ctx = ModuleContext {
                state: &mut state,
                events: &mut events,
                tasks: &mut tasks,
                services: &mut services,
                render_state: cc.wgpu_render_state.as_ref(),
            };
            active_module.on_activate(&mut ctx);
        }

        Ok(Self {
            state,
            events,
            tasks,
            services,
            registry,
            nav_items,
        })
    }

    fn process_events(&mut self, render_state: Option<&eframe::egui_wgpu::RenderState>) {
        // Bounded iterations prevent infinite event cascades if a module emits on_event.
        for _ in 0..8 {
            let batch = self.events.drain();
            if batch.is_empty() {
                break;
            }

            for event in batch {
                self.handle_shell_event(&event, render_state);
                let mut ctx = ModuleContext {
                    state: &mut self.state,
                    events: &mut self.events,
                    tasks: &mut self.tasks,
                    services: &mut self.services,
                    render_state,
                };
                self.registry.dispatch_event(&event, &mut ctx);
            }
        }
    }

    fn handle_shell_event(
        &mut self,
        event: &AppEvent,
        render_state: Option<&eframe::egui_wgpu::RenderState>,
    ) {
        match event {
            AppEvent::NavigateToModule(target) => {
                if self.registry.contains(target) {
                    if self.state.active_module_id != *target {
                        tracing::debug!(from = %self.state.active_module_id, to = %target, "Navigating to module");
                        self.state.active_module_id = target.clone();
                    }
                    if let Some(module) = self.registry.get_mut(target) {
                        let mut ctx = ModuleContext {
                            state: &mut self.state,
                            events: &mut self.events,
                            tasks: &mut self.tasks,
                            services: &mut self.services,
                            render_state,
                        };
                        module.on_activate(&mut ctx);
                    }
                } else {
                    let err = AppError::ModuleNotFound(target.clone());
                    tracing::error!(error = %err, "Navigation failed");
                    self.state.banner = Some((NotificationLevel::Error, err.user_message()));
                }
            }
            AppEvent::ScanStarted { scan_id } => {
                tracing::info!(scan_id = %scan_id, "Scan started");
            }
            AppEvent::ScanCompleted { scan_id } => {
                tracing::info!(scan_id = %scan_id, "Scan completed");
            }
            AppEvent::ScanFailed { scan_id, error } => {
                tracing::error!(scan_id = %scan_id, error = %error, "Scan failed");
                self.state.banner = Some((
                    NotificationLevel::Error,
                    format!("Scan '{scan_id}' failed: {error}"),
                ));
            }
            AppEvent::SlicePositionChanged { position_mm } => {
                tracing::debug!(position_mm, "Slice plane position updated");
            }
            AppEvent::PointCloudLoaded { name, point_count } => {
                self.state.current_project.loaded_point_cloud = Some(name.clone());
                self.state.current_project.point_count = Some(*point_count);
            }
            AppEvent::MeshGenerated {
                name,
                triangle_count,
            } => {
                self.state.current_project.loaded_mesh = Some(name.clone());
                self.state.current_project.triangle_count = Some(*triangle_count);
            }
            AppEvent::TaskStarted { task_id, label } => {
                tracing::info!(task_id, label = %label, "Background task started");
            }
            AppEvent::TaskProgress {
                task_id,
                progress,
                message,
            } => {
                tracing::trace!(task_id, progress, message = %message, "Background task progress");
            }
            AppEvent::TaskCompleted { task_id, message } => {
                tracing::info!(task_id, message = %message, "Background task completed");
            }
            AppEvent::TaskFailed { task_id, error } => {
                tracing::warn!(task_id, error = %error, "Background task did not succeed");
                self.state.banner = Some((
                    NotificationLevel::Warning,
                    format!("Task #{task_id}: {error}"),
                ));
            }
            AppEvent::Notification { level, message } => {
                self.state.banner = Some((*level, message.clone()));
            }
            _ => {}
        }
    }
}

impl eframe::App for ScannerStudioApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let render_state = frame.wgpu_render_state();

        self.tasks.poll(&mut self.events, &mut self.state);
        self.services
            .hardware
            .poll_serial(&mut self.events, &mut self.state);
        self.process_events(render_state);

        ui::topbar::render_topbar(ctx, &mut self.state, &mut self.events);
        ui::sidebar::render_sidebar(ctx, &self.state, &self.nav_items, &mut self.events);
        ui::statusbar::render_statusbar(ctx, &self.state);

        {
            let mut module_ctx = ModuleContext {
                state: &mut self.state,
                events: &mut self.events,
                tasks: &mut self.tasks,
                services: &mut self.services,
                render_state,
            };
            ui::workspace::render_workspace(ctx, &mut self.registry, &mut module_ctx);
        }

        // Process navigation or service events emitted during this frame immediately.
        self.process_events(render_state);

        if self.state.active_task_count > 0 || self.state.hardware_status.is_connected() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }
}
