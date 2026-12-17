//! IT5711 Fusion 2 feature protocol. Layout and calibration reference:
//! OpenRGB, GigabyteRGBFusion2USBController, revision 86938c51c4fded54c4dcb713f0a607dde1411364.
use halo_core_types::{ChannelInfo, Color, DeviceBus, DeviceDescriptor, DeviceError, RgbDevice};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::sync::Mutex;
pub const GIGABYTE_ITE_VID: u16 = 0x048d;
pub const GIGABYTE_ITE_PIDS: &[u16] = &[0x5711, 0x5702, 0x8297];
const COMMANDS: [u8; 3] = [0x58, 0x59, 0x62];
/// Disable built-in effects for ARGB_V2_1, ARGB_V2_2 and ARGB_V2_3.
const DISABLE_ALL_ARGB_MASK: u8 = 0x01 | 0x02 | 0x08;

fn cc_report(cmd: u8, a: u8, b: u8) -> [u8; 64] {
    let mut p = [0; 64];
    p[..4].copy_from_slice(&[0xcc, cmd, a, b]);
    p
}

/// Stop beat and MCU LampArray control, clear the effect banks, then commit direct mode.
fn init_reports() -> Vec<[u8; 64]> {
    let mut reports = vec![cc_report(0x31, 0, 0), cc_report(0x48, 0, 0)];
    reports.extend((0x20..=0x27).map(|reg| cc_report(reg, 0, 0)));
    reports.extend((0x90..=0x92).map(|reg| cc_report(reg, 0, 0)));
    reports.push(cc_report(0x32, DISABLE_ALL_ARGB_MASK, 0));
    reports.push(cc_report(0x28, 0xff, 0x07));
    reports
}

fn log_send(handle: &HidDevice, p: &[u8; 64], verbose: bool) -> Result<(), DeviceError> {
    let result = handle.send_feature_report(p);
    if verbose {
        match &result {
            Ok(()) => println!("[ite] feature report {}B cmd={:#04x} -> ok", p.len(), p[1]),
            Err(e) => println!(
                "[ite] feature report {}B cmd={:#04x} -> ERROR {e}",
                p.len(),
                p[1]
            ),
        }
    }
    result.map_err(|e| DeviceError::Io(e.to_string()))
}

fn matches(info: &DeviceInfo) -> bool {
    accepts(
        info.vendor_id(),
        info.product_id(),
        info.interface_number(),
        info.usage_page(),
        info.usage(),
    )
}
fn accepts(vid: u16, pid: u16, interface: i32, page: u16, usage: u16) -> bool {
    (vid, pid, interface, page, usage) == (GIGABYTE_ITE_VID, 0x5711, 1, 0xff89, 0xcc)
}

fn query(handle: &HidDevice, selector: u8, verbose: bool) -> Result<[u8; 64], DeviceError> {
    log_send(handle, &cc_report(selector, 0, 0), verbose)?;
    let mut reply = [0; 64];
    reply[0] = 0xcc;
    let read = handle.get_feature_report(&mut reply);
    if verbose {
        match &read {
            Ok(n) => println!("[ite] feature read cmd={selector:#04x} -> {n}B"),
            Err(e) => println!("[ite] feature read cmd={selector:#04x} -> ERROR {e}"),
        }
    }
    let n = read.map_err(|e| DeviceError::Io(e.to_string()))?;
    if n != 64 || reply[0] != 0xcc {
        return Err(DeviceError::Io("Invalid IT5711 feature reply".into()));
    }
    Ok(reply)
}

fn calibration(raw: &[u8]) -> Result<[usize; 3], DeviceError> {
    let order = [raw[2] as usize, raw[1] as usize, raw[0] as usize];
    let mut sorted = order;
    sorted.sort();
    if raw[3] != 0 || sorted != [0, 1, 2] {
        return Err(DeviceError::Io("Invalid IT5711 RGB calibration".into()));
    }
    Ok(order)
}

fn frame(
    channel: usize,
    order: [usize; 3],
    leds: &[Color],
    mut send: impl FnMut(&[u8; 64]) -> Result<(), DeviceError>,
) -> Result<(), DeviceError> {
    let command = COMMANDS
        .get(channel)
        .ok_or(DeviceError::InvalidChannel(channel))?;
    if !(1..=120).contains(&leds.len()) {
        return Err(DeviceError::Io("ITE header length must be 1–120".into()));
    }
    for (index, block) in leds.chunks(19).enumerate() {
        let mut p = [0; 64];
        p[0] = 0xcc;
        p[1] = *command;
        p[2..4].copy_from_slice(&((index * 57) as u16).to_le_bytes());
        p[4] = (block.len() * 3) as u8;
        for (pixel, c) in p[5..].as_chunks_mut::<3>().0.iter_mut().zip(block) {
            pixel[order[0]] = c.r;
            pixel[order[1]] = c.g;
            pixel[order[2]] = c.b;
        }
        send(&p)?;
    }
    Ok(())
}

/// Fusion 2 uses zone numbers for effects, separate from direct-strip command IDs.
pub(super) fn onboard_report(zone: u8, scene: &halo_core_types::Handoff) -> Option<[u8; 64]> {
    use halo_core_types::EffectSpec;
    if zone >= 8 || scene.brightness <= 0. {
        return None;
    }
    let mut p = cc_report(0x20 + zone, 1 << zone, 0);
    let slow = (9. - scene.speed * 5.).round().clamp(0., 9.) as u16;
    p[12] = (scene.brightness.clamp(0., 1.) * 255.).round() as u8;
    let c = scene.primary;
    p[14..17].copy_from_slice(&[c.b, c.g, c.r]);
    let periods = match scene.effect {
        EffectSpec::BreathingHalo { .. } => {
            p[11] = 2;
            let fade = 400 + 100 * slow + 100 * slow.saturating_sub(6);
            [fade, fade, 200]
        }
        EffectSpec::RainbowCycle { .. } => {
            p[11] = 4;
            p[30] = 7;
            let step = 300 + slow * 100 + if slow == 9 { 1300 } else { 0 };
            [step, step - 200, 0]
        }
        EffectSpec::SpectrumWave { .. } => {
            p[11] = 6;
            p[30..32].copy_from_slice(&[7, 1]);
            [((slow + 1) * (slow + 2) + 10) * 5 / 2, 0, 0]
        }
        _ => return None,
    };
    for (pair, ms) in p[22..28].as_chunks_mut::<2>().0.iter_mut().zip(periods) {
        *pair = ms.to_le_bytes();
    }
    Some(p)
}

pub struct GigabyteIteDriver {
    handle: Mutex<HidDevice>,
    verbose: bool,
    descriptor: DeviceDescriptor,
    orders: [[usize; 3]; 3],
    direct: u8,
    counts: [u8; 3],
    previous: [usize; 3],
}

impl GigabyteIteDriver {
    pub fn open(api: &HidApi) -> Result<Option<Self>, DeviceError> {
        Self::open_verbose(api, false)
    }

    fn open_verbose(api: &HidApi, verbose: bool) -> Result<Option<Self>, DeviceError> {
        let mut candidates = api.device_list().filter(|i| matches(i));
        let Some(info) = candidates.next() else {
            return Ok(None);
        };
        if candidates.next().is_some() {
            return Err(DeviceError::Io("Multiple IT5711 controllers match".into()));
        }
        // Read motherboard model name from DMI/BIOS registry without restricting to one board;
        // controller identity is positively gated by the read-only `0x60` firmware query below.
        let board_model = std::process::Command::new(r"C:\Windows\System32\reg.exe")
            .args([
                "query",
                r"HKLM\HARDWARE\DESCRIPTION\System\BIOS",
                "/v",
                "BaseBoardProduct",
            ])
            .output()
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| {
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .find_map(|s| s.split_once("REG_SZ").map(|(_, v)| v.trim().to_string()))
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Fusion 2 IT5711 Motherboard".to_string());
        let h = api
            .open_path(info.path())
            .map_err(|e| DeviceError::Io(e.to_string()))?;
        if !matches(
            &h.get_device_info()
                .map_err(|e| DeviceError::Io(e.to_string()))?,
        ) {
            return Err(DeviceError::Io("ITE identity changed".into()));
        }
        // 60 and 61 select readback pages; neither changes LEDs or calibration.
        let identity = query(&h, 0x60, verbose)?;
        if identity[2] != 0
            || !identity[12..40].starts_with(b"IT5711-GIGABYTE")
            || u32::from_le_bytes(identity[56..60].try_into().unwrap()) >> 16 != 0x5711
        {
            return Err(DeviceError::Io(
                "Unexpected IT5711 identity response".into(),
            ));
        }
        let extra = query(&h, 0x61, verbose)?;
        let orders = [
            calibration(&identity[44..48])?,
            calibration(&identity[48..52])?,
            calibration(&extra[4..8])?,
        ];
        for report in init_reports() {
            log_send(&h, &report, verbose)?;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        Ok(Some(Self {
            handle: Mutex::new(h),
            verbose,
            orders,
            direct: DISABLE_ALL_ARGB_MASK,
            counts: [identity[8], identity[9], identity[10]],
            previous: [0; 3],
            descriptor: DeviceDescriptor {
                is_webhid_peripheral: false,
                default_sync_mode: halo_core_types::DeviceSyncMode::FullDynamic,
                id: "gigabyte-ite-5711".into(),
                vendor: "Gigabyte".into(),
                model: board_model,
                bus: DeviceBus::UsbHid,
                requires_pawnio: false,
                fully_supported: true,
                channels: (0..3)
                    .map(|index| ChannelInfo {
                        default_sync_mode: halo_core_types::DeviceSyncMode::FullDynamic,
                        index,
                        hardware_label: format!("ARGB_V2_{}", index + 1),
                        default_led_count: 12,
                        max_led_count: 120,
                        resizable: true,
                        requires_user_mapping: true,
                    })
                    .collect(),
            },
        }))
    }
}
impl RgbDevice for GigabyteIteDriver {
    fn handoff_channel(
        &mut self,
        ch: usize,
        scene: &halo_core_types::Handoff,
    ) -> Result<(), DeviceError> {
        let bit = *[1, 2, 8].get(ch).ok_or(DeviceError::InvalidChannel(ch))?;
        let Some(report) = onboard_report(5 + ch as u8, scene) else {
            return Ok(());
        };
        let h = self
            .handle
            .get_mut()
            .map_err(|e| DeviceError::Io(e.to_string()))?;
        let mask = self.direct & !bit;
        log_send(h, &cc_report(0x32, mask, 0), self.verbose)?;
        self.direct = mask;
        log_send(h, &report, self.verbose)?;
        log_send(h, &cc_report(0x28, report[2], 0), self.verbose)
    }
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }
    fn write_channel(&mut self, channel: usize, leds: &[Color]) -> Result<(), DeviceError> {
        if channel > 2 {
            return Err(DeviceError::InvalidChannel(channel));
        }
        if !(1..=120).contains(&leds.len()) {
            return Err(DeviceError::Io("Invalid ITE strip length".into()));
        }
        let h = self
            .handle
            .get_mut()
            .map_err(|e| DeviceError::Io(e.to_string()))?;
        let send = |p: &[u8; 64]| log_send(h, p, self.verbose);
        let len = self.previous[channel].max(leds.len());
        let need = if len <= 32 {
            0
        } else if len <= 64 {
            1
        } else {
            2
        };
        let nibble = (channel % 2) * 4;
        if (self.counts[channel / 2] >> nibble) & 15 < need {
            let mut counts = self.counts;
            counts[channel / 2] = (counts[channel / 2] & !(15 << nibble)) | (need << nibble);
            let mut p = [0; 64];
            p[0..2].copy_from_slice(&[0xcc, 0x34]);
            p[2..5].copy_from_slice(&counts);
            send(&p)?;
            self.counts = counts;
        }
        if self.direct != DISABLE_ALL_ARGB_MASK {
            send(&cc_report(0x32, DISABLE_ALL_ARGB_MASK, 0))?;
            std::thread::sleep(std::time::Duration::from_millis(50));
            send(&cc_report(0x28, 0xff, 0x07))?;
            self.direct = DISABLE_ALL_ARGB_MASK;
        }
        let mut pixels = [Color::BLACK; 120];
        pixels[..leds.len()].copy_from_slice(leds);
        frame(channel, self.orders[channel], &pixels[..len], send)?;
        send(&cc_report(0x28, 0xff, 0x07))?;
        self.previous[channel] = leds.len();
        Ok(())
    }
}

pub fn test_lavender() -> Result<(), DeviceError> {
    let api = HidApi::new().map_err(|e| DeviceError::Io(e.to_string()))?;
    let mut board = GigabyteIteDriver::open_verbose(&api, true)?.ok_or_else(|| {
        DeviceError::Io("X870 GAMING WIFI6 control collection unavailable".into())
    })?;
    println!("IT5711 identity + calibration verified; streaming ARGB_V2_1..3 at ~30 FPS for 3 s (every HID report logged).");
    let start = std::time::Instant::now();
    let mut frames = 0u64;
    while start.elapsed() < std::time::Duration::from_secs(3) {
        let t = start.elapsed().as_secs_f32();
        let mut leds = [Color::BLACK; 120];
        for (index, c) in leds.iter_mut().enumerate() {
            let wave = 0.5 * (1.0 + ((index as f32 / 20.0 + t) * std::f32::consts::PI).sin());
            let k = 0.25 + 0.75 * wave;
            *c = Color::new((200.0 * k) as u8, (161.0 * k) as u8, (234.0 * k) as u8);
        }
        for header in 0..3 {
            board.write_channel(header, &leds)?;
        }
        frames += 1;
        println!("[ite] frame {frames} streamed to all three headers at t={t:.2}s");
        let target = std::time::Duration::from_millis(33 * frames);
        std::thread::sleep(target.saturating_sub(start.elapsed()));
    }
    println!(
        "[ite] streamed {frames} frames in {:.2}s; final commit report sent.",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn init_sequence_disables_builtin_effects_and_applies() {
        let reports = init_reports();
        assert_eq!(reports.len(), 15);
        assert!(reports
            .iter()
            .all(|r| r.len() == 64 && r[0] == 0xcc && r[4..].iter().all(|&b| b == 0)));
        assert_eq!(&reports[0][..4], &[0xcc, 0x31, 0, 0]);
        assert_eq!(&reports[1][..4], &[0xcc, 0x48, 0, 0]);
        for (i, reg) in (0x20u8..=0x27).enumerate() {
            assert_eq!(&reports[2 + i][..4], &[0xcc, reg, 0, 0]);
        }
        for (i, reg) in (0x90u8..=0x92).enumerate() {
            assert_eq!(&reports[10 + i][..4], &[0xcc, reg, 0, 0]);
        }
        assert_eq!(&reports[13][..4], &[0xcc, 0x32, DISABLE_ALL_ARGB_MASK, 0]);
        assert_eq!(&reports[14][..4], &[0xcc, 0x28, 0xff, 0x07]);
        assert_eq!(DISABLE_ALL_ARGB_MASK, 0x0b);
    }
    #[test]
    fn only_x870_rgb_collection_matches() {
        assert!(accepts(0x048d, 0x5711, 1, 0xff89, 0xcc));
        for (iface, page, usage) in [(1, 0xff89, 0x10), (0, 0x0059, 1), (0, 0xff89, 0xcc)] {
            assert!(!accepts(0x048d, 0x5711, iface, page, usage));
        }
    }
    #[test]
    fn onboard_modes_only_select_the_requested_header() {
        use halo_core_types::{EffectSpec, Handoff};
        let mut s = Handoff {
            effect: EffectSpec::RainbowCycle {
                speed: 1.,
                palette: None,
            },
            primary: Color::new(12, 34, 56),
            secondary: Color::BLACK,
            brightness: 0.5,
            speed: 1.,
        };
        let p = onboard_report(7, &s).unwrap();
        assert_eq!(&p[..3], &[0xcc, 0x27, 0x80]);
        assert_eq!(&p[11..17], &[4, 128, 0, 56, 34, 12]);
        assert_eq!(p[30], 7);
        s.effect = EffectSpec::BreathingHalo {
            primary: s.primary,
            secondary: s.secondary,
            dual_color: false,
            brightness: 1.,
            speed: 1.,
        };
        let p = onboard_report(5, &s).unwrap();
        assert_eq!(p[11], 2);
        assert_eq!(&p[22..24], &800u16.to_le_bytes());
        s.effect = EffectSpec::SolidColor;
        assert!(onboard_report(6, &s).is_none());
    }
    #[test]
    fn three_headers_use_calibrated_chunks_and_byte_offsets() {
        for (i, cmd) in [0x58, 0x59, 0x62].into_iter().enumerate() {
            let mut out = Vec::new();
            frame(i, [1, 0, 2], &[Color::new(1, 2, 3); 120], |p| {
                out.push(*p);
                Ok(())
            })
            .unwrap();
            assert_eq!(out.len(), 7);
            assert_eq!(&out[0][..8], &[0xcc, cmd, 0, 0, 57, 2, 1, 3]);
            assert_eq!(&out[6][..8], &[0xcc, cmd, 0x56, 1, 18, 2, 1, 3]);
            assert!(out[6][23..].iter().all(|b| *b == 0));
        }
        assert!(calibration(&[2, 2, 0, 0]).is_err());
    }
}
