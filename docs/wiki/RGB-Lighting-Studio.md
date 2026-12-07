# 🌈 RGB Lighting Studio

<!-- SCREENSHOT: rgb-studio.png -->
*![RGB Lighting Studio Screenshot Placeholder](assets/rgb-studio.png)*

Menu location: **`🎮 Gaming`** → **`🌈 RGB Lighting Studio`**.

---

## Pure-Rust Hardware Backends (Zero OEM Bloatware Required)
- **USB HID (`rgb_hid.rs`)**: Native USB HID packets for supported Razer Chroma, Corsair iCUE, SteelSeries, Logitech, Gigabyte RGB Fusion USB, and NZXT controllers (including varstore single-color writes and checksum validation).
- **NVIDIA GPU (`rgb_nvapi.rs`)**: Direct GPU shroud/logo illumination control via `nvapi64.dll`.
- **Motherboard & DRAM SMBus (`rgb_smbus.rs`)**: Direct DDR4/DDR5 RAM & ENE/Corsair SMBus control via **PawnIO** (`SmbusI801.bin` / `SmbusPIIX4.bin`, Admin + PawnIO).
- **Windows 11 Dynamic Lighting & OpenRGB SDK**: Native Win11 LampArray and optional OpenRGB local SDK bridge support.

---

## Lighting Effects & Built-in Presets
- **Modes**: `Static`, `Breathing`, `Color Cycle`, **`Theme Accent Sync`** (matches your active Dashboard accent hex), **`Thermal Reactive`** (live color gradient driven by CPU or GPU temperature), and **`Blackout`** (clears pinned devices and alert flashes and turns LEDs off).
- **Profile & Scene Integration**: Linked directly with **System Profiles** & **Automation Scenes** (`Gaming Overdrive` → `Gaming Crimson`, `Silent Night` → `Blackout`, `Focus Workstation` → `Theme-Sync`, `Max Cooling` → `CPU Thermal`).
- **Device Pinning & Alert Flash**: Pin individual devices to override global effects, or enable Smart Alert flash-on-critical-threshold.
