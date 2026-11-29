"use strict";

(function initMicroHud() {
    const tauri = window.__TAURI__;
    if (!tauri?.core) return;
    const invoke = (cmd, args) => tauri.core.invoke(cmd, args);
    const byId = (id) => document.getElementById(id);

    const opacities = [92, 76, 58, 100];
    let opacityIdx = 0;
    let vertical = false;
    let lastDetailsRev = 0;
    let lastSensors = null;

    const fmtRate = (bps) => {
        if (bps == null || !Number.isFinite(bps) || bps < 1024) return `${Math.round(bps || 0)} B/s`;
        if (bps < 1048576) return `${(bps / 1024).toFixed(0)} KB/s`;
        return `${(bps / 1048576).toFixed(1)} MB/s`;
    };

    byId("hud-opacity-btn")?.addEventListener("click", () => {
        opacityIdx = (opacityIdx + 1) % opacities.length;
        const pct = opacities[opacityIdx];
        void invoke("hud_action", { action: { kind: "set_opacity", percent: pct } }).catch(() => {});
    });
    byId("hud-layout-btn")?.addEventListener("click", () => {
        vertical = !vertical;
        byId("hud-shell")?.classList.toggle("is-vertical", vertical);
        void invoke("hud_action", { action: { kind: "set_layout", vertical } }).catch(() => {});
    });
    byId("hud-lock-btn")?.addEventListener("click", () => {
        void invoke("hud_action", { action: { kind: "set_click_through", enabled: true } }).catch(() => {});
    });
    byId("hud-close-btn")?.addEventListener("click", () => {
        void invoke("hud_action", { action: { kind: "close" } }).catch(() => {});
    });

    async function tick() {
        try {
            const snap = await invoke("snapshot", { after: lastDetailsRev });
            if (snap?.details) {
                lastDetailsRev = snap.revision || lastDetailsRev;
                if (snap.details.sensors) lastSensors = snap.details.sensors;
            }
            const live = snap?.live;
            const sensors = snap?.details?.sensors || lastSensors;
            if (!live) return;

            const cpuEl = byId("hud-cpu");
            const cpuSub = byId("hud-cpu-sub");
            const cpuTemp = sensors?.cpuTemp ?? sensors?.cpu_temp ?? null;
            if (cpuEl) {
                cpuEl.textContent = live.cpu_percent != null ? `${Math.round(live.cpu_percent)}%` : "—";
                cpuEl.className = "hud-v" + (cpuTemp >= 85 ? " is-hot" : cpuTemp >= 72 ? " is-warn" : "");
            }
            if (cpuSub) {
                const t = cpuTemp != null ? `${Math.round(cpuTemp)}°C` : "";
                const ghz = live.cpu_mhz != null ? `${(live.cpu_mhz / 1000).toFixed(2)}G` : "";
                cpuSub.textContent = [t, ghz].filter(Boolean).join(" · ") || "Live";
            }

            const gpuEl = byId("hud-gpu");
            const gpuSub = byId("hud-gpu-sub");
            const gpuLoad = sensors?.gpuLoad ?? sensors?.gpu_load ?? null;
            const gpuTemp = sensors?.gpuTemp ?? sensors?.gpu_temp ?? null;
            const gpuPower = sensors?.gpuPower ?? sensors?.gpu_power ?? null;
            if (gpuEl) {
                gpuEl.textContent = gpuLoad != null
                    ? `${Math.round(gpuLoad)}%`
                    : (gpuTemp != null ? `${Math.round(gpuTemp)}°C` : "—");
                gpuEl.className = "hud-v" + (gpuTemp >= 82 ? " is-hot" : gpuTemp >= 70 ? " is-warn" : "");
            }
            if (gpuSub) {
                const t = gpuTemp != null ? `${Math.round(gpuTemp)}°C` : "";
                const w = gpuPower != null ? `${Math.round(gpuPower)}W` : "";
                gpuSub.textContent = [t, w].filter(Boolean).join(" · ") || "GPU";
            }

            const ramEl = byId("hud-ram");
            const ramSub = byId("hud-ram-sub");
            if (live.ram && live.ram.total > 0) {
                const pct = Math.round((live.ram.used / live.ram.total) * 100);
                if (ramEl) ramEl.textContent = `${pct}%`;
                if (ramSub) {
                    ramSub.textContent = `${(live.ram.used / 1073741824).toFixed(1)}/${(live.ram.total / 1073741824).toFixed(0)}G`;
                }
            }

            const netEl = byId("hud-net");
            const netSub = byId("hud-net-sub");
            const rx = live.traffic?.rx ?? 0;
            const tx = live.traffic?.tx ?? 0;
            if (netEl) netEl.textContent = `↓ ${fmtRate(rx)}`;
            if (netSub) netSub.textContent = `↑ ${fmtRate(tx)}`;
        } catch { /* ignore transient poll errors */ }
    }

    void tick();
    setInterval(() => { if (!document.hidden) void tick(); }, 1000);
})();
