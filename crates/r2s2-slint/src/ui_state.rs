use r2s2_core::model::Selection;
use slint::{Model, ModelRc, VecModel};

use crate::actions::{self, ActionState, Actions};
use crate::app::AppState;
use crate::{ActionState as WindowActionState, AppWindow, MoveTarget, TipText, ToolbarTips};

/// The text of a toolbar tooltip.
/// The reason is empty while the action can run.
#[derive(Debug, PartialEq)]
pub struct Tip {
    pub name: String,
    pub reason: String,
}

pub fn tooltip(name: &str, state: &ActionState) -> Tip {
    let reason = if state.enabled { "" } else { state.reason };
    Tip { name: name.to_string(), reason: reason.to_string() }
}

/// The tooltips of the toolbar buttons whose action can be disabled.
#[derive(Debug, PartialEq)]
pub struct Tooltips {
    pub refresh_all: Tip,
    pub refresh_feed: Tip,
    pub next_unread: Tip,
    pub mark_all_read: Tip,
    pub open_in_browser: Tip,
}

fn tooltips(a: &Actions) -> Tooltips {
    Tooltips {
        refresh_all: tooltip("Refresh All", &a.refresh_all),
        refresh_feed: tooltip("Refresh Feed", &a.refresh_feed),
        next_unread: tooltip("Next Unread", &a.next_unread),
        mark_all_read: tooltip("Mark All Read", &a.mark_all_read),
        open_in_browser: tooltip("Open in Browser", &a.open_in_browser),
    }
}

/// What the window shows of the app state, apart from the models.
#[derive(Debug, PartialEq)]
pub struct UiState {
    pub sync_running: bool,
    /// True while the article list shows unread articles only.
    pub unread_only: bool,
    pub actions: Actions,
    pub tooltips: Tooltips,
}

impl UiState {
    pub fn new(sync_running: bool, unread_only: bool, actions: Actions) -> Self {
        let tooltips = tooltips(&actions);
        Self { sync_running, unread_only, actions, tooltips }
    }
}

/// The texts of the pane headers and of the placeholders.
/// A placeholder is empty while its pane has rows.
#[derive(Debug, Default, PartialEq)]
pub struct PaneTexts {
    pub sidebar_detail: String,
    pub list_title: String,
    pub list_detail: String,
    pub sidebar_placeholder: String,
    pub list_placeholder: String,
}

/// Whether the article rows show the icon of their feed.
/// A feed shows none, since all rows would show the same icon.
/// A folder, even with one feed, "Unfiled", a source and the Starred row show them.
pub fn shows_feed_icons(selection: &Selection) -> bool {
    matches!(selection, Selection::Folder { .. } | Selection::Source(_) | Selection::Starred)
}

/// Whether a selection starts with the read articles hidden.
/// A folder, "Unfiled" and a source hide them, and a feed shows all its articles.
pub fn hides_read_by_default(selection: &Selection) -> bool {
    matches!(selection, Selection::Folder { .. } | Selection::Source(_))
}

pub fn ui_state(state: &AppState) -> UiState {
    UiState::new(state.sync_running, state.unread_only, actions::actions(&state.action_inputs()))
}

fn window_action(state: actions::ActionState) -> WindowActionState {
    WindowActionState { enabled: state.enabled, reason: state.reason.into() }
}

fn tip_text(tip: &Tip) -> TipText {
    TipText { name: tip.name.as_str().into(), reason: tip.reason.as_str().into() }
}

/// Copy a `UiState` to the window properties.
pub fn apply(window: &AppWindow, ui: &UiState) {
    window.set_sync_running(ui.sync_running);
    window.set_unread_only(ui.unread_only);
    let a = &ui.actions;
    window.set_mark_all_read_action(window_action(a.mark_all_read));
    window.set_next_unread_action(window_action(a.next_unread));
    window.set_open_in_browser_action(window_action(a.open_in_browser));
    window.set_star_action(window_action(a.star));
    window.set_mark_unread_action(window_action(a.mark_unread));
    window.set_mark_below_action(window_action(a.mark_below));
    window.set_select_in_sidebar_action(window_action(a.select_in_sidebar));
    window.set_mark_feed_read_action(window_action(a.mark_feed_read));
    window.set_copy_url_action(window_action(a.copy_url));
    window.set_copy_feed_url_action(window_action(a.copy_feed_url));
    window.set_remove_feed_action(window_action(a.remove_feed));
    window.set_move_feed_action(window_action(a.move_feed));
    window.set_rename_folder_action(window_action(a.rename_folder));
    window.set_remove_folder_action(window_action(a.remove_folder));
    window.set_remove_source_action(window_action(a.remove_source));
    window.set_refresh_all_action(window_action(a.refresh_all));
    window.set_refresh_feed_action(window_action(a.refresh_feed));
    window.set_unread_filter_action(window_action(a.toggle_unread_filter));
    window.set_export_opml_action(window_action(a.export_opml));
    window.set_add_account_action(window_action(a.add_account));
    window.set_enter_password_action(window_action(a.enter_password));
    let t = &ui.tooltips;
    window.set_toolbar_tips(ToolbarTips {
        refresh_all: tip_text(&t.refresh_all),
        refresh_feed: tip_text(&t.refresh_feed),
        next_unread: tip_text(&t.next_unread),
        mark_all_read: tip_text(&t.mark_all_read),
        open_in_browser: tip_text(&t.open_in_browser),
    });
}

/// Copy the pane texts to the window properties.
pub fn apply_pane_texts(window: &AppWindow, texts: &PaneTexts) {
    window.set_sidebar_header_detail(texts.sidebar_detail.as_str().into());
    window.set_list_header_title(texts.list_title.as_str().into());
    window.set_list_header_detail(texts.list_detail.as_str().into());
    window.set_sidebar_placeholder(texts.sidebar_placeholder.as_str().into());
    window.set_list_placeholder(texts.list_placeholder.as_str().into());
}

/// Show the move targets in the model that the window holds.
/// The model changes only when the targets differ, so a refresh does not rebuild a native menu.
fn set_move_targets(window: &AppWindow, targets: Vec<MoveTarget>) {
    let shown = window.get_move_targets();
    if let Some(model) = shown.as_any().downcast_ref::<VecModel<MoveTarget>>() {
        if !model.iter().eq(targets.iter().cloned()) {
            model.set_vec(targets);
        }
    } else {
        window.set_move_targets(ModelRc::new(VecModel::from(targets)));
    }
}

/// Copy the app state to the window.
/// Call it after every change that can alter what an action depends on,
/// or what a header or a placeholder shows.
pub fn refresh(window: &AppWindow, state: &AppState) {
    state.sync_unread_feeds();
    apply(window, &ui_state(state));
    apply_pane_texts(window, &state.pane_texts());
    window.set_list_show_icons(shows_feed_icons(&state.action_inputs().selection));
    let (targets, current) = state.move_menu();
    set_move_targets(window, targets);
    window.set_move_current_folder(current);
    let (starred, read) = state.open_flags();
    window.set_article_starred(starred);
    window.set_article_is_read(read);
    window.set_last_unread_row(state.last_unread_row());
    window.set_article_feed_name(state.open_feed_name().into());
    window.set_sync_message(state.sync_message());
    window.set_removal_sending(state.removal_sending);
}

#[cfg(test)]
mod tests {
    use r2s2_core::model::Selection;

    use super::*;
    use crate::actions::ActionInputs;
    use crate::ui_test;

    fn tip(name: &str, reason: &str) -> Tip {
        Tip { name: name.into(), reason: reason.into() }
    }

    fn ui(inputs: ActionInputs) -> UiState {
        UiState::new(inputs.sync_running, false, actions::actions(&inputs))
    }

    #[test]
    fn apply_sets_the_window_properties() {
        let window = ui_test::new_window();
        assert!(!window.get_sync_running());

        let mut inputs = ActionInputs {
            selection: Selection::None,
            sync_running: true,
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
                starred_unread: 0,
                selected_article: Some(3),
                article_has_link: false,
                article_link_ok: false,
                open_unread_below: false,
                open_feed_unread: false,
                local_has_feed: false,
                has_account: false,
                selection_in_freshrss: false,
                removal_sending: false,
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

    #[test]
    fn apply_copies_the_mark_below_action_to_its_property() {
        let window = ui_test::new_window();
        let inputs = |open_unread_below| ActionInputs {
            selection: Selection::Feed(1),
            sync_running: false,
            any_unread: true,
            starred_unread: 0,
            selected_article: Some(3),
            article_has_link: false,
            article_link_ok: false,
            open_unread_below,
            open_feed_unread: false,
            local_has_feed: false,
            has_account: false,
            selection_in_freshrss: false,
            removal_sending: false,
        };

        apply(&window, &ui(inputs(true)));
        let action = window.get_mark_below_action();
        assert_eq!((action.enabled, action.reason.to_string()), (true, String::new()));

        apply(&window, &ui(inputs(false)));
        let action = window.get_mark_below_action();
        assert_eq!((action.enabled, action.reason.to_string()), (false, String::new()));
    }

    #[test]
    fn apply_copies_the_select_in_sidebar_action_to_its_property() {
        let window = ui_test::new_window();
        let inputs = |selected_article| ActionInputs {
            selection: Selection::Feed(1),
            sync_running: false,
            any_unread: true,
            starred_unread: 0,
            selected_article,
            article_has_link: false,
            article_link_ok: false,
            open_unread_below: false,
            open_feed_unread: false,
            local_has_feed: false,
            has_account: false,
            selection_in_freshrss: false,
            removal_sending: false,
        };

        apply(&window, &ui(inputs(Some(3))));
        let action = window.get_select_in_sidebar_action();
        assert_eq!((action.enabled, action.reason.to_string()), (true, String::new()));

        apply(&window, &ui(inputs(None)));
        let action = window.get_select_in_sidebar_action();
        assert_eq!((action.enabled, action.reason.to_string()), (false, String::new()));
    }

    #[test]
    fn apply_copies_the_mark_feed_read_action_to_its_property() {
        let window = ui_test::new_window();
        let inputs = |open_feed_unread| ActionInputs {
            selection: Selection::Feed(1),
            sync_running: false,
            any_unread: true,
            starred_unread: 0,
            selected_article: Some(3),
            article_has_link: false,
            article_link_ok: false,
            open_unread_below: false,
            open_feed_unread,
            local_has_feed: false,
            has_account: false,
            selection_in_freshrss: false,
            removal_sending: false,
        };

        apply(&window, &ui(inputs(true)));
        let action = window.get_mark_feed_read_action();
        assert_eq!((action.enabled, action.reason.to_string()), (true, String::new()));

        apply(&window, &ui(inputs(false)));
        let action = window.get_mark_feed_read_action();
        assert_eq!((action.enabled, action.reason.to_string()), (false, String::new()));
    }

    #[test]
    fn apply_copies_the_copy_url_action_to_its_property() {
        let window = ui_test::new_window();
        let inputs = |article_link_ok| ActionInputs {
            selection: Selection::Feed(1),
            sync_running: false,
            any_unread: true,
            starred_unread: 0,
            selected_article: Some(3),
            article_has_link: true,
            article_link_ok,
            open_unread_below: false,
            open_feed_unread: false,
            local_has_feed: false,
            has_account: false,
            selection_in_freshrss: false,
            removal_sending: false,
        };

        apply(&window, &ui(inputs(true)));
        let action = window.get_copy_url_action();
        assert_eq!((action.enabled, action.reason.to_string()), (true, String::new()));

        apply(&window, &ui(inputs(false)));
        let action = window.get_copy_url_action();
        assert_eq!((action.enabled, action.reason.to_string()), (false, String::new()));
    }

    #[test]
    fn apply_copies_the_copy_feed_url_action_to_its_property() {
        let window = ui_test::new_window();
        let inputs = |selection| ActionInputs {
            selection,
            sync_running: false,
            any_unread: true,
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
        };

        apply(&window, &ui(inputs(Selection::Feed(1))));
        let action = window.get_copy_feed_url_action();
        assert_eq!((action.enabled, action.reason.to_string()), (true, String::new()));

        apply(&window, &ui(inputs(Selection::Starred)));
        let action = window.get_copy_feed_url_action();
        assert_eq!((action.enabled, action.reason.to_string()), (false, String::new()));
    }

    #[test]
    fn apply_copies_the_filter_state_and_action_to_the_window() {
        let window = ui_test::new_window();
        let inputs = |selection| ActionInputs {
            selection,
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
        };
        assert!(!window.get_unread_only());

        apply(&window, &UiState::new(false, true, actions::actions(&inputs(Selection::Feed(1)))));
        assert!(window.get_unread_only());
        let action = window.get_unread_filter_action();
        assert_eq!((action.enabled, action.reason.to_string()), (true, String::new()));

        apply(&window, &UiState::new(false, false, actions::actions(&inputs(Selection::None))));
        assert!(!window.get_unread_only());
        let action = window.get_unread_filter_action();
        assert_eq!(
            (action.enabled, action.reason.to_string()),
            (false, "Select a feed, folder or source first.".into())
        );
    }

    #[test]
    fn a_tooltip_is_the_name_while_the_action_can_run() {
        let on = ActionState { enabled: true, reason: "" };
        assert_eq!(tooltip("Refresh All", &on), tip("Refresh All", ""));
    }

    #[test]
    fn a_tooltip_adds_the_reason_while_the_action_cannot_run() {
        let off = ActionState { enabled: false, reason: "A sync is running." };
        assert_eq!(tooltip("Refresh All", &off), tip("Refresh All", "A sync is running."));
    }

    #[test]
    fn a_tooltip_with_no_reason_has_an_empty_reason() {
        let off = ActionState { enabled: false, reason: "" };
        assert_eq!(tooltip("Rename Folder", &off), tip("Rename Folder", ""));
    }

    #[test]
    fn the_ui_state_holds_one_tooltip_for_each_toolbar_action() {
        let inputs = ActionInputs {
            selection: Selection::None,
            sync_running: true,
            any_unread: false,
            starred_unread: 0,
            selected_article: Some(3),
            article_has_link: false,
            article_link_ok: false,
            open_unread_below: false,
            open_feed_unread: false,
            local_has_feed: false,
            has_account: false,
            selection_in_freshrss: false,
            removal_sending: false,
        };

        assert_eq!(
            ui(inputs).tooltips,
            Tooltips {
                refresh_all: tip("Refresh All", "A sync is running."),
                refresh_feed: tip("Refresh Feed", "A sync is running."),
                next_unread: tip("Next Unread", "No unread articles."),
                mark_all_read: tip("Mark All Read", "Select a feed, folder or source first."),
                open_in_browser: tip("Open in Browser", "This article has no link."),
            }
        );
    }

    #[test]
    fn apply_copies_the_tooltips_to_the_window() {
        let window = ui_test::new_window();
        let inputs = ActionInputs {
            selection: Selection::Feed(1),
            sync_running: false,
            any_unread: true,
            starred_unread: 0,
            selected_article: Some(3),
            article_has_link: true,
            article_link_ok: false,
            open_unread_below: false,
            open_feed_unread: false,
            local_has_feed: false,
            has_account: false,
            selection_in_freshrss: false,
            removal_sending: false,
        };

        apply(&window, &ui(inputs));

        let tips = window.get_toolbar_tips();
        let shown = |t: TipText| (t.name.to_string(), t.reason.to_string());
        assert_eq!(shown(tips.refresh_all), ("Refresh All".into(), String::new()));
        assert_eq!(shown(tips.refresh_feed), ("Refresh Feed".into(), String::new()));
        assert_eq!(shown(tips.next_unread), ("Next Unread".into(), String::new()));
        assert_eq!(shown(tips.mark_all_read), ("Mark All Read".into(), String::new()));
        assert_eq!(shown(tips.open_in_browser), ("Open in Browser".into(), String::new()));
    }

    #[test]
    fn a_folder_the_unfiled_folder_and_a_source_hide_read_articles_and_a_feed_does_not() {
        assert!(hides_read_by_default(&Selection::Folder { source_id: 1, folder_id: 5 }), "a folder");
        assert!(hides_read_by_default(&Selection::Folder { source_id: 1, folder_id: -1 }), "Unfiled");
        assert!(hides_read_by_default(&Selection::Source(1)), "a source");
        assert!(!hides_read_by_default(&Selection::Starred), "the Starred row");
        assert!(!hides_read_by_default(&Selection::Feed(3)), "a feed");
        assert!(!hides_read_by_default(&Selection::None), "nothing");
    }

    #[test]
    fn the_article_rows_show_icons_for_a_folder_unfiled_and_a_source_and_not_for_a_feed() {
        assert!(shows_feed_icons(&Selection::Folder { source_id: 1, folder_id: 5 }), "a folder");
        assert!(shows_feed_icons(&Selection::Folder { source_id: 1, folder_id: -1 }), "Unfiled");
        assert!(shows_feed_icons(&Selection::Source(1)), "a source");
        assert!(shows_feed_icons(&Selection::Starred), "the Starred row");
        assert!(!shows_feed_icons(&Selection::Feed(3)), "a feed");
        assert!(!shows_feed_icons(&Selection::None), "nothing");
    }
}
