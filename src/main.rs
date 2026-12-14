mod app;
mod config;
mod ui;
#[cfg(feature = "voice")]
mod voice;

use std::{
    io::{self, Write},
    time::{Duration, Instant},
};

use app::{friendly_io_error, App, InputMode};
use color_eyre::Result;
use config::Config;
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, MouseButton,
        MouseEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};

/// Restaura la terminal incluso al salir por error o por un panic que desenrolle.
struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> Result<Self> {
        enable_raw_mode()?;
        if let Err(error) = execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture) {
            let _ = disable_raw_mode();
            return Err(error.into());
        }
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen);
    }
}

fn main() -> Result<()> {
    color_eyre::install()?;

    let mut config = Config::load()?;
    let mut app = App::new(std::env::current_dir()?, config.logo_path.clone())?;
    let _guard = TerminalGuard::enter()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut image_preview = ui::ImagePreview::new(app.logo_path());
    terminal.clear()?;
    let result = run_app(&mut terminal, &mut app, &mut config, &mut image_preview);

    // Cierra el backend antes de que TerminalGuard restaure el modo normal.
    drop(terminal);
    result
}

fn run_app(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    config: &mut Config,
    image_preview: &mut ui::ImagePreview,
) -> Result<()> {
    let mut previous_click: Option<(Instant, u16, u16)> = None;
    loop {
        terminal.draw(|frame| ui::draw(frame, app, image_preview))?;

        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                    _ if app.delete_confirmation() => match key.code {
                        KeyCode::Char('s') | KeyCode::Char('S') => app.answer_delete(true),
                        KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                            app.answer_delete(false)
                        }
                        _ => {}
                    },
                    _ if app.input_mode().is_some() => match key.code {
                        KeyCode::Enter => app.submit_input(),
                        KeyCode::Esc => app.cancel_input(),
                        KeyCode::Backspace => app.backspace_input(),
                        KeyCode::Char(ch) => app.edit_input(ch),
                        _ => {}
                    },
                    KeyCode::Char('q') => return Ok(()),
                    KeyCode::Char('n') => app.begin_input(InputMode::CreateDirectory),
                    KeyCode::Char('r') => app.begin_input(InputMode::Rename),
                    KeyCode::Char('m') => app.begin_input(InputMode::Rename),
                    KeyCode::Char('d') => app.request_delete(),
                    KeyCode::Char('y') => app.copy_selected_to_clipboard(true),
                    KeyCode::Char('x') => app.copy_selected_to_clipboard(false),
                    KeyCode::Char('p') => app.paste_clipboard(),
                    KeyCode::Up => app.move_selection(false),
                    KeyCode::Down => app.move_selection(true),
                    KeyCode::Enter => {
                        if let Err(error) = app.enter_selected() {
                            app.show_status(friendly_io_error(&error, "abrir el directorio"));
                        }
                    }
                    KeyCode::Backspace => {
                        if let Err(error) = app.go_parent() {
                            app.show_status(friendly_io_error(&error, "abrir el directorio"));
                        }
                    }
                    KeyCode::Char('h') => {
                        if let Err(error) = app.toggle_hidden() {
                            app.show_status(friendly_io_error(&error, "actualizar la lista"));
                        }
                    }
                    KeyCode::Char('c') => {
                        config.logo_path = prompt_logo_path(terminal)?;
                        match config.save() {
                            Ok(()) => {
                                app.set_logo_path(config.logo_path.clone());
                                image_preview.load(app.logo_path());
                                terminal.clear()?;
                            }
                            Err(error) => app
                                .show_status(friendly_io_error(&error, "guardar la configuración")),
                        }
                    }
                    #[cfg(feature = "voice")]
                    KeyCode::Char('v') => match escuchar_con_terminal_normal(terminal)? {
                        Ok(Some(comando)) => {
                            if app.procesar_comando_voz(&comando) {
                                return Ok(());
                            }
                        }
                        Ok(None) => {}
                        Err(error) => app.show_status(friendly_io_error(
                            &error,
                            "iniciar el reconocimiento de voz",
                        )),
                    },
                    #[cfg(not(feature = "voice"))]
                    KeyCode::Char('v') => {}
                    _ => {}
                },
                Event::Mouse(mouse)
                    if app.input_mode().is_none()
                        && mouse.kind == MouseEventKind::Down(MouseButton::Left) =>
                {
                    let now = Instant::now();
                    let is_double_click = previous_click.is_some_and(|(previous_time, x, y)| {
                        x == mouse.column
                            && y == mouse.row
                            && now.duration_since(previous_time) < Duration::from_millis(400)
                    });
                    previous_click = if is_double_click {
                        None
                    } else {
                        Some((now, mouse.column, mouse.row))
                    };

                    let size = terminal.size()?;
                    let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
                    if let Some(index) = ui::file_list_index(area, mouse.column, mouse.row) {
                        // El clic sencillo actualiza el resaltado; el doble clic abre
                        // exactamente el mismo índice que acaba de quedar seleccionado.
                        app.select_entry(index);
                        if is_double_click {
                            if let Err(error) = app.open_entry(index) {
                                app.show_status(friendly_io_error(&error, "abrir el directorio"));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(feature = "voice")]
fn escuchar_con_terminal_normal(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
) -> Result<io::Result<Option<String>>> {
    disable_raw_mode()?;
    if let Err(error) = execute!(io::stdout(), LeaveAlternateScreen) {
        let _ = enable_raw_mode();
        return Err(error.into());
    }

    let comando = voice::escuchar_comando();
    let restore_result = (|| -> Result<()> {
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen)?;
        terminal.clear()?;
        Ok(())
    })();
    restore_result?;
    Ok(comando)
}

fn prompt_logo_path(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
) -> Result<Option<String>> {
    disable_raw_mode()?;
    if let Err(error) = execute!(io::stdout(), LeaveAlternateScreen) {
        let _ = enable_raw_mode();
        return Err(error.into());
    }

    let prompt_result = (|| -> Result<Option<String>> {
        print!("PNG logo path (leave empty to clear): ");
        io::stdout().flush()?;
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let path = input.trim();
        Ok((!path.is_empty()).then(|| path.to_string()))
    })();

    let restore_result = (|| -> Result<()> {
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen)?;
        terminal.clear()?;
        Ok(())
    })();

    restore_result?;
    prompt_result
}
