//! EVGA Pascal (`0x49`), GP102 (`0x4A`/`0x2A`/`0x4F`), Turing (`0x49`), and Ampere V3 (`0x2D`) controllers.

use super::{gpu_descriptor, i2c_err, read_reg, write_reg, Cadence, GpuDriver, GpuProtocol};
use halo_bus_nvapi::{DetectedNvidiaGpu, GpuI2cTransport};
use halo_core_types::{Color, DeviceError};

const GP_ZONES: [(u8, u8, u8); 3] = [(0x4a, 9, 3), (0x2a, 0x30, 0xe9), (0x4f, 0x30, 3)];

#[derive(Debug, Clone)]
pub(super) enum EvgaController {
    Pascal,
    Turing,
    Gp102(u8),
    V3 {
        addr: u8,
        active_zones: Vec<u8>,
        initialized: bool,
    },
}

impl EvgaController {
    pub(super) fn probe_pascal<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
        addr: u8,
    ) -> Result<Option<Self>, DeviceError> {
        if !matches!(read_reg(bus, index, addr, 12)?, 0 | 1 | 2 | 5) {
            return Ok(None);
        }
        Ok(Some(Self::Pascal))
    }

    pub(super) fn probe_turing<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
        addr: u8,
    ) -> Result<Option<Self>, DeviceError> {
        if !matches!(read_reg(bus, index, addr, 0x60)?, 0 | 1 | 15 | 34) {
            return Ok(None);
        }
        Ok(Some(Self::Turing))
    }

    pub(super) fn probe_gp102<T: GpuI2cTransport>(
        bus: &mut T,
        index: usize,
    ) -> Result<Option<Self>, DeviceError> {
        let mut mask = 0;
        for (i, (a, _, _)) in GP_ZONES.iter().enumerate() {
            if matches!(read_reg(bus, index, *a, 4), Ok(0x1f | 0x91)) {
                mask |= 1 << i;
            }
        }
        Ok((mask != 0).then_some(Self::Gp102(mask)))
    }

    pub(super) fn probe_v3<T: GpuI2cTransport>(
        mut bus: T,
        gpu: &DetectedNvidiaGpu,
    ) -> Result<GpuDriver<T>, DeviceError> {
        const ADDR: u8 = 0x2d;
        const REG_FW: u8 = 0xb1;
        const REG_MODE: u8 = 0xc0;

        let mut fw = [0u8; 6];
        bus.i2c_read(gpu.index, ADDR, &[REG_FW], &mut fw)
            .map_err(i2c_err)?;
        if (fw[4] == 0 && fw[5] == 0) || fw[4] == 0xff || fw[5] == 0xff {
            return Err(DeviceError::Io(format!(
                "EVGA 0x{ADDR:02X} invalid firmware signature {:02X} {:02X}",
                fw[4], fw[5]
            )));
        }

        let mut modes = [0u8; 10];
        bus.i2c_read(gpu.index, ADDR, &[REG_MODE], &mut modes)
            .map_err(i2c_err)?;
        let mut active_zones = Vec::new();
        for zone in 0..4usize {
            let mode = modes[zone + 1];
            let count = modes[zone + 5];
            if mode > 0x08 || count > 60 {
                return Err(DeviceError::Io(format!(
                    "EVGA 0x{ADDR:02X} invalid zone {zone} state (mode={mode:#04x}, count={count})"
                )));
            }
            if count > 0 {
                active_zones.push(zone as u8);
            }
        }
        if active_zones.is_empty() {
            active_zones.push(0);
        }

        Ok(GpuDriver {
            cadence: Cadence::default(),
            bus,
            index: gpu.index,
            positions: vec![],
            protocol: GpuProtocol::Evga(Self::V3 {
                addr: ADDR,
                active_zones,
                initialized: false,
            }),
            descriptor: gpu_descriptor(
                format!("evga-gpu-{}", gpu.index),
                "EVGA",
                "iCX3 GPU",
                "Shroud & Logo",
            ),
        })
    }

    pub(super) fn apply_color<T: GpuI2cTransport>(
        &mut self,
        bus: &mut T,
        index: usize,
        color: Color,
        init: bool,
    ) -> Result<(), DeviceError> {
        let Color { r, g, b } = color;
        let mut send = |a, reg: &[u8], p: &[u8]| bus.i2c_write(index, a, reg, p).map_err(i2c_err);
        match self {
            Self::Pascal => {
                if init {
                    send(0x49, &[12], &[1])?;
                }
                for (reg, x) in (9..=11).zip([r, g, b]) {
                    send(0x49, &[reg], &[x])?;
                }
                Ok(())
            }
            Self::Turing => {
                let mut reg = |a, v| send(0x49, &[a], &[v]);
                let frame = (|| {
                    for key in [0xe5, 0xe9, 0xf5, 0xf9] {
                        reg(0x0e, key)?;
                    }
                    if init {
                        reg(0x60, 1)?;
                    }
                    for (a, v) in (0x6c..=0x6f).zip([r, g, b, 100]) {
                        reg(a, v)?;
                    }
                    reg(8, 1)
                })();
                frame.and(reg(14, 0xf0)).and(reg(14, 0xe0))
            }
            Self::Gp102(mask) => {
                for (i, (a, base, ack)) in GP_ZONES.into_iter().enumerate() {
                    if *mask & (1 << i) == 0 {
                        continue;
                    }
                    if init {
                        write_reg(bus, index, a, 12, 1)?;
                    }
                    let frame = (|| {
                        for key in [0xe5, 0xe9] {
                            write_reg(bus, index, a, 14, key)?;
                        }
                        if read_reg(bus, index, a, 14)? != ack {
                            return Err(DeviceError::TransientIo("GP102 zone busy".into()));
                        }
                        for (reg, x) in (base..).zip([r, g, b]) {
                            write_reg(bus, index, a, reg, x)?;
                        }
                        Ok(())
                    })();
                    frame.and(write_reg(bus, index, a, 14, 0xe0))?;
                }
                Ok(())
            }
            Self::V3 {
                addr,
                active_zones,
                initialized,
            } => {
                if !*initialized {
                    send(*addr, &[0xb2], &[0x04, 0xc6, 0xeb, 0xea, 0x15])?;
                    let mut mode_pkt = [0x09u8, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0];
                    for &z in active_zones.iter() {
                        mode_pkt[1 + z as usize] = 0x01; // EVGA_GPU_V3_MODE_STATIC
                    }
                    send(*addr, &[0xc0], &mode_pkt)?;
                    *initialized = true;
                }
                for &z in active_zones.iter() {
                    send(*addr, &[0xc1 + z], &[0x04, 0xff, r, g, b])?;
                }
                Ok(())
            }
        }
    }
}
