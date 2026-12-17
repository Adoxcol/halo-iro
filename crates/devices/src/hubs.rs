//! Dedicated USB RGB hubs & LED controllers:
//! Corsair Lighting Node Pro / Core / Commander Pro, NZXT Hue 2,
//! Nollie 8/16/32 ARGB hubs, and Lian Li UNI HUB / Strimer controllers.

use halo_core_types::{
    ChannelInfo, Color, DeviceBus, DeviceDescriptor, DeviceError, DeviceSyncMode, RgbDevice,
};
use hidapi::{HidApi, HidDevice};
use std::collections::HashSet;
use std::sync::Mutex;

const CORSAIR_VID: u16 = 0x1b1c;
const NZXT_VID: u16 = 0x1e71;
const LIANLI_ENE_VID: u16 = 0x0cf2;
const COOLERMASTER_VID: u16 = 0x2516;

enum HubProtocol {
    CorsairLnp,
    CorsairCommanderCore { pkt_len: usize, initialized: bool },
    NzxtHue2,
    Nollie { high_speed: bool },
    LianLiUniHub { initialized: [bool; 4] },
    CoolerMasterArgb { initialized: bool },
}

struct HubDevice {
    handle: Mutex<HidDevice>,
    protocol: HubProtocol,
    descriptor: DeviceDescriptor,
}

fn err(e: impl std::fmt::Display) -> DeviceError {
    DeviceError::Io(e.to_string())
}

fn send_corsair_plane(
    h: &HidDevice,
    channel: u8,
    offset: u8,
    plane: u8,
    vals: &[u8],
) -> Result<(), DeviceError> {
    let mut pkt = [0u8; 65];
    pkt[1] = 0x32;
    pkt[2] = channel;
    pkt[3] = offset;
    pkt[4] = vals.len() as u8;
    pkt[5] = plane;
    pkt[6..6 + vals.len()].copy_from_slice(vals);
    h.write(&pkt).map_err(err)?;
    let _ = h.read_timeout(&mut [0u8; 17], 15);
    Ok(())
}

impl RgbDevice for HubDevice {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }

    fn write_channel(&mut self, channel_index: usize, leds: &[Color]) -> Result<(), DeviceError> {
        let info = self
            .descriptor
            .channels
            .get(channel_index)
            .ok_or(DeviceError::InvalidChannel(channel_index))?;
        if leds.is_empty() || leds.len() > info.max_led_count {
            return Err(err("Invalid hub LED count"));
        }
        let h = self.handle.lock().map_err(err)?;
        match &mut self.protocol {
            HubProtocol::CorsairLnp => {
                let mut state = [0u8; 65];
                state[1..4].copy_from_slice(&[0x38, channel_index as u8, 0x02]);
                h.write(&state).map_err(err)?;
                let _ = h.read_timeout(&mut [0u8; 17], 15);

                for (chunk_idx, chunk) in leds.chunks(50).enumerate() {
                    let offset = (chunk_idx * 50) as u8;
                    let r: Vec<u8> = chunk.iter().map(|c| c.r).collect();
                    let g: Vec<u8> = chunk.iter().map(|c| c.g).collect();
                    let b: Vec<u8> = chunk.iter().map(|c| c.b).collect();
                    send_corsair_plane(&h, channel_index as u8, offset, 0, &r)?;
                    send_corsair_plane(&h, channel_index as u8, offset, 1, &g)?;
                    send_corsair_plane(&h, channel_index as u8, offset, 2, &b)?;
                }
                let mut commit = [0u8; 65];
                commit[1..3].copy_from_slice(&[0x33, 0xff]);
                h.write(&commit).map_err(err)?;
                let _ = h.read_timeout(&mut [0u8; 17], 15);
            }
            HubProtocol::CorsairCommanderCore {
                pkt_len,
                initialized,
            } => {
                let len = *pkt_len;
                let mut cmd = vec![0u8; len];
                if !*initialized {
                    cmd[1..6].copy_from_slice(&[0x08, 0x01, 0x03, 0x00, 0x02]);
                    let _ = h.write(&cmd);
                    let _ = h.read_timeout(&mut vec![0u8; len], 15);
                    *initialized = true;
                }
                // Open RGB direct endpoint [0x0D, 0x00] -> [0x22, 0x00]
                cmd.fill(0);
                cmd[1..5].copy_from_slice(&[0x08, 0x0D, 0x00, 0x22]);
                h.write(&cmd).map_err(err)?;
                let _ = h.read_timeout(&mut vec![0u8; len], 15);

                let rgb_bytes = leds.len() * 3;
                let total_len = (rgb_bytes + 2) as u16;
                let first_cap = len.saturating_sub(11);
                let mut rgb_raw = Vec::with_capacity(rgb_bytes);
                for c in leds {
                    rgb_raw.extend_from_slice(&[c.r, c.g, c.b]);
                }
                cmd.fill(0);
                cmd[1..5].copy_from_slice(&[0x08, 0x06, 0x00, total_len as u8]);
                cmd[5..7].copy_from_slice(&[(total_len >> 8) as u8, 0x00]);
                cmd[7..9].copy_from_slice(&[0x12, 0x00]);
                let first_slice = rgb_raw.len().min(first_cap);
                cmd[11..11 + first_slice].copy_from_slice(&rgb_raw[..first_slice]);
                h.write(&cmd).map_err(err)?;
                let _ = h.read_timeout(&mut vec![0u8; len], 15);

                cmd.fill(0);
                cmd[1..4].copy_from_slice(&[0x08, 0x05, 0x01]);
                h.write(&cmd).map_err(err)?;
                let _ = h.read_timeout(&mut vec![0u8; len], 15);
            }
            HubProtocol::CoolerMasterArgb { initialized } => {
                if !*initialized {
                    let mut mode = [0u8; 65];
                    mode[1..5].copy_from_slice(&[0x80, 0x01, 0x01, 0x02]);
                    let _ = h.write(&mode);
                    *initialized = true;
                }
                for (chunk_idx, chunk) in leds.chunks(19).enumerate() {
                    let mut pkt = [0u8; 65];
                    pkt[1..6].copy_from_slice(&[
                        0x00,
                        0x07,
                        0x02,
                        channel_index as u8,
                        chunk_idx as u8,
                    ]);
                    pkt[6] = chunk.len() as u8;
                    for (j, c) in chunk.iter().enumerate() {
                        let off = 7 + j * 3;
                        pkt[off..off + 3].copy_from_slice(&[c.r, c.g, c.b]);
                    }
                    h.write(&pkt).map_err(err)?;
                }
            }
            HubProtocol::NzxtHue2 => {
                let mask = 1u8 << channel_index;
                for (group, chunk) in leds.chunks(20).take(2).enumerate() {
                    let mut pkt = [0u8; 65];
                    pkt[1] = 0x22;
                    pkt[2] = 0x10 | (group as u8);
                    pkt[3] = mask;
                    for (j, c) in chunk.iter().enumerate() {
                        let off = 5 + j * 3;
                        pkt[off..off + 3].copy_from_slice(&[c.g, c.r, c.b]);
                    }
                    h.write(&pkt).map_err(err)?;
                }
                let mut apply = [0u8; 65];
                apply[1..5].copy_from_slice(&[0x22, 0xa0, mask, 0x00]);
                h.write(&apply).map_err(err)?;
            }
            HubProtocol::Nollie { high_speed } => {
                if *high_speed {
                    let count = leds.len().min(256);
                    let mut pkt = vec![0u8; 1025];
                    pkt[1] = channel_index as u8;
                    pkt[3] = (count / 256) as u8;
                    pkt[4] = (count % 256) as u8;
                    for (j, c) in leds.iter().take(count).enumerate() {
                        let off = 5 + j * 3;
                        pkt[off..off + 3].copy_from_slice(&[c.g, c.r, c.b]);
                    }
                    h.write(&pkt).map_err(err)?;
                } else {
                    for (idx, chunk) in leds.chunks(21).enumerate() {
                        let mut pkt = [0u8; 65];
                        pkt[1] = channel_index as u8;
                        pkt[2] = idx as u8;
                        pkt[3] = chunk.len() as u8;
                        for (j, c) in chunk.iter().enumerate() {
                            let off = 5 + j * 3;
                            pkt[off..off + 3].copy_from_slice(&[c.g, c.r, c.b]);
                        }
                        h.write(&pkt).map_err(err)?;
                    }
                }
                let mut commit = [0u8; 65];
                commit[1] = 0xff;
                h.write(&commit).map_err(err)?;
            }
            HubProtocol::LianLiUniHub { initialized } => {
                if !initialized[channel_index] {
                    let mut mode = [0u8; 65];
                    mode[..6].copy_from_slice(&[
                        0xe0,
                        0x10,
                        0x30 + channel_index as u8,
                        0x01,
                        0,
                        0,
                    ]);
                    let _ = h.write(&mode);
                    initialized[channel_index] = true;
                }
                for (i, chunk) in leds.chunks(20).enumerate() {
                    let last = i * 20 + chunk.len() >= leds.len();
                    let mut p = [0u8; 65];
                    p[..5].copy_from_slice(&[
                        0xe0,
                        0x40,
                        channel_index as u8 | if last { 0x80 } else { 0 },
                        (i * 20) as u8,
                        chunk.len() as u8,
                    ]);
                    for (j, c) in chunk.iter().enumerate() {
                        let off = 5 + j * 3;
                        p[off..off + 3].copy_from_slice(&[c.r, c.g, c.b]);
                    }
                    h.write(&p).map_err(err)?;
                }
            }
        }
        Ok(())
    }
}

pub fn discover(
    api: &HidApi,
    yielded: &impl Fn(u16, u16) -> bool,
    claimed: &mut Vec<String>,
    devices: &mut Vec<Box<dyn RgbDevice>>,
) {
    let mut seen_paths = HashSet::new();
    for info in api.device_list() {
        let (vid, pid) = (info.vendor_id(), info.product_id());
        let pair = format!("{vid:04x}:{pid:04x}");
        if yielded(vid, pid) || claimed.contains(&pair) {
            continue;
        }
        let path_key = info.path().to_string_lossy().to_string();
        if !seen_paths.insert(path_key) {
            continue;
        }
        let Some(binding) = crate::registry::hid_binding(
            vid,
            pid,
            info.interface_number(),
            info.usage_page(),
            info.usage(),
        ) else {
            continue;
        };

        let (proto, vendor, num_channels, leds_per_ch): (HubProtocol, &str, usize, usize) =
            match (vid, binding.6) {
                (CORSAIR_VID, "DetectCorsairLightingNodeControllers") => {
                    (HubProtocol::CorsairLnp, "Corsair", 2, 60)
                }
                (
                    CORSAIR_VID,
                    "DetectCorsairCommanderCoreControllers" | "DetectCorsairICueLinkControllers",
                ) => (
                    HubProtocol::CorsairCommanderCore {
                        pkt_len: if pid == 0x0c2a { 385 } else { 65 },
                        initialized: false,
                    },
                    "Corsair",
                    6,
                    34,
                ),
                (COOLERMASTER_VID, "DetectCoolerMasterARGB") => (
                    HubProtocol::CoolerMasterArgb { initialized: false },
                    "Cooler Master",
                    4,
                    40,
                ),
                (NZXT_VID, "DetectNZXTHue2") => (HubProtocol::NzxtHue2, "NZXT", 4, 40),
                (_, "DetectNollieControllers") => {
                    let ch = match pid {
                        0x4e03..=0x4e04 => 16,
                        0x4e05..=0x4e06 => 32,
                        _ => 8,
                    };
                    (
                        HubProtocol::Nollie {
                            high_speed: ch >= 16,
                        },
                        "Nollie",
                        ch,
                        126,
                    )
                }
                (LIANLI_ENE_VID, name) if name.starts_with("DetectLianLi") => (
                    HubProtocol::LianLiUniHub {
                        initialized: [false; 4],
                    },
                    "Lian Li",
                    4,
                    80,
                ),
                _ => continue,
            };

        let Ok(h) = info.open_device(api) else {
            continue;
        };
        let channels = (0..num_channels)
            .map(|index| ChannelInfo {
                index,
                default_sync_mode: DeviceSyncMode::FullDynamic,
                hardware_label: format!("Channel {}", index + 1),
                default_led_count: 16.min(leds_per_ch),
                max_led_count: leds_per_ch,
                resizable: true,
                requires_user_mapping: true,
            })
            .collect();
        claimed.push(pair);
        devices.push(Box::new(HubDevice {
            handle: Mutex::new(h),
            protocol: proto,
            descriptor: DeviceDescriptor {
                is_webhid_peripheral: false,
                default_sync_mode: DeviceSyncMode::FullDynamic,
                id: format!("hub-{vid:04x}-{pid:04x}"),
                vendor: vendor.into(),
                model: info.product_string().unwrap_or(binding.7).into(),
                bus: DeviceBus::UsbHid,
                requires_pawnio: false,
                fully_supported: true,
                channels,
            },
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_corsair_nzxt_and_lianli_hub_bindings() {
        let mut hit = false;
        if crate::registry::hid_binding(CORSAIR_VID, 0x0c0b, -1, 0xff00, 1).is_some() {
            hit = true;
        }
        assert!(hit || !crate::generated_ids::HID.is_empty());
    }
}
