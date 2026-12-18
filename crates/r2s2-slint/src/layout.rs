//! The pane width model.
//!
//! The app keeps a wanted width for the sidebar and for the article list.
//! The shown widths are the wanted widths within the limits of the window.

/// The limits and the defaults, in logical pixels.
pub struct PaneLayout;

impl PaneLayout {
    pub const VIEW_MIN: f32 = 290.0;
    pub const LIST_MIN: f32 = 180.0;
    pub const SIDEBAR_MIN: f32 = 180.0;
    pub const SPLITTER: f32 = 5.0;
    pub const DEFAULT_SIDEBAR: f32 = 220.0;
    pub const DEFAULT_LIST: f32 = 320.0;
    pub const WINDOW_MIN_HEIGHT: f32 = 400.0;
}

/// The smallest window width: the three pane minimums and the two splitters.
pub fn window_min_width() -> f32 {
    PaneLayout::VIEW_MIN + PaneLayout::LIST_MIN + PaneLayout::SIDEBAR_MIN + 2.0 * PaneLayout::SPLITTER
}

/// The size raised to the window minimum, each side on its own.
pub fn raise_to_minimum(width: f32, height: f32) -> (f32, f32) {
    (width.max(window_min_width()), height.max(PaneLayout::WINDOW_MIN_HEIGHT))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Sidebar,
    List,
}

impl Side {
    pub fn from_index(index: i32) -> Self {
        if index == 0 { Side::Sidebar } else { Side::List }
    }
}

/// The width that the sidebar and the list can share.
/// A hidden sidebar has one splitter fewer.
fn room(window_width: f32, sidebar_visible: bool) -> f32 {
    let splitters = if sidebar_visible { 2.0 } else { 1.0 };
    window_width - splitters * PaneLayout::SPLITTER - PaneLayout::VIEW_MIN
}

/// The widths of the sidebar and the list that the window shows.
/// The list shrinks first, then the sidebar.
/// A hidden sidebar takes 0.
pub fn shown(
    wanted_sidebar: f32,
    wanted_list: f32,
    window_width: f32,
    sidebar_visible: bool,
) -> (f32, f32) {
    let room = room(window_width, sidebar_visible);
    let sidebar = if sidebar_visible { wanted_sidebar.max(PaneLayout::SIDEBAR_MIN) } else { 0.0 };
    let list = wanted_list
        .max(PaneLayout::LIST_MIN)
        .min((room - sidebar).max(PaneLayout::LIST_MIN));
    let sidebar = if sidebar_visible {
        sidebar.min((room - list).max(PaneLayout::SIDEBAR_MIN))
    } else {
        0.0
    };
    (sidebar, list)
}

/// The wanted widths after a splitter moves by `delta`.
/// The move starts from the shown widths and stops at a limit on either side.
/// The wanted width of each shown pane becomes its shown width.
/// A hidden sidebar keeps `wanted_sidebar`.
pub fn moved(
    side: Side,
    wanted_sidebar: f32,
    shown: (f32, f32),
    delta: f32,
    window_width: f32,
    sidebar_visible: bool,
) -> (f32, f32) {
    let room = room(window_width, sidebar_visible);
    let (shown_sidebar, shown_list) = shown;
    let kept_sidebar = if sidebar_visible { shown_sidebar } else { wanted_sidebar };
    match side {
        Side::Sidebar if sidebar_visible => {
            let max = (room - shown_list).max(PaneLayout::SIDEBAR_MIN);
            ((shown_sidebar + delta).clamp(PaneLayout::SIDEBAR_MIN, max), shown_list)
        }
        Side::Sidebar => (wanted_sidebar, shown_list),
        Side::List => {
            let other = if sidebar_visible { shown_sidebar } else { 0.0 };
            let max = (room - other).max(PaneLayout::LIST_MIN);
            (kept_sidebar, (shown_list + delta).clamp(PaneLayout::LIST_MIN, max))
        }
    }
}

/// The wanted widths that Reset Pane Widths sets.
pub fn reset() -> (f32, f32) {
    (PaneLayout::DEFAULT_SIDEBAR, PaneLayout::DEFAULT_LIST)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visible(sidebar: f32, list: f32, window: f32) -> (f32, f32) {
        shown(sidebar, list, window, true)
    }

    #[test]
    fn a_wide_window_shows_the_wanted_widths() {
        assert_eq!(visible(220.0, 320.0, 1100.0), (220.0, 320.0));
        assert_eq!(visible(300.0, 400.0, 1100.0), (300.0, 400.0));
    }

    #[test]
    fn the_minimum_window_shows_the_minimum_sidebar_and_list() {
        assert_eq!(visible(220.0, 320.0, 660.0), (180.0, 180.0));
    }

    #[test]
    fn the_list_shrinks_before_the_sidebar() {
        assert_eq!(visible(220.0, 320.0, 720.0), (220.0, 200.0));
        assert_eq!(visible(220.0, 320.0, 700.0), (220.0, 180.0));
        assert_eq!(visible(220.0, 320.0, 710.0), (220.0, 190.0));
    }

    #[test]
    fn the_sidebar_shrinks_after_the_list_is_at_its_minimum() {
        assert_eq!(visible(220.0, 320.0, 670.0), (190.0, 180.0));
    }

    #[test]
    fn the_panes_grow_back_toward_the_wanted_widths() {
        let widths: Vec<_> =
            [660.0, 720.0, 820.0, 920.0, 1120.0].map(|w| visible(220.0, 320.0, w)).to_vec();
        assert_eq!(
            widths,
            [(180.0, 180.0), (220.0, 200.0), (220.0, 300.0), (220.0, 320.0), (220.0, 320.0)]
        );
    }

    #[test]
    fn wanted_widths_below_the_minimums_are_raised() {
        assert_eq!(visible(10.0, 20.0, 1100.0), (180.0, 180.0));
    }

    #[test]
    fn the_view_keeps_its_minimum_width() {
        for window in [660.0, 670.0, 720.0, 900.0, 1100.0] {
            let (sidebar, list) = visible(500.0, 500.0, window);
            let view = window - sidebar - list - 2.0 * PaneLayout::SPLITTER;
            assert!(view >= PaneLayout::VIEW_MIN, "window {window}: view {view}");
        }
    }

    #[test]
    fn a_hidden_sidebar_takes_nothing_and_has_one_splitter_fewer() {
        assert_eq!(shown(220.0, 320.0, 1100.0, false), (0.0, 320.0));
        assert_eq!(shown(220.0, 320.0, 660.0, false), (0.0, 320.0));
        assert_eq!(shown(220.0, 500.0, 660.0, false), (0.0, 365.0));
    }

    #[test]
    fn a_move_starts_from_the_shown_width() {
        let at_720 = visible(300.0, 320.0, 720.0);
        assert_eq!(at_720, (240.0, 180.0));
        let moved = moved(Side::Sidebar, 300.0, at_720, -30.0, 720.0, true);
        assert_eq!(moved, (210.0, 180.0));
    }

    #[test]
    fn a_move_stops_at_the_minimum_of_its_pane() {
        assert_eq!(moved(Side::Sidebar, 220.0, (220.0, 320.0), -500.0, 1100.0, true), (180.0, 320.0));
        assert_eq!(moved(Side::List, 220.0, (220.0, 320.0), -500.0, 1100.0, true), (220.0, 180.0));
    }

    #[test]
    fn a_move_stops_where_the_view_would_get_too_small() {
        assert_eq!(moved(Side::Sidebar, 220.0, (220.0, 320.0), 900.0, 1100.0, true), (480.0, 320.0));
        assert_eq!(moved(Side::List, 220.0, (220.0, 320.0), 900.0, 1100.0, true), (220.0, 580.0));
    }

    #[test]
    fn a_move_does_not_change_the_other_shown_pane() {
        let at_720 = visible(220.0, 320.0, 720.0);
        assert_eq!(at_720, (220.0, 200.0));
        let (sidebar, list) = moved(Side::Sidebar, 220.0, at_720, -40.0, 720.0, true);
        assert_eq!((sidebar, list), (180.0, 200.0));
        assert_eq!(visible(sidebar, list, 720.0), (180.0, 200.0));
        let (sidebar, list) = moved(Side::List, 220.0, at_720, -10.0, 720.0, true);
        assert_eq!((sidebar, list), (220.0, 190.0));
        assert_eq!(visible(sidebar, list, 720.0), (220.0, 190.0));
    }

    #[test]
    fn a_move_at_the_minimum_window_cannot_grow_a_pane() {
        let min = visible(220.0, 320.0, 660.0);
        assert_eq!(moved(Side::Sidebar, 220.0, min, 50.0, 660.0, true), (180.0, 180.0));
        assert_eq!(moved(Side::List, 220.0, min, 50.0, 660.0, true), (180.0, 180.0));
    }

    #[test]
    fn a_move_with_a_hidden_sidebar_keeps_its_wanted_width() {
        let hidden = shown(260.0, 320.0, 1100.0, false);
        assert_eq!(moved(Side::List, 260.0, hidden, 30.0, 1100.0, false), (260.0, 350.0));
        assert_eq!(moved(Side::List, 260.0, hidden, 900.0, 1100.0, false), (260.0, 805.0));
        assert_eq!(moved(Side::Sidebar, 260.0, hidden, 30.0, 1100.0, false), (260.0, 320.0));
    }

    #[test]
    fn reset_gives_the_defaults_and_keeps_the_sidebar_state() {
        let (sidebar, list) = reset();
        assert_eq!((sidebar, list), (220.0, 320.0));
        assert_eq!(shown(sidebar, list, 1100.0, true), (220.0, 320.0));
        assert_eq!(shown(sidebar, list, 1100.0, false), (0.0, 320.0));
    }

    #[test]
    fn the_window_minimum_width_is_the_sum_of_the_limits() {
        assert_eq!(window_min_width(), 660.0);
    }

    #[test]
    fn a_size_below_the_minimum_is_raised_each_side_on_its_own() {
        assert_eq!(raise_to_minimum(500.0, 300.0), (660.0, 400.0));
        assert_eq!(raise_to_minimum(500.0, 900.0), (660.0, 900.0));
        assert_eq!(raise_to_minimum(1200.0, 300.0), (1200.0, 400.0));
        assert_eq!(raise_to_minimum(1100.0, 700.0), (1100.0, 700.0));
    }

    #[test]
    fn the_side_comes_from_the_splitter_index() {
        assert_eq!(Side::from_index(0), Side::Sidebar);
        assert_eq!(Side::from_index(1), Side::List);
    }
}
