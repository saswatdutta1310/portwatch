# portwatch

[![CI](https://github.com/saswatdutta1310/portwatch/actions/workflows/ci.yml/badge.svg)](https://github.com/saswatdutta1310/portwatch/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

Find and kill zombie dev servers hogging your ports — localhost port radar with a TUI.

You know the moment: `EADDRINUSE: port 3000 already in use`, and the culprit is a Vite
or Django server from Tuesday whose terminal you closed. `lsof` can find it, but it
answers like a syscall report. portwatch shows every listening process in a live table,
flags the zombies, warns you when a server is reachable from your network, and lets you
kill any of them with one key. Single static binary and no runtime dependencies.

## What it shows that lsof doesn't

- **Orphans** — dev runtimes (vite, next, django, flask, rails, spring, ...) whose
  parent shell is gone. These are the ghost servers eating your RAM and ports.
- **Exposed** — anything listening on a non-loopback address (`0.0.0.0`), i.e. reachable
  from your LAN or that coffee-shop WiFi. Highlighted in yellow everywhere.

| You want to... | lsof / netstat | portwatch |
|---|---|---|
| See every listening port + owning process | `lsof -i -P -n` — bare numbers, no context | Live table with memory, CPU, uptime, CWD, command |
| Find leftover dev servers | Manual PPID archaeology | `orphan` flag + `portwatch clean` |
| Notice a server is exposed to your LAN | Grep for `0.0.0.0` yourself | `exposed` scope + `portwatch list --exposed` |
| Kill what's on a port | `kill $(lsof -t -i:3000)` | `x` in the TUI, or `portwatch kill 3000` |
| Clean up all zombies at once | — | `portwatch clean --apply` |

<!-- Demo: record with vhs and commit demo.gif -->

## Install

```bash
cargo install --git https://github.com/saswatdutta1310/portwatch
```

Or from a local clone:

```bash
cargo install --path .
```

## Quickstart

```bash
portwatch              # open the TUI
portwatch clean        # list zombie dev servers (safe, kills nothing)
portwatch clean --apply   # list them, confirm, terminate them all
portwatch list --exposed  # only servers reachable from other machines
```

## Commands

| Command | Description |
|---------|-------------|
| `portwatch` | Launch interactive TUI |
| `portwatch list` | Print aligned table of listening ports |
| `portwatch list --json` | Print listening ports as JSON |
| `portwatch list --exposed` | Only ports bound on non-loopback (LAN-reachable) addresses |
| `portwatch <port>` | Show process details for a port |
| `portwatch free [start]` | Find next open TCP port (default `3000`) |
| `portwatch kill <port>` | Gracefully terminate process(es) on a port |
| `portwatch kill <port> --force` | Force kill process(es) on a port |
| `portwatch clean` | List orphaned dev processes (kills nothing) |
| `portwatch clean --apply` | List orphans, ask for confirmation, terminate them |
| `portwatch clean --apply --force` | Same, but force kill |

## TUI Keys

| Key | Action |
|-----|--------|
| `j` / `Down` | Move selection down |
| `k` / `Up` | Move selection up |
| `/` | Enter filter mode (matches port, name, command) |
| `Enter` | Keep filter and exit filter mode |
| `Esc` | Clear filter and exit filter mode |
| `o` | Toggle orphan-only view |
| `e` | Toggle exposed-only view |
| `r` | Refresh immediately |
| `x` | Terminate selected process (with confirmation) |
| `X` | Force kill selected process (with confirmation) |
| `q` | Quit |

## Exit Codes

| Code | Meaning |
|------|---------|
| `0` | Success |
| `1` | Port is free (on lookup/kill) or no free port found |
| `2` | Error or kill failed |

## Limits

- **Windows terminate**: Graceful `SIGTERM` is not supported on Windows; `portwatch` falls back to a force kill.
- **Orphan detection**: Best-effort heuristic based on `ppid == 1` or a missing parent process for detected dev runtimes/frameworks. `clean` lists before it kills and always asks for confirmation — review the table before answering `y`.
- **Permissions**: Command line and working directory may be hidden for other users' processes without elevated rights (`sudo` / Administrator).

## Development

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs fmt, clippy and tests on Linux, macOS and Windows.

## License

MIT
