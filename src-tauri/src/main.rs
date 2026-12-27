#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod displays;
mod sensors;

use config::{load_or_init_config, resolve_config_path, write_config_file, WidgetConfig};
use displays::{
    ensure_window_visible, enumerate_displays, place_on_display, DisplayInfo,
};
use sensors::{HardwareSnapshot, SensorAggregator};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalSize, Size, State, WindowEvent};

struct AppState {
    config_path: PathBuf,
    config: Arc<Mutex<WidgetConfig>>,
    latest_snapshot: Arc<Mutex<Option<HardwareSnapshot>>>,
}

#[tauri::command]
fn get_snapshot(state: State<'_, AppState>) -> Option<HardwareSnapshot> {
    state
        .latest_snapshot
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> Result<WidgetConfig, String> {
    state
        .config
        .lock()
        .map(|cfg| cfg.clone())
        .map_err(|_| "Failed to lock configuration".to_string())
}

#[tauri::command]
fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    mut new_config: WidgetConfig,
) -> Result<WidgetConfig, String> {
    new_config.poll_interval_ms = new_config.poll_interval_ms.clamp(250, 5000);
    new_config.opacity_percent = new_config.opacity_percent.clamp(45, 100);

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_always_on_top(new_config.always_on_top);
        let _ = window.set_ignore_cursor_events(new_config.click_through);
    }

    write_config_file(&state.config_path, &new_config)?;
    if let Ok(mut guard) = state.config.lock() {
        *guard = new_config.clone();
    }
    let _ = app.emit("hwmon://config-updated", &new_config);
    Ok(new_config)
}

#[tauri::command]
fn get_displays(app: AppHandle) -> Result<Vec<DisplayInfo>, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Main widget window not found".to_string())?;
    Ok(enumerate_displays(&window))
}

#[tauri::command]
fn move_to_display(
    app: AppHandle,
    state: State<'_, AppState>,
    monitor_index: usize,
    anchor: Option<String>,
) -> Result<Vec<DisplayInfo>, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Main widget window not found".to_string())?;

    let chosen_anchor = anchor.unwrap_or_else(|| {
        state
            .config
            .lock()
            .map(|c| {
                if c.anchor == "custom" {
                    "top-right".to_string()
                } else {
                    c.anchor.clone()
                }
            })
            .unwrap_or_else(|_| "top-right".to_string())
    });

    if let Some((actual_idx, pos)) = place_on_display(&window, monitor_index, &chosen_anchor) {
        if let Ok(mut cfg) = state.config.lock() {
            cfg.preferred_monitor_index = actual_idx;
            cfg.anchor = chosen_anchor;
            cfg.window_x = Some(pos.x);
            cfg.window_y = Some(pos.y);
            let _ = write_config_file(&state.config_path, &cfg);
            let _ = app.emit("hwmon://config-updated", &*cfg);
        }
    }

    Ok(enumerate_displays(&window))
}

#[tauri::command]
fn set_click_through(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<WidgetConfig, String> {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_ignore_cursor_events(enabled);
    }
    let mut updated = state
        .config
        .lock()
        .map_err(|_| "Failed to lock configuration".to_string())?;
    updated.click_through = enabled;
    write_config_file(&state.config_path, &updated)?;
    let cloned = updated.clone();
    drop(updated);
    let _ = app.emit("hwmon://config-updated", &cloned);
    Ok(cloned)
}

#[tauri::command]
fn rescue_offscreen_window(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<DisplayInfo>, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Main widget window not found".to_string())?;

    if let Ok(mut cfg) = state.config.lock() {
        let cur_pos = window.outer_position().ok();
        let x = cur_pos.map(|p| p.x).or(cfg.window_x);
        let y = cur_pos.map(|p| p.y).or(cfg.window_y);
        if let Some(rescued) =
            ensure_window_visible(&window, x, y, cfg.preferred_monitor_index, &cfg.anchor)
        {
            cfg.window_x = Some(rescued.x);
            cfg.window_y = Some(rescued.y);
            let _ = write_config_file(&state.config_path, &cfg);
        }
    }

    Ok(enumerate_displays(&window))
}

fn setup_system_tray(app: &AppHandle, state_cfg: Arc<Mutex<WidgetConfig>>, cfg_path: PathBuf) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Show HWMon Panel", true, None::<&str>)?;
    let unlock_item = MenuItem::with_id(
        app,
        "unlock_overlay",
        "Unlock Click-Through Overlay",
        true,
        None::<&str>,
    )?;
    let top_item = MenuItem::with_id(
        app,
        "toggle_top",
        "Toggle Always on Top",
        true,
        None::<&str>,
    )?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let mon1_item = MenuItem::with_id(
        app,
        "move_d1",
        "Move to Display 1 (Top-Right)",
        true,
        None::<&str>,
    )?;
    let mon2_item = MenuItem::with_id(
        app,
        "move_d2",
        "Move to Display 2 (Top-Right)",
        true,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit HWMon", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_item,
            &unlock_item,
            &top_item,
            &sep1,
            &mon1_item,
            &mon2_item,
            &sep2,
            &quit_item,
        ],
    )?;

    let mut tray_builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("HWMon Desktop Widget")
        .on_menu_event(move |app_handle, event| {
            let id = event.id().as_ref();
            match id {
                "show" => {
                    if let Some(w) = app_handle.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.unminimize();
                        let _ = w.set_focus();
                    }
                }
                "unlock_overlay" => {
                    if let Some(w) = app_handle.get_webview_window("main") {
                        let _ = w.set_ignore_cursor_events(false);
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                    if let Ok(mut cfg) = state_cfg.lock() {
                        cfg.click_through = false;
                        let _ = write_config_file(&cfg_path, &cfg);
                        let _ = app_handle.emit("hwmon://config-updated", &*cfg);
                    }
                }
                "toggle_top" => {
                    if let Ok(mut cfg) = state_cfg.lock() {
                        cfg.always_on_top = !cfg.always_on_top;
                        if let Some(w) = app_handle.get_webview_window("main") {
                            let _ = w.set_always_on_top(cfg.always_on_top);
                        }
                        let _ = write_config_file(&cfg_path, &cfg);
                        let _ = app_handle.emit("hwmon://config-updated", &*cfg);
                    }
                }
                "move_d1" | "move_d2" => {
                    let idx = if id == "move_d1" { 0 } else { 1 };
                    if let Some(w) = app_handle.get_webview_window("main") {
                        let _ = w.show();
                        if let Some((actual_idx, pos)) = place_on_display(&w, idx, "top-right") {
                            if let Ok(mut cfg) = state_cfg.lock() {
                                cfg.preferred_monitor_index = actual_idx;
                                cfg.anchor = "top-right".to_string();
                                cfg.window_x = Some(pos.x);
                                cfg.window_y = Some(pos.y);
                                let _ = write_config_file(&cfg_path, &cfg);
                                let _ = app_handle.emit("hwmon://config-updated", &*cfg);
                            }
                        }
                    }
                }
                "quit" => {
                    app_handle.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app_handle = tray.app_handle();
                if let Some(w) = app_handle.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        tray_builder = tray_builder.icon(icon);
    }

    let _tray = tray_builder.build(app)?;
    Ok(())
}

fn main() {
    // Headless telemetry verification mode: prints one settled JSON snapshot and exits
    if std::env::args().any(|arg| arg == "--dump-once") {
        let mut agg = SensorAggregator::new();
        let _warmup = agg.sample();
        thread::sleep(Duration::from_millis(350));
        let snap = agg.sample();
        if let Ok(json) = serde_json::to_string_pretty(&snap) {
            println!("{json}");
        }
        return;
    }

    tauri::Builder::default()
        .setup(|app| {
            let config_path = resolve_config_path(app.handle());
            let mut initial_cfg = load_or_init_config(&config_path);
            // Always boot interactive so user is never locked out on launch; tray or button re-enables overlay
            if initial_cfg.click_through {
                initial_cfg.click_through = false;
                let _ = write_config_file(&config_path, &initial_cfg);
            }

            let config_arc = Arc::new(Mutex::new(initial_cfg.clone()));
            let latest_arc: Arc<Mutex<Option<HardwareSnapshot>>> = Arc::new(Mutex::new(None));

            if let Some(window) = app.get_webview_window("main") {
                if let (Some(w), Some(h)) = (initial_cfg.window_width, initial_cfg.window_height) {
                    let _ = window.set_size(Size::Physical(PhysicalSize::new(
                        w.clamp(300, 720),
                        h.clamp(180, 1200),
                    )));
                }
                let _ = window.set_always_on_top(initial_cfg.always_on_top);
                let _ = ensure_window_visible(
                    &window,
                    initial_cfg.window_x,
                    initial_cfg.window_y,
                    initial_cfg.preferred_monitor_index,
                    &initial_cfg.anchor,
                );

                // Persist dragged position and resized dimensions, plus rescue if a display disconnects
                let win_clone = window.clone();
                let cfg_for_events = Arc::clone(&config_arc);
                let path_for_events = config_path.clone();
                window.on_window_event(move |event| match event {
                    WindowEvent::Moved(pos) => {
                        // Windows sends (-32000, -32000) when minimized; ignore minimized coordinates
                        if pos.x > -16000 && pos.y > -16000 {
                            if let Ok(mut cfg) = cfg_for_events.lock() {
                                cfg.window_x = Some(pos.x);
                                cfg.window_y = Some(pos.y);
                                let displays = enumerate_displays(&win_clone);
                                if let Some(cur) = displays.iter().find(|d| d.is_current) {
                                    cfg.preferred_monitor_index = cur.index;
                                }
                                let _ = write_config_file(&path_for_events, &cfg);
                            }
                        }
                    }
                    WindowEvent::Resized(size) => {
                        if size.width >= 280 && size.height >= 160 {
                            if let Ok(mut cfg) = cfg_for_events.lock() {
                                cfg.window_width = Some(size.width);
                                cfg.window_height = Some(size.height);
                                let _ = write_config_file(&path_for_events, &cfg);
                            }
                        }
                    }
                    WindowEvent::ScaleFactorChanged { .. } => {
                        if let Ok(mut cfg) = cfg_for_events.lock() {
                            if let Some(rescued) = ensure_window_visible(
                                &win_clone,
                                cfg.window_x,
                                cfg.window_y,
                                cfg.preferred_monitor_index,
                                &cfg.anchor,
                            ) {
                                cfg.window_x = Some(rescued.x);
                                cfg.window_y = Some(rescued.y);
                                let _ = write_config_file(&path_for_events, &cfg);
                            }
                        }
                    }
                    _ => {}
                });
            }

            let _ = setup_system_tray(app.handle(), Arc::clone(&config_arc), config_path.clone());

            // Background hardware telemetry loop
            let app_handle = app.handle().clone();
            let poll_cfg = Arc::clone(&config_arc);
            let latest_store = Arc::clone(&latest_arc);
            thread::spawn(move || {
                let mut aggregator = SensorAggregator::new();
                let _warmup = aggregator.sample();
                thread::sleep(Duration::from_millis(250));

                loop {
                    let snapshot = aggregator.sample();
                    if let Ok(mut slot) = latest_store.lock() {
                        *slot = Some(snapshot.clone());
                    }
                    let _ = app_handle.emit("hwmon://snapshot", &snapshot);

                    let interval_ms = poll_cfg
                        .lock()
                        .map(|c| c.poll_interval_ms)
                        .unwrap_or(1000)
                        .clamp(250, 5000);
                    thread::sleep(Duration::from_millis(interval_ms));
                }
            });

            app.manage(AppState {
                config_path,
                config: config_arc,
                latest_snapshot: latest_arc,
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            get_config,
            save_config,
            get_displays,
            move_to_display,
            set_click_through,
            rescue_offscreen_window
        ])
        .run(tauri::generate_context!())
        .expect("error while running HWMon desktop widget");
}
