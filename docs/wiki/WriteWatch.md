# ✍️ WriteWatch (SSD Wear Monitor)

<!-- SCREENSHOT: write-watch.png -->
*![WriteWatch Screenshot Placeholder](assets/write-watch.png)*

Menu location: **`🧰 System`** → **`✍️ WriteWatch (SSD Wear Monitor)`**.

---

## Functions & Features
Detects background processes making constant, unnecessary writes that accelerate SSD flash wear (`TBW`).
- **Live Process Write Leaderboard**: Polls Win32 `GetProcessIoCounters` deltas across running processes to compute live **Write Rate (`KB/s` / `MB/s`)**, **Total Written (Session)**, and **Projected `GB/Day` Burn Rate**.
- **Constant Writer Classification**: Automatically tags persistent writers exceeding burn-rate thresholds (such as telemetry agents, updaters, shader compilers, or verbose log loops).
- **Drive SMART & Wear Strip**: Summarizes physical drives, bus type, SMART wear %, health, and current temperatures.
- **Opt-In Hot-File Directory Watcher**: Arms `ReadDirectoryChangesW` on a target folder/drive only when toggled on to pinpoint exact hot file paths (with 1-click **Redacted Report Export**).
- **Direct Mitigation Actions**: Open File Location, **Lower Process I/O Priority**, or **End Process**.
