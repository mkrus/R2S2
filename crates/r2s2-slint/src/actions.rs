//! The enabled state and the reason of each action, from plain inputs.

use r2s2_core::model::{Selection, LOCAL_SOURCE_ID, UNFILED_FOLDER_ID};

/// What the actions depend on.
#[derive(Debug, Clone, PartialEq)]
pub struct ActionInputs {
    pub selection: Selection,
    pub sync_running: bool,
    /// True when any article in any feed is unread.
    pub any_unread: bool,
    /// The unread starred articles over all feeds.
    pub starred_unread: i32,
    /// The open article, if there is one.
    pub selected_article: Option<i64>,
    pub article_has_link: bool,
    /// True when the link of the open article passes the link check.
    pub article_link_ok: bool,
    /// True when the open article has a row in the list, and an unread row follows it.
    pub open_unread_below: bool,
    /// True when the open article has a feed with an unread article.
    pub open_feed_unread: bool,
    /// True when the Local source has a feed.
    pub local_has_feed: bool,
    /// True while a FreshRSS account exists.
    pub has_account: bool,
    /// True when the selected feed, folder or source header is of the FreshRSS source.
    pub selection_in_freshrss: bool,
    /// True while the send before a Remove Source runs.
    pub removal_sending: bool,
}

/// Whether an action can run, and why not.
/// The reason is empty when the action is enabled, and for an action with no reason text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionState {
    pub enabled: bool,
    pub reason: &'static str,
}

impl ActionState {
    const ENABLED: Self = Self { enabled: true, reason: "" };

    fn disabled(reason: &'static str) -> Self {
        Self { enabled: false, reason }
    }

    fn when(enabled: bool) -> Self {
        Self { enabled, reason: "" }
    }

    fn unless(blocked: bool, reason: &'static str) -> Self {
        if blocked { Self::disabled(reason) } else { Self::ENABLED }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actions {
    pub mark_all_read: ActionState,
    pub next_unread: ActionState,
    pub open_in_browser: ActionState,
    pub star: ActionState,
    pub mark_unread: ActionState,
    pub mark_below: ActionState,
    pub select_in_sidebar: ActionState,
    pub mark_feed_read: ActionState,
    pub copy_url: ActionState,
    pub copy_feed_url: ActionState,
    pub remove_feed: ActionState,
    pub move_feed: ActionState,
    pub rename_folder: ActionState,
    pub remove_folder: ActionState,
    pub remove_source: ActionState,
    pub refresh_all: ActionState,
    pub refresh_feed: ActionState,
    pub toggle_unread_filter: ActionState,
    pub export_opml: ActionState,
    pub add_account: ActionState,
    pub enter_password: ActionState,
}

const SYNC_RUNNING: &str = "A sync is running.";

pub fn actions(inputs: &ActionInputs) -> Actions {
    let selection = &inputs.selection;
    let refresh_feed = if inputs.sync_running {
        ActionState::disabled(SYNC_RUNNING)
    } else {
        ActionState::unless(!matches!(selection, Selection::Feed(_)), "Select a feed first.")
    };
    // The Starred list looks only in itself.
    let any_unread =
        if *selection == Selection::Starred { inputs.starred_unread > 0 } else { inputs.any_unread };
    let open_in_browser = if inputs.selected_article.is_none() {
        ActionState::disabled("Select an article first.")
    } else {
        ActionState::unless(!inputs.article_has_link, "This article has no link.")
    };
    Actions {
        mark_all_read: ActionState::unless(
            *selection == Selection::None,
            "Select a feed, folder or source first.",
        ),
        next_unread: ActionState::unless(!any_unread, "No unread articles."),
        open_in_browser,
        star: ActionState::when(inputs.selected_article.is_some()),
        mark_unread: ActionState::when(inputs.selected_article.is_some()),
        mark_below: ActionState::when(inputs.open_unread_below),
        select_in_sidebar: ActionState::when(inputs.selected_article.is_some()),
        mark_feed_read: ActionState::when(inputs.open_feed_unread),
        copy_url: ActionState::when(inputs.article_link_ok),
        copy_feed_url: ActionState::when(matches!(selection, Selection::Feed(_))),
        // The server manages the feeds and folders of the FreshRSS source.
        remove_feed: ActionState::when(
            matches!(selection, Selection::Feed(_)) && !inputs.selection_in_freshrss && !inputs.removal_sending,
        ),
        move_feed: ActionState::when(matches!(selection, Selection::Feed(_)) && !inputs.selection_in_freshrss),
        rename_folder: ActionState::when(
            matches!(selection, Selection::Folder { folder_id, .. } if *folder_id != UNFILED_FOLDER_ID)
                && !inputs.selection_in_freshrss,
        ),
        remove_folder: ActionState::when(
            matches!(selection, Selection::Folder { folder_id, .. } if *folder_id != UNFILED_FOLDER_ID)
                && !inputs.selection_in_freshrss
                && !inputs.removal_sending,
        ),
        remove_source: ActionState::when(
            matches!(selection, Selection::Source(id) if *id != LOCAL_SOURCE_ID) && !inputs.removal_sending,
        ),
        refresh_all: ActionState::unless(inputs.sync_running, SYNC_RUNNING),
        refresh_feed,
        toggle_unread_filter: ActionState::unless(
            *selection == Selection::None,
            "Select a feed, folder or source first.",
        ),
        export_opml: ActionState::when(inputs.local_has_feed),
        add_account: ActionState::when(!inputs.has_account),
        enter_password: ActionState::when(inputs.has_account),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> ActionInputs {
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

    fn with_selection(selection: Selection) -> ActionInputs {
        ActionInputs { selection, ..inputs() }
    }

    fn folder(folder_id: i64) -> Selection {
        Selection::Folder { source_id: LOCAL_SOURCE_ID, folder_id }
    }

    #[test]
    fn next_unread_with_the_starred_row_selected_follows_the_starred_count_and_not_the_feeds() {
        let starred = |any_unread, starred_unread| {
            actions(&ActionInputs { any_unread, starred_unread, ..with_selection(Selection::Starred) }).next_unread
        };
        assert!(starred(false, 1).enabled, "a starred article is unread");
        assert!(starred(true, 1).enabled);
        let none = starred(true, 0);
        assert_eq!((none.enabled, none.reason), (false, "No unread articles."), "feeds have unread articles");

        let feed = ActionInputs { any_unread: true, starred_unread: 0, ..with_selection(Selection::Feed(1)) };
        assert!(actions(&feed).next_unread.enabled, "another selection looks at all feeds");
    }

    #[test]
    fn the_starred_selection_enables_mark_all_read_and_the_filter_and_disables_the_feed_actions() {
        let a = actions(&with_selection(Selection::Starred));

        assert!(a.mark_all_read.enabled);
        assert!(a.toggle_unread_filter.enabled);
        assert!(!a.remove_feed.enabled);
        assert!(!a.rename_folder.enabled);
        assert!(!a.remove_source.enabled);
        assert_eq!((a.refresh_feed.enabled, a.refresh_feed.reason), (false, "Select a feed first."));
    }

    #[test]
    fn the_inputs_hold_no_sidebar_state_so_the_edit_actions_ignore_it() {
        let ActionInputs {
            selection: _,
            sync_running: _,
            any_unread: _,
            starred_unread: _,
            selected_article: _,
            article_has_link: _,
            article_link_ok: _,
            open_unread_below: _,
            open_feed_unread: _,
            local_has_feed: _,
            has_account: _,
            selection_in_freshrss: _,
            removal_sending: _,
        } = inputs();
        let on = actions(&with_selection(Selection::Feed(1)));
        assert!(on.remove_feed.enabled);
        assert!(actions(&with_selection(folder(5))).rename_folder.enabled);
        assert!(actions(&with_selection(Selection::Source(2))).remove_source.enabled);
    }

    #[test]
    fn star_is_enabled_only_with_an_article_open_and_gives_no_reason() {
        let off = actions(&inputs()).star;
        assert!(!off.enabled);
        assert_eq!(off.reason, "");

        let on = actions(&ActionInputs { selected_article: Some(4), ..inputs() }).star;
        assert!(on.enabled);
        assert_eq!(on.reason, "");
    }

    #[test]
    fn mark_unread_is_enabled_only_with_an_article_open_and_gives_no_reason() {
        let off = actions(&inputs()).mark_unread;
        assert!(!off.enabled);
        assert_eq!(off.reason, "");

        let on = actions(&ActionInputs { selected_article: Some(4), ..inputs() }).mark_unread;
        assert!(on.enabled);
        assert_eq!(on.reason, "");
    }

    #[test]
    fn mark_below_follows_the_unread_below_input_and_gives_no_reason() {
        let off = actions(&ActionInputs { selected_article: Some(4), ..inputs() }).mark_below;
        assert!(!off.enabled);
        assert_eq!(off.reason, "");

        let on = actions(&ActionInputs { selected_article: Some(4), open_unread_below: true, ..inputs() }).mark_below;
        assert!(on.enabled);
        assert_eq!(on.reason, "");
    }

    #[test]
    fn select_in_sidebar_is_on_only_while_an_article_is_open_and_gives_no_reason() {
        let off = actions(&inputs()).select_in_sidebar;
        assert!(!off.enabled);
        assert_eq!(off.reason, "");

        let on = actions(&ActionInputs { selected_article: Some(4), ..inputs() }).select_in_sidebar;
        assert!(on.enabled);
        assert_eq!(on.reason, "");
    }

    #[test]
    fn mark_feed_read_follows_the_unread_feed_input_and_gives_no_reason() {
        let off = actions(&ActionInputs { selected_article: Some(4), ..inputs() }).mark_feed_read;
        assert!(!off.enabled);
        assert_eq!(off.reason, "");

        let on = actions(&ActionInputs { selected_article: Some(4), open_feed_unread: true, ..inputs() }).mark_feed_read;
        assert!(on.enabled);
        assert_eq!(on.reason, "");
    }

    #[test]
    fn copy_url_follows_the_link_check_input_and_gives_no_reason() {
        let off = actions(&ActionInputs { selected_article: Some(4), article_has_link: true, ..inputs() }).copy_url;
        assert!(!off.enabled, "a link that fails the check");
        assert_eq!(off.reason, "");

        let on = actions(&ActionInputs { selected_article: Some(4), article_has_link: true, article_link_ok: true, ..inputs() }).copy_url;
        assert!(on.enabled);
        assert_eq!(on.reason, "");
    }

    #[test]
    fn mark_all_read_is_off_only_when_nothing_is_selected() {
        let off = actions(&inputs()).mark_all_read;
        assert!(!off.enabled);
        assert_eq!(off.reason, "Select a feed, folder or source first.");

        for selection in [
            Selection::Feed(3),
            folder(5),
            folder(UNFILED_FOLDER_ID),
            Selection::Source(LOCAL_SOURCE_ID),
            Selection::Source(2),
        ] {
            let on = actions(&with_selection(selection.clone())).mark_all_read;
            assert_eq!(on, ActionState { enabled: true, reason: "" }, "{selection:?}");
        }
    }

    #[test]
    fn toggle_unread_filter_is_off_only_with_nothing_selected_and_gives_the_reason() {
        let off = actions(&inputs()).toggle_unread_filter;
        assert!(!off.enabled);
        assert_eq!(off.reason, "Select a feed, folder or source first.");

        for selection in [
            Selection::Feed(3),
            folder(5),
            folder(UNFILED_FOLDER_ID),
            Selection::Source(LOCAL_SOURCE_ID),
            Selection::Source(2),
        ] {
            let on = actions(&with_selection(selection.clone())).toggle_unread_filter;
            assert_eq!(on, ActionState { enabled: true, reason: "" }, "{selection:?}");
        }
    }

    #[test]
    fn next_unread_follows_the_unread_flag_and_not_the_selection() {
        let none = actions(&inputs()).next_unread;
        assert!(!none.enabled);
        assert_eq!(none.reason, "No unread articles.");

        for selection in [Selection::None, Selection::Feed(1), Selection::Source(2)] {
            let some = actions(&ActionInputs { selection, any_unread: true, ..inputs() });
            assert_eq!(some.next_unread, ActionState { enabled: true, reason: "" });
        }
    }

    #[test]
    fn open_in_browser_needs_an_article_with_a_link() {
        let none = actions(&inputs()).open_in_browser;
        assert!(!none.enabled);
        assert_eq!(none.reason, "Select an article first.");

        let no_link = ActionInputs { selected_article: Some(4), ..inputs() };
        let off = actions(&no_link).open_in_browser;
        assert!(!off.enabled);
        assert_eq!(off.reason, "This article has no link.");

        let linked = ActionInputs { article_has_link: true, ..no_link };
        assert_eq!(actions(&linked).open_in_browser, ActionState { enabled: true, reason: "" });
    }

    #[test]
    fn select_an_article_comes_before_no_link() {
        let both = ActionInputs { selected_article: None, article_has_link: false, ..inputs() };
        assert_eq!(actions(&both).open_in_browser.reason, "Select an article first.");
    }

    #[test]
    fn a_link_with_no_article_is_still_off() {
        let stale = ActionInputs { selected_article: None, article_has_link: true, ..inputs() };
        let state = actions(&stale).open_in_browser;
        assert!(!state.enabled);
        assert_eq!(state.reason, "Select an article first.");
    }

    #[test]
    fn the_move_to_folder_action_is_enabled_only_for_a_selected_feed() {
        let move_feed = |selection| actions(&with_selection(selection)).move_feed;
        assert_eq!(move_feed(Selection::Feed(9)), ActionState { enabled: true, reason: "" });
        for selection in [
            Selection::None,
            folder(5),
            folder(UNFILED_FOLDER_ID),
            Selection::Source(LOCAL_SOURCE_ID),
            Selection::Source(2),
            Selection::Starred,
        ] {
            assert_eq!(move_feed(selection.clone()), ActionState { enabled: false, reason: "" }, "{selection:?}");
        }
    }

    #[test]
    fn copy_feed_url_is_enabled_only_for_a_selected_feed_and_gives_no_reason() {
        let copy = |inputs: ActionInputs| actions(&inputs).copy_feed_url;
        let on = ActionState { enabled: true, reason: "" };
        let feed = with_selection(Selection::Feed(9));
        assert_eq!(copy(feed.clone()), on);
        assert_eq!(copy(ActionInputs { selection_in_freshrss: true, ..feed.clone() }), on);
        assert_eq!(copy(ActionInputs { sync_running: true, ..feed.clone() }), on);
        assert_eq!(copy(ActionInputs { removal_sending: true, ..feed }), on);
        for selection in [
            Selection::None,
            folder(5),
            folder(UNFILED_FOLDER_ID),
            Selection::Source(LOCAL_SOURCE_ID),
            Selection::Source(2),
            Selection::Starred,
        ] {
            let off = copy(with_selection(selection.clone()));
            assert_eq!(off, ActionState { enabled: false, reason: "" }, "{selection:?}");
        }
    }

    #[test]
    fn export_opml_needs_a_local_feed_and_gives_no_reason() {
        assert_eq!(actions(&inputs()).export_opml, ActionState { enabled: false, reason: "" });
        let on = actions(&ActionInputs { local_has_feed: true, ..inputs() }).export_opml;
        assert_eq!(on, ActionState { enabled: true, reason: "" });
    }

    #[test]
    fn add_account_is_off_with_an_account_and_enter_password_is_off_without_one() {
        let without = actions(&inputs());
        assert!(without.add_account.enabled && !without.enter_password.enabled);
        let with = actions(&ActionInputs { has_account: true, ..inputs() });
        assert!(!with.add_account.enabled && with.enter_password.enabled);
    }

    #[test]
    fn the_freshrss_feeds_and_folders_cannot_be_removed_moved_or_renamed() {
        let in_freshrss = |selection| ActionInputs { selection_in_freshrss: true, ..with_selection(selection) };
        let feed = actions(&in_freshrss(Selection::Feed(9)));
        assert!(!feed.remove_feed.enabled && !feed.move_feed.enabled);
        assert!(!actions(&in_freshrss(folder(5))).rename_folder.enabled);
        assert!(actions(&in_freshrss(Selection::Source(2))).remove_source.enabled);
    }

    #[test]
    fn remove_feed_needs_a_selected_feed() {
        assert!(actions(&with_selection(Selection::Feed(9))).remove_feed.enabled);
        for selection in [Selection::None, folder(5), Selection::Source(2)] {
            assert!(!actions(&with_selection(selection)).remove_feed.enabled);
        }
    }

    #[test]
    fn remove_folder_needs_a_real_folder_that_is_not_in_freshrss() {
        let remove = |inputs: ActionInputs| actions(&inputs).remove_folder;
        let off = ActionState { enabled: false, reason: "" };
        assert_eq!(remove(with_selection(folder(5))), ActionState { enabled: true, reason: "" });
        assert_eq!(remove(ActionInputs { selection_in_freshrss: true, ..with_selection(folder(5)) }), off);
        for selection in [
            Selection::None,
            Selection::Feed(5),
            folder(UNFILED_FOLDER_ID),
            Selection::Folder { source_id: 2, folder_id: UNFILED_FOLDER_ID },
            Selection::Source(LOCAL_SOURCE_ID),
            Selection::Source(2),
            Selection::Starred,
        ] {
            assert_eq!(remove(with_selection(selection.clone())), off, "{selection:?}");
        }
    }

    #[test]
    fn rename_folder_needs_a_real_folder() {
        assert!(actions(&with_selection(folder(5))).rename_folder.enabled);
        assert!(!actions(&with_selection(folder(UNFILED_FOLDER_ID))).rename_folder.enabled);
        for selection in [Selection::None, Selection::Feed(5), Selection::Source(2)] {
            assert!(!actions(&with_selection(selection)).rename_folder.enabled);
        }
    }

    #[test]
    fn unfiled_folders_of_every_source_cannot_be_renamed() {
        let other = Selection::Folder { source_id: 2, folder_id: UNFILED_FOLDER_ID };
        assert!(!actions(&with_selection(other)).rename_folder.enabled);
    }

    #[test]
    fn a_running_send_disables_remove_feed_and_remove_source() {
        let sending = |selection| actions(&ActionInputs { removal_sending: true, ..with_selection(selection) });

        assert!(!sending(Selection::Feed(3)).remove_feed.enabled);
        assert!(!sending(Selection::Source(2)).remove_source.enabled);
        assert!(!sending(folder(5)).remove_folder.enabled);
        assert!(sending(Selection::Feed(3)).move_feed.enabled);
        assert!(sending(folder(5)).rename_folder.enabled);
    }

    #[test]
    fn remove_source_needs_a_source_that_is_not_the_local_one() {
        assert!(actions(&with_selection(Selection::Source(2))).remove_source.enabled);
        assert!(!actions(&with_selection(Selection::Source(LOCAL_SOURCE_ID))).remove_source.enabled);
        for selection in [Selection::None, Selection::Feed(2), folder(2)] {
            assert!(!actions(&with_selection(selection)).remove_source.enabled);
        }
    }

    #[test]
    fn the_edit_actions_give_no_reason() {
        let off = actions(&inputs());
        for state in [off.remove_feed, off.rename_folder, off.remove_folder, off.remove_source] {
            assert_eq!(state, ActionState { enabled: false, reason: "" });
        }
    }

    #[test]
    fn refresh_all_is_off_while_a_sync_runs() {
        assert!(actions(&inputs()).refresh_all.enabled);
        let running = actions(&ActionInputs { sync_running: true, ..inputs() }).refresh_all;
        assert!(!running.enabled);
        assert_eq!(running.reason, "A sync is running.");
    }

    #[test]
    fn refresh_feed_needs_a_feed_and_no_sync() {
        let none = actions(&inputs()).refresh_feed;
        assert!(!none.enabled);
        assert_eq!(none.reason, "Select a feed first.");
        assert!(actions(&with_selection(Selection::Feed(1))).refresh_feed.enabled);
        assert!(!actions(&with_selection(folder(1))).refresh_feed.enabled);
    }

    #[test]
    fn the_sync_reason_comes_before_the_selection_reason_of_refresh_feed() {
        let both = ActionInputs { sync_running: true, ..inputs() };
        assert_eq!(actions(&both).refresh_feed.reason, "A sync is running.");
        let feed = ActionInputs { sync_running: true, ..with_selection(Selection::Feed(1)) };
        assert_eq!(actions(&feed).refresh_feed.reason, "A sync is running.");
    }

    #[test]
    fn an_enabled_action_has_no_reason() {
        let all_on = ActionInputs {
            selection: Selection::Feed(1),
            any_unread: true,
            starred_unread: 0,
            selected_article: Some(2),
            article_has_link: true,
            article_link_ok: false,
            open_unread_below: false,
            open_feed_unread: false,
            ..inputs()
        };
        let a = actions(&all_on);
        for state in [a.mark_all_read, a.next_unread, a.open_in_browser, a.remove_feed, a.refresh_all, a.refresh_feed] {
            assert_eq!(state, ActionState { enabled: true, reason: "" });
        }
    }
}
