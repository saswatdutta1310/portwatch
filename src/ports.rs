use std::collections::HashMap;
use std::net::IpAddr;

use anyhow::{Result, anyhow};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Proto {
    Tcp,
    Udp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Local,
    Exposed,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub port: u16,
    pub proto: Proto,
    pub addr: String,
    pub scope: Scope,
    pub pid: u32,
    pub name: String,
    pub mem_bytes: u64,
    pub cmd: String,
    pub cwd: Option<String>,
    pub ppid: Option<u32>,
    pub uptime_secs: u64,
    pub cpu: f32,
    pub kind: Option<&'static str>,
    pub orphan: bool,
}

pub fn scope_of(ip: IpAddr) -> Scope {
    if ip.is_loopback() {
        Scope::Local
    } else {
        Scope::Exposed
    }
}

pub fn merge_duplicates(entries: Vec<Entry>) -> Vec<Entry> {
    let mut by_key: HashMap<(Proto, u16, u32), Entry> = HashMap::new();
    for entry in entries {
        let key = (entry.proto, entry.port, entry.pid);
        match by_key.get_mut(&key) {
            Some(existing) => {
                if entry.scope == Scope::Exposed && existing.scope != Scope::Exposed {
                    existing.scope = Scope::Exposed;
                    existing.addr = entry.addr;
                }
            }
            None => {
                by_key.insert(key, entry);
            }
        }
    }
    by_key.into_values().collect()
}

pub fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by_key(|e| (e.port, e.proto));
}

pub fn scan() -> Result<Vec<Entry>> {
    let raw = listeners::get_all().map_err(|e| anyhow!("failed to list sockets: {e}"))?;
    let entries = raw
        .into_iter()
        .filter(|l| {
            matches!(
                (l.protocol, l.state),
                (listeners::Protocol::TCP, listeners::SocketState::Listen)
                    | (listeners::Protocol::UDP, _)
            )
        })
        .map(|l| Entry {
            port: l.socket.port(),
            proto: match l.protocol {
                listeners::Protocol::TCP => Proto::Tcp,
                listeners::Protocol::UDP => Proto::Udp,
            },
            addr: l.socket.ip().to_string(),
            scope: scope_of(l.socket.ip()),
            pid: l.process.pid,
            name: l.process.name,
            mem_bytes: 0,
            cmd: String::new(),
            cwd: None,
            ppid: None,
            uptime_secs: 0,
            cpu: 0.0,
            kind: None,
            orphan: false,
        })
        .collect();
    let mut merged = merge_duplicates(entries);
    sort_entries(&mut merged);
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use super::*;

    fn entry(port: u16, proto: Proto, scope: Scope, pid: u32) -> Entry {
        Entry {
            port,
            proto,
            addr: match scope {
                Scope::Local => "127.0.0.1".to_string(),
                Scope::Exposed => "0.0.0.0".to_string(),
            },
            scope,
            pid,
            name: "test".to_string(),
            mem_bytes: 0,
            cmd: String::new(),
            cwd: None,
            ppid: None,
            uptime_secs: 0,
            cpu: 0.0,
            kind: None,
            orphan: false,
        }
    }

    #[test]
    fn scope_of_classifies_loopback_and_non_loopback() {
        assert_eq!(scope_of(IpAddr::V4(Ipv4Addr::LOCALHOST)), Scope::Local);
        assert_eq!(scope_of(IpAddr::V6(Ipv6Addr::LOCALHOST)), Scope::Local);
        assert_eq!(scope_of(IpAddr::V4(Ipv4Addr::UNSPECIFIED)), Scope::Exposed);
        assert_eq!(scope_of(IpAddr::V6(Ipv6Addr::UNSPECIFIED)), Scope::Exposed);
        assert_eq!(
            scope_of(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10))),
            Scope::Exposed
        );
    }

    #[test]
    fn merge_duplicates_upgrades_to_exposed_and_keeps_distinct_keys() {
        let entries = vec![
            entry(3000, Proto::Tcp, Scope::Local, 100),
            entry(3000, Proto::Tcp, Scope::Exposed, 100),
            entry(3000, Proto::Udp, Scope::Local, 100),
            entry(3000, Proto::Tcp, Scope::Local, 200),
        ];
        let mut merged = merge_duplicates(entries);
        sort_entries(&mut merged);

        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].proto, Proto::Tcp);
        assert_eq!(merged[1].proto, Proto::Tcp);
        assert_eq!(merged[2].proto, Proto::Udp);

        let tcp_100 = merged
            .iter()
            .find(|e| e.proto == Proto::Tcp && e.pid == 100)
            .unwrap();
        assert_eq!(tcp_100.scope, Scope::Exposed);
        assert_eq!(tcp_100.addr, "0.0.0.0");

        let tcp_200 = merged
            .iter()
            .find(|e| e.proto == Proto::Tcp && e.pid == 200)
            .unwrap();
        assert_eq!(tcp_200.scope, Scope::Local);
    }

    #[test]
    fn merge_duplicates_keeps_exposed_if_seen_first() {
        let entries = vec![
            entry(8000, Proto::Tcp, Scope::Exposed, 42),
            entry(8000, Proto::Tcp, Scope::Local, 42),
        ];
        let merged = merge_duplicates(entries);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].scope, Scope::Exposed);
        assert_eq!(merged[0].addr, "0.0.0.0");
    }

    #[test]
    fn sort_entries_orders_by_port_then_proto() {
        let mut entries = vec![
            entry(8080, Proto::Tcp, Scope::Local, 1),
            entry(3000, Proto::Udp, Scope::Local, 2),
            entry(3000, Proto::Tcp, Scope::Local, 3),
        ];
        sort_entries(&mut entries);

        assert_eq!(entries[0].port, 3000);
        assert_eq!(entries[0].proto, Proto::Tcp);
        assert_eq!(entries[1].port, 3000);
        assert_eq!(entries[1].proto, Proto::Udp);
        assert_eq!(entries[2].port, 8080);
        assert_eq!(entries[2].proto, Proto::Tcp);
    }

    #[test]
    fn scan_finds_bound_tcp_listener() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let pid = std::process::id();

        let entries = scan().unwrap();
        drop(listener);

        assert!(
            entries.iter().any(|e| {
                e.port == port && e.pid == pid && e.proto == Proto::Tcp && e.scope == Scope::Local
            }),
            "expected entry for bound port {port} and pid {pid}"
        );
    }
}
