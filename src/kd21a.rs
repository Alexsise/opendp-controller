//! KD21A lighting sequence observed in N03 frames 741–755 and N10 frames 293–307.
use crate::{
    KD21A,
    hid::{Backend, Kind, Session},
    lighting::{EFFECTS, Settings},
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

pub fn apply(mode: usize, s: Settings) -> io::Result<()> {
    let mut session = KD21A.open()?;
    if session.descriptor()? != DESCRIPTOR {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "Unrecognized KD21A HID descriptor",
        ));
    }
    transfer(&mut session, mode, s, || {
        std::thread::sleep(Duration::from_millis(35))
    })
}

fn transfer<B: Backend>(
    session: &mut Session<B>,
    mode: usize,
    s: Settings,
    wait: impl Fn(),
) -> io::Result<()> {
    let direction_ok = match mode {
        10 => matches!(s.direction, 2 | 3),
        11 => s.direction <= 1,
        _ => s.direction == 0,
    };
    if mode >= EFFECTS.len()
        || !direction_ok
        || !(1..=5).contains(&s.speed)
        || !(1..=5).contains(&s.brightness)
    {
        return Err(ErrorKind::InvalidInput.into());
    }
    for op in [0x18, 0x13, 0x02, 0xf0] {
        if op == 0x02 {
            session.send(Kind::Feature, &s.packet(mode))?;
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
        let mut session = Session::mock(KD21A, Mock::default());
        transfer(&mut session, 1, Settings::initial(1), || {}).unwrap();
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
                KD21A,
                Mock {
                    fail_at,
                    ..Mock::default()
                },
            );
            assert!(transfer(&mut session, 1, Settings::initial(1), || {}).is_err());
            assert_eq!(session.into_mock().writes.len(), fail_at);
        }
        let mut session = Session::mock(KD21A, Mock::default());
        assert!(transfer(&mut session, 20, Settings::initial(1), || {}).is_err());
        assert!(session.into_mock().writes.is_empty());
    }
}
