# 🩺 Quick Health Check Guide (`v2.3.0`)

<!-- SCREENSHOT: quick-health-slowdown-check.png -->
*![Quick Health Check Screenshot Placeholder](assets/quick-health-slowdown-check.png)*

RustCoreWatch provides two integrated Quick Health features: the always-available **Quick Health / Needs Attention Strip** on the Dashboard, and the **On-Demand `"Why is my PC slow?"` Check** with Before/After verification.

---

## Part 1: The `🩺 Quick Health` Layout Preset & Live Attention Strip

### How to Enable Quick Health Mode
1. Open **`⋯` → Dashboard Layout** (or pick it in the Setup Wizard).
2. Click **`🩺 Quick Health`** in the Layout Presets bar.
3. The Dashboard switches to a streamlined health overview (**Hardware**, **Storage**, **Network** wide) with the **`🩺 Quick Health`** bar anchored above the grid.

### What the Strip Monitors Automatically
When everything is healthy under the Quick Health preset, the bar displays **`✅ Core Systems Nominal`**. Whenever a real issue is detected (in any layout), it turns amber/red and surfaces clickable remediation pills:
- **CPU Thermal / Power Throttling** → Opens **Thermal & Cooling Lab**
- **Pending Windows Reboot** → Click to inspect servicing reboot status
- **No Active Network / DNS Uplink** → Opens **Network Manager**
- **Drive Nearly Full (`≥ 92%` Warning, `≥ 97%` Critical)** → Opens **Disk Map** on that exact drive
- **Drive SMART Alert** → Opens **UltimaDiagX**
- **Recent Crash (`< 7 days`)** → Opens **UltimaDiagX** focused on the `KP-41` or `BSOD 1001` record

---

## Part 2: On-Demand `"Why is my PC slow?"` Bottleneck Check

Click **`🩺 Why is my PC slow?`** in the Dashboard bar, **`🐢 Slowdown Check`** inside **Disk Map**, or press **`Ctrl+K` → `slowdown`**. It runs **strictly on demand** with zero background overhead.

### What Happens During the Check
1. **Live Telemetry Sampling (220 ms delta)**:
   - Measures real per-core CPU % and memory footprint per process (`Top 5 CPU` and `Top 5 RAM` consumers).
   - Inspects CPU/GPU temperatures, PROCHOT/thermal/power throttling, Windows Power Plan, Pagefile Commit %, Enabled Startup Apps, Drive Capacity/SMART Health, Default Route, Pending Reboot, and 24-hour Historian peak spikes.
2. **Bottleneck Scoring (`0–100` Responsiveness Score)**:
   Starts at `100` and subtracts weighted penalties for real bottlenecks:
   - Active CPU Throttling (`-28` thermal / `-18` power limit) or High CPU Temp `≥ 88°C` (`-14`) or GPU Throttle (`-12`) or Degraded Cooling (`-14`)
   - Windows `Power Saver` Plan Active (`-12`)
   - CPU Saturation (`≥ 90%`: `-24`, `≥ 70%`: `-14`, heavy background consumer `≥ 12%`: `-8`)
   - Memory / Commit Pressure (`RAM ≥ 93%` or `Commit ≥ 95%`: `-25`; `RAM ≥ 85%` or `Commit ≥ 88%`: `-15`)
   - Storage Near Capacity (`-10` to `-16`) or SMART Health Warning (`-20`)
   - Startup Bloat (`≥ 12` apps: `-8`, `≥ 20` apps: `-14`, broken shortcuts: `-4`)
   - No Default Route (`-8`) / Windows Servicing Reboot Pending (`-5`)
   - **24h Historian Spike Notice**: If load is currently low but spiked `≥ 88% CPU` or `≥ 90% RAM` earlier in the day, it recommends checking **WriteWatch**.
3. **1-Click Drill-Down & Cleanup**:
   - Use any finding's action button (**Inspect Processes →**, **Free Space in Disk Map →**, **Switch Mode →**, **Review Startup →**, **Open Thermal Lab →**, **Check WriteWatch / SMART →**) to resolve the culprit.
4. **Before / After Re-Check Verification**:
   - Click **`↻ Re-Check & Compare`** in the Slowdown Check dialog.
   - CoreWatch compares the original baseline against your fresh run and highlights every improved delta (`CPU Load`, `RAM %`, `Commit %`, `CPU/GPU Temp`, `Processes`, `Enabled Startup`, `Power Plan`, `Throttle State`).
   - Click **`📋 Copy Summary`** to copy a clean redacted Markdown brief.
