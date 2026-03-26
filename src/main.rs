mod config;
mod disk;
mod installer;
mod ui;

use std::{env, io, path::PathBuf, time::Duration};

use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event as CEvent, KeyCode, KeyEvent},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use installer::{App, Field, InputMode, Screen};
use ratatui::Terminal;
use ratatui::backend::{Backend, CrosstermBackend};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut dry_run = false;
    let mut config_path: Option<PathBuf> = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            "--config" => {
                if let Some(path) = args.next() {
                    config_path = Some(PathBuf::from(path));
                } else {
                    eprintln!("--config requires a path");
                    return Err(Box::new(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "missing config path",
                    )));
                }
            }
            _ => {}
        }
    }
    let config = if let Some(path) = &config_path {
        match config::GentooConfig::load(path) {
            Ok(cfg) => Some(cfg),
            Err(err) => {
                eprintln!("Failed to load config {}: {}", path.display(), err);
                return Err(Box::new(err));
            }
        }
    } else {
        None
    };
    let mut app = App::new(dry_run, config)?;
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let res = run_app(&mut terminal, &mut app);
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    if let Err(err) = res {
        eprintln!("Error: {err}");
    }
    Ok(())
}

fn run_app<B: Backend>(terminal: &mut Terminal<B>, app: &mut App) -> io::Result<()> {
    loop {
        terminal.draw(|f| ui::ui(f, app))?;
        if app.should_quit {
            break;
        }
        if event::poll(Duration::from_millis(100))? {
            if let CEvent::Key(key) = event::read()? {
                handle_input(app, key);
            }
        }
    }
    Ok(())
}

fn handle_input(app: &mut App, key: KeyEvent) {
    match app.input_mode.clone() {
        InputMode::Editing(field) => match key.code {
            KeyCode::Esc => {
                app.input_mode = InputMode::Normal;
            }
            KeyCode::Enter => {
                app.commit_edit(&field);
                app.input_mode = InputMode::Normal;
            }
            KeyCode::Backspace => {
                app.input_buffer.pop();
            }
            KeyCode::Char(c) => {
                app.input_buffer.push(c);
            }
            _ => {}
        },
        InputMode::Normal => match key.code {
            KeyCode::Char('q') => {
                app.should_quit = true;
            }
            KeyCode::Char('h') => {
                app.set_screen(Screen::Help);
            }
            KeyCode::Char('s') => {
                if let Err(err) = app.save_config() {
                    app.log(format!("Failed to save config: {}", err));
                }
            }
            KeyCode::Char('c') => {
                app.commit_install();
            }
            KeyCode::Tab | KeyCode::Right => {
                app.set_screen(match app.screen {
                    Screen::Disk => Screen::System,
                    Screen::System => Screen::Gentoo,
                    Screen::Gentoo => Screen::Packages,
                    Screen::Packages => Screen::Review,
                    Screen::Review => Screen::Help,
                    Screen::Help => Screen::Disk,
                });
            }
            KeyCode::Left => {
                app.set_screen(match app.screen {
                    Screen::Disk => Screen::Help,
                    Screen::System => Screen::Disk,
                    Screen::Gentoo => Screen::System,
                    Screen::Packages => Screen::Gentoo,
                    Screen::Review => Screen::Packages,
                    Screen::Help => Screen::Review,
                });
            }
            KeyCode::Down => {
                app.cycle_field(1);
            }
            KeyCode::Up => {
                app.cycle_field(-1);
            }
            KeyCode::Enter => {
                if let Some(field) = app.current_field() {
                    match field {
                        Field::NetworkInterface
                        | Field::IpAddress
                        | Field::Gateway
                        | Field::Nameserver
                        | Field::SshKeys
                        | Field::RootPassword
                        | Field::UserName
                        | Field::UserPassword
                        | Field::LuksPassword
                        | Field::ZfsPool
                        | Field::ZfsRootDataset
                        | Field::ZfsHomeDataset
                        | Field::AddPackage => app.start_edit(field),
                        _ => app.toggle_field(&field),
                    }
                }
            }
            KeyCode::Char(' ') => {
                if let Some(field) = app.current_field() {
                    match field {
                        Field::RootPassword
                        | Field::UserName
                        | Field::UserPassword
                        | Field::LuksPassword
                        | Field::ZfsPool
                        | Field::ZfsRootDataset
                        | Field::ZfsHomeDataset
                        | Field::AddPackage => app.start_edit(field),
                        _ => app.toggle_field(&field),
                    }
                }
            }
            _ => {}
        },
    }
}
