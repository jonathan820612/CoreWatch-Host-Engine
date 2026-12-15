# 🧭 Tasks, Services & Ports

<!-- SCREENSHOT: tasks-ports.png -->
*![Tasks and Ports Screenshot Placeholder](assets/tasks-ports.png)*

Button location: Top Navigation Bar → **`🧭 Tasks & Ports`**.

> [!NOTE]
> **Anti-Cheat Protection Guardrail:** Core Windows processes/services and active anti-cheat executables/services (`vgc`, `vgk`, `vgtray`, `easyanticheat*`, `beservice`, `bedaisy`, `eaanticheat*`, `faceit*`, `ace-*`, `sguard64`, `ricochet`) are protected and cannot be terminated or stopped mid-match. See **[Anti-Cheat Safety & Guardrails](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/wiki/Anti-Cheat-Safety)**.

---

## Sub-Views & Controls

### 1. Processes
- Live sortable list of running Windows processes (`Name`, `PID`, `CPU %`, `RAM MiB`, `Elevated`, `Suspended`, `Executable Path`).
- **Search & Filter**: Filter by name, PID, elevated status, or resource hogging.
- **Context Menu & Actions**:
  - **Open File Location** in Explorer
  - **Set Process Priority** (`Idle`, `Below Normal`, `Normal`, `Above Normal`, `High`)
  - **End Process** (with confirmation when enabled)

### 2. Services (Windows SCM Inspector)
- Direct native enumeration via `advapi32.dll` Service Control Manager (`QueryServiceStatusEx` / `QueryServiceConfigW`).
- Automatically flags **Stopped Automatic Services** in red (`Auto` start services that are not currently running—great for spotting crashed audio, network, or update services).
- **Admin Controls**: Start, Stop, Restart, or change Startup Type.

### 3. Listening Ports (TCP / UDP)
- Queries native Windows socket tables (`GetExtendedTcpTable` / `GetExtendedUdpTable`) mapping every open listening port (`0.0.0.0`, `::`, `127.0.0.1`) directly to its owning PID and executable.
- Distinguishes TCP vs UDP with color pills and receives direct cross-links from **Docker & Dev Services**.
