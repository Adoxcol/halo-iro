use super::*;
#[derive(Debug, Clone, Copy)]
pub(super) enum Board {
    FusionLegacy(u8),
    Fusion(u8),
    Blackwell {
        first: u8,
        end: u8,
        static_only: bool,
    },
    Igame(bool),
    Pny(Option<bool>),
    Zotac50,
    ZotacTuring,
    ColorfulTuring,
    EvgaPascal,
    EvgaTuring,
    Gp102(u8),
    Ene {
        base: u16,
        count: u8,
    },
}

fn query<T: GpuI2cTransport>(
    bus: &mut T,
    i: usize,
    addr: u8,
    packet: &[u8],
    answer: &mut [u8],
) -> Result<(), DeviceError> {
    for attempt in 1..=MAX_ATTEMPTS {
        let result = bus
            .i2c_write(i, addr, &[], packet)
            .and_then(|_| bus.i2c_read(i, addr, &[], answer));
        if !matches!(result, Err(NvApiError::Status(-1))) || attempt == MAX_ATTEMPTS {
            return result.map_err(i2c_err);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    unreachable!()
}

const GP_ZONES: [(u8, u8, u8); 3] = [(0x4a, 9, 3), (0x2a, 0x30, 0xe9), (0x4f, 0x30, 3)];
fn ene_layout(name: &str) -> Option<(u16, u16)> {
    match name {
        "LED-0116" | "AUMA0-E8K4-0101" => Some((0x8000, 0x1c02)),
        "AUMA0-E6K5-0104" | "AUMA0-E6K5-0105" | "AUMA0-E6K5-0106" => Some((0x8100, 0x1c02)),
        "AUMA0-E6K5-0107" | "AUMA0-E6K5-1107" | "AUMA0-E6K5-1110" | "AUMA0-E6K5-1111"
        | "AUMA0-E6K5-0008" | "AUMA0-E6K5-1113" | "AUMA0-E6K5-1114" => Some((0x8100, 0x1c03)),
        _ => None,
    }
}
fn ene<T: GpuI2cTransport>(bus: &mut T, index: usize) -> Result<Board, DeviceError> {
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
        *b = get(0x1000 + i as u16)?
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
    Ok(Board::Ene { base, count })
}
fn colorful_turing(c: Color) -> [u8; 8] {
    let mut bytes = [8, 0, 0x20, 0x10, c.r, c.g, c.b, 0];
    bytes[7] = bytes.iter().fold(255u8, |sum, &v| sum.wrapping_sub(v));
    bytes
}

pub(super) fn probe<T: GpuI2cTransport>(
    mut bus: T,
    g: &DetectedNvidiaGpu,
    partner: GpuPartner,
) -> Result<GpuDriver<T>, DeviceError> {
    let index = g.index;
    let rows = crate::generated_ids::PCI.iter().filter(|r| {
        (r.0, r.1, r.2, r.3)
            == (
                NVIDIA_VENDOR_ID,
                pci_device(g),
                pci_subsystem_vendor(g),
                pci_subsystem_device(g),
            )
    });
    let reject = || DeviceError::Io(format!("No compatible {} LED controller", partner.name()));
    for row in rows {
        let addr = row.4;
        let board = match row.5 {
            "DetectENESMBusGPUControllers" => ene(&mut bus, index)?,
            "DetectColorfulTuringGPUControllers" => {
                let mut reply = [0; 27];
                bus.i2c_read(index, addr, &[], &mut reply)
                    .map_err(i2c_err)?;
                if reply == [255; 27] {
                    continue;
                }
                Board::ColorfulTuring
            }
            "DetectZotacTuringGPUControllers" => {
                let mut reply = [0; 32];
                query(
                    &mut bus,
                    index,
                    addr,
                    &[0xa0, 0xf1, 1, 0, 0, 0, 0, 0],
                    &mut reply,
                )?;
                if reply[0] == 255 {
                    continue;
                }
                Board::ZotacTuring
            }
            "DetectEVGAPascalGPUControllers" => {
                if !matches!(read_reg(&mut bus, index, addr, 12)?, 0 | 1 | 2 | 5) {
                    continue;
                }
                Board::EvgaPascal
            }
            "DetectEVGATuringGPUControllers" => {
                if !matches!(read_reg(&mut bus, index, addr, 0x60)?, 0 | 1 | 15 | 34) {
                    continue;
                }
                Board::EvgaTuring
            }
            "DetectEVGAGP102GPUControllers" => {
                let mut mask = 0;
                for (i, (a, _, _)) in GP_ZONES.iter().enumerate() {
                    if matches!(read_reg(&mut bus, index, *a, 4), Ok(0x1f | 0x91)) {
                        mask |= 1 << i;
                    }
                }
                if mask == 0 {
                    continue;
                }
                Board::Gp102(mask)
            }
            "DetectPNYLovelaceGPUControllers" => Board::Pny(None),
            "DetectPNYARGBEpicXGPUSmallControllers" => Board::Pny(Some(false)),
            "DetectPNYARGBEpicXGPULargeControllers" => Board::Pny(Some(true)),
            "DetectZotacBlackwellGPUControllersPCI" => {
                if read_reg(&mut bus, index, addr, 0x10)? == 255 {
                    continue;
                }
                Board::Zotac50
            }
            "DetectColorfulGPUControllers" => {
                let mut buf = [0; 64];
                query(
                    &mut bus,
                    index,
                    addr,
                    &[0xaa, 0xef, 0x81, 2, 0x1c, 2],
                    &mut buf,
                )?;
                if !buf.starts_with(&[0xaa, 0xef, 0x81]) {
                    continue;
                }
                Board::Igame(matches!(row.3, 0x1200 | 0x1301))
            }
            "DetectGigabyteRGBFusionGPUControllers" => {
                let mut response = [0; 4];
                for byte in [0xab]
                    .into_iter()
                    .chain(std::iter::repeat_n(0, if addr == 0x62 { 7 } else { 3 }))
                {
                    bus.i2c_write(index, addr, &[], &[byte]).map_err(i2c_err)?;
                }
                for b in &mut response {
                    bus.i2c_read(index, addr, &[], std::slice::from_mut(b))
                        .map_err(i2c_err)?
                }
                if !matches!(response, [0xab, 0x10..=0x12 | 0x14, _, _]) {
                    continue;
                }
                Board::FusionLegacy(addr)
            }
            "DetectGigabyteRGBFusion2GPUControllers" => {
                let mut buf = [0; 4];
                if query(
                    &mut bus,
                    index,
                    addr,
                    &[0xab, 0, 0, 0, 0, 0, 0, 0],
                    &mut buf,
                )
                .is_err()
                    || buf[0] != 0xab
                    || buf == [0xab; 4]
                {
                    continue;
                }
                Board::Fusion(addr)
            }
            name if name.starts_with("DetectGigabyteRGBFusion2Blackwell") => {
                let mut packet = [0; 64];
                packet[..2].copy_from_slice(&[0x10, 1]);
                let mut response = [0; 4];
                query(&mut bus, index, addr, &packet, &mut response)?;
                if !matches!(response, [1, 1 | 2, 1, _]) {
                    continue;
                }
                let (first, end) = if name.contains("SingleZone") {
                    (0, 1)
                } else if name.contains("AorusWaterforce") {
                    (1, 5)
                } else if name.contains("Waterforce") {
                    (0, 3)
                } else {
                    (0, 6)
                };
                Board::Blackwell {
                    first,
                    end,
                    static_only: name.contains("5090D"),
                }
            }
            _ => continue,
        };
        return Ok(controller(bus, g, partner, board, row.6));
    }
    // Never issue the write-first legacy transaction on a new subdevice at 0x50.
    // Only use a stable controller signature already available on the read port.
    if partner == GpuPartner::Gigabyte {
        let mut sample = || {
            let mut bytes = [0; 4];
            bus.i2c_read(index, 0x75, &[], &mut bytes)
                .map_err(i2c_err)?;
            Ok::<_, DeviceError>(bytes)
        };
        let first = sample()?;
        if matches!(first, [1, 1 | 2, 1, _]) && sample()? == first {
            return Ok(controller(
                bus,
                g,
                partner,
                Board::Blackwell {
                    first: 0,
                    end: 1,
                    static_only: false,
                },
                "RGB Fusion GPU",
            ));
        }
    }
    Err(reject())
}
fn controller<T>(
    bus: T,
    g: &DetectedNvidiaGpu,
    partner: GpuPartner,
    board: Board,
    model: &str,
) -> GpuDriver<T> {
    GpuDriver {
        cadence: Cadence::default(),
        bus,
        index: g.index,
        protocol: GpuProtocol::Partner(board),
        descriptor: gpu_descriptor(
            format!("partner-{:04x}-gpu-{}", pci_subsystem_vendor(g), g.index),
            partner.name(),
            model,
            "GPU lighting",
        ),
    }
}
fn igame(c: Color, extended: bool) -> Vec<u8> {
    let mut p = if extended {
        let mut p = vec![0xaa, 0xef, 1, 4, 0x88, 0x26];
        for _ in 0..38 {
            p.extend([c.r, c.g, c.b])
        }
        p
    } else {
        vec![0xaa, 0xef, 0x12, 3, 1, 255, c.r, c.g, c.b]
    };
    p.extend(p.iter().map(|b| u16::from(*b)).sum::<u16>().to_le_bytes());
    p
}
impl Board {
    pub(super) fn transmit<T: GpuI2cTransport>(
        self,
        bus: &mut T,
        index: usize,
        c: Color,
        init: bool,
    ) -> Result<(), DeviceError> {
        let mut send = |a, r: &[u8], p: &[u8]| bus.i2c_write(index, a, r, p).map_err(i2c_err);
        let Color { r, g, b } = c;
        match self {
            Self::Ene { base, count } => {
                if init {
                    for reg in [0x8020u16, 0x80a0] {
                        send(0x67, &[0], &reg.to_be_bytes())?;
                        send(0x67, &[1], &[1])?;
                    }
                }
                for offset in (0..count).step_by(10) {
                    let bytes = (count - offset).min(10) * 3;
                    let mut frame = vec![bytes];
                    frame.extend([r, b, g].into_iter().cycle().take(bytes as usize));
                    send(0x67, &[0], &(base + 3 * u16::from(offset)).to_be_bytes())?;
                    send(0x67, &[3], &frame)?;
                }
            }
            Self::ColorfulTuring => send(0x50, &[], &colorful_turing(c))?,
            Self::ZotacTuring => {
                send(0x49, &[], &[0xa0, 0, 0, r, g, b, 0, 0])?;
                bus.i2c_read(index, 0x49, &[], &mut [0; 32])
                    .map_err(i2c_err)?;
            }
            Self::EvgaPascal => {
                if init {
                    send(0x49, &[12], &[1])?
                }
                for (reg, x) in (9..=11).zip([r, g, b]) {
                    send(0x49, &[reg], &[x])?
                }
            }
            Self::EvgaTuring => {
                let mut reg = |a, v| send(0x49, &[a], &[v]);
                let frame = (|| {
                    for key in [0xe5, 0xe9, 0xf5, 0xf9] {
                        reg(0x0e, key)?
                    }
                    if init {
                        reg(0x60, 1)?
                    }
                    for (a, v) in (0x6c..=0x6f).zip([r, g, b, 100]) {
                        reg(a, v)?
                    }
                    reg(8, 1)
                })();
                frame.and(reg(14, 0xf0)).and(reg(14, 0xe0))?;
            }
            Self::Gp102(mask) => {
                for (i, (a, base, ack)) in GP_ZONES.into_iter().enumerate() {
                    if mask & (1 << i) == 0 {
                        continue;
                    }
                    if init {
                        write_reg(bus, index, a, 12, 1)?
                    }
                    let frame = (|| {
                        for key in [0xe5, 0xe9] {
                            write_reg(bus, index, a, 14, key)?
                        }
                        if read_reg(bus, index, a, 14)? != ack {
                            return Err(DeviceError::TransientIo("GP102 zone busy".into()));
                        }
                        for (reg, x) in (base..).zip([r, g, b]) {
                            write_reg(bus, index, a, reg, x)?
                        }
                        Ok(())
                    })();
                    frame.and(write_reg(bus, index, a, 14, 0xe0))?;
                }
            }
            Self::Igame(extended) => send(0x61, &[], &igame(c, extended))?,
            Self::FusionLegacy(addr) => {
                let mut command = |p: [u8; 4]| {
                    for byte in p
                        .into_iter()
                        .chain(std::iter::repeat_n(0, if addr == 0x62 { 4 } else { 0 }))
                    {
                        send(addr, &[], &[byte])?
                    }
                    Ok::<_, DeviceError>(())
                };
                if init {
                    command([0x88, 1, 5, 99])?
                }
                command([0x40, r, g, b])?;
            }
            Self::Fusion(a) => {
                if init {
                    for zone in 1..=4 {
                        send(a, &[], &[0x88, 1, 5, 99, 0, zone, 0, 0])?
                    }
                }
                send(a, &[], &[0xb0, 1, r, g, b, r, g, b])?;
                send(a, &[], &[0xb1, 1, r, g, b, 0, 0, 0])?;
                send(a, &[], &[0x40, r, g, b, 4, 0, 0, 0])?;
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
                    send(0x75, &[], &p)?
                }
            }
            Self::Pny(epic) => {
                let mut zone = |reg: u8, count: u8| {
                    for led in 0..count {
                        send(
                            0x60,
                            &[reg],
                            &[if epic.is_some() { 9 } else { 6 }, 255, led, 0, r, g, b],
                        )?
                    }
                    Ok::<_, DeviceError>(())
                };
                if let Some(large) = epic {
                    zone(4, 24)?;
                    zone(2, if large { 19 } else { 17 })?;
                    if large {
                        zone(15, 1)?
                    }
                } else {
                    zone(2, 3)?
                }
            }
            Self::Zotac50 => {
                for (off, v) in [0, 0, 1, r, g, b, 0, 0, 0, 100, 50, 0, 0, 0, 0, 0]
                    .into_iter()
                    .enumerate()
                {
                    send(0x4b, &[0x20 + off as u8], &[v])?
                }
                send(0x4b, &[0x17], &[1])?;
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ene_and_turing_layouts() {
        assert_eq!(ene_layout("AUMA0-E6K5-0107"), Some((0x8100, 0x1c03)));
        assert_eq!(ene_layout("unknown"), None);
        let packet = colorful_turing(Color::new(255, 34, 8));
        assert_eq!(packet[0], 8);
        assert_eq!(packet.into_iter().fold(0, u8::wrapping_add), 255);
    }
    #[test]
    fn colorful_checksum_and_lengths() {
        for (extended, n) in [(false, 11), (true, 122)] {
            let p = igame(Color::WHITE, extended);
            assert_eq!(p.len(), n);
            assert_eq!(
                p[..n - 2]
                    .iter()
                    .map(|b| u16::from(*b))
                    .sum::<u16>()
                    .to_le_bytes(),
                p[n - 2..]
            );
        }
    }
}
