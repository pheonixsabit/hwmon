import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  DisplayInfo,
  HardwareSnapshot,
  TileConfig,
  WidgetConfig,
} from "./types";
import { getWidgetDefinition } from "./widgets/registry";

const HISTORY_LIMIT = 60;

class HardwareWidgetApp {
  private root: HTMLElement;
  private config: WidgetConfig | null = null;
  private snapshot: HardwareSnapshot | null = null;
  private displays: DisplayInfo[] = [];
  private drawerOpen = false;
  private errorMessage: string | null = null;
  private histories = new Map<string, number[]>();

  private headerEl!: HTMLElement;
  private drawerContainerEl!: HTMLElement;
  private bodyEl!: HTMLElement;
  private footerEl!: HTMLElement;
  private tileElements = new Map<string, HTMLElement>();

  constructor(root: HTMLElement) {
    this.root = root;
    this.buildShell();
  }

  async init(): Promise<void> {
    try {
      const [cfg, displays, initialSnap] = await Promise.all([
        invoke<WidgetConfig>("get_config"),
        invoke<DisplayInfo[]>("get_displays"),
        invoke<HardwareSnapshot | null>("get_snapshot"),
      ]);

      this.config = cfg;
      this.displays = displays;
      this.applyThemeVariables();

      if (initialSnap) {
        this.recordHistory(initialSnap);
        this.snapshot = initialSnap;
      }

      this.renderHeader();
      this.renderDrawer();
      this.renderTiles();
      this.renderFooter();

      await listen<HardwareSnapshot>("hwmon://snapshot", (event) => {
        this.errorMessage = null;
        this.recordHistory(event.payload);
        this.snapshot = event.payload;
        this.renderHeaderBadges();
        this.renderTiles();
        this.renderFooter();
        if (this.drawerOpen) {
          this.populateSensorPicker();
        }
      });

      await listen<WidgetConfig>("hwmon://config-updated", (event) => {
        this.config = event.payload;
        this.applyThemeVariables();
        this.refreshDisplays();
        this.renderHeader();
        this.renderDrawer();
        this.renderTiles();
      });

      // Keep single-monitor / dual-monitor switcher synced if a display is plugged or unplugged
      window.setInterval(() => {
        void this.refreshDisplays();
      }, 4000);
    } catch (err) {
      this.errorMessage =
        err instanceof Error ? err.message : "Unable to connect to sensor backend";
      this.renderTiles();
    }
  }

  private buildShell(): void {
    this.root.innerHTML = "";

    this.headerEl = document.createElement("header");
    this.headerEl.className = "panel-header";

    this.drawerContainerEl = document.createElement("section");
    this.drawerContainerEl.hidden = true;

    this.bodyEl = document.createElement("main");
    this.bodyEl.className = "panel-body";

    this.footerEl = document.createElement("footer");
    this.footerEl.className = "panel-footer";

    this.root.append(
      this.headerEl,
      this.drawerContainerEl,
      this.bodyEl,
      this.footerEl
    );
  }

  private applyThemeVariables(): void {
    if (!this.config) return;
    const alpha = Math.min(1, Math.max(0.45, this.config.opacityPercent / 100));
    document.documentElement.style.setProperty("--panel-alpha", alpha.toFixed(2));
    document.documentElement.dataset.theme = this.config.theme || "amd";
    this.root.classList.toggle("is-compact", this.config.compactMode);
  }

  private async refreshDisplays(): Promise<void> {
    try {
      const next = await invoke<DisplayInfo[]>("get_displays");
      const changed =
        next.length !== this.displays.length ||
        next.some(
          (d, i) =>
            d.isCurrent !== this.displays[i]?.isCurrent ||
            d.width !== this.displays[i]?.width
        );
      if (changed) {
        // Rescue automatically if monitor count dropped while positioned on a second screen
        if (next.length < this.displays.length) {
          this.displays = await invoke<DisplayInfo[]>("rescue_offscreen_window");
        } else {
          this.displays = next;
        }
        this.renderHeader();
        if (this.drawerOpen) {
          this.renderDrawer();
        }
      }
    } catch {
      // Ignore transient query errors during display mode switches
    }
  }

  private recordHistory(snap: HardwareSnapshot): void {
    this.pushSample("cpu.usage", snap.cpuUsagePercent);
    this.pushSample("gpu.usage", snap.gpuUsagePercent);
    for (const s of snap.extraSensors) {
      this.pushSample(`sensor.${s.id}`, s.value);
    }
  }

  private pushSample(key: string, val: number): void {
    let arr = this.histories.get(key);
    if (!arr) {
      arr = [];
      this.histories.set(key, arr);
    }
    arr.push(val);
    if (arr.length > HISTORY_LIMIT) {
      arr.shift();
    }
  }

  private renderHeader(): void {
    const cfg = this.config;
    const locked = cfg?.lockedPosition ?? false;
    this.headerEl.classList.toggle("is-locked", locked);

    const displayButtons = this.displays
      .map(
        (d) =>
          `<button type="button" class="seg-btn ${
            d.isCurrent ? "is-active" : ""
          }" data-action="switch-display" data-index="${d.index}" title="Move panel to ${
            d.isPrimary ? `Display ${d.index + 1} (Primary, ${d.width}x${d.height})` : `Display ${d.index + 1} (${d.width}x${d.height})`
          }" aria-label="Move to Display ${d.index + 1}">D${d.index + 1}</button>`
      )
      .join("");

    this.headerEl.innerHTML = `
      <div class="brand-group" data-drag-handle="true">
        <span class="panel-title" data-drag-handle="true">Hardware monitor</span>
        <span id="fps-pill" class="fps-badge" hidden></span>
      </div>
      <div class="header-controls">
        <div class="display-switcher" role="group" aria-label="Active display selector">
          ${displayButtons}
        </div>
        <button type="button" class="icon-btn ${
          cfg?.compactMode ? "is-active" : ""
        }" data-action="toggle-compact" title="Toggle compact gaming view" aria-label="Toggle compact view">
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
            <path d="M2.5 5h11M2.5 8h11M2.5 11h7"/>
          </svg>
        </button>
        <button type="button" class="icon-btn ${
          cfg?.alwaysOnTop ? "is-active" : ""
        }" data-action="toggle-pin" title="Keep panel always on top" aria-label="Toggle always on top">
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
            <path d="M5 2.5h6l-1 4 2 2v1H4v-1l2-2-1-4zM8 9.5v4"/>
          </svg>
        </button>
        <button type="button" class="icon-btn ${
          this.drawerOpen ? "is-active" : ""
        }" data-action="toggle-drawer" title="Customize widgets and monitors" aria-label="Customize widgets">
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
            <path d="M2.5 4.5h11M2.5 11.5h11M5.5 2.5v4M10.5 9.5v4"/>
          </svg>
        </button>
        <button type="button" class="icon-btn" data-action="minimize-tray" title="Hide to system tray" aria-label="Hide to system tray">
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
            <path d="M3.5 11.5h9"/>
          </svg>
        </button>
      </div>
    `;

    this.renderHeaderBadges();

    this.headerEl.onmousedown = (ev) => {
      if (this.config?.lockedPosition) return;
      const target = ev.target as HTMLElement | null;
      if (!target) return;
      if (target.closest("button")) return;
      if (ev.button === 0) {
        void getCurrentWindow().startDragging();
      }
    };

    this.headerEl.onclick = (ev) => {
      const btn = (ev.target as HTMLElement | null)?.closest<HTMLButtonElement>(
        "button[data-action]"
      );
      if (!btn) return;
      const action = btn.dataset.action;
      if (action === "switch-display") {
        const idx = Number(btn.dataset.index ?? "0");
        void this.moveToDisplay(idx);
      } else if (action === "toggle-compact") {
        void this.updateConfig((c) => {
          c.compactMode = !c.compactMode;
        });
      } else if (action === "toggle-pin") {
        void this.updateConfig((c) => {
          c.alwaysOnTop = !c.alwaysOnTop;
        });
      } else if (action === "toggle-drawer") {
        this.drawerOpen = !this.drawerOpen;
        this.drawerContainerEl.hidden = !this.drawerOpen;
        this.renderHeader();
        this.renderDrawer();
      } else if (action === "minimize-tray") {
        void getCurrentWindow().hide();
      }
    };
  }

  private renderHeaderBadges(): void {
    const fpsPill = this.headerEl.querySelector<HTMLElement>("#fps-pill");
    if (!fpsPill) return;
    if (this.snapshot?.fps && this.snapshot.fps > 0) {
      fpsPill.hidden = false;
      fpsPill.textContent = `${Math.round(this.snapshot.fps)} FPS`;
    } else {
      fpsPill.hidden = true;
    }
  }

  private renderDrawer(): void {
    if (!this.drawerOpen || !this.config) {
      this.drawerContainerEl.hidden = true;
      return;
    }
    this.drawerContainerEl.hidden = false;
    this.drawerContainerEl.className = "drawer-panel";

    const cfg = this.config;
    const anchors: Array<[string, string]> = [
      ["top-right", "Top right"],
      ["top-left", "Top left"],
      ["bottom-right", "Bottom right"],
      ["bottom-left", "Bottom left"],
    ];

    this.drawerContainerEl.innerHTML = `
      <div class="drawer-group">
        <span class="drawer-heading">Display placement (${this.displays.length} connected)</span>
        <div class="drawer-row">
          <span>Snap corner</span>
          <select id="anchor-select" class="select-input" aria-label="Screen anchor corner">
            ${anchors
              .map(
                ([val, label]) =>
                  `<option value="${val}" ${
                    cfg.anchor === val ? "selected" : ""
                  }>${label}</option>`
              )
              .join("")}
          </select>
        </div>
        <div class="drawer-row">
          <span>Lock drag position</span>
          <button type="button" class="seg-btn ${
            cfg.lockedPosition ? "is-active" : ""
          }" data-drawer-action="toggle-lock">${
            cfg.lockedPosition ? "Locked" : "Unlocked"
          }</button>
        </div>
        <div class="drawer-row">
          <span>Click-through overlay (unlock in tray)</span>
          <button type="button" class="seg-btn" data-drawer-action="enable-overlay">Enable</button>
        </div>
      </div>

      <div class="drawer-group">
        <span class="drawer-heading">Active widgets</span>
        <div class="tile-toggle-list">
          ${cfg.tiles
            .map(
              (t, idx) => `
              <div class="tile-toggle-row">
                <span>${t.title}</span>
                <div class="tile-row-actions">
                  <button type="button" class="seg-btn" data-drawer-action="move-up" data-idx="${idx}" ${
                    idx === 0 ? "disabled" : ""
                  } title="Move up" aria-label="Move ${t.title} up">Up</button>
                  <button type="button" class="seg-btn" data-drawer-action="move-down" data-idx="${idx}" ${
                    idx === cfg.tiles.length - 1 ? "disabled" : ""
                  } title="Move down" aria-label="Move ${t.title} down">Dn</button>
                  <button type="button" class="seg-btn ${
                    t.enabled ? "is-active" : ""
                  }" data-drawer-action="toggle-tile" data-idx="${idx}">${
                    t.enabled ? "On" : "Off"
                  }</button>
                  ${
                    t.kind === "custom_sensor"
                      ? `<button type="button" class="seg-btn" data-drawer-action="remove-tile" data-idx="${idx}" aria-label="Remove ${t.title}">Del</button>`
                      : ""
                  }
                </div>
              </div>`
            )
            .join("")}
        </div>
      </div>

      <div class="drawer-group">
        <span class="drawer-heading">Add extra sensor tile</span>
        <div class="add-sensor-row">
          <select id="extra-sensor-select" class="select-input" aria-label="Available extra sensors"></select>
          <button type="button" class="action-btn" data-drawer-action="add-sensor">Add</button>
        </div>
      </div>

      <div class="drawer-group">
        <div class="drawer-row">
          <span>Theme</span>
          <select id="theme-select" class="select-input" aria-label="Color theme">
            <option value="amd" ${cfg.theme === "amd" ? "selected" : ""}>AMD Radeon</option>
            <option value="graphite" ${cfg.theme === "graphite" ? "selected" : ""}>Graphite</option>
          </select>
        </div>
        <div class="drawer-row">
          <span>Update rate</span>
          <select id="poll-select" class="select-input" aria-label="Sensor update interval">
            <option value="500" ${cfg.pollIntervalMs === 500 ? "selected" : ""}>0.5 s (Fast)</option>
            <option value="1000" ${cfg.pollIntervalMs === 1000 ? "selected" : ""}>1.0 s (Balanced)</option>
            <option value="2000" ${cfg.pollIntervalMs === 2000 ? "selected" : ""}>2.0 s (Low load)</option>
          </select>
        </div>
        <div class="drawer-row">
          <span>Surface opacity (${cfg.opacityPercent}%)</span>
          <input id="opacity-range" class="range-input" type="range" min="55" max="100" step="3" value="${cfg.opacityPercent}" aria-label="Panel opacity" />
        </div>
      </div>
    `;

    this.populateSensorPicker();

    const anchorSelect =
      this.drawerContainerEl.querySelector<HTMLSelectElement>("#anchor-select");
    if (anchorSelect) {
      anchorSelect.onchange = () => {
        const currentIdx =
          this.displays.find((d) => d.isCurrent)?.index ??
          this.config?.preferredMonitorIndex ??
          0;
        void this.moveToDisplay(currentIdx, anchorSelect.value);
      };
    }

    const themeSelect =
      this.drawerContainerEl.querySelector<HTMLSelectElement>("#theme-select");
    if (themeSelect) {
      themeSelect.onchange = () => {
        const chosen = themeSelect.value;
        void this.updateConfig((c) => {
          c.theme = chosen;
        });
      };
    }

    const pollSelect =
      this.drawerContainerEl.querySelector<HTMLSelectElement>("#poll-select");
    if (pollSelect) {
      pollSelect.onchange = () => {
        const ms = Number(pollSelect.value);
        void this.updateConfig((c) => {
          c.pollIntervalMs = ms;
        });
      };
    }

    const opacityRange =
      this.drawerContainerEl.querySelector<HTMLInputElement>("#opacity-range");
    if (opacityRange) {
      opacityRange.onchange = () => {
        const val = Number(opacityRange.value);
        void this.updateConfig((c) => {
          c.opacityPercent = val;
        });
      };
    }

    this.drawerContainerEl.onclick = (ev) => {
      const btn = (ev.target as HTMLElement | null)?.closest<HTMLButtonElement>(
        "button[data-drawer-action]"
      );
      if (!btn || !this.config) return;
      const act = btn.dataset.drawerAction;
      const idx = Number(btn.dataset.idx ?? "-1");

      if (act === "toggle-lock") {
        void this.updateConfig((c) => {
          c.lockedPosition = !c.lockedPosition;
        });
      } else if (act === "enable-overlay") {
        this.drawerOpen = false;
        void invoke<WidgetConfig>("set_click_through", { enabled: true });
      } else if (act === "toggle-tile" && idx >= 0) {
        void this.updateConfig((c) => {
          if (c.tiles[idx]) c.tiles[idx].enabled = !c.tiles[idx].enabled;
        });
      } else if (act === "move-up" && idx > 0) {
        void this.updateConfig((c) => {
          const tmp = c.tiles[idx - 1];
          c.tiles[idx - 1] = c.tiles[idx];
          c.tiles[idx] = tmp;
        });
      } else if (act === "move-down" && idx >= 0 && idx < this.config.tiles.length - 1) {
        void this.updateConfig((c) => {
          const tmp = c.tiles[idx + 1];
          c.tiles[idx + 1] = c.tiles[idx];
          c.tiles[idx] = tmp;
        });
      } else if (act === "remove-tile" && idx >= 0) {
        void this.updateConfig((c) => {
          c.tiles.splice(idx, 1);
        });
      } else if (act === "add-sensor") {
        const sel = this.drawerContainerEl.querySelector<HTMLSelectElement>(
          "#extra-sensor-select"
        );
        const sensorId = sel?.value;
        const sensor = this.snapshot?.extraSensors.find((s) => s.id === sensorId);
        if (sensor) {
          const newTile: TileConfig = {
            id: `custom_${Date.now()}`,
            kind: "custom_sensor",
            title: sensor.label,
            enabled: true,
            showGraph: true,
            showDetails: true,
            sensorId: sensor.id,
          };
          void this.updateConfig((c) => {
            c.tiles.push(newTile);
          });
        }
      }
    };
  }

  private populateSensorPicker(): void {
    const sel = this.drawerContainerEl.querySelector<HTMLSelectElement>(
      "#extra-sensor-select"
    );
    if (!sel) return;
    const sensors = this.snapshot?.extraSensors ?? [];
    const prevVal = sel.value;

    if (sensors.length === 0) {
      sel.innerHTML = `<option value="">Waiting for sensor list…</option>`;
      return;
    }

    sel.innerHTML = sensors
      .map(
        (s) =>
          `<option value="${s.id}">${s.label} (${s.value.toFixed(1)} ${s.unit})</option>`
      )
      .join("");

    if (prevVal && sensors.some((s) => s.id === prevVal)) {
      sel.value = prevVal;
    }
  }

  private renderTiles(): void {
    if (this.errorMessage) {
      this.tileElements.clear();
      this.bodyEl.innerHTML = `
        <div class="state-box is-error">
          <span>Sensor stream unavailable: ${this.errorMessage}</span>
          <button type="button" class="action-btn" id="retry-btn">Retry connection</button>
        </div>
      `;
      const retry = this.bodyEl.querySelector<HTMLButtonElement>("#retry-btn");
      if (retry) {
        retry.onclick = () => void this.init();
      }
      return;
    }

    if (!this.snapshot || !this.config) {
      this.tileElements.clear();
      this.bodyEl.innerHTML = `<div class="state-box">Sampling system sensors…</div>`;
      return;
    }

    const enabledTiles = this.config.tiles.filter((t) => t.enabled);
    if (enabledTiles.length === 0) {
      this.tileElements.clear();
      this.bodyEl.innerHTML = `
        <div class="state-box">
          <span>All metric tiles are currently hidden.</span>
          <button type="button" class="action-btn" id="restore-tiles-btn">Enable default widgets</button>
        </div>
      `;
      const restore =
        this.bodyEl.querySelector<HTMLButtonElement>("#restore-tiles-btn");
      if (restore) {
        restore.onclick = () => {
          void this.updateConfig((c) => {
            c.tiles.forEach((t) => {
              t.enabled = true;
            });
          });
        };
      }
      return;
    }

    // Clear non-tile state message if present
    if (this.bodyEl.querySelector(".state-box")) {
      this.bodyEl.innerHTML = "";
      this.tileElements.clear();
    }

    const activeIds = new Set(enabledTiles.map((t) => t.id));
    for (const [id, elem] of this.tileElements.entries()) {
      if (!activeIds.has(id)) {
        elem.remove();
        this.tileElements.delete(id);
      }
    }

    enabledTiles.forEach((tile) => {
      const def = getWidgetDefinition(tile.kind);
      if (!def) return;

      let section = this.tileElements.get(tile.id);
      if (!section) {
        section = document.createElement("section");
        section.className = "metric-section";
        section.dataset.tileId = tile.id;
        this.tileElements.set(tile.id, section);
      }
      this.bodyEl.appendChild(section);

      def.update(section, {
        tile,
        snapshot: this.snapshot!,
        compactMode: this.config!.compactMode,
        getHistory: (key) => this.histories.get(key) ?? [],
      });
    });
  }

  private renderFooter(): void {
    if (!this.snapshot) {
      this.footerEl.textContent = "Connecting to sensors…";
      return;
    }
    const sources = this.snapshot.activeSources.join(" + ");
    const displayCount = this.displays.length;
    const currentDisplay =
      this.displays.find((d) => d.isCurrent)?.index ?? 0;

    this.footerEl.innerHTML = `
      <span class="sources-text" title="${sources}">${sources}</span>
      <span>Display ${currentDisplay + 1}/${Math.max(1, displayCount)}</span>
    `;
  }

  private async moveToDisplay(index: number, anchor?: string): Promise<void> {
    try {
      this.displays = await invoke<DisplayInfo[]>("move_to_display", {
        monitorIndex: index,
        anchor: anchor ?? null,
      });
      this.config = await invoke<WidgetConfig>("get_config");
      this.renderHeader();
      if (this.drawerOpen) {
        this.renderDrawer();
      }
      this.renderFooter();
    } catch (err) {
      console.error("Failed to switch display:", err);
    }
  }

  private async updateConfig(mutator: (cfg: WidgetConfig) => void): Promise<void> {
    if (!this.config) return;
    const next: WidgetConfig = structuredClone(this.config);
    mutator(next);
    this.config = await invoke<WidgetConfig>("save_config", {
      newConfig: next,
    });
    this.applyThemeVariables();
    this.renderHeader();
    this.renderDrawer();
    this.renderTiles();
  }
}

const appRoot = document.getElementById("app");
if (appRoot) {
  const widget = new HardwareWidgetApp(appRoot);
  void widget.init();
}
