//! Detection only. A catalog match is never permission to issue color writes.
//! PCI facts cross-checked against OpenRGB detector tables, see docs/HARDWARE_PLAYBOOK.md.
pub use halo_core_types::is_webhid_peripheral;

pub fn gpu_protocol(device: u16, vendor: u16, board: u16, addr: u8) -> Option<&'static str> {
    let key = format!("{device:04x},{vendor:04x},{board:04x},{addr:02x},");
    include_str!("../../../manifests/nvidia-pci.csv")
        .lines()
        .find_map(|row| row.strip_prefix(&key))
}

const MYSTIC_PIDS: &[u16] = &[
    0x1720, 0x3ea4, 0x4459, 0x7b10, 0x7b12, 0x7b16, 0x7b17, 0x7b18, 0x7b50, 0x7b85, 0x7b92, 0x7b93,
    0x7b94, 0x7b96, 0x7c02, 0x7c34, 0x7c35, 0x7c36, 0x7c37, 0x7c42, 0x7c56, 0x7c59, 0x7c60, 0x7c67,
    0x7c70, 0x7c71, 0x7c73, 0x7c75, 0x7c76, 0x7c77, 0x7c79, 0x7c80, 0x7c81, 0x7c82, 0x7c83, 0x7c84,
    0x7c85, 0x7c86, 0x7c87, 0x7c88, 0x7c89, 0x7c90, 0x7c91, 0x7c92, 0x7c94, 0x7c95, 0x7c96, 0x7c98,
    0x7c99, 0x7d03, 0x7d04, 0x7d06, 0x7d07, 0x7d08, 0x7d09, 0x7d13, 0x7d14, 0x7d15, 0x7d17, 0x7d18,
    0x7d19, 0x7d20, 0x7d25, 0x7d27, 0x7d28, 0x7d29, 0x7d30, 0x7d31, 0x7d32, 0x7d33, 0x7d36, 0x7d37,
    0x7d38, 0x7d40, 0x7d41, 0x7d42, 0x7d43, 0x7d46, 0x7d50, 0x7d51, 0x7d52, 0x7d53, 0x7d54, 0x7d59,
    0x7d67, 0x7d69, 0x7d70, 0x7d73, 0x7d74, 0x7d75, 0x7d76, 0x7d77, 0x7d78, 0x7d86, 0x7d88, 0x7d89,
    0x7d90, 0x7d91, 0x7d93, 0x7d96, 0x7d97, 0x7d98, 0x7d99, 0x7e01, 0x7e03, 0x7e06, 0x7e07, 0x7e09,
    0x7e10, 0x7e20, 0x7e30, 0x7e32, 0x7e34, 0x7e59, 0x7e66, 0x7e70, 0x7e76, 0x7e80, 0x7e81, 0x7e86,
    0x905d, 0xb926,
];
pub fn motherboard(vid: u16, pid: u16) -> Option<&'static str> {
    match (vid, pid) {
        (0x048d, 0x5711 | 0x5702 | 0x8297) => Some("Gigabyte ITE"),
        (0x0b05, 0x18f3 | 0x1939 | 0x19af | 0x1a52 | 0x1aa6 | 0x1bed) => Some("ASUS Aura"),
        (0x1462, p) if MYSTIC_PIDS.contains(&p) => Some("MSI Mystic Light"),
        (0x0db0, 0x0076) => Some("MSI Mystic Light"),
        (0x26ce, 0x01a2) => Some("ASRock Polychrome"),
        _ => None,
    }
}
pub fn peripheral(vid: u16, pid: u16) -> Option<&'static str> {
    match (vid, pid) {
        (0x352d, 0x2383) => Some("DrunkDeer A75"),
        (0x1532, 0x0203 | 0x0209 | 0x0046) => Some("Razer Chroma"),
        (0x1038, 0x184c) => Some("SteelSeries Rival"),
        (0x046d, 0xc336 | 0xc332 | 0xc08b) => Some("Logitech HID++"),
        _ => None,
    }
}

pub fn ene_layout(name: &str) -> Option<(u16, usize)> {
    match name {
        "DIMM_LED-0102" | "DIMM_LED-0103" => Some((0x8000, 5)),
        "AUDA0-E6K5-0101" => Some((0x8100, 10)),
        _ => None,
    }
}
pub const ENE_FAMILIES: &str = "ENE • G.Skill, Kingston / HyperX, TeamGroup, Patriot, Zadak";
pub const CORSAIR_RANGES: [std::ops::RangeInclusive<u8>; 2] = [0x58..=0x5f, 0x18..=0x1f];
pub const BALLISTIX_RANGES: [std::ops::RangeInclusive<u8>; 2] = [0x39..=0x3c, 0x20..=0x23];

/// Candidates only. These signatures do not establish a writable color protocol.
pub fn ram_candidates(mut read: impl FnMut(u8, u8) -> Option<u8>) -> Vec<String> {
    let mut rows = vec![];
    for a in CORSAIR_RANGES.into_iter().flatten() {
        if matches!(read(a, 0x43), Some(0x1a..=0x1c)) && matches!(read(a, 0x44), Some(1 | 3 | 4)) {
            rows.push(format!(
                "0x{a:02X} possible Corsair Vengeance / Dominator (read-only)"
            ));
        }
    }
    for a in BALLISTIX_RANGES.into_iter().flatten() {
        if (0..16).all(|i| read(a, 0xa0 + i) == Some(i)) {
            rows.push(format!(
                "0x{a:02X} possible Crucial Ballistix (ENE signature only, read-only)"
            ));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_writes_or_spd_queries_in_candidate_scan() {
        assert!(ram_candidates(|_, _| Some(0xff)).is_empty());
        let rows = ram_candidates(|a, r| {
            assert!(!(0x48..=0x57).contains(&a));
            match (a, r) {
                (0x58, 0x43) => Some(0x1b),
                (0x58, 0x44) => Some(4),
                (0x39, 0xa0..=0xaf) => Some(r - 0xa0),
                _ => None,
            }
        });
        assert_eq!(rows.len(), 2);
    }
    #[test]
    fn catalog_guards() {
        assert_eq!(gpu_protocol(0x2216, 0x1462, 0x3897, 0x68), Some("msi"));
        for brand in [
            "NuPhy",
            "MelGeek",
            "Akko",
            "MonsGeek",
            "Attack Shark",
            "Aula",
            "VXE",
            "ATK",
            "VGN",
            "Mad Lions",
            "FGG",
            "MCHOSE",
            "Lemokey",
            "Epomaker",
            "Chilkey",
            "WLMouse",
            "Lamzu",
            "Pulsar",
            "Finalmouse",
            "Scyrox",
            "Ninjutso",
            "Arbiter Studio",
            "Kreo",
        ] {
            assert!(is_webhid_peripheral(0, 1, brand, ""), "{brand}");
        }
        assert!(is_webhid_peripheral(0, 0xff60, "", ""));
        assert!(!is_webhid_peripheral(0, 0x59, "", "Generic Mouse"));
        assert!(!is_webhid_peripheral(0, 1, "", "FlatKey"));
        assert_eq!(gpu_protocol(0x2216, 0x1462, 0x3897, 0x49), None);
        assert!(motherboard(0x0db0, 0x0076).is_some());
        assert!(motherboard(0x0db0, 0x9999).is_none());
        assert!(peripheral(0x352d, 0x2384).is_none());
        assert!(ene_layout("unknown").is_none());
        for range in CORSAIR_RANGES.into_iter().chain(BALLISTIX_RANGES) {
            assert!(!range.into_iter().any(|a| (0x48..=0x57).contains(&a)));
        }
    }
}
