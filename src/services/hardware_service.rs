use std::collections::VecDeque;

use crate::core::app_state::{AppState, HardwareConnectionStatus};
use crate::core::error::AppError;
use crate::core::events::{AppEvent, EventBus, NotificationLevel};
use crate::services::serial_service::{SerialPortSummary, SerialService};

const MAX_HARDWARE_LOGS: usize = 300;

#[derive(Debug, Clone)]
pub struct HardwareLogEntry {
    pub sequence: u64,
    pub level: String,
    pub source: String,
    pub message: String,
}

/// Coordinates physical device discovery, connection lifecycle, and hardware log history.
pub struct HardwareService {
    pub serial: SerialService,
    pub discovered_ports: Vec<SerialPortSummary>,
    pub last_discovery_error: Option<String>,
    logs: VecDeque<HardwareLogEntry>,
    next_log_seq: u64,
}

impl Default for HardwareService {
    fn default() -> Self {
        Self::new()
    }
}

impl HardwareService {
    pub fn new() -> Self {
        let mut svc = Self {
            serial: SerialService::new(),
            discovered_ports: Vec::new(),
            last_discovery_error: None,
            logs: VecDeque::with_capacity(MAX_HARDWARE_LOGS),
            next_log_seq: 1,
        };
        svc.record_log("INFO", "HardwareService", "Initialized in offline-ready mode");
        svc
    }

    pub fn refresh_ports(&mut self) -> Result<&[SerialPortSummary], AppError> {
        match self.serial.available_ports() {
            Ok(ports) => {
                let count = ports.len();
                self.discovered_ports = ports;
                self.last_discovery_error = None;
                self.record_log(
                    "INFO",
                    "SerialDiscovery",
                    format!("Scanned serial ports: {count} found"),
                );
                Ok(&self.discovered_ports)
            }
            Err(err) => {
                let msg = err.user_message();
                self.discovered_ports.clear();
                self.last_discovery_error = Some(msg.clone());
                self.record_log("ERROR", "SerialDiscovery", msg);
                Err(err)
            }
        }
    }

    pub fn connect(
        &mut self,
        port_name: &str,
        baud_rate: u32,
        timeout_ms: u64,
        events: &mut EventBus,
        state: &mut AppState,
    ) -> Result<(), AppError> {
        state.hardware_status = HardwareConnectionStatus::Connecting {
            port: port_name.to_string(),
        };

        match self.serial.connect(port_name, baud_rate, timeout_ms) {
            Ok(()) => {
                state.hardware_status = HardwareConnectionStatus::Connected {
                    port: port_name.to_string(),
                    baud_rate,
                };
                self.record_log(
                    "INFO",
                    "Hardware",
                    format!("Connected to {port_name} at {baud_rate} baud"),
                );
                events.publish(AppEvent::HardwareConnected {
                    port: port_name.to_string(),
                    baud_rate,
                });
                events.publish(AppEvent::Notification {
                    level: NotificationLevel::Success,
                    message: format!("Connected to {port_name}"),
                });
                Ok(())
            }
            Err(err) => {
                let msg = err.user_message();
                state.hardware_status = HardwareConnectionStatus::Error(msg.clone());
                self.record_log("ERROR", "Hardware", msg.clone());
                events.publish(AppEvent::HardwareError(msg.clone()));
                events.publish(AppEvent::Notification {
                    level: NotificationLevel::Error,
                    message: msg,
                });
                Err(err)
            }
        }
    }

    pub fn disconnect(
        &mut self,
        reason: Option<String>,
        events: &mut EventBus,
        state: &mut AppState,
    ) {
        let prev = self.serial.disconnect();
        state.hardware_status = HardwareConnectionStatus::Disconnected;
        let msg = match (&prev, &reason) {
            (Some(port), Some(why)) => format!("Disconnected from {port}: {why}"),
            (Some(port), None) => format!("Disconnected from {port}"),
            (None, _) => "Hardware disconnected".to_string(),
        };
        self.record_log("INFO", "Hardware", msg);
        events.publish(AppEvent::HardwareDisconnected { reason });
    }

    pub fn poll_serial(&mut self, events: &mut EventBus, state: &mut AppState) {
        if !self.serial.is_connected() {
            return;
        }
        match self.serial.poll_lines() {
            Ok(lines) => {
                for line in lines {
                    events.publish(AppEvent::SerialMessageReceived(line));
                }
            }
            Err(err) => {
                let msg = err.user_message();
                self.record_log("ERROR", "SerialRX", msg.clone());
                self.disconnect(Some(msg), events, state);
            }
        }
    }

    pub fn record_log(&mut self, level: &str, source: &str, message: impl Into<String>) {
        if self.logs.len() >= MAX_HARDWARE_LOGS {
            self.logs.pop_front();
        }
        let seq = self.next_log_seq;
        self.next_log_seq += 1;
        self.logs.push_back(HardwareLogEntry {
            sequence: seq,
            level: level.to_string(),
            source: source.to_string(),
            message: message.into(),
        });
    }

    pub fn logs(&self) -> &VecDeque<HardwareLogEntry> {
        &self.logs
    }

    pub fn clear_logs(&mut self) {
        self.logs.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::AppConfig;

    #[test]
    fn rejects_empty_port_without_faking_connection() {
        let mut hw = HardwareService::new();
        let mut bus = EventBus::new();
        let mut state = AppState::from_config(AppConfig::default(), None);

        let res = hw.connect("", 115200, 500, &mut bus, &mut state);
        assert!(res.is_err());
        assert!(!state.hardware_status.is_connected());
    }
}
