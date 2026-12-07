# 💾 Backup & Folder Sync

<!-- SCREENSHOT: backup-sync.png -->
*![Backup and Folder Sync Screenshot Placeholder](assets/backup-sync.png)*

Menu location: **`🛡️ Ops & Guard`** → **`💾 Backup & Folder Sync`**.

---

## Functions & Features
- **Incremental & Mirror Jobs**: Create named folder backup jobs backed by native Windows **`robocopy.exe`** (multi-threaded, restartable, junction-safe) targeting local disks, USB drives, or UNC NAS shares.
- **Ignore Patterns**: Exclude build/cache directories (`node_modules`, `target`, `.git`, `*.tmp`, etc.).
- **Dry-Run Preview**: Simulate any job first (`/L`) to inspect exact files that would copy or purge before modifying destination folders.
- **Run History Logs**: Saves per-run exit status, file counts, bytes copied, and timestamps.
