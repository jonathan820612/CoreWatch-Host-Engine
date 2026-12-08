function createGameBlackbox(invoke, helpers = {}) {
    const byId = (id) => document.getElementById(id);
    const el = (tag, cls, text) => {
        const node = document.createElement(tag);
        if (cls) node.className = cls;
        if (text != null) node.textContent = text;
        return node;
    };
    const svgEl = (tag, attrs = {}) => {
        const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
        for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, String(v));
        return node;
    };

    let visible = false;
    let pollTimer = null;
    let statusCache = null;
    let selectedIncidentId = null;

    const armBtn = byId("gbb-arm-btn");
    const autoStampToggle = byId("gbb-autostamp-toggle");
    const stampBtn = byId("gbb-stamp-btn");
    const refreshBtn = byId("gbb-refresh-btn");
    const openProfilesBtn = byId("gbb-open-profiles-btn");
    const labelInput = byId("gbb-label-input");
    const tagInput = byId("gbb-fix-tag-input");
    const statusText = byId("gbb-status");
    const kpiStrip = byId("gbb-kpi");
    const chartWrap = byId("gbb-chart-wrap");
    const chartTitle = byId("gbb-chart-title");
    const suspectsHost = byId("gbb-suspects");
    const incidentsHost = byId("gbb-incidents");
    const incidentsCount = byId("gbb-incidents-count");
    const verifyHost = byId("gbb-verify-host");

    function setMsg(text) {
        if (statusText) statusText.textContent = text;
    }

    function fmtNum(v, digits = 1, suffix = "") {
        return typeof v === "number" && Number.isFinite(v) ? `${v.toFixed(digits)}${suffix}` : "—";
    }

    function activeIncident() {
        if (!statusCache?.incidents?.length) return null;
        return statusCache.incidents.find((i) => i.id === selectedIncidentId) || statusCache.incidents[0];
    }

    function renderKpis(st) {
        if (!kpiStrip) return;
        const inc = activeIncident();
        const m = (inc && !st.armed) ? inc.metrics : (st.bufferedSamples > 0 ? st.liveMetrics : inc?.metrics);
        const provText = m
            ? `${m.fpsSource === "DXGI" ? "DXGI ETW" : (m.fpsSource || "Pending")}${m.exactFrameCount ? ` · ${m.exactFrameCount}f` : ""} (${m.coveragePct ?? 100}%)`
            : "—";
        const provTone = m?.fpsSource === "DXGI" ? "is-ok" : (m?.fpsSource === "DWM" ? "is-warn" : "");
        const cards = [
            ["Recorder", st.armed ? `ARMED · ${st.bufferedSamples}/${st.bufferCapacity}s` : "DISARMED · 0 Idle", st.armed ? "is-ok" : ""],
            ["Source / App", m ? `${m.dominantApp || "Idle"} · ${provText}` : `${st.hotkeyLabel}`, provTone],
            ["Avg FPS / 1% Low", m && (m.avgFps != null || m.onePctLowFps != null) ? `${fmtNum(m.avgFps, 1)} / ${fmtNum(m.onePctLowFps, 1)}` : "—", m?.onePctLowFps != null && m.onePctLowFps < 45 ? "is-warn" : (m?.avgFps != null ? "is-ok" : "")],
            ["Stutters (>2× Med)", m ? `${m.stutterCount} · ${fmtNum(m.maxFrameMs, 1, " ms")}` : "0 · —", m?.stutterCount >= 5 ? "is-crit" : (m?.stutterCount >= 1 ? "is-warn" : "")],
            ["Global Hotkey", st.hotkeyActive ? `${st.hotkeyLabel} · Active` : `${st.hotkeyLabel} · Standby`, st.hotkeyActive ? "is-ok" : ""],
        ];
        kpiStrip.replaceChildren(...cards.map(([label, value, tone]) => {
            const box = el("div", `gbb-kpi-card${tone ? ` ${tone}` : ""}`);
            box.append(el("span", "", label), el("strong", "", value));
            return box;
        }));
    }

    function renderChart(samples, titleText) {
        if (!chartWrap) return;
        if (chartTitle) chartTitle.textContent = titleText;
        if (!samples || samples.length === 0) {
            const empty = el(
                "div",
                "gbb-empty-state",
                "Performance capture is standing by. Click Start 90s Capture before playing to keep a rolling 90-second buffer of frame pacing, CPU load, and thermals in RAM (zero disk writes until saved)."
            );
            chartWrap.replaceChildren(empty);
            return;
        }
        const W = 680;
        const H = 148;
        const padL = 8;
        const padR = 8;
        const padT = 12;
        const padB = 14;
        const innerW = W - padL - padR;
        const innerH = H - padT - padB;
        const svg = svgEl("svg", { viewBox: `0 0 ${W} ${H}`, class: "gbb-chart-svg", preserveAspectRatio: "none" });

        for (const frac of [0.25, 0.5, 0.75]) {
            const y = padT + innerH * frac;
            svg.append(svgEl("line", { x1: padL, y1: y, x2: W - padR, y2: y, stroke: "rgba(255,255,255,0.08)", "stroke-dasharray": "3 3" }));
        }

        const n = samples.length;
        const stepX = n > 1 ? innerW / (n - 1) : innerW;
        const maxFrame = Math.max(40, ...samples.map((s) => s.maxFrameMs || s.frameMs || 16.7));

        samples.forEach((s, idx) => {
            if (s.stutterCount > 0 || s.thermalThrottling) {
                const x = padL + idx * stepX;
                svg.append(svgEl("rect", {
                    x: Math.max(padL, x - 2),
                    y: padT,
                    width: 4,
                    height: innerH,
                    fill: s.thermalThrottling ? "rgba(245, 101, 101, 0.28)" : "rgba(236, 201, 75, 0.24)"
                }));
            }
        });

        const buildPath = (extractor, maxScale) => {
            const pts = [];
            samples.forEach((s, idx) => {
                const val = extractor(s);
                if (typeof val !== "number" || !Number.isFinite(val)) return;
                const clamped = Math.max(0, Math.min(maxScale, val));
                const x = (n === 1 ? padL + innerW * 0.5 : padL + idx * stepX).toFixed(1);
                const y = (padT + innerH - (clamped / maxScale) * innerH).toFixed(1);
                pts.push(`${pts.length === 0 ? "M" : "L"}${x},${y}`);
            });
            return pts.join(" ");
        };

        const cpuPath = buildPath((s) => s.cpuPct, 100);
        if (cpuPath) {
            svg.append(svgEl("path", { d: cpuPath, fill: "none", stroke: "#63b3ed", "stroke-width": 1.6 }));
        }
        const framePath = buildPath((s) => s.frameMs ?? s.maxFrameMs, maxFrame);
        if (framePath) {
            svg.append(svgEl("path", { d: framePath, fill: "none", stroke: "#f6ad55", "stroke-width": 2.0 }));
        }
        chartWrap.replaceChildren(svg);
    }

    function renderSuspects(inc) {
        if (!suspectsHost) return;
        if (!inc) {
            suspectsHost.replaceChildren(el("div", "mod-card-sub", "No capture selected yet. Stamp an incident (or press Ctrl+Shift+F9 while armed) to rank root-cause suspects."));
            return;
        }
        suspectsHost.replaceChildren(...inc.suspects.map((s) => {
            const card = el("div", `gbb-suspect sev-${s.severity}`);
            const head = el("div", "gbb-suspect-head");
            const meta = el("div", "gbb-suspect-meta");
            meta.append(
                el("span", `diag-pill diag-${s.severity}`, `${s.confidence}%`),
                el("strong", "", s.title)
            );
            head.append(meta);
            if (s.drillView && s.drillView !== "dashboard" && helpers.openView) {
                const jump = el("button", "console-clear-btn", `Open ${s.drillView}`);
                jump.type = "button";
                jump.addEventListener("click", () => helpers.openView(s.drillView));
                head.append(jump);
            }
            card.append(
                head,
                el("div", "gbb-suspect-ev", s.evidence),
                el("div", "gbb-suspect-step", `Next: ${s.nextStep}`)
            );
            return card;
        }));
    }

    function renderIncidents(st) {
        if (!incidentsHost) return;
        const list = st.incidents || [];
        if (incidentsCount) incidentsCount.textContent = `${list.length} saved`;
        if (list.length === 0) {
            incidentsHost.replaceChildren(el("div", "mod-card-sub", "No stamped incident captures saved yet."));
            return;
        }
        const selected = activeIncident()?.id;
        incidentsHost.replaceChildren(...list.map((inc) => {
            const row = el("div", `gbb-incident-row${inc.id === selected ? " active" : ""}`);
            row.addEventListener("click", () => {
                selectedIncidentId = inc.id;
                renderAll(statusCache);
            });
            const top = el("div", "gbb-incident-top");
            const left = el("strong", "", `${inc.isBaseline ? "📌 " : ""}${inc.label}`);
            const srcTag = inc.metrics.fpsSource || "Pending";
            const right = el("span", `diag-pill ${srcTag === "DXGI" ? "diag-ok" : srcTag === "DWM" ? "diag-warn" : "diag-neutral"}`, `${srcTag} · ${fmtNum(inc.metrics.avgFps, 0, " FPS")} · ${inc.metrics.stutterCount} stutters`);
            top.append(left, right);

            const cluesSuffix = inc.diagxClues?.length ? ` · ${inc.diagxClues.length} UltimaDiagX clue(s)` : "";
            const covSuffix = inc.metrics.dominantApp ? ` · ${inc.metrics.dominantApp} (${inc.metrics.coveragePct ?? 100}%)` : "";
            const meta = el("div", "mod-card-sub", `${new Date(inc.stampedAtMs).toLocaleTimeString()} · ${inc.trigger}${covSuffix}${inc.fixTag ? ` · Tag: ${inc.fixTag}` : ""}${cluesSuffix}`);

            const acts = el("div", "gbb-incident-actions");
            const baseBtn = el("button", "console-clear-btn", inc.isBaseline ? "📌 Baseline" : "Set Baseline");
            baseBtn.type = "button";
            baseBtn.disabled = inc.isBaseline;
            baseBtn.addEventListener("click", (ev) => {
                ev.stopPropagation();
                void setBaseline(inc.id);
            });

            const cmpBtn = el("button", "console-clear-btn btn-accent-action", "⚖️ Compare");
            cmpBtn.type = "button";
            cmpBtn.disabled = !st.baselineId || inc.id === st.baselineId;
            cmpBtn.addEventListener("click", (ev) => {
                ev.stopPropagation();
                void compareAgainstBaseline(inc.id);
            });

            const copyBtn = el("button", "console-clear-btn", "📋 MD");
            copyBtn.type = "button";
            copyBtn.title = "Copy redacted Markdown report";
            copyBtn.addEventListener("click", (ev) => {
                ev.stopPropagation();
                void exportMarkdown(inc.id);
            });

            const delBtn = el("button", "console-clear-btn btn-danger", "🗑️");
            delBtn.type = "button";
            delBtn.title = "Delete incident";
            delBtn.addEventListener("click", (ev) => {
                ev.stopPropagation();
                void deleteIncident(inc.id);
            });

            acts.append(baseBtn, cmpBtn, copyBtn, delBtn);
            row.append(top, meta, acts);
            return row;
        }));
    }

    function renderComparison(st) {
        if (!verifyHost) return;
        const cmp = st.lastComparison;
        if (!cmp) {
            verifyHost.replaceChildren(el("div", "mod-card-sub", "Pin one stamped capture as Baseline, apply a tweak, stamp a follow-up run, then click Compare to verify FPS, 1% Lows, and stutter deltas."));
            return;
        }
        const banner = el("div", `gbb-verdict-banner ${cmp.verdict}`);
        banner.append(
            el("strong", "", `Verdict: ${cmp.verdict} (${cmp.fixTag})`),
            el("div", "mod-card-sub", `${cmp.baselineLabel} → ${cmp.candidateLabel} · ${cmp.summary}`)
        );
        if (cmp.baselineProvenance || cmp.candidateProvenance) {
            banner.append(el("div", "mod-card-sub", `Provenance: ${cmp.baselineProvenance || "—"}  →  ${cmp.candidateProvenance || "—"}`));
        }
        if (cmp.confidenceNote) {
            banner.append(el("div", "mod-card-sub", cmp.confidenceNote));
        }
        const table = el("table", "gbb-delta-table");
        const thead = el("thead");
        const hr = el("tr");
        for (const h of ["Metric", "Baseline", "After", "Delta"]) hr.append(el("th", "", h));
        thead.append(hr);
        const tbody = el("tbody");
        for (const d of cmp.deltas) {
            const tr = el("tr");
            const cls = d.improved ? "gbb-delta-good" : (d.regressed ? "gbb-delta-bad" : "gbb-delta-flat");
            tr.append(
                el("td", "", d.label),
                el("td", "", d.baseline),
                el("td", "", d.candidate),
                el("td", cls, d.delta)
            );
            tbody.append(tr);
        }
        table.append(thead, tbody);
        verifyHost.replaceChildren(banner, table);
    }

    function renderAll(st) {
        statusCache = st;
        if (!st) return;
        if (armBtn) {
            armBtn.textContent = st.armed ? "⏹ Stop Capture" : "⏺ Start 90s Capture";
            armBtn.classList.toggle("btn-accent-action", !st.armed);
            armBtn.classList.toggle("btn-danger", st.armed);
        }
        if (stampBtn) {
            stampBtn.classList.toggle("btn-accent-action", st.armed);
        }
        if (autoStampToggle) {
            autoStampToggle.checked = Boolean(st.autoStampHitch);
        }
        const inc = activeIncident();
        renderKpis(st);
        if (st.armed && st.recentSamples?.length > 0 && (!selectedIncidentId || !inc)) {
            renderChart(st.recentSamples, `📈 Live Rolling Buffer · ${st.liveFgApp || "Desktop"}`);
        } else if (inc) {
            renderChart(inc.samples, `📈 Stamped Timeline · ${inc.label}`);
        } else {
            renderChart(st.recentSamples, "📈 Frame-Time & Telemetry Buffer (Last 90s)");
        }
        renderSuspects(inc);
        renderIncidents(st);
        renderComparison(st);
    }

    async function refreshStatus() {
        try {
            const st = await invoke("blackbox_status");
            renderAll(st);
        } catch (err) {
            setMsg(`Performance Capture error: ${err}`);
        }
    }

    async function toggleArmed() {
        const nextArmed = !(statusCache?.armed);
        try {
            const st = await invoke("blackbox_set_armed", { armed: nextArmed });
            renderAll(st);
            setMsg(nextArmed
                ? "90s capture ACTIVE (1 Hz in-RAM buffer + DXGI/DWM frame telemetry + Ctrl+Shift+F9 active). Zero disk writes until saved."
                : "90s capture STOPPED (zero idle CPU wakeups).");
        } catch (err) {
            setMsg(`Could not toggle 90s capture: ${err}`);
        }
    }

    async function stampNow(trigger = "Manual Stamp") {
        try {
            const label = labelInput?.value?.trim() || null;
            const fixTag = tagInput?.value?.trim() || null;
            const cap = await invoke("blackbox_stamp_incident", { label, fixTag, trigger });
            selectedIncidentId = cap.id;
            if (labelInput) labelInput.value = "";
            if (tagInput) tagInput.value = "";
            await refreshStatus();
            setMsg(`Stamped "${cap.label}" (${cap.metrics.sampleCount} samples, ${cap.suspects.length} finding(s)).`);
            window.showToast?.(`Snapshot Saved: ${cap.label}`, "ok", 2200);
        } catch (err) {
            setMsg(String(err));
            window.showToast?.(String(err), "warn", 2500);
        }
    }

    async function setBaseline(incidentId) {
        try {
            const st = await invoke("blackbox_set_baseline", { incidentId, fixTag: tagInput?.value?.trim() || null });
            renderAll(st);
            setMsg("Pinned selected capture as A/B Baseline.");
        } catch (err) {
            setMsg(String(err));
        }
    }

    async function compareAgainstBaseline(candidateId) {
        try {
            const cmp = await invoke("blackbox_compare_sessions", {
                baselineId: statusCache?.baselineId || null,
                candidateId,
                fixTag: tagInput?.value?.trim() || null,
            });
            if (statusCache) statusCache.lastComparison = cmp;
            await refreshStatus();
            setMsg(`A/B Verdict: ${cmp.verdict} (${cmp.fixTag}).`);
        } catch (err) {
            setMsg(String(err));
        }
    }

    async function deleteIncident(incidentId) {
        try {
            if (selectedIncidentId === incidentId) selectedIncidentId = null;
            const st = await invoke("blackbox_delete_incident", { incidentId });
            renderAll(st);
            setMsg("Deleted incident capture.");
        } catch (err) {
            setMsg(String(err));
        }
    }

    async function exportMarkdown(incidentId) {
        try {
            const md = await invoke("blackbox_export_markdown", { incidentId });
            await navigator.clipboard?.writeText(md);
            window.showToast?.("Copied redacted performance snapshot (Markdown)", "ok", 2200);
            setMsg("Copied redacted Markdown incident report to clipboard.");
        } catch (err) {
            setMsg(`Export failed: ${err}`);
        }
    }

    armBtn?.addEventListener("click", () => void toggleArmed());
    autoStampToggle?.addEventListener("change", async () => {
        try {
            const next = await invoke("blackbox_set_auto_stamp", { enabled: Boolean(autoStampToggle.checked) });
            renderAll(next);
        } catch (err) {
            setMsg(String(err));
        }
    });
    stampBtn?.addEventListener("click", () => void stampNow("Manual Stamp"));
    refreshBtn?.addEventListener("click", () => void refreshStatus());
    openProfilesBtn?.addEventListener("click", () => helpers.openView?.("gameprofiles"));

    window.__TAURI__?.event?.listen("blackbox-updated", () => {
        if (visible) void refreshStatus();
    }).catch(() => {});

    function startPolling() {
        stopPolling();
        pollTimer = setInterval(() => {
            if (visible && !document.hidden) void refreshStatus();
        }, 1200);
    }

    function stopPolling() {
        if (pollTimer) {
            clearInterval(pollTimer);
            pollTimer = null;
        }
    }

    return {
        async show() {
            visible = true;
            await refreshStatus();
            startPolling();
        },
        leave() {
            visible = false;
            stopPolling();
        },
        async stampHotkey() {
            await stampNow("Ctrl+Shift+F9 Hotkey");
        },
    };
}
