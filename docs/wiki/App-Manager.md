# 📦 App Manager *(Installed Apps, App Mover & App Installer)*

<!-- SCREENSHOT: app-manager.png -->
*![App Manager Screenshot Placeholder](assets/app-manager.png)*

Menu location: **`🧰 System`** → **`📦 App Manager`**.

---

## Functions & Features
- **Installed Applications Inventory**: Scans Windows Uninstall registry hives (`HKLM`/`HKCU` 64-bit & WOW6432Node) with publisher, version, install date, and lazy directory size calculation.
- **App Actions**:
  - **Uninstall / Modify** launcher
  - **Open Install Folder**
  - **Cross-Drive App Mover**: Relocates large app/game directories to another SSD/HDD cleanly with NTFS directory junction preservation so existing shortcuts keep working.
- **Package Managers & Curated App Installer**:
  - Search live **WinGet** catalog (alongside Chocolatey/Scoop detection) and launch 1-click curated utility/dev installs or batch silent installs.
