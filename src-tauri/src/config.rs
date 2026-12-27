use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TileConfig {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub enabled: bool,
    pub show_graph: bool,
    pub show_details: bool,
    pub sensor_id: Option<String>,
}

fn default_theme() -> String {
    "amd".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetConfig {
    #[serde(default = "default_theme")]
    pub theme: String,
    pub always_on_top: bool,
    pub locked_position: bool,
    pub click_through: bool,
    pub poll_interval_ms: u64,
    pub opacity_percent: u8,
    pub compact_mode: bool,
    pub preferred_monitor_index: usize,
    pub anchor: String,
    pub window_x: Option<i32>,
    pub window_y: Option<i32>,
    pub window_width: Option<u32>,
    pub window_height: Option<u32>,
    pub tiles: Vec<TileConfig>,
}

impl Default for WidgetConfig {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            always_on_top: true,
            locked_position: false,
            click_through: false,
            poll_interval_ms: 1000,
            opacity_percent: 78,
            compact_mode: false,
            preferred_monitor_index: 1,
            anchor: "top-right".to_string(),
            window_x: None,
            window_y: None,
            window_width: Some(356),
            window_height: Some(540),
            tiles: vec![
                TileConfig {
                    id: "cpu".to_string(),
                    kind: "cpu".to_string(),
                    title: "Processor".to_string(),
                    enabled: true,
                    show_graph: true,
                    show_details: true,
                    sensor_id: None,
                },
                TileConfig {
                    id: "gpu".to_string(),
                    kind: "gpu".to_string(),
                    title: "Graphics".to_string(),
                    enabled: true,
                    show_graph: true,
                    show_details: true,
                    sensor_id: None,
                },
                TileConfig {
                    id: "memory".to_string(),
                    kind: "memory".to_string(),
                    title: "Memory".to_string(),
                    enabled: true,
                    show_graph: false,
                    show_details: true,
                    sensor_id: None,
                },
                TileConfig {
                    id: "io".to_string(),
                    kind: "io".to_string(),
                    title: "Network and storage".to_string(),
                    enabled: true,
                    show_graph: false,
                    show_details: true,
                    sensor_id: None,
                },
                TileConfig {
                    id: "processes".to_string(),
                    kind: "processes".to_string(),
                    title: "Top processes".to_string(),
                    enabled: true,
                    show_graph: false,
                    show_details: true,
                    sensor_id: None,
                },
            ],
        }
    }
}

pub fn resolve_config_path(app: &AppHandle) -> PathBuf {
    // Prefer workspace root widgets.json during local development when present or inside repo
    if let Ok(cwd) = std::env::current_dir() {
        if cwd.join("PLAN.md").exists() {
            return cwd.join("widgets.json");
        }
        if let Some(parent) = cwd.parent() {
            if parent.join("PLAN.md").exists() {
                return parent.join("widgets.json");
            }
        }
    }

    if let Ok(dir) = app.path().app_config_dir() {
        let _ = fs::create_dir_all(&dir);
        return dir.join("widgets.json");
    }

    PathBuf::from("widgets.json")
}

pub fn load_or_init_config(path: &Path) -> WidgetConfig {
    if let Ok(raw) = fs::read_to_string(path) {
        if let Ok(mut parsed) = serde_json::from_str::<WidgetConfig>(&raw) {
            parsed.poll_interval_ms = parsed.poll_interval_ms.clamp(250, 5000);
            parsed.opacity_percent = parsed.opacity_percent.clamp(45, 100);
            if !parsed.tiles.iter().any(|t| t.kind == "processes") {
                parsed.tiles.push(TileConfig {
                    id: "processes".to_string(),
                    kind: "processes".to_string(),
                    title: "Top processes".to_string(),
                    enabled: true,
                    show_graph: false,
                    show_details: true,
                    sensor_id: None,
                });
                let _ = write_config_file(path, &parsed);
            }
            return parsed;
        }
    }
    let cfg = WidgetConfig::default();
    let _ = write_config_file(path, &cfg);
    cfg
}

pub fn write_config_file(path: &Path, cfg: &WidgetConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}
