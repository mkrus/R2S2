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
    use slint::platform::Key::{Control, Shift};
    if shift {
        press_modified(window, key, &[Control, Shift]);
    } else {
        press_modified(window, key, &[Control]);
    }
}

/// Types a key while Control and Alt are down.
pub fn press_control_alt(window: &AppWindow, key: &str) {
    press_modified(window, key, &[slint::platform::Key::Control, slint::platform::Key::Alt]);
}

fn press_modified(window: &AppWindow, key: &str, modifiers: &[slint::platform::Key]) {
    use slint::platform::WindowEvent;
    let event = |pressed: bool, text: slint::SharedString| {
        window.window().dispatch_event(if pressed {
            WindowEvent::KeyPressed { text }
        } else {
            WindowEvent::KeyReleased { text }
        });
    };
    for modifier in modifiers {
        event(true, (*modifier).into());
    }
    press_key(window, key);
    for modifier in modifiers.iter().rev() {
        event(false, (*modifier).into());
    }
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

    fn splitters(window: &AppWindow) -> Vec<ElementHandle> {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_type_name("Splitter")
            .find_all()
    }

    /// The shown splitter with this label.
    /// A hidden splitter is not found.
    fn splitter(window: &AppWindow, label: &str) -> Option<ElementHandle> {
        splitters(window).into_iter().find(|s| s.accessible_label().as_deref() == Some(label))
    }

    fn list_splitter(window: &AppWindow) -> ElementHandle {
        splitter(window, "Resize article list").expect("the list splitter shows")
    }

    /// Gives the keyboard focus to a splitter, with a click that does not move it.
    fn focus_splitter(window: &AppWindow, index: usize) {
        click(&splitters(window)[index]);
    }

    fn property(element: &ElementHandle, name: &str) -> String {
        element.testable_property_value(name).unwrap_or_else(|| panic!("no property {name}")).into()
    }

    fn hex(color: slint::Color) -> String {
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            color.red(),
            color.green(),
            color.blue(),
            color.alpha()
        )
    }

    fn focus_mark(window: &AppWindow) -> String {
        hex(window.global::<crate::Sel>().get_focus())
    }

    #[test]
    fn the_arrow_keys_move_a_focused_splitter_by_16_pixels() {
        use slint::platform::Key;
        let window = new_window();
        show(&window);

        focus_splitter(&window, 0);
        press_key(&window, Key::RightArrow);
        assert_eq!(wanted(&window), (236.0, 320.0));
        assert_eq!(shown(&window), (236.0, 320.0));
        press_key(&window, Key::LeftArrow);
        press_key(&window, Key::LeftArrow);
        assert_eq!(wanted(&window), (204.0, 320.0));

        focus_splitter(&window, 1);
        press_key(&window, Key::RightArrow);
        assert_eq!(wanted(&window), (204.0, 336.0));
        press_key(&window, Key::LeftArrow);
        press_key(&window, Key::LeftArrow);
        assert_eq!(wanted(&window), (204.0, 304.0));
    }

    #[test]
    fn the_arrow_keys_move_from_the_shown_width() {
        use slint::platform::Key;
        let window = new_window();
        show(&window);
        resize(&window, 700);
        assert_eq!(shown(&window), (220.0, 180.0));

        focus_splitter(&window, 0);
        press_key(&window, Key::LeftArrow);

        assert_eq!(wanted(&window), (204.0, 180.0));
    }

    #[test]
    fn the_arrow_keys_stop_at_the_limits() {
        use slint::platform::Key;
        let window = new_window();
        show(&window);
        resize(&window, 700);

        focus_splitter(&window, 0);
        press_key(&window, Key::RightArrow);
        assert_eq!(wanted(&window), (220.0, 180.0));

        focus_splitter(&window, 1);
        press_key(&window, Key::RightArrow);
        assert_eq!(wanted(&window), (220.0, 180.0));
        for _ in 0..3 {
            press_key(&window, Key::LeftArrow);
        }
        assert_eq!(wanted(&window), (220.0, 160.0));

        focus_splitter(&window, 0);
        for _ in 0..10 {
            press_key(&window, Key::LeftArrow);
        }
        assert_eq!(wanted(&window), (140.0, 160.0));
    }

    #[test]
    fn the_arrow_keys_on_a_splitter_do_not_move_the_pane_focus() {
        use slint::platform::Key;
        let window = new_window();
        show(&window);
        window.set_focused_panel(0);
        focus_splitter(&window, 1);

        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 0);
        window.set_focused_panel(1);
        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 1);
    }

    #[test]
    fn the_arrow_keys_move_the_pane_focus_when_no_splitter_has_focus() {
        use slint::platform::Key;
        let window = new_window();
        show(&window);

        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 0);
        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(wanted(&window), (220.0, 320.0));
    }

    #[test]
    fn a_focused_pane_shows_the_focus_mark() {
        let window = new_window();
        show(&window);
        let mark = |name: &str| property(&find_by_type(&window, name), "focus-mark");

        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(mark("FeedList"), "#00000000");
        assert_eq!(mark("ArticleList"), focus_mark(&window));

        window.set_focused_panel(0);
        assert_eq!(mark("FeedList"), focus_mark(&window));
        assert_eq!(mark("ArticleList"), "#00000000");
    }

    fn find_by_type(window: &AppWindow, type_name: &str) -> ElementHandle {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_type_name(type_name)
            .find_first()
            .unwrap_or_else(|| panic!("no element of type {type_name}"))
    }

    #[test]
    fn a_focused_splitter_shows_the_focus_mark_and_the_other_shows_the_plain_line() {
        let window = new_window();
        show(&window);
        let all = splitters(&window);
        for splitter in &all {
            assert_eq!(property(splitter, "line-width"), "1");
            assert_ne!(property(splitter, "line-color"), focus_mark(&window));
            let color = property(splitter, "line-color");
            let alpha = u8::from_str_radix(&color[7..9], 16).unwrap();
            assert!((127..=128).contains(&alpha), "alpha {alpha} of {color}");
        }

        focus_splitter(&window, 1);

        assert_eq!(property(&all[1], "line-width"), "3");
        assert_eq!(property(&all[1], "line-color"), focus_mark(&window));
        assert_eq!(property(&all[0], "line-width"), "1");
        assert_ne!(property(&all[0], "line-color"), focus_mark(&window));
    }

    #[test]
    fn a_splitter_has_the_slider_role_with_its_label_value_and_bounds() {
        use i_slint_backend_testing::AccessibleRole;
        let window = new_window();
        show(&window);
        let all = splitters(&window);

        let role: Vec<_> = all.iter().map(|s| s.accessible_role()).collect();
        assert_eq!(role, [Some(AccessibleRole::Slider); 2]);
        let label: Vec<_> = all.iter().map(|s| s.accessible_label().unwrap().to_string()).collect();
        assert_eq!(label, ["Resize sidebar", "Resize article list"]);
        let value: Vec<_> = all.iter().map(|s| s.accessible_value().unwrap().to_string()).collect();
        assert_eq!(value, ["220", "320"]);
        let min: Vec<_> = all.iter().map(|s| s.accessible_value_minimum()).collect();
        assert_eq!(min, [Some(140.0), Some(160.0)]);
        let max: Vec<_> = all.iter().map(|s| s.accessible_value_maximum()).collect();
        assert_eq!(max, [Some(480.0), Some(580.0)]);

        resize(&window, 700);
        let max: Vec<_> = all.iter().map(|s| s.accessible_value_maximum()).collect();
        assert_eq!(max, [Some(220.0), Some(180.0)]);
        let value: Vec<_> = all.iter().map(|s| s.accessible_value().unwrap().to_string()).collect();
        assert_eq!(value, ["220", "180"]);
    }

    #[test]
    fn the_increment_and_decrement_actions_move_a_splitter_by_16_pixels() {
        let window = new_window();
        show(&window);
        let all = splitters(&window);

        all[0].invoke_accessible_increment_action();
        assert_eq!(wanted(&window), (236.0, 320.0));
        all[1].invoke_accessible_decrement_action();
        assert_eq!(wanted(&window), (236.0, 304.0));
        assert_eq!(all[0].accessible_value().unwrap(), "236");
        assert_eq!(all[1].accessible_value().unwrap(), "304");
    }

    #[test]
    fn n_l_j_and_k_reach_the_key_scope_from_a_focused_splitter() {
        let window = new_window();
        let enabled = crate::ActionState { enabled: true, reason: "".into() };
        window.set_next_unread_action(enabled.clone());
        window.set_mark_all_read_action(enabled);
        let calls = Rc::new(RefCell::new(Vec::new()));
        window.on_next_unread({
            let calls = calls.clone();
            move || calls.borrow_mut().push("next unread")
        });
        window.on_mark_all_read({
            let calls = calls.clone();
            move || calls.borrow_mut().push("mark all read")
        });
        window.on_navigate_article({
            let calls = calls.clone();
            move |delta| calls.borrow_mut().push(if delta > 0 { "down" } else { "up" })
        });
        show(&window);
        focus_splitter(&window, 0);

        for key in ["n", "l", "j", "k"] {
            press_key(&window, key);
        }

        assert_eq!(*calls.borrow(), ["next unread", "mark all read", "down", "up"]);
        assert_eq!(property(&splitters(&window)[0], "line-width"), "3");
    }

    /// Names what has the keyboard focus: the pane scope, a splitter, or neither.
    fn focus_holder(window: &AppWindow) -> &'static str {
        let root = i_slint_backend_testing::ElementRoot::root_element(window);
        let splitter_focused = |label| {
            splitter(window, label).is_some_and(|s| property(&s, "line-width") == "3")
        };
        let focused = (
            property(&root, "pane-scope-focused") == "true",
            splitter_focused("Resize sidebar"),
            splitter_focused("Resize article list"),
        );
        match focused {
            (true, false, false) => "panes",
            (false, true, false) => "sidebar splitter",
            (false, false, true) => "list splitter",
            (false, false, false) => "none",
            other => panic!("more than one focus holder: {other:?}"),
        }
    }

    fn tab(window: &AppWindow, backwards: bool) {
        use slint::platform::{Key, WindowEvent};
        if backwards {
            window.window().dispatch_event(WindowEvent::KeyPressed { text: Key::Shift.into() });
        }
        press_key(window, Key::Tab);
        if backwards {
            window.window().dispatch_event(WindowEvent::KeyReleased { text: Key::Shift.into() });
        }
    }

    #[test]
    fn tab_walks_the_pane_scope_then_the_splitters_and_shift_tab_walks_back() {
        let window = new_window();
        show(&window);
        assert_eq!(focus_holder(&window), "none");

        let mut forward = Vec::new();
        for _ in 0..3 {
            tab(&window, false);
            forward.push(focus_holder(&window));
        }
        assert_eq!(forward, ["panes", "sidebar splitter", "list splitter"]);

        let mut backward = Vec::new();
        for _ in 0..2 {
            tab(&window, true);
            backward.push(focus_holder(&window));
        }
        assert_eq!(backward, ["sidebar splitter", "panes"]);

        tab(&window, true);
        assert_eq!(focus_holder(&window), "list splitter", "the key scope is no Tab stop");
    }

    #[test]
    fn a_click_on_a_pane_takes_the_focus_from_a_splitter() {
        let window = new_window();
        show(&window);
        focus_splitter(&window, 0);
        assert_eq!(focus_holder(&window), "sidebar splitter");

        click(&find_by_type(&window, "ArticleList"));

        assert_eq!(focus_holder(&window), "panes");
        assert_eq!(property(&splitters(&window)[0], "line-width"), "1");
        let mark = property(&find_by_type(&window, "ArticleList"), "focus-mark");
        assert_eq!(mark, focus_mark(&window));
    }

    fn hide_sidebar(window: &AppWindow) {
        click_menu_item(window, "View", "Hide Sidebar");
    }

    #[test]
    fn the_view_item_hides_and_shows_the_sidebar() {
        let window = new_window();
        show(&window);
        assert!(window.get_sidebar_visible());

        hide_sidebar(&window);
        assert!(!window.get_sidebar_visible());
        assert_eq!(shown(&window), (0.0, 320.0));
        assert_eq!(wanted(&window), (220.0, 320.0));

        click_menu_item(&window, "View", "Show Sidebar");
        assert!(window.get_sidebar_visible());
        assert_eq!(shown(&window), (220.0, 320.0));
    }

    #[test]
    fn control_alt_s_hides_and_shows_the_sidebar() {
        let window = new_window();
        show(&window);

        press_control_alt(&window, "s");
        assert!(!window.get_sidebar_visible());

        press_control_alt(&window, "s");
        assert!(window.get_sidebar_visible());
    }

    #[test]
    fn the_sidebar_item_names_the_action_and_has_no_check_mark() {
        let window = new_window();
        show(&window);
        let items = |window: &AppWindow| {
            open_menu(window, "View");
            let labels = i_slint_backend_testing::ElementQuery::from_root(window)
                .match_id("MenuItemBase::label")
                .find_all()
                .iter()
                .filter_map(|e| e.accessible_label())
                .map(|l| l.to_string())
                .collect::<Vec<_>>();
            close_menu(window);
            labels
        };
        assert_eq!(items(&window)[0], "Hide Sidebar");

        window.set_sidebar_visible(false);
        assert_eq!(items(&window)[0], "Show Sidebar");
        assert_eq!(items(&window).len(), 4);
    }

    #[test]
    fn a_hidden_sidebar_takes_no_width_and_keeps_its_wanted_width() {
        let window = new_window();
        show(&window);
        let view_width = || sizes_of(&window, "ArticleView")[0];
        assert_eq!(view_width(), 1100.0 - 220.0 - 320.0 - 10.0);

        hide_sidebar(&window);
        assert_eq!(view_width(), 1100.0 - 320.0 - 5.0);

        resize(&window, 600);
        assert_eq!(shown(&window), (0.0, 305.0));
        assert_eq!(view_width(), 290.0);
        resize(&window, 1100);

        click(&list_splitter(&window));
        press_key(&window, slint::platform::Key::RightArrow);
        assert_eq!(wanted(&window), (220.0, 336.0));
        click_menu_item(&window, "View", "Show Sidebar");
        assert_eq!(shown(&window), (220.0, 336.0));
    }

    #[test]
    fn a_hidden_sidebar_shows_no_list() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![source_row(4)])));
        show(&window);
        let rows = |window: &AppWindow| {
            i_slint_backend_testing::ElementQuery::from_root(window)
                .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
                .find_all()
                .len()
        };
        let lists = |window: &AppWindow| {
            i_slint_backend_testing::ElementQuery::from_root(window)
                .match_type_name("FeedList")
                .find_all()
                .len()
        };
        assert_eq!((rows(&window), lists(&window)), (1, 1));

        hide_sidebar(&window);

        assert_eq!((rows(&window), lists(&window)), (0, 0));
    }

    #[test]
    fn left_arrow_does_nothing_while_the_sidebar_is_hidden() {
        use slint::platform::Key;
        let window = new_window();
        show(&window);
        hide_sidebar(&window);
        assert_eq!(window.get_focused_panel(), 1);

        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 1);

        click_menu_item(&window, "View", "Show Sidebar");
        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 0);
    }

    #[test]
    fn hiding_the_sidebar_moves_the_focus_from_the_sidebar_to_the_article_list() {
        let window = new_window();
        show(&window);
        window.set_focused_panel(0);
        tab(&window, false);
        assert_eq!(focus_holder(&window), "panes");

        press_control_alt(&window, "s");

        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(focus_holder(&window), "panes");
    }

    #[test]
    fn hiding_the_sidebar_moves_the_focus_from_the_first_splitter_to_the_key_scope() {
        type Hide = fn(&AppWindow);
        let by_menu: Hide = hide_sidebar;
        let by_key: Hide = |window| press_control_alt(window, "s");
        for hide in [by_menu, by_key] {
            let window = new_window();
            show(&window);
            window.set_focused_panel(0);
            focus_splitter(&window, 0);
            assert_eq!(focus_holder(&window), "sidebar splitter");

            hide(&window);

            assert_eq!(window.get_focused_panel(), 1);
            assert_eq!(focus_holder(&window), "panes");
        }
    }

    #[test]
    fn hiding_the_sidebar_leaves_the_focus_elsewhere_where_it_is() {
        let window = new_window();
        show(&window);
        window.set_focused_panel(0);
        click(&list_splitter(&window));

        hide_sidebar(&window);

        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(focus_holder(&window), "list splitter");
    }

    #[test]
    fn showing_the_sidebar_changes_neither_the_pane_focus_nor_the_keyboard_focus() {
        let window = new_window();
        show(&window);
        hide_sidebar(&window);
        click(&list_splitter(&window));

        click_menu_item(&window, "View", "Show Sidebar");

        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(focus_holder(&window), "list splitter");
    }

    #[test]
    fn tab_skips_the_first_splitter_while_the_sidebar_is_hidden() {
        let window = new_window();
        show(&window);
        hide_sidebar(&window);

        let mut forward = Vec::new();
        for _ in 0..3 {
            tab(&window, false);
            forward.push(focus_holder(&window));
        }
        let mut backward = Vec::new();
        for _ in 0..3 {
            tab(&window, true);
            backward.push(focus_holder(&window));
        }
        assert_eq!(forward, ["panes", "list splitter", "panes"]);
        assert_eq!(backward, ["list splitter", "panes", "list splitter"]);
    }

    #[test]
    fn the_always_enabled_items_work_with_every_other_action_disabled() {
        let window = new_window();
        let runs = Rc::new(RefCell::new(Vec::new()));
        window.on_add_feed_menu({
            let runs = runs.clone();
            move || runs.borrow_mut().push("add feed")
        });
        window.on_import_opml({
            let runs = runs.clone();
            move || runs.borrow_mut().push("import opml")
        });
        window.on_quit({
            let runs = runs.clone();
            move || runs.borrow_mut().push("quit")
        });
        show(&window);
        window.set_sidebar_width(262.0);

        click_menu_item(&window, "File", "Add Feed…");
        click_menu_item(&window, "File", "Import OPML…");
        click_menu_item(&window, "File", "Quit");
        click_menu_item(&window, "View", "Reset Pane Widths");
        click_menu_item(&window, "View", "Hide Sidebar");

        assert_eq!(*runs.borrow(), ["add feed", "import opml", "quit"]);
        assert_eq!(wanted(&window), (220.0, 320.0));
        assert!(!window.get_sidebar_visible());
    }

    #[test]
    fn a_fresh_window_wants_the_default_widths() {
        use crate::layout::PaneLayout;
        let window = new_window();
        assert_eq!(wanted(&window), (PaneLayout::DEFAULT_SIDEBAR, PaneLayout::DEFAULT_LIST));
    }
}
