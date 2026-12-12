use std::io::{Read, Write};
use std::time::Duration;

use serialport::{SerialPort, SerialPortType};

use crate::core::error::AppError;

#[derive(Debug, Clone)]
pub struct SerialPortSummary {
    pub name: String,
    pub port_type: String,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
}

/// Low-level serial port discovery and non-blocking I/O wrapper.
pub struct SerialService {
    port: Option<Box<dyn SerialPort>>,
    connected_port_name: Option<String>,
    baud_rate: u32,
    rx_buffer: String,
}

impl Default for SerialService {
    fn default() -> Self {
        Self::new()
    }
}

impl SerialService {
    pub fn new() -> Self {
        Self {
            port: None,
            connected_port_name: None,
            baud_rate: 115200,
            rx_buffer: String::new(),
        }
    }

    pub fn available_ports(&self) -> Result<Vec<SerialPortSummary>, AppError> {
        let ports = serialport::available_ports().map_err(|err| {
            AppError::SerialError(format!("Unable to enumerate serial ports: {err}"))
        })?;

        let summaries = ports
            .into_iter()
            .map(|p| {
                let (port_type, manufacturer, product) = match p.port_type {
                    SerialPortType::UsbPort(usb) => (
                        format!("USB ({:04x}:{:04x})", usb.vid, usb.pid),
                        usb.manufacturer,
                        usb.product,
                    ),
                    SerialPortType::PciPort => ("PCI".to_string(), None, None),
                    SerialPortType::BluetoothPort => ("Bluetooth".to_string(), None, None),
                    SerialPortType::Unknown => ("Unknown".to_string(), None, None),
                };
                SerialPortSummary {
                    name: p.port_name,
                    port_type,
                    manufacturer,
                    product,
                }
            })
            .collect();

        Ok(summaries)
    }

    pub fn connect(&mut self, port_name: &str, baud_rate: u32, timeout_ms: u64) -> Result<(), AppError> {
        let trimmed = port_name.trim();
        if trimmed.is_empty() {
            return Err(AppError::HardwareUnavailable(
                "No serial port selected".to_string(),
            ));
        }

        self.disconnect();

        let opened = serialport::new(trimmed, baud_rate)
            .timeout(Duration::from_millis(timeout_ms))
            .open()
            .map_err(|err| {
                AppError::SerialError(format!("Failed to open '{trimmed}' at {baud_rate} baud: {err}"))
            })?;

        self.port = Some(opened);
        self.connected_port_name = Some(trimmed.to_string());
        self.baud_rate = baud_rate;
        self.rx_buffer.clear();
        Ok(())
    }

    pub fn disconnect(&mut self) -> Option<String> {
        self.port = None;
        self.rx_buffer.clear();
        self.connected_port_name.take()
    }

    pub fn is_connected(&self) -> bool {
        self.port.is_some()
    }

    #[allow(dead_code)]
    pub fn connected_port(&self) -> Option<&str> {
        self.connected_port_name.as_deref()
    }

    #[allow(dead_code)]
    pub fn baud_rate(&self) -> u32 {
        self.baud_rate
    }

    pub fn send_line(&mut self, command: &str) -> Result<usize, AppError> {
        let port = self.port.as_mut().ok_or_else(|| {
            AppError::HardwareUnavailable("Cannot send command while disconnected".to_string())
        })?;

        let payload = if command.ends_with('\n') {
            command.to_string()
        } else {
            format!("{command}\n")
        };

        port.write_all(payload.as_bytes()).map_err(|err| {
            AppError::SerialError(format!("Write failed: {err}"))
        })?;
        port.flush().map_err(|err| {
            AppError::SerialError(format!("Flush failed: {err}"))
        })?;

        Ok(payload.len())
    }

    /// Reads any queued bytes without blocking the UI thread.
    pub fn poll_lines(&mut self) -> Result<Vec<String>, AppError> {
        let Some(port) = self.port.as_mut() else {
            return Ok(Vec::new());
        };

        let available = port.bytes_to_read().map_err(|err| {
            AppError::SerialError(format!("Failed checking RX buffer: {err}"))
        })?;

        if available == 0 {
            return Ok(Vec::new());
        }

        let to_read = (available as usize).min(4096);
        let mut buf = vec![0u8; to_read];
        let read_count = port.read(&mut buf).map_err(|err| {
            AppError::SerialError(format!("Read failed: {err}"))
        })?;

        if read_count == 0 {
            return Ok(Vec::new());
        }

        let chunk = String::from_utf8_lossy(&buf[..read_count]);
        self.rx_buffer.push_str(&chunk);

        let mut lines = Vec::new();
        while let Some(pos) = self.rx_buffer.find('\n') {
            let line = self.rx_buffer[..pos].trim_end_matches('\r').to_string();
            lines.push(line);
            self.rx_buffer.drain(..=pos);
        }
        Ok(lines)
    }
}
