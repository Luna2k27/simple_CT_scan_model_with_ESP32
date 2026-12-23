use std::io::{Read, Write};
use std::time::{Duration, Instant};

use serialport::{SerialPort, SerialPortType};

use crate::core::error::AppError;

pub const TURNTABLE_MIN_SPEED_PCT: f32 = 0.0;
pub const TURNTABLE_MAX_SPEED_PCT: f32 = 100.0;
pub const TURNTABLE_DEFAULT_SPEED_PCT: f32 = 50.0;
pub const TURNTABLE_DEFAULT_BAUD: u32 = 115_200;
pub const TURNTABLE_DEFAULT_REV_MS: u32 = 12_000;
pub const TURNTABLE_MIN_REV_MS: u32 = 500;
pub const TURNTABLE_MAX_REV_MS: u32 = 120_000;
pub const TURNTABLE_DEFAULT_MOVE_TIMEOUT_MS: u64 = 20_000;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct SerialPortSummary {
    pub name: String,
    pub port_type: String,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
}

/// Manages serial port discovery and real-time turntable motor speed control
/// (ESP32-S3 / YOLO UNO Grove A3-A2 PWM DC motor or compatible controller).
/// The application never requires physical microcontroller hardware to operate.
pub struct HardwareSubsystem {
    pub discovered_ports: Vec<SerialPortSummary>,
    pub selected_port: Option<String>,
    pub connected_port: Option<String>,
    pub baud_rate: u32,
    pub turntable_speed_pct: f32,
    pub turntable_direction: i8,
    pub turntable_running: bool,
    /// Calibrated milliseconds for a full 360° revolution at the configured scan speed
    /// (used for open-loop timed-pulse incremental moves on Grove A3-A2 rotary motor).
    pub rev_duration_ms: u32,
    /// Estimated current angular position reported/tracked by YOLO UNO (degrees in [0, 360)).
    pub current_angle_deg: f32,
    /// True while waiting for `DONE` acknowledgement after `MOVE_DEG` / `PULSE`.
    pub is_moving: bool,
    pub move_started_at: Option<Instant>,
    pub move_timeout_ms: u64,
    /// Set to true when a `DONE` line arrives; consumed by the automated scan scheduler.
    pub move_done_flag: bool,
    pub last_response: Option<String>,
    pub last_discovery_error: Option<String>,
    pub last_error: Option<String>,
    port_handle: Option<Box<dyn SerialPort>>,
    rx_buffer: String,
    last_sent_speed_pct: f32,
    last_speed_send_at: Option<Instant>,
}

impl Default for HardwareSubsystem {
    fn default() -> Self {
        Self::new()
    }
}

impl HardwareSubsystem {
    pub fn new() -> Self {
        Self {
            discovered_ports: Vec::new(),
            selected_port: None,
            connected_port: None,
            baud_rate: TURNTABLE_DEFAULT_BAUD,
            turntable_speed_pct: TURNTABLE_DEFAULT_SPEED_PCT,
            turntable_direction: 1,
            turntable_running: true,
            rev_duration_ms: TURNTABLE_DEFAULT_REV_MS,
            current_angle_deg: 0.0,
            is_moving: false,
            move_started_at: None,
            move_timeout_ms: TURNTABLE_DEFAULT_MOVE_TIMEOUT_MS,
            move_done_flag: false,
            last_response: None,
            last_discovery_error: None,
            last_error: None,
            port_handle: None,
            rx_buffer: String::new(),
            last_sent_speed_pct: TURNTABLE_DEFAULT_SPEED_PCT,
            last_speed_send_at: None,
        }
    }

    pub fn is_connected(&self) -> bool {
        self.port_handle.is_some() && self.connected_port.is_some()
    }

    pub fn refresh_ports(&mut self) -> Result<&[SerialPortSummary], AppError> {
        let ports = serialport::available_ports().map_err(|err| {
            let msg = format!("Unable to enumerate serial ports: {err}");
            self.last_discovery_error = Some(msg.clone());
            AppError::SerialError(msg)
        })?;

        self.last_discovery_error = None;
        self.discovered_ports = ports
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

        let keep_selected = self
            .selected_port
            .as_ref()
            .is_some_and(|sel| self.discovered_ports.iter().any(|p| &p.name == sel));
        if !keep_selected {
            // Prefer USB serial ports (such as ESP32-S3 / YOLO UNO) over Bluetooth virtual ports.
            self.selected_port = self
                .discovered_ports
                .iter()
                .find(|p| p.port_type.starts_with("USB"))
                .or_else(|| self.discovered_ports.first())
                .map(|p| p.name.clone());
        }

        Ok(&self.discovered_ports)
    }

    pub fn connect(&mut self, port_name: &str) -> Result<(), AppError> {
        self.disconnect();

        let mut port = serialport::new(port_name, self.baud_rate)
            .timeout(Duration::from_millis(250))
            .open()
            .map_err(|err| {
                let msg = format!(
                    "Unable to open serial port '{port_name}' at {} baud: {err}",
                    self.baud_rate
                );
                self.last_error = Some(msg.clone());
                AppError::SerialError(msg)
            })?;

        // Standard ESP32-S3 USB-Serial/JTAG active state (DTR=1, RTS=0 keeps chip running normally).
        let _ = port.write_data_terminal_ready(true);
        let _ = port.write_request_to_send(false);
        std::thread::sleep(Duration::from_millis(60));
        let _ = port.clear(serialport::ClearBuffer::All);

        self.port_handle = Some(port);
        self.connected_port = Some(port_name.to_string());
        self.selected_port = Some(port_name.to_string());
        self.last_error = None;
        self.rx_buffer.clear();

        // Sync initial direction, calibration, and PWM state to the controller immediately.
        let dir = self.turntable_direction;
        let speed = self.turntable_speed_pct;
        let running = self.turntable_running;
        let rev_ms = self.rev_duration_ms;
        self.send_raw_command(&format_direction_command(dir))?;
        self.send_raw_command(&format_cal_rev_command(rev_ms))?;
        if running && speed > 0.5 {
            self.send_raw_command(&format_speed_command(speed))?;
        } else {
            self.send_raw_command("STOP\n")?;
        }
        self.is_moving = false;
        self.move_started_at = None;
        self.move_done_flag = false;
        self.last_sent_speed_pct = speed;
        self.last_speed_send_at = Some(Instant::now());
        Ok(())
    }

    pub fn disconnect(&mut self) {
        self.port_handle = None;
        self.connected_port = None;
        self.rx_buffer.clear();
        self.is_moving = false;
        self.move_started_at = None;
        self.move_done_flag = false;
    }

    pub fn set_rev_duration_ms(&mut self, rev_ms: u32) -> Result<(), AppError> {
        let clamped = rev_ms.clamp(TURNTABLE_MIN_REV_MS, TURNTABLE_MAX_REV_MS);
        self.rev_duration_ms = clamped;
        if !self.is_connected() {
            return Ok(());
        }
        self.send_raw_command(&format_cal_rev_command(clamped))
    }

    /// Commands an open-loop timed-pulse incremental rotation on Grove A3-A2 (`MOVE_DEG <deg>`).
    pub fn move_degrees(&mut self, delta_deg: f32) -> Result<(), AppError> {
        if !self.is_connected() {
            return Err(AppError::SerialError(
                "Turntable controller is not connected".to_string(),
            ));
        }
        let clamped_deg = delta_deg.clamp(-360.0, 360.0);
        // Ensure calibrated speed and rev_duration_ms are synced before stepping.
        self.send_raw_command(&format_cal_rev_command(self.rev_duration_ms))?;
        let speed = if self.turntable_speed_pct <= 0.5 {
            TURNTABLE_DEFAULT_SPEED_PCT
        } else {
            self.turntable_speed_pct
        };
        self.turntable_speed_pct = speed;
        let expected_ms = ((clamped_deg.abs() / 360.0) * self.rev_duration_ms as f32).round() as u64;
        self.move_timeout_ms = (expected_ms + 8_000).max(10_000);
        self.move_done_flag = false;
        self.is_moving = true;
        self.move_started_at = Some(Instant::now());
        self.turntable_running = false;
        self.send_raw_command(&format_move_deg_command(clamped_deg))
    }

    /// Runs a calibration pulse for `ms` milliseconds and stops automatically (`PULSE <ms>`).
    pub fn pulse_ms(&mut self, ms: u32) -> Result<(), AppError> {
        if !self.is_connected() {
            return Err(AppError::SerialError(
                "Turntable controller is not connected".to_string(),
            ));
        }
        let clamped = ms.clamp(10, 60_000);
        self.move_timeout_ms = (clamped as u64 + 8_000).max(10_000);
        self.move_done_flag = false;
        self.is_moving = true;
        self.move_started_at = Some(Instant::now());
        self.turntable_running = false;
        self.send_raw_command(&format!("PULSE {clamped}\n"))
    }

    pub fn zero_position(&mut self) -> Result<(), AppError> {
        self.current_angle_deg = 0.0;
        if !self.is_connected() {
            return Ok(());
        }
        self.send_raw_command("ZERO\n")
    }

    pub fn take_move_done(&mut self) -> bool {
        let done = self.move_done_flag;
        self.move_done_flag = false;
        done
    }

    /// Checks whether an active `MOVE_DEG` / `PULSE` exceeded its completion timeout.
    pub fn check_move_timeout(&mut self) -> Option<String> {
        if !self.is_moving {
            return None;
        }
        let started = self.move_started_at?;
        if started.elapsed() >= Duration::from_millis(self.move_timeout_ms) {
            self.is_moving = false;
            self.move_started_at = None;
            self.move_done_flag = false;
            let _ = self.send_raw_command("STOP\n");
            let msg = format!(
                "Motor movement timeout after {} ms (no DONE acknowledgement from YOLO UNO). Verify updated stepper.ino is flashed.",
                self.move_timeout_ms
            );
            self.last_error = Some(msg.clone());
            return Some(msg);
        }
        None
    }

    pub fn set_speed_percent(&mut self, speed_pct: f32, force: bool) -> Result<(), AppError> {
        let clamped = clamp_speed_percent(speed_pct);
        self.turntable_speed_pct = clamped;
        self.turntable_running = clamped > 0.5;

        if !self.is_connected() {
            return Ok(());
        }

        let now = Instant::now();
        let throttle_ok = self
            .last_speed_send_at
            .map(|t| now.duration_since(t) >= Duration::from_millis(75))
            .unwrap_or(true);
        let changed_enough = (clamped - self.last_sent_speed_pct).abs() >= 1.0;

        if force || (throttle_ok && changed_enough) {
            let cmd = format_speed_command(clamped);
            self.send_raw_command(&cmd)?;
            self.last_sent_speed_pct = clamped;
            self.last_speed_send_at = Some(now);
        }
        Ok(())
    }

    pub fn set_direction(&mut self, direction: i8) -> Result<(), AppError> {
        let norm = if direction < 0 { -1 } else { 1 };
        self.turntable_direction = norm;
        if !self.is_connected() {
            return Ok(());
        }
        self.send_raw_command(&format_direction_command(norm))
    }

    pub fn set_running(&mut self, running: bool) -> Result<(), AppError> {
        self.turntable_running = running;
        if running && self.turntable_speed_pct <= 0.5 {
            self.turntable_speed_pct = TURNTABLE_DEFAULT_SPEED_PCT;
        }
        if !self.is_connected() {
            return Ok(());
        }
        if running {
            self.send_raw_command(&format_speed_command(self.turntable_speed_pct))?;
            self.last_sent_speed_pct = self.turntable_speed_pct;
            self.last_speed_send_at = Some(Instant::now());
            Ok(())
        } else {
            self.send_raw_command("STOP\n")
        }
    }

    /// Non-blocking poll for any complete status line replied by the microcontroller.
    pub fn poll_serial_line(&mut self) -> Option<String> {
        let port = self.port_handle.as_mut()?;
        let avail = match port.bytes_to_read() {
            Ok(n) if n > 0 => n as usize,
            Ok(_) => return None,
            Err(err) => {
                self.last_error = Some(format!("Serial connection lost: {err}"));
                self.disconnect();
                return None;
            }
        };

        let mut buf = vec![0u8; avail.min(256)];
        match port.read(&mut buf) {
            Ok(n) if n > 0 => {
                self.rx_buffer.push_str(&String::from_utf8_lossy(&buf[..n]));
                let mut latest = None;
                while let Some(pos) = self.rx_buffer.find('\n') {
                    let line = self.rx_buffer[..pos].trim().to_string();
                    self.rx_buffer.drain(..=pos);
                    if !line.is_empty() {
                        self.process_mcu_line(&line);
                        latest = Some(line);
                    }
                }
                if self.rx_buffer.len() > 512 {
                    self.rx_buffer.clear();
                }
                if let Some(ref msg) = latest {
                    self.last_response = Some(msg.clone());
                }
                latest
            }
            Ok(_) => None,
            Err(err) if err.kind() == std::io::ErrorKind::TimedOut => None,
            Err(err) => {
                self.last_error = Some(format!("Serial read error: {err}"));
                self.disconnect();
                None
            }
        }
    }

    fn process_mcu_line(&mut self, line: &str) {
        if let Some(pos_deg) = parse_key_f32(line, "POS_DEG=") {
            self.current_angle_deg = pos_deg;
        }
        if line.starts_with("DONE") {
            self.is_moving = false;
            self.move_started_at = None;
            self.move_done_flag = true;
            self.turntable_running = false;
            self.last_error = None;
        } else if line.starts_with("ERR") {
            self.is_moving = false;
            self.move_started_at = None;
            self.last_error = Some(format!("MCU error: {line}"));
        }
    }

    fn send_raw_command(&mut self, cmd: &str) -> Result<(), AppError> {
        let Some(port) = self.port_handle.as_mut() else {
            return Err(AppError::SerialError(
                "No serial turntable controller connected".to_string(),
            ));
        };
        // Avoid calling FlushFileBuffers() (port.flush()) on Windows usbser.sys for ESP32-S3
        // USB-Serial/JTAG, which can spuriously fail with ERROR_SEM_TIMEOUT (os error 121).
        if let Err(err) = port.write_all(cmd.as_bytes()) {
            let msg = if err.raw_os_error() == Some(121)
                || err.kind() == std::io::ErrorKind::TimedOut
            {
                format!(
                    "Serial write timeout ({err}). Re-flash updated stepper.ino and replug YOLO UNO USB cable."
                )
            } else {
                format!("Serial write failed: {err}")
            };
            self.last_error = Some(msg.clone());
            self.disconnect();
            return Err(AppError::SerialError(msg));
        }
        self.last_error = None;
        Ok(())
    }
}

impl Drop for HardwareSubsystem {
    fn drop(&mut self) {
        self.disconnect();
    }
}

pub fn clamp_speed_percent(speed_pct: f32) -> f32 {
    if !speed_pct.is_finite() {
        return 0.0;
    }
    speed_pct.clamp(TURNTABLE_MIN_SPEED_PCT, TURNTABLE_MAX_SPEED_PCT)
}

pub fn format_speed_command(speed_pct: f32) -> String {
    let clamped = clamp_speed_percent(speed_pct);
    if clamped <= 0.5 {
        "SPEED 0\n".to_string()
    } else {
        format!("SPEED {:.0}\n", clamped.round())
    }
}

pub fn format_direction_command(direction: i8) -> String {
    if direction < 0 {
        "DIR -1\n".to_string()
    } else {
        "DIR 1\n".to_string()
    }
}

pub fn format_cal_rev_command(rev_ms: u32) -> String {
    let clamped = rev_ms.clamp(TURNTABLE_MIN_REV_MS, TURNTABLE_MAX_REV_MS);
    format!("CAL_REV_MS {clamped}\n")
}

pub fn format_move_deg_command(delta_deg: f32) -> String {
    let clamped = if delta_deg.is_finite() {
        delta_deg.clamp(-360.0, 360.0)
    } else {
        0.0
    };
    format!("MOVE_DEG {clamped:.2}\n")
}

pub fn parse_key_f32(line: &str, key: &str) -> Option<f32> {
    let idx = line.find(key)?;
    let rest = &line[idx + key.len()..];
    let token = rest.split_whitespace().next()?;
    token.parse::<f32>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_and_formats_turntable_commands() {
        assert_eq!(clamp_speed_percent(-10.0), 0.0);
        assert_eq!(clamp_speed_percent(150.0), TURNTABLE_MAX_SPEED_PCT);
        assert_eq!(clamp_speed_percent(f32::NAN), 0.0);

        assert_eq!(format_speed_command(0.2), "SPEED 0\n");
        assert_eq!(format_speed_command(65.4), "SPEED 65\n");
        assert_eq!(format_direction_command(1), "DIR 1\n");
        assert_eq!(format_direction_command(-1), "DIR -1\n");
        assert_eq!(format_cal_rev_command(12000), "CAL_REV_MS 12000\n");
        assert_eq!(format_cal_rev_command(100), "CAL_REV_MS 500\n");
        assert_eq!(format_move_deg_command(10.0), "MOVE_DEG 10.00\n");
        assert_eq!(format_move_deg_command(-15.5), "MOVE_DEG -15.50\n");
    }

    #[test]
    fn parses_done_ack_and_updates_position() {
        let mut hw = HardwareSubsystem::new();
        hw.is_moving = true;
        hw.move_started_at = Some(Instant::now());
        hw.process_mcu_line("DONE POS_DEG=30.00 MOVED_DEG=10.00 MS=333");
        assert!(!hw.is_moving);
        assert!(hw.take_move_done());
        assert!(!hw.take_move_done());
        assert!((hw.current_angle_deg - 30.0).abs() < 1e-3);
    }

    #[test]
    fn updates_local_state_safely_when_disconnected() {
        let mut hw = HardwareSubsystem::new();
        assert!(!hw.is_connected());
        hw.set_speed_percent(75.0, true)
            .expect("local update without hardware");
        assert!((hw.turntable_speed_pct - 75.0).abs() < 1e-4);
        assert!(hw.turntable_running);

        hw.set_speed_percent(0.0, true).expect("stop speed");
        assert!(!hw.turntable_running);

        hw.set_direction(-1).expect("reverse direction");
        assert_eq!(hw.turntable_direction, -1);
    }
}
