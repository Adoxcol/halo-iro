//! Idle auto-blackout: pure threshold state machine plus a Windows
//! `GetLastInputInfo` watcher. All Win32 FFI is strictly isolated here.

/// Pure idle gate state machine (active -> idle -> resume).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleState {
    Active,
    Idle,
}

/// Advance the state machine from the observed idle seconds and timeout.
/// Any input (idle_secs below the threshold) resumes immediately.
pub fn advance(state: IdleState, idle_secs: f64, timeout_minutes: Option<u32>) -> IdleState {
    match timeout_minutes {
        None => IdleState::Active,
        Some(t) => match state {
            IdleState::Active if idle_secs >= f64::from(t) * 60.0 => IdleState::Idle,
            _ => IdleState::Active,
        },
    }
}

/// Smooth brightness scale: 1.0 until the threshold is crossed, then ramp
/// linearly down to 0.0 over `ramp_secs` past the threshold.
pub fn idle_scale(idle_secs: f64, timeout_minutes: Option<u32>, ramp_secs: f64) -> f32 {
    match timeout_minutes {
        None => 1.0,
        Some(t) => {
            let over = idle_secs - f64::from(t) * 60.0;
            if over <= 0.0 {
                1.0
            } else if ramp_secs <= 0.0 {
                0.0
            } else {
                (1.0 - over / ramp_secs).clamp(0.0, 1.0) as f32
            }
        }
    }
}

/// Seconds since the last user input event, via `GetLastInputInfo` +
/// `GetTickCount64` with wrapping delta math. `None` on API failure.
#[cfg(windows)]
pub fn idle_seconds() -> Option<f64> {
    #[repr(C)]
    struct LastInputInfo {
        cb_size: u32,
        dw_time: u32,
    }
    extern "C" {
        fn GetLastInputInfo(plii: *mut LastInputInfo) -> i32;
        fn GetTickCount64() -> u64;
    }
    unsafe {
        let mut info = LastInputInfo {
            cb_size: std::mem::size_of::<LastInputInfo>() as u32,
            dw_time: 0,
        };
        if GetLastInputInfo(&mut info) == 0 {
            return None;
        }
        // Both clocks are ms since boot; wrapping subtraction survives the
        // u64 tick counter wrap (~597 years for u64, ~49.7 days for u32).
        let elapsed = GetTickCount64().wrapping_sub(u64::from(info.dw_time));
        Some(elapsed as f64 / 1000.0)
    }
}

/// Spawn the idle watcher: polls input idle time every 500 ms and drives the
/// rig's idle scale through the pure state machine above.
#[cfg(windows)]
pub fn start(
    rig: std::sync::Arc<crate::commands::Rig>,
    stopping: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    use std::sync::atomic::Ordering;
    std::thread::spawn(move || {
        let mut state = IdleState::Active;
        let mut last_applied = 1.0_f32;
        let mut timeout = crate::commands::load_config()
            .ok()
            .and_then(|c| c.idle_timeout_minutes);
        while !stopping.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if stopping.load(Ordering::Relaxed) {
                break;
            }
            if let Ok(guard) = rig.try_lock() {
                if let Ok(r) = guard.as_ref() {
                    timeout = r.config.idle_timeout_minutes;
                }
            }
            let Some(idle) = idle_seconds() else { continue };
            state = advance(state, idle, timeout);
            let scale = match state {
                IdleState::Idle => idle_scale(idle, timeout, 2.0),
                IdleState::Active => 1.0,
            };
            if (scale - last_applied).abs() > 0.004 {
                last_applied = scale;
                if let Ok(mut guard) = rig.lock() {
                    if let Ok(r) = guard.as_mut() {
                        r.set_idle_scale(scale);
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_machine_active_idle_resume() {
        assert_eq!(advance(IdleState::Active, 0.0, None), IdleState::Active);
        assert_eq!(advance(IdleState::Active, 59.0, Some(1)), IdleState::Active);
        assert_eq!(advance(IdleState::Active, 60.0, Some(1)), IdleState::Idle);
        assert_eq!(advance(IdleState::Idle, 60.0, Some(1)), IdleState::Active);
        assert_eq!(advance(IdleState::Idle, 600.0, None), IdleState::Active);
    }

    #[test]
    fn scale_ramps_down_then_restores() {
        assert_eq!(idle_scale(10.0, Some(1), 2.0), 1.0);
        assert_eq!(idle_scale(61.0, Some(1), 2.0), 0.5);
        assert_eq!(idle_scale(63.0, Some(1), 2.0), 0.0);
        assert_eq!(idle_scale(9999.0, Some(1), 2.0), 0.0);
        assert_eq!(idle_scale(9999.0, None, 2.0), 1.0);
    }
}
