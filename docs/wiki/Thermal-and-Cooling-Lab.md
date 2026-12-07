# 🌡️ Thermal & Cooling Lab

<!-- SCREENSHOT: thermal-lab.png -->
*![Thermal and Cooling Lab Screenshot Placeholder](assets/thermal-lab.png)*

Menu location: **`🧰 System`** → **`🌡️ Thermal & Cooling Lab`**.

---

## Hardware Telemetry Backends
- **Pure-Rust CPU**: Reads AMD Ryzen SMN (`AMDFamily17.bin`) and Intel MSR/RAPL (`IntelMSR.bin`) package/CCD temps & wattage (`Admin + PawnIO`).
- **Pure-Rust SuperIO (`LpcIO.bin`)**: Direct ITE (`IT8688E`, `IT8792E`/`0x8733`, `IT8686E`, `IT8689E`, `IT8665E`, `IT8696E`, etc.) and Nuvoton (`NCT677x`/`NCT679x`) motherboard fan RPM, PWM control, and thermistor temperatures (`Admin + PawnIO`).
- **NVML (GPU)**: Direct NVIDIA GPU temperature, wattage, fan RPM, 0-dB idle detection, and manual/curve PWM control (`nvml.dll`, Standard User).
- **USB AIO HID**: Direct USB HID telemetry & duty control for NZXT Kraken, Corsair Commander/iCUE, and Aquacomputer liquid coolers.
- **NVMe / SMART**: 4-tier native SSD/HDD temperature reader (`IOCTL_STORAGE_QUERY_PROPERTY` 14/15, NVMe Health Log Page `0x02`, `IOCTL_ATA_PASS_THROUGH` SMART `0xC2`/`0xBE`, and WMI `MSFT_StorageReliabilityCounter` fallback) + ACPI Thermal Zones.
- **HWiNFO / WMI**: Optional Standard User fallback reading HWiNFO64 SM2 shared memory or LibreHardwareMonitor/OpenHardwareMonitor WMI.

---

## Controls & Fan Health Diagnostics
- **Global Cooling Presets**: `Auto (BIOS)`, `Silent`, `Balanced`, `Performance`, `Max 100%`.
- **Per-Channel Fan & Pump Cards**:
  - **Auto** (restores exact initial BIOS SmartGuardian registers cleanly), **Manual PWM** slider, and interactive **4-Point Custom Curves** with hysteresis and temperature sensor binding.
  - **Pump Safety Floor**: Channels tagged as `pump` enforce a mandatory **35% minimum duty** (65% during health sweeps).
  - **Header Tagging & Hiding (`🏷️` / `🙈`)**: Rename any motherboard header (e.g. `Arctic AIO Pump`), assign role (`pump`, `cooler`, `cpu`, `chassis`, `vrm`, `gpu`), or hide unplugged headers.
- **🩺 Run Fan & Pump Health Check**: Steps controllable channels through `45% → 75% → Auto` (~5s) to validate PWM control response, detect stalled/degraded bearings or pump cavitation, and calibrate baselines.
- **Grouped Component Temperatures**: Separate live sections for **Processor (CPU)**, **Graphics (GPU)**, **Liquid / AIO Cooler**, **Motherboard, VRM & Chipset**, **Storage (NVMe / SSD)**, **Memory (DIMM)**, and **Power Supply** with Min/Max & sparklines.
