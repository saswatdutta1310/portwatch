mod ports;
mod process;

fn main() -> anyhow::Result<()> {
    let mut scanner = process::Scanner::new()?;
    for entry in scanner.scan()? {
        println!("{entry:?}");
    }
    Ok(())
}
