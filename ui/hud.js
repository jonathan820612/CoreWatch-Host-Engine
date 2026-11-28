"use strict";

(function initMicroHud() {
    const tauri = window.__TAURI__;
    if (!tauri?.core) return;
    const invoke = (cmd, args) => tauri.core.invoke(cmd, args);
    const byId = (id) => document.getElementById(id);

    const alphas = [0.88, 0.68, 0.45, 0.96];
    let alphaIdx = 0;
    let vertical = false;

    const fmtRate = (bps) => {
        if (bps == null || bps < 1024) return `${Math.round(bps || 0)} B/s`;
        if (bps < 1048576) return `${(bps / 1024).toFixed(0)} KB/s`;
        return `${(bps / 1048576).toFixed(1)} MB/s`;
    };

    byId("hud-opacity-btn")?.addEventListener("click", () => {
        alphaIdx = (alphaIdx + 1) % alphas.length;
        document.documentElement.style.setProperty("--hud-alpha", String(alphas[alphaIdx]));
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
            const snap = await invoke("snapshot", { after: 0 });
            const live = snap?.live;
            if (!live) return;
            const cpuEl = byId("hud-cpu");
            const cpuSub = byId("hud-cpu-sub");
            if (cpuEl) {
                cpuEl.textContent = `${Math.round(live.cpu_pct || 0)}%`;
                cpuEl.className = "hud-v" + (live.cpu_temp >= 85 ? " is-hot" : live.cpu_temp >= 72 ? " is-warn" : "");
            }
            if (cpuSub) {
                const t = live.cpu_temp != null ? `${Math.round(live.cpu_temp)}°C` : "";
                const ghz = live.cpu_ghz != null ? `${live.cpu_ghz.toFixed(1)}G` : "";
                cpuSub.textContent = [t, ghz].filter(Boolean).join(" · ") || "Live";
            }

            const gpuEl = byId("hud-gpu");
            const gpuSub = byId("hud-gpu-sub");
            if (gpuEl) {
                gpuEl.textContent = live.gpu_pct != null ? `${Math.round(live.gpu_pct)}%` : "—";
                gpuEl.className = "hud-v" + (live.gpu_temp >= 82 ? " is-hot" : live.gpu_temp >= 70 ? " is-warn" : "");
            }
            if (gpuSub) {
                const t = live.gpu_temp != null ? `${Math.round(live.gpu_temp)}°C` : "";
                const w = live.gpu_power != null ? `${Math.round(live.gpu_power)}W` : "";
                gpuSub.textContent = [t, w].filter(Boolean).join(" · ") || "NVML";
            }

            const ramEl = byId("hud-ram");
            const ramSub = byId("hud-ram-sub");
            if (ramEl) ramEl.textContent = `${Math.round(live.ram_pct || 0)}%`;
            if (ramSub && live.ram_used != null && live.ram_total != null) {
                ramSub.textContent = `${(live.ram_used / 1073741824).toFixed(1)}/${(live.ram_total / 1073741824).toFixed(0)}G`;
            }

            const netEl = byId("hud-net");
            const netSub = byId("hud-net-sub");
            if (netEl) netEl.textContent = `↓ ${fmtRate(live.net_rx_bps)}`;
            if (netSub) netSub.textContent = `↑ ${fmtRate(live.net_tx_bps)}`;
        } catch { /* ignore transient poll errors */ }
    }

    void tick();
    setInterval(() => { if (!document.hidden) void tick(); }, 1000);
})();
