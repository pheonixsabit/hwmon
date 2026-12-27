use serde::{Deserialize, Serialize};
use tauri::{Monitor, PhysicalPosition, PhysicalSize, Position, WebviewWindow};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayInfo {
    pub index: usize,
    pub label: String,
    pub raw_name: String,
    pub is_primary: bool,
    pub is_current: bool,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
}

const EDGE_MARGIN_PX: i32 = 20;
const TASKBAR_RESERVE_PX: i32 = 52;

pub fn enumerate_displays(window: &WebviewWindow) -> Vec<DisplayInfo> {
    let primary_pos = window
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| (*m.position(), *m.size()));

    let mut monitors: Vec<Monitor> = window.available_monitors().unwrap_or_default();
    // Sort displays consistently: primary display first if at (0,0), otherwise left-to-right then top-to-bottom
    monitors.sort_by(|a, b| {
        let a_prim = primary_pos
            .map(|(p, s)| *a.position() == p && *a.size() == s)
            .unwrap_or(false);
        let b_prim = primary_pos
            .map(|(p, s)| *b.position() == p && *b.size() == s)
            .unwrap_or(false);
        b_prim
            .cmp(&a_prim)
            .then_with(|| a.position().x.cmp(&b.position().x))
            .then_with(|| a.position().y.cmp(&b.position().y))
    });

    let win_center = current_window_center(window);

    monitors
        .into_iter()
        .enumerate()
        .map(|(idx, mon)| {
            let pos = mon.position();
            let size = mon.size();
            let is_primary = primary_pos
                .map(|(p, s)| *pos == p && *size == s)
                .unwrap_or(idx == 0);

            let is_current = win_center
                .map(|(cx, cy)| {
                    cx >= pos.x
                        && cx < pos.x + (size.width as i32)
                        && cy >= pos.y
                        && cy < pos.y + (size.height as i32)
                })
                .unwrap_or(idx == 0);

            let raw_name = mon
                .name()
                .cloned()
                .unwrap_or_else(|| format!("DISPLAY{}", idx + 1));

            let label = if is_primary {
                format!("D{} Primary", idx + 1)
            } else {
                format!("D{}", idx + 1)
            };

            DisplayInfo {
                index: idx,
                label,
                raw_name,
                is_primary,
                is_current,
                x: pos.x,
                y: pos.y,
                width: size.width,
                height: size.height,
                scale_factor: mon.scale_factor(),
            }
        })
        .collect()
}

pub fn compute_anchor_position(
    display: &DisplayInfo,
    win_size: PhysicalSize<u32>,
    anchor: &str,
) -> PhysicalPosition<i32> {
    let margin = (EDGE_MARGIN_PX as f64 * display.scale_factor).round() as i32;
    let taskbar = (TASKBAR_RESERVE_PX as f64 * display.scale_factor).round() as i32;

    let usable_w = (display.width as i32).max(win_size.width as i32 + margin * 2);
    let usable_h = (display.height as i32 - taskbar).max(win_size.height as i32 + margin * 2);

    let left_x = display.x + margin;
    let right_x = display.x + usable_w - (win_size.width as i32) - margin;
    let top_y = display.y + margin;
    let bottom_y = display.y + usable_h - (win_size.height as i32) - margin;

    match anchor {
        "top-left" => PhysicalPosition::new(left_x, top_y),
        "bottom-left" => PhysicalPosition::new(left_x, bottom_y.max(top_y)),
        "bottom-right" => PhysicalPosition::new(right_x.max(left_x), bottom_y.max(top_y)),
        _ => PhysicalPosition::new(right_x.max(left_x), top_y),
    }
}

pub fn place_on_display(
    window: &WebviewWindow,
    monitor_index: usize,
    anchor: &str,
) -> Option<(usize, PhysicalPosition<i32>)> {
    let displays = enumerate_displays(window);
    if displays.is_empty() {
        return None;
    }
    let chosen_idx = monitor_index.min(displays.len() - 1);
    let target = &displays[chosen_idx];
    let size = window
        .outer_size()
        .unwrap_or_else(|_| PhysicalSize::new(356, 540));

    let pos = compute_anchor_position(target, size, anchor);
    let _ = window.set_position(Position::Physical(pos));
    Some((chosen_idx, pos))
}

/// Ensures the widget window stays reachable when switching between dual-monitor and single-monitor setups.
pub fn ensure_window_visible(
    window: &WebviewWindow,
    saved_x: Option<i32>,
    saved_y: Option<i32>,
    preferred_monitor: usize,
    anchor: &str,
) -> Option<PhysicalPosition<i32>> {
    let displays = enumerate_displays(window);
    if displays.is_empty() {
        return None;
    }
    let size = window
        .outer_size()
        .unwrap_or_else(|_| PhysicalSize::new(356, 540));

    if let (Some(x), Some(y)) = (saved_x, saved_y) {
        if is_rect_reachable_on_any_display(x, y, size.width, size.height, &displays) {
            let pos = PhysicalPosition::new(x, y);
            let _ = window.set_position(Position::Physical(pos));
            return Some(pos);
        }
    }

    place_on_display(window, preferred_monitor, anchor).map(|(_, pos)| pos)
}

fn is_rect_reachable_on_any_display(
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    displays: &[DisplayInfo],
) -> bool {
    let min_visible_w = (w as i32).min(140);
    let min_visible_h = (h as i32).min(80);
    let right = x + (w as i32);
    let bottom = y + (h as i32);

    displays.iter().any(|d| {
        let d_right = d.x + (d.width as i32);
        let d_bottom = d.y + (d.height as i32);
        let overlap_w = right.min(d_right) - x.max(d.x);
        let overlap_h = bottom.min(d_bottom) - y.max(d.y);
        overlap_w >= min_visible_w && overlap_h >= min_visible_h
    })
}

fn current_window_center(window: &WebviewWindow) -> Option<(i32, i32)> {
    let pos = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    Some((
        pos.x + (size.width as i32) / 2,
        pos.y + (size.height as i32) / 2,
    ))
}
