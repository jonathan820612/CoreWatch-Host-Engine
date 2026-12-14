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
    let editingId = "";

    const statusEl = byId("gp2-status");
    const kpiHost = byId("gp2-kpi-row");
    const listHost = byId("gp2-profiles-list");
    const autoWatchToggle = byId("gp2-autowatch-toggle");
    const revertBtn = byId("gp2-revert-btn");
    const openBlackboxBtn = byId("gp2-open-blackbox-btn");
    const refreshBtn = byId("gp2-refresh-btn");
    const editorDetails = byId("gp2-editor-details");
    const editorForm = byId("gp2-editor-form");
    const cancelEditBtn = byId("gp2-cancel-btn");
    const fillBaselineBtn = byId("gp2-fill-baseline-btn");
    const receiptsCard = byId("gp2-receipts-card");
    const receiptsTitle = byId("gp2-receipts-title");
    const receiptsList = byId("gp2-receipts-list");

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

    function renderKpis(st) {
        if (!kpiHost || !st) return;
        const topo = st.topology;
        const sess = st.activeSession;
        const profs = st.profiles || [];
        const enabledCount = profs.filter((p) => p.enabled).length;
        const provenCount = profs.filter((p) => p.lastProofVerdict === "Improved").length;
        const cards = [
            [
                "CPU Topology",
                topo ? topo.summaryLabel : "Detecting…",
                topo && (topo.isHybrid || topo.isMultiCcd) ? "is-ok" : "",
                topo ? `${topo.physicalCores} physical cores / ${topo.logicalCpus} logical threads` : ""
            ],
            [
                "Game / BG Affinity Mask",
                topo ? `${topo.gameMaskHex} / ${topo.backgroundMaskHex}` : "—",
                "",
                "Zero-hook Win32 affinity masks"
            ],
            [
                "Active Session",
                sess ? `${sess.profileName} (${sess.exeName})` : "Idle · Waiting for Game",
                sess ? "is-ok" : "",
                sess ? (sess.appliedActions || []).join(" · ") : "Auto-reverts 100% on game exit"
            ],
            [
                "Profiles / Proven",
                `${enabledCount}/${profs.length} Auto · ${provenCount} Proven`,
                provenCount > 0 ? "is-ok" : "",
                "Paired with Game Performance Capture"
            ],
        ];
        kpiHost.replaceChildren(...cards.map(([label, val, tone, title]) => {
            const box = el("div", `gp2-kpi-card${tone ? ` ${tone}` : ""}`);
            if (title) box.title = title;
            box.append(el("span", "", label), el("strong", "", val));
            return box;
        }));
    }

    function fmtPrio(p) {
        if (p === "high") return "High Priority";
        if (p === "above_normal") return "Above Normal";
        return "Normal";
    }

    function renderProfiles(st) {
        if (!listHost) return;
        const profs = st?.profiles || [];
        if (profs.length === 0) {
            listHost.replaceChildren(el("div", "mod-card-sub", "No Per-Game Profiles saved yet. Open '+ Create / Edit Per-Game Profile' above to add one."));
            return;
        }
        const activeId = st.activeSession?.profileId;
        listHost.replaceChildren(...profs.map((p) => {
            const isActive = p.id === activeId;
            const card = el("div", `gp2-card${isActive ? " is-active" : ""}${!p.enabled ? " is-paused" : ""}`);

            const head = el("div", "gp2-card-head");
            const titleCol = el("div", "gp2-title-col");
            titleCol.append(el("strong", "", p.name), el("span", "gp2-exe", p.exeName));

            const toggleBtn = el("button", "console-clear-btn", p.enabled ? "Auto: ON" : "Paused");
            toggleBtn.type = "button";
            toggleBtn.title = p.enabled ? "Click to pause auto-triggering for this game" : "Click to re-enable auto-triggering";
            toggleBtn.classList.toggle("btn-accent-action", p.enabled && !isActive);
            toggleBtn.addEventListener("click", async () => {
                try {
                    const next = await invoke("game_profiles_toggle", { id: p.id, enabled: !p.enabled });
                    renderAll(next);
                } catch (e) { setMsg(String(e)); }
            });
            head.append(titleCol, toggleBtn);

            const tags = el("div", "gp2-tags");
            const tagList = [
                p.coreRouting === "optimal_game" ? "Core Routing" : "All Cores",
                fmtPrio(p.priority),
                p.throttleBackgroundNoise ? "EcoQoS BG" : null,
                p.powerPlan ? `Power: ${p.powerPlan}` : null,
                p.thermalPreset ? `Fan: ${p.thermalPreset}` : null,
                p.rgbPreset ? `RGB: ${p.rgbPreset}` : null,
                p.hudLayout ? `HUD: ${p.hudLayout}` : null,
                p.autoArmBlackbox ? "90s Capture" : null,
            ].filter(Boolean);
            tags.append(...tagList.map((t) => el("span", "gp2-chip", t)));

            const rowActs = el("div", "gp2-actions");
            const actBtn = el("button", "console-clear-btn btn-accent-action", isActive ? "✓ Active" : "▶ Activate");
            actBtn.type = "button";
            actBtn.disabled = isActive;
            actBtn.addEventListener("click", async () => {
                try {
                    const next = await invoke("game_profiles_activate", { id: p.id });
                    renderAll(next);
                    setMsg(`Activated "${p.name}". Zero-hook reversible tuning applied.`);
                } catch (e) { setMsg(String(e)); }
            });

            const editBtn = el("button", "console-clear-btn", "Edit");
            editBtn.type = "button";
            editBtn.addEventListener("click", () => populateEditor(p));

            const delBtn = el("button", "console-clear-btn btn-danger", "🗑️");
            delBtn.type = "button";
            delBtn.title = "Delete profile";
            delBtn.addEventListener("click", async () => {
                try {
                    const next = await invoke("game_profiles_delete", { id: p.id });
                    renderAll(next);
                } catch (e) { setMsg(String(e)); }
            });
            rowActs.append(actBtn, editBtn, delBtn);

            const proof = el("div", "gp2-proof");
            const proofHead = el("div", "gp2-proof-head");
            const verdictTone = p.lastProofVerdict === "Improved" ? "ok" : p.lastProofVerdict === "Regressed" ? "crit" : "neutral";
            proofHead.append(
                el("span", "", "🧪 Proof Mode"),
                el("span", `diag-pill diag-${verdictTone}`, p.lastProofVerdict || (blackboxIncidents.length >= 2 ? "Ready" : "Needs 2 captures"))
            );
            proof.append(proofHead);

            if (p.lastProofSummary) {
                proof.append(el("div", "mod-card-sub", p.lastProofSummary));
            }
            if (blackboxIncidents.length >= 2) {
                const pRow = el("div", "gp2-proof-controls");
                const baseSel = document.createElement("select");
                baseSel.className = "tab-sort-select";
                baseSel.title = "Baseline capture";
                const candSel = document.createElement("select");
                candSel.className = "tab-sort-select";
                candSel.title = "Tuned follow-up capture";
                blackboxIncidents.forEach((inc, idx) => {
                    const opt1 = new Option(`${inc.label} (${Math.round(inc.metrics.avgFps || 0)} FPS)`, inc.id);
                    const opt2 = new Option(`${inc.label} (${Math.round(inc.metrics.avgFps || 0)} FPS)`, inc.id);
                    if (p.proofBaselineId ? inc.id === p.proofBaselineId : idx === blackboxIncidents.length - 1) opt1.selected = true;
                    if (idx === 0) opt2.selected = true;
                    baseSel.add(opt1);
                    candSel.add(opt2);
                });
                const verifyBtn = el("button", "console-clear-btn", "⚖️ Prove");
                verifyBtn.type = "button";
                verifyBtn.addEventListener("click", async () => {
                    if (baseSel.value === candSel.value) {
                        setMsg("Choose two different performance captures (Baseline vs Tuned Run) to verify Proof Mode.");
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
                    const rbBtn = el("button", "console-clear-btn btn-danger", "↩ Rollback");
                    rbBtn.type = "button";
                    rbBtn.addEventListener("click", async () => {
                        try {
                            if (isActive) await invoke("game_profiles_revert");
                            const next = await invoke("game_profiles_toggle", { id: p.id, enabled: false });
                            renderAll(next);
                            setMsg(`Rolled back & disabled "${p.name}" after Proof Mode regression.`);
                        } catch (e) { setMsg(String(e)); }
                    });
                    pRow.append(rbBtn);
                }
                proof.append(pRow);
            }

            card.append(head, tags, rowActs, proof);
            return card;
        }));
    }

    function resetEditor() {
        editingId = "";
        editorForm?.reset();
        if (fRouting) fRouting.value = "optimal_game";
        if (fPrio) fPrio.value = "above_normal";
        if (fPower) fPower.value = "gaming";
        if (fThermal) fThermal.value = "performance";
        if (fNoise) fNoise.checked = true;
        if (fNight) fNight.checked = true;
        if (fBlackbox) fBlackbox.checked = true;
    }

    function populateEditor(p) {
        editingId = p.id || "";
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
        if (editorDetails) {
            editorDetails.open = true;
            editorDetails.scrollIntoView({ behavior: "smooth", block: "nearest" });
        }
        setMsg(`Editing "${p.name}".`);
    }

    function renderReceipts(st) {
        if (!receiptsCard || !receiptsList) return;
        const active = st?.activeSession;
        const list = active?.receipts?.length ? active.receipts : (st?.lastRevertReceipts || []);
        if (!list.length) {
            receiptsCard.hidden = true;
            return;
        }
        receiptsCard.hidden = false;
        if (receiptsTitle) {
            receiptsTitle.textContent = active
                ? `📋 Active Session Receipts · ${active.profileName}`
                : `↩ Last Rollback Receipts · ${st.lastRevertedProfile || "Prior Session"}`;
        }
        receiptsList.replaceChildren(...list.map((r) => {
            const box = el("span", `gp2-receipt-pill is-${r.status}`);
            box.title = r.detail || "";
            box.append(el("strong", "", `${r.status}: ${r.setting}`), document.createTextNode(r.detail ? ` (${r.detail})` : ""));
            return box;
        }));
    }

    function renderAll(st) {
        snapshot = st;
        if (!st) return;
        if (autoWatchToggle) autoWatchToggle.checked = Boolean(st.autoWatchEnabled);
        if (revertBtn) revertBtn.hidden = !st.activeSession;
        renderKpis(st);
        renderReceipts(st);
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

    autoWatchToggle?.addEventListener("change", async () => {
        try {
            const next = await invoke("game_profiles_set_auto_watch", { enabled: Boolean(autoWatchToggle.checked) });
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

    openBlackboxBtn?.addEventListener("click", () => helpers.openView?.("gameblackbox"));
    refreshBtn?.addEventListener("click", () => void refresh());
    cancelEditBtn?.addEventListener("click", () => {
        resetEditor();
        if (editorDetails) editorDetails.open = false;
    });
    fillBaselineBtn?.addEventListener("click", () => {
        if (fRouting) fRouting.value = "none";
        if (fPrio) fPrio.value = "normal";
        if (fPower) fPower.value = "";
        if (fThermal) fThermal.value = "";
        if (fRgb) fRgb.value = "";
        if (fHud) fHud.value = "";
        if (fNoise) fNoise.checked = false;
        if (fNight) fNight.checked = false;
        if (fBlackbox) fBlackbox.checked = true;
        setMsg("Configured Measurement-Only Baseline (all OS/Thermal/RGB tweaks skipped; 90s Performance Capture enabled).");
    });

    editorForm?.addEventListener("submit", async (ev) => {
        ev.preventDefault();
        try {
            const profile = {
                id: editingId,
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
            resetEditor();
            if (editorDetails) editorDetails.open = false;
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
