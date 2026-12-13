//! User-mode Windows audio output metering. Independent of the NVIDIA
//! session, so a playback meter works without a GPU or a vendor DLL.
use ::windows::Win32::{
    Media::Audio::{
        eMultimedia, eRender, Endpoints::IAudioMeterInformation, IAudioCaptureClient, IAudioClient,
        IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
    },
    System::Com::*,
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: scoped to the initializing thread, once per successful initialization.
        unsafe { CoUninitialize() }
    }
}
/// Keep all endpoint objects and the worker's WinRT tasks within the MTA.
pub fn with_meter(run: impl FnOnce(&mut Meter)) -> ::windows::core::Result<()> {
    // SAFETY: no pointers escape, and Apartment balances both S_OK and S_FALSE.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
    }
    let _apartment = Apartment;
    run(&mut Meter::default());
    Ok(())
}

#[derive(Default)]
pub struct Meter {
    endpoint: Option<IAudioMeterInformation>,
    stream: Option<Loopback>,
    retry: Option<std::time::Instant>,
    levels: [f32; 8],
}

impl Meter {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    fn connect(&mut self) -> ::windows::core::Result<()> {
        // SAFETY: scoped to the playback worker's COM apartment. No input endpoint.
        unsafe {
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let d = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            self.stream = d
                .Activate::<IAudioClient>(CLSCTX_ALL, None)
                .and_then(Loopback::start)
                .ok();
            self.endpoint = if self.stream.is_none() {
                Some(d.Activate(CLSCTX_ALL, None)?)
            } else {
                None
            };
        }
        Ok(())
    }
    pub fn sample(&mut self) -> [f32; 8] {
        let now = std::time::Instant::now();
        if self.stream.is_none() && self.retry.is_none_or(|t| now >= t) {
            self.retry = Some(now + std::time::Duration::from_secs(3));
            let _ = self.connect();
        }
        let input = if let Some(stream) = &mut self.stream {
            stream.drain().unwrap_or_else(|_| {
                self.stream = None;
                [0.; 8]
            })
        } else {
            // SAFETY: fallback for drivers that reject shared loopback conversion.
            let peak = self
                .endpoint
                .as_ref()
                .and_then(|e| unsafe { e.GetPeakValue().ok() })
                .unwrap_or(0.);
            [peak.sqrt(); 8]
        };
        for (level, v) in self.levels.iter_mut().zip(input) {
            *level = if v > *level {
                *level * 0.28 + v * 0.72
            } else {
                *level * 0.89 + v * 0.11
            };
        }
        self.levels
    }
}

struct Loopback {
    client: IAudioClient,
    reader: IAudioCaptureClient,
    analyzer: Analyzer,
}
impl Loopback {
    fn start(client: IAudioClient) -> ::windows::core::Result<Self> {
        // Request a fixed sample layout. WASAPI converts the endpoint mix in shared mode.
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 2,
            nSamplesPerSec: 48000,
            nAvgBytesPerSec: 192000,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: valid stack format for Initialize. Both interfaces stay in the worker.
        unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
                1_500_000,
                0,
                &format,
                None,
            )?;
            let reader = client.GetService::<IAudioCaptureClient>()?;
            client.Start()?;
            Ok(Self {
                client,
                reader,
                analyzer: Analyzer::default(),
            })
        }
    }
    fn drain(&mut self) -> ::windows::core::Result<[f32; 8]> {
        let mut peaks = [0.; 8];
        for _ in 0..16 {
            // SAFETY: a successful GetBuffer owns frames * 4 initialized bytes
            // until ReleaseBuffer, except for silent packets which need no read.
            unsafe {
                if self.reader.GetNextPacketSize()? == 0 {
                    break;
                }
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.reader
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if frames == 0 {
                    break;
                }
                if flags & 1 != 0 {
                    self.analyzer = Analyzer::default();
                }
                if flags & 2 == 0 && !data.is_null() {
                    for f in std::slice::from_raw_parts(data, frames as usize * 4)
                        .as_chunks::<4>()
                        .0
                    {
                        let l = i16::from_le_bytes([f[0], f[1]]);
                        let r = i16::from_le_bytes([f[2], f[3]]);
                        self.analyzer
                            .push((f32::from(l) + f32::from(r)) / 65536., &mut peaks);
                    }
                } else {
                    self.analyzer = Analyzer::default();
                }
                self.reader.ReleaseBuffer(frames)?;
            }
        }
        Ok(peaks.map(|v| (v * 3.).min(1.).sqrt()))
    }
}
impl Drop for Loopback {
    fn drop(&mut self) {
        // SAFETY: only constructed on successful Start, released before COM teardown.
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

// Adjacent low-pass differences, approximately octave spaced from 85 Hz to 8 kHz.
#[derive(Default)]
struct Analyzer {
    stages: [[f32; 2]; 7],
}
impl Analyzer {
    fn push(&mut self, x: f32, peaks: &mut [f32; 8]) {
        let mut last = 0.;
        for (i, k) in [0.0111, 0.022, 0.0435, 0.0852, 0.163, 0.3, 0.65]
            .into_iter()
            .enumerate()
        {
            let s = &mut self.stages[i];
            s[0] += k * (x - s[0]);
            s[1] += k * (s[0] - s[1]);
            peaks[i] = peaks[i].max((s[1] - last).abs());
            last = s[1];
        }
        peaks[7] = peaks[7].max((x - last).abs());
    }
}

#[test]
fn separates_low_and_high_tones() {
    let analyze = |hz: f32| {
        let mut a = Analyzer::default();
        let mut peaks = [0.; 8];
        for i in 0..4800 {
            a.push(
                (i as f32 * std::f32::consts::TAU * hz / 48000.).sin(),
                &mut peaks,
            );
        }
        peaks
    };
    let low = analyze(50.);
    let high = analyze(6000.);
    assert!(low[0] > low[7] * 5. && high[7] > high[0] * 5.);
}
