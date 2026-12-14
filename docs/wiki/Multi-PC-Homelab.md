# 🌐 Multi-PC / Homelab Monitor

<!-- SCREENSHOT: homelab.png -->
*![Multi-PC Homelab Screenshot Placeholder](assets/homelab.png)*

Menu location: **`💻 Dev & Work`** → **`🌐 Multi-PC / Homelab`**.

---

## Functions & Features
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
