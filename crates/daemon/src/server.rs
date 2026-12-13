#[cfg(windows)]
pub async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let rig = std::sync::Arc::new(std::sync::Mutex::new(
        crate::commands::load_config().and_then(halo_devices::lighting::Lighting::discover),
    ));
    run_with(halo_core_types::ipc::PIPE, rig).await
}

/// Run the Named Pipe IPC server plus the 60 FPS render loop on `pipe_name`
/// with `rig`. Split out from [`run`] so integration tests can drive the
/// exact production code path on a throwaway pipe instance without touching
/// the production pipe name or real hardware.
#[cfg(windows)]
pub async fn run_with(
    pipe_name: &str,
    rig: std::sync::Arc<crate::commands::Rig>,
) -> Result<(), Box<dyn std::error::Error>> {
    use crate::commands;
    use halo_core_types::ipc::*;
    use tokio::{
        io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
        net::windows::named_pipe::ServerOptions,
        time::{timeout, Duration},
    };
    let mut options = ServerOptions::new();
    options
        .reject_remote_clients(true)
        .first_pipe_instance(true);
    let mut pipe = options.create(pipe_name)?;
    options.first_pipe_instance(false);
    if let Ok(mut s) = rig.lock() {
        if let Ok(r) = s.as_mut() {
            r.enable()
        }
    }
    // Windows sleep/resume power recovery: blackout on suspend, clean
    // re-discovery on resume. Message-only window, daemon-local.
    #[cfg(windows)]
    crate::power::start(rig.clone());

    let bg = rig.clone();
    let started = std::time::Instant::now();
    let (stop, done) = std::sync::mpsc::channel::<()>();
    let stopping = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let render_stop = stopping.clone();
    // Time-of-day scheduler + idle auto-blackout watcher. Both are pure,
    // testable state machines (crate::scheduler / crate::idle) driven by
    // lightweight background threads that share the render loop's stop flag.
    crate::idle::start(rig.clone(), stopping.clone());
    // Monitor Ambient Sync: DXGI Desktop Duplication capture worker feeding
    // `EffectSpec::AmbientScreen`. Runs only while that effect is selected.
    crate::ambient::start(rig.clone(), stopping.clone());
    let room = crate::room::Worker::start(
        rig.clone(),
        pipe_name == PIPE && std::env::var_os("HALO_IRO_FORCE_VIRTUAL_RIG").is_none(),
    )?;
    let sched_rig = rig.clone();
    let sched_stop = stopping.clone();
    std::thread::spawn(move || {
        let mut last_fired: Option<(u8, u8)> = None;
        while !sched_stop.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(500));
            if sched_stop.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            let Ok(cfg) = commands::load_config() else {
                continue;
            };
            if !cfg.schedule_enabled || cfg.schedule.is_empty() {
                continue;
            }
            let Some((hour, minute)) = crate::scheduler::local_time_hm() else {
                continue;
            };
            if let Some(rule) = crate::scheduler::due_rule(hour, minute, &cfg.schedule, last_fired)
            {
                last_fired = Some((hour, minute));
                if let Err(e) = commands::apply_profile(&sched_rig, rule.profile_name) {
                    eprintln!("scheduler: rule failed: {e}");
                }
            }
        }
    });
    let render = std::thread::spawn(move || {
        let period = Duration::from_nanos(1_000_000_000 / 60);
        loop {
            let frame = std::time::Instant::now();
            if render_stop.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            // Snapshot the frame plan under a brief lock only; hardware I/O
            // happens after the rig mutex is released.
            let plan = bg.lock().ok().and_then(|mut guard| {
                guard
                    .as_mut()
                    .ok()
                    .map(|r| r.tick(started.elapsed().as_secs_f64()))
            });
            if let Some(plan) = plan {
                let results = halo_devices::lighting::Lighting::write_plan(plan, &render_stop);
                if let Ok(mut guard) = bg.lock() {
                    if let Ok(r) = guard.as_mut() {
                        r.apply_outcomes(results);
                    }
                }
            }
            if !matches!(
                done.recv_timeout(period.saturating_sub(frame.elapsed())),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                break;
            }
        }
    });
    let mut handoff = false;
    loop {
        tokio::select! {v=pipe.connect()=>v?,_=tokio::signal::ctrl_c()=>break}
        let mut client = pipe;
        // Create the next server instance on the same pipe we serve, so
        // clients can reconnect while the current request is handled.
        pipe = options.create(pipe_name)?;
        let mut line = Vec::new();
        let read = timeout(
            Duration::from_secs(2),
            BufReader::new((&mut client).take(MAX_FRAME + 1)).read_until(b'\n', &mut line),
        )
        .await;
        if !matches!(read, Ok(Ok(_)))
            || line.len() as u64 > MAX_FRAME
            || line.last() != Some(&b'\n')
        {
            continue;
        }
        let req = serde_json::from_slice::<Request>(&line);
        let (mut id, mut quit) = (0, false);
        let reply = match req {
            Ok(req) if req.valid() => {
                id = req.id;
                handoff = req.method == "quit";
                quit = handoff || req.method == "reload_daemon";
                let response = match req.method.as_str() {
                    "room_connect" | "room_scan" | "room_status" | "room_test"
                    | "room_end_test" => room.handle(&req.method, &req.params),
                    "remove_ble_light" => {
                        let result = commands::dispatch(&rig, &req.method, &req.params);
                        if result.is_ok() {
                            room.removed(req.params["address"].as_str().unwrap_or_default());
                        }
                        result
                    }
                    _ => commands::dispatch(&rig, &req.method, &req.params),
                };
                match response {
                    Ok(v) => Reply::Result(v),
                    Err(message) => Reply::Error {
                        code: -32000,
                        message,
                    },
                }
            }
            Ok(req) => {
                id = req.id;
                Reply::Error {
                    code: -32600,
                    message: "Unsupported protocol version".into(),
                }
            }
            Err(e) => Reply::Error {
                code: -32700,
                message: e.to_string(),
            },
        };
        let mut msg = serde_json::to_vec(&Response {
            jsonrpc: "2.0".into(),
            id,
            reply,
        })?;
        msg.push(b'\n');
        let _ = timeout(Duration::from_secs(2), client.write_all(&msg)).await;
        if quit {
            // Stop normal frames before switching any controller to its onboard animation.
            stopping.store(true, std::sync::atomic::Ordering::Relaxed);
            break;
        }
    }
    drop(stop);
    let _ = render.join();
    room.shutdown(handoff);
    if handoff {
        // Detach first. No IPC, idle or power handler can race the final transfers.
        let retired = rig
            .lock()
            .ok()
            .and_then(|mut slot| std::mem::replace(&mut *slot, Err("Shutting down".into())).ok());
        if let Some(mut lighting) = retired {
            lighting.finish_quit()
        }
    }
    Ok(())
}
#[cfg(not(windows))]
pub async fn run() -> Result<(), Box<dyn std::error::Error>> {
    Err("Windows named pipes are required".into())
}
