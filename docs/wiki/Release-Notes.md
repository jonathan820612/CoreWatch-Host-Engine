# Release Notes

---

## RustCoreWatch `v2.4.0-beta.2` *(Latest Pre-Release on `v3.0-dev`)*

- **🛡️ Strict Anti-Cheat Safe Mode & Guardrails**:
  - Automatic detection of **Riot Vanguard**, **Easy Anti-Cheat**, **BattlEye**, **EA Javelin**, **FACEIT**, and **ACE** with a live **`🛡️ AC Safe`** header badge: auto-pauses `RIDEV_INPUTSINK` Raw Input, disconnects `ViGEmBus`, skips `OpenProcess(PROCESS_SET_INFORMATION)` on game PIDs in Game Profiles, protects anti-cheat processes/services in Tasks & WriteWatch, removes legacy `LibreHardwareMonitor` (`WinRing0`) from default installer presets, and runs `build/Test-AntiCheatAudit.ps1` on every build.
- **📱 Phone Link Phase 1 (Android Hub via ADB + `scrcpy`)**:
  - Live Android device telemetry (battery %, temperature, charging state, Android version, storage usage, Wi-Fi IP), 1-click **Screen Mirroring (`scrcpy`)** with FPS/Stay-Awake/Screen-Off options, Wireless ADB Pair & Connect, 1-click screenshots, file push to `/sdcard/Download/`, and media/navigation remote controls, plus 1-click portable HTTPS ZIP installation for `ADB` and `scrcpy` (works in both Standard User and Admin mode).
- **🎲 Steam Profile & Library + Game Roulette**:
  - Zero-config local Steam VDF/ACF detection + optional DPAPI-encrypted Steam Web API key for full owned-vs-installed library tracking, playtime/backlog metrics, 1-click **Install (`steam://install/`)** & **Play**, and an interactive **Game Roulette**.
- **🎮 PlayStation (PS1–PS5) & Multi-Controller Upgrade**:
  - Native Win32 Raw Input HID decoding for PS4 DualShock 4 (USB & Bluetooth, including **Touchpad**) and PS5 DualSense (**Touchpad & Mic Mute**), dynamic per-generation SVG layouts (PS1–PS5, Xbox, Switch), fused 60 FPS Xbox W3C + XInput, and a **Player 1–4 Roster** with **Make P1** priority.
- **📡 Bluetooth Devices Overhaul**:
  - Renamed from *Gaming Devices* to **Bluetooth Devices**, fixed multi-radio & WinRT Classic/BLE Connect/Disconnect handshakes, and added in-app **Scan Nearby to Pair**.
- **📦 App Center → Install Center & Activity Log**:
  - Combined Package Managers + Curated Catalog into **Install Center**, made red `OFF` manager pills click-installable, added **Uninstall** buttons to installed Curated Catalog cards, and added a shared **Activity Log Drawer**.
- **🖥️ Display Adapter Driver Update Check**:
  - Added 1-click **`↻ Check`** and **`⬇ Install`** controls next to the GPU driver version (converting NVIDIA WDDM strings like `32.0.16.2147` → `621.47` and querying official WHQL releases).
- **🤖 Automated GitHub Actions Release Pipeline**:
  - Added `.github/workflows/release.yml` (Node 24–native actions) to run `Test-AntiCheatAudit.ps1`, Clippy, unit tests, JS syntax checks, `Build-Beta.ps1`, and `Test-DefenderAudit.ps1` and publish `Setup.exe`, `Portable.zip`, and `SHA256SUMS.txt` directly from public source.

---

## RustCoreWatch `v2.4.0-beta.1`

- **🛡️ Full 3-Tier Hardware, Data, OS & Wear Safety Hardening**:
  - Locked minimum cooling safety floors (**AIO Pump ≥ 35%**, **CPU Fan ≥ 20%**, **GPU Fan ≥ 30%**), emergency thermal failsafe override (`≥ 90°C CPU / ≥ 86°C GPU / ≥ 50°C Coolant`), laptop SuperIO guards, SMBus/PCI mutex coordination, and 3-second max XInput rumble auto-stop.
  - Protected core Windows services, typed `FORMAT` / `DELETE` tokens in Disk Partitioner, Backup & Sync `/MIR` guards, File Organizer atomic staging, and `KillOnCloseJob` sandboxing for Plugins & SDK.
  - ATA `CHECK POWER MODE` (`0xE5`) to avoid waking spun-down HDDs, ≤ 14 Hz SMBus/NVAPI Rainbow pacing, Micro-HUD `KillTimer` suspension, and 72-hour automatic solved-issue purging in UltimaDiagX.
- **📚 34-Page Official Documentation Wiki**: Added module-by-module guides under `docs/wiki/`.

---

## RustCoreWatch `v2.3.0-beta.9`

- **⛶ Borderless Full Screen (`F11`), Adaptive Header & Per-Card Typography**: Progressive `ResizeObserver` header density, per-card font sizing/style, and live pop-out sync.
- **🟢🟡🔴 3-State Live Telemetry Control & `PRIVACY.md`**: Cycle `Live` → `Paused` → `Off` directly from the header pill.
- **🩺 UltimaDiagX Crash Brief & Context Menus**: Plain-English `"Why did my PC restart?"` verdict card, atomic Mark Solved/Restore, and redacted Markdown exports.
- **🖥️ Modular Micro-HUD & Anti-Cheat-Safe ETW FPS Counter**: 9 reorderable tiles, 3 layout styles, and zero-injection ETW DXGI FPS + 1% Lows.
- **🧠 Low-Memory Mode & Lazy Frontend**: 53–69% lower private RAM and ~7 MB host working set in tray.

---

## RustCoreWatch `v2.2`

- **🛠️ ViGEmBus 250 Hz Virtual Controller Bridge & DirectInput Calibration**
- **🌈 Standalone Native RGB Lighting Studio** (Win32 USB HID, NVAPI I2C, PawnIO SMBus, Windows 11 Dynamic Lighting)
- **🌡️ Thermal & Cooling Lab** (Ryzen SMN, Intel MSR/RAPL, NVML, AIO USB HID, SuperIO PWM & bearing health diagnostics)
- **⚡ Native Rust `.rs` Plugin SDK & SHA-256 Verified Auto-Updater**
