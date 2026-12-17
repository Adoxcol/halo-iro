//! Dedicated Bluetooth and output meter thread.
#![forbid(unsafe_code)]
use crate::commands::Rig;
use halo_bus_ble::{Action, Manager, Status, Target};
use halo_bus_nvapi::playback::{with_meter, Meter};
use halo_core_types::{
    room::{Order, Protocol, RoomEffect, Strip},
    Color, ColorCalibration, EffectSpec,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
struct Trial {
    start: Instant,
    protocol: Protocol,
    color: Option<Color>,
}
static RESUMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn resumed() {
    RESUMED.store(true, std::sync::atomic::Ordering::Release);
}

// A discovery probe is volatile. Protocol::Auto keeps the strip write-free
// until a compatible GATT connection is confirmed and saved by the UI.
struct Probe {
    random: bool,
    started: Instant,
}
enum Request {
    Probe(String, bool),
    Removed(String),
    Scan,
    Cancel(String),
    Test(String, Trial),
    Stop(bool),
}
pub struct Worker {
    tx: mpsc::Sender<Request>,
    status: Arc<Mutex<Status>>,
    thread: thread::JoinHandle<()>,
}
impl Worker {
    pub fn start(rig: Arc<Rig>, live: bool) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::channel(32);
        let status = Arc::new(Mutex::new(Status::default()));
        let shared = status.clone();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let thread = thread::Builder::new()
            .name("room-lights".into())
            .spawn(move || {
                if !live {
                    return;
                }
                let errors = shared.clone();
                if with_meter(|meter| {
                    tokio::task::LocalSet::new().block_on(&rt, run(rig, rx, shared, meter));
                })
                .is_err()
                {
                    errors.lock().unwrap().scan_error =
                        Some("Bluetooth initialization failed".into());
                }
            })?;
        Ok(Self { tx, status, thread })
    }
    pub fn removed(&self, address: &str) {
        let _ = self.tx.try_send(Request::Removed(address.into()));
    }
    pub fn handle(&self, method: &str, args: &Value) -> Result<Value, String> {
        let req = match method {
            "room_scan" => Request::Scan,
            "room_connect" => {
                let address = args["address"].as_str().ok_or("Select a light")?;
                let state = self.status.lock().unwrap();
                let beacon = state
                    .nearby
                    .get(address)
                    .ok_or("Scan again to find this light")?;
                Request::Probe(address.to_owned(), beacon.random)
            }
            "room_end_test" => {
                Request::Cancel(args["address"].as_str().ok_or("Select a strip")?.into())
            }
            "room_test" => {
                let addr = args["address"].as_str().ok_or("Select a strip")?;
                if !self
                    .status
                    .lock()
                    .unwrap()
                    .links
                    .get(addr)
                    .is_some_and(|v| v == "Connected")
                {
                    return Err("Connect the strip first".into());
                }
                let protocol = match args["protocol"].as_str() {
                    Some("elk") => Protocol::Elk,
                    Some("triones") => Protocol::Triones,
                    _ => return Err("Select a protocol".into()),
                };
                let color = match args["test"].as_str() {
                    Some("blink") => None,
                    Some("red") => Some(Color::new(180, 0, 0)),
                    Some("green") => Some(Color::new(0, 180, 0)),
                    Some("blue") => Some(Color::new(0, 0, 180)),
                    _ => return Err("Unknown test".into()),
                };
                Request::Test(
                    addr.into(),
                    Trial {
                        start: Instant::now(),
                        protocol,
                        color,
                    },
                )
            }
            _ => return Ok(json!(self.status.lock().unwrap().clone())),
        };
        self.tx
            .try_send(req)
            .map_err(|_| "Bluetooth controls unavailable. Try again.".to_owned())?;
        Ok(json!(true))
    }
    pub fn shutdown(self, handoff: bool) {
        let _ = self.tx.try_send(Request::Stop(handoff));
        drop(self.tx);
        let _ = self.thread.join();
    }
}
struct Scene {
    minute: u16,
    level: f32,
    time: f32,
    ambient: Option<Color>,
    volume: f32,
    on_quit: Option<Action>,
}
impl Scene {
    fn standalone(&self, s: &Strip) -> Color {
        use RoomEffect::*;
        let speed = s.speed;
        let phase = self.time * speed;
        let sample = |effect| halo_effect_engine::sample_effect(s.position, &effect, self.time);
        match s.effect {
            Solid => s.color,
            Night => s.color.scale(0.08),
            Music => s.color.scale(0.04 + self.volume * 0.96),
            Ambient => self.ambient.unwrap_or(s.color),
            Spectrum => Color::from_hsv((phase * 16.).rem_euclid(360.), 0.93, 1.),
            Sunset => Color::new(255, 105, 24)
                .lerp(Color::new(102, 29, 122), 0.5 - 0.5 * (phase * 0.18).cos()),
            Candle => sample(EffectSpec::WarmCandle {
                speed,
                palette: None,
            }),
            Breathing => sample(EffectSpec::BreathingHalo {
                dual_color: false,
                primary: s.color,
                secondary: s.color,
                speed,
                brightness: 1.,
            }),
        }
    }
    fn render(
        &self,
        s: &Strip,
        pc: Option<Color>,
        cal: Option<ColorCalibration>,
        test: Option<&Trial>,
    ) -> Target {
        let mut power = self.level > 0. && s.power && s.scheduled_on(self.minute);
        let mut color = pc
            .unwrap_or_else(|| self.standalone(s))
            .scale(s.brightness * self.level);
        if let Some(cal) = cal {
            color = cal.apply(color);
        }
        let mut protocol = s.protocol;
        let mut order = s.order;
        let mut handoff = if !s.keep_animating || !power || s.brightness == 0. {
            None
        } else if s.sync {
            self.on_quit
        } else {
            match s.effect {
                RoomEffect::Spectrum | RoomEffect::Sunset => Some(Action::Cycle),
                RoomEffect::Breathing | RoomEffect::Candle => Some(Action::Breathe),
                _ => None,
            }
        };
        if let Some(test) = test {
            let ms = test.start.elapsed().as_millis();
            order = Order::Rgb;
            protocol = test.protocol;
            power = self.level > 0. && (test.color.is_some() || ms < 2000);
            color = test.color.unwrap_or_else(|| {
                if ms % 1000 < 600 {
                    Color::new(145, 145, 145)
                } else {
                    Color::new(0, 0, 0)
                }
            });
            handoff = None;
        }
        Target {
            address: s.address.clone(),
            random: s.random,
            order,
            protocol,
            color,
            power,
            handoff,
        }
    }
}
async fn run(
    rig: Arc<Rig>,
    mut rx: mpsc::Receiver<Request>,
    status: Arc<Mutex<Status>>,
    meter: &mut Meter,
) {
    let mut manager = Manager::default();
    let mut probes = HashMap::<String, Probe>::new();
    let mut tests = HashMap::<String, Trial>::new();

    let mut audio = tokio::time::interval(Duration::from_millis(16));
    audio.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut tick = tokio::time::interval(Duration::from_millis(125));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let start = Instant::now();
    loop {
        tokio::select! {
            req = rx.recv() => match req {
                None => return,
                Some(Request::Stop(handoff)) => {
                    manager.shutdown(handoff).await;
                    return;
                }
                Some(Request::Scan) => manager.scan(),
                Some(Request::Probe(address,random))=>{
                    probes.insert(address,Probe{random,started:Instant::now()});
                }
                Some(Request::Removed(address))=>{
                    probes.remove(&address);
                    tests.remove(&address);
                    manager.disconnect(&address);
                    if !manager.status().scanning{manager.scan();}
                }
                Some(Request::Cancel(addr))=>{tests.remove(&addr);}
                Some(Request::Test(addr, test)) => { tests.insert(addr, test); }
            },
            _ = audio.tick() => {
                let active={
                    let Ok(slot)=rig.try_lock() else {continue};
                    let Ok(l)=slot.as_ref() else {continue};
                    matches!(
                        l.config.active_effect,
                        EffectSpec::Music { .. }
                            | EffectSpec::CustomLeds {
                                animation: halo_core_types::CustomAnimationMode::MusicReactive,
                                ..
                            }
                    ) || l.config.device_overrides.values().any(|o| {
                        matches!(
                            o.effect_override,
                            Some(EffectSpec::Music { .. })
                                | Some(EffectSpec::CustomLeds {
                                    animation: halo_core_types::CustomAnimationMode::MusicReactive,
                                    ..
                                })
                        )
                    }) || l.config.room.strips.iter().any(|s| {
                        s.connect && !s.hidden && !s.sync && s.effect == RoomEffect::Music && s.power
                    })
                };
                let levels=if active{meter.sample()}else{meter.reset();[0.;8]};
                if let Ok(mut slot)=rig.try_lock(){
                    if let Ok(l)=slot.as_mut(){l.audio=levels;}
                }
                continue;
            }
            _ = tick.tick() => {}
        }
        if RESUMED.swap(false, std::sync::atomic::Ordering::AcqRel) {
            // Invalidate cached GATT handles and backoff delays after sleep.
            manager.update(Vec::new());
            meter.reset();
            tests.clear();
            probes.clear();
        }
        *status.lock().unwrap() = manager.status();
        let minute = crate::scheduler::local_time_hm().map_or(0, |(h, m)| h as u16 * 60 + m as u16);
        // Sample scene memory only. Drop the lock before touching any driver.
        let (scene, strips) = {
            let Ok(slot) = rig.try_lock() else { continue };
            let Ok(l) = slot.as_ref() else { continue };
            let on_quit = if !l.config.keep_hardware_animating_on_quit || l.config.brightness == 0.
            {
                None
            } else {
                match l.config.active_effect {
                    EffectSpec::BreathingHalo { .. } | EffectSpec::WarmCandle { .. } => {
                        Some(Action::Breathe)
                    }
                    EffectSpec::SpectrumWave { .. }
                    | EffectSpec::RainbowCycle { .. }
                    | EffectSpec::AuroraDrift { .. }
                    | EffectSpec::HaloIro { .. }
                    | EffectSpec::HaloIroV2 { .. }
                    | EffectSpec::Starlight { .. }
                    | EffectSpec::ColorShift { .. }
                    | EffectSpec::PastelDiffusion { .. } => Some(Action::Cycle),
                    _ => None,
                }
            };
            probes.retain(|id, p| {
                p.started.elapsed() < Duration::from_secs(18)
                    && !l.config.room.strips.iter().any(|s| s.address == *id)
            });
            let cal_preview = l.calibration_preview();
            let inputs = l
                .config
                .room
                .strips
                .iter()
                .filter(|s| s.connect && !s.hidden)
                .map(|s| {
                    let cal = l
                        .config
                        .color_calibrations
                        .get(&format!("ble::{}", s.address))
                        .copied();
                    let sample = cal_preview.or_else(|| {
                        s.sync
                            .then(|| l.room_sample(s.spatial.then_some(s.position)))
                    });
                    (s.clone(), sample, cal)
                })
                .collect::<Vec<_>>();
            (
                Scene {
                    minute,
                    level: l.room_level(),
                    ambient: l.room_ambient(),
                    on_quit,
                    volume: l.audio.into_iter().fold(0., f32::max),
                    time: start.elapsed().as_secs_f32(),
                },
                inputs,
            )
        };
        tests.retain(|addr, t| {
            t.start.elapsed().as_millis() < if t.color.is_some() { 5500 } else { 2600 }
                && strips.iter().any(|(s, _, _)| &s.address == addr)
        });
        let mut targets: Vec<_> = strips
            .iter()
            .map(|(s, c, cal)| scene.render(s, *c, *cal, tests.get(&s.address)))
            .collect();
        targets.extend(probes.iter().map(|(address, p)| Target {
            address: address.clone(),
            random: p.random,
            protocol: Protocol::Auto,
            order: Order::Rgb,
            power: false,
            color: Color::BLACK,
            handoff: None,
        }));
        manager.update(targets);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pc_sync_respects_dim_schedule_lock_and_quit() {
        let mut s = Strip {
            sync: true,
            brightness: 0.5,
            ..Default::default()
        };
        let mut scene = Scene {
            level: 0.5,
            minute: 100,
            ambient: None,
            volume: 0.,
            time: 0.,
            on_quit: Some(Action::Cycle),
        };
        let t = scene.render(&s, Some(Color::new(200, 100, 0)), None, None);
        assert_eq!(t.color, Color::new(50, 25, 0));
        assert_eq!(t.handoff, Some(Action::Cycle));
        let cal_t = scene.render(
            &s,
            Some(Color::new(200, 100, 200)),
            Some(ColorCalibration {
                r: 1.0,
                g: 0.8,
                b: 0.5,
            }),
            None,
        );
        assert_eq!(cal_t.color, Color::new(50, 20, 25));
        s.schedule = true;
        assert!(!scene.render(&s, None, None, None).power);
        s.schedule = false;
        scene.level = 0.;
        assert!(!scene.render(&s, None, None, None).power);
        assert_eq!(scene.render(&s, None, None, None).handoff, None);
    }
}
