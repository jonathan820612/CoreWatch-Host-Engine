# 🌐 Multi-PC / Homelab Monitor

<!-- SCREENSHOT: homelab.png -->
*![Multi-PC Homelab Screenshot Placeholder](assets/homelab.png)*

Menu location: **`💻 Dev & Work`** → **`🌐 Multi-PC / Homelab`**.

---

## Functions & Features
- **🕸️ CoreWatch LAN Mesh (Dedicated Sub-Section in Homelab)**:
  - **Strict Opt-In (`OFF` by default)**: Zero listening sockets until enabled; binds strictly to private LAN subnets (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`) with UDP discovery (`9178`) + TCP peer server (`9179`).
  - **6-Digit PIN Pairing + DPAPI Keys**: Pair PCs via a one-time 6-digit PIN shown on the target PC; all requests are authenticated with `HMAC-SHA256` + 300s replay protection and peer keys are encrypted at rest with Windows DPAPI.
  - **Granular Per-Peer Permissions & Audit Log**: Independently toggle **Telemetry**, **Workspace (RGB/Profile Sync, Quick-Drop, DiagX Pull)**, and **Alert Forwarding** per peer, with a visible header `🔗 Peer` indicator and local audit log.
  - **Activity Console & Windows Prerequisites Guide**: Built-in color-coded **LAN Mesh Activity Console** (logs every Drop File, Clipboard, Wake, DiagX, Sync, and launch result) and an expandable **Windows Prerequisites & Setup Guide** (Firewall, RDP, OpenSSH, Wake-on-LAN, Deskflow/RustDesk/Moonlight+Sunshine).
  - **Encrypted Quick-Drop & Remote Tools**: Send encrypted clipboard text or files (to `%USERPROFILE%\Downloads\CoreWatch-Drops\`), pull remote **UltimaDiagX** crash briefs, sync **System Profiles / RGB** room-wide, send **Wake-on-LAN**, or launch signed external tools (**Windows RDP**, **SSH**, **Deskflow / Input Leap**, **RustDesk**, **Moonlight**) with zero `SendInput`/RAT hooks.
- **Unified Remote Node Fleet**: Add secondary desktops, home servers, **Proxmox VE** hosts/clusters, or NAS appliances into one telemetry grid.
- **🟠 Proxmox VE Monitoring & VM/LXC Control**:
  - Connects natively over HTTPS (port `8006`, self-signed LAN certificates supported) using the Proxmox REST API (`/api2/json/cluster/resources`).
  - Displays live cluster/node **CPU %**, **RAM GiB**, **Storage Pool usage**, and a **VMs & LXC Containers** table with 1-click **Start**, **Reboot**, **Shutdown**, and **Force Stop** actions.
  - **Setup**: In Proxmox VE, go to **Datacenter → Permissions → API Tokens → Add**, create a token (uncheck *Privilege Separation* or grant `PVEAuditor` + `VM.PowerMgmt`), and paste `user@pam!tokenid=secret` into **API / Agent Token** (encrypted at rest via Windows DPAPI `CryptProtectData`).
- **Multi-Protocol Probing**:
  - **ICMP / TCP Ping**: Up/Down availability + millisecond latency tracking.
  - **HTTP / HTTPS Endpoints**: Status code health checks (local dashboards, NAS UI, Reverse Proxy).
  - **SSH / WinRM / `corewatch-agent` Telemetry**: Optional remote CPU, RAM, and disk utilization checks.
- **Quick Actions**: Probe Now, Launch SSH terminal, Launch RDP (`mstsc.exe`), Open Web UI, and Streamer Mode hostname/IP redaction.
