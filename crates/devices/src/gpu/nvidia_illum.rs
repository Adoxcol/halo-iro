//! NVIDIA Founders Edition direct ClientIllum lighting driver.

#[cfg(windows)]
use super::{i2c_err, pci_device, pci_subsystem_device, pci_subsystem_vendor, NVIDIA_VENDOR_ID};
#[cfg(windows)]
use halo_bus_nvapi::DetectedNvidiaGpu;
#[cfg(windows)]
use halo_core_types::{
    ChannelInfo, Color, DeviceBus, DeviceDescriptor, DeviceError, DeviceSyncMode, RgbDevice,
};

#[cfg(windows)]
pub(super) fn probe(
    mut session: halo_bus_nvapi::Session,
    gpu: &DetectedNvidiaGpu,
) -> Option<Box<dyn RgbDevice>> {
    use halo_bus_nvapi::GpuIllumTransport;
    if pci_subsystem_vendor(gpu) != NVIDIA_VENDOR_ID {
        return None;
    }
    let zones = session.probe_illum_zones(gpu.index).ok()?;
    if zones.is_empty() {
        return None;
    }
    let model = crate::registry::gpu_model_name(
        NVIDIA_VENDOR_ID,
        pci_device(gpu),
        pci_subsystem_vendor(gpu),
        pci_subsystem_device(gpu),
        0,
    )
    .unwrap_or("NVIDIA Founders Edition GPU");
    let zone_count = zones.len().min(8);
    let treats_rgbw_as_rgb = pci_device(gpu) >= 0x2400 && pci_device(gpu) < 0x2600;
    let channels = (0..zone_count)
        .map(|idx| ChannelInfo {
            default_sync_mode: DeviceSyncMode::FullDynamic,
            index: idx,
            hardware_label: format!("GPU Zone {}", idx + 1),
            default_led_count: 1,
            max_led_count: 1,
            resizable: false,
            requires_user_mapping: false,
        })
        .collect();
    Some(Box::new(NvidiaIllumDriver {
        session,
        gpu_index: gpu.index,
        treats_rgbw_as_rgb,
        descriptor: DeviceDescriptor {
            is_webhid_peripheral: false,
            default_sync_mode: DeviceSyncMode::FullDynamic,
            id: format!("nvidia-fe-{}", gpu.index),
            vendor: "NVIDIA".into(),
            model: model.into(),
            bus: DeviceBus::NvapiI2c,
            requires_pawnio: false,
            fully_supported: true,
            channels,
        },
        last_written: vec![None; zone_count],
    }))
}

#[cfg(windows)]
struct NvidiaIllumDriver {
    session: halo_bus_nvapi::Session,
    gpu_index: usize,
    treats_rgbw_as_rgb: bool,
    descriptor: DeviceDescriptor,
    last_written: Vec<Option<Color>>,
}

#[cfg(windows)]
impl RgbDevice for NvidiaIllumDriver {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }

    fn write_channel(&mut self, channel_index: usize, leds: &[Color]) -> Result<(), DeviceError> {
        use halo_bus_nvapi::GpuIllumTransport;
        let Some(&color) = leds.first() else {
            return Ok(());
        };
        if channel_index >= self.last_written.len() {
            return Err(DeviceError::InvalidChannel(channel_index));
        }
        if self.last_written[channel_index] == Some(color) {
            return Ok(());
        }
        self.session
            .set_illum_zone_rgb(
                self.gpu_index,
                channel_index,
                color.r,
                color.g,
                color.b,
                100,
                self.treats_rgbw_as_rgb,
            )
            .map_err(i2c_err)?;
        self.last_written[channel_index] = Some(color);
        Ok(())
    }
}
