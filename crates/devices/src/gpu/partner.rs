//! Match exact PCI and subsystem IDs before delegating to the vendor protocol.
use super::*;

pub(super) fn partner_driver<T>(
    bus: T,
    gpu: &DetectedNvidiaGpu,
    partner: GpuPartner,
    protocol: GpuProtocol,
    model: &str,
) -> GpuDriver<T> {
    GpuDriver {
        cadence: Cadence::default(),
        bus,
        index: gpu.index,
        positions: vec![],
        protocol,
        descriptor: gpu_descriptor(
            format!(
                "partner-{:04x}-gpu-{}",
                pci_subsystem_vendor(gpu),
                gpu.index
            ),
            partner.name(),
            model,
            "GPU lighting",
        ),
    }
}

pub(super) fn probe_registry_row<T: GpuI2cTransport>(
    mut bus: T,
    gpu: &DetectedNvidiaGpu,
    partner: GpuPartner,
) -> Option<Result<GpuDriver<T>, DeviceError>> {
    let index = gpu.index;
    let rows: Vec<_> = crate::generated_ids::PCI
        .iter()
        .filter(|r| {
            (r.0, r.1, r.2, r.3)
                == (
                    NVIDIA_VENDOR_ID,
                    pci_device(gpu),
                    pci_subsystem_vendor(gpu),
                    pci_subsystem_device(gpu),
                )
        })
        .collect();
    if rows.is_empty() {
        return None;
    }

    for &row in &rows {
        let addr = row.4;
        let proto = match row.5 {
            "DetectMSIGPUControllers" | "DetectMSIGPUv2Controllers" => {
                if MsiBlackwellController::is_blackwell_candidate(gpu) {
                    return Some(MsiBlackwellController::probe(bus, gpu));
                }
                return Some(MsiController::probe(bus, gpu, true));
            }
            "DetectAsusAuraGPUControllers" => {
                return Some(AsusController::probe_aura(bus, gpu, true));
            }
            "DetectENESMBusGPUControllers" => match AsusController::probe_ene(&mut bus, index) {
                Ok(c) => GpuProtocol::Asus(c),
                Err(e) => return Some(Err(e)),
            },
            "DetectEVGAACX3GPUControllers" | "DetectEVGAV3GPUControllers" => {
                return Some(EvgaController::probe_v3(bus, gpu));
            }
            "DetectEVGAPascalGPUControllers" => {
                match EvgaController::probe_pascal(&mut bus, index, addr) {
                    Ok(Some(c)) => GpuProtocol::Evga(c),
                    Ok(None) => continue,
                    Err(e) => return Some(Err(e)),
                }
            }
            "DetectEVGATuringGPUControllers" => {
                match EvgaController::probe_turing(&mut bus, index, addr) {
                    Ok(Some(c)) => GpuProtocol::Evga(c),
                    Ok(None) => continue,
                    Err(e) => return Some(Err(e)),
                }
            }
            "DetectEVGAGP102GPUControllers" => match EvgaController::probe_gp102(&mut bus, index) {
                Ok(Some(c)) => GpuProtocol::Evga(c),
                Ok(None) => continue,
                Err(e) => return Some(Err(e)),
            },
            "DetectZotacTuringGPUControllers" => {
                match ZotacController::probe_turing(&mut bus, index, addr) {
                    Ok(Some(c)) => GpuProtocol::Zotac(c),
                    Ok(None) => continue,
                    Err(e) => return Some(Err(e)),
                }
            }
            "DetectZotacV2GPUControllers" => {
                return Some(ZotacController::probe_v2(bus, gpu));
            }
            "DetectZotacBlackwellGPUControllersPCI" => {
                match ZotacController::probe_blackwell(&mut bus, index, addr) {
                    Ok(Some(c)) => GpuProtocol::Zotac(c),
                    Ok(None) => continue,
                    Err(e) => return Some(Err(e)),
                }
            }
            "DetectColorfulTuringGPUControllers" => {
                match PalitPnyController::probe_colorful_turing(&mut bus, index, addr) {
                    Ok(Some(c)) => GpuProtocol::PalitPny(c),
                    Ok(None) => continue,
                    Err(e) => return Some(Err(e)),
                }
            }
            "DetectColorfulGPUControllers" => {
                match PalitPnyController::probe_colorful_igame(&mut bus, index, addr, row.3) {
                    Ok(Some(c)) => GpuProtocol::PalitPny(c),
                    Ok(None) => continue,
                    Err(e) => return Some(Err(e)),
                }
            }
            "DetectPNYLovelaceGPUControllers" => {
                GpuProtocol::PalitPny(PalitPnyController::Pny(None))
            }
            "DetectPNYARGBEpicXGPUSmallControllers" => {
                if PnyBlackwellController::is_blackwell_candidate(gpu) {
                    return Some(PnyBlackwellController::probe(bus, gpu));
                }
                GpuProtocol::PalitPny(PalitPnyController::Pny(Some(false)))
            }
            "DetectPNYARGBEpicXGPULargeControllers" => {
                if PnyBlackwellController::is_blackwell_candidate(gpu) {
                    return Some(PnyBlackwellController::probe(bus, gpu));
                }
                GpuProtocol::PalitPny(PalitPnyController::Pny(Some(true)))
            }
            "DetectPalitGPUControllers" | "DetectPalitGPUv2Controllers" => {
                return Some(PalitPnyController::probe_palit(bus, gpu, partner));
            }
            "DetectGalaxGPUControllers" => {
                match PalitPnyController::probe_galax(&mut bus, index, addr) {
                    Ok(Some(c)) => GpuProtocol::PalitPny(c),
                    Ok(None) => continue,
                    Err(e) => return Some(Err(e)),
                }
            }
            "DetectManliGPUControllers" => {
                match PalitPnyController::probe_manli(&mut bus, index, addr) {
                    Ok(Some(c)) => GpuProtocol::PalitPny(c),
                    Ok(None) => continue,
                    Err(e) => return Some(Err(e)),
                }
            }
            "DetectGigabyteRGBFusionGPUControllers" => {
                match GigabyteController::probe_fusion_legacy(&mut bus, index, addr) {
                    Ok(Some(c)) => GpuProtocol::Gigabyte(c),
                    Ok(None) => continue,
                    Err(e) => return Some(Err(e)),
                }
            }
            "DetectGigabyteRGBFusion2GPUControllers" => {
                match GigabyteController::probe_fusion(&mut bus, index, addr) {
                    Ok(Some(c)) => GpuProtocol::Gigabyte(c),
                    Ok(None) => continue,
                    Err(e) => return Some(Err(e)),
                }
            }
            name if name.starts_with("DetectGigabyteRGBFusion2Blackwell") => {
                match GigabyteController::probe_blackwell(&mut bus, index, addr, name) {
                    Ok(Some(c)) => GpuProtocol::Gigabyte(c),
                    Ok(None) => continue,
                    Err(e) => return Some(Err(e)),
                }
            }
            _ => continue,
        };
        return Some(Ok(partner_driver(bus, gpu, partner, proto, row.6)));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::asus::ene_layout;
    use super::palit_pny::{colorful_turing_packet as colorful_turing, igame_packet as igame};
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
