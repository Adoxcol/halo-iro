//! Windows lighting shortcuts. Registration and message dispatch belong to one thread.
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    },
    WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY},
};

pub fn listen(callback: impl Fn(&'static str) + Send + 'static) {
    if let Err(e) = std::thread::Builder::new()
        .name("lighting-shortcuts".into())
        .spawn(move || {
            let mut active = Vec::new();
            for (id, key, method) in [(1, b'L', "toggle"), (2, b'P', "next_profile")] {
                // SAFETY: no HWND is borrowed. The registering thread owns its queue until exit.
                match unsafe {
                    RegisterHotKey(
                        None,
                        id,
                        MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                        u32::from(key),
                    )
                } {
                    Ok(()) => active.push((id, method)),
                    Err(e) => eprintln!("Ctrl+Alt+{} unavailable: {e}", key as char),
                }
            }
            if active.is_empty() {
                return;
            }
            let mut msg = MSG::default();
            // SAFETY: msg is writable for the entire blocking call on this thread.
            while unsafe { GetMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY) }.0 > 0 {
                if let Some((_, method)) = active.iter().find(|(id, _)| *id == msg.wParam.0 as i32)
                {
                    callback(method);
                }
            }
            for (id, _) in active {
                // SAFETY: only release shortcuts registered above on this same thread.
                let _ = unsafe { UnregisterHotKey(None, id) };
            }
        })
    {
        eprintln!("Lighting shortcuts unavailable: {e}");
    }
}
