use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::ports::Proto;
use crate::process::Scanner;

#[derive(Parser)]
#[command(version, about, args_conflicts_with_subcommands = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    /// List listening ports and their owning processes
    List,
}

pub fn run() -> Result<ExitCode> {
    let cli = Cli::parse();
    match cli.command {
        Some(Command::List) => {
            let mut scanner = Scanner::new()?;
            let entries = scanner.scan_once()?;
            for e in entries {
                let proto = match e.proto {
                    Proto::Tcp => "tcp",
                    Proto::Udp => "udp",
                };
                println!("{} {} {} {}", e.port, proto, e.pid, e.name);
            }
            Ok(ExitCode::SUCCESS)
        }
        None => {
            eprintln!("interactive mode is not available yet");
            Ok(ExitCode::from(2))
        }
    }
}
