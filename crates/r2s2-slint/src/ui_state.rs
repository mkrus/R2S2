use crate::actions::{self, Actions};
use crate::app::AppState;
use crate::{ActionState as WindowActionState, AppWindow};

/// What the window shows of the app state, apart from the models.
#[derive(Debug, PartialEq)]
pub struct UiState {
    pub sync_running: bool,
    pub actions: Actions,
}

pub fn ui_state(state: &AppState) -> UiState {
    UiState { sync_running: state.sync_running, actions: actions::actions(&state.action_inputs()) }
}

fn window_action(state: actions::ActionState) -> WindowActionState {
    WindowActionState { enabled: state.enabled, reason: state.reason.into() }
}

/// Copy a `UiState` to the window properties.
pub fn apply(window: &AppWindow, ui: &UiState) {
    window.set_sync_running(ui.sync_running);
    let a = &ui.actions;
    window.set_mark_all_read_action(window_action(a.mark_all_read));
    window.set_next_unread_action(window_action(a.next_unread));
    window.set_open_in_browser_action(window_action(a.open_in_browser));
    window.set_remove_feed_action(window_action(a.remove_feed));
    window.set_rename_folder_action(window_action(a.rename_folder));
    window.set_remove_source_action(window_action(a.remove_source));
    window.set_refresh_all_action(window_action(a.refresh_all));
    window.set_refresh_feed_action(window_action(a.refresh_feed));
}

/// Copy the app state to the window.
/// Call it after every change that can alter what an action depends on.
pub fn refresh(window: &AppWindow, state: &AppState) {
    apply(window, &ui_state(state));
}

#[cfg(test)]
mod tests {
    use r2s2_core::model::Selection;

    use super::*;
    use crate::actions::ActionInputs;
    use crate::ui_test;

    fn ui(inputs: ActionInputs) -> UiState {
        UiState { sync_running: inputs.sync_running, actions: actions::actions(&inputs) }
    }

    #[test]
    fn apply_sets_the_window_properties() {
        let window = ui_test::new_window();
        assert!(!window.get_sync_running());

        let mut inputs = ActionInputs {
            selection: Selection::None,
            sync_running: true,
            any_unread: false,
            selected_article: None,
            article_has_link: false,
        };
        apply(&window, &ui(inputs.clone()));
        assert!(window.get_sync_running());

        inputs.sync_running = false;
        apply(&window, &ui(inputs));
        assert!(!window.get_sync_running());
    }

    #[test]
    fn apply_copies_each_action_state_to_its_property() {
        let window = ui_test::new_window();
        let shown = |a: WindowActionState| (a.enabled, a.reason.to_string());

        apply(
            &window,
            &ui(ActionInputs {
                selection: Selection::Feed(1),
                sync_running: true,
                any_unread: false,
                selected_article: Some(3),
                article_has_link: false,
            }),
        );

        assert_eq!(shown(window.get_mark_all_read_action()), (true, String::new()));
        assert_eq!(shown(window.get_next_unread_action()), (false, "No unread articles.".into()));
        assert_eq!(
            shown(window.get_open_in_browser_action()),
            (false, "This article has no link.".into())
        );
        assert_eq!(shown(window.get_remove_feed_action()), (true, String::new()));
        assert_eq!(shown(window.get_rename_folder_action()), (false, String::new()));
        assert_eq!(shown(window.get_remove_source_action()), (false, String::new()));
        assert_eq!(shown(window.get_refresh_all_action()), (false, "A sync is running.".into()));
        assert_eq!(shown(window.get_refresh_feed_action()), (false, "A sync is running.".into()));
    }
}
