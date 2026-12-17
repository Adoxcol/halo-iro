//! Palit / Gainward / PNY / Colorful / Galax / Manli NVIDIA I2C GPU controller family.

use super::{
    catalog, gpu_descriptor, i2c_err, query_i2c, read_reg, write_reg, Cadence, GpuDriver,
    GpuPartner, GpuProtocol,
};
use halo_bus_nvapi::{DetectedNvidiaGpu, GpuI2cTransport};
use halo_core_types::{Color, DeviceError};

#[derive(Debug, Clone, Copy)]
pub(super) enum PalitPnyController {
    PalitV1 { addr: u8 },
    PalitV2 { addr: u8 },
    Pny(Option<bool>),
    ColorfulTuring,
    Igame(bool),
    GalaxV1(u8),
    GalaxV2(u8),
    Manli(u8),
}

pub(super) fn colorful_turing_packet(c: Color) -> [u8; 8] {
    let mut bytes = [8, 0, 0x20, 0x10, c.r, c.g, c.b, 0];
    bytes[7] = bytes.iter().fold(255u8, |sum, &v| sum.wrapping_sub(v));
    bytes
}

pub(super) fn igame_packet(c: Color, extended: bool) -> Vec<u8> {
    let mut p = if extended {
        let mut p = vec![0xaa, 0xef, 1, 4, 0x88, 0x26];
        for _ in 0..38 {
            p.extend([c.r, c.g, c.b]);
        }
        p
    } else {
        vec![0xaa, 0xef, 0x12, 3, 1, 255, c.r, c.g, c.b]
    };
    p.extend(p.iter().map(|b| u16::from(*b)).sum::<u16>().to_le_bytes());
    p
}

impl PalitPnyController {
    pub(super) fn probe_palit<T: GpuI2cTransport>(
        mut bus: T,
        gpu: &DetectedNvidiaGpu,
        partner: GpuPartner,
    ) -> Result<GpuDriver<T>, DeviceError> {
        let mut sig = [0u8; 5];
        let v1_ok = catalog(gpu, 0x08) == Some("palit1")
            && sig
                .iter_mut()
                .enumerate()
                .try_for_each(|(i, b)| {
                    *b = read_reg(&mut bus, gpu.index, 0x08, 0x07 + i as u8)?;
                    Ok::<_, DeviceError>(())
                })
                .is_ok()
            && &sig == b"PALIT";

        if v1_ok {
            return Ok(GpuDriver {
                cadence: Cadence::default(),
                bus,
                index: gpu.index,
                positions: vec![],
                protocol: GpuProtocol::PalitPny(Self::PalitV1 { addr: 0x08 }),
                descriptor: gpu_descriptor(
                    format!("palit-v1-gpu-{}", gpu.index),
                    partner.name(),
                    "GPU Lighting",
                    "GPU Shroud",
                ),
            });
        }

        if catalog(gpu, 0x49) != Some("palit2") {
            return Err(DeviceError::Io(
                "No matching Palit layout or signature".into(),
            ));
        }
        let r0 = read_reg(&mut bus, gpu.index, 0x49, 0x00);
        let r_mode = read_reg(&mut bus, gpu.index, 0x49, 0xe0);
        let r_ctrl = read_reg(&mut bus, gpu.index, 0x49, 0x60);
        if let (Ok(0x00), Ok(mode), Ok(ctrl)) = (r0, r_mode, r_ctrl) {
            if mode < 0x05 && ctrl != 0xff && (mode != 0 || ctrl != 0) {
                return Ok(GpuDriver {
                    cadence: Cadence::default(),
                    bus,
                    index: gpu.index,
                    positions: vec![],
                    protocol: GpuProtocol::PalitPny(Self::PalitV2 { addr: 0x49 }),
                    descriptor: gpu_descriptor(
                        format!("palit-v2-gpu-{}", gpu.index),
                        partner.name(),
                        "GPU Lighting",
                        "GPU Shroud",
                    ),
                });
            }
            return Err(DeviceError::Io(format!(
                "0x49 refused mode=0x{mode:02X}, ctrl=0x{ctrl:02X}"
            )));
        }

        Err(DeviceError::Io(format!(
            "{} GPU read-only probe (0x08 / 0x49) did not match a verified revision",
            partner.name()
        )))
    }

    pub(super) fn probe_colorful_turing<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
        addr: u8,
    ) -> Result<Option<Self>, DeviceError> {
        let mut reply = [0; 27];
        bus.i2c_read(index, addr, &[], &mut reply)
            .map_err(i2c_err)?;
        Ok((reply != [255; 27]).then_some(Self::ColorfulTuring))
    }

    pub(super) fn probe_colorful_igame<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
        addr: u8,
        subdev: u16,
    ) -> Result<Option<Self>, DeviceError> {
        let mut buf = [0; 64];
        query_i2c(bus, index, addr, &[0xaa, 0xef, 0x81, 2, 0x1c, 2], &mut buf)?;
        if !buf.starts_with(&[0xaa, 0xef, 0x81]) {
            return Ok(None);
        }
        Ok(Some(Self::Igame(matches!(subdev, 0x1200 | 0x1301))))
    }

    pub(super) fn probe_galax<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
        addr: u8,
    ) -> Result<Option<Self>, DeviceError> {
        match addr {
            0x32 => {
                let b0 = read_reg(bus, index, addr, 0x00)?;
                let b1 = read_reg(bus, index, addr, 0x01)?;
                Ok(matches!((b0, b1), (0x26 | 0x27, 0x10 | 0x20)).then_some(Self::GalaxV1(addr)))
            }
            0x23 => Ok(matches!(read_reg(bus, index, addr, 0x00)?, 0x27 | 0x30)
                .then_some(Self::GalaxV1(addr))),
            0x51 => Ok((read_reg(bus, index, addr, 0x00)? == 0x80).then_some(Self::GalaxV2(addr))),
            0x50 => {
                let b0 = read_reg(bus, index, addr, 0x00)?;
                let b1 = read_reg(bus, index, addr, 0x01)?;
                Ok(((b0, b1) == (0x01, 0x08)).then_some(Self::GalaxV2(addr)))
            }
            _ => Ok(None),
        }
    }

    pub(super) fn probe_manli<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
        addr: u8,
    ) -> Result<Option<Self>, DeviceError> {
        let mut reply = [0u8; 32];
        query_i2c(
            bus,
            index,
            addr,
            &[0xa0, 0xf1, 0, 0, 0, 0, 0, 0],
            &mut reply,
        )?;
        Ok((reply != [0; 32] && reply != [0xff; 32]).then_some(Self::Manli(addr)))
    }

    pub(super) fn apply_color<T: GpuI2cTransport>(
        self,
        bus: &mut T,
        index: usize,
        color: Color,
        init: bool,
    ) -> Result<(), DeviceError> {
        let Color { r, g, b } = color;
        let mut send = |a, reg: &[u8], p: &[u8]| bus.i2c_write(index, a, reg, p).map_err(i2c_err);
        match self {
            Self::PalitV1 { addr } => {
                write_reg(bus, index, addr, 0x03, r)?;
                write_reg(bus, index, addr, 0x04, g)?;
                write_reg(bus, index, addr, 0x05, b)?;
                write_reg(bus, index, addr, 0x06, 0xff)
            }
            Self::PalitV2 { addr } => {
                write_reg(bus, index, addr, 0xe0, 0x00)?;
                write_reg(bus, index, addr, 0x60, 0x01)?;
                write_reg(bus, index, addr, 0x6c, r)?;
                write_reg(bus, index, addr, 0x6d, g)?;
                write_reg(bus, index, addr, 0x6e, b)?;
                write_reg(bus, index, addr, 0x6f, 0xff)
            }
            Self::Pny(epic) => {
                let mut zone = |reg: u8, count: u8| {
                    for led in 0..count {
                        send(
                            0x60,
                            &[reg],
                            &[if epic.is_some() { 9 } else { 6 }, 255, led, 0, r, g, b],
                        )?;
                    }
                    Ok::<_, DeviceError>(())
                };
                if let Some(large) = epic {
                    zone(4, 24)?;
                    zone(2, if large { 19 } else { 17 })?;
                    if large {
                        zone(15, 1)?;
                    }
                } else {
                    zone(2, 3)?;
                }
                Ok(())
            }
            Self::ColorfulTuring => send(0x50, &[], &colorful_turing_packet(color)),
            Self::Igame(extended) => send(0x61, &[], &igame_packet(color, extended)),
            Self::GalaxV1(addr) => {
                if init {
                    send(addr, &[0x05], &[0x00])?;
                    send(addr, &[0x06], &[0x01])?;
                }
                send(addr, &[0x02], &[r])?;
                send(addr, &[0x03], &[g])?;
                send(addr, &[0x04], &[b])
            }
            Self::GalaxV2(addr) => {
                if init {
                    send(addr, &[0x27], &[0x00])?;
                    send(addr, &[0x30], &[0x01])?;
                    send(addr, &[0x2d], &[0x03])?;
                }
                send(addr, &[0x02], &[r])?;
                send(addr, &[0x03], &[g])?;
                send(addr, &[0x04], &[b])
            }
            Self::Manli(addr) => {
                let mut pkt = [0u8; 31];
                pkt[0] = 0xa0;
                pkt[1] = 0x01;
                pkt[7] = 0x00; // static
                pkt[8] = r;
                pkt[9] = g;
                pkt[10] = b;
                pkt[12] = 0xff;
                send(addr, &[], &pkt)
            }
        }
    }
}
