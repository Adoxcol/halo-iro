//! Gigabyte RGB Fusion Legacy, Fusion 2, and Blackwell GPU controller families.

use super::{i2c_err, query_i2c};
use halo_bus_nvapi::GpuI2cTransport;
use halo_core_types::{Color, DeviceError};

#[derive(Debug, Clone, Copy)]
pub(super) enum GigabyteController {
    FusionLegacy(u8),
    Fusion(u8),
    Blackwell {
        first: u8,
        end: u8,
        static_only: bool,
    },
}

impl GigabyteController {
    pub(super) fn probe_fusion_legacy<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
        addr: u8,
    ) -> Result<Option<Self>, DeviceError> {
        let mut response = [0; 4];
        for byte in [0xab]
            .into_iter()
            .chain(std::iter::repeat_n(0, if addr == 0x62 { 7 } else { 3 }))
        {
            bus.i2c_write(index, addr, &[], &[byte]).map_err(i2c_err)?;
        }
        for b in &mut response {
            bus.i2c_read(index, addr, &[], std::slice::from_mut(b))
                .map_err(i2c_err)?;
        }
        if !matches!(response, [0xab, 0x10..=0x12 | 0x14, _, _]) {
            return Ok(None);
        }
        Ok(Some(Self::FusionLegacy(addr)))
    }

    pub(super) fn probe_fusion<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
        addr: u8,
    ) -> Result<Option<Self>, DeviceError> {
        let mut buf = [0; 4];
        if query_i2c(bus, index, addr, &[0xab, 0, 0, 0, 0, 0, 0, 0], &mut buf).is_err()
            || buf[0] != 0xab
            || buf == [0xab; 4]
        {
            return Ok(None);
        }
        Ok(Some(Self::Fusion(addr)))
    }

    pub(super) fn probe_blackwell<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
        addr: u8,
        detector: &str,
    ) -> Result<Option<Self>, DeviceError> {
        let mut packet = [0; 64];
        packet[..2].copy_from_slice(&[0x10, 1]);
        let mut response = [0; 4];
        query_i2c(bus, index, addr, &packet, &mut response)?;
        if !matches!(response, [1, 1 | 2, 1, _]) {
            return Ok(None);
        }
        let (first, end) = if detector.contains("SingleZone") {
            (0, 1)
        } else if detector.contains("AorusWaterforce") {
            (1, 5)
        } else if detector.contains("Waterforce") {
            (0, 3)
        } else {
            (0, 6)
        };
        Ok(Some(Self::Blackwell {
            first,
            end,
            static_only: detector.contains("5090D"),
        }))
    }

    /// Read-only Blackwell fallback probe (never issues write-before-read).
    pub(super) fn probe_blackwell_readonly<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
    ) -> Result<Option<Self>, DeviceError> {
        let mut sample = || {
            let mut bytes = [0; 4];
            bus.i2c_read(index, 0x75, &[], &mut bytes)
                .map_err(i2c_err)?;
            Ok::<_, DeviceError>(bytes)
        };
        let first = sample()?;
        if matches!(first, [1, 1 | 2, 1, _]) && sample()? == first {
            return Ok(Some(Self::Blackwell {
                first: 0,
                end: 1,
                static_only: false,
            }));
        }
        Ok(None)
    }

    pub(super) fn apply_color<T: GpuI2cTransport>(
        self,
        bus: &mut T,
        index: usize,
        color: Color,
        init: bool,
    ) -> Result<(), DeviceError> {
        let Color { r, g, b } = color;
        let mut send = |a, p: &[u8]| bus.i2c_write(index, a, &[], p).map_err(i2c_err);
        match self {
            Self::FusionLegacy(addr) => {
                let mut command = |p: [u8; 4]| {
                    for byte in p
                        .into_iter()
                        .chain(std::iter::repeat_n(0, if addr == 0x62 { 4 } else { 0 }))
                    {
                        send(addr, &[byte])?;
                    }
                    Ok::<_, DeviceError>(())
                };
                if init {
                    command([0x88, 1, 5, 99])?;
                }
                command([0x40, r, g, b])
            }
            Self::Fusion(a) => {
                if init {
                    for zone in 1..=4 {
                        send(a, &[0x88, 1, 5, 99, 0, zone, 0, 0])?;
                    }
                }
                send(a, &[0xb0, 1, r, g, b, r, g, b])?;
                send(a, &[0xb1, 1, r, g, b, 0, 0, 0])?;
                send(a, &[0x40, r, g, b, 4, 0, 0, 0])
            }
            Self::Blackwell {
                first,
                end,
                static_only,
            } => {
                let mut p = [0; 64];
                p[..8].copy_from_slice(&[
                    if static_only { 0x12 } else { 0x16 },
                    1,
                    static_only as u8,
                    3,
                    10,
                    r,
                    g,
                    b,
                ]);
                for z in first..end {
                    p[9] = z;
                    send(0x75, &p)?;
                }
                Ok(())
            }
        }
    }
}
