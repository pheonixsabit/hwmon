pub mod afterburner_mahm;
pub mod lhm_http;
pub mod native_win;

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SensorReading {
    pub id: String,
    pub label: String,
    pub category: String,
    pub value: f32,
    pub unit: String,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessUsage {
    pub name: String,
    pub count: u32,
    pub cpu_percent: f32,
    pub memory_mb: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareSnapshot {
    pub timestamp_ms: u64,
    pub cpu_name: String,
    pub cpu_usage_percent: f32,
    pub cpu_frequency_mhz: u64,
    pub cpu_core_usages: Vec<f32>,
    pub cpu_temp_c: Option<f32>,
    pub cpu_power_w: Option<f32>,

    pub gpu_name: String,
    pub gpu_usage_percent: f32,
    pub gpu_vram_used_mb: f32,
    pub gpu_vram_total_mb: f32,
    pub gpu_temp_c: Option<f32>,
    pub gpu_clock_mhz: Option<f32>,
    pub gpu_power_w: Option<f32>,
    pub gpu_fan_percent: Option<f32>,
    pub gpu_fan_rpm: Option<f32>,
    pub fps: Option<f32>,

    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_usage_percent: f32,
    pub swap_used_gb: f32,
    pub swap_total_gb: f32,

    pub net_down_bps: f64,
    pub net_up_bps: f64,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,

    pub active_sources: Vec<String>,
    pub extra_sensors: Vec<SensorReading>,
    pub top_cpu_processes: Vec<ProcessUsage>,
    pub top_mem_processes: Vec<ProcessUsage>,
}

pub struct SensorAggregator {
    native: native_win::NativeWinCollector,
    lhm: lhm_http::LhmHttpCollector,
}

impl SensorAggregator {
    pub fn new() -> Self {
        Self {
            native: native_win::NativeWinCollector::new(),
            lhm: lhm_http::LhmHttpCollector::new(),
        }
    }

    pub fn sample(&mut self) -> HardwareSnapshot {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let mut snap = self.native.collect(now_ms);

        if let Some(mahm) = afterburner_mahm::read_mahm_snapshot() {
            snap.active_sources.push("MSI Afterburner (MAHM)".to_string());
            if let Some(v) = mahm.gpu_temp_c {
                snap.gpu_temp_c = Some(v);
            }
            if let Some(v) = mahm.gpu_usage_percent {
                if v >= 0.0 && v <= 100.0 {
                    snap.gpu_usage_percent = v;
                }
            }
            if let Some(v) = mahm.gpu_vram_used_mb {
                if v > 0.0 {
                    snap.gpu_vram_used_mb = v;
                }
            }
            if let Some(v) = mahm.gpu_clock_mhz {
                snap.gpu_clock_mhz = Some(v);
            }
            if let Some(v) = mahm.gpu_power_w {
                snap.gpu_power_w = Some(v);
            }
            if let Some(v) = mahm.gpu_fan_percent {
                snap.gpu_fan_percent = Some(v);
            }
            if let Some(v) = mahm.gpu_fan_rpm {
                snap.gpu_fan_rpm = Some(v);
            }
            if let Some(v) = mahm.cpu_temp_c {
                snap.cpu_temp_c = Some(v);
            }
            if let Some(v) = mahm.cpu_power_w {
                snap.cpu_power_w = Some(v);
            }
            if let Some(v) = mahm.cpu_clock_mhz {
                if v > 100.0 {
                    snap.cpu_frequency_mhz = v.round() as u64;
                }
            }
            if let Some(v) = mahm.fps {
                if v > 0.0 {
                    snap.fps = Some(v);
                }
            }
            snap.extra_sensors.extend(mahm.readings);
        }

        if let Some(lhm_data) = self.lhm.poll() {
            snap.active_sources
                .push("LibreHardwareMonitor (HTTP)".to_string());
            if snap.cpu_temp_c.is_none() {
                snap.cpu_temp_c = lhm_data.cpu_temp_c;
            }
            if snap.cpu_power_w.is_none() {
                snap.cpu_power_w = lhm_data.cpu_power_w;
            }
            if snap.gpu_temp_c.is_none() {
                snap.gpu_temp_c = lhm_data.gpu_temp_c;
            }
            if snap.gpu_power_w.is_none() {
                snap.gpu_power_w = lhm_data.gpu_power_w;
            }
            if snap.gpu_fan_rpm.is_none() {
                snap.gpu_fan_rpm = lhm_data.gpu_fan_rpm;
            }
            snap.extra_sensors.extend(lhm_data.readings);
        }

        snap
    }
}
