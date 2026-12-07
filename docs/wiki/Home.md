# RustCoreWatch Official Wiki

Welcome to the official **RustCoreWatch** documentation & modding wiki (`v2.3.x`).  
RustCoreWatch is a **100% native Rust + Tauri v2 + WebView2** Windows 10/11 telemetry host engine, thermal & fan control lab, hardware RGB studio, crash diagnostics workstation, and developer/sysadmin workbench — built with zero background PowerShell processes and direct Win32 kernel/driver bindings.

> [!NOTE]
> **Screenshot Placeholders:** Sections throughout this wiki contain `<!-- SCREENSHOT: ... -->` markers and `![Screenshot Placeholder](...)` tags ready for screenshots to be dropped into `docs/wiki/assets/`.

---

## Navigation & Wiki Sections

1. **[Dashboard & Quick Health Guide](Dashboard-and-Quick-Health.md)**
   - Adaptive Command Header, Window Controls (`Lock`, `Pin`, `F11`), `Ctrl+K` Command Palette
   - All 7 Dashboard Cards, Per-Card Typography & Style, Layout Profiles, Theme Studio & Micro-HUD
   - **How the Quick Health Check Works** (`Quick Health` Strip + On-Demand `"Why is my PC slow?"` Check & Before/After Diff Verifier)
2. **[Core Telemetry, Network & Diagnostics](Core-Diagnostics-and-Network.md)**
   - **Network Manager**: Adapters, Ordered 4-Stage Connection Check, Intermittent Dropout Recorder, Wi-Fi & Routing
   - **Tasks, Services & Ports**: Live Process Monitor, Services Inspector, Listening TCP/UDP Sockets
   - **UltimaDiagX**: 10-Channel Event Scanner, Crash Brief, 8-Subsystem Matrix, Error Code Translator, Solved Event Retention (72h Auto-Purge)
3. **[System, Storage & Thermal Modules](System-and-Storage-Modules.md)**
   - **Thermal & Cooling Lab**, **WriteWatch (SSD Wear & Live Write Monitor)**, **Disk Map**, **System Profiles & Automation Scenes**, **Startup Apps**, **Installed Apps & App Mover**, **App Installer**, **Devices & Drivers Tree**, **File Organizer**, **SMB Sharing Center**
4. **[Ops & Guard Modules](Ops-and-Guard-Modules.md)**
   - **Smart Alerts & Watchdog**, **Unified Update Center**, **System Snapshots & Diff**, **Backup & Folder Sync**, **Battery & Wireless Peripherals**, **Security & Repair Toolkit**
5. **[Dev & Work + Gaming Modules](Dev-Work-and-Gaming-Modules.md)**
   - **GitHub Manager**, **Jira Manager**, **WSL Manager**, **Docker & Local Dev Services**, **SSH & Certificates**, **Multi-PC / Homelab Monitor**, **Gamepad & Controller Lab**, **Gaming & Wireless Devices**, **RGB Lighting Studio**
6. **[Modding, Customization & Plugin SDK Guide](Modding-and-Plugin-SDK.md)**
   - Complete Plugin SDK reference (`plugin.json`, `stdin` telemetry JSON, `stdout` card schema)
   - PowerShell, Python, Node.js, **Single-File Auto-Compiled Rust (`.rs`)**, and **Precompiled Cargo `.exe`** tutorials
   - Theme presets, Custom Layout Profiles, Card Style Overrides, and Data Directories

---

## How RustCoreWatch Telemetry Works

| Subsystem | Native API / Driver Pipeline | Privileges |
| --- | --- | --- |
| **CPU, RAM, GPU, Network (Fast Loop)** | Win32 PDH counters, `GlobalMemoryStatusEx`, `GetSystemTimes`, `nvml.dll`, `GetIfTable2` | Standard User |
| **CPU Die Temps & Package Power** | Direct PawnIO Kernel Driver (`AMDFamily17.bin` SMN `0x59800` / `IntelMSR.bin` MSR `0x19C` + RAPL) | Admin + PawnIO |
| **Motherboard Fans, PWM & Temps** | Direct PawnIO `LpcIO.bin` (ITE `IT8688E`/`IT8792E` & Nuvoton `NCT677x`/`NCT679x`), plus USB HID AIO & HWiNFO64 SM2 / LHM WMI | Admin + PawnIO (HWiNFO/AIO work in Standard User) |
| **Storage SMART & Temperatures** | Multi-tier Win32 `IOCTL_STORAGE_QUERY_PROPERTY` (Props 14/15 & NVMe Log Page `0x02`), `IOCTL_ATA_PASS_THROUGH`, plus WMI `MSFT_Disk` / `MSFT_StorageReliabilityCounter` | Mixed (full SMART/NVMe/ATA requires Admin) |
| **GPU Temps, Fans, Clocks & RGB** | NVIDIA `nvml.dll` (`nvapi64.dll` for GPU RGB), DXGI/WMI fallback | Standard User |
| **Windows Event Logs & BSODs** | Native `wevtapi.dll` (`EvtQuery`, `EvtRender`, `EvtFormatMessage`) + `C:\Windows\Minidump` & `MEMORY.DMP` parser | Standard User (some Security/WHEA records benefit from Admin) |
| **WriteWatch Live I/O** | Win32 `GetProcessIoCounters` delta sampling across live processes + optional opt-in `ReadDirectoryChangesW` watcher | Standard User |
| **Secrets & Credentials** | Windows DPAPI (`CryptProtectData` per-user encrypted blobs) in `%LOCALAPPDATA%\CoreWatch\` | Standard User |

### Data & Configuration Locations
- **Preferences, Theme, Card Styles, Layout Profiles, DiagX Solved Keys**: `%LOCALAPPDATA%\CoreWatch\dashboard-preferences.json`
- **Custom Wallpaper**: `%LOCALAPPDATA%\CoreWatch\dashboard-wallpaper`
- **Plugin Discovery Folders**: `%LOCALAPPDATA%\CoreWatch\plugins\<id>\` and `<install-dir>\plugins\<id>\`
- **24h Historian Metrics**: `%LOCALAPPDATA%\CoreWatch\historian.json` (low-write dirty-flagged cache)
- **Telemetry / Export Output**: `%USERPROFILE%\Documents\CoreWatch Exports\` (or custom folder in **Settings → Directories**)
