//! End-to-end Named Pipe IPC test for the halo-iro daemon.
//!
//! Spins up the real server loop (`server::run_with`) on a per-run pipe
//! instance and drives it with the exact versioned NDJSON/JSON-RPC protocol
//! the Tauri UI speaks: connect, list devices/state, change effect, move a
//! canvas mapping, start/stop identify & calibrate, toggle lights, protocol
//! error paths, and clean shutdown.
//!
//! Runs hermetically against the virtual test bench: `APPDATA` is redirected
//! into a temp directory and `HALO_IRO_FORCE_VIRTUAL_RIG` skips all bus I/O,
//! so no physical RGB hardware is required.

#![cfg(windows)]

use halo_core_types::ipc::{Reply, Request, Response, MAX_FRAME};
use halo_core_types::HaloConfig;
use halo_devices::lighting::Lighting;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::ClientOptions;

// Both servers redirect process-wide APPDATA. Keep each server's entire
// lifetime inside the lock so its peer cannot replace or remove its config.
static TEST_CONFIG: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Send one versioned JSON-RPC request over a fresh pipe connection.
async fn rpc(pipe: &str, id: u64, method: &str, params: Value) -> Result<Value, String> {
    rpc_raw(pipe, Request::new(id, method.to_string(), params)).await
}

/// Send a hand-crafted envelope (for protocol-version error tests).
async fn rpc_raw(pipe: &str, request: Request) -> Result<Value, String> {
    let mut msg = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
    msg.push(b'\n');
    assert!(msg.len() as u64 <= MAX_FRAME);
    let id = request.id;
    for _ in 0..200 {
        let mut client = match ClientOptions::new().open(pipe) {
            Ok(client) => client,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                // Server may be mid-rotation between pipe instances.
                tokio::time::sleep(Duration::from_millis(25)).await;
                continue;
            }
            Err(err) => return Err(err.to_string()),
        };
        let reply = tokio::time::timeout(Duration::from_secs(20), async {
            client.write_all(&msg).await.map_err(|e| e.to_string())?;
            let mut line = Vec::new();
            BufReader::new(client.take(MAX_FRAME + 1))
                .read_until(b'\n', &mut line)
                .await
                .map_err(|e| e.to_string())?;
            assert_eq!(line.last(), Some(&b'\n'), "response was truncated");
            let response: Response = serde_json::from_slice(&line).map_err(|e| e.to_string())?;
            assert_eq!(response.jsonrpc, "2.0");
            assert_eq!(response.id, id);
            match response.reply {
                Reply::Result(value) => Ok(value),
                Reply::Error { code, message } => Err(format!("{code}: {message}")),
            }
        })
        .await
        .map_err(|_| "daemon timed out waiting for reply".to_string())??;
        return Ok(reply);
    }
    Err("daemon pipe never became ready".to_string())
}

/// Geometry fields (`scale`, `rotation_deg`, `Point2D`) are `f32` in the
/// wire structs, so JSON round-trips are not bit-exact (e.g. `1.4_f32`
/// serializes as `1.399999976158142`). Compare with a small tolerance.
fn assert_close_json(actual: &Value, expected: f64) {
    let got = actual
        .as_f64()
        .unwrap_or_else(|| panic!("expected a JSON number, got {actual}"));
    assert!(
        (got - expected).abs() < 1e-5,
        "expected ~{expected}, got {got}"
    );
}

#[tokio::test]
async fn named_pipe_ipc_end_to_end() {
    // Hermetic sandbox: keep the test away from the real user config and the
    // real hardware so it can run anywhere, including CI.
    let _config = TEST_CONFIG.lock().await;
    let appdata = std::env::temp_dir().join(format!("halo-iro-ipc-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&appdata).unwrap();
    std::env::set_var("APPDATA", &appdata);
    std::env::set_var("HALO_IRO_FORCE_VIRTUAL_RIG", "1");

    let pipe = format!(r"\\.\pipe\halo-iro-ipc-e2e-{}", std::process::id());
    let rig: Arc<halo_iro_daemon::commands::Rig> = Arc::new(Mutex::new(
        Lighting::discover(HaloConfig::default()).map_err(|e| e.to_string()),
    ));
    let server_pipe = pipe.clone();
    let server = tokio::spawn(async move {
        halo_iro_daemon::server::run_with(&server_pipe, rig)
            .await
            .map_err(|e| e.to_string())
    });
    // Surface an early daemon startup failure instead of a generic timeout.
    tokio::time::sleep(Duration::from_millis(300)).await;
    if server.is_finished() {
        panic!(
            "daemon server exited before serving: {:?}",
            server.await.unwrap()
        );
    }

    // -- connect + list devices & state ---------------------------------------
    let config = rpc(&pipe, 1, "load_config", json!({})).await.unwrap();
    assert_eq!(config["target_fps"], 60);
    assert_eq!(config["pawnio_opt_in"], false);
    assert_eq!(config["active_effect"]["kind"], "halo_iro");

    // Factory presets stay out of exports; calibration-only imports preserve the scene.
    let exported = rpc(&pipe, 600, "export_settings", json!({})).await.unwrap();
    assert_eq!(exported["profiles"], json!([]));
    assert!(exported["settings"].get("profiles").is_none());
    let imported = rpc(
        &pipe,
        601,
        "import_settings",
        json!({
            "profiles": null, "settings": null, "replace": false,
            "color_calibrations": {"ble::TRANSFER_TEST": {"r": 0.5, "g": 0.8, "b": 1.0}}
        }),
    )
    .await
    .unwrap();
    assert_eq!(imported["active_effect"], config["active_effect"]);
    assert_close_json(
        &imported["color_calibrations"]["ble::TRANSFER_TEST"]["r"],
        0.5,
    );
    let exported = rpc(&pipe, 602, "export_settings", json!({})).await.unwrap();
    assert_close_json(
        &exported["color_calibrations"]["ble::TRANSFER_TEST"]["r"],
        0.5,
    );
    assert!(rpc(
        &pipe,
        603,
        "import_settings",
        json!({
            "profiles": null, "settings": null, "replace": false,
            "color_calibrations": {"ble::TRANSFER_TEST": {"r": 2.0, "g": 0.8, "b": 1.0}}
        })
    )
    .await
    .is_err());
    // Clean the test calibration before continuing the hardware/room scenarios.
    rpc(
        &pipe,
        604,
        "import_settings",
        json!({
            "profiles": null, "settings": null, "replace": true,
            "color_calibrations": {}
        }),
    )
    .await
    .unwrap();

    // Hidden strips retain their settings. Forgetting a strip also updates the persisted groups.
    let address = "AABBCCDDEE01";
    let other = "AABBCCDDEE02";
    rpc(&pipe,501,"set_room",json!({"room":{"strips":[{"address":address,"connect":true,"name":"Desk"},{"address":other}],
        "groups":[{"name":"All","members":[address,other]},{"name":"Desk","members":[address]}]}})).await.unwrap();
    for hidden in [true, false] {
        let result = rpc(
            &pipe,
            502,
            "set_ble_hidden",
            json!({"address":address,"hidden":hidden}),
        )
        .await
        .unwrap();
        let light = &result["room"]["strips"][0];
        assert_eq!(light["hidden"], hidden);
        assert_eq!(light["connect"], false);
        assert_eq!(light["name"], "Desk");
        let saved = rpc(&pipe, 503, "load_config", json!({})).await.unwrap();
        assert_eq!(saved["room"], result["room"]);
    }
    let result = rpc(&pipe, 504, "remove_ble_light", json!({"address":address}))
        .await
        .unwrap();
    let saved = rpc(&pipe, 505, "load_config", json!({})).await.unwrap();
    assert_eq!(saved["room"], result["room"]);
    assert_eq!(saved["room"]["strips"].as_array().unwrap().len(), 1);
    assert_eq!(saved["room"]["groups"][0]["members"], json!([other]));
    assert_eq!(saved["room"]["groups"][1]["members"], json!([]));
    assert!(
        rpc(&pipe, 506, "remove_ble_light", json!({"address":address}))
            .await
            .is_err()
    );
    rpc(&pipe, 507, "set_room", json!({"room":{}}))
        .await
        .unwrap();

    let channels = rpc(&pipe, 2, "get_channels", json!({})).await.unwrap();
    let channels = channels.as_array().expect("get_channels returns an array");
    assert!(
        !channels.is_empty(),
        "virtual test bench should expose channels"
    );
    let keyboard = "virtual::drunkdeer-a75";
    let key = HaloConfig::mapping_key(keyboard, 0);
    let channel = |list: &Value| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|ch| ch["device_id"] == keyboard)
            .unwrap()
            .clone()
    };
    let initial = channel(&json!(channels));
    let cfg = rpc(&pipe, 190, "load_config", json!({})).await.unwrap();
    assert_eq!(cfg["keep_hardware_animating_on_quit"], true);
    for enabled in [false, true] {
        rpc(
            &pipe,
            191,
            "set_keep_hardware_animating_on_quit",
            json!({"enabled":enabled}),
        )
        .await
        .unwrap();
        assert_eq!(
            rpc(&pipe, 192, "load_config", json!({})).await.unwrap()
                ["keep_hardware_animating_on_quit"],
            enabled
        );
    }
    let paint = json!({"kind":"custom_leds","per_led_colors":[{"r":14,"g":52,"b":193},{"r":40,"g":12,"b":216}]});
    rpc(
        &pipe,
        193,
        "set_device_override",
        json!({"key":key,"override":{"effect_override":paint,"color_override":null}}),
    )
    .await
    .unwrap();
    let config = rpc(&pipe, 194, "load_config", json!({})).await.unwrap();
    assert_eq!(config["device_overrides"][&key]["effect_override"], paint);
    let excess = vec![json!({"r":0,"g":0,"b":0}); 83];
    assert!(rpc(&pipe,195,"set_device_override",json!({"key":key,"override":{"effect_override":{"kind":"custom_leds","per_led_colors":excess}}})).await.is_err());
    assert_eq!(initial["default_sync_mode"], "static_only");
    assert_eq!(initial["sync_mode"], "static_only");
    assert!(channels
        .iter()
        .filter(|ch| ch["device_id"] != keyboard)
        .all(|ch| ch["sync_mode"] == "full_dynamic"));
    rpc(
        &pipe,
        101,
        "set_device_override",
        json!({"key":key,"override":{"brightness_override":0.5}}),
    )
    .await
    .unwrap();
    for mode in ["full_dynamic", "static_only"] {
        let changed = rpc(
            &pipe,
            102,
            "set_device_override",
            json!({"key":key,"override":{"sync_mode":mode}}),
        )
        .await
        .unwrap();
        assert_eq!(
            changed["device_overrides"][&key]["brightness_override"],
            0.5
        );
        let reloaded = rpc(&pipe, 103, "load_config", json!({})).await.unwrap();
        assert_eq!(reloaded["device_overrides"][&key]["sync_mode"], mode);
        assert_eq!(reloaded["device_overrides"][&key]["effect_override"], paint);
        let live = rpc(&pipe, 104, "get_channels", json!({})).await.unwrap();
        assert_eq!(channel(&live)["sync_mode"], mode);
    }
    rpc(
        &pipe,
        105,
        "set_device_override",
        json!({"key":key,"override":null}),
    )
    .await
    .unwrap();
    rpc(&pipe, 3, "get_hid_devices", json!({})).await.unwrap();
    rpc(&pipe, 4, "get_conflicts", json!({})).await.unwrap();
    rpc(&pipe, 5, "get_pawnio_status", json!({ "optedIn": false }))
        .await
        .unwrap();
    rpc(&pipe, 6, "unavailable_lamps", json!({})).await.unwrap();

    // -- change effect (must persist into the sandboxed config.toml) ----------
    rpc(&pipe, 110, "identify_channel", json!({"channel_id":key}))
        .await
        .unwrap();
    for hidden in [true, false] {
        rpc(
            &pipe,
            111,
            "set_device_hidden",
            json!({"channel_id":key,"hidden":hidden}),
        )
        .await
        .unwrap();
        let live = rpc(&pipe, 112, "get_channels", json!({})).await.unwrap();
        assert_eq!(channel(&live)["hidden"], hidden);
        let stored = rpc(&pipe, 113, "load_config", json!({})).await.unwrap();
        assert_eq!(stored["mappings"][&key]["hidden"], hidden);
    }
    rpc(&pipe, 114, "complete_onboarding", json!({}))
        .await
        .unwrap();
    assert_eq!(
        rpc(&pipe, 115, "load_config", json!({})).await.unwrap()["onboarding_completed"],
        true
    );
    let music = json!({"kind":"music","mode":"bass_pulse","color_style":"primary_secondary","sensitivity":1.5});
    rpc(&pipe, 119, "set_active_effect", json!({"effect":music}))
        .await
        .unwrap();
    assert_eq!(
        rpc(&pipe, 120, "load_config", json!({})).await.unwrap()["active_effect"],
        music
    );
    assert_eq!(
        rpc(&pipe, 123, "get_preview", json!({})).await.unwrap()["bands"]
            .as_array()
            .unwrap()
            .len(),
        8
    );
    let rainbow = json!({"kind":"rainbow_cycle","speed":1.0});
    rpc(&pipe, 121, "set_active_effect", json!({"effect": rainbow}))
        .await
        .unwrap();
    let reloaded = rpc(&pipe, 122, "load_config", json!({})).await.unwrap();
    assert_eq!(reloaded["active_effect"], rainbow);
    let updated = rpc(
        &pipe,
        7,
        "set_active_effect",
        json!({ "effect": {
            "kind": "static_color",
            "color": { "r": 200, "g": 191, "b": 224 },
            "brightness": 0.9,
        } }),
    )
    .await
    .unwrap();
    assert_eq!(updated["active_effect"]["kind"], "static_color");
    let saved = std::fs::read_to_string(appdata.join("halo-iro").join("config.toml")).unwrap();
    assert!(
        saved.contains("static_color"),
        "effect change was not persisted to config.toml"
    );

    // -- canvas mapping: drag position + scale + rotation ----------------------
    let target = channels
        .iter()
        .find(|c| c["resizable"] == json!(true))
        .expect("virtual bench should expose a resizable ARGB channel");
    let device_id = target["device_id"].as_str().unwrap().to_string();
    let channel_index = target["channel_index"].as_u64().unwrap();
    rpc(
        &pipe,
        8,
        "update_channel_mapping",
        json!({ "mapping": {
            "device_id": device_id,
            "channel_index": channel_index,
            "nickname": "E2E Drag Test",
            "template": target["template"],
            "led_count": target["led_count"],
            "mirrored_copies": target["mirrored_copies"],
            "position": { "x": 0.42, "y": 0.58 },
            "scale": 1.4,
            "rotation_deg": 30.0,
            "enabled": true,
        } }),
    )
    .await
    .unwrap();
    let channels_after = rpc(&pipe, 9, "get_channels", json!({})).await.unwrap();
    let moved = channels_after
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["device_id"] == json!(device_id) && c["channel_index"] == json!(channel_index))
        .expect("updated channel should still be listed");
    assert_eq!(moved["nickname"], "E2E Drag Test");
    assert_close_json(&moved["scale"], 1.4);
    assert_close_json(&moved["rotation_deg"], 30.0);
    assert_close_json(&moved["position"]["x"], 0.42);
    assert_close_json(&moved["position"]["y"], 0.58);

    let id = HaloConfig::mapping_key(&device_id, channel_index as usize);
    let reset = rpc(&pipe, 123, "reset_device_layout", json!({"channel_id":id}))
        .await
        .unwrap();
    let restored = &reset["mappings"][&id];
    assert_eq!(restored["nickname"], "E2E Drag Test");
    assert_eq!(restored["position"], target["position"]);
    assert_close_json(&restored["scale"], target["scale"].as_f64().unwrap());
    assert_close_json(&restored["rotation_deg"], 0.0);

    // -- identify & live LED-count calibration ----------------------------------
    rpc(
        &pipe,
        10,
        "start_identify",
        json!({ "deviceId": device_id, "channelIndex": channel_index }),
    )
    .await
    .unwrap();
    rpc(
        &pipe,
        11,
        "set_calibrate_led_count",
        json!({ "deviceId": device_id, "channelIndex": channel_index, "count": 5 }),
    )
    .await
    .unwrap();
    rpc(&pipe, 12, "stop_identify", json!({})).await.unwrap();

    // -- toggle lights (daemon starts enabled, so first toggle turns them off) --
    assert_eq!(
        rpc(&pipe, 13, "toggle", json!({})).await.unwrap(),
        json!(false)
    );
    let before = rpc(&pipe, 116, "load_config", json!({})).await.unwrap();
    let after = rpc(&pipe, 117, "next_profile", json!({})).await.unwrap();
    assert_ne!(before["active_profile"], after["active_profile"]);
    assert_eq!(
        rpc(&pipe, 118, "lights_on", json!({})).await.unwrap(),
        false
    );
    assert_eq!(
        rpc(&pipe, 14, "toggle", json!({})).await.unwrap(),
        json!(true)
    );

    // Auto category selection, manual calibration, and restoring Auto.
    let mut mapping = restored.clone();
    mapping["auto_nickname"] = target["auto_nickname"].clone();
    for (category, manual, count, expected) in [
        ("led_strip", false, 12, 30),
        ("case_fans", true, 17, 17),
        ("aio_cooler", false, 17, 16),
    ] {
        mapping["category"] = json!(category);
        mapping["led_count_calibrated"] = json!(manual);
        mapping["led_count"] = json!(count);
        let result = rpc(
            &pipe,
            124,
            "update_channel_mapping",
            json!({"mapping":mapping}),
        )
        .await
        .unwrap();
        assert_eq!(result["mappings"][&id]["led_count"], expected);
    }
    rpc(
        &pipe,
        125,
        "set_device_override",
        json!({"key":id,"override":{"sync_mode":"static_only","brightness_override":0.4}}),
    )
    .await
    .unwrap();
    let reset = rpc(
        &pipe,
        126,
        "reset_device_defaults",
        json!({"channel_id":id}),
    )
    .await
    .unwrap();
    assert!(reset["device_overrides"].get(&id).is_none());
    assert!(reset["mappings"].get(&id).is_none());
    let live = rpc(&pipe, 127, "get_channels", json!({})).await.unwrap();
    assert_eq!(
        live.as_array()
            .unwrap()
            .iter()
            .find(|ch| ch["channel_id"] == id)
            .unwrap(),
        target
    );
    rpc(
        &pipe,
        128,
        "set_device_hidden",
        json!({"channel_id":key,"hidden":true}),
    )
    .await
    .unwrap();
    for rerun in [false, true] {
        let fresh = rpc(
            &pipe,
            129,
            "reset_all_defaults",
            json!({"rerun_setup":rerun}),
        )
        .await
        .unwrap();
        assert_eq!(fresh["onboarding_completed"], !rerun);
        assert_eq!(fresh["mappings"], json!({}));
        assert_eq!(fresh["device_overrides"], json!({}));
        assert_eq!(
            fresh,
            rpc(&pipe, 130, "load_config", json!({})).await.unwrap()
        );
        let live = rpc(&pipe, 131, "get_channels", json!({})).await.unwrap();
        assert_eq!(channel(&live), initial);
    }
    // -- protocol error paths ----------------------------------------------------
    let unknown = rpc(&pipe, 15, "definitely_not_a_method", json!({}))
        .await
        .unwrap_err();
    assert!(
        unknown.contains("Unknown IPC method"),
        "unexpected error: {unknown}"
    );
    let stale = rpc_raw(
        &pipe,
        Request {
            jsonrpc: "2.0".into(),
            version: 99,
            id: 16,
            method: "toggle".into(),
            params: json!({}),
        },
    )
    .await
    .unwrap_err();
    assert!(
        stale.contains("Unsupported protocol version"),
        "unexpected error: {stale}"
    );

    // -- per-device lock blocks mutations until unlocked -------------------------
    let first_ch = rpc(&pipe, 18, "get_channels", json!({}))
        .await
        .unwrap()
        .as_array()
        .unwrap()[0]
        .clone();
    let lock_key = format!(
        "{}::{}",
        first_ch["device_id"].as_str().unwrap(),
        first_ch["channel_index"].as_u64().unwrap()
    );
    let locked_cfg = rpc(
        &pipe,
        19,
        "set_device_locked",
        json!({"channel_id": &lock_key, "locked": true}),
    )
    .await
    .unwrap();
    assert_eq!(locked_cfg["mappings"][&lock_key]["locked"], true);
    assert!(rpc(
        &pipe,
        20,
        "set_device_override",
        json!({"key": &lock_key, "override": {"brightness_override": 0.25}}),
    )
    .await
    .is_err());
    let mut moved = first_ch.clone();
    moved["locked"] = json!(true);
    moved["position"] = json!({"x": 0.9, "y": 0.9});
    assert!(rpc(
        &pipe,
        21,
        "update_channel_mapping",
        json!({"mapping": moved}),
    )
    .await
    .is_err());
    assert!(rpc(
        &pipe,
        22,
        "set_device_hidden",
        json!({"channel_id": &lock_key, "hidden": true}),
    )
    .await
    .is_err());
    assert!(rpc(
        &pipe,
        23,
        "reset_device_layout",
        json!({"channel_id": &lock_key}),
    )
    .await
    .is_err());
    assert!(rpc(
        &pipe,
        24,
        "reset_device_defaults",
        json!({"channel_id": &lock_key}),
    )
    .await
    .is_err());
    let unlocked_cfg = rpc(
        &pipe,
        25,
        "set_device_locked",
        json!({"channel_id": &lock_key, "locked": false}),
    )
    .await
    .unwrap();
    assert_eq!(unlocked_cfg["mappings"][&lock_key]["locked"], false);
    rpc(
        &pipe,
        26,
        "set_device_override",
        json!({"key": &lock_key, "override": {"brightness_override": 0.5}}),
    )
    .await
    .unwrap();
    rpc(
        &pipe,
        27,
        "reset_device_defaults",
        json!({"channel_id": &lock_key}),
    )
    .await
    .unwrap();

    // Editing a custom scene must preserve all stops and never reassign its
    // identity to another preset when the edited one is removed.
    let profile = json!({
        "name": "Palette round trip",
        "effect": {"kind":"neon_shift","speed":0.85,"brightness":0.95,
            "palette":[{"r":4,"g":18,"b":68},{"r":255,"g":120,"b":68},{"r":128,"g":255,"b":42}]},
        "primary_color":{"r":4,"g":18,"b":68},
        "secondary_color":{"r":255,"g":120,"b":68},
        "brightness":0.75,"speed":1.0
    });
    let saved = rpc(
        &pipe,
        611,
        "save_and_apply_profile",
        json!({"profile":profile}),
    )
    .await
    .unwrap();
    assert_eq!(saved["active_profile"], profile["name"]);
    let reloaded = rpc(&pipe, 612, "load_config", json!({})).await.unwrap();
    assert_eq!(
        reloaded["active_effect"]["palette"],
        profile["effect"]["palette"]
    );
    let exported = rpc(&pipe, 613, "export_settings", json!({})).await.unwrap();
    assert!(exported["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["name"] == profile["name"]
            && item["effect"]["palette"] == profile["effect"]["palette"]));
    let deleted = rpc(
        &pipe,
        614,
        "delete_profile",
        json!({"name":profile["name"]}),
    )
    .await
    .unwrap();
    assert!(deleted["active_profile"].is_null());

    // -- clean shutdown -----------------------------------------------------------
    rpc(&pipe, 17, "quit", json!({})).await.unwrap();
    assert!(
        server.await.expect("server task panicked").is_ok(),
        "daemon server exited with an error"
    );

    // Once the daemon exits, the pipe must stop accepting connections.
    let mut gone = false;
    for _ in 0..40 {
        match ClientOptions::new().open(&pipe) {
            Ok(mut client) => {
                let _ = client.write_all(b"\n").await;
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            Err(_) => {
                gone = true;
                break;
            }
        }
    }
    assert!(gone, "daemon pipe is still listening after quit");

    let _ = std::fs::remove_dir_all(&appdata);
}

#[tokio::test]
async fn export_diagnostics_returns_sanitized_snapshot() {
    let _config = TEST_CONFIG.lock().await;
    let appdata = std::env::temp_dir().join(format!("halo-iro-ipc-diag-{}", std::process::id()));
    std::fs::create_dir_all(&appdata).unwrap();
    std::env::set_var("APPDATA", &appdata);
    std::env::set_var("HALO_IRO_FORCE_VIRTUAL_RIG", "1");

    let pipe = format!(r"\\.\pipe\halo-iro-ipc-diag-{}", std::process::id());
    let rig: Arc<halo_iro_daemon::commands::Rig> = Arc::new(Mutex::new(
        Lighting::discover(HaloConfig::default()).map_err(|e| e.to_string()),
    ));
    let server_pipe = pipe.clone();
    let server = tokio::spawn(async move {
        halo_iro_daemon::server::run_with(&server_pipe, rig)
            .await
            .map_err(|e| e.to_string())
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    if server.is_finished() {
        panic!("daemon server exited early: {:?}", server.await.unwrap());
    }

    let diag = rpc(&pipe, 1, "export_diagnostics", json!({}))
        .await
        .unwrap();
    assert!(diag["version"].as_str().is_some(), "missing version");
    assert_eq!(diag["config"]["active_effect"]["kind"], "halo_iro");
    assert!(diag["config"]["device_overrides"].is_object());
    assert!(diag["channels"].is_array());
    assert!(diag["pawnio"]["driver_installed"].is_boolean());
    assert!(diag["recent_writes"].is_array());

    let before = rpc(&pipe, 2, "load_config", json!({})).await.unwrap();
    assert_eq!(before["auto_updates"], true);
    assert_eq!(before["beta_updates"], false);
    rpc(&pipe, 3, "set_auto_updates", json!({"enabled":false}))
        .await
        .unwrap();
    rpc(&pipe, 4, "set_beta_updates", json!({"enabled":true}))
        .await
        .unwrap();
    rpc(&pipe, 5, "reload_daemon", json!({})).await.unwrap();
    server.await.unwrap().unwrap();
    let saved = halo_core_types::ConfigStore::from_appdata()
        .unwrap()
        .load()
        .unwrap();
    assert!(!saved.auto_updates && saved.beta_updates);
    std::fs::remove_dir_all(&appdata).unwrap();
}
