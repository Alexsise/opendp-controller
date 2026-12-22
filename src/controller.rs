//! KD21A lighting sequence observed in N03 frames 741–755 and N10 frames 293–307.
use crate::{
    Controller,
    hid::{Backend, Kind, Session},
    lighting::{Map, Settings},
};
use std::{
    io::{self, Error, ErrorKind},
    time::Duration,
};

// Exact HIDAPI Windows descriptor for the tested collection. Qualify other
// backends separately, since descriptor reconstruction can differ.
const DESCRIPTOR: &[u8] = &[
    0x06, 0x13, 0xff, 0x09, 1, 0xa1, 1, 0x09, 2, 0x15, 0, 0x26, 0xff, 0, 0x75, 8, 0x95, 64, 0x81,
    2, 0x09, 3, 0x15, 0, 0x26, 0xff, 0, 0x75, 8, 0x95, 64, 0x91, 2, 0x0a, 0, 0xff, 0x15, 0, 0x26,
    0xff, 0, 0x75, 8, 0x95, 64, 0xb1, 2, 0xc0,
];

impl Controller {
    fn lighting_session(&self) -> io::Result<Session<hidapi::HidDevice>> {
        self.lighting()?;
        let session = self.endpoint.open()?;
        if session.descriptor()? != DESCRIPTOR {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "Unrecognized lighting HID descriptor",
            ));
        }
        Ok(session)
    }

    /// One N12 LED frame, indexed by lighting index. Values are raw output
    /// samples and cannot be used as editable effect settings.
    pub fn led_snapshot(&self) -> io::Result<Vec<[u8; 3]>> {
        snapshot(&mut self.lighting_session()?, |ms| {
            std::thread::sleep(Duration::from_millis(ms))
        })
    }

    /// N12 frames 25 onward, one cycle only. No configuration payload.
    pub fn poll_leds_once(&self) -> io::Result<Vec<[u8; 3]>> {
        let mut session = self.lighting_session()?;
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let mut request = [0; 64];
        request[..2].copy_from_slice(&[4, 2]);
        session.send(Kind::Feature, &request)?;
        wait(35);
        let reply = session.read_feature()?;
        if reply[..4] != [4, 2, 0, 1] {
            return Err(Error::new(
                ErrorKind::InvalidData,
                format!("Unexpected 04 02 reply {:02X?}", &reply[..9]),
            ));
        }
        wait(13);
        snapshot(&mut session, wait)
    }

    /// Experimental single snapshot with the observed start and finish commands.
    pub fn session_snapshot(&self) -> io::Result<Vec<[u8; 3]>> {
        let mut session = self.lighting_session()?;
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let mut command = [0; 64];
        command[..2].copy_from_slice(&[4, 0x18]);
        session.send(Kind::Feature, &command)?;
        let result = (|| {
            wait(35);
            let ack = session.read_feature()?;
            if ack[..4] != [4, 0x18, 0, 1] {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    format!("Unexpected start reply {:02X?}", &ack[..9]),
                ));
            }
            wait(35);
            snapshot(&mut session, wait)
        })();
        // Always attempt the finish even if acknowledgement or block validation failed.
        wait(35);
        command[1] = 0xf0;
        session
            .send(Kind::Feature, &command)
            .map_err(|e| Error::other(format!("Finish failed: {e}")))?;
        result
    }

    pub fn apply(&self, mode: usize, s: Settings) -> io::Result<()> {
        let map = self.lighting()?;
        let mut session = self.lighting_session()?;
        transfer(map, &mut session, mode, s, || {
            std::thread::sleep(Duration::from_millis(35))
        })
    }
}
fn snapshot<B: Backend>(session: &mut Session<B>, wait: impl Fn(u64)) -> io::Result<Vec<[u8; 3]>> {
    let mut request = [0; 64];
    request[..2].copy_from_slice(&[4, 0xf5]);
    request[8] = 9;
    session.send(Kind::Feature, &request)?;
    wait(8);
    let ack = session.read_feature()?;
    if ack[..4] != [4, 0xf5, 0, 1] || ack[8] != 9 {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!("Unexpected LED reply {:02X?}", &ack[..9]),
        ));
    }
    let mut leds = Vec::with_capacity(144);
    for slot in 0..9 {
        let block = leds.len() / 16;
        wait(if slot == 0 { 10 } else { 4 });
        let data = session.read_feature()?;
        // N02 frames 40 and 42 repeat the same acknowledgement.
        if slot == 0 && data == ack {
            continue;
        }
        for (i, entry) in data.as_chunks::<4>().0.iter().enumerate() {
            if entry[0] as usize != block * 16 + i {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    format!(
                        "Unexpected LED index {} at block {block}, entry {i}, prefix {:02X?}",
                        entry[0],
                        &data[..9]
                    ),
                ));
            }
            leds.push([entry[1], entry[2], entry[3]]);
        }
    }
    Ok(leds)
}
fn transfer<B: Backend>(
    map: &Map,
    session: &mut Session<B>,
    mode: usize,
    s: Settings,
    wait: impl Fn(),
) -> io::Result<()> {
    let packet = map.packet(mode, s)?;
    for op in [0x18, 0x13, 0x02, 0xf0] {
        if op == 0x02 {
            session.send(Kind::Feature, &packet)?;
            wait();
        }
        let mut request = [0; 64];
        request[..2].copy_from_slice(&[4, op]);
        if op == 0x13 {
            request[8] = 1;
        }
        session.send(Kind::Feature, &request)?;
        if op == 0xf0 {
            break;
        }
        wait();
        let response = session.read_feature()?;
        // 04 02 bytes 4–5 vary across captures. Do not treat them as readback.
        if response[..4] != [4, op, 0, 1] || (op == 0x13 && response[8] != 1) {
            return Err(Error::new(
                ErrorKind::InvalidData,
                format!("Unexpected reply to 04 {op:02X}: {:02X?}", &response[..4]),
            ));
        }
        wait();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::KD21A;
    struct LedReplies {
        reads: usize,
        flag: u8,
        duplicates: usize,
        colors: Option<[[u8; 3]; 144]>,
    }
    impl Backend for LedReplies {
        fn transmit(&mut self, kind: Kind, f: &[u8]) -> io::Result<()> {
            assert_eq!(kind, Kind::Feature);
            let mut query = [0; 65];
            query[1..3].copy_from_slice(&[4, 0xf5]);
            query[9] = 9;
            assert_eq!(f, query);
            Ok(())
        }
        fn receive_feature(&mut self, f: &mut [u8]) -> io::Result<usize> {
            if self.reads <= self.duplicates {
                f[1..5].copy_from_slice(&[4, 0xf5, 0, self.flag]);
                f[9] = 9;
            } else {
                for (i, entry) in f[1..].as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let index = (self.reads - 1 - self.duplicates) * 16 + i;
                    let [r, g, b] = self.colors.as_ref().map_or([1, 2, 3], |frame| frame[index]);
                    *entry = [index as u8, r, g, b];
                }
            }
            self.reads += 1;
            Ok(65)
        }
    }
    #[test]
    fn static_red_hardware_readings() {
        #[derive(serde::Deserialize)]
        struct Fixture {
            effect: String,
            configured_rgb: [u8; 3],
            brightness: usize,
            readings: Vec<Reading>,
        }
        #[derive(serde::Deserialize)]
        struct Reading {
            key: String,
            led_index: usize,
            rgb: [u8; 3],
        }
        for (i, red) in [0, 30, 63, 94, 126].into_iter().enumerate() {
            let level = i + 1;
            let path = format!(
                "{}/tests/fixtures/kd21a/static_red_brightness_{level}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let fixture: Fixture = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            assert_eq!(fixture.effect, "Static");
            assert_eq!(fixture.brightness, level);
            assert_eq!(fixture.configured_rgb, [255, 0, 0]);
            assert_eq!(fixture.readings.len(), 21);
            // Only mapped colors were recorded. Framing and unused slots are synthetic.
            let mut colors = [[0; 3]; 144];
            let mut indices = std::collections::BTreeSet::new();
            for reading in &fixture.readings {
                assert!(indices.insert(reading.led_index));
                colors[reading.led_index] = reading.rgb;
            }
            for duplicates in [0, 1] {
                let backend = LedReplies {
                    reads: 0,
                    flag: 1,
                    duplicates,
                    colors: Some(colors),
                };
                let mut session = Session::mock(KD21A.endpoint.clone(), backend);
                let decoded = snapshot(&mut session, |_| {}).unwrap();
                for line in KD21A.layout.lines() {
                    let fields: Vec<_> = line.split('\t').collect();
                    let index: usize = fields[2].parse().unwrap();
                    let reading = fixture
                        .readings
                        .iter()
                        .find(|r| r.key == fields[0])
                        .unwrap();
                    assert_eq!(reading.led_index, index);
                    let expected = if fields[0] == "Num" && matches!(level, 1 | 3) {
                        [126, 255, 255]
                    } else {
                        [red, 0, 0]
                    };
                    assert_eq!(
                        decoded[index], expected,
                        "brightness {level}, key {}",
                        fields[0]
                    );
                }
            }
        }
    }
    #[test]
    fn snapshot_requires_ack() {
        for flag in [0, 1] {
            let mut session = Session::mock(
                KD21A.endpoint.clone(),
                LedReplies {
                    reads: 0,
                    flag,
                    duplicates: 0,
                    colors: None,
                },
            );
            let result = snapshot(&mut session, |_| {});
            if flag == 0 {
                assert!(result.is_err());
                assert_eq!(session.into_mock().reads, 1);
            } else {
                assert_eq!(result.unwrap()[69], [1, 2, 3]);
                assert_eq!(session.into_mock().reads, 10);
            }
        }
    }
    #[test]
    fn snapshot_accepts_only_one_duplicate() {
        for duplicates in [1, 2] {
            let mut session = Session::mock(
                KD21A.endpoint.clone(),
                LedReplies {
                    reads: 0,
                    flag: 1,
                    duplicates,
                    colors: None,
                },
            );
            let result = snapshot(&mut session, |_| {});
            assert_eq!(result.is_ok(), duplicates == 1);
            assert_eq!(
                session.into_mock().reads,
                if duplicates == 1 { 10 } else { 3 }
            );
        }
    }
    #[test]
    fn n02_duplicate_capture() {
        // N02 frames 40–58, feature responses only.
        let replies = [
            "04f50001000000000900000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "04f50001000000000900000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "000000000100000002000000030000000400000005000000060000000700000008000000090000000a0000000b0000000c0000000d0000000e0000000f000000",
            "100000001100000012000000130000001400000015000000160000001700000018000000190000001a0000001b0000001c0000001d0000001e0000001f000000",
            "20001d6121001d6122001d61230000002400000025000000260000002700000028000000290000002a0000002b0000002c0000002d0000002e0000002f000000",
            "300000003100000032001d613300007f34003b4335000000360000003700000038000000390000003a0000003b0000003c0000003d0000003e0000003f000000",
            "4000000041000000420000004300000044003b4345001d6146003b434700000048000000490000004a0000004b0000004c0000004d0000004e0000004f000000",
            "50000000510000005200000053000000540000005500000056003b4357003b4358003b43590000005a0000005b0000005c0000005d0000005e0000005f000000",
            "60000000610000006200000063000000640000006500000066000000670000006800611d6900611d6a00611d6b0000006c0000006d0000006e0000006f000000",
            "700000007100000072000000730000007400000075001d6176003b4377007f007800000079003b437a00611d7b00611d7c0000007d0000007e0000007f000000",
        ];
        struct Replay(std::array::IntoIter<&'static str, 10>);
        impl Backend for Replay {
            fn transmit(&mut self, _: Kind, _: &[u8]) -> io::Result<()> {
                Ok(())
            }
            fn receive_feature(&mut self, frame: &mut [u8]) -> io::Result<usize> {
                let hex = self.0.next().unwrap();
                for (i, byte) in frame[1..].iter_mut().enumerate() {
                    *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
                }
                Ok(65)
            }
        }
        let mut session = Session::mock(KD21A.endpoint.clone(), Replay(replies.into_iter()));
        let leds = snapshot(&mut session, |_| {}).unwrap();
        assert_eq!(leds.len(), 128);
        assert_eq!(leds[69], [0, 29, 97]);
        assert_eq!(leds[123], [0, 97, 29]);
        for line in KD21A.layout.lines() {
            assert!(line.split('\t').nth(2).unwrap().parse::<usize>().unwrap() < leds.len());
        }
    }
    #[derive(Default)]
    struct Mock {
        writes: Vec<Vec<u8>>,
        fail_at: usize,
    }
    impl Backend for Mock {
        fn transmit(&mut self, kind: Kind, frame: &[u8]) -> io::Result<()> {
            assert_eq!(kind, Kind::Feature);
            assert_eq!(frame.len(), 65);
            assert_eq!(frame[0], 0);
            self.writes.push(frame[1..].to_vec());
            Ok(())
        }
        fn receive_feature(&mut self, frame: &mut [u8]) -> io::Result<usize> {
            let n = self.writes.len();
            assert!(matches!(n, 1 | 2 | 4));
            frame[1..].copy_from_slice(self.writes.last().unwrap());
            if n != self.fail_at {
                frame[4] = 1;
            }
            if n == 4 {
                frame[5] = 5;
                frame[6] = 4;
            }
            Ok(65)
        }
    }
    #[test]
    fn static_white_n10() {
        let mut session = Session::mock(KD21A.endpoint.clone(), Mock::default());
        transfer(
            KD21A.lighting().unwrap(),
            &mut session,
            1,
            Settings::initial(1),
            || {},
        )
        .unwrap();
        let reports = session.into_mock().writes;
        assert_eq!(reports.len(), 5);
        for (data, hex) in reports.iter().zip([
            "0418",
            "041300000000000001",
            "01ffffff00000000000503000000aa55",
            "0402",
            "04f0",
        ]) {
            assert_eq!(
                data.iter().map(|b| format!("{b:02x}")).collect::<String>(),
                format!("{hex:0<128}")
            );
        }
    }
    #[test]
    fn fail_closed() {
        for fail_at in [1, 2, 4] {
            let mut session = Session::mock(
                KD21A.endpoint.clone(),
                Mock {
                    fail_at,
                    ..Mock::default()
                },
            );
            assert!(
                transfer(
                    KD21A.lighting().unwrap(),
                    &mut session,
                    1,
                    Settings::initial(1),
                    || {}
                )
                .is_err()
            );
            assert_eq!(session.into_mock().writes.len(), fail_at);
        }
        let mut session = Session::mock(KD21A.endpoint.clone(), Mock::default());
        assert!(
            transfer(
                KD21A.lighting().unwrap(),
                &mut session,
                20,
                Settings::initial(1),
                || {}
            )
            .is_err()
        );
        assert!(session.into_mock().writes.is_empty());
    }
}
