use halo_bus_hid::{enumerate_hid_devices, DiscoveredHidInterface};
use halo_bus_pawnio::{probe_status, PawnIoStatus};
use halo_conflict_guard::{scan_running_conflicts, DetectedConflict};
use halo_core_types::{ChannelMapping, Color, ConfigStore, EffectSpec, HaloConfig, SceneProfile};
use halo_devices::lighting::{Channel, Lighting};
use std::io;
use std::sync::Mutex;

pub fn rediscover(state: &Rig, c: HaloConfig) -> Result<(), String> {
    let old = {
        let mut rig = state.lock().map_err(|e| e.to_string())?;
        std::mem::replace(&mut *rig, Err("Refreshing hardware".into()))
    };
    if let Ok(mut old) = old {
        old.retire();
    }
    let mut next = Lighting::discover(c);
    if let Ok(r) = next.as_mut() {
        r.enable();
    }
    let result = next.as_ref().map(|_| ()).map_err(Clone::clone);
    *state.lock().map_err(|e| e.to_string())? = next;
    result
}
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
fn arg<T: DeserializeOwned>(p: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(p.get(key).ok_or_else(|| format!("Missing {key}"))?.clone())
        .map_err(|e| e.to_string())
}
pub fn dispatch(r: &Rig, method: &str, p: &Value) -> Result<Value, String> {
    Ok(match method {
        "set_room" | "remove_ble_light" | "set_ble_hidden" => {
            let cfg = if method == "set_room" {
                let room: halo_core_types::room::Room = arg(p, "room")?;
                room.validate()?;
                change_config(|c| {
                    c.room = room;
                    Ok(())
                })?
            } else {
                let address: String = arg(p, "address")?;
                let hidden = if method == "set_ble_hidden" {
                    Some(arg::<bool>(p, "hidden")?)
                } else {
                    None
                };
                change_config(|c| {
                    let found = match hidden {
                        Some(value) => c.room.set_hidden(&address, value),
                        None => c.room.remove_light(&address),
                    };
                    if !found {
                        return Err(io::Error::other("Unknown Bluetooth light"));
                    }
                    Ok(())
                })?
            };
            with_rig(r, |s| {
                s.config.room = cfg.room.clone();
                Ok(())
            })?;
            json!(cfg)
        }
        "set_experimental_devices" => {
            let enabled: bool = arg(p, "enabled")?;
            let cfg = change_config(|cfg| {
                cfg.experimental_devices = enabled;
                Ok(())
            })?;
            rediscover(r, cfg.clone())?;
            json!(cfg)
        }
        "load_config" => json!(load_config()?),
        "ram_diagnostics" => with_rig(r, |s| Ok(json!(s.ram_diagnostics)))?,
        "gpu_diagnostics" => with_rig(r, |s| Ok(json!(s.gpu_diagnostics)))?,
        "set_prompt_admin" | "set_keep_hardware_animating_on_quit" => json!(with_rig(r, |s| {
            let value: bool = arg(p, "enabled")?;
            let c = change_config(|c| {
                if method == "set_prompt_admin" {
                    c.prompt_admin_on_launch = value;
                } else {
                    c.keep_hardware_animating_on_quit = value;
                }
                Ok(())
            })?;
            s.apply(c.clone());
            Ok(c)
        })?),
        "lighting_error" => with_rig(r, |s| Ok(json!(s.error)))?,
        "get_channels" => json!(get_channels(r)?),
        "lights_on" => json!(with_rig(r, |s| Ok(s.lights_on()))?),
        "identify_channel" => {
            let key: String = arg(p, "channel_id")?;
            with_rig(r, |rig| {
                let ch = rig.channel(&key)?;
                rig.start(ch.mapping.device_id.clone(), ch.mapping.channel_index)
            })?;
            Value::Null
        }
        "set_device_hidden" => {
            let key: String = arg(p, "channel_id")?;
            let hidden: bool = arg(p, "hidden")?;
            json!(with_rig(r, |rig| {
                let mut initial = rig.channel(&key)?.mapping.clone();
                initial.sync_mode = None;
                let c = change_config(|c| {
                    c.mappings.entry(key).or_insert(initial).hidden = hidden;
                    Ok(())
                })?;
                rig.stop();
                rig.apply(c.clone());
                Ok(c)
            })?)
        }
        "reset_device_defaults" => json!(with_rig(r, |rig| {
            let key: String = arg(p, "channel_id")?;
            rig.channel(&key)?;
            let c = change_config(|cfg| {
                cfg.reset_device_defaults(&key);
                Ok(())
            })?;
            rig.stop();
            rig.apply(c.clone());
            Ok(c)
        })?),
        "reset_all_defaults" => {
            let rerun: bool = arg(p, "rerun_setup")?;
            let c = change_config(|cfg| {
                cfg.reset_all_defaults(rerun);
                Ok(())
            })?;
            // Drop any previously opted-in or yielded hardware outside the render lock.
            rediscover(r, c.clone())?;
            json!(c)
        }
        "reset_device_layout" => json!(with_rig(r, |rig| {
            let key: String = arg(p, "channel_id")?;
            let c = change_config(|c| rig.reset_channel(c, &key))?;
            rig.apply(c.clone());
            Ok(c)
        })?),
        "complete_onboarding" | "reset_layout" => json!(with_rig(r, |rig| {
            let c = change_config(|c| {
                if method == "reset_layout" {
                    rig.reset_layout(c);
                } else {
                    c.onboarding_completed = true;
                }
                Ok(())
            })?;
            rig.stop();
            rig.apply(c.clone());
            Ok(c)
        })?),
        "next_profile" => {
            let c = load_config()?;
            if c.profiles.is_empty() {
                return Ok(json!(c));
            }
            let i = c
                .profiles
                .iter()
                .position(|v| Some(&v.name) == c.active_profile.as_ref())
                .map_or(0, |i| (i + 1) % c.profiles.len());
            json!(apply_profile(r, c.profiles[i].name.clone())?)
        }
        "get_preview" => with_rig(r, |s| {
            let (t, scale, colors) = s.preview();
            Ok(
                json!({"t":t,"rate":s.config.speed,"scale":scale,"colors":colors,"bands":s.audio,"grid":s.preview_field()}),
            )
        })?,
        "get_static_colors" => with_rig(r, |s| Ok(json!(s.static_colors())))?,
        "get_conflicts" => json!(get_conflicts()),
        "get_hid_devices" => json!(get_hid_devices()?),
        "unavailable_lamps" => json!(unavailable_lamps(r)?),
        "export_report" => json!(export_report()?),
        "export_diagnostics" => json!(export_diagnostics(r)?),
        "install_pawnio" => {
            install_pawnio()?;
            Value::Null
        }
        "open_lighting_settings" => {
            open_lighting_settings()?;
            Value::Null
        }
        "get_pawnio_status" => json!(get_pawnio_status(load_config()?.pawnio_opt_in)),
        "get_pawnio_modules" => json!(get_pawnio_modules()),
        "fetch_pawnio_modules" => {
            fetch_pawnio_modules()?;
            Value::Null
        }
        "set_pawnio_opt_in" => json!(set_pawnio_opt_in(r, arg(p, "enabled")?)?),
        "start_identify" => {
            start_identify(r, arg(p, "deviceId")?, arg(p, "channelIndex")?)?;
            Value::Null
        }
        "set_calibrate_led_count" => {
            set_calibrate_led_count(
                r,
                arg(p, "deviceId")?,
                arg(p, "channelIndex")?,
                arg(p, "count")?,
            )?;
            Value::Null
        }
        "stop_identify" => {
            stop_identify(r)?;
            Value::Null
        }
        "update_channel_mapping" => json!(update_channel_mapping(r, arg(p, "mapping")?)?),
        "set_active_effect" => json!(set_active_effect(r, arg(p, "effect")?)?),
        "set_globals" => json!(set_globals(
            r,
            arg(p, "brightness")?,
            arg(p, "speed")?,
            arg(p, "primary")?,
            arg(p, "secondary")?,
        )?),
        "apply_quick_preset" => {
            let profile: SceneProfile = arg(p, "profile")?;
            if matches!(profile.effect, EffectSpec::CustomLeds { .. }) {
                return Err("Paint belongs to a device".into());
            }
            let cfg = change_config(|c| {
                c.active_effect = profile.effect;
                c.primary_color = profile.primary_color;
                c.secondary_color = profile.secondary_color;
                c.brightness = profile.brightness;
                c.speed = profile.speed;
                c.active_profile = None;
                c.clamp_globals();
                Ok(())
            })?;
            with_rig(r, |s| {
                s.apply(cfg.clone());
                Ok(())
            })?;
            json!(cfg)
        }
        "save_profile" => json!(save_profile(r, arg(p, "profile")?)?),
        "apply_profile" => json!(apply_profile(r, arg(p, "name")?)?),
        "delete_profile" => json!(delete_profile(r, arg(p, "name")?)?),
        "save_config" => {
            let c = save_config(arg(p, "config")?, arg(p, "expected")?)?;
            rediscover(r, c.clone())?;
            json!(c)
        }
        "toggle" => json!(with_rig(r, |s| s.toggle())?),
        "next_effect" => {
            let c = load_config()?;
            let e = match c.active_effect {
                EffectSpec::PastelDiffusion { .. } => EffectSpec::SpectrumWave {
                    speed: 1.0,
                    density: 1.0,
                    reverse: false,
                    angle_deg: 0.0,
                    saturation: 1.0,
                    brightness: 1.0,
                },
                EffectSpec::SpectrumWave { .. } => EffectSpec::RainbowCycle { speed: 1.0 },
                EffectSpec::RainbowCycle { .. } => EffectSpec::SolidColor,
                _ => EffectSpec::default(),
            };
            json!(set_active_effect(r, e)?)
        }
        "conflict_policy" => {
            let id: String = arg(p, "id")?;
            let action: halo_conflict_guard::ConflictPolicy = arg(p, "policy")?;
            let pair: Option<String> = arg(p, "pair")?;
            if let Some(ref pair) = pair {
                let all = get_hid_devices()?;
                if !all
                    .iter()
                    .any(|d| format!("{:04x}:{:04x}", d.vendor_id, d.product_id) == *pair)
                {
                    return Err("Select a connected VID/PID".into());
                }
            }
            halo_conflict_guard::apply_policy_with(
                &id,
                action,
                pair.as_deref(),
                close_processes_gracefully,
            )?;
            let c = change_config(|c| {
                c.conflict_policies.insert(
                    id,
                    serde_json::to_value(action)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_string(),
                );
                if let Some(pair) = pair {
                    c.yielded_vid_pids.retain(|i| i != &pair);
                    if action == halo_conflict_guard::ConflictPolicy::YieldDevice {
                        c.yielded_vid_pids.push(pair);
                    }
                }
                Ok(())
            })?;
            rediscover(r, c.clone())?;
            json!(c)
        }
        "get_schedule" => {
            let c = load_config()?;
            json!({ "enabled": c.schedule_enabled, "rules": c.schedule })
        }
        "set_schedule" => {
            let enabled = p.get("enabled").and_then(Value::as_bool).unwrap_or(false);
            let rules: Vec<halo_core_types::ScheduleRule> =
                serde_json::from_value(p.get("rules").cloned().unwrap_or(Value::Array(Vec::new())))
                    .map_err(|e| e.to_string())?;
            let c = change_config(|c| {
                c.schedule_enabled = enabled;
                c.schedule = rules;
                Ok(())
            })?;
            let _ = with_rig(r, |rig| {
                rig.apply(c.clone());
                Ok(Value::Null)
            });
            json!(c)
        }
        "set_idle_timeout" => {
            let minutes = p.get("minutes").and_then(Value::as_u64).map(|v| v as u32);
            let c = change_config(|c| {
                c.idle_timeout_minutes = minutes;
                Ok(())
            })?;
            json!(c)
        }
        "set_device_override" => {
            let key = p
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing key".to_string())?
                .to_string();
            let ov: Option<halo_core_types::DeviceOverride> = match p.get("override") {
                None | Some(Value::Null) => None,
                Some(v) => serde_json::from_value(v.clone()).map_err(|e| e.to_string())?,
            };
            if let Some(EffectSpec::CustomLeds { per_led_colors }) =
                ov.as_ref().and_then(|o| o.effect_override.as_ref())
            {
                let max = with_rig(r, |rig| Ok(rig.channel(&key)?.max_led_count))?;
                if per_led_colors.len() > max {
                    return Err("Too many colors for this output".into());
                }
            }
            let c = change_config(|c| {
                match ov {
                    Some(mut o) => {
                        // A sync-mode-only edit leaves any existing scene overrides intact.
                        if let Some(fields) = p["override"].as_object() {
                            if let Some(old) = c.device_overrides.get(&key) {
                                if !fields.contains_key("sync_mode") {
                                    o.sync_mode = old.sync_mode;
                                }
                                if !fields.contains_key("color_override") {
                                    o.color_override = old.color_override;
                                }
                                if !fields.contains_key("brightness_override") {
                                    o.brightness_override = old.brightness_override;
                                }
                                if !fields.contains_key("effect_override") {
                                    o.effect_override = old.effect_override.clone();
                                }
                            }
                        }
                        c.device_overrides.insert(key, o);
                    }
                    None => {
                        c.device_overrides.remove(&key);
                    }
                }
                Ok(())
            })?;
            // Editing a mode must not turn lights back on during blackout.
            with_rig(r, |rig| {
                rig.apply(c.clone());
                Ok(())
            })?;
            json!(c)
        }
        "quit" | "reload_daemon" => Value::Null,
        _ => return Err(format!("Unknown IPC method {method}")),
    })
}
pub type Rig = Mutex<Result<Lighting, String>>;

fn with_rig<T>(
    state: &Rig,
    f: impl FnOnce(&mut Lighting) -> Result<T, String>,
) -> Result<T, String> {
    let mut locked = state.lock().map_err(|e| e.to_string())?;
    let rig = locked.as_mut().map_err(|e| e.clone())?;
    f(rig)
}

fn get_channels(state: &Rig) -> Result<Vec<Channel>, String> {
    with_rig(state, |r| Ok(r.channels.clone()))
}

fn start_identify(state: &Rig, device_id: String, channel_index: usize) -> Result<(), String> {
    with_rig(state, |r| r.start(device_id, channel_index))
}

fn set_calibrate_led_count(
    state: &Rig,
    device_id: String,
    channel_index: usize,
    count: usize,
) -> Result<(), String> {
    with_rig(state, |r| r.calibrate(&device_id, channel_index, count))
}

fn stop_identify(state: &Rig) -> Result<(), String> {
    with_rig(state, |r| {
        r.stop();
        Ok(())
    })
}

fn set_active_effect(state: &Rig, effect: EffectSpec) -> Result<HaloConfig, String> {
    if matches!(effect, EffectSpec::CustomLeds { .. }) {
        return Err("Select a device to paint".into());
    }
    with_rig(state, |r| {
        let c = change_config(|c| {
            c.active_effect = effect;
            Ok(())
        })?;
        r.apply(c.clone());
        Ok(c)
    })
}

/// Update the global brightness / speed / tint scalars live and persist.
fn set_globals(
    state: &Rig,
    brightness: f32,
    speed: f32,
    primary: Color,
    secondary: Color,
) -> Result<HaloConfig, String> {
    with_rig(state, |r| {
        let c = change_config(|c| {
            c.brightness = brightness;
            c.speed = speed;
            c.primary_color = primary;
            c.secondary_color = secondary;
            if let EffectSpec::BreathingHalo {
                primary: a,
                secondary: b,
                ..
            } = &mut c.active_effect
            {
                *a = primary;
                *b = secondary;
            }
            c.clamp_globals();
            Ok(())
        })?;
        r.apply(c.clone());
        Ok(c)
    })
}

/// Persist (or replace) a scene profile, apply it to the live renderer and
/// return the fresh config so the UI stays in sync.
fn save_profile(state: &Rig, profile: SceneProfile) -> Result<HaloConfig, String> {
    if matches!(profile.effect, EffectSpec::CustomLeds { .. }) {
        return Err("Paint belongs to a device".into());
    }
    if profile.name.trim().is_empty() {
        return Err("Profile name is required".into());
    }
    let c = change_config(|c| {
        c.clamp_globals();
        match c
            .profiles
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(profile.name.trim()))
        {
            Some(existing) => *existing = profile,
            None => c.profiles.push(profile),
        }
        Ok(())
    })?;
    with_rig(state, |r| {
        r.apply(c.clone());
        Ok(c)
    })
}

/// Apply a saved profile's effect, palette, brightness and speed live.
pub fn apply_profile(state: &Rig, name: String) -> Result<HaloConfig, String> {
    let c = change_config(|c| {
        let profile = c
            .profiles
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| io::Error::other(format!("Unknown profile {name}")))?;
        c.active_effect = profile.effect.clone();
        c.brightness = profile.brightness;
        c.speed = profile.speed;
        c.primary_color = profile.primary_color;
        c.secondary_color = profile.secondary_color;
        c.active_profile = Some(profile.name.clone());
        c.clamp_globals();
        Ok(())
    })?;
    with_rig(state, |r| {
        r.apply(c.clone());
        Ok(c)
    })
}

/// Remove a profile by name; clears `active_profile` when it was the active one.
fn delete_profile(state: &Rig, name: String) -> Result<HaloConfig, String> {
    let c = change_config(|c| {
        let before = c.profiles.len();
        c.profiles
            .retain(|p| !p.name.eq_ignore_ascii_case(name.trim()));
        if c.profiles.len() == before {
            return Err(io::Error::other(format!("Unknown profile {name}")));
        }
        if c.active_profile
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case(name.trim()))
        {
            c.active_profile = c.profiles.first().map(|p| p.name.clone());
        }
        Ok(())
    })?;
    with_rig(state, |r| {
        r.apply(c.clone());
        Ok(c)
    })
}

fn unavailable_lamps(state: &Rig) -> Result<Vec<String>, String> {
    with_rig(state, |r| Ok(r.unavailable_lamps()))
}

fn open_lighting_settings() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:personalization-lighting")
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn export_report() -> Result<String, String> {
    let all = get_hid_devices()?;
    let path = std::path::PathBuf::from(std::env::var_os("APPDATA").ok_or("APPDATA unavailable")?)
        .join("halo-iro");
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    let path = path.join("hardware-report.json");
    let report = serde_json::json!({"os":std::env::consts::OS,"arch":std::env::consts::ARCH,
        "nvapi_driver_present":halo_bus_nvapi::NvApiBridge::is_driver_present(),"pawnio":probe_status(load_config()?.pawnio_opt_in),
        "detected_conflicts":scan_running_conflicts(),"all_hid_interface_count":all.len(),
        "known_lighting_hid_interfaces":all.iter().filter(|d|d.known_lighting_family.is_some()).collect::<Vec<_>>(),"all_hid_interfaces":all});
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// One-stop sanitized diagnostics snapshot for the UI: app version, current
/// config (including per-device overrides), detected channels, PawnIO
/// readiness, and the latest hardware write outcomes.
fn export_diagnostics(r: &Rig) -> Result<Value, String> {
    let config = load_config()?;
    let (channels, recent_writes, lighting_error) = match r.lock() {
        Ok(guard) => match guard.as_ref() {
            Ok(light) => (
                light.channels.clone(),
                light.recent_writes(),
                light.error.clone(),
            ),
            Err(e) => (Vec::new(), Vec::new(), Some(e.clone())),
        },
        Err(e) => (Vec::new(), Vec::new(), Some(e.to_string())),
    };
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "config": config,
        "channels": channels,
        "pawnio": probe_status(config.pawnio_opt_in),
        "ram_diagnostics":with_rig(r,|s|Ok(s.ram_diagnostics.clone())).unwrap_or_default(),
        "gpu_diagnostics": with_rig(r,|s|Ok(s.gpu_diagnostics.clone())).unwrap_or_default(),
        "recent_writes": recent_writes,
        "lighting_error": lighting_error,
    }))
}

fn get_hid_devices() -> Result<Vec<DiscoveredHidInterface>, String> {
    let mut list = enumerate_hid_devices().map_err(|e| e.to_string())?;
    for h in &mut list {
        if let Some(name) = halo_devices::registry::hid(
            h.vendor_id,
            h.product_id,
            h.interface_number,
            h.usage_page,
            h.usage,
        ) {
            h.known_lighting_family = Some(name.into());
        }
    }
    Ok(list)
}

fn get_conflicts() -> Vec<DetectedConflict> {
    scan_running_conflicts()
}

fn install_pawnio() -> Result<(), String> {
    if !load_config()?.pawnio_opt_in {
        return Err("Enable PawnIO first".into());
    }
    std::process::Command::new("winget.exe")
        .args(["install", "--id", "namazso.PawnIO", "--exact"])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn get_pawnio_status(opted_in: bool) -> PawnIoStatus {
    probe_status(opted_in)
}

/// True when the user has enabled PawnIO opt-in in the saved config.
pub fn pawnio_opt_in_enabled() -> bool {
    load_config().map(|c| c.pawnio_opt_in).unwrap_or(false)
}

fn get_pawnio_modules() -> Value {
    let status = halo_bus_pawnio::module_status();
    json!({
        "ready": status.ready,
        "dir": status.dir.display().to_string(),
        "missing": status.missing,
    })
}

fn fetch_pawnio_modules() -> Result<(), String> {
    if !load_config()?.pawnio_opt_in {
        return Err("Enable PawnIO before downloading modules".into());
    }
    halo_bus_pawnio::ensure_modules(true).map_err(|e| e.to_string())
}

pub fn load_config() -> Result<HaloConfig, String> {
    ConfigStore::from_appdata()
        .and_then(|store| store.load())
        .map_err(|e| e.to_string())
}

fn change_config(
    change: impl FnOnce(&mut HaloConfig) -> io::Result<()>,
) -> Result<HaloConfig, String> {
    ConfigStore::from_appdata()
        .and_then(|store| store.update(change))
        .map_err(|e| e.to_string())
}

fn save_config(config: HaloConfig, expected: HaloConfig) -> Result<HaloConfig, String> {
    change_config(|current| {
        if *current != expected {
            return Err(io::Error::other(
                "Settings changed in another window. Reload and try again.",
            ));
        }
        *current = config;
        Ok(())
    })
}

fn update_channel_mapping(state: &Rig, mut mapping: ChannelMapping) -> Result<HaloConfig, String> {
    with_rig(state, |r| {
        let ch = r
            .channels
            .iter()
            .find(|c| {
                c.mapping.device_id == mapping.device_id
                    && c.mapping.channel_index == mapping.channel_index
            })
            .ok_or("Unknown channel")?;
        if !(0.0..=1.0).contains(&mapping.position.x)
            || !(0.0..=1.0).contains(&mapping.position.y)
            || !(0.1..=5.0).contains(&mapping.scale)
            || !(-360.0..=360.0).contains(&mapping.rotation_deg)
        {
            return Err("Invalid canvas transform".into());
        }
        if ch.resizable && !mapping.led_count_calibrated {
            mapping.led_count = ch.auto_count(mapping.category);
        }
        if !(1..=ch.max_led_count).contains(&mapping.led_count)
            || (!ch.resizable && mapping.led_count != ch.mapping.led_count)
        {
            return Err("Invalid LED count".into());
        }
        let c = change_config(|config| {
            let key = HaloConfig::mapping_key(&mapping.device_id, mapping.channel_index);
            config.mappings.insert(key, mapping);
            Ok(())
        })?;
        r.apply(c.clone());
        Ok(c)
    })
}

fn set_pawnio_opt_in(state: &Rig, enabled: bool) -> Result<HaloConfig, String> {
    let c = change_config(|config| {
        config.pawnio_opt_in = enabled;
        Ok(())
    })?;
    rediscover(state, c.clone())?;
    Ok(c)
}

#[cfg(windows)]
fn close_processes_gracefully(pids: &[u32]) -> Result<(), String> {
    use windows::core::BOOL;
    use windows::Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, WPARAM},
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
        UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
    };

    struct Target<'a> {
        pids: &'a [u32],
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let target = unsafe { &*(lparam.0 as *const Target<'_>) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if target.pids.contains(&pid) {
            let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        BOOL(1)
    }

    let target = Target { pids };
    let _ = unsafe {
        EnumWindows(
            Some(enum_proc),
            LPARAM(&target as *const Target<'_> as isize),
        )
    };
    for &pid in pids {
        if let Ok(handle) = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
            unsafe {
                WaitForSingleObject(handle, 1500);
                let _ = CloseHandle(handle);
            }
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn close_processes_gracefully(_pids: &[u32]) -> Result<(), String> {
    Ok(())
}
