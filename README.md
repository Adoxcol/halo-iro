# halo-iro v0.1 (Beta)

I built halo-iro because changing the color of a keyboard and a few fans shouldn't take three different apps. It's a free, open-source RGB controller for Windows. Arrange your devices on a canvas, pick a scene and close the window. A small Rust program keeps the lights running, and you can switch profiles from the tray.

Vendor suites often install services for features I don't use. I found SignalRGB heavy for my setup, and some of the controls I wanted were behind a subscription. OpenRGB supports a lot of hardware, but I found the interface dated and wanted to avoid the WinRing0 driver used by older Windows builds.

## Getting started

Keep `halo-iro.exe` and `halo-iro-daemon.exe` in the same folder and run **halo-iro.exe**. If you have the installer, you can use it instead. This beta is unsigned, so Windows SmartScreen may show a warning.

1. **Choose whether to enable RAM lighting.** You can decline the administrator prompt and skip PawnIO. Supported USB devices, Windows Dynamic Lighting devices and NVIDIA graphics cards still work in standard mode.
2. **Find each device.** Select a channel in the setup wizard. Its lights turn cyan while the others dim. Give it a name, choose a category or hide an unused header. You can bring it back under **Settings → Hidden Devices**.
3. **Check the LED count.** Auto uses the count reported by the controller. On a passive header, it starts with 12 LEDs for a fan, 16 for a cooler or 30 for a strip. Move the slider until the last LED turns red. If a hub mirrors the same signal to several fans, count one fan and set the number of mirrored copies separately. Manual counts stay in place when you change categories. Select **Auto** to use the suggested count again.

## Everyday controls

Drag devices on the 2D canvas to line them up with your desk. Try **Spectrum Wave** to see a wave travel across them, or **Ambient Screen** to follow colors on your monitor. Double-click a device to open **Device Studio** and adjust its color, effect, brightness or position. Right-click for quick actions.

In **Device Studio**, pick a brush color and click or drag over the large preview to paint. The first stroke captures the other LEDs and switches this output to **Custom LEDs**. Use the eyedropper to sample a color, fill every LED or blend two colors in LED order. **Clear** paints black. **Undo** reverses one stroke or fill. Select **Follow scene** to remove the painting. A mirrored hub repeats the same pattern on each copy. Single-zone hardware exposes one color.

**Auto** toggles the LED count between the current value and the recommendation. Dragging the slider selects manual mode. Click **Auto** again to restore the recommended count.

Closing the window leaves the daemon running. Choosing **Quit** from the tray lets compatible controllers continue Rainbow Cycle, Spectrum Wave or Breathing Halo using their own effects. Timing and color can vary with firmware. Turn off **Keep hardware animating on quit** in Settings to skip this step. Static colors and paintings stay in place where the controller supports it.

For peripherals that flicker or save color changes to onboard memory, leave **Static Only (Anti-Flicker)** enabled. You can change the sync mode for each device.

- Save scenes as profiles. Press **Ctrl+Alt+P** to cycle through them or **Ctrl+Alt+L** to switch the lights on or off.
- The daemon supports scheduled profile changes, idle dimming and turning lights off on Windows lock or sleep. Lighting resumes when you unlock or wake the PC.
- **Reset device to defaults** clears that device's name, category, calibration, sync settings, layout and overrides. **Settings → Reset all settings** clears saved profiles and schedules too, restores hidden devices and turns off RAM access. Check the box in the confirmation dialog to run setup again.

## Hardware support

Windows 11 Dynamic Lighting covers compatible keyboards, mice, headsets and other LampArray devices. There are also drivers for selected USB peripherals, motherboard RGB and ARGB headers, and NVIDIA graphics cards. Optional DDR4 and DDR5 lighting uses [PawnIO](https://github.com/namazso/PawnIO) with supported memory controllers.

Support varies by controller revision. Some devices appear in diagnostics only. See the [hardware notes](docs/HARDWARE_PLAYBOOK.md) for the checks each driver performs and the [architecture overview](docs/ARCHITECTURE.md) for how the app and daemon work together.

## Bugs and device requests

If a device is missing or a color looks wrong, let me know through [dskun.dev](https://dskun.dev) or [GitHub](https://github.com/fahim-dskun). Include the model, what you tried and what happened. **About → Copy Diagnostics** copies a short report to the clipboard. Review it before sharing. The app doesn't send it for you.

## Build on Windows

Install stable Rust with the MSVC toolchain, Visual Studio Build Tools with Desktop development with C++ and the Windows SDK, Node.js 22 with npm, and the WebView2 runtime. From the project root in PowerShell, run

```powershell
cargo fmt --all
cargo fmt --check
cargo test --workspace -- --test-threads=1
cargo clippy --workspace --all-targets
cargo build --release -p halo-iro-daemon
Set-Location ui
npm ci
npm run build
Set-Location src-tauri
cargo check
Set-Location ..
npm run tauri build
Set-Location ..
.\ui\src-tauri\target\release\halo-iro.exe
```

For a portable build, use `npm run tauri build -- --no-bundle` in `ui`. Keep the two executables from `ui/src-tauri/target/release` together.

## License

I built halo-iro with AI assistance. The project uses the [GNU General Public License v3.0 or later](LICENSE). The vendored Tauri single-instance plugin retains its MIT license.
