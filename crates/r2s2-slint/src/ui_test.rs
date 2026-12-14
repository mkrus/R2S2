//! Helpers for tests that drive the real `AppWindow`.

use i_slint_backend_testing::ElementHandle;
use slint::ComponentHandle;
use slint::platform::PointerEventButton;

use crate::AppWindow;

thread_local! {
    static BACKEND_READY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Builds the real window under the testing backend, with no event loop.
/// The pane width model is connected, as in the app.
/// A test can build more than one window.
pub fn new_window() -> AppWindow {
    if !BACKEND_READY.replace(true) {
        i_slint_backend_testing::init_no_event_loop();
    }
    let window = AppWindow::new().expect("the window builds");
    crate::app::connect_layout(&window);
    window
}

/// Finds the first element with this id, such as `FeedList::main-area`.
pub fn find_by_id(window: &AppWindow, id: &str) -> ElementHandle {
    ElementHandle::find_by_element_id(window, id)
        .next()
        .unwrap_or_else(|| panic!("no element with id {id}"))
}

pub fn click(element: &ElementHandle) {
    element.mock_single_click(PointerEventButton::Left);
}

/// Shows the window at its usual size, and makes it the active window.
pub fn show(window: &AppWindow) {
    window.window().set_size(slint::PhysicalSize::new(1100, 700));
    window.show().unwrap();
    window.window().dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(true));
}

/// Types a key that has no modifier, and releases it.
pub fn press_key(window: &AppWindow, key: impl Into<slint::SharedString>) {
    let key = key.into();
    for event in [
        slint::platform::WindowEvent::KeyPressed { text: key.clone() },
        slint::platform::WindowEvent::KeyReleased { text: key },
    ] {
        window.window().dispatch_event(event);
    }
}

/// Types a key while Control is down, and Shift too when `shift` is true.
pub fn press_chord(window: &AppWindow, key: &str, shift: bool) {
    use slint::platform::{Key, WindowEvent};
    let event = |pressed: bool, text: slint::SharedString| {
        window.window().dispatch_event(if pressed {
            WindowEvent::KeyPressed { text }
        } else {
            WindowEvent::KeyReleased { text }
        });
    };
    event(true, Key::Control.into());
    if shift {
        event(true, Key::Shift.into());
    }
    press_key(window, key);
    if shift {
        event(false, Key::Shift.into());
    }
    event(false, Key::Control.into());
}

/// Closes the menu that is open, if there is one.
pub fn close_menu(window: &AppWindow) {
    press_key(window, slint::platform::Key::Escape);
}

/// Opens a menu of the shown window by its title.
pub fn open_menu(window: &AppWindow, menu: &str) {
    close_menu(window);
    click(&menu_entry(window, menu));
}

fn menu_entry(window: &AppWindow, text: &str) -> ElementHandle {
    i_slint_backend_testing::ElementQuery::from_root(window)
        .match_accessible_label(text)
        .find_first()
        .unwrap_or_else(|| panic!("no menu entry {text}"))
}

/// Opens a menu of the shown window by its title, and clicks one of its items.
/// A disabled item takes the click and does nothing.
pub fn click_menu_item(window: &AppWindow, menu: &str, item: &str) {
    open_menu(window, menu);
    click(&menu_entry(window, item));
    close_menu(window);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FeedListItem, SidebarKind};
    use slint::{ModelRc, VecModel};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    #[test]
    fn click_on_a_sidebar_feed_row_selects_the_feed() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![FeedListItem {
            kind: SidebarKind::Feed,
            id: 7,
            source_id: 1,
            title: "Example".into(),
            unread_count: 0,
            is_expanded: false,
            indent: 0,
        }])));
        let selected = Rc::new(Cell::new(-1));
        window.on_feed_selected({
            let selected = selected.clone();
            move |id| selected.set(id)
        });
        window.window().set_size(slint::PhysicalSize::new(1100, 700));
        window.show().unwrap();

        click(&find_by_id(&window, "FeedList::main-area"));

        assert_eq!(selected.get(), 7);
    }

    #[test]
    fn only_the_selected_unfiled_row_looks_selected() {
        let window = new_window();
        let unfiled = |source_id| FeedListItem {
            kind: SidebarKind::Folder,
            id: -1,
            source_id,
            title: "Unfiled".into(),
            unread_count: 0,
            is_expanded: true,
            indent: 1,
        };
        window.set_feed_items(ModelRc::new(VecModel::from(vec![unfiled(1), unfiled(2)])));
        window.set_selected_folder_id(-1);
        window.set_selected_folder_source_id(2);
        window.window().set_size(slint::PhysicalSize::new(1100, 700));
        window.show().unwrap();

        let selected: Vec<_> = i_slint_backend_testing::ElementQuery::from_root(&window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
            .find_all()
            .iter()
            .map(|row| row.accessible_item_selected())
            .collect();
        assert_eq!(selected, [Some(false), Some(true)]);
    }

    fn source_row(id: i32) -> FeedListItem {
        FeedListItem {
            kind: SidebarKind::Source,
            id,
            source_id: id,
            title: "Source".into(),
            unread_count: 0,
            is_expanded: true,
            indent: 0,
        }
    }

    type Calls = Rc<RefCell<Vec<(&'static str, i32)>>>;

    /// Shows a window with one source row, and records its callbacks as "selected" and "toggled".
    fn window_with_a_source_row() -> (AppWindow, Calls) {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![source_row(4)])));
        let calls = Rc::new(RefCell::new(Vec::new()));
        window.on_source_selected({
            let calls = calls.clone();
            move |id| calls.borrow_mut().push(("selected", id))
        });
        window.on_source_toggled({
            let calls = calls.clone();
            move |id| calls.borrow_mut().push(("toggled", id))
        });
        window.window().set_size(slint::PhysicalSize::new(1100, 700));
        window.show().unwrap();
        (window, calls)
    }

    #[test]
    fn click_on_a_source_row_selects_and_toggles_it() {
        let (window, calls) = window_with_a_source_row();

        click(&find_by_id(&window, "FeedList::main-area"));

        assert_eq!(*calls.borrow(), [("selected", 4), ("toggled", 4)]);
    }

    #[test]
    fn click_on_the_chevron_of_a_source_row_only_toggles_it() {
        let (window, calls) = window_with_a_source_row();

        click(&find_by_id(&window, "FeedList::chevron"));

        assert_eq!(*calls.borrow(), [("toggled", 4)]);
    }

    #[test]
    fn a_selected_source_row_is_selectable_and_looks_selected() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![source_row(4), source_row(5)])));
        window.set_selected_source_id(5);
        window.window().set_size(slint::PhysicalSize::new(1100, 700));
        window.show().unwrap();

        let rows = i_slint_backend_testing::ElementQuery::from_root(&window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
            .find_all();
        let selectable: Vec<_> = rows.iter().map(|row| row.accessible_item_selectable()).collect();
        let selected: Vec<_> = rows.iter().map(|row| row.accessible_item_selected()).collect();
        assert_eq!(selectable, [Some(true), Some(true)]);
        assert_eq!(selected, [Some(false), Some(true)]);
    }

    /// Right-clicks the one sidebar row, and clicks "Rename Folder…" in its menu.
    /// Returns the folder ids that the window was asked to rename.
    fn rename_from_the_context_menu(folder_id: i32) -> Vec<i32> {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![FeedListItem {
            kind: SidebarKind::Folder,
            id: folder_id,
            source_id: 1,
            title: "Folder".into(),
            unread_count: 0,
            is_expanded: true,
            indent: 0,
        }])));
        let asked = Rc::new(RefCell::new(Vec::new()));
        window.on_rename_folder({
            let asked = asked.clone();
            move |id, _| asked.borrow_mut().push(id)
        });
        show(&window);

        find_by_id(&window, "FeedList::main-area").mock_single_click(PointerEventButton::Right);
        click(
            &i_slint_backend_testing::ElementQuery::from_root(&window)
                .match_accessible_label("Rename Folder…")
                .find_first()
                .expect("the context menu opens"),
        );

        asked.borrow().clone()
    }

    #[test]
    fn the_context_menu_renames_a_real_folder() {
        assert_eq!(rename_from_the_context_menu(5), [5]);
    }

    #[test]
    fn the_rename_item_of_the_unfiled_folder_is_disabled() {
        assert_eq!(rename_from_the_context_menu(-1), Vec::<i32>::new());
    }

    fn resize(window: &AppWindow, width: u32) {
        window.window().set_size(slint::PhysicalSize::new(width, 700));
    }

    fn shown(window: &AppWindow) -> (f32, f32) {
        let widths = window.get_shown_pane_widths();
        (widths.sidebar, widths.list)
    }

    fn wanted(window: &AppWindow) -> (f32, f32) {
        (window.get_sidebar_width(), window.get_article_list_width())
    }

    #[test]
    fn the_shown_widths_follow_the_window_width() {
        let window = new_window();
        show(&window);
        assert_eq!(shown(&window), (220.0, 320.0));

        resize(&window, 600);
        assert_eq!(shown(&window), (140.0, 160.0));

        resize(&window, 700);
        assert_eq!(shown(&window), (220.0, 180.0));

        resize(&window, 1100);
        assert_eq!(shown(&window), (220.0, 320.0));
        assert_eq!(wanted(&window), (220.0, 320.0));
    }

    #[test]
    fn the_panes_take_the_shown_widths() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![source_row(4)])));
        show(&window);
        let row_width = || find_by_id(&window, "FeedList::main-area").size().width;
        let wide = row_width();

        resize(&window, 600);

        assert_eq!(wide - row_width(), 220.0 - 140.0);
    }

    /// Presses on a splitter, moves the pointer by `dx`, and releases it.
    fn drag(window: &AppWindow, from_x: f32, dx: f32) {
        use slint::platform::{PointerEventButton::Left, WindowEvent};
        let at = |x: f32| slint::LogicalPosition::new(x, 300.0);
        let w = window.window();
        w.dispatch_event(WindowEvent::PointerMoved { position: at(from_x) });
        w.dispatch_event(WindowEvent::PointerPressed { position: at(from_x), button: Left });
        w.dispatch_event(WindowEvent::PointerMoved { position: at(from_x + dx) });
        w.dispatch_event(WindowEvent::PointerReleased { position: at(from_x + dx), button: Left });
    }

    #[test]
    fn a_drag_moves_from_the_shown_width_and_keeps_the_other_pane() {
        let window = new_window();
        show(&window);
        resize(&window, 700);
        assert_eq!(shown(&window), (220.0, 180.0));

        drag(&window, 222.0, -40.0);

        assert_eq!(wanted(&window), (180.0, 180.0));
        assert_eq!(shown(&window), (180.0, 180.0));
    }

    #[test]
    fn a_drag_stops_at_the_limit_and_the_saved_widths_follow_what_was_shown() {
        let window = new_window();
        show(&window);
        resize(&window, 700);

        drag(&window, 222.0 + 5.0 + 180.0, 100.0);

        assert_eq!(wanted(&window), (220.0, 180.0));
        resize(&window, 1100);
        assert_eq!(shown(&window), (220.0, 180.0));
    }

    #[test]
    fn a_drag_cannot_go_below_the_minimum_width() {
        let window = new_window();
        show(&window);

        drag(&window, 222.0, -500.0);

        assert_eq!(wanted(&window), (140.0, 320.0));
    }

    fn sizes_of(window: &AppWindow, type_name: &str) -> Vec<f32> {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_type_name(type_name)
            .find_all()
            .iter()
            .map(|e| e.size().width)
            .collect()
    }

    #[test]
    fn at_the_minimum_window_width_the_view_and_the_splitters_match_the_layout_constants() {
        use crate::layout::PaneLayout;
        let window = new_window();
        show(&window);
        let minimum = window.get_minimum_window_width();
        window.window().set_size(slint::LogicalSize::new(minimum, 700.0));

        assert_eq!(sizes_of(&window, "ArticleView"), [PaneLayout::VIEW_MIN]);
        assert_eq!(sizes_of(&window, "Splitter"), [PaneLayout::SPLITTER; 2]);
    }

    #[test]
    fn a_drag_with_many_move_events_tracks_the_pointer() {
        use slint::platform::{PointerEventButton::Left, WindowEvent};
        let window = new_window();
        show(&window);
        resize(&window, 1100);
        let at = |x: f32| slint::LogicalPosition::new(x, 300.0);
        let w = window.window();
        w.dispatch_event(WindowEvent::PointerMoved { position: at(222.0) });
        w.dispatch_event(WindowEvent::PointerPressed { position: at(222.0), button: Left });
        let mut seen = Vec::new();
        for dx in [10.0, 20.0, 30.0, 40.0, 40.0] {
            w.dispatch_event(WindowEvent::PointerMoved { position: at(222.0 + dx) });
            seen.push(window.get_sidebar_width());
        }
        w.dispatch_event(WindowEvent::PointerReleased { position: at(262.0), button: Left });
        assert_eq!(seen, [230.0, 240.0, 250.0, 260.0, 260.0]);
    }

    #[test]
    fn a_fresh_window_wants_the_default_widths() {
        use crate::layout::PaneLayout;
        let window = new_window();
        assert_eq!(wanted(&window), (PaneLayout::DEFAULT_SIDEBAR, PaneLayout::DEFAULT_LIST));
    }
}
