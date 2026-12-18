# portwatch

Localhost port and process radar with a TUI.

![portwatch demo](demo.gif) <!-- recorded with vhs -->

## Install

```bash
cargo install --path .
```

## Commands

| Command | Description |
|---------|-------------|
| `portwatch` | Launch interactive TUI |
| `portwatch list` | Print aligned table of listening ports |
| `portwatch list --json` | Print listening ports as JSON |
| `portwatch <port>` | Show process details for a port |
| `portwatch free [start]` | Find next open TCP port (default `3000`) |
| `portwatch kill <port>` | Gracefully terminate process(es) on a port |
| `portwatch kill <port> --force` | Force kill process(es) on a port |

## TUI Keys

| Key | Action |
|-----|--------|
| `j` / `Down` | Move selection down |
| `k` / `Up` | Move selection up |
| `/` | Enter filter mode (matches port, name, command) |
| `Enter` | Keep filter and exit filter mode |
| `Esc` | Clear filter and exit filter mode |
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
- **Orphan detection**: Best-effort heuristic based on `ppid == 1` or a missing parent process for detected dev runtimes/frameworks.
- **Permissions**: Command line and working directory may be hidden for other users' processes without elevated rights (`sudo` / Administrator).


