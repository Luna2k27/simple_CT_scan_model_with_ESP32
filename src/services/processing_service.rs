use crate::core::events::EventBus;
use crate::core::task_manager::TaskManager;

/// Foundation facade for scheduling image processing, calibration, and reconstruction jobs.
#[derive(Debug, Default)]
pub struct ProcessingService;

impl ProcessingService {
    pub fn new() -> Self {
        Self
    }

    pub fn start_demo_job(
        &self,
        label: impl Into<String>,
        duration_ms: u64,
        simulate_failure: bool,
        egui_ctx: Option<egui::Context>,
        tasks: &mut TaskManager,
        events: &mut EventBus,
    ) -> u64 {
        tasks.spawn_simulated_task(label, duration_ms, simulate_failure, egui_ctx, events)
    }
}
