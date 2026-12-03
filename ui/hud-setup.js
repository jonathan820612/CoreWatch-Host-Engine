"use strict";

function createHudSetup(invoke, onStatusChanged) {
    const dialog = byId("hudSetupDialog");
    if (!dialog) return { open: async () => {} };

    const METRIC_CATALOG = [
        { id: "fps", label: "🎯 FPS Counter", hudOnly: true, desc: "Live FPS, frame time (ms) & 1% Low (DXGI ETW / DWM)", sampleK: "FPS", sampleV: "144", sampleS: "6.9ms · 1% 121", compact: "FPS 144", isFps: true },
        { id: "cpu", label: "🧠 CPU", desc: "Processor load %, temperature & live GHz", sampleK: "CPU", sampleV: "26%", sampleS: "58°C · 4.85G", compact: "CPU 26% 58°C" },
        { id: "gpu", label: "🎮 GPU", desc: "Graphics utilization %, temperature & wattage", sampleK: "GPU", sampleV: "74%", sampleS: "65°C · 215W", compact: "GPU 74% 65°C" },
        { id: "vram", label: "💾 GPU VRAM", desc: "Dedicated video memory used / total GB", sampleK: "VRAM", sampleV: "54%", sampleS: "6.5/12G", compact: "VRAM 6.5G" },
        { id: "ram", label: "🧬 RAM", desc: "System memory usage % & used/total GB", sampleK: "RAM", sampleV: "44%", sampleS: "14.1/32G", compact: "RAM 44%" },
        { id: "net", label: "🌐 Network", desc: "Live download & upload transfer rates", sampleK: "NET", sampleV: "↓ 4.2 MB/s", sampleS: "↑ 320 KB/s", compact: "↓4.2 MB/s" },
        { id: "uptime", label: "⏱️ Uptime", desc: "Current Windows session uptime", sampleK: "UPTIME", sampleV: "4h 18m", sampleS: "Session", compact: "UP 4h 18m" },
        { id: "clock", label: "🕒 Clock", desc: "Local wall clock time & date", sampleK: "CLOCK", sampleV: "8:15 PM", sampleS: "12/02/2026", compact: "8:15 PM" },
        { id: "top_proc", label: "🔥 Top App", desc: "Highest active CPU/RAM process", sampleK: "TOP APP", sampleV: "GameClient", sampleS: "42% · 4120M", compact: "GameClient 42%" }
    ];
    const METRIC_MAP = new Map(METRIC_CATALOG.map((m) => [m.id, m]));

    const PRESETS = [
        {
            name: "🎮 Gaming FPS Bar",
            apply: { metrics: ["fps", "cpu", "gpu", "vram", "ram"], layout: "compact", showHeader: false, refreshMs: 500, position: "top-left" }
        },
        {
            name: "🖥️ Standard Cockpit",
            apply: { metrics: ["fps", "cpu", "gpu", "ram", "net"], layout: "horizontal", showHeader: true, refreshMs: 500, position: "top-left" }
        },
        {
            name: "⚡ Minimal FPS",
            apply: { metrics: ["fps", "gpu"], layout: "compact", showHeader: false, refreshMs: 500, position: "top-right" }
        },
        {
            name: "📊 Full Sensor Stack",
            apply: { metrics: ["fps", "cpu", "gpu", "vram", "ram", "net", "top_proc", "clock"], layout: "vertical", showHeader: true, refreshMs: 1000, position: "top-right" }
        }
    ];

    const previewBox = byId("hudSetupPreview");
    const metricListEl = byId("hudSetupMetrics");
    const presetsEl = byId("hudSetupPresets");
    const opacityInput = byId("hudSetupOpacity");
    const opacityVal = byId("hudSetupOpacityVal");
    const showHeaderInput = byId("hudSetupShowHeader");
    const clickThroughInput = byId("hudSetupClickThrough");
    const syncAccentInput = byId("hudSetupSyncAccent");
    const accentInput = byId("hudSetupAccent");
    const fpsNoteEl = byId("hudSetupFpsNote");
    const toggleBtn = byId("hudSetupToggleBtn");
    const unlockBtn = byId("hudSetupUnlockBtn");
    const resetBtn = byId("hudSetupResetBtn");
    const closeBtn = byId("hudSetupCloseBtn");
    const doneBtn = byId("hudSetupDoneBtn");

    let state = {
        open: false,
        clickThrough: false,
        elevated: false,
        config: {
            metrics: ["fps", "cpu", "gpu", "ram", "net"],
            layout: "horizontal",
            opacity: 92,
            scale: "normal",
            position: "top-left",
            customX: null,
            customY: null,
            showHeader: true,
            syncThemeAccent: true,
            accentHex: "#388bc6",
            refreshMs: 500
        }
    };

    function currentAccent() {
        if (state.config.syncThemeAccent) {
            const cssAccent = getComputedStyle(document.documentElement).getPropertyValue("--cw-accent-light").trim();
            if (/^#[0-9a-f]{6}$/i.test(cssAccent)) return cssAccent;
        }
        return state.config.accentHex || "#388bc6";
    }

    function renderPreview() {
        if (!previewBox) return;
        const cfg = state.config;
        const accent = currentAccent();
        const scaleMult = cfg.scale === "small" ? 0.88 : cfg.scale === "large" ? 1.12 : 1;
        previewBox.style.opacity = String((cfg.opacity || 92) / 100);
        previewBox.style.borderColor = accent;
        previewBox.style.transform = `scale(${scaleMult})`;
        previewBox.replaceChildren();

        if (cfg.showHeader) {
            const hdr = element("div", "hud-preview-hdr");
            const brand = element("span", "", state.clickThrough ? "COREWATCH HUD [LOCKED]" : "COREWATCH HUD");
            brand.style.color = accent;
            const btns = element("span", "hud-preview-hdr-btns");
            for (const g of ["⚙", "◐", "⊞", "L", "×"]) btns.append(element("span", "", g));
            hdr.append(brand, btns);
            previewBox.append(hdr);
        }

        const grid = element("div", "hud-preview-grid");
        const count = Math.max(1, cfg.metrics.length);
        const cols = cfg.layout === "compact" ? Math.min(count, 6)
            : cfg.layout === "vertical" ? (count <= 3 ? 1 : 2)
            : Math.min(count, 5);
        grid.style.gridTemplateColumns = `repeat(${cols}, minmax(0, 1fr))`;

        for (const id of cfg.metrics) {
            const meta = METRIC_MAP.get(id);
            if (!meta) continue;
            if (cfg.layout === "compact") {
                const chip = element("div", "hud-preview-tile is-compact", meta.compact);
                if (meta.isFps) chip.style.color = "#68d391";
                grid.append(chip);
            } else {
                const tile = element("div", "hud-preview-tile");
                const v = element("div", "hud-preview-v" + (meta.isFps ? " is-fps" : ""), meta.sampleV);
                tile.append(
                    element("div", "hud-preview-k", meta.sampleK),
                    v,
                    element("div", "hud-preview-s", meta.sampleS)
                );
                grid.append(tile);
            }
        }
        previewBox.append(grid);
    }

    function renderMetrics() {
        if (!metricListEl) return;
        const active = state.config.metrics;
        const ordered = [
            ...active.map((id) => METRIC_MAP.get(id)).filter(Boolean),
            ...METRIC_CATALOG.filter((m) => !active.includes(m.id))
        ];
        metricListEl.replaceChildren();
        for (const meta of ordered) {
            const idx = active.indexOf(meta.id);
            const enabled = idx !== -1;
            const row = element("div", "hud-metric-row" + (enabled ? " is-enabled" : ""));

            const label = document.createElement("label");
            label.className = "hud-metric-main";
            const cb = document.createElement("input");
            cb.type = "checkbox";
            cb.checked = enabled;
            cb.addEventListener("change", () => {
                let next = [...state.config.metrics];
                if (cb.checked) {
                    if (!next.includes(meta.id)) next.push(meta.id);
                } else {
                    if (next.length <= 1) {
                        cb.checked = true;
                        window.showToast?.("Keep at least one metric enabled on the HUD.", "warn", 2200);
                        return;
                    }
                    next = next.filter((id) => id !== meta.id);
                }
                void pushConfig({ metrics: next });
            });

            const textWrap = element("div", "hud-metric-text");
            const title = element("span", "hud-metric-title", meta.label);
            if (meta.hudOnly) title.append(element("span", "hud-only-badge", "HUD-ONLY"));
            textWrap.append(title, element("span", "hud-metric-desc", meta.desc));
            label.append(cb, textWrap);
            row.append(label);

            if (enabled) {
                const btns = element("div", "hud-order-btns");
                const upBtn = element("button", "console-clear-btn", "▲");
                upBtn.type = "button";
                upBtn.title = "Move earlier";
                upBtn.disabled = idx === 0;
                upBtn.addEventListener("click", () => {
                    const next = [...state.config.metrics];
                    [next[idx - 1], next[idx]] = [next[idx], next[idx - 1]];
                    void pushConfig({ metrics: next });
                });
                const dnBtn = element("button", "console-clear-btn", "▼");
                dnBtn.type = "button";
                dnBtn.title = "Move later";
                dnBtn.disabled = idx === active.length - 1;
                dnBtn.addEventListener("click", () => {
                    const next = [...state.config.metrics];
                    [next[idx], next[idx + 1]] = [next[idx + 1], next[idx]];
                    void pushConfig({ metrics: next });
                });
                btns.append(upBtn, dnBtn);
                row.append(btns);
            }
            metricListEl.append(row);
        }
    }

    function renderControls() {
        const cfg = state.config;
        for (const btn of dialog.querySelectorAll("[data-hud-layout]")) {
            btn.classList.toggle("active", btn.dataset.hudLayout === cfg.layout);
        }
        for (const btn of dialog.querySelectorAll("[data-hud-scale]")) {
            btn.classList.toggle("active", btn.dataset.hudScale === cfg.scale);
        }
        for (const btn of dialog.querySelectorAll("[data-hud-pos]")) {
            btn.classList.toggle("active", btn.dataset.hudPos === cfg.position);
        }
        for (const btn of dialog.querySelectorAll("[data-hud-refresh]")) {
            btn.classList.toggle("active", Number(btn.dataset.hudRefresh) === Number(cfg.refreshMs));
        }
        if (opacityInput) opacityInput.value = String(cfg.opacity);
        if (opacityVal) opacityVal.textContent = `${cfg.opacity}%`;
        if (showHeaderInput) showHeaderInput.checked = Boolean(cfg.showHeader);
        if (clickThroughInput) clickThroughInput.checked = Boolean(state.clickThrough);
        if (syncAccentInput) syncAccentInput.checked = Boolean(cfg.syncThemeAccent);
        if (accentInput) {
            accentInput.value = cfg.accentHex || "#388bc6";
            accentInput.disabled = Boolean(cfg.syncThemeAccent);
        }
        if (fpsNoteEl) {
            const fpsOn = cfg.metrics.includes("fps");
            fpsNoteEl.hidden = !fpsOn;
            fpsNoteEl.textContent = state.elevated
                ? "🎯 FPS Counter Active (Administrator): Uses Windows ETW DXGI Present events for real DirectX/Vulkan game FPS, frame time (ms) & 1% Lows — zero DLL injection and anti-cheat safe. Automatically stops when HUD is closed."
                : "🎯 FPS Counter Active (Standard User): Uses Windows DWM compositor FPS (zero privileges, anti-cheat safe). Launch as Administrator for per-game DirectX/Vulkan DXGI Present FPS + 1% Lows. Automatically stops when HUD is closed.";
        }
        if (toggleBtn) {
            toggleBtn.textContent = state.open ? "⏹ Hide Micro-HUD" : "🖥️ Show Micro-HUD";
            toggleBtn.classList.toggle("btn-accent-action", !state.open);
        }
        if (unlockBtn) unlockBtn.hidden = !state.clickThrough;
        renderMetrics();
        renderPreview();
    }

    async function pushConfig(patch) {
        const nextConfig = { ...state.config, ...patch };
        state.config = nextConfig;
        renderControls();
        try {
            const st = await invoke("hud_action", { action: { kind: "update_config", config: nextConfig } });
            state = st;
            renderControls();
            onStatusChanged?.(st);
        } catch (err) {
            window.showToast?.(String(err), "crit");
        }
    }

    if (presetsEl) {
        presetsEl.replaceChildren();
        for (const p of PRESETS) {
            const b = element("button", "console-clear-btn", p.name);
            b.type = "button";
            b.addEventListener("click", () => {
                void pushConfig({ ...p.apply, customX: null, customY: null });
                window.showToast?.(`HUD preset applied: ${p.name}`, "ok", 2000);
            });
            presetsEl.append(b);
        }
    }

    for (const btn of dialog.querySelectorAll("[data-hud-layout]")) {
        btn.addEventListener("click", () => void pushConfig({ layout: btn.dataset.hudLayout }));
    }
    for (const btn of dialog.querySelectorAll("[data-hud-scale]")) {
        btn.addEventListener("click", () => void pushConfig({ scale: btn.dataset.hudScale }));
    }
    for (const btn of dialog.querySelectorAll("[data-hud-pos]")) {
        btn.addEventListener("click", () => {
            const pos = btn.dataset.hudPos;
            void pushConfig({ position: pos, customX: pos === "custom" ? state.config.customX : null, customY: pos === "custom" ? state.config.customY : null });
        });
    }
    for (const btn of dialog.querySelectorAll("[data-hud-refresh]")) {
        btn.addEventListener("click", () => void pushConfig({ refreshMs: Number(btn.dataset.hudRefresh) }));
    }
    opacityInput?.addEventListener("input", () => {
        const pct = Number(opacityInput.value);
        if (opacityVal) opacityVal.textContent = `${pct}%`;
        void pushConfig({ opacity: pct });
    });
    showHeaderInput?.addEventListener("change", () => void pushConfig({ showHeader: showHeaderInput.checked }));
    syncAccentInput?.addEventListener("change", () => void pushConfig({ syncThemeAccent: syncAccentInput.checked }));
    accentInput?.addEventListener("input", () => void pushConfig({ syncThemeAccent: false, accentHex: accentInput.value }));
    clickThroughInput?.addEventListener("change", async () => {
        try {
            const st = await invoke("hud_action", { action: { kind: "set_click_through", enabled: clickThroughInput.checked } });
            state = st;
            renderControls();
            onStatusChanged?.(st);
        } catch (err) {
            window.showToast?.(String(err), "crit");
        }
    });
    toggleBtn?.addEventListener("click", async () => {
        try {
            const st = await invoke("hud_action", { action: { kind: "toggle" } });
            state = st;
            renderControls();
            onStatusChanged?.(st);
            window.showToast?.(st.open ? "Micro-HUD overlay opened" : "Micro-HUD overlay closed", "info", 1800);
        } catch (err) {
            window.showToast?.(String(err), "crit");
        }
    });
    unlockBtn?.addEventListener("click", async () => {
        try {
            const st = await invoke("hud_action", { action: { kind: "set_click_through", enabled: false } });
            state = st;
            renderControls();
            onStatusChanged?.(st);
            window.showToast?.("Micro-HUD click-through unlocked", "info", 1800);
        } catch (err) {
            window.showToast?.(String(err), "crit");
        }
    });
    resetBtn?.addEventListener("click", () => {
        void pushConfig({
            metrics: ["fps", "cpu", "gpu", "ram", "net"],
            layout: "horizontal",
            opacity: 92,
            scale: "normal",
            position: "top-left",
            customX: null,
            customY: null,
            showHeader: true,
            syncThemeAccent: true,
            accentHex: "#388bc6",
            refreshMs: 500
        });
        window.showToast?.("Micro-HUD reset to defaults", "ok", 2000);
    });
    closeBtn?.addEventListener("click", () => dialog.close());
    doneBtn?.addEventListener("click", () => dialog.close());
    dialog.addEventListener("click", (ev) => {
        if (ev.target === dialog) dialog.close();
    });

    return {
        async open() {
            try {
                const st = await invoke("hud_action", { action: { kind: "status" } });
                if (st) state = st;
            } catch { /* fallback to local defaults */ }
            renderControls();
            if (!dialog.open) dialog.showModal();
        },
        sync(st) {
            if (!st) return;
            state = st;
            if (dialog.open) renderControls();
        }
    };
}
