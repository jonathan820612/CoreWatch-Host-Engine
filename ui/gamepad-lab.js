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
    const inputLab = typeof createInputLab === "function" ? createInputLab(invoke) : null;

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

    // Software calibration & ViGEmBus virtual controller profile (XInput Y+ up for centers)
    const cal = {
        leftDeadzonePct: 6,
        rightDeadzonePct: 6,
        leftCenterX: 0,
        leftCenterY: 0,
        rightCenterX: 0,
        rightCenterY: 0,
        ltMinPct: 0,
        ltMaxPct: 100,
        rtMinPct: 0,
        rtMaxPct: 100,
        antiDeadzonePct: 0,
        debounceMs: 30
    };
    let vigemStatus = null;

    function confirmAction(title, message, label = "Confirm") {
        if (typeof confirmDashboardAction === "function") {
            return confirmDashboardAction(title, message, label);
        }
        return Promise.resolve(window.confirm(`${title}\n\n${message}`));
    }

    function formatMac(hex) {
        const clean = String(hex || "").replace(/[^0-9A-Fa-f]/g, "").toUpperCase();
        if (clean.length !== 12) return clean;
        return clean.match(/.{1,2}/g).join(":");
    }

    function correctTriggerPreview(val01, minPct, maxPct) {
        const lo = Math.min(90, Math.max(0, minPct)) / 100;
        const hi = Math.max(lo + 0.05, Math.min(100, Math.max(10, maxPct)) / 100);
        return Math.max(0, Math.min(1, (val01 - lo) / (hi - lo)));
    }

    function correctStickMagPreview(canvasX, canvasY, cx, cyXinput, dzPct, adzPct) {
        const dx = Math.max(-1, Math.min(1, canvasX - cx));
        const dy = Math.max(-1, Math.min(1, (-canvasY) - cyXinput));
        const mag = Math.hypot(dx, dy);
        const dz = Math.max(0, Math.min(0.45, dzPct / 100));
        if (mag <= dz || mag < 1e-6) return 0;
        const norm = Math.max(0, Math.min(1, (mag - dz) / (1 - dz)));
        const adz = Math.max(0, Math.min(0.30, adzPct / 100));
        return Math.max(0, Math.min(1, adz + norm * (1 - adz)));
    }

    function buildCorrectionProfile() {
        return {
            sourceSlot: selectedSlot,
            leftDeadzonePct: cal.leftDeadzonePct,
            rightDeadzonePct: cal.rightDeadzonePct,
            leftCenterX: cal.leftCenterX,
            leftCenterY: cal.leftCenterY,
            rightCenterX: cal.rightCenterX,
            rightCenterY: cal.rightCenterY,
            ltMinPct: cal.ltMinPct,
            ltMaxPct: cal.ltMaxPct,
            rtMinPct: cal.rtMinPct,
            rtMaxPct: cal.rtMaxPct,
            debounceMs: cal.debounceMs,
            antiDeadzonePct: cal.antiDeadzonePct
        };
    }

    function syncCalControls() {
        const setVal = (id, v) => { const n = byId(id); if (n) n.value = String(v); };
        setVal("gp-cal-ldz", cal.leftDeadzonePct);
        setVal("gp-cal-rdz", cal.rightDeadzonePct);
        setVal("gp-cal-lt-min", cal.ltMinPct);
        setVal("gp-cal-lt-max", cal.ltMaxPct);
        setVal("gp-cal-rt-min", cal.rtMinPct);
        setVal("gp-cal-rt-max", cal.rtMaxPct);
        setVal("gp-cal-adz", cal.antiDeadzonePct);
        setVal("gp-cal-debounce", cal.debounceMs);
        show("gp-cal-ldz-val", `${cal.leftDeadzonePct}%`);
        show("gp-cal-rdz-val", `${cal.rightDeadzonePct}%`);
        show("gp-cal-lt-range-val", `${cal.ltMinPct}% – ${cal.ltMaxPct}%`);
        show("gp-cal-rt-range-val", `${cal.rtMinPct}% – ${cal.rtMaxPct}%`);
        show("gp-cal-adz-val", `${cal.antiDeadzonePct}%`);
        show("gp-cal-debounce-val", `${cal.debounceMs} ms`);
        show(
            "gp-cal-centers",
            `Resting bias: L(${cal.leftCenterX.toFixed(2)}, ${cal.leftCenterY.toFixed(2)}) · R(${cal.rightCenterX.toFixed(2)}, ${cal.rightCenterY.toFixed(2)})`
        );
        lastRenderKey = "";
    }

    function setPreviewChip(id, label, text, tone = "") {
        const node = byId(id);
        if (!node) return;
        node.className = "mod-kpi-chip" + (tone ? " is-" + tone : "");
        node.replaceChildren(document.createTextNode(label + ": "), el("strong", "", text));
    }

    function renderVigemStatus(st) {
        vigemStatus = st;
        const badge = byId("gp-vigem-badge");
        if (badge) {
            if (st?.active) {
                badge.className = "diag-pill diag-ok";
                badge.textContent = `ACTIVE · Virtual Slot ${(st.virtualSlot ?? 1) + 1}`;
            } else if (st?.vigemInstalled) {
                badge.className = "diag-pill task-proto-tcp";
                badge.textContent = "ViGEmBus Ready";
            } else {
                badge.className = "diag-pill diag-warn";
                badge.textContent = "ViGEmBus Not Installed";
            }
        }
        show("gp-vigem-msg", st?.message || "System-wide virtual Xbox 360 bridge standby.");
        const startBtn = byId("gp-vigem-start");
        const updBtn = byId("gp-vigem-update");
        const stopBtn = byId("gp-vigem-stop");
        const instBtn = byId("gp-vigem-install");
        if (startBtn) startBtn.disabled = !st?.vigemInstalled;
        if (updBtn) updBtn.disabled = !st?.active;
        if (stopBtn) stopBtn.disabled = !st?.active;
        if (instBtn) instBtn.hidden = Boolean(st?.vigemInstalled);
    }

    async function refreshVigemStatus() {
        try {
            const st = await invoke("gamepad_vigem_status");
            renderVigemStatus(st);
        } catch (err) {
            show("gp-vigem-msg", String(err));
        }
    }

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
        if (!activeGamepadView || document.hidden) {
            rafId = null;
            return;
        }
        rafId = requestAnimationFrame(updateFrame);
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
        const calKey = `${cal.leftDeadzonePct},${cal.rightDeadzonePct},${cal.leftCenterX},${cal.leftCenterY},${cal.rightCenterX},${cal.rightCenterY},${cal.ltMinPct},${cal.ltMaxPct},${cal.rtMinPct},${cal.rtMaxPct},${cal.antiDeadzonePct}`;
        const renderKey = `${inp.connected ? 1 : 0}|${inp.name}|${inp.source}|${inp.batteryText}|${inp.sig}|${deadzonePct}|${trails.L.length}|${trails.R.length}|${calKey}`;
        if (renderKey === lastRenderKey) return;
        lastRenderKey = renderKey;

        const avgDt = pollDeltas.length ? pollDeltas.reduce((a, b) => a + b, 0) / pollDeltas.length : 0;
        const hz = avgDt > 0 ? Math.round(1000 / avgDt) : 0;

        inputLab?.updateGamepadVisual?.(inp);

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

        // Live Raw -> Corrected Software Preview (matches Rust ViGEmBus correction math 1:1)
        const fixedLt = Math.round(correctTriggerPreview(inp.lt, cal.ltMinPct, cal.ltMaxPct) * 100);
        const fixedRt = Math.round(correctTriggerPreview(inp.rt, cal.rtMinPct, cal.rtMaxPct) * 100);
        const fixedLs = correctStickMagPreview(inp.lx, inp.ly, cal.leftCenterX, cal.leftCenterY, cal.leftDeadzonePct, cal.antiDeadzonePct) * 100;
        const fixedRs = correctStickMagPreview(inp.rx, inp.ry, cal.rightCenterX, cal.rightCenterY, cal.rightDeadzonePct, cal.antiDeadzonePct) * 100;
        setPreviewChip("gp-prev-lt", "LT", `${Math.round(inp.lt * 100)}% → ${fixedLt}%`, fixedLt >= 98 ? "ok" : "");
        setPreviewChip("gp-prev-rt", "RT", `${Math.round(inp.rt * 100)}% → ${fixedRt}%`, fixedRt >= 98 ? "ok" : "");
        setPreviewChip("gp-prev-ls", "LS", `${(lRes.mag * 100).toFixed(1)}% → ${fixedLs.toFixed(1)}%`, lDrift && fixedLs === 0 ? "ok" : "");
        setPreviewChip("gp-prev-rs", "RS", `${(rRes.mag * 100).toFixed(1)}% → ${fixedRs.toFixed(1)}%`, rDrift && fixedRs === 0 ? "ok" : "");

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
                const vpSelect = byId("gp-cal-vidpid");
                const prevVp = vpSelect?.value || "";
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
                if (vpSelect) {
                    const seenVp = new Set();
                    vpSelect.replaceChildren();
                    for (const c of lastXInput.hidControllers) {
                        if (!c.vid || !c.pid || c.vid === "0000" || c.pid === "0000") continue;
                        const vp = `VID_${String(c.vid).toUpperCase()}&PID_${String(c.pid).toUpperCase()}`;
                        if (seenVp.has(vp)) continue;
                        seenVp.add(vp);
                        const opt = el("option", "", `${c.name} (${vp})`);
                        opt.value = vp;
                        vpSelect.append(opt);
                    }
                    if (!seenVp.size) {
                        const opt = el("option", "", "No USB/BT HID VID/PID detected (Rescan HID)");
                        opt.value = "";
                        vpSelect.append(opt);
                    } else if (prevVp && seenVp.has(prevVp)) {
                        vpSelect.value = prevVp;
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
        inputLab?.setVisible?.(activeGamepadView && !document.hidden);
        if (activeGamepadView && !document.hidden) {
            void pollXInputBackend(true);
            void refreshVigemStatus();
            xinputTimer = setInterval(() => { if (activeGamepadView && !document.hidden) void pollXInputBackend(false); }, 150);
            rafId = requestAnimationFrame(updateFrame);
        }
    }
    document.addEventListener("visibilitychange", () => {
        if (!activeGamepadView) return;
        if (document.hidden) {
            if (rafId) { cancelAnimationFrame(rafId); rafId = null; }
            if (xinputTimer) { clearInterval(xinputTimer); xinputTimer = null; }
            inputLab?.setVisible?.(false);
        } else {
            setGamepadVisible(true);
        }
    });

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

    // Wire Software Calibration & ViGEmBus Bridge controls
    function bindRange(id, setter) {
        byId(id)?.addEventListener("input", (ev) => {
            setter(Number(ev.currentTarget.value) || 0);
            syncCalControls();
        });
    }
    bindRange("gp-cal-ldz", (v) => { cal.leftDeadzonePct = v; });
    bindRange("gp-cal-rdz", (v) => { cal.rightDeadzonePct = v; });
    bindRange("gp-cal-lt-min", (v) => {
        cal.ltMinPct = v;
        if (cal.ltMaxPct < v + 10) cal.ltMaxPct = Math.min(100, v + 10);
    });
    bindRange("gp-cal-lt-max", (v) => {
        cal.ltMaxPct = v;
        if (cal.ltMinPct > v - 10) cal.ltMinPct = Math.max(0, v - 10);
    });
    bindRange("gp-cal-rt-min", (v) => {
        cal.rtMinPct = v;
        if (cal.rtMaxPct < v + 10) cal.rtMaxPct = Math.min(100, v + 10);
    });
    bindRange("gp-cal-rt-max", (v) => {
        cal.rtMaxPct = v;
        if (cal.rtMinPct > v - 10) cal.rtMinPct = Math.max(0, v - 10);
    });
    bindRange("gp-cal-adz", (v) => { cal.antiDeadzonePct = v; });
    bindRange("gp-cal-debounce", (v) => { cal.debounceMs = v; });

    byId("gp-cal-autofill")?.addEventListener("click", async () => {
        const inp = readActiveInput();
        const notes = [];
        if (inp.connected) {
            const lMag = Math.hypot(inp.lx, inp.ly);
            const rMag = Math.hypot(inp.rx, inp.ry);
            if (lMag < 0.45) {
                cal.leftCenterX = Number(inp.lx.toFixed(3));
                cal.leftCenterY = Number((-inp.ly).toFixed(3));
                cal.leftDeadzonePct = Math.max(6, Math.min(35, Math.ceil(lMag * 100) + 3));
                notes.push(`LS center & ${cal.leftDeadzonePct}% DZ`);
            }
            if (rMag < 0.45) {
                cal.rightCenterX = Number(inp.rx.toFixed(3));
                cal.rightCenterY = Number((-inp.ry).toFixed(3));
                cal.rightDeadzonePct = Math.max(6, Math.min(35, Math.ceil(rMag * 100) + 3));
                notes.push(`RS center & ${cal.rightDeadzonePct}% DZ`);
            }
        }
        if (peakTriggers.L >= 0.20 && peakTriggers.L < 0.96) {
            cal.ltMaxPct = Math.max(20, Math.min(100, Math.round(peakTriggers.L * 100) - 3));
            notes.push(`LT max ${cal.ltMaxPct}%`);
        }
        if (peakTriggers.R >= 0.20 && peakTriggers.R < 0.96) {
            cal.rtMaxPct = Math.max(20, Math.min(100, Math.round(peakTriggers.R * 100) - 3));
            notes.push(`RT max ${cal.rtMaxPct}%`);
        }
        syncCalControls();
        if (vigemStatus?.active) {
            try {
                const st = await invoke("gamepad_vigem_update", { profile: buildCorrectionProfile() });
                renderVigemStatus(st);
                notes.push("applied live to Virtual Bridge");
            } catch (err) { toast(String(err), "crit"); }
        }
        const summary = notes.length
            ? `Auto-filled calibration: ${notes.join(", ")}.`
            : "Squeeze both triggers fully and release both sticks first so drift & peak travel can be measured.";
        show("gp-status", summary);
        toast(summary, notes.length ? "ok" : "info");
    });

    byId("gp-cal-reset-sliders")?.addEventListener("click", () => {
        cal.leftDeadzonePct = 6;
        cal.rightDeadzonePct = 6;
        cal.leftCenterX = 0;
        cal.leftCenterY = 0;
        cal.rightCenterX = 0;
        cal.rightCenterY = 0;
        cal.ltMinPct = 0;
        cal.ltMaxPct = 100;
        cal.rtMinPct = 0;
        cal.rtMaxPct = 100;
        cal.antiDeadzonePct = 0;
        cal.debounceMs = 30;
        syncCalControls();
        toast("Reset software correction values to defaults.", "info");
    });

    byId("gp-vigem-start")?.addEventListener("click", async () => {
        try {
            const st = await invoke("gamepad_vigem_start", { profile: buildCorrectionProfile() });
            renderVigemStatus(st);
            show("gp-status", st.message);
            toast(st.message, "ok");
        } catch (err) {
            show("gp-vigem-msg", String(err));
            toast(String(err), "crit");
        }
    });
    byId("gp-vigem-update")?.addEventListener("click", async () => {
        try {
            const st = await invoke("gamepad_vigem_update", { profile: buildCorrectionProfile() });
            renderVigemStatus(st);
            toast("Updated live Virtual Xbox 360 correction curve.", "ok");
        } catch (err) {
            toast(String(err), "crit");
        }
    });
    byId("gp-vigem-stop")?.addEventListener("click", async () => {
        try {
            const st = await invoke("gamepad_vigem_stop");
            renderVigemStatus(st);
            show("gp-status", st.message);
            toast(st.message, "info");
        } catch (err) {
            toast(String(err), "crit");
        }
    });
    byId("gp-vigem-install")?.addEventListener("click", () => void runGpAction({ kind: "open_vigem_install" }));

    byId("gp-win-cal-write")?.addEventListener("click", () => {
        const vidPid = byId("gp-cal-vidpid")?.value || "";
        if (!vidPid) {
            toast("No HID controller VID/PID selected. Plug in or connect a controller and click Rescan HID.", "warn");
            return;
        }
        void runGpAction({
            kind: "write_windows_calibration",
            vid_pid: vidPid,
            lt_max_pct: cal.ltMaxPct,
            rt_max_pct: cal.rtMaxPct,
            lx_center: cal.leftCenterX,
            ly_center: -cal.leftCenterY,
            rx_center: cal.rightCenterX,
            ry_center: -cal.rightCenterY
        });
    });
    byId("gp-win-cal-reset")?.addEventListener("click", async () => {
        const vidPid = byId("gp-cal-vidpid")?.value || null;
        const target = vidPid || "ALL DirectInput controllers";
        if (!(await confirmAction("Reset Windows Calibration?", `Delete custom Windows DirectInput calibration entries for ${target} and restore factory defaults?`, "Reset"))) {
            return;
        }
        void runGpAction({ kind: "reset_windows_calibration", vid_pid: vidPid });
    });
    byId("gp-usb-power-fix")?.addEventListener("click", () => void runGpAction({ kind: "disable_gamepad_power_saving" }));
    byId("gp-open-steam")?.addEventListener("click", () => void runGpAction({ kind: "open_steam_controller" }));
    byId("gp-open-xbox")?.addEventListener("click", () => void runGpAction({ kind: "open_xbox_accessories" }));
    syncCalControls();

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

    async function runGdAction(action, reloadAfter = false) {
        try {
            const msg = await invoke("gamepad_action", { action });
            show("gd-status", msg);
            toast(msg, "ok");
            if (reloadAfter) await loadGamingDevices();
        } catch (err) {
            show("gd-status", String(err));
            toast(String(err), "crit");
        }
    }

    function renderBluetoothAdapters(adapters) {
        const grid = byId("gd-bt-adapters-grid");
        const countPill = byId("gd-bt-adapters-count");
        if (countPill) {
            countPill.textContent = `${adapters.length} radio${adapters.length === 1 ? "" : "s"}`;
            countPill.className = "diag-pill " + (adapters.some((a) => a.hasIssue) ? "diag-warn" : adapters.length ? "diag-ok" : "diag-neutral");
        }
        if (!grid) return;
        grid.replaceChildren();
        if (!adapters.length) {
            grid.append(el("div", "mod-card-sub", "No onboard or USB Bluetooth radio adapters detected. Plug in a Bluetooth dongle and click Scan Hardware."));
            return;
        }
        for (const ad of adapters) {
            const card = el("div", "mod-card" + (ad.enabled ? " is-active" : ""));
            const head = el("div", "mod-card-head");
            const badges = el("span", "panel-actions");
            if (ad.hasIssue) badges.append(pill(`⚠ CODE ${ad.errorCode}`, "crit"));
            else if (ad.enabled) badges.append(pill("ENABLED", "ok"));
            else badges.append(pill("DISABLED", "warn"));
            head.append(el("strong", "", `📡 ${ad.name}`), badges);
            card.append(
                head,
                el("div", "mod-card-sub", `${ad.manufacturer} · ${ad.status}`),
                el("div", "gd-adapter-id", ad.instanceId)
            );
            const acts = el("div", "panel-actions");
            if (ad.enabled) {
                const disBtn = el("button", "console-clear-btn", "⏸ Disable");
                disBtn.type = "button";
                disBtn.addEventListener("click", async () => {
                    if (!(await confirmAction(`Disable ${ad.name}?`, "Bluetooth devices paired to this radio will temporarily disconnect until you re-enable it.", "Disable"))) return;
                    await runGdAction({ kind: "set_bluetooth_adapter", instance_id: ad.instanceId, op: "disable" }, true);
                });
                const rstBtn = el("button", "console-clear-btn", "🔄 Restart");
                rstBtn.type = "button";
                rstBtn.addEventListener("click", () => void runGdAction({ kind: "set_bluetooth_adapter", instance_id: ad.instanceId, op: "restart" }, true));
                acts.append(disBtn, rstBtn);
            } else {
                const enBtn = el("button", "console-clear-btn btn-accent-action", "▶ Enable");
                enBtn.type = "button";
                enBtn.addEventListener("click", () => void runGdAction({ kind: "set_bluetooth_adapter", instance_id: ad.instanceId, op: "enable" }, true));
                acts.append(enBtn);
            }
            const rmBtn = el("button", "console-clear-btn btn-danger", "🗑 Remove");
            rmBtn.type = "button";
            rmBtn.addEventListener("click", async () => {
                if (!(await confirmAction(`Remove ${ad.name}?`, "Removes this Bluetooth adapter device node from Windows PnP (use Scan Hardware or reconnect the USB dongle to reinstall it).", "Remove Adapter"))) return;
                await runGdAction({ kind: "set_bluetooth_adapter", instance_id: ad.instanceId, op: "remove" }, true);
            });
            acts.append(rmBtn);
            card.append(acts);
            grid.append(card);
        }
    }

    function renderGamingDevices() {
        const grid = byId("gd-devices-grid");
        if (!grid || !gamingDevicesData) return;
        const d = gamingDevicesData;
        const adapters = Array.isArray(d.bluetoothAdapters) ? d.bluetoothAdapters : [];
        renderBluetoothAdapters(adapters);
        const kpi = byId("gd-kpi");
        if (kpi) {
            kpi.replaceChildren(
                kpiChip("BT Radios", adapters.length, adapters.some((a) => a.hasIssue) ? "warn" : adapters.length ? "ok" : ""),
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
        show("gd-status", `Showing ${filtered.length} of ${d.total} gaming, audio & wireless devices (${adapters.length} Bluetooth radio${adapters.length === 1 ? "" : "s"}).`);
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
            const macSuffix = dev.bluetoothAddress ? ` · MAC ${formatMac(dev.bluetoothAddress)}` : "";
            card.append(
                head,
                el("div", "mod-card-sub", `${dev.manufacturer} · ${dev.status}${macSuffix}`)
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
            if (dev.category === "controller" || dev.category === "peripheral") {
                const isController = dev.category === "controller";
                const testBtn = el("button", "console-clear-btn btn-accent-action", isController ? "🎮 Test in Input Lab" : "🕹️ Open Input Lab");
                testBtn.type = "button";
                testBtn.addEventListener("click", () => {
                    if (dev.xinputSlot != null) {
                        selectedSlot = dev.xinputSlot;
                        const sel = byId("gp-slot-select");
                        if (sel) sel.value = String(dev.xinputSlot);
                    }
                    const lower = `${dev.name} ${dev.connection}`.toLowerCase();
                    const targetPane = isController ? "gamepad"
                        : lower.includes("mouse") ? "mouse"
                        : lower.includes("key") ? "keyboard" : "hid";
                    void window.cwApp?.selectView?.("gamepad")?.then?.(() => inputLab?.setPane?.(targetPane));
                });
                acts.append(testBtn);
            }
            if (dev.audioEndpointId && !dev.isDefaultAudio) {
                const setBtn = el("button", "console-clear-btn btn-accent-action", "🔊 Set Default Output");
                setBtn.type = "button";
                setBtn.addEventListener("click", () => void runGdAction({ kind: "set_default_audio", endpoint_id: dev.audioEndpointId }, true));
                acts.append(setBtn);
            }
            if (dev.category === "phone") {
                const plBtn = el("button", "console-clear-btn btn-accent-action", "📱 Open Phone Link");
                plBtn.type = "button";
                plBtn.addEventListener("click", () => void runGdAction({ kind: "open_phone_link" }));
                acts.append(plBtn);
            }
            if (dev.bluetoothAddress) {
                const unpairBtn = el("button", "console-clear-btn btn-danger", "🗑 Unpair BT");
                unpairBtn.type = "button";
                unpairBtn.addEventListener("click", async () => {
                    if (!(await confirmAction(`Unpair ${dev.name}?`, `Remove Bluetooth pairing for ${dev.name} (${formatMac(dev.bluetoothAddress)}) from Windows?`, "Unpair"))) return;
                    await runGdAction({ kind: "remove_bluetooth_device", address_hex: dev.bluetoothAddress }, true);
                });
                acts.append(unpairBtn);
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
    byId("gd-add-bt")?.addEventListener("click", () => void runGdAction({ kind: "add_bluetooth_device" }));
    byId("gd-scan-hw")?.addEventListener("click", () => void runGdAction({ kind: "scan_hardware_changes" }, true));
    byId("gd-search")?.addEventListener("input", renderGamingDevices);
    for (const btn of document.querySelectorAll("[data-gd-filter]")) {
        btn.addEventListener("click", () => {
            gdFilter = btn.dataset.gdFilter || "all";
            for (const b of document.querySelectorAll("[data-gd-filter]")) b.classList.toggle("active", b === btn);
            renderGamingDevices();
        });
    }
    byId("gd-open-bt")?.addEventListener("click", () => void runGdAction({ kind: "open_bluetooth_settings" }));
    byId("gd-open-sound")?.addEventListener("click", () => void runGdAction({ kind: "open_sound_settings" }));
    byId("gd-open-phonelink")?.addEventListener("click", () => void runGdAction({ kind: "open_phone_link" }));
    byId("gd-open-devmgmt")?.addEventListener("click", () => void runGdAction({ kind: "open_device_manager" }));
    byId("gd-restart-bt")?.addEventListener("click", () => void runGdAction({ kind: "restart_bluetooth_service" }, true));

    return {
        showGamepad(vis) { setGamepadVisible(vis); },
        loadGamingDevices() { return loadGamingDevices(); },
        leaveGamingDevices() {
            if (document.documentElement.dataset.lowMemory === "on") {
                gamingDevicesData = null;
                byId("gd-devices-grid")?.replaceChildren();
            }
        }
    };
}
