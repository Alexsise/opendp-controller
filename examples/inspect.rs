fn main() -> std::io::Result<()> {
    println!("{:02x?}", opendp_controller::KD21A.open()?.descriptor()?);
    Ok(())
}
