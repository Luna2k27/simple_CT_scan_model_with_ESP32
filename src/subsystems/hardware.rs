use serialport::SerialPortType;

use crate::core::error::AppError;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct SerialPortSummary {
    pub name: String,
    pub port_type: String,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
}

/// Extension interface for future Arduino/turntable/laser hardware synchronization.
/// The application never requires physical microcontroller hardware to operate.
pub struct HardwareSubsystem {
    pub discovered_ports: Vec<SerialPortSummary>,
    pub last_discovery_error: Option<String>,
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
            last_discovery_error: None,
        }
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

        Ok(&self.discovered_ports)
    }
}
