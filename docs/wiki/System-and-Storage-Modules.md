# System, Storage & Thermal Modules

Every module under **⚙️ System** (plus Storage utilities accessible from Dashboard Storage cards).

---

## 1. 🌡️ Thermal & Cooling Lab

<!-- SCREENSHOT: thermal-lab.png -->
*![Thermal and Cooling Lab Screenshot Placeholder](assets/thermal-lab.png)*

### Hardware Telemetry Backends
- **Pure-Rust CPU (`AMDFamily17.bin` / `IntelMSR.bin`)**: Reads AMD Ryzen Tctl/Tdie + CCD sensors via SMN `0x59800` and Intel Core package temps + RAPL watts via MSRs (`Admin + PawnIO`).
- **Pure-Rust SuperIO (`LpcIO.bin`)**: Direct ITE (`IT8688E`, `IT8792E`/`0x8733`, `IT8686E`, `IT8689E`, `IT8665E`, `IT8696E`, etc.) and Nuvoton (`NCT677x`/`NCT679x`) EC telemetry & manual PWM fan control (`Admin + PawnIO`), with automatic BIOS SmartGuardian restoration on reset/exit.
- **NVML (GPU)**: NVIDIA GPU core temp, power draw, fan tachometer, zero-dB idle detection, and per-fan PWM control (`nvml.dll`, Standard User).
- **USB AIO HID**: Direct HID polling & duty control for NZXT Kraken, Corsair Commander/iCUE, and Aquacomputer USB liquid coolers.
- **NVMe / SMART**: Multi-tier native SSD/HDD temperature probes (`IOCTL_STORAGE_QUERY_PROPERTY` 14/15, NVMe Log Page `0x02`, `IOCTL_ATA_PASS_THROUGH` SMART `0xC2`/`0xBE`, and WMI `MSFT_StorageReliabilityCounter` fallback) + ACPI Thermal Zones.
- **HWiNFO64 SM2 / LHM WMI Bridge**: Optional Standard User fallback reading `Global\HWiNFO_SENS_SM2` shared memory or `root\LibreHardwareMonitor` / `root\OpenHardwareMonitor` WMI.

### Functions & Diagnostics
- **Cooling Presets**: `Auto (BIOS)`, `Silent`, `Balanced`, `Performance`, `Max 100%`.
- **Per-Header Controls**: Hardware Auto restore, Manual PWM slider (`0–100%` with **35% Pump Safety Floor** enforced when role is `pump`), and interactive **4-Point Custom Fan Curves** with configurable sensor binding & hysteresis.
- **Fan & Pump Health Check**: Steps controllable channels through `45% → 75% → Auto` (~5s) to verify PWM responsiveness, detect stalled/blocked fans or cavitation, and learn RPM-vs-PWM baselines.
- **Header Tagging, Hide & Silence**: Rename headers (e.g., `Arctic AIO Pump`), assign roles (`pump`, `cooler`, `cpu`, `chassis`, `vrm`, `gpu`), hide unused motherboard pins, or silence false-positive alerts.

---

## 2. ✍️ WriteWatch (Live SSD Write & Wear Monitor)

<!-- SCREENSHOT: write-watch.png -->
*![WriteWatch Screenshot Placeholder](assets/write-watch.png)*

### What It Does
Detects apps and background agents making excessive or arbitrary SSD writes that burn through flash TBW endurance.
- **Live Per-Process I/O Rate**: Samples `GetProcessIoCounters` deltas across running processes (bytes written/sec, cumulative session MiB/GiB, I/O priority, and **GB/Day projected burn rate**).
- **Constant Writer Detection**: Flags persistent background writers exceeding burn-rate thresholds (e.g. bloatware loggers, updaters, shader caches).
- **Drive SMART & TBW Health Strip**: Displays volume bus type, health, wear %, and temperature.
- **Opt-In Hot-File Directory Watcher**: Arms `ReadDirectoryChangesW` on a selected folder/drive only when requested, ranking the top hottest written file paths with 1-click **Redact User/Machine Paths** export.
- **Actions**: Open File Location, **Lower I/O Priority**, or **End Process**.

---

## 3. 🗺️ Disk Map & Disk Partitioner

<!-- SCREENSHOT: disk-map.png -->
*![Disk Map Screenshot Placeholder](assets/disk-map.png)*

- **Largest Offenders First**: Leads with top space-consuming folders/files and **Recoverable Space Estimate** ahead of the treemap, paired with **Safe Recycle Bin Preview** and inline Drive SMART Warnings.
- **Cloud-Stub Awareness**: Detects Win32 `FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS` / offline flags so OneDrive / iCloud online-only stubs are clearly distinguished from actual local SSD bytes used.
- **Canvas Treemap & Extension Breakdown**: Interactive zoomable folder treemap alongside file-extension size aggregation (`.mp4`, `.vhdx`, `.iso`, etc.).
- **Disk Partitioner** *(Modal)*: Non-destructive partition layout & volume health inspector.

---

## 4. ⚡ System Profiles & Unified Automation Scenes

<!-- SCREENSHOT: system-profiles-scenes.png -->
*![System Profiles and Scenes Screenshot Placeholder](assets/system-profiles-scenes.png)*

- **Standalone Profiles**: `Normal`, `Work / Focus`, `Gaming`, `Streaming / Present`, `Night`, plus user-created custom profiles controlling Windows **Power Plan**, **Do Not Disturb (Focus Assist)**, **Keep Screen Awake** (`SetThreadExecutionState`), and **Windows Night Light** warmth/toggle.
- **Unified Automation Scenes**: Binds **Profile + Thermal Curve Preset + RGB Preset + Micro-HUD Visibility + Smart Alert Mute** into 1-click scenes (`Focus Workstation`, `Gaming Overdrive`, `Silent Night / Stealth`, `Max Cooling & Benchmark`) and supports **Auto-Activate when game/app `.exe` launches** with automatic baseline revert on exit!

---

## 5. Additional System Utilities

- **🚀 Startup Apps (`startup`)**: View, enable/disable, add, or delete Windows Run/RunOnce registry & Startup folder entries, highlighting broken missing targets (`File Not Found`).
- **📦 Installed Apps & App Mover (`apps`)**: Software inventory with lazy folder-size computation, Uninstall/Modify launchers, and **Cross-Drive App Mover** (safely moves portable/game directories and links junctions).
- **⬇️ App Installer (`appstore`)**: Curated dev/utility catalog + live WinGet search, batch silent installs, and bulk upgrades.
- **🧩 Devices & Drivers (`devices`)**: Categorized PnP device tree showing driver dates, versions, aging driver badges (`> 3 yr`), status errors, Enable/Disable/Restart controls, and official vendor update search links.
- **🗂️ File Organizer (`organizer`)**: Rule-based Downloads/folder sorter with dry-run plan preview and 1-click full **Undo Last Sort**.
- **📂 SMB Sharing Center (`sharing`)**: Inspects active Windows SMB shares, local paths, and share permissions with 1-click create/remove share workflows.
