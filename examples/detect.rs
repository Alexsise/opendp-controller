fn main() -> std::io::Result<()> {
    println!(
        "KD21A configuration interface detected, revision {:04X}",
        opendp_controller::KD21A.detect()?
    );
    Ok(())
}
