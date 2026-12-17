mod ports;

fn main() -> anyhow::Result<()> {
    for entry in ports::scan()? {
        println!("{entry:?}");
    }
    Ok(())
}
