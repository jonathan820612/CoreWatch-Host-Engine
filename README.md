<div align="center">

<img src="images/Icon.png" alt="RustCoreWatch Logo" width="88" />

# RustCoreWatch

**Native Windows 10/11 telemetry dashboard, thermal & fan control lab, standalone hardware RGB studio, always-on-top Micro-HUD, gaming workbench, Android Phone Link, and plugin SDK.**

Built in **native Rust**, **Tauri v2**, **WebView2**, and direct **Win32 / PawnIO SMN+MSR+SMBus / USB HID / NVML / NVAPI / WinHTTP / DPAPI** APIs — zero PowerShell host required, zero background console window.

[![Latest Release](https://img.shields.io/github/v/release/jonathan820612/CoreWatch-Host-Engine?include_prereleases&style=flat-square&color=3b82f6)](https://github.com/jonathan820612/CoreWatch-Host-Engine/releases)
[![Engine](https://img.shields.io/badge/Engine-Rust%20%2B%20Tauri%20v2-DEA584?style=flat-square)](Cargo.toml)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D6?style=flat-square)](https://github.com/jonathan820612/CoreWatch-Host-Engine/releases)
[![Wiki](https://img.shields.io/badge/Docs-Official%20Wiki-2ea44f?style=flat-square)](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki)
[![Support RustCoreWatch on Ko-fi](https://img.shields.io/badge/Ko--fi-Support%20the%20developer-FF6433?style=flat-square&logo=kofi&logoColor=white)](https://ko-fi.com/rustcorewatch)

<br />

<a href="images/dashboard-cover.jpg">
  <img src="images/dashboard-cover.jpg" alt="RustCoreWatch Live Dashboard — Blossom Pulse Theme" width="760" />
</a>

<p><sub><b>Default Theme:</b> Blossom Pulse &nbsp;·&nbsp; Click any alternate theme below to view full size</sub></p>

<table>
  <tr>
    <td align="center" width="33%">
      <a href="images/theme-cyberpunk-neon.jpg">
        <img src="images/theme-cyberpunk-neon.jpg" alt="Cyberpunk Neon Theme" width="240" />
      </a><br />
      <sub><b>Cyberpunk Neon</b></sub>
    </td>
    <td align="center" width="33%">
      <a href="images/theme-daylight-slate.jpg">
        <img src="images/theme-daylight-slate.jpg" alt="Daylight Slate Theme" width="240" />
      </a><br />
      <sub><b>Daylight Slate (Light)</b></sub>
    </td>
    <td align="center" width="33%">
      <a href="images/theme-synthwave-sunset.jpg">
        <img src="images/theme-synthwave-sunset.jpg" alt="Synthwave Sunset Theme" width="240" />
      </a><br />
      <sub><b>Synthwave Sunset</b></sub>
    </td>
  </tr>
</table>

</div>

> [!IMPORTANT]
> **RustCoreWatch is the active flagship edition.**  
> The legacy PowerShell + WinForms edition reached **End-of-Life at [`v0.9.3`](https://github.com/jonathan820612/CoreWatch-Host-Engine/releases/tag/v0.9.3)** and is archived under [`legacy-powershell/`](legacy-powershell/) (bug fixes only).

---

Hello and thanks for checking out my project! My name is Jonathan.  
RustCoreWatch is built to be **modular**: pick only the modules you want during installation, hide anything you don't need later, or extend it with your own scripts and `.rs` plugins via the built-in Plugin SDK. If something is broken, please open an issue—I fix bugs quickly and welcome feedback from every kind of user.

If RustCoreWatch helps you, please consider supporting development on [Ko-fi](https://ko-fi.com/rustcorewatch).

---

## Download & Install

- **Windows 10 / 11 Installer (Recommended)**: Download `RustCoreWatch-*-Setup.exe` from [**GitHub Releases**](https://github.com/jonathan820612/CoreWatch-Host-Engine/releases/latest) (modular dark/light installer).
- **Portable ZIP**: Download `RustCoreWatch-*-Portable.zip` from [**GitHub Releases**](https://github.com/jonathan820612/CoreWatch-Host-Engine/releases/latest) — unzip and run `RustCoreWatch.exe`.
- **WinGet**: `winget install rustcorewatch` *(pending `microsoft/winget-pkgs` merge; local manifest in [`manifests/winget/`](manifests/winget/))*.

> [!TIP]
> **SHA-256 & Signature Verification:** See the **[Building, Signing & Verification Wiki](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Building-and-Verification)** for release checksum verification, Authenticode publisher details, and Defender audit info.

---

## What's New in `v2.4.0-beta.2`

- **📱 Phone Link Phase 1 (Android Hub)**: Live USB & Wireless ADB telemetry (battery, temp, storage), 1-click **`scrcpy` Screen Mirroring**, wireless pairing, screenshots, file push, and media remote controls.
- **🎲 Steam Profile & Game Roulette**: Local VDF/ACF detection + optional DPAPI-encrypted Steam Web API key, owned-vs-installed library tracker, 1-click **Install (`steam://install/`)** & **Play**, and **Game Roulette**.
- **🎮 PlayStation (PS1–PS5) & Multi-Controller Fix**: Native Win32 Raw Input HID decoding for PS4 DualShock 4 & PS5 DualSense (including **Touchpad** & Mic), per-generation SVG visualizers, 60 FPS fused Xbox + PS4 support, and a **Player 1–4 Roster**.
- **📡 Bluetooth Devices**: Renamed from *Gaming Devices*, fixed multi-radio & WinRT Classic/BLE Connect/Disconnect, and added **Scan Nearby to Pair**.
- **📦 Install Center & Activity Log**: Combined Package Managers + Curated Catalog, click-installable `WinGet` / `Chocolatey` / `Scoop` pills, Curated Catalog **Uninstall** buttons, and a shared **Activity Log Drawer**.
- **🖥️ GPU Driver Update Check**: 1-click **`↻ Check`** and **`⬇ Install`** right next to your Display Adapter driver version.
- **🛡️ Anti-Cheat Guardrails**: Automatic **Anti-Cheat Safe Mode** in Game Profiles, protected process/service denylists for **Riot Vanguard / EAC / BattlEye / EA Javelin / FACEIT**, and build-time `Test-AntiCheatAudit.ps1` verification.

> [!NOTE]
> **🛡️ Anti-Cheat Safe by Design:** RustCoreWatch uses zero DLL injection, zero game memory hooks, and ETW-based Micro-HUD FPS (`Microsoft-Windows-DXGI`). See the **[Anti-Cheat Safety & Guardrails Wiki](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Anti-Cheat-Safety)** for PawnIO vs. legacy WinRing0 and ViGEmBus guidance.

For full changelogs (`v2.4.0-beta.2` → `v2.2`), see **[Release Notes](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Release-Notes)**.

---

## Core Modules & Documentation Wiki

Every module in RustCoreWatch has a dedicated guide in the **[Official Wiki](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki)** (`docs/wiki/`):

| Category | Modules & Wiki Guides |
| --- | --- |
| **Core Telemetry** | [📟 Dashboard](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Dashboard) · [🩺 Quick Health Check](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Quick-Health-Check) · [📡 Network](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Network) · [🧭 Tasks & Ports](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Tasks-and-Ports) · [🩺 UltimaDiagX](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/UltimaDiagX) |
| **🎮 Gaming** | [🎲 Steam Profile & Library](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Steam-Profile-and-Library) · [🕹️ Input & HID Lab](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Gamepad-and-Controller-Lab) · [📡 Bluetooth Devices](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Gaming-and-Wireless-Devices) · [🌈 RGB Lighting Studio](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/RGB-Lighting-Studio) · [🛡️ Anti-Cheat Safety](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Anti-Cheat-Safety) |
| **🛡️ Ops & Guard** | [📱 Phone Link (Android Hub)](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Phone-Link) · [🔔 Smart Alerts](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Smart-Alerts) · [📸 Snapshots & Diff](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/System-Snapshots-and-Diff) · [💾 Backup & Sync](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Backup-and-Folder-Sync) · [🔋 Battery](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Battery-and-Peripherals) · [🛡️ Security & Repair](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Security-and-Repair) |
| **🧰 System** | [🌡️ Thermal & Cooling Lab](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Thermal-and-Cooling-Lab) · [📦 App & Install Center](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/App-Center) · [🗺️ Disk Map & Partitioner](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Disk-Map) · [✍️ WriteWatch](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/WriteWatch) · [⚡ Profiles & Scenes](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/System-Profiles-and-Modes) · [🚀 Startup](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Startup-Apps) · [🧩 Devices & Drivers](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Devices-and-Drivers) |
| **💻 Dev & SDK** | [🐙 GitHub](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/GitHub-Manager) · [📋 Jira](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Jira-Manager) · [🐧 WSL](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/WSL-Manager) · [🐳 Docker](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Docker-and-Dev-Services) · [🔐 SSH](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/SSH-and-Certificates) · [🌐 Homelab](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Multi-PC-Homelab) · [🧩 Plugins & SDK](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Plugins-and-Extension-SDK) |

---

## Building from Source & Project Links

```powershell
# All-in-one Clippy + Unit Tests + Release .exe + Portable .zip + Defender Audit
.\build\Build-Beta.ps1 -SkipInstaller
```

- **[Wiki Home](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki)** — Full module-by-module documentation (`docs/wiki/`)
- **[Building, Signing & Verification](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Building-and-Verification)** — Prerequisites, manual `cargo` commands, CLI flags & SHA-256 verification
- **[Plugin SDK Guide](docs/PLUGIN-SDK.md)** — Build custom PowerShell, Python, Node, or auto-compiled Rust `.rs` plugins
- **[Roadmap](ROADMAP.md)** · **[Security Policy](SECURITY.md)** · **[Privacy Policy](PRIVACY.md)** · **[Windows CI](https://github.com/jonathan820612/CoreWatch-Host-Engine/actions/workflows/windows.yml)**

---

## Support & Funding Goals

**RustCoreWatch** is free, open-source, and 100% local-first — no subscriptions, no paywalled features, no accounts, and no telemetry. Every user gets the same level of help and bug fixes regardless of whether they donate.

If RustCoreWatch replaced a stack of heavy vendor utilities or helped you track down a PC issue, you can support ongoing development on Ko-fi:

[![Support RustCoreWatch on Ko-fi](https://img.shields.io/badge/Support%20on-Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/rustcorewatch)

### Current Funding Milestones

| Goal | Target | What It Unlocks |
| --- | --- | --- |
| **1. Trusted Code Signing Certificate** | `$350 / yr` | Digitally sign `RustCoreWatch.exe` and the Setup installer with a trusted Windows Authenticode certificate to eliminate Windows SmartScreen "Unknown Publisher" warnings. |
| **2. Hardware & Bus Test Bench** | `$500` | Dedicated test hardware (SuperIO motherboards, AIO coolers, USB HID RGB controllers, and RAM kits) to expand native hardware support without requiring vendor suites or OpenRGB. |
| **3. Build & Release Infrastructure** | `$15 / mo` | Faster automated Windows CI builds, signed release pipelines, and standalone module editions for `v3.0`. |

### Supporter Levels
*TBD — Any contribution (one-time or monthly) goes directly toward the milestones above, and supporters can optionally be thanked by name in the repository credits.*

### Other Ways to Help (Free!)
- ⭐ **Star the repository** so more Windows & Rust users discover it.
- 🐛 **Report bugs & hardware sensor layouts** (SuperIO chips, RGB VID/PIDs, AIO controllers) via [GitHub Issues](https://github.com/jonathan820612/CoreWatch-Host-Engine/issues).
- 🔀 **Share it** with friends who are tired of heavy RGB, fan, and monitoring suites.
