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

        // Painted base colors with optional animation overlay (Static, Breathing, Cycle, Music Reactive).
        if let EffectSpec::CustomLeds {
            per_led_colors,
            animation,
            motion,
            speed,
            sensitivity,
        } = effect
        {
            return render_custom_leds(
                mapping,
                per_led_colors,
                *animation,
                *motion,
                *speed,
                *sensitivity,
                seconds,
                globals,
                bands,
                static_only,
            );
        }
        if static_only {
            let color = match effect {
                EffectSpec::StaticColor { color, brightness } => color.scale(*brightness),
                EffectSpec::AmbientScreen {
                    brightness,
                    picture_mode,
                    ..
                } => tint_ambient_color(
                    grade_ambient_color(
                        screen
                            .and_then(ScreenGrid::average)
                            .unwrap_or(globals.primary),
                        *picture_mode,
                    ),
                    effect.palette_colors(),
                )
                .scale(*brightness),
                _ => effect
                    .palette_colors()
                    .map(|p| p[0])
                    .unwrap_or(globals.primary),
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

fn palette_line(colors: &[Color], phase: f32) -> Color {
    let pos = phase.clamp(0., 1.) * (colors.len().saturating_sub(1)) as f32;
    let i = pos.floor() as usize;
    colors[i].lerp(colors[(i + 1).min(colors.len() - 1)], pos - i as f32)
}

fn palette_cycle(colors: &[Color], phase: f32) -> Color {
    if colors.len() == 2 {
        return palette_line(colors, 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos());
    }
    let pos = phase.rem_euclid(1.0) * colors.len() as f32;
    let i = (pos.floor() as usize).min(colors.len() - 1);
    colors[i].lerp(colors[(i + 1) % colors.len()], pos - i as f32)
}

/// Map captured colors onto a selected palette, retaining the capture brightness.
pub fn tint_ambient_color(color: Color, palette: Option<&[Color]>) -> Color {
    let Some(colors) = palette.filter(|p| !p.is_empty()) else {
        return color;
    };
    let luminance =
        (0.2126 * color.r as f32 + 0.7152 * color.g as f32 + 0.0722 * color.b as f32) / 255.;
    let gain = color.r.max(color.g).max(color.b) as f32 / 255.;
    palette_line(colors, luminance).scale(gain)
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
    let colors = effect.palette_colors();
    match *effect {
        EffectSpec::Music {
            sensitivity,
            mode,
            color_style,
            ..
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
            let color = if let Some(p) = colors {
                if color_style == MusicColorStyle::Rainbow {
                    palette_cycle(p, (x * 300. + t * 12.) / 360.)
                } else {
                    palette_line(p, if bass { level } else { x })
                }
            } else {
                match color_style {
                    MusicColorStyle::Rainbow => {
                        Color::from_hsv((x * 300. + t * 12.).rem_euclid(360.), 1., 1.)
                    }
                    MusicColorStyle::PrimarySecondary => globals
                        .primary
                        .lerp(globals.secondary, if bass { level } else { x }),
                }
            };
            color.scale(idle + (1. - idle) * gain)
        }
        EffectSpec::HaloIro {
            speed,
            brightness,
            density,
            angle_deg,
            ..
        } => {
            let ease = |s: f32| {
                let s = s.clamp(0.0, 1.0);
                let cos_ease = 0.5 - 0.5 * (s * std::f32::consts::PI).cos();
                0.65 * s + 0.35 * cos_ease
            };
            let pink = Color::new(255, 118, 192);
            let lavender = Color::new(175, 122, 255);
            let blue = Color::new(105, 202, 255);
            let yellow = Color::new(255, 228, 128);
            // Template phase & LED distribution after RainbowCycle (12s full cycle @ speed 1.0):
            // Pink (~24%), Lavender (~32%), Pastel Blue (~27%), Pastel Yellow (~17% accent peak at 0.83).
            let rad = angle_deg.to_radians();
            let proj = (pt.x - 0.5) * rad.cos() + (pt.y - 0.5) * rad.sin() + 0.5;
            let freq = density.clamp(0.25, 4.0);
            let u = (proj * freq + t * speed / 12.0).rem_euclid(1.0);
            let (pink, lavender, blue, yellow) = match colors {
                Some([a, b, c, d]) => (*a, *b, *c, *d),
                Some(p) => return palette_cycle(p, u).scale(brightness),
                None => (pink, lavender, blue, yellow),
            };
            let c = if u < 0.31 {
                pink.lerp(lavender, ease(u / 0.31))
            } else if u < 0.63 {
                lavender.lerp(blue, ease((u - 0.31) / 0.32))
            } else if u < 0.83 {
                blue.lerp(yellow, ease((u - 0.63) / 0.20))
            } else {
                yellow.lerp(pink, ease((u - 0.83) / 0.17))
            };
            c.scale(brightness)
        }
        EffectSpec::HaloIroV2 {
            speed,
            brightness,
            density,
            angle_deg,
            ..
        } => {
            let ease = |s: f32| {
                let s = s.clamp(0.0, 1.0);
                let cos_ease = 0.5 - 0.5 * (s * std::f32::consts::PI).cos();
                0.65 * s + 0.35 * cos_ease
            };
            // Smooth 3-stop loop: Lavender -> Pink -> Warm Orange-Yellow -> Lavender.
            let lavender = Color::new(182, 122, 255);
            let pink = Color::new(255, 84, 178);
            let warm_orange_yellow = Color::new(255, 194, 72);
            let rad = angle_deg.to_radians();
            let proj = (pt.x - 0.5) * rad.cos() + (pt.y - 0.5) * rad.sin() + 0.5;
            let freq = density.clamp(0.25, 4.0);
            let u = (proj * freq + t * speed / 12.0).rem_euclid(1.0);
            let (lavender, pink, warm_orange_yellow) = match colors {
                Some([a, b, c]) => (*a, *b, *c),
                Some(p) => return palette_cycle(p, u).scale(brightness),
                None => (lavender, pink, warm_orange_yellow),
            };
            let seg = u * 3.0;
            let c = if seg < 1.0 {
                lavender.lerp(pink, ease(seg))
            } else if seg < 2.0 {
                pink.lerp(warm_orange_yellow, ease(seg - 1.0))
            } else {
                warm_orange_yellow.lerp(lavender, ease(seg - 2.0))
            };
            c.scale(brightness)
        }
        EffectSpec::PastelDiffusion {
            speed, brightness, ..
        } => {
            let p = phase_radians(t, speed, 25.);
            let field = 0.5
                + 0.17 * (pt.x * 4.0 - p).sin() * (pt.y * 3.0 + p * 0.6).cos()
                + 0.08 * (pt.y * 7.0 + pt.x * 3.0 + p * 0.75).sin();
            if let Some(palette) = colors {
                if let [a, b, c, d] = palette {
                    let accent = c.lerp(*d, 0.5 + 0.5 * (p + pt.y * 4.).cos());
                    return a.lerp(*b, field).lerp(accent, 0.38).scale(brightness);
                }
                return palette_line(palette, field).scale(brightness);
            }
            let accent =
                Color::POWDER_BLUE.lerp(Color::MUTED_BLUSH, 0.5 + 0.5 * (p + pt.y * 4.).cos());
            globals
                .primary
                .lerp(globals.secondary, field)
                .lerp(accent, 0.38)
                .scale(brightness)
        }
        EffectSpec::RainbowCycle { speed, .. } => {
            if let Some(p) = colors {
                return palette_cycle(p, pt.x + t * speed / 12.0);
            }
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
            ..
        } => {
            let rad = angle_deg.to_radians();
            let proj = pt.x * rad.cos() + pt.y * rad.sin();
            let phase = t * speed / 20.0 * if reverse { -1.0 } else { 1.0 };
            let hue = (proj * density.clamp(0.25, 4.) - phase).rem_euclid(1.0) * 360.;
            if let Some(p) = colors {
                return palette_cycle(p, hue / 360.).scale(brightness);
            }
            Color::from_hsv(hue, saturation, brightness)
        }
        EffectSpec::BreathingHalo { .. } => breathing(effect, f64::from(t), 1.),
        EffectSpec::CustomLeds {
            ref per_led_colors, ..
        } => per_led_colors.first().copied().unwrap_or(Color::BLACK),
        EffectSpec::SolidColor => globals.primary,
        EffectSpec::AuroraDrift { speed, .. } => {
            let phase = phase_radians(t, speed, 17.0);
            let curtain = pt.x * 6. + pt.y * 4. - phase + 0.6 * (pt.y * 5. + phase * 0.7).sin();
            let mix = 0.5
                + 0.35 * curtain.sin()
                + 0.10 * (pt.y * 7. + phase * 0.8).cos()
                + 0.05 * (curtain * 2.1 + phase).sin();
            colors
                .map(|p| palette_line(p, mix))
                .unwrap_or_else(|| globals.primary.lerp(globals.secondary, mix))
        }
        EffectSpec::WarmCandle { speed, .. } => {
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
            if let Some(p) = colors {
                return palette_line(p, drift).scale(flicker);
            }
            amber.lerp(peach, drift).scale(flicker)
        }
        EffectSpec::Starlight {
            speed,
            density,
            brightness,
            ..
        } => {
            let p = phase_radians(t, speed, 14.0);
            let d = density.clamp(0.5, 4.0);
            let cell = ((pt.x * 13.0 * d).sin() * (pt.y * 17.0 * d).cos() * 43758.5)
                .fract()
                .abs();
            let pulse = (0.5 + 0.5 * (p * 1.3 + cell * std::f32::consts::TAU).sin()).powf(3.0);
            let mix = (pt.x + cell).fract();
            let tint = colors
                .map(|p| palette_line(p, mix))
                .unwrap_or_else(|| globals.primary.lerp(globals.secondary, mix));
            tint.scale((0.18 + 0.82 * pulse) * brightness)
        }
        EffectSpec::ColorShift {
            speed, brightness, ..
        } => {
            let mix = 0.5 - 0.5 * phase_radians(t, speed, 18.0).cos();
            colors
                .map(|p| palette_line(p, mix))
                .unwrap_or_else(|| globals.primary.lerp(globals.secondary, mix))
                .scale(brightness)
        }
        EffectSpec::AmbientScreen {
            speed,
            brightness,
            picture_mode,
            ..
        } => {
            if let Some(grid) = screen {
                tint_ambient_color(
                    grade_ambient_color(grid.sample(pt.x, pt.y), picture_mode),
                    colors,
                )
                .scale(brightness)
            } else {
                // Capture unavailable (UAC prompt, lock screen, capture not
                // started): smooth primary/secondary diffusion keeps the LEDs
                // calm instead of black.
                let phase = t * speed;
                let mix = 0.5
                    + 0.3 * (pt.x * 2.1 + phase * 0.6).sin()
                    + 0.2 * (pt.y * 1.7 - phase * 0.4).cos();
                grade_ambient_color(
                    colors.map(|p| palette_line(p, mix)).unwrap_or_else(|| {
                        globals.primary.lerp(globals.secondary, mix.clamp(0.0, 1.0))
                    }),
                    picture_mode,
                )
            }
        }
        EffectSpec::NeonShift {
            speed, brightness, ..
        } => {
            let phase =
                phase_radians(t, speed, 10.0) + (pt.x * 0.8 + pt.y * 0.5) * std::f32::consts::TAU;
            let wave = 0.5 + 0.5 * phase.sin();
            let accent = 0.5 + 0.5 * (phase * 0.5 + 1.1).cos();
            if let Some(p) = colors {
                let c = if let [a, b, c] = p {
                    a.lerp(*b, wave).lerp(*c, accent * 0.35)
                } else {
                    palette_line(p, wave)
                };
                return c.scale(brightness);
            }
            let cyan = Color::new(0, 232, 255);
            let magenta = Color::new(255, 42, 188);
            let violet = Color::new(138, 64, 255);
            cyan.lerp(magenta, wave)
                .lerp(violet, accent * 0.35)
                .scale(brightness)
        }
        EffectSpec::PlasmaFlow {
            speed,
            density,
            brightness,
            ..
        } => {
            let freq = (density.clamp(0.25, 3.0) * 5.2).max(1.0);
            let p = t * speed.max(0.05) * 1.15;
            let v1 = (pt.x * freq + p).sin();
            let v2 = (pt.y * freq * 1.1 - p * 0.8).cos();
            let v3 = ((pt.x + pt.y) * freq * 0.75 + p * 0.6).sin();
            let hue = (((v1 + v2 + v3) / 3.0 * 0.5 + 0.5) * 360.0 + p * 28.0).rem_euclid(360.0);
            if let Some(p) = colors {
                return palette_cycle(p, hue / 360.).scale(brightness);
            }
            Color::from_hsv(hue, 0.88, brightness.clamp(0.0, 1.0))
        }
        EffectSpec::FireEmber {
            speed, brightness, ..
        } => {
            let y = 1.0 - pt.y.clamp(0.0, 1.0);
            let p = t * speed.max(0.05) * 2.4;
            let flicker =
                0.68 + 0.20 * (pt.x * 9.0 + p).sin() + 0.12 * (pt.y * 13.0 - p * 1.7).cos();
            let heat = (0.38 + 0.62 * y) * flicker.clamp(0.3, 1.0);
            if let Some(p) = colors {
                let c = if let [a, b, c] = p {
                    if heat < 0.6 {
                        a.lerp(*b, heat / 0.6)
                    } else {
                        b.lerp(*c, (heat - 0.6) / 0.4)
                    }
                } else {
                    palette_line(p, heat)
                };
                return c.scale(brightness);
            }
            let deep = Color::new(160, 28, 4);
            let orange = Color::new(255, 112, 18);
            let gold = Color::new(255, 205, 84);
            let base = if heat < 0.6 {
                deep.lerp(orange, heat / 0.6)
            } else {
                orange.lerp(gold, (heat - 0.6) / 0.4)
            };
            base.scale(brightness)
        }
        EffectSpec::DigitalRain {
            speed,
            density,
            brightness,
            ..
        } => {
            let cols = (density.clamp(0.4, 3.0) * 10.0).max(4.0);
            let col = (pt.x.clamp(0.0, 1.0) * cols).floor();
            let offset = (col * 0.371).fract();
            let fall_rate = 0.45 + offset * 0.55;
            let head = (t * speed.max(0.05) * fall_rate + offset * 3.1).fract();
            let dist = (head - pt.y.clamp(0.0, 1.0)).rem_euclid(1.0);
            let trail = (1.0 - (dist / 0.42).min(1.0)).powf(2.2);
            let glow = 0.10 + 0.90 * trail;
            if let Some(p) = colors {
                return palette_line(p, trail.powf(3.0)).scale(glow * brightness);
            }
            let emerald = Color::new(18, 224, 110);
            let head_mint = Color::new(190, 255, 220);
            emerald
                .lerp(head_mint, trail.powf(3.0))
                .scale(glow * brightness)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_custom_leds(
    mapping: &ChannelMapping,
    per_led_colors: &[Color],
    animation: halo_core_types::CustomAnimationMode,
    motion: halo_core_types::CustomCycleMotion,
    speed: f32,
    sensitivity: f32,
    seconds: f64,
    globals: &RenderGlobals,
    bands: &[f32; 8],
    static_only: bool,
) -> Vec<Color> {
    use halo_core_types::{CustomAnimationMode, CustomCycleMotion, DeviceCategory, DeviceTemplate};

    let count = mapping.led_count;
    if count == 0 {
        return Vec::new();
    }

    let base: Vec<Color> = if per_led_colors.is_empty() {
        vec![globals.primary; count]
    } else if per_led_colors.len() >= count || animation == CustomAnimationMode::Static {
        (0..count)
            .map(|i| per_led_colors.get(i).copied().unwrap_or(Color::BLACK))
            .collect()
    } else {
        (0..count)
            .map(|i| {
                let frac =
                    (i as f32 / (count - 1).max(1) as f32) * (per_led_colors.len() - 1) as f32;
                let i0 = (frac.floor() as usize).min(per_led_colors.len() - 1);
                let i1 = (i0 + 1).min(per_led_colors.len() - 1);
                per_led_colors[i0].lerp(per_led_colors[i1], frac - frac.floor())
            })
            .collect()
    };

    if static_only || animation == CustomAnimationMode::Static {
        return base
            .into_iter()
            .map(|c| c.scale(globals.brightness))
            .collect();
    }

    match animation {
        CustomAnimationMode::Static => base
            .into_iter()
            .map(|c| c.scale(globals.brightness))
            .collect(),
        CustomAnimationMode::Breathing => {
            let rate = f64::from(speed.clamp(0.1, 3.0));
            let phase = (seconds * rate).rem_euclid(22.0) * std::f64::consts::TAU / 11.0;
            let wave = 0.5 - 0.5 * phase.cos();
            let floor = 0.08_f64.powf(2.2);
            let gain = (floor + (1.0 - floor) * wave.powf(1.8)).powf(1.0 / 2.2) as f32;
            base.into_iter()
                .map(|c| c.scale(gain * globals.brightness))
                .collect()
        }
        CustomAnimationMode::MusicReactive => {
            let positions = mapping.generate_led_positions();
            let sens = sensitivity.clamp(0.1, 3.0);
            let idle = 0.22 - 0.08 * (seconds as f32 * std::f32::consts::TAU / 7.0).cos();
            positions
                .into_iter()
                .enumerate()
                .map(|(i, pt)| {
                    let x = pt.x.clamp(0.0, 1.0);
                    let y = pt.y.clamp(0.0, 1.0);
                    let p = x * 7.0;
                    let bi = (p as usize).min(6);
                    let energy = bands[bi] + (bands[bi + 1] - bands[bi]) * (p - bi as f32);
                    let level = (energy * sens).clamp(0.0, 1.0);
                    let gain = level * (0.45 + 0.55 * ((y + level - 0.72) * 3.5).clamp(0.0, 1.0));
                    base[i].scale((idle + (1.0 - idle) * gain) * globals.brightness)
                })
                .collect()
        }
        CustomAnimationMode::Cycle => {
            if count == 1 {
                return vec![base[0].scale(globals.brightness)];
            }
            let rate = f64::from(speed.clamp(0.1, 3.0));
            let phase_norm = (seconds * rate * 0.45).rem_euclid(1.0) as f32;

            let is_ram = mapping.category == DeviceCategory::Ram
                || mapping.template == DeviceTemplate::RamStick;
            let is_circular_default = matches!(
                mapping.category,
                DeviceCategory::CaseFans | DeviceCategory::AioCooler | DeviceCategory::Gpu
            ) || matches!(
                mapping.template,
                DeviceTemplate::CaseFan
                    | DeviceTemplate::MirroredFanHub
                    | DeviceTemplate::AioPump
                    | DeviceTemplate::Gpu
            );
            let effective_motion = if is_ram {
                CustomCycleMotion::TopToBottom
            } else {
                match motion {
                    CustomCycleMotion::Auto => {
                        if is_circular_default {
                            CustomCycleMotion::Circular
                        } else {
                            CustomCycleMotion::TopToBottom
                        }
                    }
                    other => other,
                }
            };

            if is_ram {
                let shift = phase_norm * count as f32;
                return (0..count)
                    .map(|i| {
                        let pos = (i as f32 - shift).rem_euclid(count as f32);
                        let i0 = (pos.floor() as usize) % count;
                        let i1 = (i0 + 1) % count;
                        base[i0]
                            .lerp(base[i1], pos - pos.floor())
                            .scale(globals.brightness)
                    })
                    .collect();
            }

            let positions = mapping.generate_led_positions();
            match effective_motion {
                CustomCycleMotion::Circular => {
                    let native_ring = matches!(
                        mapping.template,
                        DeviceTemplate::CaseFan
                            | DeviceTemplate::MirroredFanHub
                            | DeviceTemplate::AioPump
                    ) && mapping.physical_positions.len() != count;
                    let ring_order: Vec<usize> = if native_ring {
                        (0..count).collect()
                    } else {
                        let min_x = positions.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
                        let max_x = positions
                            .iter()
                            .map(|p| p.x)
                            .fold(f32::NEG_INFINITY, f32::max);
                        let min_y = positions.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
                        let max_y = positions
                            .iter()
                            .map(|p| p.y)
                            .fold(f32::NEG_INFINITY, f32::max);
                        let cx = (min_x + max_x) * 0.5;
                        let cy = (min_y + max_y) * 0.5;
                        if (max_x - min_x) > 1e-4 && (max_y - min_y) > 1e-4 {
                            let mut order: Vec<usize> = (0..count).collect();
                            order.sort_by(|&a, &b| {
                                let aa = (positions[a].y - cy).atan2(positions[a].x - cx);
                                let ab = (positions[b].y - cy).atan2(positions[b].x - cx);
                                aa.total_cmp(&ab)
                            });
                            order
                        } else {
                            (0..count).collect()
                        }
                    };
                    let ring_colors: Vec<Color> = ring_order.iter().map(|&idx| base[idx]).collect();
                    let shift = phase_norm * count as f32;
                    let mut out = vec![Color::BLACK; count];
                    for (rank, &idx) in ring_order.iter().enumerate() {
                        let pos = (rank as f32 - shift).rem_euclid(count as f32);
                        let i0 = (pos.floor() as usize) % count;
                        let i1 = (i0 + 1) % count;
                        out[idx] = ring_colors[i0]
                            .lerp(ring_colors[i1], pos - pos.floor())
                            .scale(globals.brightness);
                    }
                    out
                }
                CustomCycleMotion::TopToBottom | CustomCycleMotion::Auto => {
                    let min_y = positions.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
                    let max_y = positions
                        .iter()
                        .map(|p| p.y)
                        .fold(f32::NEG_INFINITY, f32::max);
                    let span_y = max_y - min_y;
                    if span_y > 1e-4 {
                        let mut y_order: Vec<usize> = (0..count).collect();
                        y_order.sort_by(|&a, &b| {
                            positions[a]
                                .y
                                .total_cmp(&positions[b].y)
                                .then_with(|| positions[a].x.total_cmp(&positions[b].x))
                        });
                        let y_palette: Vec<Color> = y_order.iter().map(|&idx| base[idx]).collect();
                        (0..count)
                            .map(|i| {
                                let v = ((positions[i].y - min_y) / span_y).clamp(0.0, 1.0);
                                let u = (v - phase_norm).rem_euclid(1.0);
                                let pos = u * count as f32;
                                let i0 = (pos.floor() as usize) % count;
                                let i1 = (i0 + 1) % count;
                                y_palette[i0]
                                    .lerp(y_palette[i1], pos - pos.floor())
                                    .scale(globals.brightness)
                            })
                            .collect()
                    } else {
                        let shift = phase_norm * count as f32;
                        (0..count)
                            .map(|i| {
                                let pos = (i as f32 - shift).rem_euclid(count as f32);
                                let i0 = (pos.floor() as usize) % count;
                                let i1 = (i0 + 1) % count;
                                base[i0]
                                    .lerp(base[i1], pos - pos.floor())
                                    .scale(globals.brightness)
                            })
                            .collect()
                    }
                }
            }
        }
    }
}

fn grade_ambient_color(c: Color, mode: halo_core_types::AmbientPictureMode) -> Color {
    use halo_core_types::AmbientPictureMode;
    match mode {
        AmbientPictureMode::Standard => c,
        AmbientPictureMode::Vivid => {
            let max = c.r.max(c.g).max(c.b) as f32;
            let min = c.r.min(c.g).min(c.b) as f32;
            let mean = (c.r as f32 + c.g as f32 + c.b as f32) / 3.0;
            let boost = if max > min { 1.32 } else { 1.0 };
            Color::new(
                (mean + (c.r as f32 - mean) * boost).clamp(0.0, 255.0) as u8,
                (mean + (c.g as f32 - mean) * boost).clamp(0.0, 255.0) as u8,
                (mean + (c.b as f32 - mean) * boost).clamp(0.0, 255.0) as u8,
            )
        }
        AmbientPictureMode::Cinema => {
            let lift = |v: u8, mul: f32| -> u8 { (f32::from(v) * mul).clamp(0.0, 255.0) as u8 };
            Color::new(lift(c.r, 1.04), lift(c.g, 0.98), lift(c.b, 0.88))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use halo_core_types::DeviceTemplate;

    #[test]
    fn multi_stop_palette_and_screen_tint_are_rendered() {
        let colors = vec![
            Color::new(255, 0, 0),
            Color::new(0, 255, 0),
            Color::new(0, 0, 255),
        ];
        let wave = EffectSpec::RainbowCycle {
            speed: 1.,
            palette: Some(colors.clone()),
        };
        for (i, color) in colors.iter().enumerate() {
            assert_eq!(
                sample_effect(
                    Point2D {
                        x: i as f32 / 3.,
                        y: 0.
                    },
                    &wave,
                    0.
                ),
                *color
            );
        }
        assert_eq!(
            tint_ambient_color(Color::BLACK, Some(&colors)),
            Color::BLACK
        );
        assert_eq!(tint_ambient_color(Color::WHITE, Some(&colors)), colors[2]);
    }

    #[test]
    fn neon_custom_palette_stays_in_the_selected_color_range() {
        let effect = EffectSpec::NeonShift {
            speed: 1.0,
            brightness: 1.0,
            palette: Some(vec![Color::new(255, 0, 0), Color::new(0, 255, 0)]),
        };
        let point = Point2D { x: 0.3, y: 0.4 };
        let samples: Vec<_> = (0..10)
            .map(|i| sample_effect(point, &effect, i as f32))
            .collect();
        assert!(samples.iter().all(|c| c.b == 0));
        assert!(samples.iter().any(|c| *c != samples[0]));
    }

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
            palette: None,
        };
        assert_eq!(sample(&wave, 0., 0.), sample(&wave, 0.25, 5.));
        assert_ne!(sample(&wave, 0.25, 0.), sample(&wave, 0.25, 5.));
        let cycle = EffectSpec::RainbowCycle {
            speed: 1.,
            palette: None,
        };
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
    fn halo_iro_cycle_matches_rainbow_speed_and_visits_all_four_pastels() {
        let e = EffectSpec::HaloIro {
            speed: 1.0,
            brightness: 1.0,
            density: 1.0,
            angle_deg: 0.0,
            palette: None,
        };
        let globals = RenderGlobals {
            brightness: 1.0,
            speed: 1.0,
            ..Default::default()
        };
        let sample = |x, t| sample_live(Point2D { x, y: 0.5 }, &e, t, &globals, None, &[0.; 8]);
        // Single-zone temporal check over 12s cycle: pink -> lavender -> blue -> yellow
        let pink = sample(0.0, 0.0);
        let lavender = sample(0.0, 3.72);
        let blue = sample(0.0, 7.56);
        let yellow = sample(0.0, 9.96);
        assert!(pink.r > pink.g && pink.r > blue.r);
        assert!(lavender.b > lavender.g && lavender.r > blue.r);
        assert!(blue.b > blue.r && blue.g > pink.g);
        assert!(yellow.r > 235 && yellow.g > 225 && yellow.b < 190);
        // Multi-LED strip across spatial canvas spreads the 4-pastel gradient cleanly
        let renderer = CanvasRenderer::new();
        let strip = ChannelMapping {
            led_count_calibrated: true,
            sync_mode: None,
            device_id: "strip".into(),
            channel_index: 0,
            nickname: None,
            auto_nickname: String::new(),
            category: Default::default(),
            auto_classified: false,
            hidden: false,
            locked: false,
            physical_positions: vec![],
            template: DeviceTemplate::LedStrip,
            led_count: 16,
            mirrored_copies: 1,
            position: Point2D { x: 0.5, y: 0.1 },
            scale: 3.0,
            rotation_deg: 0.0,
            enabled: true,
        };
        let wide = EffectSpec::HaloIro {
            speed: 1.0,
            brightness: 1.0,
            density: 1.6,
            angle_deg: 0.0,
            palette: None,
        };
        let frame = renderer.render_live(&strip, &wide, None, 0.0, &globals, None, &[0.; 8]);
        assert_eq!(frame.len(), 16);
        assert!(frame
            .iter()
            .any(|c| c.r.saturating_sub(c.b) > 20 && c.r > 230));
        assert!(frame
            .iter()
            .any(|c| c.b.saturating_sub(c.r) > 40 && c.b > 230));
        assert!(frame.iter().any(|c| c.r > 235 && c.g > 225 && c.b < 200));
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
            locked: false,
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
            animation: halo_core_types::CustomAnimationMode::Static,
            motion: halo_core_types::CustomCycleMotion::Auto,
            speed: 1.0,
            sensitivity: 1.0,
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
                &EffectSpec::RainbowCycle {
                    speed: 1.,
                    palette: None,
                },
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
                    palette: None,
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
            locked: false,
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
            EffectSpec::AuroraDrift {
                speed: 0.6,
                palette: None,
            },
            EffectSpec::WarmCandle {
                speed: 0.4,
                palette: None,
            },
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
                palette: None,
            },
            EffectSpec::SpectrumWave {
                density: 1.,
                reverse: false,
                speed: 1.0,
                angle_deg: 0.0,
                saturation: 1.0,
                brightness: 1.0,
                palette: None,
            },
            EffectSpec::BreathingHalo {
                dual_color: true,
                primary: Color::BLACK,
                secondary: Color::WHITE,
                speed: 1.0,
                brightness: 1.0,
            },
            EffectSpec::AuroraDrift {
                speed: 1.0,
                palette: None,
            },
            EffectSpec::WarmCandle {
                speed: 1.0,
                palette: None,
            },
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
            EffectSpec::HaloIro {
                speed: 1.0,
                brightness: 1.0,
                density: 1.0,
                angle_deg: 0.0,
                palette: None,
            },
            EffectSpec::PastelDiffusion {
                speed: 1.0,
                brightness: 1.0,
                palette: None,
            },
            EffectSpec::SpectrumWave {
                density: 1.,
                reverse: false,
                speed: 1.0,
                angle_deg: 30.0,
                saturation: 1.0,
                brightness: 1.0,
                palette: None,
            },
            EffectSpec::BreathingHalo {
                dual_color: true,
                primary: Color::BLACK,
                secondary: Color::WHITE,
                speed: 1.0,
                brightness: 1.0,
            },
            EffectSpec::AuroraDrift {
                speed: 1.0,
                palette: None,
            },
            EffectSpec::WarmCandle {
                speed: 1.0,
                palette: None,
            },
        ];
        // Per-effect limits for 40 seconds of full-brightness output. The
        // gentler palettes should stay below the 12/255 contrast limit.
        for (effect, limit) in effects.iter().zip([10, 2, 10, 12, 8, 4]) {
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
                &EffectSpec::AuroraDrift {
                    speed: 0.6,
                    palette: None,
                },
                t,
                &g,
            );
            for (v, lo, hi) in [(a.r, 158, 200), (a.g, 161, 231), (a.b, 229, 234)] {
                assert!((lo..=hi).contains(&v), "aurora channel {v} out of palette");
            }
            let w = sample_with_globals(
                Point2D { x: 0.5, y: 0.5 },
                &EffectSpec::WarmCandle {
                    speed: 0.4,
                    palette: None,
                },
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
                palette: None,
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
            locked: false,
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
            picture_mode: halo_core_types::AmbientPictureMode::Standard,
            palette: None,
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
            picture_mode: halo_core_types::AmbientPictureMode::Standard,
            palette: None,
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

    #[test]
    fn phase3_effects_render_non_black_and_vary_over_time() {
        let renderer = CanvasRenderer::new();
        let globals = RenderGlobals::default();
        let effects = [
            EffectSpec::NeonShift {
                speed: 1.0,
                brightness: 1.0,
                palette: None,
            },
            EffectSpec::PlasmaFlow {
                speed: 1.0,
                density: 1.2,
                brightness: 1.0,
                palette: None,
            },
            EffectSpec::FireEmber {
                speed: 1.0,
                brightness: 1.0,
                palette: None,
            },
            EffectSpec::DigitalRain {
                speed: 1.0,
                density: 1.0,
                brightness: 1.0,
                palette: None,
            },
        ];
        for eff in &effects {
            let a = renderer.render_with_screen(&mapping(), eff, None, 0.25, &globals, None);
            let b = renderer.render_with_screen(&mapping(), eff, None, 1.75, &globals, None);
            assert!(
                a.iter().any(|c| *c != Color::BLACK),
                "{eff:?} rendered black"
            );
            assert_ne!(a, b, "{eff:?} did not animate");
        }
    }

    #[test]
    fn ambient_picture_modes_adjust_output() {
        let grid = quad_grid();
        let pt = Point2D { x: 0.2, y: 0.3 };
        let globals = RenderGlobals::default();
        let std_c = sample_with_screen(
            pt,
            &EffectSpec::AmbientScreen {
                speed: 1.0,
                brightness: 1.0,
                picture_mode: halo_core_types::AmbientPictureMode::Standard,
                palette: None,
            },
            0.0,
            &globals,
            Some(&grid),
        );
        let cinema_c = sample_with_screen(
            pt,
            &EffectSpec::AmbientScreen {
                speed: 1.0,
                brightness: 1.0,
                picture_mode: halo_core_types::AmbientPictureMode::Cinema,
                palette: None,
            },
            0.0,
            &globals,
            Some(&grid),
        );
        assert_ne!(std_c, cinema_c);
    }

    #[test]
    fn halo_iro_density_and_angle_control_gradient() {
        let renderer = CanvasRenderer::new();
        let globals = RenderGlobals::default();
        let grid_mapping = ChannelMapping {
            led_count_calibrated: true,
            sync_mode: None,
            device_id: "kb".into(),
            channel_index: 0,
            nickname: None,
            auto_nickname: String::new(),
            category: Default::default(),
            auto_classified: false,
            hidden: false,
            locked: false,
            physical_positions: vec![],
            template: DeviceTemplate::Keyboard,
            led_count: 16,
            mirrored_copies: 1,
            position: Point2D { x: 0.5, y: 0.5 },
            scale: 2.0,
            rotation_deg: 0.0,
            enabled: true,
        };
        let a = renderer.render_live(
            &grid_mapping,
            &EffectSpec::HaloIro {
                speed: 1.0,
                brightness: 1.0,
                density: 1.0,
                angle_deg: 0.0,
                palette: None,
            },
            None,
            0.0,
            &globals,
            None,
            &[0.; 8],
        );
        let b = renderer.render_live(
            &grid_mapping,
            &EffectSpec::HaloIro {
                speed: 1.0,
                brightness: 1.0,
                density: 2.5,
                angle_deg: 90.0,
                palette: None,
            },
            None,
            0.0,
            &globals,
            None,
            &[0.; 8],
        );
        assert_ne!(a, b);
    }

    #[test]
    fn halo_iro_v2_cycles_lavender_pink_warm_orange_yellow() {
        let e = EffectSpec::HaloIroV2 {
            speed: 1.0,
            brightness: 1.0,
            density: 1.0,
            angle_deg: 0.0,
            palette: None,
        };
        let globals = RenderGlobals {
            brightness: 1.0,
            speed: 1.0,
            ..Default::default()
        };
        let at = |t| sample_live(Point2D { x: 0.0, y: 0.5 }, &e, t, &globals, None, &[0.; 8]);
        // Smooth 12s loop: Lavender (0s) -> Pink (4s) -> Warm Orange-Yellow (8s) -> Lavender (12s)
        let lavender = at(0.0);
        let pink = at(4.0);
        let warm = at(8.0);
        let wrap = at(12.0);
        assert_eq!(lavender, wrap);
        assert!(lavender.b > lavender.r && lavender.r > lavender.g);
        assert!(pink.r == 255 && pink.b > pink.g && pink.g < 100);
        assert!(warm.r == 255 && warm.g > 180 && warm.b < 90);
    }

    #[test]
    fn custom_leds_supports_animations_and_component_cycle_motions() {
        use halo_core_types::{
            CustomAnimationMode, CustomCycleMotion, DeviceCategory, DeviceTemplate,
        };

        let r = CanvasRenderer::new();
        let g = RenderGlobals {
            brightness: 1.0,
            speed: 1.0,
            ..Default::default()
        };
        let red = Color::new(255, 40, 40);
        let blue = Color::new(40, 120, 255);
        let yellow = Color::new(255, 210, 50);
        let green = Color::new(50, 230, 130);

        let make_mapping =
            |leds: usize, category: DeviceCategory, template: DeviceTemplate| ChannelMapping {
                led_count_calibrated: false,
                sync_mode: None,
                device_id: "virtual::test".into(),
                channel_index: 0,
                nickname: None,
                auto_nickname: String::new(),
                category,
                auto_classified: true,
                hidden: false,
                locked: false,
                physical_positions: vec![],
                template,
                led_count: leds,
                mirrored_copies: 1,
                position: Point2D { x: 0.5, y: 0.5 },
                scale: 1.0,
                rotation_deg: 0.0,
                enabled: true,
            };

        // Breathing retains painted ratios while modulating amplitude smoothly.
        let ram = make_mapping(4, DeviceCategory::Ram, DeviceTemplate::RamStick);
        let breath_spec = EffectSpec::CustomLeds {
            per_led_colors: vec![red, blue, yellow, green],
            animation: CustomAnimationMode::Breathing,
            motion: CustomCycleMotion::Auto,
            speed: 1.0,
            sensitivity: 1.0,
        };
        let b0 = r.render_live(&ram, &breath_spec, None, 0.0, &g, None, &[0.; 8]);
        let b_peak = r.render_live(&ram, &breath_spec, None, 5.5, &g, None, &[0.; 8]);
        assert!(b_peak[0].r > b0[0].r && b_peak[1].b > b0[1].b);

        // RAM Cycle always flows top-to-bottom even if Circular is requested.
        let ram_cycle = EffectSpec::CustomLeds {
            per_led_colors: vec![red, blue, yellow, green],
            animation: CustomAnimationMode::Cycle,
            motion: CustomCycleMotion::Circular,
            speed: 1.0,
            sensitivity: 1.0,
        };
        let c0 = r.render_live(&ram, &ram_cycle, None, 0.0, &g, None, &[0.; 8]);
        let c1 = r.render_live(
            &ram,
            &ram_cycle,
            None,
            1.0 / (0.45 * 4.0),
            &g,
            None,
            &[0.; 8],
        );
        assert_eq!(c0, vec![red, blue, yellow, green]);
        assert_eq!(c1[1], red);

        // Case fan differs meaningfully between Circular and Top-to-Bottom cycle.
        let fan = make_mapping(8, DeviceCategory::CaseFans, DeviceTemplate::MirroredFanHub);
        let fan_colors = vec![red, red, blue, blue, yellow, yellow, green, green];
        let fan_circ = EffectSpec::CustomLeds {
            per_led_colors: fan_colors.clone(),
            animation: CustomAnimationMode::Cycle,
            motion: CustomCycleMotion::Circular,
            speed: 1.0,
            sensitivity: 1.0,
        };
        let fan_tb = EffectSpec::CustomLeds {
            per_led_colors: fan_colors,
            animation: CustomAnimationMode::Cycle,
            motion: CustomCycleMotion::TopToBottom,
            speed: 1.0,
            sensitivity: 1.0,
        };
        let fc = r.render_live(&fan, &fan_circ, None, 0.5, &g, None, &[0.; 8]);
        let ftb = r.render_live(&fan, &fan_tb, None, 0.5, &g, None, &[0.; 8]);
        assert_ne!(fc, ftb);

        // Music Reactive responds to audio bands on custom painted colors.
        let music_spec = EffectSpec::CustomLeds {
            per_led_colors: vec![red, blue, yellow, green],
            animation: CustomAnimationMode::MusicReactive,
            motion: CustomCycleMotion::Auto,
            speed: 1.0,
            sensitivity: 1.5,
        };
        let quiet = r.render_live(&ram, &music_spec, None, 0.0, &g, None, &[0.; 8]);
        let loud = r.render_live(&ram, &music_spec, None, 0.0, &g, None, &[0.9; 8]);
        assert!(loud[0].r > quiet[0].r);
    }
}
