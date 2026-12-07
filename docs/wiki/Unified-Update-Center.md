# 🔄 Unified Update Center

<!-- SCREENSHOT: update-center.png -->
*![Unified Update Center Screenshot Placeholder](assets/update-center.png)*

Menu location: **`🛡️ Ops & Guard`** → **`🔄 Unified Update Center`**.

---

## Functions & Features
- **Unified Scan Across 4 Update Sources**:
  1. **WinGet Upgrades** (`winget upgrade` with clean ANSI-spinner stripping)
  2. **Windows Updates**
  3. **PowerShell & Runtimes** (PowerShell, .NET, Java, Node, Python)
  4. **RustCoreWatch Self-Updater**
- **Package Controls**:
  - **Upgrade Selected** or **Upgrade All**
  - **Pin / Ignore Package** to exclude specific packages from upgrade prompts
- **Verified Self-Updates**: Downloads installer releases with publisher/Authenticode (`CoreWatch`) and SHA-256 verification before launch.
