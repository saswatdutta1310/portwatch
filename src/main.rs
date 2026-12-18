mod cli;
mod ports;
mod process;
mod tui;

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
