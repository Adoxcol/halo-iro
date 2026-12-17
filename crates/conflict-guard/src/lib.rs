#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use sysinfo::System;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictSeverity {
    /// Touches SMBus without global mutexes; high risk of RAM flicker or bus contention.
    HighSmbusRisk,
    /// Actively overrides USB HID peripherals or motherboard headers.
    MediumHidOverride,
    /// Competing unified RGB engine.
    UnifiedController,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    PauseAndTakeOver,
    YieldDevice,
    Ignore,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnownConflictRule {
    pub id: String,
    pub display_name: String,
    pub vendor: String,
    pub process_names: Vec<String>,
    pub service_names: Vec<String>,
    pub severity: ConflictSeverity,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedConflict {
    pub rule: KnownConflictRule,
    pub running_pids: Vec<u32>,
    pub matched_process: String,
}

/// Request an orderly close of matching GUI processes only after explicit takeover.
/// Uses the caller-supplied process closer (e.g., direct Win32 `WM_CLOSE`) instead of
/// spawning any shell or PowerShell command.
pub fn apply_policy_with(
    id: &str,
    policy: ConflictPolicy,
    pair: Option<&str>,
    close_pids: impl FnOnce(&[u32]) -> Result<(), String>,
) -> Result<(), String> {
    if !builtin_conflict_rules().iter().any(|r| r.id == id) {
        return Err("Unknown conflict".into());
    }
    if policy == ConflictPolicy::YieldDevice && pair.is_none() {
        return Err("Select a device to yield".into());
    }
    if policy != ConflictPolicy::PauseAndTakeOver {
        return Ok(());
    }
    if let Some(c) = scan_running_conflicts()
        .into_iter()
        .find(|c| c.rule.id == id)
    {
        close_pids(&c.running_pids)?;
        if scan_running_conflicts().iter().any(|v| v.rule.id == id) {
            return Err("The controller is still running. Pause its lighting or exit it from its tray before taking over.".into());
        }
    }
    Ok(())
}
pub fn builtin_conflict_rules() -> Vec<KnownConflictRule> {
    vec![
        KnownConflictRule {
            id: "steelseries_gg".into(),
            display_name: "SteelSeries GG".into(),
            vendor: "SteelSeries".into(),
            process_names: vec!["steelseriesgg.exe".into(), "steelseriesengine.exe".into()],
            service_names: vec![],
            severity: ConflictSeverity::MediumHidOverride,
            note: "GG can control lighting on SteelSeries peripherals.".into(),
        },
        KnownConflictRule {
            id: "logitech_ghub".into(),
            display_name: "Logitech G HUB".into(),
            vendor: "Logitech".into(),
            process_names: vec!["lghub.exe".into(), "lghub_agent.exe".into()],
            service_names: vec![],
            severity: ConflictSeverity::MediumHidOverride,
            note: "G HUB can control lighting on Logitech G peripherals.".into(),
        },
        KnownConflictRule {
            id: "gigabyte_gcc".into(),
            display_name: "Gigabyte Control Center (GCC)".into(),
            vendor: "Gigabyte".into(),
            process_names: vec![
                "gcc.exe".into(),
                "gbtcloudmatrix.exe".into(),
                "rgbfusion.exe".into(),
            ],
            service_names: vec!["GBTGCCService".into()],
            severity: ConflictSeverity::MediumHidOverride,
            note: "Competes for Gigabyte ITE motherboard ARGB headers and RAM SMBus.".into(),
        },
        KnownConflictRule {
            id: "msi_center".into(),
            display_name: "MSI Center / Mystic Light".into(),
            vendor: "MSI".into(),
            process_names: vec!["ledkeeper2.exe".into(), "msi.centralserver.exe".into()],
            service_names: vec!["MSI_Central_Service".into(), "LightKeeperService".into()],
            severity: ConflictSeverity::HighSmbusRisk,
            note: "LEDKeeper2 continuously polls MSI GPU and motherboard LEDs.".into(),
        },
        KnownConflictRule {
            id: "asus_aura".into(),
            display_name: "ASUS Armoury Crate / Aura".into(),
            vendor: "ASUS".into(),
            process_names: vec![
                "lightingservice.exe".into(),
                "armourycrate.usersessionhelper.exe".into(),
            ],
            service_names: vec!["LightingService".into()],
            severity: ConflictSeverity::HighSmbusRisk,
            note: "LightingService writes to RAM SMBus without respecting global mutexes.".into(),
        },
        KnownConflictRule {
            id: "corsair_icue".into(),
            display_name: "Corsair iCUE".into(),
            vendor: "Corsair".into(),
            process_names: vec!["icue.exe".into(), "corsair.service.exe".into()],
            service_names: vec!["CorsairService".into()],
            severity: ConflictSeverity::MediumHidOverride,
            note: "Tip: Use 'Yield Device' if you still want iCUE to manage an AIO LCD screen."
                .into(),
        },
        KnownConflictRule {
            id: "razer_synapse".into(),
            display_name: "Razer Synapse / Chroma".into(),
            vendor: "Razer".into(),
            process_names: vec![
                "razer synapse 3.exe".into(),
                "razercentral.exe".into(),
                "rzsdkservice.exe".into(),
            ],
            service_names: vec!["Razer Chroma SDK Service".into()],
            severity: ConflictSeverity::MediumHidOverride,
            note: "Holds exclusive hooks on Razer USB HID peripherals.".into(),
        },
        KnownConflictRule {
            id: "nzxt_cam".into(),
            display_name: "NZXT CAM".into(),
            vendor: "NZXT".into(),
            process_names: vec!["nzxt cam.exe".into()],
            service_names: vec![],
            severity: ConflictSeverity::MediumHidOverride,
            note: "Overrides NZXT USB fan/RGB hubs.".into(),
        },
        KnownConflictRule {
            id: "signalrgb".into(),
            display_name: "SignalRGB".into(),
            vendor: "WhirlwindFX".into(),
            process_names: vec![
                "signalrgb.exe".into(),
                "signalrgbservice.exe".into(),
                "signalrgblauncher.exe".into(),
            ],
            service_names: vec!["SignalRgb.Service".into()],
            severity: ConflictSeverity::UnifiedController,
            note: "Another unified RGB engine is running and will contend for GPU/HID/SMBus LEDs."
                .into(),
        },
        KnownConflictRule {
            id: "openrgb".into(),
            display_name: "OpenRGB".into(),
            vendor: "OpenRGB".into(),
            process_names: vec!["openrgb.exe".into()],
            service_names: vec![],
            severity: ConflictSeverity::UnifiedController,
            note: "Another unified RGB engine is running.".into(),
        },
        KnownConflictRule {
            id: "armoury_socket".into(),
            display_name: "ASUS Armoury Socket".into(),
            vendor: "ASUS".into(),
            process_names: vec![
                "armourysocketserver.exe".into(),
                "armourycrateservice.exe".into(),
            ],
            service_names: vec!["ArmouryCrateService".into()],
            severity: ConflictSeverity::MediumHidOverride,
            note: "Holds ASUS motherboard, GPU, and AURA USB controllers.".into(),
        },
        KnownConflictRule {
            id: "lianli_lconnect".into(),
            display_name: "Lian Li L-Connect".into(),
            vendor: "Lian Li".into(),
            process_names: vec![
                "l-connect 3.exe".into(),
                "l-connect.exe".into(),
                "lconnectservice.exe".into(),
            ],
            service_names: vec![],
            severity: ConflictSeverity::MediumHidOverride,
            note: "Claims Lian Li Uni Fan and Strimer USB HID controllers.".into(),
        },
        KnownConflictRule {
            id: "coolermaster_masterplus".into(),
            display_name: "Cooler Master MasterPlus+".into(),
            vendor: "Cooler Master".into(),
            process_names: vec!["masterplusapp.exe".into(), "masterplus.exe".into()],
            service_names: vec![],
            severity: ConflictSeverity::MediumHidOverride,
            note: "Claims Cooler Master ARGB hubs and peripherals.".into(),
        },
        KnownConflictRule {
            id: "roccat_swarm".into(),
            display_name: "ROCCAT / Turtle Beach Swarm".into(),
            vendor: "ROCCAT".into(),
            process_names: vec!["roccat_swarm.exe".into(), "swarm ii.exe".into()],
            service_names: vec![],
            severity: ConflictSeverity::MediumHidOverride,
            note: "Owns ROCCAT and Turtle Beach USB HID lighting.".into(),
        },
        KnownConflictRule {
            id: "predator_sense".into(),
            display_name: "Acer PredatorSense".into(),
            vendor: "Acer".into(),
            process_names: vec!["predatorsense.exe".into()],
            service_names: vec![],
            severity: ConflictSeverity::MediumHidOverride,
            note: "Controls Acer Predator chassis and keyboard lighting.".into(),
        },
        KnownConflictRule {
            id: "wooting_wootility".into(),
            display_name: "Wooting Wootility".into(),
            vendor: "Wooting".into(),
            process_names: vec!["wootility.exe".into()],
            service_names: vec![],
            severity: ConflictSeverity::MediumHidOverride,
            note: "Can overwrite direct RGB frames on Wooting keyboards.".into(),
        },
        KnownConflictRule {
            id: "hyte_nexus".into(),
            display_name: "HYTE Nexus".into(),
            vendor: "HYTE".into(),
            process_names: vec!["hytenexus.exe".into()],
            service_names: vec![],
            severity: ConflictSeverity::MediumHidOverride,
            note: "Controls HYTE Nexus hubs, strips, and Q60 coolers.".into(),
        },
    ]
}

/// Scan currently running OS processes against known RGB conflict rules.
pub fn scan_running_conflicts() -> Vec<DetectedConflict> {
    let mut sys = System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

    let rules = builtin_conflict_rules();
    let mut found = Vec::new();

    for rule in rules {
        let mut pids = Vec::new();
        let mut matched_name = String::new();

        for (pid, proc_info) in sys.processes() {
            let name = proc_info.name().to_string_lossy().to_lowercase();
            if rule.process_names.iter().any(|target| target == &name) {
                pids.push(pid.as_u32());
                if matched_name.is_empty() {
                    matched_name = name;
                }
            }
        }

        if !pids.is_empty() {
            found.push(DetectedConflict {
                rule,
                running_pids: pids,
                matched_process: matched_name,
            });
        }
    }

    found
}
