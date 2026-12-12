#![forbid(unsafe_code)]

use halo_bus_hid::{enumerate_hid_devices, DiscoveredHidInterface};
use halo_bus_nvapi::NvApiBridge;
use halo_bus_pawnio::{probe_status, PawnIoStatus};
use halo_conflict_guard::{scan_running_conflicts, DetectedConflict};
use serde::Serialize;

#[derive(Serialize)]
struct HardwareReport {
    os: String,
    arch: String,
    nvapi_driver_present: bool,
    pawnio: PawnIoStatus,
    detected_conflicts: Vec<DetectedConflict>,
    known_lighting_hid_interfaces: Vec<DiscoveredHidInterface>,
    all_hid_interface_count: usize,
    all_hid_interfaces: Vec<DiscoveredHidInterface>,
}

fn main() {
    println!("=========================================================");
    println!("  halo-iro · Zero-Write Hardware Discovery Utility");
    println!("=========================================================\n");

    let all_hid = match enumerate_hid_devices() {
        Ok(list) => list,
        Err(err) => {
            eprintln!("[ERROR] Failed to enumerate USB HID devices: {err}");
            Vec::new()
        }
    };

    let known_lighting: Vec<DiscoveredHidInterface> = all_hid
        .iter()
        .filter(|d| d.known_lighting_family.is_some())
        .cloned()
        .collect();

    let nvapi_present = NvApiBridge::is_driver_present();
    let pawnio = probe_status(false);
    let conflicts = scan_running_conflicts();

    println!(
        "[1/4] Known Lighting USB HID Interfaces ({} found):",
        known_lighting.len()
    );
    if known_lighting.is_empty() {
        println!(
            "  (None matched built-in vendor table; check hardware-report.json for full HID list)"
        );
    } else {
        for dev in &known_lighting {
            println!(
                "  - {}:{} | iface={} | usage_page={:#06x} usage={:#06x} | {} ({})",
                dev.vendor_hex,
                dev.product_hex,
                dev.interface_number,
                dev.usage_page,
                dev.usage,
                dev.known_lighting_family.as_deref().unwrap_or("Unknown"),
                dev.product_name.as_deref().unwrap_or("Unnamed")
            );
        }
    }

    println!("\n[2/4] NVIDIA NVAPI Driver (MSI GPU User-Mode I2C):");
    println!(
        "  - nvapi64.dll present: {}",
        if nvapi_present {
            "YES (ready for Milestone 3)"
        } else {
            "NO"
        }
    );

    println!("\n[3/4] Opt-In PawnIO Status (RAM / SMBus Access):");
    println!(
        "  - PawnIO installed: {}",
        if pawnio.driver_installed {
            "YES"
        } else {
            "NO (optional — user opt-in)"
        }
    );
    println!("  - Install command : {}", pawnio.winget_command);

    println!(
        "\n[4/4] Running OEM Lighting Conflicts ({} found):",
        conflicts.len()
    );
    if conflicts.is_empty() {
        println!("  - Clean! No conflicting OEM RGB software detected.");
    } else {
        for c in &conflicts {
            println!(
                "  - [!] {} (process: {}, pids: {:?}) — {}",
                c.rule.display_name, c.matched_process, c.running_pids, c.rule.note
            );
        }
    }

    let report = HardwareReport {
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        nvapi_driver_present: nvapi_present,
        pawnio,
        detected_conflicts: conflicts,
        known_lighting_hid_interfaces: known_lighting,
        all_hid_interface_count: all_hid.len(),
        all_hid_interfaces: all_hid,
    };

    match serde_json::to_string_pretty(&report) {
        Ok(json) => {
            if let Err(err) = std::fs::write("hardware-report.json", json) {
                eprintln!("\n[ERROR] Could not write hardware-report.json: {err}");
            } else {
                println!("\n[OK] Saved full report to ./hardware-report.json");
                println!(
                    "     Pass this file to Antigravity or ChatGPT Codex to begin Milestone 1!"
                );
            }
        }
        Err(err) => eprintln!("\n[ERROR] Serialization failed: {err}"),
    }
}
