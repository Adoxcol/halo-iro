#![forbid(unsafe_code)]

use halo_core_types::{ChannelMapping, Color, EffectSpec, IdentifySession, Point2D};

/// Combine a per-device override with the global scene settings.
/// Returns the effective `(effect, brightness)` for one channel:
/// `color_override` replaces the effect with a solid color, otherwise
/// `effect_override` swaps the effect, and `brightness_override` multiplies
/// with the global brightness. Devices without an override are unaffected.
pub fn apply_device_override(
    effect: &EffectSpec,
    global_brightness: f32,
    ovr: Option<&halo_core_types::DeviceOverride>,
) -> (EffectSpec, f32) {
    use halo_core_types::DeviceOverride;
    let mut effect = effect.clone();
    let mut brightness = global_brightness.clamp(0.0, 1.0);
    if let Some(DeviceOverride {
        brightness_override,
        effect_override,
        color_override,
        ..
    }) = ovr
    {
        if let Some(b) = brightness_override {
            brightness *= b.clamp(0.0, 1.0);
        }
        if let Some(c) = color_override {
            effect = EffectSpec::StaticColor {
                color: *c,
                brightness: 1.0,
            };
        } else if let Some(e) = effect_override {
            effect = e.clone();
        }
    }
    (effect, brightness.clamp(0.0, 1.0))
}

/// User-tunable lighting globals that wrap every effect evaluation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderGlobals {
    /// Final output brightness scalar in 0..=1, applied after effect evaluation.
    pub brightness: f32,
    /// Animation speed multiplier; scales elapsed time before evaluation.
    pub speed: f32,
    /// Primary tint consumed by SolidColor / AuroraDrift.
    pub primary: Color,
    /// Secondary tint consumed by AuroraDrift.
    pub secondary: Color,
}

impl Default for RenderGlobals {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            speed: 1.0,
            primary: Color {
                r: 200,
                g: 161,
                b: 234,
            },
            secondary: Color {
                r: 158,
                g: 231,
                b: 229,
            },
        }
    }
}

/// Renders 2D spatial lighting effects and Signal Identify / Calibration overlays.
#[derive(Debug, Default)]
pub struct CanvasRenderer;

impl CanvasRenderer {
    pub fn new() -> Self {
        Self
    }

    /// Render a single channel's LED buffer at `elapsed_secs`.
    pub fn render_channel(
        &self,
        mapping: &ChannelMapping,
        effect: &EffectSpec,
        identify: Option<&IdentifySession>,
        elapsed_secs: f32,
    ) -> Vec<Color> {
        self.render_with_globals(
            mapping,
            effect,
            identify,
            elapsed_secs,
            &RenderGlobals::default(),
        )
    }

    /// Render a channel with user globals: elapsed time is scaled by
    /// `globals.speed`, and every output color is scaled by `globals.brightness`
    /// as the final scalar before the frame reaches hardware.
    pub fn render_with_globals(
        &self,
        mapping: &ChannelMapping,
        effect: &EffectSpec,
        identify: Option<&IdentifySession>,
        elapsed_secs: f32,
        globals: &RenderGlobals,
    ) -> Vec<Color> {
        self.render_with_screen(
            mapping,
            effect,
            identify,
            f64::from(elapsed_secs),
            globals,
            None,
        )
    }

    /// Like [`Self::render_with_globals`] but additionally samples an optional
    /// captured monitor grid for [`EffectSpec::AmbientScreen`].
    pub fn render_with_screen(
        &self,
        mapping: &ChannelMapping,
        effect: &EffectSpec,
        identify: Option<&IdentifySession>,
        elapsed_secs: f64,
        globals: &RenderGlobals,
        screen: Option<&ScreenGrid>,
    ) -> Vec<Color> {
        self.render_live(
            mapping,
            effect,
            identify,
            elapsed_secs,
            globals,
            screen,
            &[0.; 8],
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_live(
        &self,
        mapping: &ChannelMapping,
        effect: &EffectSpec,
        identify: Option<&IdentifySession>,
        elapsed_secs: f64,
        globals: &RenderGlobals,
        screen: Option<&ScreenGrid>,
        bands: &[f32; 8],
    ) -> Vec<Color> {
        let seconds = elapsed_secs * f64::from(globals.speed);
        let elapsed_secs = seconds as f32;
        let static_only = mapping.sync_mode == Some(halo_core_types::DeviceSyncMode::StaticOnly);
        if !mapping.enabled || mapping.hidden || globals.brightness <= 0.0 {
            return vec![Color::BLACK; mapping.led_count];
        }

        // Handle Ping & Identify / Live LED-Count Calibrator override
        if let Some(session) = identify {
            let is_target = session.device_id == mapping.device_id
                && session.channel_index == mapping.channel_index;

            if is_target {
                if static_only && session.calibrate_led_count.is_none() {
                    return vec![Color::IDENTIFY_CYAN; mapping.led_count];
                }
                if let Some(cal_count) = session.calibrate_led_count {
                    let buf_len = mapping.led_count.max(cal_count);
                    let mut out = vec![Color::BLACK; buf_len];
                    for (i, led) in out.iter_mut().enumerate().take(cal_count) {
                        *led = if i + 1 == cal_count {
                            Color::CALIBRATE_TIP_RED
                        } else {
                            Color::CALIBRATE_GREEN
                        };
                    }
                    return out;
                } else {
                    // Bright high-contrast cyan/white pulse so the user spots it instantly
                    let wave = 0.5 + 0.5 * (elapsed_secs * 5.2).sin();
                    let pulse_color = Color::IDENTIFY_CYAN.lerp(Color::WHITE, wave * 0.65);
                    let intensity = 0.35 + 0.65 * wave;
                    return vec![pulse_color.scale(intensity); mapping.led_count];
                }
            } else {
                return vec![Color::MISTY_LAVENDER.scale(0.05); mapping.led_count];
            }
        }

        // A painted frame is static, even on devices that must never stream effects.
        if let EffectSpec::CustomLeds { per_led_colors } = effect {
            return (0..mapping.led_count)
                .map(|i| {
                    per_led_colors
                        .get(i)
                        .copied()
                        .unwrap_or(Color::BLACK)
                        .scale(globals.brightness)
                })
                .collect();
        }
        if static_only {
            let color = match effect {
                EffectSpec::StaticColor { color, brightness } => color.scale(*brightness),
                EffectSpec::AmbientScreen { brightness, .. } => screen
                    .and_then(ScreenGrid::average)
                    .unwrap_or(globals.primary)
                    .scale(*brightness),
                _ => globals.primary,
            };
            return vec![color.scale(globals.brightness); mapping.led_count];
        }
        if let EffectSpec::BreathingHalo { .. } = effect {
            return vec![breathing(effect, seconds, globals.brightness); mapping.led_count];
        }
        let positions = mapping.generate_led_positions();
        positions
            .into_iter()
            .enumerate()
            .map(|(i, mut pt)| {
                if matches!(effect, EffectSpec::RainbowCycle { .. }) && mapping.led_count > 1 {
                    pt.x = i as f32 / mapping.led_count as f32;
                }
                sample_live(pt, effect, elapsed_secs, globals, screen, bands)
            })
            .map(|c| c.scale(globals.brightness))
            .collect()
    }
}

/// Downscaled RGB capture of the primary monitor used by `AmbientScreen`.
/// `pixels` holds `width * height` colors in row-major order.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenGrid {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Color>,
}

impl ScreenGrid {
    pub fn average(&self) -> Option<Color> {
        let n = self.pixels.len() as u64;
        if n == 0 {
            return None;
        }
        let mut sums = [0u64; 3];
        for c in &self.pixels {
            sums[0] += u64::from(c.r);
            sums[1] += u64::from(c.g);
            sums[2] += u64::from(c.b);
        }
        let [r, g, b] = sums.map(|v| ((v + n / 2) / n) as u8);
        Some(Color::new(r, g, b))
    }

    /// Bilinear sample at normalized coordinates `(0..=1, 0..=1)` where
    /// `(0,0)` is the top-left corner of the captured monitor.
    pub fn sample(&self, x: f32, y: f32) -> Color {
        let w = self.width.max(1);
        let h = self.height.max(1);
        let px = x.clamp(0.0, 1.0) * (w as f32 - 1.0);
        let py = y.clamp(0.0, 1.0) * (h as f32 - 1.0);
        let x0 = (px.floor() as usize).min(w - 1);
        let y0 = (py.floor() as usize).min(h - 1);
        let x1 = (x0 + 1).min(w - 1);
        let y1 = (y0 + 1).min(h - 1);
        let fx = px - x0 as f32;
        let fy = py - y0 as f32;
        let get = |x: usize, y: usize| {
            self.pixels
                .get(y * self.width + x)
                .copied()
                .unwrap_or(Color::BLACK)
        };
        let top = get(x0, y0).lerp(get(x1, y0), fx);
        let bottom = get(x0, y1).lerp(get(x1, y1), fx);
        top.lerp(bottom, fy)
    }
}

/// Evaluate the 2D spatial color field at normalized canvas point `pt`.
pub fn sample_effect(pt: Point2D, effect: &EffectSpec, t: f32) -> Color {
    sample_with_globals(pt, effect, t, &RenderGlobals::default())
}

/// Like [`sample_effect`] but honors the global primary/secondary palette.
pub fn sample_with_globals(
    pt: Point2D,
    effect: &EffectSpec,
    t: f32,
    globals: &RenderGlobals,
) -> Color {
    sample_with_screen(pt, effect, t, globals, None)
}

/// A single shared phase for the whole channel. Keep palette interpolation and
/// luminance in floating point until the final controller byte is emitted.
fn breathing(effect: &EffectSpec, seconds: f64, output: f32) -> Color {
    let EffectSpec::BreathingHalo {
        primary,
        secondary,
        dual_color,
        speed,
        brightness,
    } = *effect
    else {
        unreachable!()
    };
    let phase = (seconds * f64::from(speed)).rem_euclid(22.) * std::f64::consts::TAU / 11.;
    let wave = 0.5 - 0.5 * phase.cos();
    // Gamma-correct the raised cosine with a nonzero, smooth valley (8% at full scale).
    let floor = 0.08_f64.powf(2.2);
    let gain = (floor + (1. - floor) * wave.powf(1.8)).powf(1. / 2.2)
        * f64::from(brightness.clamp(0., 1.))
        * f64::from(output.clamp(0., 1.));
    let mix = if dual_color {
        0.5 - 0.5 * (phase * 0.5).sin()
    } else {
        0.
    };
    let channel =
        |a: u8, b: u8| ((f64::from(a) * (1. - mix) + f64::from(b) * mix) * gain).round() as u8;
    Color::new(
        channel(primary.r, secondary.r),
        channel(primary.g, secondary.g),
        channel(primary.b, secondary.b),
    )
}

/// Base period in seconds at 1x. Keep the same phase on every device,
/// including keyboards that can only display a new frame every 125 ms.
fn phase_radians(seconds: f32, speed: f32, period: f32) -> f32 {
    seconds * speed * (std::f32::consts::TAU / period)
}

/// Like [`sample_with_globals`] but additionally samples an optional captured
/// monitor grid when the effect is [`EffectSpec::AmbientScreen`].
pub fn sample_with_screen(
    pt: Point2D,
    effect: &EffectSpec,
    t: f32,
    globals: &RenderGlobals,
    screen: Option<&ScreenGrid>,
) -> Color {
    sample_live(pt, effect, t, globals, screen, &[0.; 8])
}

pub fn sample_live(
    pt: Point2D,
    effect: &EffectSpec,
    t: f32,
    globals: &RenderGlobals,
    screen: Option<&ScreenGrid>,
    bands: &[f32; 8],
) -> Color {
    use halo_core_types::{MusicColorStyle, MusicMode};
    match *effect {
        EffectSpec::Music {
            sensitivity,
            mode,
            color_style,
        } => {
            let x = pt.x.clamp(0., 1.);
            let y = pt.y.clamp(0., 1.);
            let bass = mode == MusicMode::BassPulse;
            let energy = if bass {
                bands[0].max(bands[1])
            } else {
                let p = x * 7.;
                let i = (p as usize).min(6);
                bands[i] + (bands[i + 1] - bands[i]) * (p - i as f32)
            };
            let level = (energy * sensitivity.clamp(0., 3.)).clamp(0., 1.);
            let idle = 0.19 - 0.09 * (t * std::f32::consts::TAU / 7.).cos();
            let gain = if bass {
                level
            } else {
                level * (0.32 + 0.68 * ((y + level - 0.78) * 4.).clamp(0., 1.))
            };
            let color = match color_style {
                MusicColorStyle::Rainbow => {
                    Color::from_hsv((x * 300. + t * 12.).rem_euclid(360.), 1., 1.)
                }
                MusicColorStyle::PrimarySecondary => globals
                    .primary
                    .lerp(globals.secondary, if bass { level } else { x }),
            };
            color.scale(idle + (1. - idle) * gain)
        }
        EffectSpec::PastelDiffusion { speed, brightness } => {
            let p = phase_radians(t, speed, 25.);
            let field = 0.5
                + 0.17 * (pt.x * 4.0 - p).sin() * (pt.y * 3.0 + p * 0.6).cos()
                + 0.08 * (pt.y * 7.0 + pt.x * 3.0 + p * 0.75).sin();
            let accent =
                Color::POWDER_BLUE.lerp(Color::MUTED_BLUSH, 0.5 + 0.5 * (p + pt.y * 4.).cos());
            globals
                .primary
                .lerp(globals.secondary, field)
                .lerp(accent, 0.38)
                .scale(brightness)
        }
        EffectSpec::RainbowCycle { speed } => {
            Color::from_hsv((pt.x * 360. + t * speed * 30.).rem_euclid(360.), 1., 1.)
        }
        EffectSpec::StaticColor { color, brightness } => color.scale(brightness),
        EffectSpec::SpectrumWave {
            density,
            reverse,
            speed,
            angle_deg,
            saturation,
            brightness,
        } => {
            let rad = angle_deg.to_radians();
            let proj = pt.x * rad.cos() + pt.y * rad.sin();
            let phase = t * speed / 20.0 * if reverse { -1.0 } else { 1.0 };
            let hue = (proj * density.clamp(0.25, 4.) - phase).rem_euclid(1.0) * 360.;
            Color::from_hsv(hue, saturation, brightness)
        }
        EffectSpec::BreathingHalo { .. } => breathing(effect, f64::from(t), 1.),
        EffectSpec::CustomLeds { ref per_led_colors } => {
            per_led_colors.first().copied().unwrap_or(Color::BLACK)
        }
        EffectSpec::SolidColor => globals.primary,
        EffectSpec::AuroraDrift { speed } => {
            let phase = phase_radians(t, speed, 17.0);
            let curtain = pt.x * 6. + pt.y * 4. - phase + 0.6 * (pt.y * 5. + phase * 0.7).sin();
            let mix = 0.5
                + 0.35 * curtain.sin()
                + 0.10 * (pt.y * 7. + phase * 0.8).cos()
                + 0.05 * (curtain * 2.1 + phase).sin();
            globals.primary.lerp(globals.secondary, mix)
        }
        EffectSpec::WarmCandle { speed } => {
            let phase = phase_radians(t, speed, 15.0);
            let amber = Color {
                r: 246,
                g: 194,
                b: 139,
            };
            let peach = Color {
                r: 232,
                g: 155,
                b: 114,
            };
            let drift = 0.5 + 0.5 * ((pt.x * 2.3 - phase * 0.9).sin() * 0.7 + phase.sin() * 0.3);
            // Gentle slow flicker, kept subtle so animated scenes stay calm.
            let flicker = 0.93
                + 0.035 * (phase * 1.7).sin()
                + 0.018 * (phase * 3.1 + pt.x).sin()
                + 0.007 * (phase * 5.2 + pt.y).cos();
            amber.lerp(peach, drift).scale(flicker)
        }
        EffectSpec::AmbientScreen { speed, brightness } => {
            if let Some(grid) = screen {
                grid.sample(pt.x, pt.y).scale(brightness)
            } else {
                // Capture unavailable (UAC prompt, lock screen, capture not
                // started): smooth primary/secondary diffusion keeps the LEDs
                // calm instead of black.
                let phase = t * speed;
                let mix = 0.5
                    + 0.3 * (pt.x * 2.1 + phase * 0.6).sin()
                    + 0.2 * (pt.y * 1.7 - phase * 0.4).cos();
                globals.primary.lerp(globals.secondary, mix.clamp(0.0, 1.0))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use halo_core_types::DeviceTemplate;

    #[test]
    fn spatial_sweep_breathing_and_cycle_have_true_phase() {
        let sample = |e: &EffectSpec, x, t| sample_effect(Point2D { x, y: 0.3 }, e, t);
        let wave = EffectSpec::SpectrumWave {
            angle_deg: 0.,
            speed: 1.,
            saturation: 1.,
            brightness: 1.,
            density: 1.,
            reverse: false,
        };
        assert_eq!(sample(&wave, 0., 0.), sample(&wave, 0.25, 5.));
        assert_ne!(sample(&wave, 0.25, 0.), sample(&wave, 0.25, 5.));
        let cycle = EffectSpec::RainbowCycle { speed: 1. };
        assert_eq!(sample(&cycle, 0., 0.), Color::new(255, 0, 0));
        assert_eq!(sample(&cycle, 0., 4.), Color::new(0, 255, 0));
        let breath = EffectSpec::BreathingHalo {
            primary: Color::WHITE,
            secondary: Color::BLACK,
            dual_color: false,
            speed: 1.,
            brightness: 1.,
        };
        assert!(sample(&breath, 0., 0.).r < 25);
        assert!(sample(&breath, 1., 5.5).r > 242);
    }
    #[test]
    fn identify_calibrator_marks_last_led_red() {
        let renderer = CanvasRenderer::new();
        let mapping = ChannelMapping {
            led_count_calibrated: false,
            sync_mode: None,
            device_id: "gbt-x870".into(),
            channel_index: 0,
            nickname: Some("Case Fans".into()),
            auto_nickname: String::new(),
            category: Default::default(),
            auto_classified: false,
            hidden: false,
            physical_positions: vec![],
            template: DeviceTemplate::MirroredFanHub,
            led_count: 16,
            mirrored_copies: 8,
            position: Point2D::default(),
            scale: 1.0,
            rotation_deg: 0.0,
            enabled: true,
        };
        let session = IdentifySession {
            device_id: "gbt-x870".into(),
            channel_index: 0,
            calibrate_led_count: Some(12),
        };
        let frame = renderer.render_channel(&mapping, &EffectSpec::default(), Some(&session), 1.0);
        assert_eq!(frame.len(), 16);
        assert_eq!(frame[0], Color::CALIBRATE_GREEN);
        assert_eq!(frame[10], Color::CALIBRATE_GREEN);
        assert_eq!(frame[11], Color::CALIBRATE_TIP_RED);
        assert_eq!(frame[12], Color::BLACK);
    }
}

#[cfg(test)]
mod globals_tests {
    use super::*;
    use halo_core_types::{DeviceTemplate, Point2D};

    #[test]
    fn painted_pixels_keep_wire_order_and_static_only_obeys_blackout() {
        let mut m = mapping(3);
        m.sync_mode = Some(halo_core_types::DeviceSyncMode::StaticOnly);
        m.rotation_deg = 170.;
        let c = Color::new(120, 64, 30);
        let spec = EffectSpec::CustomLeds {
            per_led_colors: vec![c, Color::WHITE],
        };
        let mut g = RenderGlobals {
            brightness: 0.5,
            ..Default::default()
        };
        let r = CanvasRenderer::new();
        assert_eq!(
            r.render_with_globals(&m, &spec, None, 10., &g),
            [c.scale(0.5), Color::WHITE.scale(0.5), Color::BLACK]
        );
        m.led_count = 1;
        assert_eq!(r.render_channel(&m, &spec, None, 0.), [c]);
        g.brightness = 0.;
        assert_eq!(
            r.render_with_globals(&m, &spec, None, 0., &g),
            [Color::BLACK]
        );
    }

    #[test]
    fn breathing_remains_smooth_across_long_uptimes_and_slow_writers() {
        let spec = EffectSpec::BreathingHalo {
            primary: Color::WHITE,
            secondary: Color::BLACK,
            dual_color: false,
            speed: 1.,
            brightness: 1.,
        };
        let base = 22. * 1_000_000.;
        for step in [1. / 60., 0.032, 0.060] {
            let mut prev = breathing(&spec, base, 1.).r;
            for i in 1..=(11. / step) as u32 {
                let t = f64::from(i) * step;
                let v = breathing(&spec, base + t, 1.).r;
                assert!((20..=255).contains(&v));
                assert!(v.abs_diff(prev) <= (step * 75.).ceil() as u8 + 1);
                assert!(v.abs_diff(breathing(&spec, t, 1.).r) <= 1);
                prev = v;
            }
        }
    }

    #[test]
    fn rgb_spreads_and_scrolls_in_led_order() {
        let render = |t| {
            CanvasRenderer::new().render_with_globals(
                &mapping(6),
                &EffectSpec::RainbowCycle { speed: 1. },
                None,
                t,
                &RenderGlobals::default(),
            )
        };
        let f = render(0.);
        assert_eq!(
            [f[0], f[2], f[4]],
            [
                Color::new(255, 0, 0),
                Color::new(0, 255, 0),
                Color::new(0, 0, 255)
            ]
        );
        assert_eq!(render(4.)[0], f[2]);
    }
    #[test]
    fn music_has_a_silent_pulse_and_separates_bass_from_spectrum() {
        use halo_core_types::{MusicColorStyle::*, MusicMode::*};
        let g = RenderGlobals {
            primary: Color::WHITE,
            secondary: Color::WHITE,
            ..Default::default()
        };
        let at = |mode, t, x, bands| {
            sample_live(
                Point2D { x, y: 0.5 },
                &EffectSpec::Music {
                    sensitivity: 1.,
                    mode,
                    color_style: PrimarySecondary,
                },
                t,
                &g,
                None,
                &bands,
            )
        };
        let quiet = at(Spectrum, 0., 0., [0.; 8]);
        assert!(quiet.r > 0 && quiet.r < at(Spectrum, 3.5, 0., [0.; 8]).r);
        let treble = [0., 0., 0., 0., 0., 0., 0., 1.];
        assert_eq!(at(BassPulse, 0., 1., treble), quiet);
        assert_eq!(at(Spectrum, 0., 1., treble), Color::WHITE);
        assert_eq!(at(Spectrum, 0., 0., treble), quiet);
        assert_eq!(
            at(BassPulse, 0., 1., [1., 0., 0., 0., 0., 0., 0., 0.]),
            Color::WHITE
        );
    }
    fn mapping(leds: usize) -> ChannelMapping {
        ChannelMapping {
            led_count_calibrated: false,
            sync_mode: None,
            device_id: "virtual::test".into(),
            channel_index: 0,
            nickname: Some("T".into()),
            auto_nickname: String::new(),
            category: Default::default(),
            auto_classified: false,
            hidden: false,
            physical_positions: vec![],
            template: DeviceTemplate::Keyboard,
            led_count: leds,
            mirrored_copies: 1,
            position: Point2D { x: 0.1, y: 0.1 },
            scale: 1.0,
            rotation_deg: 0.0,
            enabled: true,
        }
    }

    fn all_effects() -> Vec<EffectSpec> {
        vec![
            EffectSpec::SolidColor,
            EffectSpec::AuroraDrift { speed: 0.6 },
            EffectSpec::WarmCandle { speed: 0.4 },
            EffectSpec::default(),
        ]
    }

    #[test]
    fn static_only_collapses_animation_and_preserves_brightness_and_overrides() {
        use halo_core_types::{DeviceOverride, DeviceSyncMode};
        let renderer = CanvasRenderer::new();
        let mut channel = mapping(82);
        channel.device_id = "drunkdeer-a75".into();
        channel.position = Point2D { x: 0.5, y: 0.5 };
        let globals = RenderGlobals {
            brightness: 0.4,
            ..Default::default()
        };
        for effect in [
            EffectSpec::PastelDiffusion {
                speed: 1.0,
                brightness: 0.8,
            },
            EffectSpec::SpectrumWave {
                density: 1.,
                reverse: false,
                speed: 1.0,
                angle_deg: 0.0,
                saturation: 1.0,
                brightness: 1.0,
            },
            EffectSpec::BreathingHalo {
                dual_color: true,
                primary: Color::BLACK,
                secondary: Color::WHITE,
                speed: 1.0,
                brightness: 1.0,
            },
            EffectSpec::AuroraDrift { speed: 1.0 },
            EffectSpec::WarmCandle { speed: 1.0 },
        ] {
            channel.sync_mode = Some(DeviceSyncMode::StaticOnly);
            for t in [0.0, 3.0] {
                assert_eq!(
                    renderer.render_with_globals(&channel, &effect, None, t, &globals),
                    vec![globals.primary.scale(0.4); 82]
                );
            }
            channel.sync_mode = Some(DeviceSyncMode::FullDynamic);
            let frame = renderer.render_with_globals(&channel, &effect, None, 0.0, &globals);
            if matches!(effect, EffectSpec::BreathingHalo { .. }) {
                assert!(frame.iter().all(|c| *c == frame[0]));
            } else {
                assert!(frame.iter().any(|c| *c != frame[0]), "{effect:?}");
            }
            assert_ne!(
                frame,
                renderer.render_with_globals(&channel, &effect, None, 3.0, &globals)
            );
        }
        channel.sync_mode = Some(DeviceSyncMode::StaticOnly);
        let color = Color::new(200, 100, 50);
        let (effect, brightness) = apply_device_override(
            &EffectSpec::default(),
            0.8,
            Some(&DeviceOverride {
                brightness_override: Some(0.5),
                color_override: Some(color),
                ..Default::default()
            }),
        );
        assert_eq!(
            renderer.render_with_globals(
                &channel,
                &effect,
                None,
                0.0,
                &RenderGlobals {
                    brightness,
                    ..globals
                }
            ),
            vec![Color::new(80, 40, 20); 82]
        );
    }

    #[test]
    fn animated_effects_glide_at_a75_frame_interval() {
        let renderer = CanvasRenderer::new();
        let keyboard = ChannelMapping {
            led_count_calibrated: false,
            sync_mode: Some(halo_core_types::DeviceSyncMode::FullDynamic),
            device_id: "drunkdeer-a75".into(),
            position: Point2D { x: 0.5, y: 0.5 },
            ..mapping(halo_core_types::A75_ANSI_KEYS.len())
        };
        // Use full contrast and saturation to expose jumps that a muted palette hides.
        let globals = RenderGlobals {
            primary: Color::BLACK,
            secondary: Color::WHITE,
            ..Default::default()
        };
        let effects = [
            EffectSpec::PastelDiffusion {
                speed: 1.0,
                brightness: 1.0,
            },
            EffectSpec::SpectrumWave {
                density: 1.,
                reverse: false,
                speed: 1.0,
                angle_deg: 30.0,
                saturation: 1.0,
                brightness: 1.0,
            },
            EffectSpec::BreathingHalo {
                dual_color: true,
                primary: Color::BLACK,
                secondary: Color::WHITE,
                speed: 1.0,
                brightness: 1.0,
            },
            EffectSpec::AuroraDrift { speed: 1.0 },
            EffectSpec::WarmCandle { speed: 1.0 },
        ];
        // Per-effect limits for 40 seconds of full-brightness output. The
        // gentler palettes should stay well below the 12/255 contrast limit.
        for (effect, limit) in effects.iter().zip([2, 10, 12, 8, 4]) {
            let render = |t| renderer.render_with_globals(&keyboard, effect, None, t, &globals);
            let mut previous = render(0.0);
            let mut peak = 0;
            for tick in 1..=320 {
                let current = render(tick as f32 * 0.125);
                for (a, b) in previous.iter().zip(&current) {
                    peak = peak
                        .max(a.r.abs_diff(b.r))
                        .max(a.g.abs_diff(b.g))
                        .max(a.b.abs_diff(b.b));
                }
                previous = current;
            }
            eprintln!("{effect:?} peak RGB step = {peak}");
            assert!(
                (1..=limit).contains(&peak),
                "{effect:?} peak RGB step {peak} outside 1..={limit}"
            );
        }
    }

    #[test]
    fn globals_brightness_zero_blacks_every_effect() {
        let r = CanvasRenderer::new();
        let g = RenderGlobals {
            brightness: 0.0,
            ..Default::default()
        };
        for effect in all_effects() {
            let frame = r.render_with_globals(&mapping(8), &effect, None, 2.5, &g);
            assert_eq!(frame.len(), 8);
            assert!(
                frame.iter().all(|c| *c == Color::BLACK),
                "brightness 0 must black out {effect:?}"
            );
        }
    }

    #[test]
    fn globals_brightness_scales_every_channel() {
        let r = CanvasRenderer::new();
        let half = RenderGlobals {
            brightness: 0.5,
            ..Default::default()
        };
        let full = RenderGlobals::default();
        for effect in all_effects() {
            let bright = r.render_with_globals(&mapping(6), &effect, None, 3.0, &full);
            let dim = r.render_with_globals(&mapping(6), &effect, None, 3.0, &half);
            for (b, d) in bright.iter().zip(&dim) {
                assert_eq!(d.r, ((b.r as f32) * 0.5).round() as u8);
                assert_eq!(d.g, ((b.g as f32) * 0.5).round() as u8);
                assert_eq!(d.b, ((b.b as f32) * 0.5).round() as u8);
            }
            assert!(bright.iter().any(|c| *c != Color::BLACK));
        }
    }

    #[test]
    fn globals_speed_scales_animation_time() {
        let r = CanvasRenderer::new();
        let fast = RenderGlobals {
            speed: 2.0,
            ..Default::default()
        };
        let slow = RenderGlobals::default();
        for effect in all_effects() {
            let a = r.render_with_globals(&mapping(5), &effect, None, 4.0, &fast);
            let b = r.render_with_globals(&mapping(5), &effect, None, 8.0, &slow);
            assert_eq!(
                a, b,
                "speed 2.0 at t must equal speed 1.0 at 2t for {effect:?}"
            );
        }
    }

    #[test]
    fn effects_are_deterministic_and_nonblack() {
        let r = CanvasRenderer::new();
        for effect in all_effects() {
            let a =
                r.render_with_globals(&mapping(12), &effect, None, 1.25, &RenderGlobals::default());
            let b =
                r.render_with_globals(&mapping(12), &effect, None, 1.25, &RenderGlobals::default());
            assert_eq!(a, b, "rendering must be deterministic for {effect:?}");
            assert!(a.iter().all(|c| c.r as u32 + c.g as u32 + c.b as u32 > 0));
        }
    }

    #[test]
    fn solid_color_uses_global_primary() {
        let c = sample_with_globals(
            Point2D { x: 0.3, y: 0.7 },
            &EffectSpec::SolidColor,
            9.0,
            &RenderGlobals {
                primary: Color {
                    r: 10,
                    g: 20,
                    b: 30,
                },
                ..Default::default()
            },
        );
        assert_eq!(
            c,
            Color {
                r: 10,
                g: 20,
                b: 30
            }
        );
    }

    #[test]
    fn aurora_and_warm_stay_within_global_palette_bounds() {
        let g = RenderGlobals::default();
        for t in [0.0_f32, 0.7, 1.9, 4.4] {
            let a = sample_with_globals(
                Point2D { x: 0.25, y: 0.75 },
                &EffectSpec::AuroraDrift { speed: 0.6 },
                t,
                &g,
            );
            for (v, lo, hi) in [(a.r, 158, 200), (a.g, 161, 231), (a.b, 229, 234)] {
                assert!((lo..=hi).contains(&v), "aurora channel {v} out of palette");
            }
            let w = sample_with_globals(
                Point2D { x: 0.5, y: 0.5 },
                &EffectSpec::WarmCandle { speed: 0.4 },
                t,
                &g,
            );
            assert!(w.r >= 200 && w.r <= 246 && w.g <= 217 && w.b <= 171);
        }
    }

    #[test]
    fn per_device_brightness_override_multiplies_global() {
        use halo_core_types::DeviceOverride;
        let base = EffectSpec::default();
        let (e, b) = apply_device_override(
            &base,
            0.8,
            Some(&DeviceOverride {
                brightness_override: Some(0.5),
                ..Default::default()
            }),
        );
        assert_eq!(e, base);
        assert!((b - 0.4).abs() < 1e-6);
        // clamped to 0..=1
        let (_, b2) = apply_device_override(
            &base,
            0.9,
            Some(&DeviceOverride {
                brightness_override: Some(3.0),
                ..Default::default()
            }),
        );
        assert_eq!(b2, 0.9);
    }

    #[test]
    fn effect_and_color_overrides_are_isolated_to_their_device() {
        use halo_core_types::{DeviceOverride, EffectSpec as E};
        let base = EffectSpec::default();
        let ovr = DeviceOverride {
            effect_override: Some(E::StaticColor {
                color: Color::new(10, 20, 30),
                brightness: 1.0,
            }),
            ..Default::default()
        };
        let (e, _) = apply_device_override(&base, 1.0, Some(&ovr));
        assert_eq!(
            e,
            E::StaticColor {
                color: Color::new(10, 20, 30),
                brightness: 1.0
            }
        );
        // global scene untouched: no override -> global effect
        let (e2, _) = apply_device_override(&base, 1.0, None);
        assert_eq!(e2, base);
        // color override wins over effect override
        let ovr2 = DeviceOverride {
            effect_override: Some(E::SpectrumWave {
                density: 1.,
                reverse: false,
                speed: 1.0,
                angle_deg: 0.0,
                saturation: 0.5,
                brightness: 1.0,
            }),
            color_override: Some(Color::new(200, 100, 50)),
            ..Default::default()
        };
        let (e3, _) = apply_device_override(&base, 1.0, Some(&ovr2));
        assert_eq!(
            e3,
            E::StaticColor {
                color: Color::new(200, 100, 50),
                brightness: 1.0
            }
        );
    }
}

#[cfg(test)]
mod ambient_screen_tests {
    use super::*;
    use halo_core_types::{ChannelMapping, DeviceTemplate, Point2D};

    fn quad_grid() -> ScreenGrid {
        ScreenGrid {
            width: 2,
            height: 2,
            pixels: vec![
                Color { r: 255, g: 0, b: 0 }, // top-left red
                Color { r: 0, g: 255, b: 0 }, // top-right green
                Color { r: 0, g: 0, b: 255 }, // bottom-left blue
                Color {
                    r: 255,
                    g: 255,
                    b: 255,
                }, // bottom-right white
            ],
        }
    }

    fn mapping() -> ChannelMapping {
        ChannelMapping {
            led_count_calibrated: false,
            sync_mode: None,
            device_id: "virtual::test".into(),
            channel_index: 0,
            nickname: Some("Test".into()),
            auto_nickname: String::new(),
            category: Default::default(),
            auto_classified: false,
            hidden: false,
            physical_positions: vec![],
            template: DeviceTemplate::Keyboard,
            led_count: 4,
            mirrored_copies: 1,
            position: Point2D { x: 0.0, y: 0.0 },
            scale: 1.0,
            rotation_deg: 0.0,
            enabled: true,
        }
    }

    #[test]
    fn bilinear_quadrant_mapping() {
        let grid = quad_grid();
        let red = Color { r: 255, g: 0, b: 0 };
        let white = Color {
            r: 255,
            g: 255,
            b: 255,
        };
        let center = Color {
            r: 127,
            g: 127,
            b: 127,
        };
        assert_eq!(grid.sample(0.0, 0.0), red);
        assert_eq!(grid.sample(1.0, 1.0), white);
        let mid = grid.sample(0.5, 0.5);
        // Bilinear center of red/green/blue/white is within one LSB of the
        // exact mean due to rounding in lerp.
        assert!((mid.r as i32 - center.r as i32).abs() <= 1);
        assert!((mid.g as i32 - center.g as i32).abs() <= 1);
        assert!((mid.b as i32 - center.b as i32).abs() <= 1);
    }

    #[test]
    fn ambient_screen_samples_grid() {
        let renderer = CanvasRenderer::new();
        let grid = quad_grid();
        let effect = EffectSpec::AmbientScreen {
            speed: 1.0,
            brightness: 1.0,
        };
        let globals = RenderGlobals::default();
        let colors =
            renderer.render_with_screen(&mapping(), &effect, None, 0.0, &globals, Some(&grid));
        assert_eq!(colors.len(), 4);
        // Top-left LED of the keyboard layout maps near canvas (0,0) -> red.
        assert!(colors[0].r > colors[0].g);
        // Every LED must come from the grid (non-black palette colors).
        assert!(colors.iter().all(|c| *c != Color::BLACK));
    }

    #[test]
    fn ambient_screen_falls_back_without_grid() {
        let renderer = CanvasRenderer::new();
        let effect = EffectSpec::AmbientScreen {
            speed: 1.0,
            brightness: 0.5,
        };
        let globals = RenderGlobals::default();
        let fallback = renderer.render_with_screen(&mapping(), &effect, None, 1.0, &globals, None);
        assert_eq!(fallback.len(), 4);
        // Fallback diffuses between primary and secondary: never pure black,
        // never identical across the whole strip unless palette is uniform.
        assert!(fallback.iter().all(|c| *c != Color::BLACK));
        // Fallback must be time-smooth: consecutive samples stay close.
        let later = renderer.render_with_screen(&mapping(), &effect, None, 1.02, &globals, None);
        for (a, b) in fallback.iter().zip(&later) {
            assert!((a.r as i32 - b.r as i32).abs() <= 8);
            assert!((a.g as i32 - b.g as i32).abs() <= 8);
            assert!((a.b as i32 - b.b as i32).abs() <= 8);
        }
        // Equivalence with the palette-only sampler.
        for pt in [
            Point2D { x: 0.1, y: 0.2 },
            Point2D { x: 0.5, y: 0.5 },
            Point2D { x: 0.9, y: 0.8 },
        ] {
            assert_eq!(
                sample_with_screen(pt, &effect, 1.0, &globals, None),
                sample_with_globals(pt, &effect, 1.0, &globals)
            );
        }
    }
}
