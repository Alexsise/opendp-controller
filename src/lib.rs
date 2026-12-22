mod controller;
pub mod hid;
pub mod lighting;
use hid::Endpoint;
use lighting::Map;
use std::sync::LazyLock;
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DeviceDefinition {
    name: String,
    kind: String,
    hid: Endpoint,
}

pub struct Controller {
    pub name: String,
    pub kind: String,
    pub layout: &'static str,
    pub(crate) endpoint: Endpoint,
    lighting: Option<Map>,
}

impl Controller {
    fn load(device: &str, layout: &'static str, lighting: Option<&str>) -> Result<Self, String> {
        let DeviceDefinition {
            name,
            kind,
            hid: endpoint,
        } = toml::from_str(device).map_err(|e| e.to_string())?;
        if name.trim().is_empty() || kind.trim().is_empty() {
            return Err("Missing device name or kind".into());
        }
        if endpoint.product.is_empty()
            || endpoint.interface < 0
            || endpoint.vid == 0
            || endpoint.pid == 0
        {
            return Err("Invalid HID identity".into());
        }
        let lighting = lighting
            .map(|s| Map::parse(s, endpoint.feature_bytes))
            .transpose()?;
        Ok(Self {
            name,
            kind,
            layout,
            endpoint,
            lighting,
        })
    }
    pub fn detect(&self) -> std::io::Result<u16> {
        self.endpoint.detect()
    }
    pub fn descriptor(&self) -> std::io::Result<Vec<u8>> {
        self.endpoint.open()?.descriptor()
    }
    pub fn lighting(&self) -> std::io::Result<&Map> {
        self.lighting
            .as_ref()
            .ok_or(std::io::ErrorKind::Unsupported.into())
    }
}
pub static KD21A: LazyLock<Controller> = LazyLock::new(|| {
    Controller::load(
        include_str!("../supported_devices/kd21a/device.toml"),
        include_str!("../supported_devices/kd21a/layout.tsv"),
        Some(include_str!("../supported_devices/kd21a/lighting.toml")),
    )
    .expect("Invalid KD21A definition")
});
pub static KD87A: LazyLock<Controller> = LazyLock::new(|| {
    Controller::load(
        include_str!("../supported_devices/kd87a/device.toml"),
        include_str!("../supported_devices/kd87a/layout.tsv"),
        None,
    )
    .expect("Invalid KD87A definition")
});

#[test]
fn profile_schema() {
    let source = include_str!("../supported_devices/kd21a/device.toml");
    let parse = |text: &str| Controller::load(text, "", None);
    assert!(parse(&source.replace("0x0C45", "0x0C_45 # vendor")).is_ok());
    assert!(parse(&format!("{source}\nunknown = 1")).is_err());
    assert!(parse(&source.replace("interface = 2", "interface = -1")).is_err());
}

#[test]
fn profiles() {
    assert_eq!(KD21A.layout.lines().count(), 21);
    assert_eq!(KD87A.layout.lines().count(), 85);
    assert_eq!(KD87A.endpoint.interface, 3);
    assert_eq!(KD21A.endpoint.interface, 2);
    assert_eq!(
        KD87A
            .apply(1, lighting::Settings::initial(1))
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::Unsupported
    );
}
