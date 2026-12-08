# ✍️ WriteWatch (SSD Wear Monitor)

<!-- SCREENSHOT: write-watch.png -->
*![WriteWatch Screenshot Placeholder](assets/write-watch.png)*

Menu location: **`🧰 System`** → **`✍️ WriteWatch (SSD Wear Monitor)`**.

---

## Functions & Features
Detects background processes making constant, unnecessary writes that accelerate SSD flash wear (`TBW`).
- **Process Write Activity (All I/O)**: Polls Win32 `GetProcessIoCounters` deltas across running processes to compute live **Write Rate (`KB/s` / `MB/s`)**, **Total Written (Session)**, and **Projected `GB/Day` Burn Rate**. Because Windows reports process I/O counters across all drives and pipes combined, process write totals are system-wide rather than isolated to a single drive letter.
- **Drive-Level SMART Wear Strip**: Summarizes physical drives, bus type, SMART wear %, health, and current temperatures per physical drive.
- **Opt-In Hot-File Directory Watcher**: Arms `ReadDirectoryChangesW` on a target folder/drive only when toggled on to pinpoint exact hot file paths (with 1-click **Redacted Report Export**).
- **Direct Mitigation Actions**: Open File Location, **Lower Process I/O Priority**, or **End Process**.
