mod cli;
mod ports;
mod process;

use std::process::ExitCode;

fn main() -> ExitCode {
    match cli::run() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("portwatch: {err:#}");
            ExitCode::from(2)
        }
    }
}
