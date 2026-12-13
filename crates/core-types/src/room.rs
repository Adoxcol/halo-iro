use crate::{Color, Point2D};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    #[default]
    Auto,
    Elk,
    Triones,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Order {
    #[default]
    Rgb,
    Grb,
    Brg,
    Rbg,
    Gbr,
    Bgr,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomEffect {
    #[default]
    Solid,
    Candle,
    Breathing,
    Spectrum,
    Sunset,
    Music,
    Ambient,
    Night,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Strip {
    pub address: String,
    pub random: bool,
    pub name: String,
    pub protocol: Protocol,
    pub order: Order,
    pub connect: bool,
    pub hidden: bool,
    pub pinned: bool,
    pub power: bool,
    pub brightness: f32,
    pub color: Color,
    pub sync: bool,
    pub spatial: bool,
    pub position: Point2D,
    pub effect: RoomEffect,
    pub speed: f32,
    pub keep_animating: bool,
    pub schedule: bool,
    pub on_minute: u16,
    pub off_minute: u16,
}
impl Default for Strip {
    fn default() -> Self {
        Self {
            address: String::new(),
            random: false,
            name: String::new(),
            protocol: Protocol::Auto,
            order: Order::Rgb,
            connect: false,
            hidden: false,
            pinned: false,
            power: true,
            brightness: 0.7,
            color: Color::new(255, 190, 122),
            sync: false,
            spatial: false,
            position: Point2D::default(),
            effect: RoomEffect::Solid,
            speed: 1.,
            keep_animating: true,
            schedule: false,
            on_minute: 1080,
            off_minute: 1380,
        }
    }
}
impl Strip {
    pub fn scheduled_on(&self, minute: u16) -> bool {
        let (on, off) = (self.on_minute, self.off_minute);
        !self.schedule
            || if on < off {
                (on..off).contains(&minute)
            } else {
                minute >= on || minute < off
            }
    }
}
pub fn address(s: &str) -> Option<u64> {
    (s.len() == 12
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_lowercase()))
    .then(|| u64::from_str_radix(s, 16).ok())
    .flatten()
    .filter(|&a| a != 0)
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomGroup {
    pub name: String,
    pub members: Vec<String>,
}
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Room {
    pub strips: Vec<Strip>,
    pub groups: Vec<RoomGroup>,
}
impl Room {
    pub fn remove_light(&mut self, address: &str) -> bool {
        let Some(index) = self.strips.iter().position(|s| s.address == address) else {
            return false;
        };
        self.strips.remove(index);
        for group in &mut self.groups {
            group.members.retain(|member| member != address);
        }
        true
    }

    pub fn set_hidden(&mut self, address: &str, hidden: bool) -> bool {
        let Some(light) = self.strips.iter_mut().find(|s| s.address == address) else {
            return false;
        };
        light.hidden = hidden;
        if hidden {
            light.connect = false;
        }
        true
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut addresses = HashSet::new();
        if self.strips.len() > 64 || self.groups.len() > 64 {
            return Err("Room capacity exceeded".into());
        }
        for s in &self.strips {
            if address(&s.address).is_none()
                || !addresses.insert(&s.address)
                || s.name.len() > 120
                || ![s.brightness, s.position.x, s.position.y]
                    .iter()
                    .all(|v| (0.0..=1.).contains(v))
                || !(0.1..=3.).contains(&s.speed)
                || s.on_minute >= 1440
                || s.off_minute >= 1440
            {
                return Err("Invalid or duplicate room light".into());
            }
        }
        let mut names = HashSet::new();
        for g in &self.groups {
            if g.name.trim().is_empty()
                || g.name.len() > 120
                || !names.insert(g.name.trim().to_lowercase())
                || g.members.len() > 64
                || g.members.iter().any(|a| !addresses.contains(a))
            {
                return Err("Use a unique group name and saved lights".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hiding_keeps_membership_and_removal_forgets_all_links() {
        let a = "123456ABCDEF";
        let b = "112233445566";
        let mut room = Room {
            strips: [a, b]
                .map(|id| Strip {
                    address: id.into(),
                    connect: true,
                    pinned: true,
                    ..Default::default()
                })
                .to_vec(),
            groups: vec![
                RoomGroup {
                    name: "Desk".into(),
                    members: vec![a.into(), b.into()],
                },
                RoomGroup {
                    name: "Wall".into(),
                    members: vec![a.into()],
                },
            ],
        };
        assert!(room.set_hidden(a, true));
        assert!(!room.strips[0].connect && room.strips[0].hidden);
        assert!(room.set_hidden(a, false));
        assert!(room.strips[0].pinned && !room.strips[0].hidden);
        assert_eq!(room.groups[0].members.len(), 2);
        assert!(room.remove_light(a));
        assert!(!room.remove_light(a));
        assert_eq!(room.strips[0].address, b);
        assert_eq!(room.groups[0].members, [b]);
        assert!(room.groups[1].members.is_empty());
        room.validate().unwrap();
    }
    #[test]
    fn overnight_and_persistence() {
        let mut c = crate::HaloConfig::default();
        let strip = Strip {
            address: "001234ABCDEF".into(),
            schedule: true,
            off_minute: 120,
            protocol: Protocol::Elk,
            connect: true,
            ..Default::default()
        };
        assert!(strip.scheduled_on(1080) && strip.scheduled_on(119) && !strip.scheduled_on(120));
        c.room.strips.push(strip.clone());
        c.room.groups.push(RoomGroup {
            name: "Desk".into(),
            members: vec![strip.address.clone()],
        });
        assert!(c.room.validate().is_ok());
        assert_eq!(
            crate::HaloConfig::from_toml_str(&c.to_toml_string().unwrap()).unwrap(),
            c
        );
        c.room.strips.push(strip);
        assert!(c.room.validate().is_err());
    }
}
