use std::io::IsTerminal;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::ports::{Entry, Proto, Scope};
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
    List {
        /// Output as JSON
        #[arg(long)]
        json: bool,
    },
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.1}GB", b / GB)
    } else if b >= MB {
        format!("{:.1}MB", b / MB)
    } else if b >= KB {
        format!("{:.0}KB", b / KB)
    } else {
        format!("{bytes}B")
    }
}

pub fn truncate_cmd(cmd: &str, max_chars: usize) -> String {
    if cmd.is_empty() {
        return "-".to_string();
    }
    let count = cmd.chars().count();
    if count <= max_chars {
        cmd.to_string()
    } else {
        let mut s: String = cmd.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn print_table(entries: &[Entry]) {
    let color = std::io::stdout().is_terminal();
    println!(
        "{:<6} {:<5} {:<7} {:<16} {:>7} {:>6} {:<8} {:<18} {}",
        "PORT", "PROTO", "PID", "NAME", "MEM", "CPU", "SCOPE", "KIND", "CMD"
    );

    for e in entries {
        let proto = match e.proto {
            Proto::Tcp => "tcp",
            Proto::Udp => "udp",
        };
        let scope_raw = match e.scope {
            Scope::Local => "local",
            Scope::Exposed => "exposed",
        };
        let scope_str = if color && e.scope == Scope::Exposed {
            format!("\x1b[33m{scope_raw:<8}\x1b[0m")
        } else {
            format!("{scope_raw:<8}")
        };

        let kind_base = e.kind.unwrap_or("-");
        let kind_raw = if e.orphan {
            format!("{kind_base} (orphan)")
        } else {
            kind_base.to_string()
        };
        let kind_str = if color && e.orphan {
            format!("\x1b[31m{kind_raw:<18}\x1b[0m")
        } else {
            format!("{kind_raw:<18}")
        };

        let mem = format_size(e.mem_bytes);
        let cpu = format!("{:.1}%", e.cpu);
        let cmd = truncate_cmd(&e.cmd, 60);

        println!(
            "{:<6} {:<5} {:<7} {:<16} {:>7} {:>6} {} {} {}",
            e.port, proto, e.pid, e.name, mem, cpu, scope_str, kind_str, cmd
        );
    }
}

pub fn run() -> Result<ExitCode> {
    let cli = Cli::parse();
    match cli.command {
        Some(Command::List { json }) => {
            let mut scanner = Scanner::new()?;
            let entries = scanner.scan_once()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&entries)?);
            } else {
                print_table(&entries);
            }
            Ok(ExitCode::SUCCESS)
        }
        None => {
            eprintln!("interactive mode is not available yet");
            Ok(ExitCode::from(2))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_size_scales_units() {
        assert_eq!(format_size(512), "512B");
        assert_eq!(format_size(2048), "2KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5.0MB");
        assert_eq!(format_size(2 * 1024 * 1024 * 1024), "2.0GB");
    }

    #[test]
    fn truncate_cmd_handles_empty_short_and_long() {
        assert_eq!(truncate_cmd("", 60), "-");
        assert_eq!(truncate_cmd("node server.js", 60), "node server.js");
        let long = "a".repeat(70);
        let truncated = truncate_cmd(&long, 60);
        assert_eq!(truncated.chars().count(), 60);
        assert!(truncated.ends_with('…'));
    }
}
