use super::SensorReading;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

#[derive(Default, Debug)]
pub struct LhmSnapshot {
    pub cpu_temp_c: Option<f32>,
    pub cpu_power_w: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_power_w: Option<f32>,
    pub gpu_fan_rpm: Option<f32>,
    pub readings: Vec<SensorReading>,
}

pub struct LhmHttpCollector {
    last_failed_attempt: Option<Instant>,
}

impl LhmHttpCollector {
    pub fn new() -> Self {
        Self {
            last_failed_attempt: None,
        }
    }

    pub fn poll(&mut self) -> Option<LhmSnapshot> {
        // Back off for 12 seconds when LibreHardwareMonitor web server (port 8085) is offline
        if let Some(prev) = self.last_failed_attempt {
            if prev.elapsed() < Duration::from_secs(12) {
                return None;
            }
        }

        let addr: SocketAddr = "127.0.0.1:8085".parse().ok()?;
        let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(35)) {
            Ok(s) => s,
            Err(_) => {
                self.last_failed_attempt = Some(Instant::now());
                return None;
            }
        };

        let _ = stream.set_read_timeout(Some(Duration::from_millis(120)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(60)));
        if stream
            .write_all(b"GET /data.json HTTP/1.0\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .is_err()
        {
            self.last_failed_attempt = Some(Instant::now());
            return None;
        }

        let mut resp = String::new();
        if stream.read_to_string(&mut resp).is_err() {
            self.last_failed_attempt = Some(Instant::now());
            return None;
        }

        let body = resp.split("\r\n\r\n").nth(1).unwrap_or(&resp);
        let root: Value = match serde_json::from_str(body) {
            Ok(v) => v,
            Err(_) => {
                self.last_failed_attempt = Some(Instant::now());
                return None;
            }
        };

        self.last_failed_attempt = None;
        let mut out = LhmSnapshot::default();
        walk_lhm_node(&root, "", &mut out);
        if out.readings.is_empty() {
            None
        } else {
            Some(out)
        }
    }
}

fn walk_lhm_node(node: &Value, parent_group: &str, out: &mut LhmSnapshot) {
    let text = node.get("Text").and_then(Value::as_str).unwrap_or("");
    let val_str = node.get("Value").and_then(Value::as_str).unwrap_or("");
    let sensor_id = node.get("SensorId").and_then(Value::as_str).unwrap_or("");

    let group = if !sensor_id.is_empty() {
        parent_group
    } else if !text.is_empty() {
        text
    } else {
        parent_group
    };

    if !sensor_id.is_empty() && !val_str.is_empty() {
        if let Some((value, unit)) = parse_value_and_unit(val_str) {
            let lower_id = sensor_id.to_ascii_lowercase();
            let lower_text = text.to_ascii_lowercase();

            if lower_id.contains("cpu") && unit == "°C" && out.cpu_temp_c.is_none() {
                if lower_text.contains("package")
                    || lower_text.contains("tctl")
                    || lower_text.contains("core")
                {
                    out.cpu_temp_c = Some(value);
                }
            }
            if lower_id.contains("cpu")
                && unit == "W"
                && lower_text.contains("package")
                && out.cpu_power_w.is_none()
            {
                out.cpu_power_w = Some(value);
            }
            if lower_id.contains("gpu") && unit == "°C" && out.gpu_temp_c.is_none() {
                if lower_text.contains("core")
                    || lower_text.contains("edge")
                    || lower_text.contains("gpu")
                {
                    out.gpu_temp_c = Some(value);
                }
            }
            if lower_id.contains("gpu") && unit == "W" && out.gpu_power_w.is_none() {
                out.gpu_power_w = Some(value);
            }
            if lower_id.contains("gpu") && unit == "RPM" && out.gpu_fan_rpm.is_none() {
                out.gpu_fan_rpm = Some(value);
            }

            out.readings.push(SensorReading {
                id: format!("lhm.{sensor_id}"),
                label: format!("{parent_group} / {text}").trim_matches(&[' ', '/'][..]).to_string(),
                category: parent_group.to_string(),
                value,
                unit,
                min: None,
                max: None,
                source: "LibreHardwareMonitor".to_string(),
            });
        }
    }

    if let Some(children) = node.get("Children").and_then(Value::as_array) {
        for child in children {
            walk_lhm_node(child, group, out);
        }
    }
}

fn parse_value_and_unit(raw: &str) -> Option<(f32, String)> {
    let cleaned = raw.trim().replace(',', ".");
    let mut parts = cleaned.split_whitespace();
    let num_part = parts.next()?;
    let value: f32 = num_part.parse().ok()?;
    let unit = parts.collect::<Vec<_>>().join(" ");
    Some((value, unit))
}
