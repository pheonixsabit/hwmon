# Hardware monitor desktop widget plan

This plan defines the Windows 11 desktop widget hardware monitor in `i:\hwmon` built with **Tauri v2** (Rust `1.99` backend + built-in Windows WebView2 frontend, Node.js `24.24` build tooling).

## Local environment & display setup

- **OS:** Microsoft Windows 11 Pro (`10.0.26300`)
- **CPU:** AMD Ryzen 7 5700X (8 cores / 16 threads)
- **GPU:** AMD Radeon RX 9060 XT
- **Displays:** Dual 1080p monitors (`\\.\DISPLAY1` primary `0,0 1920x1080` and `\\.\DISPLAY2` secondary `1920,0 1920x1080`, Value-TOP & LG FULL HD), with automatic fallback when operating on a single monitor
- **Toolchains:** Rust / Cargo `1.99.1`, Visual Studio 2022 BuildTools, Node.js `v24.24.0` (`npm.cmd`), Git `2.56.1`
- **Active sensor utility:** `MSIAfterburner`

## 1. Pluggable sensor backend (Rust)

A normalized sensor snapshot (`SensorSnapshot` keyed by stable IDs such as `cpu.usage.total`, `cpu.usage.core.0..15`, `cpu.temp.package`, `gpu.usage.core`, `gpu.vram.used_mb`, `gpu.temp.edge`, `ram.usage.percent`, `disk.read_bps`, `net.down_bps`) fed by prioritized providers:

1. **Native OS & Windows PDH provider (always available, no admin required):**
   - `sysinfo` + Windows PDH counters (`\GPU Engine(*)\Utilization Percentage`, `\GPU Adapter Memory(*)\Dedicated Usage`) for total/per-thread CPU load, GPU engine utilization, dedicated VRAM usage, system memory, disk I/O, and network rates.
2. **MSI Afterburner shared memory provider (`MAHMSharedMemory`):**
   - Reads live GPU/CPU temperatures, clocks, fan speeds, power draw, and framerate directly from MSI Afterburner's Win32 file-mapped memory (`MAHMSharedMemory`) whenever Afterburner is running.
3. **LibreHardwareMonitor / OpenHardwareMonitor WMI provider (optional enrichment):**
   - Queries `root\LibreHardwareMonitor` or `root\OpenHardwareMonitor` WMI sensors when either utility is active.

## 2. Single compact panel & 1-monitor / 2-monitor accessibility

- **Single compact movable panel:** One frameless, translucent desktop panel holding toggleable, reorderable metric tiles (`CPU`, `GPU`, `RAM`, `Network & Disk`, plus an expandable sensor explorer for extra raw sensors).
- **1-monitor & 2-monitor seamless switching:**
  - Queries connected monitors dynamically (`list_monitors` command + monitor change polling).
  - Header quick-switch buttons (`D1`, `D2`, ...) and corner-anchor presets (`Top-Left`, `Top-Right`, `Bottom-Left`, `Bottom-Right`) move the compact panel cleanly between Monitor 1 and Monitor 2, or let you drag it anywhere across the virtual desktop.
  - **Off-screen rescue clamping:** On launch or when unplugging down to one monitor, saved coordinates are validated against active monitor work areas and clamped back onto an active screen automatically.
- **System tray & desktop controls:** Always-on-top pin toggle, position lock, click-through overlay mode (unlockable from the system tray), polling interval selector (`500 ms`, `1000 ms`, `2000 ms`), and persistent `widgets.json` configuration.

## 3. UI craft baseline

- CSS custom-property tokens declared exclusively in `src/tokens.css` (`:root`), zero inline hex colors or font families elsewhere.
- `tabular-nums` alignment on all live figures, sentence-case labels, GPU-composited `transform: scaleX(...)` usage bars, `:focus-visible` states on all controls, and `prefers-reduced-motion: reduce` support.
