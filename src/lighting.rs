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

#[derive(Clone, Copy)]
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
    // KD21A feature payload only. No HID report ID or transaction framing.
    pub fn packet(self, mode: usize) -> [u8; 64] {
        let mut data = [0; 64];
        if mode != 0 {
            data[0] = mode as u8;
            data[1..4].copy_from_slice(&self.rgb);
            data[8..12].copy_from_slice(&[
                self.colorful as u8,
                self.brightness,
                self.speed,
                self.direction,
            ]);
        }
        data[14..16].copy_from_slice(&[0xaa, 0x55]);
        data
    }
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
        let bytes = s.packet(mode);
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
