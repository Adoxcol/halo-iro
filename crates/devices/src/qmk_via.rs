//! VIA v3 Raw HID. One logical LED controls the whole keyboard.
//! A leading zero is hidapi's unnumbered report ID, outside the 32-byte payload.
use halo_core_types::{
    ChannelInfo, Color, DeviceBus, DeviceCategory, DeviceDescriptor, DeviceError, DeviceSyncMode,
    EffectSpec, RgbDevice,
};
use hidapi::{HidApi, HidDevice};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MATRIX: u8 = 3;
const LIGHT: u8 = 2;
const BRIGHTNESS: u8 = 1;
const MODE: u8 = 2;
const SPEED: u8 = 3;
const HUE_SAT: u8 = 4;

fn packet(get: bool, channel: u8, id: u8, data: &[u8]) -> [u8; 33] {
    let mut report = [0; 33];
    report[1..4].copy_from_slice(&[if get { 8 } else { 7 }, channel, id]);
    report[4..4 + data.len()].copy_from_slice(data);
    report
}
fn reply(buf: &[u8], key: &[u8]) -> Option<[u8; 2]> {
    let data = match buf {
        [0, rest @ ..] if rest.len() == 32 => rest,
        p if p.len() == 32 => p,
        _ => return None,
    };
    (data[0] == 8 && &data[..3] == key).then_some([data[3], data[4]])
}
fn query(h: &HidDevice, ch: u8, id: u8) -> Option<[u8; 2]> {
    let request = packet(true, ch, id, &[0xff, 0xff]);
    if h.write(&request).ok()? != request.len() {
        return None;
    }
    let mut buf = [0; 33];
    let n = h.read_timeout(&mut buf, 65).ok()?;
    reply(&buf[..n], &request[1..4])
}
fn probe(h: &HidDevice) -> Option<(u8, u8)> {
    // Some firmware uses the older 0x80-based rgblight value IDs.
    for (ch, base) in [(MATRIX, 0), (LIGHT, 0), (LIGHT, 0x7f)] {
        if !matches!(query(h, ch, base + MODE), Some([0..=127, _])) {
            continue;
        }
        if query(h, ch, base + BRIGHTNESS).is_some() && query(h, ch, base + HUE_SAT).is_some() {
            return Some((ch, base));
        }
    }
    None
}
fn hsv(c: Color) -> [u8; 3] {
    let [r, g, b] = [c.r, c.g, c.b].map(f32::from);
    let v = r.max(g).max(b);
    let d = v - r.min(g).min(b);
    if d == 0. {
        return [0, 0, v as u8];
    }
    let h = if v == r {
        (g - b) / d
    } else if v == g {
        2. + (b - r) / d
    } else {
        4. + (r - g) / d
    };
    [
        (h.rem_euclid(6.) * 255. / 6.).round() as u8,
        (255. * d / v).round() as u8,
        v as u8,
    ]
}
struct Via {
    handle: Mutex<HidDevice>,
    descriptor: DeviceDescriptor,
    ch: u8,
    base: u8,
    previous: Option<[u8; 3]>,
    next: Instant,
}
impl Via {
    fn set(&mut self, id: u8, data: &[u8]) -> Result<(), DeviceError> {
        let report = packet(false, self.ch, self.base + id, data);
        let h = self
            .handle
            .get_mut()
            .map_err(|e| DeviceError::Io(e.to_string()))?;
        if h.write(&report)
            .map_err(|e| DeviceError::Io(e.to_string()))?
            != report.len()
        {
            return Err(DeviceError::Io("Short VIA transfer".into()));
        }
        // Drain queued echoes without waiting for the next animation frame.
        let _ = h.read_timeout(&mut [0; 33], 0);
        Ok(())
    }
}
impl RgbDevice for Via {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }
    fn category(&self) -> Option<DeviceCategory> {
        Some(DeviceCategory::Keyboard)
    }
    fn try_write_channel(&mut self, i: usize, leds: &[Color]) -> Result<bool, DeviceError> {
        if Instant::now() < self.next {
            return Ok(false);
        }
        self.next = Instant::now() + Duration::from_millis(45);
        self.write_channel(i, leds)?;
        Ok(true)
    }
    fn write_channel(&mut self, i: usize, leds: &[Color]) -> Result<(), DeviceError> {
        if i != 0 || leds.len() != 1 {
            return Err(DeviceError::InvalidChannel(i));
        }
        let value = hsv(leds[0]);
        let prev = self.previous.take();
        if prev.is_none() {
            self.set(MODE, &[1])?;
        }
        if prev.is_none_or(|old| old[..2] != value[..2]) {
            self.set(HUE_SAT, &value[..2])?;
        }
        if prev.is_none_or(|old| old[2] != value[2]) {
            self.set(BRIGHTNESS, &value[2..])?;
        }
        self.previous = Some(value);
        Ok(())
    }
    fn handoff_on_quit(
        &mut self,
        e: &EffectSpec,
        primary: Color,
        _: Color,
        level: f32,
        speed: f32,
    ) -> Result<(), DeviceError> {
        // Stock VIA effect order. A custom keymap may omit or reorder animations.
        let mode = match (self.ch, e) {
            (MATRIX, EffectSpec::BreathingHalo { .. }) => 2,
            (MATRIX, EffectSpec::RainbowCycle { .. } | EffectSpec::SpectrumWave { .. }) => 6,
            (LIGHT, EffectSpec::BreathingHalo { .. }) => 2,
            (LIGHT, EffectSpec::RainbowCycle { .. }) => 6,
            (LIGHT, EffectSpec::SpectrumWave { .. }) => 9,
            _ => return Ok(()),
        };
        self.write_channel(0, &[primary.scale(level)])?;
        self.set(SPEED, &[(speed * 100.).clamp(1., 255.) as u8])?;
        self.set(MODE, &[mode])
    }
}

pub fn discover(
    api: &HidApi,
    yielded: &impl Fn(u16, u16) -> bool,
    claimed: &mut Vec<String>,
    out: &mut Vec<Box<dyn RgbDevice>>,
) {
    let dedicated = claimed.clone();
    for dev in api
        .device_list()
        .filter(|d| d.usage_page() == 0xff60 && d.usage() == 0x61)
    {
        let (vid, pid) = (dev.vendor_id(), dev.product_id());
        let pair = format!("{vid:04x}:{pid:04x}");
        if yielded(vid, pid) || dedicated.contains(&pair) || (vid, pid) == (0x352d, 0x2383) {
            continue;
        }
        let Ok(h) = dev.open_device(api) else {
            continue;
        };
        let Some((ch, base)) = probe(&h) else {
            continue;
        };
        let path = dev
            .serial_number()
            .filter(|s| !s.is_empty())
            .map(str::as_bytes)
            .unwrap_or(dev.path().to_bytes());
        let suffix = path.iter().fold(2166136261u32, |v, b| {
            (v ^ u32::from(*b)).wrapping_mul(16777619)
        });
        let mode = DeviceSyncMode::StaticOnly;
        let descriptor = DeviceDescriptor {
            id: format!("qmk-via-{vid:04x}-{pid:04x}-{suffix:08x}"),
            vendor: dev.manufacturer_string().unwrap_or("QMK").into(),
            model: dev
                .product_string()
                .unwrap_or(if (vid, pid) == (0x3434, 0xe20) {
                    "Keychron K2 HE"
                } else {
                    "VIA Keyboard"
                })
                .into(),
            bus: DeviceBus::UsbHid,
            requires_pawnio: false,
            fully_supported: true,
            is_webhid_peripheral: false,
            default_sync_mode: mode,
            channels: vec![ChannelInfo {
                index: 0,
                hardware_label: if ch == MATRIX {
                    "VIA RGB Matrix"
                } else {
                    "VIA RGB Light"
                }
                .into(),
                default_led_count: 1,
                max_led_count: 1,
                resizable: false,
                requires_user_mapping: false,
                default_sync_mode: mode,
            }],
        };
        claimed.push(pair);
        out.push(Box::new(Via {
            handle: Mutex::new(h),
            descriptor,
            ch,
            base,
            previous: None,
            next: Instant::now(),
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn via_reports_are_volatile_and_exactly_32_bytes_plus_id() {
        assert_eq!(
            &packet(false, MATRIX, HUE_SAT, &[85, 255])[..6],
            &[0, 7, 3, 4, 85, 255]
        );
        assert_eq!(hsv(Color::new(0, 128, 0)), [85, 255, 128]);
        let mut r = packet(true, LIGHT, MODE, &[1]);
        assert_eq!(reply(&r[1..], &[8, 2, 2]), Some([1, 0]));
        assert!(reply(&r, &[8, 3, 2]).is_none());
        r[1] = 255;
        assert!(reply(&r[1..], &[8, 2, 2]).is_none());
        for id in 1..=4 {
            assert_eq!(packet(false, LIGHT, id, &[0])[1], 7);
        }
    }
}
