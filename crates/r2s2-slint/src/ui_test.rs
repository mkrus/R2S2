//! Helpers for tests that drive the real `AppWindow`.

use i_slint_backend_testing::ElementHandle;
use slint::ComponentHandle;
use slint::platform::PointerEventButton;
use r2s2_core::article_images::ImageCache;

use crate::AppWindow;

thread_local! {
    static BACKEND_READY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Builds the real window under the testing backend, with no event loop.
/// The pane width model, the colors and the drag text are connected, as in the app.
/// A test can build more than one window.
pub fn new_window() -> AppWindow {
    if !BACKEND_READY.replace(true) {
        i_slint_backend_testing::init_no_event_loop();
    }
    let window = AppWindow::new().expect("the window builds");
    crate::app::connect_layout(&window);
    crate::app::connect_colors(&window);
    crate::app::connect_drag(&window);
    window
}

/// The WCAG contrast ratio of two colors.
pub fn contrast(a: slint::Color, b: slint::Color) -> f32 {
    let (a, b) = (crate::app::relative_luminance(a), crate::app::relative_luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// A cache in a temporary folder that holds a gray PNG of one size for each address.
pub fn cache_with(addresses: &[&str], width: u32, height: u32) -> (tempfile::TempDir, ImageCache) {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let cache = ImageCache::new(dir.path().join("images"));
    let mut png = std::io::Cursor::new(Vec::new());
    image::GrayImage::from_pixel(width, height, image::Luma([90]))
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("the PNG encodes");
    for address in addresses {
        let address = url::Url::parse(address).expect("a valid address");
        cache.store(&address, png.get_ref()).expect("the image is stored");
    }
    (dir, cache)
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

/// Clicks the first line of the body text, which is in view at any scroll offset of zero.
pub fn click_body_text(window: &AppWindow) {
    let body = find_by_id(window, "ArticleView::body-text");
    let at = body.absolute_position();
    let position = slint::LogicalPosition::new(at.x + 20.0, at.y + 8.0);
    for event in [
        slint::platform::WindowEvent::PointerMoved { position },
        slint::platform::WindowEvent::PointerPressed { position, button: PointerEventButton::Left },
        slint::platform::WindowEvent::PointerReleased { position, button: PointerEventButton::Left },
    ] {
        window.window().dispatch_event(event);
    }
}

/// Counts the keys that step the sidebar or the article list.
pub fn count_steps(window: &AppWindow) -> std::rc::Rc<std::cell::Cell<u32>> {
    let steps = std::rc::Rc::new(std::cell::Cell::new(0));
    window.on_navigate_sidebar({
        let steps = steps.clone();
        move |_| steps.set(steps.get() + 1)
    });
    window.on_navigate_article({
        let steps = steps.clone();
        move |_| steps.set(steps.get() + 1)
    });
    steps
}

/// The pointer shape that the window shows, as the name of the built-in cursor.
pub fn cursor_name(window: &AppWindow) -> String {
    i_slint_backend_testing::access_testing_window(window.window(), |w| format!("{:?}", w.mouse_cursor()))
}

/// Moves the pointer with the left button held, as the next step of a drag.
pub fn pointer_move(window: &AppWindow, x: f32, y: f32) {
    window.window().dispatch_event(slint::platform::WindowEvent::PointerMoved { position: slint::LogicalPosition::new(x, y) });
    i_slint_backend_testing::mock_elapsed_time(20);
}

/// Releases the left button.
pub fn pointer_release(window: &AppWindow, x: f32, y: f32) {
    window.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {
        position: slint::LogicalPosition::new(x, y),
        button: PointerEventButton::Left,
    });
    i_slint_backend_testing::mock_elapsed_time(20);
}

/// Presses the left button, and moves 20 pixels down past the drag threshold.
/// An in-window drag starts, with the pointer at the end of that move.
pub fn start_drag(window: &AppWindow, x: f32, y: f32) {
    window.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {
        position: slint::LogicalPosition::new(x, y),
        button: PointerEventButton::Left,
    });
    i_slint_backend_testing::mock_elapsed_time(20);
    pointer_move(window, x, y + 20.0);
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

pub fn menu_entry(window: &AppWindow, text: &str) -> ElementHandle {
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

/// Opens a menu and one of its submenus by their titles, and clicks an item of the submenu.
/// A disabled item takes the click and does nothing.
pub fn click_submenu_item(window: &AppWindow, menu: &str, submenu: &str, item: &str) {
    open_menu(window, menu);
    click(&menu_entry(window, submenu));
    click(&menu_entry(window, item));
    close_menu(window);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FeedListItem, SidebarKind};
    use slint::{Model, ModelRc, VecModel};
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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

    fn feed_row(id: i32, folder_id: i32, targets: &[(i32, &str)]) -> FeedListItem {
        FeedListItem {
            kind: SidebarKind::Feed,
            id,
            source_id: 1,
            title: format!("Feed {id}").into(),
            indent: 1,
            folder_id,
            move_targets: ModelRc::new(VecModel::from(
                targets.iter().map(|(id, title)| crate::MoveTarget { id: *id, title: (*title).into() }).collect::<Vec<_>>(),
            )),
            ..Default::default()
        }
    }

    #[test]
    fn the_nested_submenu_opens_in_the_context_menu_of_a_feed_row_and_an_entry_runs_with_the_ids_of_its_row() {
        let window = new_window();
        let targets = [(5, "News"), (6, "Tech"), (-1, "Unfiled")];
        window.set_feed_items(ModelRc::new(VecModel::from(vec![feed_row(7, 5, &targets), feed_row(8, 6, &targets)])));
        let moved = Rc::new(RefCell::new(Vec::new()));
        window.on_move_feed({
            let moved = moved.clone();
            move |feed, folder| moved.borrow_mut().push((feed, folder))
        });
        show(&window);

        let rows = ElementHandle::find_by_element_id(&window, "FeedList::main-area").collect::<Vec<_>>();
        rows[1].mock_single_click(PointerEventButton::Right);
        click(&menu_entry(&window, "Move to Folder"));
        let entries: Vec<String> = i_slint_backend_testing::ElementQuery::from_root(&window)
            .match_id("MenuItemBase::label")
            .find_all()
            .iter()
            .filter_map(|e| e.accessible_label().map(|l| l.to_string()))
            .collect();
        assert_eq!(entries, ["Remove Feed", "Move to Folder", "Copy Feed URL", "News", "Tech", "Unfiled"]);

        click(&menu_entry(&window, "News"));

        assert_eq!(*moved.borrow(), [(8, 5)]);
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

        resize(&window, 660);
        assert_eq!(shown(&window), (180.0, 180.0));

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

        resize(&window, 660);

        assert_eq!(wide - row_width(), 220.0 - 180.0);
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

        assert_eq!(wanted(&window), (180.0, 320.0));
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
    fn the_window_minimum_is_the_pane_limits_and_the_preferred_size_is_unchanged() {
        let window = new_window();
        assert_eq!(window.get_minimum_window_width(), crate::layout::window_min_width());
        assert_eq!(window.get_minimum_window_width(), 660.0);
        assert_eq!(window.get_minimum_window_height(), crate::layout::PaneLayout::WINDOW_MIN_HEIGHT);
        assert_eq!(window.get_minimum_window_height(), 400.0);
        assert_eq!(window.get_preferred_window_width(), 1100.0);
        assert_eq!(window.get_preferred_window_height(), 700.0);
    }

    #[test]
    fn the_list_minimum_is_180_and_the_window_minimum_is_660_and_main_slint_agrees() {
        use crate::layout::PaneLayout;
        assert_eq!(PaneLayout::LIST_MIN, 180.0);
        assert_eq!(crate::layout::window_min_width(), 660.0);
        let window = new_window();
        assert_eq!(window.get_minimum_window_width(), 660.0, "the min-width of main.slint");
        assert_eq!(window.get_minimum_window_width(), crate::layout::window_min_width());
    }

    #[test]
    fn the_list_shrinks_first_down_to_180_and_the_sidebar_is_180_at_the_minimum_window() {
        let window = new_window();
        show(&window);

        resize(&window, 720);
        assert_eq!(shown(&window), (220.0, 200.0));
        resize(&window, 700);
        assert_eq!(shown(&window), (220.0, 180.0), "the list stops at 180 before the sidebar shrinks");
        resize(&window, 690);
        assert_eq!(shown(&window), (210.0, 180.0));
        resize(&window, 660);
        assert_eq!(shown(&window), (180.0, 180.0));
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
        assert_eq!(wanted(&window), (220.0, 180.0));

        focus_splitter(&window, 0);
        for _ in 0..10 {
            press_key(&window, Key::LeftArrow);
        }
        assert_eq!(wanted(&window), (180.0, 180.0));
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

    fn unfocused(window: &AppWindow) -> slint::Color {
        window.global::<crate::Sel>().get_unfocused()
    }

    /// Selects one row in each pane, and gives the dot color of an unselected unread article, which is the accent.
    fn select_one_row_in_each_pane(window: &AppWindow) -> String {
        window.set_feed_items(ModelRc::new(VecModel::from(vec![row_of(SidebarKind::Feed, 3, "Feed", 4)])));
        window.set_selected_feed_id(3);
        set_articles(window, vec![article_row(5, "Chosen", false), article_row(6, "Other", false)]);
        window.set_selected_article_id(5);
        hex(color_of(&list_items(window)[2], "dot-color"))
    }

    /// The fills of the selected row of the sidebar and of the article list.
    fn selected_fills(window: &AppWindow) -> (String, String) {
        let rows = list_items(window);
        (hex(color_of(&rows[0], "fill-color")), hex(color_of(&rows[1], "fill-color")))
    }

    #[test]
    fn no_pane_keeps_a_focus_mark_property() {
        let window = new_window();
        show(&window);
        for focused in [0, 1] {
            window.set_focused_panel(focused);
            for name in ["FeedList", "ArticleList"] {
                assert!(find_by_type(&window, name).testable_property_value("focus-mark").is_none(), "{name}");
            }
        }
    }

    #[test]
    fn the_focused_pane_selects_on_the_accent_and_the_other_pane_on_gray() {
        let window = new_window();
        show(&window);
        let accent = select_one_row_in_each_pane(&window);
        let gray = hex(unfocused(&window));
        assert_ne!(accent, gray);

        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(selected_fills(&window), (gray.clone(), accent.clone()));

        window.set_focused_panel(0);
        assert_eq!(selected_fills(&window), (accent, gray));
    }

    #[test]
    fn left_and_right_arrow_swap_the_accent_and_the_gray() {
        use slint::platform::Key;
        let window = new_window();
        show(&window);
        let accent = select_one_row_in_each_pane(&window);
        let gray = hex(unfocused(&window));

        press_key(&window, Key::LeftArrow);
        assert_eq!(selected_fills(&window), (accent.clone(), gray.clone()));
        press_key(&window, Key::RightArrow);
        assert_eq!(selected_fills(&window), (gray, accent));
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
        assert_eq!(min, [Some(180.0), Some(180.0)]);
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

    /// The six toolbar buttons, left to right.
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

    /// A header button: the `HeaderButton` and the focus scope inside it.
    struct HeaderBtn {
        header: ElementHandle,
        scope: ElementHandle,
    }

    impl HeaderBtn {
        fn name(&self) -> String {
            self.scope.accessible_label().unwrap().to_string()
        }

        fn focused(&self) -> bool {
            property(&self.header, "focused") == "true"
        }

        fn tip(&self) -> Shown {
            let reason = property(&self.header, "tooltip-reason");
            (property(&self.header, "tooltip-name"), Some(reason).filter(|r| !r.is_empty()))
        }
    }

    /// The buttons of the list header, left to right.
    fn header_buttons(window: &AppWindow) -> Vec<HeaderBtn> {
        let headers = by_type(window, "HeaderButton");
        let scopes = by_id(window, "HeaderButton::scope");
        assert_eq!(headers.len(), scopes.len());
        headers.into_iter().zip(scopes).map(|(header, scope)| HeaderBtn { header, scope }).collect()
    }

    fn header_button(window: &AppWindow, name: &str) -> HeaderBtn {
        header_buttons(window)
            .into_iter()
            .find(|b| b.name() == name)
            .unwrap_or_else(|| panic!("no header button {name}"))
    }

    /// The Star button of the article view: the `StarButton` and the focus scope inside it.
    struct StarBtn {
        star: ElementHandle,
        scope: ElementHandle,
    }

    impl StarBtn {
        fn name(&self) -> String {
            self.scope.accessible_label().unwrap().to_string()
        }

        fn focused(&self) -> bool {
            property(&self.star, "focused") == "true"
        }
    }

    /// The Star buttons that the search finds: none while no article is open.
    fn star_buttons(window: &AppWindow) -> Vec<StarBtn> {
        let stars = by_type(window, "StarButton");
        let scopes = by_id(window, "StarButton::scope");
        assert_eq!(stars.len(), scopes.len());
        stars.into_iter().zip(scopes).map(|(star, scope)| StarBtn { star, scope }).collect()
    }

    /// Names what has the keyboard focus: a toolbar, header or Star button by its name, the pane scope,
    /// a splitter, or nothing.
    fn focus_holder(window: &AppWindow) -> String {
        let root = i_slint_backend_testing::ElementRoot::root_element(window);
        let splitter_focused = |label| {
            splitter(window, label).is_some_and(|s| property(&s, "line-width") == "3")
        };
        let buttons: Vec<_> = tool_buttons(window)
            .into_iter()
            .filter(|b| b.focused())
            .map(|b| b.name())
            .chain(header_buttons(window).into_iter().filter(|b| b.focused()).map(|b| b.name()))
            .chain(star_buttons(window).into_iter().filter(|b| b.focused()).map(|b| b.name()))
            .collect();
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

    const TOOLBAR_ORDER: [&str; 6] =
        ["Sidebar", "Add Feed", "Refresh All", "Refresh Feed", "Next Unread", "Open in Browser"];

    fn enable_every_action(window: &AppWindow) {
        let on = crate::ActionState { enabled: true, reason: "".into() };
        window.set_refresh_all_action(on.clone());
        window.set_refresh_feed_action(on.clone());
        window.set_next_unread_action(on.clone());
        window.set_mark_all_read_action(on.clone());
        window.set_unread_filter_action(on.clone());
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
    fn tab_walks_the_toolbar_then_the_pane_scope_then_both_header_buttons_then_the_splitters_and_shift_tab_walks_back() {
        let window = new_window();
        enable_every_action(&window);
        show(&window);
        assert_eq!(focus_holder(&window), "none");

        let forward = tab_through(&window, 11, false);
        let mut expected: Vec<_> = TOOLBAR_ORDER.to_vec();
        expected.extend(["panes", "Mark All Read", "Unread only", "sidebar splitter", "list splitter"]);
        assert_eq!(forward, expected);

        let backward = tab_through(&window, 9, true);
        let mut expected: Vec<_> = TOOLBAR_ORDER.iter().rev().copied().collect();
        expected.splice(0..0, ["sidebar splitter", "Unread only", "Mark All Read", "panes"]);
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
            ["Sidebar", "Add Feed", "Next Unread", "panes", "Mark All Read", "sidebar splitter"]
        );
    }

    #[test]
    fn a_focused_toolbar_button_leaves_the_accent_on_the_focused_pane() {
        let window = new_window();
        show(&window);
        let accent = select_one_row_in_each_pane(&window);
        let gray = hex(unfocused(&window));
        window.set_focused_panel(0);

        tab(&window, false);

        assert_eq!(focus_holder(&window), "Sidebar");
        assert_eq!(selected_fills(&window), (accent, gray));
    }

    #[test]
    fn a_click_on_a_pane_takes_the_focus_from_a_splitter() {
        let window = new_window();
        let accent = select_one_row_in_each_pane(&window);
        show(&window);
        focus_splitter(&window, 0);
        assert_eq!(focus_holder(&window), "sidebar splitter");
        assert_eq!(selected_fills(&window).1, accent, "the focused pane keeps the accent");

        click(&find_by_type(&window, "ArticleList"));

        assert_eq!(focus_holder(&window), "panes");
        assert_eq!(property(&splitters(&window)[0], "line-width"), "1");
        assert_eq!(selected_fills(&window).1, accent);
    }

    fn hide_sidebar(window: &AppWindow) {
        click_menu_item(window, "View", "Hide Sidebar");
    }

    fn pass(milliseconds: u64) {
        i_slint_backend_testing::mock_elapsed_time(milliseconds);
    }

    /// Lets the sidebar animation end.
    fn settle() {
        pass(300);
    }

    /// The width of the sidebar and the x of the article list, as drawn now.
    fn drawn(window: &AppWindow) -> (f32, f32) {
        (window.get_sidebar_drawn_width(), window.get_list_x())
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
        assert_eq!(items(&window).len(), 6);
    }

    #[test]
    fn a_hidden_sidebar_takes_no_width_and_keeps_its_wanted_width() {
        let window = new_window();
        show(&window);
        let view_width = || sizes_of(&window, "ArticleView")[0];
        assert_eq!(view_width(), 1100.0 - 220.0 - 320.0 - 10.0);

        hide_sidebar(&window);
        settle();
        assert_eq!(view_width(), 1100.0 - 320.0 - 5.0);

        resize(&window, 660);
        assert_eq!(shown(&window), (0.0, 320.0));
        window.set_article_list_width(500.0);
        assert_eq!(shown(&window), (0.0, 365.0));
        assert_eq!(view_width(), 290.0);
        window.set_article_list_width(320.0);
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
        settle();

        assert_eq!((rows(&window), lists(&window)), (0, 0));
    }

    #[test]
    fn hiding_the_sidebar_slides_it_out_in_180_milliseconds() {
        let window = new_window();
        show(&window);
        assert_eq!(drawn(&window), (220.0, 225.0));

        hide_sidebar(&window);
        pass(90);
        let (width, list_x) = drawn(&window);
        assert!(width > 0.0 && width < 220.0, "{width}");
        assert!(list_x > 0.0 && list_x < 225.0, "{list_x}");
        assert_eq!(shown(&window), (0.0, 320.0));

        pass(90);
        assert_eq!(drawn(&window), (0.0, 0.0));
        assert_eq!(sizes_of(&window, "ArticleList")[0], 320.0);
        assert_eq!(sizes_of(&window, "ArticleView")[0], 1100.0 - 320.0 - 5.0);
    }

    #[test]
    fn showing_the_sidebar_slides_it_in_180_milliseconds() {
        let window = new_window();
        show(&window);
        hide_sidebar(&window);
        settle();

        click_menu_item(&window, "View", "Show Sidebar");
        pass(90);
        let (width, list_x) = drawn(&window);
        assert!(width > 0.0 && width < 220.0, "{width}");
        assert!(list_x > 0.0 && list_x < 225.0, "{list_x}");
        assert_eq!(sizes_of(&window, "ArticleList")[0], 320.0);

        pass(90);
        assert_eq!(drawn(&window), (220.0, 225.0));
        assert_eq!(sizes_of(&window, "ArticleView")[0], 1100.0 - 220.0 - 320.0 - 10.0);
    }

    #[test]
    fn the_shortcut_and_the_toolbar_button_slide_the_sidebar_too() {
        let window = new_window();
        show(&window);

        press_control_alt(&window, "s");
        pass(90);
        let (width, _) = drawn(&window);
        assert!(width > 0.0 && width < 220.0, "{width}");
        settle();

        click(&tool_button(&window, "Sidebar").button);
        pass(90);
        let (width, _) = drawn(&window);
        assert!(width > 0.0 && width < 220.0, "{width}");
        settle();
        assert_eq!(drawn(&window), (220.0, 225.0));
    }

    #[test]
    fn a_splitter_move_does_not_animate() {
        let window = new_window();
        show(&window);

        focus_splitter(&window, 0);
        press_key(&window, slint::platform::Key::RightArrow);
        assert_eq!(drawn(&window), (236.0, 241.0));

        click(&list_splitter(&window));
        press_key(&window, slint::platform::Key::RightArrow);
        assert_eq!(sizes_of(&window, "ArticleList")[0], 336.0);
        assert_eq!(drawn(&window), (236.0, 241.0));
    }

    #[test]
    fn a_window_resize_does_not_animate() {
        let window = new_window();
        show(&window);

        resize(&window, 660);
        assert_eq!(drawn(&window), (180.0, 185.0));

        resize(&window, 1100);
        assert_eq!(drawn(&window), (220.0, 225.0));
    }

    #[test]
    fn a_sidebar_that_starts_hidden_is_not_animated() {
        let window = new_window();
        window.set_sidebar_visible(false);
        assert_eq!(drawn(&window), (0.0, 0.0));

        show(&window);
        assert_eq!(drawn(&window), (0.0, 0.0));
    }

    #[test]
    fn reduced_motion_hides_and_shows_the_sidebar_at_once() {
        use i_slint_backend_testing::MotionPreference;
        let window = new_window();
        show(&window);
        i_slint_backend_testing::set_motion_preference(MotionPreference::Reduced);

        hide_sidebar(&window);
        let hidden = drawn(&window);
        click_menu_item(&window, "View", "Show Sidebar");
        let shown_again = drawn(&window);

        i_slint_backend_testing::set_motion_preference(MotionPreference::NoPreference);
        assert_eq!(hidden, (0.0, 0.0));
        assert_eq!(shown_again, (220.0, 225.0));
    }

    #[test]
    fn a_toggle_in_mid_animation_turns_back_from_where_it_is() {
        let window = new_window();
        show(&window);
        hide_sidebar(&window);
        pass(90);
        let (middle, _) = drawn(&window);

        press_control_alt(&window, "s");
        assert_eq!(drawn(&window).0, middle);
        pass(40);
        let (later, _) = drawn(&window);
        assert!(later > middle && later < 220.0, "{middle} {later}");

        settle();
        assert_eq!(drawn(&window), (220.0, 225.0));
        assert!(window.get_sidebar_visible());
    }

    #[test]
    fn the_wanted_widths_do_not_change_during_the_animation() {
        let window = new_window();
        show(&window);

        hide_sidebar(&window);
        pass(90);
        assert_eq!(wanted(&window), (220.0, 320.0));
        settle();
        click_menu_item(&window, "View", "Show Sidebar");
        pass(90);
        assert_eq!(wanted(&window), (220.0, 320.0));
    }

    #[test]
    fn the_sidebar_rows_take_no_click_while_it_hides() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![source_row(4)])));
        let selected = Rc::new(Cell::new(-1));
        window.on_source_selected({
            let selected = selected.clone();
            move |id| selected.set(id)
        });
        show(&window);
        hide_sidebar(&window);
        pass(30);
        let row = find_by_id(&window, "FeedList::main-area");

        click(&row);

        assert_eq!(selected.get(), -1);
        assert_eq!(window.get_focused_panel(), 1);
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

        let forward = tab_through(&window, 10, false);
        let mut expected: Vec<_> = TOOLBAR_ORDER.to_vec();
        expected.extend(["panes", "Mark All Read", "Unread only", "list splitter"]);
        assert_eq!(forward, expected);
        assert_eq!(tab_through(&window, 1, false), ["Sidebar"]);

        let backward = tab_through(&window, 3, true);
        assert_eq!(backward, ["list splitter", "Unread only", "Mark All Read"]);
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
            starred_unread: 0,
            selected_article: None,
            article_has_link: false,
            article_link_ok: false,
            open_unread_below: false,
            open_feed_unread: false,
            local_has_feed: false,
            has_account: false,
            selection_in_freshrss: false,
            removal_sending: false,
        }
    }

    /// Sets the action states and the tooltips, as the app does.
    fn apply_inputs(window: &AppWindow, inputs: ActionInputs) {
        ui_state::apply(window, &UiState::new(inputs.sync_running, false, actions::actions(&inputs)));
        slint::platform::update_timers_and_animations();
    }

    fn all_on() -> ActionInputs {
        ActionInputs {
            selection: Selection::Feed(1),
            any_unread: true,
            starred_unread: 0,
            selected_article: Some(2),
            article_has_link: true,
            article_link_ok: false,
            open_unread_below: false,
            open_feed_unread: false,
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
        i_slint_backend_testing::mock_elapsed_time(3_000);
    }

    fn unhover(window: &AppWindow) {
        let position = slint::LogicalPosition::new(700.0, 400.0);
        window.window().dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
        i_slint_backend_testing::mock_elapsed_time(1_000);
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

    /// The element that a pointer or a click hits, for a toolbar or a header button.
    fn pressable(window: &AppWindow, name: &str) -> ElementHandle {
        tool_buttons(window)
            .into_iter()
            .find(|b| b.name() == name)
            .map(|b| b.button)
            .or_else(|| header_buttons(window).into_iter().find(|b| b.name() == name).map(|b| b.scope))
            .unwrap_or_else(|| panic!("no button {name}"))
    }

    fn tip_over(window: &AppWindow, name: &str) -> Option<Shown> {
        unhover(window);
        hover(window, &pressable(window, name));
        let tip = shown_tooltip(window);
        unhover(window);
        tip
    }

    #[test]
    fn the_toolbar_has_six_buttons_in_order_with_their_names() {
        use i_slint_backend_testing::AccessibleRole;
        let window = new_window();
        show(&window);

        let buttons = tool_buttons(&window);

        let names: Vec<_> = buttons.iter().map(ToolBtn::name).collect();
        assert_eq!(names, TOOLBAR_ORDER);
        let roles: Vec<_> = buttons.iter().map(|b| b.button.accessible_role()).collect();
        assert_eq!(roles, [Some(AccessibleRole::Button); 6]);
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
    fn the_sidebar_button_shows_its_state_by_its_icon_only() {
        let window = new_window();
        show(&window);
        let parts = |name: &str| -> Vec<String> {
            let tool = tool_button(&window, name).tool;
            tool.query_descendants().find_all().iter().map(|e| e.type_name().unwrap_or_default().to_string()).collect()
        };

        for visible in [true, false] {
            window.set_sidebar_visible(visible);
            assert_eq!(parts("Sidebar"), parts("Add Feed"), "sidebar visible: {visible}");
        }
    }

    #[test]
    fn each_button_label_is_the_name_in_its_tooltip() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, all_on());
        let t = UiState::new(false, false, actions::actions(&all_on())).tooltips;
        let names = [t.refresh_all, t.refresh_feed, t.next_unread, t.open_in_browser]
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
        resize(&window, 660);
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
    fn the_sidebar_button_is_named_sidebar_and_shows_the_state_by_its_glyph() {
        let window = new_window();
        show(&window);
        let button = tool_button(&window, "Sidebar");
        let toolbar = find_by_type(&window, "Toolbar");
        let glyph = || property(&toolbar, "sidebar-glyph");

        assert_eq!(button.name(), "Sidebar");
        assert_eq!(button.button.accessible_checkable(), Some(true));
        assert_eq!(button.button.accessible_checked(), Some(true));
        assert_eq!(button.tip(), tip_of("Hide Sidebar", None));
        assert_eq!(glyph(), "panel-left-close");

        click(&button.button);

        assert_eq!(button.name(), "Sidebar");
        assert_eq!(button.button.accessible_checked(), Some(false));
        assert_eq!(button.tip(), tip_of("Show Sidebar", None));
        assert_eq!(glyph(), "panel-left-open");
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

    // ── The buttons of the list header ──────────────────────────────────────────

    const MARK_ALL_READ_REASON: &str = "Select a feed, folder or source first.";

    /// Tabs to the Mark All Read button: six toolbar buttons, the pane scope, then the button.
    fn tab_to_mark_all_read(window: &AppWindow) {
        tab_through(window, 8, false);
        assert_eq!(focus_holder(window), "Mark All Read");
    }

    fn nothing_selected() -> ActionInputs {
        ActionInputs { selection: Selection::None, ..all_on() }
    }

    #[test]
    fn the_header_has_a_mark_all_read_button_in_a_rounded_group_at_the_right_end() {
        let window = new_window();
        window.set_list_header_title("Tech".into());
        window.set_list_header_detail("55 unread".into());
        show(&window);

        let headers = by_type(&window, "PaneHeader");
        let groups = by_type(&window, "HeaderGroup");
        assert_eq!(groups.len(), 1, "only the list header has a group");
        let (header, group) = (&headers[1], &groups[0]);
        assert_eq!(header_buttons(&window).len(), 2);
        let button = header_button(&window, "Mark All Read");
        assert_eq!(property(group, "radius"), "18");
        assert_eq!(size_of(group).1, 36.0);
        assert_eq!(right_edge(group), right_edge(header) - 12.0, "at the right end, inside the padding");
        let middle = |e: &ElementHandle| e.absolute_position().y + e.size().height / 2.0;
        assert_eq!(middle(group), middle(header), "centered on the header");
        assert_eq!(size_of(&button.scope), (36.0, 36.0));
        assert_eq!(
            button.scope.absolute_position().x - group.absolute_position().x,
            8.0,
            "the visible capsule starts after the 8 pixel gap"
        );
        let last = header_button(&window, "Unread only");
        assert_eq!(right_edge(&last.scope), right_edge(group), "the capsule ends at the right end");
        let title = &by_id(&window, "PaneHeader::title-text")[1];
        assert!(right_edge(title) <= group.absolute_position().x, "the name is left of the group");
        let in_sidebar = headers[0].query_descendants().match_type_name("HeaderGroup").find_all();
        assert_eq!(in_sidebar.len(), 0);
    }

    #[test]
    fn the_sidebar_title_has_the_whole_width_between_the_paddings() {
        let window = new_window();
        window.set_sidebar_header_detail("69 unread".into());
        show(&window);

        let header = &by_type(&window, "PaneHeader")[0];

        assert_eq!(property(header, "text-width"), (header.size().width - 24.0).to_string());
    }

    #[test]
    fn the_button_runs_mark_all_read_like_the_menu_item_and_l() {
        let window = new_window();
        let runs = Rc::new(Cell::new(0));
        window.on_mark_all_read({
            let runs = runs.clone();
            move || runs.set(runs.get() + 1)
        });
        show(&window);
        apply_inputs(&window, all_on());

        click(&header_button(&window, "Mark All Read").scope);
        assert_eq!(runs.get(), 1);
        click_menu_item(&window, "Article", "Mark All Read");
        assert_eq!(runs.get(), 2);
        press_key(&window, "l");
        assert_eq!(runs.get(), 3);
    }

    #[test]
    fn the_name_the_role_and_the_icon_are_kept() {
        use i_slint_backend_testing::AccessibleRole;
        let window = new_window();
        show(&window);
        apply_inputs(&window, all_on());
        let t = UiState::new(false, false, actions::actions(&all_on())).tooltips;

        let button = header_button(&window, "Mark All Read");

        assert_eq!(button.scope.accessible_role(), Some(AccessibleRole::Button));
        assert_eq!(button.name(), t.mark_all_read.name);
        assert_eq!(button.scope.accessible_checkable(), Some(false));
        assert_eq!(property(&find_by_type(&window, "ArticleList"), "mark-all-read-glyph-is-check-check"), "true");
    }

    #[test]
    fn a_disabled_button_has_a_two_line_tooltip_and_the_reason_as_description_and_an_enabled_one_has_none() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, nothing_selected());
        let button = header_button(&window, "Mark All Read");

        assert_eq!(tip_over(&window, "Mark All Read"), Some(tip_of("Mark All Read", Some(MARK_ALL_READ_REASON))));
        assert_eq!(button.tip(), tip_of("Mark All Read", Some(MARK_ALL_READ_REASON)));
        assert_eq!(button.scope.accessible_enabled(), Some(false));
        assert_eq!(button.scope.accessible_description().as_deref(), Some(MARK_ALL_READ_REASON));

        apply_inputs(&window, all_on());

        assert_eq!(tip_over(&window, "Mark All Read"), Some(tip_of("Mark All Read", None)));
        assert_eq!(button.scope.accessible_enabled(), Some(true));
        assert_eq!(button.scope.accessible_description().as_deref(), Some(""));
        window.set_mark_all_read_action(crate::ActionState { enabled: true, reason: "Stale.".into() });
        assert_eq!(button.scope.accessible_description().as_deref(), Some(""));
    }

    #[test]
    fn an_enabled_button_takes_tab_and_enter_and_space_activate_it() {
        use slint::platform::Key;
        let window = new_window();
        let runs = Rc::new(Cell::new(0));
        window.on_mark_all_read({
            let runs = runs.clone();
            move || runs.set(runs.get() + 1)
        });
        show(&window);
        apply_inputs(&window, all_on());

        tab_to_mark_all_read(&window);
        assert_eq!(shown_tooltip(&window), None, "a tooltip shows on hover only");
        press_key(&window, Key::Return);
        assert_eq!(runs.get(), 1);
        press_key(&window, " ");
        assert_eq!(runs.get(), 2);
        press_key(&window, "x");
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn a_disabled_button_takes_no_focus() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, idle_inputs());
        let button = header_button(&window, "Mark All Read");

        click(&button.scope);
        assert!(!button.focused());
        assert_eq!(focus_holder(&window), "none");

        let walked = tab_through(&window, 6, false);
        assert_eq!(walked, ["Sidebar", "Add Feed", "Refresh All", "panes", "sidebar splitter", "list splitter"]);
    }

    #[test]
    fn a_focused_header_button_that_becomes_disabled_gives_the_focus_to_the_key_scope() {
        let window = new_window();
        let steps = Rc::new(RefCell::new(Vec::new()));
        window.on_navigate_article({
            let steps = steps.clone();
            move |delta| steps.borrow_mut().push(delta)
        });
        show(&window);
        apply_inputs(&window, all_on());
        tab_to_mark_all_read(&window);

        apply_inputs(&window, nothing_selected());

        assert_eq!(focus_holder(&window), "none");
        press_key(&window, "j");
        assert_eq!(*steps.borrow(), [1], "the key scope has the keyboard focus");
        assert_eq!(window.get_focused_panel(), 1, "the pane that had focus keeps working");
    }

    #[test]
    fn n_l_j_k_and_the_arrows_work_while_the_button_has_focus() {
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
        show(&window);
        apply_inputs(&window, all_on());
        tab_to_mark_all_read(&window);

        for key in ["n", "l", "j", "k"] {
            press_key(&window, key);
        }
        press_key(&window, Key::DownArrow);
        press_key(&window, Key::UpArrow);

        assert_eq!(*calls.borrow(), ["next unread", "mark all read", "down", "up", "down", "up"]);
        assert_eq!(focus_holder(&window), "Mark All Read");
    }

    #[test]
    fn left_and_right_arrow_move_the_pane_focus_while_the_button_has_focus() {
        use slint::platform::Key;
        let window = new_window();
        let steps = Rc::new(RefCell::new(Vec::new()));
        window.on_navigate_sidebar({
            let steps = steps.clone();
            move |delta| steps.borrow_mut().push(delta)
        });
        show(&window);
        apply_inputs(&window, all_on());
        tab_to_mark_all_read(&window);

        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 0);
        press_key(&window, "j");
        assert_eq!(*steps.borrow(), [1]);
        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(focus_holder(&window), "Mark All Read");
    }

    #[test]
    fn a_click_on_the_button_does_not_change_the_focused_pane_also_while_disabled() {
        for (inputs, runs) in [(all_on(), 1), (nothing_selected(), 0)] {
            let window = new_window();
            let calls = Rc::new(Cell::new(0));
            window.on_mark_all_read({
                let calls = calls.clone();
                move || calls.set(calls.get() + 1)
            });
            show(&window);
            apply_inputs(&window, inputs);
            window.set_focused_panel(0);

            click(&header_button(&window, "Mark All Read").scope);

            assert_eq!(calls.get(), runs);
            assert_eq!(window.get_focused_panel(), 0);
            assert_eq!(focus_holder(&window), "none", "the click moves no keyboard focus");
        }
    }

    #[test]
    fn a_click_elsewhere_on_the_header_still_makes_the_list_the_focused_pane() {
        let window = new_window();
        window.set_list_header_title("Tech".into());
        show(&window);
        window.set_focused_panel(0);

        click(&by_type(&window, "PaneHeader")[1]);

        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(focus_holder(&window), "panes");
    }

    #[test]
    fn a_narrow_list_cuts_the_name_and_the_button_keeps_its_size() {
        let window = new_window();
        window.set_list_header_title("Tech".into());
        window.set_list_header_detail("55 unread".into());
        show(&window);
        let button = header_button(&window, "Mark All Read");
        let before = size_of(&button.scope);
        assert_eq!(property(&by_type(&window, "PaneHeader")[1], "title-is-cut"), "false");

        window.set_article_list_width(160.0);
        window.set_list_header_title("A very long folder name that cannot fit in the list header".into());
        show(&window);

        let header = &by_type(&window, "PaneHeader")[1];
        let group = &by_type(&window, "HeaderGroup")[0];
        assert_eq!(property(header, "title-is-cut"), "true");
        assert_eq!(size_of(&button.scope), before);
        assert_eq!(size_of(&header_button(&window, "Unread only").scope), before);
        assert_eq!(size_of(group).0, 2.0 * before.0 + 8.0, "the group is as wide as its buttons and the gap");
        assert_eq!(right_edge(group), right_edge(header) - 12.0);
        let title = &by_id(&window, "PaneHeader::title-text")[1];
        assert!(right_edge(title) <= group.absolute_position().x, "the name stops before the group");
    }

    #[test]
    fn the_focus_ring_shows_only_with_keyboard_focus() {
        let window = new_window();
        show(&window);
        apply_inputs(&window, all_on());
        let rings = || by_id(&window, "HeaderButton::ring").len();
        assert_eq!(rings(), 0);

        hover(&window, &header_button(&window, "Mark All Read").scope);
        assert_eq!(rings(), 0, "hover shows no ring");
        click(&header_button(&window, "Mark All Read").scope);
        assert_eq!(rings(), 0, "a click gives no keyboard focus");

        tab_to_mark_all_read(&window);
        assert_eq!(rings(), 1);
        tab(&window, false);
        assert_eq!(focus_holder(&window), "Unread only");
        assert_eq!(rings(), 1);
        tab(&window, false);
        assert_eq!(rings(), 0);
    }

    // ── The filter button ──────────────────────────────────────────────────────

    const FILTER_REASON: &str = "Select a feed, folder or source first.";

    /// Sets the action states and the tooltips for a list that is filtered or not.
    fn apply_filter(window: &AppWindow, inputs: ActionInputs, unread_only: bool) {
        ui_state::apply(window, &UiState::new(inputs.sync_running, unread_only, actions::actions(&inputs)));
        slint::platform::update_timers_and_animations();
    }

    /// Tabs to the filter button: six toolbar buttons, the pane scope, Mark All Read, then the button.
    fn tab_to_filter(window: &AppWindow) {
        tab_through(window, 9, false);
        assert_eq!(focus_holder(window), "Unread only");
    }

    #[test]
    fn the_list_header_has_the_filter_button_after_mark_all_read_in_the_same_group() {
        let window = new_window();
        show(&window);

        let names: Vec<_> = header_buttons(&window).iter().map(HeaderBtn::name).collect();
        assert_eq!(names, ["Mark All Read", "Unread only"]);
        let group = &by_type(&window, "HeaderGroup")[0];
        let in_group = group.query_descendants().match_type_name("HeaderButton").find_all();
        assert_eq!(in_group.len(), 2, "both buttons are in the one group");
        let (first, second) = (header_button(&window, "Mark All Read"), header_button(&window, "Unread only"));
        assert_eq!(size_of(&second.scope), (36.0, 36.0));
        assert_eq!(second.scope.absolute_position().x, first.scope.absolute_position().x + 36.0);
        assert_eq!(second.scope.absolute_position().y, first.scope.absolute_position().y);
        assert_eq!(size_of(group).0, 2.0 * 36.0 + 8.0);
    }

    #[test]
    fn the_filter_button_is_named_unread_only_and_is_checked_while_the_filter_is_on() {
        use i_slint_backend_testing::AccessibleRole;
        let window = new_window();
        show(&window);
        let filter_inputs = || ActionInputs { selection: Selection::Folder { source_id: 1, folder_id: 1 }, ..all_on() };
        let button = header_button(&window, "Unread only");

        apply_filter(&window, filter_inputs(), false);
        assert_eq!(button.name(), "Unread only");
        assert_eq!(button.scope.accessible_role(), Some(AccessibleRole::Button));
        assert_eq!(button.scope.accessible_checkable(), Some(true));
        assert_eq!(button.scope.accessible_checked(), Some(false));

        apply_filter(&window, filter_inputs(), true);
        assert_eq!(button.name(), "Unread only", "the name does not follow the state");
        assert_eq!(button.scope.accessible_checked(), Some(true));
        assert_eq!(header_button(&window, "Mark All Read").scope.accessible_checkable(), Some(false));
    }

    #[test]
    fn the_disc_shows_while_the_filter_is_on_and_not_while_it_is_off() {
        let window = new_window();
        show(&window);
        let button = header_button(&window, "Unread only");
        let discs = || by_id(&window, "HeaderButton::disc");
        let pane = window.global::<crate::Sel>().get_pane();
        let text = window.global::<crate::Sel>().get_secondary();
        let same_rgb = |a: slint::Color, b: slint::Color| (a.red(), a.green(), a.blue()) == (b.red(), b.green(), b.blue());

        apply_filter(&window, all_on(), false);
        assert_eq!(property(&button.header, "disc-shown"), "false");
        assert_eq!(discs().len(), 0);
        let glyph = color_of(&button.header, "glyph-color");
        assert_eq!(glyph, color_of(&button.header, "disc-color"), "the icon is in the text color");
        assert!(same_rgb(glyph, text));

        apply_filter(&window, all_on(), true);
        assert_eq!(property(&button.header, "disc-shown"), "true");
        let disc = discs();
        assert_eq!(disc.len(), 1, "only the filter button has a disc");
        assert_eq!(size_of(&disc[0]), (28.0, 28.0));
        let (b, d) = (button.scope.absolute_position(), disc[0].absolute_position());
        assert_eq!((d.x - b.x, d.y - b.y), (4.0, 4.0), "centered in the 36 pixel slot");
        assert!(same_rgb(color_of(&button.header, "disc-color"), text), "the disc is in the text color");
        assert_eq!(color_of(&button.header, "glyph-color"), pane, "the icon is in the pane color");
        assert_eq!(property(&header_button(&window, "Mark All Read").header, "disc-shown"), "false");
    }

    #[test]
    fn with_nothing_selected_the_button_is_off_unchecked_and_disabled_with_a_two_line_tooltip_and_the_reason_as_description() {
        let window = new_window();
        show(&window);
        apply_filter(&window, nothing_selected(), false);
        let button = header_button(&window, "Unread only");

        assert_eq!(tip_over(&window, "Unread only"), Some(tip_of("Hide Read Articles", Some(FILTER_REASON))));
        assert_eq!(button.tip(), tip_of("Hide Read Articles", Some(FILTER_REASON)));
        assert_eq!(button.scope.accessible_enabled(), Some(false));
        assert_eq!(button.scope.accessible_checked(), Some(false));
        assert_eq!(button.scope.accessible_description().as_deref(), Some(FILTER_REASON));

        apply_filter(&window, all_on(), false);

        assert_eq!(button.scope.accessible_enabled(), Some(true));
        assert_eq!(button.scope.accessible_description().as_deref(), Some(""));
        assert_eq!(tip_over(&window, "Unread only"), Some(tip_of("Hide Read Articles", None)));
    }

    #[test]
    fn the_filter_button_takes_focus_keys_and_clicks_as_mark_all_read_does() {
        use slint::platform::Key;
        let window = new_window();
        let toggles = Rc::new(Cell::new(0));
        window.on_toggle_unread_filter({
            let toggles = toggles.clone();
            move || toggles.set(toggles.get() + 1)
        });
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
            move |_| calls.borrow_mut().push("sidebar")
        });
        show(&window);
        apply_filter(&window, all_on(), false);
        let button = header_button(&window, "Unread only");

        tab_to_filter(&window);
        press_key(&window, Key::Return);
        press_key(&window, " ");
        press_key(&window, "x");
        assert_eq!(toggles.get(), 2, "Enter and Space, and no other key");
        for key in ["n", "l", "j", "k"] {
            press_key(&window, key);
        }
        assert_eq!(*calls.borrow(), ["next unread", "mark all read", "down", "up"]);
        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 0);
        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(focus_holder(&window), "Unread only");

        apply_filter(&window, nothing_selected(), false);
        assert_eq!(focus_holder(&window), "none", "a focus on a button that turns disabled goes to the key scope");
        press_key(&window, "j");
        assert_eq!(calls.borrow().last(), Some(&"down"));
        click(&button.scope);
        assert!(!button.focused());
        let walked = tab_through(&window, 12, false);
        assert!(walked.contains(&"panes".to_string()));
        assert!(!walked.contains(&"Unread only".to_string()), "disabled, the button is no stop: {walked:?}");
    }

    #[test]
    fn a_click_on_the_filter_button_does_not_change_the_focused_pane_also_while_disabled() {
        for (inputs, runs) in [(all_on(), 1), (nothing_selected(), 0)] {
            let window = new_window();
            let toggles = Rc::new(Cell::new(0));
            window.on_toggle_unread_filter({
                let toggles = toggles.clone();
                move || toggles.set(toggles.get() + 1)
            });
            show(&window);
            apply_filter(&window, inputs, false);
            window.set_focused_panel(0);

            click(&header_button(&window, "Unread only").scope);

            assert_eq!(toggles.get(), runs);
            assert_eq!(window.get_focused_panel(), 0);
            assert_eq!(focus_holder(&window), "none", "the click moves no keyboard focus");
        }
    }

    #[test]
    fn the_filter_icon_is_list_filter_and_mark_all_read_is_check_check() {
        let window = new_window();
        show(&window);
        let list = find_by_type(&window, "ArticleList");

        assert_eq!(property(&list, "filter-glyph-is-list-filter"), "true");
        assert_eq!(property(&list, "mark-all-read-glyph-is-check-check"), "true");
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
                .iter()
                .map(|b| b.accessible_label().unwrap_or_default().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(in_view(&window), ["Star"], "the Star button is the only button in the view");

        let all = i_slint_backend_testing::ElementQuery::from_root(&window)
            .match_accessible_label("Open in Browser")
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::Button)
            .find_all();
        assert_eq!(all.len(), 1, "only the toolbar button");
    }

    // ── Headers, rows and the unread dot ────────────────────────────────────────

    fn by_id(window: &AppWindow, id: &str) -> Vec<ElementHandle> {
        i_slint_backend_testing::ElementQuery::from_root(window).match_id(id).find_all()
    }

    fn list_items(window: &AppWindow) -> Vec<ElementHandle> {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
            .find_all()
    }

    fn row_of(kind: SidebarKind, id: i32, title: &str, unread: i32) -> FeedListItem {
        FeedListItem {
            kind,
            id,
            source_id: 1,
            title: title.into(),
            unread_count: unread,
            is_expanded: true,
            indent: 0,
            ..Default::default()
        }
    }

    fn article_row(id: i32, title: &str, read: bool) -> crate::ArticleItem {
        crate::ArticleItem {
            id,
            feed_id: 1,
            feed_name: "Alpha".into(),
            title: title.into(),
            published_at: "Jan 02, 2026".into(),
            is_read: read,
            is_starred: false,
            ..Default::default()
        }
    }

    fn set_articles(window: &AppWindow, rows: Vec<crate::ArticleItem>) {
        window.set_article_items(ModelRc::new(VecModel::from(rows)));
    }

    #[test]
    fn both_headers_are_52_pixels_high_and_the_lines_under_them_are_level() {
        let window = new_window();
        window.set_sidebar_header_detail("69 unread".into());
        window.set_list_header_title("Tech".into());
        window.set_list_header_detail("55 unread".into());
        show(&window);

        let headers = by_type(&window, "PaneHeader");
        assert_eq!(headers.len(), 2);
        let feed_list = find_by_type(&window, "FeedList");
        let article_list = find_by_type(&window, "ArticleList");
        assert_eq!(headers[0].absolute_position(), feed_list.absolute_position());
        assert_eq!(headers[1].absolute_position(), article_list.absolute_position());
        assert_eq!(headers[0].size().height, 52.0);
        assert_eq!(headers[1].size().height, 52.0);
        let bottom = |e: &ElementHandle| e.absolute_position().y + e.size().height;
        assert_eq!(bottom(&headers[0]), bottom(&headers[1]), "the lines under the headers are level");
        assert_eq!(headers[0].size().width, feed_list.size().width);
        assert_eq!(headers[1].size().width, article_list.size().width);
        let in_view = find_by_type(&window, "ArticleView").query_descendants().match_type_name("PaneHeader").find_all();
        assert_eq!(in_view.len(), 0, "no header over the view");

        let texts = by_id(&window, "PaneHeader::title-text");
        let details = by_id(&window, "PaneHeader::detail-text");
        let label = |e: &ElementHandle| e.accessible_label().unwrap().to_string();
        assert_eq!(texts.iter().map(label).collect::<Vec<_>>(), ["Feeds", "Tech"]);
        assert_eq!(details.iter().map(label).collect::<Vec<_>>(), ["69 unread", "55 unread"]);
    }

    fn assert_two_lines(header: &ElementHandle, title: &ElementHandle, detail: &ElementHandle) {
        assert_eq!(title.absolute_position().x, detail.absolute_position().x, "same left edge");
        assert!(
            title.absolute_position().y + title.size().height <= detail.absolute_position().y,
            "the name is above the count"
        );
        let top = title.absolute_position().y - header.absolute_position().y;
        let bottom = header.absolute_position().y + header.size().height
            - (detail.absolute_position().y + detail.size().height);
        assert!((top - bottom).abs() <= 1.0, "the two lines are centered: {top} above, {bottom} below");
    }

    #[test]
    fn the_name_is_above_the_count_13_bold_and_12_secondary() {
        let window = new_window();
        window.set_list_header_title("Tech".into());
        window.set_list_header_detail("55 unread".into());
        show(&window);

        let header = &by_type(&window, "PaneHeader")[1];
        let title = &by_id(&window, "PaneHeader::title-text")[1];
        let detail = &by_id(&window, "PaneHeader::detail-text")[1];
        assert_two_lines(header, title, detail);
        assert_eq!(property(header, "title-size"), "13");
        assert_eq!(property(header, "detail-size"), "12");
        assert_eq!(property(header, "title-weight"), "700");
        assert_eq!(hex(color_of(header, "detail-color")), hex(secondary(&window)));
        assert_ne!(hex(color_of(header, "title-color")), hex(secondary(&window)));
        assert!(title.size().height > detail.size().height, "the larger text makes the taller line");
    }

    #[test]
    fn a_long_title_is_cut_and_the_count_stays_whole() {
        let window = new_window();
        window.set_list_header_title("Tech".into());
        window.set_list_header_detail("1234 unread".into());
        show(&window);
        let before = by_id(&window, "PaneHeader::detail-text")[1].size();
        let short_title_height = by_id(&window, "PaneHeader::title-text")[1].size().height;
        assert_eq!(property(&by_type(&window, "PaneHeader")[1], "title-is-cut"), "false");
        window.set_article_list_width(160.0);
        window.set_list_header_title("A very long folder name that cannot fit in the list header".into());
        show(&window);

        let header = &by_type(&window, "PaneHeader")[1];
        let title = &by_id(&window, "PaneHeader::title-text")[1];
        let detail = &by_id(&window, "PaneHeader::detail-text")[1];
        let right = |e: &ElementHandle| e.absolute_position().x + e.size().width;
        assert!(right(title) <= right(header) - 12.0, "the title stays inside the padding");
        assert!(right(detail) <= right(header) - 12.0, "the count stays inside the padding");
        assert_eq!(title.size().height, short_title_height, "the title is still one line");
        assert_eq!(property(header, "title-is-cut"), "true");
        assert_eq!(property(header, "title-elides"), "true", "the cut shows an ellipsis");
        assert_eq!(detail.size().height, before.height, "the count keeps its height");
        assert_eq!(detail.accessible_label().as_deref(), Some("1234 unread"));
        assert_two_lines(header, title, detail);
    }

    #[test]
    fn no_selection_has_a_title_and_no_count_and_keeps_the_height() {
        let window = new_window();
        show(&window);
        let header = &by_type(&window, "PaneHeader")[1];
        let title = &by_id(&window, "PaneHeader::title-text")[1];
        let detail = &by_id(&window, "PaneHeader::detail-text")[1];
        assert_eq!(title.accessible_label().as_deref(), Some("No selection"));
        assert_eq!(detail.accessible_label().as_deref().unwrap_or(""), "");
        assert_eq!(header.size().height, 52.0);

        window.set_list_header_title("Tech".into());
        window.set_list_header_detail("55 unread".into());
        show(&window);
        assert_eq!(by_type(&window, "PaneHeader")[1].size().height, 52.0, "the same height with a count");
    }

    #[test]
    fn the_sidebar_header_has_the_same_two_lines_and_no_buttons() {
        let window = new_window();
        window.set_sidebar_header_detail("69 unread".into());
        show(&window);

        let header = &by_type(&window, "PaneHeader")[0];
        let title = &by_id(&window, "PaneHeader::title-text")[0];
        let detail = &by_id(&window, "PaneHeader::detail-text")[0];
        assert_eq!(title.accessible_label().as_deref(), Some("Feeds"));
        assert_eq!(detail.accessible_label().as_deref(), Some("69 unread"));
        assert_two_lines(header, title, detail);
        let buttons = header
            .query_descendants()
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::Button)
            .find_all();
        assert_eq!(buttons.len(), 0, "no buttons in the sidebar header");
    }

    #[test]
    fn the_list_header_says_no_selection_in_a_new_window() {
        let window = new_window();
        show(&window);
        let texts = by_id(&window, "PaneHeader::title-text");
        assert_eq!(texts[1].accessible_label().as_deref(), Some("No selection"));
    }

    #[test]
    fn a_hidden_sidebar_takes_its_header_with_it() {
        let window = new_window();
        show(&window);
        assert_eq!(by_type(&window, "PaneHeader").len(), 2);

        hide_sidebar(&window);
        settle();

        assert_eq!(by_type(&window, "PaneHeader").len(), 1);
    }

    fn by_type(window: &AppWindow, type_name: &str) -> Vec<ElementHandle> {
        i_slint_backend_testing::ElementQuery::from_root(window).match_type_name(type_name).find_all()
    }

    #[test]
    fn the_sidebar_rows_are_32_32_and_32_pixels_high() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![
            row_of(SidebarKind::Source, 1, "Source", 0),
            row_of(SidebarKind::Folder, 2, "Folder", 0),
            row_of(SidebarKind::Feed, 3, "Feed", 0),
        ])));
        show(&window);

        let heights: Vec<f32> = list_items(&window).iter().map(|row| row.size().height).collect();

        assert_eq!(heights, [32.0, 32.0, 32.0]);
    }

    #[test]
    fn a_selected_sidebar_row_is_a_rounded_rectangle_inset_6_and_30_high_so_rows_are_2_pixels_apart() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![
            row_of(SidebarKind::Folder, 2, "Folder", 0),
            row_of(SidebarKind::Feed, 3, "Feed", 0),
        ])));
        window.set_selected_folder_id(2);
        window.set_selected_folder_source_id(1);
        window.set_selected_feed_id(3);
        show(&window);

        let rows = list_items(&window);
        let selections = by_id(&window, "FeedList::selection");
        assert_eq!(selections.len(), 2);
        for (row, selection) in rows.iter().zip(&selections) {
            let (row_at, at) = (row.absolute_position(), selection.absolute_position());
            assert_eq!((at.x - row_at.x, at.y - row_at.y), (6.0, 1.0));
            assert_eq!(size_of(selection), (row.size().width - 12.0, 30.0));
            assert_eq!(property(selection, "radius"), "6");
        }
        let (first, second) = (selections[0].absolute_position().y, selections[1].absolute_position().y);
        assert_eq!(second - (first + 30.0), 2.0, "rows are 2 pixels apart");
    }

    fn pointer_click(window: &AppWindow, x: f32, y: f32) {
        use slint::platform::{PointerEventButton::Left, WindowEvent};
        let position = slint::LogicalPosition::new(x, y);
        let w = window.window();
        w.dispatch_event(WindowEvent::PointerMoved { position });
        w.dispatch_event(WindowEvent::PointerPressed { position, button: Left });
        w.dispatch_event(WindowEvent::PointerReleased { position, button: Left });
    }

    #[test]
    fn the_sidebar_list_starts_6_pixels_below_the_header_and_the_space_does_not_scroll() {
        let window = new_window();
        let rows: Vec<_> = (0..40).map(|id| row_of(SidebarKind::Feed, id, "Feed", 0)).collect();
        window.set_feed_items(ModelRc::new(VecModel::from(rows)));
        show(&window);
        let header = by_type(&window, "PaneHeader").remove(0);
        let header_end = header.absolute_position().y + header.size().height;

        let first = || list_items(&window).remove(0).absolute_position().y;
        assert_eq!(first(), header_end + 6.0, "the first row");

        window.invoke_show_sidebar_row(39);
        assert!(first() < header_end, "the rows scroll up under the header");
        let list = find_by_type(&window, "ListView");
        assert_eq!(list.absolute_position().y, header_end + 6.0, "the list stays 6 pixels below the header");
        assert!(first() < list.absolute_position().y, "a scrolled row is clipped at the list, not at the header");
    }

    /// A time text that is wide, so that a list of the minimum width has little room for the name.
    const WIDE_TIME: &str = "Wednesday, September 30, 2026";

    fn row_at(window: &AppWindow, index: usize) -> ElementHandle {
        by_id(window, "ArticleList::row").remove(index)
    }

    /// The x of an element from the left edge of its row.
    fn x_in_row(window: &AppWindow, element: &ElementHandle) -> f32 {
        element.absolute_position().x - row_at(window, 0).absolute_position().x
    }

    fn text_of(window: &AppWindow, id: &str) -> ElementHandle {
        by_id(window, &format!("ArticleList::{id}")).remove(0)
    }

    fn right_edge(element: &ElementHandle) -> f32 {
        element.absolute_position().x + element.size().width
    }

    fn flag(element: &ElementHandle, name: &str) -> bool {
        property(element, name) == "true"
    }

    fn number(element: &ElementHandle, name: &str) -> f32 {
        property(element, name).parse().unwrap()
    }

    /// A window that shows one article row, with no icons.
    fn window_with_row(row: crate::ArticleItem) -> AppWindow {
        let window = new_window();
        set_articles(&window, vec![row]);
        show(&window);
        window
    }

    #[test]
    fn the_article_rows_are_90_pixels_high_with_padding_10_10_and_12() {
        let window = new_window();
        let dated = crate::ArticleItem { published_at: "20:05".into(), ..article_row(2, "Two", true) };
        set_articles(&window, vec![article_row(1, "One", false), dated]);
        show(&window);

        let heights: Vec<f32> = list_items(&window).iter().map(|row| row.size().height).collect();
        assert_eq!(heights, [90.0, 90.0]);

        let row = row_at(&window, 0);
        let (top, right) = (row.absolute_position().y, right_edge(&row));
        let column = text_of(&window, "col");
        assert_eq!(column.absolute_position().y, top + 10.0, "padding at the top");
        assert_eq!(column.size().height, 90.0 - 10.0 - 10.0, "padding at the bottom");
        assert_eq!(right_edge(&column), right - 12.0, "padding at the right");
        assert_eq!(right_edge(&text_of(&window, "time")), right - 12.0, "the time ends at the padding");
    }

    #[test]
    fn the_selected_row_is_a_rounded_rectangle_of_radius_6_inset_6_and_88_high() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "One", false), article_row(2, "Two", false)]);
        window.set_selected_article_id(1);
        show(&window);

        let selections = by_id(&window, "ArticleList::selection");
        assert_eq!(selections.len(), 2);
        for (index, selection) in selections.iter().enumerate() {
            let row = row_at(&window, index);
            let (row_pos, at) = (row.absolute_position(), selection.absolute_position());
            assert_eq!(at.x - row_pos.x, 6.0, "inset from the left edge");
            assert_eq!(size_of(selection), (row.size().width - 12.0, 88.0));
            assert_eq!(property(selection, "radius"), "6");
        }
    }

    #[test]
    fn the_rectangle_is_1_pixel_below_the_top_and_two_neighbors_are_2_pixels_apart() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "One", false), article_row(2, "Two", false)]);
        show(&window);

        let selections = by_id(&window, "ArticleList::selection");
        for (index, selection) in selections.iter().enumerate() {
            let row = row_at(&window, index);
            assert_eq!(selection.absolute_position().y - row.absolute_position().y, 1.0);
            assert_eq!(row.size().height - selection.size().height - 1.0, 1.0, "1 pixel above the bottom");
        }
        let (first, second) = (selections[0].absolute_position().y, selections[1].absolute_position().y);
        assert_eq!(second - (first + 88.0), 2.0, "rows are 2 pixels apart");
    }

    #[test]
    fn a_row_has_no_divider() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "One", false), article_row(2, "Two", true)]);
        show(&window);

        for row in by_id(&window, "ArticleList::row") {
            let bottom = row.absolute_position().y + row.size().height;
            let lines: Vec<_> = row
                .query_descendants()
                .find_all()
                .into_iter()
                .filter(|e| e.size().height == 1.0 && e.absolute_position().y + 1.0 == bottom)
                .collect();
            assert!(lines.is_empty(), "an element of height 1 sits at the bottom of the row");
        }
    }

    #[test]
    fn the_content_starts_6_pixels_right_of_the_row_edge_and_the_dot_gutter_at_the_rectangle_edge() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "Unread", false)]);
        show(&window);

        let (gutter, selection) = (text_of(&window, "gutter"), text_of(&window, "selection"));
        assert_eq!(x_in_row(&window, &gutter), 6.0);
        assert_eq!(gutter.absolute_position().x, selection.absolute_position().x, "the gutter starts at the rectangle");
        assert_eq!(x_in_row(&window, &text_of(&window, "title")), 6.0 + 20.0);
    }

    #[test]
    fn the_right_top_and_bottom_padding_and_the_icon_gutter_and_dot_sizes_stay() {
        let window = new_window();
        window.set_list_show_icons(true);
        let mut row = article_row(1, "One", false);
        row.icon = sample_icon(64, 64);
        row.has_icon = true;
        set_articles(&window, vec![row]);
        show(&window);

        let (row, column) = (row_at(&window, 0), text_of(&window, "col"));
        assert_eq!(column.absolute_position().y, row.absolute_position().y + 10.0, "top padding");
        assert_eq!(column.size().height, 90.0 - 10.0 - 10.0, "bottom padding");
        assert_eq!(right_edge(&column), right_edge(&row) - 12.0, "right padding");
        assert_eq!(size_of(&text_of(&window, "icon")), (46.0, 46.0));
        assert_eq!(size_of(&text_of(&window, "gutter")).0, 20.0);
        assert_eq!(size_of(&text_of(&window, "dot")), (8.0, 8.0));
    }

    #[test]
    fn the_fill_is_the_accent_in_a_focused_pane_and_gray_in_another_and_none_for_an_unselected_row() {
        let window = new_window();
        set_articles(&window, vec![article_row(5, "Chosen", false), article_row(6, "Other", false)]);
        window.set_selected_article_id(5);
        show(&window);
        let selections = by_id(&window, "ArticleList::selection");

        window.set_focused_panel(1);
        let accent = color_of(&selections[0], "fill");
        assert_eq!(accent.alpha(), 255);
        assert_ne!(hex(accent), hex(unfocused(&window)), "the accent is not the gray");
        assert_eq!(hex(accent), hex(color_of(&row_at(&window, 0), "fill-color")), "the accent of the row");
        assert_eq!(color_of(&selections[1], "fill").alpha(), 0, "none for an unselected row");

        window.set_focused_panel(0);
        assert_eq!(hex(color_of(&selections[0], "fill")), hex(unfocused(&window)), "gray in another pane");
        assert_eq!(color_of(&selections[1], "fill").alpha(), 0);
    }

    #[test]
    fn the_row_height_is_90_pixels() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "One", false)]);
        show(&window);

        assert_eq!(size_of(&row_at(&window, 0)).1, 90.0);
    }

    #[test]
    fn an_unselected_row_draws_no_fill_at_all_in_the_inset_and_the_row_keeps_its_click_area() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "One", false), article_row(2, "Two", false)]);
        show(&window);
        let clicked = Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = clicked.clone();
        window.on_article_selected(move |id| sink.borrow_mut().push(id));
        let row = row_at(&window, 1);
        let at = row.absolute_position();

        assert_eq!(color_of(&row, "fill-color").alpha(), 0);
        pointer_click(&window, at.x + 2.0, at.y + 0.5);

        assert_eq!(*clicked.borrow(), [2], "a click at the row edge selects the row");
    }

    #[test]
    fn the_rectangle_follows_the_list_width() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "One", false)]);
        show(&window);
        resize(&window, 660);
        let narrow = shown(&window).1;
        let row = row_at(&window, 0);
        assert_eq!(size_of(&text_of(&window, "selection")).0, row.size().width - 12.0);
        assert_eq!(row.size().width, narrow);

        resize(&window, 1100);
        window.set_article_list_width(400.0);

        let row = row_at(&window, 0);
        assert_eq!(size_of(&text_of(&window, "selection")).0, row.size().width - 12.0);
        assert!(row.size().width > narrow);
    }

    #[test]
    fn the_dot_is_8_pixels_in_a_20_pixel_gutter_and_on_the_top_line_and_a_read_row_keeps_the_gutter() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "Unread", false), article_row(2, "Read", true)]);
        show(&window);

        let gutters = by_id(&window, "ArticleList::gutter");
        assert_eq!(gutters.iter().map(|g| g.size().width).collect::<Vec<_>>(), [20.0, 20.0]);
        let dots = by_id(&window, "ArticleList::dot");
        assert_eq!(dots.len(), 1, "a read row has no dot");
        assert_eq!(size_of(&dots[0]), (8.0, 8.0));
        let center_x = |e: &ElementHandle| e.absolute_position().x + e.size().width / 2.0;
        let center_y = |e: &ElementHandle| e.absolute_position().y + e.size().height / 2.0;
        assert_eq!(center_x(&dots[0]), center_x(&gutters[0]), "centered in the gutter");
        let top_line = by_id(&window, "ArticleList::top-line").remove(0);
        assert_eq!(size_of(&top_line).1, 16.0);
        assert_eq!(center_y(&dots[0]), center_y(&top_line), "centered on the top line");
        let titles = by_id(&window, "ArticleList::title");
        assert_eq!(titles[0].absolute_position().x, titles[1].absolute_position().x, "a read title lines up");
        let rows = by_id(&window, "ArticleList::row");
        assert_eq!(property(&rows[0], "title-weight"), "700");
        assert_eq!(property(&rows[1], "title-weight"), "400");
    }

    #[test]
    fn a_read_row_loses_its_dot_and_its_bold_and_keeps_its_gutter() {
        let window = new_window();
        let model = Rc::new(VecModel::from(vec![article_row(1, "One", false)]));
        window.set_article_items(ModelRc::from(model.clone()));
        show(&window);
        assert_eq!(by_id(&window, "ArticleList::dot").len(), 1);
        let title_x = text_of(&window, "title").absolute_position().x;

        model.set_row_data(0, article_row(1, "One", true));

        assert_eq!(by_id(&window, "ArticleList::dot").len(), 0);
        assert_eq!(property(&row_at(&window, 0), "title-weight"), "400");
        assert_eq!(text_of(&window, "title").absolute_position().x, title_x);
        assert_eq!(size_of(&text_of(&window, "gutter")).0, 20.0);
    }

    #[test]
    fn the_icon_is_46_pixels_with_radius_8_and_10_pixels_before_the_text() {
        let window = new_window();
        window.set_list_show_icons(true);
        let mut row = article_row(1, "One", false);
        row.icon = sample_icon(64, 64);
        row.has_icon = true;
        set_articles(&window, vec![row]);
        show(&window);

        let icon = text_of(&window, "icon");
        assert_eq!(size_of(&icon), (46.0, 46.0));
        assert_eq!(property(&icon, "corner"), "8");
        assert_eq!(x_in_row(&window, &icon), 26.0, "right after the left padding and the gutter");
        assert_eq!(x_in_row(&window, &text_of(&window, "col")), 6.0 + 20.0 + 46.0 + 10.0);
        assert_eq!(icon.absolute_position().y, row_at(&window, 0).absolute_position().y + 10.0, "at the top padding");
    }

    #[test]
    fn the_icon_and_its_slot_show_only_while_show_icons_is_true() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "One", false), article_row(2, "Two", true)]);
        show(&window);

        assert_eq!(by_id(&window, "ArticleList::icon").len(), 0, "no icon while show-icons is false");
        assert_eq!(x_in_row(&window, &text_of(&window, "title")), 26.0, "the text starts after the left padding and the gutter");

        window.set_list_show_icons(true);

        assert_eq!(by_id(&window, "ArticleList::icon").len(), 2);
        assert_eq!(x_in_row(&window, &text_of(&window, "title")), 82.0);

        window.set_list_show_icons(false);
        assert_eq!(by_id(&window, "ArticleList::icon").len(), 0);
        assert_eq!(x_in_row(&window, &text_of(&window, "title")), 26.0);
    }

    #[test]
    fn a_row_with_no_icon_shows_the_glyph_and_a_row_with_an_icon_shows_it_as_given() {
        let window = new_window();
        window.set_list_show_icons(true);
        let mut with = article_row(1, "With", false);
        with.icon = sample_icon(16, 16);
        with.has_icon = true;
        set_articles(&window, vec![with, article_row(2, "Without", false)]);
        show(&window);

        assert_eq!(by_id(&window, "SiteIcon::art").len(), 1);
        assert_eq!(by_id(&window, "SiteIcon::glyph").len(), 1);
        assert_eq!(size_of(&find_by_id(&window, "SiteIcon::art")), (46.0, 46.0), "a 16 pixel icon is not capped");
    }

    #[test]
    fn the_top_line_has_the_name_at_the_left_and_the_whole_time_at_the_right() {
        let row = crate::ArticleItem { published_at: "Jan 02, 2026".into(), ..article_row(1, "One", false) };
        let window = window_with_row(row);

        let (name, time, column) = (text_of(&window, "name-text"), text_of(&window, "time"), text_of(&window, "col"));

        assert_eq!(name.absolute_position().x, column.absolute_position().x, "the name starts the line");
        assert_eq!(right_edge(&time), right_edge(&column), "the time ends the line");
        assert!(time.size().width > 0.0);
        assert!(right_edge(&name) <= time.absolute_position().x, "the name ends before the time");
        assert!(flag(&row_at(&window, 0), "name-shown"));
    }

    #[test]
    fn a_long_feed_name_is_cut_and_the_time_stays_whole() {
        let mut row = article_row(1, "One", false);
        let window = window_with_row(row.clone());
        let whole = text_of(&window, "time").size().width;

        row.feed_name = "https://a-very-long-feed-address.example.com/with/a/long/path/feed.xml".into();
        set_articles(&window, vec![row]);

        let (name, time) = (text_of(&window, "name-text"), text_of(&window, "time"));
        assert!(whole > 0.0);
        assert_eq!(time.size().width, whole, "the time keeps the width it has next to a short name");
        assert!(right_edge(&name) <= time.absolute_position().x - 8.0 + 0.01, "the name ends 8 pixels before the time");
        assert!(name.size().width < 300.0, "the name is cut");
        assert!(flag(&row_at(&window, 0), "name-cut"));
    }

    /// A window with a row whose room for the feed name is `room` pixels, with no icons.
    fn window_with_room(room: f32) -> AppWindow {
        let row = crate::ArticleItem { published_at: WIDE_TIME.into(), ..article_row(1, "One", false) };
        let window = window_with_row(row);
        resize(&window, 1100);
        let time = text_of(&window, "time").size().width;
        // The text column is the list less the left padding, the gutter and the right padding.
        window.set_article_list_width(6.0 + 20.0 + 12.0 + time + 8.0 + room);
        window
    }

    #[test]
    fn the_name_hides_under_14_pixels_of_room_and_shows_from_14() {
        for (room, shown) in [(13.0, false), (14.0, true), (15.0, true)] {
            let window = window_with_room(room);
            let row = row_at(&window, 0);

            let measured = number(&row, "name-room");

            assert!((measured - room).abs() < 0.01, "room {measured} for {room}");
            assert_eq!(flag(&row, "name-shown"), measured >= 14.0, "room {room}");
            assert_eq!(flag(&row, "name-shown"), shown, "room {room}");
            assert!(flag(&row, "name-cut"), "a name with no room is cut or hidden");
        }
    }

    #[test]
    fn the_8_pixel_gap_stays_when_the_row_has_no_date() {
        let row = crate::ArticleItem { published_at: "".into(), ..article_row(1, "One", false) };
        let window = window_with_row(row);

        let (row, time, column) = (row_at(&window, 0), text_of(&window, "time"), text_of(&window, "col"));

        assert_eq!(time.size().width, 0.0);
        assert_eq!(number(&row, "name-room"), column.size().width - 8.0);
        assert!(flag(&row, "name-shown"), "the name still shows");
    }

    #[test]
    fn the_top_line_has_no_list_width_threshold() {
        let window = window_with_row(article_row(1, "One", false));
        resize(&window, 1100);
        let mut seen = Vec::new();
        for width in [239.0, 240.0] {
            window.set_article_list_width(width);
            let row = row_at(&window, 0);
            seen.push((flag(&row, "name-shown"), number(&row, "name-room") + 1.0 - width));
        }
        assert_eq!(seen[0].0, seen[1].0);
        assert_eq!(seen[0].1, seen[1].1, "the room follows the width at both");
        assert!(seen[0].0);
    }

    #[test]
    fn a_narrow_list_keeps_the_time_whole_and_hides_the_name() {
        let row = crate::ArticleItem { published_at: "Jan 02, 2026".into(), ..article_row(1, "One", false) };
        let window = new_window();
        window.set_list_show_icons(true);
        set_articles(&window, vec![row]);
        show(&window);
        resize(&window, 660);
        assert_eq!(shown(&window).1, 180.0);

        let (row, time, column) = (row_at(&window, 0), text_of(&window, "time"), text_of(&window, "col"));

        assert_eq!(column.size().width, 180.0 - 6.0 - 20.0 - 46.0 - 10.0 - 12.0, "86 pixels");
        assert!(!flag(&row, "name-shown"));
        assert!(time.absolute_position().x >= column.absolute_position().x, "the time is not cut at the left");
        assert_eq!(right_edge(&time), right_edge(&column));
        assert!(right_edge(&column) <= right_edge(&row) - 12.0);
    }

    fn starred(row: crate::ArticleItem) -> crate::ArticleItem {
        crate::ArticleItem { is_starred: true, ..row }
    }

    #[test]
    fn a_starred_row_shows_a_14_pixel_star_in_an_18_pixel_slot_4_pixels_from_the_slot_start() {
        let window = window_with_row(starred(article_row(1, "One", false)));

        let (slot, star, column) = (text_of(&window, "star-slot"), text_of(&window, "star"), text_of(&window, "col"));

        assert_eq!((slot.size().width, slot.size().height), (18.0, 16.0));
        assert_eq!((star.size().width, star.size().height), (14.0, 14.0));
        assert_eq!(star.absolute_position().x - slot.absolute_position().x, 4.0);
        assert_eq!(right_edge(&slot), right_edge(&column), "the slot ends the line");
        assert_eq!(star.absolute_position().y - slot.absolute_position().y, 1.0, "centered on the top line");
        assert!(flag(&slot, "glyph-is-star-filled"));
    }

    #[test]
    fn an_unstarred_row_has_no_star_and_its_time_is_where_it_was() {
        let window = window_with_row(article_row(1, "One", false));

        assert!(by_id(&window, "ArticleList::star-slot").is_empty());
        assert!(by_id(&window, "ArticleList::star").is_empty());
        assert_eq!(right_edge(&text_of(&window, "time")), right_edge(&text_of(&window, "col")));
    }

    #[test]
    fn a_starred_row_has_its_time_18_pixels_further_left_and_the_stars_of_dated_rows_share_one_column() {
        let window = new_window();
        let short = crate::ArticleItem { published_at: "20:05".into(), ..article_row(1, "One", false) };
        let long = crate::ArticleItem { published_at: WIDE_TIME.into(), ..article_row(2, "Two", false) };
        set_articles(&window, vec![starred(short), starred(long)]);
        show(&window);

        let times = by_id(&window, "ArticleList::time");
        let stars = by_id(&window, "ArticleList::star");
        let columns = by_id(&window, "ArticleList::col");
        assert_eq!((times.len(), stars.len()), (2, 2));
        for i in 0..2 {
            assert_eq!(right_edge(&times[i]), right_edge(&columns[i]) - 18.0, "row {i}");
        }
        assert_eq!(stars[0].absolute_position().x, stars[1].absolute_position().x, "one column");
        assert_ne!(times[0].size().width, times[1].size().width);
    }

    #[test]
    fn the_feed_name_yields_to_the_slot_and_the_time_is_never_clipped() {
        let window = window_with_room(40.0);
        let row = crate::ArticleItem { published_at: WIDE_TIME.into(), ..article_row(1, "One", false) };
        let whole = text_of(&window, "time").size().width;
        assert!((number(&row_at(&window, 0), "name-room") - 40.0).abs() < 0.01);

        set_articles(&window, vec![starred(row.clone())]);

        let (time, slot) = (text_of(&window, "time"), text_of(&window, "star-slot"));
        let (name_box, name) = (text_of(&window, "name-box"), text_of(&window, "name-text"));
        assert_eq!(time.size().width, whole, "the time keeps its width");
        assert_eq!(right_edge(&time), slot.absolute_position().x, "the time ends where the slot starts");
        assert_eq!(right_edge(&name_box), time.absolute_position().x, "the name box ends at the time");
        assert!((number(&row_at(&window, 0), "name-room") - 22.0).abs() < 0.01, "the name loses the slot");
        assert!(flag(&row_at(&window, 0), "name-shown"));
        assert!(right_edge(&name) <= time.absolute_position().x - 8.0 + 0.01, "the 8 pixel gap stays");

        window.set_article_list_width(window.get_article_list_width() - 10.0);
        let (time, column) = (text_of(&window, "time"), text_of(&window, "col"));
        assert!(!flag(&row_at(&window, 0), "name-shown"), "under 14 pixels the name is hidden");
        assert_eq!(time.size().width, whole, "the time is whole at the narrow width");
        assert!(time.absolute_position().x >= column.absolute_position().x, "the time is not cut at the left");
    }

    #[test]
    fn a_starred_time_is_whole_at_the_180_pixel_list_with_icons() {
        let row = crate::ArticleItem { published_at: "Dec 17, 2026".into(), ..article_row(1, "One", false) };
        let window = new_window();
        window.set_list_show_icons(true);
        set_articles(&window, vec![starred(row)]);
        show(&window);
        resize(&window, 660);
        assert_eq!(shown(&window).1, 180.0);

        let (time, slot, column) = (text_of(&window, "time"), text_of(&window, "star-slot"), text_of(&window, "col"));

        assert!(time.absolute_position().x >= column.absolute_position().x);
        assert_eq!(right_edge(&time), slot.absolute_position().x);
        assert_eq!(right_edge(&slot), right_edge(&column));
        assert!(!flag(&row_at(&window, 0), "name-shown"));
    }

    #[test]
    fn a_starred_row_with_no_date_puts_the_star_after_the_name_and_the_8_pixel_gap() {
        let row = crate::ArticleItem { published_at: "".into(), ..article_row(1, "One", false) };
        let window = window_with_row(starred(row));

        let (slot, name, column) = (text_of(&window, "star-slot"), text_of(&window, "name-text"), text_of(&window, "col"));
        let (name_box, row) = (text_of(&window, "name-box"), row_at(&window, 0));

        assert_eq!(text_of(&window, "time").size().width, 0.0);
        assert!(flag(&row, "name-shown"));
        assert_eq!(slot.absolute_position().x, right_edge(&name_box), "the slot follows the name box");
        assert_eq!(right_edge(&name_box) - right_edge(&name), 8.0, "after the 8 pixel gap");
        assert_eq!(right_edge(&slot), right_edge(&column));
        assert_eq!(number(&row, "name-room"), column.size().width - 18.0 - 8.0);
    }

    #[test]
    fn a_starred_row_with_no_date_and_a_hidden_name_puts_the_star_at_the_start_of_the_line() {
        let no_name = crate::ArticleItem { published_at: "".into(), feed_name: "".into(), ..article_row(1, "One", false) };
        let window = window_with_row(starred(no_name));
        let (slot, column) = (text_of(&window, "star-slot"), text_of(&window, "col"));
        assert_eq!(slot.absolute_position().x, column.absolute_position().x, "no name");
    }

    #[test]
    fn the_star_color_is_the_secondary_color_and_the_selected_text_color_on_a_focused_selected_row() {
        let window = new_window();
        set_articles(&window, vec![starred(article_row(5, "Chosen", false)), starred(article_row(6, "Other", false))]);
        window.set_selected_article_id(5);
        show(&window);

        let slots = by_id(&window, "ArticleList::star-slot");
        window.set_focused_panel(1);
        assert_eq!(hex(color_of(&slots[0], "glyph-color")), hex(sel_text(&window)), "selected, focused");
        assert_eq!(hex(color_of(&slots[1], "glyph-color")), hex(secondary(&window)), "unselected");
        window.set_focused_panel(0);
        assert_eq!(hex(color_of(&slots[0], "glyph-color")), hex(secondary(&window)), "selected, another pane");
    }

    #[test]
    fn the_star_has_no_accessible_role_and_the_row_description_lists_unread_starred_name_then_time() {
        let window = new_window();
        let mut rows = Vec::new();
        let mut expected = Vec::new();
        for (n, (read, star, name, time)) in (0..16)
            .map(|bits| (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0))
            .enumerate()
        {
            let mut parts = Vec::new();
            if !read {
                parts.push("Unread");
            }
            if star {
                parts.push("Starred");
            }
            if name {
                parts.push("Alpha");
            }
            if time {
                parts.push("20:05");
            }
            expected.push(parts.join(", "));
            rows.push(crate::ArticleItem {
                feed_name: if name { "Alpha".into() } else { "".into() },
                published_at: if time { "20:05".into() } else { "".into() },
                is_starred: star,
                ..article_row(n as i32 + 1, "T", read)
            });
        }
        set_articles(&window, rows);
        show(&window);
        window.window().set_size(slint::PhysicalSize::new(1100, 2000));

        let described: Vec<String> =
            list_items(&window).iter().map(|row| row.accessible_description().unwrap_or_default().to_string()).collect();
        assert_eq!(described, expected);
        let none = Some(i_slint_backend_testing::AccessibleRole::None);
        for star in by_id(&window, "ArticleList::star").iter().chain(by_id(&window, "ArticleList::star-slot").iter()) {
            assert_eq!(star.accessible_role(), none);
        }
    }

    /// A title of many short words, which wraps to more than 3 lines in a list of any usual width.
    fn long_title() -> String {
        "word ".repeat(200)
    }

    #[test]
    fn a_short_title_leaves_two_lines_to_the_summary() {
        let row = crate::ArticleItem { summary: "A summary".into(), ..article_row(1, "Short", false) };
        let window = window_with_row(row);

        let (row, title, summary) = (row_at(&window, 0), text_of(&window, "title-box"), text_of(&window, "summary-box"));
        let line = number(&row, "line-height");

        assert!(line > 0.0);
        assert_eq!(title.size().height, line);
        assert_eq!(summary.size().height, 2.0 * line);
        assert!(flag(&row, "summary-shown"));
        assert_eq!(summary.absolute_position().y, title.absolute_position().y + title.size().height);
    }

    #[test]
    fn a_long_title_takes_3_lines_and_leaves_no_summary() {
        let row = crate::ArticleItem { summary: "A summary".into(), ..article_row(1, &long_title(), false) };
        let window = window_with_row(row);

        let (row, title) = (row_at(&window, 0), text_of(&window, "title-box"));

        assert_eq!(title.size().height, 3.0 * number(&row, "line-height"));
        assert!(!flag(&row, "summary-shown"));
        assert!(flag(&row, "title-cut"), "the title is longer than its lines");
        assert!(by_id(&window, "ArticleList::summary").is_empty(), "no summary is drawn");
    }

    #[test]
    fn a_title_of_exactly_3_lines_leaves_no_summary_and_is_not_cut() {
        let row = crate::ArticleItem { summary: "A summary".into(), ..article_row(1, &"word ".repeat(20), false) };
        let window = window_with_row(row);

        let row = row_at(&window, 0);

        assert!(!flag(&row, "summary-shown"));
        assert!(!flag(&row, "title-cut"));
    }

    #[test]
    fn a_title_of_two_lines_leaves_one_line_to_the_summary() {
        let summary = "A summary that is long. ".repeat(20);
        let row = crate::ArticleItem { summary: summary.into(), ..article_row(1, &"word ".repeat(10), false) };
        let window = window_with_row(row);

        let (row, title, summary) = (row_at(&window, 0), text_of(&window, "title-box"), text_of(&window, "summary-box"));
        let line = number(&row, "line-height");

        assert!(title.size().height > line && title.size().height < 2.0 * line + 1.0, "two lines");
        assert_eq!(summary.size().height, 3.0 * line - title.size().height, "the summary takes the rest");
        assert!(summary.size().height >= 0.9 * line);
        assert!(flag(&row, "summary-shown"));
    }

    #[test]
    fn an_empty_summary_shows_the_title_alone() {
        let window = window_with_row(article_row(1, "Short", false));

        let row = row_at(&window, 0);

        assert!(!flag(&row, "summary-shown"));
        assert_eq!(text_of(&window, "title-box").size().height, number(&row, "line-height"));
    }

    #[test]
    fn an_unread_title_is_bold_a_read_title_is_regular_and_in_the_text_color_and_the_rest_is_secondary() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "Unread", false), article_row(2, "Read", true)]);
        show(&window);
        window.set_focused_panel(0);
        let rows = by_id(&window, "ArticleList::row");

        assert_eq!(property(&rows[0], "title-weight"), "700");
        assert_eq!(property(&rows[1], "title-weight"), "400");
        for row in &rows {
            assert_eq!(hex(color_of(row, "title-color")), hex(color_of(&rows[0], "title-color")), "the same text color");
            assert_ne!(hex(color_of(row, "title-color")), hex(secondary(&window)));
            assert_eq!(hex(color_of(row, "meta-color")), hex(secondary(&window)), "the top line");
            assert_eq!(hex(color_of(row, "summary-color")), hex(secondary(&window)), "the summary");
        }
    }

    /// The Text items of the tooltip of the row under the pointer, as their labels.
    fn row_tooltip(window: &AppWindow, row: &ElementHandle) -> Option<Vec<String>> {
        unhover(window);
        hover(window, row);
        let texts = tooltip_texts(window)?;
        let labels = texts.iter().map(|t| t.accessible_label().unwrap().to_string()).collect();
        unhover(window);
        Some(labels)
    }

    #[test]
    fn the_tooltip_has_the_name_and_the_title_when_the_title_is_cut() {
        let long = long_title();
        let window = window_with_row(article_row(1, &long, false));

        let tip = row_tooltip(&window, &row_at(&window, 0));

        assert_eq!(tip, Some(vec!["Alpha".to_string(), long]));
    }

    #[test]
    fn the_tooltip_shows_when_only_the_name_is_cut() {
        let mut row = article_row(1, "Short", false);
        row.feed_name = "https://a-very-long-feed-address.example.com/with/a/long/path/feed.xml".into();
        let window = window_with_row(row.clone());

        let tip = row_tooltip(&window, &row_at(&window, 0));

        assert_eq!(tip, Some(vec![row.feed_name.to_string(), "Short".to_string()]));
    }

    #[test]
    fn the_tooltip_shows_when_the_name_is_hidden() {
        let window = window_with_room(10.0);
        assert!(!flag(&row_at(&window, 0), "name-shown"));

        let tip = row_tooltip(&window, &row_at(&window, 0));

        assert_eq!(tip, Some(vec!["Alpha".to_string(), "One".to_string()]));
    }

    #[test]
    fn there_is_no_tooltip_when_nothing_is_cut() {
        let window = window_with_row(article_row(1, "Short", false));
        let row = row_at(&window, 0);
        assert!(!flag(&row, "title-cut") && !flag(&row, "name-cut"));

        assert_eq!(row_tooltip(&window, &row), None);
    }

    #[test]
    fn a_row_with_no_date_shows_no_time_and_still_shows_the_name() {
        let row = crate::ArticleItem { published_at: "".into(), ..article_row(1, "One", false) };
        let window = window_with_row(row);

        assert_eq!(text_of(&window, "time").size().width, 0.0);
        assert!(flag(&row_at(&window, 0), "name-shown"));
        assert_eq!(row_at(&window, 0).accessible_description().unwrap(), "Unread, Alpha");
    }

    #[test]
    fn a_row_describes_its_state_its_feed_and_its_time_at_every_list_width_and_the_icon_adds_nothing() {
        let window = new_window();
        let no_feed = crate::ArticleItem { feed_name: "".into(), ..article_row(3, "Three", true) };
        let no_date = crate::ArticleItem { published_at: "".into(), ..article_row(4, "Four", false) };
        let dated = crate::ArticleItem { published_at: "20:05".into(), ..article_row(1, "One", false) };
        set_articles(&window, vec![dated, article_row(2, "Two", true), no_feed, no_date]);
        show(&window);
        resize(&window, 1100);
        let descriptions = |window: &AppWindow| -> Vec<String> {
            list_items(window).iter().map(|row| row.accessible_description().unwrap_or_default().to_string()).collect()
        };
        let labels = |window: &AppWindow| -> Vec<String> {
            list_items(window).iter().map(|row| row.accessible_label().unwrap_or_default().to_string()).collect()
        };
        let expected = ["Unread, Alpha, 20:05", "Alpha, Jan 02, 2026", "Jan 02, 2026", "Unread, Alpha"];

        for show_icons in [false, true] {
            window.set_list_show_icons(show_icons);
            window.set_article_list_width(320.0);
            assert_eq!(descriptions(&window), expected, "icons {show_icons}");
            window.set_article_list_width(160.0);
            assert_eq!(descriptions(&window), expected, "narrow, icons {show_icons}");
            assert_eq!(labels(&window), ["One", "Two", "Three", "Four"], "the label is the title");
        }
        let none = Some(i_slint_backend_testing::AccessibleRole::None);
        for icon in by_id(&window, "ArticleList::icon").iter().chain(by_id(&window, "ArticleList::dot").iter()) {
            assert_eq!(icon.accessible_role(), none);
        }
    }

    /// The title and the count of the one feed row, with their positions.
    fn count_parts(window: &AppWindow) -> (ElementHandle, ElementHandle, ElementHandle) {
        (
            by_id(window, "FeedList::title").remove(0),
            by_id(window, "FeedList::count").remove(0),
            list_items(window).remove(0),
        )
    }

    #[test]
    fn a_long_title_is_cut_and_the_unread_count_keeps_its_width_and_an_8_pixel_gap() {
        let short = new_window();
        short.set_feed_items(ModelRc::new(VecModel::from(vec![row_of(SidebarKind::Feed, 3, "A", 12)])));
        show(&short);
        resize(&short, 660);
        let count_width = count_parts(&short).1.size().width;
        assert!(count_width > 0.0);

        let window = new_window();
        let long = "A very long feed title that cannot fit in a narrow sidebar of 180 pixels at all";
        window.set_feed_items(ModelRc::new(VecModel::from(vec![row_of(SidebarKind::Feed, 3, long, 12)])));
        show(&window);
        resize(&window, 660);
        let (title, count, row) = count_parts(&window);

        assert_eq!(shown(&window).0, 180.0);
        assert_eq!(count.size().width, count_width, "the count keeps its width");
        let title_end = title.absolute_position().x + title.size().width;
        assert_eq!(count.absolute_position().x - title_end, 8.0, "an 8 pixel gap");
        let row_end = row.absolute_position().x + row.size().width;
        assert!(count.absolute_position().x + count.size().width <= row_end, "the count stays inside the row");
        assert_eq!(row_end - (count.absolute_position().x + count.size().width), 12.0, "the row's right padding");
        assert!(title.size().width > 0.0 && title_end < count.absolute_position().x, "the title is cut to fit");
    }

    #[test]
    fn a_row_with_no_unread_has_no_count_and_no_gap() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![row_of(SidebarKind::Feed, 3, "A", 0)])));
        show(&window);

        let title = by_id(&window, "FeedList::title").remove(0);
        let row = list_items(&window).remove(0);
        let counts = by_id(&window, "FeedList::count-box");

        assert_eq!(counts[0].size().width, 0.0);
        assert_eq!(
            title.absolute_position().x + title.size().width,
            row.absolute_position().x + row.size().width - 12.0,
            "the title runs to the right padding"
        );
    }

    #[test]
    fn the_chevron_is_a_24_pixel_target_with_an_icon() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![
            row_of(SidebarKind::Source, 1, "Source", 0),
            row_of(SidebarKind::Folder, 2, "Folder", 0),
        ])));
        show(&window);

        let chevrons = by_id(&window, "FeedList::chevron");
        assert_eq!(chevrons.len(), 2);
        for (chevron, row_height) in chevrons.iter().zip([32.0, 32.0]) {
            assert_eq!((chevron.size().width, chevron.size().height), (24.0, row_height));
        }
        let icons = by_id(&window, "FeedList::chevron-icon");
        assert_eq!(icons.len(), 2);
        assert_eq!((icons[0].size().width, icons[0].size().height), (14.0, 14.0));
        let (target, icon) = (chevrons[0].absolute_position(), icons[0].absolute_position());
        assert_eq!((icon.x - target.x, icon.y - target.y), (5.0, 9.0), "centered in the target");
    }

    #[test]
    fn a_feed_row_has_no_chevron() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![row_of(SidebarKind::Feed, 3, "Feed", 0)])));
        show(&window);

        assert_eq!(by_id(&window, "FeedList::chevron").len(), 0);
    }

    // ── Contrast targets and text sizes ─────────────────────────────────────────

    #[test]
    fn the_contrast_helper_gives_the_known_wcag_ratios() {
        let rgb = slint::Color::from_rgb_u8;
        let white = rgb(255, 255, 255);
        assert!((contrast(rgb(0, 0, 0), white) - 21.0).abs() < 0.01);
        assert!((contrast(rgb(0x76, 0x76, 0x76), white) - 4.54).abs() < 0.01);
        assert_eq!(contrast(white, white), 1.0);
    }

    fn color_of(element: &ElementHandle, name: &str) -> slint::Color {
        let text = property(element, name);
        let byte = |i: usize| u8::from_str_radix(&text[i..i + 2], 16).unwrap_or_else(|_| panic!("{name} is {text}"));
        slint::Color::from_argb_u8(byte(7), byte(1), byte(3), byte(5))
    }

    fn sel_text(window: &AppWindow) -> slint::Color {
        window.global::<crate::Sel>().get_text()
    }

    fn secondary(window: &AppWindow) -> slint::Color {
        window.global::<crate::Sel>().get_secondary()
    }

    #[test]
    fn the_selected_row_text_is_wired_and_meets_4_5_to_1_on_the_accent() {
        let window = new_window();
        set_articles(&window, vec![article_row(5, "Title", false)]);
        window.set_selected_article_id(5);
        show(&window);

        let row = &list_items(&window)[0];
        let fill = color_of(row, "fill-color");
        assert_eq!(fill.alpha(), 255, "the selected row has the accent");
        let text = sel_text(&window);
        assert_eq!(text.alpha(), 255, "the callback is wired before the first layout");
        assert_eq!(hex(text), hex(crate::app::text_on_accent(fill)));
        assert!(contrast(text, fill) >= 4.5, "{}:1", contrast(text, fill));
    }

    #[test]
    fn the_selected_row_text_follows_a_system_accent_change() {
        let window = new_window();
        set_articles(&window, vec![article_row(5, "Title", false)]);
        window.set_selected_article_id(5);
        show(&window);

        for accent in [(255, 220, 0), (0, 0, 120), (200, 30, 30), (20, 160, 60)] {
            i_slint_backend_testing::set_system_accent_color(slint::Color::from_rgb_u8(accent.0, accent.1, accent.2));
            let row = &list_items(&window)[0];
            let fill = color_of(row, "fill-color");
            assert_eq!(hex(sel_text(&window)), hex(crate::app::text_on_accent(fill)), "accent {accent:?}");
            assert!(contrast(sel_text(&window), fill) >= 4.5, "accent {accent:?}");
        }
        i_slint_backend_testing::set_system_accent_color(slint::Color::from_argb_u8(0, 0, 0, 0));
    }

    #[test]
    fn a_selected_article_row_draws_every_part_in_the_selected_row_text() {
        let window = new_window();
        set_articles(&window, vec![article_row(5, "Chosen", false), article_row(6, "Other", false), article_row(7, "Old", true)]);
        window.set_selected_article_id(5);
        show(&window);
        window.set_focused_panel(1);

        let rows = list_items(&window);
        for name in ["title-color", "meta-color", "summary-color", "dot-color"] {
            assert_eq!(hex(color_of(&rows[0], name)), hex(sel_text(&window)), "selected {name}");
            assert_ne!(hex(color_of(&rows[1], name)), hex(sel_text(&window)), "unselected {name}");
        }
    }

    #[test]
    fn a_selected_article_row_in_an_unfocused_pane_draws_the_normal_colors_on_gray() {
        let window = new_window();
        set_articles(&window, vec![article_row(5, "Chosen", false), article_row(6, "Other", false), article_row(7, "Old", true)]);
        window.set_selected_article_id(5);
        show(&window);
        window.set_focused_panel(0);

        let rows = list_items(&window);
        assert_eq!(hex(color_of(&rows[0], "fill-color")), hex(unfocused(&window)));
        assert_eq!(hex(color_of(&rows[0], "title-color")), hex(color_of(&rows[1], "title-color")));
        assert_eq!(hex(color_of(&rows[0], "meta-color")), hex(secondary(&window)));
        assert_eq!(hex(color_of(&rows[0], "summary-color")), hex(secondary(&window)));
        assert_eq!(hex(color_of(&rows[0], "dot-color")), hex(color_of(&rows[1], "dot-color")));
        assert_ne!(hex(color_of(&rows[0], "dot-color")), hex(sel_text(&window)));
    }

    /// The color of `top` drawn over the opaque `under`.
    fn over(top: slint::Color, under: slint::Color) -> slint::Color {
        let a = top.alpha() as f32 / 255.0;
        let mix = |t: u8, u: u8| (t as f32 * a + u as f32 * (1.0 - a)).round() as u8;
        slint::Color::from_rgb_u8(mix(top.red(), under.red()), mix(top.green(), under.green()), mix(top.blue(), under.blue()))
    }

    #[test]
    fn the_unfocused_gray_differs_from_the_pane_background_by_at_least_1_2_to_1() {
        let window = new_window();
        show(&window);

        let pane = window.global::<crate::Sel>().get_pane();
        let ratio = contrast(unfocused(&window), over(pane, slint::Color::from_rgb_u8(255, 255, 255)));
        assert!(ratio >= 1.2, "{ratio}:1");
    }

    #[test]
    fn the_unfocused_selected_row_is_opaque_and_its_text_meets_4_5_to_1() {
        let window = new_window();
        set_articles(&window, vec![article_row(5, "Chosen", false), article_row(6, "Other", false)]);
        window.set_selected_article_id(5);
        show(&window);
        window.set_focused_panel(0);

        let gray = unfocused(&window);
        assert_eq!(gray.alpha(), 255);
        let rows = list_items(&window);
        let title = color_of(&rows[0], "title-color");
        let meta = over(color_of(&rows[0], "meta-color"), gray);
        let (title_ratio, meta_ratio) = (contrast(over(title, gray), gray), contrast(meta, gray));
        assert!(title_ratio >= 4.5, "{title_ratio}:1");
        assert!(meta_ratio >= 4.5, "{meta_ratio}:1");
    }

    #[test]
    fn secondary_text_is_the_text_color_at_70_percent_alpha() {
        let window = new_window();
        set_articles(&window, vec![article_row(5, "Chosen", false), article_row(7, "Old", true)]);
        show(&window);

        let alpha = secondary(&window).alpha();
        assert!((178..=179).contains(&alpha), "alpha {alpha}");
        let articles = list_items(&window);
        assert_eq!(hex(color_of(&articles[0], "meta-color")), hex(secondary(&window)));
        assert_eq!(hex(color_of(&articles[0], "summary-color")), hex(secondary(&window)));
        assert_ne!(hex(color_of(&articles[1], "title-color")), hex(secondary(&window)), "a read title is in full color");
        assert_ne!(hex(color_of(&articles[0], "title-color")), hex(secondary(&window)), "an unread title is in full color");
    }

    #[test]
    fn a_selected_sidebar_row_draws_every_part_in_the_selected_row_text() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![
            row_of(SidebarKind::Folder, 2, "Folder", 4),
            row_of(SidebarKind::Feed, 3, "Feed", 4),
        ])));
        window.set_selected_folder_id(2);
        window.set_selected_folder_source_id(1);
        show(&window);
        window.set_focused_panel(0);

        let rows = list_items(&window);
        for name in ["title-color", "count-color", "chevron-color"] {
            assert_eq!(hex(color_of(&rows[0], name)), hex(sel_text(&window)), "selected {name}");
        }
        assert_eq!(hex(color_of(&rows[1], "count-color")), hex(secondary(&window)));
        assert_eq!(hex(color_of(&rows[1], "chevron-color")), hex(secondary(&window)));
    }

    #[test]
    fn a_selected_sidebar_row_in_an_unfocused_pane_draws_the_normal_colors_on_gray() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![
            row_of(SidebarKind::Folder, 2, "Folder", 4),
            row_of(SidebarKind::Feed, 3, "Feed", 4),
        ])));
        window.set_selected_folder_id(2);
        window.set_selected_folder_source_id(1);
        show(&window);
        window.set_focused_panel(1);

        let rows = list_items(&window);
        assert_eq!(hex(color_of(&rows[0], "fill-color")), hex(unfocused(&window)));
        assert_eq!(hex(color_of(&rows[0], "title-color")), hex(color_of(&rows[1], "title-color")));
        for name in ["count-color", "chevron-color"] {
            assert_eq!(hex(color_of(&rows[0], name)), hex(secondary(&window)), "{name}");
        }
        let gray = unfocused(&window);
        let secondary_ratio = contrast(over(secondary(&window), gray), gray);
        assert!(secondary_ratio >= 4.5, "{secondary_ratio}:1");
    }

    #[test]
    fn no_literal_font_size_in_the_ui_files_is_under_12_pixels() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
        let mut sizes = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "slint") {
                continue;
            }
            for (number, line) in std::fs::read_to_string(&path).unwrap().lines().enumerate() {
                // Each `font-size:` on the line, `default-font-size:` too, up to its `;`.
                for value in line.split("font-size:").skip(1).map(|rest| rest.split(';').next().unwrap()) {
                    for px in value.split(|c: char| !c.is_ascii_alphanumeric() && c != '.').filter_map(|t| t.strip_suffix("px")) {
                        let px: f32 = px.parse().unwrap();
                        assert!(px >= 12.0, "{}:{}: {px}px", path.display(), number + 1);
                        sizes += 1;
                    }
                }
            }
        }
        assert!(sizes >= 8, "the scan found only {sizes} sizes");
    }

    #[test]
    fn the_article_title_is_20_pixels() {
        let window = new_window();
        show(&window);

        assert_eq!(property(&find_by_type(&window, "ArticleView"), "title-size"), "20");
    }

    #[test]
    fn the_article_body_is_18_pixels_with_a_line_height_of_1_6() {
        let window = new_window();
        window.set_article_has_content(true);
        // Three paragraphs and the two blank lines between them.
        window.set_article_body(crate::rich_text::article_body("One\n\nTwo\n\nThree"));
        show(&window);

        assert_eq!(property(&find_by_type(&window, "ArticleView"), "body-size"), "18");
        assert_eq!(find_by_id(&window, "ArticleView::body-text").size().height, 5.0 * 1.6 * 18.0);
    }

    /// The column of the article view, at a window width, with the sidebar hidden or not.
    /// Returns the view width, the column width and the space left of the column.
    fn body_column(width: u32, sidebar_visible: bool) -> (f32, f32, f32) {
        let window = new_window();
        window.set_article_has_content(true);
        window.set_article_title("A title".into());
        window.set_sidebar_visible(sidebar_visible);
        window.window().set_size(slint::PhysicalSize::new(width, 700));
        window.show().unwrap();
        let view = find_by_type(&window, "ArticleView");
        let column = find_by_id(&window, "ArticleView::column");
        (view.size().width, column.size().width, column.absolute_position().x - view.absolute_position().x)
    }

    #[test]
    fn the_body_column_is_680_pixels_at_most_and_centered() {
        let (view, column, left) = body_column(2400, false);
        assert_eq!(column, 680.0);
        assert_eq!(left, (view - 680.0) / 2.0);
    }

    #[test]
    fn the_body_column_fills_a_view_that_is_narrower_than_it() {
        let (view, column, left) = body_column(660, true);
        assert_eq!(view, 290.0);
        assert_eq!((column, left), (view - 32.0, 16.0));
    }

    #[test]
    fn the_body_column_fills_a_view_of_a_usual_window() {
        let (view, column, left) = body_column(1100, true);
        assert!(view - 32.0 < 680.0, "view {view}");
        assert_eq!((column, left), (view - 32.0, 16.0));
    }

    const IMAGE_BODY: &str = "![A photo](https://a.example/1.png)";

    /// A window that shows `IMAGE_BODY` with a cached image of this size,
    /// and the height of the body.
    fn window_with_an_image(width: u32, height: u32) -> (AppWindow, f32) {
        let (_dir, cache) = cache_with(&["https://a.example/1.png"], width, height);
        let window = new_window();
        window.set_article_has_content(true);
        let body = crate::rich_text::article_body_with_images(IMAGE_BODY, None, Some(&cache));
        window.set_article_body(body);
        show(&window);
        let height = find_by_id(&window, "ArticleView::body-text").size().height;
        (window, height)
    }

    #[test]
    fn an_image_shows_at_its_pixel_size_and_a_wider_one_shrinks_with_its_aspect() {
        let (window, height) = window_with_an_image(100, 300);
        assert!((300.0..330.0).contains(&height), "{height}");
        let width = find_by_id(&window, "ArticleView::body-text").size().width;

        let (_, wide) = window_with_an_image(1360, 800);

        let expected = width * 800.0 / 1360.0;
        assert!((expected - 1.0..expected + 30.0).contains(&wide), "{wide} for a width of {width}");
    }

    #[test]
    fn a_click_on_a_shown_image_opens_its_address() {
        let (window, _) = window_with_an_image(200, 200);
        let opened = Rc::new(RefCell::new(Vec::new()));
        window.on_open_link({
            let opened = opened.clone();
            move |url| opened.borrow_mut().push(url.to_string())
        });
        let at = find_by_id(&window, "ArticleView::body-text").absolute_position();

        // Below the line that the alt text would take.
        let position = slint::LogicalPosition::new(at.x + 100.0, at.y + 150.0);
        for event in [
            slint::platform::WindowEvent::PointerMoved { position },
            slint::platform::WindowEvent::PointerPressed { position, button: PointerEventButton::Left },
            slint::platform::WindowEvent::PointerReleased { position, button: PointerEventButton::Left },
        ] {
            window.window().dispatch_event(event);
        }

        assert_eq!(*opened.borrow(), ["https://a.example/1.png"]);
    }

    slint::slint! {
        #[edition = "1.19"]
        export component PasteTarget inherits Window {
            out property <string> pasted <=> input.text;
            forward-focus: input;
            input := TextInput {
                single-line: false;
            }
        }
    }

    /// The text that a copy in `window` gives.
    fn copied(window: &AppWindow) -> String {
        press_chord(window, "c", false);
        let target = PasteTarget::new().expect("the window builds");
        target.show().unwrap();
        target.window().dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(true));
        let control = slint::SharedString::from(slint::platform::Key::Control);
        for (pressed, text) in [(true, control.clone()), (true, "v".into()), (false, "v".into()), (false, control)] {
            target.window().dispatch_event(if pressed {
                slint::platform::WindowEvent::KeyPressed { text }
            } else {
                slint::platform::WindowEvent::KeyReleased { text }
            });
        }
        target.get_pasted().into()
    }

    /// Selects one line of the body text by a drag from its start to its end.
    fn select_body_line(window: &AppWindow, line: u16) {
        let body = find_by_id(window, "ArticleView::body-text");
        let at = body.absolute_position();
        let y = at.y + (f32::from(line) + 0.5) * 1.6 * 18.0;
        let position = slint::LogicalPosition::new(at.x + 1.0, y);
        window.window().dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
        window.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        pointer_move(window, at.x + body.size().width - 1.0, y);
        pointer_release(window, at.x + body.size().width - 1.0, y);
    }

    /// A window that shows `markdown` in its alt text form, with line `line` selected,
    /// and what a copy gives before and after an image of this size arrives.
    fn copies_around_an_arrival(markdown: &str, line: u16, width: u32, height: u32) -> (String, String) {
        let (_dir, cache) = cache_with(&["https://a.example/1.png"], width, height);
        let window = new_window();
        window.set_article_has_content(true);
        window.set_article_body(crate::rich_text::article_body_with_images(markdown, None, None));
        show(&window);
        select_body_line(&window, line);
        let before = copied(&window);
        window.set_article_body(crate::rich_text::article_body_with_images(markdown, None, Some(&cache)));
        (before, copied(&window))
    }

    #[test]
    fn a_selection_copies_the_same_text_after_an_image_arrives() {
        let markdown = "![A photo](https://a.example/1.png) first\n\nsecond line\n\nthe end";

        let (before, after) = copies_around_an_arrival(markdown, 2, 100, 100);

        assert_eq!((before.as_str(), after.as_str()), ("second line", "second line"));
    }

    #[test]
    fn a_selection_after_a_tiny_image_moves_by_the_length_of_what_goes() {
        let markdown = "![pixel](https://a.example/1.png) first\n\nsecond line\n\nthe end";

        let (before, after) = copies_around_an_arrival(markdown, 2, 1, 1);

        // The 5 bytes of "pixel" give way to 3 invisible ones, so the selection starts 2 bytes later.
        assert_eq!((before.as_str(), after.as_str()), ("second line", "cond line\n\u{a0}"));
    }

    #[test]
    fn a_copy_across_a_tiny_image_gives_one_invisible_character() {
        let markdown = "![pixel](https://a.example/1.png) first";
        let (_dir, cache) = cache_with(&["https://a.example/1.png"], 1, 1);
        let window = new_window();
        window.set_article_has_content(true);
        window.set_article_body(crate::rich_text::article_body_with_images(markdown, None, Some(&cache)));
        show(&window);

        click_body_text(&window);
        press_chord(&window, "a", false);

        // U+2063 stands for the image. The owner's text is the rest.
        assert_eq!(copied(&window), "\u{2063} first");
    }

    slint::slint! {
        #[edition = "1.19"]
        export component MeasureTarget inherits Window {
            in property <styled-text> body <=> text.text;
            out property <length> body-width: text.preferred-width;
            text := StyledText {}
        }
    }

    #[test]
    fn the_character_that_stands_for_a_tiny_image_takes_no_width() {
        let _window = new_window();
        let target = MeasureTarget::new().expect("the window builds");
        let width = |markdown: &str| {
            target.set_body(slint::StyledText::from_markdown(markdown).expect("Slint takes it"));
            target.get_body_width()
        };

        let without = width("ab");

        assert!(without > 0.0);
        assert_eq!(width("a![\u{2063}](tiny:)b"), without);
        assert!(width("a.b") > without);
    }

    /// A window with an open article whose body is long enough to scroll.
    fn window_with_a_long_article() -> AppWindow {
        let window = new_window();
        window.set_article_has_content(true);
        window.set_article_title("A title".into());
        window.set_article_body(crate::rich_text::article_body(&"A paragraph of the body text.\n\n".repeat(150)));
        window.set_selected_article_id(5);
        show(&window);
        window
    }

    /// Records the article steps of the window as "up" and "down".
    fn record_steps(window: &AppWindow) -> Rc<RefCell<Vec<&'static str>>> {
        let calls = Rc::new(RefCell::new(Vec::new()));
        window.on_navigate_article({
            let calls = calls.clone();
            move |delta| calls.borrow_mut().push(if delta > 0 { "down" } else { "up" })
        });
        calls
    }

    fn scroll_top(window: &AppWindow) -> f32 {
        property(&find_by_type(window, "ArticleView"), "scroll-top").trim_end_matches("px").parse().unwrap()
    }

    fn scroll_max(window: &AppWindow) -> f32 {
        property(&find_by_type(window, "ArticleView"), "scroll-max").trim_end_matches("px").parse().unwrap()
    }

    #[test]
    fn right_arrow_in_the_list_moves_the_pane_focus_to_the_view_only_while_an_article_is_open() {
        use slint::platform::Key;
        let window = new_window();
        show(&window);

        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 1, "no article is open");

        window.set_article_has_content(true);
        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 2);
        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 2, "Right Arrow does nothing in the view");
    }

    #[test]
    fn right_arrow_in_the_sidebar_moves_to_the_list_and_not_to_the_view() {
        use slint::platform::Key;
        let window = window_with_a_long_article();
        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 0);

        press_key(&window, Key::RightArrow);

        assert_eq!(window.get_focused_panel(), 1);
    }

    /// Counts the runs of the `open-list-top` callback.
    fn count_list_top_runs(window: &AppWindow) -> Rc<Cell<usize>> {
        let runs = Rc::new(Cell::new(0));
        window.on_open_list_top({
            let runs = runs.clone();
            move || runs.set(runs.get() + 1)
        });
        runs
    }

    #[test]
    fn right_arrow_runs_the_callback_while_the_scope_a_toolbar_button_or_a_header_button_has_focus() {
        use slint::platform::Key;
        for (tabs, holder) in [(0, "none"), (1, TOOLBAR_ORDER[0]), (8, "Mark All Read")] {
            let window = new_window();
            let runs = count_list_top_runs(&window);
            show(&window);
            apply_inputs(&window, all_on());
            window.set_focused_panel(0);
            tab_through(&window, tabs, false);
            assert_eq!(focus_holder(&window), holder);

            press_key(&window, Key::RightArrow);

            assert_eq!((runs.get(), window.get_focused_panel()), (1, 1), "focus holder {holder}");
            assert_eq!(focus_holder(&window), holder);
        }
    }

    #[test]
    fn right_arrow_from_the_list_and_from_the_view_does_not_run_the_callback() {
        use slint::platform::Key;
        let window = window_with_a_long_article();
        let runs = count_list_top_runs(&window);
        assert_eq!(window.get_focused_panel(), 1);

        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 2);
        press_key(&window, Key::RightArrow);

        assert_eq!(runs.get(), 0);
    }

    #[test]
    fn left_arrow_in_the_view_returns_to_the_list_and_in_the_list_goes_to_the_sidebar() {
        use slint::platform::Key;
        let window = window_with_a_long_article();
        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 2);

        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 1);
        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 0);
    }

    #[test]
    fn left_arrow_in_the_view_returns_to_the_list_while_the_sidebar_is_hidden() {
        use slint::platform::Key;
        let window = window_with_a_long_article();
        hide_sidebar(&window);
        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 2);

        press_key(&window, Key::LeftArrow);

        assert_eq!(window.get_focused_panel(), 1);
    }

    #[test]
    fn up_and_down_arrow_in_the_view_scroll_by_40_pixels_and_keep_the_article() {
        use slint::platform::Key;
        let window = window_with_a_long_article();
        let steps = record_steps(&window);
        press_key(&window, Key::RightArrow);
        assert!(scroll_max(&window) > 200.0, "the article scrolls");
        assert_eq!(scroll_top(&window), 0.0);

        press_key(&window, Key::DownArrow);
        assert_eq!(scroll_top(&window), 40.0);
        press_key(&window, Key::DownArrow);
        assert_eq!(scroll_top(&window), 80.0);
        press_key(&window, Key::UpArrow);
        assert_eq!(scroll_top(&window), 40.0);

        assert!(steps.borrow().is_empty(), "the selected article does not change");
        assert_eq!(window.get_selected_article_id(), 5);
    }

    #[test]
    fn the_scroll_stops_at_the_top_and_at_the_bottom() {
        use slint::platform::Key;
        let window = window_with_a_long_article();
        press_key(&window, Key::RightArrow);

        press_key(&window, Key::UpArrow);
        assert_eq!(scroll_top(&window), 0.0);

        let max = scroll_max(&window);
        for _ in 0..(max / 40.0) as usize + 3 {
            press_key(&window, Key::DownArrow);
        }
        assert_eq!(scroll_top(&window), max);
        press_key(&window, Key::DownArrow);
        assert_eq!(scroll_top(&window), max);

        press_key(&window, Key::UpArrow);
        assert_eq!(scroll_top(&window), max - 40.0);
    }

    #[test]
    fn j_and_k_in_the_view_go_to_the_next_and_previous_article() {
        let window = window_with_a_long_article();
        let steps = record_steps(&window);
        press_key(&window, slint::platform::Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 2);

        press_key(&window, "j");
        press_key(&window, "k");

        assert_eq!(*steps.borrow(), ["down", "up"]);
        assert_eq!(scroll_top(&window), 0.0);
    }

    #[test]
    fn n_and_l_work_in_the_view() {
        let window = window_with_a_long_article();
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
        press_key(&window, slint::platform::Key::RightArrow);

        press_key(&window, "n");
        press_key(&window, "l");

        assert_eq!(*calls.borrow(), ["next unread", "mark all read"]);
        assert_eq!(window.get_focused_panel(), 2);
    }

    #[test]
    fn a_click_outside_the_body_text_gives_the_view_the_pane_focus_and_the_keys_follow() {
        use slint::platform::Key;
        let window = window_with_a_long_article();
        let steps = record_steps(&window);
        assert_eq!(window.get_focused_panel(), 1);

        click(&find_by_id(&window, "ArticleView::title-text"));
        assert_eq!(window.get_focused_panel(), 2);
        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 1);
        click(&find_by_id(&window, "ArticleView::title-text"));
        assert_eq!(window.get_focused_panel(), 2, "a second click works after Left Arrow");

        press_key(&window, Key::DownArrow);
        assert_eq!(scroll_top(&window), 40.0);
        assert!(steps.borrow().is_empty());
    }

    #[test]
    fn a_click_in_the_body_text_lets_the_keys_scroll_and_left_arrow_return_to_the_list() {
        use slint::platform::Key;
        let window = window_with_a_long_article();
        let steps = record_steps(&window);
        assert_eq!(window.get_focused_panel(), 1);

        click_body_text(&window);
        press_key(&window, Key::DownArrow);
        assert_eq!(window.get_focused_panel(), 2);
        assert_eq!(scroll_top(&window), 40.0);
        assert!(steps.borrow().is_empty());

        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(focus_holder(&window), "panes");
        press_key(&window, Key::DownArrow);
        assert_eq!(*steps.borrow(), ["down"]);
        assert_eq!(scroll_top(&window), 40.0);
    }

    #[test]
    fn a_click_outside_the_body_text_takes_the_keyboard_focus_from_a_splitter() {
        let window = window_with_a_long_article();
        focus_splitter(&window, 0);
        assert_eq!(focus_holder(&window), "sidebar splitter");

        click(&find_by_id(&window, "ArticleView::title-text"));

        assert_eq!(window.get_focused_panel(), 2);
        assert_eq!(property(&splitters(&window)[0], "line-width"), "1");
        let before = wanted(&window);
        press_key(&window, slint::platform::Key::RightArrow);
        assert_eq!(wanted(&window), before, "the splitter does not move");
    }

    #[test]
    fn a_click_on_a_list_row_takes_the_pane_focus_back_from_the_view() {
        use slint::platform::Key;
        let window = window_with_a_long_article();
        set_articles(&window, vec![article_row(5, "Chosen", false), article_row(6, "Other", false)]);
        click(&find_by_id(&window, "ArticleView::title-text"));
        assert_eq!(window.get_focused_panel(), 2);

        click(&list_items(&window)[1]);
        assert_eq!(window.get_focused_panel(), 1);
        let steps = record_steps(&window);
        press_key(&window, Key::DownArrow);

        assert_eq!(*steps.borrow(), ["down"]);
        click(&find_by_id(&window, "ArticleView::title-text"));
        assert_eq!(window.get_focused_panel(), 2);
    }

    #[test]
    fn a_click_on_empty_space_or_a_header_of_a_list_makes_it_the_focused_pane() {
        let window = window_with_a_long_article();
        let headers = by_type(&window, "PaneHeader");
        let lists = by_type(&window, "ListView");
        assert_eq!((headers.len(), lists.len()), (2, 2));
        for (target, pane) in [(&headers[0], 0), (&headers[1], 1), (&lists[0], 0), (&lists[1], 1)] {
            click(&find_by_id(&window, "ArticleView::title-text"));
            assert_eq!(window.get_focused_panel(), 2);

            click(target);

            assert_eq!(window.get_focused_panel(), pane);
            assert_eq!(focus_holder(&window), "panes");
        }
    }

    #[test]
    fn a_click_on_a_chevron_makes_the_sidebar_the_focused_pane() {
        let (window, _calls) = window_with_a_source_row();
        show(&window);
        window.set_article_has_content(true);
        click(&find_by_id(&window, "ArticleView::title-text"));
        assert_eq!(window.get_focused_panel(), 2);

        click(&find_by_id(&window, "FeedList::chevron"));

        assert_eq!(window.get_focused_panel(), 0);
    }

    #[test]
    fn closing_the_article_gives_the_pane_focus_back_to_the_list() {
        use slint::platform::Key;
        let window = window_with_a_long_article();
        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 2);

        window.set_article_has_content(false);
        slint::platform::update_timers_and_animations();

        assert_eq!(window.get_focused_panel(), 1);
        let steps = record_steps(&window);
        press_key(&window, Key::DownArrow);
        assert_eq!(*steps.borrow(), ["down"]);
    }

    #[test]
    fn a_click_in_the_empty_view_leaves_the_pane_focus_on_the_list() {
        use slint::platform::Key;
        let window = new_window();
        show(&window);
        let steps = record_steps(&window);
        assert_eq!(window.get_focused_panel(), 1);

        click(&find_by_type(&window, "ArticleView"));

        assert_eq!(window.get_focused_panel(), 1);
        press_key(&window, Key::DownArrow);
        assert_eq!(*steps.borrow(), ["down"]);
    }

    #[test]
    fn closing_the_article_leaves_the_pane_focus_of_another_pane() {
        let window = window_with_a_long_article();
        press_key(&window, slint::platform::Key::LeftArrow);

        window.set_article_has_content(false);
        slint::platform::update_timers_and_animations();

        assert_eq!(window.get_focused_panel(), 0);
    }

    #[test]
    fn hiding_the_sidebar_leaves_the_pane_focus_in_the_view() {
        let window = window_with_a_long_article();
        press_key(&window, slint::platform::Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 2);

        hide_sidebar(&window);

        assert_eq!(window.get_focused_panel(), 2);
        press_control_alt(&window, "s");
        assert_eq!(window.get_focused_panel(), 2);
        press_key(&window, slint::platform::Key::DownArrow);
        assert_eq!(scroll_top(&window), 40.0);
    }

    #[test]
    fn both_selected_rows_are_gray_while_the_view_has_the_pane_focus() {
        use slint::platform::Key;
        let window = new_window();
        show(&window);
        let accent = select_one_row_in_each_pane(&window);
        let gray = hex(unfocused(&window));
        window.set_article_has_content(true);
        assert_eq!(selected_fills(&window), (gray.clone(), accent.clone()));

        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 2);
        assert_eq!(selected_fills(&window), (gray.clone(), gray.clone()));

        press_key(&window, Key::LeftArrow);
        assert_eq!(selected_fills(&window), (gray, accent));
    }

    // ── Feed icons in the sidebar ───────────────────────────────────────────────

    fn sample_icon(width: u32, height: u32) -> slint::Image {
        slint::Image::from_rgba8(slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(width, height))
    }

    fn feed_row_with(id: i32, indent: i32, icon: Option<slint::Image>) -> FeedListItem {
        FeedListItem {
            indent,
            has_icon: icon.is_some(),
            icon: icon.unwrap_or_default(),
            ..row_of(SidebarKind::Feed, id, "Feed", 0)
        }
    }

    fn size_of(element: &ElementHandle) -> (f32, f32) {
        (element.size().width, element.size().height)
    }

    /// The alpha as a whole percent of 255.
    fn percent(color: slint::Color) -> u32 {
        (color.alpha() as f32 / 255.0 * 100.0).round() as u32
    }

    fn rgb(color: slint::Color) -> (u8, u8, u8) {
        (color.red(), color.green(), color.blue())
    }

    #[test]
    fn a_feed_icon_is_a_rounded_20_pixel_square_with_no_tile_and_no_ring() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![feed_row_with(3, 1, Some(sample_icon(8, 8)))])));
        show(&window);

        let icon = find_by_id(&window, "FeedList::feed-icon");
        assert_eq!(size_of(&icon), (20.0, 20.0));
        assert_eq!(property(&icon, "corner"), "5");
        assert_eq!(property(&icon, "edge"), "0");
        assert_eq!(color_of(&icon, "tile-color").alpha(), 0, "no backing tile");
        assert_eq!(size_of(&find_by_id(&window, "SiteIcon::art")), (20.0, 20.0));
        assert_eq!(by_id(&window, "SiteIcon::glyph").len(), 0);
    }

    #[test]
    fn a_feed_icon_and_its_image_have_no_accessible_role_and_the_row_keeps_its_title() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![
            feed_row_with(3, 1, Some(sample_icon(8, 8))),
            feed_row_with(4, 1, None),
        ])));
        show(&window);

        let none = Some(i_slint_backend_testing::AccessibleRole::None);
        assert_eq!(find_by_id(&window, "SiteIcon::art").accessible_role(), none);
        assert_eq!(find_by_id(&window, "SiteIcon::glyph").accessible_role(), none);
        for icon in by_id(&window, "FeedList::feed-icon") {
            assert_eq!(icon.accessible_role(), none);
        }
        let labels: Vec<_> = list_items(&window).iter().map(|row| row.accessible_label().unwrap().to_string()).collect();
        assert_eq!(labels, ["Feed", "Feed"]);
    }

    #[test]
    fn a_feed_with_no_icon_shows_the_glyph_at_56_percent_of_the_square() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![feed_row_with(3, 1, None)])));
        show(&window);

        assert_eq!(by_id(&window, "SiteIcon::art").len(), 0);
        let glyph = find_by_id(&window, "SiteIcon::glyph");
        let (width, height) = size_of(&glyph);
        assert!((width - 11.2).abs() < 0.01 && (height - 11.2).abs() < 0.01, "{width} by {height}");
        let (icon, glyph) = (find_by_id(&window, "FeedList::feed-icon"), glyph.absolute_position());
        let origin = icon.absolute_position();
        assert!((glyph.x - origin.x - 4.4).abs() < 0.01 && (glyph.y - origin.y - 4.4).abs() < 0.01, "centered");
    }

    #[test]
    fn the_glyph_tile_is_6_8_or_12_percent_by_row_state_and_the_glyph_color_follows() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![feed_row_with(3, 1, None), feed_row_with(4, 1, None)])));
        window.set_selected_feed_id(3);
        show(&window);
        let icons = by_id(&window, "FeedList::feed-icon");
        let tile = |i: usize| color_of(&icons[i], "tile-color");
        let glyph = |i: usize| color_of(&icons[i], "glyph-color");

        window.set_focused_panel(0);
        assert_eq!((percent(tile(0)), rgb(tile(0))), (6, rgb(sel_text(&window))), "selected, focused");
        assert_eq!(hex(glyph(0)), hex(sel_text(&window)));
        assert_eq!(percent(tile(1)), 12, "not selected");
        assert_eq!(hex(glyph(1)), hex(secondary(&window)));

        window.set_focused_panel(1);
        assert_eq!(percent(tile(0)), 8, "selected, pane without focus");
        assert_eq!(percent(tile(1)), 12);
        assert_eq!(hex(glyph(0)), hex(secondary(&window)));
        assert_eq!(rgb(tile(0)), rgb(secondary(&window)), "the tile is the text color");
    }

    #[test]
    fn a_non_square_icon_sits_whole_on_a_12_percent_field_on_every_row() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![
            feed_row_with(3, 1, Some(sample_icon(128, 48))),
            feed_row_with(4, 1, Some(sample_icon(128, 48))),
            feed_row_with(5, 1, Some(sample_icon(32, 32))),
        ])));
        window.set_selected_feed_id(3);
        show(&window);
        let icons = by_id(&window, "FeedList::feed-icon");

        for focus in [0, 1] {
            window.set_focused_panel(focus);
            assert_eq!(percent(color_of(&icons[0], "tile-color")), 12, "selected, focus {focus}");
            assert_eq!(percent(color_of(&icons[1], "tile-color")), 12, "not selected");
            assert_eq!(color_of(&icons[2], "tile-color").alpha(), 0, "a square icon has no field");
        }
        // `fit` guards the property only; the pixel look is an owner check.
        assert_eq!(property(&icons[0], "fit"), "contain");
    }

    #[test]
    fn a_16_pixel_icon_is_drawn_at_the_icon_size_with_no_cap() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![feed_row_with(3, 1, Some(sample_icon(16, 16)))])));
        show(&window);

        assert_eq!(size_of(&find_by_id(&window, "SiteIcon::art")), (20.0, 20.0));
        assert_eq!(property(&find_by_id(&window, "FeedList::feed-icon"), "fit"), "contain");
        assert_eq!(color_of(&find_by_id(&window, "FeedList::feed-icon"), "tile-color").alpha(), 0);
    }

    /// The x of the feed icon from the pane edge, for a feed row at this level.
    fn feed_icon_x(window: &AppWindow) -> f32 {
        let row = list_items(window).remove(0);
        find_by_id(window, "FeedList::feed-icon").absolute_position().x - row.absolute_position().x
    }

    #[test]
    fn a_feed_icon_is_at_8_plus_12_a_level_plus_38_pixels_for_one_source_and_for_several() {
        for (level, x) in [(1, 46.0), (2, 58.0)] {
            let window = new_window();
            window.set_feed_items(ModelRc::new(VecModel::from(vec![feed_row_with(3, level, None)])));
            show(&window);

            assert_eq!(feed_icon_x(&window), x, "level {level}");
            assert_eq!(by_id(&window, "FeedList::chevron").len(), 0, "no chevron slot");
            let title = find_by_id(&window, "FeedList::title");
            let icon = find_by_id(&window, "FeedList::feed-icon");
            assert_eq!(title.absolute_position().x, icon.absolute_position().x + 24.0, "4 pixels after the icon");
        }
    }

    #[test]
    fn a_folder_and_a_source_row_have_no_feed_icon() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![
            row_of(SidebarKind::Source, 1, "Source", 0),
            row_of(SidebarKind::Folder, 2, "Folder", 0),
        ])));
        show(&window);

        assert_eq!(by_id(&window, "FeedList::feed-icon").len(), 0);
    }

    /// The sidebar rows of one source (levels 0 and 1) or of several (levels 1 and 2).
    fn nested_rows(several: bool) -> Vec<FeedListItem> {
        let (folder, feed) = if several { (1, 2) } else { (0, 1) };
        let mut rows = Vec::new();
        if several {
            rows.push(row_of(SidebarKind::Source, 1, "Source", 0));
        }
        rows.push(FeedListItem { indent: folder, ..row_of(SidebarKind::Folder, 2, "Folder", 0) });
        rows.push(feed_row_with(3, feed, None));
        rows
    }

    fn window_with_nested_rows(several: bool) -> AppWindow {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(nested_rows(several))));
        show(&window);
        window
    }

    /// The x of an element from the pane edge, which is the left edge of the first row.
    fn x_in_pane(window: &AppWindow, element: &ElementHandle) -> f32 {
        element.absolute_position().x - list_items(window)[0].absolute_position().x
    }

    #[test]
    fn the_sidebar_content_starts_8_pixels_from_the_edge_and_each_level_adds_12() {
        for several in [false, true] {
            let window = window_with_nested_rows(several);
            let folder_level = if several { 1.0 } else { 0.0 };

            let chevrons = by_id(&window, "FeedList::chevron");
            let expected: Vec<f32> = if several { vec![8.0, 20.0] } else { vec![8.0] };
            let at: Vec<f32> = chevrons.iter().map(|chevron| x_in_pane(&window, chevron)).collect();
            assert_eq!(at, expected, "chevron slots, several: {several}");

            let folder_icon = x_in_pane(&window, &find_by_id(&window, "FeedList::folder-icon"));
            assert_eq!(folder_icon, 8.0 + folder_level * 12.0 + 28.0, "several: {several}");
            let feed_icon = x_in_pane(&window, &find_by_id(&window, "FeedList::feed-icon"));
            assert_eq!(feed_icon, folder_icon + 10.0, "10 pixels right of the folder icon, several: {several}");
        }
    }

    #[test]
    fn the_nested_sidebar_rows_are_32_pixels_with_a_chevron_on_each_header_and_one_icon_per_kind() {
        for (several, rows) in [(false, 2), (true, 3)] {
            let window = window_with_nested_rows(several);

            let heights: Vec<f32> = list_items(&window).iter().map(|row| row.size().height).collect();
            assert_eq!(heights, vec![32.0; rows], "several: {several}");
            assert_eq!(by_id(&window, "FeedList::chevron").len(), rows - 1, "a feed has no chevron slot");
            assert_eq!(by_id(&window, "FeedList::folder-icon").len(), 1);
            assert_eq!(by_id(&window, "FeedList::feed-icon").len(), 1);
        }
    }

    #[test]
    fn a_click_in_the_left_strip_of_a_row_selects_it() {
        for several in [false, true] {
            for kind in [SidebarKind::Feed, SidebarKind::Folder, SidebarKind::Source] {
                if kind == SidebarKind::Source && !several {
                    continue;
                }
                let window = window_with_nested_rows(several);
                let selected = Rc::new(RefCell::new(Vec::new()));
                window.on_feed_selected({
                    let selected = selected.clone();
                    move |id| selected.borrow_mut().push(("feed", id))
                });
                window.on_folder_selected({
                    let selected = selected.clone();
                    move |_, id| selected.borrow_mut().push(("folder", id))
                });
                window.on_source_selected({
                    let selected = selected.clone();
                    move |id| selected.borrow_mut().push(("source", id))
                });
                let rows = list_items(&window);
                let row = &rows[nested_rows(several).iter().position(|item| item.kind == kind).unwrap()];
                let at = row.absolute_position();

                pointer_click(&window, at.x + 4.0, at.y + 16.0);

                let expected = match kind {
                    SidebarKind::Feed => ("feed", 3),
                    SidebarKind::Folder => ("folder", 2),
                    SidebarKind::Source => ("source", 1),
                    SidebarKind::Starred => unreachable!("the loop has no Starred row"),
                };
                assert_eq!(*selected.borrow(), [expected], "{kind:?}, several: {several}");
            }
        }
    }

    #[test]
    fn a_click_in_the_left_strip_of_a_row_does_not_toggle_it() {
        let window = window_with_nested_rows(true);
        let toggled = Rc::new(Cell::new(false));
        window.on_folder_toggled({
            let toggled = toggled.clone();
            move |_| toggled.set(true)
        });
        let at = list_items(&window)[1].absolute_position();

        pointer_click(&window, at.x + 10.0, at.y + 16.0);

        assert!(!toggled.get());
    }

    #[test]
    fn a_folder_and_the_unfiled_row_show_a_folder_icon_and_a_source_row_shows_none() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![
            row_of(SidebarKind::Source, 1, "Source", 0),
            row_of(SidebarKind::Folder, 2, "Folder", 0),
            row_of(SidebarKind::Folder, -1, "Unfiled", 0),
            row_of(SidebarKind::Feed, 3, "Feed", 0),
        ])));
        show(&window);

        let icons = by_id(&window, "FeedList::folder-icon");
        assert_eq!(icons.len(), 2);
        for icon in &icons {
            assert_eq!(size_of(icon), (20.0, 20.0));
            assert_eq!(icon.accessible_role(), Some(i_slint_backend_testing::AccessibleRole::None));
        }
        let rows = list_items(&window);
        let icon_rows: Vec<f32> = icons.iter().map(|icon| icon.absolute_position().y).collect();
        let row_ys: Vec<f32> = [1, 2].iter().map(|i| rows[*i].absolute_position().y + 6.0).collect();
        assert_eq!(icon_rows, row_ys, "centered in a 32 pixel row");
    }

    #[test]
    fn the_folder_icon_follows_the_chevron_color_in_the_four_states() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![
            row_of(SidebarKind::Folder, 2, "Folder", 0),
            row_of(SidebarKind::Folder, 4, "Other", 0),
        ])));
        window.set_selected_folder_id(2);
        window.set_selected_folder_source_id(1);
        show(&window);
        let rows = list_items(&window);

        for (focus, row, selected_text) in [(0, 0, true), (1, 0, false), (0, 1, false), (1, 1, false)] {
            window.set_focused_panel(focus);
            let (chevron, icon) = (color_of(&rows[row], "chevron-color"), color_of(&rows[row], "folder-icon-color"));
            assert_eq!(hex(icon), hex(chevron), "pane {focus}, row {row}");
            let expected = if selected_text { sel_text(&window) } else { secondary(&window) };
            assert_eq!(hex(icon), hex(expected), "pane {focus}, row {row}");
        }
    }

    #[test]
    fn folder_and_feed_rows_have_one_font_weight_and_a_source_row_keeps_its_own() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![
            row_of(SidebarKind::Source, 1, "Source", 0),
            row_of(SidebarKind::Folder, 2, "Folder", 0),
            row_of(SidebarKind::Feed, 3, "Feed", 0),
        ])));
        show(&window);

        let weights: Vec<String> = list_items(&window).iter().map(|row| property(row, "title-weight")).collect();

        assert_eq!(weights, ["800", "400", "400"]);
    }

    // ── O and Return ────────────────────────────────────────────────────────────

    /// Counts the runs of Open in Browser, with the action enabled or not.
    fn count_open_in_browser(window: &AppWindow, enabled: bool) -> Rc<Cell<u32>> {
        window.set_open_in_browser_action(crate::ActionState { enabled, reason: "".into() });
        let runs = Rc::new(Cell::new(0));
        window.on_open_in_browser({
            let runs = runs.clone();
            move || runs.set(runs.get() + 1)
        });
        runs
    }

    /// The shortcut text of each item of a menu, by item title.
    fn menu_shortcuts(window: &AppWindow, menu: &str) -> Vec<(String, String)> {
        open_menu(window, menu);
        let find = |id: &str| {
            i_slint_backend_testing::ElementQuery::from_root(window)
                .match_descendants()
                .match_id(id)
                .find_all()
        };
        let shortcuts = find("MenuItemBase::shortcut");
        let items = find("MenuItemBase::label")
            .into_iter()
            .map(|label| {
                let shortcut = shortcuts
                    .iter()
                    .find(|s| s.absolute_position().y == label.absolute_position().y)
                    .and_then(|s| s.accessible_label())
                    .unwrap_or_default();
                (label.accessible_label().unwrap_or_default().to_string(), shortcut.to_string())
            })
            .collect::<Vec<_>>();
        close_menu(window);
        let mut unique = Vec::new();
        for item in items {
            if !unique.contains(&item) {
                unique.push(item);
            }
        }
        unique
    }

    #[test]
    fn o_runs_open_in_browser_in_every_pane_the_sidebar_included() {
        let window = new_window();
        let runs = count_open_in_browser(&window, true);
        show(&window);

        for (pane, expected) in [(0, 1), (1, 2), (2, 3)] {
            window.set_focused_panel(pane);
            press_key(&window, "o");
            assert_eq!(runs.get(), expected, "pane {pane}");
            assert_eq!(window.get_focused_panel(), pane);
        }
    }

    #[test]
    fn o_works_while_a_toolbar_button_a_header_button_or_a_splitter_has_focus() {
        let window = new_window();
        let runs = count_open_in_browser(&window, true);
        show(&window);
        apply_inputs(&window, all_on());
        window.set_open_in_browser_action(crate::ActionState { enabled: true, reason: "".into() });

        tab_through(&window, 2, false);
        assert_eq!(focus_holder(&window), "Add Feed");
        press_key(&window, "o");
        assert_eq!(runs.get(), 1);
        assert_eq!(focus_holder(&window), "Add Feed");

        tab_through(&window, 6, false);
        assert_eq!(focus_holder(&window), "Mark All Read");
        press_key(&window, "o");
        assert_eq!(runs.get(), 2);
        assert_eq!(focus_holder(&window), "Mark All Read");

        focus_splitter(&window, 0);
        press_key(&window, "o");
        assert_eq!(runs.get(), 3);
        assert_eq!(focus_holder(&window), "sidebar splitter");
    }

    #[test]
    fn o_does_nothing_while_open_in_browser_is_disabled() {
        let window = new_window();
        let runs = count_open_in_browser(&window, false);
        show(&window);

        for pane in 0..3 {
            window.set_focused_panel(pane);
            press_key(&window, "o");
        }

        assert_eq!(runs.get(), 0);
    }

    #[test]
    fn return_runs_open_in_browser_in_the_list_and_in_the_view() {
        use slint::platform::Key;
        let window = new_window();
        let runs = count_open_in_browser(&window, true);
        show(&window);

        window.set_focused_panel(1);
        press_key(&window, Key::Return);
        assert_eq!(runs.get(), 1);
        window.set_focused_panel(2);
        press_key(&window, Key::Return);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn return_does_nothing_in_the_sidebar() {
        let window = new_window();
        let runs = count_open_in_browser(&window, true);
        show(&window);
        window.set_focused_panel(0);

        press_key(&window, slint::platform::Key::Return);

        assert_eq!(runs.get(), 0);
    }

    #[test]
    fn return_does_nothing_while_open_in_browser_is_disabled() {
        let window = new_window();
        let runs = count_open_in_browser(&window, false);
        show(&window);

        for pane in 1..3 {
            window.set_focused_panel(pane);
            press_key(&window, slint::platform::Key::Return);
        }

        assert_eq!(runs.get(), 0);
    }

    #[test]
    fn return_with_a_splitter_focused_follows_the_last_pane() {
        use slint::platform::Key;
        let window = new_window();
        let runs = count_open_in_browser(&window, true);
        show(&window);
        focus_splitter(&window, 0);

        for (pane, expected) in [(1, 1), (2, 2), (0, 2)] {
            window.set_focused_panel(pane);
            press_key(&window, Key::Return);
            assert_eq!(runs.get(), expected, "pane {pane}");
            assert_eq!(focus_holder(&window), "sidebar splitter");
        }
    }

    #[test]
    fn return_on_a_focused_toolbar_button_activates_that_button_once_and_not_open_in_browser() {
        use slint::platform::Key;
        let window = new_window();
        let refreshes = Rc::new(Cell::new(0));
        window.on_refresh_all({
            let refreshes = refreshes.clone();
            move || refreshes.set(refreshes.get() + 1)
        });
        let runs = count_open_in_browser(&window, true);
        show(&window);
        apply_inputs(&window, all_on());
        window.set_open_in_browser_action(crate::ActionState { enabled: true, reason: "".into() });
        window.set_focused_panel(1);

        tab_through(&window, 3, false);
        assert_eq!(focus_holder(&window), "Refresh All");
        press_key(&window, Key::Return);
        assert_eq!((refreshes.get(), runs.get()), (1, 0));

        tab_through(&window, 3, false);
        assert_eq!(focus_holder(&window), "Open in Browser");
        press_key(&window, Key::Return);
        assert_eq!(runs.get(), 1, "the button runs it, and the scope does not run it again");
    }

    #[test]
    fn return_on_a_focused_header_button_activates_that_button_only() {
        use slint::platform::Key;
        let window = new_window();
        let marks = Rc::new(Cell::new(0));
        window.on_mark_all_read({
            let marks = marks.clone();
            move || marks.set(marks.get() + 1)
        });
        let runs = count_open_in_browser(&window, true);
        show(&window);
        apply_inputs(&window, all_on());
        window.set_open_in_browser_action(crate::ActionState { enabled: true, reason: "".into() });
        window.set_focused_panel(1);
        tab_to_mark_all_read(&window);

        press_key(&window, Key::Return);

        assert_eq!((marks.get(), runs.get()), (1, 0));
    }

    #[test]
    fn o_and_return_work_after_a_click_in_the_body_text() {
        use slint::platform::Key;
        let window = window_with_a_long_article();
        let runs = count_open_in_browser(&window, true);
        window.set_focused_panel(0);

        click_body_text(&window);
        press_key(&window, Key::Return);
        assert_eq!(runs.get(), 1);
        assert_eq!(window.get_focused_panel(), 2);

        window.set_focused_panel(0);
        click_body_text(&window);
        press_key(&window, "o");
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn the_article_menu_item_open_in_browser_shows_o_and_runs_the_callback() {
        let window = new_window();
        let runs = count_open_in_browser(&window, true);
        show(&window);

        let shortcuts = menu_shortcuts(&window, "Article");
        assert!(shortcuts.contains(&("Open in Browser".to_string(), "O".to_string())), "{shortcuts:?}");
        click_menu_item(&window, "Article", "Open in Browser");

        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn the_menu_keys_are_n_l_o_s_and_u_with_no_control_and_the_other_shortcuts_use_control() {
        let window = new_window();
        show(&window);

        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            menu_shortcuts(&window, "Article")[..5],
            [pair("Next Unread", "N"), pair("Mark All Read", "L"), pair("Open in Browser", "O"), pair("Star", "S"), pair("Mark as Unread", "U")]
        );
        assert_eq!(
            menu_shortcuts(&window, "Article")[5..],
            [pair("Mark Below as Read", ""), pair("Select Feed in Sidebar", ""), pair("Mark All Read in Feed", ""), pair("Copy Article URL", "")]
        );
        for menu in ["File", "Edit", "View"] {
            for (item, shortcut) in menu_shortcuts(&window, menu) {
                assert!(shortcut.is_empty() || shortcut.chars().count() > 1, "{item}: {shortcut}");
            }
        }
    }

    #[test]
    fn the_images_item_follows_the_filter_item_with_no_shortcut_and_is_always_enabled() {
        let window = new_window();
        let runs = Rc::new(Cell::new(0));
        window.on_toggle_images({
            let runs = runs.clone();
            move || runs.set(runs.get() + 1)
        });
        show(&window);
        // With nothing selected, the filter item is disabled.
        let after_sidebar = |window: &AppWindow| menu_shortcuts(window, "View")[1..3].to_vec();
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());

        assert_eq!(after_sidebar(&window)[1], pair("Hide Images", ""));
        assert_eq!(after_sidebar(&window)[0].0, "Hide Read Articles");
        click_menu_item(&window, "View", "Hide Images");
        assert_eq!(runs.get(), 1);

        window.set_images_visible(false);
        assert_eq!(after_sidebar(&window)[1], pair("Show Images", ""));
        click_menu_item(&window, "View", "Show Images");
        assert_eq!(runs.get(), 2);
    }

    // ── S ───────────────────────────────────────────────────────────────────────

    /// Counts the runs of Star, with the action enabled or not.
    fn count_stars(window: &AppWindow, enabled: bool) -> Rc<Cell<u32>> {
        window.set_star_action(crate::ActionState { enabled, reason: "".into() });
        let runs = Rc::new(Cell::new(0));
        window.on_toggle_star({
            let runs = runs.clone();
            move || runs.set(runs.get() + 1)
        });
        runs
    }

    #[test]
    fn s_works_in_every_pane_and_while_a_toolbar_button_a_header_button_or_a_splitter_has_focus() {
        let window = new_window();
        let runs = count_stars(&window, true);
        show(&window);
        apply_inputs(&window, all_on());
        window.set_star_action(crate::ActionState { enabled: true, reason: "".into() });

        for (pane, expected) in [(0, 1), (1, 2), (2, 3)] {
            window.set_focused_panel(pane);
            press_key(&window, "s");
            assert_eq!(runs.get(), expected, "pane {pane}");
            assert_eq!(window.get_focused_panel(), pane);
        }

        tab_through(&window, 2, false);
        assert_eq!(focus_holder(&window), "Add Feed");
        press_key(&window, "s");
        assert_eq!(runs.get(), 4);
        assert_eq!(focus_holder(&window), "Add Feed");

        tab_through(&window, 6, false);
        assert_eq!(focus_holder(&window), "Mark All Read");
        press_key(&window, "s");
        assert_eq!(runs.get(), 5);
        assert_eq!(focus_holder(&window), "Mark All Read");

        focus_splitter(&window, 0);
        press_key(&window, "s");
        assert_eq!(runs.get(), 6);
        assert_eq!(focus_holder(&window), "sidebar splitter");
    }

    #[test]
    fn s_does_nothing_with_no_article_open_and_while_the_item_is_disabled() {
        let window = new_window();
        let runs = count_stars(&window, false);
        show(&window);

        for pane in 0..3 {
            window.set_focused_panel(pane);
            press_key(&window, "s");
        }
        click_menu_item(&window, "Article", "Star");

        assert_eq!(runs.get(), 0);
    }

    #[test]
    fn s_does_not_change_the_focused_pane_or_the_selection() {
        let window = new_window();
        let runs = count_stars(&window, true);
        let selections = Rc::new(Cell::new(0));
        window.on_feed_selected({
            let selections = selections.clone();
            move |_| selections.set(selections.get() + 1)
        });
        window.on_article_selected({
            let selections = selections.clone();
            move |_| selections.set(selections.get() + 1)
        });
        window.on_navigate_article({
            let selections = selections.clone();
            move |_| selections.set(selections.get() + 1)
        });
        window.set_selected_article_id(7);
        window.set_selected_feed_id(3);
        show(&window);

        for pane in 0..3 {
            window.set_focused_panel(pane);
            press_key(&window, "s");
            assert_eq!(window.get_focused_panel(), pane);
        }

        assert_eq!(runs.get(), 3);
        assert_eq!(selections.get(), 0);
        assert_eq!((window.get_selected_article_id(), window.get_selected_feed_id()), (7, 3));
    }

    #[test]
    fn s_works_after_a_click_in_the_body_text() {
        let window = window_with_a_long_article();
        let runs = count_stars(&window, true);

        window.set_focused_panel(0);

        click_body_text(&window);
        press_key(&window, "s");

        assert_eq!(runs.get(), 1);
        assert_eq!(window.get_focused_panel(), 0, "the key does not make the view the focused pane");
    }

    #[test]
    fn the_article_menu_item_is_star_then_unstar_with_the_key_s() {
        let window = new_window();
        let runs = count_stars(&window, true);
        show(&window);
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());

        assert!(menu_shortcuts(&window, "Article").contains(&pair("Star", "S")));
        click_menu_item(&window, "Article", "Star");
        assert_eq!(runs.get(), 1);

        window.set_article_starred(true);
        let shortcuts = menu_shortcuts(&window, "Article");
        assert!(shortcuts.contains(&pair("Unstar", "S")), "{shortcuts:?}");
        assert!(!shortcuts.iter().any(|(title, _)| title == "Star"), "{shortcuts:?}");
        click_menu_item(&window, "Article", "Unstar");
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn with_no_article_open_the_menu_item_is_star_and_disabled() {
        let window = new_window();
        show(&window);

        assert!(!window.get_article_starred());
        assert!(!window.get_star_action().enabled);
        assert!(menu_shortcuts(&window, "Article").contains(&("Star".to_string(), "S".to_string())));
    }

    // ── U ───────────────────────────────────────────────────────────────────────

    /// Counts the runs of Mark as Unread, with the action enabled or not.
    fn count_reads(window: &AppWindow, enabled: bool) -> Rc<Cell<u32>> {
        window.set_mark_unread_action(crate::ActionState { enabled, reason: "".into() });
        let runs = Rc::new(Cell::new(0));
        window.on_toggle_read({
            let runs = runs.clone();
            move || runs.set(runs.get() + 1)
        });
        runs
    }

    #[test]
    fn u_works_in_every_pane_while_a_toolbar_button_a_header_button_or_a_splitter_has_focus_and_after_a_click_in_the_body_text() {
        let window = new_window();
        let runs = count_reads(&window, true);
        show(&window);
        apply_inputs(&window, all_on());
        window.set_mark_unread_action(crate::ActionState { enabled: true, reason: "".into() });

        for (pane, expected) in [(0, 1), (1, 2), (2, 3)] {
            window.set_focused_panel(pane);
            press_key(&window, "u");
            assert_eq!(runs.get(), expected, "pane {pane}");
            assert_eq!(window.get_focused_panel(), pane);
        }

        tab_through(&window, 2, false);
        assert_eq!(focus_holder(&window), "Add Feed");
        press_key(&window, "u");
        assert_eq!(runs.get(), 4);
        assert_eq!(focus_holder(&window), "Add Feed");

        tab_through(&window, 6, false);
        assert_eq!(focus_holder(&window), "Mark All Read");
        press_key(&window, "u");
        assert_eq!(runs.get(), 5);
        assert_eq!(focus_holder(&window), "Mark All Read");

        focus_splitter(&window, 0);
        press_key(&window, "u");
        assert_eq!(runs.get(), 6);
        assert_eq!(focus_holder(&window), "sidebar splitter");

        let window = window_with_a_long_article();
        let runs = count_reads(&window, true);
        window.set_focused_panel(0);
        click_body_text(&window);
        press_key(&window, "u");
        assert_eq!(runs.get(), 1);
        assert_eq!(window.get_focused_panel(), 0, "the key does not make the view the focused pane");
    }

    #[test]
    fn u_does_nothing_with_no_article_open_and_while_the_item_is_disabled() {
        let window = new_window();
        let runs = count_reads(&window, false);
        show(&window);

        for pane in 0..3 {
            window.set_focused_panel(pane);
            press_key(&window, "u");
        }
        click_menu_item(&window, "Article", "Mark as Unread");

        assert_eq!(runs.get(), 0);
    }

    #[test]
    fn u_does_not_change_the_focused_pane_or_the_selection() {
        let window = new_window();
        let runs = count_reads(&window, true);
        let selections = Rc::new(Cell::new(0));
        window.on_feed_selected({
            let selections = selections.clone();
            move |_| selections.set(selections.get() + 1)
        });
        window.on_article_selected({
            let selections = selections.clone();
            move |_| selections.set(selections.get() + 1)
        });
        window.on_navigate_article({
            let selections = selections.clone();
            move |_| selections.set(selections.get() + 1)
        });
        window.set_selected_article_id(7);
        window.set_selected_feed_id(3);
        show(&window);

        for pane in 0..3 {
            window.set_focused_panel(pane);
            press_key(&window, "u");
            assert_eq!(window.get_focused_panel(), pane);
        }

        assert_eq!(runs.get(), 3);
        assert_eq!(selections.get(), 0);
        assert_eq!((window.get_selected_article_id(), window.get_selected_feed_id()), (7, 3));
    }

    #[test]
    fn the_menu_item_is_mark_as_unread_on_a_read_article_and_mark_as_read_on_an_unread_one() {
        let window = new_window();
        let runs = count_reads(&window, true);
        show(&window);
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());

        window.set_article_is_read(true);
        assert!(menu_shortcuts(&window, "Article").contains(&pair("Mark as Unread", "U")));
        click_menu_item(&window, "Article", "Mark as Unread");
        assert_eq!(runs.get(), 1);

        window.set_article_is_read(false);
        let shortcuts = menu_shortcuts(&window, "Article");
        assert!(shortcuts.contains(&pair("Mark as Read", "U")), "{shortcuts:?}");
        assert!(!shortcuts.iter().any(|(title, _)| title == "Mark as Unread"), "{shortcuts:?}");
        click_menu_item(&window, "Article", "Mark as Read");
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn with_no_article_open_the_menu_item_is_mark_as_unread_and_disabled() {
        let window = new_window();
        show(&window);

        assert!(!window.get_article_is_read());
        assert!(!window.get_mark_unread_action().enabled);
        assert!(menu_shortcuts(&window, "Article").contains(&("Mark as Unread".to_string(), "U".to_string())));
    }

    #[test]
    fn mark_as_unread_has_no_button_and_no_tooltip_reason() {
        let window = new_window();
        show(&window);
        window.set_article_is_read(true);

        let buttons = i_slint_backend_testing::ElementQuery::from_root(&window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::Button)
            .find_all();
        for button in buttons {
            let label = button.accessible_label().unwrap_or_default();
            assert!(label != "Mark as Unread" && label != "Mark as Read", "{label}");
        }
        for selected_article in [None, Some(2)] {
            apply_inputs(&window, ActionInputs { selected_article, ..all_on() });
            assert_eq!(window.get_mark_unread_action().reason.as_str(), "", "{selected_article:?}");
        }
    }

    // ── The title link ──────────────────────────────────────────────────────────

    /// A window with an open article that has a link, and the count of Open in Browser runs.
    fn window_with_a_title_link(title: &str) -> (AppWindow, Rc<Cell<u32>>) {
        let window = new_window();
        let runs = count_open_in_browser(&window, true);
        window.set_article_has_content(true);
        window.set_article_title(title.into());
        window.set_article_body(crate::rich_text::article_body("A paragraph of the body text."));
        window.set_selected_article_id(5);
        show(&window);
        (window, runs)
    }

    /// The pointer shape that the window shows, as the name of the built-in cursor.
    fn pointer_shape(window: &AppWindow) -> String {
        i_slint_backend_testing::access_testing_window(window.window(), |w| format!("{:?}", w.mouse_cursor()))
    }

    /// The window position of a point of the title block.
    fn title_point(window: &AppWindow, dx: f32, dy: f32) -> slint::LogicalPosition {
        let at = find_by_id(window, "ArticleView::title-link-text").absolute_position();
        slint::LogicalPosition::new(at.x + dx, at.y + dy)
    }

    fn move_pointer(window: &AppWindow, position: slint::LogicalPosition) {
        window.window().dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
    }

    fn press_pointer(window: &AppWindow, position: slint::LogicalPosition) {
        window.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
    }

    fn release_pointer(window: &AppWindow, position: slint::LogicalPosition) {
        window.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
    }

    /// The wrapper of the title, which holds the link.
    fn title_link(window: &AppWindow) -> ElementHandle {
        find_by_id(window, "ArticleView::title-link")
    }

    /// A title of three lines, with a short last line.
    fn three_line_title() -> String {
        format!("{}end", "word ".repeat(26))
    }

    /// The pointer position of line `line` (from 0) of the title, `dx` pixels from its left edge.
    fn title_line(window: &AppWindow, line: u32, dx: f32) -> slint::LogicalPosition {
        let one_line = 24.0;
        title_point(window, dx, one_line * line as f32 + one_line / 2.0)
    }

    /// Clicks a position of the window, as a press and a release.
    fn click_at(window: &AppWindow, position: slint::LogicalPosition) {
        pointer_click(window, position.x, position.y);
    }

    #[test]
    fn the_title_shows_the_pointing_hand_over_its_glyphs_and_not_beside_them() {
        let (window, _) = window_with_a_title_link("A title");

        move_pointer(&window, title_line(&window, 0, 5.0));
        assert_eq!(pointer_shape(&window), "BuiltIn(Pointer)");
        move_pointer(&window, title_line(&window, 0, 400.0));
        assert_eq!(pointer_shape(&window), "BuiltIn(Default)");
    }

    #[test]
    fn the_title_link_fires_on_release_and_not_on_press() {
        let (window, runs) = window_with_a_title_link("A title");
        let glyph = title_line(&window, 0, 5.0);

        move_pointer(&window, glyph);
        press_pointer(&window, glyph);
        assert_eq!(runs.get(), 0);
        release_pointer(&window, glyph);

        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn a_press_on_the_title_block_leaves_the_keyboard_focus_alone_and_keys_still_act() {
        use slint::platform::Key;
        let (window, _) = window_with_a_title_link("A title");
        let steps = record_steps(&window);
        click(&find_by_type(&window, "ArticleList"));
        assert_eq!(focus_holder(&window), "panes");
        let blank = title_line(&window, 0, 400.0);

        move_pointer(&window, blank);
        press_pointer(&window, blank);
        assert_eq!(focus_holder(&window), "panes");
        press_key(&window, Key::DownArrow);
        release_pointer(&window, blank);

        assert_eq!(focus_holder(&window), "panes");
        assert_eq!(*steps.borrow(), ["down"]);
    }

    #[test]
    fn the_title_default_action_makes_the_view_the_focused_pane_and_gives_the_scope_the_keyboard_focus() {
        use slint::platform::Key;
        let (window, runs) = window_with_a_title_link("A title");
        focus_splitter(&window, 0);
        assert_eq!(focus_holder(&window), "sidebar splitter");
        assert_eq!(window.get_focused_panel(), 1);

        title_link(&window).invoke_accessible_default_action();

        assert_eq!(runs.get(), 1);
        assert_eq!(window.get_focused_panel(), 2);
        assert_eq!(focus_holder(&window), "panes");
        press_key(&window, Key::DownArrow);
        assert_eq!(scroll_top(&window), 0.0, "a short body does not scroll");
        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 1, "a key acts on the view");
    }

    #[test]
    fn the_title_wrapper_has_the_role_button_and_the_title_as_label_and_its_default_action_opens_the_link() {
        use i_slint_backend_testing::AccessibleRole;
        let (window, runs) = window_with_a_title_link("A title");
        let wrapper = title_link(&window);

        assert_eq!(wrapper.accessible_role(), Some(AccessibleRole::Button));
        assert_eq!(wrapper.accessible_label().unwrap(), "A title");
        wrapper.invoke_accessible_default_action();

        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn a_click_on_the_blank_part_of_a_wrapped_title_opens_nothing_and_leaves_the_focused_pane() {
        let (window, runs) = window_with_a_title_link(&three_line_title());
        assert_eq!(title_link(&window).size().height.round(), 71.0, "three lines");
        assert_eq!(window.get_focused_panel(), 1);

        click_at(&window, title_line(&window, 2, 400.0));

        assert_eq!(runs.get(), 0);
        assert_eq!(window.get_focused_panel(), 1);
    }

    /// Records the focused pane at each run of Open in Browser.
    fn record_panes_at_open(window: &AppWindow) -> Rc<RefCell<Vec<i32>>> {
        let panes = Rc::new(RefCell::new(Vec::new()));
        window.on_open_in_browser({
            let panes = panes.clone();
            let window = window.as_weak();
            move || panes.borrow_mut().push(window.unwrap().get_focused_panel())
        });
        panes
    }

    #[test]
    fn a_click_on_the_title_glyphs_makes_the_view_the_focused_pane_and_runs_open_in_browser() {
        let (window, _) = window_with_a_title_link("A title");
        let panes = record_panes_at_open(&window);
        let glyph = title_line(&window, 0, 5.0);

        click_at(&window, glyph);
        assert_eq!(*panes.borrow(), [2], "from the list");
        assert_eq!(focus_holder(&window), "panes");

        click(&find_by_type(&window, "FeedList"));
        assert_eq!(window.get_focused_panel(), 0);
        click_at(&window, glyph);
        assert_eq!(*panes.borrow(), [2, 2], "from the sidebar");

        focus_splitter(&window, 0);
        assert_eq!(focus_holder(&window), "sidebar splitter");
        click_at(&window, glyph);
        assert_eq!(*panes.borrow(), [2, 2, 2], "from a splitter");
        assert_eq!(focus_holder(&window), "panes");
    }

    #[test]
    fn a_click_on_the_title_of_a_wrapped_title_hits_the_glyphs_of_each_line() {
        let (window, runs) = window_with_a_title_link(&three_line_title());
        assert_eq!(title_link(&window).size().height.round(), 71.0);

        for line in 0..3 {
            click_at(&window, title_line(&window, line, 5.0));
            assert_eq!(runs.get(), line + 1, "line {line}");
        }
    }

    fn color_property(window: &AppWindow, id: &str) -> slint::Color {
        color_of(&find_by_id(window, id), "shown-color")
    }

    #[test]
    fn with_a_link_the_title_is_20_pixels_and_in_the_link_color() {
        let (window, _) = window_with_a_title_link("A title");

        assert_eq!(property(&title_link(&window), "font-size"), "20");
        assert_eq!(color_property(&window, "ArticleView::title-link"), window.global::<crate::Sel>().get_link());
    }

    #[test]
    fn the_title_link_color_is_the_body_link_color() {
        let (window, _) = window_with_a_title_link("A title");
        let body = color_of(&find_by_id(&window, "ArticleView::body-text"), "shown-link-color");

        assert_eq!(color_property(&window, "ArticleView::title-link"), body);
        assert_eq!(body, window.global::<crate::Sel>().get_link());
    }

    #[test]
    fn with_no_link_the_title_is_plain_text_in_the_text_color_with_no_role_and_no_pointer() {
        let window = new_window();
        window.set_article_has_content(true);
        window.set_article_title("A title".into());
        show(&window);

        assert!(by_id(&window, "ArticleView::title-link").is_empty());
        let title = find_by_id(&window, "ArticleView::title-text");
        assert_eq!(title.accessible_role(), Some(i_slint_backend_testing::AccessibleRole::Text));
        let color = color_of(&title, "shown-color");
        assert_ne!(color, window.global::<crate::Sel>().get_link());
        assert!(contrast(color, window.global::<crate::Sel>().get_pane()) >= 4.5);
        let at = title.absolute_position();
        move_pointer(&window, slint::LogicalPosition::new(at.x + 5.0, at.y + 10.0));
        assert_eq!(pointer_shape(&window), "BuiltIn(Default)");
        assert_eq!(property(&find_by_type(&window, "ArticleView"), "title-size"), "20");
    }

    #[test]
    fn a_click_on_a_title_with_no_link_acts_as_a_click_in_the_view_outside_the_body_text() {
        let window = new_window();
        let runs = count_open_in_browser(&window, false);
        window.set_article_has_content(true);
        window.set_article_title("A title".into());
        show(&window);
        assert_eq!(window.get_focused_panel(), 1);

        let at = find_by_id(&window, "ArticleView::title-text").absolute_position();
        pointer_click(&window, at.x + 5.0, at.y + 10.0);

        assert_eq!(window.get_focused_panel(), 2);
        assert_eq!(focus_holder(&window), "panes");
        assert_eq!(runs.get(), 0);
    }

    #[test]
    fn a_title_with_star_angle_bracket_square_brackets_or_backslash_shows_as_written() {
        let width = |title: &str| {
            let (window, _) = window_with_a_title_link(title);
            property(&title_link(&window), "text-width").trim_end_matches("px").parse::<f32>().unwrap()
        };
        for (written, plain) in [
            ("a*b*c", "abc"),
            ("a**b**c", "abc"),
            ("a[b](c)d", "abd"),
            ("a<b>c</b>d", "acd"),
            ("a\\*b\\*c", "abc"),
            ("a\\b", "ab"),
        ] {
            assert!(width(written) > width(plain) + 3.0, "{written}: {} against {}", width(written), width(plain));
        }
    }

    #[test]
    fn a_title_that_wraps_over_three_lines_stays_inside_the_column() {
        let (window, _) = window_with_a_title_link(&three_line_title());
        let wrapper = title_link(&window);
        let body = find_by_id(&window, "ArticleView::body-text");

        assert_eq!(wrapper.size().width, body.size().width);
        assert_eq!(wrapper.size().height.round(), 71.0);
        assert!(
            wrapper.absolute_position().y + wrapper.size().height < body.absolute_position().y,
            "the title ends above the body"
        );
    }

    #[test]
    fn the_title_is_not_a_tab_stop_and_the_tab_order_does_not_change() {
        let (window, _) = window_with_a_title_link("A title");
        enable_every_action(&window);
        assert!(!by_id(&window, "ArticleView::title-link").is_empty());

        let stops = tab_through(&window, 16, false);

        let mut expected: Vec<_> = TOOLBAR_ORDER.to_vec();
        expected.extend(["panes", "Mark All Read", "Unread only", "Star", "sidebar splitter", "list splitter"]);
        expected.extend(&TOOLBAR_ORDER[..4]);
        assert_eq!(stops, expected);
    }

    #[test]
    fn an_empty_title_with_a_link_shows_an_empty_title_and_o_and_return_still_open_the_link() {
        let (window, runs) = window_with_a_title_link("");
        assert!(!by_id(&window, "ArticleView::title-link").is_empty());

        press_key(&window, "o");
        press_key(&window, slint::platform::Key::Return);

        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn a_click_on_a_row_of_the_article_list_still_selects_the_article() {
        let (window, _) = window_with_a_title_link("A title");
        set_articles(&window, vec![article_row(1, "One", false), article_row(2, "Two", false)]);
        let clicked = Rc::new(RefCell::new(Vec::new()));
        window.on_article_selected({
            let clicked = clicked.clone();
            move |id| clicked.borrow_mut().push(id)
        });

        click(&row_at(&window, 1));

        assert_eq!(*clicked.borrow(), [2]);
        assert_eq!(window.get_focused_panel(), 1);
    }

    // ── The Starred row ─────────────────────────────────────────────────────────

    fn starred_row(unread: i32) -> FeedListItem {
        FeedListItem { source_id: 0, ..row_of(SidebarKind::Starred, 0, "Starred", unread) }
    }

    /// The Starred row, then the nested rows of one source or of several.
    fn window_with_starred_and_nested_rows(several: bool) -> AppWindow {
        let window = new_window();
        let mut rows = vec![starred_row(2)];
        rows.extend(nested_rows(several));
        window.set_feed_items(ModelRc::new(VecModel::from(rows)));
        show(&window);
        window
    }

    fn window_with_the_starred_row(selected: bool) -> AppWindow {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![starred_row(2)])));
        window.set_selected_starred(selected);
        show(&window);
        window
    }

    #[test]
    fn the_sidebar_rows_are_32_pixels_apart_with_the_starred_row_first() {
        for several in [false, true] {
            let window = window_with_starred_and_nested_rows(several);

            let rows = list_items(&window);
            let heights: Vec<f32> = rows.iter().map(|row| row.size().height).collect();
            assert_eq!(heights, vec![32.0; rows.len()], "several: {several}");
            for pair in rows.windows(2) {
                assert_eq!(pair[1].absolute_position().y - pair[0].absolute_position().y, 32.0, "several: {several}");
            }
            assert_eq!(rows[0].accessible_label().as_deref(), Some("Starred"), "the first row");
            let header = &by_type(&window, "PaneHeader")[0];
            let header_bottom = header.absolute_position().y + header.size().height;
            assert_eq!(rows[0].absolute_position().y - header_bottom, 6.0, "6 pixels below the header");
        }
    }

    #[test]
    fn the_starred_row_is_32_pixels_with_the_tile_at_36_and_the_title_at_60_with_one_source_and_with_several() {
        for several in [false, true] {
            let window = window_with_starred_and_nested_rows(several);
            let row = &list_items(&window)[0];

            assert_eq!(row.size().height, 32.0);
            let tile = find_by_id(&window, "FeedList::starred-tile");
            assert_eq!(tile.absolute_position().x - row.absolute_position().x, 36.0, "several: {several}");
            let title = by_id(&window, "FeedList::title").remove(0);
            assert_eq!(title.absolute_position().x - row.absolute_position().x, 60.0, "several: {several}");
            assert_eq!(by_id(&window, "FeedList::feed-icon").len(), 1, "only the feed row has a feed icon");
        }
    }

    #[test]
    fn the_starred_tile_is_20_pixels_radius_5_with_a_14_pixel_star_and_the_feed_icon_alphas() {
        let window = window_with_the_starred_row(true);
        let tile = find_by_id(&window, "FeedList::starred-tile");
        assert_eq!(size_of(&tile), (20.0, 20.0));
        assert_eq!(property(&tile, "corner"), "5");
        let glyph = find_by_id(&window, "SiteIcon::glyph");
        let (width, height) = size_of(&glyph);
        assert!((width - 14.0).abs() < 0.01 && (height - 14.0).abs() < 0.01, "{width} by {height}");
        let (at, origin) = (glyph.absolute_position(), tile.absolute_position());
        assert!((at.x - origin.x - 3.0).abs() < 0.01 && (at.y - origin.y - 3.0).abs() < 0.01, "centered");
        let tile_color = |window: &AppWindow| color_of(&find_by_id(window, "FeedList::starred-tile"), "tile-color");

        window.set_focused_panel(0);
        assert_eq!((percent(tile_color(&window)), rgb(tile_color(&window))), (6, rgb(sel_text(&window))));
        window.set_focused_panel(1);
        assert_eq!((percent(tile_color(&window)), rgb(tile_color(&window))), (8, rgb(secondary(&window))));
        window.set_selected_starred(false);
        assert_eq!((percent(tile_color(&window)), rgb(tile_color(&window))), (12, rgb(secondary(&window))));
        window.set_focused_panel(0);
        assert_eq!(percent(tile_color(&window)), 12, "not selected, in the focused pane");
    }

    #[test]
    fn the_starred_glyph_color_is_secondary_and_the_selected_text_color_on_a_focused_selected_row() {
        let window = window_with_the_starred_row(true);
        let glyph = |window: &AppWindow| color_of(&find_by_id(window, "FeedList::starred-tile"), "glyph-color");

        window.set_focused_panel(0);
        assert_eq!(hex(glyph(&window)), hex(sel_text(&window)), "selected, focused");
        window.set_focused_panel(1);
        assert_eq!(hex(glyph(&window)), hex(secondary(&window)), "selected, pane without focus");
        window.set_selected_starred(false);
        window.set_focused_panel(0);
        assert_eq!(hex(glyph(&window)), hex(secondary(&window)), "not selected");
    }

    #[test]
    fn the_starred_title_is_regular_weight_at_13_pixels() {
        let window = window_with_the_starred_row(false);
        let row = &list_items(&window)[0];

        assert_eq!(property(row, "title-weight"), "400");
        assert_eq!(property(row, "title-size"), "13");
    }

    #[test]
    fn the_starred_row_looks_as_a_selected_feed_row_in_the_focused_pane_and_in_another_pane() {
        let starred = new_window();
        starred.set_feed_items(ModelRc::new(VecModel::from(vec![starred_row(2), row_of(SidebarKind::Feed, 3, "Feed", 2)])));
        starred.set_selected_starred(true);
        show(&starred);
        let feed = new_window();
        feed.set_feed_items(ModelRc::new(VecModel::from(vec![starred_row(2), row_of(SidebarKind::Feed, 3, "Feed", 2)])));
        feed.set_selected_feed_id(3);
        show(&feed);

        for focus in [0, 1] {
            starred.set_focused_panel(focus);
            feed.set_focused_panel(focus);
            let (starred_row, feed_row) = (&list_items(&starred)[0], &list_items(&feed)[1]);
            for name in ["fill-color", "title-color", "count-color"] {
                assert_eq!(hex(color_of(starred_row, name)), hex(color_of(feed_row, name)), "{name}, pane {focus}");
            }
            assert_ne!(color_of(starred_row, "fill-color").alpha(), 0, "the row is filled, pane {focus}");
        }
        starred.set_focused_panel(1);
        assert_eq!(hex(color_of(&list_items(&starred)[0], "fill-color")), hex(unfocused(&starred)));
        assert_eq!(color_of(&list_items(&starred)[1], "fill-color").alpha(), 0, "the feed row is not selected");
    }

    #[test]
    fn a_feed_row_tile_and_glyph_are_unchanged_after_the_site_icon_change() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![feed_row_with(3, 1, None)])));
        window.set_selected_feed_id(3);
        show(&window);
        window.set_focused_panel(0);

        let icon = find_by_id(&window, "FeedList::feed-icon");
        let glyph = find_by_id(&window, "SiteIcon::glyph");
        let (width, height) = size_of(&glyph);
        assert!((width - 11.2).abs() < 0.01 && (height - 11.2).abs() < 0.01, "56 percent of the square");
        assert_eq!(size_of(&icon), (20.0, 20.0));
        assert_eq!((percent(color_of(&icon, "tile-color")), rgb(color_of(&icon, "tile-color"))), (6, rgb(sel_text(&window))));
        assert_eq!(hex(color_of(&icon, "glyph-color")), hex(sel_text(&window)));
    }

    #[test]
    fn the_count_of_the_starred_row_has_a_width_at_two_and_none_at_zero() {
        for (unread, shown) in [(2, true), (0, false)] {
            let window = new_window();
            window.set_feed_items(ModelRc::new(VecModel::from(vec![starred_row(unread)])));
            show(&window);

            let count_box = by_id(&window, "FeedList::count-box").remove(0);

            assert_eq!(count_box.size().width > 0.0, shown, "unread {unread}");
        }
    }

    #[test]
    fn with_no_feeds_the_starred_row_is_shown_and_the_no_feeds_text_is_below_it_at_the_minimum_height() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![starred_row(0)])));
        window.set_sidebar_placeholder("No feeds yet. Use Add Feed or Import OPML.".into());
        show(&window);
        window.window().set_size(slint::PhysicalSize::new(660, 400));

        let row = &list_items(&window)[0];
        let text = find_by_id(&window, "FeedList::placeholder-text");

        assert_eq!(row.accessible_label().as_deref(), Some("Starred"));
        let row_bottom = row.absolute_position().y + row.size().height;
        assert!(text.absolute_position().y >= row_bottom, "the text starts at {} under the row end {row_bottom}", text.absolute_position().y);
        assert!(text.size().height > 0.0, "the text has room at the minimum height");
    }

    // ── The Star button ─────────────────────────────────────────────────────────

    /// A window with an open article, every action on, and the count of Star runs.
    fn window_with_the_star_button(starred: bool) -> (AppWindow, Rc<Cell<u32>>) {
        let window = new_window();
        enable_every_action(&window);
        let runs = count_stars(&window, true);
        window.set_article_has_content(true);
        window.set_article_title("A title".into());
        window.set_article_published_at("Dec 18, 2026".into());
        window.set_article_body(crate::rich_text::article_body("A paragraph of the body text."));
        window.set_selected_article_id(5);
        window.set_article_starred(starred);
        show(&window);
        (window, runs)
    }

    fn the_star_button(window: &AppWindow) -> StarBtn {
        let mut all = star_buttons(window);
        assert_eq!(all.len(), 1, "one Star button");
        all.remove(0)
    }

    /// Tabs until the Star button has the focus.
    fn tab_to_the_star_button(window: &AppWindow) {
        tab_through(window, 9, false);
        assert_eq!(focus_holder(window), "Unread only");
        tab(window, false);
        assert_eq!(focus_holder(window), "Star");
    }

    #[test]
    fn tab_walks_the_pane_scope_mark_all_read_the_filter_button_the_star_button_then_the_splitters_and_shift_tab_walks_back() {
        let (window, _) = window_with_the_star_button(false);
        assert_eq!(focus_holder(&window), "none");

        let forward = tab_through(&window, 12, false);
        let mut expected: Vec<_> = TOOLBAR_ORDER.to_vec();
        expected.extend(["panes", "Mark All Read", "Unread only", "Star", "sidebar splitter", "list splitter"]);
        assert_eq!(forward, expected);

        let backward = tab_through(&window, 8, true);
        let mut expected: Vec<_> = TOOLBAR_ORDER.iter().rev().copied().collect();
        expected.splice(0..0, ["sidebar splitter", "Star", "Unread only", "Mark All Read", "panes"]);
        expected.truncate(8);
        assert_eq!(backward, expected);
    }

    /// The stops that a walk of Tab visits, as the names of their holders.
    fn tab_stops(window: &AppWindow, count: usize) -> Vec<String> {
        tab_through(window, count, false)
    }

    #[test]
    fn the_body_text_and_the_title_take_no_tab_stop_after_the_move() {
        let (open, _) = window_with_the_star_button(false);
        let closed = new_window();
        enable_every_action(&closed);
        show(&closed);

        let mut without = tab_stops(&closed, 11);
        without.insert(9, "Star".into());

        assert_eq!(tab_stops(&open, 12), without);
    }

    /// Counts the callbacks that the keys of the key scope run, and Open in Browser.
    #[derive(Default)]
    struct KeyRuns {
        next_unread: Cell<u32>,
        mark_all_read: Cell<u32>,
        open_in_browser: Cell<u32>,
        toggle_read: Cell<u32>,
        list_steps: Cell<i32>,
        sidebar_steps: Cell<i32>,
    }

    fn count_keys(window: &AppWindow) -> Rc<KeyRuns> {
        let runs = Rc::new(KeyRuns::default());
        window.on_next_unread({
            let runs = runs.clone();
            move || runs.next_unread.set(runs.next_unread.get() + 1)
        });
        window.on_mark_all_read({
            let runs = runs.clone();
            move || runs.mark_all_read.set(runs.mark_all_read.get() + 1)
        });
        window.on_open_in_browser({
            let runs = runs.clone();
            move || runs.open_in_browser.set(runs.open_in_browser.get() + 1)
        });
        window.on_toggle_read({
            let runs = runs.clone();
            move || runs.toggle_read.set(runs.toggle_read.get() + 1)
        });
        window.on_navigate_article({
            let runs = runs.clone();
            move |delta| runs.list_steps.set(runs.list_steps.get() + delta)
        });
        window.on_navigate_sidebar({
            let runs = runs.clone();
            move |delta| runs.sidebar_steps.set(runs.sidebar_steps.get() + delta)
        });
        runs
    }

    #[test]
    fn with_the_star_button_focused_and_the_list_the_focused_pane_j_and_k_step_the_list_and_left_arrow_moves_the_pane_to_the_sidebar() {
        use slint::platform::Key;
        let (window, _) = window_with_the_star_button(false);
        let runs = count_keys(&window);
        tab_to_the_star_button(&window);
        window.set_focused_panel(1);

        press_key(&window, "j");
        press_key(&window, "j");
        press_key(&window, "k");
        assert_eq!(runs.list_steps.get(), 1);
        assert_eq!(runs.sidebar_steps.get(), 0);
        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(focus_holder(&window), "Star");

        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 0);
        assert_eq!(focus_holder(&window), "Star");

        press_key(&window, "j");
        assert_eq!((runs.sidebar_steps.get(), runs.list_steps.get()), (1, 1));
    }

    #[test]
    fn no_key_on_the_star_button_makes_the_view_the_focused_pane() {
        use slint::platform::Key;
        let keys: [slint::SharedString; 13] = [
            "j".into(), "k".into(), "n".into(), "l".into(), "o".into(), "s".into(), "u".into(),
            Key::UpArrow.into(), Key::DownArrow.into(), Key::LeftArrow.into(), " ".into(),
            Key::Return.into(), "x".into(),
        ];
        for pane in [0, 1] {
            for key in keys.iter() {
                let (window, _) = window_with_the_star_button(false);
                tab_to_the_star_button(&window);
                window.set_focused_panel(pane);

                press_key(&window, key.clone());

                assert_ne!(window.get_focused_panel(), 2, "{key:?} in pane {pane}");
                assert_eq!(focus_holder(&window), "Star", "{key:?} in pane {pane}");
            }
        }
        let (window, _) = window_with_the_star_button(false);
        tab_to_the_star_button(&window);
        window.set_focused_panel(1);
        press_key(&window, Key::Tab);
        assert_eq!(window.get_focused_panel(), 1, "Tab");
    }

    fn accessible_buttons_named_star(window: &AppWindow) -> usize {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::Button)
            .match_accessible_label("Star")
            .find_all()
            .len()
    }

    #[test]
    fn with_no_article_open_the_button_is_not_visible_takes_no_tab_stop_and_is_not_found_by_an_accessible_search() {
        let window = new_window();
        enable_every_action(&window);
        show(&window);

        assert!(star_buttons(&window).is_empty());
        assert_eq!(accessible_buttons_named_star(&window), 0);
        let stops = tab_stops(&window, 11);
        assert!(!stops.contains(&"Star".to_string()), "{stops:?}");

        window.set_article_has_content(true);
        assert_eq!(accessible_buttons_named_star(&window), 1);
        window.set_article_has_content(false);
        assert!(star_buttons(&window).is_empty());
        assert_eq!(accessible_buttons_named_star(&window), 0);
    }

    #[test]
    fn when_the_article_closes_while_the_button_has_focus_the_keyboard_focus_goes_to_the_key_scope() {
        let (window, _) = window_with_the_star_button(false);
        let runs = count_keys(&window);
        tab_to_the_star_button(&window);

        window.set_article_has_content(false);
        pass(1);

        assert_eq!(focus_holder(&window), "none");
        press_key(&window, "j");
        assert_eq!(runs.list_steps.get(), 1, "the key scope has the keyboard focus");
    }

    fn bottom_edge(element: &ElementHandle) -> f32 {
        element.absolute_position().y + element.size().height
    }

    /// The date text and the button of a window, as (x, y, width, height) pairs.
    fn date_line(window: &AppWindow) -> ((f32, f32), (f32, f32), (f32, f32)) {
        let star = the_star_button(window).star;
        let divider_y = by_id(window, "ArticleView::divider").remove(0).absolute_position().y;
        let date_x = by_id(window, "ArticleView::date-text").first().map_or(-1.0, |d| d.absolute_position().x);
        (
            (date_x, divider_y),
            (star.absolute_position().x + star.size().width, star.absolute_position().y),
            size_of(&star),
        )
    }

    #[test]
    fn the_button_shows_only_while_an_article_is_open_and_the_layout_does_not_shift_between_its_two_states() {
        let (outline, _) = window_with_the_star_button(false);
        let (filled, _) = window_with_the_star_button(true);

        let (before, after) = (date_line(&outline), date_line(&filled));
        assert_eq!(before.0, after.0, "the date and the divider stay");
        assert_eq!(before.1, after.1, "the right edge and the top of the button stay");
        assert_eq!(before.2.1, 28.0);
        assert_eq!(after.2.1, 28.0);

        outline.set_article_has_content(false);
        assert!(star_buttons(&outline).is_empty());
        outline.set_article_has_content(true);
        assert_eq!(star_buttons(&outline).len(), 1);
    }

    #[test]
    fn the_date_and_the_button_share_one_28_pixel_line_with_the_button_at_the_right_edge_of_the_column() {
        let (window, _) = window_with_the_star_button(false);
        let star = the_star_button(&window).star;
        let date = by_id(&window, "ArticleView::date-text").remove(0);
        let column_edge = right_edge(&by_id(&window, "ArticleView::title-link").remove(0));

        assert_eq!(star.size().height, 28.0);
        assert_eq!(right_edge(&star), column_edge);
        assert!(date.absolute_position().x < star.absolute_position().x);
        let (date_y, date_h) = (date.absolute_position().y, date.size().height);
        assert_eq!((date_y, date_h), (star.absolute_position().y, 28.0), "one line of 28 pixels");
        assert_eq!(by_id(&window, "ArticleView::divider").remove(0).absolute_position().y, bottom_edge(&star) + 8.0);
    }

    #[test]
    fn with_no_date_the_line_holds_the_button_alone() {
        let (window, _) = window_with_the_star_button(false);
        window.set_article_published_at("".into());
        let star = the_star_button(&window).star;
        let column_edge = right_edge(&by_id(&window, "ArticleView::title-link").remove(0));

        assert!(by_id(&window, "ArticleView::date-text").is_empty());
        assert_eq!(right_edge(&star), column_edge);
        assert_eq!(star.size().height, 28.0);
        let (with_date, _) = window_with_the_star_button(false);
        assert_eq!(star.size().width, the_star_button(&with_date).star.size().width);
    }

    #[test]
    fn the_button_is_outside_the_click_area_of_the_title() {
        let (window, _) = window_with_the_star_button(false);
        let star = the_star_button(&window).star;
        let title = title_link(&window);

        assert!(star.absolute_position().y >= bottom_edge(&title), "the button starts under the title");

        window.set_focused_panel(1);
        let runs = count_open_in_browser(&window, true);
        click(&star);
        assert_eq!(runs.get(), 0);
    }

    #[test]
    fn not_starred_shows_an_outline_star_and_star_and_starred_shows_a_filled_star_and_starred() {
        for (starred, word, outline, filled) in [(false, "Star", 1, 0), (true, "Starred", 0, 1)] {
            let (window, _) = window_with_the_star_button(starred);
            let button = the_star_button(&window).star;
            assert_eq!(property(&button, "word"), word);
            assert_eq!(by_id(&window, "StarButton::outline-star").len(), outline, "{starred}");
            assert_eq!(by_id(&window, "StarButton::filled-star").len(), filled, "{starred}");
        }
    }

    #[test]
    fn the_star_is_14_pixels_the_word_12_pixels_5_pixels_apart_with_8_and_10_pixel_padding() {
        for starred in [false, true] {
            let (window, _) = window_with_the_star_button(starred);
            let button = the_star_button(&window).star;
            let glyph = by_id(&window, if starred { "StarButton::filled-star" } else { "StarButton::outline-star" }).remove(0);
            let word = by_id(&window, "StarButton::label").remove(0);

            assert_eq!(size_of(&glyph), (14.0, 14.0));
            assert_eq!(property(&button, "word-size"), "12");
            assert_eq!(property(&button, "gap"), "5");
            assert_eq!(property(&button, "pad-left"), "8");
            assert_eq!(property(&button, "pad-right"), "10");
            assert_eq!(glyph.absolute_position().x - button.absolute_position().x, 8.0, "{starred}");
            assert_eq!(right_edge(&button) - right_edge(&word), 10.0, "{starred}");
            assert_eq!(word.absolute_position().x - right_edge(&glyph), 5.0, "{starred}");
        }
    }

    #[test]
    fn the_star_and_the_word_are_in_the_text_color_and_stay_so_on_hover() {
        let (window, _) = window_with_the_star_button(false);
        let button = the_star_button(&window);
        let text = rgb(secondary(&window));
        let colors = |window: &AppWindow| {
            let star = by_id(window, "StarButton::outline-star").remove(0);
            let word = by_id(window, "StarButton::label").remove(0);
            (color_of(&star, "tint"), color_of(&word, "shown-color"))
        };

        let first = colors(&window);
        for hovered in [false, true] {
            if hovered {
                hover(&window, &button.scope);
            }
            let (star, word) = colors(&window);
            assert_eq!((rgb(star), rgb(word)), (text, text), "hover {hovered}");
            assert_eq!((star, word), first, "hover {hovered}");
        }
    }

    #[test]
    fn the_button_is_28_high_radius_6_with_a_12_percent_fill_on_hover() {
        let (window, _) = window_with_the_star_button(false);
        let button = the_star_button(&window);
        assert_eq!(button.star.size().height, 28.0);
        assert_eq!(property(&button.star, "radius"), "6");
        assert_eq!(color_of(&button.star, "fill").alpha(), 0);

        hover(&window, &button.scope);

        let fill = color_of(&button.star, "fill");
        assert_eq!((percent(fill), rgb(fill)), (12, rgb(secondary(&window))));
        unhover(&window);
        assert_eq!(color_of(&the_star_button(&window).star, "fill").alpha(), 0);
    }

    #[test]
    fn the_pointer_over_the_button_is_the_arrow() {
        let (window, _) = window_with_the_star_button(false);
        let button = the_star_button(&window);

        move_pointer(&window, center(&button.scope));

        assert_eq!(pointer_shape(&window), "BuiltIn(Default)");
    }

    #[test]
    fn the_tooltip_is_star_or_unstar_as_the_menu_item() {
        for (starred, title) in [(false, "Star"), (true, "Unstar")] {
            let (window, _) = window_with_the_star_button(starred);
            window.set_star_action(crate::ActionState { enabled: true, reason: "".into() });
            let button = the_star_button(&window);

            hover(&window, &button.scope);

            assert_eq!(shown_tooltip(&window), Some(tip_of(title, None)), "{starred}");
            assert_eq!(property(&button.star, "tooltip-name"), title);
            let items: Vec<_> = menu_shortcuts(&window, "Article").into_iter().map(|(item, _)| item).collect();
            assert!(items.contains(&title.to_string()), "{items:?}");
        }
    }

    #[test]
    fn the_role_is_button_the_label_is_always_star_and_checked_follows_the_state() {
        use i_slint_backend_testing::AccessibleRole;
        for starred in [false, true] {
            let (window, _) = window_with_the_star_button(starred);
            let button = the_star_button(&window);

            assert_eq!(button.scope.accessible_role(), Some(AccessibleRole::Button));
            assert_eq!(button.scope.accessible_label().as_deref(), Some("Star"));
            assert_eq!(button.scope.accessible_checkable(), Some(true));
            assert_eq!(button.scope.accessible_checked(), Some(starred));
        }
    }

    #[test]
    fn a_click_on_the_button_runs_star_and_changes_no_pane_and_no_selection() {
        for pane in [0, 1, 2] {
            let (window, runs) = window_with_the_star_button(false);
            window.set_focused_panel(pane);

            click(&the_star_button(&window).scope);

            assert_eq!(runs.get(), 1, "pane {pane}");
            assert_eq!(window.get_focused_panel(), pane, "pane {pane}");
            assert_eq!(window.get_selected_article_id(), 5);
        }
    }

    #[test]
    fn the_default_accessible_action_runs_star() {
        let (window, runs) = window_with_the_star_button(false);

        the_star_button(&window).scope.invoke_accessible_default_action();

        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn enter_space_and_return_on_the_focused_button_run_star_once_and_return_does_not_run_open_in_browser() {
        use slint::platform::Key;
        for key in [slint::SharedString::from(" "), Key::Return.into()] {
            let (window, stars) = window_with_the_star_button(false);
            let runs = count_keys(&window);
            tab_to_the_star_button(&window);

            press_key(&window, key.clone());

            assert_eq!(stars.get(), 1, "{key:?}");
            assert_eq!(runs.open_in_browser.get(), 0, "{key:?}");
            assert_eq!(focus_holder(&window), "Star");
        }
    }

    #[test]
    fn n_l_o_s_u_j_k_and_the_arrows_work_while_the_star_button_has_focus() {
        use slint::platform::Key;
        let (window, stars) = window_with_the_star_button(false);
        let runs = count_keys(&window);
        window.set_mark_unread_action(crate::ActionState { enabled: true, reason: "".into() });
        tab_to_the_star_button(&window);
        window.set_focused_panel(1);

        press_key(&window, "n");
        press_key(&window, "l");
        press_key(&window, "o");
        press_key(&window, "s");
        press_key(&window, "u");
        press_key(&window, "j");
        press_key(&window, Key::DownArrow);
        press_key(&window, "k");
        press_key(&window, Key::UpArrow);

        assert_eq!(
            (runs.next_unread.get(), runs.mark_all_read.get(), runs.open_in_browser.get(), stars.get(), runs.toggle_read.get()),
            (1, 1, 1, 1, 1)
        );
        assert_eq!(runs.list_steps.get(), 0, "j and Down, then k and Up");
        press_key(&window, "j");
        assert_eq!(runs.list_steps.get(), 1);
        assert_eq!(focus_holder(&window), "Star");
    }

    #[test]
    fn left_and_right_arrow_with_the_button_focused_move_the_pane_focus_and_j_k_act_on_the_pane_that_last_had_focus() {
        use slint::platform::Key;
        let (window, _) = window_with_the_star_button(false);
        let runs = count_keys(&window);
        tab_to_the_star_button(&window);
        window.set_focused_panel(1);

        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 0);
        press_key(&window, "j");
        assert_eq!((runs.sidebar_steps.get(), runs.list_steps.get()), (1, 0));

        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 1);
        press_key(&window, "j");
        assert_eq!((runs.sidebar_steps.get(), runs.list_steps.get()), (1, 1));

        press_key(&window, Key::RightArrow);
        assert_eq!(window.get_focused_panel(), 2);
        press_key(&window, Key::LeftArrow);
        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!(focus_holder(&window), "Star");
    }

    #[test]
    fn the_star_button_ring_is_2_pixels_of_the_focus_color_inset_2_pixels_with_corners_of_radius_6() {
        let (window, _) = window_with_the_star_button(false);
        assert!(by_id(&window, "StarButton::ring").is_empty(), "no ring without focus");

        tab_to_the_star_button(&window);

        let ring = by_id(&window, "StarButton::ring").remove(0);
        let button = the_star_button(&window).star;
        assert_eq!(property(&ring, "line"), "2");
        assert_eq!(property(&ring, "inset"), "2");
        assert_eq!(property(&ring, "corner"), "4");
        assert_eq!(color_of(&ring, "line-color"), window.global::<crate::Sel>().get_focus());
        assert_eq!(size_of(&ring), (button.size().width - 4.0, button.size().height - 4.0));
        assert_eq!(ring.absolute_position().x - button.absolute_position().x, 2.0);
    }

    #[test]
    fn a_click_on_the_view_outside_the_body_text_and_the_button_still_makes_it_the_focused_pane() {
        let (window, _) = window_with_the_star_button(false);
        window.set_focused_panel(1);
        let date = by_id(&window, "ArticleView::date-text").remove(0);

        click(&date);

        assert_eq!(window.get_focused_panel(), 2);
    }

    #[test]
    fn a_title_of_three_lines_and_a_view_of_290_pixels_keep_the_button_inside_the_column() {
        let (window, _) = window_with_the_star_button(true);
        window.set_article_title(three_line_title().into());
        window.window().set_size(slint::PhysicalSize::new(660, 700));
        let view = find_by_type(&window, "ArticleView");
        assert_eq!(view.size().width, 290.0);

        let star = the_star_button(&window).star;
        let title = title_link(&window);
        let date = by_id(&window, "ArticleView::date-text").remove(0);

        assert_eq!(right_edge(&star), right_edge(&title));
        assert!(star.absolute_position().x >= title.absolute_position().x);
        assert!(right_edge(&date) <= star.absolute_position().x, "the date ends before the button");
        assert!(star.absolute_position().y >= bottom_edge(&title));
        assert!(right_edge(&star) <= right_edge(&view));
    }

    #[test]
    fn the_date_line_follows_the_title_link_look_of_milestone_4_with_no_overlap() {
        let (window, _) = window_with_the_star_button(false);
        let title = title_link(&window);
        let star = the_star_button(&window).star;
        let date = by_id(&window, "ArticleView::date-text").remove(0);

        assert_eq!(property(&title, "font-size"), "20");
        assert!(date.absolute_position().y >= bottom_edge(&title));
        assert_eq!(date.absolute_position().y, star.absolute_position().y);
        window.window().set_size(slint::PhysicalSize::new(660, 700));
        let (title, star) = (title_link(&window), the_star_button(&window).star);
        assert!(star.absolute_position().y >= bottom_edge(&title));
        assert!(right_edge(&by_id(&window, "ArticleView::date-text").remove(0)) <= star.absolute_position().x);
    }

    #[test]
    fn a_splitter_a_toolbar_button_and_a_header_button_that_have_the_focus_keep_it_when_the_article_closes() {
        for holder in ["panes", "sidebar splitter", "list splitter", "Refresh All", "Unread only"] {
            let (window, _) = window_with_the_star_button(false);
            for _ in 0..15 {
                if focus_holder(&window) != holder {
                    tab(&window, false);
                }
            }
            assert_eq!(focus_holder(&window), holder, "before the close");

            window.set_article_has_content(false);
            slint::platform::update_timers_and_animations();

            assert_eq!(focus_holder(&window), holder, "after the close");
        }
    }

    #[test]
    fn the_key_scope_takes_the_focus_when_the_star_button_has_it_as_the_article_closes() {
        let (window, _) = window_with_the_star_button(false);
        tab_to_the_star_button(&window);
        let steps = count_steps(&window);

        window.set_article_has_content(false);
        press_key(&window, "j");

        assert_eq!(steps.get(), 1);
    }

    #[test]
    fn no_tooltip_shows_while_a_drag_runs_and_it_shows_again_after_it() {
        let window = new_window();
        window.set_sidebar_width(180.0);
        let long = FeedListItem {
            title: "A feed title that is much too long for the sidebar".into(),
            url: "https://long.example/feed".into(),
            ..feed_row(3, 5, &[(5, "News"), (-1, "Unfiled")])
        };
        window.set_feed_items(ModelRc::new(VecModel::from(vec![long, row_of(SidebarKind::Folder, 5, "News", 0)])));
        show(&window);
        let row = by_id(&window, "FeedList::main-area").remove(0);
        let at = center(&row);
        hover(&window, &row);
        assert!(tooltip_texts(&window).is_some(), "the cut title has a tooltip");
        unhover(&window);

        crate::ui_test::start_drag(&window, at.x, at.y);
        window.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position: at,
            delta_x: 0.0,
            delta_y: 0.0,
        });
        i_slint_backend_testing::mock_elapsed_time(3_000);
        assert!(tooltip_texts(&window).is_none(), "no tooltip during the drag");

        crate::ui_test::pointer_release(&window, 700.0, 400.0);
        hover(&window, &row);
        assert!(tooltip_texts(&window).is_some(), "the tooltip is back after the drag");
    }

    // ── The drop mark ──

    /// A sidebar of two folders with two feeds each, News (feeds 6 and 7) and Tech (feeds 9 and 10).
    /// The drag of feed 6 is over the Tech folder row, and its mark is up.
    fn marked_window(scheme: slint::language::ColorScheme) -> AppWindow {
        let window = new_window();
        window.global::<crate::Palette>().set_color_scheme(scheme);
        let feed = |id: i32, folder: i32, block_start: i32| FeedListItem {
            url: format!("https://f{id}.example/feed").into(),
            unread_count: 3,
            block_start,
            block_len: 3,
            ..feed_row(id, folder, &[(5, "News"), (8, "Tech")])
        };
        let folder = |id: i32, title: &str, block_start: i32| FeedListItem {
            block_start,
            block_len: 3,
            unread_count: 3,
            ..row_of(SidebarKind::Folder, id, title, 3)
        };
        window.set_feed_items(ModelRc::new(VecModel::from(vec![
            folder(5, "News", 0),
            feed(6, 5, 0),
            feed(7, 5, 0),
            folder(8, "Tech", 3),
            feed(9, 8, 3),
            feed(10, 8, 3),
        ])));
        window.set_selected_feed_id(9);
        window.set_focused_panel(0);
        show(&window);
        let rows = list_items(&window);
        let at = |row: usize| (rows[row].absolute_position().x + 100.0, rows[row].absolute_position().y + 16.0);
        let (x, y) = at(1);
        start_drag(&window, x, y);
        let (x, y) = at(3);
        pointer_move(&window, x, y);
        window
    }

    /// The color of an element over a backdrop, as one opaque color.
    fn flatten(top: slint::Color, under: slint::Color) -> slint::Color {
        let a = f32::from(top.alpha()) / 255.0;
        let mix = |t: u8, u: u8| (f32::from(t) * a + f32::from(u) * (1.0 - a)).round() as u8;
        slint::Color::from_rgb_u8(
            mix(top.red(), under.red()),
            mix(top.green(), under.green()),
            mix(top.blue(), under.blue()),
        )
    }

    const SCHEMES: [(&str, slint::language::ColorScheme); 2] =
        [("light", slint::language::ColorScheme::Light), ("dark", slint::language::ColorScheme::Dark)];

    #[test]
    fn the_ring_is_the_accent_and_the_tint_is_10_percent_accent_in_light_and_in_dark() {
        let mut accents = Vec::new();
        for (name, scheme) in SCHEMES {
            let window = marked_window(scheme);
            let accent = color_of(&by_id(&window, "FeedList::row")[4], "fill-color");
            assert_eq!(accent.alpha(), 255, "{name}: the selected row has the accent");
            let ring = color_of(&find_by_id(&window, "FeedList::drop-ring"), "ring-color");
            let tint = color_of(&find_by_id(&window, "FeedList::drop-tint"), "fill");

            assert_eq!(hex(ring), hex(accent), "{name}");
            assert_eq!(hex(tint), hex(accent.with_alpha(0.1)), "{name}");
            assert_eq!(tint.alpha(), 25, "{name}: 10% of 255, cut");
            accents.push(hex(accent));
        }
        assert_ne!(accents[0], accents[1], "the dark scheme took effect");
    }

    #[test]
    fn the_text_of_a_row_on_the_tint_is_4_5_to_1_in_light_and_in_dark() {
        for (name, scheme) in SCHEMES {
            let window = marked_window(scheme);
            let pane = window.global::<crate::Sel>().get_pane();
            let tint = flatten(color_of(&find_by_id(&window, "FeedList::drop-tint"), "fill"), pane);
            let rows = by_id(&window, "FeedList::row");
            // The unselected rows of the block: the folder row and the feed row 10.
            for index in [3, 5] {
                for property in ["title-color", "count-color", "chevron-color", "folder-icon-color"] {
                    let text = flatten(color_of(&rows[index], property), tint);
                    let ratio = contrast(text, tint);
                    assert!(ratio >= 4.5, "{name}: row {index} {property} is {ratio}:1");
                }
            }
        }
    }

    // ── Article context menu ──

    fn right_click(element: &ElementHandle) {
        element.mock_single_click(PointerEventButton::Right);
    }

    /// The open menu: each title with its enabled state and its shortcut text.
    /// The search finds each item more than once, so a repeat is dropped.
    fn open_entries(window: &AppWindow) -> Vec<(String, bool, String)> {
        let find = |id: &str| {
            i_slint_backend_testing::ElementQuery::from_root(window).match_descendants().match_id(id).find_all()
        };
        let shortcuts = find("MenuItemBase::shortcut");
        find("MenuItemBase::label")
            .into_iter()
            .map(|label| {
                let shortcut = shortcuts
                    .iter()
                    .find(|s| s.absolute_position().y == label.absolute_position().y)
                    .and_then(|s| s.accessible_label())
                    .unwrap_or_default();
                let title = label.accessible_label().unwrap_or_default();
                (title.to_string(), label.computed_opacity() > 0.9, shortcut.to_string())
            })
            .fold(Vec::new(), |mut unique, entry| {
                if !unique.contains(&entry) {
                    unique.push(entry);
                }
                unique
            })
    }

    /// Moves the pointer onto the row, as a user does before a right click.
    fn point_at(window: &AppWindow, row: &ElementHandle) {
        window.window().dispatch_event(slint::platform::WindowEvent::PointerMoved { position: center(row) });
    }

    fn open_titles(window: &AppWindow) -> Vec<String> {
        open_entries(window).into_iter().map(|(title, ..)| title).collect()
    }

    fn starred_article(id: i32, title: &str, read: bool) -> crate::ArticleItem {
        crate::ArticleItem { is_starred: true, ..article_row(id, title, read) }
    }

    /// Opens the context menu of the first row with a right click at a point of the row.
    fn right_click_at(window: &AppWindow, row: &ElementHandle, dx: f32, dy: f32) -> slint::LogicalPosition {
        let at = row.absolute_position();
        let position = slint::LogicalPosition::new(at.x + dx, at.y + dy);
        let button = PointerEventButton::Right;
        for event in [
            slint::platform::WindowEvent::PointerMoved { position },
            slint::platform::WindowEvent::PointerPressed { position, button },
            slint::platform::WindowEvent::PointerReleased { position, button },
        ] {
            window.window().dispatch_event(event);
        }
        position
    }

    #[test]
    fn a_right_click_on_an_article_row_opens_a_menu_and_the_tooltip_of_a_cut_title_or_name_does_not_take_it() {
        let long = "A title that is much too long for the three lines of a row ".repeat(30);
        let window = window_with_row(article_row(1, &long, false));
        let picked = Rc::new(RefCell::new(Vec::new()));
        window.on_article_selected({
            let picked = picked.clone();
            move |id| picked.borrow_mut().push(id)
        });
        let row = row_at(&window, 0);
        assert!(flag(&row, "title-cut"), "the row has a tooltip");

        right_click(&row);
        assert_eq!(open_titles(&window), ["Mark as Read", "Star", "Mark Below as Read", "Select “Alpha” in Sidebar", "Mark All Read in “Alpha”", "Open in Browser", "Copy Article URL"], "with no tooltip showing");
        close_menu(&window);

        hover(&window, &row);
        assert!(shown_tooltip(&window).is_some(), "the tooltip shows");
        right_click(&row);
        assert_eq!(open_titles(&window), ["Mark as Read", "Star", "Mark Below as Read", "Select “Alpha” in Sidebar", "Mark All Read in “Alpha”", "Open in Browser", "Copy Article URL"], "with the tooltip showing");
        assert!(picked.borrow().is_empty(), "no press reached the row");
    }

    #[test]
    fn the_menu_of_an_unread_row_that_is_not_starred_holds_mark_as_read_then_star() {
        let window = window_with_row(article_row(1, "One", false));
        right_click(&row_at(&window, 0));
        assert_eq!(open_titles(&window), ["Mark as Read", "Star", "Mark Below as Read", "Select “Alpha” in Sidebar", "Mark All Read in “Alpha”", "Open in Browser", "Copy Article URL"]);
    }

    #[test]
    fn the_menu_of_a_read_starred_row_holds_mark_as_unread_then_unstar() {
        let window = window_with_row(starred_article(1, "One", true));
        right_click(&row_at(&window, 0));
        assert_eq!(open_titles(&window), ["Mark as Unread", "Unstar", "Mark Below as Read", "Select “Alpha” in Sidebar", "Mark All Read in “Alpha”", "Open in Browser", "Copy Article URL"]);
    }

    #[test]
    fn the_items_are_enabled_for_every_row_and_have_no_shortcut() {
        let window = new_window();
        set_articles(
            &window,
            vec![
                article_row(1, "Unread", false),
                article_row(2, "Read", true),
                starred_article(3, "Starred", false),
                starred_article(4, "Both", true),
            ]
            .into_iter()
            .map(|row| crate::ArticleItem { feed_has_unread: true, has_link: true, link_ok: true, ..row })
            .collect(),
        );
        window.set_last_unread_row(3);
        show(&window);
        for index in 0..4 {
            close_menu(&window);
            right_click(&row_at(&window, index));
            let entries = open_entries(&window);
            assert_eq!(entries.len(), 7, "row {index}");
            for (title, enabled, shortcut) in entries {
                assert!(enabled || (index == 3 && title == "Mark Below as Read"), "row {index}: {title} is enabled");
                assert_eq!(shortcut, "", "row {index}: {title} has no key");
            }
        }
    }

    #[test]
    fn the_select_item_names_the_feed_of_its_row_is_enabled_for_every_row_and_runs_with_the_article_id() {
        let window = new_window();
        let mut other = article_row(2, "Other", true);
        other.feed_name = "Beta".into();
        set_articles(&window, vec![article_row(1, "One", false), other]);
        let picked = Rc::new(RefCell::new(Vec::new()));
        window.on_select_feed_in_sidebar({
            let picked = picked.clone();
            move |id| picked.borrow_mut().push(id)
        });
        show(&window);

        for (index, name, id) in [(0, "Alpha", 1), (1, "Beta", 2)] {
            close_menu(&window);
            right_click(&row_at(&window, index));
            let entry = open_entries(&window).into_iter().find(|(title, ..)| title.starts_with("Select")).unwrap();
            assert_eq!(entry, (format!("Select “{name}” in Sidebar"), true, String::new()), "row {index}");
            click(&menu_entry(&window, &entry.0));
            assert_eq!(picked.borrow().last(), Some(&id), "row {index}");
        }
        assert_eq!(picked.borrow().len(), 2);
    }

    #[test]
    fn the_mark_all_read_in_item_names_the_feed_of_its_row_follows_its_flag_and_runs_with_the_article_id() {
        let window = new_window();
        let mut other = article_row(2, "Other", true);
        other.feed_name = "Beta".into();
        let rows = vec![crate::ArticleItem { feed_has_unread: true, ..article_row(1, "One", false) }, other];
        set_articles(&window, rows);
        let picked = Rc::new(RefCell::new(Vec::new()));
        window.on_mark_feed_read({
            let picked = picked.clone();
            move |id| picked.borrow_mut().push(id)
        });
        show(&window);

        for (index, name, enabled, id) in [(0, "Alpha", true, 1), (1, "Beta", false, 2)] {
            close_menu(&window);
            right_click(&row_at(&window, index));
            let entry = open_entries(&window).into_iter().find(|(title, ..)| title.starts_with("Mark All Read in")).unwrap();
            assert_eq!(entry, (format!("Mark All Read in “{name}”"), enabled, String::new()), "row {index}");
            click(&menu_entry(&window, &entry.0));
            let expected: Vec<i32> = if enabled { vec![id] } else { Vec::new() };
            assert_eq!(*picked.borrow(), expected, "row {index}: an enabled item runs, a disabled one does not");
            picked.borrow_mut().clear();
        }
    }

    #[test]
    fn the_open_and_copy_items_follow_the_row_flags_run_with_the_article_id_and_change_no_pane() {
        let window = new_window();
        let flags = |id, title: &str, has_link, link_ok| crate::ArticleItem { has_link, link_ok, ..article_row(id, title, false) };
        set_articles(&window, vec![flags(1, "Good", true, true), flags(2, "Refused", true, false), flags(3, "None", false, false)]);
        let opened = Rc::new(RefCell::new(Vec::new()));
        let copied = Rc::new(RefCell::new(Vec::new()));
        window.on_open_article_in_browser({
            let opened = opened.clone();
            move |id| opened.borrow_mut().push(id)
        });
        window.on_copy_article_url({
            let copied = copied.clone();
            move |id| copied.borrow_mut().push(id)
        });
        show(&window);
        window.set_focused_panel(0);

        for (index, id, open_on, copy_on) in [(0, 1, true, true), (1, 2, true, false), (2, 3, false, false)] {
            for (item, enabled, record) in [("Open in Browser", open_on, &opened), ("Copy Article URL", copy_on, &copied)] {
                close_menu(&window);
                right_click(&row_at(&window, index));
                let entry = open_entries(&window).into_iter().find(|(title, ..)| title == item).unwrap();
                assert_eq!(entry, (item.to_string(), enabled, String::new()), "row {index}");
                let label = i_slint_backend_testing::ElementQuery::from_root(&window)
                    .match_id("MenuItemBase::label")
                    .match_accessible_label(item)
                    .find_first()
                    .unwrap();
                click(&label);
                let expected: Vec<i32> = if enabled { vec![id] } else { Vec::new() };
                assert_eq!(*record.borrow(), expected, "row {index}, {item}: an enabled item runs, a disabled one does not");
                record.borrow_mut().clear();
            }
        }
        assert_eq!(window.get_focused_panel(), 0, "no item moved the pane");
    }

    #[test]
    fn the_new_item_has_no_shortcut_key() {
        let window = window_with_row(article_row(1, "One", false));
        window.set_last_unread_row(5);
        right_click(&row_at(&window, 0));
        let entry = open_entries(&window).into_iter().find(|(title, ..)| title == "Mark Below as Read").unwrap();
        assert_eq!((entry.1, entry.2.as_str()), (true, ""));
    }

    #[test]
    fn the_item_is_enabled_for_a_row_before_the_last_unread_row_only() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "A", false), article_row(2, "B", false), article_row(3, "C", false)]);
        window.set_last_unread_row(1);
        show(&window);
        let enabled = |index: usize| {
            close_menu(&window);
            right_click(&row_at(&window, index));
            open_entries(&window).into_iter().find(|(title, ..)| title == "Mark Below as Read").unwrap().1
        };

        assert_eq!([enabled(0), enabled(1), enabled(2)], [true, false, false]);
    }

    #[test]
    fn the_menu_opens_at_the_pointer() {
        let window = window_with_row(article_row(1, "One", false));
        let calls = Rc::new(RefCell::new(Vec::new()));
        window.on_toggle_read_of({
            let calls = calls.clone();
            move |id| calls.borrow_mut().push(("read", id))
        });
        window.on_toggle_star_of({
            let calls = calls.clone();
            move |id| calls.borrow_mut().push(("star", id))
        });
        let row = row_at(&window, 0);
        let items = |window: &AppWindow| {
            by_id(window, "MenuItemBase::label")
                .into_iter()
                .map(|label| (label.accessible_label().unwrap().to_string(), label.absolute_position(), label.size()))
                .collect::<Vec<_>>()
        };

        for wanted in ["Mark as Read", "Star"] {
            close_menu(&window);
            let pointer = right_click_at(&window, &row, 12.0, 12.0);
            let (_, offset, size) = items(&window).into_iter().find(|(title, ..)| title == wanted).unwrap();
            // The items sit in the menu, which starts at the pointer.
            let position = slint::LogicalPosition::new(
                pointer.x + offset.x + size.width / 2.0,
                pointer.y + offset.y + size.height / 2.0,
            );
            let button = PointerEventButton::Left;
            for event in [
                slint::platform::WindowEvent::PointerMoved { position },
                slint::platform::WindowEvent::PointerPressed { position, button },
                slint::platform::WindowEvent::PointerReleased { position, button },
            ] {
                window.window().dispatch_event(event);
            }
        }

        assert_eq!(*calls.borrow(), [("read", 1), ("star", 1)]);
    }

    /// What decides the look of the shown rows: fills, colors, weights, dots and star slots.
    fn row_looks(window: &AppWindow) -> Vec<String> {
        let names = ["background-fill", "fill-color", "title-color", "meta-color", "summary-color", "dot-color", "title-weight"];
        let mut looks: Vec<String> = by_id(window, "ArticleList::row")
            .iter()
            .map(|row| names.iter().map(|name| property(row, name)).collect::<Vec<_>>().join(" "))
            .collect();
        looks.extend(by_id(window, "ArticleList::selection").iter().map(|s| property(s, "fill")));
        looks.extend(by_id(window, "ArticleList::star-slot").iter().map(|s| property(s, "glyph-color")));
        looks.push(format!("dots {}", by_id(window, "ArticleList::dot").len()));
        looks.push(format!("stars {}", by_id(window, "ArticleList::star-slot").len()));
        looks
    }

    #[test]
    fn the_row_looks_the_same_while_its_menu_is_open() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "One", false), starred_article(2, "Two", true)]);
        window.set_selected_article_id(2);
        show(&window);
        let before = row_looks(&window);

        point_at(&window, &row_at(&window, 0));
        assert_eq!(row_looks(&window), before, "the pointer on an unselected row");
        right_click(&row_at(&window, 0));
        assert!(!open_titles(&window).is_empty(), "the menu is open");
        assert_eq!(row_looks(&window), before, "on an unselected row");
        close_menu(&window);

        point_at(&window, &row_at(&window, 1));
        assert_eq!(row_looks(&window), before, "the pointer on the selected row");
        right_click(&row_at(&window, 1));
        assert!(!open_titles(&window).is_empty(), "the menu is open");
        assert_eq!(row_looks(&window), before, "on the selected row");
    }

    #[test]
    fn a_selected_row_keeps_its_fill_while_its_menu_is_open() {
        let window = new_window();
        set_articles(&window, vec![article_row(5, "Chosen", false), article_row(6, "Other", false)]);
        window.set_selected_article_id(5);
        show(&window);
        let fill = |window: &AppWindow| {
            let selection = &by_id(window, "ArticleList::selection")[0];
            (hex(color_of(selection, "fill")), hex(color_of(&row_at(window, 0), "fill-color")))
        };
        for (pane, expected) in [(1, hex(find_accent(&window))), (0, hex(unfocused(&window)))] {
            window.set_focused_panel(pane);
            assert_eq!(fill(&window).0, expected, "pane {pane} before");

            point_at(&window, &row_at(&window, 0));
            assert_eq!(fill(&window), (expected.clone(), expected.clone()), "pane {pane} with the pointer on it");
            right_click(&row_at(&window, 0));

            assert!(!open_titles(&window).is_empty(), "the menu is open");
            assert_eq!(fill(&window), (expected.clone(), expected), "pane {pane} while the menu is open");
            close_menu(&window);
        }
    }

    fn find_accent(window: &AppWindow) -> slint::Color {
        window.set_focused_panel(1);
        color_of(&by_id(window, "ArticleList::selection")[0], "fill")
    }

    #[test]
    fn a_left_click_on_a_row_still_selects_and_opens_it() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "One", false), article_row(2, "Two", false)]);
        show(&window);
        let picked = Rc::new(RefCell::new(Vec::new()));
        window.on_article_selected({
            let picked = picked.clone();
            move |id| picked.borrow_mut().push(id)
        });
        window.set_focused_panel(0);

        click(&row_at(&window, 1));

        assert_eq!(*picked.borrow(), [2]);
        assert_eq!(window.get_focused_panel(), 1, "a left click makes the list the focused pane");

        right_click(&row_at(&window, 0));
        assert_eq!(*picked.borrow(), [2], "a right click selects nothing");
    }

    #[test]
    fn a_right_click_keeps_the_focused_pane_for_each_of_the_three_panes_and_the_keyboard_focus() {
        let window = new_window();
        set_articles(&window, vec![article_row(1, "One", false)]);
        show(&window);
        for pane in 0..3 {
            window.set_focused_panel(pane);
            right_click(&row_at(&window, 0));
            assert_eq!(window.get_focused_panel(), pane, "pane {pane}: right after the click");
            assert!(!open_titles(&window).is_empty(), "the menu is open");
            close_menu(&window);
            assert_eq!(window.get_focused_panel(), pane, "pane {pane}");
        }

        for holder in ["panes", "Sidebar", "Mark All Read"] {
            let window = new_window();
            set_articles(&window, vec![article_row(1, "One", false)]);
            enable_every_action(&window);
            show(&window);
            if holder == "panes" {
                click(&find_by_type(&window, "ArticleList"));
            }
            for _ in 0..12 {
                if focus_holder(&window) != holder {
                    tab(&window, false);
                }
            }
            assert_eq!(focus_holder(&window), holder);
            window.set_focused_panel(2);

            right_click(&row_at(&window, 0));
            assert!(!open_titles(&window).is_empty(), "the menu is open");
            close_menu(&window);

            assert_eq!(focus_holder(&window), holder, "{holder}: after the menu closes");
            assert_eq!(window.get_focused_panel(), 2);
        }
    }

    /// The pane, its thumb and its first selection fill.
    fn pane_bar(window: &AppWindow, pane: &str) -> (ElementHandle, ElementHandle, ElementHandle) {
        let element = find_by_type(window, pane);
        let thumb = element.query_descendants().match_id("ScrollBar::thumb").find_first().expect("a thumb");
        let selection = element.query_descendants().match_id(format!("{pane}::selection")).find_first().expect("a selection");
        (element, thumb, selection)
    }

    /// The gaps from the selection to the thumb, and from the thumb to the line of the splitter.
    fn bar_gaps(window: &AppWindow, pane: &str) -> (f32, f32) {
        let (pane, thumb, selection) = pane_bar(window, pane);
        let thumb_left = thumb.absolute_position().x;
        let thumb_right = thumb_left + thumb.size().width;
        let selection_right = selection.absolute_position().x + selection.size().width;
        let line = pane.absolute_position().x + pane.size().width + 2.0;
        (thumb_left - selection_right, line - thumb_right)
    }

    #[test]
    fn the_sidebar_scrollbar_is_centered_between_the_selection_and_the_pane_line() {
        let window = new_window();
        let rows: Vec<_> = (0..40).map(|id| row_of(SidebarKind::Feed, id, "Feed", 0)).collect();
        window.set_feed_items(ModelRc::new(VecModel::from(rows)));
        window.set_selected_feed_id(1);
        show(&window);
        assert_eq!(bar_gaps(&window, "FeedList"), (3.0, 3.0));

        window.set_sidebar_width(400.0);
        assert_eq!(bar_gaps(&window, "FeedList"), (3.0, 3.0), "at another width");
    }

    #[test]
    fn the_article_scrollbar_is_centered_between_the_selection_and_the_pane_line() {
        let window = new_window();
        set_articles(&window, (0..40).map(|id| article_row(id, "One", false)).collect());
        window.set_selected_article_id(1);
        show(&window);
        assert_eq!(bar_gaps(&window, "ArticleList"), (3.0, 3.0));

        window.set_article_list_width(400.0);
        assert_eq!(bar_gaps(&window, "ArticleList"), (3.0, 3.0), "at another width");
    }

    #[test]
    fn the_rows_and_selections_keep_the_pane_width_with_a_scrollbar() {
        let window = new_window();
        let rows: Vec<_> = (0..40).map(|id| row_of(SidebarKind::Feed, id, "Feed", 0)).collect();
        window.set_feed_items(ModelRc::new(VecModel::from(rows)));
        set_articles(&window, (0..40).map(|id| article_row(id, "One", false)).collect());
        show(&window);
        for (pane, row_id) in [("FeedList", "FeedList::row"), ("ArticleList", "ArticleList::row")] {
            let width = find_by_type(&window, pane).size().width;
            let rows = by_id(&window, row_id);
            assert!(!rows.is_empty());
            for row in rows {
                assert_eq!(row.size().width, width, "{pane} row");
            }
            for selection in by_id(&window, &format!("{pane}::selection")) {
                assert_eq!(selection.size().width, width - 12.0, "{pane} selection");
            }
        }
    }

    #[test]
    fn each_list_is_3_pixels_wider_than_its_pane_and_is_cut_at_the_pane_edge() {
        let window = new_window();
        show(&window);
        for pane in ["FeedList", "ArticleList"] {
            let width = find_by_type(&window, pane).size().width;
            let area = by_id(&window, &format!("{pane}::list-area")).remove(0);
            assert!(flag(&area, "clips"), "{pane} clips at the pane edge");
            assert_eq!(area.size().width, width, "{pane} clip");
        }
        let lists = by_type(&window, "ListView");
        let widths: Vec<f32> = lists.iter().map(|list| list.size().width).collect();
        let panes: Vec<f32> = ["FeedList", "ArticleList"].iter().map(|pane| find_by_type(&window, pane).size().width + 3.0).collect();
        assert_eq!(widths, panes);
    }

    #[test]
    fn dragging_the_thumb_scrolls_each_list() {
        use slint::platform::{PointerEventButton::Left, WindowEvent};
        let window = new_window();
        let rows: Vec<_> = (0..40).map(|id| row_of(SidebarKind::Feed, id, "Feed", 0)).collect();
        window.set_feed_items(ModelRc::new(VecModel::from(rows)));
        set_articles(&window, (0..40).map(|id| article_row(id, "One", false)).collect());
        show(&window);
        for (pane, row_id) in [("FeedList", "FeedList::row"), ("ArticleList", "ArticleList::row")] {
            let (_, thumb, _) = pane_bar(&window, pane);
            let first = || by_id(&window, row_id).remove(0).absolute_position().y;
            let before = first();
            let at = slint::LogicalPosition::new(thumb.absolute_position().x + 1.0, thumb.absolute_position().y + 10.0);
            let w = window.window();
            w.dispatch_event(WindowEvent::PointerMoved { position: at });
            w.dispatch_event(WindowEvent::PointerPressed { position: at, button: Left });
            let to = slint::LogicalPosition::new(at.x, at.y + 60.0);
            w.dispatch_event(WindowEvent::PointerMoved { position: to });
            w.dispatch_event(WindowEvent::PointerReleased { position: to, button: Left });
            assert!(first() < before, "{pane} scrolled");
        }
    }

    #[test]
    fn the_wheel_scrolls_each_list_over_the_thumb() {
        use slint::platform::WindowEvent;
        let window = new_window();
        let rows: Vec<_> = (0..40).map(|id| row_of(SidebarKind::Feed, id, "Feed", 0)).collect();
        window.set_feed_items(ModelRc::new(VecModel::from(rows)));
        set_articles(&window, (0..40).map(|id| article_row(id, "One", false)).collect());
        show(&window);
        for (pane, row_id) in [("FeedList", "FeedList::row"), ("ArticleList", "ArticleList::row")] {
            let (_, thumb, _) = pane_bar(&window, pane);
            let first = || by_id(&window, row_id).remove(0).absolute_position().y;
            let before = first();
            let position = slint::LogicalPosition::new(thumb.absolute_position().x + 1.0, thumb.absolute_position().y + 10.0);
            let w = window.window();
            w.dispatch_event(WindowEvent::PointerMoved { position });
            w.dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: -40.0 });
            assert!(first() < before, "{pane} scrolled");
        }
    }
}
