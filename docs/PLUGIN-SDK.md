# RustCoreWatch v2.0 Plugin / Extension SDK

RustCoreWatch v2.0 discovers declarative community plugins automatically from:
- `%LOCALAPPDATA%\CoreWatch\plugins\<plugin-id>\plugin.json`
- `<install-dir>\plugins\<plugin-id>\plugin.json`

## `plugin.json` Manifest Schema

```json
{
  "id": "my-telemetry-plugin",
  "name": "My Custom Monitor",
  "version": "1.0.0",
  "author": "Your Name",
  "description": "Reads custom UPS, NAS, or API metrics and renders cards in RustCoreWatch.",
  "icon": "🔌",
  "entryCommand": "powershell.exe",
  "args": ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "run.ps1"],
  "timeoutSec": 10,
  "permissions": ["telemetry_read"],
  "actions": [
    { "id": "refresh", "label": "Refresh Metrics", "args": ["-Mode", "refresh"] }
  ]
}
```

## Runtime Protocol
1. **Input (`stdin`)**: RustCoreWatch pipes a compact JSON object containing live host telemetry (`cpuPct`, `ramPct`, `cpuTemp`, `gpuTemp`, `host`).
2. **Output (`stdout`)**: Print a single JSON object (rendered safely without HTML injection):

```json
{
  "title": "My Custom Monitor",
  "status": "OK",
  "summary": "All systems nominal.",
  "metrics": [
    { "label": "UPS Load", "value": "34%", "tone": "ok" },
    { "label": "Battery Runtime", "value": "42 min", "tone": "info" }
  ],
  "log": "Optional diagnostic detail text"
}
```

Click **✨ Create Starter Plugin** in **System → 🧩 Plugins & SDK** inside RustCoreWatch to generate a working starter plugin immediately.

---

## Native Rust (`.rs` & Precompiled `.exe`) Plugins

RustCoreWatch natively supports **both single-file `.rs` source plugins** (auto-compiled and cached on first run!) and **precompiled Cargo `.exe` binaries**.

### Option A: Single-File Auto-Compiled `.rs` Plugin
Set `"entryCommand": "main.rs"` in `plugin.json` (or click **🦀 Create Rust (.rs) Starter** inside `🧩 Plugins & SDK`):

```json
{
  "id": "hello-rust-plugin",
  "name": "Starter Rust (.rs) Plugin",
  "version": "1.0.0",
  "author": "You",
  "description": "Native single-file Rust plugin.",
  "icon": "🦀",
  "entryCommand": "main.rs",
  "args": [],
  "timeoutSec": 15,
  "permissions": ["telemetry_read"],
  "actions": [
    { "id": "bench", "label": "Run Native Check", "args": ["--mode", "native"] }
  ]
}
```

On first run (and whenever `main.rs` is edited), RustCoreWatch automatically compiles `main.rs` with `rustc -O --edition=2021` into `.cache/main.exe` inside the plugin folder. Every subsequent run executes the cached native binary directly in `< 5 ms`. *(Requires `rustc` in `PATH` via `winget install Rustlang.Rustup`.)*

### Option B: Precompiled Cargo `.exe` Plugin (Zero `rustc` Required on User PCs)
If your plugin uses external crates (`serde`, `reqwest`, `windows-sys`, etc.) or you want to share it with users who don't have Rust installed, build it with `cargo build --release`, drop `my-plugin.exe` next to `plugin.json`, and set:

```json
{
  "entryCommand": "my-plugin.exe"
}
```
