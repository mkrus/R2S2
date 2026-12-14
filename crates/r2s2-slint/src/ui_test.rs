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

    fn sizes_of_height(window: &AppWindow, type_name: &str) -> Vec<f32> {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_type_name(type_name)
            .find_all()
            .iter()
            .map(|e| e.size().height)
            .collect()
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

    /// A toolbar button: the `ToolButton` and the std `Button` inside it.
    struct ToolBtn {
        tool: ElementHandle,
        button: ElementHandle,
    }

    impl ToolBtn {
        fn name(&self) -> String {
            self.button.accessible_label().unwrap().to_string()
        }

        fn focused(&self) -> bool {
            property(&self.tool, "focused") == "true"
        }

        fn tip(&self) -> Shown {
            let reason = property(&self.tool, "tooltip-reason");
            (property(&self.tool, "tooltip-name"), Some(reason).filter(|r| !r.is_empty()))
        }
    }

    /// The seven toolbar buttons, left to right.
    fn tool_buttons(window: &AppWindow) -> Vec<ToolBtn> {
        let query = i_slint_backend_testing::ElementQuery::from_root(window);
        let tools = query.match_type_name("ToolButton").find_all();
        let buttons = i_slint_backend_testing::ElementQuery::from_root(window)
            .match_id("ToolButton::button")
            .find_all();
        assert_eq!(tools.len(), buttons.len());
        tools.into_iter().zip(buttons).map(|(tool, button)| ToolBtn { tool, button }).collect()
    }

    fn tool_button(window: &AppWindow, name: &str) -> ToolBtn {
        tool_buttons(window)
            .into_iter()
            .find(|b| b.name() == name)
            .unwrap_or_else(|| panic!("no toolbar button {name}"))
    }

    /// Names what has the keyboard focus: a toolbar button by its name, the pane scope,
    /// a splitter, or nothing.
    fn focus_holder(window: &AppWindow) -> String {
        let root = i_slint_backend_testing::ElementRoot::root_element(window);
        let splitter_focused = |label| {
            splitter(window, label).is_some_and(|s| property(&s, "line-width") == "3")
        };
        let buttons: Vec<_> =
            tool_buttons(window).into_iter().filter(|b| b.focused()).map(|b| b.name()).collect();
        let focused = (
            buttons.as_slice(),
            property(&root, "pane-scope-focused") == "true",
            splitter_focused("Resize sidebar"),
            splitter_focused("Resize article list"),
        );
        match focused {
            ([], false, false, false) => "none".into(),
            ([name], false, false, false) => name.clone(),
            ([], true, false, false) => "panes".into(),
            ([], false, true, false) => "sidebar splitter".into(),
            ([], false, false, true) => "list splitter".into(),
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

    const TOOLBAR_ORDER: [&str; 7] = [
        "Sidebar",
        "Add Feed",
        "Refresh All",
        "Refresh Feed",
        "Next Unread",
        "Mark All Read",
        "Open in Browser",
    ];

    fn enable_every_action(window: &AppWindow) {
        let on = crate::ActionState { enabled: true, reason: "".into() };
        window.set_refresh_all_action(on.clone());
        window.set_refresh_feed_action(on.clone());
        window.set_next_unread_action(on.clone());
        window.set_mark_all_read_action(on.clone());
        window.set_open_in_browser_action(on);
    }

    /// Tabs `count` times, and names the focus holder after each.
    fn tab_through(window: &AppWindow, count: usize, backwards: bool) -> Vec<String> {
        (0..count)
            .map(|_| {
                tab(window, backwards);
                focus_holder(window)
            })
            .collect()
    }

    #[test]
    fn tab_walks_the_toolbar_then_the_pane_scope_then_the_splitters_and_shift_tab_walks_back() {
        let window = new_window();
        enable_every_action(&window);
        show(&window);
        assert_eq!(focus_holder(&window), "none");

        let forward = tab_through(&window, 10, false);
        let mut expected: Vec<_> = TOOLBAR_ORDER.to_vec();
        expected.extend(["panes", "sidebar splitter", "list splitter"]);
        assert_eq!(forward, expected);

        let backward = tab_through(&window, 9, true);
        let mut expected: Vec<_> = TOOLBAR_ORDER.iter().rev().copied().collect();
        expected.splice(0..0, ["sidebar splitter", "panes"]);
        expected.truncate(9);
        assert_eq!(backward, expected);
    }

    #[test]
    fn the_key_scope_is_no_tab_stop() {
        let window = new_window();
        enable_every_action(&window);
        show(&window);

        assert_eq!(tab_through(&window, 1, true), ["list splitter"]);
    }

    #[test]
    fn tab_skips_a_disabled_toolbar_button() {
        let window = new_window();
        show(&window);
        let off = crate::ActionState { enabled: false, reason: "".into() };
        let on = crate::ActionState { enabled: true, reason: "".into() };
        window.set_refresh_all_action(off.clone());
        window.set_refresh_feed_action(off);
        window.set_next_unread_action(on.clone());
        window.set_mark_all_read_action(on);
        window.set_open_in_browser_action(crate::ActionState { enabled: false, reason: "".into() });

        let forward = tab_through(&window, 6, false);

        assert_eq!(
            forward,
            ["Sidebar", "Add Feed", "Next Unread", "Mark All Read", "panes", "sidebar splitter"]
        );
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
        click(&find_by_type(&window, "ArticleList"));
        window.set_focused_panel(0);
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
        enable_every_action(&window);
        show(&window);
        hide_sidebar(&window);

        let forward = tab_through(&window, 9, false);
        let mut expected: Vec<_> = TOOLBAR_ORDER.to_vec();
        expected.extend(["panes", "list splitter"]);
        expected.truncate(9);
        assert_eq!(forward, expected);
        assert_eq!(tab_through(&window, 1, false), ["Sidebar"]);

        let backward = tab_through(&window, 3, true);
        assert_eq!(backward, ["list splitter", "panes", "Open in Browser"]);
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

    use crate::actions::{self, ActionInputs};
    use crate::ui_state::{self, UiState};
    use r2s2_core::model::Selection;

    fn idle_inputs() -> ActionInputs {
        ActionInputs {
            selection: Selection::None,
            sync_running: false,
            any_unread: false,
            selected_article: None,
            article_has_link: false,
        }
    }

    /// Sets the action states and the tooltips, as the app does.
    fn apply_inputs(window: &AppWindow, inputs: ActionInputs) {
        ui_state::apply(window, &UiState::new(inputs.sync_running, actions::actions(&inputs)));
        slint::platform::update_timers_and_animations();
    }

    fn all_on() -> ActionInputs {
        ActionInputs {
            selection: Selection::Feed(1),
            any_unread: true,
            selected_article: Some(2),
            article_has_link: true,
            ..idle_inputs()
        }
    }

    fn center(element: &ElementHandle) -> slint::LogicalPosition {
        let (p, s) = (element.absolute_position(), element.size());
        slint::LogicalPosition::new(p.x + s.width / 2.0, p.y + s.height / 2.0)
    }

    /// Moves the pointer over an element and waits for its tooltip.
    fn hover(window: &AppWindow, element: &ElementHandle) {
        let position = center(element);
        window.window().dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_secs(3));
    }

    fn unhover(window: &AppWindow) {
        let position = slint::LogicalPosition::new(700.0, 400.0);
        window.window().dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_secs(1));
    }

    /// The name and the reason of a tooltip.
    type Shown = (String, Option<String>);

    fn tip_of(name: &str, reason: Option<&str>) -> Shown {
        (name.to_string(), reason.map(str::to_string))
    }

    /// The Text items of the tooltip that shows, if one does.
    fn tooltip_texts(window: &AppWindow) -> Option<Vec<ElementHandle>> {
        let tip = i_slint_backend_testing::ElementQuery::from_root(window)
            .match_id("ToolTipImpl::root")
            .find_first()?;
        Some(tip.query_descendants().match_type_name("Text").find_all())
    }

    /// The tooltip that shows, if one does: the first Text is the name, the second the reason.
    fn shown_tooltip(window: &AppWindow) -> Option<Shown> {
        let texts = tooltip_texts(window)?;
        let label = |i: usize| texts.get(i).map(|t| t.accessible_label().unwrap().to_string());
        assert!(texts.len() <= 2, "a name and at most a reason");
        Some((label(0)?, label(1)))
    }

    fn tip_over(window: &AppWindow, name: &str) -> Option<Shown> {
        unhover(window);
        hover(window, &tool_button(window, name).button);
        let tip = shown_tooltip(window);
        unhover(window);
        tip
    }

    #[test]
    fn the_toolbar_has_seven_buttons_in_order_with_their_names() {
        use i_slint_backend_testing::AccessibleRole;
        let window = new_window();
        show(&window);

        let buttons = tool_buttons(&window);

        let names: Vec<_> = buttons.iter().map(ToolBtn::name).collect();
        assert_eq!(names, TOOLBAR_ORDER);
        let roles: Vec<_> = buttons.iter().map(|b| b.button.accessible_role()).collect();
        assert_eq!(roles, [Some(AccessibleRole::Button); 7]);
        let xs: Vec<_> = buttons.iter().map(|b| b.button.absolute_position().x).collect();
        assert!(xs.windows(2).all(|w| w[0] < w[1]), "left to right: {xs:?}");
        let toolbar = find_by_type(&window, "Toolbar");
        let splitter = &splitters(&window)[1];
        assert_eq!(toolbar.size().height, 44.0);
        let below = splitter.absolute_position().y - toolbar.absolute_position().y;
        assert_eq!(below, 44.0, "the panes sit under the toolbar");
        let menu_bar = toolbar.absolute_position().y;
        assert_eq!(splitter.size().height, 700.0 - menu_bar - 44.0);
    }

    #[test]
    fn each_pane_fills_the_height_under_the_toolbar() {
        let window = new_window();
        show(&window);
        let heights = |type_name: &str| sizes_of_height(&window, type_name);
        let menu_bar = find_by_type(&window, "Toolbar").absolute_position().y;
        let pane = 700.0 - menu_bar - 44.0;

        assert_eq!(heights("FeedList"), [pane]);
        assert_eq!(heights("ArticleList"), [pane]);
        assert_eq!(heights("ArticleView"), [pane]);
        assert_eq!(heights("Splitter"), [pane; 2]);
    }

    #[test]
    fn each_toolbar_button_runs_its_action() {
        let window = new_window();
        let calls = Rc::new(RefCell::new(Vec::new()));
        window.on_add_feed_menu({
            let calls = calls.clone();
            move || calls.borrow_mut().push("add feed")
        });
        window.on_refresh_all({
            let calls = calls.clone();
            move || calls.borrow_mut().push("refresh all")
        });
        window.on_refresh_feed({
            let calls = calls.clone();
            move || calls.borrow_mut().push("refresh feed")
        });
        window.on_next_unread({
            let calls = calls.clone();
            move || calls.borrow_mut().push("next unread")
        });
        window.on_mark_all_read({
            let calls = calls.clone();
            move || calls.borrow_mut().push("mark all read")
        });
        window.on_open_in_browser({
            let calls = calls.clone();
            move || calls.borrow_mut().push("open in browser")
        });
        show(&window);
        apply_inputs(&window, all_on());

        for name in &TOOLBAR_ORDER[1..] {
            click(&tool_button(&window, name).button);
        }
        click(&tool_button(&window, "Sidebar").button);

        assert_eq!(
            *calls.borrow(),
            [
                "add feed",
                "refresh all",
                "refresh feed",
                "next unread",
                "mark all read",
                "open in browser"
            ]
        );
        assert!(!window.get_sidebar_visible());
    }

    #[test]
    fn a_disabled_toolbar_button_runs_nothing() {
        let window = new_window();
        let calls = Rc::new(Cell::new(0));
        window.on_refresh_feed({
            let calls = calls.clone();
            move || calls.set(calls.get() + 1)
        });
        show(&window);
        apply_inputs(&window, idle_inputs());

        click(&tool_button(&window, "Refresh Feed").button);

        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn an_enabled_button_has_a_tooltip_with_its_name() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, all_on());

        for name in TOOLBAR_ORDER.iter().skip(1) {
            assert_eq!(tip_over(&window, name), Some(tip_of(name, None)), "{name}");
            assert_eq!(tool_button(&window, name).tip(), tip_of(name, None));
        }
    }

    #[test]
    fn a_disabled_button_shows_its_name_and_the_reason_on_hover() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, idle_inputs());

        let tips: Vec<_> = TOOLBAR_ORDER[2..].iter().map(|n| tip_over(&window, n)).collect();

        let expected = [
            tip_of("Refresh All", None),
            tip_of("Refresh Feed", Some("Select a feed first.")),
            tip_of("Next Unread", Some("No unread articles.")),
            tip_of("Mark All Read", Some("Select a feed, folder or source first.")),
            tip_of("Open in Browser", Some("Select an article first.")),
        ];
        assert_eq!(tips, expected.map(Some));
    }

    #[test]
    fn the_tooltip_reasons_follow_the_actions_in_the_order_of_the_spec() {
        let window = new_window();
        show(&window);
        apply_inputs(
            &window,
            ActionInputs {
                sync_running: true,
                selected_article: Some(4),
                ..idle_inputs()
            },
        );

        assert_eq!(
            tip_over(&window, "Refresh All"),
            Some(tip_of("Refresh All", Some("A sync is running.")))
        );
        assert_eq!(
            tip_over(&window, "Refresh Feed"),
            Some(tip_of("Refresh Feed", Some("A sync is running.")))
        );
        assert_eq!(
            tip_over(&window, "Open in Browser"),
            Some(tip_of("Open in Browser", Some("This article has no link.")))
        );
    }

    #[test]
    fn the_tooltip_shows_the_reason_as_a_second_text_only_when_there_is_one() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, idle_inputs());
        let count = |name: &str| {
            unhover(&window);
            hover(&window, &tool_button(&window, name).button);
            tooltip_texts(&window).map(|t| t.len())
        };

        assert_eq!(count("Refresh Feed"), Some(2));
        assert_eq!(count("Refresh All"), Some(1));
    }

    #[test]
    fn each_button_label_is_the_name_in_its_tooltip() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, all_on());
        let t = UiState::new(false, actions::actions(&all_on())).tooltips;
        let names = [t.refresh_all, t.refresh_feed, t.next_unread, t.mark_all_read, t.open_in_browser]
            .map(|tip| tip.name);

        let labels: Vec<_> = tool_buttons(&window).iter().map(ToolBtn::name).collect();

        assert_eq!(labels[1], "Add Feed");
        assert_eq!(labels[2..].to_vec(), names);
    }

    #[test]
    fn the_tooltip_goes_when_the_pointer_leaves() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, idle_inputs());

        hover(&window, &tool_button(&window, "Refresh Feed").button);
        assert!(shown_tooltip(&window).is_some());
        unhover(&window);

        assert_eq!(shown_tooltip(&window), None);
    }

    fn busy_parts(window: &AppWindow) -> (Vec<ElementHandle>, Vec<ElementHandle>) {
        let query = |id: &str| {
            i_slint_backend_testing::ElementQuery::from_root(window).match_id(id).find_all()
        };
        (query("Toolbar::spinner"), query("Toolbar::busy-text"))
    }

    #[test]
    fn the_busy_indicator_shows_with_its_label_and_text_while_a_sync_runs_and_goes_after() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, idle_inputs());
        let (spinners, texts) = busy_parts(&window);
        assert_eq!((spinners.len(), texts.len()), (0, 0));

        apply_inputs(&window, ActionInputs { sync_running: true, ..idle_inputs() });

        let (spinners, texts) = busy_parts(&window);
        assert_eq!(spinners.len(), 1);
        assert_eq!(spinners[0].accessible_label().as_deref(), Some("Sync running"));
        assert_eq!(texts.len(), 1);
        assert_eq!(texts[0].accessible_label().as_deref(), Some("Syncing…"));
        let toolbar = find_by_type(&window, "Toolbar");
        // The toolbar's right padding is 14 px, so the text ends within 20 px of the edge.
        const RIGHT_SLACK: f32 = 20.0;
        // Centering may differ by this much, for rounding.
        const CENTER_TOLERANCE: f32 = 1.0;
        let right = |e: &ElementHandle| e.absolute_position().x + e.size().width;
        let end = toolbar.absolute_position().x + toolbar.size().width;
        assert!(right(&texts[0]) <= end && right(&texts[0]) > end - RIGHT_SLACK, "at the right end");
        assert!(spinners[0].absolute_position().x < texts[0].absolute_position().x);
        let middle = toolbar.absolute_position().y + toolbar.size().height / 2.0;
        for e in [&spinners[0], &texts[0]] {
            let center = e.absolute_position().y + e.size().height / 2.0;
            assert!((center - middle).abs() <= CENTER_TOLERANCE, "centered on the toolbar: {center} vs {middle}");
        }

        apply_inputs(&window, idle_inputs());

        let (spinners, texts) = busy_parts(&window);
        assert_eq!((spinners.len(), texts.len()), (0, 0));
    }

    #[test]
    fn at_the_minimum_window_width_a_running_sync_clips_and_moves_no_toolbar_button() {
        let window = new_window();
        show(&window);
        resize(&window, 600);
        apply_inputs(&window, idle_inputs());
        let boxes = |w: &AppWindow| -> Vec<(f32, f32)> {
            tool_buttons(w)
                .iter()
                .map(|b| (b.button.absolute_position().x, b.button.size().width))
                .collect()
        };
        let before = boxes(&window);

        apply_inputs(&window, ActionInputs { sync_running: true, ..idle_inputs() });

        assert_eq!(boxes(&window), before, "no button moves or shrinks");
        let (spinners, texts) = busy_parts(&window);
        let last = before.last().unwrap();
        let text = &texts[0];
        let end = find_by_type(&window, "Toolbar").size().width;
        assert!(spinners[0].absolute_position().x >= last.0 + last.1, "right of the last button");
        assert!(text.absolute_position().x + text.size().width <= end, "inside the toolbar");
        let narrow_width = text.size().width;
        resize(&window, 1200);
        let (_, wide) = busy_parts(&window);
        assert_eq!(narrow_width, wide[0].size().width, "the text is not elided");
        // "Syncing…" at 13 px measures 52 px in the test font.
        assert!(narrow_width >= 50.0, "the full text shows: {narrow_width}");
    }

    #[test]
    fn a_disabled_button_describes_its_reason_and_an_enabled_one_does_not() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, idle_inputs());
        let description = |name: &str| tool_button(&window, name).button.accessible_description();
        let enabled = |name: &str| tool_button(&window, name).button.accessible_enabled();

        assert_eq!(enabled("Refresh Feed"), Some(false));
        assert_eq!(description("Refresh Feed").as_deref(), Some("Select a feed first."));
        assert_eq!(description("Open in Browser").as_deref(), Some("Select an article first."));
        assert_eq!(enabled("Refresh All"), Some(true));
        assert_eq!(description("Refresh All").as_deref(), Some(""));

        window.set_refresh_all_action(crate::ActionState { enabled: true, reason: "Stale.".into() });
        assert_eq!(description("Refresh All").as_deref(), Some(""));

        apply_inputs(&window, all_on());

        assert_eq!(enabled("Refresh Feed"), Some(true));
        assert_eq!(description("Refresh Feed").as_deref(), Some(""));
    }

    #[test]
    fn the_sidebar_button_is_named_sidebar_and_shows_the_state_by_glyph_and_bar() {
        let window = new_window();
        show(&window);
        let button = tool_button(&window, "Sidebar");
        let toolbar = find_by_type(&window, "Toolbar");
        let glyph = || property(&toolbar, "sidebar-glyph");
        let bar = || {
            (property(&toolbar, "bar-visible"), property(&toolbar, "bar-height"))
        };
        let unfocused_line = property(&splitters(&window)[0], "line-color");

        assert_eq!(button.name(), "Sidebar");
        assert_eq!(button.button.accessible_checkable(), Some(true));
        assert_eq!(button.button.accessible_checked(), Some(true));
        assert_eq!(button.tip(), tip_of("Hide Sidebar", None));
        assert_eq!(glyph(), "panel-left-close");
        assert_eq!(bar(), ("true".into(), "3".into()));
        let bar_color = property(&toolbar, "bar-color");
        assert_eq!(bar_color[..7], unfocused_line[..7], "the text color");

        click(&button.button);

        assert_eq!(button.name(), "Sidebar");
        assert_eq!(button.button.accessible_checked(), Some(false));
        assert_eq!(button.tip(), tip_of("Show Sidebar", None));
        assert_eq!(glyph(), "panel-left-open");
        assert_eq!(bar().0, "false");
        assert_eq!(tip_over(&window, "Sidebar"), Some(tip_of("Show Sidebar", None)));
    }

    #[test]
    fn the_sidebar_button_toggles_the_sidebar_like_the_menu_item() {
        let window = new_window();
        show(&window);
        let button = tool_button(&window, "Sidebar");
        window.set_focused_panel(0);

        click(&button.button);
        assert!(!window.get_sidebar_visible());
        assert_eq!(shown(&window), (0.0, 320.0));
        assert_eq!(window.get_focused_panel(), 1);

        click(&button.button);
        assert!(window.get_sidebar_visible());
        assert_eq!(shown(&window), (220.0, 320.0));
    }

    #[test]
    fn a_disabled_button_takes_no_keyboard_focus() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, idle_inputs());
        let disabled = tool_button(&window, "Refresh Feed");

        click(&disabled.button);
        assert!(!disabled.focused());
        assert_eq!(focus_holder(&window), "none");

        let walked = tab_through(&window, 3, false);
        assert!(!walked.contains(&"Refresh Feed".to_string()), "{walked:?}");
    }

    #[test]
    fn a_focused_button_that_becomes_disabled_gives_the_focus_to_the_key_scope() {
        let window = new_window();
        let steps = Rc::new(RefCell::new(Vec::new()));
        window.on_navigate_sidebar({
            let steps = steps.clone();
            move |delta| steps.borrow_mut().push(("sidebar", delta))
        });
        window.on_navigate_article({
            let steps = steps.clone();
            move |delta| steps.borrow_mut().push(("article", delta))
        });
        show(&window);
        apply_inputs(&window, all_on());
        window.set_focused_panel(0);
        let tabs = tab_through(&window, 3, false);
        assert_eq!(tabs, ["Sidebar", "Add Feed", "Refresh All"]);

        apply_inputs(&window, ActionInputs { sync_running: true, ..all_on() });

        assert_eq!(focus_holder(&window), "none");
        press_key(&window, "j");
        assert_eq!(*steps.borrow(), [("sidebar", 1)], "the key scope has the keyboard focus");
        assert_eq!(window.get_focused_panel(), 0, "the pane that had focus keeps working");
    }

    #[test]
    fn a_button_that_is_not_focused_keeps_the_focus_where_it_is_when_another_is_disabled() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, all_on());
        tab_through(&window, 2, false);
        assert_eq!(focus_holder(&window), "Add Feed");

        apply_inputs(&window, ActionInputs { sync_running: true, ..all_on() });

        assert_eq!(focus_holder(&window), "Add Feed");
    }

    #[test]
    fn enter_and_space_activate_the_focused_button() {
        use slint::platform::Key;
        let window = new_window();
        let adds = Rc::new(Cell::new(0));
        window.on_add_feed_menu({
            let adds = adds.clone();
            move || adds.set(adds.get() + 1)
        });
        show(&window);
        tab_through(&window, 2, false);
        assert_eq!(focus_holder(&window), "Add Feed");
        assert_eq!(shown_tooltip(&window), None, "a tooltip shows on hover only");

        press_key(&window, Key::Return);
        assert_eq!(adds.get(), 1);
        press_key(&window, " ");
        assert_eq!(adds.get(), 2);
        press_key(&window, "x");
        assert_eq!(adds.get(), 2);
    }

    #[test]
    fn n_l_j_k_and_the_arrows_work_while_a_toolbar_button_has_focus() {
        use slint::platform::Key;
        let window = new_window();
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
        window.on_navigate_sidebar({
            let calls = calls.clone();
            move |delta| calls.borrow_mut().push(if delta > 0 { "sidebar down" } else { "sidebar up" })
        });
        show(&window);
        apply_inputs(&window, all_on());
        tab_through(&window, 2, false);
        assert_eq!(focus_holder(&window), "Add Feed");

        for key in ["n", "l", "j", "k"] {
            press_key(&window, key);
        }
        press_key(&window, Key::DownArrow);
        press_key(&window, Key::UpArrow);
        assert_eq!(
            *calls.borrow(),
            ["next unread", "mark all read", "down", "up", "down", "up"]
        );

        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 0);
        press_key(&window, "j");
        assert_eq!(calls.borrow().last(), Some(&"sidebar down"));
        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(focus_holder(&window), "Add Feed");
    }

    #[test]
    fn the_article_view_has_no_open_in_browser_button() {
        let window = new_window();
        window.set_article_has_content(true);
        window.set_article_title("A title".into());
        show(&window);
        let in_view = |window: &AppWindow| {
            find_by_type(window, "ArticleView")
                .query_descendants()
                .match_accessible_role(i_slint_backend_testing::AccessibleRole::Button)
                .find_all()
                .len()
        };
        assert_eq!(in_view(&window), 0);

        let all = i_slint_backend_testing::ElementQuery::from_root(&window)
            .match_accessible_label("Open in Browser")
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::Button)
            .find_all();
        assert_eq!(all.len(), 1, "only the toolbar button");
    }
}
