//! Application entry point, terminal lifecycle, and input event dispatch.

pub mod app;
mod config;
mod ui;
#[cfg(feature = "voice")]
mod voice;

use std::{
    io::{self, Write},
    panic,
    path::Path,
    time::{Duration, Instant},
};

use app::{friendly_io_error, App, InputMode, MenuAction};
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

/// Restores the terminal when the application exits or unwinds after a panic.
struct TerminalGuard;

impl TerminalGuard {
    /// Enters raw mode and the alternate screen, enabling mouse capture.
    ///
    /// Returns an error if terminal setup fails. Raw mode is disabled if
    /// configuring the alternate screen fails.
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
    /// Restores normal terminal mode and disables mouse capture.
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen);
    }
}

/// Initializes terminal handling and runs the file manager.
///
/// Returns an error if setup or the application event loop fails.
fn main() -> Result<()> {
    color_eyre::install()?;
    let previous_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen);
        previous_hook(info);
    }));

    let mut config = Config::load()?;
    let mut app = App::new(std::env::current_dir()?, config.logo_path.clone())?;
    let _guard = TerminalGuard::enter()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut image_preview = ui::ImagePreview::new(app.logo_path());
    terminal.clear()?;
    let result = run_app(&mut terminal, &mut app, &mut config, &mut image_preview);

    // Close the backend before TerminalGuard restores normal terminal mode.
    drop(terminal);
    result
}

/// Draws the interface and dispatches keyboard and mouse events until exit.
///
/// Returns an error when terminal event polling, drawing, or an action fails.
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
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    let mut code = key.code;
                    if app.move_mode_active() {
                        // Esc clears the current confirmation, path input, or drag first; only an idle modal closes.
                        match code {
                            KeyCode::Char('T') => app.cancel_move(),
                            KeyCode::Esc if app.move_confirmation_pending() => {
                                app.answer_move_confirmation(false)
                            }
                            KeyCode::Esc if app.move_manual_input() => app.cancel_move_path_input(),
                            KeyCode::Esc if app.move_dragging() => app.cancel_move_drag(),
                            KeyCode::Esc => app.cancel_move(),
                            KeyCode::Char('s' | 'S') if app.move_confirmation_pending() => {
                                app.answer_move_confirmation(true)
                            }
                            KeyCode::Char('n' | 'N') if app.move_confirmation_pending() => {
                                app.answer_move_confirmation(false)
                            }
                            KeyCode::Up => app.move_destination_selection(false),
                            KeyCode::Down => app.move_destination_selection(true),
                            KeyCode::Backspace if app.move_manual_input() => {
                                app.backspace_move_path()
                            }
                            KeyCode::Backspace => app.move_destination_parent(),
                            KeyCode::Char('/') if !app.move_confirmation_pending() => {
                                app.begin_move_path_input()
                            }
                            KeyCode::Char(ch) if app.move_manual_input() => app.edit_move_path(ch),
                            KeyCode::Char('t') => app.begin_move(),
                            KeyCode::Enter if app.move_manual_input() => app.submit_move_path(),
                            KeyCode::Enter if app.move_confirmation_pending() => {
                                app.answer_move_confirmation(false)
                            }
                            KeyCode::Enter => {
                                app.confirm_move_destination(app.move_selected_destination())
                            }
                            KeyCode::Right => app.enter_move_destination(),
                            _ => {}
                        }
                        continue;
                    }
                    if code == KeyCode::Esc && app.dragging_file().is_some() {
                        app.cancel_drag();
                        continue;
                    }
                    if let Some(menu) = app.context_menu() {
                        match code {
                            KeyCode::Esc => {
                                app.close_context_menu();
                                continue;
                            }
                            KeyCode::Up => {
                                app.move_context_menu(false);
                                continue;
                            }
                            KeyCode::Down => {
                                app.move_context_menu(true);
                                continue;
                            }
                            KeyCode::Enter => {
                                if !ui::menu_item_enabled(menu.selected_item, app) {
                                    continue;
                                }
                                code = [
                                    KeyCode::Enter,
                                    KeyCode::Char('y'),
                                    KeyCode::Char('x'),
                                    KeyCode::Char('p'),
                                    KeyCode::Char('r'),
                                    KeyCode::Char('d'),
                                    KeyCode::Char('n'),
                                    KeyCode::Esc,
                                ][menu.selected_item.min(7)]
                            }
                            KeyCode::Char('y' | 'x' | 'p' | 'r' | 'd' | 'n') => {}
                            _ => continue,
                        }
                        if code == KeyCode::Char('m') {
                            code = KeyCode::Char('r');
                        }
                        if let KeyCode::Char(ch @ ('y' | 'x' | 'p' | 'r' | 'd' | 'n')) = code {
                            app.close_context_menu();
                            code = KeyCode::Char(ch);
                        } else if key.code == KeyCode::Enter {
                            app.close_context_menu();
                        }
                    }
                    match code {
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
                        KeyCode::Char('n' | 'r' | 'm' | 'd' | 'y' | 'x' | 'p' | 't') => {
                            dispatch_key(code, terminal, app, config, image_preview)?
                        }
                        KeyCode::Up => app.move_selection(false),
                        KeyCode::Down => app.move_selection(true),
                        KeyCode::Char(' ') => app.toggle_mark(),
                        KeyCode::Enter | KeyCode::Backspace => {
                            dispatch_key(code, terminal, app, config, image_preview)?
                        }
                        KeyCode::Char('h') => {
                            if let Err(error) = app.toggle_hidden() {
                                app.show_status(friendly_io_error(&error, "actualizar la lista"));
                            }
                        }
                        KeyCode::Char('c') => {
                            let path = prompt_logo_path(terminal)?;
                            if let Err(message) = set_logo_from_path(
                                path.as_deref().map(Path::new),
                                app,
                                config,
                                image_preview,
                            ) {
                                app.show_status(message);
                            }
                            terminal.clear()?;
                        }
                        #[cfg(feature = "voice")]
                        KeyCode::Char('v') => {
                            match run_voice_command_with_normal_terminal(terminal)? {
                                Ok(Some(command)) => {
                                    if app.process_voice_command(&command) {
                                        return Ok(());
                                    }
                                }
                                Ok(None) => {}
                                Err(error) => app.show_status(friendly_io_error(
                                    &error,
                                    "iniciar el reconocimiento de voz",
                                )),
                            }
                        }
                        #[cfg(not(feature = "voice"))]
                        KeyCode::Char('v') => {}
                        _ => {}
                    }
                }
                Event::Paste(text) if app.move_manual_input() => {
                    for character in text.chars() {
                        app.edit_move_path(character);
                    }
                }
                Event::Mouse(mouse) if app.move_mode_active() => {
                    let size = terminal.size()?;
                    let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
                    let source_area = ui::move_source_area(area);
                    let target = ui::move_destination_index_at(area, mouse.row, mouse.column);
                    match mouse.kind {
                        MouseEventKind::Down(MouseButton::Left)
                            if ui::rect_contains(source_area, mouse.column, mouse.row) =>
                        {
                            app.start_move_drag()
                        }
                        MouseEventKind::Down(MouseButton::Left) => {
                            if let Some(index) = target {
                                app.move_destination_selection_to(index);
                            }
                        }
                        MouseEventKind::Drag(MouseButton::Left) => app.update_move_drag(target),
                        MouseEventKind::Up(MouseButton::Left) if app.move_dragging() => {
                            app.finish_move_drag(target)
                        }
                        _ => {}
                    }
                }
                Event::Resize(_, _) => {
                    app.close_context_menu();
                    app.cancel_drag();
                }
                Event::Mouse(mouse) if mouse.kind == MouseEventKind::Down(MouseButton::Right) => {
                    let size = terminal.size()?;
                    let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
                    if let Some(index) =
                        ui::file_index_at(area, app.list_offset(), mouse.row, mouse.column)
                            .filter(|index| *index < app.entries().len())
                    {
                        app.select_entry(index);
                        app.open_context_menu((mouse.column, mouse.row));
                    } else {
                        app.close_context_menu();
                    }
                }
                Event::Mouse(mouse) if mouse.kind == MouseEventKind::Down(MouseButton::Left) => {
                    if let Some(menu) = app.context_menu() {
                        let size = terminal.size()?;
                        let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
                        if let Some(index) =
                            ui::context_menu_item_at(area, menu.anchor, mouse.row, mouse.column)
                        {
                            let enabled = ui::menu_item_enabled(index, app);
                            let action = ui::menu_action(index).unwrap_or(MenuAction::Cancel);
                            let code = match action {
                                MenuAction::Open => KeyCode::Enter,
                                MenuAction::Copy => KeyCode::Char('y'),
                                MenuAction::Cut => KeyCode::Char('x'),
                                MenuAction::Paste => KeyCode::Char('p'),
                                MenuAction::Rename => KeyCode::Char('r'),
                                MenuAction::Delete => KeyCode::Char('d'),
                                MenuAction::NewDirectory => KeyCode::Char('n'),
                                MenuAction::Cancel => KeyCode::Esc,
                            };
                            app.close_context_menu();
                            if enabled && code != KeyCode::Esc {
                                dispatch_key(code, terminal, app, config, image_preview)?;
                            }
                        } else {
                            app.close_context_menu();
                        }
                        continue;
                    }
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
                    if let Some(index) =
                        ui::file_index_at(area, app.list_offset(), mouse.row, mouse.column)
                            .filter(|index| *index < app.entries().len())
                    {
                        // A single click updates the highlight; a double click opens
                        // the same index that has just been selected.
                        app.select_entry(index);
                        if !is_double_click {
                            app.start_drag(index);
                        }
                        if is_double_click {
                            if let Err(error) = app.open_entry(index) {
                                app.show_status(friendly_io_error(&error, "abrir el directorio"));
                            }
                        }
                    }
                }
                // Crossterm has no portable event for files dropped from the host OS.
                // This implements only the in-app list-to-Waifu drag gesture.
                Event::Mouse(mouse) if mouse.kind == MouseEventKind::Drag(MouseButton::Left) => {
                    let size = terminal.size()?;
                    let waifu =
                        ui::waifu_rect(ratatui::layout::Rect::new(0, 0, size.width, size.height));
                    app.set_drag_over_waifu(ui::rect_contains(waifu, mouse.column, mouse.row));
                }
                Event::Mouse(mouse) if mouse.kind == MouseEventKind::Up(MouseButton::Left) => {
                    let size = terminal.size()?;
                    let waifu =
                        ui::waifu_rect(ratatui::layout::Rect::new(0, 0, size.width, size.height));
                    let inside = ui::rect_contains(waifu, mouse.column, mouse.row);
                    let dragged = app.complete_drag(inside);
                    if let Some(path) = dragged {
                        if let Err(message) =
                            set_logo_from_path(Some(&path), app, config, image_preview)
                        {
                            app.show_status(message);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// Applies an actionable keyboard event to the application state.
///
/// Returns an error when terminal operations required by the action fail.
fn dispatch_key(
    code: KeyCode,
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    config: &mut Config,
    image_preview: &mut ui::ImagePreview,
) -> Result<()> {
    match code {
        KeyCode::Enter => {
            if let Err(error) = app.enter_selected() {
                app.show_status(friendly_io_error(&error, "abrir el directorio"));
            }
        }
        KeyCode::Char('y') => app.copy_selected_to_clipboard(true),
        KeyCode::Char('x') => app.copy_selected_to_clipboard(false),
        KeyCode::Char('p') => app.paste_clipboard(),
        KeyCode::Char('r') => app.begin_input(InputMode::Rename),
        KeyCode::Char('d') => app.request_delete(),
        KeyCode::Char('n') => app.begin_input(InputMode::CreateDirectory),
        KeyCode::Char('t') => app.begin_move(),
        KeyCode::Up => app.move_selection(false),
        KeyCode::Down => app.move_selection(true),
        KeyCode::Backspace => {
            if let Err(error) = app.go_parent() {
                app.show_status(friendly_io_error(&error, "abrir el directorio"));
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
                Err(error) => {
                    app.show_status(friendly_io_error(&error, "guardar la configuración"))
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// Sets or clears the Waifu image and persists the corresponding configuration.
///
/// Returns a user-facing error when the image is unsupported, cannot be loaded,
/// or the configuration cannot be saved.
fn set_logo_from_path(
    path: Option<&Path>,
    app: &mut App,
    config: &mut Config,
    image_preview: &mut ui::ImagePreview,
) -> std::result::Result<(), String> {
    let Some(path) = path else {
        let previous = config.logo_path.clone();
        config.logo_path = None;
        if let Err(error) = config.save() {
            config.logo_path = previous;
            return Err(friendly_io_error(&error, "guardar la configuración"));
        }
        app.set_logo_path(None);
        image_preview.load(None);
        return Ok(());
    };
    if !app::supported_image_path(path) {
        return Err("Formato no soportado: se espera .png, .jpg o .jpeg".into());
    }
    let prepared = image_preview
        .prepare(path)
        .map_err(|_| "No se pudo leer o decodificar la imagen".to_string())?;
    let previous = config.logo_path.clone();
    config.logo_path = Some(path.to_string_lossy().into_owned());
    if let Err(error) = config.save() {
        config.logo_path = previous;
        return Err(friendly_io_error(&error, "guardar la configuración"));
    }
    image_preview.apply_prepared(prepared);
    app.set_logo_path(config.logo_path.clone());
    Ok(())
}

#[cfg(feature = "voice")]
/// Runs voice recognition while temporarily restoring normal terminal mode.
///
/// Returns an outer error if terminal mode cannot be changed and an inner I/O
/// result from the voice recognizer.
fn run_voice_command_with_normal_terminal(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
) -> Result<io::Result<Option<String>>> {
    disable_raw_mode()?;
    if let Err(error) = execute!(io::stdout(), LeaveAlternateScreen) {
        let _ = enable_raw_mode();
        return Err(error.into());
    }

    let command = voice::listen_command();
    let restore_result = (|| -> Result<()> {
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen)?;
        terminal.clear()?;
        Ok(())
    })();
    restore_result?;
    Ok(command)
}

/// Prompts for an image path while the terminal is in normal input mode.
///
/// Returns the entered path, or `None` when the input is empty. Returns an
/// error if terminal mode cannot be changed or standard input cannot be read.
fn prompt_logo_path(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
) -> Result<Option<String>> {
    disable_raw_mode()?;
    if let Err(error) = execute!(io::stdout(), LeaveAlternateScreen) {
        let _ = enable_raw_mode();
        return Err(error.into());
    }

    let prompt_result = (|| -> Result<Option<String>> {
        print!("PNG/JPEG logo path (leave empty to clear): ");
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
