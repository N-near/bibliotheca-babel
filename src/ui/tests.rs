use super::*;
use std::io::Cursor;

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

#[test]
fn text_preview_reader_stops_at_the_byte_limit() {
    let bytes = vec![b'x'; MAX_TEXT_PREVIEW_BYTES + 100];
    let preview = read_text_preview(Cursor::new(bytes)).expect("preview bytes should be readable");
    assert_eq!(preview.len(), MAX_TEXT_PREVIEW_BYTES);
}

#[test]
fn text_preview_reader_keeps_a_small_file_complete() {
    let contents = b"first line\nsecond line";
    let preview =
        read_text_preview(Cursor::new(contents)).expect("preview bytes should be readable");
    assert_eq!(preview, "first line\nsecond line");
}
