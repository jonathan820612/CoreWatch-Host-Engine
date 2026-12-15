"use strict";

function createWriteWatch(invoke) {
    const drivesEl = byId("ww-drives-strip");
    const kpiRateEl = byId("ww-kpi-rate");
    const kpiSessionEl = byId("ww-kpi-session");
    const kpiDailyEl = byId("ww-kpi-daily");
    const kpiFlaggedEl = byId("ww-kpi-flagged");
    const kpiFlaggedCard = kpiFlaggedEl?.closest(".ww-kpi-card");
    const sparkSvg = byId("ww-spark-svg");
    const sparkPeakEl = byId("ww-spark-peak");
    const procRowsEl = byId("ww-proc-rows");
    const hotRowsEl = byId("ww-hot-rows");
    const statusEl = byId("ww-status");
    const searchEl = byId("ww-search");
    const liveBtn = byId("ww-live-btn");
    const liveLabel = byId("ww-live-label");
    const resetBtn = byId("ww-reset-btn");
    const reportBtn = byId("ww-report-btn");
    const watchScopeEl = byId("ww-watch-scope");
    const watchPathEl = byId("ww-watch-path");
    const watchToggleBtn = byId("ww-watch-toggle");
    const watchMetaEl = byId("ww-watcher-meta");
    const targetSelectEl = byId("ww-target-select");
    const clearWatchBtn = byId("ww-clear-watch-btn");
    const watchCardEl = byId("ww-watch-card");
    const watchTitleEl = byId("ww-watch-title");
    const watchVerdictEl = byId("ww-watch-verdict");
    const watchPathLabelEl = byId("ww-watch-path-label");
    const watchKpisEl = byId("ww-watch-kpis");
    const watchSparkWriteEl = byId("ww-watch-spark-write");
    const watchSparkReadEl = byId("ww-watch-spark-read");
    const watchSparkPeakEl = byId("ww-watch-spark-peak");
    const watchEventsEl = byId("ww-watch-events");
    const watchRevealBtn = byId("ww-watch-reveal-btn");
    const watchIdleBtn = byId("ww-watch-idle-btn");
    const watchEndBtn = byId("ww-watch-end-btn");
    const watchStopBtn = byId("ww-watch-stop-btn");
    const filterButtons = [...document.querySelectorAll("[data-ww-filter]")];

    let snap = null;
    let filterMode = "all";
    let searchTerm = "";
    let liveActive = true;
    let pollTimer = 0;
    let inFlight = false;
    let visible = false;

    const fmtBytes = (bytes) => {
        if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
        const units = ["B", "KiB", "MiB", "GiB", "TiB"];
        let u = 0;
        let v = bytes;
        while (v >= 1024 && u < units.length - 1) {
            v /= 1024;
            u++;
        }
        return `${v.toFixed(u === 0 ? 0 : 1)} ${units[u]}`;
    };

    const fmtRate = (bps) => {
        if (!Number.isFinite(bps) || bps <= 0) return "0 B/s";
        if (bps >= 1024 * 1024) return `${(bps / (1024 * 1024)).toFixed(2)} MiB/s`;
        if (bps >= 1024) return `${(bps / 1024).toFixed(1)} KiB/s`;
        return `${Math.round(bps)} B/s`;
    };

    const fmtClockMs = (ms) => ms ? new Date(ms).toLocaleTimeString([], { hour12: false }) : "—";

    async function setWatchedPid(pid) {
        try {
            const msg = await invoke("writewatch_action", { action: { kind: "watch_pid", pid } });
            if (pid && !liveActive) {
                liveActive = true;
                syncLiveUi();
                syncPollTimer();
            }
            if (msg) window.showToast?.(msg, "info", 1800);
            await sampleOnce();
        } catch (err) {
            window.showToast?.(String(err), "crit", 3000);
        }
    }

    function renderWatchedCard() {
        const watchedPid = snap?.watchedPid || null;
        if (targetSelectEl) {
            const curVal = watchedPid ? String(watchedPid) : "";
            targetSelectEl.replaceChildren(new Option("Watch Process…", ""));
            for (const p of (snap?.processes || [])) {
                targetSelectEl.append(new Option(`${p.name} (${p.pid})`, String(p.pid), false, String(p.pid) === curVal));
            }
            targetSelectEl.value = curVal;
        }
        if (clearWatchBtn) clearWatchBtn.hidden = !watchedPid;
        if (!watchCardEl) return;
        const w = snap?.watched;
        if (!w) {
            watchCardEl.hidden = true;
            return;
        }
        watchCardEl.hidden = false;
        if (watchTitleEl) {
            watchTitleEl.textContent = `🎯 Watching: ${w.name} (PID ${w.pid})${w.alive ? "" : " [Exited]"}`;
        }
        if (watchVerdictEl) {
            watchVerdictEl.className = "diag-pill " + (w.severity === "critical" ? "diag-crit" : w.severity === "warning" ? "diag-warn" : "diag-neutral");
            watchVerdictEl.textContent = !w.alive ? "Exited" : w.severity === "critical" ? "Heavy Burn" : w.severity === "warning" ? "Constant" : "Normal";
            watchVerdictEl.title = w.reason || "";
        }
        if (watchPathLabelEl) {
            watchPathLabelEl.textContent = w.exePath || "Protected / System process path";
            watchPathLabelEl.title = w.exePath || "";
        }
        if (watchRevealBtn) watchRevealBtn.hidden = !(w.exePath || w.folder);
        if (watchIdleBtn) watchIdleBtn.hidden = !w.alive || w.pid <= 4;
        if (watchEndBtn) watchEndBtn.hidden = !w.alive || w.pid <= 4;
        if (watchKpisEl) {
            watchKpisEl.replaceChildren(
                element("span", "diag-pill diag-ok", `Write: ${fmtRate(w.writeBps)}`),
                element("span", "diag-pill diag-info", `Read: ${fmtRate(w.readBps)}`),
                element("span", "diag-pill diag-neutral", `IOPS: ${w.writeOpsSec >= 1 ? w.writeOpsSec.toFixed(0) : "0"}/s`),
                element("span", "diag-pill diag-neutral", `Session: ${fmtBytes(w.sessionWriteBytes)}`),
                element("span", "diag-pill diag-neutral", `Lifetime: ${fmtBytes(w.totalWriteBytes)}`),
                element("span", "diag-pill " + (w.projectedGbDay >= 10 ? "diag-warn" : "diag-neutral"), `Est. ${w.projectedGbDay.toFixed(2)} GB/day`),
                element("span", "diag-pill diag-neutral", `RAM: ${fmtBytes(w.ramBytes)}`),
                element("span", "diag-pill diag-neutral", `CPU: ${Number(w.cpuPct || 0).toFixed(1)}%`)
            );
        }
        if (watchSparkWriteEl && watchSparkReadEl) {
            const wHist = Array.isArray(w.historyWriteBps) ? w.historyWriteBps : [];
            const rHist = Array.isArray(w.historyReadBps) ? w.historyReadBps : [];
            const maxV = Math.max(1024, ...wHist, ...rHist);
            const mkPts = (arr) => {
                if (arr.length < 2) return "";
                const step = 280 / (arr.length - 1);
                return arr.map((v, i) => `${(i * step).toFixed(1)},${(32 - Math.min(1, v / maxV) * 28).toFixed(1)}`).join(" ");
            };
            watchSparkWriteEl.setAttribute("points", mkPts(wHist));
            watchSparkReadEl.setAttribute("points", mkPts(rHist));
            if (watchSparkPeakEl) {
                const peakW = wHist.length ? Math.max(...wHist) : 0;
                watchSparkPeakEl.textContent = `Peak Write ${fmtRate(peakW)}`;
            }
        }
        if (watchEventsEl) {
            const evs = Array.isArray(w.events) ? w.events : [];
            if (!evs.length) {
                const tr = document.createElement("tr");
                const td = element("td", "driver-text-node", w.alive
                    ? "Watching target process — waiting for disk write activity…"
                    : "Target process exited (no write events captured).");
                td.colSpan = 4;
                tr.append(td);
                watchEventsEl.replaceChildren(tr);
            } else {
                watchEventsEl.replaceChildren(...evs.slice(0, 40).map((ev) => {
                    const tr = document.createElement("tr");
                    const kindLabel = ev.kind === "burst" ? "🔥 Burst" : ev.kind === "exited" ? "✖ Exited" : "✍️ Write";
                    tr.append(
                        element("td", "tasks-number", fmtClockMs(ev.timestampMs)),
                        element("td", "", kindLabel),
                        element("td", "tasks-number", ev.deltaWriteBytes ? fmtBytes(ev.deltaWriteBytes) : "—"),
                        element("td", "", `${fmtRate(ev.writeBps)} · ${ev.detail}`)
                    );
                    return tr;
                }));
            }
        }
    }

    function syncLiveUi() {
        if (!liveBtn) return;
        liveBtn.classList.toggle("is-on", liveActive);
        liveBtn.setAttribute("aria-pressed", String(liveActive));
        if (liveLabel) liveLabel.textContent = liveActive ? "Live Monitor: ON" : "Live Monitor: PAUSED";
    }

    function renderSparkline(history) {
        if (!sparkSvg) return;
        const line = byId("ww-spark-line");
        const area = byId("ww-spark-area");
        if (!line || !area) return;
        const pts = Array.isArray(history) ? history : [];
        if (pts.length < 2) {
            line.setAttribute("points", "");
            area.setAttribute("points", "");
            if (sparkPeakEl) sparkPeakEl.textContent = pts.length ? `Peak ${fmtRate(pts[0])}` : "Sampling…";
            return;
        }
        const maxV = Math.max(1024, ...pts);
        const w = 240;
        const h = 30;
        const step = w / Math.max(1, pts.length - 1);
        const coords = pts.map((v, i) => [
            (i * step).toFixed(1),
            (h - 2 - Math.min(1, v / maxV) * (h - 5)).toFixed(1)
        ]);
        const str = coords.map((p) => p.join(",")).join(" ");
        line.setAttribute("points", str);
        area.setAttribute("points", `${coords[0][0]},${h} ${str} ${coords[coords.length - 1][0]},${h}`);
        if (sparkPeakEl) sparkPeakEl.textContent = `Peak ${fmtRate(Math.max(...pts))}`;
    }

    function renderDrives(drives) {
        if (!drivesEl) return;
        const hdr = element("div", "ww-drive-chip", "💽 Drive-Level SMART Wear:");
        hdr.title = "Physical storage drive S.M.A.R.T. health, wear % & temperature (per physical drive)";
        if (!drives?.length) {
            drivesEl.replaceChildren(hdr, element("div", "driver-text-node", "No mounted storage volumes detected."));
            return;
        }
        drivesEl.replaceChildren(hdr, ...drives.map((d) => {
            const wear = d.wear_percent;
            const warn = d.health === "Warning" || (wear != null && wear >= 75) || (d.temperature_c != null && d.temperature_c >= 65);
            const crit = d.health === "Unhealthy" || (wear != null && wear >= 90) || (d.write_errors || 0) > 0;
            const cls = "ww-drive-chip" + (crit ? " is-crit" : warn ? " is-warn" : "");
            const chip = element("div", cls);
            const parts = [
                `${d.mount.slice(0, 2)} ${d.label || d.kind || "Drive"}`,
                d.kind || "Disk",
                `Health: ${d.health || "OK"}`
            ];
            if (wear != null) parts.push(`Wear: ${wear}%`);
            if (d.temperature_c != null) parts.push(`${d.temperature_c}°C`);
            if ((d.write_errors || 0) > 0) parts.push(`Write Err: ${d.write_errors}`);
            chip.title = d.disk_name ? `${d.disk_name} (${d.mount})` : d.mount;
            chip.append(element("span", "", parts.join(" · ")));
            return chip;
        }));
    }

    async function runProcessAction(kind, proc) {
        if (kind === "reveal") {
            const target = proc.exePath || proc.folder;
            if (!target) return;
            try {
                await invoke("writewatch_action", { action: { kind: "reveal", path: target } });
            } catch (err) {
                window.showToast?.(String(err), "warn", 3000);
            }
            return;
        }
        if (kind === "throttle") {
            const ok = await confirmDashboardAction(
                `Lower background priority for ${proc.name}?`,
                `PID ${proc.pid} · Live ${fmtRate(proc.writeBps)} · Est. ${proc.projectedGbDay.toFixed(1)} GB/day\n\nSets Windows process priority to Idle/Background without terminating it.`,
                "Set Idle Priority"
            );
            if (!ok) return;
            try {
                const msg = await invoke("writewatch_action", { action: { kind: "throttle", pid: proc.pid } });
                window.showToast?.(msg, "ok", 2600);
            } catch (err) {
                window.showToast?.(String(err), "crit", 3600);
            }
            return;
        }
        if (kind === "terminate") {
            const ok = await confirmDashboardAction(
                `End process ${proc.name}?`,
                `PID ${proc.pid}\n${proc.exePath || "Unknown path"}\n\nEnding a background updater or bloatware service stops disk writes immediately. Unsaved work in that app will be lost.`,
                "End Process"
            );
            if (!ok) return;
            try {
                const msg = await invoke("writewatch_action", { action: { kind: "terminate", pid: proc.pid } });
                window.showToast?.(msg, "ok", 2600);
                void sampleOnce();
            } catch (err) {
                window.showToast?.(String(err), "crit", 3600);
            }
        }
    }

    function renderProcesses() {
        if (!procRowsEl || !snap) return;
        const rows = (snap.processes || []).filter((p) => {
            if (filterMode === "flagged" && p.severity === "normal") return false;
            if (filterMode === "constant" && p.consecutiveWriteTicks < 4) return false;
            if (filterMode === "critical" && p.severity !== "critical") return false;
            if (searchTerm) {
                const hay = `${p.name} ${p.pid} ${p.exePath || ""} ${p.reason}`.toLowerCase();
                if (!hay.includes(searchTerm)) return false;
            }
            return true;
        });
        if (!rows.length) {
            const tr = document.createElement("tr");
            const td = element("td", "driver-text-node", snap.processes?.length
                ? "No processes match the active filter."
                : "Observing Windows process I/O counters…");
            td.colSpan = 7;
            tr.append(td);
            procRowsEl.replaceChildren(tr);
            return;
        }
        const watchedPid = snap?.watchedPid || null;
        procRowsEl.replaceChildren(...rows.map((p) => {
            const isWatched = watchedPid === p.pid;
            const tr = element("tr", "ww-proc-row" + (isWatched ? " is-watched" : "") + (p.severity === "critical" ? " is-crit" : p.severity === "warning" ? " is-warn" : ""));
            const nameTd = element("td", "tasks-main-cell");
            nameTd.append(element("strong", "", `${p.name} (${p.pid})`));
            const sub = element("span", "ww-subpath", p.exePath || "Protected / System process path");
            sub.title = p.exePath || "";
            nameTd.append(sub);

            const sevPill = element("span", "diag-pill " + (p.severity === "critical" ? "diag-crit" : p.severity === "warning" ? "diag-warn" : "diag-neutral"),
                p.severity === "critical" ? "Heavy Burn" : p.severity === "warning" ? "Constant" : "Normal");
            sevPill.title = p.reason;
            const verdictTd = document.createElement("td");
            verdictTd.append(sevPill);

            const actTd = document.createElement("td");
            const bar = element("div", "panel-actions tasks-row-actions");
            const watchBtn = actionButton(isWatched ? "🎯 Watching" : "🎯 Watch", () => void setWatchedPid(isWatched ? null : p.pid));
            if (isWatched) watchBtn.classList.add("btn-accent-action");
            bar.append(watchBtn);
            if (p.exePath || p.folder) {
                bar.append(actionButton("Reveal", () => void runProcessAction("reveal", p)));
            }
            if (p.pid > 4) {
                bar.append(
                    actionButton("Idle", () => void runProcessAction("throttle", p)),
                    actionButton("End", () => void runProcessAction("terminate", p))
                );
                bar.lastElementChild.classList.add("btn-danger");
            }
            actTd.append(bar);

            tr.append(
                nameTd,
                element("td", "tasks-number", fmtRate(p.writeBps)),
                element("td", "tasks-number", p.writeOpsSec >= 1 ? `${p.writeOpsSec.toFixed(0)}/s` : "0/s"),
                element("td", "tasks-number", fmtBytes(p.sessionWriteBytes)),
                element("td", "tasks-number", `${p.projectedGbDay.toFixed(2)} GB`),
                verdictTd,
                actTd
            );
            return tr;
        }));
    }

    function renderHotFiles() {
        if (!hotRowsEl || !snap) return;
        const armed = Boolean(snap.watcherArmed);
        if (watchToggleBtn) {
            watchToggleBtn.textContent = armed ? "■ Stop File Watcher" : "● Arm File Watcher";
            watchToggleBtn.classList.toggle("btn-danger", armed);
            watchToggleBtn.classList.toggle("btn-accent-action", !armed);
        }
        if (watchMetaEl) {
            watchMetaEl.textContent = armed
                ? `Watching ${snap.watcherPaths?.length || 1} path(s) · ${snap.watcherEventsTotal.toLocaleString()} write hits`
                : "Idle (0 overhead) — Arm watcher to pinpoint exact files being written right now.";
        }
        const files = (snap.hotFiles || []).filter((f) =>
            !searchTerm || `${f.path} ${f.folder}`.toLowerCase().includes(searchTerm)
        );
        if (!files.length) {
            const tr = document.createElement("tr");
            const td = element("td", "driver-text-node", armed
                ? "Armed — waiting for live file writes in watched paths…"
                : "Click 'Arm File Watcher' to stream exact modified file paths.");
            td.colSpan = 4;
            tr.append(td);
            hotRowsEl.replaceChildren(tr);
            return;
        }
        hotRowsEl.replaceChildren(...files.map((f) => {
            const tr = document.createElement("tr");
            const pathTd = element("td", "tasks-main-cell");
            const name = f.path.split("\\").pop() || f.path;
            pathTd.append(element("strong", "", name));
            const sub = element("span", "ww-subpath", f.path);
            sub.title = f.path;
            pathTd.append(sub);
            const actTd = document.createElement("td");
            const bar = element("div", "panel-actions tasks-row-actions");
            bar.append(
                actionButton("Reveal", () => void invoke("writewatch_action", { action: { kind: "reveal", path: f.path } }).catch((e) => window.showToast?.(String(e), "warn"))),
                actionButton("Copy", () => void navigator.clipboard.writeText(f.path).then(() => window.showToast?.("Path copied", "ok", 1400)).catch(() => {}))
            );
            actTd.append(bar);
            tr.append(
                pathTd,
                element("td", "tasks-number", String(f.writeHits)),
                element("td", "tasks-number", fmtBytes(f.bytesDeltaEst)),
                actTd
            );
            return tr;
        }));
    }

    function renderAll() {
        if (!snap) return;
        renderDrives(snap.drives);
        if (kpiRateEl) kpiRateEl.textContent = fmtRate(snap.totalWriteBps);
        if (kpiSessionEl) kpiSessionEl.textContent = fmtBytes(snap.totalSessionWriteBytes);
        if (kpiDailyEl) kpiDailyEl.textContent = `${snap.totalProjectedGbDay.toFixed(1)} GB (${snap.totalProjectedTbYear.toFixed(2)} TB/yr)`;
        if (kpiFlaggedEl) kpiFlaggedEl.textContent = `${snap.flaggedCount} (${snap.constantWriters} const)`;
        if (kpiFlaggedCard) {
            kpiFlaggedCard.classList.toggle("is-crit", snap.processes?.some((p) => p.severity === "critical"));
            kpiFlaggedCard.classList.toggle("is-warn", !snap.processes?.some((p) => p.severity === "critical") && snap.flaggedCount > 0);
        }
        renderSparkline(snap.historyBps);
        renderWatchedCard();
        renderProcesses();
        renderHotFiles();
        if (statusEl) {
            statusEl.textContent = `Session ${snap.sessionSecs}s · ${snap.processes.length} active process(es) (all Windows I/O combined — use Hot-File Watcher for per-drive file paths) · ${snap.elevated ? "Admin" : "Standard User"}`;
        }
    }

    async function sampleOnce() {
        if (inFlight) return;
        inFlight = true;
        try {
            snap = await invoke("writewatch_sample");
            renderAll();
        } catch (err) {
            if (statusEl) statusEl.textContent = String(err);
        } finally {
            inFlight = false;
        }
    }

    function syncPollTimer() {
        if (pollTimer) {
            clearInterval(pollTimer);
            pollTimer = 0;
        }
        if (visible && liveActive) {
            pollTimer = setInterval(() => {
                if (visible && liveActive && !document.hidden) void sampleOnce();
            }, 1500);
        }
    }

    liveBtn?.addEventListener("click", () => {
        liveActive = !liveActive;
        syncLiveUi();
        syncPollTimer();
        if (liveActive) void sampleOnce();
    });
    resetBtn?.addEventListener("click", async () => {
        try {
            snap = await invoke("writewatch_reset");
            renderAll();
            window.showToast?.("WriteWatch session counters reset", "info", 1800);
        } catch (err) {
            window.showToast?.(String(err), "warn");
        }
    });
    reportBtn?.addEventListener("click", async () => {
        try {
            const report = await invoke("writewatch_action", { action: { kind: "build_report", redacted: true } });
            await navigator.clipboard.writeText(report);
            window.showToast?.("Copied redacted WriteWatch report to clipboard", "ok", 2200);
        } catch (err) {
            window.showToast?.(String(err), "warn");
        }
    });
    for (const btn of filterButtons) {
        btn.addEventListener("click", () => {
            filterMode = btn.dataset.wwFilter;
            for (const other of filterButtons) {
                const active = other === btn;
                other.classList.toggle("active", active);
                other.setAttribute("aria-pressed", String(active));
            }
            renderProcesses();
        });
    }
    searchEl?.addEventListener("input", () => {
        searchTerm = searchEl.value.trim().toLowerCase();
        renderProcesses();
        renderHotFiles();
    });
    targetSelectEl?.addEventListener("change", () => {
        const pid = Number(targetSelectEl.value || 0);
        void setWatchedPid(pid > 0 ? pid : null);
    });
    clearWatchBtn?.addEventListener("click", () => void setWatchedPid(null));
    watchStopBtn?.addEventListener("click", () => void setWatchedPid(null));
    watchRevealBtn?.addEventListener("click", () => {
        if (snap?.watched) void runProcessAction("reveal", snap.watched);
    });
    watchIdleBtn?.addEventListener("click", () => {
        if (snap?.watched) void runProcessAction("throttle", snap.watched);
    });
    watchEndBtn?.addEventListener("click", () => {
        if (snap?.watched) void runProcessAction("terminate", snap.watched);
    });
    watchScopeEl?.addEventListener("change", () => {
        if (watchPathEl) watchPathEl.hidden = watchScopeEl.value === "noisy";
    });
    watchToggleBtn?.addEventListener("click", async () => {
        watchToggleBtn.disabled = true;
        try {
            if (snap?.watcherArmed) {
                await invoke("writewatch_watch_stop");
                window.showToast?.("Live hot-file watcher stopped", "info", 1800);
            } else {
                const scope = watchScopeEl?.value || "noisy";
                const customPath = scope === "noisy" ? null : (watchPathEl?.value.trim() || null);
                await invoke("writewatch_watch_start", { scope, customPath });
                window.showToast?.("Live hot-file watcher armed", "ok", 2000);
            }
            await sampleOnce();
        } catch (err) {
            window.showToast?.(String(err), "crit", 3600);
        } finally {
            watchToggleBtn.disabled = false;
        }
    });

    syncLiveUi();
    return {
        async show() {
            visible = true;
            await sampleOnce();
            syncPollTimer();
        },
        leave() {
            visible = false;
            syncPollTimer();
            if (snap?.watcherArmed) {
                void invoke("writewatch_watch_stop").catch(() => {});
            }
        }
    };
}
