# halo-iro architecture · Version 0.1

## Desktop and lighting processes

The Tauri v2 desktop app edits scenes and layouts. The tray menu can switch profiles and toggle lights after the main window closes. The app connects to the daemon through the Windows named pipe `\\.\pipe\halo-iro-ipc`. Requests and replies use versioned, newline-delimited JSON.

The Rust daemon owns the hardware and stores settings in `%APPDATA%\halo-iro\config.toml`. Each render tick has three parts.

1. Take a short lock on the scene and calculate the LED colors in canvas coordinates.
2. Release the scene lock and submit changed frames to the hardware. Each driver controls its own timing.
3. Reacquire the scene lock and record results for the current device set. A pending frame stays eligible for the next tick.

## Identify and calibrate

A passive 5 V ARGB splitter repeats the same signal on every port. The wizard pulses one header and dims the other channels so the user can see what is connected. The calibration preview marks the final LED in red. Count the LEDs on one fan and set the number of mirrored copies separately.

Hardware counts take priority in Auto mode. For passive headers the default is 12 LEDs for case fans, 16 for a cooler and 30 for a strip. A manual calibration survives category changes. Auto returns to the hardware or category count.

Resetting a device removes just that channel's mapping and override. A full reset replaces the configuration, clears hidden devices and rediscovers hardware with RAM access disabled. The setup checkbox controls whether onboarding opens again.

## Shared devices

The conflict scanner offers a choice to yield a device, request that another application close, or ignore a conflict. Windows Dynamic Lighting has its own priority settings. If a LampArray is unavailable, the app can open those settings.

RAM access requires explicit opt-in. Each SMBus transaction holds `Global\Access_SMBUS.HTP.Method`. See the [hardware notes](HARDWARE_PLAYBOOK.md) for read checks and write limits.
