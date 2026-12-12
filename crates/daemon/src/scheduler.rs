//! Time-of-day profile scheduler. Pure, deterministic evaluator with the
//! Windows local-time helper isolated at the bottom of this module.

use halo_core_types::ScheduleRule;

/// Parse a 24-hour "HH:MM" string into `(hour, minute)`.
pub fn parse_hhmm(s: &str) -> Option<(u8, u8)> {
    let mut parts = s.split(':');
    let h: u8 = parts.next()?.trim().parse().ok()?;
    let m: u8 = parts.next()?.trim().parse().ok()?;
    if parts.next().is_none() && h < 24 && m < 60 {
        Some((h, m))
    } else {
        None
    }
}

/// Deterministic evaluator: returns the enabled rule matching the given local
/// time unless `last_fired` already equals this exact `(hour, minute)`, so a
/// rule triggers exactly once per minute transition and manual overrides are
/// not immediately stomped within the same minute.
pub fn due_rule(
    hour: u8,
    minute: u8,
    rules: &[ScheduleRule],
    last_fired: Option<(u8, u8)>,
) -> Option<ScheduleRule> {
    if last_fired == Some((hour, minute)) {
        return None;
    }
    rules
        .iter()
        .filter(|r| r.enabled)
        .find(|r| parse_hhmm(&r.time_hhmm) == Some((hour, minute)))
        .cloned()
}

/// Current local time as `(hour, minute)` via the Win32 `GetLocalTime` FFI.
#[cfg(windows)]
pub fn local_time_hm() -> Option<(u8, u8)> {
    #[repr(C)]
    struct SystemTimeRaw {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minutes: u16,
        seconds: u16,
        milliseconds: u16,
    }
    extern "C" {
        fn GetLocalTime(lp: *mut SystemTimeRaw);
    }
    unsafe {
        let mut t = std::mem::zeroed::<SystemTimeRaw>();
        GetLocalTime(&mut t);
        Some((t.hour as u8, t.minutes as u8))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: &str, hhmm: &str, profile: &str, enabled: bool) -> ScheduleRule {
        ScheduleRule {
            id: id.into(),
            time_hhmm: hhmm.into(),
            profile_name: profile.into(),
            enabled,
        }
    }

    #[test]
    fn parse_hhmm_accepts_valid_and_rejects_invalid() {
        assert_eq!(parse_hhmm("09:05"), Some((9, 5)));
        assert_eq!(parse_hhmm("00:00"), Some((0, 0)));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("12:60"), None);
        assert_eq!(parse_hhmm("bogus"), None);
        assert_eq!(parse_hhmm("1:2:3"), None);
    }

    #[test]
    fn midnight_wrap_around_fires_at_zero_hours() {
        let rules = vec![rule("r1", "00:00", "Night Owl", true)];
        assert_eq!(
            due_rule(0, 0, &rules, None).map(|r| r.profile_name),
            Some("Night Owl".into())
        );
        // The minute before midnight does not fire the 00:00 rule.
        assert_eq!(due_rule(23, 59, &rules, None), None);
    }

    #[test]
    fn disabled_rules_never_fire() {
        let rules = vec![rule("r1", "08:30", "Morning", false)];
        assert_eq!(due_rule(8, 30, &rules, None), None);
    }

    #[test]
    fn single_trigger_per_minute_transition() {
        let rules = vec![rule("r1", "08:30", "Morning", true)];
        // First visit to 08:30 fires...
        assert!(due_rule(8, 30, &rules, None).is_some());
        // ...but the same minute again does not re-fire.
        assert_eq!(due_rule(8, 30, &rules, Some((8, 30))), None);
        // A different minute fires again.
        assert!(due_rule(8, 31, &rules, Some((8, 30))).is_none());
        assert!(due_rule(9, 30, &rules, Some((8, 30))).is_none());
        assert!(due_rule(8, 30, &rules, Some((7, 59))).is_some());
    }
}
