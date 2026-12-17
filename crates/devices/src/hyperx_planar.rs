//! Reusable HyperX Alloy Origins / Elite 2 planar USB HID keyboard family (`0x04 0xF2`).
//!
//! Matches OpenRGB `HyperXAlloyOriginsController` and SignalRGB `HyperX_Alloy_*.js` feature reports:
//! - Init report: `[0x00, 0x04, 0xF2, 0, 0, 0, 0, 0, 0, chunk_count]` (65-byte HID feature report)
//! - Color chunks: `[0x00, (0x81, R, G, B) * 16]` across 5 (`80` slots) or 9 (`144` slots) reports.

use crate::plugin_loader::{DevicePluginManifest, PluginProtocol};
use halo_core_types::{
    ChannelInfo, Color, DeviceBus, DeviceCategory, DeviceDescriptor, DeviceError, DeviceSyncMode,
    Point2D, RgbDevice,
};
use hidapi::{HidApi, HidDevice};
use std::collections::HashSet;
use std::sync::Mutex;

#[derive(Clone, Copy)]
struct BuiltinHyperxModel {
    vid: u16,
    pid: u16,
    name: &'static str,
    chunks: u8,
    led_count: usize,
}

const BUILTIN_MODELS: &[BuiltinHyperxModel] = &[
    BuiltinHyperxModel {
        vid: 0x0951,
        pid: 0x16e5,
        name: "HyperX Alloy Origins",
        chunks: 9,
        led_count: 105,
    },
    BuiltinHyperxModel {
        vid: 0x03f0,
        pid: 0x0591,
        name: "HyperX Alloy Origins",
        chunks: 9,
        led_count: 105,
    },
    BuiltinHyperxModel {
        vid: 0x0951,
        pid: 0x1711,
        name: "HyperX Alloy Elite 2",
        chunks: 9,
        led_count: 108,
    },
    BuiltinHyperxModel {
        vid: 0x03f0,
        pid: 0x058f,
        name: "HyperX Alloy Elite 2",
        chunks: 9,
        led_count: 108,
    },
    BuiltinHyperxModel {
        vid: 0x0951,
        pid: 0x1734,
        name: "HyperX Alloy Origins 60",
        chunks: 5,
        led_count: 61,
    },
    BuiltinHyperxModel {
        vid: 0x03f0,
        pid: 0x0c8e,
        name: "HyperX Alloy Origins 60",
        chunks: 5,
        led_count: 61,
    },
    BuiltinHyperxModel {
        vid: 0x03f0,
        pid: 0x038f,
        name: "HyperX Alloy Origins 65",
        chunks: 5,
        led_count: 67,
    },
];

pub struct HyperxPlanarKeyboard {
    handle: Mutex<HidDevice>,
    chunks: u8,
    wire_indices: Vec<u16>,
    positions: Vec<Point2D>,
    descriptor: DeviceDescriptor,
}

fn io_err(e: impl std::fmt::Display) -> DeviceError {
    DeviceError::Io(e.to_string())
}

pub fn build_planar_reports(chunks: u8, wire_indices: &[u16], leds: &[Color]) -> Vec<[u8; 65]> {
    let total_slots = usize::from(chunks) * 16;
    let mut slots = vec![Color::BLACK; total_slots];
    for (i, &c) in leds.iter().enumerate() {
        let slot = wire_indices.get(i).copied().unwrap_or(i as u16) as usize;
        if slot < total_slots {
            slots[slot] = c;
        }
    }

    let mut reports = Vec::with_capacity(1 + usize::from(chunks));
    let mut init = [0u8; 65];
    init[1] = 0x04;
    init[2] = 0xf2;
    init[9] = chunks;
    reports.push(init);

    for chunk in slots.chunks(16) {
        let mut pkt = [0u8; 65];
        for (j, c) in chunk.iter().enumerate() {
            let off = 1 + j * 4;
            pkt[off] = 0x81;
            pkt[off + 1] = c.r;
            pkt[off + 2] = c.g;
            pkt[off + 3] = c.b;
        }
        reports.push(pkt);
    }
    reports
}

impl RgbDevice for HyperxPlanarKeyboard {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }

    fn category(&self) -> Option<DeviceCategory> {
        Some(DeviceCategory::Keyboard)
    }

    fn physical_positions(&self) -> &[Point2D] {
        &self.positions
    }

    fn reported_led_count(&self, info: &ChannelInfo) -> Option<usize> {
        Some(info.default_led_count)
    }

    fn write_channel(&mut self, channel_index: usize, leds: &[Color]) -> Result<(), DeviceError> {
        if channel_index != 0 {
            return Err(DeviceError::InvalidChannel(channel_index));
        }
        let h = self.handle.get_mut().map_err(io_err)?;
        for pkt in build_planar_reports(self.chunks, &self.wire_indices, leds) {
            h.send_feature_report(&pkt).map_err(io_err)?;
        }
        Ok(())
    }
}

pub fn discover(
    api: &HidApi,
    yielded: &impl Fn(u16, u16) -> bool,
    claimed: &mut Vec<String>,
    plugins: &[DevicePluginManifest],
    out: &mut Vec<Box<dyn RgbDevice>>,
) {
    let mut seen: HashSet<(u16, u16)> = HashSet::new();

    for info in api.device_list() {
        let (vid, pid) = (info.vendor_id(), info.product_id());
        if info.interface_number() != 3 || yielded(vid, pid) || seen.contains(&(vid, pid)) {
            continue;
        }

        let plugin_match = plugins.iter().find(|p| {
            p.protocol == PluginProtocol::HyperxPlanar
                && p.vid_u16() == Some(vid)
                && p.pid_u16() == Some(pid)
        });
        let builtin = BUILTIN_MODELS.iter().find(|m| (m.vid, m.pid) == (vid, pid));

        let (name, vendor, led_count, chunks, wire_indices, positions, sync_mode) =
            if let Some(p) = plugin_match {
                let n = p.led_count();
                let max_slot = p.wire_indices.iter().copied().max().unwrap_or(127) as usize + 1;
                let chunks = (max_slot.div_ceil(16)).clamp(5, 9) as u8;
                (
                    p.name.clone(),
                    p.vendor.clone(),
                    n,
                    chunks,
                    if p.wire_indices.len() == n {
                        p.wire_indices.clone()
                    } else {
                        (0..n as u16).collect()
                    },
                    p.normalized_positions(),
                    p.sync_mode.unwrap_or(DeviceSyncMode::FullDynamic),
                )
            } else if let Some(b) = builtin {
                (
                    b.name.to_string(),
                    "HyperX".to_string(),
                    b.led_count,
                    b.chunks,
                    (0..b.led_count as u16).collect(),
                    vec![],
                    DeviceSyncMode::FullDynamic,
                )
            } else {
                continue;
            };

        let Ok(handle) = info.open_device(api) else {
            continue;
        };
        seen.insert((vid, pid));
        claimed.push(format!("{vid:04x}:{pid:04x}"));
        out.push(Box::new(HyperxPlanarKeyboard {
            handle: Mutex::new(handle),
            chunks,
            wire_indices,
            positions,
            descriptor: DeviceDescriptor {
                is_webhid_peripheral: false,
                default_sync_mode: sync_mode,
                id: format!("hyperx-{vid:04x}-{pid:04x}"),
                vendor,
                model: name.clone(),
                bus: DeviceBus::UsbHid,
                requires_pawnio: false,
                fully_supported: true,
                channels: vec![ChannelInfo {
                    index: 0,
                    default_sync_mode: sync_mode,
                    hardware_label: format!("{name} Keys"),
                    default_led_count: led_count,
                    max_led_count: led_count,
                    resizable: false,
                    requires_user_mapping: false,
                }],
            },
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planar_reports_pack_init_and_key_slots() {
        let reports = build_planar_reports(
            5,
            &[0, 17],
            &[Color::new(10, 20, 30), Color::new(40, 50, 60)],
        );
        assert_eq!(reports.len(), 6);
        assert_eq!(reports[0][1..10], [0x04, 0xf2, 0, 0, 0, 0, 0, 0, 5]);
        assert_eq!(reports[1][1..5], [0x81, 10, 20, 30]);
        assert_eq!(reports[2][5..9], [0x81, 40, 50, 60]);
    }
}
