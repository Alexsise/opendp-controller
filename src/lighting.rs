pub const EFFECTS: [&str; 20] = [
    "LED Off",
    "Static",
    "SingleOn",
    "SingleOff",
    "Glittering",
    "Falling",
    "Colourful",
    "Breath",
    "Spectrum",
    "Outward",
    "Scrolling",
    "Rolling",
    "Rotating",
    "Explode",
    "Launch",
    "Ripples",
    "Flowing",
    "Pulsating",
    "Tilt",
    "Shuttle",
];

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub rgb: [u8; 3],
    pub colorful: bool,
    pub brightness: u8,
    pub speed: u8,
    pub direction: u8,
}
impl Settings {
    pub fn initial(mode: usize) -> Self {
        Self {
            rgb: if mode == 1 { [255; 3] } else { [255, 0, 0] },
            colorful: mode > 1,
            brightness: 5,
            speed: 3,
            direction: if mode == 10 { 2 } else { 0 },
        }
    }
}
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Offsets {
    effect: usize,
    red: usize,
    green: usize,
    blue: usize,
    colorful: usize,
    brightness: usize,
    speed: usize,
    direction: usize,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Direction {
    right: u8,
    left: u8,
    up: u8,
    down: u8,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Map {
    size: usize,
    fill: u8,
    brightness: [u8; 2],
    speed: [u8; 2],
    offsets: Offsets,
    #[serde(deserialize_with = "constant_bytes")]
    constants: BTreeMap<usize, u8>,
    direction: Direction,
    effects: BTreeMap<String, u8>,
}
// TOML table keys are strings. Require canonical decimal offsets so aliases
// such as "014" and "14" cannot silently overwrite one another.
fn constant_bytes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<usize, u8>, D::Error> {
    use serde::{Deserialize, de::Error};
    BTreeMap::<String, u8>::deserialize(d)?
        .into_iter()
        .map(|(key, value)| {
            let offset = key.parse::<usize>().map_err(D::Error::custom)?;
            if offset.to_string() != key {
                return Err(D::Error::custom("Expected a decimal byte offset"));
            }
            Ok((offset, value))
        })
        .collect()
}
impl Map {
    pub(crate) fn parse(text: &str, feature_bytes: usize) -> Result<Self, String> {
        let map: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        // This transaction protocol uses 64-byte commands, including the setup reports.
        if map.size != feature_bytes || map.size != 64 {
            return Err("Unsupported feature length".into());
        }
        let o = &map.offsets;
        let mut used = BTreeSet::new();
        for i in [
            o.effect,
            o.red,
            o.green,
            o.blue,
            o.colorful,
            o.brightness,
            o.speed,
            o.direction,
        ]
        .into_iter()
        .chain(map.constants.keys().copied())
        {
            if i >= map.size || !used.insert(i) {
                return Err(format!("Invalid or overlapping offset {i}"));
            }
        }
        let d = &map.direction;
        if BTreeSet::from([d.right, d.left, d.up, d.down]).len() != 4 {
            return Err("Duplicate direction".into());
        }
        if map.effects.len() != EFFECTS.len()
            || EFFECTS.iter().any(|name| !map.effects.contains_key(*name))
            || map.effects.values().collect::<BTreeSet<_>>().len() != EFFECTS.len()
        {
            return Err("Missing or duplicate effect".into());
        }
        for [min, max] in [map.speed, map.brightness] {
            if min == 0 || min > max {
                return Err("Invalid lighting range".into());
            }
        }
        Ok(map)
    }
    pub fn brightness(&self) -> [u8; 2] {
        self.brightness
    }
    pub fn speed(&self) -> [u8; 2] {
        self.speed
    }
    pub fn packet(&self, mode: usize, s: Settings) -> io::Result<Vec<u8>> {
        let name = EFFECTS.get(mode).ok_or(io::ErrorKind::InvalidInput)?;
        let d = &self.direction;
        let direction = match (mode, s.direction) {
            (10, 2) => d.up,
            (10, 3) => d.down,
            (11, 0) => d.right,
            (11, 1) => d.left,
            (10 | 11, _) => return Err(io::ErrorKind::InvalidInput.into()),
            (_, 0) => self.fill,
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };
        if !(self.speed[0]..=self.speed[1]).contains(&s.speed)
            || !(self.brightness[0]..=self.brightness[1]).contains(&s.brightness)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut data = vec![self.fill; self.size];
        let o = &self.offsets;
        data[o.effect] = self.effects[*name];
        if mode != 0 {
            [data[o.red], data[o.green], data[o.blue]] = s.rgb;
            data[o.colorful] = u8::from(s.colorful);
            data[o.brightness] = s.brightness;
            data[o.speed] = s.speed;
            data[o.direction] = direction;
        }
        for (&i, &byte) in &self.constants {
            data[i] = byte;
        }
        Ok(data)
    }
}
#[test]
fn validate_maps() {
    let source = include_str!("../supported_devices/kd21a/lighting.toml");
    for (a, b) in [
        ("red = 1", "red = 2"),
        ("red = 1", "red = 64"),
        ("14 =", "9 ="),
        ("14 =", "014 ="),
        ("14 =", "bad ="),
        ("Static = 1", "Static = 2"),
        ("speed = [1, 5]", "speed = [5, 1]"),
        ("red = 1", "red = 1\nred = 2"),
    ] {
        assert!(Map::parse(&source.replace(a, b), 64).is_err());
    }
    let moved = Map::parse(
        &source
            .replace("red = 1", "red = 7")
            .replace("Static = 1", "Static = 99"),
        64,
    )
    .unwrap();
    let p = moved.packet(1, Settings::initial(1)).unwrap();
    assert_eq!((p[0], p[1], p[7]), (99, 0, 255));
}
#[test]
fn captured_examples() {
    for (mode, hex) in [
        (0, "0000000000000000000000000000aa55"),
        (1, "01ffffff00000000000503000000aa55"),
        (10, "0aff000000000000010505020000aa55"),
        (11, "0bff000000000000010503010000aa55"),
    ] {
        let mut s = Settings::initial(mode);
        if mode == 10 {
            s.speed = 5
        }
        if mode == 11 {
            s.direction = 1
        }
        let bytes = crate::KD21A.lighting().unwrap().packet(mode, s).unwrap();
        assert_eq!(
            bytes[..16]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            hex
        );
        assert_eq!(bytes[16..], [0; 48]);
    }
}
#[test]
fn n10_sweep() {
    // Sanitized first 16 payload bytes, Static through Shuttle, Off, Static.
    let reports = [
        "01ffffff00000000000503000000aa55",
        "02ff000000000000010503000000aa55",
        "03ff000000000000010503000000aa55",
        "04ff000000000000010505000000aa55",
        "05ff000000000000010503000000aa55",
        "06ff000000000000010503000000aa55",
        "07ff000000000000010503000000aa55",
        "08ff000000000000010503000000aa55",
        "09ff000000000000000505000000aa55",
        "0aff000000000000010505020000aa55",
        "0bff000000000000010503000000aa55",
        "0cff000000000000010503000000aa55",
        "0dff000000000000010503000000aa55",
        "0eff000000000000010503000000aa55",
        "0fff000000000000010503000000aa55",
        "10ff000000000000010503000000aa55",
        "11ff000000000000000505000000aa55",
        "12ff000000000000010503000000aa55",
        "13ff000000000000010503000000aa55",
        "0000000000000000000000000000aa55",
        "01ffffff00000000000503000000aa55",
    ];
    let map = crate::KD21A.lighting().unwrap();
    for (i, hex) in reports.iter().enumerate() {
        let mode = (i + 1) % 20;
        let mut s = Settings::initial(mode);
        s.colorful = !matches!(mode, 1 | 9 | 17);
        if matches!(mode, 4 | 9 | 10 | 17) {
            s.speed = 5;
        }
        let data = map.packet(mode, s).unwrap();
        assert_eq!(
            data[..16]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            *hex
        );
        assert_eq!(data[16..], [0; 48]);
    }
}
