use ratatui::{
    style::{Color, Style},
    widgets::{Block, Borders, List, ListItem, ListState},
    Frame,
};

use crate::app::App;

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let items = app
        .entries()
        .iter()
        .map(|name| ListItem::new(name.as_str()))
        .collect::<Vec<_>>();
    let file_list = List::new(items)
        .block(
            Block::default()
                .title(format!(
                    " {} (q: salir, Backspace: atrás) ",
                    app.current_dir().display()
                ))
                .borders(Borders::ALL),
        )
        .highlight_style(Style::default().bg(Color::Blue).fg(Color::White))
        .highlight_symbol("> ");
    let mut state = ListState::default();
    if !app.entries().is_empty() {
        state.select(Some(app.selected()));
    }
    frame.render_stateful_widget(file_list, frame.area(), &mut state);
}
