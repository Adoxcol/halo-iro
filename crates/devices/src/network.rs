//! Networked and smart-home lighting drivers ported from OpenRGB:
//! WLED (DRGB / WARLS / DDP), E1.31 sACN, LIFX LAN, Philips Wiz,
//! Govee LAN, Yeelight, Elgato Key Light / Strip, Nanoleaf, Philips Hue, and TP-Link Kasa.

use halo_core_types::{
    ChannelInfo, Color, DeviceBus, DeviceCategory, DeviceDescriptor, DeviceError, DeviceSyncMode,
    HaloConfig, NetworkLightProtocol, NetworkLightTarget, RgbDevice,
};
use std::io::Write;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::Mutex;
use std::time::{Duration, Instant};

enum Transport {
    Udp(Mutex<UdpSocket>),
    Tcp(Mutex<Option<Instant>>),
}

pub struct NetworkLight {
    target: NetworkLightTarget,
    addr: SocketAddr,
    transport: Transport,
    sequence: u8,
    last: Option<Vec<Color>>,
    descriptor: DeviceDescriptor,
}

fn default_port(proto: NetworkLightProtocol) -> u16 {
    match proto {
        NetworkLightProtocol::WledDrgb | NetworkLightProtocol::WledWarls => 21324,
        NetworkLightProtocol::Ddp => 4048,
        NetworkLightProtocol::E131Sacn => 5568,
        NetworkLightProtocol::Lifx => 56700,
        NetworkLightProtocol::PhilipsWiz => 38899,
        NetworkLightProtocol::Govee => 4003,
        NetworkLightProtocol::Yeelight => 55443,
        NetworkLightProtocol::ElgatoLight => 9123,
        NetworkLightProtocol::Nanoleaf => 16021,
        NetworkLightProtocol::PhilipsHue => 80,
        NetworkLightProtocol::KasaSmart => 9999,
    }
}

fn is_tcp_protocol(proto: NetworkLightProtocol) -> bool {
    matches!(
        proto,
        NetworkLightProtocol::Yeelight
            | NetworkLightProtocol::ElgatoLight
            | NetworkLightProtocol::Nanoleaf
            | NetworkLightProtocol::PhilipsHue
            | NetworkLightProtocol::KasaSmart
    )
}

fn rgb_to_hsv(c: Color) -> (u16, u8, u8) {
    let r = f32::from(c.r) / 255.0;
    let g = f32::from(c.g) / 255.0;
    let b = f32::from(c.b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta <= 1e-5 {
        0.0
    } else if (max - r).abs() <= 1e-5 {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if (max - g).abs() <= 1e-5 {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let sat = if max <= 1e-5 { 0.0 } else { delta / max };
    (
        hue.round().clamp(0.0, 360.0) as u16,
        (sat * 100.0).round().clamp(0.0, 100.0) as u8,
        (max * 100.0).round().clamp(0.0, 100.0) as u8,
    )
}

fn average_color(leds: &[Color]) -> Color {
    if leds.is_empty() {
        return Color::new(0, 0, 0);
    }
    let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
    for c in leds {
        r += u32::from(c.r);
        g += u32::from(c.g);
        b += u32::from(c.b);
    }
    let len = leds.len() as u32;
    Color::new((r / len) as u8, (g / len) as u8, (b / len) as u8)
}

fn rgb_to_cie_xy(c: Color) -> (f32, f32, u8) {
    let lin = |v: u8| {
        let f = f32::from(v) / 255.0;
        if f > 0.04045 {
            ((f + 0.055) / 1.055).powf(2.4)
        } else {
            f / 12.92
        }
    };
    let (r, g, b) = (lin(c.r), lin(c.g), lin(c.b));
    let x = r * 0.664_511 + g * 0.154_324 + b * 0.162_028;
    let y = r * 0.283_881 + g * 0.668_433 + b * 0.047_685;
    let z = r * 0.000_088 + g * 0.072_310 + b * 0.986_039;
    let sum = x + y + z;
    let (cx, cy) = if sum > 1e-5 {
        (x / sum, y / sum)
    } else {
        (0.3127, 0.3290)
    };
    let bri = c.r.max(c.g).max(c.b).max(1);
    (cx.clamp(0.0, 1.0), cy.clamp(0.0, 1.0), bri)
}

pub fn build_drgb_packet(leds: &[Color]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(2 + leds.len().min(490) * 3);
    pkt.push(0x02); // DRGB
    pkt.push(0x02); // 2-second return-to-normal timeout
    for c in leds.iter().take(490) {
        pkt.extend_from_slice(&[c.r, c.g, c.b]);
    }
    pkt
}

pub fn build_warls_packet(leds: &[Color]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(2 + leds.len().min(255) * 4);
    pkt.push(0x01); // WARLS
    pkt.push(0x02);
    for (idx, c) in leds.iter().take(255).enumerate() {
        pkt.extend_from_slice(&[idx as u8, c.r, c.g, c.b]);
    }
    pkt
}

pub fn build_ddp_packet(leds: &[Color], seq: u8) -> Vec<u8> {
    let payload_len = (leds.len().min(480) * 3) as u16;
    let mut pkt = Vec::with_capacity(10 + usize::from(payload_len));
    pkt.push(0x41); // V1 | PUSH
    pkt.push((seq % 15) + 1);
    pkt.push(0x01); // RGB 8-bit
    pkt.push(0x01); // Output ID 1
    pkt.extend_from_slice(&0u32.to_be_bytes());
    pkt.extend_from_slice(&payload_len.to_be_bytes());
    for c in leds.iter().take(480) {
        pkt.extend_from_slice(&[c.r, c.g, c.b]);
    }
    pkt
}

pub fn build_e131_packet(universe: u16, seq: u8, leds: &[Color]) -> Vec<u8> {
    let slot_count = (1 + leds.len().min(170) * 3) as u16;
    let dmp_len = 10 + slot_count;
    let framing_len = 77 + dmp_len;
    let root_len = 22 + framing_len;
    let mut pkt = vec![0u8; 126 + leds.len().min(170) * 3];
    pkt[0..2].copy_from_slice(&0x0010u16.to_be_bytes());
    pkt[4..16].copy_from_slice(b"ASC-E1.17\0\0\0");
    pkt[16..18].copy_from_slice(&(0x7000 | root_len).to_be_bytes());
    pkt[18..22].copy_from_slice(&0x0000_0004u32.to_be_bytes());
    pkt[22..38].copy_from_slice(b"halo-iro-sacn\0\0\0");
    pkt[38..40].copy_from_slice(&(0x7000 | framing_len).to_be_bytes());
    pkt[40..44].copy_from_slice(&0x0000_0002u32.to_be_bytes());
    pkt[44..52].copy_from_slice(b"halo-iro");
    pkt[108] = 100; // priority
    pkt[111] = seq;
    pkt[113..115].copy_from_slice(&universe.to_be_bytes());
    pkt[115..117].copy_from_slice(&(0x7000 | dmp_len).to_be_bytes());
    pkt[117..125].copy_from_slice(&[0x02, 0xa1, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00]);
    pkt[123..125].copy_from_slice(&slot_count.to_be_bytes());
    pkt[125] = 0x00; // DMX start code
    for (idx, c) in leds.iter().take(170).enumerate() {
        let off = 126 + idx * 3;
        pkt[off..off + 3].copy_from_slice(&[c.r, c.g, c.b]);
    }
    pkt
}

pub fn build_lifx_packet(c: Color, seq: u8) -> Vec<u8> {
    let (h, s, v) = rgb_to_hsv(c);
    let hue = ((u32::from(h) * 65535) / 360) as u16;
    let sat = ((u32::from(s) * 65535) / 100) as u16;
    let bri = ((u32::from(v) * 65535) / 100) as u16;
    let mut pkt = vec![0u8; 49];
    pkt[0..2].copy_from_slice(&(49u16).to_le_bytes());
    // protocol=1024 | addressable(0x1000) | tagged(0x2000)
    pkt[2..4].copy_from_slice(&(1024u16 | 0x1000 | 0x2000).to_le_bytes());
    pkt[4..8].copy_from_slice(b"HALO");
    pkt[23] = seq;
    pkt[32..34].copy_from_slice(&102u16.to_le_bytes()); // SetColor
    pkt[37..39].copy_from_slice(&hue.to_le_bytes());
    pkt[39..41].copy_from_slice(&sat.to_le_bytes());
    pkt[41..43].copy_from_slice(&bri.to_le_bytes());
    pkt[43..45].copy_from_slice(&3500u16.to_le_bytes());
    pkt
}

pub fn build_wiz_packet(c: Color) -> Vec<u8> {
    let state = (c.r | c.g | c.b) != 0;
    let mut s = serde_json::json!({
        "method": "setPilot",
        "params": {
            "r": c.r,
            "g": c.g,
            "b": c.b,
            "c": 0,
            "w": 0,
            "dimming": 100,
            "state": state
        }
    })
    .to_string()
    .into_bytes();
    s.push(0);
    s
}

pub fn build_govee_packet(c: Color) -> Vec<u8> {
    serde_json::json!({
        "msg": {
            "cmd": "colorwc",
            "data": {
                "color": { "r": c.r, "g": c.g, "b": c.b },
                "colorTemInKelvin": 0
            }
        }
    })
    .to_string()
    .into_bytes()
}

pub fn build_yeelight_payload(c: Color) -> Vec<u8> {
    let rgb = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
    let max_c = c.r.max(c.g).max(c.b);
    let bright = ((u32::from(max_c) * 100) / 255).max(1);
    let cf = format!("50,1,{rgb},{bright}");
    let mut msg = serde_json::json!({
        "id": 1,
        "method": "start_cf",
        "params": [1, 1, cf]
    })
    .to_string();
    msg.push_str("\r\n");
    msg.into_bytes()
}

pub fn build_kasa_packet(c: Color) -> Vec<u8> {
    let (h, s, v) = rgb_to_hsv(c);
    let json_cmd = if (c.r | c.g | c.b) == 0 {
        r#"{"smartlife.iot.smartbulb.lightingservice":{"transition_light_state":{"transition_period":0,"on_off":0,"mode":"normal"}}}"#.to_string()
    } else {
        serde_json::json!({
            "smartlife.iot.smartbulb.lightingservice": {
                "transition_light_state": {
                    "transition_period": 0,
                    "on_off": 1,
                    "mode": "normal",
                    "hue": h.min(360),
                    "saturation": s,
                    "brightness": v.max(1),
                    "color_temp": 0
                }
            }
        })
        .to_string()
    };
    let raw = json_cmd.as_bytes();
    let mut pkt = Vec::with_capacity(4 + raw.len());
    pkt.extend_from_slice(&(raw.len() as u32).to_be_bytes());
    let mut key = 0xABu8;
    for &b in raw {
        let enc = b ^ key;
        key = enc;
        pkt.push(enc);
    }
    pkt
}

fn build_http_put(host: &str, path: &str, body: &str) -> Vec<u8> {
    format!(
        "PUT {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

impl RgbDevice for NetworkLight {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }

    fn category(&self) -> Option<DeviceCategory> {
        Some(DeviceCategory::LedStrip)
    }

    fn write_channel(&mut self, channel_index: usize, leds: &[Color]) -> Result<(), DeviceError> {
        if channel_index != 0 {
            return Err(DeviceError::InvalidChannel(channel_index));
        }
        if self.last.as_deref() == Some(leds) {
            return Ok(());
        }
        self.sequence = self.sequence.wrapping_add(1);
        let avg = average_color(leds);
        let packet = match self.target.protocol {
            NetworkLightProtocol::WledDrgb => build_drgb_packet(leds),
            NetworkLightProtocol::WledWarls => build_warls_packet(leds),
            NetworkLightProtocol::Ddp => build_ddp_packet(leds, self.sequence),
            NetworkLightProtocol::E131Sacn => {
                build_e131_packet(self.target.universe, self.sequence, leds)
            }
            NetworkLightProtocol::Lifx => build_lifx_packet(avg, self.sequence),
            NetworkLightProtocol::PhilipsWiz => build_wiz_packet(avg),
            NetworkLightProtocol::Govee => build_govee_packet(avg),
            NetworkLightProtocol::Yeelight => build_yeelight_payload(avg),
            NetworkLightProtocol::ElgatoLight => {
                let (h, s, v) = rgb_to_hsv(avg);
                let on = i32::from((avg.r | avg.g | avg.b) != 0);
                let body = serde_json::json!({
                    "numberOfLights": 1,
                    "lights": [{ "on": on, "hue": h, "saturation": s, "brightness": v.max(1) }]
                })
                .to_string();
                build_http_put(&self.target.host, "/elgato/lights", &body)
            }
            NetworkLightProtocol::Nanoleaf => {
                let token = self.target.token.as_deref().unwrap_or("");
                if token.is_empty() {
                    return Err(DeviceError::Io(
                        "Nanoleaf target requires an auth token".into(),
                    ));
                }
                let (h, s, v) = rgb_to_hsv(avg);
                let on = (avg.r | avg.g | avg.b) != 0;
                let body = serde_json::json!({
                    "on": { "value": on },
                    "hue": { "value": h },
                    "sat": { "value": s },
                    "brightness": { "value": v }
                })
                .to_string();
                build_http_put(&self.target.host, &format!("/api/v1/{token}/state"), &body)
            }
            NetworkLightProtocol::PhilipsHue => {
                let token = self.target.token.as_deref().unwrap_or("");
                if token.is_empty() {
                    return Err(DeviceError::Io(
                        "Philips Hue target requires a bridge token".into(),
                    ));
                }
                let (x, y, bri) = rgb_to_cie_xy(avg);
                let on = (avg.r | avg.g | avg.b) != 0;
                let body = serde_json::json!({
                    "on": on,
                    "xy": [x, y],
                    "bri": bri,
                    "transitiontime": 0
                })
                .to_string();
                build_http_put(
                    &self.target.host,
                    &format!("/api/{token}/lights/{}/state", self.target.universe.max(1)),
                    &body,
                )
            }
            NetworkLightProtocol::KasaSmart => build_kasa_packet(avg),
        };
        match &self.transport {
            Transport::Udp(mtx) => {
                let sock = mtx
                    .lock()
                    .map_err(|_| DeviceError::Io("Network light socket mutex poisoned".into()))?;
                sock.send_to(&packet, self.addr)
                    .map_err(|e| DeviceError::TransientIo(e.to_string()))?;
            }
            Transport::Tcp(gate) => {
                let mut next_allowed = gate
                    .lock()
                    .map_err(|_| DeviceError::Io("Network light mutex poisoned".into()))?;
                let now = Instant::now();
                if next_allowed.is_some_and(|t| now < t) {
                    return Ok(());
                }
                *next_allowed = Some(now + Duration::from_millis(80));
                let mut stream = TcpStream::connect_timeout(&self.addr, Duration::from_millis(250))
                    .map_err(|e| DeviceError::TransientIo(e.to_string()))?;
                let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
                stream
                    .write_all(&packet)
                    .map_err(|e| DeviceError::TransientIo(e.to_string()))?;
            }
        }
        self.last = Some(leds.to_vec());
        Ok(())
    }
}

pub fn discover(config: &HaloConfig) -> Vec<Box<dyn RgbDevice>> {
    let mut out: Vec<Box<dyn RgbDevice>> = Vec::new();
    for target in config
        .network_devices
        .iter()
        .filter(|t| t.enabled && t.led_count > 0)
    {
        let port = target.port.unwrap_or_else(|| default_port(target.protocol));
        let Ok(mut addrs) = format!("{}:{port}", target.host).to_socket_addrs() else {
            continue;
        };
        let Some(addr) = addrs.next() else {
            continue;
        };
        let transport = if is_tcp_protocol(target.protocol) {
            Transport::Tcp(Mutex::new(None))
        } else {
            let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else {
                continue;
            };
            Transport::Udp(Mutex::new(sock))
        };
        let led_count = target.led_count.min(490);
        out.push(Box::new(NetworkLight {
            descriptor: DeviceDescriptor {
                is_webhid_peripheral: false,
                default_sync_mode: DeviceSyncMode::FullDynamic,
                id: format!("net-{}", target.id),
                vendor: match target.protocol {
                    NetworkLightProtocol::E131Sacn => "sACN / E1.31",
                    NetworkLightProtocol::Ddp => "DDP",
                    NetworkLightProtocol::Lifx => "LIFX",
                    NetworkLightProtocol::PhilipsWiz => "Philips Wiz",
                    NetworkLightProtocol::Govee => "Govee",
                    NetworkLightProtocol::Yeelight => "Yeelight",
                    NetworkLightProtocol::ElgatoLight => "Elgato",
                    NetworkLightProtocol::Nanoleaf => "Nanoleaf",
                    NetworkLightProtocol::PhilipsHue => "Philips Hue",
                    NetworkLightProtocol::KasaSmart => "TP-Link Kasa",
                    _ => "WLED",
                }
                .into(),
                model: target.name.clone(),
                bus: DeviceBus::NetworkWled,
                requires_pawnio: false,
                fully_supported: true,
                channels: vec![ChannelInfo {
                    index: 0,
                    default_sync_mode: DeviceSyncMode::FullDynamic,
                    hardware_label: format!("{} ({}:{})", target.name, target.host, port),
                    default_led_count: led_count,
                    max_led_count: 490,
                    resizable: true,
                    requires_user_mapping: true,
                }],
            },
            target: target.clone(),
            addr,
            transport,
            sequence: 0,
            last: None,
        }));
    }
    out
}

/// Active LAN discovery via UDP broadcast / multicast (`< 900 ms` total window).
/// Discovers Philips Wiz, Govee LAN, Yeelight, LIFX, and WLED / SSDP responders
/// without requiring manual IP entry.
pub fn discover_lan_targets() -> Vec<NetworkLightTarget> {
    let mut found: Vec<NetworkLightTarget> = Vec::new();
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();

    let mut push = |target: NetworkLightTarget| {
        if seen.insert((target.host.clone(), format!("{:?}", target.protocol))) {
            found.push(target);
        }
    };

    // 1. Philips Wiz UDP 38899 broadcast
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        let _ = sock.set_broadcast(true);
        let _ = sock.set_read_timeout(Some(Duration::from_millis(220)));
        let _ = sock.send_to(
            br#"{"method":"getSystemConfig","params":{}}"#,
            "255.255.255.255:38899",
        );
        let mut buf = [0u8; 1024];
        while let Ok((n, src)) = sock.recv_from(&mut buf) {
            if serde_json::from_slice::<serde_json::Value>(&buf[..n]).is_ok() {
                let ip = src.ip().to_string();
                push(NetworkLightTarget {
                    id: format!("wiz-{}", ip.replace('.', "-")),
                    name: format!("Philips Wiz ({ip})"),
                    protocol: NetworkLightProtocol::PhilipsWiz,
                    host: ip,
                    port: Some(38899),
                    led_count: 1,
                    universe: 1,
                    token: None,
                    enabled: true,
                });
            }
        }
    }

    // 2. Govee LAN multicast 239.255.255.250:4001 -> responses arrive on UDP 4002
    if let Ok(recv) = UdpSocket::bind("0.0.0.0:4002") {
        let _ = recv.set_read_timeout(Some(Duration::from_millis(250)));
        if let Ok(send) = UdpSocket::bind("0.0.0.0:0") {
            let _ = send.set_broadcast(true);
            let _ = send.send_to(
                br#"{"msg":{"cmd":"scan","data":{"account_topic":"reserve"}}}"#,
                "239.255.255.250:4001",
            );
            let mut buf = [0u8; 1024];
            while let Ok((n, src)) = recv.recv_from(&mut buf) {
                let text = String::from_utf8_lossy(&buf[..n]);
                if text.contains("devStatus") || text.contains("scan") {
                    let ip = serde_json::from_slice::<serde_json::Value>(&buf[..n])
                        .ok()
                        .and_then(|v| v["msg"]["data"]["ip"].as_str().map(str::to_string))
                        .unwrap_or_else(|| src.ip().to_string());
                    let sku = serde_json::from_slice::<serde_json::Value>(&buf[..n])
                        .ok()
                        .and_then(|v| v["msg"]["data"]["sku"].as_str().map(str::to_string))
                        .unwrap_or_else(|| "Govee LAN".into());
                    push(NetworkLightTarget {
                        id: format!("govee-{}", ip.replace('.', "-")),
                        name: format!("{sku} ({ip})"),
                        protocol: NetworkLightProtocol::Govee,
                        host: ip,
                        port: Some(4003),
                        led_count: 1,
                        universe: 1,
                        token: None,
                        enabled: true,
                    });
                }
            }
        }
    }

    // 3. Yeelight SSDP multicast 239.255.255.250:1982
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        let _ = sock.set_broadcast(true);
        let _ = sock.set_read_timeout(Some(Duration::from_millis(220)));
        let _ = sock.send_to(
            b"M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1982\r\nMAN: \"ssdp:discover\"\r\nST: wifi_bulb\r\n",
            "239.255.255.250:1982",
        );
        let mut buf = [0u8; 1536];
        while let Ok((n, src)) = sock.recv_from(&mut buf) {
            let text = String::from_utf8_lossy(&buf[..n]);
            if text.contains("yeelight://") || text.contains("wifi_bulb") {
                let ip = src.ip().to_string();
                push(NetworkLightTarget {
                    id: format!("yeelight-{}", ip.replace('.', "-")),
                    name: format!("Yeelight ({ip})"),
                    protocol: NetworkLightProtocol::Yeelight,
                    host: ip,
                    port: Some(55443),
                    led_count: 1,
                    universe: 1,
                    token: None,
                    enabled: true,
                });
            }
        }
    }

    // 4. LIFX UDP 56700 broadcast GetService
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        let _ = sock.set_broadcast(true);
        let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));
        let mut pkt = [0u8; 36];
        pkt[0..2].copy_from_slice(&36u16.to_le_bytes());
        pkt[2..4].copy_from_slice(&0x3400u16.to_le_bytes());
        pkt[22] = 0x01; // res_required
        pkt[32..34].copy_from_slice(&2u16.to_le_bytes()); // GetService
        let _ = sock.send_to(&pkt, "255.255.255.255:56700");
        let mut buf = [0u8; 256];
        while let Ok((n, src)) = sock.recv_from(&mut buf) {
            if n >= 36 {
                let ip = src.ip().to_string();
                push(NetworkLightTarget {
                    id: format!("lifx-{}", ip.replace('.', "-")),
                    name: format!("LIFX ({ip})"),
                    protocol: NetworkLightProtocol::Lifx,
                    host: ip,
                    port: Some(56700),
                    led_count: 1,
                    universe: 1,
                    token: None,
                    enabled: true,
                });
            }
        }
    }

    // 5. WLED / Nanoleaf SSDP probe (239.255.255.250:1900)
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        let _ = sock.set_broadcast(true);
        let _ = sock.set_read_timeout(Some(Duration::from_millis(250)));
        let _ = sock.send_to(
            b"M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: ssdp:all\r\n\r\n",
            "239.255.255.250:1900",
        );
        let mut buf = [0u8; 1536];
        while let Ok((n, src)) = sock.recv_from(&mut buf) {
            let text = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
            let ip = src.ip().to_string();
            if text.contains("wled") {
                push(NetworkLightTarget {
                    id: format!("wled-{}", ip.replace('.', "-")),
                    name: format!("WLED ({ip})"),
                    protocol: NetworkLightProtocol::WledDrgb,
                    host: ip,
                    port: Some(21324),
                    led_count: 60,
                    universe: 1,
                    token: None,
                    enabled: true,
                });
            } else if text.contains("nanoleaf") {
                push(NetworkLightTarget {
                    id: format!("nanoleaf-{}", ip.replace('.', "-")),
                    name: format!("Nanoleaf ({ip})"),
                    protocol: NetworkLightProtocol::Nanoleaf,
                    host: ip,
                    port: Some(16021),
                    led_count: 12,
                    universe: 1,
                    token: None,
                    enabled: true,
                });
            }
        }
    }

    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_wled_ddp_and_e131_frames() {
        let leds = [Color::new(10, 20, 30), Color::new(40, 50, 60)];
        assert_eq!(build_drgb_packet(&leds), [2, 2, 10, 20, 30, 40, 50, 60]);
        assert_eq!(
            build_warls_packet(&leds),
            [1, 2, 0, 10, 20, 30, 1, 40, 50, 60]
        );
        let ddp = build_ddp_packet(&leds, 3);
        assert_eq!(&ddp[..4], &[0x41, 4, 1, 1]);
        assert_eq!(&ddp[8..10], &6u16.to_be_bytes());
        let sacn = build_e131_packet(1, 7, &leds);
        assert_eq!(&sacn[4..13], b"ASC-E1.17");
        assert_eq!(sacn[111], 7);
        assert_eq!(&sacn[113..115], &1u16.to_be_bytes());
        assert_eq!(&sacn[125..132], &[0, 10, 20, 30, 40, 50, 60]);
    }

    #[test]
    fn builds_smart_home_packets_for_lifx_wiz_govee_yeelight_and_kasa() {
        let pink = Color::new(248, 178, 218);
        let lifx = build_lifx_packet(pink, 5);
        assert_eq!(lifx.len(), 49);
        assert_eq!(lifx[23], 5);
        assert_eq!(&lifx[32..34], &102u16.to_le_bytes());

        let wiz = String::from_utf8_lossy(&build_wiz_packet(pink)).into_owned();
        assert!(wiz.contains("setPilot") && wiz.contains("248"));

        let govee = String::from_utf8_lossy(&build_govee_packet(pink)).into_owned();
        assert!(govee.contains("colorwc") && govee.contains("218"));

        let yeelight = String::from_utf8_lossy(&build_yeelight_payload(pink)).into_owned();
        assert!(yeelight.contains("start_cf") && yeelight.ends_with("\r\n"));

        let kasa = build_kasa_packet(pink);
        assert!(kasa.len() > 8);
        let payload_len = u32::from_be_bytes([kasa[0], kasa[1], kasa[2], kasa[3]]) as usize;
        assert_eq!(kasa.len(), 4 + payload_len);
    }
}
