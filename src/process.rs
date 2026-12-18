use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, Signal, System, UpdateKind};

use crate::ports::{self, Entry};

const KINDS: &[(&str, &str, bool)] = &[
    ("vite", "Vite", true),
    ("next dev", "Next.js", true),
    ("next start", "Next.js", true),
    ("next-server", "Next.js", true),
    ("webpack", "Webpack", true),
    ("nuxt", "Nuxt", true),
    ("astro", "Astro", true),
    ("react-scripts", "Create React App", true),
    ("manage.py", "Django", true),
    ("flask", "Flask", true),
    ("uvicorn", "Uvicorn", true),
    ("gunicorn", "Gunicorn", true),
    ("streamlit", "Streamlit", true),
    ("jupyter", "Jupyter", true),
    ("http.server", "Python http", true),
    ("rails", "Rails", true),
    ("puma", "Puma", true),
    ("artisan", "Laravel", true),
    ("spring-boot", "Spring Boot", true),
    ("postgres", "Postgres", false),
    ("mysqld", "MySQL", false),
    ("mongod", "MongoDB", false),
    ("redis-server", "Redis", false),
    ("docker", "Docker", false),
    ("node", "Node.js", true),
    ("python", "Python", true),
    ("ruby", "Ruby", true),
    ("php", "PHP", true),
    ("java", "Java", true),
    ("go", "Go", true),
];

pub fn kind_of(name: &str, cmd: &str) -> Option<(&'static str, bool)> {
    let haystack = format!("{name} {cmd}").to_lowercase();
    KINDS
        .iter()
        .find(|(pattern, _, _)| haystack.contains(pattern))
        .map(|(_, label, is_dev)| (*label, *is_dev))
}

pub fn is_orphan(is_dev: bool, ppid: Option<u32>, parent_alive: bool) -> bool {
    is_dev && (ppid == Some(1) || !parent_alive)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KillOutcome {
    Terminated,
    ForceKilled,
    FallbackForceKilled,
    StillRunning,
}

pub fn is_protected(pid: u32, own_pid: u32) -> bool {
    pid == 0 || pid == 1 || pid == own_pid || (cfg!(windows) && pid == 4)
}

pub struct Scanner {
    sys: System,
}

impl Scanner {
    pub fn new() -> Result<Self> {
        let sys = System::new().map_err(|e| anyhow!("failed to initialize system info: {e}"))?;
        Ok(Self { sys })
    }

    pub fn scan(&mut self) -> Result<Vec<Entry>> {
        let mut entries = ports::scan()?;
        let mut pids: Vec<Pid> = entries.iter().map(|e| Pid::from_u32(e.pid)).collect();
        pids.sort_unstable();
        pids.dedup();

        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&pids),
            true,
            ProcessRefreshKind::nothing()
                .with_memory()
                .with_cpu()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_cwd(UpdateKind::Always),
        );

        for entry in &mut entries {
            if let Some(proc) = self.sys.process(Pid::from_u32(entry.pid)) {
                entry.mem_bytes = proc.memory();
                entry.cmd = proc
                    .cmd()
                    .iter()
                    .map(|s| s.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" ");
                entry.cwd = proc.cwd().map(|p| p.to_string_lossy().into_owned());
                entry.ppid = proc.parent().map(|p| p.as_u32());
                entry.uptime_secs = proc.run_time();
                entry.cpu = proc.cpu_usage();
            }
        }

        let mut ppids: Vec<Pid> = entries
            .iter()
            .filter_map(|e| e.ppid.map(Pid::from_u32))
            .filter(|p| pids.binary_search(p).is_err())
            .collect();
        ppids.sort_unstable();
        ppids.dedup();
        if !ppids.is_empty() {
            self.sys.refresh_processes_specifics(
                ProcessesToUpdate::Some(&ppids),
                true,
                ProcessRefreshKind::nothing(),
            );
        }

        for entry in &mut entries {
            let (kind, is_dev) = match kind_of(&entry.name, &entry.cmd) {
                Some((label, dev)) => (Some(label), dev),
                None => (None, false),
            };
            entry.kind = kind;
            let parent_alive = entry
                .ppid
                .is_some_and(|p| self.sys.process(Pid::from_u32(p)).is_some());
            entry.orphan = is_orphan(is_dev, entry.ppid, parent_alive);
        }

        Ok(entries)
    }

    pub fn scan_once(&mut self) -> Result<Vec<Entry>> {
        let _ = self.scan()?;
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        self.scan()
    }

    pub fn kill_pid(&mut self, pid: u32, force: bool) -> Result<KillOutcome> {
        let own_pid = std::process::id();
        if is_protected(pid, own_pid) {
            bail!("refusing to kill protected pid {pid}");
        }

        let sys_pid = Pid::from_u32(pid);
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[sys_pid]),
            true,
            ProcessRefreshKind::nothing(),
        );
        let proc = self
            .sys
            .process(sys_pid)
            .ok_or_else(|| anyhow!("process {pid} is no longer running"))?;

        if force {
            if proc.kill() {
                return Ok(KillOutcome::ForceKilled);
            }
            bail!("could not signal pid {pid}; it may belong to another user or be protected");
        }

        match proc.kill_with(Signal::Term) {
            Some(true) => {
                let deadline = Instant::now() + Duration::from_millis(1500);
                while Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(100));
                    self.sys.refresh_processes_specifics(
                        ProcessesToUpdate::Some(&[sys_pid]),
                        true,
                        ProcessRefreshKind::nothing(),
                    );
                    if self.sys.process(sys_pid).is_none() {
                        return Ok(KillOutcome::Terminated);
                    }
                }
                Ok(KillOutcome::StillRunning)
            }
            Some(false) => {
                bail!("could not signal pid {pid}; it may belong to another user or be protected");
            }
            None => {
                if proc.kill() {
                    Ok(KillOutcome::FallbackForceKilled)
                } else {
                    bail!(
                        "could not signal pid {pid}; it may belong to another user or be protected"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_of_specific_beats_generic() {
        assert_eq!(
            kind_of("node", "node /app/node_modules/.bin/vite --port 5173"),
            Some(("Vite", true))
        );
        assert_eq!(
            kind_of("node", "node /app/node_modules/.bin/next dev"),
            Some(("Next.js", true))
        );
        assert_eq!(
            kind_of("python3", "python3 manage.py runserver 8000"),
            Some(("Django", true))
        );
        assert_eq!(
            kind_of("python3", "python3 -m http.server 8080"),
            Some(("Python http", true))
        );
        assert_eq!(kind_of("node", "node server.js"), Some(("Node.js", true)));
    }

    #[test]
    fn kind_of_unknown_returns_none() {
        assert_eq!(kind_of("sshd", "/usr/sbin/sshd -D"), None);
        assert_eq!(kind_of("custom-bin", ""), None);
    }

    #[test]
    fn kind_of_databases_and_docker_are_not_dev() {
        assert_eq!(
            kind_of("postgres", "postgres -D /var/lib/pg"),
            Some(("Postgres", false))
        );
        assert_eq!(
            kind_of("mysqld", "/usr/sbin/mysqld"),
            Some(("MySQL", false))
        );
        assert_eq!(
            kind_of("mongod", "mongod --config /etc/mongod.conf"),
            Some(("MongoDB", false))
        );
        assert_eq!(
            kind_of("redis-server", "redis-server 127.0.0.1:6379"),
            Some(("Redis", false))
        );
        assert_eq!(
            kind_of("docker-proxy", "docker-proxy -proto tcp"),
            Some(("Docker", false))
        );
    }

    #[test]
    fn is_orphan_requires_dev_and_init_or_dead_parent() {
        assert!(is_orphan(true, Some(1), true));
        assert!(is_orphan(true, Some(1234), false));
        assert!(is_orphan(true, None, false));
        assert!(!is_orphan(true, Some(1234), true));
        assert!(!is_orphan(false, Some(1), true));
        assert!(!is_orphan(false, Some(1234), false));
    }

    #[test]
    fn is_protected_blocks_system_and_own_pids() {
        assert!(is_protected(0, 4242));
        assert!(is_protected(1, 4242));
        assert!(is_protected(4242, 4242));
        assert_eq!(is_protected(4, 4242), cfg!(windows));
        assert!(!is_protected(1234, 4242));
    }
}
