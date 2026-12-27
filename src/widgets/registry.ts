import type { HardwareSnapshot, TileConfig } from "../types";

export interface WidgetRenderContext {
  tile: TileConfig;
  snapshot: HardwareSnapshot;
  compactMode: boolean;
  getHistory: (seriesKey: string) => number[];
}

export interface WidgetDefinition {
  kind: string;
  defaultTitle: string;
  update: (container: HTMLElement, ctx: WidgetRenderContext) => void;
}

const registry = new Map<string, WidgetDefinition>();

export function registerWidget(def: WidgetDefinition): void {
  registry.set(def.kind, def);
}

export function getWidgetDefinition(kind: string): WidgetDefinition | undefined {
  return registry.get(kind);
}

export function listRegisteredWidgets(): WidgetDefinition[] {
  return Array.from(registry.values());
}

function clamp01(val: number): number {
  if (!Number.isFinite(val)) return 0;
  return Math.min(1, Math.max(0, val));
}

function severitySuffix(percent: number, tempC: number | null): "" | "warn" | "crit" {
  if ((tempC !== null && tempC >= 88) || percent >= 95) return "crit";
  if ((tempC !== null && tempC >= 76) || percent >= 82) return "warn";
  return "";
}

export function formatRateBps(bytesPerSec: number): string {
  if (!Number.isFinite(bytesPerSec) || bytesPerSec < 1024) {
    return `${Math.max(0, Math.round(bytesPerSec))} B/s`;
  }
  const kb = bytesPerSec / 1024;
  if (kb < 1024) {
    return `${kb.toFixed(1)} KB/s`;
  }
  const mb = kb / 1024;
  if (mb < 1024) {
    return `${mb.toFixed(2)} MB/s`;
  }
  return `${(mb / 1024).toFixed(2)} GB/s`;
}

function renderSparklineSvg(samples: number[], maxVal: number, secondary = false): string {
  const width = 280;
  const height = 30;
  if (samples.length < 2 || maxVal <= 0) {
    return `<svg class="sparkline-svg" viewBox="0 0 ${width} ${height}" preserveAspectRatio="none"></svg>`;
  }
  const step = width / Math.max(1, samples.length - 1);
  const coords = samples.map((v, idx) => {
    const x = (idx * step).toFixed(1);
    const norm = clamp01(v / maxVal);
    const y = (height - 2 - norm * (height - 5)).toFixed(1);
    return `${x},${y}`;
  });
  const linePts = coords.join(" ");
  const areaPts = `0,${height} ${linePts} ${((samples.length - 1) * step).toFixed(1)},${height}`;
  const lineClass = secondary ? "sparkline-line stroke-secondary" : "sparkline-line";
  const areaClass = secondary ? "sparkline-area area-secondary" : "sparkline-area";

  return `<svg class="sparkline-svg" viewBox="0 0 ${width} ${height}" preserveAspectRatio="none" aria-hidden="true">
    <polygon class="${areaClass}" points="${areaPts}"></polygon>
    <polyline class="${lineClass}" points="${linePts}"></polyline>
  </svg>`;
}

// 1. Processor widget
registerWidget({
  kind: "cpu",
  defaultTitle: "Processor",
  update(el, { tile, snapshot, compactMode, getHistory }) {
    const pct = snapshot.cpuUsagePercent;
    const sev = severitySuffix(pct, snapshot.cpuTempC);
    const valClass = sev ? `metric-primary-val state-${sev}` : "metric-primary-val";
    const barClass = sev ? `bar-fill fill-${sev}` : "bar-fill";
    const ghz =
      snapshot.cpuFrequencyMhz > 0
        ? `${(snapshot.cpuFrequencyMhz / 1000).toFixed(2)} GHz`
        : "Active";

    const metaPairs: Array<[string, string]> = [["Clock", ghz]];
    if (snapshot.cpuTempC !== null) {
      metaPairs.push(["Temp", `${snapshot.cpuTempC.toFixed(1)} °C`]);
    } else {
      metaPairs.push(["Threads", `${snapshot.cpuCoreUsages.length}`]);
    }
    if (snapshot.cpuPowerW !== null) {
      metaPairs.push(["Package", `${snapshot.cpuPowerW.toFixed(1)} W`]);
    }

    const showDetails = !compactMode && tile.showDetails;
    const showGraph = !compactMode && tile.showGraph;

    const threadsHtml =
      showDetails && snapshot.cpuCoreUsages.length > 0
        ? `<div class="threads-strip" title="Per-thread utilization">
            ${snapshot.cpuCoreUsages
              .map(
                (u) =>
                  `<div class="thread-col"><div class="thread-fill" style="--fill:${clamp01(
                    u / 100
                  ).toFixed(3)}"></div></div>`
              )
              .join("")}
          </div>`
        : "";

    const sparkHtml = showGraph
      ? `<div class="sparkline-box">${renderSparklineSvg(
          getHistory("cpu.usage"),
          100,
          false
        )}</div>`
      : "";

    const metaHtml = showDetails
      ? `<div class="meta-grid">
          ${metaPairs
            .map(
              ([k, v]) =>
                `<div class="meta-item"><span class="meta-key">${k}</span><span class="meta-val">${v}</span></div>`
            )
            .join("")}
        </div>`
      : "";

    el.innerHTML = `
      <div class="metric-head">
        <div class="metric-title-group">
          <span class="metric-label">${tile.title}</span>
          ${!compactMode ? `<span class="metric-sublabel">${snapshot.cpuName}</span>` : ""}
        </div>
        <span class="${valClass}">${pct.toFixed(1)}%</span>
      </div>
      <div class="bar-track">
        <div class="${barClass}" style="--fill:${clamp01(pct / 100).toFixed(3)}"></div>
      </div>
      ${metaHtml}
      ${threadsHtml}
      ${sparkHtml}
    `;
  },
});

// 2. Graphics widget
registerWidget({
  kind: "gpu",
  defaultTitle: "Graphics",
  update(el, { tile, snapshot, compactMode, getHistory }) {
    const pct = snapshot.gpuUsagePercent;
    const sev = severitySuffix(pct, snapshot.gpuTempC);
    const valClass = sev ? `metric-primary-val state-${sev}` : "metric-primary-val";
    const barClass = sev ? `bar-fill fill-${sev}` : "bar-fill fill-secondary";

    const vramUsedGib = snapshot.gpuVramUsedMb / 1024;
    const vramTotalGib = snapshot.gpuVramTotalMb / 1024;
    const vramText =
      vramTotalGib > 0
        ? `${vramUsedGib.toFixed(1)} / ${vramTotalGib.toFixed(1)} GiB`
        : `${Math.round(snapshot.gpuVramUsedMb)} MB`;

    const metaPairs: Array<[string, string]> = [["VRAM", vramText]];
    if (snapshot.gpuTempC !== null) {
      metaPairs.push(["Temp", `${snapshot.gpuTempC.toFixed(0)} °C`]);
    }
    if (snapshot.gpuClockMhz !== null) {
      metaPairs.push(["Core", `${Math.round(snapshot.gpuClockMhz)} MHz`]);
    }
    if (snapshot.gpuPowerW !== null) {
      metaPairs.push(["Power", `${snapshot.gpuPowerW.toFixed(0)} W`]);
    }
    if (snapshot.gpuFanRpm !== null) {
      metaPairs.push(["Fan", `${Math.round(snapshot.gpuFanRpm)} RPM`]);
    } else if (snapshot.gpuFanPercent !== null) {
      metaPairs.push(["Fan", `${Math.round(snapshot.gpuFanPercent)}%`]);
    }

    const showDetails = !compactMode && tile.showDetails;
    const showGraph = !compactMode && tile.showGraph;

    const metaHtml = showDetails
      ? `<div class="meta-grid">
          ${metaPairs
            .map(
              ([k, v]) =>
                `<div class="meta-item"><span class="meta-key">${k}</span><span class="meta-val">${v}</span></div>`
            )
            .join("")}
        </div>`
      : "";

    const sparkHtml = showGraph
      ? `<div class="sparkline-box">${renderSparklineSvg(
          getHistory("gpu.usage"),
          100,
          true
        )}</div>`
      : "";

    el.innerHTML = `
      <div class="metric-head">
        <div class="metric-title-group">
          <span class="metric-label">${tile.title}</span>
          ${!compactMode ? `<span class="metric-sublabel">${snapshot.gpuName}</span>` : ""}
        </div>
        <span class="${valClass}">${pct.toFixed(1)}%</span>
      </div>
      <div class="bar-track">
        <div class="${barClass}" style="--fill:${clamp01(pct / 100).toFixed(3)}"></div>
      </div>
      ${metaHtml}
      ${sparkHtml}
    `;
  },
});

// 3. Memory widget
registerWidget({
  kind: "memory",
  defaultTitle: "Memory",
  update(el, { tile, snapshot, compactMode }) {
    const pct = snapshot.ramUsagePercent;
    const sev = severitySuffix(pct, null);
    const valClass = sev ? `metric-primary-val state-${sev}` : "metric-primary-val";
    const barClass = sev ? `bar-fill fill-${sev}` : "bar-fill";

    const showDetails = !compactMode && tile.showDetails;
    const metaHtml = showDetails
      ? `<div class="meta-grid">
          <div class="meta-item">
            <span class="meta-key">Physical</span>
            <span class="meta-val">${snapshot.ramUsedGb.toFixed(1)} / ${snapshot.ramTotalGb.toFixed(1)} GiB</span>
          </div>
          <div class="meta-item">
            <span class="meta-key">Swap</span>
            <span class="meta-val">${snapshot.swapUsedGb.toFixed(1)} GiB</span>
          </div>
        </div>`
      : "";

    el.innerHTML = `
      <div class="metric-head">
        <div class="metric-title-group">
          <span class="metric-label">${tile.title}</span>
        </div>
        <span class="${valClass}">${pct.toFixed(1)}%</span>
      </div>
      <div class="bar-track">
        <div class="${barClass}" style="--fill:${clamp01(pct / 100).toFixed(3)}"></div>
      </div>
      ${metaHtml}
    `;
  },
});

// 4. Network and storage throughput widget
registerWidget({
  kind: "io",
  defaultTitle: "Network and storage",
  update(el, { tile, snapshot, compactMode }) {
    const downText = formatRateBps(snapshot.netDownBps);
    const upText = formatRateBps(snapshot.netUpBps);
    const readText = formatRateBps(snapshot.diskReadBps);
    const writeText = formatRateBps(snapshot.diskWriteBps);

    if (compactMode) {
      el.innerHTML = `
        <div class="metric-head">
          <span class="metric-label">${tile.title}</span>
          <span class="metric-primary-val">${downText}</span>
        </div>
      `;
      return;
    }

    el.innerHTML = `
      <div class="metric-head">
        <span class="metric-label">${tile.title}</span>
        <span class="meta-val">${downText}</span>
      </div>
      <div class="meta-grid">
        <div class="meta-item">
          <span class="meta-key">Net down</span>
          <span class="meta-val">${downText}</span>
        </div>
        <div class="meta-item">
          <span class="meta-key">Net up</span>
          <span class="meta-val">${upText}</span>
        </div>
        <div class="meta-item">
          <span class="meta-key">Disk read</span>
          <span class="meta-val">${readText}</span>
        </div>
        <div class="meta-item">
          <span class="meta-key">Disk write</span>
          <span class="meta-val">${writeText}</span>
        </div>
      </div>
    `;
  },
});

// 5. Most resource-hungry processes widget
function formatMemMb(mb: number): string {
  if (mb >= 1024) {
    return `${(mb / 1024).toFixed(2)} GiB`;
  }
  return `${Math.round(mb)} MB`;
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

registerWidget({
  kind: "processes",
  defaultTitle: "Top processes",
  update(el, { tile, snapshot, compactMode }) {
    const topCpu = snapshot.topCpuProcesses[0];
    const topMem = snapshot.topMemProcesses[0];

    if (!topCpu && !topMem) {
      el.innerHTML = `
        <div class="metric-head">
          <span class="metric-label">${tile.title}</span>
          <span class="meta-key">Sampling…</span>
        </div>
      `;
      return;
    }

    const cpuLabel = topCpu
      ? `${escapeHtml(topCpu.name)}${topCpu.count > 1 ? ` (${topCpu.count})` : ""}`
      : "None";
    const memLabel = topMem
      ? `${escapeHtml(topMem.name)}${topMem.count > 1 ? ` (${topMem.count})` : ""}`
      : "None";

    if (compactMode) {
      el.innerHTML = `
        <div class="metric-head">
          <span class="metric-label">${tile.title}</span>
          <span class="metric-primary-val">${topCpu ? `${topCpu.cpuPercent.toFixed(1)}%` : "0.0%"}</span>
        </div>
        <div class="proc-compact-list">
          <div class="proc-row">
            <span class="proc-tag">CPU</span>
            <span class="proc-name" title="${cpuLabel}">${cpuLabel}</span>
            <span class="meta-val">${topCpu ? `${topCpu.cpuPercent.toFixed(1)}%` : "0.0%"}</span>
          </div>
          <div class="proc-row">
            <span class="proc-tag tag-secondary">RAM</span>
            <span class="proc-name" title="${memLabel}">${memLabel}</span>
            <span class="meta-val">${topMem ? formatMemMb(topMem.memoryMb) : "0 MB"}</span>
          </div>
        </div>
      `;
      return;
    }

    const cpuRows = snapshot.topCpuProcesses
      .map((p) => {
        const label = `${escapeHtml(p.name)}${p.count > 1 ? ` (${p.count})` : ""}`;
        return `<div class="proc-row">
          <span class="proc-tag">CPU</span>
          <span class="proc-name" title="${label}">${label}</span>
          <span class="meta-val">${p.cpuPercent.toFixed(1)}% / ${formatMemMb(p.memoryMb)}</span>
        </div>`;
      })
      .join("");

    const memRow = topMem
      ? `<div class="proc-row">
          <span class="proc-tag tag-secondary">RAM</span>
          <span class="proc-name" title="${memLabel}">${memLabel}</span>
          <span class="meta-val">${formatMemMb(topMem.memoryMb)}</span>
        </div>`
      : "";

    el.innerHTML = `
      <div class="metric-head">
        <div class="metric-title-group">
          <span class="metric-label">${tile.title}</span>
          <span class="metric-sublabel">Most resource-hungry apps</span>
        </div>
        <span class="metric-primary-val">${topCpu ? `${topCpu.cpuPercent.toFixed(1)}%` : "0.0%"}</span>
      </div>
      <div class="proc-list">
        ${cpuRows}
        ${memRow}
      </div>
    `;
  },
});

// 6. Extensible custom sensor widget (binds to any native, Afterburner, or LHM sensor ID)
registerWidget({
  kind: "custom_sensor",
  defaultTitle: "Custom sensor",
  update(el, { tile, snapshot, compactMode, getHistory }) {
    const reading = snapshot.extraSensors.find((s) => s.id === tile.sensorId);
    if (!reading) {
      el.innerHTML = `
        <div class="metric-head">
          <span class="metric-label">${tile.title}</span>
          <span class="meta-key">Offline</span>
        </div>
      `;
      return;
    }

    const formatted =
      reading.unit === "%" || reading.unit === "°C"
        ? `${reading.value.toFixed(1)} ${reading.unit}`.replace(" %", "%")
        : `${reading.value.toFixed(reading.value >= 100 ? 0 : 1)} ${reading.unit}`.trim();

    const maxBound =
      reading.max !== null && reading.max > 0
        ? reading.max
        : reading.unit === "%"
          ? 100
          : reading.unit === "°C"
            ? 105
            : null;

    const barHtml =
      maxBound !== null
        ? `<div class="bar-track">
            <div class="bar-fill" style="--fill:${clamp01(reading.value / maxBound).toFixed(3)}"></div>
          </div>`
        : "";

    const history = getHistory(`sensor.${reading.id}`);
    const peak = Math.max(maxBound ?? 1, ...history, 1);
    const sparkHtml =
      !compactMode && tile.showGraph
        ? `<div class="sparkline-box">${renderSparklineSvg(history, peak, false)}</div>`
        : "";

    el.innerHTML = `
      <div class="metric-head">
        <div class="metric-title-group">
          <span class="metric-label">${tile.title}</span>
          ${!compactMode ? `<span class="metric-sublabel">${reading.source}</span>` : ""}
        </div>
        <span class="metric-primary-val">${formatted}</span>
      </div>
      ${barHtml}
      ${sparkHtml}
    `;
  },
});
