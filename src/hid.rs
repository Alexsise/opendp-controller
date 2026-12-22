//! Device-independent transport. Payload sizes exclude the HIDAPI report-ID prefix.
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::io::{self, Error, ErrorKind};

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    pub vid: u16,
    pub pid: u16,
    pub product: String,
    pub interface: i32,
    pub usage_page: u16,
    pub usage: u16,
    pub report_id: u8,
    pub feature_bytes: usize,
    pub output_bytes: usize,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Feature,
    Output,
}
impl Endpoint {
    fn matches(&self, d: &DeviceInfo) -> bool {
        d.vendor_id() == self.vid
            && d.product_id() == self.pid
            && d.product_string() == Some(self.product.as_str())
            && d.interface_number() == self.interface
            && d.usage_page() == self.usage_page
            && d.usage() == self.usage
    }
    fn find<'a>(&self, api: &'a HidApi) -> io::Result<&'a DeviceInfo> {
        let mut matches = api.device_list().filter(|d| self.matches(d));
        let first = matches.next().ok_or(ErrorKind::NotFound)?;
        if matches.next().is_some() {
            return Err(Error::new(
                ErrorKind::AlreadyExists,
                "Multiple matching devices",
            ));
        }
        Ok(first)
    }
    pub fn detect(&self) -> io::Result<u16> {
        let api = HidApi::new().map_err(Error::other)?;
        Ok(self.find(&api)?.release_number())
    }
    pub fn open(&self) -> io::Result<Session<HidDevice>> {
        let api = HidApi::new().map_err(Error::other)?;
        let device = self.find(&api)?.open_device(&api).map_err(Error::other)?;
        Ok(Session {
            endpoint: self.clone(),
            device,
        })
    }
    pub fn prepare(&self, kind: Kind, payload: &[u8]) -> io::Result<Vec<u8>> {
        let len = match kind {
            Kind::Feature => self.feature_bytes,
            Kind::Output => self.output_bytes,
        };
        if len == 0 || payload.len() != len {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "Unsupported report or invalid payload size",
            ));
        }
        let mut frame = Vec::with_capacity(len + 1);
        frame.push(self.report_id);
        frame.extend_from_slice(payload);
        Ok(frame)
    }
}
pub trait Backend {
    fn transmit(&mut self, kind: Kind, frame: &[u8]) -> io::Result<()>;
    fn receive_feature(&mut self, frame: &mut [u8]) -> io::Result<usize>;
}
impl Backend for HidDevice {
    fn transmit(&mut self, kind: Kind, frame: &[u8]) -> io::Result<()> {
        match kind {
            Kind::Feature => self.send_feature_report(frame).map_err(Error::other),
            Kind::Output => {
                if self.write(frame).map_err(Error::other)? != frame.len() {
                    return Err(ErrorKind::WriteZero.into());
                }
                Ok(())
            }
        }
    }
    fn receive_feature(&mut self, frame: &mut [u8]) -> io::Result<usize> {
        self.get_feature_report(frame).map_err(Error::other)
    }
}
pub struct Session<B> {
    endpoint: Endpoint,
    device: B,
}
impl Session<HidDevice> {
    pub fn descriptor(&self) -> io::Result<Vec<u8>> {
        let mut buf = vec![0; 4096];
        let len = self
            .device
            .get_report_descriptor(&mut buf)
            .map_err(Error::other)?;
        buf.truncate(len);
        Ok(buf)
    }
}
impl<B: Backend> Session<B> {
    pub fn send(&mut self, kind: Kind, payload: &[u8]) -> io::Result<()> {
        let frame = self.endpoint.prepare(kind, payload)?;
        self.device.transmit(kind, &frame)
    }
    pub fn read_feature(&mut self) -> io::Result<Vec<u8>> {
        let e = &self.endpoint;
        let mut frame = e.prepare(Kind::Feature, &vec![0; e.feature_bytes])?;
        let n = self.device.receive_feature(&mut frame)?;
        if n != frame.len() || frame[0] != e.report_id {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "Unexpected HID feature length or ID",
            ));
        }
        Ok(frame.split_off(1))
    }
}

#[cfg(test)]
impl<B> Session<B> {
    pub(crate) fn mock(endpoint: Endpoint, device: B) -> Self {
        Self { endpoint, device }
    }
    pub(crate) fn into_mock(self) -> B {
        self.device
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{KD21A, lighting::Settings};
    #[derive(Default)]
    struct Fake(Vec<(Kind, Vec<u8>)>);
    impl Backend for Fake {
        fn transmit(&mut self, k: Kind, f: &[u8]) -> io::Result<()> {
            self.0.push((k, f.to_vec()));
            Ok(())
        }
        fn receive_feature(&mut self, f: &mut [u8]) -> io::Result<usize> {
            let data = &self.0.last().unwrap().1;
            f[..data.len()].copy_from_slice(data);
            Ok(data.len())
        }
    }
    #[test]
    fn framing_and_dispatch() {
        let mut s = Session {
            endpoint: KD21A.endpoint.clone(),
            device: Fake::default(),
        };
        let p = KD21A
            .lighting()
            .unwrap()
            .packet(1, Settings::initial(1))
            .unwrap();
        assert!(s.send(Kind::Feature, &p[..63]).is_err());
        assert!(s.device.0.is_empty());
        s.send(Kind::Feature, &p).unwrap();
        assert_eq!(s.device.0[0].0, Kind::Feature);
        assert_eq!(&s.device.0[0].1[..5], &[0, 1, 255, 255, 255]);
        assert_eq!(s.read_feature().unwrap(), p);
        s.device.0[0].1[0] = 1;
        assert!(s.read_feature().is_err());
        s.device.0[0].1 = vec![0; 64];
        assert!(s.read_feature().is_err());
        s.endpoint.report_id = 7;
        s.endpoint.output_bytes = 3;
        s.send(Kind::Output, &[1, 2, 3]).unwrap();
        assert_eq!(s.device.0[1], (Kind::Output, vec![7, 1, 2, 3]));
    }
}
