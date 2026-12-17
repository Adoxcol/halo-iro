//! Output reports captured from Antler on an A75 ANSI (352D:2383).
use halo_core_types::{
    ChannelInfo, Color, DeviceBus, DeviceDescriptor, DeviceError, RgbDevice, A75_ANSI_KEYS,
};
use hidapi::{DeviceInfo, HidApi, HidDevice, HidError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Upper bound for explicitly requested experimental animation.
const FRAME_INTERVAL: Duration = Duration::from_millis(125);
const TIMEOUT_PAUSE: Duration = Duration::from_millis(3);
type KeyFrame = [Color; A75_ANSI_KEYS.len()];

#[derive(Default)]
struct OutputState {
    last_frame: Option<KeyFrame>,
    last_start: Option<Instant>,
    /// Newest frame withheld by the 125 ms cadence (latest-frame
    /// coalescing). Flushed on the next cadence tick so paced writers
    /// never lose the most recent colors and never send stale ones.
    pending: Option<KeyFrame>,
}

impl OutputState {
    /// A delay means that no reports were sent. Only a complete frame enters the cache.
    fn submit(
        &mut self,
        now: Instant,
        frame: &KeyFrame,
        send: impl FnOnce(&KeyFrame) -> Result<(), DeviceError>,
    ) -> Result<Option<Duration>, DeviceError> {
        if self.last_frame.as_ref() == Some(frame) && self.pending.is_none() {
            return Ok(None);
        }
        if let Some(start) = self.last_start {
            let delay = FRAME_INTERVAL.saturating_sub(now.duration_since(start));
            if !delay.is_zero() {
                // Coalesce: remember the newest frame so the next cadence
                // tick always has something current to send. A frame that
                // merely repeats the last sent one never displaces a newer
                // pending frame.
                if Some(frame) != self.last_frame.as_ref() || self.pending.is_none() {
                    self.pending = Some(*frame);
                }
                return Ok(Some(delay));
            }
        }
        // Cadence elapsed. When the arriving frame only repeats what we
        // already sent, flush the coalesced pending frame instead; otherwise
        // the arriving frame is the newest and wins. Either way exactly one
        // frame goes out per tick, in order.
        let outgoing = if Some(frame) == self.last_frame.as_ref() {
            self.pending.take()
        } else {
            self.pending = None;
            Some(*frame)
        };
        let Some(outgoing) = outgoing.filter(|f| Some(f) != self.last_frame.as_ref()) else {
            return Ok(None);
        };
        self.last_start = Some(now);
        self.last_frame = None;
        send(&outgoing)?;
        self.last_frame = Some(outgoing);
        Ok(None)
    }
}

fn accepts(vid: u16, pid: u16, interface: i32, page: u16, usage: u16) -> bool {
    (vid, pid, interface, page, usage) == (0x352D, 0x2383, 1, 0xFF00, 0)
}

fn matches(info: &DeviceInfo) -> bool {
    accepts(
        info.vendor_id(),
        info.product_id(),
        info.interface_number(),
        info.usage_page(),
        info.usage(),
    ) && info
        .product_string()
        .is_some_and(|s| s.eq_ignore_ascii_case("Drunkdeer A75 ANSI"))
}

fn io(e: HidError) -> DeviceError {
    DeviceError::Io(e.to_string())
}

fn write_frame(
    colors: &[Color],
    mut output: impl FnMut(&[u8; 64]) -> Result<usize, DeviceError>,
) -> Result<(), DeviceError> {
    if colors.len() != A75_ANSI_KEYS.len() {
        return Err(DeviceError::Io(format!(
            "A75 needs 82 key colors, received {}",
            colors.len()
        )));
    }
    for (keys, chunk) in A75_ANSI_KEYS.chunks(13).zip(colors.chunks(13)) {
        let mut packet = [0u8; 64];
        packet[..9].copy_from_slice(&[4, 0xae, 1, 0, 0, 0x13, 6, 9, 0xff]);
        let mut offset = 9;
        for (&id, color) in keys.iter().zip(chunk) {
            packet[offset..offset + 4].copy_from_slice(&[id, color.r, color.g, color.b]);
            offset += 4;
        }
        packet[offset] = 0xff;
        if output(&packet)? != packet.len() {
            return Err(DeviceError::Io("Short A75 output report".into()));
        }
    }
    Ok(())
}

#[derive(Default, Debug)]
struct TransferStats {
    sent: u64,
    packet_acks: u64,
    packet_timeouts: u64,
    final_acks: u64,
    final_timeouts: u64,
    drained: u64,
    ignored: u64,
}

trait Transport {
    fn send(&mut self, report: &[u8; 64]) -> Result<usize, DeviceError>;
    fn receive(&mut self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, DeviceError>;
}

impl Transport for HidDevice {
    fn send(&mut self, report: &[u8; 64]) -> Result<usize, DeviceError> {
        self.write(report).map_err(io)
    }
    fn receive(&mut self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, DeviceError> {
        self.read_timeout(buf, timeout_ms).map_err(io)
    }
}

// The Antler fixtures cover OUT only. Count a command echo as a candidate ACK,
// never an unrelated input/heartbeat. When key data is echoed, check it too.
fn wait_ack(
    hid: &mut impl Transport,
    packet: &[u8; 64],
    budget_ms: i32,
    stats: &mut TransferStats,
) -> Result<bool, DeviceError> {
    let start = Instant::now();
    let mut buf = [0; 65];
    for _ in 0..32 {
        let remaining = budget_ms - start.elapsed().as_millis() as i32;
        if remaining <= 0 {
            break;
        }
        let n = hid.receive(&mut buf, remaining)?;
        if n == 0 {
            break;
        }
        let reply = &buf[..n];
        if reply.starts_with(&packet[..3])
            && (reply.len() <= 9 || reply[9..].iter().all(|&b| b == 0) || reply == packet)
        {
            return Ok(true);
        }
        stats.ignored += 1;
    }
    Ok(false)
}

fn transfer(
    hid: &mut impl Transport,
    colors: &KeyFrame,
    stats: &mut TransferStats,
) -> Result<(), DeviceError> {
    let mut stale = [0; 65];
    for _ in 0..16 {
        if hid.receive(&mut stale, 1)? == 0 {
            break;
        }
        stats.drained += 1;
    }
    let mut index = 0;
    write_frame(colors, |packet| {
        let n = hid.send(packet)?;
        if n != packet.len() {
            return Ok(n);
        }
        index += 1;
        stats.sent += 1;
        if wait_ack(hid, packet, 15, stats)? {
            stats.packet_acks += 1;
        } else {
            // Never retry a potentially persistent profile write on timeout.
            stats.packet_timeouts += 1;
            if stats.packet_timeouts.is_power_of_two() {
                eprintln!(
                    "A75 packet {index}/7 ACK timeout ({} total)",
                    stats.packet_timeouts
                );
            }
            std::thread::sleep(TIMEOUT_PAUSE);
        }
        if index == 7 {
            if wait_ack(hid, packet, 25, stats)? {
                stats.final_acks += 1;
            } else {
                stats.final_timeouts += 1;
                if stats.final_timeouts.is_power_of_two() {
                    eprintln!("A75 final ACK timeout ({} total)", stats.final_timeouts);
                }
            }
        }
        Ok(n)
    })
}

pub struct DrunkDeerA75Driver {
    stats: TransferStats,
    output: OutputState,
    descriptor: DeviceDescriptor,
    handle: Mutex<HidDevice>,
}

impl DrunkDeerA75Driver {
    fn descriptor_info() -> DeviceDescriptor {
        DeviceDescriptor {
            is_webhid_peripheral: true,
            default_sync_mode: halo_core_types::DeviceSyncMode::StaticOnly,
            id: "drunkdeer-a75".into(),
            vendor: "DrunkDeer".into(),
            model: "A75 ANSI".into(),
            bus: DeviceBus::UsbHid,
            requires_pawnio: false,
            fully_supported: true,
            channels: vec![ChannelInfo {
                default_sync_mode: halo_core_types::DeviceSyncMode::StaticOnly,
                index: 0,
                hardware_label: "Per-Key Matrix".into(),
                default_led_count: 82,
                max_led_count: 82,
                resizable: false,
                requires_user_mapping: false,
            }],
        }
    }

    pub fn open(api: &HidApi) -> Result<Option<Self>, DeviceError> {
        let mut candidates = api.device_list().filter(|info| matches(info));
        let Some(info) = candidates.next() else {
            return Ok(None);
        };
        if candidates.next().is_some() {
            return Err(DeviceError::Io("Multiple A75 ANSI keyboards match".into()));
        }
        let handle = api.open_path(info.path()).map_err(io)?;
        if !matches(&handle.get_device_info().map_err(io)?) {
            return Err(DeviceError::Io("A75 collection identity changed".into()));
        }
        Ok(Some(Self {
            stats: TransferStats::default(),
            output: OutputState::default(),
            handle: Mutex::new(handle),
            descriptor: Self::descriptor_info(),
        }))
    }
    fn submit(
        &mut self,
        channel_index: usize,
        leds: &[Color],
    ) -> Result<Option<Duration>, DeviceError> {
        if channel_index != 0 {
            return Err(DeviceError::InvalidChannel(channel_index));
        }
        let handle = self
            .handle
            .get_mut()
            .map_err(|e| DeviceError::Io(e.to_string()))?;
        let frame: &KeyFrame = leds.try_into().map_err(|_| {
            DeviceError::Io(format!("A75 needs 82 key colors, received {}", leds.len()))
        })?;
        self.output.submit(Instant::now(), frame, |colors| {
            transfer(handle, colors, &mut self.stats)
        })
    }
}

impl RgbDevice for DrunkDeerA75Driver {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }
    fn try_write_static(
        &mut self,
        channel_index: usize,
        leds: &[Color],
    ) -> Result<bool, DeviceError> {
        self.output.pending = None;
        self.try_write_channel(channel_index, leds)
    }
    fn try_write_channel(
        &mut self,
        channel_index: usize,
        leds: &[Color],
    ) -> Result<bool, DeviceError> {
        let sent = self.submit(channel_index, leds)?.is_none();
        // A repeated input can flush a different, coalesced frame. Cache only what reached the wire.
        Ok(sent
            && self
                .output
                .last_frame
                .as_ref()
                .is_some_and(|f| f.as_slice() == leds))
    }
    fn write_channel(&mut self, channel_index: usize, leds: &[Color]) -> Result<(), DeviceError> {
        // A one-shot command such as lights-off must reach the device before it returns.
        // Supersede pending animation even if the blackout matches the last frame.
        self.output.pending = None;
        while let Some(delay) = self.submit(channel_index, leds)? {
            std::thread::sleep(delay);
        }
        Ok(())
    }
}

pub fn test_lavender() -> Result<(), DeviceError> {
    let api = HidApi::new().map_err(io)?;
    let mut keyboard = DrunkDeerA75Driver::open(&api)?
        .ok_or_else(|| DeviceError::Io("A75 ANSI RGB collection not found".into()))?;
    println!("A75 ANSI 352D:2383, interface 1, FF00:0000 verified. Sending lavender.");
    keyboard.write_channel(0, &[Color::MISTY_LAVENDER; 82])?;
    std::thread::sleep(Duration::from_secs(3));
    Ok(())
}

/// Explicit experimental stream. Report observed replies, never infer visual stability.
pub fn test_wave() -> Result<(), DeviceError> {
    let api = HidApi::new().map_err(io)?;
    let mut keyboard = DrunkDeerA75Driver::open(&api)?
        .ok_or_else(|| DeviceError::Io("A75 ANSI RGB collection not found".into()))?;
    println!("Experimental A75 wave for 3 s. Profile writes may persist on the keyboard.");
    let start = Instant::now();
    let mut tick = 0u32;
    while start.elapsed().as_secs() < 3 {
        let frame: [Color; 82] = core::array::from_fn(|i| {
            let hue = (i as f32 / 82.0 + tick as f32 / 30.0) % 1.0;
            pastel(hue)
        });
        let frame_start = Instant::now();
        let result = keyboard.write_channel(0, &frame);
        if result.is_err() {
            eprintln!("A75 partial transfer {:?}", keyboard.stats);
        }
        result?;
        tick += 1;
        std::thread::sleep(FRAME_INTERVAL.saturating_sub(frame_start.elapsed()));
    }
    println!(
        "Wave complete: {tick} frames. Candidate ACKs use command echoes. {:?}",
        keyboard.stats
    );
    Ok(())
}

/// High-lightness, moderate-saturation hue conversion for pastel effects.
fn pastel(hue: f32) -> Color {
    let sector = hue * 6.0;
    let index = sector.floor() as i32;
    let fraction = sector - sector.floor();
    let q = 0.72 - 0.72 * 0.62 * fraction;
    let t = 0.72 + (0.72 * 0.62 - 0.72) * fraction;
    let (r, g, b) = match index.rem_euclid(6) {
        0 => (0.72, t, q),
        1 => (q, 0.72, t),
        2 => (t, q, 0.72),
        3 => (q, t, 0.72),
        4 => (t, 0.72, q),
        _ => (0.72, q, t),
    };
    Color {
        r: (r * 255.0).round() as u8,
        g: (g * 255.0).round() as u8,
        b: (b * 255.0).round() as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a75_defaults_to_static_only() {
        let descriptor = DrunkDeerA75Driver::descriptor_info();
        assert_eq!(
            descriptor.default_sync_mode,
            halo_core_types::DeviceSyncMode::StaticOnly
        );
        assert_eq!(
            descriptor.channels[0].default_sync_mode,
            descriptor.default_sync_mode
        );
    }

    #[derive(Default)]
    struct MockHid {
        reports: Vec<[u8; 64]>,
        reads: Vec<(usize, i32)>,
        stale: usize,
        heartbeat: bool,
        silent: bool,
        fail_read: bool,
    }

    impl Transport for MockHid {
        fn send(&mut self, report: &[u8; 64]) -> Result<usize, DeviceError> {
            self.reports.push(*report);
            Ok(report.len())
        }
        fn receive(&mut self, buf: &mut [u8], timeout: i32) -> Result<usize, DeviceError> {
            self.reads.push((self.reports.len(), timeout));
            let Some(packet) = self.reports.last() else {
                if self.stale == 0 {
                    return Ok(0);
                }
                self.stale -= 1;
                buf[..3].copy_from_slice(&[4, 0xae, 1]);
                return Ok(3);
            };
            if self.fail_read {
                return Err(DeviceError::Io("read failed".into()));
            }
            if self.heartbeat {
                self.heartbeat = false;
                buf[..3].copy_from_slice(&[4, 0xa0, 2]);
                return Ok(3);
            }
            if self.silent {
                return Ok(0);
            }
            buf[..64].copy_from_slice(packet);
            Ok(64)
        }
    }

    #[test]
    fn drain_then_wait_for_each_echo_and_final_reply() {
        let mut hid = MockHid {
            stale: 2,
            heartbeat: true,
            ..Default::default()
        };
        let mut stats = TransferStats::default();
        transfer(&mut hid, &[Color::WHITE; 82], &mut stats).unwrap();
        assert_eq!((stats.drained, stats.ignored), (2, 1));
        assert_eq!((stats.sent, stats.packet_acks, stats.final_acks), (7, 7, 1));
        assert_eq!(&hid.reads[..3], &[(0, 1); 3]);
        assert_eq!(hid.reads[3], (1, 15));
        assert_eq!(hid.reads[4].0, 1);
        for n in 2..=7 {
            assert_eq!(hid.reads[n + 3], (n, 15));
        }
        assert_eq!(hid.reads.last(), Some(&(7, 25)));
    }

    #[test]
    fn drain_is_bounded_and_timeouts_do_not_rewrite_profiles() {
        let mut hid = MockHid {
            stale: 100,
            silent: true,
            ..Default::default()
        };
        let mut stats = TransferStats::default();
        let mut state = OutputState::default();
        let now = Instant::now();
        for t in [now, now + FRAME_INTERVAL] {
            state
                .submit(t, &[Color::BLACK; 82], |frame| {
                    transfer(&mut hid, frame, &mut stats)
                })
                .unwrap();
        }
        assert_eq!((stats.drained, stats.sent, stats.packet_acks), (16, 7, 0));
        assert_eq!((stats.packet_timeouts, stats.final_timeouts), (7, 1));
        assert_eq!(hid.reports.len(), 7);
    }

    #[test]
    fn failed_read_stops_frame_and_invalidates_cache() {
        let mut hid = MockHid {
            fail_read: true,
            ..Default::default()
        };
        let mut state = OutputState::default();
        let mut stats = TransferStats::default();
        assert!(state
            .submit(Instant::now(), &[Color::WHITE; 82], |f| transfer(
                &mut hid, f, &mut stats
            ))
            .is_err());
        assert!(state.last_frame.is_none());
        assert_eq!(hid.reports.len(), 1);
    }

    #[test]
    fn continuous_canvas_frames_send_only_the_latest_complete_wave_at_cadence() {
        use halo_core_types::{ChannelMapping, DeviceTemplate, EffectSpec, Point2D};
        use halo_effect_engine::CanvasRenderer;

        let mapping = ChannelMapping {
            led_count_calibrated: false,
            sync_mode: Some(halo_core_types::DeviceSyncMode::FullDynamic),
            device_id: "drunkdeer-a75".into(),
            channel_index: 0,
            nickname: Some("A75".into()),
            auto_nickname: String::new(),
            category: Default::default(),
            auto_classified: false,
            hidden: false,
            locked: false,
            physical_positions: vec![],
            template: DeviceTemplate::Keyboard,
            led_count: A75_ANSI_KEYS.len(),
            mirrored_copies: 1,
            position: Point2D { x: 0.5, y: 0.5 },
            scale: 1.0,
            rotation_deg: 0.0,
            enabled: true,
        };
        let wave = EffectSpec::SpectrumWave {
            speed: 1.0,
            density: 1.0,
            reverse: false,
            angle_deg: 0.0,
            saturation: 1.0,
            brightness: 1.0,
            palette: None,
        };
        let renderer = CanvasRenderer::new();
        let start = Instant::now();
        let mut state = OutputState::default();
        let mut sent_ticks = Vec::new();
        // Simulate a 60 Hz producer without relying on Windows timer precision.
        for tick in 0..=120 {
            let elapsed = Duration::from_nanos(tick * 1_000_000_000 / 60);
            let colors: KeyFrame = renderer
                .render_channel(&mapping, &wave, None, elapsed.as_secs_f32())
                .try_into()
                .unwrap();
            state
                .submit(start + elapsed, &colors, |outgoing| {
                    assert_eq!(outgoing, &colors);
                    sent_ticks.push(tick);
                    let mut reports = 0;
                    write_frame(outgoing, |report| {
                        let first = reports * 13;
                        let (entries, _) = report[9..].as_chunks::<4>();
                        for (entry, (&id, color)) in entries
                            .iter()
                            .zip(A75_ANSI_KEYS[first..].iter().zip(&colors[first..]))
                        {
                            assert_eq!(*entry, [id, color.r, color.g, color.b]);
                        }
                        reports += 1;
                        Ok(64)
                    })?;
                    assert_eq!(reports, 7);
                    Ok(())
                })
                .unwrap();
        }
        // The first 60 Hz tick at or after 125 ms is tick 8 (~133 ms).
        assert_eq!(sent_ticks, (0..=120).step_by(8).collect::<Vec<_>>());
    }

    #[test]
    fn unchanged_frames_send_no_reports() {
        let mut state = OutputState::default();
        let now = Instant::now();
        let frame = [Color::WHITE; 82];
        let mut sent = 0;
        for time in [now, now + FRAME_INTERVAL, now + FRAME_INTERVAL * 2] {
            assert_eq!(
                state
                    .submit(time, &frame, |f| write_frame(f, |_| {
                        sent += 1;
                        Ok(64)
                    }))
                    .unwrap(),
                None
            );
        }
        assert_eq!(sent, 7);
    }
    #[test]
    fn rate_limit_preserves_last_transmitted_frame_and_accepts_latest_at_boundary() {
        let mut state = OutputState::default();
        let now = Instant::now();
        let first = [Color::BLACK; 82];
        let mut latest = [Color::WHITE; 82];
        state.submit(now, &first, |_| Ok(())).unwrap();
        assert_eq!(
            state
                .submit(
                    now + FRAME_INTERVAL - Duration::from_millis(1),
                    &latest,
                    |_| panic!("early write")
                )
                .unwrap(),
            Some(Duration::from_millis(1))
        );
        assert_eq!(state.last_frame, Some(first));
        latest[81] = Color::MISTY_LAVENDER;
        assert_eq!(
            state
                .submit(now + FRAME_INTERVAL, &latest, |f| {
                    assert_eq!(f, &latest);
                    Ok(())
                })
                .unwrap(),
            None
        );
        assert_eq!(state.last_frame, Some(latest));
    }
    #[test]
    fn partial_write_invalidates_cache() {
        let mut state = OutputState::default();
        let now = Instant::now();
        let first = [Color::WHITE; 82];
        state.submit(now, &first, |_| Ok(())).unwrap();
        assert!(state
            .submit(now + FRAME_INTERVAL, &[Color::BLACK; 82], |_| Err(
                DeviceError::Io("short report".into())
            ))
            .is_err());
        assert!(state.last_frame.is_none());
        let mut resent = false;
        state
            .submit(now + FRAME_INTERVAL * 2, &first, |_| {
                resent = true;
                Ok(())
            })
            .unwrap();
        assert!(resent);
    }
    #[test]
    fn only_antler_collection_matches() {
        assert!(accepts(0x352d, 0x2383, 1, 0xff00, 0));
        for (interface, page, usage) in [
            (0, 1, 6),
            (1, 1, 6),
            (1, 12, 1),
            (1, 1, 2),
            (1, 0xffff, 1),
            (0, 0xff00, 0),
        ] {
            assert!(!accepts(0x352d, 0x2383, interface, page, usage));
        }
        assert!(!accepts(0x352d, 0x2384, 1, 0xff00, 0));
        assert!(!accepts(0x048d, 0x2383, 1, 0xff00, 0));
    }

    #[test]
    fn matches_all_captured_antler_payloads() {
        for (color, fixture) in [
            (
                Color::new(255, 0, 0),
                include_str!("../tests/data/a75-red.hex"),
            ),
            (
                Color::new(0, 255, 0),
                include_str!("../tests/data/a75-green.hex"),
            ),
            (
                Color::new(0, 0, 255),
                include_str!("../tests/data/a75-blue.hex"),
            ),
        ] {
            let mut actual = Vec::new();
            write_frame(&[color; 82], |p| {
                actual.push(*p);
                Ok(64)
            })
            .unwrap();
            assert_eq!(actual.len(), 7);
            assert_eq!(fixture.lines().count(), 7);
            for (report, line) in actual.iter().zip(fixture.lines()) {
                let payload: Vec<u8> = line
                    .split_whitespace()
                    .map(|x| u8::from_str_radix(x, 16).unwrap())
                    .collect();
                assert_eq!(report[0], 4);
                assert_eq!(&report[1..], payload);
            }
        }
    }

    #[test]
    fn invalid_length_sends_nothing_and_short_write_stops_the_frame() {
        assert!(write_frame(&[Color::WHITE; 81], |_| panic!("unexpected report")).is_err());
        let mut count = 0;
        assert!(write_frame(&[Color::WHITE; 82], |_| {
            count += 1;
            Ok(63)
        })
        .is_err());
        assert_eq!(count, 1);
    }

    #[test]
    fn paced_frames_coalesce_to_latest_without_double_send() {
        let mut state = OutputState::default();
        let now = Instant::now();
        let first = [Color::WHITE; 82];
        state.submit(now, &first, |_| Ok(())).unwrap();
        // Paced arrival: withheld from the wire and kept as the pending frame.
        let mid = [Color::BLACK; 82];
        assert!(state
            .submit(now + FRAME_INTERVAL / 2, &mid, |_| Ok(()))
            .unwrap()
            .is_some());
        // A repeat of the already-sent frame must not displace the pending one.
        state
            .submit(now + FRAME_INTERVAL / 2, &first, |_| Ok(()))
            .unwrap();
        // When the cadence elapses, exactly the newest coalesced frame goes out.
        let mut sent = Vec::new();
        state
            .submit(now + FRAME_INTERVAL, &first, |f| {
                sent.push(*f);
                Ok(())
            })
            .unwrap();
        assert_eq!(sent, vec![mid]);
        assert_eq!(state.last_frame, Some(mid));
        assert!(state.pending.is_none());
    }
}
