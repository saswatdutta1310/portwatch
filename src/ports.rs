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
        })
        .collect();
    let mut merged = merge_duplicates(entries);
    sort_entries(&mut merged);
    Ok(merged)
}
