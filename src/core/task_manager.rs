use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

use crate::core::app_state::{AppState, OperationProgress, SystemStatus};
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
    /// `None` represents indeterminate progress; `Some(0.0..=1.0)` represents measured progress.
    pub progress: Option<f32>,
    pub state: TaskState,
    pub message: String,
}

#[allow(dead_code)]
enum TaskUpdate {
    Progress {
        id: u64,
        progress: Option<f32>,
        message: String,
    },
    Completed {
        id: u64,
        message: String,
        event: Option<AppEvent>,
    },
    Failed {
        id: u64,
        error: String,
        event: Option<AppEvent>,
    },
    Cancelled {
        id: u64,
    },
}

/// Handle passed to background tasks for reporting progress and optional domain completion events.
#[derive(Clone)]
#[allow(dead_code)]
pub struct TaskReporter {
    id: u64,
    tx: mpsc::Sender<TaskUpdate>,
    cancelled: Arc<AtomicBool>,
    egui_ctx: Option<egui::Context>,
}

impl TaskReporter {
    #[allow(dead_code)]
    pub fn report_progress(&self, progress: Option<f32>, message: impl Into<String>) {
        let clamped = progress.map(|p| p.clamp(0.0, 1.0));
        let _ = self.tx.send(TaskUpdate::Progress {
            id: self.id,
            progress: clamped,
            message: message.into(),
        });
        if let Some(ctx) = &self.egui_ctx {
            ctx.request_repaint();
        }
    }

    #[allow(dead_code)]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
}

#[allow(dead_code)]
pub struct TaskOutcome {
    pub message: String,
    pub follow_up_event: Option<AppEvent>,
}

#[allow(dead_code)]
pub struct TaskFailure {
    pub error: String,
    pub follow_up_event: Option<AppEvent>,
}

/// Manages non-blocking background jobs on a dedicated Tokio runtime.
#[allow(dead_code)]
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
            .enable_io()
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

    pub fn runtime_handle(&self) -> tokio::runtime::Handle {
        self.runtime.handle().clone()
    }

    #[allow(dead_code)]
    pub fn spawn_task<F, Fut>(
        &mut self,
        label: impl Into<String>,
        egui_ctx: Option<egui::Context>,
        event_bus: &mut EventBus,
        work: F,
    ) -> u64
    where
        F: FnOnce(TaskReporter) -> Fut + Send + 'static,
        Fut: Future<Output = Result<TaskOutcome, TaskFailure>> + Send + 'static,
    {
        let id = self.next_id;
        self.next_id += 1;
        let label = label.into();
        let cancelled = Arc::new(AtomicBool::new(false));

        self.tasks.push(TaskInfo {
            id,
            label: label.clone(),
            progress: None,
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
                    Ok(outcome) => TaskUpdate::Completed {
                        id,
                        message: outcome.message,
                        event: outcome.follow_up_event,
                    },
                    Err(failure) => TaskUpdate::Failed {
                        id,
                        error: failure.error,
                        event: failure.follow_up_event,
                    },
                }
            };
            let _ = tx.send(update);
            if let Some(ctx) = egui_ctx {
                ctx.request_repaint();
            }
        });

        id
    }

    pub fn cancel_task(&mut self, task_id: u64) {
        if let Some((_, flag)) = self.cancel_flags.iter().find(|(id, _)| *id == task_id) {
            flag.store(true, Ordering::Relaxed);
        }
    }

    #[allow(dead_code)]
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
                TaskUpdate::Completed { id, message, event } => {
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        task.progress = Some(1.0);
                        task.state = TaskState::Completed;
                        task.message = message.clone();
                    }
                    self.cancel_flags.retain(|(fid, _)| *fid != id);
                    event_bus.publish(AppEvent::TaskCompleted {
                        task_id: id,
                        message,
                    });
                    if let Some(follow_up) = event {
                        event_bus.publish(follow_up);
                    }
                }
                TaskUpdate::Failed { id, error, event } => {
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        task.state = TaskState::Failed;
                        task.message = error.clone();
                    }
                    self.cancel_flags.retain(|(fid, _)| *fid != id);
                    event_bus.publish(AppEvent::TaskFailed {
                        task_id: id,
                        error,
                    });
                    if let Some(follow_up) = event {
                        event_bus.publish(follow_up);
                    }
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
            app_state.current_operation = first.label.clone();
            app_state.operation_progress = match first.progress {
                Some(p) => OperationProgress::Determinate(p),
                None => OperationProgress::Indeterminate,
            };
            if !matches!(app_state.system_status, SystemStatus::Error(_)) {
                app_state.system_status = SystemStatus::Busy(first.label.clone());
            }
        } else {
            app_state.current_operation = "Idle".to_string();
            app_state.operation_progress = OperationProgress::Idle;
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
    use std::time::Duration;

    #[test]
    fn background_task_completes_without_blocking() {
        let mut manager = TaskManager::new().expect("runtime should initialize");
        let mut bus = EventBus::new();
        let mut state = AppState::from_config(AppConfig::default(), None);

        let id = manager.spawn_task("Async Ping", None, &mut bus, |reporter| async move {
            reporter.report_progress(None, "Running indeterminate step");
            tokio::time::sleep(Duration::from_millis(40)).await;
            Ok(TaskOutcome {
                message: "Done".to_string(),
                follow_up_event: None,
            })
        });
        assert_eq!(manager.active_count(), 1);

        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            manager.poll(&mut bus, &mut state);
            if manager.active_count() == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }

        assert_eq!(manager.active_count(), 0);
        let task = manager.tasks().iter().find(|t| t.id == id).unwrap();
        assert_eq!(task.state, TaskState::Completed);
        assert_eq!(task.progress, Some(1.0));
    }
}
