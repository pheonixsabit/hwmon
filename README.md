# HWMon Widget

A compact Windows 11 desktop widget hardware monitor built with Tauri v2 (Rust + WebView2) and TypeScript.

## Features

- **Single compact movable panel:** Displays processor, graphics, memory, network, and disk telemetry in one low-overhead frameless window.
- **Single-monitor and dual-monitor switching:** Detects connected displays automatically, provides `D1` / `D2` header jump buttons and corner-anchor snapping, and rescues off-screen coordinates onto an active monitor when unplugging a second screen.
- **Multi-source Windows sensor backend:**
  - Native OS and Windows PDH counters (`sysinfo`, DXGI adapter inspection, `\GPU Engine(*)\Utilization Percentage`, `\GPU Adapter Memory(*)\Dedicated Usage`, `\PhysicalDisk(_Total)` throughput) with no extra driver setup.
  - MSI Afterburner shared-memory integration (`MAHMSharedMemory`) for GPU/CPU temperatures, clocks, fan speeds, wattage, and in-game FPS when Afterburner is running.
  - LibreHardwareMonitor JSON server integration (`127.0.0.1:8085/data.json`) when active.
- **Extensible widget registry:** Toggle, reorder, or add custom sensor tiles from any discovered hardware reading (`src/widgets/registry.ts` + `widgets.json`), with compact gaming mode and click-through overlay support unlockable from the system tray.

## Requirements

- Windows 10/11 (WebView2 runtime included on Windows 11)
- Rust (`cargo` + MSVC Build Tools)
- Node.js 20+

## Development & Build

```powershell
# Install frontend packages
npm.cmd install

# Verify live hardware sensor output in JSON
cargo run --manifest-path src-tauri/Cargo.toml -- --dump-once

# Launch desktop widget in development mode
npm.cmd run tauri dev

# Build standalone Windows release executable
npm.cmd run tauri build
```

## Adding a new widget type

Register a new widget definition in `src/widgets/registry.ts` using `registerWidget({ kind, defaultTitle, update })`, then add an entry to `widgets.json` (or pick any live sensor directly from the in-app **Customize** panel).
