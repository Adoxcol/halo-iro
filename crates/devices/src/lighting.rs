use crate::{
    drunkdeer_a75::DrunkDeerA75Driver, gigabyte_ite::GigabyteIteDriver,
    virtual_rig::build_virtual_test_bench,
};
use halo_core_types::{ChannelInfo, DeviceBus, DeviceCategory as Category, DeviceDescriptor};
use halo_core_types::{
    ChannelMapping, Color, DeviceSyncMode, DeviceTemplate, HaloConfig, IdentifySession, Point2D,
    RgbDevice,
};
use halo_effect_engine::{CanvasRenderer, ScreenGrid};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

struct DeviceBank {
    handles: Mutex<Vec<Box<dyn RgbDevice>>>,
    revision: AtomicU64,
}

pub struct RenderPlan {
    bank: Arc<DeviceBank>,
    revision: u64,
    writes: Vec<PlannedWrite>,
    blackout: bool,
}

struct PlannedWrite {
    static_only: bool,
    key: String,
    device_id: String,
    channel: usize,
    frame: Option<Vec<Color>>,
}

impl RenderPlan {
    /// Read-only view of the planned hardware writes for tests and diagnostics:
    /// `(device_id, channel, frame)` where `frame` is `None` when the device is
    /// merely available (no color payload) this tick.
    pub fn planned_writes(&self) -> Vec<(&str, usize, Option<&[Color]>)> {
        self.writes
            .iter()
            .map(|w| (w.device_id.as_str(), w.channel, w.frame.as_deref()))
            .collect()
    }
}

enum WriteOutcome {
    Sent,
    Pended,
    Available,
    Unavailable,
    Missing,
    Failed(String),
}

pub struct RenderResults {
    bank: Arc<DeviceBank>,
    revision: u64,
    outcomes: Vec<(PlannedWrite, WriteOutcome)>,
}

/// One sanitized recent hardware-write result, kept for diagnostics export.
#[derive(Clone, Serialize)]
pub struct WriteRecord {
    pub device_id: String,
    pub channel: usize,
    pub outcome: String,
}

#[derive(Clone, Serialize)]
pub struct Channel {
    pub is_webhid_peripheral: bool,
    pub channel_id: String,
    pub default_sync_mode: DeviceSyncMode,
    #[serde(flatten)]
    pub mapping: ChannelMapping,
    pub hardware_label: String,
    pub bus: String,
    pub requires_pawnio: bool,
    pub needs_mapping: bool,
    pub max_led_count: usize,
    pub resizable: bool,
    pub reported_led_count: Option<usize>,
}
impl Channel {
    pub fn auto_count(&self, category: Category) -> usize {
        halo_core_types::recommended_led_count(category, self.reported_led_count)
            .min(self.max_led_count)
    }
}

/// Filter the monitor once per capture. Publish only meaningful changes at
/// most every five seconds to devices that may store profile writes in flash.
#[derive(Default)]
struct StaticAmbient {
    filtered: Option<Color>,
    published: Option<(Instant, ScreenGrid)>,
}

impl StaticAmbient {
    fn update(&mut self, sample: Option<Color>, now: Instant) {
        let Some(sample) = sample else {
            *self = Self::default();
            return;
        };
        let next = self.filtered.map_or(sample, |old| old.lerp(sample, 0.2));
        self.filtered = Some(next);
        if let Some((last, grid)) = &self.published {
            let old = grid.pixels[0];
            let delta = old
                .r
                .abs_diff(next.r)
                .max(old.g.abs_diff(next.g))
                .max(old.b.abs_diff(next.b));
            if now.duration_since(*last) < Duration::from_secs(5) || delta < 8 {
                return;
            }
        }
        self.published = Some((
            now,
            ScreenGrid {
                width: 1,
                height: 1,
                pixels: vec![next],
            },
        ));
    }
}

pub struct Lighting {
    pub gpu_diagnostics: Vec<String>,
    pub ram_diagnostics: Vec<String>,
    bank: Arc<DeviceBank>,
    lamp_names: HashMap<String, String>,
    unavailable: HashSet<String>,
    blackout: bool,
    /// Runtime idle-dimming scalar (0..=1) multiplied into global brightness.
    idle_scale: f32,
    pub channels: Vec<Channel>,
    pub config: HaloConfig,
    defaults: Vec<Channel>,
    identify: Option<IdentifySession>,
    active: bool,
    last: HashMap<String, Vec<Color>>,
    clear_hidden: HashSet<String>,
    failed: std::collections::HashSet<String>,
    pub error: Option<String>,
    /// Latest downscaled desktop capture for `EffectSpec::AmbientScreen`,
    /// published by the daemon's DXGI capture worker (`crate::ambient`).
    screen: Option<halo_effect_engine::ScreenGrid>,
    target_screen: Option<ScreenGrid>,
    elapsed: f64,
    scene_time: f64,
    pub audio: [f32; 8],
    static_ambient: StaticAmbient,
    /// Ring buffer of recent sanitized write outcomes for diagnostics.
    recent: std::collections::VecDeque<WriteRecord>,
}

/// Extracts `vid:pid` (lower-case) from a HID device path such as
/// `hid\\?\hid#vid_1532&pid_0203#...`, if present.
fn hid_vid_pid(path: &str) -> Option<String> {
    let path = path.to_ascii_lowercase();
    let vid = path.split_once("vid_")?.1.get(..4)?;
    let pid = path.split_once("&pid_")?.1.get(..4)?;
    Some(format!("{vid}:{pid}"))
}

fn classify(
    d: &DeviceDescriptor,
    info: &ChannelInfo,
    hint: Option<Category>,
) -> (String, Category, bool) {
    let number = info.index + 1;
    if d.id.contains("drunkdeer-a75") {
        return ("DrunkDeer A75 Keyboard".into(), Category::Keyboard, true);
    }
    if info.requires_user_mapping {
        let label = if info.hardware_label.starts_with("LED") {
            "Lighting Zone"
        } else {
            "ARGB Header"
        };
        return (
            format!("{} {label} {number}", d.vendor),
            Category::Other,
            false,
        );
    }
    if d.requires_pawnio || d.bus == DeviceBus::SmbusPawnIo {
        if d.id.starts_with("dimm-") {
            return (
                format!(
                    "{} {} ({})",
                    d.vendor,
                    d.model,
                    d.id.trim_start_matches("dimm-")
                ),
                Category::Ram,
                true,
            );
        }
        let generation = if d.model.contains("010") && d.model.starts_with("DIMM_") {
            "ENE"
        } else if d.model.contains("DDR5") || info.hardware_label.contains("DDR5") {
            "DDR5"
        } else {
            "RGB"
        };
        let slot =
            d.id.strip_prefix("ene-ram-")
                .and_then(|s| usize::from_str_radix(s, 16).ok())
                .map_or(number, |v| v.saturating_sub(0x70) + 1);
        return (format!("{generation} RAM {slot}"), Category::Ram, true);
    }
    if d.bus == DeviceBus::NvapiI2c || d.id.contains("rtx3080") {
        let name = if d
            .model
            .to_ascii_lowercase()
            .starts_with(&d.vendor.to_ascii_lowercase())
        {
            d.model.clone()
        } else {
            format!("{} {}", d.vendor, d.model)
        };
        return (name, Category::Gpu, true);
    }
    let id = d.id.to_ascii_lowercase();
    let cat = hint.unwrap_or_else(|| {
        if ["pid_0203", "pid_0209", "pid_c336"]
            .iter()
            .any(|v| id.contains(v))
        {
            Category::Keyboard
        } else if d.is_webhid_peripheral {
            Category::Mouse
        } else {
            Category::Other
        }
    });
    let mut name = d.model.trim().to_owned();
    if name.is_empty() || name == "RGB peripheral" || name == "UsbHid" || name == "Per-Key Matrix" {
        name = d.vendor.clone();
    }
    if let Some(suffix) = match cat {
        Category::Mouse => Some("Mouse"),
        Category::Keyboard => Some("Keyboard"),
        Category::Headset => Some("Headset"),
        _ => None,
    } {
        if !name.to_lowercase().contains(&suffix.to_lowercase()) {
            name = format!("{name} {suffix}");
        }
    }
    (
        name,
        cat,
        cat != Category::Other || d.bus == DeviceBus::WindowsLampArray,
    )
}

impl Lighting {
    pub fn lights_on(&self) -> bool {
        self.active
    }
    pub fn channel(&self, key: &str) -> Result<&Channel, String> {
        self.channels
            .iter()
            .find(|ch| ch.channel_id == key)
            .ok_or_else(|| "Unknown channel".into())
    }
    /// Open handles to real hardware. Setting `HALO_IRO_FORCE_VIRTUAL_RIG`
    /// skips every bus I/O so IPC integration tests can run hermetically
    /// against the virtual test bench without physical RGB hardware.
    fn open_devices(
        config: &HaloConfig,
        gpu_log: &mut Vec<String>,
        ram_log: &mut Vec<String>,
    ) -> Result<Vec<Box<dyn RgbDevice>>, String> {
        let mut devices: Vec<Box<dyn RgbDevice>> = Vec::new();
        if std::env::var_os("HALO_IRO_FORCE_VIRTUAL_RIG").is_some() {
            return Ok(devices);
        }
        let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
        let yielded = |vid: u16, pid: u16| {
            config
                .yielded_vid_pids
                .iter()
                .any(|pair| pair.eq_ignore_ascii_case(&format!("{vid:04x}:{pid:04x}")))
        };
        let mut claimed: Vec<String> = Vec::new();
        if !yielded(0x352d, 0x2383) {
            match DrunkDeerA75Driver::open(&api) {
                Ok(Some(d)) => {
                    devices.push(Box::new(d));
                    claimed.push("352d:2383".into());
                }
                Ok(None) => (),
                Err(e) => eprintln!("A75 discovery: {e}"),
            }
        }
        if !yielded(0x048d, 0x5711) {
            match GigabyteIteDriver::open(&api) {
                Ok(Some(d)) => {
                    devices.push(Box::new(d));
                    claimed.push("048d:5711".into());
                }
                Ok(None) => (),
                Err(e) => eprintln!("X870 discovery: {e}"),
            }
        }
        if config.experimental_devices {
            crate::boards::discover(&api, &yielded, &mut claimed, &mut devices);
            crate::qmk_via::discover(&api, &yielded, &mut claimed, &mut devices);
        }
        devices.extend(crate::gpu::detect_configured(
            gpu_log,
            config.experimental_devices,
        ));
        if config.pawnio_opt_in {
            match crate::ene_ram::discover_configured(true, ram_log, config.experimental_devices) {
                Ok(dimms) => devices.extend(dimms),
                Err(e) => ram_log.push(format!("RAM discovery: {e}")),
            }
        }
        let peripherals = crate::peripherals::discover(&api, &|v, p| {
            yielded(v, p)
                || claimed.contains(&format!("{v:04x}:{p:04x}"))
                || (!config.experimental_devices && crate::registry::peripheral(v, p).is_none())
        });
        for device in &peripherals {
            if let Some(vidpid) = hid_vid_pid(device.descriptor().id.as_str()) {
                claimed.push(vidpid);
            }
        }
        devices.extend(peripherals);
        // Windows LampArray must never double-drive hardware a dedicated HID
        // driver above already owns (DrunkDeer, Razer, Gigabyte ITE, ...).
        let skip: Vec<String> = config
            .yielded_vid_pids
            .iter()
            .cloned()
            .chain(claimed)
            .collect();
        if let Ok(arrays) = halo_bus_lamparray::discover(&skip) {
            devices.extend(arrays);
        }
        Ok(devices)
    }

    pub fn discover(config: HaloConfig) -> Result<Self, String> {
        let mut gpu_diagnostics = vec![];
        let mut ram_diagnostics = vec![];
        let devices = Self::open_devices(&config, &mut gpu_diagnostics, &mut ram_diagnostics)?;
        let mut rig = Self::from_devices(config, devices)?;
        rig.gpu_diagnostics = gpu_diagnostics;
        rig.ram_diagnostics = ram_diagnostics;
        Ok(rig)
    }

    fn from_devices(
        config: HaloConfig,
        mut devices: Vec<Box<dyn RgbDevice>>,
    ) -> Result<Self, String> {
        let mut templates = Vec::new();
        if devices.is_empty() {
            (devices, templates) = build_virtual_test_bench();
        }
        let mut defaults = Vec::new();
        for dev in &devices {
            let d = dev.descriptor();
            for info in &d.channels {
                let mut mapping = templates
                    .iter()
                    .find(|m| m.device_id == d.id && m.channel_index == info.index)
                    .cloned()
                    .unwrap_or_else(|| ChannelMapping {
                        sync_mode: None,
                        led_count_calibrated: false,
                        device_id: d.id.clone(),
                        channel_index: info.index,
                        nickname: None,
                        auto_nickname: String::new(),
                        category: Default::default(),
                        auto_classified: false,
                        hidden: false,
                        physical_positions: vec![],
                        template: if d.requires_pawnio {
                            DeviceTemplate::RamStick
                        } else if d.id.contains("drunkdeer") {
                            DeviceTemplate::Keyboard
                        } else {
                            DeviceTemplate::LedStrip
                        },
                        led_count: info.default_led_count,
                        mirrored_copies: 1,
                        position: Point2D {
                            x: 0.15 + (defaults.len() % 4) as f32 * 0.22,
                            y: 0.28 + (defaults.len() / 4) as f32 * 0.25,
                        },
                        scale: 1.0,
                        rotation_deg: 0.0,
                        enabled: true,
                    });
                let (name, category, known) = classify(d, info, dev.category());
                let reported_led_count = dev.reported_led_count(info);
                mapping.led_count =
                    halo_core_types::recommended_led_count(category, reported_led_count)
                        .min(info.max_led_count);
                mapping.auto_nickname = name;
                mapping.category = category;
                mapping.auto_classified = known;
                mapping.physical_positions = dev.physical_positions().to_vec();
                mapping.template = match category {
                    Category::Keyboard => DeviceTemplate::Keyboard,
                    Category::Mouse => DeviceTemplate::Mouse,
                    Category::Gpu => DeviceTemplate::Gpu,
                    Category::Ram => DeviceTemplate::RamStick,
                    _ => mapping.template,
                };
                defaults.push(Channel {
                    is_webhid_peripheral: d.is_webhid_peripheral,
                    channel_id: HaloConfig::mapping_key(&d.id, info.index),
                    default_sync_mode: info.default_sync_mode,
                    mapping,
                    hardware_label: info.hardware_label.clone(),
                    bus: if d.id.starts_with("virtual::") {
                        "Virtual".into()
                    } else {
                        format!("{:?}", d.bus)
                    },
                    requires_pawnio: d.requires_pawnio,
                    needs_mapping: info.requires_user_mapping,
                    max_led_count: info.max_led_count,
                    resizable: info.resizable,
                    reported_led_count,
                });
            }
        }
        let cols = if defaults.len() <= 2 {
            defaults.len().max(1)
        } else if defaults.len() <= 4 {
            2
        } else {
            3
        };
        let rows = defaults.len().div_ceil(cols);
        for (i, ch) in defaults.iter_mut().enumerate() {
            ch.mapping.position = Point2D {
                x: ((i % cols) as f32 + 0.5) / cols as f32,
                y: ((i / cols) as f32 + 0.5) / rows as f32,
            };
        }
        let lamp_names = devices
            .iter()
            .map(|d| d.descriptor())
            .filter(|d| matches!(d.bus, halo_core_types::DeviceBus::WindowsLampArray))
            .map(|d| (d.id.clone(), d.model.clone()))
            .collect();
        let mut rig = Self {
            bank: Arc::new(DeviceBank {
                handles: Mutex::new(devices),
                revision: AtomicU64::new(0),
            }),
            lamp_names,
            unavailable: HashSet::new(),
            blackout: false,
            idle_scale: 1.0,
            defaults,
            channels: Vec::new(),
            config: HaloConfig::default(),
            identify: None,
            active: false,
            last: HashMap::new(),
            clear_hidden: HashSet::new(),
            failed: Default::default(),
            error: None,
            screen: None,
            target_screen: None,
            elapsed: 0.,
            scene_time: 0.,
            audio: [0.; 8],
            static_ambient: StaticAmbient::default(),
            gpu_diagnostics: vec![],
            ram_diagnostics: vec![],
            recent: std::collections::VecDeque::new(),
        };
        rig.apply(config);
        Ok(rig)
    }

    pub fn apply(&mut self, config: HaloConfig) {
        for ch in &self.channels {
            if !ch.mapping.hidden
                && config
                    .mappings
                    .get(&ch.channel_id)
                    .is_some_and(|m| m.hidden)
            {
                self.clear_hidden.insert(ch.channel_id.clone());
            }
        }
        self.channels = self.defaults.clone();
        for ch in &mut self.channels {
            if let Some(m) = config.mappings.get(&HaloConfig::mapping_key(
                &ch.mapping.device_id,
                ch.mapping.channel_index,
            )) {
                if m.device_id == ch.mapping.device_id
                    && m.channel_index == ch.mapping.channel_index
                {
                    let mut saved = m.clone();
                    if saved.auto_nickname.is_empty() {
                        saved.category = ch.mapping.category;
                        if saved.nickname.as_deref() == Some(&ch.hardware_label)
                            || matches!(
                                saved.nickname.as_deref(),
                                Some("UsbHid" | "Per-Key Matrix")
                            )
                        {
                            saved.nickname = None;
                        }
                    }
                    if !ch.resizable || !saved.led_count_calibrated {
                        saved.led_count = ch.auto_count(saved.category);
                        saved.led_count_calibrated = false;
                    } else {
                        saved.led_count = saved.led_count.clamp(1, ch.max_led_count);
                    }
                    saved.auto_nickname = std::mem::take(&mut ch.mapping.auto_nickname);
                    saved.auto_classified = ch.mapping.auto_classified;
                    saved.physical_positions = std::mem::take(&mut ch.mapping.physical_positions);
                    ch.mapping = saved;
                    ch.needs_mapping = false;
                }
            }
            let key = HaloConfig::mapping_key(&ch.mapping.device_id, ch.mapping.channel_index);
            ch.mapping.sync_mode = Some(
                config
                    .device_overrides
                    .get(&key)
                    .and_then(|o| o.sync_mode)
                    .or(ch.mapping.sync_mode)
                    .unwrap_or(ch.default_sync_mode),
            );
        }
        self.clear_hidden
            .retain(|key| config.mappings.get(key).is_some_and(|m| m.hidden));
        self.config = config;
        // A paint edit must not force identical frames onto unrelated static keyboards.
        // The diff in render_plan determines which channels actually changed.
        self.bank.revision.fetch_add(1, Ordering::AcqRel);
    }
    pub fn reset_channel(&self, c: &mut HaloConfig, key: &str) -> Result<(), std::io::Error> {
        let d = self
            .defaults
            .iter()
            .find(|ch| ch.channel_id == key)
            .ok_or_else(|| std::io::Error::other("Unknown layout channel"))?;
        if let Some(m) = c.mappings.get_mut(key) {
            m.position = d.mapping.position;
            m.rotation_deg = 0.;
            m.scale = 1.;
        }
        Ok(())
    }
    pub fn reset_layout(&self, c: &mut HaloConfig) {
        for ch in &self.defaults {
            if let Some(m) = c.mappings.get_mut(&ch.channel_id) {
                m.position = ch.mapping.position;
                m.scale = 1.;
                m.rotation_deg = 0.;
            }
        }
    }
    pub fn start(&mut self, id: String, index: usize) -> Result<(), String> {
        let ch = self
            .channels
            .iter()
            .find(|c| c.mapping.device_id == id && c.mapping.channel_index == index)
            .ok_or("Unknown channel")?;
        if ch.mapping.hidden || !ch.mapping.enabled {
            return Err("Restore this channel before identifying it".into());
        }
        if ch.requires_pawnio && !self.config.pawnio_opt_in {
            return Err("PawnIO is disabled".into());
        }
        self.identify = Some(IdentifySession {
            device_id: id,
            channel_index: index,
            calibrate_led_count: None,
        });
        self.invalidate_plan();
        Ok(())
    }
    pub fn unavailable_lamps(&self) -> Vec<String> {
        self.unavailable
            .iter()
            .filter_map(|id| self.lamp_names.get(id).cloned())
            .collect()
    }
    fn invalidate_plan(&mut self) {
        self.bank.revision.fetch_add(1, Ordering::AcqRel);
        self.last.clear();
    }
    /// Called outside the rig lock before opening replacement handles.
    pub fn retire(&mut self) {
        self.invalidate_plan();
        self.bank
            .handles
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
    pub fn enable(&mut self) {
        self.active = true;
        self.blackout = false;
        self.failed.clear();
        self.error = None;
        self.invalidate_plan();
    }
    pub fn toggle(&mut self) -> Result<bool, String> {
        if !self.active {
            self.enable();
            return Ok(true);
        }
        self.active = false;
        self.blackout = true;
        self.identify = None;
        self.failed.clear();
        self.invalidate_plan();
        Ok(false)
    }
    pub fn stop(&mut self) {
        if self.identify.take().is_some() {
            self.invalidate_plan();
        }
    }
    /// Windows sleep requested: render one clean blackout frame and stay idle
    /// until the daemon re-discovers hardware after resume.
    pub fn suspend(&mut self) {
        self.active = false;
        self.blackout = true;
        self.identify = None;
        self.failed.clear();
        self.invalidate_plan();
    }
    pub fn calibrate(&mut self, id: &str, index: usize, n: usize) -> Result<(), String> {
        let s = self.identify.as_mut().ok_or("No identify session")?;
        let ch = self
            .channels
            .iter()
            .find(|c| c.mapping.device_id == id && c.mapping.channel_index == index)
            .ok_or("Unknown channel")?;
        if s.device_id != id
            || s.channel_index != index
            || !ch.resizable
            || !(1..=ch.max_led_count).contains(&n)
        {
            return Err("Invalid calibration target or count".into());
        }
        s.calibrate_led_count = Some(n);
        Ok(())
    }
    /// Set the runtime idle-dimming scalar (0..=1). 1.0 = full brightness.
    pub fn set_idle_scale(&mut self, v: f32) {
        self.idle_scale = v.clamp(0.0, 1.0);
    }

    /// Update the `AmbientScreen` monitor grid from the capture worker.
    pub fn set_screen(&mut self, grid: Option<halo_effect_engine::ScreenGrid>) {
        self.static_ambient
            .update(grid.as_ref().and_then(ScreenGrid::average), Instant::now());
        self.target_screen = grid;
        if self.target_screen.is_none() {
            self.screen = None;
        }
    }

    pub fn room_sample(&self, pt: Option<halo_core_types::Point2D>) -> Color {
        let cfg = &self.config;
        let globals = halo_effect_engine::RenderGlobals {
            primary: cfg.primary_color,
            secondary: cfg.secondary_color,
            brightness: 1.,
            speed: 1.,
        };
        let sample = if pt.is_none()
            && matches!(
                cfg.active_effect,
                halo_core_types::EffectSpec::AmbientScreen { .. }
            ) {
            self.screen.as_ref().and_then(ScreenGrid::average)
        } else {
            None
        };
        sample
            .unwrap_or_else(|| {
                halo_effect_engine::sample_live(
                    pt.unwrap_or_default(),
                    &cfg.active_effect,
                    self.scene_time as f32,
                    &globals,
                    self.screen.as_ref(),
                    &self.audio,
                )
            })
            .scale(cfg.brightness)
    }
    pub fn room_ambient(&self) -> Option<Color> {
        self.screen.as_ref().and_then(ScreenGrid::average)
    }
    pub fn room_level(&self) -> f32 {
        if self.blackout {
            0.
        } else {
            self.idle_scale
        }
    }
    pub fn preview_field(&self) -> Option<Vec<Color>> {
        if !matches!(
            self.config.active_effect,
            halo_core_types::EffectSpec::AmbientScreen { .. }
        ) {
            return None;
        }
        self.screen.as_ref().map(|grid| {
            (0..144)
                .map(|i| grid.sample((i % 16) as f32 / 15., (i / 16) as f32 / 8.))
                .collect()
        })
    }
    pub fn preview(&self) -> (f64, f32, HashMap<String, Vec<Color>>) {
        let mut frames = HashMap::new();
        for ch in &self.channels {
            let k = &ch.channel_id;
            let effect = self
                .config
                .device_overrides
                .get(k)
                .and_then(|v| v.effect_override.as_ref())
                .unwrap_or(&self.config.active_effect);
            if !ch.mapping.hidden
                && (self.identify.is_some()
                    || ch.mapping.sync_mode == Some(DeviceSyncMode::StaticOnly)
                    || matches!(effect, halo_core_types::EffectSpec::AmbientScreen { .. }))
            {
                if let Some(f) = self.last.get(k) {
                    frames.insert(k.clone(), f.clone());
                }
            }
        }
        (
            self.scene_time,
            if self.blackout { 0. } else { self.idle_scale },
            frames,
        )
    }

    pub fn tick(&mut self, t: f64) -> RenderPlan {
        // Integrate speed instead of multiplying the entire uptime on each edit.
        let delta = (t - self.elapsed).max(0.);
        self.scene_time += delta * f64::from(self.config.speed.clamp(0.1, 3.));
        let dt = delta.min(0.05) as f32;
        self.elapsed = t;
        if let Some(target) = &self.target_screen {
            match &mut self.screen {
                Some(old) if old.width == target.width && old.height == target.height => {
                    let alpha = 1. - (-dt / 0.18).exp();
                    for (c, next) in old.pixels.iter_mut().zip(&target.pixels) {
                        let step = c.lerp(*next, alpha);
                        *c = if step == *c { *next } else { step };
                    }
                }
                _ => self.screen = Some(target.clone()),
            }
        }
        self.render_plan(self.scene_time)
    }

    /// Preview the actual last submitted solid color, including idle and blackout.
    pub fn static_colors(&self) -> HashMap<String, Color> {
        self.channels
            .iter()
            .filter(|ch| ch.mapping.sync_mode == Some(DeviceSyncMode::StaticOnly))
            .filter_map(|ch| {
                let key = HaloConfig::mapping_key(&ch.mapping.device_id, ch.mapping.channel_index);
                let color = *self.last.get(&key)?.first()?;
                Some((key, color))
            })
            .collect()
    }

    fn onboard_scene(&self, ch: &Channel) -> Option<halo_core_types::Handoff> {
        use halo_core_types::{EffectSpec, Handoff};
        let m = &ch.mapping;
        if !self.config.keep_hardware_animating_on_quit
            || !self.active
            || self.blackout
            || m.hidden
            || !m.enabled
            || ch.is_webhid_peripheral
            || (m.sync_mode == Some(DeviceSyncMode::StaticOnly)
                && !m.device_id.starts_with("qmk-via-"))
            || self.failed.contains(&m.device_id)
            || (ch.requires_pawnio && !self.config.pawnio_opt_in)
        {
            return None;
        }
        let cfg = &self.config;
        let (effect, b) = halo_effect_engine::apply_device_override(
            &cfg.active_effect,
            cfg.brightness,
            cfg.device_overrides.get(&ch.channel_id),
        );
        let (primary, secondary, gain, rate) = match &effect {
            EffectSpec::BreathingHalo {
                primary,
                secondary,
                brightness,
                speed,
                ..
            } => (*primary, *secondary, *brightness, *speed),
            EffectSpec::SpectrumWave {
                brightness, speed, ..
            } => (cfg.primary_color, cfg.secondary_color, *brightness, *speed),
            EffectSpec::RainbowCycle { speed } => {
                (cfg.primary_color, cfg.secondary_color, 1., *speed)
            }
            _ => return None,
        };
        let brightness = (b * self.idle_scale * gain).clamp(0., 1.);
        (brightness > 0.).then_some(Handoff {
            effect,
            primary,
            secondary,
            brightness,
            speed: (cfg.speed * rate).clamp(0.1, 3.),
        })
    }

    /// Called after joining the render thread, with exclusive ownership of the retired rig.
    pub fn finish_quit(&mut self) {
        use halo_core_types::EffectSpec;
        let was_identifying = self.identify.take().is_some();
        let pending = self.render_plan(self.scene_time);
        let mut animations = Vec::new();
        let mut devices = self.bank.handles.lock().unwrap_or_else(|e| e.into_inner());
        for ch in &self.channels {
            let m = &ch.mapping;
            if self.failed.contains(&m.device_id)
                || (ch.requires_pawnio && !self.config.pawnio_opt_in)
            {
                continue;
            }
            let Some(d) = devices
                .iter_mut()
                .find(|d| d.descriptor().id == m.device_id)
            else {
                continue;
            };
            if d.unavailable() {
                continue;
            }
            let custom = self.config.device_overrides.get(&ch.channel_id);
            let spec = custom
                .and_then(|o| o.effect_override.as_ref())
                .unwrap_or(&self.config.active_effect);
            // Finish a pending still edit or blackout, and never leave an identify pulse behind.
            let still = matches!(
                spec,
                EffectSpec::CustomLeds { .. }
                    | EffectSpec::SolidColor
                    | EffectSpec::StaticColor { .. }
            ) || custom.is_some_and(|o| o.color_override.is_some())
                || m.sync_mode == Some(DeviceSyncMode::StaticOnly);
            let result = if let Some(scene) = self.onboard_scene(ch) {
                animations.push((m.device_id.as_str(), m.channel_index, scene));
                continue;
            } else if was_identifying || still || m.hidden || self.blackout || self.idle_scale == 0.
            {
                if let Some(frame) = pending
                    .writes
                    .iter()
                    .find(|w| w.key == ch.channel_id)
                    .and_then(|w| w.frame.as_ref())
                {
                    d.write_channel(m.channel_index, frame)
                } else {
                    Ok(())
                }
            } else {
                Ok(())
            };
            if let Err(err) = result {
                eprintln!("Quit handoff failed for {}: {err}", ch.channel_id)
            }
        }
        // Finish ALL direct frames first. A direct write on one header can reselect
        // direct mode for every header on the same board.
        for (id, index, scene) in animations {
            if let Some(d) = devices.iter_mut().find(|d| d.descriptor().id == id) {
                if let Err(err) = d.handoff_channel(index, &scene) {
                    eprintln!("Quit handoff failed for {id} channel {index}: {err}")
                }
            }
        }
    }

    pub fn render_plan(&self, t: f64) -> RenderPlan {
        let mut writes = Vec::new();
        for ch in &self.channels {
            let m = &ch.mapping;
            if (m.hidden && !self.clear_hidden.contains(&ch.channel_id))
                || (ch.requires_pawnio && !self.config.pawnio_opt_in)
                || self.failed.contains(&m.device_id)
            {
                continue;
            }
            let key = HaloConfig::mapping_key(&m.device_id, m.channel_index);
            let frame = if m.hidden {
                Some(vec![Color::BLACK; m.led_count])
            } else if self.active || self.identify.is_some() {
                let (effect, brightness) = halo_effect_engine::apply_device_override(
                    &self.config.active_effect,
                    self.config.brightness.clamp(0.0, 1.0),
                    self.config.device_overrides.get(&key),
                );
                let globals = halo_effect_engine::RenderGlobals {
                    brightness: (brightness * self.idle_scale).clamp(0.0, 1.0),
                    speed: 1.0,
                    primary: self.config.primary_color,
                    secondary: self.config.secondary_color,
                };
                let screen = if m.sync_mode == Some(DeviceSyncMode::StaticOnly) {
                    self.static_ambient.published.as_ref().map(|(_, grid)| grid)
                } else {
                    self.screen.as_ref()
                };
                let colors = CanvasRenderer::new().render_live(
                    m,
                    &effect,
                    self.identify.as_ref(),
                    t,
                    &globals,
                    screen,
                    &self.audio,
                );
                (self.last.get(&key) != Some(&colors)).then_some(colors)
            } else if self.blackout && !self.last.contains_key(&key) {
                Some(vec![Color::BLACK; m.led_count])
            } else {
                None
            };
            if frame.is_some() || self.lamp_names.contains_key(&m.device_id) {
                writes.push(PlannedWrite {
                    static_only: m.sync_mode == Some(DeviceSyncMode::StaticOnly),
                    key,
                    device_id: m.device_id.clone(),
                    channel: m.channel_index,
                    frame,
                });
            }
        }
        RenderPlan {
            bank: Arc::clone(&self.bank),
            revision: self.bank.revision.load(Ordering::Acquire),
            writes,
            blackout: self.blackout && self.identify.is_none(),
        }
    }

    /// Only the I/O worker takes this lock. RPCs can inspect and update the rig during a transfer.
    pub fn write_plan(plan: RenderPlan, stopping: &std::sync::atomic::AtomicBool) -> RenderResults {
        let RenderPlan {
            bank,
            revision,
            writes,
            blackout,
        } = plan;
        let mut outcomes = Vec::with_capacity(writes.len());
        if !writes.is_empty() {
            let mut devices = bank.handles.lock().unwrap_or_else(|e| e.into_inner());
            let mut failed = HashSet::new();
            for w in writes {
                if stopping.load(Ordering::Acquire)
                    || bank.revision.load(Ordering::Acquire) != revision
                {
                    break;
                }
                if failed.contains(&w.device_id) {
                    continue;
                }
                let outcome = match devices
                    .iter_mut()
                    .find(|d| d.descriptor().id == w.device_id)
                {
                    None => WriteOutcome::Missing,
                    Some(d) if d.unavailable() => WriteOutcome::Unavailable,
                    Some(d) => match &w.frame {
                        None => WriteOutcome::Available,
                        Some(f) => {
                            let result = if blackout {
                                d.write_channel(w.channel, f).map(|()| true)
                            } else if w.static_only {
                                d.try_write_static(w.channel, f)
                            } else {
                                d.try_write_channel(w.channel, f)
                            };
                            match result {
                                Ok(true) => WriteOutcome::Sent,
                                Ok(false) => WriteOutcome::Pended,
                                Err(halo_core_types::DeviceError::TransientIo(_)) => {
                                    WriteOutcome::Pended
                                }
                                Err(e) => {
                                    failed.insert(w.device_id.clone());
                                    WriteOutcome::Failed(e.to_string())
                                }
                            }
                        }
                    },
                };
                outcomes.push((w, outcome));
            }
        }
        RenderResults {
            bank,
            revision,
            outcomes,
        }
    }

    pub fn apply_outcomes(&mut self, results: RenderResults) {
        if !Arc::ptr_eq(&self.bank, &results.bank) {
            return;
        }
        if self.bank.revision.load(Ordering::Acquire) != results.revision {
            // An older transfer may have reached the wire during an edit.
            for (w, _) in results.outcomes {
                self.last.remove(&w.key);
            }
            return;
        }
        for (w, outcome) in results.outcomes {
            let label = match &outcome {
                WriteOutcome::Sent => "sent".to_string(),
                WriteOutcome::Pended => "pended".to_string(),
                WriteOutcome::Available => "available".to_string(),
                WriteOutcome::Unavailable => "unavailable".to_string(),
                WriteOutcome::Missing => "missing".to_string(),
                WriteOutcome::Failed(e) => format!("failed: {e}"),
            };
            self.recent.push_back(WriteRecord {
                device_id: w.device_id.clone(),
                channel: w.channel,
                outcome: label,
            });
            if self.recent.len() > 64 {
                self.recent.pop_front();
            }
            if matches!(outcome, WriteOutcome::Unavailable) {
                self.unavailable.insert(w.device_id);
                self.last.remove(&w.key);
                continue;
            }
            self.unavailable.remove(&w.device_id);
            match outcome {
                WriteOutcome::Sent => {
                    self.clear_hidden.remove(&w.key);
                    if let Some(colors) = w.frame {
                        self.last.insert(w.key, colors);
                    }
                }
                WriteOutcome::Pended | WriteOutcome::Missing => {
                    self.last.remove(&w.key);
                }
                WriteOutcome::Failed(e) => {
                    self.error = Some(format!("{}: {e}", w.device_id));
                    self.failed.insert(w.device_id);
                }
                WriteOutcome::Available | WriteOutcome::Unavailable => {}
            }
        }
    }

    /// Recent sanitized write outcomes (newest last) for diagnostics export.
    pub fn recent_writes(&self) -> Vec<WriteRecord> {
        self.recent.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn quit_resolves_overrides_and_honors_opt_out_static_and_blackout() {
        use halo_core_types::{DeviceOverride, EffectSpec};
        let mut cfg = HaloConfig {
            active_effect: EffectSpec::RainbowCycle { speed: 1. },
            brightness: 0.8,
            ..Default::default()
        };
        let mut rig = Lighting::from_devices(cfg.clone(), vec![]).unwrap();
        rig.enable();
        let key = "virtual::gigabyte-x870-ite::0";
        let scene = |r: &Lighting| r.onboard_scene(r.channel(key).unwrap());
        assert!(scene(&rig).is_some());
        assert!(rig
            .onboard_scene(rig.channel("virtual::drunkdeer-a75::0").unwrap())
            .is_none());
        cfg.device_overrides.insert(
            key.into(),
            DeviceOverride {
                brightness_override: Some(0.5),
                ..Default::default()
            },
        );
        rig.apply(cfg.clone());
        assert_eq!(scene(&rig).unwrap().brightness, 0.4);
        cfg.device_overrides.get_mut(key).unwrap().effect_override = Some(EffectSpec::CustomLeds {
            per_led_colors: vec![Color::WHITE],
        });
        rig.apply(cfg.clone());
        assert!(scene(&rig).is_none());
        cfg.device_overrides.clear();
        cfg.keep_hardware_animating_on_quit = false;
        rig.apply(cfg.clone());
        assert!(scene(&rig).is_none());
        cfg.keep_hardware_animating_on_quit = true;
        rig.apply(cfg);
        rig.suspend();
        assert!(scene(&rig).is_none());
    }

    #[test]
    fn brush_changes_do_not_resend_unrelated_static_frames() {
        use halo_core_types::{DeviceOverride, EffectSpec};
        let mut rig = Lighting::from_devices(
            HaloConfig {
                active_effect: EffectSpec::SolidColor,
                ..Default::default()
            },
            vec![],
        )
        .unwrap();
        rig.enable();
        rig.apply_outcomes(Lighting::write_plan(
            rig.render_plan(0.),
            &AtomicBool::new(false),
        ));
        let mut cfg = rig.config.clone();
        let key = "virtual::gigabyte-x870-ite::0";
        cfg.device_overrides.insert(
            key.into(),
            DeviceOverride {
                effect_override: Some(EffectSpec::CustomLeds {
                    per_led_colors: vec![Color::BLACK; 12],
                }),
                ..Default::default()
            },
        );
        rig.apply(cfg);
        let plan = rig.render_plan(1.);
        assert_eq!(plan.writes.len(), 1);
        assert_eq!(plan.writes[0].key, key);
    }

    #[test]
    fn speed_edit_preserves_phase() {
        let mut rig = Lighting::from_devices(
            HaloConfig {
                speed: 1.,
                ..Default::default()
            },
            vec![],
        )
        .unwrap();
        rig.tick(1000.);
        rig.apply(HaloConfig {
            speed: 2.,
            ..Default::default()
        });
        rig.tick(1000.01);
        assert!((rig.preview().0 - 1000.02).abs() < 0.000001);
    }

    #[test]
    fn auto_counts_respect_calibration_and_device_reset_is_local() {
        let mut rig = Lighting::from_devices(HaloConfig::default(), vec![]).unwrap();
        let key = "virtual::gigabyte-x870-ite::0";
        let default = rig.channel(key).unwrap().mapping.clone();
        let mut cfg = rig.config.clone();
        let mut m = default.clone();
        m.category = Category::LedStrip;
        m.nickname = Some("Desk".into());
        m.position.x = 0.01;
        cfg.mappings.insert(key.into(), m.clone());
        rig.apply(cfg.clone());
        assert_eq!(rig.channel(key).unwrap().mapping.led_count, 30);
        m.led_count = 19;
        m.led_count_calibrated = true;
        m.category = Category::CaseFans;
        cfg.mappings.insert(key.into(), m);
        cfg.device_overrides.insert(
            key.into(),
            halo_core_types::DeviceOverride {
                sync_mode: Some(DeviceSyncMode::StaticOnly),
                ..Default::default()
            },
        );
        cfg.device_overrides
            .insert("other".into(), Default::default());
        rig.apply(cfg.clone());
        assert_eq!(rig.channel(key).unwrap().mapping.led_count, 19);
        cfg.reset_device_defaults(key);
        assert!(cfg.device_overrides.contains_key("other"));
        rig.apply(cfg);
        assert_eq!(rig.channel(key).unwrap().mapping, default);
    }

    #[test]
    fn auto_names_passive_classification_and_universal_static_override() {
        let mut rig = Lighting::from_devices(HaloConfig::default(), vec![]).unwrap();
        let k = rig.channel("virtual::drunkdeer-a75::0").unwrap();
        assert!(k.is_webhid_peripheral && k.mapping.auto_classified);
        assert_eq!(k.mapping.auto_nickname, "DrunkDeer A75 Keyboard");
        let key = "virtual::gigabyte-x870-ite::0";
        let fans = rig.channel(key).unwrap();
        assert!(!fans.mapping.auto_classified);
        assert_eq!(fans.mapping.auto_nickname, "Gigabyte ARGB Header 1");
        let mut cfg = rig.config.clone();
        cfg.device_overrides.insert(
            key.into(),
            halo_core_types::DeviceOverride {
                sync_mode: Some(DeviceSyncMode::StaticOnly),
                ..Default::default()
            },
        );
        rig.apply(cfg.clone());
        rig.enable();
        let colors = rig
            .render_plan(1.)
            .writes
            .into_iter()
            .find(|w| w.key == key)
            .unwrap()
            .frame
            .unwrap();
        assert!(colors.iter().all(|c| *c == cfg.primary_color));
        let mut m = rig.channel(key).unwrap().mapping.clone();
        m.hidden = true;
        cfg.mappings.insert(key.into(), m);
        rig.apply(cfg);
        assert!(rig.start("virtual::gigabyte-x870-ite".into(), 0).is_err());
        let clear = rig.render_plan(2.);
        assert!(clear
            .writes
            .iter()
            .find(|w| w.key == key)
            .unwrap()
            .frame
            .as_ref()
            .unwrap()
            .iter()
            .all(|c| *c == Color::BLACK));
        rig.apply_outcomes(Lighting::write_plan(clear, &AtomicBool::new(false)));
        assert!(!rig.render_plan(3.).writes.iter().any(|w| w.key == key));
    }

    #[test]
    fn static_keyboard_only_writes_on_change_and_blacks_out() {
        let mut rig = Lighting::from_devices(HaloConfig::default(), vec![]).unwrap();
        rig.enable();
        let id = "virtual::drunkdeer-a75";
        let key = HaloConfig::mapping_key(id, 0);
        let stop = AtomicBool::new(false);
        let commit = |rig: &mut Lighting, t| {
            let plan = rig.render_plan(t);
            let frame = plan
                .writes
                .iter()
                .find(|w| w.device_id == id)
                .and_then(|w| w.frame.clone());
            rig.apply_outcomes(Lighting::write_plan(plan, &stop));
            frame
        };
        let color = rig.config.primary_color.scale(rig.config.brightness);
        assert_eq!(commit(&mut rig, 0.), Some(vec![color; 82]));
        assert_eq!(rig.static_colors()[&key], color);
        for tick in 1..=60 {
            assert_eq!(commit(&mut rig, tick as f64 / 60.), None);
        }
        rig.set_idle_scale(0.);
        assert_eq!(commit(&mut rig, 2.), Some(vec![Color::BLACK; 82]));
        assert_eq!(commit(&mut rig, 3.), None);
        rig.set_idle_scale(1.);
        assert_eq!(commit(&mut rig, 4.), Some(vec![color; 82]));
        rig.toggle().unwrap();
        assert_eq!(commit(&mut rig, 5.), Some(vec![Color::BLACK; 82]));
        assert_eq!(commit(&mut rig, 6.), None);
    }

    #[test]
    fn static_ambient_averages_and_suppresses_noisy_capture_updates() {
        let grid = ScreenGrid {
            width: 2,
            height: 1,
            pixels: vec![Color::BLACK, Color::WHITE],
        };
        let mut ambient = StaticAmbient::default();
        let now = Instant::now();
        let gray = Color::new(128, 128, 128);
        ambient.update(grid.average(), now);
        ambient.update(Some(Color::WHITE), now + Duration::from_secs(1));
        assert_eq!(ambient.published.as_ref().unwrap().1.pixels, [gray]);
        ambient.update(Some(Color::WHITE), now + Duration::from_secs(5));
        let next = ambient.published.as_ref().unwrap().1.pixels[0];
        assert!(next.r > 128 && next.r < 255);
        ambient.update(
            Some(Color::new(next.r + 1, next.g, next.b)),
            now + Duration::from_secs(11),
        );
        assert_eq!(ambient.published.unwrap().1.pixels, [next]);
    }

    #[test]
    fn auto_nicknames_multi_vendor_gpus_and_motherboard_zones() {
        let gpu_desc = |vendor: &str, model: &str| DeviceDescriptor {
            is_webhid_peripheral: false,
            default_sync_mode: DeviceSyncMode::FullDynamic,
            id: format!("gpu-{}", vendor.to_ascii_lowercase()),
            vendor: vendor.into(),
            model: model.into(),
            bus: DeviceBus::NvapiI2c,
            requires_pawnio: false,
            fully_supported: true,
            channels: vec![ChannelInfo {
                index: 0,
                default_sync_mode: DeviceSyncMode::FullDynamic,
                hardware_label: "GPU Shroud".into(),
                default_led_count: 1,
                max_led_count: 1,
                resizable: false,
                requires_user_mapping: false,
            }],
        };
        for (vendor, model, expected) in [
            ("MSI", "RTX 3080 Suprim", "MSI RTX 3080 Suprim"),
            ("ASUS", "ROG / Aura GPU", "ASUS ROG / Aura GPU"),
            ("EVGA", "iCX3 GPU", "EVGA iCX3 GPU"),
            ("EVGA", "EVGA iCX3 GPU", "EVGA iCX3 GPU"),
        ] {
            let d = gpu_desc(vendor, model);
            let (name, cat, known) = classify(&d, &d.channels[0], None);
            assert_eq!(name, expected);
            assert_eq!(cat, Category::Gpu);
            assert!(known);
        }

        for (vendor, label, expected) in [
            ("ASUS", "ARGB 1", "ASUS ARGB Header 1"),
            ("MSI", "JRGB 1", "MSI ARGB Header 1"),
            ("ASRock", "RGB LED 1", "ASRock ARGB Header 1"),
            ("Gigabyte", "LED1", "Gigabyte Lighting Zone 1"),
        ] {
            let d = DeviceDescriptor {
                is_webhid_peripheral: false,
                default_sync_mode: DeviceSyncMode::StaticOnly,
                id: format!("board-{}", vendor.to_ascii_lowercase()),
                vendor: vendor.into(),
                model: "Board".into(),
                bus: DeviceBus::UsbHid,
                requires_pawnio: false,
                fully_supported: true,
                channels: vec![ChannelInfo {
                    index: 0,
                    default_sync_mode: DeviceSyncMode::StaticOnly,
                    hardware_label: label.into(),
                    default_led_count: 1,
                    max_led_count: 1,
                    resizable: false,
                    requires_user_mapping: true,
                }],
            };
            let (name, cat, known) = classify(&d, &d.channels[0], None);
            assert_eq!(name, expected);
            assert_eq!(cat, Category::Other);
            assert!(!known);
        }
    }
}
