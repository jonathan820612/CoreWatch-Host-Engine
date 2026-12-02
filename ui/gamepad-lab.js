"use strict";

function createGamepadLab(invoke) {
    const byId = (id) => document.getElementById(id);
    const toast = (msg, tone = "info", ms = 2600) => window.showToast?.(msg, tone, ms);
    const show = (id, text) => { const el = byId(id); if (el) el.textContent = text; };

    function el(tag, cls = "", text = "") {
        const n = document.createElement(tag);
        if (cls) n.className = cls;
        if (text !== "") n.textContent = text;
        return n;
    }
    function pill(text, tone = "neutral") {
        const map = { ok: "diag-ok", warn: "diag-warn", crit: "diag-crit", info: "task-proto-tcp", neutral: "diag-neutral" };
        return el("span", "diag-pill " + (map[tone] || "diag-neutral"), text);
    }
    function kpiChip(label, value, tone = "") {
        const chip = el("span", "mod-kpi-chip" + (tone ? " is-" + tone : ""));
        chip.append(document.createTextNode(label + ": "), el("strong", "", String(value)));
        return chip;
    }

    // Standard W3C Gamepad button names (index 0..16)
    const STD_BUTTONS = [
        "A / ✕", "B / ○", "X / □", "Y / △",
        "LB / L1", "RB / R1", "LT / L2", "RT / R2",
        "View / Share", "Menu / Opt", "L3", "R3",
        "D-Up", "D-Down", "D-Left", "D-Right", "Guide / PS"
    ];
    // XInput bitmask -> STD_BUTTONS index
    const XINPUT_BITS = [
        [0x1000, 0], [0x2000, 1], [0x4000, 2], [0x8000, 3],
        [0x0100, 4], [0x0200, 5], [0x0020, 8], [0x0010, 9],
        [0x0040, 10], [0x0080, 11], [0x0001, 12], [0x0002, 13],
        [0x0004, 14], [0x0008, 15]
    ];

    let activeGamepadView = false;
    let rafId = null;
    let xinputTimer = null;
    let lastXInput = null;
    let selectedSlot = 0;

    // Circularity trails & diagnostics state
    const trails = { L: [], R: [] };
    const maxSectors = { L: new Float32Array(72), R: new Float32Array(72) };
    const peakTriggers = { L: 0, R: 0 };
    const prevPressed = new Map();
    const lastPressTime = new Map();
    const chatterCount = new Map();
    let lastPacketTime = 0;
    let lastPacketSig = "";
    const pollDeltas = [];
    let deadzonePct = 5;

    function resetDiagnostics() {
        trails.L.length = 0;
        trails.R.length = 0;
        maxSectors.L.fill(0);
        maxSectors.R.fill(0);
        peakTriggers.L = 0;
        peakTriggers.R = 0;
        chatterCount.clear();
        pollDeltas.length = 0;
        show("gp-status", "Reset stick trails, circularity error, trigger peaks & chatter counters.");
    }

    function drawStick(canvasId, x, y, trail, sectors, dz) {
        const canvas = byId(canvasId);
        if (!canvas) return { mag: 0, circErr: null };
        const ctx = canvas.getContext("2d");
        const w = canvas.width;
        const h = canvas.height;
        const cx = w / 2;
        const cy = h / 2;
        const r = w * 0.42;

        ctx.clearRect(0, 0, w, h);

        // Outer unit circle + crosshair
        ctx.strokeStyle = "rgba(148, 163, 184, 0.25)";
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.arc(cx, cy, r, 0, Math.PI * 2);
        ctx.stroke();

        ctx.beginPath();
        ctx.moveTo(cx - r, cy); ctx.lineTo(cx + r, cy);
        ctx.moveTo(cx, cy - r); ctx.lineTo(cx, cy + r);
        ctx.stroke();

        // Deadzone ring
        if (dz > 0) {
            ctx.fillStyle = "rgba(246, 224, 94, 0.08)";
            ctx.strokeStyle = "rgba(246, 224, 94, 0.45)";
            ctx.beginPath();
            ctx.arc(cx, cy, r * (dz / 100), 0, Math.PI * 2);
            ctx.fill();
            ctx.stroke();
        }

        // Record trail & circularity sectors
        const mag = Math.hypot(x, y);
        if (mag > 0.15) {
            trail.push([x, y]);
            if (trail.length > 360) trail.shift();
        }
        if (mag > 0.55) {
            let ang = Math.atan2(y, x);
            if (ang < 0) ang += Math.PI * 2;
            const bin = Math.min(71, Math.floor((ang / (Math.PI * 2)) * 72));
            if (mag > sectors[bin]) sectors[bin] = mag;
        }

        // Draw recorded trail
        if (trail.length > 1) {
            ctx.strokeStyle = "rgba(56, 189, 248, 0.48)";
            ctx.lineWidth = 1.5;
            ctx.beginPath();
            for (let i = 0; i < trail.length; i++) {
                const px = cx + trail[i][0] * r;
                const py = cy + trail[i][1] * r;
                if (i === 0) ctx.moveTo(px, py);
                else ctx.lineTo(px, py);
            }
            ctx.stroke();
        }

        // Stick vector & dot
        const px = cx + Math.max(-1.12, Math.min(1.12, x)) * r;
        const py = cy + Math.max(-1.12, Math.min(1.12, y)) * r;
        ctx.strokeStyle = "#38bdf8";
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.moveTo(cx, cy);
        ctx.lineTo(px, py);
        ctx.stroke();

        const isDrifting = mag > 0.05 && mag < 0.35;
        ctx.fillStyle = isDrifting ? "#f6e05e" : "#38bdf8";
        ctx.beginPath();
        ctx.arc(px, py, 5, 0, Math.PI * 2);
        ctx.fill();

        // Compute average circularity error over populated sectors (need >= 16 sectors)
        let pop = 0, errSum = 0;
        for (let i = 0; i < sectors.length; i++) {
            if (sectors[i] > 0.55) {
                pop++;
                errSum += Math.abs(sectors[i] - 1.0);
            }
        }
        const circErr = pop >= 16 ? (errSum / pop) * 100 : null;
        return { mag, circErr };
    }

    function readActiveInput() {
        // 1. Prefer Browser W3C Gamepad API (60fps, supports DualSense/DS4/Switch/HOTAS/Xbox)
        const pads = (navigator.getGamepads ? Array.from(navigator.getGamepads()) : []).filter(Boolean);
        const pad = pads[selectedSlot] || pads[0] || null;
        const xslot = lastXInput?.slots?.find((s) => s.slot === selectedSlot) || lastXInput?.slots?.[0] || null;

        if (pad) {
            const axes = pad.axes || [];
            const lx = axes[0] || 0;
            const ly = axes[1] || 0;
            const rx = axes[2] || 0;
            const ry = axes[3] || 0;
            const lt = pad.buttons?.[6]?.value ?? (xslot?.leftTrigger ?? 0);
            const rt = pad.buttons?.[7]?.value ?? (xslot?.rightTrigger ?? 0);
            const btns = (pad.buttons || []).map((b, i) => ({
                idx: i,
                label: STD_BUTTONS[i] || `Btn ${i + 1}`,
                pressed: Boolean(b?.pressed || (b?.value ?? 0) > 0.5)
            }));
            return {
                connected: true,
                name: pad.id || "HID Gamepad",
                source: xslot ? "W3C Gamepad + XInput" : "W3C Gamepad / HID",
                lx, ly, rx, ry, lt, rt, btns,
                batteryText: xslot ? `${xslot.batteryType} · ${xslot.batteryLevel}` : "HID / Browser API",
                xinputSlot: xslot ? xslot.slot : null,
                sig: `${lx.toFixed(3)},${ly.toFixed(3)},${rx.toFixed(3)},${ry.toFixed(3)},${lt.toFixed(2)},${rt.toFixed(2)},${btns.map((b) => b.pressed ? "1" : "0").join("")}`
            };
        }
        if (xslot) {
            const btns = STD_BUTTONS.map((label, i) => {
                let pressed = false;
                if (i === 6) pressed = xslot.leftTrigger > 0.15;
                else if (i === 7) pressed = xslot.rightTrigger > 0.15;
                else {
                    const pair = XINPUT_BITS.find(([, idx]) => idx === i);
                    if (pair) pressed = (xslot.buttons & pair[0]) !== 0;
                }
                return { idx: i, label, pressed };
            });
            return {
                connected: true,
                name: `XInput Controller (Slot ${xslot.slot + 1})`,
                source: `Native ${lastXInput?.xinputDll || "XInput"}`,
                lx: xslot.lx,
                ly: -xslot.ly, // XInput Y+ is up; invert for canvas Y+ down
                rx: xslot.rx,
                ry: -xslot.ry,
                lt: xslot.leftTrigger,
                rt: xslot.rightTrigger,
                btns,
                batteryText: `${xslot.batteryType} · ${xslot.batteryLevel}`,
                xinputSlot: xslot.slot,
                sig: `${xslot.packetNumber}`
            };
        }
        return {
            connected: false,
            name: "No Controller Active",
            source: "Standby — plug in or press any button on a wired/Bluetooth controller",
            lx: 0, ly: 0, rx: 0, ry: 0, lt: 0, rt: 0,
            btns: STD_BUTTONS.map((label, idx) => ({ idx, label, pressed: false })),
            batteryText: "—",
            xinputSlot: null,
            sig: ""
        };
    }

    let lastRenderKey = "";
    let xinputInFlight = false;
    let hidScanQueued = false;

    function updateFrame() {
        if (!activeGamepadView) return;
        rafId = requestAnimationFrame(updateFrame);
        if (document.hidden) return;
        const inp = readActiveInput();

        // Polling rate Hz measurement
        const now = performance.now();
        if (inp.connected && inp.sig && inp.sig !== lastPacketSig) {
            if (lastPacketTime > 0) {
                const dt = now - lastPacketTime;
                if (dt > 0.5 && dt < 250) {
                    pollDeltas.push(dt);
                    if (pollDeltas.length > 40) pollDeltas.shift();
                }
            }
            lastPacketTime = now;
            lastPacketSig = inp.sig;
        }
        const renderKey = `${inp.connected ? 1 : 0}|${inp.name}|${inp.source}|${inp.batteryText}|${inp.sig}|${deadzonePct}|${trails.L.length}|${trails.R.length}`;
        if (renderKey === lastRenderKey) return;
        lastRenderKey = renderKey;

        const avgDt = pollDeltas.length ? pollDeltas.reduce((a, b) => a + b, 0) / pollDeltas.length : 0;
        const hz = avgDt > 0 ? Math.round(1000 / avgDt) : 0;

        const lRes = drawStick("gp-canvas-l", inp.lx, inp.ly, trails.L, maxSectors.L, deadzonePct);
        const rRes = drawStick("gp-canvas-r", inp.rx, inp.ry, trails.R, maxSectors.R, deadzonePct);

        if (inp.lt > peakTriggers.L) peakTriggers.L = inp.lt;
        if (inp.rt > peakTriggers.R) peakTriggers.R = inp.rt;

        const lDrift = lRes.mag > 0.05 && lRes.mag < 0.35;
        const rDrift = rRes.mag > 0.05 && rRes.mag < 0.35;
        const recDz = Math.min(25, Math.max(5, Math.ceil(Math.max(lRes.mag, rRes.mag) * 100) + 2));

        show("gp-active-name", inp.name);
        show("gp-active-sub", `${inp.source} · Battery: ${inp.batteryText}`);

        const kpi = byId("gp-kpi");
        if (kpi) {
            const totalChatter = Array.from(chatterCount.values()).reduce((a, b) => a + b, 0);
            kpi.replaceChildren(
                kpiChip("Status", inp.connected ? "Connected" : "Waiting", inp.connected ? "ok" : ""),
                kpiChip("Poll Rate", hz ? `${hz} Hz (${avgDt.toFixed(1)}ms)` : "Move stick", hz >= 120 ? "ok" : ""),
                kpiChip("Stick Drift", (lDrift || rDrift) ? "Detected" : "Clean", (lDrift || rDrift) ? "warn" : "ok"),
                kpiChip("Rec. Deadzone", inp.connected ? `${recDz}%` : "5%"),
                kpiChip("Btn Chatter", totalChatter, totalChatter > 0 ? "warn" : "ok")
            );
        }

        show("gp-l-xy", `X: ${inp.lx.toFixed(3)}  Y: ${inp.ly.toFixed(3)}`);
        show("gp-l-mag", `Offset: ${(lRes.mag * 100).toFixed(1)}%${lDrift ? " ⚠ DRIFT" : ""}`);
        show("gp-l-circ", `Circularity Err: ${lRes.circErr != null ? lRes.circErr.toFixed(1) + "%" : "Rotate 360°"}`);

        show("gp-r-xy", `X: ${inp.rx.toFixed(3)}  Y: ${inp.ry.toFixed(3)}`);
        show("gp-r-mag", `Offset: ${(rRes.mag * 100).toFixed(1)}%${rDrift ? " ⚠ DRIFT" : ""}`);
        show("gp-r-circ", `Circularity Err: ${rRes.circErr != null ? rRes.circErr.toFixed(1) + "%" : "Rotate 360°"}`);

        const ltBar = byId("gp-lt-fill");
        const rtBar = byId("gp-rt-fill");
        if (ltBar) ltBar.style.width = `${Math.round(inp.lt * 100)}%`;
        if (rtBar) rtBar.style.width = `${Math.round(inp.rt * 100)}%`;
        show("gp-lt-val", `${Math.round(inp.lt * 100)}% (Peak ${Math.round(peakTriggers.L * 100)}%)`);
        show("gp-rt-val", `${Math.round(inp.rt * 100)}% (Peak ${Math.round(peakTriggers.R * 100)}%)`);

        // Button matrix + chatter detection
        const grid = byId("gp-buttons-grid");
        if (grid) {
            if (grid.childElementCount !== inp.btns.length) {
                grid.replaceChildren(...inp.btns.map((b) => {
                    const node = el("div", "gp-btn-pill", b.label);
                    node.dataset.btnIdx = String(b.idx);
                    return node;
                }));
            }
            for (let i = 0; i < inp.btns.length; i++) {
                const b = inp.btns[i];
                const was = prevPressed.get(b.idx) || false;
                if (b.pressed && !was) {
                    const prevT = lastPressTime.get(b.idx) || 0;
                    if (prevT > 0 && now - prevT < 35) {
                        chatterCount.set(b.idx, (chatterCount.get(b.idx) || 0) + 1);
                    }
                    lastPressTime.set(b.idx, now);
                }
                prevPressed.set(b.idx, b.pressed);
                const node = grid.children[i];
                if (node) {
                    node.classList.toggle("is-pressed", b.pressed);
                    node.classList.toggle("is-chatter", (chatterCount.get(b.idx) || 0) > 0);
                }
            }
        }

        // Automated diagnostics summary
        const diagEl = byId("gp-diag-findings");
        if (diagEl) {
            const notes = [];
            if (!inp.connected) {
                notes.push("Connect a controller via USB or Bluetooth and press any button to start live diagnostics.");
            } else {
                if (lDrift) notes.push(`⚠ Left Stick resting drift (${(lRes.mag * 100).toFixed(1)}%) — try Windows Calibration (joy.cpl) or raise in-game deadzone to ${recDz}%.`);
                if (rDrift) notes.push(`⚠ Right Stick resting drift (${(rRes.mag * 100).toFixed(1)}%) — try Windows Calibration (joy.cpl) or raise in-game deadzone to ${recDz}%.`);
                if (lRes.circErr != null && lRes.circErr > 12) notes.push(`⚠ Left Stick high circularity error (${lRes.circErr.toFixed(1)}%) — worn potentiometer or outer gate.`);
                if (rRes.circErr != null && rRes.circErr > 12) notes.push(`⚠ Right Stick high circularity error (${rRes.circErr.toFixed(1)}%) — worn potentiometer or outer gate.`);
                if (peakTriggers.L > 0.1 && peakTriggers.L < 0.95) notes.push(`⚠ Left Trigger only reached ${Math.round(peakTriggers.L * 100)}% max travel.`);
                if (peakTriggers.R > 0.1 && peakTriggers.R < 0.95) notes.push(`⚠ Right Trigger only reached ${Math.round(peakTriggers.R * 100)}% max travel.`);
                for (const [idx, cnt] of chatterCount.entries()) {
                    notes.push(`⚠ Switch chatter on ${STD_BUTTONS[idx] || "Btn " + (idx + 1)} (${cnt} rapid double-fires < 35ms).`);
                }
                if (!notes.length) notes.push("✅ No stick drift, trigger travel issues, or button chatter detected so far. Rotate both sticks 360° and squeeze both triggers to complete full check.");
            }
            diagEl.textContent = notes.join("\n");
        }
    }

    async function pollXInputBackend(includeHid = false) {
        hidScanQueued ||= includeHid;
        if (document.hidden || xinputInFlight) return;
        const scanHid = hidScanQueued;
        hidScanQueued = false;
        xinputInFlight = true;
        try {
            lastXInput = await invoke("gamepad_snapshot", { includeHid: scanHid });
            if (scanHid && lastXInput?.hidControllers) {
                const hidBox = byId("gp-hid-list");
                if (hidBox) {
                    hidBox.replaceChildren();
                    if (!lastXInput.hidControllers.length) {
                        hidBox.append(el("span", "mod-card-sub", "No dedicated HID gamepads reported on USB/Bluetooth."));
                    } else {
                        for (const c of lastXInput.hidControllers) {
                            hidBox.append(pill(`🎮 ${c.name} (${c.transport})`, "info"));
                        }
                    }
                }
            }
        } catch { /* ignore */ } finally {
            xinputInFlight = false;
            if (activeGamepadView && hidScanQueued) void pollXInputBackend();
        }
    }

    function setGamepadVisible(vis) {
        activeGamepadView = Boolean(vis);
        lastRenderKey = "";
        if (rafId) { cancelAnimationFrame(rafId); rafId = null; }
        if (xinputTimer) { clearInterval(xinputTimer); xinputTimer = null; }
        if (activeGamepadView) {
            void pollXInputBackend(true);
            xinputTimer = setInterval(() => { if (activeGamepadView && !document.hidden) void pollXInputBackend(false); }, 150);
            rafId = requestAnimationFrame(updateFrame);
        }
    }

    // Wire Gamepad Lab buttons
    byId("gp-slot-select")?.addEventListener("change", (ev) => {
        selectedSlot = Number(ev.currentTarget.value) || 0;
        resetDiagnostics();
    });
    byId("gp-dz-slider")?.addEventListener("input", (ev) => {
        deadzonePct = Number(ev.currentTarget.value) || 0;
        show("gp-dz-val", `${deadzonePct}%`);
    });
    byId("gp-reset-btn")?.addEventListener("click", resetDiagnostics);
    byId("gp-rescan-btn")?.addEventListener("click", () => {
        void pollXInputBackend(true);
        toast("Refreshing XInput & HID controllers…", "info");
    });

    async function runGpAction(action) {
        try {
            const msg = await invoke("gamepad_action", { action });
            show("gp-status", msg);
            toast(msg, "ok");
        } catch (err) {
            show("gp-status", String(err));
            toast(String(err), "crit");
        }
    }

    byId("gp-rumble-left")?.addEventListener("click", () => {
        const l = Number(byId("gp-rumble-l-pct")?.value || 80);
        void runGpAction({ kind: "rumble", slot: selectedSlot, left_pct: l, right_pct: 0, duration_ms: 700 });
    });
    byId("gp-rumble-right")?.addEventListener("click", () => {
        const r = Number(byId("gp-rumble-r-pct")?.value || 80);
        void runGpAction({ kind: "rumble", slot: selectedSlot, left_pct: 0, right_pct: r, duration_ms: 700 });
    });
    byId("gp-rumble-both")?.addEventListener("click", () => {
        const l = Number(byId("gp-rumble-l-pct")?.value || 80);
        const r = Number(byId("gp-rumble-r-pct")?.value || 80);
        void runGpAction({ kind: "rumble", slot: selectedSlot, left_pct: l, right_pct: r, duration_ms: 900 });
    });
    byId("gp-rumble-stop")?.addEventListener("click", () => void runGpAction({ kind: "stop_all_rumble" }));
    byId("gp-open-joycpl")?.addEventListener("click", () => void runGpAction({ kind: "open_joy_cpl" }));
    byId("gp-open-bt")?.addEventListener("click", () => void runGpAction({ kind: "open_bluetooth_settings" }));
    byId("gp-restart-bt")?.addEventListener("click", () => void runGpAction({ kind: "restart_bluetooth_service" }));

    // =========================================================================
    // 2. GAMING & WIRELESS DEVICE MANAGER (Controllers, Earbuds, Phones, Peripherals)
    // =========================================================================
    let gamingDevicesData = null;
    let gdFilter = "all";

    function catIcon(cat) {
        if (cat === "controller") return "🎮";
        if (cat === "audio") return "🎧";
        if (cat === "phone") return "📱";
        if (cat === "peripheral") return "🖱️";
        return "📡";
    }

    function renderGamingDevices() {
        const grid = byId("gd-devices-grid");
        if (!grid || !gamingDevicesData) return;
        const d = gamingDevicesData;
        const kpi = byId("gd-kpi");
        if (kpi) {
            kpi.replaceChildren(
                kpiChip("Total Devices", d.total),
                kpiChip("Controllers", d.controllersCount, d.controllersCount ? "ok" : ""),
                kpiChip("Earbuds / Audio", d.audioCount, d.audioCount ? "ok" : ""),
                kpiChip("Phones", d.phonesCount),
                kpiChip("Issues", d.issuesCount, d.issuesCount ? "crit" : "ok")
            );
        }
        const q = (byId("gd-search")?.value || "").trim().toLowerCase();
        const filtered = d.devices.filter((dev) => {
            if (gdFilter !== "all" && dev.category !== gdFilter) return false;
            return !q || dev.name.toLowerCase().includes(q) || dev.manufacturer.toLowerCase().includes(q) || dev.connection.toLowerCase().includes(q);
        });
        show("gd-status", `Showing ${filtered.length} of ${d.total} gaming, audio & wireless devices.`);
        grid.replaceChildren();
        if (!filtered.length) {
            grid.append(el("div", "mod-card", "No matching controllers, wireless earbuds, phones, or gaming peripherals found. Click Refresh after pairing or plugging in a device."));
            return;
        }
        for (const dev of filtered) {
            const card = el("div", "mod-card" + (dev.isDefaultAudio ? " is-active" : ""));
            const head = el("div", "mod-card-head");
            const badges = el("span", "panel-actions");
            badges.append(pill(dev.connection, "info"));
            if (dev.isDefaultAudio) badges.append(pill("DEFAULT AUDIO", "ok"));
            if (dev.hasIssue) badges.append(pill("⚠ ISSUE", "crit"));
            head.append(el("strong", "", `${catIcon(dev.category)} ${dev.name}`), badges);
            card.append(
                head,
                el("div", "mod-card-sub", `${dev.manufacturer} · ${dev.status}`)
            );
            if (dev.batteryPercent != null) {
                const batRow = el("div", "mod-card-sub", `🔋 Battery: ${dev.batteryPercent}%`);
                const bar = el("div", "gp-bat-bar");
                const fill = el("div", "gp-bat-fill" + (dev.batteryPercent <= 15 ? " is-low" : dev.batteryPercent <= 35 ? " is-warn" : ""));
                fill.style.width = `${Math.max(4, Math.min(100, dev.batteryPercent))}%`;
                bar.append(fill);
                card.append(batRow, bar);
            }
            if (dev.issueDetail) {
                card.append(el("div", "mod-card-sub", `⚠ ${dev.issueDetail}`));
            }
            const acts = el("div", "panel-actions");
            if (dev.category === "controller") {
                const testBtn = el("button", "console-clear-btn btn-accent-action", "🎮 Test in Gamepad Lab");
                testBtn.type = "button";
                testBtn.addEventListener("click", () => {
                    if (dev.xinputSlot != null) {
                        selectedSlot = dev.xinputSlot;
                        const sel = byId("gp-slot-select");
                        if (sel) sel.value = String(dev.xinputSlot);
                    }
                    void window.cwApp?.selectView?.("gamepad");
                });
                acts.append(testBtn);
            }
            if (dev.audioEndpointId && !dev.isDefaultAudio) {
                const setBtn = el("button", "console-clear-btn btn-accent-action", "🔊 Set Default Output");
                setBtn.type = "button";
                setBtn.addEventListener("click", async () => {
                    try {
                        const msg = await invoke("gamepad_action", { action: { kind: "set_default_audio", endpoint_id: dev.audioEndpointId } });
                        toast(msg, "ok");
                        await loadGamingDevices();
                    } catch (err) { toast(String(err), "crit"); }
                });
                acts.append(setBtn);
            }
            if (dev.category === "phone") {
                const plBtn = el("button", "console-clear-btn btn-accent-action", "📱 Open Phone Link");
                plBtn.type = "button";
                plBtn.addEventListener("click", () => void runGpAction({ kind: "open_phone_link" }));
                acts.append(plBtn);
            }
            if (acts.childElementCount > 0) card.append(acts);
            grid.append(card);
        }
    }

    let gamingDevicesInFlight = false;
    async function loadGamingDevices() {
        if (gamingDevicesInFlight) return;
        gamingDevicesInFlight = true;
        show("gd-status", "Scanning wired & wireless controllers, gaming peripherals, earbuds & phones…");
        try {
            gamingDevicesData = await invoke("gaming_devices_snapshot");
            renderGamingDevices();
        } catch (err) {
            show("gd-status", String(err));
        } finally {
            gamingDevicesInFlight = false;
        }
    }

    byId("gd-refresh-btn")?.addEventListener("click", () => void loadGamingDevices());
    byId("gd-search")?.addEventListener("input", renderGamingDevices);
    for (const btn of document.querySelectorAll("[data-gd-filter]")) {
        btn.addEventListener("click", () => {
            gdFilter = btn.dataset.gdFilter || "all";
            for (const b of document.querySelectorAll("[data-gd-filter]")) b.classList.toggle("active", b === btn);
            renderGamingDevices();
        });
    }
    byId("gd-open-bt")?.addEventListener("click", () => void runGpAction({ kind: "open_bluetooth_settings" }));
    byId("gd-open-sound")?.addEventListener("click", () => void runGpAction({ kind: "open_sound_settings" }));
    byId("gd-open-phonelink")?.addEventListener("click", () => void runGpAction({ kind: "open_phone_link" }));
    byId("gd-open-devmgmt")?.addEventListener("click", () => void runGpAction({ kind: "open_device_manager" }));
    byId("gd-restart-bt")?.addEventListener("click", () => void runGpAction({ kind: "restart_bluetooth_service" }));

    return {
        showGamepad(vis) { setGamepadVisible(vis); },
        loadGamingDevices() { return loadGamingDevices(); }
    };
}
