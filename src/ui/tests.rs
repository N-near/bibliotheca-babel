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
