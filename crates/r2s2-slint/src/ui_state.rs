use crate::AppWindow;
use crate::app::AppState;

/// What the window shows of the app state, apart from the models.
#[derive(Debug, PartialEq)]
pub struct UiState {
    pub sync_running: bool,
}

pub fn ui_state(state: &AppState) -> UiState {
    UiState { sync_running: state.sync_running }
}

/// Copy a `UiState` to the window properties.
pub fn apply(window: &AppWindow, ui: &UiState) {
    window.set_sync_running(ui.sync_running);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test;

    #[test]
    fn apply_sets_the_window_properties() {
        let window = ui_test::new_window();
        assert!(!window.get_sync_running());

        apply(&window, &UiState { sync_running: true });
        assert!(window.get_sync_running());

        apply(&window, &UiState { sync_running: false });
        assert!(!window.get_sync_running());
    }
}
