use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::Frame;
use ratatui::widgets::Paragraph;

use crate::process::Scanner;

struct App {
    _scanner: Scanner,
    should_quit: bool,
}

impl App {
    fn new(scanner: Scanner) -> Self {
        Self {
            _scanner: scanner,
            should_quit: false,
        }
    }
}

fn draw(frame: &mut Frame, _app: &mut App) {
    frame.render_widget(Paragraph::new("portwatch (press q to quit)"), frame.area());
}

pub fn run(scanner: Scanner) -> Result<()> {
    let mut app = App::new(scanner);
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
