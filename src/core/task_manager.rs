use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use crate::core::app_state::{AppState, SystemStatus};
use crate::core::events::{AppEvent, EventBus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct TaskInfo {
    pub id: u64,
    pub label: String,
    pub progress: f32,
    pub state: TaskState,
    pub message: String,
}

enum TaskUpdate {
    Progress {
        id: u64,
        progress: f32,
        message: String,
    },
    Completed {
        id: u64,
        message: String,
    },
    Failed {
        id: u64,
        error: String,
    },
    Cancelled {
        id: u64,
    },
}

/// Handle passed to background tasks so they can report progress and check cancellation.
#[derive(Clone)]
pub struct TaskReporter {
    id: u64,
    tx: mpsc::Sender<TaskUpdate>,
    cancelled: Arc<AtomicBool>,
    egui_ctx: Option<egui::Context>,
}

impl TaskReporter {
    pub fn report_progress(&self, progress: f32, message: impl Into<String>) {
        let clamped = progress.clamp(0.0, 1.0);
        let _ = self.tx.send(TaskUpdate::Progress {
            id: self.id,
            progress: clamped,
            message: message.into(),
        });
        if let Some(ctx) = &self.egui_ctx {
            ctx.request_repaint();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
}

/// Manages non-blocking background jobs on a dedicated Tokio runtime.
pub struct TaskManager {
    runtime: tokio::runtime::Runtime,
    tx: mpsc::Sender<TaskUpdate>,
    rx: mpsc::Receiver<TaskUpdate>,
    tasks: Vec<TaskInfo>,
    cancel_flags: Vec<(u64, Arc<AtomicBool>)>,
    next_id: u64,
}

impl TaskManager {
    pub fn new() -> anyhow::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("scanner-studio-worker")
            .enable_time()
            .build()?;
        let (tx, rx) = mpsc::channel();

        Ok(Self {
            runtime,
            tx,
            rx,
            tasks: Vec::new(),
            cancel_flags: Vec::new(),
            next_id: 1,
        })
    }

    pub fn spawn_task<F, Fut>(
        &mut self,
        label: impl Into<String>,
        egui_ctx: Option<egui::Context>,
        event_bus: &mut EventBus,
        work: F,
    ) -> u64
    where
        F: FnOnce(TaskReporter) -> Fut + Send + 'static,
        Fut: Future<Output = Result<String, String>> + Send + 'static,
    {
        let id = self.next_id;
        self.next_id += 1;
        let label = label.into();
        let cancelled = Arc::new(AtomicBool::new(false));

        self.tasks.push(TaskInfo {
            id,
            label: label.clone(),
            progress: 0.0,
            state: TaskState::Running,
            message: "Starting...".to_string(),
        });
        self.cancel_flags.push((id, Arc::clone(&cancelled)));

        event_bus.publish(AppEvent::TaskStarted {
            task_id: id,
            label,
        });

        let reporter = TaskReporter {
            id,
            tx: self.tx.clone(),
            cancelled: Arc::clone(&cancelled),
            egui_ctx: egui_ctx.clone(),
        };
        let tx = self.tx.clone();

        self.runtime.spawn(async move {
            let result = work(reporter).await;
            let update = if cancelled.load(Ordering::Relaxed) {
                TaskUpdate::Cancelled { id }
            } else {
                match result {
                    Ok(message) => TaskUpdate::Completed { id, message },
                    Err(error) => TaskUpdate::Failed { id, error },
                }
            };
            let _ = tx.send(update);
            if let Some(ctx) = egui_ctx {
                ctx.request_repaint();
            }
        });

        id
    }

    /// Spawns a simulated background operation to demonstrate non-blocking UI progress.
    pub fn spawn_simulated_task(
        &mut self,
        label: impl Into<String>,
        duration_ms: u64,
        simulate_failure: bool,
        egui_ctx: Option<egui::Context>,
        event_bus: &mut EventBus,
    ) -> u64 {
        let step_count = 20u64;
        let step_delay = Duration::from_millis((duration_ms / step_count).max(20));

        self.spawn_task(label, egui_ctx, event_bus, move |reporter| async move {
            for step in 1..=step_count {
                if reporter.is_cancelled() {
                    return Err("Cancelled by user".to_string());
                }
                let progress = step as f32 / step_count as f32;
                if simulate_failure && step == 12 {
                    return Err("Simulated pipeline timeout at step 12/20".to_string());
                }
                reporter.report_progress(
                    progress,
                    format!("Processing stage {step}/{step_count}"),
                );
                tokio::time::sleep(step_delay).await;
            }
            Ok("Completed without blocking UI thread".to_string())
        })
    }

    pub fn cancel_task(&mut self, task_id: u64) {
        if let Some((_, flag)) = self.cancel_flags.iter().find(|(id, _)| *id == task_id) {
            flag.store(true, Ordering::Relaxed);
        }
    }

    pub fn clear_finished(&mut self) {
        self.tasks.retain(|t| t.state == TaskState::Running);
        self.cancel_flags
            .retain(|(id, _)| self.tasks.iter().any(|t| t.id == *id));
    }

    pub fn tasks(&self) -> &[TaskInfo] {
        &self.tasks
    }

    #[allow(dead_code)]
    pub fn active_count(&self) -> usize {
        self.tasks
            .iter()
            .filter(|t| t.state == TaskState::Running)
            .count()
    }

    /// Polls background updates without blocking the UI thread and syncs shared AppState.
    pub fn poll(&mut self, event_bus: &mut EventBus, app_state: &mut AppState) {
        while let Ok(update) = self.rx.try_recv() {
            match update {
                TaskUpdate::Progress {
                    id,
                    progress,
                    message,
                } => {
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        task.progress = progress;
                        task.message = message.clone();
                    }
                    event_bus.publish(AppEvent::TaskProgress {
                        task_id: id,
                        progress,
                        message,
                    });
                }
                TaskUpdate::Completed { id, message } => {
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        task.progress = 1.0;
                        task.state = TaskState::Completed;
                        task.message = message.clone();
                    }
                    self.cancel_flags.retain(|(fid, _)| *fid != id);
                    event_bus.publish(AppEvent::TaskCompleted {
                        task_id: id,
                        message,
                    });
                }
                TaskUpdate::Failed { id, error } => {
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        task.state = TaskState::Failed;
                        task.message = error.clone();
                    }
                    self.cancel_flags.retain(|(fid, _)| *fid != id);
                    event_bus.publish(AppEvent::TaskFailed {
                        task_id: id,
                        error,
                    });
                }
                TaskUpdate::Cancelled { id } => {
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        task.state = TaskState::Cancelled;
                        task.message = "Cancelled".to_string();
                    }
                    self.cancel_flags.retain(|(fid, _)| *fid != id);
                    event_bus.publish(AppEvent::TaskFailed {
                        task_id: id,
                        error: "Cancelled by user".to_string(),
                    });
                }
            }
        }

        let running: Vec<&TaskInfo> = self
            .tasks
            .iter()
            .filter(|t| t.state == TaskState::Running)
            .collect();

        app_state.active_task_count = running.len();
        if let Some(first) = running.first() {
            app_state.active_task_label = Some(first.label.clone());
            app_state.active_task_progress = Some(first.progress);
            if !matches!(app_state.system_status, SystemStatus::Error(_)) {
                app_state.system_status = SystemStatus::Busy(first.label.clone());
            }
        } else {
            app_state.active_task_label = None;
            app_state.active_task_progress = None;
            if matches!(app_state.system_status, SystemStatus::Busy(_)) {
                app_state.system_status = SystemStatus::Ready;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::AppConfig;

    #[test]
    fn background_task_completes_without_blocking() {
        let mut manager = TaskManager::new().expect("runtime should initialize");
        let mut bus = EventBus::new();
        let mut state = AppState::from_config(AppConfig::default(), None);

        let id = manager.spawn_simulated_task("Unit Test Job", 250, false, None, &mut bus);
        assert_eq!(manager.active_count(), 1);

        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            manager.poll(&mut bus, &mut state);
            if manager.active_count() == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        assert_eq!(manager.active_count(), 0);
        let task = manager.tasks().iter().find(|t| t.id == id).unwrap();
        assert_eq!(task.state, TaskState::Completed);
        assert!((task.progress - 1.0).abs() < f32::EPSILON);
    }
}
