# 🎮 Gamepad & Controller Lab

<!-- SCREENSHOT: gamepad-lab.png -->
*![Gamepad and Controller Lab Screenshot Placeholder](assets/gamepad-lab.png)*

Menu location: **`🎮 Gaming`** → **`🎮 Gamepad & Controller Lab`**.

---

## Functions & Features
- **Live Multi-API Input Engine**: Polls controllers simultaneously via native **XInput**, **Raw HID**, and **W3C Gamepad API** (Xbox, DualSense, DualShock 4, Switch Pro, third-party pads).
- **Stick Drift & Deadzone Analyzer**: Graphs live X/Y axis coordinates against concentric deadzone rings and calculates resting center drift %.
- **360° Circularity Error Analyzer**: Traces full outer-rim stick rotations and computes average radial/circularity error % so you can spot worn potentiometers or Hall-effect calibration issues.
- **Analog Trigger Travel Check**: Visualizes `0–100%` left/right trigger linearity and detects worn membranes that fail to hit 100% full throw.
- **Switch Chatter & Polling Rate (`Hz`)**: Measures real hardware polling frequency (`Hz`) and flags rapid contact bounce spikes on worn buttons.
- **Dual-Motor Vibration / Rumble Test**: Independent Low-Frequency (heavy left) and High-Frequency (light right) motor test sliders + quick launch for Windows `joy.cpl`.
