export interface SensorReading {
  id: string;
  label: string;
  category: string;
  value: number;
  unit: string;
  min: number | null;
  max: number | null;
  source: string;
}

export interface ProcessUsage {
  name: string;
  count: number;
  cpuPercent: number;
  memoryMb: number;
}

export interface HardwareSnapshot {
  timestampMs: number;
  cpuName: string;
  cpuUsagePercent: number;
  cpuFrequencyMhz: number;
  cpuCoreUsages: number[];
  cpuTempC: number | null;
  cpuPowerW: number | null;

  gpuName: string;
  gpuUsagePercent: number;
  gpuVramUsedMb: number;
  gpuVramTotalMb: number;
  gpuTempC: number | null;
  gpuClockMhz: number | null;
  gpuPowerW: number | null;
  gpuFanPercent: number | null;
  gpuFanRpm: number | null;
  fps: number | null;

  ramUsedGb: number;
  ramTotalGb: number;
  ramUsagePercent: number;
  swapUsedGb: number;
  swapTotalGb: number;

  netDownBps: number;
  netUpBps: number;
  diskReadBps: number;
  diskWriteBps: number;

  activeSources: string[];
  extraSensors: SensorReading[];
  topCpuProcesses: ProcessUsage[];
  topMemProcesses: ProcessUsage[];
}

export interface TileConfig {
  id: string;
  kind: string;
  title: string;
  enabled: boolean;
  showGraph: boolean;
  showDetails: boolean;
  sensorId: string | null;
}

export interface WidgetConfig {
  theme: string;
  alwaysOnTop: boolean;
  lockedPosition: boolean;
  clickThrough: boolean;
  pollIntervalMs: number;
  opacityPercent: number;
  compactMode: boolean;
  preferredMonitorIndex: number;
  anchor: string;
  windowX: number | null;
  windowY: number | null;
  windowWidth: number | null;
  windowHeight: number | null;
  tiles: TileConfig[];
}

export interface DisplayInfo {
  index: number;
  label: string;
  rawName: string;
  isPrimary: boolean;
  isCurrent: boolean;
  x: number;
  y: number;
  width: number;
  height: number;
  scaleFactor: number;
}
