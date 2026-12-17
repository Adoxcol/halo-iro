//! USB HID GPU drivers (Intel Arc A770 Limited Edition).

use halo_core_types::{
    ChannelInfo, Color, DeviceBus, DeviceDescriptor, DeviceError, DeviceSyncMode, RgbDevice,
};

/// Discover Intel Arc A770 Limited Edition (`0x2516:0x01B5`, Cooler Master USB HID).
pub fn detect_hid_gpus(
    api: &hidapi::HidApi,
    yielded: &dyn Fn(u16, u16) -> bool,
    claimed: &mut Vec<String>,
    out: &mut Vec<Box<dyn RgbDevice>>,
) {
    const INTEL_ARC_VID: u16 = 0x2516;
    const INTEL_ARC_PID: u16 = 0x01b5;
    if yielded(INTEL_ARC_VID, INTEL_ARC_PID) {
        return;
    }
    let Some(info) = api.device_list().find(|d| {
        d.vendor_id() == INTEL_ARC_VID
            && d.product_id() == INTEL_ARC_PID
            && d.interface_number() == 1
            && d.usage_page() == 0xff00
    }) else {
        return;
    };
    let Ok(dev) = info.open_device(api) else {
        return;
    };
    let mut pkt = [0u8; 65];
    pkt[1..3].copy_from_slice(&[0x41, 0x03]);
    let _ = dev.write(&pkt);
    let mut rbuf = [0u8; 64];
    let _ = dev.read_timeout(&mut rbuf, 100);
    pkt.fill(0);
    pkt[1..3].copy_from_slice(&[0x51, 0x28]);
    let _ = dev.write(&pkt);
    let _ = dev.read_timeout(&mut rbuf, 100);

    claimed.push(format!("{INTEL_ARC_VID:04x}:{INTEL_ARC_PID:04x}"));
    out.push(Box::new(IntelArcA770Driver {
        dev: std::sync::Mutex::new(dev),
        descriptor: DeviceDescriptor {
            is_webhid_peripheral: false,
            default_sync_mode: DeviceSyncMode::FullDynamic,
            id: "intel-arc-a770-le".into(),
            vendor: "Intel".into(),
            model: "Arc A770 Limited Edition".into(),
            bus: DeviceBus::IntelIgclI2c,
            requires_pawnio: false,
            fully_supported: true,
            channels: vec![
                ChannelInfo {
                    default_sync_mode: DeviceSyncMode::FullDynamic,
                    index: 0,
                    hardware_label: "Fan 1".into(),
                    default_led_count: 16,
                    max_led_count: 16,
                    resizable: false,
                    requires_user_mapping: false,
                },
                ChannelInfo {
                    default_sync_mode: DeviceSyncMode::FullDynamic,
                    index: 1,
                    hardware_label: "Fan 2".into(),
                    default_led_count: 16,
                    max_led_count: 16,
                    resizable: false,
                    requires_user_mapping: false,
                },
                ChannelInfo {
                    default_sync_mode: DeviceSyncMode::FullDynamic,
                    index: 2,
                    hardware_label: "Backplate".into(),
                    default_led_count: 8,
                    max_led_count: 8,
                    resizable: false,
                    requires_user_mapping: false,
                },
                ChannelInfo {
                    default_sync_mode: DeviceSyncMode::FullDynamic,
                    index: 3,
                    hardware_label: "Ring".into(),
                    default_led_count: 50,
                    max_led_count: 50,
                    resizable: false,
                    requires_user_mapping: false,
                },
                ChannelInfo {
                    default_sync_mode: DeviceSyncMode::FullDynamic,
                    index: 4,
                    hardware_label: "Logo".into(),
                    default_led_count: 1,
                    max_led_count: 1,
                    resizable: false,
                    requires_user_mapping: false,
                },
            ],
        },
        last: [None, None, None, None, None],
    }));
}

struct IntelArcA770Driver {
    dev: std::sync::Mutex<hidapi::HidDevice>,
    descriptor: DeviceDescriptor,
    last: [Option<Vec<Color>>; 5],
}

impl RgbDevice for IntelArcA770Driver {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }

    fn write_channel(&mut self, channel_index: usize, leds: &[Color]) -> Result<(), DeviceError> {
        const FAN1: [u8; 16] = [
            0x01, 0x04, 0x07, 0x0a, 0x0d, 0x10, 0x13, 0x16, 0x19, 0x1c, 0x1f, 0x22, 0x25, 0x28,
            0x2b, 0x2e,
        ];
        const FAN2: [u8; 16] = [
            0x31, 0x34, 0x37, 0x3a, 0x3d, 0x40, 0x43, 0x46, 0x49, 0x4c, 0x4f, 0x52, 0x55, 0x58,
            0x5b, 0x5e,
        ];
        const BACK: [u8; 8] = [0x02, 0x05, 0x08, 0x0b, 0x0e, 0x11, 0x14, 0x17];
        const RING: [u8; 50] = [
            0x00, 0x03, 0x06, 0x09, 0x0c, 0x0f, 0x12, 0x15, 0x18, 0x1b, 0x1e, 0x21, 0x24, 0x27,
            0x2a, 0x2d, 0x30, 0x33, 0x36, 0x39, 0x3c, 0x3f, 0x42, 0x45, 0x48, 0x4b, 0x4e, 0x51,
            0x54, 0x57, 0x5a, 0x5d, 0x60, 0x63, 0x66, 0x69, 0x6c, 0x6f, 0x72, 0x75, 0x78, 0x7b,
            0x7e, 0x81, 0x84, 0x87, 0x8a, 0x8d, 0x90, 0x93,
        ];
        const LOGO: [u8; 1] = [0x96];
        let ids: &[u8] = match channel_index {
            0 => &FAN1,
            1 => &FAN2,
            2 => &BACK,
            3 => &RING,
            4 => &LOGO,
            _ => return Err(DeviceError::InvalidChannel(channel_index)),
        };
        if self.last[channel_index].as_deref() == Some(leds) {
            return Ok(());
        }
        let dev = self
            .dev
            .lock()
            .map_err(|_| DeviceError::Io("Intel Arc HID mutex poisoned".into()))?;
        let mut idx = 0usize;
        while idx < ids.len() {
            let chunk = (ids.len() - idx).min(15);
            let mut pkt = [0u8; 65];
            pkt[1] = 0xc0;
            pkt[2] = 0x01;
            pkt[3] = chunk as u8;
            for j in 0..chunk {
                let led_id = ids[idx + j];
                let c = leds.get(idx + j).copied().unwrap_or(Color::BLACK);
                let off = 5 + j * 4;
                pkt[off] = led_id;
                if led_id == 0x96 {
                    pkt[off + 1] = c.r.max(c.g).max(c.b);
                } else {
                    pkt[off + 1] = c.r;
                    pkt[off + 2] = c.g;
                    pkt[off + 3] = c.b;
                }
            }
            dev.write(&pkt)
                .map_err(|e| DeviceError::Io(e.to_string()))?;
            let mut ack = [0u8; 64];
            let _ = dev.read_timeout(&mut ack, 50);
            idx += chunk;
        }
        self.last[channel_index] = Some(leds.to_vec());
        Ok(())
    }
}
