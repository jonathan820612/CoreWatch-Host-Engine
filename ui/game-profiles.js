function createGameProfiles(invoke, helpers = {}) {
    const byId = (id) => document.getElementById(id);
    const el = (tag, cls, text) => {
        const node = document.createElement(tag);
        if (cls) node.className = cls;
        if (text != null) node.textContent = text;
        return node;
    };

    let snapshot = null;
    let blackboxIncidents = [];
    let pollTimer = null;
    let visible = false;

    const statusEl = byId("gp2-status");
    const topoHost = byId("gp2-topology-host");
    const activeHost = byId("gp2-active-host");
    const listHost = byId("gp2-profiles-list");
    const autoWatchBtn = byId("gp2-autowatch-btn");
    const revertBtn = byId("gp2-revert-btn");
    const refreshBtn = byId("gp2-refresh-btn");
    const saveBtn = byId("gp2-save-btn");

    const fName = byId("gp2-f-name");
    const fExe = byId("gp2-f-exe");
    const fRouting = byId("gp2-f-routing");
    const fPrio = byId("gp2-f-prio");
    const fPower = byId("gp2-f-power");
    const fThermal = byId("gp2-f-thermal");
    const fRgb = byId("gp2-f-rgb");
    const fHud = byId("gp2-f-hud");
    const fNoise = byId("gp2-f-noise");
    const fNight = byId("gp2-f-night");
    const fBlackbox = byId("gp2-f-blackbox");

    function setMsg(text) {
        if (statusEl) statusEl.textContent = text;
    }

    function renderTopology(topo) {
        if (!topoHost || !topo) return;
        topoHost.replaceChildren(
            el("div", "", topo.summaryLabel),
            el("div", "mod-card-sub", `Game Mask: ${topo.gameMaskHex} · Background Mask: ${topo.backgroundMaskHex} · ${topo.physicalCores}P / ${topo.logicalCpus}T`)
        );
    }

    function renderActiveSession(sess) {
        if (!activeHost) return;
        if (revertBtn) revertBtn.disabled = !sess;
        if (!sess) {
            activeHost.replaceChildren(el("div", "mod-card-sub", "No Per-Game Profile currently active. Enable Auto-Watch or click Activate on a profile card."));
            return;
        }
        const actions = (sess.appliedActions || []).join(" · ") || "Active";
        activeHost.replaceChildren(
            el("strong", "", `ACTIVE: ${sess.profileName} (${sess.exeName})`),
            el("div", "mod-card-sub", `Routed Processes: ${sess.routedProcs} · ${actions}`)
        );
    }

    function renderProfiles(st) {
        if (!listHost) return;
        const profs = st?.profiles || [];
        if (profs.length === 0) {
            listHost.replaceChildren(el("p", "mod-card-sub", "No Per-Game Profiles saved yet. Add your first game above."));
            return;
        }
        const activeId = st.activeSession?.profileId;
        listHost.replaceChildren(...profs.map((p) => {
            const card = el("div", `gp2-card${p.id === activeId ? " is-active" : ""}`);
            const head = el("div", "gp2-card-head");
            const title = el("div", "");
            title.append(el("strong", "", p.name), el("div", "mod-card-sub", p.exeName));

            const toggleBtn = el("button", "console-clear-btn", p.enabled ? "ON (Auto)" : "Paused");
            toggleBtn.type = "button";
            toggleBtn.classList.toggle("btn-accent-action", p.enabled);
            toggleBtn.addEventListener("click", async () => {
                try {
                    const next = await invoke("game_profiles_toggle", { id: p.id, enabled: !p.enabled });
                    renderAll(next);
                } catch (e) { setMsg(String(e)); }
            });
            head.append(title, toggleBtn);

            const tags = el("div", "gp2-tags");
            const tagList = [
                p.coreRouting === "optimal_game" ? "Core Routing" : "All Cores",
                `Priority: ${p.priority}`,
                p.throttleBackgroundNoise ? "EcoQoS Noise" : null,
                p.powerPlan ? `Power: ${p.powerPlan}` : null,
                p.thermalPreset ? `Cooling: ${p.thermalPreset}` : null,
                p.rgbPreset ? `RGB: ${p.rgbPreset}` : null,
                p.hudLayout ? `HUD: ${p.hudLayout}` : null,
                p.autoArmBlackbox ? "Auto-Blackbox" : null,
            ].filter(Boolean);
            tags.append(...tagList.map((t) => el("span", "diag-pill diag-neutral", t)));

            const rowActs = el("div", "gp2-proof-row");
            const actBtn = el("button", "console-clear-btn btn-accent-action", p.id === activeId ? "Active" : "▶ Activate / Test");
            actBtn.type = "button";
            actBtn.disabled = p.id === activeId;
            actBtn.addEventListener("click", async () => {
                try {
                    const next = await invoke("game_profiles_activate", { id: p.id });
                    renderAll(next);
                    setMsg(`Activated Per-Game Profile "${p.name}". Zero-hook reversible tuning applied.`);
                } catch (e) { setMsg(String(e)); }
            });

            const editBtn = el("button", "console-clear-btn", "Edit");
            editBtn.type = "button";
            editBtn.addEventListener("click", () => populateEditor(p));

            const delBtn = el("button", "console-clear-btn", "🗑️");
            delBtn.type = "button";
            delBtn.addEventListener("click", async () => {
                try {
                    const next = await invoke("game_profiles_delete", { id: p.id });
                    renderAll(next);
                } catch (e) { setMsg(String(e)); }
            });
            rowActs.append(actBtn, editBtn, delBtn);

            // Closed-Loop Proof Mode Section
            const proof = el("div", "gp2-proof-box");
            const proofTitle = el("strong", "", `🧪 Proof Mode${p.lastProofVerdict ? `: ${p.lastProofVerdict}` : ""}`);
            proof.append(proofTitle);
            if (p.lastProofSummary) {
                proof.append(el("div", "mod-card-sub", p.lastProofSummary));
            }
            if (blackboxIncidents.length >= 2) {
                const pRow = el("div", "gp2-proof-row");
                const baseSel = document.createElement("select");
                baseSel.className = "tab-sort-select";
                const candSel = document.createElement("select");
                candSel.className = "tab-sort-select";
                blackboxIncidents.forEach((inc, idx) => {
                    const opt1 = new Option(`${inc.label} (${Math.round(inc.metrics.avgFps || 0)} FPS)`, inc.id);
                    const opt2 = new Option(`${inc.label} (${Math.round(inc.metrics.avgFps || 0)} FPS)`, inc.id);
                    if (p.proofBaselineId ? inc.id === p.proofBaselineId : idx === blackboxIncidents.length - 1) opt1.selected = true;
                    if (idx === 0) opt2.selected = true;
                    baseSel.add(opt1);
                    candSel.add(opt2);
                });
                const verifyBtn = el("button", "console-clear-btn", "⚖️ Verify Proof");
                verifyBtn.type = "button";
                verifyBtn.addEventListener("click", async () => {
                    if (baseSel.value === candSel.value) {
                        setMsg("Select two different Blackbox captures (Baseline vs Tuned Run) to verify Proof Mode.");
                        return;
                    }
                    try {
                        const [cmp, nextSnap] = await invoke("game_profiles_verify_proof", {
                            profileId: p.id,
                            baselineId: baseSel.value,
                            candidateId: candSel.value,
                        });
                        renderAll(nextSnap);
                        setMsg(`Proof Mode [${p.name}]: ${cmp.verdict} — ${cmp.summary}`);
                    } catch (e) { setMsg(String(e)); }
                });
                pRow.append(baseSel, candSel, verifyBtn);
                if (p.lastProofVerdict === "Regressed" && p.enabled) {
                    const rbBtn = el("button", "console-clear-btn", "↩ Rollback & Disable");
                    rbBtn.type = "button";
                    rbBtn.addEventListener("click", async () => {
                        try {
                            if (p.id === activeId) await invoke("game_profiles_revert");
                            const next = await invoke("game_profiles_toggle", { id: p.id, enabled: false });
                            renderAll(next);
                            setMsg(`Rolled back & disabled "${p.name}" due to Proof Mode regression.`);
                        } catch (e) { setMsg(String(e)); }
                    });
                    pRow.append(rbBtn);
                }
                proof.append(pRow);
            } else {
                const sub = el("div", "mod-card-sub", "Stamp 2 captures in Game Blackbox (baseline + tuned run) to unlock 1-click Proof Mode.");
                const openBb = el("button", "console-clear-btn", "Open Game Blackbox");
                openBb.type = "button";
                openBb.addEventListener("click", () => helpers.openView?.("gameblackbox"));
                proof.append(sub, openBb);
            }

            card.append(head, tags, rowActs, proof);
            return card;
        }));
    }

    function populateEditor(p) {
        if (fName) fName.value = p.name || "";
        if (fExe) fExe.value = p.exeName || "";
        if (fRouting) fRouting.value = p.coreRouting || "optimal_game";
        if (fPrio) fPrio.value = p.priority || "above_normal";
        if (fPower) fPower.value = p.powerPlan || "";
        if (fThermal) fThermal.value = p.thermalPreset || "";
        if (fRgb) fRgb.value = p.rgbPreset || "";
        if (fHud) fHud.value = p.hudLayout || "";
        if (fNoise) fNoise.checked = Boolean(p.throttleBackgroundNoise);
        if (fNight) fNight.checked = Boolean(p.pauseNightLight);
        if (fBlackbox) fBlackbox.checked = Boolean(p.autoArmBlackbox);
        setMsg(`Loaded "${p.name}" into editor.`);
    }

    function renderAll(st) {
        snapshot = st;
        if (!st) return;
        if (autoWatchBtn) {
            autoWatchBtn.textContent = st.autoWatchEnabled ? "👁️ Auto-Watch: ON" : "👁️ Auto-Watch: OFF";
            autoWatchBtn.classList.toggle("btn-accent-action", st.autoWatchEnabled);
        }
        renderTopology(st.topology);
        renderActiveSession(st.activeSession);
        renderProfiles(st);
    }

    async function refresh() {
        try {
            const [st, bb] = await Promise.all([
                invoke("game_profiles_state"),
                invoke("blackbox_status").catch(() => ({ incidents: [] })),
            ]);
            blackboxIncidents = bb?.incidents || [];
            renderAll(st);
        } catch (err) {
            setMsg(`Game Profiles error: ${err}`);
        }
    }

    autoWatchBtn?.addEventListener("click", async () => {
        try {
            const next = await invoke("game_profiles_set_auto_watch", { enabled: !(snapshot?.autoWatchEnabled) });
            renderAll(next);
        } catch (e) { setMsg(String(e)); }
    });

    revertBtn?.addEventListener("click", async () => {
        try {
            const next = await invoke("game_profiles_revert");
            renderAll(next);
            setMsg("Reverted active game tuning & restored OS defaults cleanly.");
        } catch (e) { setMsg(String(e)); }
    });

    refreshBtn?.addEventListener("click", () => void refresh());

    saveBtn?.addEventListener("click", async () => {
        try {
            const profile = {
                id: "",
                name: fName?.value?.trim() || "",
                exeName: fExe?.value?.trim() || "",
                enabled: true,
                coreRouting: fRouting?.value || "optimal_game",
                priority: fPrio?.value || "above_normal",
                throttleBackgroundNoise: Boolean(fNoise?.checked),
                powerPlan: fPower?.value || null,
                thermalPreset: fThermal?.value || null,
                rgbPreset: fRgb?.value || null,
                pauseNightLight: Boolean(fNight?.checked),
                hudLayout: fHud?.value || null,
                autoArmBlackbox: Boolean(fBlackbox?.checked),
            };
            const next = await invoke("game_profiles_save", { profile });
            renderAll(next);
            if (fName) fName.value = "";
            if (fExe) fExe.value = "";
            setMsg(`Saved Per-Game Profile for ${profile.exeName}.`);
        } catch (err) {
            setMsg(String(err));
        }
    });

    window.__TAURI__?.event?.listen("game-profiles-changed", () => {
        if (visible) void refresh();
    }).catch(() => {});

    return {
        async show() {
            visible = true;
            await refresh();
            if (!pollTimer) {
                pollTimer = setInterval(() => {
                    if (visible && !document.hidden) void refresh();
                }, 4000);
            }
        },
        leave() {
            visible = false;
            if (pollTimer) {
                clearInterval(pollTimer);
                pollTimer = null;
            }
        },
    };
}
