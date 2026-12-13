//! PCI Subsystem Vendor dispatched NVAPI I2C GPU lighting drivers.
//!
//! Experimental boards use a matched controller layout or a validated vendor signature.
mod partner;

use halo_bus_nvapi::{DetectedNvidiaGpu, GpuI2cTransport, NvApiError};
use halo_core_types::{
    ChannelInfo, Color, DeviceBus, DeviceDescriptor, DeviceError, DeviceSyncMode, RgbDevice,
};

use std::time::{Duration, Instant};
const FRAME_INTERVAL: Duration = Duration::from_millis(60);
const MAX_ATTEMPTS: u8 = 5;
#[derive(Default)]
struct Cadence {
    next: Option<Instant>,
    sent: Option<Color>,
    failures: u8,
}

const NVIDIA_VENDOR_ID: u16 = 0x10de;

/// Known NVIDIA board-partner PCI Subsystem Vendor IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuPartner {
    Msi,
    Asus,
    Gigabyte,
    Colorful,
    Evga,
    Zotac,
    Palit,
    Gainward,
    Pny,
    Unknown(u16),
}

impl GpuPartner {
    pub fn from_subsystem_vendor(subsys_vendor: u16) -> Self {
        match subsys_vendor {
            0x1462 => Self::Msi,
            0x1043 => Self::Asus,
            0x1458 => Self::Gigabyte,
            0x7377 => Self::Colorful,
            0x3842 => Self::Evga,
            0x19da => Self::Zotac,
            0x1569 => Self::Palit,
            0x10b0 => Self::Gainward,
            0x196e => Self::Pny,
            other => Self::Unknown(other),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Msi => "MSI",
            Self::Asus => "ASUS",
            Self::Gigabyte => "Gigabyte / AORUS",
            Self::Colorful => "Colorful",
            Self::Evga => "EVGA",
            Self::Zotac => "Zotac",
            Self::Palit => "Palit",
            Self::Gainward => "Gainward",
            Self::Pny => "PNY",
            Self::Unknown(_) => "Unknown",
        }
    }
}

pub fn pci_vendor(gpu: &DetectedNvidiaGpu) -> u16 {
    (gpu.pci_device_id & 0xffff) as u16
}

pub fn pci_device(gpu: &DetectedNvidiaGpu) -> u16 {
    (gpu.pci_device_id >> 16) as u16
}

pub fn pci_subsystem_vendor(gpu: &DetectedNvidiaGpu) -> u16 {
    (gpu.pci_subsystem_id & 0xffff) as u16
}

pub fn pci_subsystem_device(gpu: &DetectedNvidiaGpu) -> u16 {
    (gpu.pci_subsystem_id >> 16) as u16
}

pub fn format_pci_id(gpu: &DetectedNvidiaGpu) -> String {
    format!(
        "GPU {} PCI {:04X}:{:04X} subsystem {:04X}:{:04X}",
        gpu.index,
        pci_vendor(gpu),
        pci_device(gpu),
        pci_subsystem_vendor(gpu),
        pci_subsystem_device(gpu),
    )
}

fn i2c_err(e: NvApiError) -> DeviceError {
    transfer_error(e, "GPU transfer")
}

fn transfer_error(e: NvApiError, operation: &str) -> DeviceError {
    let context = format!("{operation}: {e}");
    if matches!(e, NvApiError::Status(-1)) {
        DeviceError::TransientIo(context)
    } else {
        DeviceError::Io(context)
    }
}

fn read_reg<T: GpuI2cTransport>(
    bus: &mut T,
    gpu_index: usize,
    addr: u8,
    reg: u8,
) -> Result<u8, DeviceError> {
    let mut byte = [0; 1];
    for attempt in 1..=MAX_ATTEMPTS {
        std::thread::sleep(Duration::from_millis(2));
        match bus.i2c_read(gpu_index, addr, &[reg], &mut byte) {
            Ok(()) => return Ok(byte[0]),
            Err(NvApiError::Status(-1)) if attempt < MAX_ATTEMPTS => {
                std::thread::sleep(Duration::from_millis(10 * attempt as u64))
            }
            Err(e) => {
                return Err(transfer_error(
                    e,
                    &format!(
                    "NvAPI_I2CReadEx port 1 addr {addr:#04x} reg {reg:#04x} (attempt {attempt})"
                ),
                ))
            }
        }
    }
    unreachable!()
}

fn write_reg<T: GpuI2cTransport>(
    bus: &mut T,
    gpu_index: usize,
    addr: u8,
    reg: u8,
    value: u8,
) -> Result<(), DeviceError> {
    std::thread::sleep(Duration::from_millis(2));
    bus.i2c_write(gpu_index, addr, &[reg], &[value])
        .map_err(|e| {
            transfer_error(
                e,
                &format!(
                    "NvAPI_I2CWriteEx port 1 addr {addr:#04x} reg {reg:#04x} value {value:#04x}"
                ),
            )
        })
}

enum GpuProtocol {
    Partner(partner::Board),
    MsiMystic {
        ite9: bool,
        addr: u8,
    },
    AsusAura {
        addr: u8,
        static_set: bool,
    },
    EvgaV3 {
        addr: u8,
        active_zones: Vec<u8>,
        initialized: bool,
    },
    PalitV1 {
        addr: u8,
    },
    PalitV2 {
        addr: u8,
    },
    ZotacV2 {
        addr: u8,
    },
}

pub struct GpuDriver<T> {
    bus: T,
    index: usize,
    cadence: Cadence,
    protocol: GpuProtocol,
    descriptor: DeviceDescriptor,
}

fn gpu_descriptor(id: String, vendor: &str, model: &str, channel_label: &str) -> DeviceDescriptor {
    DeviceDescriptor {
        is_webhid_peripheral: false,
        default_sync_mode: DeviceSyncMode::FullDynamic,
        id,
        vendor: vendor.into(),
        model: model.into(),
        bus: DeviceBus::NvapiI2c,
        requires_pawnio: false,
        fully_supported: true,
        channels: vec![ChannelInfo {
            default_sync_mode: DeviceSyncMode::FullDynamic,
            index: 0,
            hardware_label: channel_label.into(),
            default_led_count: 1,
            max_led_count: 1,
            resizable: false,
            requires_user_mapping: false,
        }],
    }
}

fn catalog(g: &DetectedNvidiaGpu, addr: u8) -> Option<&'static str> {
    crate::registry::gpu_protocol(
        pci_device(g),
        pci_subsystem_vendor(g),
        pci_subsystem_device(g),
        addr,
    )
}

fn is_msi_suprim(gpu: &DetectedNvidiaGpu) -> bool {
    pci_vendor(gpu) == NVIDIA_VENDOR_ID
        && matches!(pci_device(gpu), 0x2206 | 0x2216 | 0x220a)
        && gpu.pci_subsystem_id == 0x38971462
}

fn probe_msi<T: GpuI2cTransport>(
    mut bus: T,
    gpu: &DetectedNvidiaGpu,
    experimental: bool,
) -> Result<GpuDriver<T>, DeviceError> {
    const ADDR: u8 = 0x68;

    let suprim = is_msi_suprim(gpu);
    let ite9 = match catalog(gpu, ADDR) {
        Some("msi") => false,
        Some("ite9") => true,
        None if experimental => pci_device(gpu) >= 0x2600,
        _ => {
            return Err(DeviceError::Io(
                "MSI revision has no verified register layout".into(),
            ))
        }
    };
    // Unknown variants must also expose a plausible mode and non-floating telemetry.
    let mut sample = || -> Result<_, DeviceError> {
        let brightness = read_reg(&mut bus, gpu.index, ADDR, 0x36)?;
        let speed = read_reg(&mut bus, gpu.index, ADDR, 0x38)?;
        if brightness > 100 || speed > 4 {
            return Err(DeviceError::Io(format!(
                "Invalid Mystic Light brightness {brightness} or speed {speed}"
            )));
        }
        Ok((brightness, speed))
    };
    let first = sample()?;
    std::thread::sleep(std::time::Duration::from_millis(10));
    if first != sample()? {
        return Err(DeviceError::Io(
            "Unstable Mystic Light brightness/speed, writes disabled".into(),
        ));
    }

    if catalog(gpu, ADDR).is_none()
        && (first == (0, 0) || read_reg(&mut bus, gpu.index, ADDR, 0x22)? > 0x1c)
    {
        return Err(DeviceError::Io(
            "Unrecognized Mystic Light telemetry".into(),
        ));
    }
    let (id, model) = if suprim {
        (
            format!("msi-suprim-{}", gpu.index),
            "RTX 3080 Suprim".to_string(),
        )
    } else {
        (
            format!("msi-gpu-{}", gpu.index),
            "Mystic Light GPU".to_string(),
        )
    };

    Ok(GpuDriver {
        cadence: Cadence::default(),
        bus,
        index: gpu.index,
        protocol: GpuProtocol::MsiMystic { addr: ADDR, ite9 },
        descriptor: gpu_descriptor(id, "MSI", &model, "Shroud & Side Bar"),
    })
}

fn probe_asus<T: GpuI2cTransport>(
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
                    protocol: GpuProtocol::AsusAura {
                        addr,
                        static_set: false,
                    },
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

fn probe_evga<T: GpuI2cTransport>(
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
        protocol: GpuProtocol::EvgaV3 {
            addr: ADDR,
            active_zones,
            initialized: false,
        },
        descriptor: gpu_descriptor(
            format!("evga-gpu-{}", gpu.index),
            "EVGA",
            "iCX3 GPU",
            "Shroud & Logo",
        ),
    })
}

fn probe_palit_family<T: GpuI2cTransport>(
    mut bus: T,
    gpu: &DetectedNvidiaGpu,
    partner: GpuPartner,
) -> Result<GpuDriver<T>, DeviceError> {
    // Palit v1 at 0x08 exposes "PALIT" at registers 0x07..=0x0B.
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
            protocol: GpuProtocol::PalitV1 { addr: 0x08 },
            descriptor: gpu_descriptor(
                format!("palit-v1-gpu-{}", gpu.index),
                partner.name(),
                "GPU Lighting",
                "GPU Shroud",
            ),
        });
    }

    // Palit v2 / Gainward / PNY at 0x49: verify reg 0x00 == 0x00, mode reg 0xE0 < 5,
    // and control reg 0x60 != 0xFF (rejects floating bus).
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
                protocol: GpuProtocol::PalitV2 { addr: 0x49 },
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

fn probe_zotac<T: GpuI2cTransport>(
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
    if all_zero || all_ff || buf[0] > 1 || buf[1] > 1 || buf[4] > 1 || buf[5] >= 8 || buf[6] > 0x18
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
        protocol: GpuProtocol::ZotacV2 { addr: ADDR },
        descriptor: gpu_descriptor(
            format!("zotac-v2-gpu-{}", gpu.index),
            "Zotac",
            "Spectra GPU",
            "GPU Shroud",
        ),
    })
}

impl<T: GpuI2cTransport> GpuDriver<T> {
    /// Probe one NVIDIA GPU strictly by PCI Vendor + Subsystem Vendor, running
    /// controller-specific identification before enabling live frames.
    pub fn probe(bus: T, gpu: &DetectedNvidiaGpu) -> Result<Self, DeviceError> {
        Self::probe_configured(bus, gpu, true)
    }
    fn probe_configured(
        bus: T,
        gpu: &DetectedNvidiaGpu,
        experimental: bool,
    ) -> Result<Self, DeviceError> {
        if pci_vendor(gpu) != NVIDIA_VENDOR_ID {
            return Err(DeviceError::Io("Non-NVIDIA PCI vendor".into()));
        }
        let partner = GpuPartner::from_subsystem_vendor(pci_subsystem_vendor(gpu));
        if experimental
            && (partner == GpuPartner::Asus
                && catalog(gpu, 0x67) == Some("DetectENESMBusGPUControllers")
                || partner == GpuPartner::Evga
                    && (catalog(gpu, 0x00) == Some("DetectEVGAGP102GPUControllers")
                        || matches!(
                            catalog(gpu, 0x49),
                            Some(
                                "DetectEVGAPascalGPUControllers" | "DetectEVGATuringGPUControllers"
                            )
                        ))
                || partner == GpuPartner::Zotac
                    && catalog(gpu, 0x49) == Some("DetectZotacTuringGPUControllers")
                || matches!(partner, GpuPartner::Gigabyte | GpuPartner::Colorful)
                || partner == GpuPartner::Pny && catalog(gpu, 0x60).is_some()
                || partner == GpuPartner::Zotac && catalog(gpu, 0x4b).is_some())
        {
            return partner::probe(bus, gpu, partner);
        }
        let partner = if (catalog(gpu, 8) == Some("palit1") || catalog(gpu, 0x49) == Some("palit2"))
            && matches!(partner, GpuPartner::Unknown(_))
        {
            GpuPartner::Palit
        } else {
            partner
        };
        let address = match partner {
            GpuPartner::Evga => Some(0x2d),
            GpuPartner::Zotac => Some(0x49),
            _ => None,
        };
        if address.is_some_and(|a| {
            catalog(gpu, a)
                != Some(if partner == GpuPartner::Zotac {
                    "zotac"
                } else {
                    "evga"
                })
        }) {
            return Err(DeviceError::Io(format!(
                "{} unknown PCI revision, no I2C access",
                partner.name()
            )));
        }
        match partner {
            GpuPartner::Msi => probe_msi(bus, gpu,experimental),
            GpuPartner::Asus => probe_asus(bus, gpu,experimental),
            GpuPartner::Evga => probe_evga(bus, gpu),
            GpuPartner::Palit | GpuPartner::Gainward | GpuPartner::Pny => {
                probe_palit_family(bus, gpu, partner)
            }
            GpuPartner::Zotac => probe_zotac(bus, gpu),
            GpuPartner::Gigabyte | GpuPartner::Colorful => Err(DeviceError::Io(format!(
                "{} protocol requires write-before-read handshake; skipped blind I2C probe for safety",
                partner.name()
            ))),
            GpuPartner::Unknown(subven) => Err(DeviceError::Io(format!(
                "unsupported subsystem vendor 0x{subven:04X}, no I2C access"
            ))),
        }
    }
}

impl<T: GpuI2cTransport> RgbDevice for GpuDriver<T> {
    fn handoff_on_quit(
        &mut self,
        effect: &halo_core_types::EffectSpec,
        primary: Color,
        secondary: Color,
        brightness: f32,
        speed: f32,
    ) -> Result<(), DeviceError> {
        use halo_core_types::EffectSpec;
        let GpuProtocol::MsiMystic { addr, ite9 } = self.protocol else {
            return Ok(());
        };
        let mode = match effect {
            EffectSpec::BreathingHalo { .. } => 0x04,
            EffectSpec::SpectrumWave { .. } | EffectSpec::RainbowCycle { .. } => 0x08,
            _ => return Ok(()),
        };
        if brightness <= 0. {
            return Ok(());
        }
        let level = (brightness.clamp(0., 1.) * 5.).round().max(1.) as u8 * 20;
        let rate = if speed < 0.75 {
            4
        } else if speed > 1.5 {
            1
        } else {
            2
        };
        // The ITE9 color blocks use BGR and a different latch from original Mystic Light.
        // This is a one-shot transition and deliberately has no profile save.
        for attempt in 1..=MAX_ATTEMPTS {
            if let Some(deadline) = self.cadence.next {
                std::thread::sleep(deadline.saturating_duration_since(Instant::now()))
            }
            self.cadence.next = Some(Instant::now() + FRAME_INTERVAL);
            let result = (|| {
                if ite9 {
                    if mode == 8 {
                        let reverse =
                            matches!(effect, EffectSpec::SpectrumWave { reverse: true, .. });
                        write_reg(
                            &mut self.bus,
                            self.index,
                            addr,
                            0x46,
                            if reverse { 2 } else { 0 },
                        )?;
                    }
                    write_reg(&mut self.bus, self.index, addr, 0x2e, 0)?;
                    write_reg(&mut self.bus, self.index, addr, 0x22, 0x1c)?;
                    if mode == 4 {
                        let other = if matches!(
                            effect,
                            EffectSpec::BreathingHalo {
                                dual_color: true,
                                ..
                            }
                        ) {
                            secondary
                        } else {
                            primary
                        };
                        for (reg, c) in [(0x27, primary), (0x28, other)] {
                            std::thread::sleep(Duration::from_millis(20));
                            self.bus
                                .i2c_write(self.index, addr, &[reg], &[c.b, c.g, c.r])
                                .map_err(i2c_err)?;
                        }
                    }
                } else if mode == 4 {
                    for (reg, value) in [
                        (0x26, 0),
                        (0x30, primary.r),
                        (0x31, primary.g),
                        (0x32, primary.b),
                    ] {
                        write_reg(&mut self.bus, self.index, addr, reg, value)?;
                    }
                }
                write_reg(&mut self.bus, self.index, addr, 0x36, level)?;
                write_reg(&mut self.bus, self.index, addr, 0x38, rate)?;
                write_reg(&mut self.bus, self.index, addr, 0x22, mode)
            })();
            if !matches!(result, Err(DeviceError::TransientIo(_))) || attempt == MAX_ATTEMPTS {
                return result;
            }
        }
        unreachable!()
    }
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }

    fn write_channel(&mut self, i: usize, leds: &[Color]) -> Result<(), DeviceError> {
        loop {
            if self.submit(i, leds, Instant::now())? {
                return Ok(());
            }
            if let Some(next) = self.cadence.next {
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
        }
    }
    fn try_write_channel(&mut self, i: usize, leds: &[Color]) -> Result<bool, DeviceError> {
        self.submit(i, leds, Instant::now())
    }
}
impl<T: GpuI2cTransport> GpuDriver<T> {
    fn submit(&mut self, i: usize, leds: &[Color], now: Instant) -> Result<bool, DeviceError> {
        if i != 0 {
            return Err(DeviceError::InvalidChannel(i));
        }
        let [color] = leds else {
            return Err(DeviceError::Io("Expected one GPU color".into()));
        };
        if self.cadence.sent == Some(*color) {
            return Ok(true);
        }
        if self.cadence.next.is_some_and(|deadline| now < deadline) {
            return Ok(false);
        }
        self.cadence.next = Some(now + FRAME_INTERVAL);
        match self.transmit(i, leds) {
            Ok(()) => {
                self.cadence.sent = Some(*color);
                self.cadence.failures = 0;
                Ok(true)
            }
            Err(e @ DeviceError::TransientIo(_)) => {
                // A partial frame invalidates the entire cached color.
                self.cadence.sent = None;
                self.cadence.failures = self.cadence.failures.saturating_add(1);
                if self.cadence.failures >= MAX_ATTEMPTS {
                    Err(e)
                } else {
                    Ok(false)
                }
            }
            Err(e) => Err(e),
        }
    }
    fn transmit(&mut self, i: usize, leds: &[Color]) -> Result<(), DeviceError> {
        if i != 0 {
            return Err(DeviceError::InvalidChannel(i));
        }
        let [color] = leds else {
            return Err(DeviceError::Io(
                "GPU static mode accepts one zone color".into(),
            ));
        };
        match &mut self.protocol {
            GpuProtocol::Partner(board) => board.transmit(
                &mut self.bus,
                self.index,
                *color,
                self.cadence.sent.is_none(),
            ),
            GpuProtocol::MsiMystic { addr, ite9 } => {
                // Ampere uses the original MSI protocol, not the ITE9 idle latch.
                // Select the volatile static color only. Never save a profile (0x3f).
                let original = !*ite9;
                let setup = self.cadence.sent.is_none();
                if original {
                    if setup {
                        write_reg(&mut self.bus, self.index, *addr, 0x26, 0)?;
                    }
                } else {
                    write_reg(&mut self.bus, self.index, *addr, 0x2e, 0)?;
                    write_reg(&mut self.bus, self.index, *addr, 0x22, 0x1c)?;
                }
                // Original Mystic Light has three RGB triplets. ITE9 uses
                // different block addresses for additional effect colors.
                let bases: &[u8] = if original {
                    &[0x30, 0x27, 0x2a]
                } else {
                    &[0x30]
                };
                for &base in bases {
                    for (reg, v) in [(base, color.r), (base + 1, color.g), (base + 2, color.b)] {
                        write_reg(&mut self.bus, self.index, *addr, reg, v)?;
                    }
                }
                if setup {
                    write_reg(&mut self.bus, self.index, *addr, 0x36, 100)?;
                    write_reg(&mut self.bus, self.index, *addr, 0x38, 2)?;
                }
                write_reg(&mut self.bus, self.index, *addr, 0x22, 0x13)?;

                Ok(())
            }
            GpuProtocol::AsusAura { addr, static_set } => {
                if !*static_set {
                    write_reg(&mut self.bus, self.index, *addr, 0x07, 0x01)?;
                    *static_set = true;
                }
                write_reg(&mut self.bus, self.index, *addr, 0x04, color.r)?;
                write_reg(&mut self.bus, self.index, *addr, 0x05, color.g)?;
                write_reg(&mut self.bus, self.index, *addr, 0x06, color.b)
            }
            GpuProtocol::EvgaV3 {
                addr,
                active_zones,
                initialized,
            } => {
                if !*initialized {
                    self.bus
                        .i2c_write(self.index, *addr, &[0xb2], &[0x04, 0xc6, 0xeb, 0xea, 0x15])
                        .map_err(i2c_err)?;
                    let mut mode_pkt = [0x09u8, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0];
                    for &z in active_zones.iter() {
                        mode_pkt[1 + z as usize] = 0x01; // EVGA_GPU_V3_MODE_STATIC
                    }
                    self.bus
                        .i2c_write(self.index, *addr, &[0xc0], &mode_pkt)
                        .map_err(i2c_err)?;
                    *initialized = true;
                }
                for &z in active_zones.iter() {
                    self.bus
                        .i2c_write(
                            self.index,
                            *addr,
                            &[0xc1 + z],
                            &[0x04, 0xff, color.r, color.g, color.b],
                        )
                        .map_err(i2c_err)?;
                }
                Ok(())
            }
            GpuProtocol::PalitV1 { addr } => {
                write_reg(&mut self.bus, self.index, *addr, 0x03, color.r)?;
                write_reg(&mut self.bus, self.index, *addr, 0x04, color.g)?;
                write_reg(&mut self.bus, self.index, *addr, 0x05, color.b)?;
                write_reg(&mut self.bus, self.index, *addr, 0x06, 0xff)
            }
            GpuProtocol::PalitV2 { addr } => {
                write_reg(&mut self.bus, self.index, *addr, 0xe0, 0x00)?;
                write_reg(&mut self.bus, self.index, *addr, 0x60, 0x01)?;
                write_reg(&mut self.bus, self.index, *addr, 0x6c, color.r)?;
                write_reg(&mut self.bus, self.index, *addr, 0x6d, color.g)?;
                write_reg(&mut self.bus, self.index, *addr, 0x6e, color.b)?;
                write_reg(&mut self.bus, self.index, *addr, 0x6f, 0xff)
            }
            GpuProtocol::ZotacV2 { addr } => {
                let pkt = [
                    0xa0, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, color.r, color.g, color.b,
                    0x00, 0xff, 0x00, 0x00, 0x01, 0x00, color.r, color.g, color.b, 0x00,
                ];
                self.bus
                    .i2c_write(self.index, *addr, &[], &pkt)
                    .map_err(i2c_err)
            }
        }
    }
}

pub fn detect_with<T: GpuI2cTransport + Clone + 'static>(
    bus: &T,
    gpus: &[DetectedNvidiaGpu],
    log: &mut Vec<String>,
) -> Vec<Box<dyn RgbDevice>> {
    detect_policy(bus, gpus, log, true)
}
fn detect_policy<T: GpuI2cTransport + Clone + 'static>(
    bus: &T,
    gpus: &[DetectedNvidiaGpu],
    log: &mut Vec<String>,
    experimental: bool,
) -> Vec<Box<dyn RgbDevice>> {
    let mut devices: Vec<Box<dyn RgbDevice>> = Vec::new();
    for g in gpus {
        let id = format_pci_id(g);
        match GpuDriver::probe_configured(bus.clone(), g, experimental) {
            Ok(d) => {
                let desc = d.descriptor();
                log.push(format!("{id} qualified: {} {}", desc.vendor, desc.model));
                devices.push(Box::new(d));
            }
            Err(e) => {
                log.push(format!("{id} — {e}"));
            }
        }
    }
    devices
}

pub fn detect(log: &mut Vec<String>) -> Vec<Box<dyn RgbDevice>> {
    detect_configured(log, true)
}
#[cfg(windows)]
pub fn detect_configured(log: &mut Vec<String>, experimental: bool) -> Vec<Box<dyn RgbDevice>> {
    use halo_bus_nvapi::Session;
    let session = match Session::open() {
        Ok(s) => s,
        Err(e) => {
            log.push(format!("NVAPI: {e}"));
            return vec![];
        }
    };
    if session.gpus.is_empty() {
        log.push("NVAPI returned no physical GPUs".into());
    }
    detect_policy(&session, &session.gpus, log, experimental)
}

#[cfg(not(windows))]
pub fn detect_configured(_: &mut Vec<String>, _: bool) -> Vec<Box<dyn RgbDevice>> {
    vec![]
}

#[derive(PartialEq)]
struct MsiState {
    mode: u8,
    brightness: u8,
    speed: u8,
    color: Color,
}
impl std::fmt::Display for MsiState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "mode 0x{:02X}, brightness {}, speed {}, RGB ({}, {}, {})",
            self.mode, self.brightness, self.speed, self.color.r, self.color.g, self.color.b
        )
    }
}
/// Read back the live MSI state: mode, brightness and the three
/// static-color zone bytes.
fn msi_state<T: GpuI2cTransport>(
    bus: &mut T,
    index: usize,
    addr: u8,
) -> Result<MsiState, DeviceError> {
    let mode = read_reg(bus, index, addr, 0x22)?;
    let brightness = read_reg(bus, index, addr, 0x36)?;
    let speed = read_reg(bus, index, addr, 0x38)?;
    let r = read_reg(bus, index, addr, 0x30)?;
    let g = read_reg(bus, index, addr, 0x31)?;
    let b = read_reg(bus, index, addr, 0x32)?;
    Ok(MsiState {
        mode,
        brightness,
        speed,
        color: Color::new(r, g, b),
    })
}

/// Probe every qualified MSI GPU, drive it to a misty-lavender static frame
/// and print the live register state before and after so the write path can
/// be verified on real hardware.
pub fn test_msi_lavender() -> Result<(), DeviceError> {
    use halo_bus_nvapi::Session;
    let session = Session::open().map_err(|e| DeviceError::Io(e.to_string()))?;
    let mut log = vec![];
    let mut target: Option<(GpuDriver<Session>, usize, u8)> = None;
    for g in &session.gpus {
        let id = format_pci_id(g);
        match GpuDriver::probe(session.clone(), g) {
            Ok(d) => {
                let desc = d.descriptor();
                log.push(format!("{id} qualified: {} {}", desc.vendor, desc.model));
                if let GpuProtocol::MsiMystic { addr, .. } = d.protocol {
                    target = Some((d, g.index, addr));
                }
            }
            Err(e) => log.push(format!("{id} — {e}")),
        }
    }
    for line in log {
        println!("{line}");
    }
    let Some((mut driver, index, addr)) = target else {
        return Err(DeviceError::Io("No qualified MSI GPU".into()));
    };
    let before = msi_state(&mut driver.bus, index, addr)?;
    println!("before: {before}");
    if before.speed > 4 || before.brightness > 100 {
        return Err(DeviceError::Io(
            "MSI state changed during probe, writes disabled".into(),
        ));
    }
    let color = if before.color == Color::new(200, 161, 234) {
        Color::MISTY_LAVENDER
    } else {
        Color::new(200, 161, 234)
    };
    driver.write_channel(0, &[color])?;
    std::thread::sleep(Duration::from_secs(2));
    let after = msi_state(&mut driver.bus, index, addr)?;
    println!("after:  {after}");
    if after
        != (MsiState {
            mode: 0x13,
            brightness: 100,
            speed: 2,
            color,
        })
    {
        return Err(DeviceError::Io("Suprim readback mismatch".into()));
    }
    Ok(())
}

/// Drive every qualified MSI GPU back to a clean full-brightness white static
/// frame. Only volatile RAM registers are touched (never the 0x3F flash
/// commit), so the card returns to a known-good state that other software
/// can take over.
pub fn restore_gpu_default() -> Result<(), DeviceError> {
    use halo_bus_nvapi::Session;
    let session = Session::open().map_err(|e| DeviceError::Io(e.to_string()))?;
    let mut restored = false;
    for g in &session.gpus {
        let id = format_pci_id(g);
        match GpuDriver::probe(session.clone(), g) {
            Ok(mut driver) => {
                if let GpuProtocol::MsiMystic { addr, .. } = driver.protocol {
                    println!(
                        "{id}: before: {}",
                        msi_state(&mut driver.bus, g.index, addr)?
                    );
                    driver.write_channel(0, &[Color::WHITE])?;
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    println!(
                        "{id}: restored: {}",
                        msi_state(&mut driver.bus, g.index, addr)?
                    );
                    restored = true;
                }
            }
            Err(e) => println!("{id} — {e}"),
        }
    }
    if !restored {
        return Err(DeviceError::Io("No qualified MSI GPU".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Clone, Default)]
    struct MockBus {
        reads: HashMap<(u8, Vec<u8>), Vec<u8>>,
        events: Vec<(u8, Vec<u8>, Option<Vec<u8>>)>,
        nacks: u8,
        read_nacks: u8,
        unstable: bool,
    }

    impl GpuI2cTransport for MockBus {
        fn i2c_read(
            &mut self,
            _gpu_index: usize,
            addr: u8,
            reg: &[u8],
            out: &mut [u8],
        ) -> Result<(), NvApiError> {
            self.events.push((addr, reg.to_vec(), None));
            if self.read_nacks > 0 {
                self.read_nacks -= 1;
                return Err(NvApiError::Status(-1));
            }
            let Some(bytes) = self.reads.get(&(addr, reg.to_vec())) else {
                return Err(NvApiError::Status(-1));
            };
            let n = out.len().min(bytes.len());
            out[..n].copy_from_slice(&bytes[..n]);
            if self.unstable && self.events.len() == 4 {
                out[0] += 1;
            }
            Ok(())
        }

        fn i2c_write(
            &mut self,
            _gpu_index: usize,
            addr: u8,
            reg: &[u8],
            data: &[u8],
        ) -> Result<(), NvApiError> {
            self.events.push((addr, reg.to_vec(), Some(data.to_vec())));
            if self.nacks > 0 {
                self.nacks -= 1;
                return Err(NvApiError::Status(-1));
            }
            Ok(())
        }
    }

    fn gpu(device_id: u32, subsys_id: u32) -> DetectedNvidiaGpu {
        DetectedNvidiaGpu {
            index: 0,
            pci_device_id: device_id,
            pci_subsystem_id: subsys_id,
            vendor_name: "NVIDIA".into(),
        }
    }

    #[test]
    fn subsystem_vendor_dispatch_covers_all_seven_partners() {
        assert_eq!(GpuPartner::from_subsystem_vendor(0x1462), GpuPartner::Msi);
        assert_eq!(GpuPartner::from_subsystem_vendor(0x1043), GpuPartner::Asus);
        assert_eq!(
            GpuPartner::from_subsystem_vendor(0x1458),
            GpuPartner::Gigabyte
        );
        assert_eq!(
            GpuPartner::from_subsystem_vendor(0x7377),
            GpuPartner::Colorful
        );
        assert_eq!(GpuPartner::from_subsystem_vendor(0x3842), GpuPartner::Evga);
        assert_eq!(GpuPartner::from_subsystem_vendor(0x19da), GpuPartner::Zotac);
        assert_eq!(GpuPartner::from_subsystem_vendor(0x1569), GpuPartner::Palit);
        assert_eq!(
            GpuPartner::from_subsystem_vendor(0x10b0),
            GpuPartner::Gainward
        );
        assert_eq!(GpuPartner::from_subsystem_vendor(0x196e), GpuPartner::Pny);
        assert_eq!(
            GpuPartner::from_subsystem_vendor(0x9999),
            GpuPartner::Unknown(0x9999)
        );
    }

    #[test]
    fn refuses_blind_writes_on_failed_probes_and_unverified_partners() {
        for (subven, name) in [
            (0x1458, "Gigabyte"),
            (0x7377, "Colorful"),
            (0x9999, "unsupported"),
            (0x1043, "ASUS"),
            (0x3842, "EVGA"),
            (0x1569, "Palit"),
            (0x19da, "Zotac"),
        ] {
            let mut bus = MockBus::default();
            // Even if a floating bus returns 0xFF everywhere, probes must refuse with zero writes.
            for addr in [0x08u8, 0x29, 0x2a, 0x2d, 0x49, 0x68] {
                bus.reads.insert((addr, vec![]), vec![0xff; 20]);
                for reg in [0x00u8, 0x07, 0x20, 0x21, 0x22, 0x36, 0x60, 0xb1, 0xc0, 0xe0] {
                    bus.reads.insert((addr, vec![reg]), vec![0xff; 10]);
                }
            }
            let mut log = Vec::new();
            let found = detect_with(
                &bus,
                &[gpu(0x221610de, (0x1234 << 16) | subven as u32)],
                &mut log,
            );
            assert!(
                found.is_empty(),
                "{name} should not qualify on floating bus"
            );
            assert!(
                bus.events.iter().all(|(_, _, w)| w.is_none()),
                "{name} issued writes during failed probe"
            );
            assert!(log[0].contains("PCI 10DE:2216 subsystem"));
            assert!(log[0].contains(&format!("{subven:04X}:1234")));
        }
    }

    #[test]
    fn asus_evga_palit_and_zotac_probes_verify_before_writing() {
        // ASUS Aura GPU (0x29 -> magic 0x1589)
        let mut bus = MockBus::default();
        bus.reads.insert((0x29, vec![0x20]), vec![0x15]);
        bus.reads.insert((0x29, vec![0x21]), vec![0x89]);
        let mut dev = GpuDriver::probe(bus, &gpu(0x1c8110de, 0x85d81043)).unwrap();
        assert_eq!(dev.descriptor().vendor, "ASUS");
        assert_eq!(dev.descriptor().model, "ROG / Aura GPU");
        dev.write_channel(0, &[Color::new(10, 20, 30)]).unwrap();
        assert_eq!(
            &dev.bus.events[2..],
            &[
                (0x29, vec![0x07], Some(vec![0x01])),
                (0x29, vec![0x04], Some(vec![10])),
                (0x29, vec![0x05], Some(vec![20])),
                (0x29, vec![0x06], Some(vec![30])),
            ]
        );

        // EVGA Ampere v3 (0x2D -> fw 0xB1 + modes 0xC0)
        let mut bus = MockBus::default();
        bus.reads.insert((0x2d, vec![0xb1]), vec![0, 0, 0, 0, 1, 2]);
        bus.reads
            .insert((0x2d, vec![0xc0]), vec![9, 1, 1, 0, 0, 12, 8, 0, 0, 0]);
        let mut dev = GpuDriver::probe(bus, &gpu(0x220610de, 0x38973842)).unwrap();
        assert_eq!(dev.descriptor().vendor, "EVGA");
        dev.write_channel(0, &[Color::new(1, 2, 3)]).unwrap();
        assert_eq!(
            dev.bus.events[2],
            (0x2d, vec![0xb2], Some(vec![0x04, 0xc6, 0xeb, 0xea, 0x15]))
        );

        // Palit v1 (0x08 -> "PALIT")
        let mut bus = MockBus::default();
        for (i, &b) in b"PALIT".iter().enumerate() {
            bus.reads.insert((0x08, vec![0x07 + i as u8]), vec![b]);
        }
        let mut dev = GpuDriver::probe(bus, &gpu(0x1b8010de, 0x1b8010b0)).unwrap();
        dev.write_channel(0, &[Color::new(4, 5, 6)]).unwrap();
        assert_eq!(dev.bus.events.last().unwrap().2, Some(vec![0xff]));

        // Zotac V2 (0x49 -> read-only status block)
        let mut bus = MockBus::default();
        bus.reads.insert(
            (0x49, vec![]),
            vec![
                1, 0, 0, 0, 1, 0, 0, 255, 0, 0, 0, 255, 0, 0, 1, 0, 0, 0, 0, 0,
            ],
        );
        let mut dev = GpuDriver::probe(bus, &gpu(0x248810de, 0x861719da)).unwrap();
        dev.write_channel(0, &[Color::new(7, 8, 9)]).unwrap();
        assert_eq!(dev.bus.events.last().unwrap().0, 0x49);
    }

    #[test]
    fn read_only_qualification_before_volatile_static_frame() {
        let suprim = gpu(0x221610de, 0x38971462);
        for mode in [0x00, 0x42, 0x77, 0xff] {
            let mut bus = MockBus::default();
            bus.reads.insert((0x68, vec![0x22]), vec![mode]);
            bus.reads.insert((0x68, vec![0x36]), vec![100]);
            bus.reads.insert((0x68, vec![0x38]), vec![4]);
            let d = GpuDriver::probe(bus, &suprim).unwrap();
            assert_eq!(
                d.bus.events,
                [0x36, 0x38, 0x36, 0x38].map(|r| (0x68, vec![r], None))
            );
            if mode != 0x42 {
                continue;
            }
            let mut d = d;
            d.write_channel(0, &[Color::new(9, 7, 5)]).unwrap();
            assert_eq!(
                &d.bus.events[4..],
                &[
                    (0x68, vec![0x26], Some(vec![0])),
                    (0x68, vec![0x30], Some(vec![9])),
                    (0x68, vec![0x31], Some(vec![7])),
                    (0x68, vec![0x32], Some(vec![5])),
                    (0x68, vec![0x27], Some(vec![9])),
                    (0x68, vec![0x28], Some(vec![7])),
                    (0x68, vec![0x29], Some(vec![5])),
                    (0x68, vec![0x2a], Some(vec![9])),
                    (0x68, vec![0x2b], Some(vec![7])),
                    (0x68, vec![0x2c], Some(vec![5])),
                    (0x68, vec![0x36], Some(vec![100])),
                    (0x68, vec![0x38], Some(vec![2])),
                    (0x68, vec![0x22], Some(vec![0x13])),
                ]
            );
            assert!(
                !d.bus
                    .events
                    .iter()
                    .any(|(_, reg, w)| *reg == vec![0x3f] && w.is_some()),
                "static frames must never touch the flash-commit register"
            );
        }
    }

    #[test]
    fn quit_is_volatile_and_only_changes_supported_modes() {
        use halo_core_types::EffectSpec;
        let mut bus = MockBus::default();
        bus.reads.insert((0x68, vec![0x36]), vec![100]);
        bus.reads.insert((0x68, vec![0x38]), vec![2]);
        let mut d = GpuDriver::probe(bus, &gpu(0x221610de, 0x38971462)).unwrap();
        let c = Color::new(4, 7, 9);
        d.handoff_on_quit(
            &EffectSpec::CustomLeds {
                per_led_colors: vec![c],
            },
            c,
            c,
            1.,
            1.,
        )
        .unwrap();
        assert_eq!(d.bus.events.len(), 4);
        d.bus.nacks = 1;
        d.handoff_on_quit(&EffectSpec::RainbowCycle { speed: 1. }, c, c, 0.6, 1.)
            .unwrap();
        assert_eq!(
            d.bus.events.last(),
            Some(&(0x68, vec![0x22], Some(vec![8])))
        );
        d.handoff_on_quit(
            &EffectSpec::BreathingHalo {
                primary: c,
                secondary: c,
                speed: 1.,
                brightness: 1.,
                dual_color: false,
            },
            c,
            c,
            1.,
            1.,
        )
        .unwrap();
        assert_eq!(
            d.bus.events.last(),
            Some(&(0x68, vec![0x22], Some(vec![4])))
        );
        assert!(d.bus.events.iter().all(|(_, r, _)| r != &[0x3f]));
    }

    #[test]
    fn suprim_retries_transient_reads_without_writes() {
        let mut bus = MockBus::default();
        bus.reads.insert((0x68, vec![0x38]), vec![2]);
        bus.reads.insert((0x68, vec![0x36]), vec![100]);
        bus.read_nacks = 1;
        let mut driver = GpuDriver::probe(bus, &gpu(0x221610de, 0x38971462)).unwrap();
        assert_eq!(driver.bus.events.len(), 5);
        driver.bus.read_nacks = MAX_ATTEMPTS;
        let err = read_reg(&mut driver.bus, 0, 0x68, 0x36).unwrap_err();
        assert!(err.to_string().contains("0x36"));
        assert_eq!(driver.bus.events.len(), 5 + usize::from(MAX_ATTEMPTS));
        assert!(driver.bus.events.iter().all(|(_, _, w)| w.is_none()));
    }

    #[test]
    fn paced_suprim_recovers_on_next_tick_and_deduplicates() {
        let mut bus = MockBus::default();
        bus.reads.insert((0x68, vec![0x38]), vec![2]);
        bus.reads.insert((0x68, vec![0x36]), vec![100]);
        let mut d = GpuDriver::probe(bus, &gpu(0x221610de, 0x38971462)).unwrap();
        let start = Instant::now();
        d.bus.nacks = 1;
        assert!(!d.submit(0, &[Color::WHITE], start).unwrap());
        assert!(!d
            .submit(0, &[Color::BLACK], start + Duration::from_millis(59))
            .unwrap());
        assert_eq!(d.bus.events.len(), 5);
        assert!(d
            .submit(0, &[Color::BLACK], start + FRAME_INTERVAL)
            .unwrap());
        let count = d.bus.events.len();
        assert!(d
            .submit(0, &[Color::BLACK], start + FRAME_INTERVAL * 2)
            .unwrap());
        assert_eq!(d.bus.events.len(), count);
        d.bus.nacks = 5;
        for n in 2..6 {
            assert!(!d
                .submit(0, &[Color::WHITE], start + FRAME_INTERVAL * n)
                .unwrap());
        }
        assert!(d
            .submit(0, &[Color::WHITE], start + FRAME_INTERVAL * 6)
            .unwrap_err()
            .to_string()
            .contains("0x26"));
    }

    #[test]
    fn evga_turing_never_commits_the_profile() {
        let mut bus = MockBus::default();
        bus.reads.insert((0x49, vec![0x60]), vec![1]);
        let mut d = GpuDriver::probe(bus, &gpu(0x1e0410de, 0x22813842)).unwrap();
        d.write_channel(0, &[Color::new(24, 33, 49)]).unwrap();
        assert!(d
            .bus
            .events
            .iter()
            .any(|(_, r, w)| r == &[0x6c] && w.as_deref() == Some(&[24][..])));
        assert!(d
            .bus
            .events
            .iter()
            .all(|(_, r, _)| r != &[0x1f] && r != &[0x23]));
    }
    #[test]
    fn gigabyte_fallback_requires_a_controller_reply() {
        let mut bus = MockBus::default();
        bus.reads.insert((0x75, vec![]), vec![1, 2, 1, 0]);
        let card = gpu(0x2f0410de, 0xaaaa1458);
        assert!(GpuDriver::probe_configured(bus.clone(), &card, false).is_err());
        let d = GpuDriver::probe(bus, &card).unwrap();
        assert!(d.bus.events.iter().all(|(_, _, w)| w.is_none()));
    }
    #[test]
    fn msi_fallback_checks_mode_and_can_be_disabled() {
        let mut bus = MockBus::default();
        for (reg, v) in [(0x36, 80), (0x38, 2), (0x22, 0x13)] {
            bus.reads.insert((0x68, vec![reg]), vec![v]);
        }
        let card = gpu(0x2f0410de, 0xaaaa1462);
        assert!(GpuDriver::probe_configured(bus.clone(), &card, false).is_err());
        let mut driver = GpuDriver::probe(bus, &card).unwrap();
        assert!(matches!(
            driver.protocol,
            GpuProtocol::MsiMystic { ite9: true, .. }
        ));
        driver.write_channel(0, &[Color::WHITE]).unwrap();
        assert!(driver.bus.events.iter().all(|(_, reg, _)| reg != &[0x3f]));
    }
    #[test]
    fn msi_probe_rejects_unstable_or_invalid_telemetry_and_unknown_pci() {
        for (brightness, speed, unstable, subsystem) in [
            (101, 2, false, 0x38971462),
            (100, 5, false, 0x38971462),
            (100, 2, true, 0x38971462),
            (100, 2, false, 0xabcd1462),
        ] {
            let mut bus = MockBus {
                unstable,
                ..Default::default()
            };
            bus.reads.insert((0x68, vec![0x36]), vec![brightness]);
            bus.reads.insert((0x68, vec![0x38]), vec![speed]);
            assert!(GpuDriver::probe(bus, &gpu(0x221610de, subsystem)).is_err());
        }

        // Factory state with brightness 0 still qualifies; the first static
        // frame restores hardware brightness to 100.
        let mut bus = MockBus::default();
        bus.reads.insert((0x68, vec![0x38]), vec![0]);
        bus.reads.insert((0x68, vec![0x36]), vec![0]);
        let mut d = GpuDriver::probe(bus, &gpu(0x221610de, 0x38971462)).unwrap();
        d.write_channel(0, &[Color::new(1, 2, 3)]).unwrap();
        assert!(d
            .bus
            .events
            .iter()
            .any(|(_, reg, w)| *reg == vec![0x36] && w.as_deref() == Some(&[100u8][..])));
    }
}
