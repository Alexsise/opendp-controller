pub mod hid;
pub mod lighting;
pub const KD21A: hid::Endpoint = hid::Endpoint {
    vid: 0x0c45,
    pid: 0x8006,
    product: "Numpad",
    interface: 2,
    usage_page: 0xff13,
    usage: 1,
    report_id: 0,
    feature_bytes: 64,
    output_bytes: 64,
};
pub mod kd21a;
