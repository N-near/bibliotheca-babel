use std::{
    fs,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
};

use chrono::Local;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph},
    Frame,
};
use ratatui_image::{picker::Picker, protocol::StatefulProtocol, Resize, StatefulImage};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{friendly_io_error, App, InputMode};

const ACCENT: Color = Color::Rgb(112, 190, 205);
const BORDER: Color = Color::Rgb(78, 94, 115);
const MUTED: Color = Color::Rgb(145, 154, 170);
const SELECTED_BG: Color = Color::Rgb(50, 50, 80);
const SELECTED_FG: Color = Color::Rgb(208, 190, 230);
const ICON_COLUMN_WIDTH: usize = 2;

pub struct ImagePreview {
    picker: Option<Picker>,
    protocol: Option<StatefulProtocol>,
    error: Option<String>,
    file_protocol: Option<StatefulProtocol>,
    file_error: Option<String>,
    loaded_file: Option<PathBuf>,
}

impl ImagePreview {
    /// Detecta el protocolo una vez antes de que el bucle empiece a consumir eventos.
    pub fn new(path: Option<&str>) -> Self {
        let picker = if io::stdin().is_terminal() && io::stdout().is_terminal() {
            match Picker::from_query_stdio() {
                Ok(picker) => {
                    eprintln!("Protocolo: {:?}", picker.protocol_type());
                    Some(picker)
                }
                Err(error) => {
                    eprintln!("Picker::from_query_stdio() falló: {error}");
                    // ratatui-image 8.1.1 ya no ofrece from_termios(); from_fontsize
                    // es su fallback disponible y deduce el protocolo desde el entorno.
                    let picker = Picker::from_fontsize((10, 20));
                    eprintln!("Protocolo: {:?} (fallback)", picker.protocol_type());
                    Some(picker)
                }
            }
        } else {
            eprintln!("Protocolo: no disponible (stdin/stdout no son una TTY)");
            None
        };
        let mut preview = Self {
            picker,
            protocol: None,
            error: None,
            file_protocol: None,
            file_error: None,
            loaded_file: None,
        };
        preview.load(path);
        preview
    }

    pub fn load(&mut self, path: Option<&str>) {
        self.protocol = None;
        self.error = None;

        let Some(path) = path else {
            self.error = Some("PNG preview unavailable".to_string());
            return;
        };
        let Some(picker) = self.picker.as_ref() else {
            self.error = Some(
                "Cannot render image: no interactive terminal protocol is available".to_string(),
            );
            return;
        };

        match load_protocol(picker, path) {
            Ok(protocol) => self.protocol = Some(protocol),
            Err(_) => self.error = Some("No se pudo cargar la imagen".to_string()),
        }
    }

    fn load_file_preview(&mut self, path: Option<&Path>) {
        let new_path = path.map(Path::to_path_buf);
        if self.loaded_file == new_path {
            return;
        }
        self.loaded_file = new_path;
        self.file_protocol = None;
        self.file_error = None;
        let Some(path) = self.loaded_file.as_deref() else {
            return;
        };
        let Some(picker) = self.picker.as_ref() else {
            self.file_error = Some("No hay protocolo de imagen disponible".into());
            return;
        };
        match load_protocol(picker, &path.to_string_lossy()) {
            Ok(protocol) => self.file_protocol = Some(protocol),
            Err(_) => self.file_error = Some("No se pudo cargar la imagen".to_string()),
        }
    }
}

fn load_protocol(
    picker: &Picker,
    path: &str,
) -> Result<StatefulProtocol, Box<dyn std::error::Error>> {
    let image = image::ImageReader::open(path)?.decode()?;
    Ok(picker.new_resize_protocol(image))
}

pub fn draw(frame: &mut Frame<'_>, app: &App, image_preview: &mut ImagePreview) {
    let [content_area, prompt_area, footer_area] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    let [left_area, waifu_area] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
            .areas(content_area);
    let [file_area, file_preview_area] =
        Layout::vertical([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(left_area);
    let title_prefix = " Bibliotheca Babel · ";
    let path_width = usize::from(file_area.width)
        .saturating_sub(2)
        .saturating_sub(title_prefix.width())
        .saturating_sub(1);
    let current_path = display_path(app.current_dir());
    let title_path = middle_truncate(&current_path, path_width);

    let items = app
        .entries()
        .iter()
        .map(|name| {
            let (icon, icon_color) = file_marker(name, app);
            let icon_padding = " ".repeat(ICON_COLUMN_WIDTH.saturating_sub(icon.width()));
            ListItem::new(Line::from(vec![
                // Compensa la celda que ocupa el indicador solo en la fila seleccionada.
                Span::raw(" "),
                Span::styled(icon, Style::default().fg(icon_color)),
                Span::raw(icon_padding),
                Span::raw(" "),
                Span::styled(name.clone(), entry_style(name, app)),
            ]))
        })
        .collect::<Vec<_>>();
    let file_list = List::new(items)
        .block(panel_block(
            &format!("{title_prefix}{title_path} "),
            !app.preview_focused(),
        ))
        .highlight_style(
            Style::default()
                .fg(SELECTED_FG)
                .bg(SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol(">");
    let mut list_state = ListState::default();
    if !app.entries().is_empty() {
        list_state.select(Some(app.selected()));
    }
    frame.render_stateful_widget(file_list, file_area, &mut list_state);

    render_file_preview(frame, file_preview_area, app, image_preview);

    let prompt = if app.delete_confirmation() {
        "¿Seguro? s/n".to_string()
    } else if let Some(mode) = app.input_mode() {
        let label = match mode {
            InputMode::CreateDirectory => "Nueva carpeta",
            InputMode::Rename => "Nuevo nombre",
        };
        format!("{label}: {}", app.input())
    } else {
        String::new()
    };
    frame.render_widget(
        Paragraph::new(prompt).style(Style::default().fg(ACCENT)),
        prompt_area,
    );
    let (footer, footer_style) = if let Some(message) = app.status_message() {
        (
            message.to_string(),
            Style::default()
                .fg(Color::Rgb(224, 150, 160))
                .add_modifier(Modifier::BOLD),
        )
    } else {
        (
            "↑/↓ move · Enter open · Backspace parent · n new dir · r rename · y copy · x cut · p paste · d delete · v voice · q quit".to_string(),
            Style::default().fg(MUTED),
        )
    };
    frame.render_widget(Paragraph::new(footer).style(footer_style), footer_area);

    // El panel derecho se dibuja al final y queda dividido en Waifu y widgets.
    let [waifu_area, widgets_area] =
        Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)])
            .areas(waifu_area);
    let image_block =
        panel_block(" Waifu ", false).title_style(Style::default().fg(Color::Rgb(194, 156, 205)));
    let image_inner = image_block.inner(waifu_area);
    frame.render_widget(image_block, waifu_area);
    let encoding_error = if let Some(protocol) = image_preview.protocol.as_mut() {
        frame.render_stateful_widget(
            StatefulImage::default().resize(Resize::Fit(None)),
            image_inner,
            protocol,
        );
        protocol
            .last_encoding_result()
            .and_then(Result::err)
            .map(|_| "No se pudo mostrar la imagen".to_string())
    } else {
        None
    };
    if let Some(error) = encoding_error {
        image_preview.protocol = None;
        image_preview.error = Some(error);
    }
    if image_preview.protocol.is_none() {
        frame.render_widget(
            Paragraph::new(Text::from(vec![
                Line::from(
                    image_preview
                        .error
                        .as_deref()
                        .unwrap_or("PNG preview unavailable"),
                ),
                Line::from(app.logo_path().unwrap_or("Press c to choose a PNG")),
                Line::from("Kitty, iTerm2 or Sixel supported."),
            ]))
            .style(Style::default().fg(MUTED)),
            image_inner,
        );
    }

    render_widgets(frame, widgets_area);
}

/// Punto de composición para futuros widgets del panel derecho.
fn render_widgets(frame: &mut Frame<'_>, area: Rect) {
    let block = panel_block(" Widgets ", false);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let now = Local::now();
    let clock = Paragraph::new(format!(
        "Fecha: {}\nHora: {}",
        now.format("%Y-%m-%d"),
        now.format("%H:%M:%S")
    ))
    .style(Style::default().fg(Color::Rgb(220, 218, 210)));
    frame.render_widget(clock, inner);
}

fn panel_block(title: &str, focused: bool) -> Block<'static> {
    let border = if focused { ACCENT } else { BORDER };
    Block::default()
        .title(title.to_string())
        .title_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border))
}

fn render_file_preview(
    frame: &mut Frame<'_>,
    area: Rect,
    app: &App,
    image_preview: &mut ImagePreview,
) {
    let selected = app.entries().get(app.selected());
    let path = selected.map(|name| app.current_dir().join(name));
    let image_path = path.as_deref().filter(|path| {
        path.is_file()
            && matches!(
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .map(str::to_ascii_lowercase)
                    .as_deref(),
                Some("png" | "jpg" | "jpeg")
            )
    });
    image_preview.load_file_preview(image_path);

    let title = if app.preview_focused() {
        " Vista previa · foco "
    } else {
        " Vista previa "
    };
    let block = panel_block(title, app.preview_focused());
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if image_path.is_some() {
        if let Some(protocol) = image_preview.file_protocol.as_mut() {
            frame.render_stateful_widget(
                StatefulImage::default().resize(Resize::Fit(None)),
                inner,
                protocol,
            );
        } else if let Some(error) = image_preview.file_error.as_deref() {
            frame.render_widget(
                Paragraph::new(error).style(Style::default().fg(MUTED)),
                inner,
            );
        }
        return;
    }

    let preview = match selected {
        None => "No hay archivo seleccionado".to_string(),
        Some(name) => {
            let path = app.current_dir().join(name);
            if path.is_dir() {
                match fs::read_dir(&path) {
                    Ok(entries) => format!("Carpeta: {name}\nElementos: {}", entries.count()),
                    Err(error) => friendly_io_error(&error, "leer la carpeta"),
                }
            } else if matches!(
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .map(str::to_ascii_lowercase)
                    .as_deref(),
                Some("txt" | "rs" | "py" | "md")
            ) {
                match fs::read_to_string(path) {
                    Ok(contents) => {
                        let lines = contents.lines().take(12).collect::<Vec<_>>().join("\n");
                        if lines.is_empty() {
                            "(archivo vacío)".to_string()
                        } else {
                            lines
                        }
                    }
                    Err(error) => friendly_io_error(&error, "leer el archivo"),
                }
            } else {
                format!("Sin vista previa para {name}")
            }
        }
    };
    frame.render_widget(
        Paragraph::new(preview)
            .style(Style::default().fg(Color::Rgb(220, 218, 210)))
            .wrap(ratatui::widgets::Wrap { trim: false }),
        inner,
    );
}

fn display_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME") {
        let home = Path::new(&home);
        if let Ok(relative) = path.strip_prefix(home) {
            if relative.as_os_str().is_empty() {
                return "~".to_string();
            }
            return format!("~{}{}", std::path::MAIN_SEPARATOR, relative.display());
        }
    }
    path.display().to_string()
}

fn middle_truncate(value: &str, max_width: usize) -> String {
    if value.width() <= max_width {
        return value.to_string();
    }
    if max_width == 0 {
        return String::new();
    }
    if max_width == 1 {
        return "…".to_string();
    }

    let remaining = max_width - 1; // reserva una celda para la elipsis
    let left_budget = remaining.div_ceil(2);
    let right_budget = remaining / 2;
    let mut left = String::new();
    let mut left_width = 0;
    for character in value.chars() {
        let width = character.width().unwrap_or(0);
        if left_width + width > left_budget {
            break;
        }
        left.push(character);
        left_width += width;
    }

    let mut right = String::new();
    let mut right_width = 0;
    for character in value.chars().rev() {
        let width = character.width().unwrap_or(0);
        if right_width + width > right_budget {
            break;
        }
        right.insert(0, character);
        right_width += width;
    }
    format!("{left}…{right}")
}

/// Convierte la posición del ratón en una fila de la lista, ignorando borde y cabecera.
pub fn file_list_index(area: Rect, x: u16, y: u16) -> Option<usize> {
    let [content_area, _, _] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let [file_area, _] =
        Layout::horizontal([Constraint::Percentage(70), Constraint::Percentage(30)])
            .areas(content_area);

    let left = file_area.x.saturating_add(1);
    let right = file_area
        .x
        .saturating_add(file_area.width)
        .saturating_sub(1);
    let first_row = file_area.y.saturating_add(1);
    let bottom = file_area
        .y
        .saturating_add(file_area.height)
        .saturating_sub(1);
    if x < left || x >= right || y < first_row || y >= bottom {
        return None;
    }
    Some(usize::from(y - first_row))
}

fn entry_style(name: &str, app: &App) -> Style {
    let color = if name.starts_with('.') && app.mostrar_ocultos() {
        Color::DarkGray
    } else {
        Color::Rgb(220, 218, 210)
    };

    Style::default().fg(color)
}

/// Devuelve un emoji y su color; el ancho se mide como secuencia Unicode completa.
fn file_marker(name: &str, app: &App) -> (String, Color) {
    if app.is_dir(name) {
        return ("📁".to_string(), Color::Cyan);
    }

    let extension = Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("rs" | "py" | "c" | "js") => ("📄".to_string(), Color::Green),
        Some("png" | "jpg" | "jpeg") => ("🖼️".to_string(), Color::Magenta),
        Some("txt" | "md") => ("📝".to_string(), Color::White),
        Some("zip" | "tar" | "rar") => ("📦".to_string(), Color::Yellow),
        _ => ("📎".to_string(), Color::DarkGray),
    }
}
