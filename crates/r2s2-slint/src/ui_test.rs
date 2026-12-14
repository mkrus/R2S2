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
}
