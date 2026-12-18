use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::Frame;
use ratatui::layout::Constraint;
use ratatui::widgets::{Block, Borders, Row, Table};

use crate::cli::format_size;
use crate::ports::{Entry, Proto};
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
    let header = Row::new(["Port", "Proto", "PID", "Name", "RAM", "CPU", "Command"]);
    let rows = app.entries.iter().map(|e| {
        let proto = match e.proto {
            Proto::Tcp => "tcp",
            Proto::Udp => "udp",
        };
        let cmd = if e.cmd.is_empty() { "-" } else { &e.cmd };
        Row::new([
            e.port.to_string(),
            proto.to_string(),
            e.pid.to_string(),
            e.name.clone(),
            format_size(e.mem_bytes),
            format!("{:.1}%", e.cpu),
            cmd.to_string(),
        ])
    });

    let widths = [
        Constraint::Length(6),
        Constraint::Length(6),
        Constraint::Length(8),
        Constraint::Length(18),
        Constraint::Length(8),
        Constraint::Length(7),
        Constraint::Min(20),
    ];

    let table = Table::new(rows, widths)
        .header(header)
        .block(Block::default().borders(Borders::ALL).title("portwatch"));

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
