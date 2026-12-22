use opendp_controller::KD21A;

fn main() -> std::io::Result<()> {
    let leds = match std::env::args().nth(1).as_deref() {
        Some("--session") => KD21A.session_snapshot()?,
        Some("--poll-once") => KD21A.poll_leds_once()?,
        None => KD21A.led_snapshot()?,
        _ => return Err(std::io::ErrorKind::InvalidInput.into()),
    };
    for row in KD21A.layout.lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let index: usize = fields[2].parse().expect("embedded lighting index");
        let [r, g, b] = leds[index];
        println!("{:>6}  {index:3}  #{r:02X}{g:02X}{b:02X}", fields[0]);
    }
    Ok(())
}
