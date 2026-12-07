# Dev & Work + Gaming & RGB Modules

Covers **💻 Dev & Work** and **🎮 Gaming** modules.

---

## Part 1: 💻 Dev & Work Modules

### 1. 🐙 GitHub Manager (`github`)
<!-- SCREENSHOT: github-manager.png -->
*![GitHub Manager Screenshot Placeholder](assets/github-manager.png)*
- Scans configured local Git root directories (`git status`, current branch, ahead/behind, dirty files).
- 1-click **Open in VS Code**, **Open Terminal**, **Pull / Fetch**, **Clone Repo**, and browse GitHub Releases via GitHub API / `gh` CLI (PAT encrypted via Windows **DPAPI**).

### 2. 📋 Jira Manager (`jira`)
<!-- SCREENSHOT: jira-manager.png -->
*![Jira Manager Screenshot Placeholder](assets/jira-manager.png)*
- Connects to Jira Cloud or Data Center (`DPAPI`-stored API token).
- Filter assigned issues or run custom **JQL** queries, transition issue workflow status, post comments, log work time, and create new Jira issues without leaving CoreWatch.

### 3. 🐧 WSL Manager (`wsl`)
<!-- SCREENSHOT: wsl-manager.png -->
*![WSL Manager Screenshot Placeholder](assets/wsl-manager.png)*
- Lists installed Windows Subsystem for Linux distros (`wsl.exe -l -v` UTF-16LE parser) with running state, WSL version (1/2), and `.vhdx` footprint.
- Launch terminal directly into any distro, install from online catalog, Export/Import `.tar`, **`Compact VHDX`** to reclaim disk space, shutdown WSL, and edit `.wslconfig` safely without clobbering unknown keys.

### 4. 🐳 Docker & Local Dev Services (`docker`)
<!-- SCREENSHOT: docker-services.png -->
*![Docker and Services Screenshot Placeholder](assets/docker-services.png)*
- Live Docker / Podman container status (`Start`, `Stop`, `Restart`, `Tail Logs`), image & volume **Prune**, and clickable **Host Port Bindings** jumping straight to **Tasks & Ports**.
- Scans local Windows dev services (`PostgreSQL`, `Redis`, `MySQL`, `IIS`, `Nginx`, `SSH`, etc.) for quick 1-click toggles.

### 5. 🔐 SSH & Certificate Inspector (`sshcerts`)
<!-- SCREENSHOT: ssh-certs.png -->
*![SSH and Certificates Screenshot Placeholder](assets/ssh-certs.png)*
- Parses `~/.ssh/config` hosts (`Host`, `HostName`, `User`, `Port`, `IdentityFile`) with 1-click terminal SSH launch, SSH key generation (`ed25519`/`rsa`), and public key copy.
- Audits Windows `Cert:\LocalMachine\My` & `CurrentUser\My` stores natively via Win32 `Crypt32.dll`, flagging expired or soon-expiring (`< 30 days`) TLS/code-signing certificates.

### 6. 🌐 Multi-PC / Homelab Monitor (`homelab`)
<!-- SCREENSHOT: homelab-monitor.png -->
*![Homelab Monitor Screenshot Placeholder](assets/homelab-monitor.png)*
- Monitor remote servers, NAS boxes, or secondary desktops from one pane via **ICMP/TCP Ping**, **HTTP/HTTPS health endpoints**, **SSH command probes**, or **WinRM**.
- Includes latency sparklines, online/offline badges, and quick SSH launch.

---

## Part 2: 🎮 Gaming Modules

### 7. 🎮 Gamepad & Controller Diagnostics Lab (`gamepad`)
<!-- SCREENSHOT: gamepad-lab.png -->
*![Gamepad Lab Screenshot Placeholder](assets/gamepad-lab.png)*
- Real-time **XInput + Raw HID + W3C Gamepad** telemetry visualizer.
- **Stick Drift & Deadzone Tester**: Measures resting center offset and deadzone jitter.
- **360° Circularity Error Analyzer**: Maps thumbstick sweep coverage and calculates average axial circularity error %.
- **Trigger Travel & Auto-Rescale**: Verifies `0–100%` linear analog trigger range and detects worn rubber membranes/weak maximums.
- **Button Chatter & Polling Rate (`Hz`)**: Detects switch contact bounce spikes and measures real USB/Bluetooth polling rate.
- **Dual-Motor Rumble Tester**: Independent Low-Frequency (Left) and High-Frequency (Right) vibration sliders + Windows `joy.cpl` shortcut.

### 8. 🎧 Gaming & Wireless Device Manager (`gamingdevices`)
<!-- SCREENSHOT: gaming-devices.png -->
*![Gaming and Wireless Devices Screenshot Placeholder](assets/gaming-devices.png)*
- Unified view of wired/wireless controllers, HOTAS/flight sticks, headsets, earbuds, gaming mice/keyboards, and paired phones.
- Live Bluetooth battery % meters + **1-Click Set Default Audio Output / Communications Device**.

### 9. 🌈 RGB Lighting Studio (`rgbstudio`)
<!-- SCREENSHOT: rgb-studio.png -->
*![RGB Lighting Studio Screenshot Placeholder](assets/rgb-studio.png)*
- **100% Standalone Native Backends** (no Razer Synapse / iCUE / Armoury Crate bloat required):
  - **USB HID**: Direct native packets (Razer Chroma, Corsair iCUE, SteelSeries, Logitech, Gigabyte RGB Fusion USB, NZXT) with safe single-color varstore writes & packet checksums.
  - **NVIDIA NVAPI (`nvapi64.dll`)**: Direct GPU LED logo/shroud I²C control.
  - **PawnIO SMBus (`SmbusI801.bin` / `SmbusPIIX4.bin`)**: Direct DDR4/DDR5 DRAM & ENE/Corsair Vengeance/Dominator SPD SMBus RGB control (`Admin + PawnIO`).
  - **Windows 11 Dynamic Lighting** + **OpenRGB SDK bridge** support.
- **Lighting Effects**: `Static`, `Breathing`, `Color Cycle`, `Theme Accent Sync`, **`Live CPU/GPU Thermal Reactive Gradient`**, and **`Blackout`** (clears pinned overrides & flashes).
