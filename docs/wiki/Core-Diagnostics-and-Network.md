# Network, Tasks & Ports, and UltimaDiagX

---

## 1. 📡 Network Manager & Diagnostics

<!-- SCREENSHOT: network-manager.png -->
*![Network Manager Screenshot Placeholder](assets/network-manager.png)*

### Features & Sub-Views
- **Adapters & IPv4/DNS**: Lists every physical/virtual NIC with MAC, link speed, driver metadata, IPv4/IPv6 addresses, default gateway, DNS servers, and ARP/neighbor reachability. Supports **DHCP vs Static IPv4/DNS switching** (Admin) and **Release/Renew DHCP** or **Flush DNS Cache**.
- **Ordered 4-Stage Connection Check** (`Diagnostics` sub-tab):
  Runs a sequential 4-stage pipeline so you instantly see *where* connectivity fails:
  1. **Adapter** (Up/Link & IPv4 present)
  2. **Gateway** (ICMP latency, jitter, packet loss %)
  3. **DNS** (Multi-host DNS resolution latency & failure rate)
  4. **Internet** (External HTTP/ICMP reachability & latency stability)
- **Intermittent Dropout Recorder** *(Opt-In)*:
  - Arms only while explicitly started for a configurable short window (`5–30 min`), pinging gateway/target cleanly and capturing dropout bursts, min/avg/max latency, jitter spikes, and packet loss.
  - Zero background logging when disarmed. Includes **1-Click Redacted Export** safe to share with your ISP or support team.
- **Ping, Traceroute, Port Tester, Wi-Fi Signal (RSSI) & Routing Table**: Dedicated diagnostic utilities in one native panel without external CMD popups.

---

## 2. 🧭 Tasks, Services & Ports

<!-- SCREENSHOT: tasks-services-ports.png -->
*![Tasks Services and Ports Screenshot Placeholder](assets/tasks-services-ports.png)*

### Features & Sub-Views
- **Live Processes**: Fast sortable process table showing PID, CPU %, RAM working set, executable path, elevated/suspended state, priority class, and right-click actions (`Inspect`, `Set Priority`, `Open File Location`, `Restart/End Process`).
- **Windows Services Health Inspector**: Lists Win32 services via `advapi32` SCM with startup type (`Auto`, `Manual`, `Disabled`) and highlights **Stopped Automatic Services** in red for quick troubleshooting, plus **Start / Stop / Restart** actions (Admin).
- **Listening Ports (TCP/UDP)**: Maps every open `0.0.0.0` / `::` / loopback socket (`GetExtendedTcpTable` / `GetExtendedUdpTable`) directly to its owning PID and process name with clickable cross-links from Docker & System processes.

---

## 3. 🩺 UltimaDiagX — System Diagnostics & Crash Analysis

<!-- SCREENSHOT: ultimadiagx.png -->
*![UltimaDiagX Screenshot Placeholder](assets/ultimadiagx.png)*

### Architecture & How Scans Work
UltimaDiagX queries **10 Windows Event Log channels in parallel** using native `wevtapi.dll` (`System`, `Application`, `Setup`, `WHEA/Errors`, `Ntfs/Operational`, `WindowsUpdateClient`, `WLAN-AutoConfig`, `DHCP-Client`, `Windows Defender`, and `TaskScheduler`), correlates **Windows Reliability Monitor** index + **WER reports**, and parses accessible crash dumps (`%SystemRoot%\Minidump\*.dmp` and `MEMORY.DMP`).

### Key UI Areas
1. **Diagnostic Score & Synopsis (`0–100`)**: Weighted stability score deducting Criticals (`-15` each, cap 45), Errors (`-2` each, cap 30), Warnings (`-1` per 4, cap 12), Hardware/WHEA or Storage errors (`-12` each), and low Reliability Index (`< 7.0`), paired with a **24-bucket density timeline**.
2. **💥 Crash Brief ("Why Did My PC Restart?")**: Synthesizes `Kernel-Power 41`, `BugCheck 1001`, WHEA errors, and `.dmp` Stop Codes (`0x00000124`, `0x000000EF`, etc.) into a human-readable culprit verdict and step-by-step action checklist.
3. **8-Subsystem Health Matrix**: Color-coded tiles (`Kernel & Power`, `Hardware / WHEA`, `Storage & Disk`, `Graphics / GPU`, `Network & DNS`, `Applications & Crashes`, `Windows Update & Services`, `System Security`).
   - *Left-click* any tile to filter the timeline; *Right-click* to bulk-solve or restore all events in that subsystem.
4. **Collapsible Tools Strip**: Channel coverage stats, **Recurring Events** (grouped by Provider + Event ID), **Crash Dumps** (`Locate in Explorer` + Stop Code translation), and **Windows Error Code Translator** (`0x80070005`, `0x00000124`, etc.).
5. **Events Timeline & Detail Inspector**:
   - Click any row's **Provider · Event ID** to view full formatted Windows Event text, extracted hex error codes (clickable for instant translation), and **💡 Recommended Fix**.
   - Use **`🕐 Nearby (±5m)`** to isolate all events happening within ±5 minutes of a crash or freeze.
   - **Live Watch: ON/OFF** polls for fresh events every 5 seconds when armed.
   - **Export Report**: Generates a full or **Redacted Markdown Report** (strips usernames/machine/local IPs).

### How Solved Issues Are Stored & Auto-Purged (72 Hours)
- **Storage Location**: When you click **Mark Solved** (or bulk-solve via right-click), CoreWatch stores each solved event's key (`channel`, `record`, `time_ms`) along with a `solved_at_ms` timestamp inside **`%LOCALAPPDATA%\CoreWatch\dashboard-preferences.json`** under the `diagxDismissed` array (capped at 1,024 entries).
- **Immediate Effect**: Marked events are excluded from the live score, subsystem tiles, histogram, Crash Brief, and default timeline (check **Show solved** to review them, or click **`↩ Restore Solved (N)`** to un-mark all).
- **72-Hour Auto-Purge (`v2.3.0`)**: To keep your saved state lean and prevent old dismissed marks from accumulating indefinitely, RustCoreWatch **automatically purges solved entries 72 hours after they were marked solved** (on startup normalization and whenever you run an UltimaDiagX scan). Legacy entries without `solved_at_ms` fall back to the event timestamp `time_ms`.
