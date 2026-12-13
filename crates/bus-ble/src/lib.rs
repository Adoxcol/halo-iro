//! Latest-value BLE transport. Nothing in this crate runs on the PC render thread.
#![forbid(unsafe_code)]
use halo_core_types::{
    room::{Order, Protocol},
    Color,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
#[cfg(windows)]
mod winrt;

pub fn guess(name: &str) -> Protocol {
    let upper = name.trim().to_ascii_uppercase();
    let prefix = |names: &[&str]| names.iter().any(|s| upper.starts_with(s));
    if prefix(&[
        "BLEDDM", "BLEDOM", "BLEDOB", "ELK-", "MELK", "XSL-", "BJ_LED", "ELK_", "ELK",
    ]) {
        Protocol::Elk
    } else if prefix(&["TRIONES", "LEDBLE", "LEDBLUE", "QHM-", "DREAM~"]) {
        Protocol::Triones
    } else {
        Protocol::Auto
    }
}
pub fn remap(c: Color, order: Order) -> [u8; 3] {
    let Color { r, g, b } = c;
    match order {
        Order::Rgb => [r, g, b],
        Order::Grb => [g, r, b],
        Order::Brg => [b, r, g],
        Order::Rbg => [r, b, g],
        Order::Gbr => [g, b, r],
        Order::Bgr => [b, g, r],
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Power(bool),
    Color(Color),
    Cycle,
    Breathe,
}
pub fn packet(p: Protocol, order: Order, a: Action) -> Option<Vec<u8>> {
    use Action::*;
    match (p, a) {
        (Protocol::Auto, _) => None,
        (Protocol::Elk, Power(on)) => Some(vec![
            0x7e,
            0,
            4,
            if on { 0xf0 } else { 0 },
            0,
            u8::from(on),
            0xff,
            0,
            0xef,
        ]),
        (Protocol::Triones, Power(on)) => Some(vec![0xcc, if on { 0x23 } else { 0x24 }, 0x33]),
        (Protocol::Elk, Color(c)) => {
            let [r, g, b] = remap(c, order);
            Some(vec![0x7e, 0, 5, 3, r, g, b, 0, 0xef])
        }
        (Protocol::Triones, Color(c)) => {
            let [r, g, b] = remap(c, order);
            Some(vec![0x56, r, g, b, 0, 0xf0, 0xaa])
        }
        (Protocol::Elk, Cycle | Breathe) => Some(vec![
            0x7e,
            0,
            3,
            if a == Cycle { 0x87 } else { 0x88 },
            3,
            0,
            0,
            0,
            0xef,
        ]),
        (Protocol::Triones, Cycle | Breathe) => {
            Some(vec![0xbb, if a == Cycle { 0x25 } else { 0x26 }, 0x10, 0x44])
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub address: String,
    pub random: bool,
    pub protocol: Protocol,
    pub order: Order,
    pub power: bool,
    pub color: Color,
    pub handoff: Option<Action>,
}
#[derive(Clone, Default, Serialize)]
pub struct Beacon {
    pub address: String,
    pub random: bool,
    pub name: String,
    pub protocol: Protocol,
    pub rssi: Option<i16>,
    pub service: bool,
}
#[derive(Default, Clone, Serialize)]
pub struct Status {
    pub scanning: bool,
    pub scan_error: Option<String>,
    pub nearby: BTreeMap<String, Beacon>,
    pub links: BTreeMap<String, String>,
}
type Shared = Arc<Mutex<Status>>;
#[derive(Default)]
pub struct Manager {
    state: Shared,
    #[cfg(windows)]
    links: BTreeMap<String, winrt::Link>,
    #[cfg(windows)]
    scan: Option<winrt::Scan>,
}
impl Manager {
    pub fn status(&self) -> Status {
        self.state.lock().unwrap().clone()
    }
    #[cfg(windows)]
    pub fn scan(&mut self) {
        self.scan.take();
        self.scan = match winrt::Scan::start(self.state.clone()) {
            Ok(scan) => Some(scan),
            Err(e) => {
                let mut s = self.state.lock().unwrap();
                s.scan_error = Some(format!(
                    "Bluetooth unavailable. Check the Windows radio. {e}"
                ));
                s.scanning = false;
                None
            }
        };
    }
    #[cfg(windows)]
    pub fn disconnect(&mut self, address: &str) {
        self.links.remove(address);
        self.state.lock().unwrap().links.remove(address);
    }
    #[cfg(windows)]
    pub fn update(&mut self, targets: Vec<Target>) {
        if self.scan.as_ref().is_some_and(|s| s.finished()) {
            self.scan.take();
        }
        self.links.retain(|addr, link| {
            let keep = targets.iter().any(|t| t.address == *addr) && !link.finished();
            if !keep {
                self.state.lock().unwrap().links.remove(addr);
            }
            keep
        });
        for target in targets {
            match self.links.get(&target.address) {
                Some(link) => link.update(target),
                None => {
                    self.links.insert(
                        target.address.clone(),
                        winrt::Link::start(target, self.state.clone()),
                    );
                }
            }
        }
    }
    #[cfg(windows)]
    pub async fn shutdown(mut self, handoff: bool) {
        self.scan.take();
        if handoff {
            for link in self.links.values() {
                link.finish()
            }
            let _ = tokio::time::timeout(std::time::Duration::from_millis(1350), async {
                for link in self.links.values_mut() {
                    link.join().await;
                }
            })
            .await;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frames() {
        let rgb = Action::Color(Color::new(2, 3, 4));
        assert_eq!(
            packet(Protocol::Elk, Order::Rgb, rgb).unwrap(),
            [126, 0, 5, 3, 2, 3, 4, 0, 239]
        );
        assert_eq!(
            packet(Protocol::Triones, Order::Grb, rgb).unwrap(),
            [86, 3, 2, 4, 0, 240, 170]
        );
        assert_eq!(
            packet(Protocol::Triones, Order::Rgb, Action::Power(false)).unwrap(),
            [204, 36, 51]
        );
        assert!(packet(Protocol::Auto, Order::Rgb, rgb).is_none());
        assert_eq!(guess("ELK-BLEDOM"), Protocol::Elk);
        assert_eq!(guess("LEDBlue-22"), Protocol::Triones);
        assert_eq!(guess("Other"), Protocol::Auto);
    }
    #[test]
    fn supported_names_power_and_handoff() {
        for name in ["BLEDDM", "BLEDOM", "ELK-", "MELK", "XSL-", "BJ_LED"] {
            assert_eq!(guess(name), Protocol::Elk);
        }
        for name in ["Triones", "LEDBLE", "LEDBlue", "QHM-", "Dream~"] {
            assert_eq!(guess(name), Protocol::Triones);
        }
        assert_eq!(
            packet(Protocol::Elk, Order::Rgb, Action::Power(true)).unwrap(),
            [126, 0, 4, 240, 0, 1, 255, 0, 239]
        );
        assert_eq!(
            packet(Protocol::Triones, Order::Rgb, Action::Cycle).unwrap(),
            [187, 37, 16, 68]
        );
        assert_eq!(
            packet(Protocol::Elk, Order::Rgb, Action::Breathe).unwrap(),
            [126, 0, 3, 136, 3, 0, 0, 0, 239]
        );
    }
    #[test]
    fn wire_permutations() {
        use Order::*;
        let c = Color::new(1, 2, 3);
        assert_eq!(
            [Rgb, Grb, Brg, Rbg, Gbr, Bgr].map(|o| remap(c, o)),
            [
                [1, 2, 3],
                [2, 1, 3],
                [3, 1, 2],
                [1, 3, 2],
                [2, 3, 1],
                [3, 2, 1]
            ]
        );
    }
}
