//! Zotac Turing (`0x49`), V2 (`0x49`), and Blackwell (`0x4B`) Spectra controllers.

use super::{gpu_descriptor, i2c_err, query_i2c, read_reg, Cadence, GpuDriver, GpuProtocol};
use halo_bus_nvapi::{DetectedNvidiaGpu, GpuI2cTransport};
use halo_core_types::{Color, DeviceError};

#[derive(Debug, Clone, Copy)]
pub(super) enum ZotacController {
    Turing,
    V2 { addr: u8 },
    Blackwell,
}

impl ZotacController {
    pub(super) fn probe_turing<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
        addr: u8,
    ) -> Result<Option<Self>, DeviceError> {
        let mut reply = [0; 32];
        query_i2c(
            bus,
            index,
            addr,
            &[0xa0, 0xf1, 1, 0, 0, 0, 0, 0],
            &mut reply,
        )?;
        Ok((reply[0] != 255).then_some(Self::Turing))
    }

    pub(super) fn probe_blackwell<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
        addr: u8,
    ) -> Result<Option<Self>, DeviceError> {
        Ok((read_reg(bus, index, addr, 0x10)? != 255).then_some(Self::Blackwell))
    }

    pub(super) fn probe_v2<T: GpuI2cTransport>(
        mut bus: T,
        gpu: &DetectedNvidiaGpu,
    ) -> Result<GpuDriver<T>, DeviceError> {
        const ADDR: u8 = 0x49;
        let mut buf = [0u8; 20];
        bus.i2c_read(gpu.index, ADDR, &[], &mut buf)
            .map_err(i2c_err)?;
        let all_zero = buf.iter().all(|&b| b == 0x00);
        let all_ff = buf.iter().all(|&b| b == 0xff);
        // Zotac V2 ParseCommand layout: [on, reset, _, _, idle_active, zone, mode, ...]
        if all_zero
            || all_ff
            || buf[0] > 1
            || buf[1] > 1
            || buf[4] > 1
            || buf[5] >= 8
            || buf[6] > 0x18
        {
            return Err(DeviceError::Io(format!(
                "Zotac 0x{ADDR:02X} readback did not match V2 layout ({:02X} {:02X} {:02X} {:02X})",
                buf[0], buf[1], buf[5], buf[6]
            )));
        }

        Ok(GpuDriver {
            cadence: Cadence::default(),
            bus,
            index: gpu.index,
            positions: vec![],
            protocol: GpuProtocol::Zotac(Self::V2 { addr: ADDR }),
            descriptor: gpu_descriptor(
                format!("zotac-v2-gpu-{}", gpu.index),
                "Zotac",
                "Spectra GPU",
                "GPU Shroud",
            ),
        })
    }

    pub(super) fn apply_color<T: GpuI2cTransport>(
        self,
        bus: &mut T,
        index: usize,
        color: Color,
    ) -> Result<(), DeviceError> {
        let Color { r, g, b } = color;
        match self {
            Self::Turing => {
                bus.i2c_write(index, 0x49, &[], &[0xa0, 0, 0, r, g, b, 0, 0])
                    .map_err(i2c_err)?;
                bus.i2c_read(index, 0x49, &[], &mut [0; 32])
                    .map_err(i2c_err)
            }
            Self::V2 { addr } => {
                let pkt = [
                    0xa0, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, r, g, b, 0x00, 0xff, 0x00,
                    0x00, 0x01, 0x00, r, g, b, 0x00,
                ];
                bus.i2c_write(index, addr, &[], &pkt).map_err(i2c_err)
            }
            Self::Blackwell => {
                for (off, v) in [0, 0, 1, r, g, b, 0, 0, 0, 100, 50, 0, 0, 0, 0, 0]
                    .into_iter()
                    .enumerate()
                {
                    bus.i2c_write(index, 0x4b, &[0x20 + off as u8], &[v])
                        .map_err(i2c_err)?;
                }
                bus.i2c_write(index, 0x4b, &[0x17], &[1]).map_err(i2c_err)
            }
        }
    }
}
