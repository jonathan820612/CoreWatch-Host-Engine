# Ops & Guard Modules

Every module under **🛡️ Ops & Guard** — focused on proactive protection, patching, backups, and Windows security/repair.

---

## 1. 🔔 Smart Alerts & Watchdog Rules

<!-- SCREENSHOT: smart-alerts.png -->
*![Smart Alerts Screenshot Placeholder](assets/smart-alerts.png)*

- Evaluates configurable threshold rules on live telemetry (CPU Temp, GPU Temp, CPU Load, RAM %, Storage Free %, Drive Health, Network Status) on a lightweight background tick even when minimized to tray.
- **Actions on Trigger**: Native Windows Toast notifications, optional alert audio chime, optional RGB flash alert reaction, and cooldown throttling so a sustained spike doesn't spam notifications.
- Global **Mute / Unmute All Alerts** syncs live with System Tray and **Automation Scenes**.

---

## 2. 🔄 Unified Update Center

<!-- SCREENSHOT: update-center.png -->
*![Unified Update Center Screenshot Placeholder](assets/update-center.png)*

- Unified scan across **WinGet Package Upgrades**, **Windows Updates**, **PowerShell / SDK Runtimes**, and **CoreWatch Self-Update**.
- Strip ANSI spinners from WinGet output for clean tabular parsing (`Name`, `ID`, `Installed`, `Available`, `Source`).
- Supports **Update Selected**, **Update All**, **Pin / Ignore Package**, and one-click CoreWatch installer self-update verification (authenticode publisher + SHA-256 checksum).

---

## 3. 📸 System Snapshots & Diff

<!-- SCREENSHOT: snapshots-diff.png -->
*![System Snapshots and Diff Screenshot Placeholder](assets/snapshots-diff.png)*

- Captures lightweight JSON **System State Snapshots** (installed apps, startup entries, Windows services, PnP drivers, hosts file, network config) alongside optional native Windows **System Restore Points**.
- **Before vs. After Diff View**: Pick any two snapshots to immediately see `Added`, `Removed`, and `Changed` items—ideal before and after driver updates or software installs.

---

## 4. 💾 Backup & Folder Sync Manager

<!-- SCREENSHOT: backup-sync.png -->
*![Backup and Folder Sync Screenshot Placeholder](assets/backup-sync.png)*

- Configures reusable incremental or mirror sync jobs backed by native Windows **`robocopy.exe`** (multi-threaded, restartable, junction-safe) targeting local disks, external USB drives, or UNC NAS shares.
- Supports **Custom Ignore Patterns**, **Dry-Run Simulation** (shows exact files that would copy/delete before touching data), and persistent per-job **Run History Logs**.

---

## 5. 🔋 Battery & Wireless Peripherals

<!-- SCREENSHOT: battery-peripherals.png -->
*![Battery and Peripherals Screenshot Placeholder](assets/battery-peripherals.png)*

- Reads ACPI battery telemetry (`Design Capacity` vs `Full Charge Capacity`, **Wear %**, **Cycle Count**, charge rate mW, AC/DC state) via native Win32 power APIs.
- Launches native Windows `powercfg /batteryreport` and `powercfg /sleepstudy` HTML diagnostics.
- Queries Bluetooth GATT/PnP battery properties (`DEVPKEY_Device_BatteryPercentage`) for wireless mice, keyboards, headsets, and controllers.

---

## 6. 🛡️ Security & Repair Toolkit

<!-- SCREENSHOT: security-repair.png -->
*![Security and Repair Screenshot Placeholder](assets/security-repair.png)*

- **Security Posture Audit**: BitLocker volume status, TPM readiness, Windows Defender real-time/tamper protection, Firewall profiles, Secure Boot / HVCI, RDP status, `hosts` file integrity, Windows Proxy settings, and PATH environment inspection.
- **Native Repair Actions** *(Admin)*: Direct buttons for **`DISM /Online /Cleanup-Image /RestoreHealth`**, **`sfc /scannow`**, **`chkdsk /scan`**, and Winsock/DNS reset with live streaming output.
- **1-Click IT Support Bundle (`.zip`)**: Collects redacted system info, diagnostics summary, network state, and service status into an encrypted-safe support archive.
