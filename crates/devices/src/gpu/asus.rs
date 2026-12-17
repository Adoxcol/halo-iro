//! ASUS Aura GPU (`0x29`/`0x2A`) and ENE SMBus GPU (`0x67`) controller family.

use super::{
    catalog, gpu_descriptor, i2c_err, read_reg, write_reg, Cadence, GpuDriver, GpuProtocol,
};
use halo_bus_nvapi::{DetectedNvidiaGpu, GpuI2cTransport};
use halo_core_types::{Color, DeviceError};

#[derive(Debug, Clone, Copy)]
pub(super) enum AsusController {
    Aura { addr: u8, static_set: bool },
    Ene { base: u16, count: u8 },
}

pub(super) fn ene_layout(name: &str) -> Option<(u16, u16)> {
    match name {
        "LED-0116" | "AUMA0-E8K4-0101" => Some((0x8000, 0x1c02)),
        "AUMA0-E6K5-0104" | "AUMA0-E6K5-0105" | "AUMA0-E6K5-0106" => Some((0x8100, 0x1c02)),
        "AUMA0-E6K5-0107" | "AUMA0-E6K5-1107" | "AUMA0-E6K5-1110" | "AUMA0-E6K5-1111"
        | "AUMA0-E6K5-0008" | "AUMA0-E6K5-1113" | "AUMA0-E6K5-1114" => Some((0x8100, 0x1c03)),
        _ => None,
    }
}

impl AsusController {
    pub(super) fn probe_ene<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
    ) -> Result<Self, DeviceError> {
        for n in 0..16 {
            if read_reg(bus, index, 0x67, 0xa0 + n)? != n {
                return Err(DeviceError::Io("Invalid ENE signature".into()));
            }
        }
        let mut get = |reg: u16| {
            bus.i2c_write(index, 0x67, &[0], &reg.to_be_bytes())
                .map_err(i2c_err)?;
            read_reg(bus, index, 0x67, 0x81)
        };
        let mut version = [0; 15];
        for (i, b) in version.iter_mut().enumerate() {
            *b = get(0x1000 + i as u16)?;
        }
        let name = std::str::from_utf8(&version)
            .unwrap_or("")
            .trim_end_matches(char::from(0));
        let (base, reg) =
            ene_layout(name).ok_or_else(|| DeviceError::Io("Unknown ENE GPU layout".into()))?;
        let count = get(reg)?;
        if count == 0 || count > if base == 0x8000 { 5 } else { 32 } {
            return Err(DeviceError::Io("Invalid ENE GPU count".into()));
        }
        Ok(Self::Ene { base, count })
    }

    pub(super) fn probe_aura<T: GpuI2cTransport>(
        mut bus: T,
        gpu: &DetectedNvidiaGpu,
        experimental: bool,
    ) -> Result<GpuDriver<T>, DeviceError> {
        const MAGIC_HI: u8 = 0x20;
        const MAGIC_LO: u8 = 0x21;
        const AURA_MAGIC: u16 = 0x1589;

        let mut last_err = None;
        for addr in [0x29u8, 0x2au8] {
            if !experimental && catalog(gpu, addr) != Some("aura") {
                continue;
            }
            match (
                read_reg(&mut bus, gpu.index, addr, MAGIC_HI),
                read_reg(&mut bus, gpu.index, addr, MAGIC_LO),
            ) {
                (Ok(hi), Ok(lo)) if ((hi as u16) << 8) | (lo as u16) == AURA_MAGIC => {
                    return Ok(GpuDriver {
                        cadence: Cadence::default(),
                        bus,
                        index: gpu.index,
                        positions: vec![],
                        protocol: GpuProtocol::Asus(Self::Aura {
                            addr,
                            static_set: false,
                        }),
                        descriptor: gpu_descriptor(
                            format!("asus-aura-gpu-{}", gpu.index),
                            "ASUS",
                            "ROG / Aura GPU",
                            "GPU Shroud",
                        ),
                    });
                }
                (Ok(hi), Ok(lo)) => {
                    last_err = Some(format!(
                        "0x{addr:02X} expected magic 0x1589, read 0x{hi:02X}{lo:02X}"
                    ));
                }
                (Err(e), _) | (_, Err(e)) => {
                    last_err = Some(format!("0x{addr:02X}: {e}"));
                }
            }
        }

        Err(DeviceError::Io(last_err.unwrap_or_else(|| {
            "ASUS Aura GPU probe failed".to_string()
        })))
    }

    pub(super) fn apply_color<T: GpuI2cTransport>(
        &mut self,
        bus: &mut T,
        index: usize,
        color: Color,
        init: bool,
    ) -> Result<(), DeviceError> {
        match self {
            Self::Aura { addr, static_set } => {
                if !*static_set {
                    write_reg(bus, index, *addr, 0x07, 0x01)?;
                    *static_set = true;
                }
                write_reg(bus, index, *addr, 0x04, color.r)?;
                write_reg(bus, index, *addr, 0x05, color.g)?;
                write_reg(bus, index, *addr, 0x06, color.b)
            }
            Self::Ene { base, count } => {
                let mut send =
                    |a, r: &[u8], p: &[u8]| bus.i2c_write(index, a, r, p).map_err(i2c_err);
                if init {
                    for reg in [0x8020u16, 0x80a0] {
                        send(0x67, &[0], &reg.to_be_bytes())?;
                        send(0x67, &[1], &[1])?;
                    }
                }
                for offset in (0..*count).step_by(10) {
                    let bytes = (*count - offset).min(10) * 3;
                    let mut frame = vec![bytes];
                    frame.extend(
                        [color.r, color.b, color.g]
                            .into_iter()
                            .cycle()
                            .take(bytes as usize),
                    );
                    send(0x67, &[0], &(*base + 3 * u16::from(offset)).to_be_bytes())?;
                    send(0x67, &[3], &frame)?;
                }
                Ok(())
            }
        }
    }
}
