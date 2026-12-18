use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::Frame;
use ratatui::layout::Constraint;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Cell, Row, Table};

use crate::cli::format_size;
use crate::ports::{Entry, Proto, Scope};
use crate::process::Scanner;

struct App {
    _scanner: Scanner,
    entries: Vec<Entry>,
    should_quit: bool,
}

impl App {
    fn new(mut scanner: Scanner) -> Result<Self> {
        let entries = scanner.scan()?;
        Ok(Self {
            _scanner: scanner,
            entries,
            should_quit: false,
        })
    }
}

fn draw(frame: &mut Frame, app: &mut App) {
    let header = Row::new([
        "Port", "Proto", "PID", "Name", "RAM", "CPU", "Scope", "Kind", "Command",
    ])
    .style(Style::default().add_modifier(Modifier::BOLD));
    let rows = app.entries.iter().map(|e| {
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
    let title = format!(" {total} listening · {exposed} exposed · {orphaned} orphaned ");

    let table = Table::new(rows, widths)
        .header(header)
        .block(Block::default().borders(Borders::ALL).title(title));

    frame.render_widget(table, frame.area());
}

pub fn run(scanner: Scanner) -> Result<()> {
    let mut app = App::new(scanner)?;
    let mut terminal = ratatui::init();
    let res = (|| -> Result<()> {
        while !app.should_quit {
            terminal.draw(|f| draw(f, &mut app))?;
            if event::poll(Duration::from_secs(1))?
                && let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
                && key.code == KeyCode::Char('q')
            {
                app.should_quit = true;
            }
        }
        Ok(())
    })();
    ratatui::restore();
    res
}
