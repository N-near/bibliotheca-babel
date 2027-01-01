//! Terminal rendering, layout calculations, and UI hit testing.

use std::{
    fs,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
};

use chrono::Local;
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};
use ratatui_image::{picker::Picker, protocol::StatefulProtocol, Resize, StatefulImage};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{friendly_io_error, App, InputMode, MenuAction};

const ACCENT: Color = Color::Rgb(112, 190, 205);
const BORDER: Color = Color::Rgb(78, 94, 115);
const MUTED: Color = Color::Rgb(145, 154, 170);
const SELECTED_BG: Color = Color::Rgb(50, 50, 80);
const SELECTED_FG: Color = Color::Rgb(208, 190, 230);
const ICON_COLUMN_WIDTH: usize = 2;
const WAIFU_HEIGHT_PERCENT: u16 = 58;
const WIDGETS_MIN_HEIGHT: u16 = 6;

/// Constraints and resulting areas for the right-side panels.
struct RightPanelLayout {
    constraints: [Constraint; 2],
}

impl RightPanelLayout {
    /// Calculates panel heights while preserving the minimum widget area.
    fn new(area: Rect) -> Self {
        // Reserve the minimum widget space before applying the proportional
        // waifu height, so short terminals remain usable.
        let available = area.height.saturating_sub(WIDGETS_MIN_HEIGHT);
        let proportional = area
            .height
            .saturating_mul(WAIFU_HEIGHT_PERCENT)
            .saturating_add(50)
            / 100;
        let height = available.min(proportional);
        Self {
            constraints: [
                Constraint::Length(height),
                Constraint::Min(WIDGETS_MIN_HEIGHT),
            ],
        }
    }

    /// Splits an area into the Waifu and widgets panels.
    fn areas(&self, area: Rect) -> [Rect; 2] {
        Layout::vertical(self.constraints).areas(area)
    }
}

/// Returns the screen area occupied by the Waifu panel.
pub fn waifu_rect(area: Rect) -> Rect {
    let [content, _, _] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let [_, right] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(content);
    RightPanelLayout::new(right).areas(right)[0]
}

/// Returns whether the given screen coordinate falls inside a rectangle.
pub fn rect_contains(area: Rect, col: u16, row: u16) -> bool {
    col >= area.x
        && col < area.x.saturating_add(area.width)
        && row >= area.y
        && row < area.y.saturating_add(area.height)
}

/// Cached image protocols and errors for the Waifu and file preview panels.
pub struct ImagePreview {
    picker: Option<Picker>,
    protocol: Option<StatefulProtocol>,
    error: Option<String>,
    file_protocol: Option<StatefulProtocol>,
    file_error: Option<String>,
    loaded_file: Option<PathBuf>,
}

impl ImagePreview {
    /// Detects the terminal image protocol and initializes the optional preview.
    ///
    /// The protocol is detected once before the event loop starts consuming
    /// events. If `path` is `None`, the Waifu preview is marked unavailable.
    pub fn new(path: Option<&str>) -> Self {
        let picker = if io::stdin().is_terminal() && io::stdout().is_terminal() {
            match Picker::from_query_stdio() {
                Ok(picker) => Some(picker),
                Err(_) => {
                    // ratatui-image 8.1.1 no longer provides from_termios(); from_fontsize
                    // is the available fallback and infers the protocol from the environment.
                    let picker = Picker::from_fontsize((10, 20));
                    Some(picker)
                }
            }
        } else {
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

    /// Loads or clears the Waifu image preview and records any display error.
    pub fn load(&mut self, path: Option<&str>) {
        self.protocol = None;
        self.error = None;

        let Some(path) = path else {
            self.error = Some("Image preview unavailable".to_string());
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

    /// Decodes an image and prepares its terminal rendering protocol.
    ///
    /// Returns an error if the image cannot be opened or decoded. Returns `None`
    /// for the protocol when no interactive terminal picker is available.
    pub fn prepare(
        &self,
        path: &Path,
    ) -> Result<Option<StatefulProtocol>, Box<dyn std::error::Error>> {
        let image = decode_image(path)?;
        Ok(self
            .picker
            .as_ref()
            .map(|picker| picker.new_resize_protocol(image)))
    }

    /// Applies a prepared protocol and updates the preview error state.
    pub fn apply_prepared(&mut self, protocol: Option<StatefulProtocol>) {
        self.protocol = protocol;
        self.error = if self.protocol.is_none() {
            Some("Cannot render image: no interactive terminal protocol is available".into())
        } else {
            None
        };
    }

    /// Loads the file preview when its selected path changes.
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

/// Decodes an image and creates a protocol using the terminal picker.
///
/// Returns an error when the image cannot be opened or decoded.
fn load_protocol(
    picker: &Picker,
    path: &str,
) -> Result<StatefulProtocol, Box<dyn std::error::Error>> {
    let image = decode_image(Path::new(path))?;
    Ok(picker.new_resize_protocol(image))
}

/// Opens and decodes an image while limiting its dimensions and allocation size.
///
/// Returns an error if the file cannot be opened or decoded within those limits.
fn decode_image(path: &Path) -> Result<image::DynamicImage, Box<dyn std::error::Error>> {
    let mut reader = image::ImageReader::open(path)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    Ok(reader.decode()?)
}

/// Renders the file list, previews, status prompts, and context menu.
pub fn draw(frame: &mut Frame<'_>, app: &mut App, image_preview: &mut ImagePreview) {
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
        .enumerate()
        .map(|(index, name)| {
            let (icon, icon_color) = file_marker(name, app);
            let icon_padding = " ".repeat(ICON_COLUMN_WIDTH.saturating_sub(icon.width()));
            ListItem::new(Line::from(vec![
                // Account for the marker cell only on the selected row.
                Span::raw(" "),
                Span::styled(
                    if app.is_marked(index) { "*" } else { " " },
                    Style::default().fg(ACCENT),
                ),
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
    app.set_list_offset(list_state.offset());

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
            "↑/↓ move · Space mark · Enter open · Backspace parent · n new dir · r rename · t move · y copy · x cut · p paste · d delete · right click: menu · q quit".to_string(),
            Style::default().fg(MUTED),
        )
    };
    frame.render_widget(Paragraph::new(footer).style(footer_style), footer_area);

    // Draw the right panel last and divide it into Waifu and widgets.
    let [waifu_area, widgets_area] = RightPanelLayout::new(waifu_area).areas(waifu_area);
    let image_block = panel_block(" Waifu ", app.drag_over_waifu())
        .title_style(Style::default().fg(Color::Rgb(194, 156, 205)));
    let image_inner = image_block.inner(waifu_area);
    frame.render_widget(image_block, waifu_area);
    if image_inner.width < 2 || image_inner.height < 2 {
        frame.render_widget(
            Paragraph::new("Waifu: imagen demasiado grande")
                .style(Style::default().fg(MUTED))
                .alignment(ratatui::layout::Alignment::Center),
            image_inner,
        );
        render_widgets(frame, widgets_area);
        return;
    }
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
                        .unwrap_or("Image preview unavailable"),
                ),
                Line::from(app.logo_path().unwrap_or("Press c to choose PNG or JPEG")),
                Line::from("Kitty, iTerm2 or Sixel supported."),
            ]))
            .style(Style::default().fg(MUTED)),
            image_inner,
        );
    }
    if app.drag_over_waifu() {
        frame.render_widget(
            Paragraph::new("Soltar para cambiar imagen")
                .alignment(Alignment::Center)
                .style(Style::default().fg(Color::Yellow).bg(Color::Black)),
            image_inner,
        );
    }

    render_widgets(frame, widgets_area);
    render_context_menu(frame, app);
    render_move_modal(frame, app);
}

/// Returns the centered rectangle used by the move modal.
fn move_modal_rect(area: Rect) -> Rect {
    let width = area.width.saturating_sub(4).min(72);
    let height = area.height.saturating_sub(2).min(20);
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

/// Returns the source row used to start a move modal drag gesture.
pub fn move_source_area(area: Rect) -> Rect {
    let modal = move_modal_rect(area);
    Rect::new(
        modal.x.saturating_add(1),
        modal.y.saturating_add(2),
        modal.width.saturating_sub(2),
        1,
    )
}

/// Returns a destination row index under the given screen coordinate.
pub fn move_destination_index_at(area: Rect, row: u16, col: u16) -> Option<usize> {
    let modal = move_modal_rect(area);
    let left = modal.x.saturating_add(2);
    let right = modal.x.saturating_add(modal.width).saturating_sub(2);
    let top = modal.y.saturating_add(6);
    let bottom = modal.y.saturating_add(modal.height).saturating_sub(3);
    if col >= left && col < right && row >= top && row < bottom {
        Some(usize::from(row.saturating_sub(top)))
    } else {
        None
    }
}

/// Renders destination navigation, manual path input, and collision confirmation.
fn render_move_modal(frame: &mut Frame<'_>, app: &App) {
    if app.move_state().is_none() {
        return;
    }
    let area = move_modal_rect(frame.area());
    frame.render_widget(Clear, area);
    let block = panel_block(" Mover archivo ", true);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height < 5 || inner.width < 8 {
        return;
    }
    let source = app
        .move_source()
        .map_or_else(String::new, |path| path.display().to_string());
    frame.render_widget(
        Paragraph::new(format!(
            "Origen: {}",
            middle_truncate(&source, usize::from(inner.width.saturating_sub(2)))
        ))
        .style(Style::default().fg(SELECTED_FG)),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );
    let destination_title = format!(
        "Destino actual: {}",
        app.move_destination_dir()
            .map_or_else(String::new, display_path)
    );
    frame.render_widget(
        Paragraph::new(middle_truncate(
            &destination_title,
            usize::from(inner.width),
        ))
        .style(Style::default().fg(ACCENT)),
        Rect::new(inner.x, inner.y.saturating_add(1), inner.width, 1),
    );
    if app.move_manual_input() {
        frame.render_widget(
            Paragraph::new(format!("Ruta destino: {}", app.move_manual_path()))
                .style(Style::default().fg(SELECTED_FG)),
            Rect::new(inner.x, inner.y.saturating_add(3), inner.width, 1),
        );
    }
    let list_y = inner.y.saturating_add(4);
    let list_height = inner.height.saturating_sub(6);
    let items = app
        .move_destinations()
        .iter()
        .enumerate()
        .map(|(index, path)| {
            let name = if index == 0 {
                "(esta carpeta)".to_string()
            } else {
                path.file_name().map_or_else(
                    || path.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                )
            };
            let highlighted =
                index == app.move_selected_destination() || app.move_drag_target() == Some(index);
            ListItem::new(Line::from(Span::styled(
                format!(" 📁 {name}"),
                Style::default()
                    .fg(if highlighted {
                        SELECTED_FG
                    } else {
                        Color::White
                    })
                    .bg(if highlighted {
                        SELECTED_BG
                    } else {
                        Color::Reset
                    }),
            )))
        })
        .collect::<Vec<_>>();
    let mut list_state = ListState::default();
    if !items.is_empty() {
        list_state.select(Some(app.move_selected_destination()));
    }
    frame.render_stateful_widget(
        List::new(items),
        Rect::new(inner.x, list_y, inner.width, list_height),
        &mut list_state,
    );
    let help = if app.move_confirmation_pending() {
        if app.move_confirmation_is_directory() {
            "¿Mover esta carpeta? S/N · Esc cancelar"
        } else {
            "¿El destino ya existe? S intentar · N/Esc cancelar"
        }
    } else if app.move_manual_input() {
        "Enter confirmar ruta · Esc volver"
    } else {
        "↑/↓ elegir · → entrar · Enter mover · Backspace subir · / ruta manual · Esc cancelar"
    };
    frame.render_widget(
        Paragraph::new(help).style(Style::default().fg(if app.move_confirmation_pending() {
            Color::Yellow
        } else {
            MUTED
        })),
        Rect::new(
            inner.x,
            inner.y.saturating_add(inner.height.saturating_sub(1)),
            inner.width,
            1,
        ),
    );
}

const MENU_LABELS: [&str; 10] = [
    "Abrir ↵",
    "Copiar y",
    "Cortar x",
    "Pegar p",
    "Renombrar r",
    "Eliminar d",
    "Nueva carpeta n",
    "Cancelar Esc",
    "",
    "",
];

/// Maps a context menu item index to its action.
pub fn menu_action(index: usize) -> Option<MenuAction> {
    [
        MenuAction::Open,
        MenuAction::Copy,
        MenuAction::Cut,
        MenuAction::Paste,
        MenuAction::Rename,
        MenuAction::Delete,
        MenuAction::NewDirectory,
        MenuAction::Cancel,
    ]
    .get(index)
    .copied()
}

/// Returns whether the context menu item is currently available.
pub fn menu_item_enabled(index: usize, app: &App) -> bool {
    match menu_action(index) {
        Some(MenuAction::Paste) => app.can_paste(),
        Some(MenuAction::Rename | MenuAction::Delete) => !app.entries().is_empty(),
        Some(_) => true,
        None => false,
    }
}

/// Calculates a context menu rectangle clamped to the screen area.
fn context_menu_rect(area: Rect, anchor: (u16, u16)) -> Rect {
    let width = area.width.min(20);
    let height = area.height.min(12);
    let x = anchor
        .0
        .min(area.x.saturating_add(area.width.saturating_sub(width)));
    let y = anchor
        .1
        .min(area.y.saturating_add(area.height.saturating_sub(height)));
    Rect::new(x.max(area.x), y.max(area.y), width, height)
}

/// Renders the open context menu and highlights its selected item.
fn render_context_menu(frame: &mut Frame<'_>, app: &App) {
    let Some(menu) = app.context_menu() else {
        return;
    };
    let area = context_menu_rect(frame.area(), menu.anchor);
    frame.render_widget(Clear, area);
    let block = panel_block(" Acciones ", true);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let lines = MENU_LABELS
        .iter()
        .take(usize::from(inner.height))
        .enumerate()
        .map(|(index, label)| {
            let color = if !menu_item_enabled(index, app) {
                MUTED
            } else {
                Color::White
            };
            let style = Style::default()
                .fg(color)
                .bg(if index == menu.selected_item {
                    SELECTED_BG
                } else {
                    Color::Reset
                });
            Line::from(Span::styled(format!(" {label}"), style))
        })
        .collect::<Vec<_>>();
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Left), inner);
}

/// Returns the file-list entry index at a screen coordinate, accounting for
/// borders, the header, and the current scroll offset.
pub fn file_index_at(area: Rect, scroll: usize, row: u16, col: u16) -> Option<usize> {
    let [content, _, _] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let [list, _] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(content);
    let left = list.x.saturating_add(1);
    let right = list.x.saturating_add(list.width).saturating_sub(1);
    let top = list.y.saturating_add(1);
    let bottom = list.y.saturating_add(list.height).saturating_sub(1);
    if col < left || col >= right || row < top || row >= bottom {
        return None;
    }
    Some(scroll.saturating_add(usize::from(row - top)))
}

/// Returns the context menu item index at a screen coordinate, if any.
pub fn context_menu_item_at(area: Rect, anchor: (u16, u16), row: u16, col: u16) -> Option<usize> {
    let menu = context_menu_rect(area, anchor);
    if row <= menu.y
        || row >= menu.y.saturating_add(menu.height).saturating_sub(1)
        || col <= menu.x
        || col >= menu.x.saturating_add(menu.width).saturating_sub(1)
    {
        return None;
    }
    let index = usize::from(row - menu.y - 1);
    (index < 8).then_some(index)
}

#[test]
fn waifu_hit_area_tracks_terminal_sizes() {
    for (width, height) in [(80, 24), (120, 40), (200, 60)] {
        let area = waifu_rect(Rect::new(0, 0, width, height));
        assert!(area.width > 0 && area.height > 0);
        assert!(rect_contains(area, area.x, area.y));
        assert!(!rect_contains(
            area,
            area.x.saturating_add(area.width),
            area.y
        ));
    }
}

#[test]
fn move_destination_hit_testing_handles_small_modal_rows() {
    let area = Rect::new(0, 0, 10, 5);
    assert_eq!(move_destination_index_at(area, 0, 4), None);
    assert_eq!(move_destination_index_at(area, 4, 4), None);
}

#[test]
fn short_terminal_gives_remaining_rows_to_widgets() {
    let area = Rect::new(0, 0, 40, 8);
    let [waifu, widgets] = RightPanelLayout::new(area).areas(area);
    assert_eq!(waifu.height, 2);
    assert_eq!(widgets.height, 6);
}

#[test]
fn file_hit_testing_accounts_for_borders_header_and_scroll() {
    let area = Rect::new(0, 0, 80, 24);
    assert_eq!(file_index_at(area, 10, 2, 2), Some(11));
    assert_eq!(file_index_at(area, 10, 0, 2), None);
    assert_eq!(file_index_at(area, 10, 2, 0), None);
    assert_eq!(file_index_at(area, 10, 22, 2), None);
    assert_eq!(file_index_at(area, 10, 2, 41), None);
}

#[test]
fn context_menu_clamps_to_small_and_bottom_right_areas() {
    let area = Rect::new(0, 0, 80, 24);
    assert_eq!(context_menu_rect(area, (79, 23)), Rect::new(60, 12, 20, 12));
    assert_eq!(
        context_menu_rect(Rect::new(0, 0, 8, 5), (7, 4)),
        Rect::new(0, 0, 8, 5)
    );
    assert_eq!(context_menu_item_at(area, (79, 23), 13, 61), Some(0));
    assert_eq!(context_menu_item_at(area, (79, 23), 12, 60), None);
}

#[test]
fn paste_is_disabled_without_internal_clipboard() {
    let app = App::new(std::env::temp_dir(), None).expect("temp dir is readable");
    assert!(!menu_item_enabled(3, &app));
}

#[test]
fn menu_actions_map_to_existing_keyboard_actions() {
    assert_eq!(menu_action(0), Some(MenuAction::Open));
    assert_eq!(menu_action(4), Some(MenuAction::Rename));
    assert_eq!(menu_action(7), Some(MenuAction::Cancel));
    assert_eq!(menu_action(8), None);
}

/// Composition point for widgets in the right-side panel.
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

/// Creates a consistently styled panel block with the requested focus state.
fn panel_block(title: &str, focused: bool) -> Block<'static> {
    let border = if focused { ACCENT } else { BORDER };
    Block::default()
        .title(title.to_string())
        .title_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border))
}

/// Renders the selected file's image, text, or directory preview.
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

/// Formats a path relative to the user's home directory when possible.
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

/// Truncates a string in the middle to fit a display width, preserving both ends.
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

    let remaining = max_width - 1; // Reserve one cell for the ellipsis.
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

/// Returns the text style for a file-list entry.
fn entry_style(name: &str, app: &App) -> Style {
    let color = if name.starts_with('.') && app.show_hidden() {
        Color::DarkGray
    } else {
        Color::Rgb(220, 218, 210)
    };

    Style::default().fg(color)
}

/// Returns an emoji and its color, measuring the complete Unicode sequence width.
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

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn right_panel_respects_height_limits_at_common_terminal_sizes() {
        for (width, height) in [(80, 24), (120, 40), (200, 60)] {
            let right = Rect::new(0, 0, width, height - 2);
            let [waifu, widgets] = RightPanelLayout::new(right).areas(right);
            assert!(u32::from(waifu.height) * 100 >= u32::from(right.height) * 55);
            assert!(u32::from(waifu.height) * 100 <= u32::from(right.height) * 60);
            assert!(widgets.height >= WIDGETS_MIN_HEIGHT);
            assert_eq!(waifu.height + widgets.height, right.height);
        }
    }
}
