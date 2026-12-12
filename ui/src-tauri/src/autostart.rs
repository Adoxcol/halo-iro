//! Safe registry access for the "Start with Windows" feature.
//! No `unsafe`: the `winreg` crate provides safe bindings over the Win32 API.

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "HaloIRO";

/// Returns `true` when the HKCU Run entry exists, i.e. halo-iro starts with Windows.
#[tauri::command]
pub fn get_autostart() -> bool {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        match RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN_KEY) {
            Ok(key) => key.get_value::<String, _>(VALUE_NAME).is_ok(),
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Creates, updates or removes the HKCU Run entry
/// (`HaloIRO` -> `"<path-to-halo-iro.exe>" --minimized`).
#[tauri::command]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = root
            .create_subkey(RUN_KEY)
            .map_err(|e| format!("open Run key: {e}"))?;
        if enabled {
            let exe = std::env::current_exe().map_err(|e| format!("current exe: {e}"))?;
            let value = format!("\"{}\" --minimized", exe.display());
            key.set_value(VALUE_NAME, &value)
                .map_err(|e| format!("write Run value: {e}"))
        } else {
            // Ignoring "not found" keeps toggling off idempotent regardless of
            // the registry error representation.
            let _ = key.delete_value(VALUE_NAME);
            Ok(())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}
