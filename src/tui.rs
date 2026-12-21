use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState, Wrap};

use crate::cli::{format_size, format_uptime};
use crate::ports::{Entry, Proto, Scope};
use crate::process::{KillOutcome, Scanner};

struct ConfirmKill {
    pid: u32,
    name: String,
    port: u16,
    force: bool,
}

struct App {
    scanner: Scanner,
    entries: Vec<Entry>,
    state: TableState,
    last_refresh: Instant,
    filter: String,
    filtering: bool,
    orphan_only: bool,
    exposed_only: bool,
    confirm: Option<ConfirmKill>,
    status: Option<(String, bool, Instant)>,
    should_quit: bool,
}

impl App {
    fn new(mut scanner: Scanner) -> Result<Self> {
        let entries = scanner.scan()?;
        let mut state = TableState::default();
        if !entries.is_empty() {
            state.select(Some(0));
        }
        Ok(Self {
            scanner,
            entries,
            state,
            last_refresh: Instant::now(),
            filter: String::new(),
            filtering: false,
            orphan_only: false,
            exposed_only: false,
            confirm: None,
            status: None,
            should_quit: false,
        })
    }

    fn visible_entries(&self) -> Vec<&Entry> {
        let base: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| !self.orphan_only || e.orphan)
            .filter(|e| !self.exposed_only || e.scope == Scope::Exposed)
            .collect();
        if self.filter.is_empty() {
            return base;
        }
        let needle = self.filter.to_lowercase();
        base.into_iter()
            .filter(|e| {
                e.port.to_string().contains(&needle)
                    || e.name.to_lowercase().contains(&needle)
                    || e.cmd.to_lowercase().contains(&needle)
            })
            .collect()
    }

    fn clamp_selection(&mut self) {
        let len = self.visible_entries().len();
        if len == 0 {
            self.state.select(None);
        } else if let Some(i) = self.state.selected() {
            self.state.select(Some(i.min(len - 1)));
        } else {
            self.state.select(Some(0));
        }
    }

    fn refresh(&mut self) -> Result<()> {
        let prev_idx = self.state.selected();
        let prev_key = prev_idx
            .and_then(|i| self.visible_entries().get(i).copied())
            .map(|e| (e.pid, e.port, e.proto));

        self.entries = self.scanner.scan()?;
        self.last_refresh = Instant::now();
        let visible = self.visible_entries();
        if visible.is_empty() {
            self.state.select(None);
        } else if let Some(key) = prev_key
            && let Some(pos) = visible.iter().position(|e| (e.pid, e.port, e.proto) == key)
        {
            self.state.select(Some(pos));
        } else if let Some(i) = prev_idx {
            self.state.select(Some(i.min(visible.len() - 1)));
        } else {
            self.state.select(Some(0));
        }
        Ok(())
    }

    fn move_down(&mut self) {
        let len = self.visible_entries().len();
        if len == 0 {
            return;
        }
        let next = match self.state.selected() {
            Some(i) => (i + 1).min(len - 1),
            None => 0,
        };
        self.state.select(Some(next));
    }

    fn move_up(&mut self) {
        let len = self.visible_entries().len();
        if len == 0 {
            return;
        }
        let prev = match self.state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.state.select(Some(prev));
    }
}

fn draw(frame: &mut Frame, app: &mut App) {
    let header = Row::new([
        "Port", "Proto", "PID", "Name", "RAM", "CPU", "Scope", "Kind", "Command",
    ])
    .style(Style::default().add_modifier(Modifier::BOLD));
    let visible = app.visible_entries();
    let rows = visible.iter().map(|e| {
        let proto = match e.proto {
            Proto::Tcp => "tcp",
            Proto::Udp => "udp",
        };
        let scope_cell = match e.scope {
            Scope::Local => Cell::from("local"),
            Scope::Exposed => Cell::from("exposed").style(Style::default().fg(Color::Yellow)),
        };
        let kind_base = e.kind.unwrap_or("-");
        let kind = if e.orphan {
            format!("{kind_base} (orphan)")
        } else {
            kind_base.to_string()
        };
        let cmd = if e.cmd.is_empty() { "-" } else { &e.cmd };
        let row = Row::new([
            Cell::from(e.port.to_string()),
            Cell::from(proto),
            Cell::from(e.pid.to_string()),
            Cell::from(e.name.clone()),
            Cell::from(format_size(e.mem_bytes)),
            Cell::from(format!("{:.1}%", e.cpu)),
            scope_cell,
            Cell::from(kind),
            Cell::from(cmd.to_string()),
        ]);
        if e.orphan {
            row.style(Style::default().fg(Color::Red))
        } else {
            row
        }
    });

    let widths = [
        Constraint::Length(6),
        Constraint::Length(6),
        Constraint::Length(8),
        Constraint::Length(18),
        Constraint::Length(8),
        Constraint::Length(7),
        Constraint::Length(8),
        Constraint::Length(18),
        Constraint::Min(20),
    ];

    let total = app.entries.len();
    let exposed = app
        .entries
        .iter()
        .filter(|e| e.scope == Scope::Exposed)
        .count();
    let orphaned = app.entries.iter().filter(|e| e.orphan).count();
    let mut title = format!(" {total} listening · {exposed} exposed · {orphaned} orphaned");
    if app.orphan_only {
        title.push_str(" · orphans only");
    }
    if app.exposed_only {
        title.push_str(" · exposed only");
    }
    if app.filtering || !app.filter.is_empty() {
        title.push_str(&format!(" · filter: {}", app.filter));
    }
    title.push(' ');

    let chunks = Layout::vertical([
        Constraint::Min(5),
        Constraint::Length(6),
        Constraint::Length(1),
    ])
    .split(frame.area());

    let details_text = if let Some(e) = app.state.selected().and_then(|i| visible.get(i).copied()) {
        let cmd = if e.cmd.is_empty() {
            "hidden (permission)"
        } else {
            &e.cmd
        };
        let cwd = e.cwd.as_deref().unwrap_or("hidden (permission)");
        let ppid = e
            .ppid
            .map(|p| p.to_string())
            .unwrap_or_else(|| "hidden (permission)".to_string());
        format!(
            "Addr: {}   Uptime: {}   PPID: {}\nCWD:  {}\nCmd:  {}",
            e.addr,
            format_uptime(e.uptime_secs),
            ppid,
            cwd,
            cmd
        )
    } else {
        "No process selected".to_string()
    };

    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .block(Block::default().borders(Borders::ALL).title(title));

    frame.render_stateful_widget(table, chunks[0], &mut app.state);

    let details = Paragraph::new(details_text)
        .wrap(Wrap { trim: false })
        .block(Block::default().borders(Borders::ALL).title(" Details "));
    frame.render_widget(details, chunks[1]);

    let footer = if let Some((msg, is_err, at)) = &app.status
        && at.elapsed() < Duration::from_secs(3)
    {
        let style = if *is_err {
            Style::default().fg(Color::Red)
        } else {
            Style::default().fg(Color::Green)
        };
        Paragraph::new(format!(" {msg}")).style(style)
    } else {
        Paragraph::new(
            " j/k/↑/↓: select  /: filter  o: orphans  e: exposed  r: refresh  x: terminate  X: force kill  q: quit",
        )
        .style(Style::default().fg(Color::DarkGray))
    };
    frame.render_widget(footer, chunks[2]);

    if let Some(c) = &app.confirm {
        let action = if c.force { "Force kill" } else { "Terminate" };
        let msg = format!("{action} {} (pid {}) on :{}? y/n", c.name, c.pid, c.port);
        let area = centered_rect(60, 5, frame.area());
        frame.render_widget(Clear, area);
        let popup = Paragraph::new(msg)
            .wrap(Wrap { trim: false })
            .block(Block::default().borders(Borders::ALL).title(" Confirm "));
        frame.render_widget(popup, area);
    }
}

fn centered_rect(width_pct: u16, height: u16, area: Rect) -> Rect {
    let vert = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(height),
        Constraint::Fill(1),
    ])
    .split(area);
    Layout::horizontal([
        Constraint::Percentage((100 - width_pct) / 2),
        Constraint::Percentage(width_pct),
        Constraint::Percentage((100 - width_pct) / 2),
    ])
    .split(vert[1])[1]
}

pub fn run(scanner: Scanner) -> Result<()> {
    let mut app = App::new(scanner)?;
    let mut terminal = ratatui::init();
    let res = (|| -> Result<()> {
        while !app.should_quit {
            terminal.draw(|f| draw(f, &mut app))?;
            let timeout = Duration::from_secs(1).saturating_sub(app.last_refresh.elapsed());
            if event::poll(timeout)?
                && let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                if let Some(c) = app.confirm.take() {
                    if key.code == KeyCode::Char('y') {
                        let status = match app.scanner.kill_pid(c.pid, c.force) {
                            Ok(KillOutcome::Terminated | KillOutcome::ForceKilled) => (
                                format!("killed {} (pid {}) on :{}", c.name, c.pid, c.port),
                                false,
                            ),
                            Ok(KillOutcome::FallbackForceKilled) => (
                                format!(
                                    "graceful terminate unsupported; force-killed {} (pid {}) on :{}",
                                    c.name, c.pid, c.port
                                ),
                                false,
                            ),
                            Ok(KillOutcome::StillRunning) => (
                                format!(
                                    "{} (pid {}) still running after 1.5s; retry with X",
                                    c.name, c.pid
                                ),
                                true,
                            ),
                            Err(err) => (format!("{err:#}"), true),
                        };
                        app.status = Some((status.0, status.1, Instant::now()));
                        let _ = app.refresh();
                    }
                } else if app.filtering {
                    match key.code {
                        KeyCode::Enter => app.filtering = false,
                        KeyCode::Esc => {
                            app.filter.clear();
                            app.filtering = false;
                            app.clamp_selection();
                        }
                        KeyCode::Backspace => {
                            app.filter.pop();
                            app.clamp_selection();
                        }
                        KeyCode::Char(c) => {
                            app.filter.push(c);
                            app.clamp_selection();
                        }
                        _ => {}
                    }
                } else {
                    match key.code {
                        KeyCode::Char('q') => app.should_quit = true,
                        KeyCode::Down | KeyCode::Char('j') => app.move_down(),
                        KeyCode::Up | KeyCode::Char('k') => app.move_up(),
                        KeyCode::Char('r') => app.refresh()?,
                        KeyCode::Char('/') => app.filtering = true,
                        KeyCode::Char('o') => {
                            app.orphan_only = !app.orphan_only;
                            app.clamp_selection();
                        }
                        KeyCode::Char('e') => {
                            app.exposed_only = !app.exposed_only;
                            app.clamp_selection();
                        }
                        KeyCode::Char('x') | KeyCode::Char('X') => {
                            let force = key.code == KeyCode::Char('X');
                            if let Some(e) = app
                                .state
                                .selected()
                                .and_then(|i| app.visible_entries().get(i).copied())
                            {
                                app.confirm = Some(ConfirmKill {
                                    pid: e.pid,
                                    name: e.name.clone(),
                                    port: e.port,
                                    force,
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
            if app.last_refresh.elapsed() >= Duration::from_secs(1) {
                app.refresh()?;
            }
        }
        Ok(())
    })();
    ratatui::restore();
    res
}
