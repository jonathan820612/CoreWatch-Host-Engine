# 🕹️ Input & HID Lab *(Gamepad, ANSI Keyboard, Mouse & Generic HID)*

<!-- SCREENSHOT: gamepad-lab.png -->
*![Input & HID Lab Screenshot Placeholder](assets/gamepad-lab.png)*

Menu location: **`🎮 Gaming`** → **`🕹️ Input & HID Lab`**.

> [!NOTE]
> **Privacy & Foreground-Only Guardrail:** Raw Input capture (`RIM_TYPEMOUSE`, `RIM_TYPEKEYBOARD`, `RIM_TYPEHID`) only activates while **Input & HID Lab** is open and the RustCoreWatch window is the active foreground window (`GetForegroundWindow()`). Capture automatically pauses on tab switch, window blur, or minimize, and typed keys are never logged or saved to disk.

---

## Sub-Tabs & Diagnostics Tools

### 1. `🎮 Gamepad`
- **Interactive Virtual Controller Visualizer**: Live SVG controller shell with switchable **Xbox**, **PlayStation**, and **Nintendo Switch** glyphs, highlighting all buttons, triggers, bumpers, D-pad, and thumbstick movement.
- **Stick Drift, Circularity & Triggers**: Left/right stick X/Y drift rings, 360° circularity error %, `0–100%` analog trigger throw peaks, switch chatter detection, dual-motor XInput rumble tests, and **250 Hz ViGEmBus Virtual Xbox 360 Bridge** + DirectInput calibration.

### 2. `⌨️ Keyboard (ANSI)`
- **Virtual ANSI Layouts**: Switch between **ANSI 104 (Full-Size)**, **ANSI 87 (TKL)**, and **ANSI 65% (68-Key)** with proportional keycaps (`2.25u` / `2.75u` Shift, `6.25u` Space, Numpad `2u` Enter/`+`).
- **Sweep Mode & NKRO**: Tracks simultaneous key rollover (`Current` & `Max NKRO`), shades every verified key (`Tested X / Total`), flags sub-`35 ms` switch bounce/chatter, and displays live actuation hold durations (`ms`).
- **Key Lock**: Prevents `Tab`, `Space`, `F1–F12`, and arrow keys from scrolling or moving focus during testing.

### 3. `🖱️ Mouse`
- **Interactive Virtual Mouse & Trail Canvas**: Highlights `LMB`, `RMB`, `MMB`, `X1/X2` side buttons, vertical/horizontal scroll wheel, and renders raw relative deltas to reveal angle snapping or jitter.
- **Polling Rate Scope & Chatter (`< 40 ms`)**: Microsecond `QueryPerformanceCounter` interval histogram (`125–8000 Hz`, Peak, Avg, P99, Jitter `σ`) and per-button double-click fault detection.
- **DPI / CPI Ruler Calibration**: Zero the raw count counter and slide the mouse by a physical ruler distance (`cm` or `in`) to measure true effective sensor DPI vs target.

### 4. `🕹️ HID / Joystick`
- **Native `HidP_*` Descriptor Parser**: Dynamically discovers axes (`X/Y/Z/Rx/Ry/Rz/Slider/Dial`), 8-way POV Hat Switch compass, and numbered button matrices for any HID joystick, HOTAS, throttle, or racing wheel.
- **Live Raw Report Hex Inspector**: Displays up to 64 bytes of the latest HID input report and highlights bytes that changed since the previous packet.

### 5. `⏱️ Latency & Tests`
- **Hardware Polling & OS-to-Frame Pipeline Scope**: Side-by-side QPC hardware packet intervals, OS event → `requestAnimationFrame` paint delivery latency (`ms`), and display refresh rate estimate.
- **5-Trial Human Reaction Time Bench**: Visual (+ optional Web Audio cue) reflex benchmark supporting Mouse Click, `Space`, or any Gamepad button with Average, Best, Worst, and Spread (`σ ms`).
