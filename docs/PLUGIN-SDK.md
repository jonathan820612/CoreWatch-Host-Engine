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
