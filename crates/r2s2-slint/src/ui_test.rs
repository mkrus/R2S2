//! Helpers for tests that drive the real `AppWindow`.

use i_slint_backend_testing::ElementHandle;
use slint::ComponentHandle;
use slint::platform::PointerEventButton;

use crate::AppWindow;

/// Builds the real window under the testing backend, with no event loop.
pub fn new_window() -> AppWindow {
    i_slint_backend_testing::init_no_event_loop();
    AppWindow::new().expect("the window builds")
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FeedListItem, SidebarKind};
    use slint::{ModelRc, VecModel};
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn click_on_a_sidebar_feed_row_selects_the_feed() {
        let window = new_window();
        window.set_feed_items(ModelRc::new(VecModel::from(vec![FeedListItem {
            kind: SidebarKind::Feed,
            id: 7,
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
}
