# Preset customization and settings transfer

## Presets
Right-click a preset on Home, in All Presets, or in the canvas pinned rail to set, pin/unpin, customize, delete or share it. Customized factory presets are marked and have a Reset to default action. A deleted factory preset is restorable using the Restore icon; deleted custom presets need a previously saved export. Confirmation preferences are separate for custom and factory presets.

On Home and Canvas, click any swatch in **Palette** to edit that color. You can also choose **Customize** in the preset menu and use **Save & apply**. Animations keep their motion as they move between the chosen colors. Neon Shift exposes its cyan, pink and violet stops. Spectrum and rainbow effects use six editable points around the hue wheel. Custom LED paint lists each distinct painted color once. Changing it replaces all matching LEDs.

Screen Glow uses **Screen tint**. The default samples your live display. Picking a tint maps the screen brightness into the selected range while the screen continues to drive the effect. Reset to default restores the original live colors. Older two-color files remain compatible.

## Transfer
In Settings > Import, export & backup, select the desired categories or all for a complete backup. In the Windows app, files are saved to Downloads; the app reports the actual path and never overwrites another export. A share link is self-contained (no cloud upload) and can be pasted into the import dialog on another device. It is not an OS-registered clickable deep link.

- Custom presets exclude unmodified factory profiles.
- Altered presets contain changed factory preset definitions only.
- Color calibration is keyed by hardware channel ID or Bluetooth address. On another PC, values are usable when those IDs match.
- Hardware, scene and automation settings contain mappings, room configuration, network settings and schedules. **Network tokens may be present**, so don't share that category publicly.
- Preferences include appearance, pins, removed default IDs, layout preferences, warning preferences, and startup.

Imports merge matching names and calibration IDs unless the file is a complete backup, in which case the included categories replace the corresponding user settings. Confirm before importing. The old OpenRGB .orp importer remains available separately.

## Discovery troubleshooting
The earlier release uses additional synchronous GPU, HID, network and RAM probes before it opens the named pipe. Slow devices could exceed the UI's previous startup deadline. Dedicated peripheral probes now run earlier, hardware classification is separated from animation capability, and failed HID probes log the interface and error. The UI loads its settings independently of optional hardware or conflict queries and offers Rescan hardware. The daemon launch window is longer, and a device worker no longer remains permanently disabled after a single I/O error when the renderer clears its failed-device state.

These are source-level regression fixes, not a confirmed diagnosis of a specific physical device. Check Settings diagnostics and experiment with the Experimental/unverified devices switch if a particular peripheral is still absent. Report device model, VID/PID, and whether it appears in the HID report.
