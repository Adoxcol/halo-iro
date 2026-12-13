<p align="center">
  <img src="docs/assets/readme-hero.png" alt="halo-iro v0.5 beta" width="760" />
</p>

# halo-iro v0.5 beta

halo-iro is a free, open-source lighting controller for Windows. Arrange a keyboard, fans, memory and room lights in one scene, or give each device its own colors. Close the window and the background app keeps the lights running.

## Getting started

Download the [Windows x64 beta](https://github.com/fahim-dskun/halo-iro/releases/tag/v0.5). For the portable version, extract the entire ZIP and run **halo-iro.exe**. Keep **halo-iro-daemon.exe** beside it. This beta is unsigned, so Windows may show a SmartScreen warning.

1. Open **Guided Device Setup** in **Settings**. Select a channel to light it cyan, then name it and choose a device shape. Hide any unused headers.
2. For an addressable strip, adjust **LED count** until the last LED is red. For a mirrored fan hub, count one fan. **Auto** restores the recommended count.
3. Pick a preset on **Home**. Collapse sections you rarely use, pin favorites and save your current colors and effect as a profile.

RAM lighting is optional. It uses [PawnIO](https://github.com/namazso/PawnIO) on supported systems. You can skip it during setup and enable it later under **Settings**. Smart Conflict Guard is there too. It flags other apps that may be controlling the same lights.

## What's new in 0.5

**2D Canvas** shows a live backdrop behind glowing device shapes. Drag, resize or rotate each device to match your desk. Use the grid to line things up, fit the whole scene in view or turn down the backdrop for a quieter preview.

**Device Studio** opens when you double-click a device. Pick a brush color or enter a hex value, then paint individual LEDs. Drag a box to fill an area, mirror a stroke, sample a color or blend two colors along a strip. Undo and redo work across strokes and fills. Choose **Follow scene** to leave a painting behind and rejoin the current effect. The preview stays centered when you resize the window or switch display scales.

**Music** responds to Windows playback. Choose Spectrum or Bass Pulse, adjust sensitivity and use a rainbow or two custom colors. Silence fades to a gentle pulse. **RGB** scrolls a full rainbow across the LEDs on each animated device. **Ambient Screen** follows the colors on your monitor.

**Bluetooth** lets you scan for room strips, name them and control several as a group. Sync a group with the PC or give it its own colors and schedule. **Hide** moves a strip to Hidden Devices in Settings. **Remove** disconnects it and forgets its settings and group memberships. It can appear in a later scan. If a strip is busy, close its phone app before connecting.

## Hardware

- The generic **QMK/VIA** driver works across keyboard models that expose Raw HID and VIA lighting controls. These boards start in **Static Only** with one color for the keyboard. If the keys stay dark, press the backlight toggle once.
- The hardware catalog uses [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) as a reference for device IDs and protocols. Support covers selected motherboard headers, graphics cards, DDR4 and DDR5 lighting, USB peripherals and Windows Dynamic Lighting devices. A matching ID alone doesn't guarantee that a controller can be driven. You can disable experimental devices in Settings.
- Bluetooth support includes compatible Lotus Lantern, DuoCo and HappyLighting strips. Use **Blink / Test Protocol** for an unfamiliar strip, then calibrate its color order if red, green and blue appear swapped.

Single-zone devices show one color. A mirrored hub repeats one pattern on every connected fan. Leave **Static Only** on for peripherals that flicker or save changes to onboard memory.

## Tray and shortcuts

Press **Ctrl+Alt+L** to toggle lighting or **Ctrl+Alt+P** to cycle profiles. You can schedule profile changes, dim idle lights and turn them off when Windows locks or sleeps.

Choosing **Quit** from the tray hands supported animations to the controller. The onboard effect may look a little different. You can switch off **Keep hardware animating on quit** in Settings.

## Help and feedback

Visit [dskun.dev](https://dskun.dev) or [GitHub](https://github.com/fahim-dskun). For a missing device or incorrect color, include the model and what happened. **Copy Diagnostics** in About puts a report on your clipboard for you to review before sharing.

## Build on Windows

Install stable Rust with the MSVC toolchain, Visual Studio Build Tools with Desktop development with C++ and the Windows SDK, Node.js 22.13 or newer with npm, and the WebView2 runtime. From the project root in PowerShell, run

```powershell
cargo fmt --all
cargo fmt --check
cargo test --workspace -- --test-threads=1
cargo clippy --workspace --all-targets
cargo build --release -p halo-iro-daemon
Set-Location ui
npm ci
npm test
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

The project uses the [GNU General Public License v3.0 or later](LICENSE). The vendored Tauri single-instance plugin retains its MIT license.
