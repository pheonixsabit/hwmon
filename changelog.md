## [2026-12-26 22:55:10 +06:00]
**Summary:** Inspected local hardware and SDK toolchains, then created the modular architecture and phased implementation plan for the Windows 11 desktop widget hardware monitor.
**Changes:**
- Created `i:\hwmon\thinking.md`: Logged initial exploration and architecture planning intents.
- Created `i:\hwmon\PLAN.md`: Documented the Tauri v2 + Rust multi-source sensor backend (`sysinfo`/PDH, MSI Afterburner `MAHMSharedMemory`, LibreHardwareMonitor WMI) and extensible desktop widget registry plan.
- Created `implementation_plan.md` artifact: Presented the interactive architecture diagram, phases, and window-layout choice for review.

## [2026-12-27 21:15:30 +06:00]
**Summary:** Built, verified, and launched the single-panel Windows 11 desktop widget hardware monitor with single-monitor and dual-monitor switching, multi-source Windows + MSI Afterburner telemetry, and Git repository setup.
**Changes:**
- Modified `i:\hwmon\PLAN.md`: Locked in the single compact panel architecture and 1-monitor / 2-monitor switching with off-screen rescue clamping.
- Created `i:\hwmon\src-tauri\Cargo.toml`, `build.rs`, `tauri.conf.json`, `capabilities\default.json`, and `icons\`: Configured the frameless, transparent Tauri v2 desktop widget shell and system tray permissions.
- Created `i:\hwmon\src-tauri\src\sensors\mod.rs`, `native_win.rs`, `afterburner_mahm.rs`, and `lhm_http.rs`: Implemented native `sysinfo` + DXGI + Windows PDH GPU/VRAM/disk telemetry, MSI Afterburner `MAHMSharedMemory` shared-memory integration, and LibreHardwareMonitor JSON server auto-discovery.
- Created `i:\hwmon\src-tauri\src\config.rs`, `displays.rs`, and `main.rs`: Added `widgets.json` state persistence, `D1`/`D2` display enumeration and corner snapping, off-screen window rescue, system tray controls (including click-through overlay unlock), and `--dump-once` JSON verification mode.
- Created `i:\hwmon\package.json`, `tsconfig.json`, `vite.config.ts`, `index.html`, `src\tokens.css`, `src\styles.css`, `src\types.ts`, `src\widgets\registry.ts`, and `src\main.ts`: Built the token-driven compact widget UI, extensible widget registry, custom sensor picker, and header monitor switcher (`0` errors/warnings in TypeScript, Vite, and `sloplint`).
- Created `i:\hwmon\.gitignore` and `i:\hwmon\README.md`: Added repository ignore rules and build/customization documentation.

## [2026-12-27 21:32:00 +06:00]
**Summary:** Enabled Tauri `custom-protocol` feature by default so standalone release builds embed `dist/` assets instead of connecting to `localhost:1420`, then rebuilt and relaunched `hwmon.exe`.
**Changes:**
- Modified `i:\hwmon\src-tauri\Cargo.toml`: Added `[features] default = ["custom-protocol"]` (`custom-protocol = ["tauri/custom-protocol"]`).

## [2026-12-27 21:33:15 +06:00]
**Summary:** Moved the desktop widget to the secondary monitor (`Display 2`) and updated the default config to prefer the secondary screen when two displays are connected.
**Changes:**
- Modified `i:\hwmon\widgets.json`: Set `preferredMonitorIndex` to `1` (`Display 2`, `top-right`) and cleared saved primary-monitor coordinates.
- Modified `i:\hwmon\src-tauri\src\config.rs`: Updated default `preferred_monitor_index` to `1` (automatically clamps back to `0` when running on a single monitor).

## [2026-12-27 21:50:40 +06:00]
**Summary:** Added a translucent frosted panel finish (`78%` default opacity with blur) and made the AMD Radeon / Ryzen crimson-and-amber palette the default theme, with a Graphite alternate in the Customize drawer.
**Changes:**
- Modified `i:\hwmon\src\tokens.css` & `i:\hwmon\src\styles.css`: Styled default `:root` tokens for AMD Radeon (`#f0323c` crimson accent, `#ff7a29` Ryzen orange secondary, translucent dark carbon surface, top crimson accent border, frosted blur) and preserved `:root[data-theme="graphite"]`.
- Modified `i:\hwmon\src-tauri\src\config.rs`, `i:\hwmon\src\types.ts`, `i:\hwmon\src\main.ts`, and `i:\hwmon\widgets.json`: Added persisted `theme` (`"amd"` default), lowered default `opacityPercent` to `78`, and added a Theme selector in the Customize drawer.

## [2026-12-27 22:05:35 +06:00]
**Summary:** Added the "Top processes" widget tile tracking the most resource-hungry CPU and memory apps in both compact and expanded modes, rebuilt `hwmon.exe`, and relaunched on Display 2.
**Changes:**
- Modified `i:\hwmon\src-tauri\src\sensors\mod.rs` and `native_win.rs`: Added `ProcessUsage` and throttled (1.8 s) grouped process sampling (`topCpuProcesses`, `topMemProcesses`) normalized to 0–100% total CPU while excluding idle system processes.
- Modified `i:\hwmon\src-tauri\src\config.rs`: Added the `processes` tile to defaults and auto-migrated existing `widgets.json` configs to include it.
- Modified `i:\hwmon\src\types.ts`, `src\widgets\registry.ts`, and `src\styles.css`: Registered the `processes` widget showing top CPU and top RAM consumers in compact mode and a top-3 CPU + top RAM breakdown in expanded mode.
