use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum NotificationLevel {
    Info,
    Success,
    Warning,
    Error,
}

/// Internal application event type enabling decoupled module communication.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum AppEvent {
    NavigateToModule(String),
    HardwareConnected {
        port: String,
        baud_rate: u32,
    },
    HardwareDisconnected {
        reason: Option<String>,
    },
    HardwareError(String),
    ScanStarted {
        scan_id: String,
    },
    ScanCompleted {
        scan_id: String,
    },
    ScanFailed {
        scan_id: String,
        error: String,
    },
    PointCloudLoaded {
        name: String,
        point_count: usize,
    },
    MeshGenerated {
        name: String,
        triangle_count: usize,
    },
    SlicePositionChanged {
        position_mm: f32,
    },
    TaskStarted {
        task_id: u64,
        label: String,
    },
    TaskProgress {
        task_id: u64,
        progress: f32,
        message: String,
    },
    TaskCompleted {
        task_id: u64,
        message: String,
    },
    TaskFailed {
        task_id: u64,
        error: String,
    },
    SerialCommandSent(String),
    SerialMessageReceived(String),
    SettingsUpdated,
    Notification {
        level: NotificationLevel,
        message: String,
    },
}

/// Lightweight FIFO event queue owned by the application shell.
#[derive(Debug, Default)]
pub struct EventBus {
    queue: VecDeque<AppEvent>,
}

impl EventBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn publish(&mut self, event: AppEvent) {
        self.queue.push_back(event);
    }

    pub fn drain(&mut self) -> Vec<AppEvent> {
        self.queue.drain(..).collect()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_bus_preserves_fifo_order() {
        let mut bus = EventBus::new();
        bus.publish(AppEvent::NavigateToModule("scanner".into()));
        bus.publish(AppEvent::SlicePositionChanged { position_mm: 12.5 });

        let drained = bus.drain();
        assert_eq!(drained.len(), 2);
        assert!(matches!(&drained[0], AppEvent::NavigateToModule(id) if id == "scanner"));
        assert!(matches!(
            &drained[1],
            AppEvent::SlicePositionChanged { position_mm } if (*position_mm - 12.5).abs() < f32::EPSILON
        ));
        assert!(bus.is_empty());
    }
}
