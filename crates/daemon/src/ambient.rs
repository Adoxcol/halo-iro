//! Monitor Ambient Sync capture worker: a dedicated thread that uses DXGI
//! Desktop Duplication to downscale the primary monitor into a small color
//! grid and feeds it to `Lighting::set_screen` for `EffectSpec::AmbientScreen`.
//!
//! The worker only runs while `AmbientScreen` is selected globally or as a
//! device effect override, is capped at ~20 FPS, and releases the
//! `IDXGIOutputDuplication` cleanly when the effect changes or the OS reports
//! `DXGI_ERROR_ACCESS_LOST` (UAC prompts, lock screen, secure desktop).
//! All DXGI/D3D11 COM FFI is strictly isolated in this module.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use halo_core_types::{EffectSpec, HaloConfig};

/// Downscaled capture grid dimensions (16:9, matching the ambient canvas).
pub const GRID_W: usize = 16;
pub const GRID_H: usize = 9;

/// Publish cadence cap for the capture loop (~20 FPS).
const TICK: std::time::Duration = std::time::Duration::from_millis(50);
/// How often the on-disk config is re-read to evaluate the effect gate.
const GATE_POLL: std::time::Duration = std::time::Duration::from_millis(250);

/// Pure gate: true when `AmbientScreen` is the active global effect or the
/// effect override of any mapped device. Unit-testable without Win32.
pub fn ambient_selected(cfg: &HaloConfig) -> bool {
    if cfg.room.strips.iter().any(|s| {
        s.connect
            && !s.hidden
            && s.power
            && !s.sync
            && s.effect == halo_core_types::room::RoomEffect::Ambient
    }) {
        return true;
    }
    if matches!(cfg.active_effect, EffectSpec::AmbientScreen { .. }) {
        return true;
    }
    cfg.device_overrides
        .values()
        .any(|o| matches!(o.effect_override, Some(EffectSpec::AmbientScreen { .. })))
}

/// Spawn the capture worker thread. Shares the render loop's `stopping` flag
/// so daemon shutdown/reload tears the duplication down immediately.
pub fn start(rig: Arc<crate::commands::Rig>, stopping: Arc<AtomicBool>) {
    std::thread::Builder::new()
        .name("halo-ambient".into())
        .spawn(move || worker(rig, stopping))
        .ok();
}

/// Publish a grid update (or clear) into the rig under a brief lock. No
/// hardware I/O happens here; the render loop picks the grid up on its next
/// `render_plan` snapshot.
fn set_screen(rig: &Arc<crate::commands::Rig>, grid: Option<halo_effect_engine::ScreenGrid>) {
    if let Ok(mut guard) = rig.lock() {
        if let Ok(l) = guard.as_mut() {
            l.set_screen(grid);
        }
    }
}

#[cfg(windows)]
fn worker(rig: Arc<crate::commands::Rig>, stopping: Arc<AtomicBool>) {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    // MTA so the worker never blocks the STA main threads; failures (e.g. a
    // hostile apartment state) simply disable ambient sync for this session.
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        return;
    }

    let mut capture: Option<Capture> = None;
    let mut published = false;
    let mut last_gate = std::time::Instant::now() - GATE_POLL;
    let mut selected = crate::commands::load_config()
        .map(|c| ambient_selected(&c))
        .unwrap_or(false);

    while !stopping.load(Ordering::Relaxed) {
        let tick_start = std::time::Instant::now();
        if last_gate.elapsed() >= GATE_POLL {
            last_gate = std::time::Instant::now();
            if let Ok(guard) = rig.try_lock() {
                if let Ok(r) = guard.as_ref() {
                    selected = ambient_selected(&r.config);
                }
            }
            if !selected {
                // Effect deselected: release the duplication and fall back to
                // the renderer's diffusion palette.
                capture = None;
            }
        }
        if selected {
            let mut cap = capture.take();
            if cap.is_none() {
                cap = Capture::init();
            }
            match cap {
                Some(mut c) => match c.grab_frame() {
                    Ok(Some(grid)) => {
                        set_screen(&rig, Some(grid));
                        published = true;
                        capture = Some(c);
                    }
                    Ok(None) => {
                        // No new frame within this tick (or a transient map
                        // failure); keep the last published grid alive.
                        capture = Some(c);
                    }
                    Err(()) => {
                        // ACCESS_LOST or another fatal capture error: drop the
                        // duplication, clear the grid (diffusion fallback), and
                        // re-initialize on a later tick once the desktop is
                        // available again.
                        set_screen(&rig, None);
                        published = false;
                        capture = None;
                    }
                },
                None => {
                    // Desktop duplication unavailable (secure desktop, RDP,
                    // no adapter): keep the calm diffusion fallback.
                    if published {
                        set_screen(&rig, None);
                        published = false;
                    }
                }
            }
        } else if published {
            set_screen(&rig, None);
            published = false;
        }
        let waited = tick_start.elapsed().as_secs_f64() * 1000.0;
        if waited < TICK.as_secs_f64() * 1000.0 {
            std::thread::sleep(TICK - std::time::Duration::from_secs_f64(waited / 1000.0));
        }
    }

    drop(capture);
    unsafe {
        CoUninitialize();
    }
}

/// Live DXGI Desktop Duplication session plus the D3D11 staging path used to
/// downscale one desktop frame to [`GRID_W`]x[`GRID_H`] on the GPU.
#[cfg(windows)]
struct Capture {
    duplication: windows::Win32::Graphics::Dxgi::IDXGIOutputDuplication,
    device: windows::Win32::Graphics::Direct3D11::ID3D11Device,
    context: windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
    staging: Option<windows::Win32::Graphics::Direct3D11::ID3D11Texture2D>,
    staging_w: u32,
    staging_h: u32,
    staging_fmt: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT,
}

#[cfg(windows)]
fn half_to_f32(bits: u16) -> f32 {
    let sign = ((bits >> 15) & 1) as u32;
    let exp = ((bits >> 10) & 0x1f) as u32;
    let frac = (bits & 0x03ff) as u32;
    let f = if exp == 0 {
        if frac == 0 {
            return if sign != 0 { -0.0 } else { 0.0 };
        }
        let mut e = -14i32;
        let mut m = frac;
        while (m & 0x0400) == 0 {
            m <<= 1;
            e -= 1;
        }
        m &= 0x03ff;
        let f_exp = (e + 127) as u32;
        f32::from_bits((sign << 31) | (f_exp << 23) | (m << 13))
    } else if exp == 31 {
        return 0.0;
    } else {
        let f_exp = exp + 112;
        f32::from_bits((sign << 31) | (f_exp << 23) | (frac << 13))
    };
    if f.is_finite() {
        f
    } else {
        0.0
    }
}

#[cfg(windows)]
fn linear_to_srgb_u8(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

#[cfg(windows)]
impl Capture {
    /// Build the duplication session for the primary monitor of adapter 0.
    /// `None` on any failure; the worker retries on a later tick.
    fn init() -> Option<Capture> {
        use windows::core::Interface as _;
        use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
        use windows::Win32::Graphics::Direct3D11::{
            D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, D3D11_CREATE_DEVICE_FLAG,
            D3D11_SDK_VERSION,
        };
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput1};

        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            let adapter = factory.EnumAdapters(0).ok()?;
            let output = adapter.EnumOutputs(0).ok()?;
            let output1 = output.cast::<IDXGIOutput1>().ok()?;

            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                windows::Win32::Foundation::HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .ok()?;
            let device = device?;
            let context = context?;
            let duplication = output1.DuplicateOutput(&device).ok()?;
            Some(Capture {
                duplication,
                device,
                context,
                staging: None,
                staging_w: 0,
                staging_h: 0,
                staging_fmt: DXGI_FORMAT_UNKNOWN,
            })
        }
    }

    fn ensure_staging(
        &mut self,
        w: u32,
        h: u32,
        fmt: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT,
    ) -> Option<&windows::Win32::Graphics::Direct3D11::ID3D11Texture2D> {
        use windows::Win32::Graphics::Direct3D11::{
            ID3D11Texture2D, D3D11_CPU_ACCESS_READ, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
        };
        use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

        if self.staging.is_some()
            && self.staging_w == w
            && self.staging_h == h
            && self.staging_fmt == fmt
        {
            return self.staging.as_ref();
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: fmt,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut next: Option<ID3D11Texture2D> = None;
        unsafe {
            self.device
                .CreateTexture2D(&desc, None, Some(&mut next))
                .ok()?;
        }
        self.staging = next;
        self.staging_w = w;
        self.staging_h = h;
        self.staging_fmt = fmt;
        self.staging.as_ref()
    }

    /// Grab at most one desktop frame and sample it across the full screen into a
    /// [`GRID_W`]x[`GRID_H`] [`ScreenGrid`].
    fn grab_frame(&mut self) -> Result<Option<halo_effect_engine::ScreenGrid>, ()> {
        use windows::core::Interface as _;
        use windows::Win32::Graphics::Direct3D11::{
            ID3D11Texture2D, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_TEXTURE2D_DESC,
        };
        use windows::Win32::Graphics::Dxgi::Common::{
            DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM,
        };
        use windows::Win32::Graphics::Dxgi::{DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO};

        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource = None;
        unsafe {
            match self
                .duplication
                .AcquireNextFrame(0, &mut info, &mut resource)
            {
                Ok(()) => {}
                Err(e) => {
                    if e.code() == DXGI_ERROR_WAIT_TIMEOUT {
                        return Ok(None);
                    }
                    return Err(());
                }
            }
        }
        let Some(resource) = resource else {
            unsafe {
                let _ = self.duplication.ReleaseFrame();
            }
            return Ok(None);
        };
        let Ok(texture) = resource.cast::<ID3D11Texture2D>() else {
            unsafe {
                let _ = self.duplication.ReleaseFrame();
            }
            return Err(());
        };
        unsafe {
            let mut tex_desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut tex_desc);
            let bpp = match tex_desc.Format {
                DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM => 4usize,
                DXGI_FORMAT_R16G16B16A16_FLOAT => 8usize,
                _ => {
                    let _ = self.duplication.ReleaseFrame();
                    return Ok(None);
                }
            };
            if tex_desc.Width == 0 || tex_desc.Height == 0 {
                let _ = self.duplication.ReleaseFrame();
                return Ok(None);
            }
            let w = tex_desc.Width;
            let h = tex_desc.Height;
            let fmt = tex_desc.Format;
            let Some(staging) = self.ensure_staging(w, h, fmt).cloned() else {
                let _ = self.duplication.ReleaseFrame();
                return Ok(None);
            };
            self.context.CopyResource(&staging, &texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if self
                .context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .is_err()
            {
                let _ = self.duplication.ReleaseFrame();
                return Ok(None);
            }
            let pitch = mapped.RowPitch as usize;
            let min_row_bytes = (w as usize).saturating_mul(bpp);
            let mut pixels = Vec::with_capacity(GRID_W * GRID_H);
            if !mapped.pData.is_null() && pitch >= min_row_bytes {
                let total_bytes = pitch.saturating_mul(h as usize);
                let data = std::slice::from_raw_parts(mapped.pData as *const u8, total_bytes);
                for gy in 0..GRID_H {
                    let sy = ((gy * 2 + 1) * (h as usize) / (GRID_H * 2)).min(h as usize - 1);
                    let row_off = sy * pitch;
                    for gx in 0..GRID_W {
                        let sx = ((gx * 2 + 1) * (w as usize) / (GRID_W * 2)).min(w as usize - 1);
                        let off = row_off + sx * bpp;
                        if off + bpp > data.len() {
                            pixels.push(halo_core_types::Color::BLACK);
                            continue;
                        }
                        let color = if fmt == DXGI_FORMAT_B8G8R8A8_UNORM {
                            halo_core_types::Color {
                                r: data[off + 2],
                                g: data[off + 1],
                                b: data[off],
                            }
                        } else if fmt == DXGI_FORMAT_R8G8B8A8_UNORM {
                            halo_core_types::Color {
                                r: data[off],
                                g: data[off + 1],
                                b: data[off + 2],
                            }
                        } else {
                            let r = half_to_f32(u16::from_le_bytes([data[off], data[off + 1]]));
                            let g = half_to_f32(u16::from_le_bytes([data[off + 2], data[off + 3]]));
                            let b = half_to_f32(u16::from_le_bytes([data[off + 4], data[off + 5]]));
                            halo_core_types::Color {
                                r: linear_to_srgb_u8(r),
                                g: linear_to_srgb_u8(g),
                                b: linear_to_srgb_u8(b),
                            }
                        };
                        pixels.push(color);
                    }
                }
            }
            self.context.Unmap(&staging, 0);
            let _ = self.duplication.ReleaseFrame();
            if pixels.len() != GRID_W * GRID_H {
                return Ok(None);
            }
            Ok(Some(halo_effect_engine::ScreenGrid {
                width: GRID_W,
                height: GRID_H,
                pixels,
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use halo_core_types::{DeviceOverride, EffectSpec};
    use std::collections::HashMap;

    fn cfg_with(effect: EffectSpec, overrides: HashMap<String, DeviceOverride>) -> HaloConfig {
        HaloConfig {
            active_effect: effect,
            device_overrides: overrides,
            ..Default::default()
        }
    }

    #[test]
    fn gate_off_for_other_effects() {
        let cfg = cfg_with(EffectSpec::default(), HashMap::new());
        assert!(!ambient_selected(&cfg));
    }

    #[test]
    fn gate_on_for_global_ambient_screen() {
        let cfg = cfg_with(
            EffectSpec::AmbientScreen {
                speed: 1.0,
                brightness: 0.8,
                picture_mode: Default::default(),
                palette: None,
            },
            HashMap::new(),
        );
        assert!(ambient_selected(&cfg));
    }

    #[test]
    fn gate_on_for_device_override_only() {
        let mut overrides = HashMap::new();
        overrides.insert(
            "kb-0".to_string(),
            DeviceOverride {
                sync_mode: None,
                brightness_override: None,
                effect_override: Some(EffectSpec::AmbientScreen {
                    speed: 1.0,
                    brightness: 1.0,
                    picture_mode: Default::default(),
                    palette: None,
                }),
                color_override: None,
            },
        );
        let cfg = cfg_with(EffectSpec::default(), overrides);
        assert!(ambient_selected(&cfg));
    }

    #[test]
    fn gate_ignores_unrelated_device_overrides() {
        let mut overrides = HashMap::new();
        overrides.insert(
            "kb-0".to_string(),
            DeviceOverride {
                sync_mode: None,
                brightness_override: Some(0.5),
                effect_override: Some(EffectSpec::WarmCandle {
                    speed: 1.0,
                    palette: None,
                }),
                color_override: None,
            },
        );
        let cfg = cfg_with(EffectSpec::default(), overrides);
        assert!(!ambient_selected(&cfg));
    }
}
