use std::collections::HashSet;
use std::io::{IsTerminal, Write};
use std::net::TcpListener;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::ports::{self, Entry, Proto, Scope};
use crate::process::{KillOutcome, Scanner};

#[derive(Parser)]
#[command(version, about, args_conflicts_with_subcommands = true)]
pub struct Cli {
    /// Port number to inspect
    pub port: Option<u16>,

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
        /// Only show ports reachable from other machines (bound on non-loopback addresses)
        #[arg(long)]
        exposed: bool,
    },
    /// Find the next open TCP port starting from a given port
    Free {
        /// Starting port number
        #[arg(default_value_t = 3000)]
        start: u16,
    },
    /// Stop the process(es) listening on a port
    Kill {
        /// Port number to kill
        port: u16,
        /// Force kill immediately instead of graceful terminate
        #[arg(short, long)]
        force: bool,
    },
    /// List orphaned dev processes (zombie servers) and optionally kill them
    Clean {
        /// Terminate the orphaned processes after listing them
        #[arg(long)]
        apply: bool,
        /// Force kill instead of graceful terminate when applying
        #[arg(short, long)]
        force: bool,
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
        "{:<6} {:<5} {:<7} {:<16} {:>7} {:>6} {:<8} {:<18} CMD",
        "PORT", "PROTO", "PID", "NAME", "MEM", "CPU", "SCOPE", "KIND"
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

pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    let rem_secs = secs % 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else if mins > 0 {
        format!("{mins}m {rem_secs}s")
    } else {
        format!("{rem_secs}s")
    }
}

fn print_details(entries: &[Entry]) {
    for (i, e) in entries.iter().enumerate() {
        if i > 0 {
            println!();
        }
        let proto = match e.proto {
            Proto::Tcp => "tcp",
            Proto::Udp => "udp",
        };
        let scope = match e.scope {
            Scope::Local => "local",
            Scope::Exposed => "exposed",
        };
        let kind_base = e.kind.unwrap_or("-");
        let kind = if e.orphan {
            format!("{kind_base} (orphan)")
        } else {
            kind_base.to_string()
        };
        let ppid = e
            .ppid
            .map(|p| p.to_string())
            .unwrap_or_else(|| "-".to_string());
        let cwd = e.cwd.as_deref().unwrap_or("-");
        let cmd = if e.cmd.is_empty() { "-" } else { &e.cmd };

        println!("Port:    {}/{}", e.port, proto);
        println!("PID:     {}", e.pid);
        println!("Name:    {}", e.name);
        println!("Kind:    {kind}");
        println!("Scope:   {scope} ({})", e.addr);
        println!("Memory:  {}", format_size(e.mem_bytes));
        println!("CPU:     {:.1}%", e.cpu);
        println!("Uptime:  {}", format_uptime(e.uptime_secs));
        println!("PPID:    {ppid}");
        println!("CWD:     {cwd}");
        println!("Command: {cmd}");
    }
}

pub fn find_free_port(start: u16, occupied: &HashSet<u16>) -> Option<u16> {
    (start..=u16::MAX)
        .find(|&port| !occupied.contains(&port) && TcpListener::bind(("0.0.0.0", port)).is_ok())
}

pub fn confirm_answer(input: &str) -> bool {
    matches!(input.trim().to_lowercase().as_str(), "y" | "yes")
}

fn terminate_entries(scanner: &mut Scanner, entries: &[Entry], force: bool) -> bool {
    let mut seen = HashSet::new();
    let mut had_error = false;
    for entry in entries {
        if !seen.insert(entry.pid) {
            continue;
        }
        match scanner.kill_pid(entry.pid, force) {
            Ok(KillOutcome::Terminated | KillOutcome::ForceKilled) => {
                println!(
                    "killed {} (pid {}) on port {}",
                    entry.name, entry.pid, entry.port
                );
            }
            Ok(KillOutcome::FallbackForceKilled) => {
                println!(
                    "graceful terminate is not supported here; force-killed {} (pid {}) on port {}",
                    entry.name, entry.pid, entry.port
                );
            }
            Ok(KillOutcome::StillRunning) => {
                eprintln!(
                    "{} (pid {}) on port {} is still running after 1.5s; retry with --force",
                    entry.name, entry.pid, entry.port
                );
                had_error = true;
            }
            Err(err) => {
                eprintln!("portwatch: {err:#}");
                had_error = true;
            }
        }
    }
    had_error
}

pub fn run() -> Result<ExitCode> {
    let cli = Cli::parse();
    match (cli.command, cli.port) {
        (Some(Command::List { json, exposed }), _) => {
            let mut scanner = Scanner::new()?;
            let mut entries = scanner.scan_once()?;
            if exposed {
                entries.retain(|e| e.scope == Scope::Exposed);
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&entries)?);
            } else {
                print_table(&entries);
            }
            Ok(ExitCode::SUCCESS)
        }
        (Some(Command::Free { start }), _) => {
            let occupied: HashSet<u16> = ports::scan()?.into_iter().map(|e| e.port).collect();
            match find_free_port(start, &occupied) {
                Some(port) => {
                    println!("{port}");
                    Ok(ExitCode::SUCCESS)
                }
                None => Ok(ExitCode::from(1)),
            }
        }
        (Some(Command::Kill { port, force }), _) => {
            let mut scanner = Scanner::new()?;
            let entries: Vec<Entry> = scanner
                .scan()?
                .into_iter()
                .filter(|e| e.port == port)
                .collect();
            if entries.is_empty() {
                eprintln!("port {port} is free");
                return Ok(ExitCode::from(1));
            }

            if terminate_entries(&mut scanner, &entries, force) {
                Ok(ExitCode::from(2))
            } else {
                Ok(ExitCode::SUCCESS)
            }
        }
        (Some(Command::Clean { apply, force }), _) => {
            let mut scanner = Scanner::new()?;
            let orphans: Vec<Entry> = scanner
                .scan_once()?
                .into_iter()
                .filter(|e| e.orphan)
                .collect();
            if orphans.is_empty() {
                println!("no orphaned dev processes found — all clean");
                return Ok(ExitCode::SUCCESS);
            }

            print_table(&orphans);
            if !apply {
                println!();
                println!(
                    "{} orphaned process(es) found. Re-run with --apply to terminate them.",
                    orphans.len()
                );
                return Ok(ExitCode::SUCCESS);
            }

            let targets: usize = orphans.iter().map(|e| e.pid).collect::<HashSet<_>>().len();
            println!();
            print!("Terminate {targets} orphaned process(es)? [y/N] ");
            std::io::stdout().flush().ok();
            let mut answer = String::new();
            if std::io::stdin().read_line(&mut answer).is_ok() && confirm_answer(&answer) {
                if terminate_entries(&mut scanner, &orphans, force) {
                    Ok(ExitCode::from(2))
                } else {
                    Ok(ExitCode::SUCCESS)
                }
            } else {
                println!("aborted — nothing was killed");
                Ok(ExitCode::SUCCESS)
            }
        }
        (None, Some(port)) => {
            let mut scanner = Scanner::new()?;
            let entries: Vec<Entry> = scanner
                .scan_once()?
                .into_iter()
                .filter(|e| e.port == port)
                .collect();
            if entries.is_empty() {
                eprintln!("port {port} is free");
                Ok(ExitCode::from(1))
            } else {
                print_details(&entries);
                Ok(ExitCode::SUCCESS)
            }
        }
        (None, None) => {
            crate::tui::run(Scanner::new()?)?;
            Ok(ExitCode::SUCCESS)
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

    #[test]
    fn format_uptime_scales_units() {
        assert_eq!(format_uptime(45), "45s");
        assert_eq!(format_uptime(125), "2m 5s");
        assert_eq!(format_uptime(3665), "1h 1m");
        assert_eq!(format_uptime(90000), "1d 1h");
    }

    #[test]
    fn find_free_port_skips_occupied_port() {
        let listener = TcpListener::bind("0.0.0.0:0").expect("bind ephemeral port");
        let bound_port = listener.local_addr().unwrap().port();
        let occupied = HashSet::new();
        let found = find_free_port(bound_port, &occupied).expect("find a free port");
        assert_ne!(found, bound_port);
        assert!(found > bound_port);
    }

    #[test]
    fn confirm_answer_accepts_only_yes_variants() {
        assert!(confirm_answer("y"));
        assert!(confirm_answer("Y"));
        assert!(confirm_answer(" yes \n"));
        assert!(!confirm_answer("n"));
        assert!(!confirm_answer(""));
        assert!(!confirm_answer("no"));
    }
}
