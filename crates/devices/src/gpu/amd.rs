//! AMD ADLX/ADL I2C GPU lighting drivers (Sapphire Nitro+ / PowerColor Red Devil).

#[cfg(windows)]
use super::{i2c_err, GpuPartner, AMD_VENDOR_ID};
#[cfg(windows)]
use halo_bus_nvapi::GpuI2cTransport;
#[cfg(windows)]
use halo_core_types::{
    ChannelInfo, Color, DeviceBus, DeviceDescriptor, DeviceError, DeviceSyncMode, RgbDevice,
};
#[cfg(windows)]
use std::time::Duration;

#[cfg(windows)]
pub(super) fn detect_amd_gpus(
    session: &halo_bus_nvapi::AmdSession,
    log: &mut Vec<String>,
    out: &mut Vec<Box<dyn RgbDevice>>,
) {
    for gpu in &session.gpus {
        let ven = (gpu.pci_device_id & 0xffff) as u16;
        let dev = (gpu.pci_device_id >> 16) as u16;
        let sbv = (gpu.pci_subsystem_id & 0xffff) as u16;
        let sbd = (gpu.pci_subsystem_id >> 16) as u16;
        if ven != AMD_VENDOR_ID {
            continue;
        }
        let tag = format!(
            "AMD GPU {} PCI {ven:04X}:{dev:04X} subsystem {sbv:04X}:{sbd:04X}",
            gpu.index
        );
        let mut bus = session.clone();
        match GpuPartner::from_subsystem_vendor(sbv) {
            GpuPartner::Sapphire => {
                if bus
                    .i2c_read(gpu.index, 0x28, &[0x10], &mut [0u8; 1])
                    .is_ok()
                {
                    let model = crate::registry::gpu_model_name(AMD_VENDOR_ID, dev, sbv, sbd, 0x28)
                        .unwrap_or("Sapphire Nitro+ GPU");
                    log.push(format!("{tag} qualified: Sapphire {model}"));
                    out.push(Box::new(AmdI2cGpuDriver {
                        bus,
                        gpu_index: gpu.index,
                        protocol: AmdGpuProtocol::SapphireV3(0x28),
                        descriptor: amd_descriptor(
                            format!("sapphire-gpu-{}", gpu.index),
                            "Sapphire",
                            model,
                            1,
                        ),
                        last: None,
                    }));
                } else if bus
                    .i2c_read(gpu.index, 0x55, &[0x00], &mut [0u8; 1])
                    .is_ok()
                {
                    let model = crate::registry::gpu_model_name(AMD_VENDOR_ID, dev, sbv, sbd, 0x55)
                        .unwrap_or("Sapphire Nitro+ Legacy GPU");
                    log.push(format!("{tag} qualified: Sapphire {model}"));
                    out.push(Box::new(AmdI2cGpuDriver {
                        bus,
                        gpu_index: gpu.index,
                        protocol: AmdGpuProtocol::SapphireV1(0x55),
                        descriptor: amd_descriptor(
                            format!("sapphire-v1-gpu-{}", gpu.index),
                            "Sapphire",
                            model,
                            1,
                        ),
                        last: None,
                    }));
                }
            }
            GpuPartner::PowerColor => {
                let mut magic = [0u8; 3];
                if bus.i2c_read(gpu.index, 0x22, &[0x82], &mut magic).is_ok()
                    && (magic == [0x01, 0x32, 0x00] || magic == [0x01, 0x05, 0x00])
                {
                    let model = crate::registry::gpu_model_name(AMD_VENDOR_ID, dev, sbv, sbd, 0x22)
                        .unwrap_or("PowerColor Red Devil GPU");
                    log.push(format!("{tag} qualified: PowerColor {model}"));
                    out.push(Box::new(AmdI2cGpuDriver {
                        bus,
                        gpu_index: gpu.index,
                        protocol: AmdGpuProtocol::PowerColorV2(0x22),
                        descriptor: amd_descriptor(
                            format!("powercolor-v2-gpu-{}", gpu.index),
                            "PowerColor",
                            model,
                            24,
                        ),
                        last: None,
                    }));
                } else if bus.i2c_read(gpu.index, 0x22, &[0x90], &mut magic).is_ok()
                    && magic == [0x01, 0x05, 0x00]
                {
                    let model = crate::registry::gpu_model_name(AMD_VENDOR_ID, dev, sbv, sbd, 0x22)
                        .unwrap_or("PowerColor Red Devil GPU");
                    log.push(format!("{tag} qualified: PowerColor {model}"));
                    out.push(Box::new(AmdI2cGpuDriver {
                        bus,
                        gpu_index: gpu.index,
                        protocol: AmdGpuProtocol::PowerColorV1(0x22),
                        descriptor: amd_descriptor(
                            format!("powercolor-v1-gpu-{}", gpu.index),
                            "PowerColor",
                            model,
                            12,
                        ),
                        last: None,
                    }));
                }
            }
            partner => {
                log.push(format!(
                    "{tag} - {} (no supported AMD ADL controller)",
                    partner.name()
                ));
            }
        }
    }
}

#[cfg(windows)]
fn amd_descriptor(id: String, vendor: &str, model: &str, leds: usize) -> DeviceDescriptor {
    DeviceDescriptor {
        is_webhid_peripheral: false,
        default_sync_mode: DeviceSyncMode::FullDynamic,
        id,
        vendor: vendor.into(),
        model: model.into(),
        bus: DeviceBus::AmdAdlxI2c,
        requires_pawnio: false,
        fully_supported: true,
        channels: vec![ChannelInfo {
            default_sync_mode: DeviceSyncMode::FullDynamic,
            index: 0,
            hardware_label: "GPU Shroud".into(),
            default_led_count: leds,
            max_led_count: leds,
            resizable: false,
            requires_user_mapping: false,
        }],
    }
}

#[cfg(windows)]
#[derive(Clone, Copy)]
enum AmdGpuProtocol {
    SapphireV1(u8),
    SapphireV3(u8),
    PowerColorV1(u8),
    PowerColorV2(u8),
}

#[cfg(windows)]
struct AmdI2cGpuDriver {
    bus: halo_bus_nvapi::AmdSession,
    gpu_index: usize,
    protocol: AmdGpuProtocol,
    descriptor: DeviceDescriptor,
    last: Option<Vec<Color>>,
}

#[cfg(windows)]
impl RgbDevice for AmdI2cGpuDriver {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }

    fn write_channel(&mut self, channel_index: usize, leds: &[Color]) -> Result<(), DeviceError> {
        if channel_index != 0 {
            return Err(DeviceError::InvalidChannel(channel_index));
        }
        if self.last.as_deref() == Some(leds) {
            return Ok(());
        }
        let first = leds.first().copied().unwrap_or(Color::BLACK);
        match self.protocol {
            AmdGpuProtocol::SapphireV1(addr) => {
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x00], &[0x04])
                    .map_err(i2c_err)?;
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x01], &[0x00])
                    .map_err(i2c_err)?;
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x03], &[first.r])
                    .map_err(i2c_err)?;
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x04], &[first.g])
                    .map_err(i2c_err)?;
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x05], &[first.b])
                    .map_err(i2c_err)?;
            }
            AmdGpuProtocol::SapphireV3(addr) => {
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x0f], &[0x00])
                    .map_err(i2c_err)?;
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x10], &[0x06])
                    .map_err(i2c_err)?;
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x3e], &[0xff])
                    .map_err(i2c_err)?;
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x1a], &[first.r])
                    .map_err(i2c_err)?;
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x1b], &[first.g])
                    .map_err(i2c_err)?;
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x1c], &[first.b])
                    .map_err(i2c_err)?;
            }
            AmdGpuProtocol::PowerColorV1(addr) => {
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x01], &[0x01, 0xff, 0x32])
                    .map_err(i2c_err)?;
                std::thread::sleep(Duration::from_millis(50));
                for (i, c) in leds.iter().take(12).enumerate() {
                    self.bus
                        .i2c_write(self.gpu_index, addr, &[0x02 + i as u8], &[c.r, c.g, c.b])
                        .map_err(i2c_err)?;
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            AmdGpuProtocol::PowerColorV2(addr) => {
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x04], &[0, 0, 0])
                    .map_err(i2c_err)?;
                std::thread::sleep(Duration::from_millis(50));
                self.bus
                    .i2c_write(self.gpu_index, addr, &[0x01], &[0x01, 0xff, 0x32])
                    .map_err(i2c_err)?;
                std::thread::sleep(Duration::from_millis(50));
                for (i, c) in leds.iter().take(24).enumerate() {
                    self.bus
                        .i2c_write(self.gpu_index, addr, &[0x10 + i as u8], &[c.r, c.g, c.b])
                        .map_err(i2c_err)?;
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
        self.last = Some(leds.to_vec());
        Ok(())
    }
}
