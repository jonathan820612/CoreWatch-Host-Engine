"use strict";

function createBoardMap(deps) {
    const { invoke, byId, element, actionButton, onClose } = deps;
    const SVG_NS = "http://www.w3.org/2000/svg";
    let modal = null;
    let pollTimer = null;
    let selectedId = "cpu_socket";
    let editMode = false;
    let lastThermal = null;
    let lastRgb = null;
    let currentLayout = null;

    const FORM_FACTORS = {
        atx: { label: "ATX (Standard)", vw: 640, vh: 740, pcbW: 616, pcbH: 720 },
        eatx: { label: "E-ATX (Extended)", vw: 700, vh: 740, pcbW: 676, pcbH: 720 },
        matx: { label: "Micro-ATX", vw: 640, vh: 600, pcbW: 616, pcbH: 580 },
        itx: { label: "Mini-ITX", vw: 480, vh: 480, pcbW: 456, pcbH: 460 },
    };

    const B550_AORUS_MASTER_ZONES = [
        { id: "rear_io", label: "REAR I/O", kind: "silicon", x: 20, y: 20, w: 70, h: 190, spec: "2.5GbE LAN · Wi-Fi 6 · USB 3.2 Gen2", note: "Rear I/O & Audio Shield." },
        { id: "eps_8_4", label: "ATX_12V 8+4", kind: "power", x: 100, y: 20, w: 100, h: 26, spec: "12V EPS (8-Pin + 4-Pin)", note: "CPU VRM Power Input." },
        { id: "vrm_top", label: "VRM_HEATSINK", kind: "silicon", x: 210, y: 20, w: 170, h: 36, spec: "16-Phase Direct 70A VRM", note: "VRM MOS temperature via SuperIO." },
        { id: "cpu_fan", label: "CPU_FAN", kind: "fan", x: 390, y: 20, w: 80, h: 28, match: ["cpu_fan", "cpu fan", "fan #1"], spec: "4-Pin PWM · 2A / 24W max", note: "Primary CPU cooler header." },
        { id: "cpu_opt", label: "CPU_OPT", kind: "fan", x: 480, y: 20, w: 80, h: 28, match: ["cpu_opt", "fan #2"], spec: "4-Pin PWM · 2A / 24W max", note: "Secondary CPU / AIO pump header." },
        { id: "d_led2", label: "D_LED2 (5V)", kind: "rgb", x: 570, y: 20, w: 50, h: 28, spec: "3-Pin 5V Addressable ARGB", note: "Top-right 5V ARGB header." },
        { id: "led_c2", label: "LED_C2 (12V)", kind: "rgb", x: 570, y: 56, w: 50, h: 26, spec: "4-Pin 12V Analog RGB", note: "Top-right 12V RGB header." },
        { id: "cpu_socket", label: "CPU SOCKET", kind: "silicon", x: 170, y: 90, w: 170, h: 150, spec: "CPU Socket", note: "Displays live CPU load & package temp." },
        { id: "dimm_slots", label: "4× DIMM SLOTS", kind: "silicon", x: 370, y: 80, w: 140, h: 180, spec: "Dual-Channel Memory", note: "Live RAM usage % & XMP/EXPO status." },
        { id: "sys_fan1", label: "SYS_FAN1", kind: "fan", x: 530, y: 120, w: 90, h: 28, match: ["sys_fan1", "fan #3"], spec: "4-Pin PWM · 2A / 24W max", note: "Upper-right chassis header." },
        { id: "atx_24", label: "ATX_24PIN", kind: "power", x: 550, y: 180, w: 70, h: 120, spec: "24-Pin Mainboard Power", note: "Mainboard ATX power." },
        { id: "m2a_cpu", label: "M2A_CPU", kind: "storage", x: 160, y: 280, w: 230, h: 30, spec: "NVMe PCIe 4.0 x4", note: "Primary CPU-direct NVMe slot." },
        { id: "pcie_x16_1", label: "PCIEX16 (GPU)", kind: "silicon", x: 130, y: 330, w: 300, h: 34, spec: "PCIe 4.0 x16", note: "Primary GPU slot — live temp & power (W)." },
        { id: "m2b_sb", label: "M2B_SB", kind: "storage", x: 160, y: 380, w: 230, h: 28, spec: "NVMe PCIe 4.0 x4", note: "Secondary M.2 slot." },
        { id: "m2c_sb", label: "M2C_SB", kind: "storage", x: 160, y: 460, w: 230, h: 28, spec: "NVMe PCIe 4.0 x4", note: "Third M.2 slot." },
        { id: "chipset", label: "CHIPSET", kind: "silicon", x: 450, y: 410, w: 120, h: 120, spec: "Motherboard PCH", note: "Chipset heatsink." },
        { id: "sata_ports", label: "6× SATA3", kind: "storage", x: 580, y: 420, w: 42, h: 100, spec: "SATA 6Gb/s", note: "SATA storage ports." },
        { id: "sys_fan2", label: "SYS_FAN2", kind: "fan", x: 530, y: 340, w: 90, h: 28, match: ["sys_fan2", "fan #4"], spec: "4-Pin PWM · 2A / 24W max", note: "Right-edge chassis fan header." },
        { id: "d_led1", label: "D_LED1 (5V)", kind: "rgb", x: 120, y: 690, w: 86, h: 28, spec: "3-Pin 5V Addressable ARGB", note: "Bottom 5V ARGB header." },
        { id: "led_c1", label: "LED_C1 (12V)", kind: "rgb", x: 214, y: 690, w: 86, h: 28, spec: "4-Pin 12V Analog RGB", note: "Bottom 12V RGB header." },
        { id: "sys_fan3", label: "SYS_FAN3", kind: "fan", x: 308, y: 690, w: 78, h: 28, match: ["sys_fan3", "fan #5"], spec: "4-Pin PWM · 2A / 24W max", note: "Bottom chassis fan header." },
        { id: "sys_fan4", label: "SYS_FAN4", kind: "fan", x: 392, y: 690, w: 78, h: 28, match: ["sys_fan4", "fan #6"], spec: "4-Pin PWM · 2A / 24W max", note: "Bottom chassis fan header." },
        { id: "sys_fan5_pump", label: "SYS_FAN5_PUMP", kind: "fan", x: 476, y: 690, w: 72, h: 28, match: ["sys_fan5", "pump", "fan #7"], spec: "4-Pin PWM/Pump · 2A / 24W", note: "Hybrid fan/pump header." },
        { id: "sys_fan6_pump", label: "SYS_FAN6_PUMP", kind: "fan", x: 554, y: 690, w: 72, h: 28, match: ["sys_fan6", "fan #8"], spec: "4-Pin PWM/Pump · 2A / 24W", note: "Hybrid fan/pump header." },
    ];

    const GENERIC_ATX_ZONES = [
        { id: "rear_io", label: "REAR I/O", kind: "silicon", x: 20, y: 20, w: 70, h: 190, spec: "Rear I/O & LAN", note: "Rear I/O shield." },
        { id: "eps_8", label: "8-PIN EPS", kind: "power", x: 100, y: 20, w: 90, h: 26, spec: "12V CPU Power", note: "CPU Power Input." },
        { id: "vrm_top", label: "VRM", kind: "silicon", x: 200, y: 20, w: 170, h: 36, spec: "CPU VRM Heatsink", note: "VRM temp via SuperIO." },
        { id: "cpu_fan", label: "CPU_FAN", kind: "fan", x: 390, y: 20, w: 84, h: 28, match: ["cpu_fan", "cpu", "fan #1"], spec: "4-Pin PWM Header", note: "Primary CPU cooler header." },
        { id: "aio_pump", label: "AIO_PUMP / OPT", kind: "fan", x: 484, y: 20, w: 92, h: 28, match: ["pump", "aio", "cpu_opt", "fan #2"], spec: "4-Pin Pump / OPT Header", note: "Dedicated or secondary AIO pump header." },
        { id: "argb_1", label: "ARGB_1 (5V)", kind: "rgb", x: 582, y: 20, w: 42, h: 28, spec: "3-Pin 5V ARGB", note: "Managed in RGB Studio." },
        { id: "cpu_socket", label: "CPU SOCKET", kind: "silicon", x: 170, y: 90, w: 170, h: 150, spec: "CPU Package", note: "Live CPU temp & load." },
        { id: "dimm_slots", label: "DIMM SLOTS", kind: "silicon", x: 370, y: 80, w: 140, h: 180, spec: "System Memory", note: "Live RAM usage %." },
        { id: "sys_fan1", label: "SYS_FAN1", kind: "fan", x: 530, y: 120, w: 90, h: 28, match: ["sys_fan1", "cha_fan1", "fan #3"], spec: "4-Pin PWM Header", note: "Chassis fan header." },
        { id: "atx_24", label: "ATX_24PIN", kind: "power", x: 550, y: 180, w: 70, h: 120, spec: "24-Pin ATX Power", note: "Mainboard power input." },
        { id: "m2a_cpu", label: "M.2_1 (NVMe)", kind: "storage", x: 160, y: 280, w: 230, h: 30, spec: "Primary M.2 NVMe", note: "Storage temp & WriteWatch wear." },
        { id: "pcie_x16_1", label: "PCIe x16 (GPU)", kind: "silicon", x: 130, y: 330, w: 300, h: 34, spec: "Primary Graphics Slot", note: "Live GPU temp & power draw (W)." },
        { id: "m2b_sb", label: "M.2_2 (NVMe)", kind: "storage", x: 160, y: 380, w: 230, h: 28, spec: "Secondary M.2 Slot", note: "Secondary NVMe storage." },
        { id: "chipset", label: "CHIPSET", kind: "silicon", x: 450, y: 410, w: 120, h: 120, spec: "PCH Heatsink", note: "Chipset heatsink." },
        { id: "sata_ports", label: "SATA PORTS", kind: "storage", x: 580, y: 420, w: 42, h: 100, spec: "SATA 6Gb/s", note: "SATA drives." },
        { id: "sys_fan2", label: "SYS_FAN2", kind: "fan", x: 530, y: 340, w: 90, h: 28, match: ["sys_fan2", "cha_fan2", "fan #4"], spec: "4-Pin PWM Header", note: "Chassis fan header." },
        { id: "argb_2", label: "ARGB_2 (5V)", kind: "rgb", x: 120, y: 690, w: 90, h: 28, spec: "3-Pin 5V ARGB", note: "Bottom ARGB header." },
        { id: "rgb_12v", label: "RGB (12V)", kind: "rgb", x: 220, y: 690, w: 86, h: 28, spec: "4-Pin 12V RGB", note: "Bottom 12V RGB header." },
        { id: "sys_fan3", label: "SYS_FAN3", kind: "fan", x: 320, y: 690, w: 86, h: 28, match: ["sys_fan3", "cha_fan3", "fan #5"], spec: "4-Pin PWM Header", note: "Bottom fan header." },
        { id: "sys_fan4", label: "SYS_FAN4", kind: "fan", x: 416, y: 690, w: 86, h: 28, match: ["sys_fan4", "cha_fan4", "fan #6"], spec: "4-Pin PWM Header", note: "Bottom fan header." },
    ];

    let saveTimer = null;

    function getDetectedBoardName() {
        return (byId("lblMotherboard")?.textContent || "Custom Motherboard").trim();
    }

    function boardSlug() {
        const slug = getDetectedBoardName()
            .toLowerCase()
            .replace(/[^a-z0-9_-]+/g, "-")
            .replace(/^-+|-+$/g, "")
            .slice(0, 64);
        return slug || "generic-motherboard";
    }

    function boardStorageKey() {
        const clean = getDetectedBoardName().toLowerCase().replace(/[^a-z0-9]+/g, "_");
        return `cw-board-layout-v2::${clean}`;
    }

    function defaultLayout() {
        const name = getDetectedBoardName();
        const low = name.toLowerCase();
        const isAorus = low.includes("b550") && low.includes("aorus master");
        const src = isAorus ? B550_AORUS_MASTER_ZONES : GENERIC_ATX_ZONES;
        return {
            boardModel: name,
            formFactor: "atx",
            zones: JSON.parse(JSON.stringify(src)),
            pinMap: {},
        };
    }

    function normalizeLoadedLayout(parsed) {
        if (!parsed || !Array.isArray(parsed.zones)) return null;
        if (!FORM_FACTORS[parsed.formFactor]) parsed.formFactor = "atx";
        if (!parsed.pinMap) parsed.pinMap = {};
        return parsed;
    }

    async function loadLayout() {
        try {
            const diskRaw = await invoke("board_map_load", { boardKey: boardSlug() });
            if (diskRaw) {
                const parsed = normalizeLoadedLayout(JSON.parse(diskRaw));
                if (parsed) return parsed;
            }
        } catch { /* fall back to localStorage */ }
        try {
            const raw = localStorage.getItem(boardStorageKey());
            if (raw) {
                const parsed = normalizeLoadedLayout(JSON.parse(raw));
                if (parsed) {
                    void invoke("board_map_save", { boardKey: boardSlug(), json: JSON.stringify(parsed, null, 2) }).catch(() => {});
                    return parsed;
                }
            }
        } catch { /* fall back */ }
        return defaultLayout();
    }

    function saveLayout() {
        if (!currentLayout) return;
        const json = JSON.stringify(currentLayout, null, 2);
        try {
            localStorage.setItem(boardStorageKey(), json);
        } catch { /* ignore */ }
        if (saveTimer) clearTimeout(saveTimer);
        saveTimer = setTimeout(() => {
            void invoke("board_map_save", { boardKey: boardSlug(), json }).catch(() => {});
        }, 250);
    }

    function resolveFanForZone(zone) {
        const fans = (lastThermal?.fans || []).filter((f) => f.role !== "gpu");
        if (!fans.length) return null;
        const mappedId = currentLayout?.pinMap?.[zone.id];
        if (mappedId) {
            return fans.find((f) => f.id === mappedId) || null;
        }
        for (const m of zone.match || []) {
            const hit = fans.find((f) => f.name.toLowerCase().includes(m));
            if (hit) return hit;
        }
        return null;
    }

    function readTelemetrySource(sourceKey) {
        const txt = (id) => byId(id)?.textContent?.trim() || "—";
        if (sourceKey === "none") return "";
        if (sourceKey === "cpu_load_temp") return `${txt("lblCpuLoad")} · ${txt("lblCpuTemp")}°C`;
        if (sourceKey === "cpu_clock") return `${txt("lblCpuClock")} · ${txt("lblCpuTemp")}°C`;
        if (sourceKey === "gpu_temp_power") return `${txt("lblGpuTemp")}°C · ${txt("lblGpuPower")}`;
        if (sourceKey === "gpu_load_temp") return `${txt("lblGpuLoad")} · ${txt("lblGpuTemp")}°C`;
        if (sourceKey === "ram_usage") return txt("lblRamUsage");
        if (sourceKey === "nvme_first") {
            const nvme = (lastThermal?.temperatures || []).find((t) => t.category === "storage");
            return nvme ? `${Math.round(nvme.valueC)}°C` : "M.2";
        }
        if (sourceKey && sourceKey.startsWith("temp::")) {
            const id = sourceKey.slice(6);
            const hit = (lastThermal?.temperatures || []).find((t) => t.id === id);
            return hit ? `${Math.round(hit.valueC)}°C` : "—";
        }
        return "";
    }

    function zoneLiveSubtitle(zone) {
        if (zone.kind === "fan") {
            const fan = resolveFanForZone(zone);
            if (!fan) return "Unassigned";
            const isPump = lastThermal?.aioPumpHeader === fan.id || fan.role === "pump";
            const rpm = fan.rpm != null ? `${fan.rpm} RPM` : "0 RPM";
            return isPump ? `💧 ${rpm}` : rpm;
        }
        if (zone.telemetrySource && zone.telemetrySource !== "auto") {
            return readTelemetrySource(zone.telemetrySource);
        }
        const hay = `${zone.id} ${zone.label}`.toLowerCase();
        if (zone.id === "cpu_socket" || (hay.includes("cpu") && !hay.includes("fan") && !hay.includes("opt") && !hay.includes("m2"))) {
            return readTelemetrySource("cpu_load_temp");
        }
        if (zone.id === "pcie_x16_1" || hay.includes("gpu") || (hay.includes("pcie") && hay.includes("x16"))) {
            return readTelemetrySource("gpu_temp_power");
        }
        if (zone.id === "dimm_slots" || hay.includes("dimm") || hay.includes("ram") || hay.includes("ddr")) {
            return readTelemetrySource("ram_usage");
        }
        if (zone.kind === "rgb") {
            const moboDev = (lastRgb?.devices || []).find((d) =>
                (d.category || "").toLowerCase().includes("motherboard") || (d.name || "").toLowerCase().includes("fusion")
            );
            return moboDev ? (moboDev.connected ? "RGB Ready" : moboDev.stateLabel || "Zone") : "RGB";
        }
        if (zone.kind === "storage" && (hay.includes("m2") || hay.includes("nvme") || hay.includes("ssd"))) {
            return readTelemetrySource("nvme_first");
        }
        if (zone.kind === "vrm" || hay.includes("vrm")) {
            const vrm = (lastThermal?.temperatures || []).find((t) => (t.label || "").toLowerCase().includes("vrm"));
            return vrm ? `${Math.round(vrm.valueC)}°C` : "";
        }
        if (hay.includes("chipset")) {
            const pch = (lastThermal?.temperatures || []).find((t) => {
                const l = (t.label || "").toLowerCase();
                return l.includes("chipset") || l.includes("pch");
            });
            return pch ? `${Math.round(pch.valueC)}°C` : "";
        }
        return "";
    }

    function addNewZone(template) {
        if (!currentLayout) return;
        const ff = FORM_FACTORS[currentLayout.formFactor] || FORM_FACTORS.atx;
        const id = `custom_${template.kind}_${Date.now()}`;
        const count = currentLayout.zones.filter((z) => z.kind === template.kind).length + 1;
        const z = {
            id,
            label: `${template.prefix}${count}`,
            kind: template.kind,
            x: Math.round((ff.pcbW / 2 - template.w / 2) / 10) * 10,
            y: Math.round((ff.pcbH / 2 - template.h / 2) / 10) * 10,
            w: template.w,
            h: template.h,
            match: [],
            spec: template.spec,
            note: template.note,
        };
        currentLayout.zones.push(z);
        selectedId = id;
        saveLayout();
        render();
    }

    function ensureDialog() {
        if (modal) return modal;
        modal = document.createElement("dialog");
        modal.id = "boardMapModal";
        modal.className = "bm-dialog";
        modal.setAttribute("aria-labelledby", "bm-title");
        modal.addEventListener("click", (ev) => {
            if (ev.target === modal) close();
        });
        modal.addEventListener("close", stopPolling);

        const shell = element("div", "bm-shell");
        const head = element("div", "bm-head");
        const titleWrap = element("div", "");
        const h3 = element("h3", "", "🗺️ Interactive Motherboard Blueprint");
        h3.id = "bm-title";
        const sub = element("div", "mod-card-sub mod-mono", "");
        sub.id = "bm-board-sub";
        titleWrap.append(h3, sub);

        const ctrls = element("div", "panel-actions");
        const editBtn = actionButton("🔓 Edit Layout", () => {
            editMode = !editMode;
            if (editMode) stopPolling();
            else startPolling();
            render();
        });
        editBtn.id = "bm-edit-toggle";
        const refreshBtn = actionButton("↻ Refresh", () => void pollData());
        const exportBtn = actionButton("📤 Export JSON", async () => {
            if (!currentLayout) return;
            try {
                const savedPath = await invoke("board_map_export_file", {
                    boardKey: boardSlug(),
                    json: JSON.stringify(currentLayout, null, 2),
                });
                if (savedPath) window.showToast?.(`Saved board layout to ${savedPath}`, "ok");
            } catch (e) {
                window.showToast?.(String(e), "crit");
            }
        });
        const importBtn = actionButton("📥 Import JSON", async () => {
            try {
                const raw = await invoke("board_map_import_file");
                if (!raw) return;
                const parsed = normalizeLoadedLayout(JSON.parse(raw));
                if (!parsed) throw new Error("Missing zones array");
                currentLayout = parsed;
                saveLayout();
                render();
                window.showToast?.("Imported motherboard layout & saved to board-layouts", "ok");
            } catch (e) {
                window.showToast?.(`Invalid layout JSON: ${e}`, "crit");
            }
        });
        const resetBtn = actionButton("↺ Reset", () => {
            currentLayout = defaultLayout();
            editMode = false;
            saveLayout();
            render();
            window.showToast?.("Reset motherboard layout to default", "info");
        });
        const folderBtn = actionButton("📁 Layouts Folder", () => {
            void invoke("board_map_open_folder").catch((e) => window.showToast?.(String(e), "crit"));
        });
        const closeBtn = actionButton("Close", close);
        ctrls.append(editBtn, refreshBtn, folderBtn, exportBtn, importBtn, resetBtn, closeBtn);
        head.append(titleWrap, ctrls);

        const guide = element(
            "div",
            "bm-guide-banner",
            "This interactive blueprint maps live SuperIO fan RPMs, AIO pump status, CPU/GPU/NVMe temperatures, and RGB zones onto your physical motherboard. "
            + "To customize: 1) Click 🔓 Edit Layout → 2) Drag headers/slots onto their real PCB locations, drag bottom-right grips to resize, or right-click any component to rotate its text → 3) Click any Fan header to bind your SuperIO sensor & mark your 💧 AIO Pump, then click 🔒 Lock Layout."
        );

        const bar = element("div", "bm-toolbar-row");
        const modelIn = document.createElement("input");
        modelIn.id = "bm-model-input";
        modelIn.className = "tab-search-input bm-model-input";
        modelIn.placeholder = "Motherboard model (e.g. Gigabyte B550 AORUS MASTER)";
        modelIn.addEventListener("change", () => {
            if (!currentLayout) return;
            currentLayout.boardModel = modelIn.value.trim() || getDetectedBoardName();
            saveLayout();
            render();
        });
        const lookupBtn = actionButton("🔎 Specs & Manual", () => {
            const q = modelIn.value.trim() || getDetectedBoardName();
            void invoke("open_board_manual_search", { model: q }).catch((e) => window.showToast?.(String(e), "crit"));
        });
        const ffSel = document.createElement("select");
        ffSel.id = "bm-ff-select";
        ffSel.className = "tab-sort-select";
        for (const [k, v] of Object.entries(FORM_FACTORS)) {
            const o = document.createElement("option");
            o.value = k;
            o.textContent = v.label;
            ffSel.append(o);
        }
        ffSel.addEventListener("change", () => {
            if (!currentLayout) return;
            currentLayout.formFactor = ffSel.value;
            saveLayout();
            render();
        });
        bar.append(element("span", "mod-card-sub", "Board Model:"), modelIn, lookupBtn, element("span", "mod-card-sub", "Form Factor:"), ffSel);

        const editBar = element("div", "bm-edit-bar");
        editBar.id = "bm-edit-bar";
        editBar.hidden = true;
        editBar.append(element("strong", "", "Add Component:"));
        const templates = [
            ["+ Fan / AIO", { kind: "fan", prefix: "SYS_FAN", w: 84, h: 28, spec: "4-Pin PWM (2A / 24W High-Current)", note: "User-placed fan or AIO pump header." }],
            ["+ 5V ARGB", { kind: "rgb", prefix: "ARGB_", w: 72, h: 28, spec: "3-Pin 5V Addressable ARGB", note: "3-pin 5V ARGB header (controlled via RGB Studio)." }],
            ["+ 12V RGB", { kind: "rgb", prefix: "RGB12V_", w: 72, h: 28, spec: "4-Pin 12V Analog RGB", note: "4-pin 12V RGB header." }],
            ["+ VRM Heatsink", { kind: "vrm", prefix: "VRM_HS", w: 110, h: 30, spec: "12+2 Phase DrMOS", note: "Additional VRM heatsink / power stage bank." }],
            ["+ Power", { kind: "power", prefix: "PWR_", w: 74, h: 26, spec: "8-Pin EPS 12V CPU", note: "ATX / EPS power connector." }],
            ["+ Chipset", { kind: "silicon", prefix: "CHIPSET_", w: 96, h: 76, spec: "B550 Chipset (PCH)", note: "Platform controller hub / chipset heatsink." }],
            ["+ M.2 NVMe", { kind: "storage", prefix: "M2_", w: 190, h: 28, spec: "NVMe PCIe 4.0 x4 · CPU Direct", note: "NVMe SSD slot." }],
            ["+ PCIe", { kind: "silicon", prefix: "PCIE_", w: 240, h: 28, spec: "PCIe 4.0 · x16 (Full Length)", note: "PCIe slot." }],
            ["+ SATA", { kind: "storage", prefix: "SATA_", w: 46, h: 80, spec: "6x SATA 6Gb/s", note: "SATA storage ports." }],
            ["+ USB", { kind: "io", prefix: "USB_", w: 70, h: 26, spec: "USB 3.2 Gen 1 (19-Pin)", note: "Front-panel or AIO USB 2.0/3.x header." }],
            ["+ BIOS Battery", { kind: "power", prefix: "CMOS_BAT", w: 44, h: 44, spec: "CR2032 3V Lithium Coin Cell", note: "CMOS / BIOS backup battery (CR2032 3V)." }],
            ["+ F_AUDIO", { kind: "io", prefix: "F_AUDIO", w: 66, h: 26, spec: "HD Audio 9-Pin (Azalia / AC'97)", note: "Front-panel headphone & microphone audio header." }],
            ["+ F_PANEL", { kind: "io", prefix: "F_PANEL", w: 84, h: 26, spec: "Front Panel (PWR / RST / LED)", note: "Case Power SW, Reset SW, Power LED, and HDD LED header." }],
            ["+ CLR_CMOS", { kind: "io", prefix: "CLR_CMOS", w: 66, h: 24, spec: "2-Pin Clear CMOS Jumper / Button", note: "Short pins or press button (PC off) to reset BIOS settings." }],
        ];
        for (const [lbl, tpl] of templates) {
            const b = actionButton(lbl, () => addNewZone(tpl));
            b.className = "console-clear-btn";
            editBar.append(b);
        }

        const legend = element("div", "bm-legend");
        legend.append(
            element("span", "diag-pill diag-ok", "Fan Active (RPM)"),
            element("span", "diag-pill diag-info", "💧 AIO Pump"),
            element("span", "diag-pill diag-neutral", "RGB / ARGB"),
            element("span", "diag-pill diag-warn", "Power / M.2 / PCIe")
        );

        const body = element("div", "bm-body");
        const pcbWrap = element("div", "bm-pcb-wrap");
        pcbWrap.id = "bm-pcb-wrap";
        const inspector = element("div", "bm-inspector");
        inspector.id = "bm-inspector";
        body.append(pcbWrap, inspector);

        shell.append(head, guide, bar, editBar, legend, body);
        modal.append(shell);
        document.body.append(modal);
        return modal;
    }

    function clientToSvg(svg, clientX, clientY) {
        const ctm = svg.getScreenCTM();
        if (!ctm) return { x: 0, y: 0 };
        const pt = svg.createSVGPoint();
        pt.x = clientX;
        pt.y = clientY;
        const mapped = pt.matrixTransform(ctm.inverse());
        return { x: mapped.x, y: mapped.y };
    }

    function renderSvg() {
        const ff = FORM_FACTORS[currentLayout.formFactor] || FORM_FACTORS.atx;
        const svg = document.createElementNS(SVG_NS, "svg");
        svg.setAttribute("viewBox", `0 0 ${ff.vw} ${ff.vh}`);
        svg.setAttribute("class", "bm-svg");

        const pcb = document.createElementNS(SVG_NS, "rect");
        pcb.setAttribute("x", "12");
        pcb.setAttribute("y", "10");
        pcb.setAttribute("width", String(ff.pcbW));
        pcb.setAttribute("height", String(ff.pcbH));
        pcb.setAttribute("rx", "10");
        pcb.setAttribute("fill", "#0b1220");
        pcb.setAttribute("stroke", editMode ? "#eab308" : "#334155");
        pcb.setAttribute("stroke-width", "2");
        svg.append(pcb);

        if (editMode) {
            for (let gx = 20; gx < ff.pcbW; gx += 40) {
                for (let gy = 20; gy < ff.pcbH; gy += 40) {
                    const dot = document.createElementNS(SVG_NS, "circle");
                    dot.setAttribute("cx", String(gx));
                    dot.setAttribute("cy", String(gy));
                    dot.setAttribute("r", "1");
                    dot.setAttribute("fill", "rgba(148, 163, 184, 0.25)");
                    svg.append(dot);
                }
            }
        }

        const defs = document.createElementNS(SVG_NS, "defs");
        svg.append(defs);

        for (let idx = 0; idx < currentLayout.zones.length; idx++) {
            const z = currentLayout.zones[idx];
            const g = document.createElementNS(SVG_NS, "g");
            g.setAttribute("class", `bm-node${selectedId === z.id ? " is-selected" : ""}${editMode ? " is-editable" : ""}`);

            let extraCls = "";
            const fan = z.kind === "fan" ? resolveFanForZone(z) : null;
            if (fan) {
                const isPump = lastThermal?.aioPumpHeader === fan.id || fan.role === "pump";
                if (isPump) extraCls = " is-pump";
                else if ((fan.rpm || 0) > 0) extraCls = " is-active";
            }

            const rect = document.createElementNS(SVG_NS, "rect");
            rect.setAttribute("x", String(z.x));
            rect.setAttribute("y", String(z.y));
            rect.setAttribute("width", String(z.w));
            rect.setAttribute("height", String(z.h));
            rect.setAttribute("class", `bm-box kind-${z.kind}${extraCls}${z.color ? ` col-${z.color}` : ""}`);
            g.append(rect);

            const clipId = `bm-clip-${idx}`;
            const cp = document.createElementNS(SVG_NS, "clipPath");
            cp.setAttribute("id", clipId);
            const clipRect = document.createElementNS(SVG_NS, "rect");
            cp.append(clipRect);
            defs.append(cp);

            const txtWrap = document.createElementNS(SVG_NS, "g");
            txtWrap.setAttribute("clip-path", `url(#${clipId})`);
            const txtInner = document.createElementNS(SVG_NS, "g");
            txtWrap.append(txtInner);

            const t1 = document.createElementNS(SVG_NS, "text");
            t1.setAttribute("class", "bm-lbl");
            t1.textContent = z.label;
            txtInner.append(t1);

            const subTxt = zoneLiveSubtitle(z);
            let t2 = null;
            if (subTxt) {
                t2 = document.createElementNS(SVG_NS, "text");
                t2.setAttribute("class", `bm-sub${fan && (fan.rpm || 0) > 0 ? " is-live" : ""}`);
                t2.textContent = subTxt;
                txtInner.append(t2);
            }

            const positionText = () => {
                clipRect.setAttribute("x", String(z.x + 2));
                clipRect.setAttribute("y", String(z.y + 2));
                clipRect.setAttribute("width", String(Math.max(0, z.w - 4)));
                clipRect.setAttribute("height", String(Math.max(0, z.h - 4)));
                if (z.textVertical) {
                    const cx = z.x + z.w / 2;
                    const cy = z.y + z.h / 2;
                    const showSub = Boolean(t2 && z.w >= 26);
                    txtInner.setAttribute("transform", `rotate(-90 ${cx} ${cy})`);
                    t1.setAttribute("text-anchor", "middle");
                    t1.setAttribute("x", String(cx));
                    t1.setAttribute("y", String(showSub ? cy - 4 : cy + 3));
                    if (t2) {
                        t2.style.display = showSub ? "" : "none";
                        t2.setAttribute("text-anchor", "middle");
                        t2.setAttribute("x", String(cx));
                        t2.setAttribute("y", String(cy + 8));
                    }
                } else {
                    txtInner.removeAttribute("transform");
                    t1.setAttribute("text-anchor", "start");
                    t1.setAttribute("x", String(z.x + 5));
                    t1.setAttribute("y", String(z.y + 12));
                    if (t2) {
                        t2.style.display = z.h >= 26 ? "" : "none";
                        t2.setAttribute("text-anchor", "start");
                        t2.setAttribute("x", String(z.x + 5));
                        t2.setAttribute("y", String(z.y + 23));
                    }
                }
            };
            positionText();
            g.append(txtWrap);

            g.addEventListener("contextmenu", (ev) => {
                if (!editMode) return;
                ev.preventDefault();
                selectedId = z.id;
                z.textVertical = !z.textVertical;
                saveLayout();
                render();
            });

            g.addEventListener("pointerdown", (ev) => {
                if (ev.button !== 0) return;
                selectedId = z.id;
                if (!editMode) {
                    renderInspector();
                    svg.querySelectorAll(".bm-node").forEach((n) => n.classList.remove("is-selected"));
                    g.classList.add("is-selected");
                    return;
                }
                ev.preventDefault();
                g.setPointerCapture(ev.pointerId);
                const start = clientToSvg(svg, ev.clientX, ev.clientY);
                const origX = z.x;
                const origY = z.y;
                const onMove = (mv) => {
                    const cur = clientToSvg(svg, mv.clientX, mv.clientY);
                    const nx = Math.round((origX + (cur.x - start.x)) / 10) * 10;
                    const ny = Math.round((origY + (cur.y - start.y)) / 10) * 10;
                    z.x = Math.max(14, Math.min(ff.pcbW + 10 - z.w, nx));
                    z.y = Math.max(12, Math.min(ff.pcbH + 8 - z.h, ny));
                    rect.setAttribute("x", String(z.x));
                    rect.setAttribute("y", String(z.y));
                    positionText();
                    if (grip) {
                        grip.setAttribute("x", String(z.x + z.w - 8));
                        grip.setAttribute("y", String(z.y + z.h - 8));
                    }
                };
                const onUp = () => {
                    g.removeEventListener("pointermove", onMove);
                    g.removeEventListener("pointerup", onUp);
                    saveLayout();
                    render();
                };
                g.addEventListener("pointermove", onMove);
                g.addEventListener("pointerup", onUp);
            });

            let grip = null;
            if (editMode && selectedId === z.id) {
                grip = document.createElementNS(SVG_NS, "rect");
                grip.setAttribute("x", String(z.x + z.w - 8));
                grip.setAttribute("y", String(z.y + z.h - 8));
                grip.setAttribute("width", "8");
                grip.setAttribute("height", "8");
                grip.setAttribute("rx", "2");
                grip.setAttribute("class", "bm-resize-handle");
                grip.addEventListener("pointerdown", (ev) => {
                    ev.stopPropagation();
                    ev.preventDefault();
                    grip.setPointerCapture(ev.pointerId);
                    const start = clientToSvg(svg, ev.clientX, ev.clientY);
                    const origW = z.w;
                    const origH = z.h;
                    const onResize = (mv) => {
                        const cur = clientToSvg(svg, mv.clientX, mv.clientY);
                        const nw = Math.round((origW + (cur.x - start.x)) / 10) * 10;
                        const nh = Math.round((origH + (cur.y - start.y)) / 10) * 10;
                        z.w = Math.max(36, Math.min(ff.pcbW + 10 - z.x, nw));
                        z.h = Math.max(20, Math.min(ff.pcbH + 8 - z.y, nh));
                        rect.setAttribute("width", String(z.w));
                        rect.setAttribute("height", String(z.h));
                        positionText();
                        grip.setAttribute("x", String(z.x + z.w - 8));
                        grip.setAttribute("y", String(z.y + z.h - 8));
                    };
                    const onResizeUp = () => {
                        grip.removeEventListener("pointermove", onResize);
                        grip.removeEventListener("pointerup", onResizeUp);
                        saveLayout();
                        render();
                    };
                    grip.addEventListener("pointermove", onResize);
                    grip.addEventListener("pointerup", onResizeUp);
                });
                g.append(grip);
            }

            svg.append(g);
        }
        return svg;
    }

    function renderInspector() {
        const box = byId("bm-inspector");
        if (!box || !currentLayout) return;
        const zone = currentLayout.zones.find((z) => z.id === selectedId) || currentLayout.zones[0];
        box.replaceChildren();
        if (!zone) {
            box.append(element("div", "mod-card-sub", "No components on board. Click + Fan / AIO above to add one."));
            return;
        }

        box.append(
            element("strong", "", `🔎 ${zone.label}`),
            element("div", "bm-note", zone.note || "Custom motherboard component.")
        );

        const kv = element("div", "bm-kv");
        kv.append(
            element("span", "", "Connector Spec"),
            element("strong", "", zone.spec || "—"),
            element("span", "", "Board Model"),
            element("strong", "", currentLayout.boardModel || getDetectedBoardName())
        );

        if (zone.kind === "fan") {
            const fan = resolveFanForZone(zone);
            kv.append(
                element("span", "", "Mapped Sensor"),
                element("strong", "", fan ? `${fan.name} (${fan.rpm != null ? fan.rpm + " RPM" : "0 RPM"})` : "Not assigned yet"),
                element("span", "", "PWM / Duty"),
                element("strong", "", fan?.pwmPercent != null ? `${Math.round(fan.pwmPercent)}%` : "—")
            );
            box.append(kv);

            const fans = (lastThermal?.fans || []).filter((f) => f.role !== "gpu");
            if (fans.length) {
                const bindRow = element("label", "bm-field");
                bindRow.append(element("span", "", "Assign Plugged-In Fan / Pump Sensor"));
                const sel = document.createElement("select");
                sel.className = "tab-sort-select";
                const emptyOpt = document.createElement("option");
                emptyOpt.value = "";
                emptyOpt.textContent = "— Auto / Unassigned —";
                sel.append(emptyOpt);
                for (const f of fans) {
                    const o = document.createElement("option");
                    o.value = f.id;
                    o.textContent = `${f.name} (${f.rpm != null ? f.rpm + " RPM" : "—"})`;
                    sel.append(o);
                }
                sel.value = currentLayout.pinMap?.[zone.id] || (fan ? fan.id : "");
                sel.addEventListener("change", () => {
                    if (!currentLayout.pinMap) currentLayout.pinMap = {};
                    if (sel.value) currentLayout.pinMap[zone.id] = sel.value;
                    else delete currentLayout.pinMap[zone.id];
                    saveLayout();
                    render();
                });
                bindRow.append(sel);
                box.append(bindRow);
            }

            const acts = element("div", "panel-actions");
            if (fan) {
                const isPump = lastThermal?.aioPumpHeader === fan.id;
                const pumpBtn = actionButton(isPump ? "💧 Assigned as AIO Pump" : "💧 Mark as AIO Pump", async () => {
                    await invoke("thermal_action", {
                        action: { kind: "set_aio_pump_header", channel_id: isPump ? null : fan.id },
                    }).catch(() => {});
                    await pollData();
                    window.showToast?.(isPump ? "Cleared manual AIO header" : `Marked ${zone.label} (${fan.name}) as AIO Pump`, "ok");
                });
                pumpBtn.className = "console-clear-btn btn-accent-action";
                acts.append(pumpBtn);
            }
            const openTabById = (id, label) => {
                const btn = byId(id);
                if (!btn || btn.hidden) {
                    window.showToast?.(`${label} is currently hidden/uninstalled in Modules Hub.`, "info");
                    return;
                }
                close();
                btn.click();
            };
            acts.append(actionButton("🌡️ Open Thermal Lab", () => openTabById("tabThermalLab", "Thermal & Cooling Lab")));
            box.append(acts);
        } else if (zone.kind === "rgb") {
            box.append(kv);
            const openRgb = actionButton("🌈 Open RGB Studio", () => {
                const btn = byId("tabRgbStudio");
                if (!btn || btn.hidden) {
                    window.showToast?.("RGB Lighting Studio is currently hidden/uninstalled in Modules Hub.", "info");
                    return;
                }
                close();
                btn.click();
            });
            openRgb.className = "console-clear-btn btn-accent-action";
            const rgbActs = element("div", "panel-actions");
            rgbActs.append(openRgb);
            box.append(rgbActs);
        } else {
            kv.append(
                element("span", "", "Live Telemetry"),
                element("strong", "", zoneLiveSubtitle(zone) || "Static / None")
            );
            box.append(kv);

            const telRow = element("label", "bm-field");
            telRow.append(element("span", "", "Telemetry Source"));
            const telSel = document.createElement("select");
            const TEL_OPTS = [
                ["auto", "Auto (Match by Component)"],
                ["none", "None (Static Label)"],
                ["cpu_load_temp", "CPU Load & Temp"],
                ["cpu_clock", "CPU Clock & Temp"],
                ["gpu_temp_power", "GPU Temp & Power"],
                ["gpu_load_temp", "GPU Load & Temp"],
                ["ram_usage", "RAM Usage"],
                ["nvme_first", "First NVMe / SSD Temp"],
            ];
            for (const [val, lbl] of TEL_OPTS) {
                const o = document.createElement("option");
                o.value = val;
                o.textContent = lbl;
                telSel.append(o);
            }
            for (const t of lastThermal?.temperatures || []) {
                const o = document.createElement("option");
                o.value = `temp::${t.id}`;
                o.textContent = `Sensor: ${t.label} (${Math.round(t.valueC)}°C)`;
                telSel.append(o);
            }
            telSel.value = zone.telemetrySource || "auto";
            telSel.addEventListener("change", () => {
                if (telSel.value === "auto") delete zone.telemetrySource;
                else zone.telemetrySource = telSel.value;
                saveLayout();
                render();
            });
            telRow.append(telSel);
            box.append(telRow);

            const acts = element("div", "panel-actions");
            acts.append(actionButton("🌡️ Open Thermal Lab", () => {
                const btn = byId("tabThermalLab");
                if (!btn || btn.hidden) {
                    window.showToast?.("Thermal & Cooling Lab is currently hidden/uninstalled in Modules Hub.", "info");
                    return;
                }
                close();
                btn.click();
            }));
            box.append(acts);
        }

        if (editMode) {
            const ef = element("div", "bm-edit-fields");
            ef.append(element("strong", "", "✏️ Edit Component"));
            const mkInput = (title, val, onChange, type = "text") => {
                const lbl = element("label", "bm-field");
                lbl.append(element("span", "", title));
                const inp = document.createElement("input");
                inp.type = type;
                if (type === "number") {
                    inp.min = "20";
                    inp.step = "10";
                }
                inp.value = val ?? "";
                inp.addEventListener("change", () => {
                    onChange(inp.value);
                    saveLayout();
                    render();
                });
                lbl.append(inp);
                return lbl;
            };
            const mkSelect = (title, options, curVal, onChange) => {
                const lbl = element("label", "bm-field");
                lbl.append(element("span", "", title));
                const sel = document.createElement("select");
                const list = curVal && !options.includes(curVal) ? [curVal, ...options] : options;
                for (const opt of list) {
                    const o = document.createElement("option");
                    o.value = opt;
                    o.textContent = opt;
                    sel.append(o);
                }
                sel.value = curVal || list[0];
                sel.addEventListener("change", () => {
                    onChange(sel.value);
                    saveLayout();
                    render();
                });
                lbl.append(sel);
                return lbl;
            };
            const SPEC_CATALOG = {
                fan: ["4-Pin PWM (1A / 12W)", "4-Pin PWM (2A / 24W High-Current)", "4-Pin PWM / AIO Pump (2A–3A)", "3-Pin DC / Static Fan", "3-Pin AIO Tach Only"],
                pcieGen: ["PCIe 5.0", "PCIe 4.0", "PCIe 3.0", "PCIe 2.0"],
                pcieLane: ["x16 (Full Length)", "x16 (x8 Electrical)", "x16 (x4 Electrical)", "x8", "x4", "x1"],
                memChan: ["Single-Channel", "Dual-Channel", "Quad-Channel"],
                memGen: ["DDR5", "DDR4", "DDR3"],
                m2If: ["NVMe PCIe 5.0 x4", "NVMe PCIe 4.0 x4", "NVMe PCIe 3.0 x4", "NVMe / SATA Combo"],
                m2Route: ["CPU Direct", "Chipset (PCH)"],
                rgb: ["3-Pin 5V Addressable ARGB", "4-Pin 12V Analog RGB", "Corsair 3-Pin ARGB", "NZXT 4-Pin RGB"],
                vrm: ["8+2 Phase VRM", "10+2 Phase VRM", "12+2 Phase DrMOS", "14+2 Phase VRM", "16-Phase Direct 70A VRM", "20+2 Phase Extreme VRM"],
                power: ["24-Pin ATX Main Power", "8-Pin EPS 12V CPU", "4+4-Pin ATX 12V CPU", "8+4-Pin EPS 12V CPU", "8+8-Pin Dual EPS 12V", "6-Pin PCIe Aux Power"],
                sata: ["SATA 6Gb/s (Single)", "2x SATA 6Gb/s", "4x SATA 6Gb/s", "6x SATA 6Gb/s", "8x SATA 6Gb/s"],
                usb: ["USB 2.0 Internal (9-Pin)", "USB 3.2 Gen 1 (19-Pin)", "USB 3.2 Gen 2 Type-C (Key-A)", "USB 3.2 Gen 2x2 Type-C (20G)", "Rear USB / I/O Ports"],
                battery: ["CR2032 3V Lithium Coin Cell", "CR1220 3V Coin Cell (Vertical)"],
                audio: ["HD Audio 9-Pin (Azalia / AC'97)", "Realtek ALC1220 / ALC4080 Codec"],
                fpanel: ["Front Panel (PWR / RST / LED)", "20-Pin System Panel + Speaker"],
                cmos: ["2-Pin Clear CMOS Jumper / Button", "Rear I/O Clear CMOS Button", "BIOS Flashback + Clear CMOS"],
                cpu: ["AM5 (LGA1718)", "AM4 (PGA1331)", "LGA 1851", "LGA 1700", "LGA 1200", "sTRX4 / TR4"],
                io: ["B550 Chipset (PCH)", "X570 / X670 / X870 Chipset", "B650 / B850 Chipset", "Intel Z790 / Z890 Chipset", "Intel B660 / B760 Chipset", "Integrated Rear I/O + Audio"],
            };
            const inferSpecType = (item) => {
                const hay = `${item.id} ${item.label}`.toLowerCase();
                if (item.kind === "fan") return "fan";
                if (item.kind === "rgb") return "rgb";
                if (hay.includes("bat") || hay.includes("cr2032")) return "battery";
                if (hay.includes("audio")) return "audio";
                if (hay.includes("f_panel") || hay.includes("fpanel") || hay.includes("front panel")) return "fpanel";
                if (hay.includes("clr_cmos") || hay.includes("cmos")) return "cmos";
                if (item.kind === "vrm" || hay.includes("vrm")) return "vrm";
                if (item.kind === "power" || hay.includes("atx") || hay.includes("eps") || hay.includes("pwr")) return "power";
                if (hay.includes("dimm") || hay.includes("ram") || hay.includes("ddr")) return "memory";
                if (hay.includes("pcie")) return "pcie";
                if (hay.includes("m2") || hay.includes("nvme")) return "m2";
                if (hay.includes("sata")) return "sata";
                if (hay.includes("usb")) return "usb";
                if (hay.includes("cpu_socket") || hay.includes("socket")) return "cpu";
                return "io";
            };
            const matchOption = (options, text, fallbackIdx = 0) => {
                const low = (text || "").toLowerCase();
                return options.find((o) => low.includes(o.toLowerCase())) || options[fallbackIdx] || options[0];
            };

            ef.append(mkInput("Header / Slot Label", zone.label, (v) => { zone.label = v.trim() || zone.label; }));

            const st = inferSpecType(zone);
            if (st === "pcie") {
                let gen = matchOption(SPEC_CATALOG.pcieGen, zone.spec, 1);
                let lane = matchOption(SPEC_CATALOG.pcieLane, zone.spec, 0);
                const row = element("div", "bm-field-row");
                row.append(
                    mkSelect("PCIe Gen", SPEC_CATALOG.pcieGen, gen, (v) => { gen = v; zone.spec = `${gen} · ${lane}`; }),
                    mkSelect("Bus Length", SPEC_CATALOG.pcieLane, lane, (v) => { lane = v; zone.spec = `${gen} · ${lane}`; })
                );
                ef.append(row);
            } else if (st === "memory") {
                let chan = matchOption(SPEC_CATALOG.memChan, zone.spec, 1);
                let gen = matchOption(SPEC_CATALOG.memGen, zone.spec, 1);
                const row = element("div", "bm-field-row");
                row.append(
                    mkSelect("Channel Spec", SPEC_CATALOG.memChan, chan, (v) => { chan = v; zone.spec = `${chan} · ${gen}`; }),
                    mkSelect("Memory Type", SPEC_CATALOG.memGen, gen, (v) => { gen = v; zone.spec = `${chan} · ${gen}`; })
                );
                ef.append(row);
            } else if (st === "m2") {
                let iface = matchOption(SPEC_CATALOG.m2If, zone.spec, 1);
                let route = matchOption(SPEC_CATALOG.m2Route, zone.spec, 0);
                const row = element("div", "bm-field-row");
                row.append(
                    mkSelect("M.2 Interface", SPEC_CATALOG.m2If, iface, (v) => { iface = v; zone.spec = `${iface} · ${route}`; }),
                    mkSelect("Lane Routing", SPEC_CATALOG.m2Route, route, (v) => { route = v; zone.spec = `${iface} · ${route}`; })
                );
                ef.append(row);
            } else {
                const opts = SPEC_CATALOG[st] || SPEC_CATALOG.io;
                ef.append(mkSelect("Connector Spec", opts, zone.spec, (v) => { zone.spec = v; }));
            }

            const dimRow = element("div", "bm-field-row");
            dimRow.append(
                mkInput("Width (px)", zone.w, (v) => { zone.w = Math.max(36, Math.min(440, parseInt(v, 10) || zone.w)); }, "number"),
                mkInput("Height (px)", zone.h, (v) => { zone.h = Math.max(20, Math.min(340, parseInt(v, 10) || zone.h)); }, "number")
            );
            const colorLbl = element("label", "bm-field");
            colorLbl.append(element("span", "", "Component Color"));
            const colorSel = document.createElement("select");
            const COLOR_OPTIONS = [
                ["", "Auto (By Type)"],
                ["blue", "Blue (Silicon / VRM)"],
                ["cyan", "Cyan (AIO / Water)"],
                ["green", "Green (Fan / Active)"],
                ["purple", "Purple (RGB / ARGB)"],
                ["amber", "Amber (Power)"],
                ["teal", "Teal (Storage / M.2)"],
                ["red", "Red (Alert / Hot)"],
                ["slate", "Slate / Grey"],
            ];
            for (const [val, label] of COLOR_OPTIONS) {
                const o = document.createElement("option");
                o.value = val;
                o.textContent = label;
                colorSel.append(o);
            }
            colorSel.value = zone.color || "";
            colorSel.addEventListener("change", () => {
                if (colorSel.value) zone.color = colorSel.value;
                else delete zone.color;
                saveLayout();
                render();
            });
            colorLbl.append(colorSel);
            ef.append(
                dimRow,
                colorLbl,
                mkInput("Notes", zone.note, (v) => { zone.note = v.trim(); })
            );

            const delRow = element("div", "panel-actions");
            const rotBtn = actionButton(zone.textVertical ? "↕ Text: Vertical" : "↔ Text: Horizontal", () => {
                zone.textVertical = !zone.textVertical;
                saveLayout();
                render();
            });
            const delBtn = actionButton("🗑️ Delete Component", () => {
                currentLayout.zones = currentLayout.zones.filter((item) => item.id !== zone.id);
                if (currentLayout.pinMap) delete currentLayout.pinMap[zone.id];
                selectedId = currentLayout.zones[0]?.id || "";
                saveLayout();
                render();
            });
            delBtn.className = "console-clear-btn btn-danger";
            delRow.append(rotBtn, delBtn);
            ef.append(delRow);
            box.append(ef);
        }
    }

    function render() {
        if (!modal || !currentLayout) return;
        const sub = byId("bm-board-sub");
        if (sub) {
            const bios = byId("lblBiosVersion")?.textContent || "—";
            sub.textContent = `${getDetectedBoardName()} · BIOS ${bios} · ${editMode ? "EDIT MODE (Drag & Snap)" : "Locked View"}`;
        }
        const editBtn = byId("bm-edit-toggle");
        if (editBtn) {
            editBtn.textContent = editMode ? "🔒 Lock Layout" : "🔓 Edit Layout";
            editBtn.className = editMode ? "console-clear-btn btn-accent-action" : "console-clear-btn";
        }
        const editBar = byId("bm-edit-bar");
        if (editBar) editBar.hidden = !editMode;
        const modelIn = byId("bm-model-input");
        if (modelIn && document.activeElement !== modelIn) {
            modelIn.value = currentLayout.boardModel || getDetectedBoardName();
        }
        const ffSel = byId("bm-ff-select");
        if (ffSel) ffSel.value = currentLayout.formFactor || "atx";

        const wrap = byId("bm-pcb-wrap");
        if (wrap) wrap.replaceChildren(renderSvg());
        renderInspector();
    }

    async function pollData(fromBackground = false) {
        const [th, rgb] = await Promise.all([
            invoke("thermal_state").catch(() => null),
            invoke("rgb_state").catch(() => null),
        ]);
        if (th) lastThermal = th;
        if (rgb) lastRgb = rgb;
        if (fromBackground && editMode) return;
        const active = document.activeElement;
        const controlFocused = Boolean(
            modal?.contains(active) &&
            active &&
            (active.tagName === "SELECT" || active.tagName === "INPUT" || active.tagName === "TEXTAREA")
        );
        if (fromBackground && controlFocused) {
            const wrap = byId("bm-pcb-wrap");
            if (wrap) wrap.replaceChildren(renderSvg());
            return;
        }
        render();
    }

    function stopPolling() {
        if (pollTimer) {
            clearInterval(pollTimer);
            pollTimer = null;
        }
        onClose?.();
    }

    function startPolling() {
        stopPolling();
        pollTimer = setInterval(() => {
            if (modal?.open && !editMode) void pollData(true);
            else if (!modal?.open) stopPolling();
        }, 2500);
    }

    function close() {
        stopPolling();
        if (modal?.open) modal.close();
    }

    async function open() {
        currentLayout = await loadLayout();
        const dlg = ensureDialog();
        render();
        if (!dlg.open) dlg.showModal();
        await pollData(false);
        if (!editMode) startPolling();
    }

    return { open, close };
}
