//! OpenRGB-compatible CLI controller talking to the running `halo-iro-daemon`
//! Named Pipe IPC server (`\\.\pipe\halo-iro-ipc`).
#![forbid(unsafe_code)]

use halo_core_types::ipc::{Reply, Request, Response, PIPE};
use halo_core_types::{Color, EffectSpec, HaloConfig, SceneProfile};
use serde_json::{json, Value};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};

fn rpc(method: &str, params: Value) -> Result<Value, String> {
    let mut pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .open(PIPE)
        .map_err(|e| format!("Failed to connect to halo-iro daemon ({PIPE}): {e}"))?;
    let req = Request::new(1, method.to_string(), params);
    let mut payload = serde_json::to_vec(&req).map_err(|e| e.to_string())?;
    payload.push(b'\n');
    pipe.write_all(&payload).map_err(|e| e.to_string())?;
    pipe.flush().map_err(|e| e.to_string())?;

    let mut line = String::new();
    BufReader::new(pipe)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    let resp: Response = serde_json::from_str(line.trim_end()).map_err(|e| e.to_string())?;
    match resp.reply {
        Reply::Result(v) => Ok(v),
        Reply::Error { message, .. } => Err(message),
    }
}

fn parse_hex_color(s: &str) -> Result<Color, String> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return Err(format!("Expected 6-digit hex color, got '{s}'"));
    }
    let r = u8::from_str_radix(&h[0..2], 16).map_err(|e| e.to_string())?;
    let g = u8::from_str_radix(&h[2..4], 16).map_err(|e| e.to_string())?;
    let b = u8::from_str_radix(&h[4..6], 16).map_err(|e| e.to_string())?;
    Ok(Color::new(r, g, b))
}

fn build_effect(
    mode: &str,
    colors: &[Color],
    speed: f32,
    brightness: f32,
    cfg: &HaloConfig,
) -> Result<EffectSpec, String> {
    let primary = colors.first().copied().unwrap_or(cfg.primary_color);
    let secondary = colors.get(1).copied().unwrap_or(cfg.secondary_color);
    Ok(match mode.to_ascii_lowercase().as_str() {
        "halo-iro" | "haloiro" | "halo_iro" => EffectSpec::HaloIro {
            speed,
            brightness,
            density: 1.0,
            angle_deg: 0.0,
            palette: None,
        },
        "halo-iro-v2" | "halo_iro_v2" | "haloiro-v2" | "v2" => EffectSpec::HaloIroV2 {
            speed,
            brightness,
            density: 1.0,
            angle_deg: 0.0,
            palette: None,
        },
        "pastel" | "pastel-diffusion" | "pastel_diffusion" => EffectSpec::PastelDiffusion {
            speed,
            brightness,
            palette: None,
        },
        "static" | "direct" | "solid" | "static-color" => EffectSpec::StaticColor {
            color: primary,
            brightness,
        },
        "rainbow" | "rainbow-cycle" | "rainbow_cycle" => EffectSpec::RainbowCycle {
            speed,
            palette: None,
        },
        "wave" | "spectrum" | "spectrum-wave" | "spectrum_wave" => EffectSpec::SpectrumWave {
            density: 1.0,
            reverse: false,
            speed,
            angle_deg: 0.0,
            saturation: 1.0,
            brightness,
            palette: None,
        },
        "breathing" | "breathing-halo" | "breathing_halo" => EffectSpec::BreathingHalo {
            dual_color: colors.len() > 1,
            primary,
            secondary,
            speed,
            brightness,
        },
        "aurora" | "aurora-drift" | "aurora_drift" => EffectSpec::AuroraDrift {
            speed,
            palette: None,
        },
        "candle" | "warm-candle" | "warm_candle" => EffectSpec::WarmCandle {
            speed,
            palette: None,
        },
        "starlight" => EffectSpec::Starlight {
            speed,
            density: 1.0,
            brightness,
            palette: None,
        },
        "color-shift" | "color_shift" | "colorshift" => EffectSpec::ColorShift {
            speed,
            brightness,
            palette: None,
        },
        "ambient" | "screen" | "ambient-screen" => EffectSpec::AmbientScreen {
            speed,
            brightness,
            picture_mode: Default::default(),
            palette: None,
        },
        "neon-shift" | "neon_shift" | "neon" => EffectSpec::NeonShift {
            speed,
            brightness,
            palette: None,
        },
        "plasma" | "plasma-flow" | "plasma_flow" => EffectSpec::PlasmaFlow {
            speed,
            density: 1.0,
            brightness,
            palette: None,
        },
        "fire" | "fire-ember" | "fire_ember" | "ember" => EffectSpec::FireEmber {
            speed,
            brightness,
            palette: None,
        },
        "digital-rain" | "digital_rain" | "matrix" => EffectSpec::DigitalRain {
            speed,
            density: 1.0,
            brightness,
            palette: None,
        },
        "off" => EffectSpec::StaticColor {
            color: Color::BLACK,
            brightness: 0.0,
        },
        other => return Err(format!("Unknown mode '{other}'")),
    })
}

fn print_help() {
    println!(
        "halo-iro CLI (OpenRGB workflow compatible)
Usage: halo-iro-cli [OPTIONS]
  -l, --list-devices             List detected devices & channels
  -d, --device <index|id>        Target a specific device index or ID
  -z, --zone <index>             Target channel/zone index (default: all on device)
  -m, --mode <name>              Effect: halo-iro, halo-iro-v2, pastel, static, rainbow, wave,
                                 breathing, aurora, candle, starlight, color-shift, ambient,
                                 neon-shift, plasma, fire, digital-rain, off
  -c, --color <RRGGBB[,...]>     Hex color(s) e.g. F8B2DA or F8B2DA,A2D6FA
  -b, --brightness <0..100>      Global/zone brightness percent
  -s, --speed <0.1..3.0>         Effect speed multiplier
  -p, --profile <name>           Load saved profile by name
      --save-profile <name>      Save current scene as profile
      --delete-profile <name>    Delete profile by name
      --export-profile <name> <file>   Export profile JSON
      --import-profile <file>          Import halo-iro or OpenRGB profile
      --on / --off               Turn all controllable lighting on or black out
      --rescan                   Re-probe all RGB buses
      --server <on|off>          Toggle localhost OpenRGB SDK TCP server (127.0.0.1:6742)
      --diagnostics              Print daemon diagnostics JSON"
    );
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print_help();
        return Ok(());
    }

    let mut list_devices = false;
    let mut device_sel: Option<String> = None;
    let mut zone_sel: Option<usize> = None;
    let mut mode: Option<String> = None;
    let mut colors: Vec<Color> = Vec::new();
    let mut brightness: Option<f32> = None;
    let mut speed: Option<f32> = None;
    let mut apply_profile_name: Option<String> = None;
    let mut save_profile_name: Option<String> = None;
    let mut delete_profile_name: Option<String> = None;
    let mut export_args: Option<(String, String)> = None;
    let mut import_path: Option<String> = None;
    let mut power: Option<bool> = None;
    let mut rescan = false;
    let mut server_opt: Option<bool> = None;
    let mut diagnostics = false;

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let next = |idx: &mut usize, flag: &str| -> Result<String, String> {
            *idx += 1;
            args.get(*idx)
                .cloned()
                .ok_or_else(|| format!("Missing value for {flag}"))
        };
        match a {
            "-l" | "--list-devices" => list_devices = true,
            "-d" | "--device" => device_sel = Some(next(&mut i, a)?),
            "-z" | "--zone" => {
                zone_sel = Some(next(&mut i, a)?.parse().map_err(|_| "Invalid zone index")?);
            }
            "-m" | "--mode" => mode = Some(next(&mut i, a)?),
            "-c" | "--color" => {
                for part in next(&mut i, a)?.split(',') {
                    if !part.trim().is_empty() {
                        colors.push(parse_hex_color(part)?);
                    }
                }
            }
            "-b" | "--brightness" => {
                let pct: f32 = next(&mut i, a)?
                    .parse()
                    .map_err(|_| "Invalid brightness 0..100")?;
                brightness = Some((pct / 100.0).clamp(0.0, 1.0));
            }
            "-s" | "--speed" => {
                let spd: f32 = next(&mut i, a)?.parse().map_err(|_| "Invalid speed")?;
                speed = Some(spd.clamp(0.1, 3.0));
            }
            "-p" | "--profile" => apply_profile_name = Some(next(&mut i, a)?),
            "--save-profile" => save_profile_name = Some(next(&mut i, a)?),
            "--delete-profile" => delete_profile_name = Some(next(&mut i, a)?),
            "--export-profile" => {
                let name = next(&mut i, a)?;
                let path = next(&mut i, a)?;
                export_args = Some((name, path));
            }
            "--import-profile" => import_path = Some(next(&mut i, a)?),
            "--on" => power = Some(true),
            "--off" => power = Some(false),
            "--rescan" => rescan = true,
            "--server" => {
                let v = next(&mut i, a)?;
                server_opt = Some(matches!(
                    v.to_ascii_lowercase().as_str(),
                    "on" | "true" | "1"
                ));
            }
            "--diagnostics" => diagnostics = true,
            other => return Err(format!("Unknown argument '{other}' (try --help)")),
        }
        i += 1;
    }

    if rescan {
        let _ = rpc("rediscover_devices", json!({}))?;
        println!("Hardware rescan completed.");
    }
    if let Some(enabled) = server_opt {
        let _ = rpc("set_openrgb_sdk", json!({ "enabled": enabled }))?;
        println!(
            "OpenRGB SDK TCP server (127.0.0.1:6742): {}",
            if enabled { "enabled" } else { "disabled" }
        );
    }
    if let Some(on) = power {
        let _ = rpc("set_lights_on", json!({ "enabled": on }))?;
        println!("Lights {}", if on { "ON" } else { "OFF" });
    }
    if let Some(name) = apply_profile_name {
        let _ = rpc("apply_profile", json!({ "name": name }))?;
        println!("Applied profile '{name}'.");
    }
    if let Some((name, out_path)) = export_args {
        let exported = rpc("export_profile", json!({ "name": name }))?;
        let text = exported.as_str().ok_or("Unexpected export reply")?;
        let mut f = File::create(&out_path).map_err(|e| e.to_string())?;
        f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        println!("Exported profile '{name}' to {out_path}");
    }
    if let Some(in_path) = import_path {
        let text = std::fs::read_to_string(&in_path).map_err(|e| e.to_string())?;
        let _ = rpc("import_profile", json!({ "content": text, "apply": true }))?;
        println!("Imported & applied profile from {in_path}");
    }
    if let Some(name) = delete_profile_name {
        let _ = rpc("delete_profile", json!({ "name": name }))?;
        println!("Deleted profile '{name}'.");
    }

    if list_devices {
        let channels = rpc("get_channels", json!({}))?;
        let list = channels.as_array().ok_or("Invalid channel list")?;
        for (idx, ch) in list.iter().enumerate() {
            println!(
                "[{idx}] {} | ch={} leds={} bus={} | {}",
                ch["mapping"]["device_id"].as_str().unwrap_or("?"),
                ch["mapping"]["channel_index"].as_u64().unwrap_or(0),
                ch["mapping"]["led_count"].as_u64().unwrap_or(0),
                ch["mapping"]["bus"].as_str().unwrap_or("?"),
                ch["mapping"]["auto_nickname"]
                    .as_str()
                    .or_else(|| ch["mapping"]["hardware_label"].as_str())
                    .unwrap_or("")
            );
        }
    }

    if mode.is_some() || !colors.is_empty() || brightness.is_some() || speed.is_some() {
        let cfg_val = rpc("load_config", json!({}))?;
        let cfg: HaloConfig = serde_json::from_value(cfg_val).map_err(|e| e.to_string())?;
        if let Some(dev_target) = device_sel {
            let channels = rpc("get_channels", json!({}))?;
            let list = channels.as_array().ok_or("Invalid channel list")?;
            let target_idx = dev_target.parse::<usize>().ok();
            let eff = mode
                .as_deref()
                .map(|m| {
                    build_effect(
                        m,
                        &colors,
                        speed.unwrap_or(cfg.speed),
                        brightness.unwrap_or(cfg.brightness),
                        &cfg,
                    )
                })
                .transpose()?;
            let mut matched = 0usize;
            for (idx, ch) in list.iter().enumerate() {
                let dev_id = ch["mapping"]["device_id"].as_str().unwrap_or("");
                let ch_idx = ch["mapping"]["channel_index"].as_u64().unwrap_or(0) as usize;
                let matches_dev = target_idx.is_some_and(|n| n == idx)
                    || dev_id.eq_ignore_ascii_case(&dev_target);
                let matches_zone = zone_sel.is_none_or(|z| z == ch_idx);
                if matches_dev && matches_zone {
                    let key = HaloConfig::mapping_key(dev_id, ch_idx);
                    let mut ov = serde_json::Map::new();
                    if let Some(b) = brightness {
                        ov.insert("brightness_override".into(), json!(b));
                    }
                    if let Some(ref e) = eff {
                        ov.insert("effect_override".into(), serde_json::to_value(e).unwrap());
                    } else if let Some(&c) = colors.first() {
                        ov.insert("color_override".into(), serde_json::to_value(c).unwrap());
                    }
                    let _ = rpc("set_device_override", json!({ "key": key, "override": ov }))?;
                    matched += 1;
                }
            }
            if matched == 0 {
                return Err(format!("No channel matched device '{dev_target}'"));
            }
            println!("Updated {matched} channel(s).");
        } else {
            let eff = mode
                .as_deref()
                .map(|m| {
                    build_effect(
                        m,
                        &colors,
                        speed.unwrap_or(cfg.speed),
                        brightness.unwrap_or(cfg.brightness),
                        &cfg,
                    )
                })
                .transpose()?;
            if let Some(e) = eff {
                let _ = rpc("set_active_effect", json!({ "effect": e }))?;
            }
            if brightness.is_some() || speed.is_some() || !colors.is_empty() {
                let _ = rpc(
                    "set_globals",
                    json!({
                        "brightness": brightness.unwrap_or(cfg.brightness),
                        "speed": speed.unwrap_or(cfg.speed),
                        "primary": colors.first().copied().unwrap_or(cfg.primary_color),
                        "secondary": colors.get(1).copied().unwrap_or(cfg.secondary_color),
                    }),
                )?;
            }
            println!("Updated global lighting state.");
        }
    }

    if let Some(name) = save_profile_name {
        let cfg_val = rpc("load_config", json!({}))?;
        let cfg: HaloConfig = serde_json::from_value(cfg_val).map_err(|e| e.to_string())?;
        let profile = SceneProfile {
            name: name.clone(),
            effect: cfg.active_effect,
            brightness: cfg.brightness,
            speed: cfg.speed,
            primary_color: cfg.primary_color,
            secondary_color: cfg.secondary_color,
        };
        let _ = rpc("save_profile", json!({ "profile": profile }))?;
        println!("Saved profile '{name}'.");
    }

    if diagnostics {
        let diag = rpc("export_diagnostics", json!({}))?;
        println!("{}", serde_json::to_string_pretty(&diag).unwrap());
    }

    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}
