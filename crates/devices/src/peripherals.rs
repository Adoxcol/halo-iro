//! Volatile static effects for verified HID collections and feature pages.
use halo_core_types::{ChannelInfo, Color, DeviceBus, DeviceDescriptor, DeviceError, RgbDevice};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::sync::Mutex;

fn error(e: impl std::fmt::Display) -> DeviceError {
    DeviceError::Io(e.to_string())
}
fn output(h: &HidDevice, p: &[u8]) -> Result<(), DeviceError> {
    if h.write(p).map_err(error)? != p.len() {
        return Err(error("Short HID output"));
    }
    Ok(())
}
fn chroma(class: u8, command: u8, args: &[u8]) -> [u8; 91] {
    let mut p = [0; 91];
    p[2] = 0xff;
    p[6] = args.len() as u8;
    p[7] = class;
    p[8] = command;
    p[9..9 + args.len()].copy_from_slice(args);
    p[89] = p[3..89].iter().fold(0, |v, x| v ^ x);
    p
}
fn razer_exchange(h: &HidDevice, p: &[u8; 91]) -> Result<[u8; 91], DeviceError> {
    h.send_feature_report(p).map_err(error)?;
    std::thread::sleep(std::time::Duration::from_millis(2));
    let mut r = [0; 91];
    let n = h.get_feature_report(&mut r).map_err(error)?;
    if n != 91
        || r[1] != 2
        || r[2] != p[2]
        || r[6..9] != p[6..9]
        || r[89] != r[3..89].iter().fold(0, |v, x| v ^ x)
    {
        return Err(error("Unexpected Chroma response"));
    }
    Ok(r)
}
fn hidpp(h: &HidDevice, feat: u8, func: u8, data: &[u8]) -> Result<[u8; 16], DeviceError> {
    let mut p = [0; 20];
    p[..4].copy_from_slice(&[0x11, 0xff, feat, func | 9]);
    p[4..4 + data.len()].copy_from_slice(data);
    output(h, &p)?;
    let mut r = [0; 64];
    for _ in 0..4 {
        let n = h.read_timeout(&mut r, 80).map_err(error)?;
        if n == 0 {
            break;
        }
        if n == 20 && r[..4] == p[..4] {
            return Ok(r[4..20].try_into().unwrap());
        }
    }
    Err(error("Missing matching HID++ response"))
}
fn logitech(h: &HidDevice) -> Result<Protocol, DeviceError> {
    probe_hidpp(|feat, func, data| hidpp(h, feat, func, data))
}
fn probe_hidpp(
    mut query: impl FnMut(u8, u8, &[u8]) -> Result<[u8; 16], DeviceError>,
) -> Result<Protocol, DeviceError> {
    for page in [0x8071u16, 0x8070] {
        let modern = page == 0x8071;
        let feat = query(0, 0, &page.to_be_bytes())?[0];
        if feat == 0 {
            continue;
        }
        let caps = query(feat, 0, if modern { &[255, 255, 0] } else { &[] })?;
        let count = caps[if modern { 2 } else { 0 }];
        if !(1..=16).contains(&count) {
            continue;
        }
        let mut zones = Vec::new();
        for z in 0..count {
            let info = query(feat, if modern { 0 } else { 0x10 }, &[z, 255, 0])?;
            if info[0] != z {
                return Err(error("Unexpected HID++ zone index"));
            }
            for e in 0..info[if modern { 4 } else { 3 }].min(32) {
                let id = query(feat, if modern { 0 } else { 0x20 }, &[z, e, 0])?;
                if id[..4] == [z, e, 0, 1] {
                    zones.push((z, e));
                    break;
                }
            }
        }
        if !zones.is_empty() {
            return Ok(Protocol::Logitech {
                feat,
                func: if modern { 0x10 } else { 0x30 },
                zones,
            });
        }
    }
    Err(error("No verified HID++ fixed-color zone"))
}
enum Protocol {
    Razer,
    SteelSeries,
    Logitech {
        feat: u8,
        func: u8,
        zones: Vec<(u8, u8)>,
    },
}
struct Device {
    handle: Mutex<HidDevice>,
    protocol: Protocol,
    descriptor: DeviceDescriptor,
}
fn candidate(vid: u16, pid: u16, iface: i32, page: u16, usage: u16) -> bool {
    if let Some(binding) = crate::registry::hid_binding(vid, pid, iface, page, usage) {
        if matches!(
            (vid, binding.6),
            (0x1532, "DetectRazerControllers") | (0x046d, "DetectLogitechWired")
        ) {
            return true;
        }
    }
    if crate::registry::peripheral(vid, pid).is_none() {
        return false;
    }
    match (vid, pid) {
        (0x1532, 0x0203 | 0x0209 | 0x0046) => iface >= 0 && page == 1 && usage == 0,
        (0x1038, 0x184c) => iface == 3 && page >= 0xff00,
        (0x046d, 0xc336 | 0xc332 | 0xc08b) => matches!(page, 0xff00 | 0xff43) && usage == 2,
        _ => false,
    }
}
fn open(api: &HidApi, d: &DeviceInfo) -> Result<Device, DeviceError> {
    let h = d.open_device(api).map_err(error)?;
    let i = h.get_device_info().map_err(error)?;
    if i.path() != d.path()
        || !candidate(
            i.vendor_id(),
            i.product_id(),
            i.interface_number(),
            i.usage_page(),
            i.usage(),
        )
    {
        return Err(error("HID collection changed"));
    }
    let (protocol, count) = match i.vendor_id() {
        0x1532 => {
            let r = razer_exchange(&h, &chroma(0, 0x81, &[0, 0]))?;
            if r[9] == 0 || r[9] == 255 {
                return Err(error("Invalid Chroma firmware"));
            }
            (Protocol::Razer, 1)
        }
        0x1038 => {
            output(&h, &[0, 0x10, 0])?;
            let mut r = [0; 64];
            if h.read_timeout(&mut r, 120).map_err(error)? != 2
                || matches!(&r[..2], [0, 0] | [255, 255])
            {
                return Err(error("Invalid Rival 3 firmware"));
            }
            (Protocol::SteelSeries, 4)
        }
        _ => {
            let p = logitech(&h)?;
            let Protocol::Logitech { ref zones, .. } = p else {
                unreachable!()
            };
            let n = zones.len();
            (p, n)
        }
    };
    let name = d.product_string().unwrap_or("RGB peripheral").to_string();
    Ok(Device {
        handle: Mutex::new(h),
        protocol,
        descriptor: DeviceDescriptor {
            is_webhid_peripheral: true,
            default_sync_mode: halo_core_types::DeviceSyncMode::StaticOnly,
            id: format!("hid-{}", d.path().to_string_lossy()),
            vendor: d.manufacturer_string().unwrap_or("HID").into(),
            model: name.clone(),
            bus: DeviceBus::UsbHid,
            requires_pawnio: false,
            fully_supported: true,
            channels: vec![ChannelInfo {
                default_sync_mode: halo_core_types::DeviceSyncMode::StaticOnly,
                index: 0,
                hardware_label: name,
                default_led_count: count,
                max_led_count: count,
                requires_user_mapping: false,
                resizable: false,
            }],
        },
    })
}
fn rival(zone: u8, c: Color) -> [u8; 8] {
    [0, 5, 0, zone, c.r, c.g, c.b, 100]
}
impl RgbDevice for Device {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }
    fn write_channel(&mut self, i: usize, leds: &[Color]) -> Result<(), DeviceError> {
        if i != 0 {
            return Err(DeviceError::InvalidChannel(i));
        }
        if leds.len() != self.descriptor.channels[0].default_led_count {
            return Err(error("Unexpected peripheral frame length"));
        }
        let h = self.handle.get_mut().map_err(error)?;
        match &self.protocol {
            Protocol::Razer => {
                let c = leds[0];
                razer_exchange(h, &chroma(3, 0x0a, &[6, c.r, c.g, c.b]))?;
            }
            Protocol::SteelSeries => {
                for (i, &c) in leds.iter().enumerate() {
                    output(h, &rival(1 + i as u8, c))?;
                }
            }
            Protocol::Logitech { feat, func, zones } => {
                for ((z, e), c) in zones.iter().zip(leds) {
                    hidpp(
                        h,
                        *feat,
                        *func,
                        &[
                            *z,
                            *e,
                            c.r,
                            c.g,
                            c.b,
                            if *c == Color::BLACK { 0 } else { 2 },
                        ],
                    )?;
                }
            }
        }
        Ok(())
    }
}
pub fn discover(api: &HidApi, yielded: &impl Fn(u16, u16) -> bool) -> Vec<Box<dyn RgbDevice>> {
    api.device_list()
        .filter(|d| !yielded(d.vendor_id(), d.product_id()))
        .filter(|i| {
            candidate(
                i.vendor_id(),
                i.product_id(),
                i.interface_number(),
                i.usage_page(),
                i.usage(),
            )
        })
        .filter_map(|i| open(api, i).ok().map(|d| Box::new(d) as Box<dyn RgbDevice>))
        .collect()
}
pub fn test(vendor: u16) -> Result<(), DeviceError> {
    let api = HidApi::new().map_err(error)?;
    if vendor == 0x1532 {
        for i in api.device_list().filter(|d| {
            d.vendor_id() == vendor
                && d.product_id() == 0xbf
                && d.interface_number() == 1
                && d.usage_page() == 1
                && d.usage() == 0
        }) {
            let h = i.open_device(&api).map_err(error)?;
            let d = h.get_device_info().map_err(error)?;
            if d.path() == i.path()
                && d.vendor_id() == vendor
                && d.product_id() == 0xbf
                && h.get_product_string().map_err(error)?.as_deref() == Some("DeathAdder V4 Pro")
            {
                println!("1532:00BF DeathAdder V4 Pro verified. Mouse DPI and dongle notification indicators only.");
                return Ok(());
            }
        }
    }
    if let Some(i) = api.device_list().find(|i| {
        i.vendor_id() == vendor
            && candidate(
                vendor,
                i.product_id(),
                i.interface_number(),
                i.usage_page(),
                i.usage(),
            )
    }) {
        let mut d = open(&api, i)?;
        let n = d.descriptor.channels[0].default_led_count;
        d.write_channel(
            0,
            &vec![
                Color {
                    r: 210,
                    g: 190,
                    b: 245
                };
                n
            ],
        )?;
        std::thread::sleep(std::time::Duration::from_secs(3));
        return Ok(());
    }
    Err(error("No verified peripheral found"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovers_hidpp_static_by_effect_id_on_both_pages() {
        for modern in [true, false] {
            let protocol = probe_hidpp(|feat, func, args| {
                let mut out = [0; 16];
                if feat == 0 {
                    if args == [0x80, if modern { 0x71 } else { 0x70 }] {
                        out[0] = 12
                    }
                } else if args.is_empty() || args == [255, 255, 0] {
                    out[if modern { 2 } else { 0 }] = 1
                } else if args == [0, 255, 0] {
                    assert_eq!(func, if modern { 0 } else { 0x10 });
                    out[if modern { 4 } else { 3 }] = 2
                } else if args == [0, 1, 0] {
                    assert_eq!(func, if modern { 0 } else { 0x20 });
                    out[..4].copy_from_slice(&[0, 1, 0, 1]);
                }
                Ok(out)
            })
            .unwrap();
            let Protocol::Logitech { feat, func, zones } = protocol else {
                panic!("Expected HID++")
            };
            assert_eq!(feat, 12);
            assert_eq!(func, if modern { 0x10 } else { 0x30 });
            assert_eq!(zones, [(0, 1)]);
        }
        assert!(probe_hidpp(|_, _, _| Ok([0; 16])).is_err());
    }
    #[test]
    fn chroma_firmware_and_static() {
        let p = chroma(0, 0x81, &[0, 0]);
        assert_eq!(&p[6..9], &[2, 0, 0x81]);
        assert_eq!(p[89], 0x83);
        let p = chroma(3, 10, &[6, 1, 2, 3]);
        assert_eq!(&p[6..13], &[4, 3, 10, 6, 1, 2, 3]);
        assert_eq!(p.len(), 91);
    }
    #[test]
    fn rival_frame_and_collection_filter() {
        assert_eq!(
            rival(2, Color { r: 1, g: 2, b: 3 }),
            [0, 5, 0, 2, 1, 2, 3, 100]
        );
        assert!(candidate(0x046d, 0xc083, 1, 0xff00, 2));
        assert!(!candidate(0x046d, 0xc083, 2, 0xff00, 2));
        assert!(candidate(0x1532, 0x0203, 2, 1, 2));
        assert!(!candidate(0x1532, 0xbf, 1, 1, 0));
        assert!(!candidate(0x046d, 0xffff, 1, 0xff00, 2));
        assert!(!candidate(0x1038, 0x184c, 0, 1, 2));
    }
}
