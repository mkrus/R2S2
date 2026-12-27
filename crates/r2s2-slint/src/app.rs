use std::cell::{Cell, RefCell};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fmt::Display;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Local, TimeZone, Utc};
use slint::{ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker, SharedString, VecModel};
use tokio::sync::mpsc as tmpsc;
use url::Url;

use r2s2_core::article_images::{
    HttpImageFetcher, ImageCache, ImageCommand, ImageEvent, spawn_image_loader,
};
use r2s2_core::db::SqliteStore;
use r2s2_core::feed::fetcher::HttpFetcher;
use r2s2_core::feed::icon::HttpIconFetcher;
use r2s2_core::feed::opml::write_opml;
use r2s2_core::feed::parser::redacted;
use r2s2_core::freshrss::account::{spawn_account_thread, AccountCommand, MarksSent, SignInResult};
use r2s2_core::freshrss::api::{status_name, web_address, FreshRssError, HttpFreshRssApi, Mark};
use r2s2_core::freshrss::sync::mark_batches;
use r2s2_core::logic::feeds::{add_feed as core_add_feed, build_source_states, find_by_url, validate_feed_url};
use r2s2_core::model::{
    Article, Feed, FreshRssAccount, Selection, SourceKind, SourceState, LOCAL_SOURCE_ID, UNFILED_FOLDER_ID,
};
use r2s2_core::sync::{spawn_sync_loop, SyncCommand, UiUpdate};

use crate::actions::ActionInputs;
use crate::layout::{self, PaneLayout};
use crate::rich_text;
use crate::ui_state::{self, PaneTexts};
use crate::{
    AddAccountDialog, AddFeedDialog, ApiPasswordDialog, AppWindow, ArticleItem, ConfirmRemoveDialog, ErrorField,
    FeedListItem, MessageDialog, MoveTarget, PaneWidths, RemoveAccountDialog, RemoveStep, RenameFolderDialog, SidebarKind, SyncMessage,
};

/// Apply an update from the sync loop, then copy the app state to the window.
fn apply_update_to_window(state: &mut AppState, update: UiUpdate, window: &AppWindow) {
    let synced = matches!(update, UiUpdate::SourceSynced);
    let (selected, open) = (state.selected.clone(), state.selected_article);
    state.apply_update(update);
    if synced {
        if state.selected != selected {
            show_selection(window, &state.selected);
        } else if open.is_some() && state.selected_article.is_none() {
            window.set_selected_article_id(-1);
            window.set_article_has_content(false);
        }
        window.invoke_cancel_drag();
    }
    ui_state::refresh(window, state);
}

// ── Article images ────────────────────────────────────────────────────────────

/// The article whose body the window holds, as it opened.
struct OpenBody {
    article_id: i64,
    text: String,
    link: Option<String>,
    addresses: Vec<Url>,
    /// Tells a result for this body from a result for an older one.
    generation: u64,
}

/// A body to build with its cached images.
struct BuildRequest {
    generation: u64,
    text: String,
    link: Option<String>,
}

/// A body that the builder thread built.
struct Built {
    generation: u64,
    body: slint::StyledText,
}

/// The images of the open article: its downloads, and the builds of its body.
struct BodyImages {
    /// False while the user has turned images off.
    shown: bool,
    tx_images: tmpsc::UnboundedSender<ImageCommand>,
    tx_build: tmpsc::UnboundedSender<BuildRequest>,
    open: Option<OpenBody>,
    generation: u64,
    /// A build request has no result yet.
    building: bool,
    /// One more build follows the running one.
    build_again: bool,
}

impl BodyImages {
    fn new(
        tx_images: tmpsc::UnboundedSender<ImageCommand>,
        tx_build: tmpsc::UnboundedSender<BuildRequest>,
    ) -> Self {
        Self {
            shown: true,
            tx_images,
            tx_build,
            open: None,
            generation: 0,
            building: false,
            build_again: false,
        }
    }

    /// Holds the body of an article that opens.
    /// With images on, downloads and shows its images.
    /// Returns the body to show until the build ends,
    /// or `None` when the window already holds the body of this article, link and text.
    fn open(&mut self, article_id: i64, text: &str, link: Option<&str>) -> Option<slint::StyledText> {
        let held = self.open.as_ref().is_some_and(|open| {
            open.article_id == article_id && open.text == text && open.link.as_deref() == link
        });
        let body = (!held).then(|| {
            self.generation += 1;
            self.open = Some(OpenBody {
                article_id,
                text: text.to_owned(),
                link: link.map(String::from),
                addresses: rich_text::image_addresses(text, link),
                generation: self.generation,
            });
            self.body_without_files(text, link)
        });
        self.fetch_and_build();
        body
    }

    /// The body to set at once, which reads no file.
    fn body_without_files(&self, text: &str, link: Option<&str>) -> slint::StyledText {
        if self.shown {
            rich_text::article_body_with_images(text, link, None)
        } else {
            rich_text::article_body_with_link(text, link)
        }
    }

    /// Turns the images on or off.
    /// Returns the new body of the open article, when one is open.
    fn set_shown(&mut self, shown: bool) -> Option<slint::StyledText> {
        self.shown = shown;
        if !shown {
            // A build that is out then gives a result for an older body.
            self.generation += 1;
            if let Some(open) = &mut self.open {
                open.generation = self.generation;
            }
            self.send(ImageCommand::Stop);
        }
        let open = self.open.as_ref();
        let body = open.map(|open| self.body_without_files(&open.text, open.link.as_deref()));
        self.fetch_and_build();
        body
    }

    /// Downloads the images of the open article, and asks for a build of its body.
    /// Does neither while images are off.
    fn fetch_and_build(&mut self) {
        let addresses = self.open.as_ref().map(|open| open.addresses.clone()).unwrap_or_default();
        self.download(addresses);
        self.request_build();
    }

    /// No article is open.
    fn close(&mut self) {
        self.open = None;
        self.download(Vec::new());
    }

    fn download(&self, addresses: Vec<Url>) {
        if self.shown {
            self.send(ImageCommand::Open(addresses));
        }
    }

    fn send(&self, command: ImageCommand) {
        if self.tx_images.send(command).is_err() {
            log::warn!("image loader has stopped; command dropped");
        }
    }

    /// An image is now in the cache.
    fn arrived(&mut self, address: &Url) {
        if self.open.as_ref().is_some_and(|open| open.addresses.contains(address)) {
            self.request_build();
        }
    }

    /// Asks for a build of the open body, when images are on and it has an image address.
    /// Only one request is out at a time.
    fn request_build(&mut self) {
        let open = self.open.as_ref().filter(|open| self.shown && !open.addresses.is_empty());
        let Some(open) = open else { return };
        if self.building {
            self.build_again = true;
            return;
        }
        let request = BuildRequest {
            generation: open.generation,
            text: open.text.clone(),
            link: open.link.clone(),
        };
        if self.tx_build.send(request).is_err() {
            log::warn!("body builder has stopped; request dropped");
            return;
        }
        self.building = true;
    }

    /// The body of a result, unless another body is open by now.
    fn built(&mut self, built: Built) -> Option<slint::StyledText> {
        self.building = false;
        let current = self.open.as_ref().is_some_and(|open| open.generation == built.generation);
        if std::mem::take(&mut self.build_again) {
            self.request_build();
        }
        current.then_some(built.body)
    }
}

/// Builds the body of a request with its cached images.
fn build_body(cache: &ImageCache, request: BuildRequest) -> Built {
    let link = request.link.as_deref();
    let body = rich_text::article_body_with_images(&request.text, link, Some(cache));
    Built { generation: request.generation, body }
}

/// Spawn the thread that builds bodies, which keeps the decode of their images off the UI thread.
fn spawn_body_builder(
    cache: ImageCache,
    mut rx_build: tmpsc::UnboundedReceiver<BuildRequest>,
) -> tmpsc::UnboundedReceiver<Built> {
    let (tx_built, rx_built) = tmpsc::unbounded_channel();
    std::thread::spawn(move || {
        while let Some(request) = rx_build.blocking_recv() {
            if tx_built.send(build_body(&cache, request)).is_err() {
                break;
            }
        }
    });
    rx_built
}

/// Show a built body, and change nothing else.
fn apply_built(state: &mut AppState, built: Built, window: &AppWindow) {
    if let Some(body) = state.images.built(built) {
        window.set_article_body(body);
    }
}

// ── AppState ──────────────────────────────────────────────────────────────────

pub(crate) struct AppState {
    store: SqliteStore,
    feed_model: Rc<VecModel<FeedListItem>>,
    article_model: Rc<ArticleRows>,
    /// How the row and the view show a date.
    dates: DateText,
    tx_cmd: tmpsc::UnboundedSender<SyncCommand>,
    images: BodyImages,
    source_states: Vec<SourceState>,
    /// The unread count of each feed, by feed id.
    feed_unread: HashMap<i64, i32>,
    /// The unread starred articles over all feeds, as the Starred row shows them.
    starred_unread: i32,
    /// The decoded icon of each feed that has one, by feed id.
    icons: HashMap<i64, slint::Image>,
    current_articles: Vec<Article>,
    /// The article that the window shows, if any.
    selected_article: Option<i64>,
    selected: Selection,
    /// True while the list shows unread articles only.
    pub(crate) unread_only: bool,
    /// True when the selection holds at least one article, read or unread.
    selection_has_articles: bool,
    /// True from `UiUpdate::SyncStarted` to `UiUpdate::SyncDone`.
    pub(crate) sync_running: bool,
    /// The source and the error of the last FreshRSS sync, while it failed.
    /// It is in memory only, because a sync runs at each start.
    freshrss_error: Option<(i64, FreshRssError)>,
    /// True while the send before a Remove Source runs.
    pub(crate) removal_sending: bool,
}

/// A sidebar row of a feed or folder, as (source id, id).
type RowKey = (i32, i32);

impl AppState {
    /// Reload sources + folders + feeds from DB and repopulate `feed_model`.
    fn reload_sidebar(&mut self) {
        let Ok(sources) = self.store.get_sources()
            .inspect_err(|e| log::error!("reload_sidebar: get_sources: {e}"))
        else {
            return;
        };
        let Ok(folders) = self.store.get_folders()
            .inspect_err(|e| log::error!("reload_sidebar: get_folders: {e}"))
        else {
            return;
        };
        let Ok(feeds) = self.store.get_feeds()
            .inspect_err(|e| log::error!("reload_sidebar: get_feeds: {e}"))
        else {
            return;
        };
        let feed_unread = feeds
            .iter()
            .map(|feed| (feed.id, self.store.unread_count_for_feed(feed.id).unwrap_or(0)))
            .collect();
        let starred_unread = self.store.unread_count_starred().unwrap_or_else(|e| {
            log::warn!("reload_sidebar: unread_count_starred: {e}");
            0
        });
        let Ok(source_states) = build_source_states(sources, folders, feeds, &self.store)
            .inspect_err(|e| log::error!("reload_sidebar: build_source_states: {e}"))
        else {
            return;
        };
        self.source_states = source_states;
        self.feed_unread = feed_unread;
        self.starred_unread = starred_unread;
        let listed = listed_feed_ids(&self.source_states);
        self.icons.retain(|id, _| listed.contains(id));
        self.article_model.forget_unlisted(&listed);

        let items = build_feed_items(&self.source_states, &self.feed_unread, self.starred_unread, &self.icons);
        self.feed_model.set_vec(items);
    }

    /// The message of the sidebar panel, empty with no failed sync or with its source gone.
    pub(crate) fn sync_message(&self) -> SyncMessage {
        let failed = self.freshrss_error.filter(|(source, _)| self.is_freshrss(*source));
        failed.map(|(_, error)| sync_message(error)).unwrap_or_default()
    }

    /// Load the stored icon of each feed.
    /// An icon that does not decode is logged and left out, so its row shows the glyph.
    fn load_icons(&mut self) {
        let Ok(stored) = self.store.get_feed_icons()
            .inspect_err(|e| log::error!("load_icons: get_feed_icons: {e}"))
        else {
            return;
        };
        self.icons = decode_icons(stored);
    }

    /// Show the icon of a feed in the sidebar rows and the article rows, or the glyph for `None`.
    /// A feed that no source lists is ignored.
    fn set_icon(&mut self, feed_id: i64, icon: Option<slint::Image>) {
        if !listed_feed_ids(&self.source_states).contains(&feed_id) {
            return;
        }
        match &icon {
            Some(image) => self.icons.insert(feed_id, image.clone()),
            None => self.icons.remove(&feed_id),
        };
        for row in 0..self.feed_model.row_count() {
            if let Some(mut shown) = self.feed_model.row_data(row)
                && shown.kind == SidebarKind::Feed
                && shown.id == feed_id as i32
            {
                shown.has_icon = icon.is_some();
                shown.icon = icon.clone().unwrap_or_default();
                self.feed_model.set_row_data(row, shown);
            }
        }
        self.article_model.set_icon(feed_id, icon);
    }

    /// Set the unread count of a feed, and update the counts in the sidebar.
    /// This also updates the folder and source of a feed that the sidebar doesn't show.
    fn set_feed_unread(&mut self, feed_id: i64, unread: i32) {
        self.set_feed_unreads(HashMap::from([(feed_id, unread)]));
    }

    /// Set the unread counts of several feeds, and update the counts in the sidebar once.
    fn set_feed_unreads(&mut self, unread: HashMap<i64, i32>) {
        self.feed_unread.extend(unread);
        self.copy_counts();
    }

    /// Move the count of the Starred row by `delta`, and show it.
    fn move_starred_unread(&mut self, delta: i32) {
        self.starred_unread = (self.starred_unread + delta).max(0);
        self.copy_counts();
    }

    /// Copy the counts of the sidebar rows from the app state.
    fn copy_counts(&self) {
        let items = build_feed_items(&self.source_states, &self.feed_unread, self.starred_unread, &self.icons);
        // Copy only the counts: a row can have a newer title, and set_vec resets the list.
        for (row, item) in items.into_iter().enumerate() {
            if let Some(mut shown) = self.feed_model.row_data(row)
                && shown.kind == item.kind
                && shown.source_id == item.source_id
                && shown.id == item.id
                && shown.unread_count != item.unread_count
            {
                shown.unread_count = item.unread_count;
                self.feed_model.set_row_data(row, shown);
            }
        }
    }

    /// Show an article.
    fn open_article(&mut self, id: i64) {
        self.selected_article = Some(id);
    }

    /// Close the article that the window shows.
    fn close_article(&mut self) {
        self.selected_article = None;
        self.images.close();
    }

    /// The starred and read flags of the open article, or `false, false` with none open.
    pub(crate) fn open_flags(&self) -> (bool, bool) {
        let open = self.selected_article.and_then(|id| self.current_articles.iter().find(|a| a.id == id));
        open.map_or((false, false), |a| (a.is_starred, a.is_read))
    }

    /// Star the open article, or unstar it when it is starred.
    /// Returns the new state, or `None` with no open article or when the store fails.
    pub(crate) fn toggle_star(&mut self) -> Option<bool> {
        self.toggle_star_of(self.selected_article?)
    }

    /// Star an article of the list, or unstar it when it is starred.
    /// Returns the new state, or `None` when the article is not in the list or the store fails.
    pub(crate) fn toggle_star_of(&mut self, id: i64) -> Option<bool> {
        let article = self.current_articles.iter_mut().find(|a| a.id == id)?;
        let starred = !article.is_starred;
        if let Err(e) = self.store.set_starred(id, starred) {
            log::warn!("set_starred: {e}");
            return None;
        }
        article.is_starred = starred;
        let unread = !article.is_read;
        self.article_model.set_starred(id, starred);
        if unread {
            self.move_starred_unread(if starred { 1 } else { -1 });
        }
        Some(starred)
    }

    /// What the actions depend on.
    pub(crate) fn action_inputs(&self) -> ActionInputs {
        let open_link = self.selected_article.and_then(|id| self.article_link(id));
        ActionInputs {
            selection: self.selected.clone(),
            sync_running: self.sync_running,
            any_unread: self.feed_unread.values().any(|&unread| unread > 0),
            starred_unread: self.starred_unread,
            selected_article: self.selected_article,
            article_has_link: open_link.is_some(),
            article_link_ok: open_link.is_some_and(is_web_link),
            open_unread_below: self.open_unread_below(),
            open_feed_unread: self.open_feed_unread(),
            local_has_feed: self
                .source_states
                .iter()
                .filter(|ss| ss.source.id == LOCAL_SOURCE_ID)
                .flat_map(|ss| &ss.folder_states)
                .any(|fs| !fs.feeds.is_empty()),
            has_account: self.source_states.iter().any(|ss| ss.source.kind == SourceKind::FreshRss),
            selection_in_freshrss: self.selection_source().is_some_and(|id| self.is_freshrss(id)),
            removal_sending: self.removal_sending,
        }
    }

    /// The source of the selected feed, folder or source header.
    fn selection_source(&self) -> Option<i64> {
        match self.selected {
            Selection::Source(source_id) | Selection::Folder { source_id, .. } => Some(source_id),
            Selection::Feed(feed_id) => self.listed_feed(feed_id).map(|f| f.source_id),
            Selection::Starred | Selection::None => None,
        }
    }

    fn is_freshrss(&self, source_id: i64) -> bool {
        self.source_states.iter().any(|ss| ss.source.id == source_id && ss.source.kind == SourceKind::FreshRss)
    }

    /// The index of the last unread row of the list, or -1 with none.
    pub(crate) fn last_unread_row(&self) -> i32 {
        self.current_articles.iter().rposition(|a| !a.is_read).map_or(-1, |row| row as i32)
    }

    /// Whether the open article has a row, and an unread row follows it.
    fn open_unread_below(&self) -> bool {
        let open = self.selected_article.and_then(|id| self.current_articles.iter().position(|a| a.id == id));
        open.is_some_and(|row| (row as i32) < self.last_unread_row())
    }

    /// The feeds whose unread count is above zero.
    pub(crate) fn feeds_with_unread(&self) -> HashSet<i64> {
        self.feed_unread.iter().filter(|(_, unread)| **unread > 0).map(|(feed, _)| *feed).collect()
    }

    /// Give the article rows the feeds that have an unread article.
    pub(crate) fn sync_unread_feeds(&self) {
        self.article_model.set_unread_feeds(self.feeds_with_unread());
    }

    /// Whether the feed of the open article has an unread article.
    fn open_feed_unread(&self) -> bool {
        let open = self.selected_article.and_then(|id| self.current_articles.iter().find(|a| a.id == id));
        open.is_some_and(|a| self.feed_unread.get(&a.feed_id).is_some_and(|&unread| unread > 0))
    }

    /// The name of the feed of the open article, or an empty text with none open.
    pub(crate) fn open_feed_name(&self) -> String {
        let open = self.selected_article.and_then(|id| self.current_articles.iter().find(|a| a.id == id));
        open.and_then(|a| self.listed_feed(a.feed_id)).map(feed_name).unwrap_or_default()
    }

    /// The link of an article of the list, or `None` with no link.
    /// An empty link counts as no link.
    fn article_link(&self, id: i64) -> Option<&str> {
        self.current_articles.iter().find(|a| a.id == id).and_then(link_of)
    }

    /// The link of an article of the list, when it passes the link check.
    pub(crate) fn article_url_to_copy(&self, id: i64) -> Option<String> {
        self.article_link(id).filter(|link| is_web_link(link)).map(String::from)
    }

    /// The feed that a source lists.
    fn listed_feed(&self, feed_id: i64) -> Option<&Feed> {
        self.source_states.iter().flat_map(|ss| &ss.folder_states).flat_map(|fs| &fs.feeds).find(|f| f.id == feed_id)
    }

    /// The feed of an article of the list, when a source lists that feed.
    fn listed_feed_of_article(&self, article_id: i64) -> Option<i64> {
        let feed_id = self.current_articles.iter().find(|a| a.id == article_id)?.feed_id;
        self.listed_feed(feed_id).map(|f| f.id)
    }

    /// Expand the folder of a feed and its source, so that the sidebar shows the feed row.
    /// The source expands only while the sidebar shows source headers.
    /// Each change is saved.
    /// Returns true when the sidebar was rebuilt, and false when nothing was collapsed.
    fn expand_to_feed(&mut self, feed_id: i64) -> bool {
        let multi_source = self.source_states.len() > 1;
        let Some((source, folder)) = self.source_states.iter().find_map(|ss| {
            let fs = ss.folder_states.iter().find(|fs| fs.feeds.iter().any(|f| f.id == feed_id))?;
            Some((&ss.source, fs))
        }) else {
            return false;
        };
        let (source_id, source_shut) = (source.id, multi_source && !source.expanded);
        let (folder_id, folder_shut) = (folder.folder.id, folder.folder.id != UNFILED_FOLDER_ID && !folder.expanded);
        let mut changed = false;
        if folder_shut {
            match self.store.set_folder_expanded(folder_id, true) {
                Ok(()) => changed = true,
                Err(e) => log::warn!("expand_to_feed: folder {folder_id}: {e}"),
            }
        }
        if source_shut {
            match self.store.set_source_expanded(source_id, true) {
                Ok(()) => changed = true,
                Err(e) => log::warn!("expand_to_feed: source {source_id}: {e}"),
            }
        }
        if changed {
            self.reload_sidebar();
        }
        changed
    }

    fn load_feed(&mut self, feed_id: i64) {
        self.selected = Selection::Feed(feed_id);
        self.close_article();
        self.unread_only = ui_state::hides_read_by_default(&self.selected);
        self.load_articles(&HashSet::new(), &[]);
    }

    fn load_folder(&mut self, source_id: i64, folder_id: i64) {
        self.selected = Selection::Folder { source_id, folder_id };
        self.close_article();
        self.unread_only = ui_state::hides_read_by_default(&self.selected);
        self.load_articles(&HashSet::new(), &[]);
    }

    fn load_source(&mut self, source_id: i64) {
        self.selected = Selection::Source(source_id);
        self.close_article();
        self.unread_only = ui_state::hides_read_by_default(&self.selected);
        self.load_articles(&HashSet::new(), &[]);
    }

    fn load_starred(&mut self) {
        self.selected = Selection::Starred;
        self.close_article();
        self.unread_only = ui_state::hides_read_by_default(&self.selected);
        self.load_articles(&HashSet::new(), &[]);
    }

    fn select_feed(&mut self, feed_id: i64) {
        self.load_feed(feed_id);
        self.save_selection();
    }

    fn select_folder(&mut self, source_id: i64, folder_id: i64) {
        self.load_folder(source_id, folder_id);
        self.save_selection();
    }

    fn select_source(&mut self, source_id: i64) {
        self.load_source(source_id);
        self.save_selection();
    }

    fn select_starred(&mut self) {
        self.load_starred();
        self.save_selection();
    }

    /// Save the keys of the selection, and clear the saved article.
    /// A key that the selection does not use gets its "none" value.
    fn save_selection(&self) {
        let (feed, folder, folder_source, source) = match self.selected {
            Selection::None | Selection::Starred => (-1, -2, -1, -1),
            Selection::Feed(id) => (id, -2, -1, -1),
            Selection::Folder { source_id, folder_id } => (-1, folder_id, source_id, -1),
            Selection::Source(id) => (-1, -2, -1, id),
        };
        let keys = [
            ("selected_feed_id", feed),
            ("selected_folder_id", folder),
            ("selected_folder_source_id", folder_source),
            ("selected_source_id", source),
            ("selected_article_id", -1),
        ];
        for (key, value) in keys {
            if let Err(e) = self.store.session_save(key, &value.to_string()) {
                log::warn!("session_save: {e}");
            }
        }
        let starred = (self.selected == Selection::Starred).to_string();
        if let Err(e) = self.store.session_save("selected_starred", &starred) {
            log::warn!("session_save: {e}");
        }
    }

    /// Delete a source.
    /// When the selection is in that source, or its header hides, clear the selection and the saved keys.
    /// With the Starred row selected, the list reloads, and the open article closes when it belongs to the source.
    /// Returns false when the store fails.
    fn remove_source(&mut self, source_id: i64) -> bool {
        self.remove_source_by(source_id, |store| store.delete_source(source_id).map(|()| true))
    }

    /// Delete a source as `remove_source` does, with `delete` for the store.
    /// `delete` returns false when it keeps the source.
    fn remove_source_by(&mut self, source_id: i64, delete: impl FnOnce(&SqliteStore) -> anyhow::Result<bool>) -> bool {
        let after = selection_after_source_removal(&self.selected, source_id, &self.source_states);
        let source_feeds: HashSet<i64> = self
            .source_states
            .iter()
            .filter(|ss| ss.source.id == source_id)
            .flat_map(|ss| &ss.folder_states)
            .flat_map(|fs| &fs.feeds)
            .map(|f| f.id)
            .collect();
        let article_removed = self.selected_article.is_some_and(|id| {
            self.current_articles.iter().any(|a| a.id == id && source_feeds.contains(&a.feed_id))
        });
        match delete(&self.store) {
            Ok(true) => {}
            Ok(false) => return false,
            Err(e) => {
                log::warn!("remove_source: {e}");
                return false;
            }
        }
        self.reload_sidebar();
        if after != self.selected {
            self.clear_selection();
            self.save_selection();
        } else if self.selected == Selection::Starred {
            self.reload_articles();
            if article_removed {
                self.close_article();
            }
        }
        true
    }

    /// Delete a feed, then fix the list and the selection.
    /// `open_article` is the article that the window shows.
    /// The saved selection keys stay as they are.
    /// Returns None when the store fails.
    fn remove_feed(&mut self, feed_id: i64, open_article: Option<i64>) -> Option<FeedRemoval> {
        let article_removed = open_article.is_some_and(|id| {
            self.current_articles.iter().any(|a| a.id == id && a.feed_id == feed_id)
        });
        // A FreshRSS sync can move the feed while its confirmation is open, and then nothing changes.
        match self.store.delete_local_feed(feed_id) {
            Ok(true) => {}
            Ok(false) => return Some(FeedRemoval::Kept),
            Err(e) => {
                log::warn!("remove_feed: {e}");
                return None;
            }
        }
        self.reload_sidebar();
        Some(match self.selected {
            Selection::Feed(id) if id == feed_id => {
                self.clear_selection();
                FeedRemoval::SelectionCleared
            }
            Selection::Folder { source_id, folder_id } if self.folder_gone(source_id, folder_id) => {
                self.clear_selection();
                FeedRemoval::SelectionCleared
            }
            Selection::Folder { .. } | Selection::Source(_) | Selection::Starred => {
                self.reload_articles();
                if article_removed {
                    self.close_article();
                    FeedRemoval::ArticleClosed
                } else {
                    FeedRemoval::Kept
                }
            }
            _ => FeedRemoval::Kept,
        })
    }

    /// Put a feed in a folder of its own source, or in "Unfiled" with `UNFILED_FOLDER_ID`.
    /// `open_article` is the article that the window shows.
    /// A collapsed target folder expands.
    /// The list reloads only when the selection is the old or the new folder of the feed.
    /// The saved selection keys stay as they are.
    /// Returns None when the store fails.
    fn move_feed(&mut self, feed_id: i64, target: i64, open_article: Option<i64>) -> Option<FeedMove> {
        let Some((source, feed)) = self
            .source_states
            .iter()
            .find_map(|ss| ss.folder_states.iter().flat_map(|fs| &fs.feeds).find(|f| f.id == feed_id).map(|f| (ss, f)))
        else {
            return Some(FeedMove::Unchanged);
        };
        let old = feed.folder_id.unwrap_or(UNFILED_FOLDER_ID);
        let target_state = source.folder_states.iter().find(|fs| fs.folder.id == target);
        if old == target || (target != UNFILED_FOLDER_ID && target_state.is_none()) {
            return Some(FeedMove::Unchanged);
        }
        let source_id = source.source.id;
        let collapsed = target != UNFILED_FOLDER_ID && target_state.is_some_and(|fs| !fs.expanded);
        let article_removed = open_article.is_some_and(|id| {
            self.current_articles.iter().any(|a| a.id == id && a.feed_id == feed_id)
        });
        let folder = (target != UNFILED_FOLDER_ID).then_some(target);
        if let Err(e) = self.store.set_feed_folder(feed_id, folder) {
            log::warn!("move_feed: {e}");
            return None;
        }
        if collapsed
            && let Err(e) = self.store.set_folder_expanded(target, true)
        {
            log::warn!("move_feed: expand folder {target}: {e}");
        }
        self.reload_sidebar();
        Some(match self.selected {
            Selection::Feed(id) if id == feed_id => FeedMove::SelectedFeedMoved,
            Selection::Folder { source_id: sel_source, folder_id }
                if sel_source == source_id && (folder_id == old || folder_id == target) =>
            {
                if self.folder_gone(sel_source, folder_id) {
                    self.clear_selection();
                    FeedMove::SelectionCleared
                } else {
                    self.reload_articles();
                    if article_removed {
                        self.close_article();
                        FeedMove::ArticleClosed
                    } else {
                        FeedMove::Kept
                    }
                }
            }
            _ => FeedMove::Kept,
        })
    }

    /// Delete a folder, whose feeds move to "Unfiled" of their source.
    /// The selection clears, with the saved keys, when it is that folder.
    /// The list reloads only when the selection is "Unfiled" of the same source.
    /// Returns None when the store fails.
    fn remove_folder(&mut self, folder_id: i64) -> Option<FolderRemoval> {
        let Some((source_id, folder)) = self.source_states.iter().find_map(|ss| {
            let fs = ss.folder_states.iter().find(|fs| fs.folder.id == folder_id)?;
            Some((ss.source.id, fs))
        }) else {
            return Some(FolderRemoval::Kept);
        };
        let folder_selected = self.selected == Selection::Folder { source_id, folder_id };
        let feed_selected = matches!(self.selected, Selection::Feed(id) if folder.feeds.iter().any(|f| f.id == id));
        if let Err(e) = self.store.delete_folder(folder_id) {
            log::warn!("remove_folder: {e}");
            return None;
        }
        self.reload_sidebar();
        if folder_selected {
            self.clear_selection();
            self.save_selection();
            return Some(FolderRemoval::SelectionCleared);
        }
        if feed_selected {
            return Some(FolderRemoval::SelectedFeedMoved);
        }
        if self.selected == (Selection::Folder { source_id, folder_id: UNFILED_FOLDER_ID }) {
            self.reload_articles();
        }
        Some(FolderRemoval::Kept)
    }

    /// The folders that the selected feed can move to, and the folder that holds it.
    /// The folder is -1 for "Unfiled".
    /// With no feed selected, there are no folders, and the folder is -2.
    pub(crate) fn move_menu(&self) -> (Vec<MoveTarget>, i32) {
        let Selection::Feed(feed_id) = self.selected else { return (Vec::new(), -2) };
        self.source_states
            .iter()
            .find_map(|ss| {
                let feed = ss.folder_states.iter().flat_map(|fs| &fs.feeds).find(|f| f.id == feed_id)?;
                Some((move_targets(ss), feed.folder_id.unwrap_or(UNFILED_FOLDER_ID) as i32))
            })
            .unwrap_or((Vec::new(), -2))
    }

    /// Select nothing, close the article, and empty the article list.
    /// The saved keys stay as they are.
    fn clear_selection(&mut self) {
        self.selected = Selection::None;
        self.unread_only = false;
        self.selection_has_articles = false;
        self.close_article();
        self.current_articles.clear();
        self.article_model.clear();
    }

    /// True when the sidebar no longer lists the folder.
    /// Only the "Unfiled" folder can vanish, when it loses its last feed.
    fn folder_gone(&self, source_id: i64, folder_id: i64) -> bool {
        folder_id == UNFILED_FOLDER_ID
            && !self
                .source_states
                .iter()
                .flat_map(|ss| &ss.folder_states)
                .any(|fs| fs.folder.id == folder_id && fs.folder.source_id == source_id)
    }

    /// Read the articles of the current selection from the DB into `article_model`.
    /// The read articles that the list holds now stay, and the filter stays as it is.
    /// The Starred list also keeps its unstarred rows.
    fn reload_articles(&mut self) {
        let starred_list = self.selected == Selection::Starred;
        let keep = self
            .current_articles
            .iter()
            .filter(|a| a.is_read || (starred_list && !a.is_starred))
            .map(|a| a.id)
            .collect();
        let unstarred: Vec<i64> = self.current_articles.iter().filter(|a| !a.is_starred).map(|a| a.id).collect();
        self.load_articles(&keep, &unstarred);
    }

    /// Show what a FreshRSS sync wrote.
    /// Each row of the list stays while its article is in the selection, read or unstarred too.
    /// A selection that is gone clears, and the saved keys stay.
    fn reload_after_sync(&mut self) {
        self.reload_sidebar();
        if self.selection_gone() {
            self.clear_selection();
            return;
        }
        let listed: Vec<i64> = self.current_articles.iter().map(|a| a.id).collect();
        // The sync can have removed any star, so the Starred list is given each of its rows.
        self.load_articles(&listed.iter().copied().collect(), &listed);
        if self.selected_article.is_some_and(|id| !self.current_articles.iter().any(|a| a.id == id)) {
            self.close_article();
        }
    }

    /// True when the sidebar data no longer holds the selected source, folder or feed.
    fn selection_gone(&self) -> bool {
        match self.selected {
            Selection::None | Selection::Starred => false,
            Selection::Source(id) => !self.source_states.iter().any(|ss| ss.source.id == id),
            Selection::Folder { source_id, folder_id } => !self
                .source_states
                .iter()
                .flat_map(|ss| &ss.folder_states)
                .any(|fs| fs.folder.id == folder_id && fs.folder.source_id == source_id),
            Selection::Feed(id) => self.listed_feed(id).is_none(),
        }
    }

    /// Load the articles of the current selection into `article_model`.
    /// While the list shows unread articles only, a read article stays when `keep` holds its id.
    /// The Starred list also holds the articles of `starred_rows` and the open article, starred or not.
    fn load_articles(&mut self, keep: &HashSet<i64>, starred_rows: &[i64]) {
        let articles = match self.selected {
            Selection::Starred => {
                let also: Vec<i64> = starred_rows.iter().copied().chain(self.selected_article).collect();
                self.store.get_starred_articles(&also)
            }
            Selection::Feed(feed_id) => self.store.get_articles_for_feed(feed_id),
            Selection::Folder { source_id, folder_id } => {
                self.store.get_articles_for_folder(folder_id, source_id)
            }
            Selection::Source(source_id) => self.store.get_articles_for_source(source_id),
            Selection::None => return,
        };
        let articles = articles
            .inspect_err(|e| log::warn!("load_articles: {e}"))
            .unwrap_or_default();
        self.selection_has_articles = !articles.is_empty();
        self.current_articles = if self.unread_only { unread_view(articles, keep) } else { articles };
        self.article_model.load(
            &self.current_articles,
            feed_names(&self.source_states),
            self.icons.clone(),
            &self.selection_feed_ids(),
            &self.dates,
        );
    }

    /// Switch between unread articles only and all articles.
    /// With the filter on, only the open article stays among the read ones.
    /// Returns false when nothing is selected.
    fn toggle_unread_filter(&mut self) -> bool {
        if self.selected == Selection::None {
            return false;
        }
        self.unread_only = !self.unread_only;
        let keep = self.selected_article.into_iter().collect();
        self.load_articles(&keep, &[]);
        true
    }

    /// The texts of the headers and the placeholders.
    pub(crate) fn pane_texts(&self) -> PaneTexts {
        let has_feeds = self.source_states.iter().flat_map(|ss| &ss.folder_states).any(|fs| !fs.feeds.is_empty());
        let (name, unread) = list_header(&self.selected, &self.source_states, &self.current_articles);
        PaneTexts {
            sidebar_detail: unread_text(sidebar_total_unread(&self.source_states, &self.feed_unread)),
            list_title: name,
            list_detail: unread.map(unread_text).unwrap_or_default(),
            sidebar_placeholder: sidebar_placeholder(has_feeds).to_string(),
            list_placeholder: list_placeholder(
                has_feeds,
                &self.selected,
                self.current_articles.len(),
                self.unread_only,
                self.selection_has_articles,
            )
            .to_string(),
        }
    }

    /// The sidebar row of a feed or folder, if the sidebar shows it.
    /// A row is named by its kind, the source that lists it, and its id.
    fn sidebar_row(&self, kind: SidebarKind, source_id: i32, id: i32) -> Option<usize> {
        self.feed_model
            .iter()
            .position(|item| item.kind == kind && item.source_id == source_id && item.id == id)
    }

    /// The source that lists a feed.
    fn feed_source_id(&self, feed_id: i32) -> Option<i32> {
        self.feed_model
            .iter()
            .find(|item| item.kind == SidebarKind::Feed && item.id == feed_id)
            .map(|item| item.source_id)
    }

    /// The sidebar row of the selected feed, folder or source.
    fn selected_row(&self) -> Option<usize> {
        match self.selected {
            Selection::None => None,
            Selection::Starred => self.sidebar_row(SidebarKind::Starred, 0, 0),
            Selection::Source(id) => self.sidebar_row(SidebarKind::Source, id as i32, id as i32),
            Selection::Folder { source_id, folder_id } => {
                self.sidebar_row(SidebarKind::Folder, source_id as i32, folder_id as i32)
            }
            Selection::Feed(id) => self
                .feed_source_id(id as i32)
                .and_then(|source_id| self.sidebar_row(SidebarKind::Feed, source_id, id as i32)),
        }
    }

    /// The next feed or folder row with another unread article, after the selected row.
    /// The unread open article does not count for its feed row and its folder row.
    /// The search wraps, and skips source rows and the Starred row.
    fn next_unread_row(&self) -> Option<usize> {
        let (feed, folder) = self.open_unread_rows();
        self.next_row_where(|item| {
            let held = match item.kind {
                SidebarKind::Feed => feed == Some((item.source_id, item.id)),
                SidebarKind::Folder => folder == Some((item.source_id, item.id)),
                _ => false,
            };
            let others = item.unread_count - i32::from(held);
            others > 0 && item.kind != SidebarKind::Source && item.kind != SidebarKind::Starred
        })
    }

    /// The feed row and the folder row that hold the open article while it is unread.
    fn open_unread_rows(&self) -> (Option<RowKey>, Option<RowKey>) {
        let open = self
            .selected_article
            .and_then(|id| self.current_articles.iter().find(|a| a.id == id))
            .filter(|a| !a.is_read);
        let Some(open) = open else { return (None, None) };
        for ss in &self.source_states {
            for fs in &ss.folder_states {
                if let Some(feed) = fs.feeds.iter().find(|f| f.id == open.feed_id) {
                    let feed_key = (feed.source_id as i32, feed.id as i32);
                    return (Some(feed_key), Some((fs.folder.source_id as i32, fs.folder.id as i32)));
                }
            }
        }
        (None, None)
    }

    /// The next row of the kind of the selection with unread articles, after the selected row.
    /// The "Unfiled" folder is a folder.
    /// The search wraps.
    /// The Starred row has none, so a jump never leaves it.
    fn next_unread_row_of_selection_kind(&self) -> Option<usize> {
        let kind = match self.selected {
            Selection::None | Selection::Starred => return None,
            Selection::Source(_) => SidebarKind::Source,
            Selection::Folder { .. } => SidebarKind::Folder,
            Selection::Feed(_) => SidebarKind::Feed,
        };
        self.next_row_where(|item| item.unread_count > 0 && item.kind == kind)
    }

    fn next_row_where(&self, wanted: impl Fn(&FeedListItem) -> bool) -> Option<usize> {
        let count = self.feed_model.row_count();
        let start = self.selected_row().map_or(0, |row| row + 1);
        (0..count)
            .map(|offset| (start + offset) % count)
            .find(|&i| self.feed_model.row_data(i).is_some_and(|item| wanted(&item)))
    }

    /// The row that J, K or an arrow key steps to from the selected row.
    /// A step that lands on a source row goes on to the next row, and may end on one.
    fn sidebar_step_target(&self, delta: i32) -> Option<FeedListItem> {
        let count = self.feed_model.row_count();
        if count == 0 {
            return None;
        }
        let mut next_idx = step(self.selected_row(), delta, count);
        while let Some(item) = self.feed_model.row_data(next_idx) {
            if item.kind != SidebarKind::Source {
                break;
            }
            let Some(candidate) =
                next_idx.checked_add_signed(delta as isize).filter(|&c| c < count)
            else {
                break;
            };
            next_idx = candidate;
        }
        self.feed_model.row_data(next_idx)
    }

    /// Mark every article of the selected feed, folder, source or the Starred row as read.
    /// The "Unfiled" folder marks the unfiled articles of its own source.
    /// The Starred row marks the articles that its list shows.
    /// Returns false when nothing is selected or the store fails.
    fn mark_all_read(&mut self) -> bool {
        let result = match self.selected {
            Selection::Feed(id) => self.store.mark_all_read_feed(id),
            Selection::Folder { folder_id, source_id } if folder_id == UNFILED_FOLDER_ID => {
                self.store.mark_all_read_unfiled_for_source(source_id)
            }
            Selection::Folder { folder_id, .. } => self.store.mark_all_read_folder(folder_id),
            Selection::Source(id) => self.store.mark_all_read_source(id),
            Selection::Starred => {
                let kept: Vec<i64> = self.current_articles.iter().filter(|a| !a.is_starred).map(|a| a.id).collect();
                self.store.mark_all_read_starred(&kept)
            }
            Selection::None => return false,
        };
        if let Err(e) = result {
            log::warn!("mark_all_read: {e}");
            return false;
        }
        // Update in-memory article list and model.
        for a in self.current_articles.iter_mut() { a.is_read = true; }
        self.article_model.mark_all_read();
        // Zero out unread counts in the sidebar.
        self.reload_sidebar();
        true
    }

    /// The ids of the feeds that the selection lists.
    fn selection_feed_ids(&self) -> HashSet<i64> {
        let feeds_of = |keep: &dyn Fn(&SourceState, &r2s2_core::model::FolderState) -> bool| -> HashSet<i64> {
            self.source_states
                .iter()
                .flat_map(|ss| ss.folder_states.iter().map(move |fs| (ss, fs)))
                .filter(|(ss, fs)| keep(ss, fs))
                .flat_map(|(_, fs)| &fs.feeds)
                .map(|f| f.id)
                .collect()
        };
        match self.selected {
            Selection::Feed(id) => HashSet::from([id]),
            Selection::Folder { source_id, folder_id } => {
                feeds_of(&|_, fs| fs.folder.id == folder_id && fs.folder.source_id == source_id)
            }
            Selection::Source(source_id) => feeds_of(&|ss, _| ss.source.id == source_id),
            Selection::Starred => listed_feed_ids(&self.source_states),
            Selection::None => HashSet::new(),
        }
    }

    fn selection_shows_feed(&self, feed_id: i64) -> bool {
        match self.selected {
            Selection::Feed(id) => id == feed_id,
            Selection::Folder { source_id, folder_id } => self
                .source_states
                .iter()
                .flat_map(|ss| &ss.folder_states)
                .filter(|fs| fs.folder.id == folder_id && fs.folder.source_id == source_id)
                .flat_map(|fs| &fs.feeds)
                .any(|f| f.id == feed_id),
            Selection::Source(source_id) => self
                .source_states
                .iter()
                .filter(|ss| ss.source.id == source_id)
                .flat_map(|ss| &ss.folder_states)
                .flat_map(|fs| &fs.feeds)
                .any(|f| f.id == feed_id),
            // A new Local article is never starred.
            Selection::Starred | Selection::None => false,
        }
    }

    /// Apply an update from the sync loop to the models on screen.
    fn apply_update(&mut self, update: UiUpdate) {
        match update {
            UiUpdate::ArticlesAdded { feed_id, .. } => {
                if self.selection_shows_feed(feed_id) {
                    self.reload_articles();
                }
            }
            UiUpdate::FeedMetaUpdated { feed_id, title, .. } => {
                for feed in self
                    .source_states
                    .iter_mut()
                    .flat_map(|ss| &mut ss.folder_states)
                    .flat_map(|fs| &mut fs.feeds)
                    .filter(|f| f.id == feed_id)
                {
                    feed.title = Some(title.clone());
                }
                self.article_model.set_feed_name(feed_id, &title);
                for i in 0..self.feed_model.row_count() {
                    if let Some(mut item) = self.feed_model.row_data(i)
                        && item.kind == SidebarKind::Feed
                        && item.id == feed_id as i32
                    {
                        item.title = title.into();
                        self.feed_model.set_row_data(i, item);
                        break;
                    }
                }
            }
            UiUpdate::UnreadCountChanged { feed_id, unread } => {
                self.set_feed_unread(feed_id, unread);
            }
            UiUpdate::SyncError { feed_id, message } => {
                log::warn!("sync error for feed {feed_id}: {message}");
            }
            UiUpdate::FeedIconUpdated { feed_id, png } => {
                match slint::Image::load_from_data(&png, Some("png")) {
                    Ok(image) => self.set_icon(feed_id, Some(image)),
                    Err(_) => log::warn!("feed {feed_id}: the new icon does not load"),
                }
            }
            UiUpdate::SourceSynced => self.reload_after_sync(),
            UiUpdate::FreshRssStatus { source_id, error } => {
                self.freshrss_error = error.map(|error| (source_id, error));
            }
            UiUpdate::SyncStarted => self.sync_running = true,
            UiUpdate::SyncDone => self.sync_running = false,
        }
    }

    fn mark_read_and_update(&mut self, article_id: i64) {
        self.set_read_and_update(article_id, true);
    }

    /// Mark the open article unread, or read when it is unread.
    /// Returns the new read state, or `None` with no open article or when the store fails.
    pub(crate) fn toggle_read(&mut self) -> Option<bool> {
        self.toggle_read_of(self.selected_article?)
    }

    /// Mark an article of the list unread, or read when it is unread.
    /// Returns the new read state, or `None` when the article is not in the list or the store fails.
    pub(crate) fn toggle_read_of(&mut self, id: i64) -> Option<bool> {
        let read = !self.current_articles.iter().find(|a| a.id == id)?.is_read;
        self.set_read_and_update(id, read).then_some(read)
    }

    /// Mark every unread article after the row of this article as read.
    /// Returns false when the article is not in the list, no unread row follows it, or the store fails.
    /// The rows stay in place, and the selection and the open article do not change.
    pub(crate) fn mark_below_read(&mut self, article_id: i64) -> bool {
        let Some(row) = self.current_articles.iter().position(|a| a.id == article_id) else { return false };
        let ids: Vec<i64> = self.current_articles[row + 1..].iter().filter(|a| !a.is_read).map(|a| a.id).collect();
        if ids.is_empty() {
            return false;
        }
        if let Err(e) = self.store.mark_read_ids(&ids) {
            log::warn!("mark_below_read: {e}");
            return false;
        }
        let mut feeds = HashSet::new();
        let mut starred = 0;
        for a in self.current_articles[row + 1..].iter_mut().filter(|a| !a.is_read) {
            a.is_read = true;
            feeds.insert(a.feed_id);
            starred += i32::from(a.is_starred);
        }
        self.article_model.set_read_many(&ids);
        let counts = feeds
            .into_iter()
            .map(|feed| (feed, self.store.unread_count_for_feed(feed).unwrap_or(0)))
            .collect();
        self.set_feed_unreads(counts);
        if starred > 0 {
            self.move_starred_unread(-starred);
        }
        true
    }

    /// Mark every article of the feed of this article as read, also those that the list does not show.
    /// Returns false when the article is not in the list or the store fails.
    /// The rows stay in place, and the selection and the open article do not change.
    pub(crate) fn mark_feed_read(&mut self, article_id: i64) -> bool {
        let Some(feed_id) = self.current_articles.iter().find(|a| a.id == article_id).map(|a| a.feed_id) else {
            return false;
        };
        if let Err(e) = self.store.mark_all_read_feed(feed_id) {
            log::warn!("mark_feed_read: {e}");
            return false;
        }
        for a in self.current_articles.iter_mut().filter(|a| a.feed_id == feed_id) {
            a.is_read = true;
        }
        self.article_model.set_feed_read(feed_id);
        match self.store.unread_count_starred() {
            Ok(unread) => self.starred_unread = unread,
            Err(e) => log::warn!("mark_feed_read: unread_count_starred: {e}"),
        }
        self.set_feed_unread(feed_id, 0);
        true
    }

    /// Save the read state of an article, then update the list, the row and the counts.
    /// Returns false when the store fails.
    fn set_read_and_update(&mut self, article_id: i64, read: bool) -> bool {
        let saved = if read { self.store.mark_read(article_id) } else { self.store.mark_unread(article_id) };
        if let Err(e) = saved {
            log::warn!("set_read: {e}");
            return false;
        }

        let mut starred_change = false;
        if let Some(a) = self.current_articles.iter_mut().find(|a| a.id == article_id) {
            starred_change = a.is_starred && a.is_read != read;
            a.is_read = read;
        }

        self.article_model.set_read(article_id, read);

        let feed_id = self
            .current_articles
            .iter()
            .find(|a| a.id == article_id)
            .map(|a| a.feed_id);
        if let Some(fid) = feed_id {
            let unread = self.store.unread_count_for_feed(fid).unwrap_or(0);
            self.set_feed_unread(fid, unread);
        }
        if starred_change {
            self.move_starred_unread(if read { -1 } else { 1 });
        }
        true
    }

    /// The stored feeds in list order: the sidebar rows from the top, then the feeds that no source lists.
    fn feeds_in_list_order(&self) -> anyhow::Result<Vec<Feed>> {
        let mut feeds = self.store.get_feeds()?;
        let rows: HashMap<i64, usize> = self
            .source_states
            .iter()
            .flat_map(|ss| &ss.folder_states)
            .flat_map(|fs| &fs.feeds)
            .enumerate()
            .map(|(row, feed)| (feed.id, row))
            .collect();
        feeds.sort_by_key(|feed| rows.get(&feed.id).copied().unwrap_or(usize::MAX));
        Ok(feeds)
    }

    /// Add the feeds of an OPML document, and ask the sync loop to fetch them.
    /// A feed that the app already has is not added, and a Local one is fetched again.
    fn import_opml(&mut self, xml: &str) {
        let Ok(feeds) = self.feeds_in_list_order().inspect_err(|e| log::error!("import_opml: get_feeds: {e}"))
        else {
            return;
        };
        // The URL of each feed that the app has, and whether the app fetches it from its site.
        let mut stored: Vec<(String, bool)> =
            feeds.into_iter().map(|f| (f.url, !self.is_freshrss(f.source_id))).collect();
        let mut added_urls: Vec<String> = Vec::new();
        for folder in r2s2_core::feed::opml::parse_opml(xml) {
            let folder_id: Option<i64> = match &folder.name {
                Some(name) => self.store.insert_folder(name).ok(),
                None => None,
            };
            for url in folder.feed_urls {
                let address = match validate_feed_url(&url) {
                    Ok(address) => address,
                    Err(e) => {
                        log::warn!("{}", import_failed_message(&url, &e));
                        continue;
                    }
                };
                if let Some((url, local)) = find_by_url(&address, &stored, |(url, _)| url.as_str()) {
                    if *local && !added_urls.contains(url) {
                        added_urls.push(url.clone());
                    }
                    continue;
                }
                match core_add_feed(&address, folder_id, &self.store) {
                    Ok(_) => {
                        stored.push((address.clone(), true));
                        added_urls.push(address);
                    }
                    Err(e) => log::warn!("{}", import_failed_message(&url, &e)),
                }
            }
        }

        // A new folder shows also with no feed to fetch.
        self.reload_sidebar();
        for url in added_urls {
            self.send_command(SyncCommand::AddFeed(url));
        }
    }

    fn send_command(&self, command: SyncCommand) {
        if self.tx_cmd.send(command).is_err() {
            log::warn!("sync loop has stopped; command dropped");
        }
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Return the folder_id to assign to a newly added feed based on current selection.
/// A selection in the FreshRSS source gives none, because the feed goes to the Local source.
fn current_folder_id(s: &AppState) -> Option<i64> {
    if s.selection_source().is_some_and(|id| s.is_freshrss(id)) {
        return None;
    }
    match s.selected {
        Selection::Folder { folder_id, .. } if folder_id != UNFILED_FOLDER_ID => Some(folder_id),
        Selection::Feed(feed_id) => s
            .source_states
            .iter()
            .flat_map(|ss| &ss.folder_states)
            .flat_map(|fs| &fs.feeds)
            .find(|f| f.id == feed_id)
            .and_then(|f| f.folder_id),
        _ => None,
    }
}

/// What the window must do after a feed is removed.
#[derive(Debug, PartialEq)]
enum FeedRemoval {
    /// The removed feed was the selection.
    SelectionCleared,
    /// The open article belonged to the removed feed.
    ArticleClosed,
    Kept,
}

/// What the window must do after a folder is removed.
#[derive(Debug, PartialEq)]
enum FolderRemoval {
    /// The removed folder was the selection.
    SelectionCleared,
    /// The selected feed was in the folder, and its row is at a new place.
    SelectedFeedMoved,
    Kept,
}

/// What the window must do after a feed moves.
#[derive(Debug, PartialEq)]
enum FeedMove {
    /// The feed is unknown, it already sits in the target, or the target is not a folder of its source.
    Unchanged,
    /// The selected feed moved, and its row is at a new place.
    SelectedFeedMoved,
    /// The selected "Unfiled" folder lost its last feed.
    SelectionCleared,
    /// The open article belonged to the moved feed, and the feed left the selected folder.
    ArticleClosed,
    Kept,
}

/// The folders of a source that a feed can move to, in sidebar order.
/// "Unfiled" comes last and is always there, also when the sidebar shows no row for it.
fn move_targets(source: &SourceState) -> Vec<MoveTarget> {
    source
        .folder_states
        .iter()
        .filter(|fs| fs.folder.id != UNFILED_FOLDER_ID)
        .map(|fs| MoveTarget { id: fs.folder.id as i32, title: fs.folder.name.as_str().into() })
        .chain([MoveTarget { id: UNFILED_FOLDER_ID as i32, title: "Unfiled".into() }])
        .collect()
}

/// The selection after a source is removed.
/// `source_states` are the states from before the removal.
/// The selection clears when it is that source, or one of its folders or feeds.
/// It also clears when it is the one source that remains, because its header then hides.
fn selection_after_source_removal(
    selection: &Selection,
    removed_source: i64,
    source_states: &[SourceState],
) -> Selection {
    let in_removed_source = match *selection {
        Selection::None | Selection::Starred => false,
        Selection::Source(id) => id == removed_source,
        Selection::Folder { source_id, .. } => source_id == removed_source,
        Selection::Feed(feed_id) => source_states
            .iter()
            .filter(|ss| ss.source.id == removed_source)
            .flat_map(|ss| &ss.folder_states)
            .flat_map(|fs| &fs.feeds)
            .any(|f| f.id == feed_id),
    };
    let mut remaining = source_states.iter().filter(|ss| ss.source.id != removed_source);
    let header_hides = match (selection, remaining.next(), remaining.next()) {
        (Selection::Source(id), Some(only), None) => only.source.id == *id,
        _ => false,
    };
    if in_removed_source || header_hides {
        Selection::None
    } else {
        selection.clone()
    }
}

/// The saved selection keys, as numbers.
/// A key that is missing holds its none value.
#[derive(Debug, PartialEq)]
struct SavedSelection {
    feed: i32,
    folder: i32,
    folder_source: i32,
    source: i32,
    article: i32,
    starred: bool,
}

impl SavedSelection {
    const NONE: Self =
        Self { feed: -1, folder: -2, folder_source: -1, source: -1, article: -1, starred: false };

    fn load(store: &SqliteStore) -> anyhow::Result<Self> {
        let number = |key, none| -> anyhow::Result<i32> {
            Ok(store.session_load(key)?.and_then(|s| s.parse().ok()).unwrap_or(none))
        };
        Ok(Self {
            feed: number("selected_feed_id", Self::NONE.feed)?,
            folder: number("selected_folder_id", Self::NONE.folder)?,
            folder_source: number("selected_folder_source_id", Self::NONE.folder_source)?,
            source: number("selected_source_id", Self::NONE.source)?,
            article: number("selected_article_id", Self::NONE.article)?,
            starred: store.session_load("selected_starred")?.as_deref() == Some("true"),
        })
    }
}

/// The selection to restore at start.
/// The first key that is set decides, in the order feed, folder, source, Starred row.
/// When its target is gone, or is a source with a hidden header, nothing is restored.
fn restore_selection(saved: &SavedSelection, source_states: &[SourceState]) -> Selection {
    let folders = || source_states.iter().flat_map(|ss| &ss.folder_states).map(|fs| &fs.folder);
    if saved.feed >= 0 {
        let id = i64::from(saved.feed);
        let mut feeds = source_states.iter().flat_map(|ss| &ss.folder_states).flat_map(|fs| &fs.feeds);
        return if feeds.any(|f| f.id == id) { Selection::Feed(id) } else { Selection::None };
    }
    if saved.folder >= UNFILED_FOLDER_ID as i32 {
        let folder_id = i64::from(saved.folder);
        let source_id = if folder_id == UNFILED_FOLDER_ID {
            if saved.folder_source < 0 { LOCAL_SOURCE_ID } else { i64::from(saved.folder_source) }
        } else {
            match folders().find(|f| f.id == folder_id) {
                Some(folder) => folder.source_id,
                None => return Selection::None,
            }
        };
        let listed = folders().any(|f| f.id == folder_id && f.source_id == source_id);
        return if listed { Selection::Folder { source_id, folder_id } } else { Selection::None };
    }
    if saved.source >= 0 {
        let id = i64::from(saved.source);
        let shown = source_states.len() > 1 && source_states.iter().any(|ss| ss.source.id == id);
        return if shown { Selection::Source(id) } else { Selection::None };
    }
    if saved.starred {
        return Selection::Starred;
    }
    Selection::None
}

/// Select the saved selection through the window callbacks, and open the saved article without marking it read.
/// When nothing is selected, or the Starred row is, the saved article is not restored.
fn restore_saved_selection(state: &RefCell<AppState>, window: &AppWindow, saved: &SavedSelection) {
    let selection = restore_selection(saved, &state.borrow().source_states);
    match selection {
        Selection::None => return,
        Selection::Feed(id) => window.invoke_feed_selected(id as i32),
        Selection::Folder { source_id, folder_id } => {
            window.invoke_folder_selected(source_id as i32, folder_id as i32)
        }
        Selection::Source(id) => window.invoke_source_selected(id as i32),
        Selection::Starred => {
            window.invoke_starred_selected();
            return;
        }
    }
    if saved.article >= 0 {
        state.borrow_mut().load_articles(&HashSet::from([i64::from(saved.article)]), &[]);
        select_article_in_window(state, window, saved.article, OpenMark::Keep);
    }
}

/// Whether showing an article marks it read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OpenMark {
    Read,
    Keep,
}

/// Show an article of the list in the window, and mark it read when `mark` says so.
fn select_article_in_window(state: &RefCell<AppState>, window: &AppWindow, id: i32, mark: OpenMark) {
    let mut s = state.borrow_mut();
    let Some(row) = s.current_articles.iter().position(|a| a.id == id as i64) else { return };
    let article = s.current_articles[row].clone();
    let title: SharedString = article.title.clone().unwrap_or_default().into();
    let text = article.body.as_deref().unwrap_or_default();
    let body = s.images.open(id as i64, text, link_of(&article));
    let pub_at: SharedString = (s.dates.view)(article.published_at).into();
    s.open_article(id as i64);
    if let Err(e) = s.store.session_save("selected_article_id", &id.to_string()) {
        log::warn!("session_save: {e}");
    }
    window.set_selected_article_id(id);
    window.set_article_title(title);
    if let Some(body) = body {
        window.set_article_body(body);
    }
    window.set_article_published_at(pub_at);
    window.set_article_has_content(true);
    window.invoke_show_article_row(row as i32);
    if mark == OpenMark::Read && !article.is_read {
        s.mark_read_and_update(id as i64);
    }
    ui_state::refresh(window, &s);
}

/// Remove a feed, then show the result in the window.
fn remove_feed_in_window(state: &RefCell<AppState>, window: &AppWindow, feed_id: i32) {
    let mut s = state.borrow_mut();
    let open = window.get_selected_article_id();
    let open_article = (open >= 0).then_some(i64::from(open));
    match s.remove_feed(i64::from(feed_id), open_article) {
        Some(FeedRemoval::SelectionCleared) => show_selection(window, &s.selected),
        Some(FeedRemoval::ArticleClosed) => {
            window.set_selected_article_id(-1);
            window.set_article_has_content(false);
        }
        Some(FeedRemoval::Kept) | None => {}
    }
    window.invoke_cancel_drag();
    ui_state::refresh(window, &s);
}

/// Move a feed to a folder, then show the result in the window.
fn move_feed_in_window(state: &RefCell<AppState>, window: &AppWindow, feed_id: i32, target: i32) {
    let mut s = state.borrow_mut();
    let open = window.get_selected_article_id();
    let open_article = (open >= 0).then_some(i64::from(open));
    let moved = s.move_feed(i64::from(feed_id), i64::from(target), open_article);
    match moved {
        Some(FeedMove::SelectionCleared) => show_selection(window, &s.selected),
        Some(FeedMove::ArticleClosed) => {
            window.set_selected_article_id(-1);
            window.set_article_has_content(false);
        }
        _ => {}
    }
    window.invoke_cancel_drag();
    ui_state::refresh(window, &s);
    if moved == Some(FeedMove::SelectedFeedMoved)
        && let Some(row) = s.selected_row()
    {
        window.invoke_show_sidebar_row(row as i32);
    }
}

/// Remove a folder, then show the result in the window, and close the rename dialogs of the folder.
fn remove_folder_in_window(
    state: &RefCell<AppState>,
    window: &AppWindow,
    renames: &RenameDialogHolder,
    folder_id: i32,
) {
    let mut s = state.borrow_mut();
    let removed = s.remove_folder(i64::from(folder_id));
    if removed.is_some() {
        close_rename_dialogs(renames, i64::from(folder_id));
    }
    if removed == Some(FolderRemoval::SelectionCleared) {
        show_selection(window, &s.selected);
    }
    window.invoke_cancel_drag();
    ui_state::refresh(window, &s);
    if removed == Some(FolderRemoval::SelectedFeedMoved)
        && let Some(row) = s.selected_row()
    {
        window.invoke_show_sidebar_row(row as i32);
    }
}

/// Remove a source, then show the selection in the window when it cleared.
fn remove_source_in_window(state: &RefCell<AppState>, window: &AppWindow, source_id: i32) {
    let source_id = i64::from(source_id);
    remove_source_in_window_by(state, window, |s| s.remove_source(source_id));
}

/// As `remove_source_in_window`, with `remove` for the removal.
/// Returns false when the source stays.
fn remove_source_in_window_by(
    state: &RefCell<AppState>,
    window: &AppWindow,
    remove: impl FnOnce(&mut AppState) -> bool,
) -> bool {
    let mut s = state.borrow_mut();
    let before = s.selected.clone();
    let open_before = s.selected_article;
    let removed = remove(&mut s);
    if removed {
        if s.selected != before {
            show_selection(window, &s.selected);
        } else if open_before.is_some() && s.selected_article.is_none() {
            window.set_selected_article_id(-1);
            window.set_article_has_content(false);
        }
        window.invoke_cancel_drag();
        ui_state::refresh(window, &s);
    }
    removed
}

/// Connect the Edit item that moves the selected feed, and the context menu entry that moves its own row.
fn connect_move_feed(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_move_feed({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |feed_id, target| {
            if let Some(win) = window_weak.upgrade() {
                move_feed_in_window(&state, &win, feed_id, target);
            }
        }
    });
    window.on_move_selected_feed({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |target| {
            let selected = state.borrow().selected.clone();
            if let (Selection::Feed(id), Some(win)) = (selected, window_weak.upgrade()) {
                move_feed_in_window(&state, &win, id as i32, target);
            }
        }
    });
}

/// Add a feed by its URL in the folder of the selection, and ask the sync loop to fetch it.
/// A feed that the app already has under this or a near URL is not added, and keeps its stored URL.
/// Then select the feed, as a click on its row does.
/// A FreshRSS feed is only selected, because the app never fetches it from its site.
/// An empty URL does nothing.
fn add_feed_in_window(state: &RefCell<AppState>, window: &AppWindow, url: &str) {
    if url.is_empty() {
        return;
    }
    let listed_id = {
        let mut s = state.borrow_mut();
        let folder_id = current_folder_id(&s);
        let added = validate_feed_url(url).and_then(|address| {
            let feeds = s.feeds_in_list_order()?;
            match find_by_url(&address, &feeds, |feed| feed.url.as_str()) {
                Some(feed) => Ok((feed.id, feed.url.clone())),
                None => core_add_feed(&address, folder_id, &s.store).map(|id| (id, address)),
            }
        });
        match added {
            Ok((id, stored_url)) => {
                s.reload_sidebar();
                let source = s.listed_feed(id).map(|f| f.source_id);
                let listed = source.is_some();
                if listed {
                    s.expand_to_feed(id);
                }
                window.invoke_cancel_drag();
                if !source.is_some_and(|source| s.is_freshrss(source)) {
                    s.send_command(SyncCommand::AddFeed(stored_url));
                }
                ui_state::refresh(window, &s);
                listed.then_some(id)
            }
            Err(e) => {
                log::warn!("add_feed: {e}");
                None
            }
        }
    };
    if let Some(id) = listed_id {
        window.invoke_select_feed_from_menu(id as i32);
    }
}

/// Add the feeds of an OPML document, then show them in the window.
fn import_opml_in_window(state: &RefCell<AppState>, window: &AppWindow, xml: &str) {
    let mut s = state.borrow_mut();
    s.import_opml(xml);
    window.invoke_cancel_drag();
    ui_state::refresh(window, &s);
}

/// Write a file through a temporary file in its folder.
/// A failure leaves a file that was there before as it was.
fn replace_file(path: &Path, contents: &str) -> io::Result<()> {
    let nanos = Utc::now().timestamp_nanos_opt().unwrap_or_default();
    let temporary = path.with_file_name(format!(".r2s2-{}-{nanos}.tmp", std::process::id()));
    let mut file = std::fs::File::create_new(&temporary)?;
    let written = copy_permissions(path, &file)
        .and_then(|()| file.write_all(contents.as_bytes()))
        .and_then(|()| file.sync_all())
        .and_then(|()| std::fs::rename(&temporary, path));
    if written.is_err()
        && let Err(e) = std::fs::remove_file(&temporary)
    {
        log::warn!("replace_file: remove the temporary file: {e}");
    }
    written
}

/// Give `file` the permissions of the file at `path`, if there is one.
fn copy_permissions(path: &Path, file: &std::fs::File) -> io::Result<()> {
    match std::fs::metadata(path) {
        Ok(old) => file.set_permissions(old.permissions()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Write the Local feeds to an OPML file.
fn export_opml(store: &SqliteStore, path: &Path) -> anyhow::Result<()> {
    let xml = write_opml(&store.get_folders()?, &store.get_feeds()?);
    Ok(replace_file(path, &xml)?)
}

type MessageDialogHolder = Rc<RefCell<Option<MessageDialog>>>;

/// Export to the chosen file, and show a dialog when that fails.
fn export_opml_in_window(state: &RefCell<AppState>, window: &AppWindow, holder: &MessageDialogHolder, path: &Path) {
    let Err(e) = export_opml(&state.borrow().store, path) else { return };
    log::warn!("export_opml: {e:#}");
    let Ok(dialog) = MessageDialog::new() else { return };
    dialog.set_heading("R2S2 could not save the OPML file.".into());
    dialog.set_detail(format!("{e:#}").into());
    dialog.show().ok();
    center_dialog_on_parent(window, &dialog, 380.0, 150.0);
    if let Some(old) = holder.borrow_mut().replace(dialog) {
        old.hide().ok();
    }
}

// ── FreshRSS sign-in ─────────────────────────────────────────────────────────

const NOT_A_WEB_ADDRESS: &str = "This is not a web address. Enter an address such as https://rss.example.com.";

/// The dialog that a sign-in runs from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SignInKind {
    AddAccount,
    ApiPassword,
}

/// The error text of a failed sign-in, and the field of the Add dialog that it is about.
fn sign_in_error(error: FreshRssError, kind: SignInKind) -> (String, ErrorField) {
    let add = kind == SignInKind::AddAccount;
    let (text, field) = match error {
        FreshRssError::SignInRefused if add => {
            ("Sign-in failed. Check the user and the API password.", ErrorField::Password)
        }
        FreshRssError::SignInRefused => ("Sign-in failed. Check the API password.", ErrorField::Password),
        FreshRssError::Unreachable if add => {
            ("R2S2 cannot reach the server. Check the address and your connection.", ErrorField::Url)
        }
        FreshRssError::Unreachable => ("R2S2 cannot reach the server. Check your connection.", ErrorField::Url),
        // A sign-in reads no feed list.
        FreshRssError::NotFreshRss | FreshRssError::EmptyFeedList => (
            "No FreshRSS API answers at this address. Check the address, and that FreshRSS allows API access.",
            ErrorField::Url,
        ),
        FreshRssError::Certificate => {
            ("R2S2 cannot trust the certificate of this server, so it did not sign in.", ErrorField::Url)
        }
        FreshRssError::ServerStatus(503) => (
            "The server answered with error 503. Check that FreshRSS allows API access.",
            ErrorField::SignIn,
        ),
        FreshRssError::ServerStatus(code) => {
            let name = status_name(code).map(|name| format!(" ({name})")).unwrap_or_default();
            return (format!("The server answered with error {code}{name}. Try again later."), ErrorField::SignIn);
        }
    };
    (text.to_string(), field)
}

/// The texts of the sidebar panel after a failed FreshRSS sync.
fn sync_message(error: FreshRssError) -> SyncMessage {
    let message = |heading: &str, detail: &str, sentence: &str| SyncMessage {
        heading: heading.into(),
        detail: detail.into(),
        sentence: sentence.into(),
        sign_in: false,
    };
    match error {
        FreshRssError::SignInRefused => SyncMessage {
            sign_in: true,
            ..message(
                "Sign-in failed",
                "Use File > Enter API Password. Your marks wait.",
                "Sign-in failed. Choose File > Enter API Password. Your marks wait until then.",
            )
        },
        FreshRssError::Unreachable => message(
            "Server unreachable",
            "Your marks wait for the next sync.",
            "R2S2 cannot reach the server. Your marks wait for the next sync.",
        ),
        FreshRssError::Certificate => message(
            "Server unreachable",
            "The certificate is not trusted. Your marks wait for the next sync.",
            "R2S2 cannot trust the server certificate. Your marks wait for the next sync.",
        ),
        FreshRssError::NotFreshRss => message(
            "Server error",
            "No FreshRSS API answers. Check that FreshRSS allows API access. Your marks wait.",
            "No FreshRSS API answers. Check that FreshRSS allows API access. Your marks wait for the next sync.",
        ),
        FreshRssError::ServerStatus(503) => message(
            "Server error",
            "The server answered with error 503. Check that FreshRSS allows API access. Your marks wait.",
            "The server answered with error 503. Check that FreshRSS allows API access. Your marks wait for the next sync.",
        ),
        FreshRssError::ServerStatus(code) => message(
            "Server error",
            &format!("Error {code}. Your marks wait for the next sync."),
            &format!("The server answered with error {code}. Your marks wait for the next sync."),
        ),
        FreshRssError::EmptyFeedList => message(
            "Server error",
            "The server sent no feeds. R2S2 keeps your feeds.",
            "The server sent no feeds. R2S2 keeps your feeds.",
        ),
    }
}

/// The open sign-in dialog.
enum SignInDialog {
    /// With the address and the user of the sign-in that runs.
    Add(AddAccountDialog, Option<(String, String)>),
    /// With the source that it signs in again.
    Password(ApiPasswordDialog, i64),
}

impl SignInDialog {
    /// Clear the password, hide the dialog and drop it.
    fn close(self) {
        let hidden = match &self {
            Self::Add(dialog, _) => {
                dialog.set_password(SharedString::new());
                dialog.hide()
            }
            Self::Password(dialog, _) => {
                dialog.set_password(SharedString::new());
                dialog.hide()
            }
        };
        if let Err(e) = hidden {
            log::warn!("hide the sign-in dialog: {e}");
        }
    }
}

/// The sign-in dialog, and the sign-in that it waits for.
struct SignIns {
    tx: tmpsc::UnboundedSender<AccountCommand>,
    /// The number of the last sign-in or cancel.
    /// Only a result with this number counts, so a late one saves nothing.
    generation: Cell<u64>,
    dialog: RefCell<Option<SignInDialog>>,
}

impl SignIns {
    fn send(&self, command: AccountCommand) {
        if self.tx.send(command).is_err() {
            log::warn!("account thread has stopped; command dropped");
        }
    }

    /// Stop the sign-in that runs, so that its result saves nothing.
    fn cancel(&self) {
        self.generation.set(self.generation.get() + 1);
        self.send(AccountCommand::Cancel);
    }

    fn start(&self, server_url: String, username: String, password: String) {
        self.generation.set(self.generation.get() + 1);
        let generation = self.generation.get();
        self.send(AccountCommand::SignIn { generation, server_url, username, password });
    }

    /// Show a new dialog in place of the old one, and stop the sign-in of the old one.
    fn replace(&self, dialog: SignInDialog) {
        self.cancel();
        let old = self.dialog.borrow_mut().replace(dialog);
        if let Some(old) = old {
            old.close();
        }
    }

    /// Close the open dialog, so that no password stays in memory.
    /// The caller holds no borrow of `dialog`.
    fn close(&self) {
        let old = self.dialog.borrow_mut().take();
        if let Some(old) = old {
            old.close();
        }
    }

    /// Sign in to the address that the Add dialog holds.
    fn submit_account(&self, typed: &str, username: &str, password: &str) {
        let mut open = self.dialog.borrow_mut();
        let Some(SignInDialog::Add(dialog, running)) = open.as_mut() else { return };
        let Some(address) = web_address(typed) else {
            dialog.invoke_show_error(NOT_A_WEB_ADDRESS.into(), ErrorField::Url);
            return;
        };
        dialog.invoke_start_check();
        *running = Some((address.clone(), username.to_string()));
        self.start(address, username.to_string(), password.to_string());
    }

    /// Sign in again with the address and the user of the account.
    fn submit_password(&self, state: &RefCell<AppState>, password: &str) {
        let open = self.dialog.borrow();
        let Some(SignInDialog::Password(dialog, source_id)) = open.as_ref() else { return };
        let account = state.borrow().account();
        let Some(account) = account.filter(|account| account.source_id == *source_id) else {
            drop(open);
            self.close();
            return;
        };
        dialog.invoke_start_check();
        self.start(account.server_url, account.username, password.to_string());
    }
}

impl AppState {
    fn account(&self) -> Option<FreshRssAccount> {
        self.store
            .get_freshrss_account()
            .inspect_err(|e| log::warn!("get_freshrss_account: {e}"))
            .ok()
            .flatten()
    }
}

/// Save a sign-in that the open dialog waits for, or show why it failed.
fn apply_sign_in(state: &RefCell<AppState>, window: &AppWindow, sign_ins: &SignIns, done: SignInResult) {
    if done.generation != sign_ins.generation.get() {
        return;
    }
    let open = sign_ins.dialog.borrow();
    match open.as_ref() {
        Some(SignInDialog::Add(dialog, Some((address, username)))) => {
            let token = match done.result {
                Ok(token) => token,
                Err(e) => {
                    let (text, field) = sign_in_error(e, SignInKind::AddAccount);
                    dialog.invoke_show_error(text.into(), field);
                    return;
                }
            };
            let mut s = state.borrow_mut();
            if let Err(e) = s.store.add_freshrss_account(address, username, &token) {
                log::warn!("add_freshrss_account: {e:#}");
                dialog.invoke_show_error(format!("R2S2 could not save the account: {e:#}").into(), ErrorField::SignIn);
                return;
            }
            s.reload_sidebar();
            window.invoke_cancel_drag();
            ui_state::refresh(window, &s);
            s.send_command(SyncCommand::SyncFreshRss);
            drop(open);
            sign_ins.close();
        }
        Some(SignInDialog::Password(dialog, source_id)) => match done.result {
            Ok(token) => {
                let saved = state.borrow().store.set_freshrss_token(*source_id, &token);
                match saved {
                    // With the account gone, there is nothing to save.
                    Ok(saved) => {
                        if saved {
                            state.borrow().send_command(SyncCommand::SyncFreshRss);
                        }
                        drop(open);
                        sign_ins.close();
                    }
                    Err(e) => {
                        log::warn!("set_freshrss_token: {e:#}");
                        dialog.invoke_show_error(format!("R2S2 could not save the account: {e:#}").into());
                    }
                }
            }
            Err(e) => dialog.invoke_show_error(sign_in_error(e, SignInKind::ApiPassword).0.into()),
        },
        Some(SignInDialog::Add(_, None)) | None => {}
    }
}

/// Open the Add FreshRSS Account dialog.
fn open_add_account(state: &Rc<RefCell<AppState>>, window: &AppWindow, sign_ins: &Rc<SignIns>) {
    if state.borrow().account().is_some() {
        return;
    }
    let Ok(dialog) = AddAccountDialog::new() else { return };
    dialog.on_is_plain_http(|typed| is_plain_http(&typed));
    dialog.on_sign_in({
        let sign_ins = Rc::downgrade(sign_ins);
        move |address, username, password| {
            if let Some(sign_ins) = sign_ins.upgrade() {
                sign_ins.submit_account(&address, &username, &password);
            }
        }
    });
    dialog.on_cancelled(cancel_callback(sign_ins));
    dialog.window().on_close_requested({
        let mut cancel = cancel_callback(sign_ins);
        move || {
            cancel();
            slint::CloseRequestResponse::HideWindow
        }
    });
    dialog.show().ok();
    center_dialog_on_parent(window, &dialog, 440.0, 300.0);
    sign_ins.replace(SignInDialog::Add(dialog, None));
}

/// Open the Enter API Password dialog of the account.
fn open_api_password(state: &Rc<RefCell<AppState>>, window: &AppWindow, sign_ins: &Rc<SignIns>) {
    let Some(account) = state.borrow().account() else { return };
    let Ok(dialog) = ApiPasswordDialog::new() else { return };
    dialog.set_plain_http(is_plain_http(&account.server_url));
    dialog.set_server_url(account.server_url.into());
    dialog.set_user(account.username.into());
    dialog.on_sign_in({
        let state = state.clone();
        let sign_ins = Rc::downgrade(sign_ins);
        move |password| {
            if let Some(sign_ins) = sign_ins.upgrade() {
                sign_ins.submit_password(&state, &password);
            }
        }
    });
    dialog.on_cancelled(cancel_callback(sign_ins));
    dialog.window().on_close_requested({
        let mut cancel = cancel_callback(sign_ins);
        move || {
            cancel();
            slint::CloseRequestResponse::HideWindow
        }
    });
    dialog.show().ok();
    center_dialog_on_parent(window, &dialog, 440.0, 180.0);
    sign_ins.replace(SignInDialog::Password(dialog, account.source_id));
}

/// What Cancel, Escape and the close button of a sign-in dialog do.
fn cancel_callback(sign_ins: &Rc<SignIns>) -> impl FnMut() + 'static {
    let sign_ins = Rc::downgrade(sign_ins);
    move || {
        if let Some(sign_ins) = sign_ins.upgrade() {
            sign_ins.cancel();
            sign_ins.close();
        }
    }
}

/// Whether an address is not encrypted.
fn is_plain_http(typed: &str) -> bool {
    typed.trim_start().get(..7).is_some_and(|scheme| scheme.eq_ignore_ascii_case("http://"))
}

/// Connect the two sign-in items of the File menu and of the FreshRSS header.
/// The callbacks keep the returned handle alive.
fn connect_sign_in(
    window: &AppWindow,
    state: &Rc<RefCell<AppState>>,
    tx: tmpsc::UnboundedSender<AccountCommand>,
) -> Rc<SignIns> {
    let sign_ins = Rc::new(SignIns { tx, generation: Cell::new(0), dialog: RefCell::new(None) });
    window.on_add_freshrss_account({
        let state = state.clone();
        let sign_ins = sign_ins.clone();
        let window_weak = window.as_weak();
        move || {
            if let Some(win) = window_weak.upgrade() {
                open_add_account(&state, &win, &sign_ins);
            }
        }
    });
    window.on_enter_api_password({
        let state = state.clone();
        let sign_ins = sign_ins.clone();
        let window_weak = window.as_weak();
        move || {
            if let Some(win) = window_weak.upgrade() {
                open_api_password(&state, &win, &sign_ins);
            }
        }
    });
    sign_ins
}

/// What a removal dialog removes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RemovalKind {
    Feed,
    Source,
    Folder,
}

/// What goes with a removal, as the dialog says it.
#[derive(Clone, Copy, Debug)]
enum RemovalLoss {
    Feed { starred: i64 },
    Source { starred: i64 },
    Folder { has_feeds: bool },
}

/// The title, the subject and the detail of the dialog that asks before a removal.
fn removal_text(loss: RemovalLoss, name: &str) -> (String, String, String) {
    let starred_line = |starred| match starred {
        ..=0 => String::new(),
        1 => "1 starred article goes with it. ".to_string(),
        n => format!("{n} starred articles go with it. "),
    };
    let (title, noun, goes) = match loss {
        RemovalLoss::Feed { starred } => {
            ("Remove Feed", "feed", format!("Its articles are removed with it. {}", starred_line(starred)))
        }
        RemovalLoss::Source { starred } => (
            "Remove Source",
            "source",
            format!("Its feeds, its folders and their articles are removed with it. {}", starred_line(starred)),
        ),
        RemovalLoss::Folder { has_feeds } => {
            let feeds = if has_feeds { "Its feeds move to Unfiled. " } else { "It has no feeds. " };
            ("Remove Folder", "folder", feeds.to_string())
        }
    };
    let subject = format!("Remove the {noun} “{name}”?");
    let detail = format!("{goes}This removes it from R2S2 only.");
    (title.to_string(), subject, detail)
}

/// The count of starred articles that a removal dialog shows, or 0 when the store fails.
fn starred_or_zero(count: anyhow::Result<i64>) -> i64 {
    count.unwrap_or_else(|e| {
        log::warn!("starred count for the remove dialog: {e}");
        0
    })
}

impl AppState {
    /// The name that the dialog shows, or `None` when there is nothing to remove.
    /// The "Unfiled" folders and the FreshRSS folders cannot be removed.
    fn removal_target(&self, kind: RemovalKind, id: i64) -> Option<String> {
        match kind {
            RemovalKind::Source => self
                .source_states
                .iter()
                .find(|ss| ss.source.id == id)
                .map(|ss| ss.source.name.clone()),
            RemovalKind::Feed => self.source_states.iter().find_map(|ss| {
                ss.folder_states
                    .iter()
                    .flat_map(|fs| &fs.feeds)
                    .find(|f| f.id == id)
                    .map(|f| f.title.clone().unwrap_or_else(|| f.url.clone()))
            }),
            RemovalKind::Folder => self
                .source_states
                .iter()
                .filter(|ss| ss.source.kind != SourceKind::FreshRss)
                .flat_map(|ss| &ss.folder_states)
                .find(|fs| fs.folder.id == id && id != UNFILED_FOLDER_ID)
                .map(|fs| fs.folder.name.clone()),
        }
    }

    fn folder_has_feeds(&self, folder_id: i64) -> bool {
        self.source_states
            .iter()
            .flat_map(|ss| &ss.folder_states)
            .any(|fs| fs.folder.id == folder_id && !fs.feeds.is_empty())
    }
}

type RemovalDialogHolder = Rc<RefCell<Option<ConfirmRemoveDialog>>>;

/// Give each answer of a send to the removal.
/// The caller runs the future on the event loop.
fn connect_marks_sent(
    window: &AppWindow,
    state: &Rc<RefCell<AppState>>,
    removal: &Rc<AccountRemoval>,
    mut answers: tmpsc::UnboundedReceiver<MarksSent>,
) -> impl Future<Output = ()> + 'static {
    let window_weak = window.as_weak();
    let state = state.clone();
    let removal = removal.clone();
    async move {
        while let Some(answer) = answers.recv().await {
            if let Some(window) = window_weak.upgrade() {
                removal.apply_sent(&state, &window, answer);
            }
        }
    }
}

/// The longest time of the whole send before a Remove Source.
const SEND_LIMIT: Duration = Duration::from_secs(10);

/// A pending mark, as the article and whether it is the star.
type MarkKey = (i64, bool);

fn mark_key(mark: Mark, article_id: i64) -> MarkKey {
    (article_id, matches!(mark, Mark::Starred(_)))
}

fn counted_marks(count: usize) -> String {
    if count == 1 { "1 mark".to_string() } else { format!("{count} marks") }
}

/// The line of the confirmation, empty with no pending mark.
fn pending_line(count: usize) -> String {
    match count {
        0 => String::new(),
        1 => "1 mark is not sent yet. R2S2 tries to send it first. If it cannot, the mark is lost.".to_string(),
        n => format!("{n} marks are not sent yet. R2S2 tries to send them first. Marks that it cannot send are lost."),
    }
}

/// The send before a Remove Source.
struct MarkSend {
    /// The marks that were pending at its start.
    first: HashSet<MarkKey>,
    /// Each mark that it saw.
    seen: HashSet<MarkKey>,
    /// The marks that the server took.
    sent: HashSet<MarkKey>,
    /// The change and the articles of the request that runs.
    batch: Option<(Mark, Vec<i64>)>,
}

impl MarkSend {
    /// The progress line, which counts the marks of the start until only later ones are left.
    fn progress(&self, pending: &HashSet<MarkKey>) -> String {
        if pending.iter().any(|key| self.first.contains(key) && !self.sent.contains(key)) {
            return format!("Sending {}…", counted_marks(self.first.len()));
        }
        match pending.len() {
            1 => "Sending 1 more mark…".to_string(),
            n => format!("Sending {n} more marks…"),
        }
    }
}

/// The heading of a failed send, with the marks that are left out of all that it had.
fn failed_heading(left: usize, total: usize) -> String {
    let were = if left == 1 { "was" } else { "were" };
    if left == total {
        format!("{} {were} not sent", counted_marks(left))
    } else {
        format!("{left} of {total} marks {were} not sent")
    }
}

/// Why a send failed. `None` is the time limit.
fn send_failure(error: Option<FreshRssError>) -> String {
    match error {
        None => format!("The send did not finish in {} seconds.", SEND_LIMIT.as_secs()),
        Some(FreshRssError::SignInRefused) => "The server refused the sign-in.".to_string(),
        Some(FreshRssError::Unreachable) => "R2S2 could not reach the server.".to_string(),
        Some(FreshRssError::ServerStatus(code)) => format!("The server answered with error {code}."),
        Some(FreshRssError::Certificate) => "R2S2 cannot trust the certificate of the server.".to_string(),
        // A send reads no feed list.
        Some(FreshRssError::NotFreshRss | FreshRssError::EmptyFeedList) => {
            "The server did not answer as FreshRSS.".to_string()
        }
    }
}

struct OpenRemoval {
    dialog: RemoveAccountDialog,
    source_id: i64,
    send: Option<MarkSend>,
}

/// The dialog that removes the FreshRSS source, and its send of the pending marks.
struct AccountRemoval {
    commands: tmpsc::UnboundedSender<AccountCommand>,
    replies: tmpsc::UnboundedSender<MarksSent>,
    /// The number of the last send or stop.
    /// Only an answer with this number counts.
    generation: Cell<u64>,
    open: RefCell<Option<OpenRemoval>>,
    /// The dialog of each failed send.
    /// They are apart from `open`, so that no other removal closes them.
    reports: RefCell<Vec<RemoveAccountDialog>>,
    time_limit: slint::Timer,
}

impl AccountRemoval {
    fn new(
        commands: tmpsc::UnboundedSender<AccountCommand>,
        replies: tmpsc::UnboundedSender<MarksSent>,
    ) -> Rc<Self> {
        Rc::new(Self {
            commands,
            replies,
            generation: Cell::new(0),
            open: RefCell::new(None),
            reports: RefCell::default(),
            time_limit: slint::Timer::default(),
        })
    }

    fn command(&self, command: AccountCommand) {
        if self.commands.send(command).is_err() {
            log::warn!("account thread has stopped; command dropped");
        }
    }

    /// Show the confirmation for the FreshRSS source.
    fn open(self: &Rc<Self>, state: &Rc<RefCell<AppState>>, window: &AppWindow, source_id: i64) {
        let Ok(dialog) = RemoveAccountDialog::new() else { return };
        {
            let s = state.borrow();
            let Some(name) = s.removal_target(RemovalKind::Source, source_id) else { return };
            // Set before the reads, so that it covers what the dialog counts.
            if let Err(e) = s.store.set_removing(source_id, true) {
                log::warn!("set_removing: {e:#}");
            }
            let starred = starred_or_zero(s.store.starred_count_for_source(source_id));
            let pending = s.store.pending_marks().map_or_else(
                |e| {
                    log::warn!("pending_marks: {e:#}");
                    0
                },
                |marks| marks.len(),
            );
            let (_, subject, detail) = removal_text(RemovalLoss::Source { starred }, &name);
            dialog.set_subject(subject.into());
            dialog.set_detail(detail.into());
            dialog.set_pending(pending_line(pending).into());
        }
        let on_window = |run: fn(&Rc<Self>, &Rc<RefCell<AppState>>, &AppWindow)| {
            let removal = Rc::downgrade(self);
            let state = Rc::downgrade(state);
            let window = window.as_weak();
            move || {
                if let (Some(removal), Some(state), Some(window)) = (removal.upgrade(), state.upgrade(), window.upgrade()) {
                    run(&removal, &state, &window);
                }
            }
        };
        dialog.on_remove(on_window(Self::delete_or_send));
        dialog.on_dismissed(on_window(Self::dismiss));
        dialog.window().on_close_requested({
            let dismiss = on_window(Self::dismiss);
            move || {
                dismiss();
                slint::CloseRequestResponse::HideWindow
            }
        });
        dialog.show().ok();
        center_dialog_on_parent(window, &dialog, 400.0, 190.0);
        *self.open.borrow_mut() = Some(OpenRemoval { dialog, source_id, send: None });
    }

    /// Delete the source if no mark is pending, and else send the next pending marks.
    fn delete_or_send(self: &Rc<Self>, state: &Rc<RefCell<AppState>>, window: &AppWindow) {
        let Some(source_id) = self.open.borrow().as_ref().map(|open| open.source_id) else { return };
        let mut marks = Vec::new();
        let removed = remove_source_in_window_by(state, window, |s| {
            s.remove_source_by(source_id, |store| {
                marks = store.delete_source_unless_pending(source_id)?;
                Ok(marks.is_empty())
            })
        });
        let account = state.borrow().account();
        // With no mark, a source that stays is a store error.
        let (false, Some(account), Some(batch)) = (removed, account, mark_batches(&marks).next()) else {
            self.dismiss(state, window);
            return;
        };
        let pending: HashSet<MarkKey> = marks.iter().map(|&(mark, id, _)| mark_key(mark, id)).collect();
        {
            let mut open = self.open.borrow_mut();
            let Some(open) = open.as_mut() else { return };
            let starts = open.send.is_none();
            let send = open.send.get_or_insert_with(|| MarkSend {
                first: pending.clone(),
                seen: HashSet::new(),
                sent: HashSet::new(),
                batch: None,
            });
            send.seen.extend(&pending);
            send.batch = Some((batch.mark, batch.article_ids));
            open.dialog.set_progress(send.progress(&pending).into());
            if starts {
                self.generation.set(self.generation.get() + 1);
                open.dialog.invoke_show_step(RemoveStep::Sending);
                let removal = Rc::downgrade(self);
                let state = Rc::downgrade(state);
                let window = window.as_weak();
                self.time_limit.start(slint::TimerMode::SingleShot, SEND_LIMIT, move || {
                    if let (Some(removal), Some(state), Some(window)) =
                        (removal.upgrade(), state.upgrade(), window.upgrade())
                    {
                        removal.fail(&state, &window, None);
                    }
                });
            }
            self.command(AccountCommand::SendMarks {
                generation: self.generation.get(),
                account,
                mark: batch.mark,
                remote_ids: batch.remote_ids,
                reply: self.replies.clone(),
            });
        }
        let mut s = state.borrow_mut();
        s.removal_sending = true;
        ui_state::refresh(window, &s);
    }

    /// Take the answer to the request that runs.
    fn apply_sent(self: &Rc<Self>, state: &Rc<RefCell<AppState>>, window: &AppWindow, answer: MarksSent) {
        if answer.generation != self.generation.get() {
            return;
        }
        if let Err(e) = answer.result {
            self.fail(state, window, Some(e));
            return;
        }
        let batch = self.open.borrow_mut().as_mut().and_then(|open| {
            let send = open.send.as_mut()?;
            let (mark, ids) = send.batch.take()?;
            send.sent.extend(ids.iter().map(|&id| mark_key(mark, id)));
            Some((mark, ids))
        });
        let Some((mark, ids)) = batch else { return };
        let cleared = state.borrow().store.clear_pending_marks(mark, &ids);
        if let Err(e) = cleared {
            log::warn!("clear_pending_marks: {e:#}");
            self.dismiss(state, window);
            return;
        }
        self.delete_or_send(state, window);
    }

    /// Remove the source although marks are left, and say why they were not sent.
    /// With marks that it cannot read, the source stays.
    fn fail(self: &Rc<Self>, state: &Rc<RefCell<AppState>>, window: &AppWindow, error: Option<FreshRssError>) {
        let Some(source_id) =
            self.open.borrow().as_ref().filter(|open| open.send.is_some()).map(|open| open.source_id)
        else {
            return;
        };
        let read = state.borrow().store.pending_marks();
        let marks = match read {
            Ok(marks) => marks,
            Err(e) => {
                log::warn!("pending_marks: {e:#}");
                self.dismiss(state, window);
                return;
            }
        };
        state.borrow_mut().removal_sending = false;
        if !remove_source_in_window_by(state, window, |s| s.remove_source(source_id)) {
            self.dismiss(state, window);
            return;
        }
        let taken = self.open.borrow_mut().as_mut().and_then(|open| open.send.take());
        let Some(mut send) = taken else { return };
        self.stop();
        let left = marks.len();
        send.seen.extend(marks.iter().map(|&(mark, id, _)| mark_key(mark, id)));
        if left == 0 {
            self.dismiss(state, window);
            return;
        }
        let these = if left == 1 { "this article" } else { "these articles" };
        let Some(OpenRemoval { dialog, .. }) = self.open.borrow_mut().take() else { return };
        dialog.set_heading(failed_heading(left, send.seen.len()).into());
        dialog.set_cause(send_failure(error).into());
        dialog.set_rest(format!("The source is removed from R2S2. The server keeps the old state of {these}.").into());
        dialog.invoke_show_step(RemoveStep::Failed);
        self.keep_report(dialog);
    }

    /// Hold the dialog of a failed send, which now only closes itself.
    fn keep_report(&self, dialog: RemoveAccountDialog) {
        let weak = dialog.as_weak();
        dialog.on_dismissed(move || {
            if let Some(dialog) = weak.upgrade()
                && let Err(e) = dialog.hide()
            {
                log::warn!("hide the remove dialog: {e}");
            }
        });
        dialog.window().on_close_requested(|| slint::CloseRequestResponse::HideWindow);
        self.reports.borrow_mut().push(dialog);
    }

    /// Close each dialog of a removal, the reports of failed sends too.
    fn close(self: &Rc<Self>, state: &Rc<RefCell<AppState>>, window: &AppWindow) {
        self.dismiss(state, window);
        for report in self.reports.take() {
            if let Err(e) = report.hide() {
                log::warn!("hide the remove dialog: {e}");
            }
        }
    }

    /// Stop the request that runs and the time limit, so that no answer counts.
    fn stop(&self) {
        self.time_limit.stop();
        self.generation.set(self.generation.get() + 1);
        self.command(AccountCommand::CancelSend);
    }

    /// Close the dialog, if one is open.
    /// A send that runs stops, and the source stays.
    /// After a send that had marks taken, a source that stays is synced again.
    fn dismiss(self: &Rc<Self>, state: &Rc<RefCell<AppState>>, window: &AppWindow) {
        let Some(open) = self.open.borrow_mut().take() else { return };
        if open.send.is_some() {
            self.stop();
        }
        let mut s = state.borrow_mut();
        if let Err(e) = s.store.set_removing(open.source_id, false) {
            log::warn!("set_removing: {e:#}");
        }
        s.removal_sending = false;
        // A sync under way can have read the server before the marks arrived, and write the old state.
        let sent_marks = open.send.is_some_and(|send| !send.sent.is_empty());
        if sent_marks && s.source_states.iter().any(|ss| ss.source.id == open.source_id) {
            s.send_command(SyncCommand::SyncFreshRss);
        }
        ui_state::refresh(window, &s);
        if let Err(e) = open.dialog.hide() {
            log::warn!("hide the remove dialog: {e}");
        }
    }
}

/// Show the dialog that asks before a removal.
/// Its Remove button runs the removal.
/// The new dialog replaces an open confirmation.
/// While a send runs, there is no new dialog.
fn confirm_removal(
    state: &Rc<RefCell<AppState>>,
    window: &AppWindow,
    holder: &RemovalDialogHolder,
    account: &Rc<AccountRemoval>,
    renames: &RenameDialogHolder,
    kind: RemovalKind,
    id: i32,
) {
    if state.borrow().removal_sending {
        return;
    }
    account.dismiss(state, window);
    if kind == RemovalKind::Source && state.borrow().is_freshrss(i64::from(id)) {
        if let Some(old) = holder.borrow_mut().take() {
            old.hide().ok();
        }
        account.open(state, window, i64::from(id));
        return;
    }
    let Some(name) = state.borrow().removal_target(kind, i64::from(id)) else {
        return;
    };
    let loss = {
        let s = state.borrow();
        let id = i64::from(id);
        match kind {
            RemovalKind::Feed => RemovalLoss::Feed { starred: starred_or_zero(s.store.starred_count_for_feed(id)) },
            RemovalKind::Source => {
                RemovalLoss::Source { starred: starred_or_zero(s.store.starred_count_for_source(id)) }
            }
            RemovalKind::Folder => RemovalLoss::Folder { has_feeds: s.folder_has_feeds(id) },
        }
    };
    let Ok(dialog) = ConfirmRemoveDialog::new() else { return };
    let (title, subject, detail) = removal_text(loss, &name);
    dialog.set_heading(title.into());
    dialog.set_subject(subject.into());
    dialog.set_detail(detail.into());
    dialog.on_accepted({
        let state = state.clone();
        let renames = renames.clone();
        let window_weak = window.as_weak();
        move || {
            let Some(win) = window_weak.upgrade() else { return };
            match kind {
                RemovalKind::Feed => remove_feed_in_window(&state, &win, id),
                RemovalKind::Source => remove_source_in_window(&state, &win, id),
                RemovalKind::Folder => remove_folder_in_window(&state, &win, &renames, id),
            }
        }
    });
    dialog.show().ok();
    center_dialog_on_parent(window, &dialog, 380.0, 190.0);
    if let Some(old) = holder.borrow_mut().replace(dialog) {
        old.hide().ok();
    }
}

/// Connect the removal callbacks of the window to the confirmation dialog.
/// The callbacks keep the holder alive.
/// The returned handle lets tests reach the open dialog.
fn connect_removal(
    window: &AppWindow,
    state: &Rc<RefCell<AppState>>,
    account: &Rc<AccountRemoval>,
    renames: &RenameDialogHolder,
) -> RemovalDialogHolder {
    let holder: RemovalDialogHolder = Rc::new(RefCell::new(None));
    window.on_remove_feed({
        let state = state.clone();
        let holder = holder.clone();
        let account = account.clone();
        let renames = renames.clone();
        let window_weak = window.as_weak();
        move |feed_id| {
            if let Some(win) = window_weak.upgrade() {
                confirm_removal(&state, &win, &holder, &account, &renames, RemovalKind::Feed, feed_id);
            }
        }
    });
    window.on_remove_source({
        let state = state.clone();
        let holder = holder.clone();
        let account = account.clone();
        let renames = renames.clone();
        let window_weak = window.as_weak();
        move |source_id| {
            if let Some(win) = window_weak.upgrade() {
                confirm_removal(&state, &win, &holder, &account, &renames, RemovalKind::Source, source_id);
            }
        }
    });
    window.on_remove_selected_feed({
        let state = state.clone();
        let holder = holder.clone();
        let account = account.clone();
        let renames = renames.clone();
        let window_weak = window.as_weak();
        move || {
            let selected = state.borrow().selected.clone();
            if let (Selection::Feed(id), Some(win)) = (selected, window_weak.upgrade()) {
                confirm_removal(&state, &win, &holder, &account, &renames, RemovalKind::Feed, id as i32);
            }
        }
    });
    window.on_remove_folder({
        let state = state.clone();
        let holder = holder.clone();
        let account = account.clone();
        let renames = renames.clone();
        let window_weak = window.as_weak();
        move |folder_id| {
            if let Some(win) = window_weak.upgrade() {
                confirm_removal(&state, &win, &holder, &account, &renames, RemovalKind::Folder, folder_id);
            }
        }
    });
    window.on_remove_selected_folder({
        let state = state.clone();
        let holder = holder.clone();
        let account = account.clone();
        let renames = renames.clone();
        let window_weak = window.as_weak();
        move || {
            let selected = state.borrow().selected.clone();
            if let (Selection::Folder { folder_id, .. }, Some(win)) = (selected, window_weak.upgrade()) {
                confirm_removal(&state, &win, &holder, &account, &renames, RemovalKind::Folder, folder_id as i32);
            }
        }
    });
    window.on_remove_selected_source({
        let state = state.clone();
        let holder = holder.clone();
        let account = account.clone();
        let renames = renames.clone();
        let window_weak = window.as_weak();
        move || {
            let selected = state.borrow().selected.clone();
            match (selected, window_weak.upgrade()) {
                (Selection::Source(id), Some(win)) if id != LOCAL_SOURCE_ID => {
                    confirm_removal(&state, &win, &holder, &account, &renames, RemovalKind::Source, id as i32);
                }
                _ => {}
            }
        }
    });
    holder
}

/// Each rename dialog that can still be open, with the id of its folder.
/// A shown dialog stays open after the next one opens.
type RenameDialogHolder = Rc<RefCell<Vec<(i64, RenameFolderDialog)>>>;

fn close_rename_dialogs(holder: &RenameDialogHolder, folder_id: i64) {
    holder.borrow_mut().retain(|(id, dialog)| {
        if *id != folder_id {
            return true;
        }
        if let Err(e) = dialog.hide() {
            log::warn!("hide the rename dialog: {e}");
        }
        false
    });
}

impl AppState {
    /// The id and the name of the selected folder, unless it is the "Unfiled" folder.
    fn renamable_selected_folder(&self) -> Option<(i32, SharedString)> {
        let Selection::Folder { source_id, folder_id } = self.selected else { return None };
        if folder_id == UNFILED_FOLDER_ID {
            return None;
        }
        self.source_states
            .iter()
            .filter(|ss| ss.source.id == source_id)
            .flat_map(|ss| &ss.folder_states)
            .find(|fs| fs.folder.id == folder_id)
            .map(|fs| (folder_id as i32, fs.folder.name.clone().into()))
    }
}

/// Show the dialog that renames a folder.
fn open_rename_dialog(
    state: &Rc<RefCell<AppState>>,
    window: &AppWindow,
    holder: &RenameDialogHolder,
    folder_id: i32,
    current_name: SharedString,
) {
    let Ok(dialog) = RenameFolderDialog::new() else { return };

    dialog.on_accepted({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |new_name| {
            let new_name = new_name.to_string();
            if new_name.is_empty() { return; }
            let mut s = state.borrow_mut();
            match s.store.rename_folder(folder_id as i64, &new_name) {
                Ok(()) => {
                    s.reload_sidebar();
                    if let Some(win) = window_weak.upgrade() {
                        win.invoke_cancel_drag();
                        ui_state::refresh(&win, &s);
                    }
                }
                Err(e) => log::warn!("rename_folder: {e}"),
            }
        }
    });

    dialog.set_current_name(current_name);
    dialog.show().ok();
    center_dialog_on_parent(window, &dialog, 360.0, 110.0);
    let mut dialogs = holder.borrow_mut();
    dialogs.retain(|(_, dialog)| dialog.window().is_visible());
    dialogs.push((i64::from(folder_id), dialog));
}

/// Connect the rename callbacks of the window to the rename dialog.
/// The context menu renames the folder of its own row, and the Edit menu the selected folder.
/// Remove Folder uses the returned handle to close the dialogs of a folder.
/// Tests use it to reach the dialogs.
fn connect_rename(window: &AppWindow, state: &Rc<RefCell<AppState>>) -> RenameDialogHolder {
    let holder = RenameDialogHolder::default();
    window.on_rename_folder({
        let state = state.clone();
        let holder = holder.clone();
        let window_weak = window.as_weak();
        move |folder_id, current_name| {
            if let Some(win) = window_weak.upgrade() {
                open_rename_dialog(&state, &win, &holder, folder_id, current_name);
            }
        }
    });
    window.on_rename_selected_folder({
        let state = state.clone();
        let holder = holder.clone();
        let window_weak = window.as_weak();
        move || {
            let target = state.borrow().renamable_selected_folder();
            if let (Some((folder_id, name)), Some(win)) = (target, window_weak.upgrade()) {
                open_rename_dialog(&state, &win, &holder, folder_id, name);
            }
        }
    });
    holder
}

/// Set the selection properties of the window from a selection, and close the open article.
/// A property that the selection does not use gets its none value.
fn show_selection(window: &AppWindow, selection: &Selection) {
    let (feed, folder_source, folder, source) = match *selection {
        Selection::None | Selection::Starred => (-1, -1, -2, -1),
        Selection::Feed(id) => (id as i32, -1, -2, -1),
        Selection::Folder { source_id, folder_id } => (-1, source_id as i32, folder_id as i32, -1),
        Selection::Source(id) => (-1, -1, -2, id as i32),
    };
    window.set_selected_feed_id(feed);
    window.set_selected_folder_source_id(folder_source);
    window.set_selected_folder_id(folder);
    window.set_selected_source_id(source);
    window.set_selected_starred(*selection == Selection::Starred);
    window.set_selected_article_id(-1);
    window.set_article_has_content(false);
}

/// The size and the maximized state of the main window, kept between runs.
#[derive(Debug, PartialEq)]
struct WindowState {
    /// The size of the window when it is neither maximized, fullscreen nor minimized.
    size: Option<slint::LogicalSize>,
    maximized: bool,
}

impl WindowState {
    /// The state of a window, without a size that is not its normal size.
    fn of(window: &slint::Window) -> Self {
        let maximized = window.is_maximized();
        let normal = !maximized && !window.is_fullscreen() && !window.is_minimized();
        Self {
            size: normal.then(|| window.size().to_logical(window.scale_factor())),
            maximized,
        }
    }

    fn load(store: &SqliteStore) -> anyhow::Result<Self> {
        let length = |key| -> anyhow::Result<Option<f32>> {
            Ok(store.session_load(key)?.and_then(|s| s.parse().ok()))
        };
        let size = match (length("window_width")?, length("window_height")?) {
            (Some(width), Some(height)) => {
                let (width, height) = layout::raise_to_minimum(width, height);
                Some(slint::LogicalSize::new(width, height))
            }
            _ => None,
        };
        Ok(Self { size, maximized: store.session_load("window_maximized")?.as_deref() == Some("true") })
    }

    /// Without a size, the saved size stays the one of an earlier run.
    fn save(&self, store: &SqliteStore) -> anyhow::Result<()> {
        store.session_save("window_maximized", &self.maximized.to_string())?;
        if let Some(size) = self.size {
            store.session_save("window_width", &size.width.to_string())?;
            store.session_save("window_height", &size.height.to_string())?;
        }
        Ok(())
    }
}

/// Save the window state, the pane widths and whether the sidebar shows.
fn save_session(window: &AppWindow, store: &SqliteStore) {
    let window_state = WindowState::of(window.window());
    let sw = window.get_sidebar_width();
    let alw = window.get_article_list_width();
    let visible = window.get_sidebar_visible();
    if let Err(e) = window_state.save(store) {
        log::warn!("session_save: {e}");
    }
    if let Err(e) = store.session_save("sidebar_width", &sw.to_string()) {
        log::warn!("session_save: {e}");
    }
    if let Err(e) = store.session_save("article_list_width", &alw.to_string()) {
        log::warn!("session_save: {e}");
    }
    if let Err(e) = store.session_save("sidebar_visible", &visible.to_string()) {
        log::warn!("session_save: {e}");
    }
    log::info!("session save: {window_state:?} sidebar={sw} list={alw} sidebar_visible={visible}");
}

/// Save the session, then end the event loop.
fn quit(window: &AppWindow, store: &SqliteStore) {
    save_session(window, store);
    if let Err(e) = slint::quit_event_loop() {
        log::warn!("quit_event_loop: {e}");
    }
}

/// Save the window state when the window is about to close.
/// A removal of the FreshRSS source ends, so that no dialog of it keeps the app running.
fn connect_close(window: &AppWindow, state: &Rc<RefCell<AppState>>, account: &Rc<AccountRemoval>) {
    window.window().on_close_requested({
        let state = state.clone();
        let account = account.clone();
        let window_weak = window.as_weak();
        move || {
            if let Some(win) = window_weak.upgrade() {
                account.close(&state, &win);
                save_session(&win, &state.borrow().store);
            }
            slint::CloseRequestResponse::HideWindow
        }
    });
}

/// Connect the Quit item of the File menu.
fn connect_quit(window: &AppWindow, state: &Rc<RefCell<AppState>>, account: &Rc<AccountRemoval>) {
    window.on_quit({
        let state = state.clone();
        let account = account.clone();
        let window_weak = window.as_weak();
        move || {
            if let Some(win) = window_weak.upgrade() {
                account.close(&state, &win);
                quit(&win, &state.borrow().store);
            }
        }
    });
}

/// Connect Mark All Read.
/// It then selects the next row of the same kind with unread articles, and opens its first unread article.
/// It selects through the window callbacks, so a hidden sidebar does not matter.
fn connect_mark_all_read(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_mark_all_read({
        let state = state.clone();
        let window_weak = window.as_weak();
        move || {
            let Some(win) = window_weak.upgrade() else { return };
            let next = {
                let mut s = state.borrow_mut();
                let marked = s.mark_all_read();
                if marked {
                    win.invoke_cancel_drag();
                }
                ui_state::refresh(&win, &s);
                if !marked {
                    return;
                }
                s.next_unread_row_of_selection_kind()
                    .and_then(|row| s.feed_model.row_data(row))
                    .map(|item| (item.kind, item.source_id, item.id))
            };
            let Some((kind, source_id, id)) = next else { return };
            match kind {
                SidebarKind::Folder => win.invoke_folder_selected(source_id, id),
                SidebarKind::Source => win.invoke_source_selected(id),
                SidebarKind::Feed => win.invoke_feed_selected(id),
                SidebarKind::Starred => return,
            }
            win.invoke_open_first_article();
        }
    });
}

/// The link of an article, or `None` with no link.
/// An empty link counts as no link.
fn link_of(article: &Article) -> Option<&str> {
    article.link.as_deref().filter(|link| !link.is_empty())
}

/// The link check: feed content picks the URL, so only web and mail links pass.
fn is_web_link(url: &str) -> bool {
    ["https://", "http://", "mailto:"].iter().any(|scheme| url.starts_with(scheme))
}

/// Open `url` with `open` only when it passes `is_web_link`.
fn open_web_link(url: &str, open: impl FnOnce(&str) -> std::io::Result<()>) {
    if !is_web_link(url) {
        log::warn!("open_link: refusing {url}");
        return;
    }
    if let Err(e) = open(url) {
        log::warn!("open_link: {e}");
    }
}

/// Open the link of an article of the list, when it has one and it passes the check.
fn open_article_link(state: &AppState, id: i64, open: impl FnOnce(&str) -> std::io::Result<()>) {
    if let Some(link) = state.article_link(id) {
        open_web_link(link, open);
    }
}

/// Connect Open in Browser, for the menu item, the toolbar button and the context menu item of a row.
/// The first opens the link of the open article, and the last the link of its own row.
fn connect_open_in_browser(
    window: &AppWindow,
    state: &Rc<RefCell<AppState>>,
    open: impl Fn(&str) -> std::io::Result<()> + 'static,
) {
    let open = Rc::new(open);
    window.on_open_in_browser({
        let state = state.clone();
        let open = open.clone();
        move || {
            let s = state.borrow();
            if let Some(id) = s.selected_article {
                open_article_link(&s, id, &*open);
            }
        }
    });
    window.on_open_article_in_browser({
        let state = state.clone();
        move |id| open_article_link(&state.borrow(), i64::from(id), &*open)
    });
}

/// Connect Copy Article URL, for the context menu item of a row and the Article menu item.
/// The window copies the text through its clipboard helper.
fn connect_copy_article_url(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_copy_article_url({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            let Some(win) = window_weak.upgrade() else { return };
            let Some(url) = state.borrow().article_url_to_copy(i64::from(id)) else { return };
            win.set_clipboard_text(url.into());
            win.invoke_copy_clipboard_text();
        }
    });
}

/// Connect Copy Feed URL, for the context menu item of a feed row and the Edit menu item.
fn connect_copy_feed_url(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_copy_feed_url({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            let Some(win) = window_weak.upgrade() else { return };
            let Some(url) = state.borrow().listed_feed(i64::from(id)).map(|f| f.url.clone()) else { return };
            win.set_clipboard_text(url.into());
            win.invoke_copy_clipboard_text();
        }
    });
}

/// Runs a change of an article, and refreshes the window after a change.
fn change_article(
    state: &Rc<RefCell<AppState>>,
    window: &AppWindow,
    change: impl FnOnce(&mut AppState) -> Option<bool>,
) {
    let mut s = state.borrow_mut();
    if change(&mut s).is_some() {
        ui_state::refresh(window, &s);
    }
}

/// Connect Star and the context menu item of a row: star an article, or unstar it.
fn connect_toggle_star(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_toggle_star({
        let state = state.clone();
        let window_weak = window.as_weak();
        move || {
            if let Some(win) = window_weak.upgrade() {
                change_article(&state, &win, |s| s.toggle_star());
            }
        }
    });
    window.on_toggle_star_of({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            if let Some(win) = window_weak.upgrade() {
                change_article(&state, &win, |s| s.toggle_star_of(i64::from(id)));
            }
        }
    });
}

/// Connect Mark Below as Read, for the context menu item of a row and the Article menu item.
fn connect_mark_below_read(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_mark_below_read({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            if let Some(win) = window_weak.upgrade() {
                change_article(&state, &win, |s| s.mark_below_read(i64::from(id)).then_some(true));
            }
        }
    });
}

/// Connect Mark All Read in the feed, for the context menu item of a row and the Article menu item.
/// It never jumps, and it never reloads the sidebar.
fn connect_mark_feed_read(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_mark_feed_read({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            if let Some(win) = window_weak.upgrade() {
                change_article(&state, &win, |s| s.mark_feed_read(i64::from(id)).then_some(true));
            }
        }
    });
}

/// Connect Select Feed in Sidebar, for the context menu item of a row and the Article menu item.
/// The feed row shows first, then the window runs the lines of a click on it.
fn connect_select_feed_in_sidebar(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_select_feed_in_sidebar({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            let Some(win) = window_weak.upgrade() else { return };
            let feed_id = {
                let mut s = state.borrow_mut();
                let Some(feed_id) = s.listed_feed_of_article(i64::from(id)) else { return };
                if s.expand_to_feed(feed_id) {
                    win.invoke_cancel_drag();
                }
                feed_id
            };
            win.invoke_select_feed_from_menu(feed_id as i32);
        }
    });
}

/// Connect Mark as Unread and the context menu item of a row: mark an article unread, or read.
fn connect_toggle_read(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_toggle_read({
        let state = state.clone();
        let window_weak = window.as_weak();
        move || {
            if let Some(win) = window_weak.upgrade() {
                change_article(&state, &win, |s| s.toggle_read());
            }
        }
    });
    window.on_toggle_read_of({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            if let Some(win) = window_weak.upgrade() {
                change_article(&state, &win, |s| s.toggle_read_of(i64::from(id)));
            }
        }
    });
}

/// Connect a click on a link in the article body.
fn connect_open_link(window: &AppWindow, open: impl Fn(&str) -> std::io::Result<()> + 'static) {
    window.on_open_link(move |url| open_web_link(url.as_str(), &open));
}

/// Connect J and K in the article list: step to the next or the previous article.
fn connect_navigate_article(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_navigate_article({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |delta| {
            let s = state.borrow();
            if s.current_articles.is_empty() { return; }
            let Some(win) = window_weak.upgrade() else { return };
            let current_id = win.get_selected_article_id();
            let current_idx = s.current_articles.iter().position(|a| a.id == current_id as i64);
            let next_idx = step(current_idx, delta, s.current_articles.len());
            if current_idx == Some(next_idx) { return; }
            let next_id = s.current_articles[next_idx].id;
            // Release the borrow before firing the shared on_article_selected logic.
            drop(s);
            win.invoke_article_selected(next_id as i32);
        }
    });
}

/// Connect J, K and the arrow keys in the sidebar.
/// A step that ends on the selected row or on a source row does nothing.
fn connect_navigate_sidebar(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_navigate_sidebar({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |delta| {
            let Some(win) = window_weak.upgrade() else { return };
            let item = {
                let s = state.borrow();
                let Some(item) = s.sidebar_step_target(delta) else { return };
                let target = s.sidebar_row(item.kind, item.source_id, item.id);
                if target.is_some() && target == s.selected_row() { return; }
                item
            };
            match item.kind {
                SidebarKind::Folder => win.invoke_folder_selected(item.source_id, item.id),
                SidebarKind::Feed => win.invoke_feed_selected(item.id),
                SidebarKind::Starred => win.invoke_starred_selected(),
                SidebarKind::Source => {}
            }
        }
    });
}

/// Connect the filter item of the View menu and its key.
/// After the switch, the list scrolls to the open article, or to the top when none is open.
fn connect_unread_filter(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_toggle_unread_filter({
        let state = state.clone();
        let window_weak = window.as_weak();
        move || {
            let Some(win) = window_weak.upgrade() else { return };
            let mut s = state.borrow_mut();
            if !s.toggle_unread_filter() {
                return;
            }
            ui_state::refresh(&win, &s);
            let row = s
                .selected_article
                .and_then(|id| s.current_articles.iter().position(|a| a.id == id))
                .unwrap_or(0);
            win.invoke_show_article_row(row as i32);
        }
    });
}

/// Connect the images item of the View menu.
/// It saves the choice at once, and applies it to the open article.
fn connect_toggle_images(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_toggle_images({
        let state = state.clone();
        let window_weak = window.as_weak();
        move || {
            let Some(win) = window_weak.upgrade() else { return };
            let mut s = state.borrow_mut();
            let shown = !s.images.shown;
            if let Err(e) = s.store.session_save("images_visible", &shown.to_string()) {
                log::warn!("session_save: {e}");
            }
            win.set_images_visible(shown);
            if let Some(body) = s.images.set_shown(shown) {
                win.set_article_body(body);
            }
        }
    });
}

/// Connect Next Unread.
/// It selects through the window callbacks, so a hidden sidebar does not matter.
fn connect_next_unread(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_next_unread({
        let state = state.clone();
        let window_weak = window.as_weak();
        move || {
            let Some(win) = window_weak.upgrade() else { return };

            // 1. Try to find the next unread article within the current source.
            {
                let s = state.borrow();
                let len = s.current_articles.len();
                if len > 0 {
                    let current_id = win.get_selected_article_id() as i64;
                    let current_idx =
                        s.current_articles.iter().position(|a| a.id == current_id);
                    let start = current_idx.map(|i| i + 1).unwrap_or(0);
                    let in_starred = s.selected == Selection::Starred;
                    let found = (0..len)
                        .map(|offset| (start + offset) % len)
                        .find(|&i| {
                            let a = &s.current_articles[i];
                            a.id != current_id && !a.is_read && (a.is_starred || !in_starred)
                        });
                    if let Some(idx) = found {
                        let next_id = s.current_articles[idx].id;
                        drop(s);
                        win.invoke_article_selected(next_id as i32);
                        return;
                    }
                }
            }

            // The Starred list never jumps to another row.
            if state.borrow().selected == Selection::Starred {
                return;
            }

            // 2. No unread in current source — find the next sidebar item with
            //    unread_count > 0, starting after the currently selected entry.
            let open_id = win.get_selected_article_id() as i64;
            let next_source: Option<(SidebarKind, i32, i32)> = {
                let s = state.borrow();
                s.next_unread_row()
                    .and_then(|row| s.feed_model.row_data(row))
                    .map(|item| (item.kind, item.source_id, item.id))
            };

            if let Some((kind, source_id, id)) = next_source {
                // Navigate to that source (mutably borrows state internally).
                if kind == SidebarKind::Folder {
                    win.invoke_folder_selected(source_id, id);
                } else {
                    win.invoke_feed_selected(id);
                }
                // Select the first unread in the newly loaded article list.
                let s = state.borrow();
                if let Some(idx) = s.current_articles.iter().position(|a| !a.is_read && a.id != open_id) {
                    let next_id = s.current_articles[idx].id;
                    drop(s);
                    win.invoke_article_selected(next_id as i32);
                }
            }
        }
    });
}

/// Send the refresh commands of the View menu to the sync loop.
fn connect_refresh(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_refresh_all({
        let state = state.clone();
        move || state.borrow().send_command(SyncCommand::RefreshAll)
    });
    window.on_refresh_feed({
        let state = state.clone();
        move || {
            let s = state.borrow();
            if let Selection::Feed(id) = s.selected {
                s.send_command(SyncCommand::RefreshFeed(id));
            }
        }
    });
}

/// Set the wanted pane widths from the saved ones.
/// The window shows them within its limits, and never writes them back.
fn restore_pane_widths(window: &AppWindow, store: &SqliteStore) -> anyhow::Result<()> {
    let width = |key, default| -> anyhow::Result<f32> {
        Ok(store.session_load(key)?.and_then(|s| s.parse().ok()).unwrap_or(default))
    };
    window.set_sidebar_width(width("sidebar_width", PaneLayout::DEFAULT_SIDEBAR)?);
    window.set_article_list_width(width("article_list_width", PaneLayout::DEFAULT_LIST)?);
    Ok(())
}

/// Show or hide the sidebar as saved.
/// A missing or invalid value shows it.
fn restore_sidebar_visible(window: &AppWindow, store: &SqliteStore) -> anyhow::Result<()> {
    let saved = store.session_load("sidebar_visible")?;
    window.set_sidebar_visible(saved.as_deref() != Some("false"));
    Ok(())
}

/// Show or hide the article images as saved.
/// A missing or invalid value shows them.
/// It runs before an article opens.
fn restore_images_visible(window: &AppWindow, state: &mut AppState) -> anyhow::Result<()> {
    let saved = state.store.session_load("images_visible")?;
    state.images.shown = saved.as_deref() != Some("false");
    window.set_images_visible(state.images.shown);
    Ok(())
}

/// The WCAG relative luminance of a color. Alpha is ignored.
pub(crate) fn relative_luminance(color: slint::Color) -> f32 {
    let linear = |channel: u8| {
        let c = f32::from(channel) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(color.red()) + 0.7152 * linear(color.green()) + 0.0722 * linear(color.blue())
}

/// The text color on the accent: black or white, whichever contrasts more.
/// It meets 4.5:1 for every opaque accent.
pub fn text_on_accent(accent: slint::Color) -> slint::Color {
    // White wins below the luminance where its contrast equals the contrast of black.
    if relative_luminance(accent) < (1.05_f32 * 0.05).sqrt() - 0.05 {
        slint::Color::from_rgb_u8(255, 255, 255)
    } else {
        slint::Color::from_rgb_u8(0, 0, 0)
    }
}

/// Connect the selected-row text color to the window.
/// Call it before the first layout, which reads `Sel.text`.
pub fn connect_colors(window: &AppWindow) {
    window.global::<crate::Sel>().on_text_on_accent(text_on_accent);
}

/// The private mark of a transfer that a feed row of this app made.
struct FeedDragMark;

/// Connect the drag text of a feed row to the window.
/// The text is the stored URL as it is.
/// The transfer also holds a private mark, which a drop from another app does not have.
pub fn connect_drag(window: &AppWindow) {
    let api = window.global::<crate::DragApi>();
    api.on_text_to_transfer(|text| {
        let mut transfer = slint::DataTransfer::default();
        transfer.set_plain_text(text);
        transfer.set_user_data(Rc::new(FeedDragMark));
        transfer
    });
    api.on_is_own_transfer(|transfer| {
        transfer.user_data().is_some_and(|data| data.downcast_ref::<FeedDragMark>().is_some())
    });
    api.on_feed_drag_image(|has_icon, icon, tile, glyph| feed_drag_image(has_icon, &icon, tile, glyph));
}

/// The longest side of the image at the pointer during a drag.
const DRAG_IMAGE_SIDE: u32 = 32;
/// The side of the glyph on the tile.
const DRAG_GLYPH_SIDE: u32 = 18;
/// The corner radius of the tile.
const DRAG_TILE_RADIUS: f32 = 8.0;
/// The glyph of a feed with no icon, as the sidebar row draws it.
const FEED_GLYPH_SVG: &[u8] = include_bytes!("../ui/icons/lucide/rss.svg");

/// The image at the pointer during a drag of a feed row.
/// It is the icon scaled to fit 32 by 32, or, with no usable icon, the glyph on a tile.
pub(crate) fn feed_drag_image(
    has_icon: bool,
    icon: &slint::Image,
    tile: slint::Color,
    glyph: slint::Color,
) -> slint::Image {
    has_icon.then(|| scaled_icon(icon)).flatten().unwrap_or_else(|| glyph_tile(tile, glyph))
}

/// The icon scaled to fit the drag image, or `None` when it gives no pixels.
fn scaled_icon(icon: &slint::Image) -> Option<slint::Image> {
    let pixels = icon.to_rgba8()?;
    let (width, height, bytes) =
        r2s2_core::feed::icon::fit_rgba(pixels.as_bytes(), pixels.width(), pixels.height(), DRAG_IMAGE_SIDE)?;
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(width, height);
    buffer.make_mut_bytes().copy_from_slice(&bytes);
    Some(slint::Image::from_rgba8(buffer))
}

/// The glyph of a feed with no icon as straight RGBA pixels, black on transparent.
fn glyph_pixels() -> Option<(u32, u32, Vec<u8>)> {
    let pixels = slint::Image::load_from_svg_data(FEED_GLYPH_SVG).ok()?.to_rgba8()?;
    r2s2_core::feed::icon::fit_rgba(pixels.as_bytes(), pixels.width(), pixels.height(), DRAG_GLYPH_SIDE)
}

/// How much of the pixel `(x, y)` the rounded tile covers, from 0 to 1.
fn tile_coverage(x: u32, y: u32) -> f32 {
    let half = DRAG_IMAGE_SIDE as f32 / 2.0;
    let (dx, dy) = ((x as f32 + 0.5 - half).abs(), (y as f32 + 0.5 - half).abs());
    let inner = half - DRAG_TILE_RADIUS;
    let outside = ((dx - inner).max(0.0).powi(2) + (dy - inner).max(0.0).powi(2)).sqrt();
    (0.5 - (outside - DRAG_TILE_RADIUS)).clamp(0.0, 1.0)
}

/// The glyph in the middle of a rounded tile.
fn glyph_tile(tile: slint::Color, glyph: slint::Color) -> slint::Image {
    let side = DRAG_IMAGE_SIDE;
    let mask = glyph_pixels();
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(side, side);
    let bytes = buffer.make_mut_bytes();
    for y in 0..side {
        for x in 0..side {
            let cover = tile_coverage(x, y) * f32::from(tile.alpha()) / 255.0;
            let mut pixel = [
                f32::from(tile.red()) * cover,
                f32::from(tile.green()) * cover,
                f32::from(tile.blue()) * cover,
                255.0 * cover,
            ];
            if let Some((width, height, mask)) = &mask {
                let (left, top) = ((side - width) / 2, (side - height) / 2);
                if (left..left + width).contains(&x) && (top..top + height).contains(&y) {
                    let at = (((y - top) * width + (x - left)) * 4 + 3) as usize;
                    let ink = f32::from(mask[at]) / 255.0 * f32::from(glyph.alpha()) / 255.0;
                    let rgb = [glyph.red(), glyph.green(), glyph.blue()].map(f32::from);
                    for (channel, value) in pixel.iter_mut().enumerate() {
                        let over = if channel < 3 { rgb[channel] * ink } else { 255.0 * ink };
                        *value = over + *value * (1.0 - ink);
                    }
                }
            }
            let at = ((y * side + x) * 4) as usize;
            for (channel, value) in pixel.iter().enumerate() {
                bytes[at + channel] = value.round() as u8;
            }
        }
    }
    slint::Image::from_rgba8_premultiplied(buffer)
}

/// Connect the pane width model to the window, and the Reset Pane Widths item.
pub fn connect_layout(window: &AppWindow) {
    window.on_shown_widths(|sidebar, list, window_width, sidebar_visible| {
        let (sidebar, list) = layout::shown(sidebar, list, window_width, sidebar_visible);
        PaneWidths { sidebar, list }
    });
    window.on_moved_widths(|side, wanted_sidebar, shown, delta, window_width, sidebar_visible| {
        let (sidebar, list) = layout::moved(
            layout::Side::from_index(side),
            wanted_sidebar,
            (shown.sidebar, shown.list),
            delta,
            window_width,
            sidebar_visible,
        );
        PaneWidths { sidebar, list }
    });
    window.on_reset_pane_widths({
        let window_weak = window.as_weak();
        move || {
            if let Some(win) = window_weak.upgrade() {
                let (sidebar, list) = layout::reset();
                win.set_sidebar_width(sidebar);
                win.set_article_list_width(list);
            }
        }
    });
}

/// The row `delta` rows away from `current`, kept inside `0..len`.
/// Without a current row, a step down goes to the first row, and a step up to the last.
/// `len` must not be 0.
fn step(current: Option<usize>, delta: i32, len: usize) -> usize {
    match current {
        None if delta > 0 => 0,
        None => len - 1,
        Some(i) => i.saturating_add_signed(delta as isize).min(len - 1),
    }
}

/// Build the flat sidebar item list from source states and the unread count of each feed.
/// The Starred row comes first, with one source, with several, and with no feeds.
/// A folder or source shows the total of its feeds, also when it is collapsed.
/// When only one source exists, source headers are omitted (visual unchanged).
fn build_feed_items(
    source_states: &[SourceState],
    unread: &HashMap<i64, i32>,
    starred_unread: i32,
    icons: &HashMap<i64, slint::Image>,
) -> Vec<FeedListItem> {
    let multi_source = source_states.len() > 1;
    let folder_indent: i32 = if multi_source { 1 } else { 0 };
    let feed_indent: i32 = if multi_source { 2 } else { 1 };
    let feed_unread = |feed: &Feed| unread.get(&feed.id).copied().unwrap_or(0);
    let mut items: Vec<FeedListItem> = vec![FeedListItem {
        kind: SidebarKind::Starred,
        id: 0,
        source_id: 0,
        title: "Starred".into(),
        unread_count: starred_unread,
        is_expanded: false,
        indent: 0,
        icon: slint::Image::default(),
        has_icon: false,
        folder_id: -2,
        move_targets: ModelRc::default(),
        url: SharedString::default(),
        remote: false,
        block_start: -1,
        block_len: 0,
    }];

    for ss in source_states {
        let remote = ss.source.kind == SourceKind::FreshRss;
        if multi_source {
            items.push(FeedListItem {
                kind: SidebarKind::Source,
                id: ss.source.id as i32,
                source_id: ss.source.id as i32,
                title: ss.source.name.clone().into(),
                unread_count: ss
                    .folder_states
                    .iter()
                    .flat_map(|fs| &fs.feeds)
                    .map(feed_unread)
                    .sum(),
                is_expanded: ss.source.expanded,
                indent: 0,
                icon: slint::Image::default(),
                has_icon: false,
                folder_id: -2,
                move_targets: ModelRc::default(),
                url: SharedString::default(),
                remote,
                block_start: -1,
                block_len: 0,
            });
        }

        let targets = ModelRc::new(VecModel::from(move_targets(ss)));
        if !multi_source || ss.source.expanded {
            for state in &ss.folder_states {
                let block_start = items.len() as i32;
                let block_len = 1 + if state.expanded { state.feeds.len() as i32 } else { 0 };
                items.push(FeedListItem {
                    kind: SidebarKind::Folder,
                    id: state.folder.id as i32,
                    source_id: state.folder.source_id as i32,
                    title: state.folder.name.clone().into(),
                    unread_count: state.feeds.iter().map(feed_unread).sum(),
                    is_expanded: state.expanded,
                    indent: folder_indent,
                    icon: slint::Image::default(),
                    has_icon: false,
                    folder_id: state.folder.id as i32,
                    move_targets: ModelRc::default(),
                    url: SharedString::default(),
                    remote,
                    block_start,
                    block_len,
                });
                if state.expanded {
                    items.extend(state.feeds.iter().map(|feed| FeedListItem {
                        kind: SidebarKind::Feed,
                        id: feed.id as i32,
                        source_id: feed.source_id as i32,
                        title: feed_name(feed).into(),
                        unread_count: feed_unread(feed),
                        is_expanded: false,
                        indent: feed_indent,
                        icon: icons.get(&feed.id).cloned().unwrap_or_default(),
                        has_icon: icons.contains_key(&feed.id),
                        folder_id: feed.folder_id.unwrap_or(UNFILED_FOLDER_ID) as i32,
                        move_targets: targets.clone(),
                        url: feed.url.as_str().into(),
                        remote,
                        block_start,
                        block_len,
                    }));
                }
            }
        }
    }
    items
}

/// The ids of the feeds that a source lists.
fn listed_feed_ids(source_states: &[SourceState]) -> std::collections::HashSet<i64> {
    source_states.iter().flat_map(|ss| &ss.folder_states).flat_map(|fs| &fs.feeds).map(|f| f.id).collect()
}

/// Turn each stored PNG into an image.
/// A PNG that does not load is logged and left out.
fn decode_icons(stored: Vec<(i64, Vec<u8>)>) -> HashMap<i64, slint::Image> {
    stored
        .into_iter()
        .filter_map(|(feed_id, png)| {
            slint::Image::load_from_data(&png, Some("png"))
                .inspect_err(|_| log::warn!("feed {feed_id}: the stored icon does not load"))
                .ok()
                .map(|image| (feed_id, image))
        })
        .collect()
}

/// The unread articles over all listed feeds, with each feed counted once.
/// A count for a feed that no source lists is not counted.
pub(crate) fn sidebar_total_unread(source_states: &[SourceState], feed_unread: &HashMap<i64, i32>) -> i32 {
    listed_feed_ids(source_states).iter().filter_map(|id| feed_unread.get(id)).sum()
}

/// The name of the list header, and its unread count.
/// The name is the source name, the folder name, the feed title or its URL, "Starred", or "No selection".
/// The count is the unread articles of the list shown, or none when the name is "No selection".
/// The Starred list does not count an unstarred row that it still shows.
pub(crate) fn list_header(
    selection: &Selection,
    source_states: &[SourceState],
    current_articles: &[Article],
) -> (String, Option<i32>) {
    let feeds = || source_states.iter().flat_map(|ss| &ss.folder_states).flat_map(|fs| &fs.feeds);
    let name = match *selection {
        Selection::None => None,
        Selection::Starred => Some("Starred".to_string()),
        Selection::Source(id) => source_states.iter().find(|ss| ss.source.id == id).map(|ss| ss.source.name.clone()),
        Selection::Folder { source_id, folder_id } => source_states
            .iter()
            .flat_map(|ss| &ss.folder_states)
            .find(|fs| fs.folder.id == folder_id && fs.folder.source_id == source_id)
            .map(|fs| fs.folder.name.clone()),
        Selection::Feed(id) => feeds().find(|f| f.id == id).map(feed_name),
    };
    match name {
        Some(name) => {
            let counted = |a: &&Article| !a.is_read && (a.is_starred || *selection != Selection::Starred);
            (name, Some(current_articles.iter().filter(counted).count() as i32))
        }
        None => ("No selection".to_string(), None),
    }
}

/// The text that the article list shows while it has no rows.
/// It is empty while the list has articles.
/// With no feeds, "No articles yet." wins over the text for nothing selected.
/// An empty filtered list of a selection that holds articles says that none is unread.
/// An empty Starred list says that no article is starred.
pub(crate) fn list_placeholder(
    has_feeds: bool,
    selection: &Selection,
    article_count: usize,
    unread_only: bool,
    selection_has_articles: bool,
) -> &'static str {
    if article_count > 0 {
        ""
    } else if !has_feeds {
        "No articles yet."
    } else if *selection == Selection::None {
        "Select a feed, folder or source to see its articles."
    } else if unread_only && selection_has_articles {
        "No unread articles."
    } else if *selection == Selection::Starred {
        "No starred articles."
    } else {
        "No articles yet."
    }
}

/// The text that the sidebar shows while there are no feeds.
pub(crate) fn sidebar_placeholder(has_feeds: bool) -> &'static str {
    if has_feeds { "" } else { "No feeds yet. Use Add Feed or Import OPML." }
}

fn unread_text(count: i32) -> String {
    format!("{count} unread")
}

/// The title of a feed, or its URL while it has no title.
fn feed_name(feed: &Feed) -> String {
    feed.title.clone().unwrap_or_else(|| feed.url.clone())
}

/// The name of each feed, by feed id.
fn feed_names(source_states: &[SourceState]) -> HashMap<i64, String> {
    source_states
        .iter()
        .flat_map(|ss| &ss.folder_states)
        .flat_map(|fs| &fs.feeds)
        .map(|feed| (feed.id, feed_name(feed)))
        .collect()
}

// ── Article rows ──────────────────────────────────────────────────────────────

/// The time of an article on the top line of its row.
/// An article from the local day of `now` gives its time, such as "20:05".
/// Any other day gives its date, such as "Jun 05, 2024".
/// An article with no date gives an empty text.
fn row_time<Tz: TimeZone>(published: Option<DateTime<Utc>>, now: DateTime<Utc>, tz: &Tz) -> String
where
    Tz::Offset: Display,
{
    let Some(published) = published else { return String::new() };
    let (published, now) = (published.with_timezone(tz), now.with_timezone(tz));
    if published.date_naive() == now.date_naive() {
        published.format("%H:%M").to_string()
    } else {
        published.format("%b %d, %Y").to_string()
    }
}

/// The date of an article in the view, in the zone `tz`: always the date.
fn view_date<Tz: TimeZone>(published: Option<DateTime<Utc>>, tz: &Tz) -> String
where
    Tz::Offset: Display,
{
    published.map(|dt| dt.with_timezone(tz).format("%b %d, %Y").to_string()).unwrap_or_default()
}

/// A function from an optional date, and the time of the list load, to a text.
type RowTime = Box<dyn Fn(Option<DateTime<Utc>>, DateTime<Utc>) -> String>;

/// How the app shows the date of an article.
pub(crate) struct DateText {
    /// The clock, read once when the list loads.
    now: Box<dyn Fn() -> DateTime<Utc>>,
    /// The time or the date on a row, set when the list loads.
    row: RowTime,
    /// The date in the article view.
    view: Box<dyn Fn(Option<DateTime<Utc>>) -> String>,
}

impl DateText {
    /// The clock and the time zone of the machine.
    pub(crate) fn local() -> Self {
        Self::new(Utc::now, Local)
    }

    fn new<Tz>(now: impl Fn() -> DateTime<Utc> + 'static, tz: Tz) -> Self
    where
        Tz: TimeZone + Clone + 'static,
        Tz::Offset: Display,
    {
        let view_tz = tz.clone();
        Self {
            now: Box::new(now),
            row: Box::new(move |published, now| row_time(published, now, &tz)),
            view: Box::new(move |published| view_date(published, &view_tz)),
        }
    }
}

/// What a row keeps of an article.
struct RowData {
    id: i64,
    feed_id: i64,
    title: String,
    time: String,
    is_read: bool,
    is_starred: bool,
    has_link: bool,
    /// The link passes `is_web_link`.
    link_ok: bool,
    /// The first 4 KB of the stored text.
    text: String,
    /// The stored text is longer than `text`.
    truncated: bool,
}

/// The summary of an article, kept while its text is the same.
struct CachedSummary {
    feed_id: i64,
    hash: u64,
    summary: String,
}

fn hash_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// The model of the article list.
/// A row is built when the list asks for it, so the summary of a row that is never shown is never parsed.
#[derive(Default)]
pub(crate) struct ArticleRows {
    rows: RefCell<Vec<RowData>>,
    names: RefCell<HashMap<i64, String>>,
    icons: RefCell<HashMap<i64, slint::Image>>,
    summaries: RefCell<HashMap<i64, CachedSummary>>,
    /// The feeds that have an unread article, as `AppState::sync_unread_feeds` last set them.
    unread_feeds: RefCell<HashSet<i64>>,
    parses: Cell<usize>,
    notify: ModelNotify,
}

/// The feeds that are in one of the sets and not in the other.
fn changed_feeds(old: &HashSet<i64>, new: &HashSet<i64>) -> HashSet<i64> {
    old.symmetric_difference(new).copied().collect()
}

/// The indexes of the rows that belong to one of the feeds.
fn rows_of_feeds(rows: &[RowData], feeds: &HashSet<i64>) -> Vec<usize> {
    rows.iter().enumerate().filter(|(_, r)| feeds.contains(&r.feed_id)).map(|(i, _)| i).collect()
}

impl ArticleRows {
    /// Show these articles.
    /// The cache drops the summaries of the articles in `covered` feeds that the list no longer holds.
    fn load(
        &self,
        articles: &[Article],
        names: HashMap<i64, String>,
        icons: HashMap<i64, slint::Image>,
        covered: &HashSet<i64>,
        dates: &DateText,
    ) {
        let now = (dates.now)();
        let held: HashSet<i64> = articles.iter().map(|a| a.id).collect();
        self.summaries.borrow_mut().retain(|id, cached| !covered.contains(&cached.feed_id) || held.contains(id));
        *self.rows.borrow_mut() = articles
            .iter()
            .map(|a| {
                let (head, truncated) = rich_text::read_head(a.body.as_deref().unwrap_or_default());
                RowData {
                    id: a.id,
                    feed_id: a.feed_id,
                    title: a.title.clone().unwrap_or_default(),
                    time: (dates.row)(a.published_at, now),
                    is_read: a.is_read,
                    is_starred: a.is_starred,
                    has_link: link_of(a).is_some(),
                    link_ok: link_of(a).is_some_and(is_web_link),
                    text: head.to_string(),
                    truncated,
                }
            })
            .collect();
        *self.names.borrow_mut() = names;
        *self.icons.borrow_mut() = icons;
        self.notify.reset();
    }

    /// Show no article.
    fn clear(&self) {
        self.rows.borrow_mut().clear();
        self.notify.reset();
    }

    /// Forget the summaries of the articles of feeds that no source lists.
    fn forget_unlisted(&self, listed: &HashSet<i64>) {
        self.summaries.borrow_mut().retain(|_, cached| listed.contains(&cached.feed_id));
    }

    fn set_read(&self, article_id: i64, read: bool) {
        let row = self.rows.borrow().iter().position(|r| r.id == article_id);
        if let Some(row) = row {
            self.rows.borrow_mut()[row].is_read = read;
            self.notify.row_changed(row);
        }
    }

    fn set_starred(&self, article_id: i64, starred: bool) {
        let row = self.rows.borrow().iter().position(|r| r.id == article_id);
        if let Some(row) = row {
            self.rows.borrow_mut()[row].is_starred = starred;
            self.notify.row_changed(row);
        }
    }

    /// Mark the rows of these articles read, and notify each row that changed once.
    fn set_read_many(&self, ids: &[i64]) {
        let ids: HashSet<i64> = ids.iter().copied().collect();
        let changed: Vec<usize> = {
            let mut rows = self.rows.borrow_mut();
            rows.iter_mut()
                .enumerate()
                .filter(|(_, r)| !r.is_read && ids.contains(&r.id))
                .map(|(i, r)| {
                    r.is_read = true;
                    i
                })
                .collect()
        };
        for row in changed {
            self.notify.row_changed(row);
        }
    }

    /// Mark the rows of this feed read, and notify each row that changed once.
    fn set_feed_read(&self, feed_id: i64) {
        let changed: Vec<usize> = {
            let mut rows = self.rows.borrow_mut();
            rows.iter_mut()
                .enumerate()
                .filter(|(_, r)| !r.is_read && r.feed_id == feed_id)
                .map(|(i, r)| {
                    r.is_read = true;
                    i
                })
                .collect()
        };
        for row in changed {
            self.notify.row_changed(row);
        }
    }

    /// Keep the feeds that have an unread article, and notify the rows of the feeds that changed.
    /// Returns the rows that it notified.
    fn set_unread_feeds(&self, feeds: HashSet<i64>) -> Vec<usize> {
        let changed = {
            let mut held = self.unread_feeds.borrow_mut();
            let changed_feeds = changed_feeds(&held, &feeds);
            *held = feeds;
            if changed_feeds.is_empty() {
                return Vec::new();
            }
            rows_of_feeds(&self.rows.borrow(), &changed_feeds)
        };
        for &row in &changed {
            self.notify.row_changed(row);
        }
        changed
    }

    fn mark_all_read(&self) {
        let unread: Vec<usize> =
            self.rows.borrow().iter().enumerate().filter(|(_, r)| !r.is_read).map(|(i, _)| i).collect();
        for row in unread {
            self.rows.borrow_mut()[row].is_read = true;
            self.notify.row_changed(row);
        }
    }

    fn set_icon(&self, feed_id: i64, icon: Option<slint::Image>) {
        match icon {
            Some(image) => self.icons.borrow_mut().insert(feed_id, image),
            None => self.icons.borrow_mut().remove(&feed_id),
        };
        let rows: Vec<usize> =
            self.rows.borrow().iter().enumerate().filter(|(_, r)| r.feed_id == feed_id).map(|(i, _)| i).collect();
        for row in rows {
            self.notify.row_changed(row);
        }
    }

    fn set_feed_name(&self, feed_id: i64, name: &str) {
        self.names.borrow_mut().insert(feed_id, name.to_string());
        let rows: Vec<usize> =
            self.rows.borrow().iter().enumerate().filter(|(_, r)| r.feed_id == feed_id).map(|(i, _)| i).collect();
        for row in rows {
            self.notify.row_changed(row);
        }
    }

    /// The summary of a row, parsed only when the cache has none for its text.
    fn summary(&self, row: &RowData) -> String {
        if row.text.is_empty() {
            return String::new();
        }
        let hash = hash_of(&row.text) ^ u64::from(row.truncated);
        let mut summaries = self.summaries.borrow_mut();
        if let Some(cached) = summaries.get(&row.id)
            && cached.hash == hash
        {
            return cached.summary.clone();
        }
        self.parses.set(self.parses.get() + 1);
        let summary = rich_text::head_summary(&row.text, row.truncated);
        summaries.insert(row.id, CachedSummary { feed_id: row.feed_id, hash, summary: summary.clone() });
        summary
    }

    /// How many summaries were parsed.
    #[cfg(test)]
    pub(crate) fn parse_count(&self) -> usize {
        self.parses.get()
    }

    #[cfg(test)]
    fn cached_summaries(&self) -> usize {
        self.summaries.borrow().len()
    }
}

impl Model for ArticleRows {
    type Data = ArticleItem;

    fn row_count(&self) -> usize {
        self.rows.borrow().len()
    }

    fn row_data(&self, row: usize) -> Option<ArticleItem> {
        let rows = self.rows.borrow();
        let r = rows.get(row)?;
        let icons = self.icons.borrow();
        Some(ArticleItem {
            id: r.id as i32,
            feed_id: r.feed_id as i32,
            feed_name: self.names.borrow().get(&r.feed_id).map_or("", String::as_str).into(),
            title: r.title.as_str().into(),
            summary: self.summary(r).into(),
            published_at: r.time.as_str().into(),
            icon: icons.get(&r.feed_id).cloned().unwrap_or_default(),
            has_icon: icons.contains_key(&r.feed_id),
            is_read: r.is_read,
            is_starred: r.is_starred,
            feed_has_unread: self.unread_feeds.borrow().contains(&r.feed_id),
            has_link: r.has_link,
            link_ok: r.link_ok,
        })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// ── DB path ───────────────────────────────────────────────────────────────────

pub fn db_path() -> PathBuf {
    let home = std::env::home_dir();
    let base = if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library").join("Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| home.map(|h| h.join(".local").join("share")))
    }
    .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("R2S2");
    std::fs::create_dir_all(&dir).ok();
    dir.join("r2s2.db")
}

/// The folder of the article images, in the cache folder of the system.
fn images_dir() -> PathBuf {
    let cache_home = std::env::var_os("XDG_CACHE_HOME");
    images_dir_in(std::env::home_dir(), cache_home, cfg!(target_os = "macos"))
}

/// `images_dir` for a home folder, a value of `XDG_CACHE_HOME` and a system.
/// A relative `XDG_CACHE_HOME` does not count.
fn images_dir_in(home: Option<PathBuf>, cache_home: Option<OsString>, macos: bool) -> PathBuf {
    let base = if macos {
        home.map(|h| h.join("Library").join("Caches"))
    } else {
        cache_home
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .or_else(|| home.map(|h| h.join(".cache")))
    }
    .unwrap_or_else(|| PathBuf::from("."));
    base.join("R2S2").join("images")
}

/// Center a child window on a parent, using the dialog's logical preferred size
/// (since the window manager may not have realized the dialog yet, so
/// `dialog.window().size()` can return 0x0).
fn center_dialog_on_parent(
    parent: &impl ComponentHandle,
    dialog: &impl ComponentHandle,
    dialog_width: f32,
    dialog_height: f32,
) {
    let sf = parent.window().scale_factor();
    let pp = parent.window().position().to_logical(sf);
    let ps = parent.window().size().to_logical(sf);
    let x = pp.x + (ps.width - dialog_width) / 2.0;
    let y = pp.y + (ps.height - dialog_height) / 2.0;
    dialog
        .window()
        .set_position(slint::LogicalPosition::new(x, y));
}


/// The articles of a list that shows unread articles only, newest first.
/// A read article stays when `keep` holds its id.
/// An article with no date comes last, and equal dates go by id, highest first.
fn unread_view(articles: Vec<Article>, keep: &HashSet<i64>) -> Vec<Article> {
    let mut view: Vec<Article> =
        articles.into_iter().filter(|a| !a.is_read || keep.contains(&a.id)).collect();
    view.sort_by_key(|a| Reverse((a.published_at, a.id)));
    view
}

/// The id of the first unread article of the list, or of the top article when all are read.
fn first_unread_or_top(articles: &[Article]) -> Option<i64> {
    articles.iter().find(|a| !a.is_read).or(articles.first()).map(|a| a.id)
}

/// The article that Right Arrow from the sidebar opens.
/// It is the first row as shown, and only while no article is open.
fn top_article_to_open(articles: &[Article], open: Option<i64>) -> Option<i64> {
    if open.is_some() {
        return None;
    }
    articles.first().map(|a| a.id)
}

/// Connect the sidebar rows, the toggles and the article selection.
fn connect_selection(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
    window.on_feed_selected({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            let mut s = state.borrow_mut();
            s.select_feed(id as i64);
            if let Some(win) = window_weak.upgrade() {
                show_selection(&win, &s.selected);
                ui_state::refresh(&win, &s);
                if let Some(row) = s.selected_row() {
                    win.invoke_show_sidebar_row(row as i32);
                }
            }
        }
    });

    window.on_folder_selected({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |source_id, id| {
            let mut s = state.borrow_mut();
            s.select_folder(source_id as i64, id as i64);
            if let Some(win) = window_weak.upgrade() {
                show_selection(&win, &s.selected);
                ui_state::refresh(&win, &s);
                if let Some(row) = s.selected_row() {
                    win.invoke_show_sidebar_row(row as i32);
                }
            }
        }
    });

    window.on_source_selected({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            let mut s = state.borrow_mut();
            s.select_source(id as i64);
            if let Some(win) = window_weak.upgrade() {
                show_selection(&win, &s.selected);
                ui_state::refresh(&win, &s);
                if let Some(row) = s.selected_row() {
                    win.invoke_show_sidebar_row(row as i32);
                }
            }
        }
    });

    window.on_starred_selected({
        let state = state.clone();
        let window_weak = window.as_weak();
        move || {
            let mut s = state.borrow_mut();
            s.select_starred();
            if let Some(win) = window_weak.upgrade() {
                show_selection(&win, &s.selected);
                ui_state::refresh(&win, &s);
                if let Some(row) = s.selected_row() {
                    win.invoke_show_sidebar_row(row as i32);
                }
            }
        }
    });

    window.on_folder_toggled({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            let mut s = state.borrow_mut();
            let now_expanded = s
                .source_states
                .iter()
                .flat_map(|ss| &ss.folder_states)
                .find(|fs| fs.folder.id == id as i64)
                .is_none_or(|fs| fs.expanded);
            if let Err(e) = s.store.set_folder_expanded(id as i64, !now_expanded) {
                log::warn!("set_folder_expanded: {e}");
            }
            s.reload_sidebar();
            if let Some(win) = window_weak.upgrade() {
                win.invoke_cancel_drag();
                ui_state::refresh(&win, &s);
            }
        }
    });

    window.on_source_toggled({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            let mut s = state.borrow_mut();
            let now_expanded = s
                .source_states
                .iter()
                .find(|ss| ss.source.id == id as i64)
                .is_none_or(|ss| ss.source.expanded);
            if let Err(e) = s.store.set_source_expanded(id as i64, !now_expanded) {
                log::warn!("set_source_expanded: {e}");
            }
            s.reload_sidebar();
            if let Some(win) = window_weak.upgrade() {
                win.invoke_cancel_drag();
                ui_state::refresh(&win, &s);
            }
        }
    });

    window.on_article_selected({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            if let Some(win) = window_weak.upgrade() {
                select_article_in_window(&state, &win, id, OpenMark::Read);
            }
        }
    });

    window.on_open_first_article({
        let state = state.clone();
        let window_weak = window.as_weak();
        move || {
            let Some(win) = window_weak.upgrade() else { return };
            let id = first_unread_or_top(&state.borrow().current_articles);
            if let Some(id) = id {
                win.invoke_article_selected(id as i32);
            }
        }
    });

    window.on_open_list_top({
        let state = state.clone();
        let window_weak = window.as_weak();
        move || {
            let Some(win) = window_weak.upgrade() else { return };
            let id = {
                let s = state.borrow();
                top_article_to_open(&s.current_articles, s.selected_article)
            };
            if let Some(id) = id {
                win.invoke_article_selected(id as i32);
            }
        }
    });


    connect_navigate_sidebar(window, state);
}

// ── Entry point ───────────────────────────────────────────────────────────────

/// Open the store of the UI, and end a removal that a crash left open.
fn open_store(path: &Path) -> anyhow::Result<SqliteStore> {
    let store = SqliteStore::open(path)?;
    store.clear_removing()?;
    Ok(store)
}

pub fn run() -> anyhow::Result<()> {
    let path = db_path();
    log::info!("database: {}", path.display());

    let store = open_store(&path)?;

    let window_state = WindowState::load(&store)?;
    let saved = SavedSelection::load(&store)?;

    let (tx_cmd, rx_cmd) = tmpsc::unbounded_channel::<SyncCommand>();

    let feed_model: Rc<VecModel<FeedListItem>> = Rc::new(VecModel::default());
    let article_model = Rc::new(ArticleRows::default());

    let window = AppWindow::new()?;
    // Before the first layout, which reads the shown widths and the colors.
    connect_layout(&window);
    connect_colors(&window);
    connect_drag(&window);
    restore_pane_widths(&window, &store)?;
    restore_sidebar_visible(&window, &store)?;
    window.set_feed_items(ModelRc::from(feed_model.clone()));
    window.set_article_items(ModelRc::from(article_model.clone()));

    let (tx_images, rx_images) = tmpsc::unbounded_channel();
    let (tx_build, rx_build) = tmpsc::unbounded_channel();

    let state = Rc::new(RefCell::new(AppState {
        store,
        feed_model,
        article_model,
        dates: DateText::local(),
        tx_cmd,
        images: BodyImages::new(tx_images, tx_build),
        source_states: Vec::new(),
        feed_unread: HashMap::new(),
        starred_unread: 0,
        icons: HashMap::new(),
        current_articles: Vec::new(),
        selected_article: None,
        selected: Selection::None,
        unread_only: false,
        selection_has_articles: false,
        sync_running: false,
        freshrss_error: None,
        removal_sending: false,
    }));

    restore_images_visible(&window, &mut state.borrow_mut())?;
    state.borrow_mut().load_icons();
    state.borrow_mut().reload_sidebar();

    // ── Callbacks ─────────────────────────────────────────────────────────────

    connect_selection(&window, &state);

    // ── Remove feed and source ────────────────────────────────────────────────

    let (tx_account, rx_account) = tmpsc::unbounded_channel();
    let (tx_marks_sent, rx_marks_sent) = tmpsc::unbounded_channel();
    let account_removal = AccountRemoval::new(tx_account.clone(), tx_marks_sent);
    let renames = connect_rename(&window, &state);
    connect_removal(&window, &state, &account_removal, &renames);
    connect_move_feed(&window, &state);

    // ── Add feed ──────────────────────────────────────────────────────────────

    let add_feed_dialog: Rc<RefCell<Option<AddFeedDialog>>> = Rc::new(RefCell::new(None));

    window.on_add_feed_menu({
        let state = state.clone();
        let dialog_holder = add_feed_dialog.clone();
        let window_weak = window.as_weak();
        move || {
            let Ok(dialog) = AddFeedDialog::new() else { return };

            dialog.on_accepted({
                let state = state.clone();
                let window_weak = window_weak.clone();
                move |url| {
                    if let Some(win) = window_weak.upgrade() {
                        add_feed_in_window(&state, &win, url.as_str());
                    }
                }
            });

            dialog.show().ok();
            if let Some(parent) = window_weak.upgrade() {
                center_dialog_on_parent(&parent, &dialog, 420.0, 130.0);
            }
            *dialog_holder.borrow_mut() = Some(dialog);
        }
    });

    window.on_import_opml({
        let state = state.clone();
        let window_weak = window.as_weak();
        move || {
            let state = state.clone();
            let window_weak = window_weak.clone();
            slint::spawn_local(async move {
                let Some(file) = rfd::AsyncFileDialog::new()
                    .set_title("Import OPML")
                    .add_filter("OPML", &["opml", "xml"])
                    .pick_file()
                    .await
                else { return };

                let bytes = file.read().await;
                let xml = match String::from_utf8(bytes) {
                    Ok(s) => s,
                    Err(_) => { log::warn!("import_opml: file is not valid UTF-8"); return; }
                };

                if let Some(win) = window_weak.upgrade() {
                    import_opml_in_window(&state, &win, &xml);
                }
            }).ok();
        }
    });

    let export_message: MessageDialogHolder = Rc::new(RefCell::new(None));

    window.on_export_opml({
        let state = state.clone();
        let window_weak = window.as_weak();
        move || {
            let state = state.clone();
            let window_weak = window_weak.clone();
            let export_message = export_message.clone();
            slint::spawn_local(async move {
                let Some(file) = rfd::AsyncFileDialog::new()
                    .set_title("Export OPML")
                    .add_filter("OPML", &["opml"])
                    .set_file_name("R2S2.opml")
                    .save_file()
                    .await
                else { return };

                if let Some(win) = window_weak.upgrade() {
                    export_opml_in_window(&state, &win, &export_message, file.path());
                }
            }).ok();
        }
    });

    connect_navigate_article(&window, &state);

    connect_mark_all_read(&window, &state);

    connect_next_unread(&window, &state);

    connect_unread_filter(&window, &state);
    connect_toggle_images(&window, &state);

    connect_open_in_browser(&window, &state, |url| open::that(url));
    connect_open_link(&window, |url| open::that(url));
    connect_toggle_star(&window, &state);
    connect_toggle_read(&window, &state);
    connect_mark_below_read(&window, &state);
    connect_select_feed_in_sidebar(&window, &state);
    connect_mark_feed_read(&window, &state);
    connect_copy_article_url(&window, &state);
    connect_copy_feed_url(&window, &state);

    // ── Sync loop ─────────────────────────────────────────────────────────────

    let fetcher = Arc::new(HttpFetcher::new()?);
    let icon_fetcher = Arc::new(HttpIconFetcher::new()?);
    let freshrss = Arc::new(HttpFreshRssApi::new()?);
    let mut rx_update = spawn_sync_loop(path, fetcher, icon_fetcher, freshrss.clone(), rx_cmd);

    // Updates go through `AppState`, so the models on screen stay the ones it holds.
    slint::spawn_local({
        let state = state.clone();
        let window_weak = window.as_weak();
        async move {
            while let Some(update) = rx_update.recv().await {
                let mut state = state.borrow_mut();
                match window_weak.upgrade() {
                    Some(window) => apply_update_to_window(&mut state, update, &window),
                    None => state.apply_update(update),
                }
            }
        }
    })?;

    // ── FreshRSS account ──────────────────────────────────────────────────────

    slint::spawn_local(connect_marks_sent(&window, &state, &account_removal, rx_marks_sent))?;

    let sign_ins = connect_sign_in(&window, &state, tx_account);
    let mut rx_signed_in = spawn_account_thread(freshrss, rx_account);

    slint::spawn_local({
        let state = state.clone();
        let window_weak = window.as_weak();
        async move {
            while let Some(done) = rx_signed_in.recv().await {
                if let Some(window) = window_weak.upgrade() {
                    apply_sign_in(&state, &window, &sign_ins, done);
                }
            }
        }
    })?;

    // ── Article images ────────────────────────────────────────────────────────

    let image_cache = ImageCache::new(images_dir());
    let image_fetcher = Arc::new(HttpImageFetcher::new()?);
    let mut rx_image = spawn_image_loader(image_fetcher, image_cache.clone(), rx_images);
    let mut rx_built = spawn_body_builder(image_cache, rx_build);

    slint::spawn_local({
        let state = state.clone();
        async move {
            while let Some(ImageEvent::Arrived(address)) = rx_image.recv().await {
                state.borrow_mut().images.arrived(&address);
            }
        }
    })?;

    slint::spawn_local({
        let state = state.clone();
        let window_weak = window.as_weak();
        async move {
            while let Some(built) = rx_built.recv().await {
                if let Some(window) = window_weak.upgrade() {
                    apply_built(&mut state.borrow_mut(), built, &window);
                }
            }
        }
    })?;

    // ── Run window ────────────────────────────────────────────────────────────

    // Restore the saved selection (callbacks are now registered).
    restore_saved_selection(&state, &window, &saved);
    ui_state::refresh(&window, &state.borrow());

    // Save window size and panel widths when the window is about to close.
    // This fires for both the title-bar X button and Cmd-Q on macOS.
    connect_close(&window, &state, &account_removal);

    connect_quit(&window, &state, &account_removal);

    connect_refresh(&window, &state);

    // Before show(), so that the window opens at this size and state.
    // Without a saved size, the window opens at its preferred size.
    if let Some(size) = window_state.size {
        window.window().set_size(size);
    }
    window.window().set_maximized(window_state.maximized);
    window.show()?;
    slint::run_event_loop()?;

    Ok(())
}

/// The log line for a feed of an OPML file that the store refused.
fn import_failed_message(url: &str, error: &dyn Display) -> String {
    format!("import_opml: {}: {error}", redacted(url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_failed_message_hides_the_user_info() {
        let message = import_failed_message("https://u:secret@example.com/feed.xml", &"refused");
        assert!(message.contains("example.com/feed.xml") && message.contains("refused"), "{message}");
        assert!(!message.contains("secret"), "{message}");
    }

    /// The local time of the tests is 12:00 on 2026-06-10, in a zone 2 hours ahead of UTC.
    fn test_now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 6, 10, 10, 0, 0).unwrap()
    }

    fn test_zone() -> chrono::FixedOffset {
        chrono::FixedOffset::east_opt(2 * 3600).unwrap()
    }

    fn test_dates() -> DateText {
        DateText::new(test_now, test_zone())
    }

    /// The channels that the image threads read in the app.
    struct ImageChannels {
        commands: tmpsc::UnboundedReceiver<ImageCommand>,
        builds: tmpsc::UnboundedReceiver<BuildRequest>,
    }

    impl ImageChannels {
        /// The commands since the last call: the addresses of each `Open`, and `None` for a `Stop`.
        fn sent(&mut self) -> Vec<Option<Vec<String>>> {
            std::iter::from_fn(|| self.commands.try_recv().ok())
                .map(|command| match command {
                    ImageCommand::Open(addresses) => {
                        Some(addresses.into_iter().map(String::from).collect())
                    }
                    ImageCommand::Stop => None,
                })
                .collect()
        }

        /// The address lists of the `Open` commands since the last call, with no `Stop` among them.
        fn opened(&mut self) -> Vec<Vec<String>> {
            self.sent().into_iter().map(|command| command.expect("no Stop")).collect()
        }

        fn requests(&mut self) -> Vec<BuildRequest> {
            std::iter::from_fn(|| self.builds.try_recv().ok()).collect()
        }

        fn request(&mut self) -> BuildRequest {
            let mut requests = self.requests();
            assert_eq!(requests.len(), 1, "one build request");
            requests.remove(0)
        }
    }

    /// A removal of the FreshRSS source whose commands go nowhere.
    fn test_removal() -> Rc<AccountRemoval> {
        AccountRemoval::new(tmpsc::unbounded_channel().0, tmpsc::unbounded_channel().0)
    }

    fn test_state() -> AppState {
        let (state, channels) = test_state_with_images();
        // The image threads of the app run as long as the state.
        std::mem::forget(channels);
        state
    }

    fn test_state_with_images() -> (AppState, ImageChannels) {
        let (tx_cmd, _rx_cmd) = tmpsc::unbounded_channel();
        let (tx_images, commands) = tmpsc::unbounded_channel();
        let (tx_build, builds) = tmpsc::unbounded_channel();
        let mut state = AppState {
            store: SqliteStore::open_in_memory().unwrap(),
            feed_model: Rc::new(VecModel::default()),
            article_model: Rc::new(ArticleRows::default()),
            dates: test_dates(),
            tx_cmd,
            images: BodyImages::new(tx_images, tx_build),
            source_states: Vec::new(),
            feed_unread: HashMap::new(),
            starred_unread: 0,
            icons: HashMap::new(),
            current_articles: Vec::new(),
            selected_article: None,
            selected: Selection::None,
            unread_only: false,
            selection_has_articles: false,
            sync_running: false,
            freshrss_error: None,
            removal_sending: false,
        };
        state.load_icons();
        state.reload_sidebar();
        (state, ImageChannels { commands, builds })
    }

    fn article(feed_id: i64, guid: &str) -> Article {
        Article {
            id: 0,
            feed_id,
            guid: guid.into(),
            title: Some(guid.into()),
            link: None,
            body: None,
            published_at: None,
            is_read: false,
            is_starred: false,
        }
    }

    /// The unread count of the sidebar row of `kind` and `id`.
    fn shown_unread(s: &AppState, kind: SidebarKind, id: i64) -> i32 {
        let row = s.feed_model.iter().find(|item| item.kind == kind && item.id == id as i32);
        row.unwrap().unread_count
    }

    fn articles_added(s: &mut AppState, feed_id: i64, guid: &str) {
        s.store.upsert_articles(&[article(feed_id, guid)]).unwrap();
        s.apply_update(UiUpdate::ArticlesAdded { feed_id, articles: Vec::new() });
    }

    #[test]
    fn articles_added_reloads_the_selected_feed() {
        let mut s = test_state();
        let feed_id = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();
        s.load_feed(feed_id);

        articles_added(&mut s, feed_id, "new");

        assert_eq!(s.current_articles.len(), 1);
        assert_eq!(s.article_model.row_count(), 1);
        let new_id = s.current_articles[0].id;
        s.mark_read_and_update(new_id);
        assert!(s.article_model.row_data(0).unwrap().is_read);
    }

    #[test]
    fn articles_added_for_another_feed_keeps_the_list() {
        let mut s = test_state();
        let shown = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let other = s.store.insert_feed("https://b.example/feed", None).unwrap();
        s.reload_sidebar();
        s.load_feed(shown);
        // Only a reload of the shown feed would pick this up.
        s.store.upsert_articles(&[article(shown, "unannounced")]).unwrap();

        articles_added(&mut s, other, "other");

        assert!(s.current_articles.is_empty());
        assert_eq!(s.article_model.row_count(), 0);
    }

    #[test]
    fn articles_added_reloads_a_folder_that_shows_the_feed() {
        let mut s = test_state();
        let folder_id = s.store.insert_folder("News").unwrap();
        let feed_id = s.store.insert_feed("https://a.example/feed", Some(folder_id)).unwrap();
        s.reload_sidebar();
        s.load_folder(LOCAL_SOURCE_ID, folder_id);

        articles_added(&mut s, feed_id, "new");

        assert_eq!(s.article_model.row_count(), 1);
    }

    #[test]
    fn unread_count_changed_updates_the_feed_and_its_folder() {
        let mut s = test_state();
        let feed_id = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();

        s.apply_update(UiUpdate::UnreadCountChanged { feed_id, unread: 3 });

        assert_eq!(shown_unread(&s, SidebarKind::Feed, feed_id), 3);
        assert_eq!(shown_unread(&s, SidebarKind::Folder, UNFILED_FOLDER_ID), 3);
    }

    #[test]
    fn unread_count_changed_updates_a_collapsed_folder() {
        let mut s = test_state();
        let folder_id = s.store.insert_folder("News").unwrap();
        let feed_id = s.store.insert_feed("https://a.example/feed", Some(folder_id)).unwrap();
        s.store.set_folder_expanded(folder_id, false).unwrap();
        s.reload_sidebar();
        assert_eq!(s.sidebar_row(SidebarKind::Feed, 1, feed_id as i32), None);

        s.apply_update(UiUpdate::UnreadCountChanged { feed_id, unread: 3 });

        assert_eq!(shown_unread(&s, SidebarKind::Folder, folder_id), 3);
    }

    #[test]
    fn reading_an_article_updates_a_collapsed_folder() {
        let mut s = test_state();
        let folder_id = s.store.insert_folder("News").unwrap();
        let feed_id = s.store.insert_feed("https://a.example/feed", Some(folder_id)).unwrap();
        s.store.upsert_articles(&[article(feed_id, "a"), article(feed_id, "b")]).unwrap();
        s.store.set_folder_expanded(folder_id, false).unwrap();
        s.reload_sidebar();
        s.load_folder(LOCAL_SOURCE_ID, folder_id);
        assert_eq!(shown_unread(&s, SidebarKind::Folder, folder_id), 2);

        s.mark_read_and_update(s.current_articles[0].id);

        assert_eq!(shown_unread(&s, SidebarKind::Folder, folder_id), 1);
    }

    #[test]
    fn a_collapsed_source_shows_and_updates_its_unread_count() {
        let mut s = test_state();
        second_source(&s);
        let feed_id = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(feed_id, "a"), article(feed_id, "b")]).unwrap();
        s.store.set_source_expanded(LOCAL_SOURCE_ID, false).unwrap();
        s.reload_sidebar();
        assert_eq!(shown_unread(&s, SidebarKind::Source, LOCAL_SOURCE_ID), 2);

        s.apply_update(UiUpdate::UnreadCountChanged { feed_id, unread: 5 });

        assert_eq!(shown_unread(&s, SidebarKind::Source, LOCAL_SOURCE_ID), 5);
    }

    fn second_source(s: &AppState) -> i64 {
        s.store.insert_source(SourceKind::Local, "Second").unwrap()
    }

    /// Two sources, each with an unfiled feed that has two articles.
    /// Returns the feed ids, the local one first.
    fn two_unfiled_sources(s: &mut AppState) -> (i64, i64) {
        let second = second_source(s);
        let local_feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let second_feed = s
            .store
            .insert_feed_in_source("https://b.example/feed", None, second)
            .unwrap();
        s.store.upsert_articles(&[article(local_feed, "a1"), article(local_feed, "a2")]).unwrap();
        s.store.upsert_articles(&[article(second_feed, "b1")]).unwrap();
        s.reload_sidebar();
        (local_feed, second_feed)
    }

    fn unfiled_rows(s: &AppState) -> Vec<FeedListItem> {
        s.feed_model
            .iter()
            .filter(|item| item.kind == SidebarKind::Folder && item.id == UNFILED_FOLDER_ID as i32)
            .collect()
    }

    #[test]
    fn two_unfiled_folders_are_two_sidebar_rows() {
        let mut s = test_state();
        let (local_feed, second_feed) = two_unfiled_sources(&mut s);
        let second = s.feed_source_id(second_feed as i32).unwrap();

        let rows = unfiled_rows(&s);
        assert_eq!(rows.iter().map(|r| r.source_id).collect::<Vec<_>>(), [1, second]);
        let local_row = s.sidebar_row(SidebarKind::Folder, 1, -1).unwrap();
        let second_row = s.sidebar_row(SidebarKind::Folder, second, -1).unwrap();
        assert_ne!(local_row, second_row);
        assert_eq!(s.feed_source_id(local_feed as i32), Some(1));
    }

    #[test]
    fn each_unfiled_folder_selects_its_own_articles() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        let second = unfiled_rows(&s)[1].source_id as i64;

        s.load_folder(1, UNFILED_FOLDER_ID);
        assert_eq!(s.article_model.row_count(), 2);

        s.load_folder(second, UNFILED_FOLDER_ID);
        assert_eq!(s.article_model.row_count(), 1);
        assert_eq!(s.selected, Selection::Folder { source_id: second, folder_id: UNFILED_FOLDER_ID });
    }

    #[test]
    fn mark_all_read_of_an_unfiled_folder_stays_in_its_source() {
        let mut s = test_state();
        let (local_feed, second_feed) = two_unfiled_sources(&mut s);
        let second = unfiled_rows(&s)[1].source_id as i64;

        s.load_folder(second, UNFILED_FOLDER_ID);
        s.mark_all_read();

        assert_eq!(s.store.unread_count_for_feed(second_feed).unwrap(), 0);
        assert_eq!(s.store.unread_count_for_feed(local_feed).unwrap(), 2);
        assert_eq!(s.selected, Selection::Folder { source_id: second, folder_id: UNFILED_FOLDER_ID });
    }

    fn source_ids(s: &AppState) -> Vec<i64> {
        s.source_states.iter().map(|ss| ss.source.id).collect()
    }

    fn saved(s: &AppState, key: &str) -> Option<String> {
        s.store.session_load(key).unwrap()
    }

    /// The six saved selection keys, in the order of the spec.
    fn saved_keys(s: &AppState) -> Vec<String> {
        [
            "selected_feed_id",
            "selected_folder_id",
            "selected_folder_source_id",
            "selected_source_id",
            "selected_article_id",
            "selected_starred",
        ]
        .map(|key| saved(s, key).unwrap_or_default())
        .to_vec()
    }

    #[test]
    fn a_selected_source_lists_the_articles_of_all_its_feeds() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        let folder_id = s.store.insert_folder("News").unwrap();
        let foldered = s.store.insert_feed("https://c.example/feed", Some(folder_id)).unwrap();
        s.store.upsert_articles(&[article(foldered, "c1")]).unwrap();
        s.reload_sidebar();

        s.load_source(1);

        assert_eq!(s.selected, Selection::Source(1));
        assert_eq!(s.article_model.row_count(), 3);
        let feeds: Vec<i64> = s.current_articles.iter().map(|a| a.feed_id).collect();
        assert!(feeds.contains(&local_feed) && feeds.contains(&foldered));
        let second = source_ids(&s)[1];
        s.load_source(second);
        assert_eq!(s.article_model.row_count(), 1);
    }

    #[test]
    fn articles_added_reloads_a_source_that_holds_the_feed() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        s.load_source(1);

        articles_added(&mut s, local_feed, "new");

        assert_eq!(s.article_model.row_count(), 3);
    }

    #[test]
    fn articles_added_for_a_feed_of_another_source_keeps_the_source_list() {
        let mut s = test_state();
        let (local_feed, second_feed) = two_unfiled_sources(&mut s);
        s.load_source(1);
        // Only a reload of the source would pick this up.
        s.store.upsert_articles(&[article(local_feed, "unannounced")]).unwrap();

        articles_added(&mut s, second_feed, "other");

        assert_eq!(s.article_model.row_count(), 2);
    }

    #[test]
    fn mark_all_read_of_a_source_stays_in_its_source() {
        let mut s = test_state();
        let (local_feed, second_feed) = two_unfiled_sources(&mut s);
        s.load_source(1);

        s.mark_all_read();

        assert_eq!(s.store.unread_count_for_feed(local_feed).unwrap(), 0);
        assert_eq!(s.store.unread_count_for_feed(second_feed).unwrap(), 1);
        assert!(s.article_model.iter().all(|item| item.is_read));
        assert_eq!(shown_unread(&s, SidebarKind::Source, 1), 0);
        assert_eq!(s.selected, Selection::Source(1));
    }

    #[test]
    fn one_source_shows_no_source_row() {
        let mut s = test_state();
        s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();

        assert!(s.feed_model.iter().all(|item| item.kind != SidebarKind::Source));
        assert_eq!(s.sidebar_row(SidebarKind::Source, 1, 1), None);
    }

    #[test]
    fn two_sources_show_a_row_for_each_source() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);

        let sources = source_ids(&s);
        s.load_source(sources[1]);

        assert_eq!(s.selected_row(), s.sidebar_row(SidebarKind::Source, sources[1] as i32, sources[1] as i32));
        assert!(s.selected_row().is_some());
    }

    /// Three sources, in this order.
    /// The local one has an unread feed, the second has only read articles, the third has an unread feed.
    fn three_sources(s: &mut AppState) -> Vec<i64> {
        let second = second_source(s);
        let third = s.store.insert_source(SourceKind::Local, "Third").unwrap();
        let first_feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let second_feed = s.store.insert_feed_in_source("https://b.example/feed", None, second).unwrap();
        let third_feed = s.store.insert_feed_in_source("https://c.example/feed", None, third).unwrap();
        s.store.upsert_articles(&[article(first_feed, "a")]).unwrap();
        s.store.upsert_articles(&[article(second_feed, "b")]).unwrap();
        s.store.upsert_articles(&[article(third_feed, "c")]).unwrap();
        s.store.mark_all_read_feed(second_feed).unwrap();
        s.reload_sidebar();
        vec![1, second, third]
    }

    #[test]
    fn next_unread_from_a_source_starts_after_the_source_row() {
        let mut s = test_state();
        let sources = three_sources(&mut s);
        s.load_source(sources[1]);
        assert!(s.current_articles.iter().all(|a| a.is_read));

        let row = s.next_unread_row().unwrap();

        let item = s.feed_model.row_data(row).unwrap();
        assert_eq!((item.kind, item.source_id), (SidebarKind::Folder, sources[2] as i32));
    }

    #[test]
    fn next_unread_wraps_past_the_end_and_skips_source_rows() {
        let mut s = test_state();
        let sources = three_sources(&mut s);
        let third_feed = s.store.get_feeds().unwrap().iter().find(|f| f.source_id == sources[2]).unwrap().id;
        s.store.mark_all_read_feed(third_feed).unwrap();
        s.reload_sidebar();
        s.load_source(sources[2]);

        let row = s.next_unread_row().unwrap();

        let item = s.feed_model.row_data(row).unwrap();
        assert_eq!((item.kind, item.source_id), (SidebarKind::Folder, 1));
    }

    #[test]
    fn next_unread_from_a_feed_starts_after_its_row() {
        let mut s = test_state();
        let sources = three_sources(&mut s);
        let third_feed = s.store.get_feeds().unwrap().iter().find(|f| f.source_id == sources[2]).unwrap().id;
        s.load_feed(third_feed);

        let row = s.next_unread_row().unwrap();

        let item = s.feed_model.row_data(row).unwrap();
        assert_eq!((item.kind, item.source_id), (SidebarKind::Folder, 1));
    }

    #[test]
    fn next_unread_with_nothing_unread_finds_no_row() {
        let mut s = test_state();
        let sources = three_sources(&mut s);
        for feed in s.store.get_feeds().unwrap() {
            s.store.mark_all_read_feed(feed.id).unwrap();
        }
        s.reload_sidebar();
        s.load_source(sources[1]);

        assert_eq!(s.next_unread_row(), None);
    }

    #[test]
    fn j_and_k_from_a_source_row_step_from_that_row() {
        let mut s = test_state();
        let sources = three_sources(&mut s);
        s.load_source(sources[1]);
        let row = s.selected_row().unwrap();

        let down = s.sidebar_step_target(1).unwrap();
        assert_eq!(s.sidebar_row(down.kind, down.source_id, down.id), Some(row + 1));
        assert_eq!((down.kind, down.source_id), (SidebarKind::Folder, sources[1] as i32));

        let up = s.sidebar_step_target(-1).unwrap();
        assert_eq!(s.sidebar_row(up.kind, up.source_id, up.id), Some(row - 1));
        assert_eq!(up.source_id, 1);
    }

    #[test]
    fn j_with_nothing_selected_selects_the_starred_row() {
        let mut s = test_state();
        three_sources(&mut s);

        let down = s.sidebar_step_target(1).unwrap();

        assert_eq!(s.sidebar_row(down.kind, down.source_id, down.id), Some(0));
        assert_eq!(down.kind, SidebarKind::Starred);
        let up = s.sidebar_step_target(-1).unwrap();
        assert_eq!(up.kind, SidebarKind::Feed);
    }

    #[test]
    fn selecting_a_feed_saves_its_key_and_clears_the_others() {
        let mut s = test_state();
        s.store.session_save("selected_article_id", "9").unwrap();

        s.select_feed(5);

        assert_eq!(saved_keys(&s), ["5", "-2", "-1", "-1", "-1", "false"]);
    }

    #[test]
    fn selecting_a_folder_saves_its_source() {
        let mut s = test_state();
        s.store.session_save("selected_article_id", "9").unwrap();

        s.select_folder(2, -1);

        assert_eq!(saved_keys(&s), ["-1", "-1", "2", "-1", "-1", "false"]);
    }

    #[test]
    fn selecting_a_source_clears_the_other_keys() {
        let mut s = test_state();
        s.select_folder(2, 7);
        s.store.session_save("selected_article_id", "9").unwrap();

        s.select_source(2);

        assert_eq!(saved_keys(&s), ["-1", "-2", "-1", "2", "-1", "false"]);
    }

    #[test]
    fn selecting_a_feed_or_a_folder_clears_the_source_key() {
        let mut s = test_state();
        s.select_source(2);

        s.select_feed(5);
        assert_eq!(saved(&s, "selected_source_id").as_deref(), Some("-1"));

        s.select_source(2);
        s.select_folder(1, 3);
        assert_eq!(saved_keys(&s), ["-1", "3", "1", "-1", "-1", "false"]);
    }

    #[test]
    fn removing_a_source_clears_the_selection_in_the_state() {
        for selection in ["source", "folder", "feed"] {
            let mut s = test_state();
            let (_, second_feed) = two_unfiled_sources(&mut s);
            let second = source_ids(&s)[1];
            match selection {
                "source" => s.select_source(second),
                "folder" => s.select_folder(second, UNFILED_FOLDER_ID),
                _ => s.select_feed(second_feed),
            }

            assert!(s.remove_source(second));

            assert_eq!(s.selected, Selection::None, "{selection}");
            assert!(s.current_articles.is_empty());
            assert_eq!(s.article_model.row_count(), 0);
        }
    }

    #[test]
    fn show_selection_sets_the_properties_of_each_selection() {
        let window = crate::ui_test::new_window();
        let props = || {
            (
                window.get_selected_feed_id(),
                window.get_selected_folder_source_id(),
                window.get_selected_folder_id(),
                window.get_selected_source_id(),
            )
        };

        show_selection(&window, &Selection::Source(4));
        assert_eq!(props(), (-1, -1, -2, 4));
        show_selection(&window, &Selection::Folder { source_id: 2, folder_id: -1 });
        assert_eq!(props(), (-1, 2, -1, -1));
        show_selection(&window, &Selection::Feed(7));
        assert_eq!(props(), (7, -1, -2, -1));
        show_selection(&window, &Selection::None);
        assert_eq!(props(), (-1, -1, -2, -1));
    }

    #[test]
    fn one_source_has_one_unfiled_row_of_the_local_source() {
        let mut s = test_state();
        s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();

        let rows = unfiled_rows(&s);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].source_id, 1);
        assert!(s.sidebar_row(SidebarKind::Folder, 1, -1).is_some());
    }

    #[test]
    fn the_unread_count_of_an_unfiled_folder_stays_in_its_row() {
        let mut s = test_state();
        let (_, second_feed) = two_unfiled_sources(&mut s);

        s.apply_update(UiUpdate::UnreadCountChanged { feed_id: second_feed, unread: 4 });

        let counts: Vec<i32> = unfiled_rows(&s).iter().map(|r| r.unread_count).collect();
        assert_eq!(counts, [2, 4]);
    }

    #[test]
    fn a_folder_id_equal_to_a_feed_id_names_two_rows() {
        let mut s = test_state();
        let folder_id = s.store.insert_folder("News").unwrap();
        let feed_id = s.store.insert_feed("https://a.example/feed", Some(folder_id)).unwrap();
        assert_eq!(folder_id, feed_id);
        s.reload_sidebar();

        let folder_row = s.sidebar_row(SidebarKind::Folder, 1, folder_id as i32).unwrap();
        let feed_row = s.sidebar_row(SidebarKind::Feed, 1, feed_id as i32).unwrap();
        assert_ne!(folder_row, feed_row);
        s.load_feed(feed_id);
        assert_eq!(s.selected_row(), Some(feed_row));
        s.load_folder(1, folder_id);
        assert_eq!(s.selected_row(), Some(folder_row));
    }

    fn saved_folder(folder: i64, folder_source: i64) -> SavedSelection {
        SavedSelection { folder: folder as i32, folder_source: folder_source as i32, ..SavedSelection::NONE }
    }

    #[test]
    fn removal_clears_a_selection_inside_the_removed_source_only() {
        let mut s = test_state();
        let (local_feed, second_feed) = two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        let after = |selection: Selection, removed| {
            selection_after_source_removal(&selection, removed, &s.source_states)
        };
        let unfiled = |source_id| Selection::Folder { source_id, folder_id: UNFILED_FOLDER_ID };

        for inside in [Selection::Source(second), unfiled(second), Selection::Feed(second_feed)] {
            assert_eq!(after(inside, second), Selection::None);
        }
        for outside in [unfiled(1), Selection::Feed(local_feed), Selection::None] {
            assert_eq!(after(outside.clone(), second), outside);
        }
    }

    #[test]
    fn removal_with_three_sources_keeps_a_selected_source_that_stays_visible() {
        let mut s = test_state();
        let sources = three_sources(&mut s);

        let kept = selection_after_source_removal(&Selection::Source(1), sources[2], &s.source_states);
        assert_eq!(kept, Selection::Source(1));
        let cleared = selection_after_source_removal(&Selection::Source(sources[2]), sources[2], &s.source_states);
        assert_eq!(cleared, Selection::None);
    }

    #[test]
    fn removal_that_leaves_one_source_clears_only_a_selected_source() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        let after = |selection: &Selection| selection_after_source_removal(selection, second, &s.source_states);
        let folder = Selection::Folder { source_id: 1, folder_id: UNFILED_FOLDER_ID };

        assert_eq!(after(&Selection::Source(1)), Selection::None);
        assert_eq!(after(&folder), folder);
        assert_eq!(after(&Selection::Feed(local_feed)), Selection::Feed(local_feed));
    }

    #[test]
    fn removing_a_source_hides_the_last_header_and_clears_a_selected_source() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        s.select_source(1);

        assert!(s.remove_source(second));

        assert!(s.feed_model.iter().all(|item| item.kind != SidebarKind::Source));
        assert_eq!(s.selected, Selection::None);
        assert_eq!(saved_keys(&s), ["-1", "-2", "-1", "-1", "-1", "false"]);
    }

    #[test]
    fn removing_a_source_keeps_a_selected_folder_or_feed_of_the_one_that_remains() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        s.select_folder(1, UNFILED_FOLDER_ID);
        let keys = saved_keys(&s);

        assert!(s.remove_source(second));
        assert_eq!(s.selected, Selection::Folder { source_id: 1, folder_id: UNFILED_FOLDER_ID });
        assert_eq!(s.article_model.row_count(), 2);
        assert_eq!(saved_keys(&s), keys);
        assert!(s.selected_row().is_some());

        s.select_feed(local_feed);
        let second = second_source(&s);
        s.reload_sidebar();
        assert!(s.remove_source(second));
        assert_eq!(s.selected, Selection::Feed(local_feed));
    }

    #[test]
    fn removing_a_source_that_clears_the_selection_sets_the_six_saved_keys_to_none() {
        for selection in ["source", "folder", "feed"] {
            let mut s = test_state();
            let (_, second_feed) = two_unfiled_sources(&mut s);
            let second = source_ids(&s)[1];
            match selection {
                "source" => s.select_source(second),
                "folder" => s.select_folder(second, UNFILED_FOLDER_ID),
                _ => s.select_feed(second_feed),
            }
            s.store.session_save("selected_article_id", "9").unwrap();

            assert!(s.remove_source(second));

            assert_eq!(saved_keys(&s), ["-1", "-2", "-1", "-1", "-1", "false"], "{selection}");
        }
    }

    #[test]
    fn removing_a_source_that_holds_no_selection_keeps_the_selection_and_the_keys() {
        let mut s = test_state();
        let second = s.store.insert_source(SourceKind::Local, "Second").unwrap();
        let third = s.store.insert_source(SourceKind::Local, "Third").unwrap();
        let feed = s.store.insert_feed_in_source("https://b.example/feed", None, second).unwrap();
        s.store.upsert_articles(&[article(feed, "b1")]).unwrap();
        s.reload_sidebar();
        s.select_folder(second, UNFILED_FOLDER_ID);
        s.store.session_save("selected_article_id", "9").unwrap();
        let keys = saved_keys(&s);

        assert!(s.remove_source(third));

        assert_eq!(s.selected, Selection::Folder { source_id: second, folder_id: UNFILED_FOLDER_ID });
        assert_eq!(s.article_model.row_count(), 1);
        assert_eq!(saved_keys(&s), keys);
    }

    #[test]
    fn removing_a_source_in_the_window_closes_the_article_only_when_the_selection_clears() {
        let state = Rc::new(RefCell::new(test_state()));
        let (local_feed, second) = {
            let mut s = state.borrow_mut();
            let (local_feed, _) = two_unfiled_sources(&mut s);
            (local_feed, source_ids(&s)[1])
        };
        let window = crate::ui_test::new_window();
        state.borrow_mut().select_feed(local_feed);
        show_selection(&window, &Selection::Feed(local_feed));
        window.set_selected_article_id(5);
        window.set_article_has_content(true);

        remove_source_in_window(&state, &window, second as i32);
        assert_eq!(window.get_selected_feed_id(), local_feed as i32);
        assert_eq!(window.get_selected_article_id(), 5);
        assert!(window.get_article_has_content());

        let second = {
            let mut s = state.borrow_mut();
            let id = second_source(&s);
            s.reload_sidebar();
            s.select_source(id);
            id
        };
        window.set_selected_article_id(5);
        window.set_article_has_content(true);
        remove_source_in_window(&state, &window, second as i32);
        assert_eq!(window.get_selected_source_id(), -1);
        assert_eq!(window.get_selected_article_id(), -1);
        assert!(!window.get_article_has_content());
    }

    #[test]
    fn removing_the_selected_feed_clears_the_selection_and_keeps_the_saved_keys() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        s.select_feed(local_feed);
        s.store.session_save("selected_article_id", "9").unwrap();
        let keys = saved_keys(&s);

        assert_eq!(s.remove_feed(local_feed, Some(9)), Some(FeedRemoval::SelectionCleared));

        assert_eq!(s.selected, Selection::None);
        assert!(s.current_articles.is_empty());
        assert_eq!(s.article_model.row_count(), 0);
        assert_eq!(saved_keys(&s), keys);
    }

    #[test]
    fn removing_the_last_feed_of_the_selected_unfiled_folder_clears_the_selection() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        s.select_folder(1, UNFILED_FOLDER_ID);
        s.store.session_save("selected_article_id", "9").unwrap();
        let keys = saved_keys(&s);

        assert_eq!(s.remove_feed(local_feed, Some(9)), Some(FeedRemoval::SelectionCleared));

        assert_eq!(s.selected, Selection::None);
        assert!(s.current_articles.is_empty());
        assert_eq!(s.article_model.row_count(), 0);
        assert_eq!(s.sidebar_row(SidebarKind::Folder, 1, -1), None);
        assert_eq!(saved_keys(&s), keys);
    }

    #[test]
    fn removing_a_feed_of_the_selected_unfiled_folder_that_keeps_another_keeps_the_selection() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        let other = s.store.insert_feed("https://c.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(other, "c1")]).unwrap();
        s.reload_sidebar();
        s.select_folder(1, UNFILED_FOLDER_ID);

        assert_eq!(s.remove_feed(local_feed, None), Some(FeedRemoval::Kept));

        assert_eq!(s.selected, Selection::Folder { source_id: 1, folder_id: UNFILED_FOLDER_ID });
        assert_eq!(s.article_model.row_count(), 1);
    }

    #[test]
    fn removing_the_last_feed_of_the_selected_unfiled_folder_clears_the_window() {
        let state = Rc::new(RefCell::new(test_state()));
        let (local_feed, _) = two_unfiled_sources(&mut state.borrow_mut());
        let window = crate::ui_test::new_window();
        state.borrow_mut().select_folder(1, UNFILED_FOLDER_ID);
        show_selection(&window, &Selection::Folder { source_id: 1, folder_id: UNFILED_FOLDER_ID });
        let open = state.borrow().current_articles[0].id as i32;
        window.set_selected_article_id(open);
        window.set_article_has_content(true);

        remove_feed_in_window(&state, &window, local_feed as i32);

        assert_eq!((window.get_selected_folder_id(), window.get_selected_folder_source_id()), (-2, -1));
        assert_eq!(window.get_selected_article_id(), -1);
        assert!(!window.get_article_has_content());
        assert_eq!(state.borrow().selected, Selection::None);
    }

    #[test]
    fn removing_another_feed_keeps_the_selected_feed_and_the_saved_keys() {
        let mut s = test_state();
        let (local_feed, second_feed) = two_unfiled_sources(&mut s);
        s.select_feed(local_feed);
        let keys = saved_keys(&s);

        assert_eq!(s.remove_feed(second_feed, None), Some(FeedRemoval::Kept));

        assert_eq!(s.selected, Selection::Feed(local_feed));
        assert_eq!(s.article_model.row_count(), 2);
        assert_eq!(saved_keys(&s), keys);
    }

    /// A folder with two feeds of one article each.
    fn folder_with_two_feeds(s: &mut AppState) -> (i64, i64, i64) {
        let folder_id = s.store.insert_folder("News").unwrap();
        let a = s.store.insert_feed("https://a.example/feed", Some(folder_id)).unwrap();
        let b = s.store.insert_feed("https://b.example/feed", Some(folder_id)).unwrap();
        s.store.upsert_articles(&[article(a, "a1")]).unwrap();
        s.store.upsert_articles(&[article(b, "b1")]).unwrap();
        s.reload_sidebar();
        (folder_id, a, b)
    }

    #[test]
    fn remove_feed_in_a_folder_reloads_the_list_and_closes_only_its_own_article() {
        let mut s = test_state();
        let (folder_id, a, b) = folder_with_two_feeds(&mut s);
        s.select_folder(1, folder_id);
        let of_feed = |s: &AppState, feed| s.current_articles.iter().find(|x| x.feed_id == feed).unwrap().id;
        let (a_article, b_article) = (of_feed(&s, a), of_feed(&s, b));
        let keys = saved_keys(&s);

        assert_eq!(s.remove_feed(a, Some(b_article)), Some(FeedRemoval::Kept));
        assert_eq!(s.article_model.row_count(), 1);
        assert_eq!(s.current_articles[0].id, b_article);
        assert_eq!(s.selected, Selection::Folder { source_id: 1, folder_id });

        assert_eq!(s.remove_feed(b, Some(b_article)), Some(FeedRemoval::ArticleClosed));
        assert_eq!(s.article_model.row_count(), 0);
        assert_ne!(a_article, b_article);
        assert_eq!(saved_keys(&s), keys);
    }

    #[test]
    fn remove_feed_in_a_source_reloads_the_list_and_closes_only_its_own_article() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        let second = s.store.insert_feed("https://c.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(second, "c1")]).unwrap();
        s.reload_sidebar();
        s.select_source(1);
        assert_eq!(s.article_model.row_count(), 3);
        let open = s.current_articles.iter().find(|a| a.feed_id == second).unwrap().id;
        let keys = saved_keys(&s);

        assert_eq!(s.remove_feed(local_feed, Some(open)), Some(FeedRemoval::Kept));
        assert_eq!(s.article_model.row_count(), 1);

        assert_eq!(s.remove_feed(second, Some(open)), Some(FeedRemoval::ArticleClosed));
        assert_eq!(s.article_model.row_count(), 0);
        assert_eq!(saved_keys(&s), keys);
    }

    #[test]
    fn remove_feed_in_the_window_closes_the_article_of_that_feed() {
        let state = Rc::new(RefCell::new(test_state()));
        let (folder_id, a, b) = folder_with_two_feeds(&mut state.borrow_mut());
        let window = crate::ui_test::new_window();
        state.borrow_mut().select_folder(1, folder_id);
        show_selection(&window, &Selection::Folder { source_id: 1, folder_id });
        let b_article = state.borrow().current_articles.iter().find(|x| x.feed_id == b).unwrap().id;
        window.set_selected_article_id(b_article as i32);
        window.set_article_has_content(true);

        remove_feed_in_window(&state, &window, a as i32);
        assert_eq!(window.get_selected_article_id(), b_article as i32);
        assert!(window.get_article_has_content());
        assert_eq!(window.get_selected_folder_id(), folder_id as i32);

        remove_feed_in_window(&state, &window, b as i32);
        assert_eq!(window.get_selected_article_id(), -1);
        assert!(!window.get_article_has_content());
        assert_eq!(window.get_selected_folder_id(), folder_id as i32);
    }

    #[test]
    fn removing_the_selected_feed_in_the_window_clears_the_selection() {
        let state = Rc::new(RefCell::new(test_state()));
        let (_, a, _) = folder_with_two_feeds(&mut state.borrow_mut());
        let window = crate::ui_test::new_window();
        state.borrow_mut().select_feed(a);
        show_selection(&window, &Selection::Feed(a));
        window.set_article_has_content(true);

        remove_feed_in_window(&state, &window, a as i32);

        assert_eq!(state.borrow().selected, Selection::None);
        assert_eq!(window.get_selected_feed_id(), -1);
        assert!(!window.get_article_has_content());
    }

    #[test]
    fn a_removal_from_the_context_menu_acts_on_its_own_row() {
        let state = Rc::new(RefCell::new(test_state()));
        let (local_feed, second_feed) = two_unfiled_sources(&mut state.borrow_mut());
        let window = crate::ui_test::new_window();
        state.borrow_mut().select_feed(local_feed);
        show_selection(&window, &Selection::Feed(local_feed));
        window.set_selected_article_id(7);
        window.set_article_has_content(true);

        remove_feed_in_window(&state, &window, second_feed as i32);

        assert_eq!(state.borrow().selected, Selection::Feed(local_feed));
        assert_eq!(window.get_selected_feed_id(), local_feed as i32);
        assert_eq!(window.get_selected_article_id(), 7);
        assert!(window.get_article_has_content());
        assert_eq!(state.borrow().article_model.row_count(), 2);
        assert!(state.borrow().store.get_feeds().unwrap().iter().all(|f| f.id != second_feed));
    }

    #[test]
    fn restore_selects_a_saved_source() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];

        let saved = SavedSelection { source: second as i32, ..SavedSelection::NONE };
        assert_eq!(restore_selection(&saved, &s.source_states), Selection::Source(second));
    }

    #[test]
    fn restore_ignores_a_missing_or_hidden_source() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        let gone = SavedSelection { source: 99, ..SavedSelection::NONE };
        assert_eq!(restore_selection(&gone, &s.source_states), Selection::None);

        let second = source_ids(&s)[1];
        s.store.delete_source(second).unwrap();
        s.reload_sidebar();
        let hidden = SavedSelection { source: 1, ..SavedSelection::NONE };
        assert_eq!(restore_selection(&hidden, &s.source_states), Selection::None);
    }

    #[test]
    fn restore_selects_a_saved_feed_that_exists() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);

        let saved = SavedSelection { feed: local_feed as i32, ..SavedSelection::NONE };
        assert_eq!(restore_selection(&saved, &s.source_states), Selection::Feed(local_feed));
    }

    #[test]
    fn restore_of_a_gone_feed_selects_nothing_and_no_article() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        let asked = Rc::new(RefCell::new(Vec::new()));
        window.on_feed_selected({
            let asked = asked.clone();
            move |id| asked.borrow_mut().push(("feed", id))
        });
        window.on_article_selected({
            let asked = asked.clone();
            move |id| asked.borrow_mut().push(("article", id))
        });

        let saved = SavedSelection { feed: 99, article: 4, ..SavedSelection::NONE };
        assert_eq!(restore_selection(&saved, &state.borrow().source_states), Selection::None);
        restore_saved_selection(&state, &window, &saved);

        assert!(asked.borrow().is_empty());
    }

    #[test]
    fn restore_selects_the_saved_article_after_the_selection() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        let saved_id = stored_id(&s, local_feed, "a2");
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        connect_selection(&window, &state);

        let saved = SavedSelection { feed: local_feed as i32, article: saved_id as i32, ..SavedSelection::NONE };
        restore_saved_selection(&state, &window, &saved);

        assert_eq!(state.borrow().selected, Selection::Feed(local_feed));
        assert_eq!(state.borrow().selected_article, Some(saved_id));
        assert_eq!(window.get_selected_article_id(), saved_id as i32);
    }

    #[test]
    fn restore_with_nothing_selected_does_not_restore_the_article() {
        let state = Rc::new(RefCell::new(test_state()));
        let window = crate::ui_test::new_window();
        let asked = Rc::new(std::cell::Cell::new(false));
        window.on_article_selected({
            let asked = asked.clone();
            move |_| asked.set(true)
        });

        let saved = SavedSelection { article: 4, ..SavedSelection::NONE };
        restore_saved_selection(&state, &window, &saved);

        assert!(!asked.get());
    }

    #[test]
    fn restore_checks_the_feed_then_the_folder_then_the_source_then_the_starred_row() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        let folder_id = s.store.insert_folder("News").unwrap();
        s.store.insert_feed("https://c.example/feed", Some(folder_id)).unwrap();
        s.reload_sidebar();
        let all = SavedSelection {
            feed: local_feed as i32,
            folder: folder_id as i32,
            folder_source: 1,
            source: second as i32,
            article: -1,
            starred: true,
        };

        assert_eq!(restore_selection(&all, &s.source_states), Selection::Feed(local_feed));

        let no_feed = SavedSelection { feed: -1, ..all };
        let folder = Selection::Folder { source_id: 1, folder_id };
        assert_eq!(restore_selection(&no_feed, &s.source_states), folder);

        let no_folder = SavedSelection { feed: -1, folder: -2, folder_source: -1, ..all };
        assert_eq!(restore_selection(&no_folder, &s.source_states), Selection::Source(second));

        let no_source = SavedSelection { source: -1, ..no_folder };
        assert_eq!(restore_selection(&no_source, &s.source_states), Selection::Starred);

        let nothing = SavedSelection { starred: false, ..no_source };
        assert_eq!(restore_selection(&nothing, &s.source_states), Selection::None);
    }

    #[test]
    fn restore_stops_at_the_first_key_even_when_its_target_is_gone() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];

        let gone_feed = SavedSelection { feed: 99, folder: -1, folder_source: 1, source: second as i32, article: -1, starred: false };
        assert_eq!(restore_selection(&gone_feed, &s.source_states), Selection::None);
        let gone_folder = SavedSelection { feed: -1, folder: 99, folder_source: 1, source: second as i32, article: -1, starred: false };
        assert_eq!(restore_selection(&gone_folder, &s.source_states), Selection::None);
    }

    #[test]
    fn restore_takes_a_real_folder_from_its_id_whatever_the_folder_source_holds() {
        let mut s = test_state();
        let second = second_source(&s);
        let folder_id = s.store.insert_folder_in_source("News", second).unwrap();
        s.reload_sidebar();
        let expected = Selection::Folder { source_id: second, folder_id };

        for folder_source in [-1, 1, second, 99] {
            let saved = saved_folder(folder_id, folder_source);
            assert_eq!(restore_selection(&saved, &s.source_states), expected, "{folder_source}");
        }
    }

    #[test]
    fn restore_of_a_real_folder_that_is_gone_selects_nothing() {
        let mut s = test_state();
        let folder_id = s.store.insert_folder("News").unwrap();
        s.reload_sidebar();
        s.store.delete_folder(folder_id).unwrap();
        s.reload_sidebar();

        let saved = saved_folder(folder_id, 1);
        assert_eq!(restore_selection(&saved, &s.source_states), Selection::None);
    }

    #[test]
    fn restore_gives_the_unfiled_folder_of_the_local_source_when_no_source_is_saved() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        let local = Selection::Folder { source_id: 1, folder_id: UNFILED_FOLDER_ID };

        assert_eq!(restore_selection(&saved_folder(-1, -1), &s.source_states), local);
        assert_eq!(restore_selection(&SavedSelection { folder: -1, ..SavedSelection::NONE }, &s.source_states), local);
    }

    #[test]
    fn restore_gives_the_unfiled_folder_of_the_saved_source() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        assert_eq!(second, 2);

        let restored = restore_selection(&saved_folder(-1, 2), &s.source_states);

        assert_eq!(restored, Selection::Folder { source_id: 2, folder_id: UNFILED_FOLDER_ID });
    }

    #[test]
    fn restore_of_an_unfiled_folder_that_no_source_lists_selects_nothing() {
        let mut s = test_state();
        let second = second_source(&s);
        let feed = s.store.insert_feed_in_source("https://b.example/feed", None, second).unwrap();
        s.reload_sidebar();

        // The local source lists no Unfiled folder.
        assert_eq!(restore_selection(&saved_folder(-1, -1), &s.source_states), Selection::None);
        assert_eq!(restore_selection(&saved_folder(-1, 1), &s.source_states), Selection::None);

        s.store.delete_feed(feed).unwrap();
        s.reload_sidebar();
        assert_eq!(restore_selection(&saved_folder(-1, second), &s.source_states), Selection::None);
    }

    #[test]
    fn restore_selects_a_saved_folder_of_a_second_source() {
        let mut s = test_state();
        let second = second_source(&s);
        let folder_id = s.store.insert_folder_in_source("News", second).unwrap();
        s.reload_sidebar();
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        let asked = Rc::new(std::cell::Cell::new((0, 0)));
        window.on_folder_selected({
            let asked = asked.clone();
            let state = state.clone();
            move |source_id, id| {
                asked.set((source_id, id));
                state.borrow_mut().load_folder(source_id as i64, id as i64);
            }
        });

        restore_saved_selection(&state, &window, &saved_folder(folder_id, -1));

        assert_eq!(asked.get(), (second as i32, folder_id as i32));
        let s = state.borrow();
        assert_eq!(s.selected, Selection::Folder { source_id: second, folder_id });
        assert!(s.selected_row().is_some());
    }

    #[test]
    fn restore_selects_a_saved_source_through_the_window() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        let asked = Rc::new(std::cell::Cell::new(-1));
        window.on_source_selected({
            let asked = asked.clone();
            move |id| asked.set(id)
        });

        restore_saved_selection(&state, &window, &SavedSelection { source: second as i32, ..SavedSelection::NONE });

        assert_eq!(asked.get(), second as i32);
    }

    #[test]
    fn sidebar_row_matches_the_kind_and_the_id() {
        let mut s = test_state();
        let folder_id = s.store.insert_folder("News").unwrap();
        let feed_id = s.store.insert_feed("https://a.example/feed", Some(folder_id)).unwrap();
        // The same number names a folder and a feed.
        assert_eq!(folder_id, feed_id);
        s.reload_sidebar();

        let item = |row| {
            let item = s.feed_model.row_data(row).unwrap();
            (item.kind, item.id as i64)
        };
        let folder_row = s.sidebar_row(SidebarKind::Folder, 1, folder_id as i32).unwrap();
        assert_eq!(item(folder_row), (SidebarKind::Folder, folder_id));
        let feed_row = s.sidebar_row(SidebarKind::Feed, 1, feed_id as i32).unwrap();
        assert_eq!(item(feed_row), (SidebarKind::Feed, feed_id));
        assert_eq!(s.sidebar_row(SidebarKind::Feed, 1, feed_id as i32 + 1), None);
    }

    #[test]
    fn window_state_starts_without_a_size() {
        let store = SqliteStore::open_in_memory().unwrap();
        let state = WindowState::load(&store).unwrap();
        assert_eq!(state, WindowState { size: None, maximized: false });
    }

    #[test]
    fn a_saved_window_width_below_660_is_raised_to_660() {
        let store = SqliteStore::open_in_memory().unwrap();
        store.session_save("window_height", "700").unwrap();
        for saved in ["640", "500", "659"] {
            store.session_save("window_width", saved).unwrap();
            let state = WindowState::load(&store).unwrap();
            assert_eq!(state.size.map(|s| (s.width, s.height)), Some((660.0, 700.0)), "saved {saved}");
        }
        store.session_save("window_width", "661").unwrap();
        assert_eq!(WindowState::load(&store).unwrap().size.map(|s| s.width), Some(661.0));
    }

    #[test]
    fn window_state_raises_a_size_below_the_minimum_and_keeps_the_saved_values() {
        let store = SqliteStore::open_in_memory().unwrap();
        store.session_save("window_width", "500").unwrap();
        store.session_save("window_height", "300").unwrap();
        let size = |state: WindowState| state.size.map(|s| (s.width, s.height));
        assert_eq!(size(WindowState::load(&store).unwrap()), Some((660.0, 400.0)));
        assert_eq!(store.session_load("window_width").unwrap().as_deref(), Some("500"));
        assert_eq!(store.session_load("window_height").unwrap().as_deref(), Some("300"));

        store.session_save("window_height", "900").unwrap();
        assert_eq!(size(WindowState::load(&store).unwrap()), Some((660.0, 900.0)));
        store.session_save("window_width", "1300").unwrap();
        store.session_save("window_height", "300").unwrap();
        assert_eq!(size(WindowState::load(&store).unwrap()), Some((1300.0, 400.0)));
        store.session_save("window_width", "900").unwrap();
        store.session_save("window_height", "600").unwrap();
        assert_eq!(size(WindowState::load(&store).unwrap()), Some((900.0, 600.0)));
    }

    #[test]
    fn window_state_keeps_the_last_normal_size() {
        let store = SqliteStore::open_in_memory().unwrap();
        let normal = WindowState { size: Some(slint::LogicalSize::new(900., 600.)), maximized: false };
        normal.save(&store).unwrap();
        assert_eq!(WindowState::load(&store).unwrap(), normal);

        WindowState { size: None, maximized: true }.save(&store).unwrap();
        let state = WindowState::load(&store).unwrap();
        assert_eq!(state, WindowState { size: normal.size, maximized: true });

        normal.save(&store).unwrap();
        assert!(!WindowState::load(&store).unwrap().maximized);
    }

    #[test]
    fn step_stays_inside_the_rows() {
        assert_eq!(step(None, 1, 5), 0);
        assert_eq!(step(None, -1, 5), 4);
        assert_eq!(step(Some(2), 1, 5), 3);
        assert_eq!(step(Some(2), -1, 5), 1);
        assert_eq!(step(Some(0), -1, 5), 0);
        assert_eq!(step(Some(4), 1, 5), 4);
    }

    #[test]
    fn sync_events_set_sync_running() {
        let mut s = test_state();
        assert!(!s.sync_running);

        s.apply_update(UiUpdate::SyncStarted);
        assert!(s.sync_running);
        assert!(ui_state::ui_state(&s).sync_running);

        s.apply_update(UiUpdate::SyncDone);
        assert!(!s.sync_running);
        assert!(!ui_state::ui_state(&s).sync_running);
    }

    #[test]
    fn a_sync_update_reaches_the_window() {
        let mut s = test_state();
        let window = crate::ui_test::new_window();

        apply_update_to_window(&mut s, UiUpdate::SyncStarted, &window);
        assert!(window.get_sync_running());

        apply_update_to_window(&mut s, UiUpdate::SyncDone, &window);
        assert!(!window.get_sync_running());
    }

    #[test]
    fn import_opml_queues_every_feed() {
        let mut s = test_state();
        let (tx_cmd, mut rx_cmd) = tmpsc::unbounded_channel();
        s.tx_cmd = tx_cmd;
        let outlines: String = (0..100)
            .map(|i| format!("<outline xmlUrl=\"https://f{i}.example/feed\"/>\n"))
            .collect();

        s.import_opml(&format!("<opml>\n<body>\n{outlines}</body>\n</opml>"));

        let mut queued = 0;
        while let Ok(command) = rx_cmd.try_recv() {
            assert!(matches!(command, SyncCommand::AddFeed(_)));
            queued += 1;
        }
        assert_eq!(queued, 100);
        assert_eq!(s.store.get_feeds().unwrap().len(), 100);
    }

    #[test]
    fn feed_meta_updated_sets_the_title() {
        let mut s = test_state();
        let feed_id = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();

        s.apply_update(UiUpdate::FeedMetaUpdated {
            feed_id,
            title: "A".into(),
            site_url: None,
        });

        let row = s
            .feed_model
            .iter()
            .find(|item| item.kind == SidebarKind::Feed && item.id == feed_id as i32)
            .unwrap();
        assert_eq!(row.title, "A");
    }

    #[test]
    fn removal_text_names_a_feed_and_says_the_removal_is_local() {
        let (title, subject, detail) = removal_text(RemovalLoss::Feed { starred: 0 }, "Example");
        assert_eq!(title, "Remove Feed");
        assert_eq!(subject, "Remove the feed “Example”?");
        assert_eq!(detail, "Its articles are removed with it. This removes it from R2S2 only.");
    }

    #[test]
    fn removal_text_names_a_local_source_and_what_goes_with_it() {
        let (title, subject, detail) = removal_text(RemovalLoss::Source { starred: 0 }, "Mine");
        assert_eq!(title, "Remove Source");
        assert_eq!(subject, "Remove the source “Mine”?");
        assert_eq!(
            detail,
            "Its feeds, its folders and their articles are removed with it. This removes it from R2S2 only."
        );
    }

    /// Two sources with a feed each, and a removal dialog open for the feed of the second source.
    /// Returns the id of that feed.
    fn open_removal_dialog_for_the_second_feed(
    ) -> (Rc<RefCell<AppState>>, AppWindow, RemovalDialogHolder, i64) {
        let state = Rc::new(RefCell::new(test_state()));
        let (_, second_feed) = two_unfiled_sources(&mut state.borrow_mut());
        let window = crate::ui_test::new_window();
        let holder = connect_removal(&window, &state, &test_removal(), &RenameDialogHolder::default());
        window.invoke_remove_feed(second_feed as i32);
        holder
            .borrow()
            .as_ref()
            .expect("the dialog opens")
            .window()
            .dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(true));
        (state, window, holder, second_feed)
    }

    fn feed_exists(state: &Rc<RefCell<AppState>>, feed_id: i64) -> bool {
        state.borrow().store.get_feeds().unwrap().iter().any(|f| f.id == feed_id)
    }

    fn click_dialog_button(dialog: &ConfirmRemoveDialog, label: &str) {
        i_slint_backend_testing::ElementQuery::from_root(dialog)
            .match_accessible_label(label)
            .find_first()
            .unwrap_or_else(|| panic!("no button {label}"))
            .invoke_accessible_default_action();
    }

    #[test]
    fn the_context_menu_opens_the_dialog_and_removes_nothing() {
        let (state, _window, holder, feed) = open_removal_dialog_for_the_second_feed();

        let holder = holder.borrow();
        let dialog = holder.as_ref().expect("the dialog opens");
        assert!(dialog.window().is_visible());
        assert_eq!(dialog.get_heading(), "Remove Feed");
        assert_eq!(
            dialog.get_detail(),
            "Its articles are removed with it. This removes it from R2S2 only."
        );
        assert!(feed_exists(&state, feed));
    }

    #[test]
    fn a_second_removal_hides_the_first_dialog() {
        let (state, window, holder, feed) = open_removal_dialog_for_the_second_feed();
        let first = holder.borrow().as_ref().unwrap().clone_strong();

        window.invoke_remove_feed(feed as i32);

        assert!(!first.window().is_visible());
        assert!(holder.borrow().as_ref().unwrap().window().is_visible());
        assert!(feed_exists(&state, feed));
    }

    #[test]
    fn cancel_has_the_initial_focus() {
        let (_state, _window, holder, _) = open_removal_dialog_for_the_second_feed();

        let holder = holder.borrow();
        let dialog = holder.as_ref().unwrap();
        assert!(dialog.get_cancel_has_focus());
    }

    #[test]
    fn cancel_removes_nothing_and_closes_the_dialog() {
        let (state, _window, holder, feed) = open_removal_dialog_for_the_second_feed();

        let holder = holder.borrow();
        let dialog = holder.as_ref().unwrap();
        click_dialog_button(dialog, "Cancel");

        assert!(!dialog.window().is_visible());
        assert!(feed_exists(&state, feed));
    }

    #[test]
    fn escape_removes_nothing_and_closes_the_dialog() {
        let (state, _window, holder, feed) = open_removal_dialog_for_the_second_feed();

        let holder = holder.borrow();
        let dialog = holder.as_ref().unwrap();
        dialog.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {
            text: slint::platform::Key::Escape.into(),
        });

        assert!(!dialog.window().is_visible());
        assert!(feed_exists(&state, feed));
    }

    #[test]
    fn enter_with_the_initial_focus_removes_nothing() {
        let (state, _window, holder, feed) = open_removal_dialog_for_the_second_feed();

        let holder = holder.borrow();
        let dialog = holder.as_ref().unwrap();
        for event in [
            slint::platform::WindowEvent::KeyPressed { text: slint::platform::Key::Return.into() },
            slint::platform::WindowEvent::KeyReleased { text: slint::platform::Key::Return.into() },
        ] {
            dialog.window().dispatch_event(event);
        }

        assert!(!dialog.window().is_visible());
        assert!(feed_exists(&state, feed));
    }

    #[test]
    fn escape_cancels_while_the_remove_button_has_the_focus() {
        let (state, _window, holder, feed) = open_removal_dialog_for_the_second_feed();

        let holder = holder.borrow();
        let dialog = holder.as_ref().unwrap();
        let press = |key: slint::platform::Key| {
            dialog.window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text: key.into() });
            dialog.window().dispatch_event(slint::platform::WindowEvent::KeyReleased { text: key.into() });
        };
        press(slint::platform::Key::Tab);
        assert!(!dialog.get_cancel_has_focus());
        press(slint::platform::Key::Escape);

        assert!(!dialog.window().is_visible());
        assert!(feed_exists(&state, feed));
    }

    #[test]
    fn remove_removes_the_feed_and_closes_the_dialog() {
        let (state, _window, holder, feed) = open_removal_dialog_for_the_second_feed();

        let holder = holder.borrow();
        let dialog = holder.as_ref().unwrap();
        click_dialog_button(dialog, "Remove");

        assert!(!dialog.window().is_visible());
        assert!(!feed_exists(&state, feed));
    }

    #[test]
    fn the_dialog_removes_the_source_it_was_opened_for() {
        let state = Rc::new(RefCell::new(test_state()));
        two_unfiled_sources(&mut state.borrow_mut());
        let second = source_ids(&state.borrow())[1];
        let window = crate::ui_test::new_window();
        let holder = connect_removal(&window, &state, &test_removal(), &RenameDialogHolder::default());

        window.invoke_remove_source(second as i32);
        {
            let holder = holder.borrow();
            let dialog = holder.as_ref().expect("the dialog opens");
            assert_eq!(dialog.get_heading(), "Remove Source");
            assert_eq!(dialog.get_subject(), "Remove the source “Second”?");
            click_dialog_button(dialog, "Cancel");
        }
        assert_eq!(source_ids(&state.borrow()).len(), 2);

        window.invoke_remove_source(second as i32);
        click_dialog_button(holder.borrow().as_ref().unwrap(), "Remove");
        assert_eq!(source_ids(&state.borrow()), [LOCAL_SOURCE_ID]);
    }

    /// Stars the articles of `feed` that have these guids.
    fn star_guids(state: &Rc<RefCell<AppState>>, feed: i64, guids: &[&str]) {
        let s = state.borrow();
        for a in s.store.get_articles_for_feed(feed).unwrap() {
            if guids.contains(&a.guid.as_str()) {
                s.store.set_starred(a.id, true).unwrap();
            }
        }
    }

    fn open_dialog_detail(window: &AppWindow, holder: &RemovalDialogHolder, feed: i64) -> String {
        window.invoke_remove_feed(feed as i32);
        let dialog = holder.borrow();
        dialog.as_ref().expect("the dialog opens").get_detail().to_string()
    }

    #[test]
    fn the_remove_feed_dialog_names_n_starred_articles_for_two_or_more() {
        let state = Rc::new(RefCell::new(test_state()));
        let (local_feed, _) = two_unfiled_sources(&mut state.borrow_mut());
        star_guids(&state, local_feed, &["a1", "a2"]);
        let window = crate::ui_test::new_window();
        let holder = connect_removal(&window, &state, &test_removal(), &RenameDialogHolder::default());

        assert_eq!(
            open_dialog_detail(&window, &holder, local_feed),
            "Its articles are removed with it. 2 starred articles go with it. This removes it from R2S2 only."
        );
    }

    #[test]
    fn the_remove_feed_dialog_says_1_starred_article_goes_with_it_for_one() {
        let state = Rc::new(RefCell::new(test_state()));
        let (local_feed, _) = two_unfiled_sources(&mut state.borrow_mut());
        star_guids(&state, local_feed, &["a1"]);
        let window = crate::ui_test::new_window();
        let holder = connect_removal(&window, &state, &test_removal(), &RenameDialogHolder::default());

        assert_eq!(
            open_dialog_detail(&window, &holder, local_feed),
            "Its articles are removed with it. 1 starred article goes with it. This removes it from R2S2 only."
        );
    }

    #[test]
    fn the_remove_dialog_with_no_starred_article_is_as_it_was() {
        let state = Rc::new(RefCell::new(test_state()));
        let (local_feed, second_feed) = two_unfiled_sources(&mut state.borrow_mut());
        star_guids(&state, local_feed, &["a1"]);
        let window = crate::ui_test::new_window();
        let holder = connect_removal(&window, &state, &test_removal(), &RenameDialogHolder::default());

        assert_eq!(
            open_dialog_detail(&window, &holder, second_feed),
            "Its articles are removed with it. This removes it from R2S2 only."
        );
    }

    #[test]
    fn the_count_line_comes_after_the_lines_that_say_what_goes_and_before_this_removes_it_from_r2s2_only() {
        for (loss, goes) in [
            (RemovalLoss::Feed { starred: 3 }, "Its articles are removed with it."),
            (RemovalLoss::Source { starred: 3 }, "Its feeds, its folders and their articles are removed with it."),
        ] {
            let (_, _, detail) = removal_text(loss, "X");
            assert_eq!(
                detail,
                format!("{goes} 3 starred articles go with it. This removes it from R2S2 only.")
            );
        }
    }

    #[test]
    fn the_remove_source_dialog_counts_the_starred_articles_of_all_its_feeds() {
        let state = Rc::new(RefCell::new(test_state()));
        let (local_feed, _) = two_unfiled_sources(&mut state.borrow_mut());
        let second = source_ids(&state.borrow())[1];
        let extra = state.borrow().store.insert_feed_in_source("https://c.example/feed", None, second).unwrap();
        state.borrow().store.upsert_articles(&[article(extra, "c1")]).unwrap();
        let second_feed = state.borrow().store.get_feeds().unwrap().iter().find(|f| f.url == "https://b.example/feed").unwrap().id;
        star_guids(&state, second_feed, &["b1"]);
        star_guids(&state, extra, &["c1"]);
        star_guids(&state, local_feed, &["a1"]);
        state.borrow_mut().reload_sidebar();
        let window = crate::ui_test::new_window();
        let holder = connect_removal(&window, &state, &test_removal(), &RenameDialogHolder::default());

        window.invoke_remove_source(second as i32);

        assert_eq!(
            holder.borrow().as_ref().unwrap().get_detail(),
            "Its feeds, its folders and their articles are removed with it. 2 starred articles go with it. This removes it from R2S2 only."
        );
    }

    #[test]
    fn the_dialog_count_is_read_when_the_dialog_opens_and_not_when_the_user_clicks_remove() {
        let state = Rc::new(RefCell::new(test_state()));
        let (local_feed, _) = two_unfiled_sources(&mut state.borrow_mut());
        star_guids(&state, local_feed, &["a1"]);
        let window = crate::ui_test::new_window();
        let holder = connect_removal(&window, &state, &test_removal(), &RenameDialogHolder::default());
        let before = open_dialog_detail(&window, &holder, local_feed);

        star_guids(&state, local_feed, &["a2"]);

        assert_eq!(holder.borrow().as_ref().unwrap().get_detail(), before);
        assert!(before.contains("1 starred article goes with it."));
        window.invoke_remove_feed(local_feed as i32);
        assert!(holder.borrow().as_ref().unwrap().get_detail().contains("2 starred articles go with it."));
    }

    // ── Actions ───────────────────────────────────────────────────────────────

    fn actions_of(s: &AppState) -> crate::actions::Actions {
        ui_state::ui_state(s).actions
    }

    fn reason_of(state: crate::actions::ActionState) -> (bool, &'static str) {
        (state.enabled, state.reason)
    }

    /// A feed with one article per link, unread.
    /// Returns the feed id.
    fn feed_with_linked_articles(s: &mut AppState, links: &[Option<&str>]) -> i64 {
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let articles: Vec<Article> = links
            .iter()
            .enumerate()
            .map(|(i, link)| Article { link: link.map(String::from), ..article(feed, &format!("g{i}")) })
            .collect();
        s.store.upsert_articles(&articles).unwrap();
        s.reload_sidebar();
        feed
    }

    fn article_id(s: &AppState, guid: &str) -> i32 {
        s.current_articles.iter().find(|a| a.guid == guid).unwrap().id as i32
    }

    #[test]
    fn next_unread_follows_an_unread_count_change() {
        let mut s = test_state();
        let feed_id = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();
        assert_eq!(reason_of(actions_of(&s).next_unread), (false, "No unread articles."));

        s.apply_update(UiUpdate::UnreadCountChanged { feed_id, unread: 3 });
        assert_eq!(reason_of(actions_of(&s).next_unread), (true, ""));

        s.apply_update(UiUpdate::UnreadCountChanged { feed_id, unread: 0 });
        assert_eq!(reason_of(actions_of(&s).next_unread), (false, "No unread articles."));
    }

    #[test]
    fn next_unread_follows_reading_and_mark_all_read() {
        let mut s = test_state();
        let feed = feed_with_linked_articles(&mut s, &[None, None]);
        assert!(actions_of(&s).next_unread.enabled);
        s.load_feed(feed);

        s.mark_read_and_update(s.current_articles[0].id);
        assert!(actions_of(&s).next_unread.enabled);

        s.mark_all_read();
        assert!(!actions_of(&s).next_unread.enabled);
    }

    #[test]
    fn the_actions_follow_the_selection() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        let folder_id = s.store.insert_folder("News").unwrap();
        s.store.insert_feed("https://c.example/feed", Some(folder_id)).unwrap();
        s.reload_sidebar();
        let enabled = |s: &AppState| {
            let a = actions_of(s);
            [a.mark_all_read, a.remove_feed, a.rename_folder, a.remove_source].map(|x| x.enabled)
        };
        assert_eq!(enabled(&s), [false, false, false, false]);

        s.select_feed(local_feed);
        assert_eq!(enabled(&s), [true, true, false, false]);
        s.select_folder(1, folder_id);
        assert_eq!(enabled(&s), [true, false, true, false]);
        s.select_folder(1, UNFILED_FOLDER_ID);
        assert_eq!(enabled(&s), [true, false, false, false]);
        s.select_source(1);
        assert_eq!(enabled(&s), [true, false, false, false]);
        s.select_source(second);
        assert_eq!(enabled(&s), [true, false, false, true]);
    }

    type Calls = Rc<RefCell<Vec<String>>>;

    fn recording_opener() -> (Calls, impl Fn(&str) -> std::io::Result<()> + 'static) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let rec = calls.clone();
        (calls, move |url: &str| {
            rec.borrow_mut().push(url.to_string());
            Ok(())
        })
    }

    #[test]
    fn is_web_link_accepts_https_http_and_mailto_in_lower_case() {
        assert!(is_web_link("https://a.example/x"));
        assert!(is_web_link("http://a.example/x"));
        assert!(is_web_link("mailto:a@a.example"));
    }

    #[test]
    fn is_web_link_refuses_file_javascript_ftp_upper_case_relative_and_empty_links() {
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "ftp://a.example/x",
            "HTTPS://a.example/x",
            "Mailto:a@a.example",
            "/relative/path",
            "a.example/x",
            " https://a.example/x",
            "",
        ] {
            assert!(!is_web_link(url), "{url}");
        }
    }

    #[test]
    fn open_in_browser_opens_a_checked_link_and_refuses_the_others() {
        let mut s = test_state();
        let feed = feed_with_linked_articles(&mut s, &[Some("https://a.example/1"), Some("file:///etc/passwd")]);
        s.load_feed(feed);
        let good = article_id(&s, "g0");
        let bad = article_id(&s, "g1");
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        let (calls, opener) = recording_opener();
        connect_open_in_browser(&window, &state, opener);

        select_article_in_window(&state, &window, good, OpenMark::Read);
        window.invoke_open_in_browser();
        assert_eq!(*calls.borrow(), ["https://a.example/1"]);

        select_article_in_window(&state, &window, bad, OpenMark::Read);
        window.invoke_open_in_browser();
        assert_eq!(*calls.borrow(), ["https://a.example/1"]);
    }

    #[test]
    fn o_and_return_with_a_link_that_fails_the_check_open_nothing() {
        let mut s = test_state();
        let feed = feed_with_linked_articles(&mut s, &[Some("https://a.example/1"), Some("file:///etc/passwd")]);
        s.load_feed(feed);
        let good = article_id(&s, "g0");
        let bad = article_id(&s, "g1");
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        let (calls, opener) = recording_opener();
        connect_open_in_browser(&window, &state, opener);
        window.set_open_in_browser_action(crate::ActionState { enabled: true, reason: "".into() });
        crate::ui_test::show(&window);

        select_article_in_window(&state, &window, good, OpenMark::Read);
        crate::ui_test::press_key(&window, "o");
        crate::ui_test::press_key(&window, slint::platform::Key::Return);
        assert_eq!(*calls.borrow(), ["https://a.example/1", "https://a.example/1"]);

        select_article_in_window(&state, &window, bad, OpenMark::Read);
        crate::ui_test::press_key(&window, "o");
        crate::ui_test::press_key(&window, slint::platform::Key::Return);
        assert_eq!(calls.borrow().len(), 2);
    }

    #[test]
    fn open_title_link_opens_nothing_for_a_link_that_fails_the_check_and_open_in_browser_stays_enabled() {
        let mut s = test_state();
        let feed = feed_with_linked_articles(&mut s, &[Some("https://a.example/1"), Some("file:///etc/passwd")]);
        s.load_feed(feed);
        let good = article_id(&s, "g0");
        let bad = article_id(&s, "g1");
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        let (calls, opener) = recording_opener();
        connect_open_in_browser(&window, &state, opener);
        crate::ui_test::show(&window);
        let title = || crate::ui_test::find_by_id(&window, "ArticleView::title-link");

        select_article_in_window(&state, &window, good, OpenMark::Read);
        title().invoke_accessible_default_action();
        assert_eq!(*calls.borrow(), ["https://a.example/1"]);

        select_article_in_window(&state, &window, bad, OpenMark::Read);
        title().invoke_accessible_default_action();
        assert_eq!(calls.borrow().len(), 1);
        assert_eq!(reason_of(actions_of(&state.borrow()).open_in_browser), (true, ""));
        assert!(window.get_open_in_browser_action().enabled);
    }

    #[test]
    fn the_title_follows_the_open_article_link_state() {
        let mut s = test_state();
        let feed = feed_with_linked_articles(&mut s, &[Some("https://a.example/1"), None]);
        s.load_feed(feed);
        let linked = article_id(&s, "g0");
        let plain = article_id(&s, "g1");
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        crate::ui_test::show(&window);
        let shown = |id: &str| {
            i_slint_backend_testing::ElementQuery::from_root(&window).match_id(id).find_all().len()
        };
        let title_modes = || (shown("ArticleView::title-link"), shown("ArticleView::title-text"));

        select_article_in_window(&state, &window, linked, OpenMark::Read);
        assert_eq!(title_modes(), (1, 0), "a link");
        select_article_in_window(&state, &window, plain, OpenMark::Read);
        assert_eq!(title_modes(), (0, 1), "no link");
        select_article_in_window(&state, &window, linked, OpenMark::Read);
        assert_eq!(title_modes(), (1, 0), "a link again");
        state.borrow_mut().select_folder(1, UNFILED_FOLDER_ID);
        ui_state::refresh(&window, &state.borrow());
        assert_eq!(title_modes(), (0, 1), "closed");
    }

    #[test]
    fn open_link_and_open_in_browser_use_the_same_check() {
        let mut s = test_state();
        let urls = ["https://a.example/1", "http://a.example/2", "mailto:a@a.example", "file:///x", "javascript:1", "HTTP://a.example/3", ""];
        let feed = feed_with_linked_articles(&mut s, &urls.map(Some));
        s.load_feed(feed);
        let ids: Vec<i32> = (0..urls.len()).map(|n| article_id(&s, &format!("g{n}"))).collect();
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        let (browser_calls, browser) = recording_opener();
        let (link_calls, link) = recording_opener();
        connect_open_in_browser(&window, &state, browser);
        connect_open_link(&window, link);
        for (url, id) in urls.iter().zip(ids) {
            select_article_in_window(&state, &window, id, OpenMark::Read);
            window.invoke_open_in_browser();
            window.invoke_open_link((*url).into());
        }
        assert_eq!(*browser_calls.borrow(), *link_calls.borrow());
        assert_eq!(browser_calls.borrow().len(), 3);
    }

    #[test]
    fn a_refused_link_leaves_open_in_browser_enabled_with_no_reason() {
        let mut s = test_state();
        let feed = feed_with_linked_articles(&mut s, &[Some("file:///etc/passwd")]);
        s.load_feed(feed);
        let id = article_id(&s, "g0");
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        let (calls, opener) = recording_opener();
        connect_open_in_browser(&window, &state, opener);
        select_article_in_window(&state, &window, id, OpenMark::Read);
        window.invoke_open_in_browser();
        assert!(calls.borrow().is_empty());
        assert_eq!(reason_of(actions_of(&state.borrow()).open_in_browser), (true, ""));
        let shown = window.get_open_in_browser_action();
        assert_eq!((shown.enabled, shown.reason.to_string()), (true, String::new()));
    }

    #[test]
    fn an_opener_error_is_logged_and_does_not_panic() {
        let calls = Cell::new(0);
        open_web_link("https://a.example/1", |_| {
            calls.set(calls.get() + 1);
            Err(std::io::Error::other("no browser"))
        });
        assert_eq!(calls.get(), 1);
        open_web_link("file:///x", |_| {
            calls.set(calls.get() + 1);
            Ok(())
        });
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn open_in_browser_follows_an_article_select() {
        let mut s = test_state();
        let feed = feed_with_linked_articles(&mut s, &[Some("https://a.example/1"), None]);
        s.load_feed(feed);
        let linked = article_id(&s, "g0");
        let plain = article_id(&s, "g1");
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        let shown = |window: &AppWindow| {
            let a = window.get_open_in_browser_action();
            (a.enabled, a.reason.to_string())
        };
        assert_eq!(reason_of(actions_of(&state.borrow()).open_in_browser), (false, "Select an article first."));

        select_article_in_window(&state, &window, linked, OpenMark::Read);
        assert_eq!(reason_of(actions_of(&state.borrow()).open_in_browser), (true, ""));
        assert_eq!(shown(&window), (true, String::new()));

        select_article_in_window(&state, &window, plain, OpenMark::Read);
        assert_eq!(
            reason_of(actions_of(&state.borrow()).open_in_browser),
            (false, "This article has no link.")
        );
        assert_eq!(shown(&window), (false, "This article has no link.".into()));
    }

    #[test]
    fn selecting_an_article_that_is_not_listed_changes_nothing() {
        let mut s = test_state();
        let feed = feed_with_linked_articles(&mut s, &[Some("https://a.example/1")]);
        s.load_feed(feed);
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();

        select_article_in_window(&state, &window, 999, OpenMark::Read);

        assert_eq!(state.borrow().selected_article, None);
        assert!(!actions_of(&state.borrow()).open_in_browser.enabled);
    }

    /// Opens an article of the list with this link.
    /// An id that the list does not hold gets a row.
    fn open_with_link(s: &mut AppState, id: i64, link: &str) {
        match s.current_articles.iter_mut().find(|a| a.id == id) {
            Some(a) => a.link = Some(link.to_string()),
            None => s.current_articles.push(Article { id, link: Some(link.to_string()), ..article(0, "x") }),
        }
        s.open_article(id);
    }

    #[test]
    fn an_empty_link_counts_as_no_link() {
        let mut s = test_state();

        open_with_link(&mut s, 4, "");

        assert_eq!(s.selected_article, Some(4));
        assert!(!s.action_inputs().article_has_link);
        assert_eq!(
            reason_of(actions_of(&s).open_in_browser),
            (false, "This article has no link.")
        );
    }

    fn assert_article_closed(s: &AppState) {
        assert_eq!(s.selected_article, None);
        assert!(!s.action_inputs().article_has_link);
        assert_eq!(
            reason_of(actions_of(s).open_in_browser),
            (false, "Select an article first.")
        );
    }

    #[test]
    fn selecting_a_feed_folder_or_source_closes_the_article() {
        for select in 0..3 {
            let mut s = test_state();
            let (local_feed, _) = two_unfiled_sources(&mut s);
            open_with_link(&mut s, 7, "https://a.example/1");
            assert!(actions_of(&s).open_in_browser.enabled);

            match select {
                0 => s.select_feed(local_feed),
                1 => s.select_folder(1, UNFILED_FOLDER_ID),
                _ => s.select_source(1),
            }

            assert_article_closed(&s);
        }
    }

    #[test]
    fn removing_the_selected_feed_closes_the_article() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        s.select_feed(local_feed);
        open_with_link(&mut s, 7, "https://a.example/1");

        assert_eq!(s.remove_feed(local_feed, Some(7)), Some(FeedRemoval::SelectionCleared));

        assert_article_closed(&s);
    }

    #[test]
    fn removing_the_feed_of_the_open_article_closes_it_and_another_feed_keeps_it() {
        let mut s = test_state();
        let (local_feed, second_feed) = two_unfiled_sources(&mut s);
        s.select_source(1);
        let linked = Article { link: Some("https://a.example/1".into()), ..s.current_articles.iter().find(|a| a.feed_id == local_feed).unwrap().clone() };
        s.store.upsert_articles(&[linked]).unwrap();
        s.select_source(1);
        let open = s.current_articles.iter().find(|a| a.feed_id == local_feed).unwrap().id;
        s.open_article(open);

        assert_eq!(s.remove_feed(second_feed, Some(open)), Some(FeedRemoval::Kept));
        assert_eq!(s.selected_article, Some(open));
        assert!(actions_of(&s).open_in_browser.enabled);

        assert_eq!(s.remove_feed(local_feed, Some(open)), Some(FeedRemoval::ArticleClosed));
        assert_article_closed(&s);
    }

    #[test]
    fn removing_a_feed_of_a_selected_folder_closes_its_open_article() {
        let mut s = test_state();
        let folder_id = s.store.insert_folder("News").unwrap();
        let first = s.store.insert_feed("https://a.example/feed", Some(folder_id)).unwrap();
        let second = s.store.insert_feed("https://b.example/feed", Some(folder_id)).unwrap();
        s.store.upsert_articles(&[article(first, "a"), article(second, "b")]).unwrap();
        s.reload_sidebar();
        s.select_folder(1, folder_id);
        let open = s.current_articles.iter().find(|a| a.feed_id == first).unwrap().id;
        open_with_link(&mut s, open, "https://a.example/1");

        assert_eq!(s.remove_feed(first, Some(open)), Some(FeedRemoval::ArticleClosed));

        assert_article_closed(&s);
    }

    #[test]
    fn removing_a_source_that_holds_the_selection_closes_the_article() {
        let mut s = test_state();
        let (_, second_feed) = two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        s.select_feed(second_feed);
        open_with_link(&mut s, 7, "https://a.example/1");

        assert!(s.remove_source(second));

        assert_article_closed(&s);
    }

    #[test]
    fn removing_another_source_keeps_the_open_article() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        s.select_feed(local_feed);
        open_with_link(&mut s, 7, "https://a.example/1");

        assert!(s.remove_source(second));

        assert_eq!(s.selected_article, Some(7));
        assert!(actions_of(&s).open_in_browser.enabled);
    }

    #[test]
    fn the_actions_follow_a_removal() {
        let mut s = test_state();
        let (_, second_feed) = two_unfiled_sources(&mut s);
        s.select_feed(second_feed);
        assert!(actions_of(&s).remove_feed.enabled);

        s.remove_feed(second_feed, None).unwrap();

        let a = actions_of(&s);
        assert!(!a.remove_feed.enabled && !a.mark_all_read.enabled);
        assert_eq!(s.selected, Selection::None);

        let second = source_ids(&s)[1];
        s.select_source(second);
        assert!(actions_of(&s).remove_source.enabled);

        assert!(s.remove_source(second));

        let a = actions_of(&s);
        assert!(!a.remove_source.enabled && !a.mark_all_read.enabled);
    }

    #[test]
    fn the_refresh_actions_follow_a_sync_start_and_done() {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();
        s.select_feed(feed);
        let window = crate::ui_test::new_window();
        let refresh = |window: &AppWindow| {
            let (all, one) = (window.get_refresh_all_action(), window.get_refresh_feed_action());
            ((all.enabled, all.reason.to_string()), (one.enabled, one.reason.to_string()))
        };
        ui_state::refresh(&window, &s);
        assert_eq!(refresh(&window), ((true, String::new()), (true, String::new())));

        apply_update_to_window(&mut s, UiUpdate::SyncStarted, &window);
        let running = (false, "A sync is running.".to_string());
        assert_eq!(refresh(&window), (running.clone(), running));

        apply_update_to_window(&mut s, UiUpdate::SyncDone, &window);
        assert_eq!(refresh(&window), ((true, String::new()), (true, String::new())));
    }

    // ── Session and refresh ───────────────────────────────────────────────────

    #[test]
    fn save_session_saves_the_pane_widths_and_the_window_size() {
        let store = SqliteStore::open_in_memory().unwrap();
        let window = crate::ui_test::new_window();
        window.set_sidebar_width(251.0);
        window.set_article_list_width(333.0);
        window.window().set_size(slint::LogicalSize::new(900.0, 640.0));

        save_session(&window, &store);

        let load = |key| store.session_load(key).unwrap();
        assert_eq!(load("sidebar_width").as_deref(), Some("251"));
        assert_eq!(load("article_list_width").as_deref(), Some("333"));
        assert_eq!(load("window_width").as_deref(), Some("900"));
        assert_eq!(load("window_height").as_deref(), Some("640"));
        assert_eq!(load("window_maximized").as_deref(), Some("false"));
    }

    #[test]
    fn save_session_saves_the_wanted_widths_not_the_shown_ones() {
        let store = SqliteStore::open_in_memory().unwrap();
        let window = crate::ui_test::new_window();
        window.set_sidebar_width(251.0);
        window.set_article_list_width(333.0);
        window.window().set_size(slint::LogicalSize::new(660.0, 640.0));
        let shown = window.get_shown_pane_widths();
        assert_eq!((shown.sidebar, shown.list), (180.0, 180.0));

        save_session(&window, &store);

        assert_eq!(store.session_load("sidebar_width").unwrap().as_deref(), Some("251"));
        assert_eq!(store.session_load("article_list_width").unwrap().as_deref(), Some("333"));
    }

    /// A window with a sidebar width of 262, wired to Quit.
    fn quit_fixture() -> (AppWindow, Rc<RefCell<AppState>>) {
        let state = Rc::new(RefCell::new(test_state()));
        let window = crate::ui_test::new_window();
        window.set_sidebar_width(262.0);
        connect_quit(&window, &state, &test_removal());
        crate::ui_test::show(&window);
        (window, state)
    }

    fn saved_sidebar_width(state: &Rc<RefCell<AppState>>) -> Option<String> {
        state.borrow().store.session_load("sidebar_width").unwrap()
    }

    #[test]
    fn quit_saves_the_session() {
        let (window, state) = quit_fixture();

        window.invoke_quit();

        assert_eq!(saved_sidebar_width(&state).as_deref(), Some("262"));
    }

    #[test]
    fn control_q_saves_the_session() {
        let (window, state) = quit_fixture();
        assert_eq!(saved_sidebar_width(&state), None);

        crate::ui_test::press_chord(&window, "q", false);

        assert_eq!(saved_sidebar_width(&state).as_deref(), Some("262"));
    }

    fn saved_value(state: &Rc<RefCell<AppState>>, key: &str) -> Option<String> {
        state.borrow().store.session_load(key).unwrap()
    }

    #[test]
    fn restore_sets_the_wanted_widths_and_never_changes_the_saved_ones() {
        let state = Rc::new(RefCell::new(test_state()));
        {
            let s = state.borrow();
            s.store.session_save("sidebar_width", "300").unwrap();
            s.store.session_save("article_list_width", "400").unwrap();
        }
        let window = crate::ui_test::new_window();
        window.window().set_size(slint::LogicalSize::new(660.0, 700.0));

        restore_pane_widths(&window, &state.borrow().store).unwrap();
        window.show().unwrap();

        let shown = window.get_shown_pane_widths();
        assert_eq!((shown.sidebar, shown.list), (180.0, 180.0));
        assert_eq!((window.get_sidebar_width(), window.get_article_list_width()), (300.0, 400.0));
        window.window().set_size(slint::LogicalSize::new(800.0, 700.0));
        save_session(&window, &state.borrow().store);
        assert_eq!(saved_value(&state, "sidebar_width").as_deref(), Some("300"));
        assert_eq!(saved_value(&state, "article_list_width").as_deref(), Some("400"));
    }

    #[test]
    fn restore_uses_the_defaults_for_missing_or_invalid_widths() {
        let store = SqliteStore::open_in_memory().unwrap();
        let window = crate::ui_test::new_window();
        restore_pane_widths(&window, &store).unwrap();
        assert_eq!((window.get_sidebar_width(), window.get_article_list_width()), (220.0, 320.0));

        store.session_save("sidebar_width", "wide").unwrap();
        window.set_sidebar_width(10.0);
        restore_pane_widths(&window, &store).unwrap();
        assert_eq!(window.get_sidebar_width(), 220.0);
    }

    #[test]
    fn save_session_saves_whether_the_sidebar_shows() {
        let store = SqliteStore::open_in_memory().unwrap();
        let window = crate::ui_test::new_window();

        save_session(&window, &store);
        assert_eq!(store.session_load("sidebar_visible").unwrap().as_deref(), Some("true"));

        window.set_sidebar_visible(false);
        save_session(&window, &store);
        assert_eq!(store.session_load("sidebar_visible").unwrap().as_deref(), Some("false"));
    }

    #[test]
    fn quit_saves_a_hidden_sidebar_and_its_wanted_width() {
        let (window, state) = quit_fixture();
        crate::ui_test::click_menu_item(&window, "View", "Hide Sidebar");

        window.invoke_quit();

        assert_eq!(saved_value(&state, "sidebar_visible").as_deref(), Some("false"));
        assert_eq!(saved_sidebar_width(&state).as_deref(), Some("262"));
    }

    #[test]
    fn restore_sets_the_saved_sidebar_state() {
        let store = SqliteStore::open_in_memory().unwrap();
        let window = crate::ui_test::new_window();

        store.session_save("sidebar_visible", "false").unwrap();
        restore_sidebar_visible(&window, &store).unwrap();
        assert!(!window.get_sidebar_visible());

        store.session_save("sidebar_visible", "true").unwrap();
        restore_sidebar_visible(&window, &store).unwrap();
        assert!(window.get_sidebar_visible());
    }

    #[test]
    fn restore_shows_the_sidebar_for_a_missing_or_invalid_value() {
        let store = SqliteStore::open_in_memory().unwrap();
        let window = crate::ui_test::new_window();
        window.set_sidebar_visible(false);
        restore_sidebar_visible(&window, &store).unwrap();
        assert!(window.get_sidebar_visible());

        for invalid in ["", "yes", "False", "0"] {
            store.session_save("sidebar_visible", invalid).unwrap();
            window.set_sidebar_visible(false);
            restore_sidebar_visible(&window, &store).unwrap();
            assert!(window.get_sidebar_visible(), "{invalid:?}");
        }
    }

    #[test]
    fn restore_does_not_save_the_sidebar_state() {
        let store = SqliteStore::open_in_memory().unwrap();
        let window = crate::ui_test::new_window();
        restore_sidebar_visible(&window, &store).unwrap();
        assert_eq!(store.session_load("sidebar_visible").unwrap(), None);
    }

    fn reset_from_the_view_menu(window: &AppWindow) {
        crate::ui_test::click_menu_item(window, "View", "Reset Pane Widths");
    }

    #[test]
    fn reset_pane_widths_sets_the_defaults_and_saves_nothing_at_once() {
        let (window, state) = quit_fixture();
        window.set_sidebar_width(262.0);
        window.set_article_list_width(410.0);

        reset_from_the_view_menu(&window);

        assert_eq!((window.get_sidebar_width(), window.get_article_list_width()), (220.0, 320.0));
        assert_eq!(saved_value(&state, "sidebar_width"), None);
        assert_eq!(saved_value(&state, "article_list_width"), None);
        window.invoke_quit();
        assert_eq!(saved_value(&state, "sidebar_width").as_deref(), Some("220"));
        assert_eq!(saved_value(&state, "article_list_width").as_deref(), Some("320"));
    }

    #[test]
    fn control_zero_resets_the_pane_widths() {
        let (window, _state) = quit_fixture();
        window.set_sidebar_width(262.0);
        window.set_article_list_width(410.0);

        crate::ui_test::press_chord(&window, "0", false);

        assert_eq!((window.get_sidebar_width(), window.get_article_list_width()), (220.0, 320.0));
    }

    /// A shown window wired to a refresh channel, for this state.
    fn refresh_fixture(
        mut s: AppState,
    ) -> (AppWindow, tmpsc::UnboundedReceiver<SyncCommand>) {
        let (tx_cmd, rx_cmd) = tmpsc::unbounded_channel();
        s.tx_cmd = tx_cmd;
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        connect_refresh(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        (window, rx_cmd)
    }

    fn commands(rx: &mut tmpsc::UnboundedReceiver<SyncCommand>) -> Vec<String> {
        let mut out = Vec::new();
        while let Ok(command) = rx.try_recv() {
            out.push(match command {
                SyncCommand::RefreshAll => "all".to_string(),
                SyncCommand::RefreshFeed(id) => format!("feed {id}"),
                _ => "other".to_string(),
            });
        }
        out
    }

    fn feed_selected() -> (AppState, i64) {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();
        s.select_feed(feed);
        (s, feed)
    }

    #[test]
    fn the_refresh_callbacks_send_their_commands() {
        let (s, feed) = feed_selected();
        let (window, mut rx) = refresh_fixture(s);

        window.invoke_refresh_all();
        window.invoke_refresh_feed();

        assert_eq!(commands(&mut rx), ["all".to_string(), format!("feed {feed}")]);
    }

    #[test]
    fn refresh_feed_sends_nothing_without_a_selected_feed() {
        let (window, mut rx) = refresh_fixture(test_state());

        window.invoke_refresh_feed();

        assert_eq!(commands(&mut rx), Vec::<String>::new());
    }

    /// Types Control+R and Control+Shift+R.
    fn refresh_keys(window: &AppWindow) {
        crate::ui_test::press_chord(window, "r", false);
        crate::ui_test::press_chord(window, "R", true);
    }

    /// Clicks Refresh All and Refresh Feed in the View menu.
    fn refresh_items(window: &AppWindow) {
        crate::ui_test::click_menu_item(window, "View", "Refresh All");
        crate::ui_test::click_menu_item(window, "View", "Refresh Feed");
    }

    #[test]
    fn the_refresh_keys_send_commands_while_enabled() {
        let (s, feed) = feed_selected();
        let (window, mut rx) = refresh_fixture(s);

        refresh_keys(&window);

        assert_eq!(commands(&mut rx), ["all".to_string(), format!("feed {feed}")]);
    }

    #[test]
    fn the_refresh_items_send_commands_while_enabled() {
        let (s, feed) = feed_selected();
        let (window, mut rx) = refresh_fixture(s);

        refresh_items(&window);

        assert_eq!(commands(&mut rx), ["all".to_string(), format!("feed {feed}")]);
    }

    #[test]
    fn the_refresh_keys_and_items_do_nothing_while_a_sync_runs() {
        let (mut s, _) = feed_selected();
        s.sync_running = true;
        let (window, mut rx) = refresh_fixture(s);

        refresh_keys(&window);
        refresh_items(&window);

        assert_eq!(commands(&mut rx), Vec::<String>::new());
    }

    #[test]
    fn refresh_feed_key_and_item_do_nothing_without_a_feed() {
        let (window, mut rx) = refresh_fixture(test_state());

        refresh_keys(&window);
        assert_eq!(commands(&mut rx), ["all".to_string()]);
        refresh_items(&window);
        assert_eq!(commands(&mut rx), ["all".to_string()]);
    }

    // ── Move to Folder ────────────────────────────────────────────────────────

    thread_local! {
        static WARNINGS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    struct WarningLog;

    impl log::Log for WarningLog {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            metadata.level() <= log::Level::Warn
        }

        fn log(&self, record: &log::Record) {
            if self.enabled(record.metadata()) {
                WARNINGS.with(|w| w.borrow_mut().push(record.args().to_string()));
            }
        }

        fn flush(&self) {}
    }

    /// Starts to record the warnings of this thread, and forgets the earlier ones.
    fn record_warnings() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            log::set_logger(&WarningLog).ok();
            log::set_max_level(log::LevelFilter::Warn);
        });
        WARNINGS.with(|w| w.borrow_mut().clear());
    }

    fn recorded_warnings() -> Vec<String> {
        WARNINGS.with(|w| w.borrow().clone())
    }

    /// The local source holds the folders News (feeds a and b) and Tech (feed c), and the unfiled feed u.
    /// Each feed has one unread article, and c has two.
    struct MoveWorld {
        news: i64,
        tech: i64,
        a: i64,
        b: i64,
        c: i64,
        u: i64,
    }

    fn move_world(s: &mut AppState) -> MoveWorld {
        let news = s.store.insert_folder("News").unwrap();
        let tech = s.store.insert_folder("Tech").unwrap();
        let a = s.store.insert_feed("https://a.example/feed", Some(news)).unwrap();
        let b = s.store.insert_feed("https://b.example/feed", Some(news)).unwrap();
        let c = s.store.insert_feed("https://c.example/feed", Some(tech)).unwrap();
        let u = s.store.insert_feed("https://u.example/feed", None).unwrap();
        for (feed, guids) in [(a, &["a1"][..]), (b, &["b1"]), (c, &["c1", "c2"]), (u, &["u1"])] {
            let articles: Vec<_> = guids.iter().map(|g| article(feed, g)).collect();
            s.store.upsert_articles(&articles).unwrap();
        }
        s.reload_sidebar();
        MoveWorld { news, tech, a, b, c, u }
    }

    /// The sidebar rows as (kind, id, unread count).
    fn sidebar_rows(s: &AppState) -> Vec<(SidebarKind, i64, i32)> {
        s.feed_model.iter().map(|i| (i.kind, i64::from(i.id), i.unread_count)).collect()
    }

    fn folder_of(s: &AppState, feed: i64) -> Option<i64> {
        s.store.get_feeds().unwrap().into_iter().find(|f| f.id == feed).unwrap().folder_id
    }

    fn article_of(s: &AppState, feed: i64, guid: &str) -> i64 {
        s.store.get_articles_for_feed(feed).unwrap().into_iter().find(|a| a.guid == guid).unwrap().id
    }

    #[test]
    fn the_move_is_kept_after_the_sidebar_is_built_again_from_the_store() {
        let mut s = test_state();
        let w = move_world(&mut s);

        assert_eq!(s.move_feed(w.a, w.tech, None), Some(FeedMove::Kept));
        s.source_states.clear();
        s.reload_sidebar();

        assert_eq!(folder_of(&s, w.a), Some(w.tech));
        let tech = s.source_states[0].folder_states.iter().find(|fs| fs.folder.id == w.tech).unwrap();
        assert_eq!(tech.feeds.iter().map(|f| f.id).collect::<Vec<_>>(), [w.a, w.c]);
    }

    #[test]
    fn a_move_to_a_folder_moves_the_feed_row_and_changes_the_folder_and_source_counts_at_once() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let second = second_source(&s);
        let other = s.store.insert_feed_in_source("https://o.example/feed", None, second).unwrap();
        s.store.upsert_articles(&[article(other, "o1")]).unwrap();
        s.reload_sidebar();
        use SidebarKind::{Feed, Folder, Source, Starred};
        let (news, tech, a, b, c, u) = (w.news, w.tech, w.a, w.b, w.c, w.u);
        assert_eq!(
            sidebar_rows(&s),
            [
                (Starred, 0, 0),
                (Source, 1, 5),
                (Folder, news, 2),
                (Feed, a, 1),
                (Feed, b, 1),
                (Folder, tech, 2),
                (Feed, c, 2),
                (Folder, -1, 1),
                (Feed, u, 1),
                (Source, second, 1),
                (Folder, -1, 1),
                (Feed, other, 1),
            ]
        );

        assert_eq!(s.move_feed(a, tech, None), Some(FeedMove::Kept));

        assert_eq!(
            sidebar_rows(&s),
            [
                (Starred, 0, 0),
                (Source, 1, 5),
                (Folder, news, 1),
                (Feed, b, 1),
                (Folder, tech, 3),
                (Feed, a, 1),
                (Feed, c, 2),
                (Folder, -1, 1),
                (Feed, u, 1),
                (Source, second, 1),
                (Folder, -1, 1),
                (Feed, other, 1),
            ]
        );
    }

    #[test]
    fn a_move_to_unfiled_sets_none_and_shows_the_unfiled_row() {
        let mut s = test_state();
        let (folder_id, a, b) = folder_with_two_feeds(&mut s);
        assert!(s.feed_model.iter().all(|i| i.id != -1), "no Unfiled row yet");

        assert_eq!(s.move_feed(a, UNFILED_FOLDER_ID, None), Some(FeedMove::Kept));

        assert_eq!(folder_of(&s, a), None);
        use SidebarKind::{Feed, Folder, Starred};
        assert_eq!(
            sidebar_rows(&s),
            [(Starred, 0, 0), (Folder, folder_id, 1), (Feed, b, 1), (Folder, -1, 1), (Feed, a, 1)]
        );
    }

    #[test]
    fn the_unfiled_row_disappears_when_its_last_feed_moves_out() {
        let mut s = test_state();
        let w = move_world(&mut s);
        assert!(s.feed_model.iter().any(|i| i.kind == SidebarKind::Folder && i.id == -1));

        s.move_feed(w.u, w.news, None);

        assert!(s.feed_model.iter().all(|i| i.id != -1));
        assert_eq!(folder_of(&s, w.u), Some(w.news));
    }

    #[test]
    fn a_folder_that_loses_its_last_feed_keeps_its_row() {
        let mut s = test_state();
        let w = move_world(&mut s);

        s.move_feed(w.c, w.news, None);

        let tech = s.feed_model.iter().find(|i| i.kind == SidebarKind::Folder && i.id == w.tech as i32);
        assert_eq!(tech.map(|i| i.unread_count), Some(0));
    }

    #[test]
    fn a_move_to_a_collapsed_folder_expands_it_and_saves_the_state() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.store.set_folder_expanded(w.tech, false).unwrap();
        s.reload_sidebar();
        assert!(s.feed_model.iter().all(|i| i.kind != SidebarKind::Feed || i.id != w.c as i32));

        s.move_feed(w.a, w.tech, None);

        assert!(s.store.get_folder_expanded(w.tech).unwrap());
        let feeds: Vec<_> = s.feed_model.iter().filter(|i| i.kind == SidebarKind::Feed).map(|i| i.id).collect();
        assert!(feeds.contains(&(w.a as i32)) && feeds.contains(&(w.c as i32)), "{feeds:?}");
    }

    #[test]
    fn a_move_to_unfiled_writes_no_expand_state_and_logs_no_warning() {
        let mut s = test_state();
        let w = move_world(&mut s);
        record_warnings();

        s.move_feed(w.a, UNFILED_FOLDER_ID, None);

        assert_eq!(recorded_warnings(), Vec::<String>::new());
    }

    #[test]
    fn a_move_to_the_folder_that_already_holds_the_feed_or_to_a_folder_of_another_source_changes_nothing_and_does_not_reload()
     {
        let mut s = test_state();
        let w = move_world(&mut s);
        let second = second_source(&s);
        let foreign = s.store.insert_folder_in_source("Foreign", second).unwrap();
        s.reload_sidebar();
        // A change that only a reload shows.
        let late = s.store.insert_feed("https://late.example/feed", None).unwrap();
        let rows = sidebar_rows(&s);

        for (feed, target) in
            [(w.a, w.news), (w.u, UNFILED_FOLDER_ID), (w.a, foreign), (w.a, 9999), (9999, w.tech)]
        {
            assert_eq!(s.move_feed(feed, target, None), Some(FeedMove::Unchanged), "{feed} to {target}");
        }

        assert_eq!(sidebar_rows(&s), rows, "no reload");
        assert!(s.feed_model.iter().all(|i| i.kind != SidebarKind::Feed || i.id != late as i32));
        assert_eq!(folder_of(&s, w.a), Some(w.news));
        assert_eq!(folder_of(&s, w.u), None);
    }

    #[test]
    fn a_failed_store_write_changes_nothing_on_screen() {
        let mut s = test_state();
        let w = move_world(&mut s);
        // The sidebar still lists the folder that the store lost.
        s.store.delete_folder(w.tech).unwrap();
        let rows = sidebar_rows(&s);
        record_warnings();

        assert_eq!(s.move_feed(w.a, w.tech, None), None);

        assert_eq!(sidebar_rows(&s), rows);
        assert_eq!(folder_of(&s, w.a), Some(w.news));
        let warnings = recorded_warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains(&w.a.to_string()) && !warnings[0].contains("example"), "{warnings:?}");
    }

    #[test]
    fn a_selected_feed_that_moves_stays_selected_and_its_list_is_not_reloaded() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_feed(w.a);
        s.store.upsert_articles(&[article(w.a, "late")]).unwrap();

        assert_eq!(s.move_feed(w.a, w.tech, None), Some(FeedMove::SelectedFeedMoved));

        assert_eq!(s.selected, Selection::Feed(w.a));
        assert_eq!(s.current_articles.len(), 1, "a reload would list the late article");
        assert_eq!(s.article_model.row_count(), 1);
    }

    #[test]
    fn a_selected_feed_that_moves_into_a_collapsed_folder_is_visible_in_the_expanded_folder() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.store.set_folder_expanded(w.tech, false).unwrap();
        s.reload_sidebar();
        s.select_feed(w.a);

        s.move_feed(w.a, w.tech, None);

        assert_eq!(s.selected_row(), Some(4), "Starred, News, b, Tech, then a");
    }

    #[test]
    fn a_selected_source_does_not_reload_its_list_for_a_move_inside_it_and_its_counts_change() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let second = second_source(&s);
        s.store.insert_feed_in_source("https://o.example/feed", None, second).unwrap();
        s.reload_sidebar();
        s.select_source(1);
        assert_eq!(s.current_articles.len(), 5);
        s.current_articles.truncate(2);

        assert_eq!(s.move_feed(w.a, w.tech, None), Some(FeedMove::Kept));

        assert_eq!(s.current_articles.len(), 2, "a reload would list 5 articles");
        assert_eq!(s.selected, Selection::Source(1));
        assert_eq!(shown_unread(&s, SidebarKind::Folder, w.tech), 3);
        assert_eq!(shown_unread(&s, SidebarKind::Folder, w.news), 1);
    }

    #[test]
    fn the_starred_selection_does_not_reload_and_the_starred_list_stays() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let starred = article_of(&s, w.a, "a1");
        s.store.set_starred(starred, true).unwrap();
        s.select_starred();
        s.store.upsert_articles(&[article(w.a, "late")]).unwrap();
        s.store.set_starred(article_of(&s, w.a, "late"), true).unwrap();
        let ids: Vec<_> = s.current_articles.iter().map(|a| a.id).collect();
        assert_eq!(ids, [starred]);

        assert_eq!(s.move_feed(w.a, w.tech, Some(starred)), Some(FeedMove::Kept));

        let after: Vec<_> = s.current_articles.iter().map(|a| a.id).collect();
        assert_eq!(after, ids, "a reload would list the late article");
        assert_eq!(s.selected, Selection::Starred);
    }

    #[test]
    fn a_selected_folder_reloads_its_list_when_a_feed_moves_into_it_or_out_of_it_and_not_for_another_folder() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let list = |s: &AppState| -> Vec<i64> { s.current_articles.iter().map(|a| a.feed_id).collect() };
        s.select_folder(1, w.news);
        assert_eq!(list(&s).len(), 2);

        assert_eq!(s.move_feed(w.a, w.tech, None), Some(FeedMove::Kept));
        assert_eq!(list(&s), [w.b], "a feed that moves out leaves the list");
        assert_eq!(s.article_model.row_count(), 1);

        assert_eq!(s.move_feed(w.u, w.news, None), Some(FeedMove::Kept));
        assert_eq!(list(&s).len(), 2, "a feed that moves in joins the list");

        s.current_articles.truncate(1);
        assert_eq!(s.move_feed(w.c, UNFILED_FOLDER_ID, None), Some(FeedMove::Kept));
        assert_eq!(list(&s).len(), 1, "a move between two other folders does not reload");
    }

    #[test]
    fn the_unread_filter_state_stays_through_a_move_and_a_feed_that_moves_out_takes_its_kept_read_rows_with_it() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_folder(1, w.news);
        assert!(s.unread_only);
        let a1 = article_of(&s, w.a, "a1");
        s.mark_read_and_update(a1);
        assert_eq!(s.current_articles.len(), 2, "the read article stays in the list");

        s.move_feed(w.a, w.tech, None);

        assert!(s.unread_only, "the filter stays");
        assert_eq!(s.current_articles.iter().map(|a| a.feed_id).collect::<Vec<_>>(), [w.b]);

        s.toggle_unread_filter();
        s.move_feed(w.b, w.tech, None);
        assert!(!s.unread_only, "showing all articles stays too");
        assert_eq!(s.current_articles.len(), 0);
    }

    #[test]
    fn a_feed_that_moves_in_adds_only_its_unread_articles_under_the_unread_filter() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.store.mark_read(article_of(&s, w.c, "c1")).unwrap();
        s.reload_sidebar();
        s.select_folder(1, w.news);
        assert!(s.unread_only);

        s.move_feed(w.c, w.news, None);

        let guids: Vec<_> = s.current_articles.iter().map(|a| a.guid.clone()).collect();
        assert!(guids.contains(&"c2".to_string()), "{guids:?}");
        assert!(!guids.contains(&"c1".to_string()), "{guids:?}");
        assert_eq!(guids.len(), 3);
    }

    #[test]
    fn the_open_article_stays_open_unless_its_feed_left_the_selected_row() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let (a1, b1) = (article_of(&s, w.a, "a1"), article_of(&s, w.b, "b1"));

        s.select_feed(w.a);
        s.open_article(a1);
        assert_eq!(s.move_feed(w.a, w.tech, Some(a1)), Some(FeedMove::SelectedFeedMoved));
        assert_eq!(s.selected_article, Some(a1), "a selected feed that moves keeps its article");

        s.move_feed(w.a, w.news, None);
        s.select_source(1);
        s.open_article(a1);
        assert_eq!(s.move_feed(w.a, w.tech, Some(a1)), Some(FeedMove::Kept));
        assert_eq!(s.selected_article, Some(a1), "the feed stays in the source");

        s.move_feed(w.a, w.news, None);
        s.select_folder(1, w.news);
        s.open_article(b1);
        assert_eq!(s.move_feed(w.a, w.tech, Some(b1)), Some(FeedMove::Kept));
        assert_eq!(s.selected_article, Some(b1), "another feed's article stays");

        s.move_feed(w.a, w.news, None);
        s.open_article(a1);
        assert_eq!(s.move_feed(w.a, w.tech, Some(a1)), Some(FeedMove::ArticleClosed));
        assert_eq!(s.selected_article, None, "its feed left the selected folder");

        s.select_folder(1, w.tech);
        s.open_article(a1);
        assert_eq!(s.move_feed(w.a, w.news, Some(a1)), Some(FeedMove::ArticleClosed));
        assert_eq!(s.selected_article, None);
    }

    #[test]
    fn the_selected_unfiled_folder_that_loses_its_last_feed_clears_the_selection_and_closes_the_article() {
        let state = Rc::new(RefCell::new(test_state()));
        let w = move_world(&mut state.borrow_mut());
        let window = crate::ui_test::new_window();
        state.borrow_mut().select_folder(1, UNFILED_FOLDER_ID);
        show_selection(&window, &Selection::Folder { source_id: 1, folder_id: UNFILED_FOLDER_ID });
        let u1 = article_of(&state.borrow(), w.u, "u1");
        state.borrow_mut().open_article(u1);
        window.set_selected_article_id(u1 as i32);
        window.set_article_has_content(true);

        move_feed_in_window(&state, &window, w.u as i32, w.news as i32);

        assert_eq!(state.borrow().selected, Selection::None);
        assert_eq!(state.borrow().selected_article, None);
        assert_eq!((window.get_selected_folder_id(), window.get_selected_folder_source_id()), (-2, -1));
        assert_eq!(window.get_selected_article_id(), -1);
        assert!(!window.get_article_has_content());
    }

    #[test]
    fn a_move_out_of_the_selected_folder_closes_the_open_article_in_the_window_only_for_its_feed() {
        let state = Rc::new(RefCell::new(test_state()));
        let w = move_world(&mut state.borrow_mut());
        let window = crate::ui_test::new_window();
        state.borrow_mut().select_folder(1, w.news);
        show_selection(&window, &Selection::Folder { source_id: 1, folder_id: w.news });
        let (a1, b1) = {
            let s = state.borrow();
            (article_of(&s, w.a, "a1"), article_of(&s, w.b, "b1"))
        };
        window.set_selected_article_id(b1 as i32);
        window.set_article_has_content(true);

        move_feed_in_window(&state, &window, w.a as i32, w.tech as i32);
        assert_eq!((window.get_selected_article_id(), window.get_article_has_content()), (b1 as i32, true));

        move_feed_in_window(&state, &window, w.a as i32, w.news as i32);
        window.set_selected_article_id(a1 as i32);
        move_feed_in_window(&state, &window, w.a as i32, w.tech as i32);
        assert_eq!((window.get_selected_article_id(), window.get_article_has_content()), (-1, false));
    }

    #[test]
    fn a_move_changes_no_saved_selection_key() {
        let mut s = test_state();
        let w = move_world(&mut s);
        for select in [0, 1, 2] {
            match select {
                0 => s.select_feed(w.a),
                1 => s.select_folder(1, w.news),
                _ => s.select_folder(1, UNFILED_FOLDER_ID),
            }
            let keys = saved_keys(&s);

            s.move_feed(w.a, w.tech, None);
            s.move_feed(w.u, w.news, None);
            s.move_feed(w.a, w.news, None);
            s.move_feed(w.u, UNFILED_FOLDER_ID, None);

            assert_eq!(saved_keys(&s), keys, "selection {select}");
        }
    }

    #[test]
    fn a_move_does_not_change_the_sidebar_total_unread_count() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let total = |s: &AppState| sidebar_total_unread(&s.source_states, &s.feed_unread);
        let before = total(&s);
        assert_eq!(before, 5);

        s.move_feed(w.a, w.tech, None);
        s.move_feed(w.c, UNFILED_FOLDER_ID, None);
        s.move_feed(w.u, w.news, None);

        assert_eq!(total(&s), before);
        assert_eq!(s.pane_texts().sidebar_detail, unread_text(before));
    }

    #[test]
    fn a_move_of_an_unselected_feed_changes_no_selection_and_no_open_article() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_feed(w.b);
        let b1 = article_of(&s, w.b, "b1");
        s.open_article(b1);

        assert_eq!(s.move_feed(w.a, w.tech, Some(b1)), Some(FeedMove::Kept));

        assert_eq!(s.selected, Selection::Feed(w.b));
        assert_eq!(s.selected_article, Some(b1));
    }

    // ── Export OPML ───────────────────────────────────────────────────────────

    /// A folder for one test, removed at its end.
    fn export_folder() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn file_names(folder: &Path) -> Vec<String> {
        std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
    }

    #[test]
    fn export_writes_the_local_feeds_and_replaces_an_old_file() {
        let state = RefCell::new(test_state());
        two_unfiled_sources(&mut state.borrow_mut());
        let folder = export_folder();
        let path = folder.path().join("feeds.opml");
        std::fs::write(&path, "old").unwrap();
        let window = crate::ui_test::new_window();
        let holder = MessageDialogHolder::default();

        export_opml_in_window(&state, &window, &holder, &path);

        let xml = std::fs::read_to_string(&path).unwrap();
        assert!(xml.contains("https://a.example/feed"), "{xml}");
        assert!(!xml.contains("https://b.example/feed"), "a feed of another source: {xml}");
        assert_eq!(file_names(folder.path()), ["feeds.opml"]);
        assert!(holder.borrow().is_none(), "no dialog after a good export");
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_export_leaves_the_old_file_and_shows_the_reason() {
        use std::os::unix::fs::PermissionsExt;

        let state = RefCell::new(test_state());
        let folder = export_folder();
        let path = folder.path().join("feeds.opml");
        std::fs::write(&path, "old").unwrap();
        let set_mode = |mode| std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(mode)).unwrap();
        let window = crate::ui_test::new_window();
        let holder = MessageDialogHolder::default();

        set_mode(0o555);
        export_opml_in_window(&state, &window, &holder, &path);
        set_mode(0o755);

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
        let holder = holder.borrow();
        let dialog = holder.as_ref().expect("the dialog opens");
        assert!(dialog.window().is_visible());
        assert_eq!(dialog.get_heading(), "R2S2 could not save the OPML file.");
        assert!(dialog.get_detail().contains("Permission denied"), "{}", dialog.get_detail());
    }

    #[cfg(unix)]
    #[test]
    fn export_keeps_the_permissions_of_the_old_file() {
        use std::os::unix::fs::PermissionsExt;

        let folder = export_folder();
        let path = folder.path().join("feeds.opml");
        std::fs::write(&path, "old").unwrap();
        for mode in [0o600, 0o664] {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();

            replace_file(&path, "new").unwrap();

            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, mode);
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    }

    #[test]
    fn a_store_error_shows_its_cause() {
        let state = RefCell::new(test_state());
        let folder = export_folder();
        let database = folder.path().join("test.db");
        state.borrow_mut().store = SqliteStore::open(&database).unwrap();
        rusqlite::Connection::open(&database)
            .unwrap()
            .execute_batch("ALTER TABLE folders RENAME TO gone")
            .unwrap();
        let window = crate::ui_test::new_window();
        let holder = MessageDialogHolder::default();

        export_opml_in_window(&state, &window, &holder, &folder.path().join("feeds.opml"));

        let detail = holder.borrow().as_ref().expect("the dialog opens").get_detail();
        assert!(detail.starts_with("collect folders: no such table"), "{detail}");
    }

    #[test]
    fn a_failed_rename_leaves_no_temporary_file() {
        let folder = export_folder();
        let path = folder.path().join("feeds.opml");
        std::fs::create_dir_all(path.join("inside")).unwrap();

        assert!(replace_file(&path, "new").is_err());

        assert_eq!(file_names(folder.path()), ["feeds.opml"]);
    }

    #[test]
    fn done_and_escape_close_the_export_message() {
        let state = RefCell::new(test_state());
        let folder = export_folder();
        let path = folder.path().join("missing").join("feeds.opml");
        let window = crate::ui_test::new_window();
        let holder = MessageDialogHolder::default();
        let open = || {
            export_opml_in_window(&state, &window, &holder, &path);
            let holder = holder.borrow();
            let dialog = holder.as_ref().expect("the dialog opens");
            dialog.window().dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(true));
            assert!(dialog.get_done_has_focus());
            dialog.clone_strong()
        };

        let dialog = open();
        i_slint_backend_testing::ElementQuery::from_root(&dialog)
            .match_accessible_label("Done")
            .find_first()
            .expect("a Done button")
            .invoke_accessible_default_action();
        assert!(!dialog.window().is_visible());

        let dialog = open();
        let escape: SharedString = slint::platform::Key::Escape.into();
        dialog.window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text: escape });
        assert!(!dialog.window().is_visible());
    }

    #[test]
    fn export_is_enabled_only_while_the_local_source_has_a_feed() {
        let fixture = menu_fixture(test_state());
        let runs = Rc::new(Cell::new(0));
        fixture.window.on_export_opml({
            let runs = runs.clone();
            move || runs.set(runs.get() + 1)
        });
        let other = fixture.state.borrow().store.insert_source(SourceKind::Local, "Other").unwrap();
        fixture.state.borrow().store.insert_feed_in_source("https://b.example/feed", None, other).unwrap();
        let refresh = || {
            fixture.state.borrow_mut().reload_sidebar();
            ui_state::refresh(&fixture.window, &fixture.state.borrow());
        };

        refresh();
        fixture.click("File", "Export OPML…");
        assert_eq!(runs.get(), 0, "only another source has a feed");

        fixture.state.borrow().store.insert_feed("https://a.example/feed", None).unwrap();
        refresh();
        fixture.click("File", "Export OPML…");
        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn a_stored_url_with_an_entity_does_not_change_at_an_import() {
        let mut s = test_state();
        let stored = "https://example.com/feed?a=1&amp;b=2";
        s.store.insert_feed(stored, None).unwrap();

        s.import_opml(&format!("<outline xmlUrl=\"{stored}\"/>\n"));

        let mut urls: Vec<String> = s.store.get_feeds().unwrap().into_iter().map(|f| f.url).collect();
        urls.sort();
        assert_eq!(urls, ["https://example.com/feed?a=1&amp;b=2", "https://example.com/feed?a=1&b=2"]);
    }

    // ── Menus ─────────────────────────────────────────────────────────────────

    /// The state of a window test: the app state, the window with its dialogs, and the window shown.
    struct MenuFixture {
        state: Rc<RefCell<AppState>>,
        window: AppWindow,
        removal: RemovalDialogHolder,
        rename: RenameDialogHolder,
    }

    fn menu_fixture(state: AppState) -> MenuFixture {
        let state = Rc::new(RefCell::new(state));
        let window = crate::ui_test::new_window();
        let rename = connect_rename(&window, &state);
        let removal = connect_removal(&window, &state, &test_removal(), &rename);
        connect_move_feed(&window, &state);
        connect_copy_feed_url(&window, &state);
        crate::ui_test::show(&window);
        ui_state::refresh(&window, &state.borrow());
        MenuFixture { state, window, removal, rename }
    }

    impl MenuFixture {
        fn click(&self, menu: &str, item: &str) {
            crate::ui_test::click_menu_item(&self.window, menu, item);
        }

        fn removal_subject(&self) -> Option<String> {
            self.removal.borrow().as_ref().map(|d| d.get_subject().to_string())
        }

        fn rename_name(&self) -> Option<String> {
            self.rename.borrow().last().map(|(_, d)| d.get_current_name().to_string())
        }
    }

    #[test]
    fn the_menu_bar_has_the_file_edit_view_and_article_menus() {
        let fixture = menu_fixture(test_state());
        let labels = |window: &AppWindow, id: &str| -> Vec<String> {
            i_slint_backend_testing::ElementQuery::from_root(window)
                .match_id(id)
                .find_all()
                .iter()
                .filter_map(|e| e.accessible_label())
                .map(|l| l.to_string())
                .collect()
        };
        assert_eq!(labels(&fixture.window, "MenuBarItemBase::label"), ["File", "Edit", "View", "Article"]);

        let items = |menu: &str| {
            crate::ui_test::open_menu(&fixture.window, menu);
            labels(&fixture.window, "MenuItemBase::label")
        };
        assert_eq!(
            items("File"),
            ["Add Feed…", "Import OPML…", "Export OPML…", "Add FreshRSS Account…", "Enter API Password…", "Quit"]
        );
        assert!(labels(&fixture.window, "MenuItemBase::shortcut")[5].ends_with('Q'));
        let file: Vec<_> = article_menu_entries(&fixture.window).into_iter().map(|(title, _)| title).collect();
        assert_eq!(
            file,
            [
                "Add Feed…",
                "Import OPML…",
                "Export OPML…",
                SEPARATOR,
                "Add FreshRSS Account…",
                "Enter API Password…",
                SEPARATOR,
                "Quit",
            ]
        );
        assert_eq!(
            items("Edit"),
            ["Rename Folder…", "Remove Folder", "Remove Feed", "Move to Folder", "Copy Feed URL", "Remove Source"]
        );
        assert_eq!(labels(&fixture.window, "MenuItemBase::shortcut")[1], "", "Remove Folder has no key");
        assert_eq!(labels(&fixture.window, "MenuItemBase::shortcut")[4], "", "Copy Feed URL has no key");
        assert_eq!(
            items("View"),
            ["Hide Sidebar", "Hide Read Articles", "Hide Images", "Refresh All", "Refresh Feed", "Reset Pane Widths"]
        );
        let view_keys = labels(&fixture.window, "MenuItemBase::shortcut");
        assert!(view_keys[0].ends_with('S'), "{view_keys:?}");
        assert!(view_keys[1].ends_with('H'), "{view_keys:?}");
        assert_eq!(view_keys[2], "", "{view_keys:?}");
        assert!(view_keys[3].ends_with('R') && view_keys[4].ends_with('R'), "{view_keys:?}");
        assert_ne!(view_keys[3], view_keys[4]);
        assert!(view_keys[5].ends_with('0'), "{view_keys:?}");
        assert_eq!(items("Article")[..5], ["Next Unread", "Mark All Read", "Open in Browser", "Star", "Mark as Unread"]);
        assert_eq!(labels(&fixture.window, "MenuItemBase::shortcut")[..5], ["N", "L", "O", "S", "U"]);
        assert_eq!(
            items("Article")[5..],
            ["Mark Below as Read", "Select Feed in Sidebar", "Mark All Read in Feed", "Copy Article URL"]
        );
        assert_eq!(labels(&fixture.window, "MenuItemBase::shortcut")[5..], ["", "", "", ""], "the new items have no key");
        let separator = "-".to_string();
        let titles: Vec<_> = article_menu_entries(&fixture.window).into_iter().map(|(title, _)| title).collect();
        assert_eq!(
            titles,
            [
                "Next Unread",
                "Mark All Read",
                "Open in Browser",
                "Star",
                "Mark as Unread",
                separator.as_str(),
                "Mark Below as Read",
                "Select Feed in Sidebar",
                "Mark All Read in Feed",
                "Copy Article URL"
            ]
        );
    }

    /// The entries of the Move to Folder submenu of the Edit menu, as (title, enabled).
    fn submenu_entries(window: &AppWindow) -> Vec<(String, bool)> {
        crate::ui_test::open_menu(window, "Edit");
        crate::ui_test::click(&crate::ui_test::menu_entry(window, "Move to Folder"));
        let entries: Vec<_> = i_slint_backend_testing::ElementQuery::from_root(window)
            .match_id("MenuItemBase::label")
            .find_all()
            .iter()
            .filter_map(|e| Some((e.accessible_label()?.to_string(), item_enabled(e))))
            .skip(6)
            .collect();
        crate::ui_test::close_menu(window);
        entries
    }

    /// A disabled menu item draws its label at half opacity.
    fn item_enabled(label: &i_slint_backend_testing::ElementHandle) -> bool {
        label.computed_opacity() > 0.9
    }

    fn titles(entries: &[(String, bool)]) -> Vec<&str> {
        entries.iter().map(|(title, _)| title.as_str()).collect()
    }

    #[test]
    fn a_refresh_with_the_same_folders_keeps_the_move_targets_model_and_a_changed_list_shows() {
        let mut s = test_state();
        let (_, a, _) = folder_with_two_feeds(&mut s);
        s.select_feed(a);
        let window = crate::ui_test::new_window();
        let titles = |w: &AppWindow| w.get_move_targets().iter().map(|t| t.title.to_string()).collect::<Vec<_>>();
        let model_address = |w: &AppWindow| w.get_move_targets().as_any() as *const dyn std::any::Any as *const ();

        ui_state::refresh(&window, &s);
        let first = model_address(&window);
        assert_eq!(titles(&window), ["News", "Unfiled"]);
        ui_state::refresh(&window, &s);
        assert_eq!(model_address(&window), first, "the same model");

        s.store.insert_folder("Tech").unwrap();
        s.reload_sidebar();
        ui_state::refresh(&window, &s);
        assert_eq!(model_address(&window), first, "the same model, new rows");
        assert_eq!(titles(&window), ["News", "Tech", "Unfiled"]);
    }

    #[test]
    fn the_move_to_folder_item_is_disabled_unless_a_feed_is_selected_and_shows_no_reason() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let fixture = menu_fixture(s);
        let item = |fixture: &MenuFixture| {
            crate::ui_test::open_menu(&fixture.window, "Edit");
            let entry = crate::ui_test::menu_entry(&fixture.window, "Move to Folder");
            (item_enabled(&entry), entry.accessible_description().unwrap_or_default().to_string())
        };
        assert_eq!(item(&fixture), (false, String::new()));

        fixture.state.borrow_mut().select_folder(1, w.news);
        ui_state::refresh(&fixture.window, &fixture.state.borrow());
        assert_eq!(item(&fixture), (false, String::new()), "a folder");

        fixture.state.borrow_mut().select_feed(w.a);
        ui_state::refresh(&fixture.window, &fixture.state.borrow());
        assert_eq!(item(&fixture), (true, String::new()));
        let action = fixture.window.get_move_feed_action();
        assert_eq!((action.enabled, action.reason.to_string()), (true, String::new()));
    }

    #[test]
    fn the_submenu_lists_the_folders_of_the_source_in_sidebar_order_then_unfiled_last_with_no_separator() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_feed(w.a);
        let fixture = menu_fixture(s);

        let entries = submenu_entries(&fixture.window);

        assert_eq!(titles(&entries), ["News", "Tech", "Unfiled"]);
    }

    #[test]
    fn the_submenu_always_lists_unfiled_also_when_the_sidebar_shows_no_unfiled_row() {
        let mut s = test_state();
        let (_, a, _) = folder_with_two_feeds(&mut s);
        assert!(s.feed_model.iter().all(|i| i.id != -1), "no Unfiled row");
        s.select_feed(a);
        let fixture = menu_fixture(s);

        assert_eq!(titles(&submenu_entries(&fixture.window)), ["News", "Unfiled"]);
    }

    #[test]
    fn the_current_folder_is_listed_and_disabled_and_a_feed_in_no_folder_shows_unfiled_disabled() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_feed(w.a);
        let fixture = menu_fixture(s);
        assert_eq!(
            submenu_entries(&fixture.window),
            [("News".to_string(), false), ("Tech".to_string(), true), ("Unfiled".to_string(), true)]
        );

        fixture.state.borrow_mut().select_feed(w.u);
        ui_state::refresh(&fixture.window, &fixture.state.borrow());
        assert_eq!(
            submenu_entries(&fixture.window),
            [("News".to_string(), true), ("Tech".to_string(), true), ("Unfiled".to_string(), false)]
        );
    }

    #[test]
    fn two_folders_with_one_name_are_both_listed_in_sidebar_order() {
        let mut s = test_state();
        let first = s.store.insert_folder("News").unwrap();
        let second = s.store.insert_folder("News").unwrap();
        let feed = s.store.insert_feed("https://a.example/feed", Some(first)).unwrap();
        s.reload_sidebar();
        s.select_feed(feed);
        let fixture = menu_fixture(s);

        let entries = submenu_entries(&fixture.window);
        assert_eq!(titles(&entries), ["News", "News", "Unfiled"]);
        assert_eq!(entries.iter().map(|(_, enabled)| *enabled).collect::<Vec<_>>(), [false, true, true]);

        crate::ui_test::open_menu(&fixture.window, "Edit");
        crate::ui_test::click(&crate::ui_test::menu_entry(&fixture.window, "Move to Folder"));
        let second_entry = i_slint_backend_testing::ElementQuery::from_root(&fixture.window)
            .match_accessible_label("News")
            .find_all()
            .remove(1);
        crate::ui_test::click(&second_entry);
        assert_eq!(folder_of(&fixture.state.borrow(), feed), Some(second));
    }

    #[test]
    fn the_submenu_lists_no_folder_of_another_source() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let second = second_source(&s);
        let foreign = s.store.insert_folder_in_source("Foreign", second).unwrap();
        s.store.insert_feed_in_source("https://o.example/feed", Some(foreign), second).unwrap();
        s.reload_sidebar();
        s.select_feed(w.a);
        let fixture = menu_fixture(s);

        assert_eq!(titles(&submenu_entries(&fixture.window)), ["News", "Tech", "Unfiled"]);
    }

    #[test]
    fn choosing_an_entry_moves_the_selected_feed_with_the_rules_of_a_move() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.store.set_folder_expanded(w.tech, false).unwrap();
        s.reload_sidebar();
        s.select_feed(w.a);
        let fixture = menu_fixture(s);
        let choose = |entry: &str| {
            crate::ui_test::click_submenu_item(&fixture.window, "Edit", "Move to Folder", entry);
        };

        choose("Tech");
        {
            let s = fixture.state.borrow();
            assert_eq!(folder_of(&s, w.a), Some(w.tech));
            assert!(s.store.get_folder_expanded(w.tech).unwrap(), "a collapsed folder expands");
            assert_eq!(s.selected, Selection::Feed(w.a));
        }

        choose("Unfiled");
        assert_eq!(folder_of(&fixture.state.borrow(), w.a), None);

        choose("News");
        assert_eq!(folder_of(&fixture.state.borrow(), w.a), Some(w.news));

        choose("News");
        assert_eq!(folder_of(&fixture.state.borrow(), w.a), Some(w.news), "the current folder takes no move");
    }

    #[test]
    fn the_submenu_follows_a_rename_of_a_folder_and_a_move() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_feed(w.a);
        let fixture = menu_fixture(s);
        assert_eq!(titles(&submenu_entries(&fixture.window)), ["News", "Tech", "Unfiled"]);

        {
            let mut s = fixture.state.borrow_mut();
            s.store.rename_folder(w.tech, "Science").unwrap();
            s.reload_sidebar();
            ui_state::refresh(&fixture.window, &s);
        }
        assert_eq!(titles(&submenu_entries(&fixture.window)), ["News", "Science", "Unfiled"]);

        crate::ui_test::click_submenu_item(&fixture.window, "Edit", "Move to Folder", "Science");
        assert_eq!(
            submenu_entries(&fixture.window),
            [("News".to_string(), true), ("Science".to_string(), false), ("Unfiled".to_string(), true)]
        );
    }

    #[test]
    fn the_nested_submenu_opens_in_the_menu_bar_and_a_click_on_an_entry_runs_it() {
        let window = crate::ui_test::new_window();
        crate::ui_test::show(&window);
        let moved: Rc<RefCell<Vec<i32>>> = Rc::default();
        window.on_move_selected_feed({
            let moved = moved.clone();
            move |id| moved.borrow_mut().push(id)
        });
        window.set_move_feed_action(crate::ActionState { enabled: true, reason: "".into() });
        window.set_move_targets(ModelRc::new(VecModel::from(vec![
            MoveTarget { id: 5, title: "News".into() },
            MoveTarget { id: -1, title: "Unfiled".into() },
        ])));
        window.set_move_current_folder(-1);

        assert_eq!(titles(&submenu_entries(&window)), ["News", "Unfiled"]);
        crate::ui_test::click_submenu_item(&window, "Edit", "Move to Folder", "News");
        assert_eq!(*moved.borrow(), [5]);

        crate::ui_test::click_submenu_item(&window, "Edit", "Move to Folder", "Unfiled");
        assert_eq!(*moved.borrow(), [5], "the current folder takes no click");
    }

    /// The window of a menu fixture, with the sidebar rows of the state.
    fn context_fixture(state: AppState) -> MenuFixture {
        let fixture = menu_fixture(state);
        fixture.window.set_feed_items(ModelRc::from(fixture.state.borrow().feed_model.clone()));
        fixture
    }

    /// Right-clicks the sidebar row of a feed.
    fn open_feed_menu(fixture: &MenuFixture, feed: i64) {
        crate::ui_test::close_menu(&fixture.window);
        let row = {
            let s = fixture.state.borrow();
            let source = s.feed_source_id(feed as i32).unwrap();
            s.sidebar_row(SidebarKind::Feed, source, feed as i32).unwrap()
        };
        feed_row_area(&fixture.window, row).mock_single_click(slint::platform::PointerEventButton::Right);
    }

    fn feed_row_area(window: &AppWindow, row: usize) -> i_slint_backend_testing::ElementHandle {
        i_slint_backend_testing::ElementHandle::find_by_element_id(window, "FeedList::main-area")
            .nth(row)
            .expect("the row is shown")
    }

    /// The item of the open menu with this title.
    /// A sidebar row can have the same accessible label.
    fn menu_item(window: &AppWindow, title: &str) -> i_slint_backend_testing::ElementHandle {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_id("MenuItemBase::label")
            .match_accessible_label(title)
            .find_first()
            .unwrap_or_else(|| panic!("no menu item {title}"))
    }

    /// The titles of the open menu with their enabled state.
    fn open_menu_entries(window: &AppWindow) -> Vec<(String, bool)> {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_id("MenuItemBase::label")
            .find_all()
            .iter()
            .filter_map(|e| Some((e.accessible_label()?.to_string(), item_enabled(e))))
            .collect()
    }

    /// The entries of the Move to Folder submenu of the context menu of a feed row.
    fn context_submenu_entries(fixture: &MenuFixture, feed: i64) -> Vec<(String, bool)> {
        open_feed_menu(fixture, feed);
        crate::ui_test::click(&crate::ui_test::menu_entry(&fixture.window, "Move to Folder"));
        let entries = open_menu_entries(&fixture.window).split_off(3);
        crate::ui_test::close_menu(&fixture.window);
        entries
    }

    /// Right-clicks the row of a feed, and chooses an entry of its Move to Folder submenu.
    fn choose_from_context_menu(fixture: &MenuFixture, feed: i64, entry: &str) {
        open_feed_menu(fixture, feed);
        crate::ui_test::click(&crate::ui_test::menu_entry(&fixture.window, "Move to Folder"));
        crate::ui_test::click(&menu_item(&fixture.window, entry));
        crate::ui_test::close_menu(&fixture.window);
    }

    #[test]
    fn a_feed_row_holds_its_folder_and_the_targets_of_its_source_and_the_feeds_of_a_source_share_one_model() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let second = second_source(&s);
        let other = s.store.insert_feed_in_source("https://o.example/feed", None, second).unwrap();
        s.reload_sidebar();
        let row = |kind: SidebarKind, id: i64| {
            s.feed_model.iter().find(|i| i.kind == kind && i64::from(i.id) == id).unwrap()
        };
        let titles = |item: &FeedListItem| item.move_targets.iter().map(|t| t.title.to_string()).collect::<Vec<_>>();
        let address = |item: &FeedListItem| item.move_targets.as_any() as *const dyn std::any::Any as *const ();

        let (a, b, c, u, o) = (
            row(SidebarKind::Feed, w.a),
            row(SidebarKind::Feed, w.b),
            row(SidebarKind::Feed, w.c),
            row(SidebarKind::Feed, w.u),
            row(SidebarKind::Feed, other),
        );
        assert_eq!([a.folder_id, c.folder_id, u.folder_id, o.folder_id], [w.news as i32, w.tech as i32, -1, -1]);
        assert_eq!(row(SidebarKind::Folder, w.news).folder_id, w.news as i32);
        assert_eq!(row(SidebarKind::Source, second).folder_id, -2);
        assert_eq!(titles(&a), ["News", "Tech", "Unfiled"]);
        assert_eq!(titles(&o), ["Unfiled"]);
        assert!(row(SidebarKind::Folder, w.news).move_targets.row_count() == 0);
        assert_eq!(address(&a), address(&b));
        assert_eq!(address(&a), address(&c));
        assert_eq!(address(&a), address(&u));
        assert_ne!(address(&a), address(&o));
    }

    #[test]
    fn the_context_menu_of_a_feed_row_holds_the_removal_the_move_and_then_the_copy() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let fixture = context_fixture(s);

        open_feed_menu(&fixture, w.a);

        assert_eq!(
            article_menu_entries(&fixture.window),
            [
                ("Remove Feed".to_string(), true),
                ("Move to Folder".to_string(), true),
                (SEPARATOR.to_string(), false),
                ("Copy Feed URL".to_string(), true)
            ]
        );
    }

    #[test]
    fn a_folder_row_menu_holds_rename_and_remove_and_a_source_row_menu_holds_remove_source() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let second = second_source(&s);
        s.reload_sidebar();
        let fixture = context_fixture(s);
        let menu_of = |kind: SidebarKind, source: i32, id: i64| {
            crate::ui_test::close_menu(&fixture.window);
            let row = fixture.state.borrow().sidebar_row(kind, source, id as i32).unwrap();
            feed_row_area(&fixture.window, row).mock_single_click(slint::platform::PointerEventButton::Right);
            open_menu_entries(&fixture.window)
        };

        assert_eq!(
            menu_of(SidebarKind::Folder, 1, w.news),
            [("Rename Folder…".to_string(), true), ("Remove Folder".to_string(), true)]
        );
        assert_eq!(menu_of(SidebarKind::Source, second as i32, second), [("Remove Source".to_string(), true)]);
    }

    #[test]
    fn the_context_menu_moves_the_row_it_opened_on_and_not_the_selected_feed() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_feed(w.a);
        let fixture = context_fixture(s);

        choose_from_context_menu(&fixture, w.c, "News");

        let s = fixture.state.borrow();
        assert_eq!(folder_of(&s, w.c), Some(w.news));
        assert_eq!(folder_of(&s, w.a), Some(w.news), "the selected feed stays where it was");
        assert_eq!(s.selected, Selection::Feed(w.a));
    }

    #[test]
    fn the_context_menu_changes_no_selection_no_pane_and_no_open_article() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_folder(1, w.news);
        let fixture = context_fixture(s);
        ui_state::refresh(&fixture.window, &fixture.state.borrow());
        fixture.window.set_focused_panel(1);
        fixture.window.set_selected_article_id(42);
        fixture.window.set_article_has_content(true);
        let folder_before = fixture.window.get_selected_folder_id();

        choose_from_context_menu(&fixture, w.c, "News");

        assert_eq!(folder_of(&fixture.state.borrow(), w.c), Some(w.news));
        assert_eq!(fixture.state.borrow().selected, Selection::Folder { source_id: 1, folder_id: w.news });
        assert_eq!(fixture.window.get_selected_folder_id(), folder_before);
        assert_eq!(fixture.window.get_selected_feed_id(), -1);
        assert_eq!(fixture.window.get_focused_panel(), 1);
        assert_eq!(fixture.window.get_selected_article_id(), 42);
        assert!(fixture.window.get_article_has_content());
    }

    #[test]
    fn the_context_menu_lists_the_targets_of_the_source_of_its_row() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let second = second_source(&s);
        let foreign = s.store.insert_folder_in_source("Foreign", second).unwrap();
        let other = s.store.insert_feed_in_source("https://o.example/feed", Some(foreign), second).unwrap();
        s.reload_sidebar();
        let fixture = context_fixture(s);

        assert_eq!(titles(&context_submenu_entries(&fixture, w.a)), ["News", "Tech", "Unfiled"]);
        assert_eq!(
            context_submenu_entries(&fixture, other),
            [("Foreign".to_string(), false), ("Unfiled".to_string(), true)]
        );
    }

    #[test]
    fn the_context_menu_lists_unfiled_last_and_disables_the_current_folder() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let fixture = context_fixture(s);

        assert_eq!(
            context_submenu_entries(&fixture, w.a),
            [("News".to_string(), false), ("Tech".to_string(), true), ("Unfiled".to_string(), true)]
        );
        assert_eq!(
            context_submenu_entries(&fixture, w.u),
            [("News".to_string(), true), ("Tech".to_string(), true), ("Unfiled".to_string(), false)]
        );
    }

    #[test]
    fn edit_copy_feed_url_copies_the_url_of_the_selected_feed() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_feed(w.c);
        let fixture = menu_fixture(s);
        show_selection(&fixture.window, &Selection::Feed(w.c));

        fixture.click("Edit", "Copy Feed URL");

        assert_eq!(pasted_text(), "https://c.example/feed");
    }

    #[test]
    fn the_context_menu_copies_the_url_of_its_row_and_changes_nothing_else() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_feed(w.a);
        let a1 = article_of(&s, w.a, "a1");
        s.open_article(a1);
        let fixture = context_fixture(s);
        show_selection(&fixture.window, &Selection::Feed(w.a));
        fixture.window.set_focused_panel(1);
        fixture.window.set_selected_article_id(a1 as i32);
        fixture.window.set_article_has_content(true);
        let rows = sidebar_rows(&fixture.state.borrow());

        open_feed_menu(&fixture, w.c);
        crate::ui_test::click(&menu_item(&fixture.window, "Copy Feed URL"));

        assert_eq!(pasted_text(), "https://c.example/feed");
        assert!(open_menu_entries(&fixture.window).is_empty(), "no menu stays open");
        let s = fixture.state.borrow();
        assert_eq!((s.selected.clone(), s.selected_article), (Selection::Feed(w.a), Some(a1)));
        assert_eq!(sidebar_rows(&s), rows);
        let window = &fixture.window;
        assert_eq!(window.get_selected_feed_id(), w.a as i32);
        assert_eq!(window.get_focused_panel(), 1);
        assert_eq!((window.get_selected_article_id(), window.get_article_has_content()), (a1 as i32, true));
        assert_eq!(window.get_sync_message().sentence, "", "no message");
        assert!(fixture.removal.borrow().is_none() && fixture.rename.borrow().is_empty(), "no dialog");
    }

    #[test]
    fn copy_feed_url_copies_the_stored_url_unchanged_from_both_entries() {
        let mut s = test_state();
        let url = "https://a.example/é/feed?token=a%20b&amp;x=1#top";
        let feed = s.store.insert_feed(url, None).unwrap();
        s.reload_sidebar();
        s.select_feed(feed);
        let fixture = context_fixture(s);
        show_selection(&fixture.window, &Selection::Feed(feed));
        let clear = || {
            fixture.window.set_clipboard_text("cleared".into());
            fixture.window.invoke_copy_clipboard_text();
            assert_eq!(pasted_text(), "cleared");
        };

        fixture.click("Edit", "Copy Feed URL");
        assert_eq!(pasted_text(), url);

        clear();
        open_feed_menu(&fixture, feed);
        crate::ui_test::click(&menu_item(&fixture.window, "Copy Feed URL"));
        assert_eq!(pasted_text(), url);
    }

    #[test]
    fn a_feed_that_no_source_lists_leaves_the_clipboard_as_it_is() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let fixture = menu_fixture(s);
        fixture.window.invoke_copy_feed_url(w.a as i32);
        assert_eq!(pasted_text(), "https://a.example/feed");

        fixture.window.invoke_copy_feed_url(9999);

        assert_eq!(pasted_text(), "https://a.example/feed");
    }

    #[test]
    fn a_click_on_the_disabled_entry_moves_nothing() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let fixture = context_fixture(s);
        // The row says the feed is in Tech, so Tech is disabled, while the store holds it in News.
        // Only a click that the menu lets through can then change the store.
        {
            let s = fixture.state.borrow();
            let row = s.sidebar_row(SidebarKind::Feed, 1, w.a as i32).unwrap();
            let mut item = s.feed_model.row_data(row).unwrap();
            item.folder_id = w.tech as i32;
            s.feed_model.set_row_data(row, item);
        }
        let rows = sidebar_rows(&fixture.state.borrow());

        choose_from_context_menu(&fixture, w.a, "Tech");

        let s = fixture.state.borrow();
        assert_eq!(folder_of(&s, w.a), Some(w.news));
        assert_eq!(sidebar_rows(&s), rows);
    }

    #[test]
    fn a_context_menu_move_of_the_open_articles_feed_out_of_the_selected_folder_closes_the_article() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_folder(1, w.news);
        let a1 = article_of(&s, w.a, "a1");
        s.open_article(a1);
        let fixture = context_fixture(s);
        show_selection(&fixture.window, &Selection::Folder { source_id: 1, folder_id: w.news });
        fixture.window.set_selected_article_id(a1 as i32);
        fixture.window.set_article_has_content(true);

        choose_from_context_menu(&fixture, w.a, "Tech");

        assert_eq!(folder_of(&fixture.state.borrow(), w.a), Some(w.tech));
        assert_eq!(fixture.state.borrow().selected_article, None);
        assert_eq!((fixture.window.get_selected_article_id(), fixture.window.get_article_has_content()), (-1, false));
        assert_eq!(fixture.state.borrow().selected, Selection::Folder { source_id: 1, folder_id: w.news });
    }

    #[test]
    fn a_context_menu_move_of_the_last_feed_out_of_the_selected_unfiled_folder_clears_the_selection() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_folder(1, UNFILED_FOLDER_ID);
        let u1 = article_of(&s, w.u, "u1");
        s.open_article(u1);
        let fixture = context_fixture(s);
        show_selection(&fixture.window, &Selection::Folder { source_id: 1, folder_id: UNFILED_FOLDER_ID });
        fixture.window.set_selected_article_id(u1 as i32);
        fixture.window.set_article_has_content(true);

        choose_from_context_menu(&fixture, w.u, "News");

        assert_eq!(folder_of(&fixture.state.borrow(), w.u), Some(w.news));
        assert_eq!(fixture.state.borrow().selected, Selection::None);
        assert_eq!(fixture.state.borrow().selected_article, None);
        let window = &fixture.window;
        assert_eq!((window.get_selected_folder_id(), window.get_selected_folder_source_id()), (-2, -1));
        assert_eq!((window.get_selected_article_id(), window.get_article_has_content()), (-1, false));
    }

    #[test]
    fn the_context_menu_move_follows_the_rules_of_step_1() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.store.set_folder_expanded(w.tech, false).unwrap();
        s.reload_sidebar();
        s.select_feed(w.a);
        let fixture = context_fixture(s);

        choose_from_context_menu(&fixture, w.a, "Tech");
        {
            let s = fixture.state.borrow();
            assert_eq!(folder_of(&s, w.a), Some(w.tech));
            assert!(s.store.get_folder_expanded(w.tech).unwrap(), "a collapsed folder expands");
            assert_eq!(s.selected, Selection::Feed(w.a), "a selected feed stays selected");
        }

        choose_from_context_menu(&fixture, w.u, "News");
        let rows = sidebar_rows(&fixture.state.borrow());
        assert!(rows.iter().all(|(_, id, _)| *id != -1), "the unfiled row goes with its last feed: {rows:?}");

        choose_from_context_menu(&fixture, w.b, "Unfiled");
        assert_eq!(folder_of(&fixture.state.borrow(), w.b), None);
        assert!(sidebar_rows(&fixture.state.borrow()).iter().any(|(_, id, _)| *id == -1));
    }

    /// A sidebar of many rows in the window, with the Edit callback connected.
    /// The folder "Top" is first, and the feeds `f0` to `f29` are in "Bottom".
    fn tall_move_fixture() -> (MenuFixture, i64, Vec<i64>) {
        let mut s = test_state();
        let top = s.store.insert_folder("Top").unwrap();
        let bottom = s.store.insert_folder("Bottom").unwrap();
        let feeds: Vec<i64> = (0..30)
            .map(|i| s.store.insert_feed(&format!("https://f{i}.example/feed"), Some(bottom)).unwrap())
            .collect();
        s.reload_sidebar();
        let fixture = menu_fixture(s);
        fixture.window.set_feed_items(ModelRc::from(fixture.state.borrow().feed_model.clone()));
        (fixture, top, feeds)
    }

    /// The y position of the sidebar row at `index`, when the list shows it.
    fn sidebar_row_y(window: &AppWindow, index: usize) -> Option<f32> {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
            .find_all()
            .into_iter()
            .find(|row| row.accessible_item_index() == Some(index))
            .map(|row| row.absolute_position().y)
    }

    fn sidebar_header_bottom(window: &AppWindow) -> f32 {
        let header = i_slint_backend_testing::ElementQuery::from_root(window)
            .match_type_name("PaneHeader")
            .find_all()
            .remove(0);
        header.absolute_position().y + header.size().height
    }

    #[test]
    fn a_selected_feed_that_moves_is_scrolled_into_view() {
        let (fixture, top, feeds) = tall_move_fixture();
        let last = *feeds.last().unwrap();
        fixture.state.borrow_mut().select_feed(last);
        let old_row = fixture.state.borrow().selected_row().unwrap();
        fixture.window.invoke_show_sidebar_row(old_row as i32);
        assert!(sidebar_row_y(&fixture.window, 2).is_none_or(|y| y < sidebar_header_bottom(&fixture.window)));

        fixture.window.invoke_move_selected_feed(top as i32);

        let new_row = fixture.state.borrow().selected_row().unwrap();
        assert_eq!(new_row, 2, "Starred, Top, then the feed");
        let y = sidebar_row_y(&fixture.window, new_row);
        assert!(y.is_some_and(|y| y >= sidebar_header_bottom(&fixture.window)), "{y:?}");
    }

    #[test]
    fn the_edit_item_on_a_selected_feed_whose_row_hides_in_a_collapsed_folder_or_source_does_not_panic_and_does_not_scroll() {
        let (fixture, _, feeds) = tall_move_fixture();
        let second = second_source(&fixture.state.borrow());
        let (y, f) = {
            let s = fixture.state.borrow();
            let x = s.store.insert_folder_in_source("X", second).unwrap();
            let y = s.store.insert_folder_in_source("Y", second).unwrap();
            let f = s.store.insert_feed_in_source("https://f.example/feed", Some(x), second).unwrap();
            s.store.set_source_expanded(second, false).unwrap();
            (y, f)
        };
        let last = *feeds.last().unwrap();
        {
            let mut s = fixture.state.borrow_mut();
            s.reload_sidebar();
            s.select_feed(f);
            assert_eq!(s.selected_row(), None, "the row hides in a collapsed source");
        }
        ui_state::refresh(&fixture.window, &fixture.state.borrow());
        let bottom_row = fixture.state.borrow().sidebar_row(SidebarKind::Feed, 1, last as i32).unwrap();
        fixture.window.invoke_show_sidebar_row(bottom_row as i32);
        let before = sidebar_row_y(&fixture.window, bottom_row);
        assert!(before.is_some());

        fixture.window.invoke_move_selected_feed(y as i32);

        assert_eq!(folder_of(&fixture.state.borrow(), f), Some(y));
        assert_eq!(sidebar_row_y(&fixture.window, bottom_row), before, "the list did not scroll");
    }

    #[test]
    fn a_selected_feed_that_moves_out_of_a_collapsed_folder_to_unfiled_shows_its_row() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_feed(w.c);
        s.store.set_folder_expanded(w.tech, false).unwrap();
        s.reload_sidebar();
        assert_eq!(s.selected_row(), None, "the row hides in a collapsed folder");
        let fixture = menu_fixture(s);

        fixture.window.invoke_move_selected_feed(-1);

        assert!(fixture.state.borrow().selected_row().is_some());
        assert_eq!(folder_of(&fixture.state.borrow(), w.c), None);
    }

    #[test]
    fn the_edit_callback_ignores_a_selection_that_is_not_a_feed() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_folder(1, w.news);
        let fixture = menu_fixture(s);

        fixture.window.invoke_move_selected_feed(w.tech as i32);

        assert_eq!(folder_of(&fixture.state.borrow(), w.a), Some(w.news));
    }

    /// Clicks the five Edit items for a selection.
    /// Returns how often each of the window callbacks ran:
    /// rename, remove feed, remove source, copy feed URL, remove folder.
    fn edit_item_runs(selection: impl FnOnce(&mut AppState, i64)) -> [u32; 5] {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        let folder_id = s.store.insert_folder("News").unwrap();
        s.store.insert_feed("https://c.example/feed", Some(folder_id)).unwrap();
        s.reload_sidebar();
        selection(&mut s, local_feed);
        let window = crate::ui_test::new_window();
        let runs: Rc<RefCell<[u32; 5]>> = Rc::default();
        window.on_remove_selected_folder({
            let runs = runs.clone();
            move || runs.borrow_mut()[4] += 1
        });
        window.on_copy_feed_url({
            let runs = runs.clone();
            move |_| runs.borrow_mut()[3] += 1
        });
        window.on_rename_selected_folder({
            let runs = runs.clone();
            move || runs.borrow_mut()[0] += 1
        });
        window.on_remove_selected_feed({
            let runs = runs.clone();
            move || runs.borrow_mut()[1] += 1
        });
        window.on_remove_selected_source({
            let runs = runs.clone();
            move || runs.borrow_mut()[2] += 1
        });
        ui_state::refresh(&window, &s);
        crate::ui_test::show(&window);

        for item in ["Rename Folder…", "Remove Feed", "Remove Source", "Copy Feed URL", "Remove Folder"] {
            crate::ui_test::click_menu_item(&window, "Edit", item);
        }

        *runs.borrow()
    }

    #[test]
    fn an_edit_item_activates_only_while_its_action_is_enabled() {
        let folder = |s: &AppState| {
            s.source_states[0].folder_states.iter().find(|f| f.folder.name == "News").unwrap().folder.id
        };
        assert_eq!(edit_item_runs(|_, _| {}), [0, 0, 0, 0, 0]);
        assert_eq!(edit_item_runs(|s, feed| s.select_feed(feed)), [0, 1, 0, 1, 0]);
        assert_eq!(edit_item_runs(|s, _| s.select_folder(1, folder(s))), [1, 0, 0, 0, 1]);
        assert_eq!(edit_item_runs(|s, _| s.select_folder(1, UNFILED_FOLDER_ID)), [0, 0, 0, 0, 0]);
        assert_eq!(edit_item_runs(|s, _| s.select_source(source_ids(s)[1])), [0, 0, 1, 0, 0]);
        assert_eq!(edit_item_runs(|s, _| s.select_source(1)), [0, 0, 0, 0, 0]);
    }

    #[test]
    fn the_selected_row_callbacks_ignore_a_row_of_another_kind() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        s.select_source(1);
        let fixture = menu_fixture(s);

        fixture.window.invoke_remove_selected_source();
        fixture.window.invoke_remove_selected_feed();
        fixture.window.invoke_rename_selected_folder();
        assert_eq!((fixture.removal_subject(), fixture.rename_name()), (None, None));

        fixture.state.borrow_mut().select_folder(1, UNFILED_FOLDER_ID);
        fixture.window.invoke_rename_selected_folder();
        assert_eq!(fixture.rename_name(), None);
    }

    #[test]
    fn edit_remove_feed_acts_on_the_selected_feed() {
        let mut s = test_state();
        let (local_feed, second_feed) = two_unfiled_sources(&mut s);
        s.select_feed(second_feed);
        let fixture = menu_fixture(s);

        fixture.click("Edit", "Remove Feed");

        assert_eq!(fixture.removal_subject().as_deref(), Some("Remove the feed “https://b.example/feed”?"));
        assert_eq!(fixture.state.borrow().selected, Selection::Feed(second_feed));
        assert!(feed_exists(&fixture.state, local_feed) && feed_exists(&fixture.state, second_feed));
    }

    #[test]
    fn edit_remove_feed_does_nothing_while_no_feed_is_selected() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        s.select_folder(1, UNFILED_FOLDER_ID);
        let fixture = menu_fixture(s);

        fixture.click("Edit", "Remove Feed");

        assert_eq!(fixture.removal_subject(), None);
    }

    #[test]
    fn edit_remove_source_acts_on_the_selected_source_but_not_the_local_one() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        s.select_source(1);
        let fixture = menu_fixture(s);

        fixture.click("Edit", "Remove Source");
        assert_eq!(fixture.removal_subject(), None);

        fixture.state.borrow_mut().select_source(second);
        ui_state::refresh(&fixture.window, &fixture.state.borrow());
        fixture.click("Edit", "Remove Source");
        assert_eq!(fixture.removal_subject().as_deref(), Some("Remove the source “Second”?"));
        assert_eq!(fixture.state.borrow().selected, Selection::Source(second));
    }

    #[test]
    fn edit_rename_folder_opens_the_dialog_for_the_selected_folder() {
        let mut s = test_state();
        let folder_id = s.store.insert_folder("News").unwrap();
        s.store.insert_feed("https://a.example/feed", Some(folder_id)).unwrap();
        s.reload_sidebar();
        s.select_folder(1, folder_id);
        let fixture = menu_fixture(s);

        fixture.click("Edit", "Rename Folder…");

        assert_eq!(fixture.rename_name().as_deref(), Some("News"));
        assert_eq!(fixture.state.borrow().selected, Selection::Folder { source_id: 1, folder_id });
    }

    #[test]
    fn edit_rename_folder_does_nothing_for_the_unfiled_folder() {
        let mut s = test_state();
        s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();
        s.select_folder(1, UNFILED_FOLDER_ID);
        let fixture = menu_fixture(s);

        fixture.click("Edit", "Rename Folder…");

        assert_eq!(fixture.rename_name(), None);
    }

    #[test]
    fn the_context_menu_callbacks_act_on_their_own_row() {
        let mut s = test_state();
        let (local_feed, second_feed) = two_unfiled_sources(&mut s);
        s.select_feed(second_feed);
        let fixture = menu_fixture(s);

        fixture.window.invoke_remove_feed(local_feed as i32);
        assert_eq!(fixture.removal_subject().as_deref(), Some("Remove the feed “https://a.example/feed”?"));
        fixture.window.invoke_rename_folder(9, "Other".into());
        assert_eq!(fixture.rename_name().as_deref(), Some("Other"));

        assert_eq!(fixture.state.borrow().selected, Selection::Feed(second_feed));
    }

    #[test]
    fn removing_the_selected_feed_from_the_menu_disables_its_actions() {
        let mut s = test_state();
        let (_, second_feed) = two_unfiled_sources(&mut s);
        s.select_feed(second_feed);
        let fixture = menu_fixture(s);
        assert!(fixture.window.get_remove_feed_action().enabled);

        fixture.click("Edit", "Remove Feed");
        click_dialog_button(fixture.removal.borrow().as_ref().unwrap(), "Remove");

        assert!(!feed_exists(&fixture.state, second_feed));
        assert!(!fixture.window.get_remove_feed_action().enabled);
        assert!(!fixture.window.get_mark_all_read_action().enabled);
    }

    #[test]
    fn removing_the_selected_source_from_the_menu_disables_its_actions() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        s.select_source(second);
        let fixture = menu_fixture(s);
        assert!(fixture.window.get_remove_source_action().enabled);

        fixture.click("Edit", "Remove Source");
        click_dialog_button(fixture.removal.borrow().as_ref().unwrap(), "Remove");

        assert_eq!(source_ids(&fixture.state.borrow()), [LOCAL_SOURCE_ID]);
        assert!(!fixture.window.get_remove_source_action().enabled);
        assert!(!fixture.window.get_mark_all_read_action().enabled);
    }

    // ── Keys of the Article menu ──────────────────────────────────────────────

    /// Types N and L in a window for this state.
    /// Returns how often the window asked for Next Unread and for Mark All Read.
    fn key_runs(state: AppState) -> (u32, u32) {
        let window = crate::ui_test::new_window();
        let next = Rc::new(std::cell::Cell::new(0));
        let mark = Rc::new(std::cell::Cell::new(0));
        window.on_next_unread({
            let next = next.clone();
            move || next.set(next.get() + 1)
        });
        window.on_mark_all_read({
            let mark = mark.clone();
            move || mark.set(mark.get() + 1)
        });
        ui_state::refresh(&window, &state);
        crate::ui_test::show(&window);

        crate::ui_test::press_key(&window, "n");
        crate::ui_test::press_key(&window, "l");

        (next.get(), mark.get())
    }

    /// A feed whose articles are all read, selected.
    /// Next Unread is off, and Mark All Read is on.
    fn all_read_feed_selected() -> AppState {
        let mut s = test_state();
        let feed = feed_with_linked_articles(&mut s, &[None]);
        s.store.mark_all_read_feed(feed).unwrap();
        s.reload_sidebar();
        s.select_feed(feed);
        s
    }

    /// A feed with an unread article, and nothing selected.
    /// Next Unread is on, and Mark All Read is off.
    fn unread_feed_not_selected() -> AppState {
        let mut s = test_state();
        feed_with_linked_articles(&mut s, &[None]);
        s
    }

    #[test]
    fn n_does_nothing_while_next_unread_is_disabled() {
        assert_eq!(key_runs(all_read_feed_selected()).0, 0);
        assert_eq!(key_runs(test_state()).0, 0);
    }

    #[test]
    fn l_does_nothing_while_mark_all_read_is_disabled() {
        assert_eq!(key_runs(unread_feed_not_selected()).1, 0);
        assert_eq!(key_runs(test_state()).1, 0);
    }

    #[test]
    fn n_and_l_run_once_while_their_actions_are_enabled() {
        assert_eq!(key_runs(unread_feed_not_selected()).0, 1);
        assert_eq!(key_runs(all_read_feed_selected()).1, 1);
    }

    // ── Hidden sidebar ────────────────────────────────────────────────────────

    #[test]
    fn next_unread_selects_a_feed_that_the_hidden_sidebar_holds() {
        let mut s = test_state();
        let read = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let unread = s.store.insert_feed("https://b.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(read, "a")]).unwrap();
        s.store.upsert_articles(&[article(unread, "b")]).unwrap();
        s.store.mark_all_read_feed(read).unwrap();
        s.reload_sidebar();
        s.select_feed(read);
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        let asked = Rc::new(RefCell::new(Vec::new()));
        window.on_feed_selected({
            let asked = asked.clone();
            move |id| asked.borrow_mut().push(id as i64)
        });
        connect_next_unread(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        crate::ui_test::click_menu_item(&window, "View", "Hide Sidebar");
        assert!(!window.get_sidebar_visible());

        crate::ui_test::press_key(&window, "n");

        assert_eq!(*asked.borrow(), [unread]);
    }

    #[test]
    fn the_edit_items_stay_enabled_while_the_sidebar_is_hidden() {
        let mut s = test_state();
        let (_, second_feed) = two_unfiled_sources(&mut s);
        s.select_feed(second_feed);
        let fixture = menu_fixture(s);
        fixture.click("View", "Hide Sidebar");
        assert!(!fixture.window.get_sidebar_visible());
        assert!(fixture.window.get_remove_feed_action().enabled);

        fixture.click("Edit", "Remove Feed");

        assert_eq!(fixture.removal_subject().as_deref(), Some("Remove the feed “https://b.example/feed”?"));
        assert_eq!(fixture.state.borrow().selected, Selection::Feed(second_feed));
    }

    // ── Headers, feed names and placeholders ───────────────────────────────────

    fn set_title(s: &mut AppState, feed_id: i64, title: &str) {
        s.store
            .update_feed_meta(feed_id, r2s2_core::store::FeedMetaUpdate { title: Some(title.into()), ..Default::default() })
            .unwrap();
        s.reload_sidebar();
    }

    #[test]
    fn the_sidebar_total_counts_each_feed_once_over_all_sources() {
        let mut s = test_state();
        let (_, _) = two_unfiled_sources(&mut s);
        let folder = s.store.insert_folder("News").unwrap();
        let foldered = s.store.insert_feed("https://c.example/feed", Some(folder)).unwrap();
        s.store
            .upsert_articles(&[article(foldered, "c1"), article(foldered, "c2"), article(foldered, "c3")])
            .unwrap();
        s.reload_sidebar();

        // The folder row and the feed row both show 3, and the other feeds have 2 and 1.
        assert_eq!(shown_unread(&s, SidebarKind::Folder, folder), 3);
        assert_eq!(shown_unread(&s, SidebarKind::Feed, foldered), 3);
        assert_eq!(sidebar_total_unread(&s.source_states, &s.feed_unread), 6);
        assert_eq!(s.pane_texts().sidebar_detail, "6 unread");
    }

    #[test]
    fn a_late_unread_count_of_a_removed_feed_does_not_change_the_sidebar_total() {
        let mut s = test_state();
        let (local_feed, _) = two_unfiled_sources(&mut s);
        s.remove_feed(local_feed, None).unwrap();
        let before = s.pane_texts().sidebar_detail;

        s.apply_update(UiUpdate::UnreadCountChanged { feed_id: local_feed, unread: 5 });

        assert_eq!(s.pane_texts().sidebar_detail, before);
    }

    #[test]
    fn the_sidebar_total_is_zero_with_no_feeds() {
        let s = test_state();
        assert_eq!(sidebar_total_unread(&s.source_states, &s.feed_unread), 0);
        assert_eq!(s.pane_texts().sidebar_detail, "0 unread");
    }

    #[test]
    fn the_list_header_of_the_starred_row_is_starred_and_counts_the_unread_articles_of_the_list() {
        let (mut s, _) = starred_state();
        s.select_starred();

        let (name, unread) = list_header(&s.selected, &s.source_states, &s.current_articles);

        assert_eq!((name.as_str(), unread), ("Starred", Some(2)));
    }

    #[test]
    fn the_list_header_names_a_source_and_counts_its_unread_articles() {
        let mut s = test_state();
        let (_, second_feed) = two_unfiled_sources(&mut s);
        s.store.mark_read(s.store.get_articles_for_feed(second_feed).unwrap()[0].id).unwrap();
        let second = source_ids(&s)[1];
        s.load_source(1);

        assert_eq!(list_header(&s.selected, &s.source_states, &s.current_articles), ("Local".to_string(), Some(2)));
        s.load_source(second);
        assert_eq!(list_header(&s.selected, &s.source_states, &s.current_articles), ("Second".to_string(), Some(0)));
    }

    #[test]
    fn the_list_header_names_a_folder_and_counts_its_unread_articles() {
        let mut s = test_state();
        let (folder, a, _) = folder_with_two_feeds(&mut s);
        s.load_folder(1, folder);
        assert_eq!(list_header(&s.selected, &s.source_states, &s.current_articles), ("News".to_string(), Some(2)));

        s.mark_read_and_update(s.current_articles.iter().find(|x| x.feed_id == a).unwrap().id);

        assert_eq!(list_header(&s.selected, &s.source_states, &s.current_articles), ("News".to_string(), Some(1)));
    }

    #[test]
    fn the_list_header_names_the_unfiled_folder_of_its_source() {
        let mut s = test_state();
        let (_, second_feed) = two_unfiled_sources(&mut s);
        let second = source_ids(&s)[1];
        s.load_folder(second, UNFILED_FOLDER_ID);

        let (name, unread) = list_header(&s.selected, &s.source_states, &s.current_articles);

        assert_eq!((name.as_str(), unread), ("Unfiled", Some(1)));
        assert_eq!(s.current_articles[0].feed_id, second_feed);
    }

    #[test]
    fn the_list_header_names_a_feed_by_its_title_or_its_url() {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(feed, "a1")]).unwrap();
        s.reload_sidebar();
        s.load_feed(feed);
        assert_eq!(
            list_header(&s.selected, &s.source_states, &s.current_articles),
            ("https://a.example/feed".to_string(), Some(1))
        );

        set_title(&mut s, feed, "Alpha");

        assert_eq!(list_header(&s.selected, &s.source_states, &s.current_articles), ("Alpha".to_string(), Some(1)));
    }

    #[test]
    fn a_selection_that_names_nothing_has_no_unread_detail() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        s.selected = Selection::Source(9999);

        let texts = s.pane_texts();

        assert_eq!((texts.list_title.as_str(), texts.list_detail.as_str()), ("No selection", ""));
    }

    #[test]
    fn the_list_header_with_nothing_selected_says_no_selection() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        assert_eq!(list_header(&s.selected, &s.source_states, &s.current_articles), ("No selection".to_string(), None));
        let texts = s.pane_texts();
        assert_eq!((texts.list_title.as_str(), texts.list_detail.as_str()), ("No selection", ""));
    }

    #[test]
    fn the_list_header_count_is_the_count_of_the_selected_sidebar_row() {
        let mut s = test_state();
        let (folder, a, b) = folder_with_two_feeds(&mut s);
        s.load_folder(1, folder);
        assert_eq!(s.pane_texts().list_detail, format!("{} unread", shown_unread(&s, SidebarKind::Folder, folder)));
        s.load_feed(a);
        assert_eq!(s.pane_texts().list_detail, format!("{} unread", shown_unread(&s, SidebarKind::Feed, a)));
        s.load_feed(b);
        assert_eq!(s.pane_texts().list_detail, "1 unread");
    }

    #[test]
    fn an_article_row_shows_the_name_of_its_feed() {
        let mut s = test_state();
        let folder = s.store.insert_folder("News").unwrap();
        let a = s.store.insert_feed("https://a.example/feed", Some(folder)).unwrap();
        let b = s.store.insert_feed("https://b.example/feed", Some(folder)).unwrap();
        s.store.upsert_articles(&[article(a, "a1"), article(b, "b1")]).unwrap();
        s.reload_sidebar();
        set_title(&mut s, a, "Alpha");

        s.load_folder(1, folder);

        let names: Vec<(i32, String)> =
            s.article_model.iter().map(|item| (item.feed_id, item.feed_name.to_string())).collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&(a as i32, "Alpha".to_string())));
        assert!(names.contains(&(b as i32, "https://b.example/feed".to_string())));
    }

    #[test]
    fn a_feed_title_update_changes_the_names_in_the_shown_list() {
        let mut s = test_state();
        let a = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let b = s.store.insert_feed("https://b.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(a, "a1"), article(b, "b1")]).unwrap();
        s.reload_sidebar();
        s.load_folder(1, UNFILED_FOLDER_ID);

        s.apply_update(UiUpdate::FeedMetaUpdated { feed_id: a, title: "Alpha".into(), site_url: None });

        let name_of = |s: &AppState, feed: i64| {
            s.article_model.iter().find(|item| item.feed_id == feed as i32).unwrap().feed_name.to_string()
        };
        assert_eq!(name_of(&s, a), "Alpha");
        assert_eq!(name_of(&s, b), "https://b.example/feed");
        // A list that loads later takes the new name too.
        s.load_folder(1, UNFILED_FOLDER_ID);
        assert_eq!(name_of(&s, a), "Alpha");
    }

    #[test]
    fn a_feed_title_update_changes_the_list_header_of_that_feed() {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();
        s.load_feed(feed);

        s.apply_update(UiUpdate::FeedMetaUpdated { feed_id: feed, title: "Alpha".into(), site_url: None });

        assert_eq!(s.pane_texts().list_title, "Alpha");
    }

    #[test]
    fn the_list_placeholder_follows_the_state_with_the_first_run_priority() {
        const NONE_TEXT: &str = "Select a feed, folder or source to see its articles.";
        const EMPTY: &str = "No articles yet.";
        let feed = Selection::Feed(1);
        let folder = Selection::Folder { source_id: 1, folder_id: 2 };
        let source = Selection::Source(1);
        // With no feeds and nothing selected, the first-run text wins.
        assert_eq!(list_placeholder(false, &Selection::None, 0, false, false), EMPTY);
        assert_eq!(list_placeholder(true, &Selection::None, 0, false, false), NONE_TEXT);
        assert_eq!(list_placeholder(true, &feed, 0, false, false), EMPTY);
        assert_eq!(list_placeholder(true, &folder, 0, false, false), EMPTY);
        assert_eq!(list_placeholder(true, &source, 0, false, false), EMPTY);
        assert_eq!(list_placeholder(true, &feed, 3, false, false), "");
        assert_eq!(list_placeholder(true, &folder, 1, false, false), "");
        assert_eq!(list_placeholder(true, &source, 1, false, false), "");
    }

    #[test]
    fn the_sidebar_placeholder_shows_only_with_no_feeds() {
        assert_eq!(sidebar_placeholder(false), "No feeds yet. Use Add Feed or Import OPML.");
        assert_eq!(sidebar_placeholder(true), "");
    }

    #[test]
    fn the_pane_texts_follow_the_state_of_the_store_and_the_selection() {
        let mut s = test_state();
        let first_run = s.pane_texts();
        assert_eq!(first_run.list_placeholder, "No articles yet.");
        assert_eq!(first_run.sidebar_placeholder, "No feeds yet. Use Add Feed or Import OPML.");

        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();
        let idle = s.pane_texts();
        assert_eq!(idle.list_placeholder, "Select a feed, folder or source to see its articles.");
        assert_eq!(idle.sidebar_placeholder, "");

        s.load_feed(feed);
        assert_eq!(s.pane_texts().list_placeholder, "No articles yet.");

        articles_added(&mut s, feed, "a1");
        assert_eq!(s.pane_texts().list_placeholder, "");
    }

    #[test]
    fn renaming_the_selected_folder_changes_the_list_header() {
        let mut s = test_state();
        let (folder, _, _) = folder_with_two_feeds(&mut s);
        s.select_folder(1, folder);
        let fixture = menu_fixture(s);
        assert_eq!(fixture.window.get_list_header_title(), "News");

        fixture.window.invoke_rename_selected_folder();
        fixture.rename.borrow().last().unwrap().1.invoke_accepted("Tech".into());

        assert_eq!(fixture.window.get_list_header_title(), "Tech");
    }

    #[test]
    fn the_window_gets_the_pane_texts_when_the_state_changes() {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();
        let fixture = menu_fixture(s);
        let window = &fixture.window;
        assert_eq!(window.get_list_header_title(), "No selection");
        assert_eq!(window.get_sidebar_header_detail(), "0 unread");

        {
            let mut s = fixture.state.borrow_mut();
            s.select_feed(feed);
            let update = UiUpdate::UnreadCountChanged { feed_id: feed, unread: 4 };
            apply_update_to_window(&mut s, update, window);
        }

        assert_eq!(window.get_sidebar_header_detail(), "4 unread");
        assert_eq!(window.get_list_header_title(), "https://a.example/feed");
    }

    /// The placeholder texts that the window shows: the sidebar one, then the list one.
    fn placeholders(window: &AppWindow) -> (Option<String>, Option<String>) {
        let text = |id: &str| {
            i_slint_backend_testing::ElementQuery::from_root(window)
                .match_id(id)
                .find_first()
                .map(|e| e.accessible_label().unwrap().to_string())
        };
        (text("FeedList::placeholder-text"), text("ArticleList::placeholder-text"))
    }

    /// Shows the models of the state in the window.
    fn bind_models(fixture: &MenuFixture) {
        let s = fixture.state.borrow();
        fixture.window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        fixture.window.set_article_items(ModelRc::from(s.article_model.clone()));
        ui_state::refresh(&fixture.window, &s);
    }

    #[test]
    fn the_window_shows_the_placeholder_texts_of_each_state() {
        const NO_FEEDS: &str = "No feeds yet. Use Add Feed or Import OPML.";
        const NONE_TEXT: &str = "Select a feed, folder or source to see its articles.";
        const EMPTY: &str = "No articles yet.";
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let folder = s.store.insert_folder("News").unwrap();
        s.store.insert_feed("https://b.example/feed", Some(folder)).unwrap();
        s.reload_sidebar();
        let fixture = menu_fixture(s);
        bind_models(&fixture);
        let window = &fixture.window;
        let shown = |a: Option<&str>, b: Option<&str>| (a.map(String::from), b.map(String::from));
        let refresh = || ui_state::refresh(window, &fixture.state.borrow());

        assert_eq!(placeholders(window), shown(None, Some(NONE_TEXT)), "feeds, nothing selected");

        fixture.state.borrow_mut().select_feed(feed);
        refresh();
        assert_eq!(placeholders(window), shown(None, Some(EMPTY)), "an empty feed");

        fixture.state.borrow_mut().select_folder(1, folder);
        refresh();
        assert_eq!(placeholders(window), shown(None, Some(EMPTY)), "an empty folder");

        fixture.state.borrow_mut().select_source(1);
        refresh();
        assert_eq!(placeholders(window), shown(None, Some(EMPTY)), "an empty source");

        {
            let mut s = fixture.state.borrow_mut();
            s.store.upsert_articles(&[article(feed, "a1")]).unwrap();
            s.select_feed(feed);
        }
        refresh();
        assert_eq!(placeholders(window), shown(None, None), "a feed with articles");

        {
            let mut s = fixture.state.borrow_mut();
            s.store.delete_feed(feed).unwrap();
            let other = s.store.get_feeds().unwrap()[0].id;
            s.store.delete_feed(other).unwrap();
            s.reload_sidebar();
            s.clear_selection();
        }
        refresh();
        assert_eq!(placeholders(window), shown(Some(NO_FEEDS), Some(EMPTY)), "no feeds: the first-run text wins");
    }

    // The accents of the four styles: Fluent light #005FB8, Fluent dark #60CDFF, Cupertino #326CCF.
    #[test]
    fn text_on_accent_is_white_or_black_by_the_lightness_of_the_accent() {
        let white = slint::Color::from_rgb_u8(255, 255, 255);
        let black = slint::Color::from_rgb_u8(0, 0, 0);
        let rgb = slint::Color::from_rgb_u8;
        assert_eq!(text_on_accent(rgb(0x00, 0x5F, 0xB8)), white, "fluent light");
        assert_eq!(text_on_accent(rgb(0x60, 0xCD, 0xFF)), black, "fluent dark");
        assert_eq!(text_on_accent(rgb(0x32, 0x6C, 0xCF)), white, "cupertino light and dark");
    }

    #[test]
    fn text_on_accent_meets_4_5_to_1_on_any_accent() {
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    let accent = slint::Color::from_rgb_u8(r, g, b);
                    let ratio = crate::ui_test::contrast(accent, text_on_accent(accent));
                    assert!(ratio >= 4.5, "{r},{g},{b}: {ratio}:1");
                }
            }
        }
    }

    // ── Open the first unread article ────────────────────────────────────────

    fn read_article(feed_id: i64, guid: &str, is_read: bool) -> Article {
        Article { is_read, ..article(feed_id, guid) }
    }

    #[test]
    fn the_first_unread_article_is_the_first_one_the_list_shows() {
        let list = [read_article(1, "a", true), read_article(1, "b", false), read_article(1, "c", false)];
        let list: Vec<_> = list.into_iter().enumerate().map(|(i, a)| Article { id: i as i64 + 10, ..a }).collect();
        assert_eq!(first_unread_or_top(&list), Some(11));
    }

    #[test]
    fn the_top_article_is_the_one_to_open_when_all_are_read() {
        let list = [read_article(1, "a", true), read_article(1, "b", true)];
        let list: Vec<_> = list.into_iter().enumerate().map(|(i, a)| Article { id: i as i64 + 10, ..a }).collect();
        assert_eq!(first_unread_or_top(&list), Some(10));
    }

    #[test]
    fn an_empty_list_has_no_article_to_open() {
        assert_eq!(first_unread_or_top(&[]), None);
    }

    #[test]
    fn top_article_to_open_is_row_zero_as_shown_and_not_the_first_unread() {
        let list = [read_article(1, "a", true), read_article(1, "b", false)];
        let list: Vec<_> = list.into_iter().enumerate().map(|(i, a)| Article { id: i as i64 + 10, ..a }).collect();
        assert_eq!(top_article_to_open(&list, None), Some(10));
        assert_eq!(first_unread_or_top(&list), Some(11));
    }

    #[test]
    fn top_article_to_open_is_none_with_an_article_open_or_an_empty_list() {
        let list = [read_article(1, "a", false)];
        let list: Vec<_> = list.into_iter().map(|a| Article { id: 10, ..a }).collect();
        assert_eq!(top_article_to_open(&list, Some(10)), None);
        assert_eq!(top_article_to_open(&list, Some(99)), None);
        assert_eq!(top_article_to_open(&[], None), None);
    }

    struct SidebarFixture {
        state: Rc<RefCell<AppState>>,
        window: AppWindow,
        folder: i64,
        feed: i64,
        second: i64,
        empty_feed: i64,
    }

    /// Two sources.
    /// The local one has the folder "News" with a feed of two unread articles, and an empty feed.
    fn sidebar_fixture() -> SidebarFixture {
        let mut s = test_state();
        let second = second_source(&s);
        let folder = s.store.insert_folder("News").unwrap();
        let feed = s.store.insert_feed("https://a.example/feed", Some(folder)).unwrap();
        let empty_feed = s.store.insert_feed("https://c.example/feed", Some(folder)).unwrap();
        let other = s.store.insert_feed_in_source("https://b.example/feed", None, second).unwrap();
        s.store.upsert_articles(&[article(feed, "a1"), article(feed, "a2")]).unwrap();
        s.store.upsert_articles(&[article(other, "b1")]).unwrap();
        s.reload_sidebar();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        SidebarFixture { state, window, folder, feed, second, empty_feed }
    }

    impl SidebarFixture {
        fn row_of(&self, kind: SidebarKind, id: i64) -> usize {
            let s = self.state.borrow();
            s.feed_model.iter().position(|i| i.kind == kind && i.id == id as i32).unwrap()
        }

        fn click_row(&self, kind: SidebarKind, id: i64) {
            let row = self.row_of(kind, id);
            let areas = i_slint_backend_testing::ElementQuery::from_root(&self.window)
                .match_id("FeedList::main-area")
                .find_all();
            crate::ui_test::click(&areas[row]);
        }

        fn click_chevron(&self, kind: SidebarKind, id: i64) {
            let row = self.row_of(kind, id);
            let before = self.state.borrow().feed_model.iter().take(row)
                .filter(|i| !matches!(i.kind, SidebarKind::Feed | SidebarKind::Starred)).count();
            let chevrons = i_slint_backend_testing::ElementQuery::from_root(&self.window)
                .match_id("FeedList::chevron")
                .find_all();
            crate::ui_test::click(&chevrons[before]);
        }

        fn unread_in(&self, feed: i64) -> usize {
            self.state.borrow().store.get_articles_for_feed(feed).unwrap().iter().filter(|a| !a.is_read).count()
        }
    }

    #[test]
    fn a_click_on_a_feed_row_opens_the_first_unread_article_and_marks_it_read() {
        let f = sidebar_fixture();
        f.click_row(SidebarKind::Feed, f.feed);

        let top = f.state.borrow().current_articles[0].id;
        assert_eq!(f.window.get_selected_article_id(), top as i32);
        assert!(f.window.get_article_has_content());
        assert_eq!(f.unread_in(f.feed), 1);
    }

    #[test]
    fn a_click_on_a_folder_row_opens_the_first_unread_article_and_marks_it_read() {
        let f = sidebar_fixture();
        f.click_row(SidebarKind::Folder, f.folder);

        let top = f.state.borrow().current_articles[0].id;
        assert_eq!(f.window.get_selected_article_id(), top as i32);
        assert_eq!(f.unread_in(f.feed), 1);
    }

    #[test]
    fn a_click_on_a_source_row_opens_the_first_unread_article_and_marks_it_read() {
        let f = sidebar_fixture();
        f.click_row(SidebarKind::Source, LOCAL_SOURCE_ID);

        let top = f.state.borrow().current_articles[0].id;
        assert_eq!(f.window.get_selected_article_id(), top as i32);
        assert_eq!(f.unread_in(f.feed), 1);
    }

    #[test]
    fn a_click_opens_the_top_article_when_no_article_is_unread() {
        let f = sidebar_fixture();
        f.state.borrow().store.mark_all_read_feed(f.feed).unwrap();
        f.click_row(SidebarKind::Feed, f.feed);

        let top = f.state.borrow().current_articles[0].id;
        assert_eq!(f.window.get_selected_article_id(), top as i32);
        assert!(f.window.get_article_has_content());
    }

    #[test]
    fn a_click_on_an_empty_list_opens_nothing() {
        let f = sidebar_fixture();
        f.click_row(SidebarKind::Feed, f.empty_feed);

        assert!(f.state.borrow().current_articles.is_empty());
        assert_eq!(f.window.get_selected_article_id(), -1);
        assert!(!f.window.get_article_has_content());
    }

    #[test]
    fn a_click_on_the_selected_row_opens_the_first_unread_article_again() {
        let f = sidebar_fixture();
        f.click_row(SidebarKind::Feed, f.feed);
        let first = f.window.get_selected_article_id();

        f.click_row(SidebarKind::Feed, f.feed);

        let second = f.window.get_selected_article_id();
        assert_ne!(first, -1);
        assert_ne!(second, -1);
        assert_ne!(second, first);
        assert_eq!(f.unread_in(f.feed), 0);
    }

    #[test]
    fn a_click_on_a_chevron_opens_nothing() {
        let f = sidebar_fixture();
        let expanded = |f: &SidebarFixture, kind, id| {
            let row = f.row_of(kind, id);
            f.state.borrow().feed_model.row_data(row).unwrap().is_expanded
        };
        assert!(expanded(&f, SidebarKind::Folder, f.folder));
        f.click_chevron(SidebarKind::Folder, f.folder);
        assert!(!expanded(&f, SidebarKind::Folder, f.folder));
        assert!(expanded(&f, SidebarKind::Source, f.second));
        f.click_chevron(SidebarKind::Source, f.second);
        assert!(!expanded(&f, SidebarKind::Source, f.second));

        assert_eq!(f.window.get_selected_article_id(), -1);
        assert_eq!(f.unread_in(f.feed), 2);
    }

    #[test]
    fn right_arrow_from_the_sidebar_opens_the_first_row_after_a_key_step() {
        use slint::platform::Key;
        let f = sidebar_fixture();
        f.window.invoke_feed_selected(f.feed as i32);
        f.window.set_focused_panel(0);
        let first = f.state.borrow().current_articles[0].id;
        assert_eq!(f.window.get_selected_article_id(), -1, "a key step opens nothing");

        crate::ui_test::press_key(&f.window, Key::RightArrow);

        assert_eq!(f.window.get_selected_article_id(), first as i32);
        assert!(f.window.get_article_has_content());
        assert_eq!(f.state.borrow().selected_article, Some(first));
        assert_eq!(f.state.borrow().store.session_load("selected_article_id").unwrap(), Some(first.to_string()));
        let read = |id: i64| f.state.borrow().store.get_articles_for_feed(f.feed).unwrap()
            .iter().find(|a| a.id == id).unwrap().is_read;
        assert!(read(first));
        assert_eq!(f.unread_in(f.feed), 1);
        assert_eq!(f.window.get_focused_panel(), 1);
    }

    #[test]
    fn right_arrow_after_a_click_on_a_sidebar_row_keeps_the_open_article() {
        use slint::platform::Key;
        let f = sidebar_fixture();
        f.click_row(SidebarKind::Feed, f.feed);
        let second = f.state.borrow().current_articles[1].id;
        f.window.invoke_article_selected(second as i32);
        f.window.set_focused_panel(0);

        crate::ui_test::press_key(&f.window, Key::RightArrow);

        assert_eq!(f.window.get_selected_article_id(), second as i32);
        assert_eq!(f.state.borrow().selected_article, Some(second));
        assert_eq!(f.window.get_focused_panel(), 1);
    }

    #[test]
    fn right_arrow_with_an_empty_list_only_moves_the_pane_focus() {
        use slint::platform::Key;
        let f = sidebar_fixture();
        f.window.invoke_feed_selected(f.empty_feed as i32);
        f.window.set_focused_panel(0);
        assert!(f.state.borrow().current_articles.is_empty());

        crate::ui_test::press_key(&f.window, Key::RightArrow);

        assert_eq!(f.window.get_selected_article_id(), -1);
        assert!(!f.window.get_article_has_content());
        assert_eq!(f.state.borrow().selected_article, None);
        assert_eq!(f.window.get_focused_panel(), 1);
    }

    #[test]
    fn right_arrow_in_a_folder_with_only_read_articles_opens_nothing() {
        use slint::platform::Key;
        let j = filter_jump_fixture();
        j.f.state.borrow().store.mark_all_read_feed(j.news_feed).unwrap();
        j.f.state.borrow_mut().reload_sidebar();
        j.f.window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, j.news as i32);
        j.f.window.set_focused_panel(0);
        assert!(j.f.state.borrow().unread_only);
        assert!(j.f.state.borrow().current_articles.is_empty(), "the filter leaves no row");

        crate::ui_test::press_key(&j.f.window, Key::RightArrow);

        assert_eq!(j.f.window.get_selected_article_id(), -1);
        assert_eq!(j.f.state.borrow().selected_article, None);
        assert_eq!(j.f.window.get_focused_panel(), 1);
    }

    #[test]
    fn a_key_step_in_the_sidebar_opens_nothing_and_marks_nothing_read() {
        let f = sidebar_fixture();
        f.click_row(SidebarKind::Folder, f.folder);
        f.window.set_selected_article_id(-1);
        let unread = f.unread_in(f.feed);
        f.window.set_focused_panel(0);

        crate::ui_test::press_key(&f.window, "j");
        assert_eq!(f.state.borrow().selected, Selection::Feed(f.feed));
        crate::ui_test::press_key(&f.window, "k");
        crate::ui_test::press_key(&f.window, "j");

        assert_eq!(f.window.get_selected_article_id(), -1);
        assert_eq!(f.unread_in(f.feed), unread);
    }

    #[test]
    fn a_click_in_the_sidebar_keeps_the_sidebar_the_focused_pane() {
        let f = sidebar_fixture();
        assert_eq!(f.window.get_focused_panel(), 1);

        f.click_row(SidebarKind::Feed, f.feed);

        assert_eq!(f.window.get_focused_panel(), 0);
        assert_ne!(f.window.get_selected_article_id(), -1);
    }

    #[test]
    fn the_restore_at_start_opens_no_extra_article() {
        let f = sidebar_fixture();
        let saved = SavedSelection { feed: f.feed as i32, ..SavedSelection::NONE };

        restore_saved_selection(&f.state, &f.window, &saved);

        assert_eq!(f.state.borrow().selected, Selection::Feed(f.feed));
        assert_eq!(f.window.get_selected_article_id(), -1);
        assert_eq!(f.unread_in(f.feed), 2);
    }

    // ── Mark All Read jumps to the next unread row ───────────────────────────

    struct JumpFixture {
        f: SidebarFixture,
        news: i64,
        empty: i64,
        tech: i64,
        news_feed: i64,
        tech_feed: i64,
        second_feed: i64,
        second: i64,
    }

    /// Local folders "News", "Empty" and "Tech", each with one feed.
    /// Then a second source with one feed.
    /// Each feed has unread articles, except the one in "Empty".
    fn jump_fixture() -> JumpFixture {
        let mut s = test_state();
        let second = second_source(&s);
        let news = s.store.insert_folder("News").unwrap();
        let empty = s.store.insert_folder("Empty").unwrap();
        let tech = s.store.insert_folder("Tech").unwrap();
        let news_feed = s.store.insert_feed("https://n.example/feed", Some(news)).unwrap();
        let empty_feed = s.store.insert_feed("https://e.example/feed", Some(empty)).unwrap();
        let tech_feed = s.store.insert_feed("https://t.example/feed", Some(tech)).unwrap();
        let second_feed = s.store.insert_feed_in_source("https://f.example/feed", None, second).unwrap();
        s.store.upsert_articles(&[article(news_feed, "n1"), article(news_feed, "n2")]).unwrap();
        s.store.upsert_articles(&[article(empty_feed, "e1")]).unwrap();
        s.store.mark_all_read_feed(empty_feed).unwrap();
        s.store.upsert_articles(&[article(tech_feed, "t1"), article(tech_feed, "t2")]).unwrap();
        s.store.upsert_articles(&[article(second_feed, "f1")]).unwrap();
        s.reload_sidebar();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        connect_mark_all_read(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        let f = SidebarFixture { state, window, folder: news, feed: news_feed, second, empty_feed };
        JumpFixture { f, news, empty, tech, news_feed, tech_feed, second_feed, second }
    }

    impl JumpFixture {
        fn selected(&self) -> Selection {
            self.f.state.borrow().selected.clone()
        }

        fn mark_all_read(&self) {
            self.f.window.invoke_mark_all_read();
        }
    }

    #[test]
    fn mark_all_read_in_a_folder_jumps_to_the_next_folder_with_unread_articles() {
        let j = jump_fixture();
        j.f.window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, j.news as i32);

        j.mark_all_read();

        assert_eq!(j.selected(), Selection::Folder { source_id: LOCAL_SOURCE_ID, folder_id: j.tech });
    }

    #[test]
    fn mark_all_read_in_a_folder_jumps_to_an_unfiled_folder() {
        let j = jump_fixture();
        j.f.window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, j.tech as i32);

        j.mark_all_read();

        assert_eq!(j.selected(), Selection::Folder { source_id: j.second, folder_id: UNFILED_FOLDER_ID });
    }

    #[test]
    fn mark_all_read_in_a_folder_wraps_past_the_end() {
        let j = jump_fixture();
        j.f.window.invoke_folder_selected(j.second as i32, UNFILED_FOLDER_ID as i32);

        j.mark_all_read();

        assert_eq!(j.selected(), Selection::Folder { source_id: LOCAL_SOURCE_ID, folder_id: j.news });
    }

    #[test]
    fn mark_all_read_in_a_source_jumps_to_the_next_source_with_unread_articles() {
        let j = jump_fixture();
        j.f.window.invoke_source_selected(LOCAL_SOURCE_ID as i32);

        j.mark_all_read();

        assert_eq!(j.selected(), Selection::Source(j.second));
    }

    #[test]
    fn mark_all_read_in_a_feed_jumps_to_the_next_feed_with_unread_articles() {
        let j = jump_fixture();
        j.f.window.invoke_feed_selected(j.news_feed as i32);

        j.mark_all_read();

        assert_eq!(j.selected(), Selection::Feed(j.tech_feed));
    }

    #[test]
    fn mark_all_read_in_a_feed_wraps_past_the_end() {
        let j = jump_fixture();
        j.f.window.invoke_feed_selected(j.second_feed as i32);

        j.mark_all_read();

        assert_eq!(j.selected(), Selection::Feed(j.news_feed));
    }

    #[test]
    fn mark_all_read_keeps_the_selection_when_no_other_row_of_its_kind_is_unread() {
        let j = jump_fixture();
        for feed in [j.news_feed, j.tech_feed] {
            j.f.state.borrow().store.mark_all_read_feed(feed).unwrap();
        }
        j.f.state.borrow_mut().reload_sidebar();
        j.f.window.invoke_feed_selected(j.second_feed as i32);

        j.mark_all_read();

        assert_eq!(j.selected(), Selection::Feed(j.second_feed));
        assert_eq!(j.f.unread_in(j.second_feed), 0);
        assert!(j.f.state.borrow().current_articles.iter().all(|a| a.is_read));
        assert_eq!(j.f.window.get_selected_article_id(), -1);
    }

    #[test]
    fn mark_all_read_opens_the_first_unread_article_of_the_new_row() {
        let j = jump_fixture();
        j.f.window.invoke_feed_selected(j.news_feed as i32);

        j.mark_all_read();

        let first = j.f.state.borrow().current_articles[0].id;
        assert_eq!(j.f.window.get_selected_article_id(), first as i32);
        assert_eq!(j.f.unread_in(j.tech_feed), 1);
        assert_eq!(j.f.unread_in(j.news_feed), 0);
    }

    #[test]
    fn mark_all_read_skips_a_feed_in_a_collapsed_folder() {
        let j = jump_fixture();
        j.f.state.borrow().store.set_folder_expanded(j.tech, false).unwrap();
        j.f.state.borrow_mut().reload_sidebar();
        j.f.window.invoke_feed_selected(j.news_feed as i32);

        j.mark_all_read();

        assert_eq!(j.selected(), Selection::Feed(j.second_feed));
    }

    #[test]
    fn mark_all_read_on_a_feed_that_its_collapsed_folder_hides_searches_from_the_top() {
        let j = jump_fixture();
        j.f.window.invoke_feed_selected(j.tech_feed as i32);
        j.f.state.borrow().store.set_folder_expanded(j.tech, false).unwrap();
        j.f.state.borrow_mut().reload_sidebar();

        j.mark_all_read();

        assert_eq!(j.selected(), Selection::Feed(j.news_feed));
    }

    #[test]
    fn the_mark_all_read_menu_item_and_the_l_key_jump_too() {
        let j = jump_fixture();
        j.f.window.invoke_feed_selected(j.news_feed as i32);
        crate::ui_test::click_menu_item(&j.f.window, "Article", "Mark All Read");
        assert_eq!(j.selected(), Selection::Feed(j.tech_feed));

        j.f.window.set_focused_panel(0);
        crate::ui_test::press_key(&j.f.window, "l");
        assert_eq!(j.selected(), Selection::Feed(j.second_feed));
    }

    #[test]
    fn mark_all_read_with_nothing_selected_does_nothing() {
        let j = jump_fixture();

        j.mark_all_read();

        assert_eq!(j.selected(), Selection::None);
        assert_eq!(j.f.unread_in(j.news_feed), 2);
    }

    #[test]
    fn the_jump_after_mark_all_read_keeps_the_pane_focus() {
        let j = jump_fixture();
        j.f.window.invoke_feed_selected(j.news_feed as i32);
        for panel in [0, 1] {
            j.f.window.set_focused_panel(panel);
            let before = j.selected();

            j.mark_all_read();

            assert_ne!(j.selected(), before);
            assert_eq!(j.f.window.get_focused_panel(), panel);
        }
    }

    /// A valid PNG, 3 pixels wide and 2 high.
    const PNG_3X2: [u8; 74] = [
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
        0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x02, 0x08, 0x06, 0x00, 0x00, 0x00, 0x9d, 0x74, 0x66,
        0x1a, 0x00, 0x00, 0x00, 0x11, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
        0x1f, 0x86, 0x19, 0x90, 0x39, 0x00, 0x9b, 0x7e, 0x0b, 0xf5, 0x72, 0xb0, 0xb9, 0x3c, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    fn sidebar_feed_row(s: &AppState, feed_id: i64) -> FeedListItem {
        s.feed_model
            .iter()
            .find(|item| item.kind == SidebarKind::Feed && item.id == feed_id as i32)
            .unwrap()
    }

    #[test]
    fn a_stored_png_loads_with_its_size_and_other_bytes_do_not() {
        let image = slint::Image::load_from_data(&PNG_3X2, Some("png")).unwrap();
        assert_eq!((image.size().width, image.size().height), (3, 2));
        assert!(slint::Image::load_from_data(b"not an image", Some("png")).is_err());
    }

    #[test]
    fn a_feed_with_a_stored_icon_shows_it_and_one_without_shows_the_glyph() {
        let mut s = test_state();
        let with = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let without = s.store.insert_feed("https://b.example/feed", None).unwrap();
        s.icons = decode_icons(vec![(with, PNG_3X2.to_vec())]);

        s.reload_sidebar();

        let shown = sidebar_feed_row(&s, with);
        assert!(shown.has_icon);
        assert_eq!((shown.icon.size().width, shown.icon.size().height), (3, 2));
        assert!(!sidebar_feed_row(&s, without).has_icon);
    }

    #[test]
    fn a_stored_icon_that_does_not_decode_shows_the_glyph_and_the_others_stay() {
        let mut s = test_state();
        let good = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let bad = s.store.insert_feed("https://b.example/feed", None).unwrap();
        s.icons = decode_icons(vec![(good, PNG_3X2.to_vec()), (bad, b"broken".to_vec())]);

        s.reload_sidebar();

        assert!(sidebar_feed_row(&s, good).has_icon);
        assert!(!sidebar_feed_row(&s, bad).has_icon);
    }

    #[test]
    fn the_cache_drops_the_icon_of_a_removed_feed_on_reload() {
        let mut s = test_state();
        let kept = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let removed = s.store.insert_feed("https://b.example/feed", None).unwrap();
        s.icons = decode_icons(vec![(kept, PNG_3X2.to_vec()), (removed, PNG_3X2.to_vec())]);
        s.reload_sidebar();

        s.store.delete_feed(removed).unwrap();
        s.reload_sidebar();

        assert_eq!(s.icons.keys().copied().collect::<Vec<_>>(), [kept]);
    }

    /// The number of drawn site icons in the window, in the sidebar and in the list.
    fn drawn_icons(window: &AppWindow) -> usize {
        i_slint_backend_testing::ElementQuery::from_root(window).match_id("SiteIcon::art").find_all().len()
    }

    #[test]
    fn a_new_icon_shows_in_the_sidebar_row_and_in_the_article_rows_at_once() {
        let f = sidebar_fixture();
        f.click_row(SidebarKind::Folder, f.folder);
        assert_eq!(drawn_icons(&f.window), 0);

        let update = UiUpdate::FeedIconUpdated { feed_id: f.feed, png: PNG_3X2.to_vec() };
        apply_update_to_window(&mut f.state.borrow_mut(), update, &f.window);

        // One sidebar row, and the two articles of that feed.
        assert_eq!(drawn_icons(&f.window), 3);
        let s = f.state.borrow();
        let shown = sidebar_feed_row(&s, f.feed);
        assert!(shown.has_icon);
        assert_eq!((shown.icon.size().width, shown.icon.size().height), (3, 2));
        let article_icons: Vec<_> =
            s.article_model.iter().filter(|a| a.feed_id == f.feed as i32).map(|a| a.has_icon).collect();
        assert_eq!(article_icons, [true, true]);
    }

    #[test]
    fn an_icon_for_an_unknown_feed_changes_nothing() {
        let f = sidebar_fixture();
        f.click_row(SidebarKind::Folder, f.folder);

        let update = UiUpdate::FeedIconUpdated { feed_id: 9999, png: PNG_3X2.to_vec() };
        apply_update_to_window(&mut f.state.borrow_mut(), update, &f.window);

        assert_eq!(drawn_icons(&f.window), 0);
        assert!(f.state.borrow().icons.is_empty());
    }

    #[test]
    fn bytes_that_do_not_load_change_nothing() {
        let f = sidebar_fixture();
        let update = UiUpdate::FeedIconUpdated { feed_id: f.feed, png: b"broken".to_vec() };

        apply_update_to_window(&mut f.state.borrow_mut(), update, &f.window);

        assert!(f.state.borrow().icons.is_empty());
        assert!(!sidebar_feed_row(&f.state.borrow(), f.feed).has_icon);
    }

    #[test]
    fn no_icon_shows_the_glyph_again() {
        let f = sidebar_fixture();
        f.click_row(SidebarKind::Folder, f.folder);
        let update = UiUpdate::FeedIconUpdated { feed_id: f.feed, png: PNG_3X2.to_vec() };
        apply_update_to_window(&mut f.state.borrow_mut(), update, &f.window);
        assert_eq!(drawn_icons(&f.window), 3);

        f.state.borrow_mut().set_icon(f.feed, None);
        ui_state::refresh(&f.window, &f.state.borrow());

        assert_eq!(drawn_icons(&f.window), 0);
        let s = f.state.borrow();
        assert!(!sidebar_feed_row(&s, f.feed).has_icon);
        assert!(s.article_model.iter().all(|a| !a.has_icon));
        assert!(s.icons.is_empty());
    }

    #[test]
    fn a_new_unread_count_keeps_the_icon_of_the_row() {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.icons = decode_icons(vec![(feed, PNG_3X2.to_vec())]);
        s.reload_sidebar();

        s.set_feed_unread(feed, 4);

        let shown = sidebar_feed_row(&s, feed);
        assert_eq!(shown.unread_count, 4);
        assert!(shown.has_icon);
    }

    struct TempDb(PathBuf);

    impl Drop for TempDb {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm"] {
                let mut name = self.0.clone().into_os_string();
                name.push(suffix);
                let _ = std::fs::remove_file(name);
            }
        }
    }

    #[test]
    fn load_icons_reads_the_stored_icons_from_the_database() {
        let db = TempDb(std::env::temp_dir().join(format!("r2s2-app-test-load-icons-{}.db", std::process::id())));
        let store = SqliteStore::open(&db.0).unwrap();
        let good = store.insert_feed("https://a.example/feed", None).unwrap();
        let bad = store.insert_feed("https://b.example/feed", None).unwrap();
        let plain = store.insert_feed("https://c.example/feed", None).unwrap();
        let writer = rusqlite::Connection::open(&db.0).unwrap();
        for (id, blob) in [(good, PNG_3X2.to_vec()), (bad, b"broken".to_vec())] {
            writer.execute("UPDATE feeds SET icon = ?1 WHERE id = ?2", rusqlite::params![blob, id]).unwrap();
        }
        let mut s = test_state();
        s.store = store;

        s.load_icons();
        s.reload_sidebar();

        let shown = sidebar_feed_row(&s, good);
        assert!(shown.has_icon);
        assert_eq!((shown.icon.size().width, shown.icon.size().height), (3, 2));
        assert!(!sidebar_feed_row(&s, bad).has_icon);
        assert!(!sidebar_feed_row(&s, plain).has_icon);
    }

    fn levels(s: &AppState) -> Vec<(SidebarKind, i32)> {
        s.feed_model.iter().map(|item| (item.kind, item.indent)).collect()
    }

    #[test]
    fn the_sidebar_levels_are_0_and_1_with_one_source_and_1_and_2_with_several() {
        let mut s = test_state();
        s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();
        assert_eq!(
            levels(&s),
            [(SidebarKind::Starred, 0), (SidebarKind::Folder, 0), (SidebarKind::Feed, 1)],
            "no source header"
        );

        let second = second_source(&s);
        s.store.insert_feed_in_source("https://b.example/feed", None, second).unwrap();
        s.reload_sidebar();
        assert_eq!(
            levels(&s),
            [
                (SidebarKind::Starred, 0),
                (SidebarKind::Source, 0),
                (SidebarKind::Folder, 1),
                (SidebarKind::Feed, 2),
                (SidebarKind::Source, 0),
                (SidebarKind::Folder, 1),
                (SidebarKind::Feed, 2),
            ]
        );
        let unfiled = unfiled_rows(&s);
        assert_eq!(unfiled.iter().map(|row| row.indent).collect::<Vec<_>>(), [1, 1]);
    }

    // ── Article rows ──────────────────────────────────────────────────────────

    fn utc(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(year, month, day, hour, minute, 0).unwrap()
    }

    #[test]
    fn a_row_shows_the_time_of_a_local_day_that_is_today_and_the_date_of_another_day() {
        let (now, zone) = (test_now(), test_zone());
        assert_eq!(row_time(Some(utc(2026, 6, 10, 18, 5)), now, &zone), "20:05");
        assert_eq!(row_time(Some(utc(2024, 6, 5, 18, 5)), now, &zone), "Jun 05, 2024");
        assert_eq!(row_time(Some(utc(2026, 6, 12, 8, 0)), now, &zone), "Jun 12, 2026", "a future day");
        assert_eq!(row_time(None, now, &zone), "");
    }

    #[test]
    fn the_row_text_follows_the_local_day_and_not_the_utc_day() {
        let (now, zone) = (test_now(), test_zone());
        // The UTC day is the 9th, and the local day is the 10th.
        assert_eq!(row_time(Some(utc(2026, 6, 9, 23, 30)), now, &zone), "01:30");
        // The UTC day is the 10th, and the local day is the 11th.
        assert_eq!(row_time(Some(utc(2026, 6, 10, 22, 30)), now, &zone), "Jun 11, 2026");
    }

    #[test]
    fn the_minute_before_local_midnight_is_yesterday_and_the_minute_after_is_today() {
        let (now, zone) = (test_now(), test_zone());
        assert_eq!(row_time(Some(utc(2026, 6, 9, 21, 59)), now, &zone), "Jun 09, 2026");
        assert_eq!(row_time(Some(utc(2026, 6, 9, 22, 0)), now, &zone), "00:00");
        assert_eq!(row_time(Some(utc(2026, 6, 10, 21, 59)), now, &zone), "23:59");
        assert_eq!(row_time(Some(utc(2026, 6, 10, 22, 0)), now, &zone), "Jun 11, 2026");
    }

    #[test]
    fn the_view_date_is_always_the_local_date_even_for_today() {
        let zone = test_zone();
        assert_eq!(view_date(Some(utc(2026, 6, 10, 18, 5)), &zone), "Jun 10, 2026");
        assert_eq!(view_date(Some(utc(2026, 6, 10, 22, 30)), &zone), "Jun 11, 2026", "the local day");
        assert_eq!(view_date(None, &zone), "");
    }

    fn rows_article(id: i64, feed_id: i64, body: &str) -> Article {
        Article { id, feed_id, title: Some(format!("T{id}")), body: Some(body.into()), ..article(feed_id, &format!("g{id}")) }
    }

    fn load_rows(rows: &ArticleRows, articles: &[Article], covered: &[i64]) {
        let covered = covered.iter().copied().collect();
        rows.load(articles, HashMap::new(), HashMap::new(), &covered, &test_dates());
    }

    fn many_articles(count: i64) -> Vec<Article> {
        (1..=count).map(|id| rows_article(id, 1, &format!("**Body** of {id}"))).collect()
    }

    #[test]
    fn a_list_of_1000_articles_parses_only_the_rows_that_are_asked_for() {
        let rows = ArticleRows::default();
        load_rows(&rows, &many_articles(1000), &[1]);
        assert_eq!(rows.row_count(), 1000);
        assert_eq!(rows.parse_count(), 0);

        let summaries: Vec<_> = (0..3).map(|i| rows.row_data(i).unwrap().summary.to_string()).collect();

        assert_eq!(summaries, ["Body of 1", "Body of 2", "Body of 3"]);
        assert_eq!(rows.parse_count(), 3);
        for i in 0..3 {
            rows.row_data(i);
        }
        assert_eq!(rows.parse_count(), 3, "the same rows again parse nothing");
    }

    #[test]
    fn a_reload_parses_only_a_row_whose_stored_text_changed() {
        let rows = ArticleRows::default();
        let mut articles = many_articles(3);
        load_rows(&rows, &articles, &[1]);
        (0..3).for_each(|i| drop(rows.row_data(i)));
        assert_eq!(rows.parse_count(), 3);

        load_rows(&rows, &articles, &[1]);
        (0..3).for_each(|i| drop(rows.row_data(i)));
        assert_eq!(rows.parse_count(), 3, "an unchanged article is not parsed again");

        articles[1].body = Some("new text".into());
        load_rows(&rows, &articles, &[1]);
        let shown: Vec<_> = (0..3).map(|i| rows.row_data(i).unwrap().summary.to_string()).collect();
        assert_eq!(rows.parse_count(), 4);
        assert_eq!(shown, ["Body of 1", "new text", "Body of 3"]);
    }

    #[test]
    fn the_cache_drops_articles_that_a_list_no_longer_holds_and_keeps_those_of_another_list() {
        let rows = ArticleRows::default();
        let (one, two, other) = (rows_article(1, 1, "a"), rows_article(2, 1, "b"), rows_article(3, 2, "c"));
        load_rows(&rows, &[one.clone(), two], &[1]);
        (0..2).for_each(|i| drop(rows.row_data(i)));
        load_rows(&rows, std::slice::from_ref(&other), &[2]);
        drop(rows.row_data(0));
        assert_eq!(rows.cached_summaries(), 3, "a selection of another list keeps the entries");

        load_rows(&rows, std::slice::from_ref(&one), &[1]);

        assert_eq!(rows.cached_summaries(), 2, "article 2 is gone, article 3 belongs to another list");
        let parses = rows.parse_count();
        drop(rows.row_data(0));
        assert_eq!(rows.parse_count(), parses, "the entry of article 1 stayed");
    }

    #[test]
    fn removing_a_feed_drops_the_cached_summaries_of_its_articles() {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.store.upsert_articles(&[rows_article(0, feed, "text")]).unwrap();
        s.reload_sidebar();
        s.load_feed(feed);
        drop(s.article_model.row_data(0));
        assert_eq!(s.article_model.cached_summaries(), 1);

        s.remove_feed(feed, None).unwrap();

        assert_eq!(s.article_model.cached_summaries(), 0);
    }

    #[test]
    fn a_row_with_no_text_has_no_summary_and_parses_nothing() {
        let rows = ArticleRows::default();
        let mut bare = rows_article(1, 1, "");
        load_rows(&rows, std::slice::from_ref(&bare), &[1]);
        assert_eq!(rows.row_data(0).unwrap().summary, "");
        bare.body = None;
        load_rows(&rows, &[bare], &[1]);
        assert_eq!(rows.row_data(0).unwrap().summary, "");
        assert_eq!(rows.parse_count(), 0);
    }

    #[test]
    fn article_rows_take_their_icons_from_the_cache() {
        let mut s = test_state();
        let with = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let without = s.store.insert_feed("https://b.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(with, "w"), article(without, "n")]).unwrap();
        s.reload_sidebar();
        s.icons.insert(with, slint::Image::load_from_data(&PNG_3X2, Some("png")).unwrap());

        s.load_folder(LOCAL_SOURCE_ID, UNFILED_FOLDER_ID);

        let shown = |feed: i64| s.article_model.iter().find(|item| item.feed_id == feed as i32).unwrap();
        assert!(shown(with).has_icon);
        assert_eq!((shown(with).icon.size().width, shown(with).icon.size().height), (3, 2));
        assert!(!shown(without).has_icon);
    }

    #[test]
    fn a_row_holds_the_time_text_and_the_feed_name() {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let today = Article { published_at: Some(utc(2026, 6, 10, 18, 5)), ..article(feed, "today") };
        let old = Article { published_at: Some(utc(2024, 6, 5, 18, 5)), ..article(feed, "old") };
        s.store.upsert_articles(&[today, old, article(feed, "undated")]).unwrap();
        s.reload_sidebar();

        s.load_feed(feed);

        let shown: HashMap<String, String> =
            s.article_model.iter().map(|item| (item.title.to_string(), item.published_at.to_string())).collect();
        assert_eq!(shown["today"], "20:05");
        assert_eq!(shown["old"], "Jun 05, 2024");
        assert_eq!(shown["undated"], "");
        assert!(s.article_model.iter().all(|item| item.feed_name == "https://a.example/feed"));
    }

    #[test]
    fn the_article_view_shows_the_full_local_date_and_none_for_an_article_with_no_date() {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let today = Article { published_at: Some(utc(2026, 6, 10, 18, 5)), ..article(feed, "today") };
        s.store.upsert_articles(&[today, article(feed, "undated")]).unwrap();
        s.reload_sidebar();
        s.load_feed(feed);
        let id_of = |s: &AppState, title: &str| s.current_articles.iter().find(|a| a.title.as_deref() == Some(title)).unwrap().id;
        let (today_id, undated_id) = (id_of(&s, "today"), id_of(&s, "undated"));
        let state = RefCell::new(s);
        let window = crate::ui_test::new_window();

        select_article_in_window(&state, &window, today_id as i32, OpenMark::Read);
        assert_eq!(window.get_article_published_at(), "Jun 10, 2026");

        select_article_in_window(&state, &window, undated_id as i32, OpenMark::Read);
        assert_eq!(window.get_article_published_at(), "");
    }

    /// Whether the window shows article icons after `select` changes the selection.
    fn icons_shown_for(s: &mut AppState, select: impl Fn(&mut AppState)) -> bool {
        let window = crate::ui_test::new_window();
        select(s);
        ui_state::refresh(&window, s);
        window.get_list_show_icons()
    }

    #[test]
    fn the_article_rows_show_icons_for_a_folder_unfiled_and_a_source_and_not_for_a_feed() {
        for sources in [1, 2] {
            let mut s = test_state();
            let folder = s.store.insert_folder("News").unwrap();
            let in_folder = s.store.insert_feed("https://a.example/feed", Some(folder)).unwrap();
            let unfiled = s.store.insert_feed("https://b.example/feed", None).unwrap();
            if sources == 2 {
                let second = second_source(&s);
                s.store.insert_feed_in_source("https://c.example/feed", None, second).unwrap();
            }
            s.reload_sidebar();

            assert!(!icons_shown_for(&mut s, |_| {}), "nothing selected");
            assert!(!icons_shown_for(&mut s, |s| s.select_feed(in_folder)), "a feed, {sources} sources");
            assert!(!icons_shown_for(&mut s, |s| s.select_feed(unfiled)), "an unfiled feed");
            assert!(icons_shown_for(&mut s, |s| s.select_folder(LOCAL_SOURCE_ID, folder)), "a folder with one feed");
            assert!(
                icons_shown_for(&mut s, |s| s.select_folder(LOCAL_SOURCE_ID, UNFILED_FOLDER_ID)),
                "Unfiled, {sources} sources"
            );
            assert!(icons_shown_for(&mut s, |s| s.select_source(LOCAL_SOURCE_ID)), "a source, {sources} sources");
        }
    }

    #[test]
    fn a_window_with_a_list_of_1000_articles_parses_far_fewer_rows() {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let articles: Vec<Article> = (0..1000)
            .map(|i| Article { guid: format!("g{i}"), ..rows_article(0, feed, &format!("Body {i}")) })
            .collect();
        s.store.upsert_articles(&articles).unwrap();
        s.reload_sidebar();
        s.load_feed(feed);
        assert_eq!(s.article_model.row_count(), 1000);
        let window = crate::ui_test::new_window();
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        crate::ui_test::show(&window);

        let parsed = s.article_model.parse_count();

        assert!(parsed > 0, "the visible rows have a summary");
        assert!(parsed < 30, "{parsed} of 1000 rows were parsed");
    }

    #[test]
    fn one_load_reads_the_clock_once_so_all_rows_share_one_today() {
        let calls = Rc::new(Cell::new(0));
        let clock = calls.clone();
        // Each reading is a day later than the one before.
        let dates = DateText::new(
            move || {
                clock.set(clock.get() + 1);
                test_now() + chrono::Duration::days(clock.get())
            },
            test_zone(),
        );
        let published = Some(utc(2026, 6, 11, 10, 5));
        let articles: Vec<Article> =
            (1..=3).map(|id| Article { published_at: published, ..rows_article(id, 1, "x") }).collect();
        let rows = ArticleRows::default();

        rows.load(&articles, HashMap::new(), HashMap::new(), &HashSet::new(), &dates);

        assert_eq!(calls.get(), 1);
        let times: Vec<_> = rows.iter().map(|item| item.published_at.to_string()).collect();
        assert_eq!(times, ["12:05", "12:05", "12:05"]);
    }

    #[test]
    fn a_text_that_grows_past_4_kb_with_the_same_head_is_parsed_again() {
        let head = format!("{}\n{}", "a".repeat(100), "b".repeat(3995));
        assert_eq!(head.len(), 4096);
        let rows = ArticleRows::default();
        let mut article = rows_article(1, 1, &head);
        load_rows(&rows, std::slice::from_ref(&article), &[1]);
        let whole = rows.row_data(0).unwrap().summary.to_string();
        assert!(whole.contains('b'), "a text of 4096 bytes is read whole");

        article.body = Some(format!("{head}{}", "c".repeat(100)));
        load_rows(&rows, &[article], &[1]);
        let cut = rows.row_data(0).unwrap().summary.to_string();

        assert_eq!(rows.parse_count(), 2);
        assert_eq!(cut, "a".repeat(100), "a longer text is cut at the last line break");
    }

    #[test]
    fn a_click_on_a_sidebar_row_sets_whether_the_article_rows_show_icons() {
        let f = sidebar_fixture();
        assert!(!f.window.get_list_show_icons());

        f.click_row(SidebarKind::Folder, f.folder);
        assert!(f.window.get_list_show_icons(), "a folder");

        f.click_row(SidebarKind::Feed, f.feed);
        assert!(!f.window.get_list_show_icons(), "a feed");

        f.click_row(SidebarKind::Source, f.second);
        assert!(f.window.get_list_show_icons(), "a source, with two sources");
    }

    // ── The unread filter ────────────────────────────────────────────────────

    fn listed(id: i64, day: Option<u32>, is_read: bool) -> Article {
        Article { id, published_at: day.map(|d| utc(2026, 6, d, 8, 0)), is_read, ..article(1, "x") }
    }

    fn view_ids(articles: Vec<Article>, keep: &[i64]) -> Vec<i64> {
        let keep: HashSet<i64> = keep.iter().copied().collect();
        unread_view(articles, &keep).iter().map(|a| a.id).collect()
    }

    #[test]
    fn unread_view_keeps_unread_articles_and_the_kept_read_ones() {
        let list = vec![listed(1, Some(3), false), listed(2, Some(2), true), listed(3, Some(1), true)];
        assert_eq!(view_ids(list, &[3]), [1, 3]);
    }

    #[test]
    fn unread_view_orders_by_date_newest_first_with_no_date_last() {
        let list = vec![
            listed(1, Some(1), false),
            listed(2, None, false),
            listed(3, Some(5), true),
            listed(4, Some(3), false),
        ];
        assert_eq!(view_ids(list, &[3]), [3, 4, 1, 2]);
    }

    #[test]
    fn equal_dates_and_no_dates_go_by_id_highest_first() {
        let list = vec![
            listed(5, Some(2), false),
            listed(9, Some(2), false),
            listed(7, Some(2), false),
            listed(2, None, false),
            listed(4, None, false),
        ];
        assert_eq!(view_ids(list, &[]), [9, 7, 5, 4, 2]);
    }

    #[test]
    fn unread_view_drops_a_read_article_that_is_not_kept() {
        let list = vec![listed(1, Some(3), true), listed(2, Some(2), false), listed(3, Some(1), true)];
        assert_eq!(view_ids(list, &[]), [2]);
        let list = vec![listed(1, Some(3), true), listed(2, Some(2), false)];
        assert_eq!(view_ids(list, &[99]), [2], "an id that the list does not hold shows nothing");
    }

    /// A folder "News" with one feed.
    /// The feed holds the unread articles "d1" to "d5", dated June 1 to June 5, so "d5" is the newest.
    fn dated_folder(s: &mut AppState) -> (i64, i64) {
        let folder = s.store.insert_folder("News").unwrap();
        let feed = s.store.insert_feed("https://a.example/feed", Some(folder)).unwrap();
        let batch: Vec<Article> = (1..=5)
            .map(|day| Article {
                published_at: Some(utc(2026, 6, day, 8, 0)),
                ..article(feed, &format!("d{day}"))
            })
            .collect();
        s.store.upsert_articles(&batch).unwrap();
        s.reload_sidebar();
        (folder, feed)
    }

    fn guids(s: &AppState) -> Vec<String> {
        s.current_articles.iter().map(|a| a.guid.clone()).collect()
    }

    /// The id of an article of the store, by its guid.
    fn stored_id(s: &AppState, feed: i64, guid: &str) -> i64 {
        s.store.get_articles_for_feed(feed).unwrap().iter().find(|a| a.guid == guid).unwrap().id
    }

    /// A new article between "d4" and "d5", announced as a sync does.
    fn sync_in_a_dated_article(s: &mut AppState, feed: i64) {
        let new = Article { published_at: Some(utc(2026, 6, 4, 12, 0)), ..article(feed, "new") };
        s.store.upsert_articles(&[new]).unwrap();
        s.apply_update(UiUpdate::ArticlesAdded { feed_id: feed, articles: Vec::new() });
    }

    #[test]
    fn a_read_article_stays_after_a_sync_reload_and_a_new_article_comes_in_by_date() {
        let mut s = test_state();
        let (folder, feed) = dated_folder(&mut s);
        s.load_folder(1, folder);
        let newest = s.current_articles[0].id;
        s.mark_read_and_update(newest);

        sync_in_a_dated_article(&mut s, feed);

        assert_eq!(guids(&s), ["d5", "new", "d4", "d3", "d2", "d1"]);
        assert!(s.current_articles[0].is_read);
        assert_eq!(s.article_model.row_count(), 6);
    }

    #[test]
    fn a_sync_reload_with_the_filter_on_keeps_the_filter_on_and_the_list_filtered() {
        let mut s = test_state();
        let (folder, feed) = dated_folder(&mut s);
        let oldest = stored_id(&s, feed, "d1");
        s.store.mark_read(oldest).unwrap();
        s.load_folder(1, folder);
        assert_eq!(guids(&s), ["d5", "d4", "d3", "d2"]);

        sync_in_a_dated_article(&mut s, feed);

        assert!(s.unread_only);
        assert_eq!(guids(&s), ["d5", "new", "d4", "d3", "d2"]);
    }

    #[test]
    fn reading_an_article_never_moves_its_row() {
        let mut s = test_state();
        let (folder, _) = dated_folder(&mut s);
        s.load_folder(1, folder);
        for guid in ["d5", "d3"] {
            let id = s.current_articles.iter().find(|a| a.guid == guid).unwrap().id;
            s.mark_read_and_update(id);
            assert_eq!(guids(&s), ["d5", "d4", "d3", "d2", "d1"], "after reading {guid}");
            s.reload_articles();
            assert_eq!(guids(&s), ["d5", "d4", "d3", "d2", "d1"], "after the reload");
        }
        assert!(s.current_articles[0].is_read && s.current_articles[2].is_read);
    }

    #[test]
    fn removing_a_feed_drops_its_kept_articles_and_keeps_the_others() {
        for by_source in [false, true] {
            let mut s = test_state();
            let (folder, a, b) = folder_with_two_feeds(&mut s);
            if by_source {
                s.load_source(1);
            } else {
                s.load_folder(1, folder);
            }
            for id in s.current_articles.iter().map(|a| a.id).collect::<Vec<_>>() {
                s.mark_read_and_update(id);
            }
            assert_eq!(s.current_articles.len(), 2);

            assert_eq!(s.remove_feed(a, None), Some(FeedRemoval::Kept));

            let feeds: Vec<i64> = s.current_articles.iter().map(|x| x.feed_id).collect();
            assert_eq!(feeds, [b], "by source: {by_source}");
            assert!(s.current_articles[0].is_read);
        }
    }

    #[test]
    fn turning_the_filter_on_keeps_the_open_article_and_drops_the_other_read_ones() {
        let mut s = test_state();
        let (_, feed) = dated_folder(&mut s);
        for guid in ["d1", "d2", "d3"] {
            s.store.mark_read(stored_id(&s, feed, guid)).unwrap();
        }
        s.load_feed(feed);
        assert!(!s.unread_only);
        assert_eq!(s.current_articles.len(), 5);
        s.open_article(stored_id(&s, feed, "d2"));

        assert!(s.toggle_unread_filter());

        assert!(s.unread_only);
        assert_eq!(guids(&s), ["d5", "d4", "d2"]);
        assert_eq!(s.article_model.row_count(), 3);
    }

    #[test]
    fn turning_the_filter_off_shows_all_articles_in_the_old_order() {
        let mut s = test_state();
        let (folder, feed) = dated_folder(&mut s);
        s.store.mark_read(stored_id(&s, feed, "d1")).unwrap();
        s.load_folder(1, folder);
        let fourth = stored_id(&s, feed, "d4");
        s.mark_read_and_update(fourth);
        assert_eq!(guids(&s), ["d5", "d4", "d3", "d2"]);

        assert!(s.toggle_unread_filter());

        assert!(!s.unread_only);
        assert_eq!(guids(&s), ["d5", "d3", "d2", "d4", "d1"]);
        assert_eq!(s.article_model.row_count(), 5);
        let stored: Vec<i64> = s.store.get_articles_for_folder(folder, 1).unwrap().iter().map(|a| a.id).collect();
        let shown: Vec<i64> = s.current_articles.iter().map(|a| a.id).collect();
        assert_eq!(shown, stored);
    }

    #[test]
    fn nothing_selected_has_the_filter_off_and_the_toggle_does_nothing() {
        let mut s = test_state();
        dated_folder(&mut s);
        assert!(!s.unread_only);

        assert!(!s.toggle_unread_filter());

        assert!(!s.unread_only);
        assert!(s.current_articles.is_empty());
    }

    #[test]
    fn removing_the_selected_feed_turns_the_filter_off() {
        let mut s = test_state();
        let (_, feed) = dated_folder(&mut s);
        s.load_feed(feed);
        assert!(s.toggle_unread_filter());
        assert!(s.unread_only);
        assert!(s.selection_has_articles);

        assert_eq!(s.remove_feed(feed, None), Some(FeedRemoval::SelectionCleared));

        assert!(!s.unread_only);
        assert!(!s.selection_has_articles);
    }

    #[test]
    fn the_placeholder_says_no_unread_articles_only_while_the_selection_holds_an_article() {
        const NO_UNREAD: &str = "No unread articles.";
        const NONE_YET: &str = "No articles yet.";
        let folder = Selection::Folder { source_id: 1, folder_id: 2 };
        assert_eq!(list_placeholder(true, &folder, 0, true, true), NO_UNREAD);
        assert_eq!(list_placeholder(true, &folder, 0, true, false), NONE_YET);
        assert_eq!(list_placeholder(true, &folder, 0, false, true), NONE_YET);
        assert_eq!(list_placeholder(true, &folder, 0, false, false), NONE_YET);
        assert_eq!(list_placeholder(true, &folder, 2, true, true), "");
        assert_eq!(list_placeholder(false, &folder, 0, true, true), NONE_YET);
        assert_eq!(
            list_placeholder(true, &Selection::None, 0, true, true),
            "Select a feed, folder or source to see its articles."
        );
    }

    #[test]
    fn the_selection_holds_an_article_comes_from_the_unfiltered_load() {
        let mut s = test_state();
        let (folder, feed) = dated_folder(&mut s);
        let empty_folder = s.store.insert_folder("Empty").unwrap();
        s.store.insert_feed("https://e.example/feed", Some(empty_folder)).unwrap();
        s.reload_sidebar();
        for guid in ["d1", "d2", "d3", "d4", "d5"] {
            s.store.mark_read(stored_id(&s, feed, guid)).unwrap();
        }

        s.load_folder(1, folder);
        assert!(s.current_articles.is_empty());
        assert!(s.selection_has_articles);
        assert_eq!(s.pane_texts().list_placeholder, "No unread articles.");

        s.load_folder(1, empty_folder);
        assert!(!s.selection_has_articles);
        assert_eq!(s.pane_texts().list_placeholder, "No articles yet.");

        s.load_feed(feed);
        assert_eq!(s.current_articles.len(), 5, "a feed lists its read articles");
        assert_eq!(s.pane_texts().list_placeholder, "");
    }

    #[test]
    fn the_list_header_count_equals_the_sidebar_count_while_filtered() {
        let mut s = test_state();
        let (folder, a, _) = folder_with_two_feeds(&mut s);
        s.store.upsert_articles(&[article(a, "a2"), article(a, "a3")]).unwrap();
        s.reload_sidebar();
        s.load_folder(1, folder);
        let sidebar = |s: &AppState| format!("{} unread", shown_unread(s, SidebarKind::Folder, folder));
        assert_eq!(s.pane_texts().list_detail, sidebar(&s));
        assert_eq!(s.pane_texts().list_detail, "4 unread");

        let first = s.current_articles[0].id;
        s.mark_read_and_update(first);

        assert_eq!(s.current_articles.len(), 4, "the read article stays");
        assert_eq!(s.pane_texts().list_detail, "3 unread");
        assert_eq!(s.pane_texts().list_detail, sidebar(&s));
    }

    /// The jump fixture with the filter and the article steps wired.
    fn filter_jump_fixture() -> JumpFixture {
        let j = jump_fixture();
        connect_unread_filter(&j.f.window, &j.f.state);
        connect_next_unread(&j.f.window, &j.f.state);
        connect_navigate_article(&j.f.window, &j.f.state);
        j
    }

    #[test]
    fn each_way_to_select_sets_the_default_again() {
        let j = filter_jump_fixture();
        let w = &j.f.window;
        let set = |on: bool| j.f.state.borrow_mut().unread_only = on;
        let filtered = || j.f.state.borrow().unread_only;

        w.invoke_folder_selected(LOCAL_SOURCE_ID as i32, j.news as i32);
        set(false);
        j.f.click_row(SidebarKind::Folder, j.tech);
        assert!(filtered(), "a click on another folder");

        set(false);
        j.f.click_row(SidebarKind::Folder, j.tech);
        assert!(filtered(), "a click on the selected folder");

        set(true);
        j.f.click_row(SidebarKind::Feed, j.news_feed);
        assert!(!filtered(), "a click on a feed");

        set(false);
        j.f.click_row(SidebarKind::Source, j.second);
        assert!(filtered(), "a click on a source");

        j.f.click_row(SidebarKind::Feed, j.news_feed);
        w.set_focused_panel(0);
        set(false);
        crate::ui_test::press_key(w, "k");
        assert_eq!(j.selected(), Selection::Folder { source_id: LOCAL_SOURCE_ID, folder_id: j.news });
        assert!(filtered(), "a key step");

        let j = filter_jump_fixture();
        j.f.window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, j.news as i32);
        j.f.state.borrow_mut().unread_only = false;
        j.mark_all_read();
        assert_eq!(j.selected(), Selection::Folder { source_id: LOCAL_SOURCE_ID, folder_id: j.tech });
        assert!(j.f.state.borrow().unread_only, "the jump of Mark All Read");

        let j = filter_jump_fixture();
        j.f.window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, j.empty as i32);
        assert!(j.f.state.borrow().current_articles.is_empty());
        j.f.state.borrow_mut().unread_only = false;
        j.f.window.invoke_next_unread();
        assert_eq!(j.selected(), Selection::Folder { source_id: LOCAL_SOURCE_ID, folder_id: j.tech });
        assert!(j.f.state.borrow().unread_only, "the jump of Next Unread");
    }

    #[test]
    fn mark_all_read_keeps_the_articles_as_read_when_the_selection_stays() {
        let j = filter_jump_fixture();
        for feed in [j.news_feed, j.tech_feed] {
            j.f.state.borrow().store.mark_all_read_feed(feed).unwrap();
        }
        j.f.state.borrow_mut().reload_sidebar();
        j.f.window.invoke_folder_selected(j.second as i32, UNFILED_FOLDER_ID as i32);
        assert_eq!(j.f.state.borrow().current_articles.len(), 1);

        j.mark_all_read();

        let s = j.f.state.borrow();
        assert_eq!(s.selected, Selection::Folder { source_id: j.second, folder_id: UNFILED_FOLDER_ID });
        assert!(s.unread_only);
        assert_eq!(s.current_articles.len(), 1);
        assert!(s.current_articles[0].is_read);
        assert_eq!(s.article_model.row_count(), 1);
        assert!(s.article_model.row_data(0).unwrap().is_read);
    }

    #[test]
    fn a_click_on_a_folder_opens_the_first_unread_article_and_on_a_folder_with_only_read_articles_opens_nothing() {
        let j = filter_jump_fixture();

        j.f.click_row(SidebarKind::Folder, j.news);
        let first = j.f.state.borrow().current_articles[0].id;
        assert_eq!(j.f.window.get_selected_article_id(), first as i32);
        assert!(j.f.state.borrow().current_articles.iter().all(|a| a.id == first || !a.is_read));

        j.f.click_row(SidebarKind::Folder, j.empty);
        assert!(j.f.state.borrow().current_articles.is_empty());
        assert_eq!(j.f.window.get_selected_article_id(), -1);
        assert!(!j.f.window.get_article_has_content());
        assert_eq!(j.f.state.borrow().pane_texts().list_placeholder, "No unread articles.");
    }

    #[test]
    fn a_click_on_a_feed_with_only_read_articles_opens_its_top_article() {
        let j = filter_jump_fixture();

        j.f.click_row(SidebarKind::Feed, j.f.empty_feed);

        let top = j.f.state.borrow().current_articles[0].id;
        assert_eq!(j.f.state.borrow().current_articles.len(), 1);
        assert_eq!(j.f.window.get_selected_article_id(), top as i32);
        assert!(j.f.window.get_article_has_content());
    }

    #[test]
    fn restore_lists_a_read_saved_article_of_a_folder_and_opens_it() {
        let f = sidebar_fixture();
        let a1 = stored_id(&f.state.borrow(), f.feed, "a1");
        f.state.borrow().store.mark_read(a1).unwrap();
        let saved = SavedSelection {
            folder: f.folder as i32,
            folder_source: LOCAL_SOURCE_ID as i32,
            article: a1 as i32,
            ..SavedSelection::NONE
        };

        restore_saved_selection(&f.state, &f.window, &saved);

        assert_eq!(f.window.get_selected_article_id(), a1 as i32);
        assert!(f.window.get_article_has_content());
        let s = f.state.borrow();
        assert!(s.unread_only);
        assert_eq!(guids(&s).len(), 2);
        assert!(s.current_articles.iter().any(|a| a.id == a1 && a.is_read));
    }

    #[test]
    fn restore_of_a_saved_article_outside_the_selection_opens_nothing() {
        let f = sidebar_fixture();
        let other = f.state.borrow().store.get_articles_for_source(f.second).unwrap()[0].id;
        let saved = SavedSelection {
            folder: f.folder as i32,
            folder_source: LOCAL_SOURCE_ID as i32,
            article: other as i32,
            ..SavedSelection::NONE
        };

        restore_saved_selection(&f.state, &f.window, &saved);

        assert_eq!(f.window.get_selected_article_id(), -1);
        assert!(!f.window.get_article_has_content());
        assert_eq!(f.state.borrow().current_articles.len(), 2);
    }

    /// A window with a dated folder of 30 unread articles, and the filter and the steps wired.
    fn filter_window(articles: i64) -> (AppWindow, Rc<RefCell<AppState>>, i64, i64) {
        let mut s = test_state();
        let folder = s.store.insert_folder("News").unwrap();
        let feed = s.store.insert_feed("https://a.example/feed", Some(folder)).unwrap();
        let batch: Vec<Article> = (1..=articles)
            .map(|n| Article {
                published_at: Some(utc(2026, 6, 1, 0, 0) + chrono::Duration::hours(n)),
                ..article(feed, &format!("d{n}"))
            })
            .collect();
        s.store.upsert_articles(&batch).unwrap();
        s.reload_sidebar();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        connect_unread_filter(&window, &state);
        connect_navigate_article(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        (window, state, folder, feed)
    }

    #[test]
    fn the_toggle_changes_no_article_and_not_the_pane_focus_and_saves_nothing() {
        let (window, state, folder, feed) = filter_window(5);
        window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, folder as i32);
        let opened = stored_id(&state.borrow(), feed, "d3") as i32;
        window.invoke_article_selected(opened);
        window.set_focused_panel(0);
        let before = |state: &Rc<RefCell<AppState>>| {
            let s = state.borrow();
            (
                s.store.get_articles_for_feed(feed).unwrap().iter().filter(|a| a.is_read).count(),
                s.store.session_load("selected_article_id").unwrap(),
                s.selected_article,
                s.feed_unread.get(&feed).copied(),
            )
        };
        let (read, saved, open, unread) = before(&state);
        assert_eq!((read, open, unread), (1, Some(opened as i64), Some(4)));

        window.invoke_toggle_unread_filter();
        assert!(!state.borrow().unread_only);
        window.invoke_toggle_unread_filter();
        assert!(state.borrow().unread_only);

        assert_eq!(before(&state), (read, saved, open, unread));
        assert_eq!(window.get_selected_article_id(), opened);
        assert_eq!(window.get_focused_panel(), 0);
    }

    #[test]
    fn j_and_k_step_on_from_the_open_article_after_the_filter_turns_on() {
        let (window, state, _, feed) = filter_window(5);
        let id = |guid: &str| stored_id(&state.borrow(), feed, guid) as i32;
        state.borrow().store.mark_read(id("d4") as i64).unwrap();
        window.invoke_feed_selected(feed as i32);
        assert_eq!(state.borrow().current_articles.len(), 5);
        window.invoke_article_selected(id("d3"));

        window.invoke_toggle_unread_filter();
        assert_eq!(guids(&state.borrow()), ["d5", "d3", "d2", "d1"]);

        window.invoke_navigate_article(1);
        assert_eq!(window.get_selected_article_id(), id("d2"));
        window.invoke_article_selected(id("d3"));
        window.invoke_navigate_article(-1);
        assert_eq!(window.get_selected_article_id(), id("d5"));
    }

    #[test]
    fn j_and_k_step_back_to_an_article_that_was_just_read() {
        let (window, state, folder, feed) = filter_window(5);
        window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, folder as i32);
        window.invoke_open_first_article();
        let first = stored_id(&state.borrow(), feed, "d5") as i32;
        assert_eq!(window.get_selected_article_id(), first);

        window.invoke_navigate_article(1);
        assert_eq!(window.get_selected_article_id(), stored_id(&state.borrow(), feed, "d4") as i32);
        window.invoke_navigate_article(-1);

        assert_eq!(window.get_selected_article_id(), first);
        assert_eq!(guids(&state.borrow()), ["d5", "d4", "d3", "d2", "d1"]);
    }

    /// The titles that the window menu "View" shows.
    fn view_menu_labels(window: &AppWindow) -> Vec<String> {
        crate::ui_test::open_menu(window, "View");
        let labels = i_slint_backend_testing::ElementQuery::from_root(window)
            .match_id("MenuItemBase::label")
            .find_all()
            .iter()
            .filter_map(|e| e.accessible_label())
            .map(|l| l.to_string())
            .collect();
        crate::ui_test::close_menu(window);
        labels
    }

    #[test]
    fn the_view_menu_item_is_titled_by_the_state_and_says_hide_read_articles_with_nothing_selected() {
        let (window, state, folder, feed) = filter_window(3);
        assert_eq!(view_menu_labels(&window)[1], "Hide Read Articles", "nothing selected");

        window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, folder as i32);
        assert_eq!(view_menu_labels(&window)[1], "Show Read Articles", "a folder");

        window.invoke_toggle_unread_filter();
        assert_eq!(view_menu_labels(&window)[1], "Hide Read Articles", "all articles");

        window.invoke_feed_selected(feed as i32);
        assert_eq!(view_menu_labels(&window)[1], "Hide Read Articles", "a feed");
        assert!(!state.borrow().unread_only);
    }

    #[test]
    fn the_view_menu_item_has_no_check_mark_and_runs_the_toggle() {
        let (window, state, folder, _) = filter_window(3);
        window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, folder as i32);
        let before = view_menu_labels(&window);
        assert_eq!(before.len(), 6);
        assert_eq!(before[1], "Show Read Articles");

        crate::ui_test::click_menu_item(&window, "View", "Show Read Articles");

        assert!(!state.borrow().unread_only);
        assert_eq!(state.borrow().current_articles.len(), 3);
        let after = view_menu_labels(&window);
        assert_eq!(after.len(), 6);
        assert_eq!(after[1], "Hide Read Articles");
        assert!(after.iter().all(|label| !label.contains('✓')), "{after:?}");

        crate::ui_test::click_menu_item(&window, "View", "Hide Read Articles");
        assert!(state.borrow().unread_only);
    }

    #[test]
    fn control_shift_h_toggles_and_does_nothing_while_the_item_is_disabled() {
        let (window, state, folder, _) = filter_window(3);
        let runs = Rc::new(Cell::new(0));
        window.on_toggle_unread_filter({
            let runs = runs.clone();
            move || runs.set(runs.get() + 1)
        });
        assert!(!window.get_unread_filter_action().enabled);
        crate::ui_test::press_chord(&window, "H", true);
        assert_eq!(runs.get(), 0, "nothing selected");

        window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, folder as i32);
        assert!(window.get_unread_filter_action().enabled);
        crate::ui_test::press_chord(&window, "H", true);
        assert_eq!(runs.get(), 1);
        assert!(state.borrow().unread_only, "the replaced callback does not toggle");
    }

    #[test]
    fn control_shift_h_runs_the_toggle() {
        let (window, state, folder, _) = filter_window(3);
        window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, folder as i32);

        crate::ui_test::press_chord(&window, "H", true);
        assert!(!state.borrow().unread_only);
        crate::ui_test::press_chord(&window, "H", true);
        assert!(state.borrow().unread_only);
    }

    /// The rows of the article list that the ListView realizes, as their titles and y positions.
    fn listed_rows(window: &AppWindow) -> Vec<(String, f32)> {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_id("ArticleList::row")
            .find_all()
            .iter()
            .map(|e| (e.accessible_label().unwrap().to_string(), e.absolute_position().y))
            .collect()
    }

    fn article_list_view(window: &AppWindow) -> (f32, f32) {
        let list = i_slint_backend_testing::ElementQuery::from_root(window)
            .match_id("ArticleList::list")
            .find_first()
            .unwrap();
        (list.absolute_position().y, list.absolute_position().y + list.size().height)
    }

    /// The pointer target of a header button, by its accessible name.
    fn header_button_scope(window: &AppWindow, name: &str) -> i_slint_backend_testing::ElementHandle {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_id("HeaderButton::scope")
            .match_accessible_label(name)
            .find_first()
            .unwrap_or_else(|| panic!("no header button {name}"))
    }

    fn filter_button_tip(window: &AppWindow) -> String {
        let button = i_slint_backend_testing::ElementQuery::from_root(window)
            .match_id("ArticleList::filter-button")
            .find_first()
            .unwrap();
        button.testable_property_value("tooltip-name").unwrap().into()
    }

    #[test]
    fn the_tooltip_is_the_text_of_the_menu_item() {
        let (window, _, folder, _) = filter_window(3);
        assert_eq!(filter_button_tip(&window), view_menu_labels(&window)[1], "nothing selected");

        window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, folder as i32);
        assert_eq!(filter_button_tip(&window), "Show Read Articles");
        assert_eq!(filter_button_tip(&window), view_menu_labels(&window)[1]);

        window.invoke_toggle_unread_filter();
        assert_eq!(filter_button_tip(&window), "Hide Read Articles");
        assert_eq!(filter_button_tip(&window), view_menu_labels(&window)[1]);
    }

    /// The state and the list after a switch, to compare the ways to switch.
    fn switched(window: &AppWindow, state: &Rc<RefCell<AppState>>) -> (bool, Vec<String>, i32, i32) {
        let s = state.borrow();
        (s.unread_only, guids(&s), window.get_selected_article_id(), window.get_focused_panel())
    }

    #[test]
    fn a_click_runs_the_same_toggle_as_the_item_and_the_key() {
        let (window, state, folder, feed) = filter_window(5);
        window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, folder as i32);
        let open = stored_id(&state.borrow(), feed, "d3") as i32;
        window.invoke_article_selected(open);
        window.set_focused_panel(0);

        let mut results = Vec::new();
        for way in ["button", "item", "key"] {
            for _ in 0..2 {
                match way {
                    "button" => crate::ui_test::click(&header_button_scope(&window, "Unread only")),
                    "item" => {
                        let title = if state.borrow().unread_only { "Show Read Articles" } else { "Hide Read Articles" };
                        crate::ui_test::click_menu_item(&window, "View", title);
                    }
                    _ => crate::ui_test::press_chord(&window, "H", true),
                }
                results.push(switched(&window, &state));
            }
        }

        assert_eq!(results[0], results[2], "each way ends in the same state");
        assert_eq!(results[0], results[4]);
        assert_eq!(results[1], results[3]);
        assert_eq!(results[1], results[5]);
        assert!(!results[0].0 && results[1].0);
        assert_eq!(results[0].1, ["d5", "d4", "d2", "d1", "d3"], "all articles: the read one last");
        assert_eq!(results[1].1, ["d5", "d4", "d3", "d2", "d1"], "unread only: the open one in its place");
        assert_eq!(results[0].3, 0, "no way changes the focused pane");
    }

    #[test]
    fn the_button_scrolls_the_list_to_the_open_article() {
        let (window, state, folder, feed) = filter_window(30);
        window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, folder as i32);
        let (top, bottom) = article_list_view(&window);
        let open = stored_id(&state.borrow(), feed, "d2") as i32;
        window.invoke_article_selected(open);

        crate::ui_test::click(&header_button_scope(&window, "Unread only"));

        assert_eq!(state.borrow().current_articles.last().unwrap().guid, "d2");
        let shown = listed_rows(&window);
        let (_, y) = shown.iter().find(|(title, _)| title == "d2").expect("the open row is realized");
        assert!(*y >= top && *y + 90.0 <= bottom + 0.5, "the open row is in view: {y} in {top}..{bottom}");
    }

    #[test]
    fn after_a_switch_the_list_scrolls_to_the_open_article_or_to_the_top() {
        let (window, state, folder, feed) = filter_window(30);
        window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, folder as i32);
        let (top, bottom) = article_list_view(&window);

        // The newest article is "d30", so "d2" is row 28 of the filtered list.
        let open = stored_id(&state.borrow(), feed, "d2") as i32;
        window.invoke_article_selected(open);
        window.invoke_toggle_unread_filter();
        // Unfiltered, the read article "d2" is the last row.
        assert_eq!(state.borrow().current_articles.last().unwrap().guid, "d2");
        let shown = listed_rows(&window);
        let (_, y) = shown.iter().find(|(title, _)| title == "d2").expect("the open row is realized");
        assert!(*y >= top && *y + 90.0 <= bottom + 0.5, "the open row is in view: {y} in {top}..{bottom}");

        // With no open article, the list scrolls to the top.
        window.invoke_show_article_row(29);
        state.borrow_mut().close_article();
        window.set_selected_article_id(-1);
        window.invoke_toggle_unread_filter();
        let shown = listed_rows(&window);
        let first = shown.iter().find(|(title, _)| title == "d30").expect("the first row is realized");
        assert_eq!(first.1, top, "the first row is at the top");
    }

    // ── Star ──

    /// A window and a state with one feed of two articles, the feed selected and Star connected.
    /// Returns the feed id.
    fn star_fixture() -> (Rc<RefCell<AppState>>, AppWindow, i64) {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(feed, "g0"), article(feed, "g1")]).unwrap();
        s.reload_sidebar();
        s.select_feed(feed);
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        connect_toggle_star(&window, &state);
        crate::ui_test::show(&window);
        (state, window, feed)
    }

    fn stored_flags(s: &AppState, feed: i64, guid: &str) -> (bool, bool) {
        let a = s.store.get_articles_for_feed(feed).unwrap().into_iter().find(|a| a.guid == guid).unwrap();
        (a.is_starred, a.is_read)
    }

    #[test]
    fn s_stars_the_open_article_and_s_again_unstars_it_and_the_flag_is_saved() {
        let (state, window, feed) = star_fixture();
        let id = article_id(&state.borrow(), "g0");
        select_article_in_window(&state, &window, id, OpenMark::Read);
        assert!(window.get_star_action().enabled);
        assert!(!window.get_article_starred());

        crate::ui_test::press_key(&window, "s");

        assert!(window.get_article_starred());
        assert_eq!(stored_flags(&state.borrow(), feed, "g0"), (true, true), "saved, and still read");
        assert_eq!(stored_flags(&state.borrow(), feed, "g1"), (false, false), "the other article is untouched");
        assert!(state.borrow().article_model.row_data(0).unwrap().is_starred, "the row shows the star");
        assert!(state.borrow().current_articles[0].is_starred);

        crate::ui_test::press_key(&window, "s");

        assert!(!window.get_article_starred());
        assert_eq!(stored_flags(&state.borrow(), feed, "g0"), (false, true));
        assert!(!state.borrow().article_model.row_data(0).unwrap().is_starred);
    }

    #[test]
    fn starring_shows_and_unstarring_hides_the_star_in_the_row_at_once() {
        let (state, window, _) = star_fixture();
        window.set_article_items(ModelRc::from(state.borrow().article_model.clone()));
        let id = article_id(&state.borrow(), "g0");
        let stars = |window: &AppWindow| {
            i_slint_backend_testing::ElementQuery::from_root(window)
                .match_id("ArticleList::star-slot")
                .find_all()
                .len()
        };
        select_article_in_window(&state, &window, id, OpenMark::Read);
        assert_eq!(stars(&window), 0);

        crate::ui_test::press_key(&window, "s");
        assert_eq!(stars(&window), 1);

        crate::ui_test::press_key(&window, "s");
        assert_eq!(stars(&window), 0);
    }

    #[test]
    fn toggle_star_with_no_article_open_does_nothing() {
        let (state, window, feed) = star_fixture();
        assert!(!window.get_star_action().enabled);

        crate::ui_test::press_key(&window, "s");

        assert_eq!(state.borrow_mut().toggle_star(), None);
        assert_eq!(stored_flags(&state.borrow(), feed, "g0"), (false, false));
        assert_eq!(state.borrow().open_flags(), (false, false));
    }

    #[test]
    fn the_star_title_and_article_starred_follow_the_open_article_and_reset_on_every_close_path() {
        let starred_window = |state: &Rc<RefCell<AppState>>, window: &AppWindow, guid: &str| {
            let id = article_id(&state.borrow(), guid);
            select_article_in_window(state, window, id, OpenMark::Read);
            crate::ui_test::press_key(window, "s");
            assert!(window.get_article_starred(), "{guid} is starred");
        };

        // The flag follows a step to another article.
        let (state, window, feed) = star_fixture();
        starred_window(&state, &window, "g0");
        let other = article_id(&state.borrow(), "g1");
        select_article_in_window(&state, &window, other, OpenMark::Read);
        assert!(!window.get_article_starred(), "an unstarred article");
        let first = article_id(&state.borrow(), "g0");
        select_article_in_window(&state, &window, first, OpenMark::Read);
        assert!(window.get_article_starred(), "back on the starred article");

        connect_selection(&window, &state);
        window.invoke_feed_selected(feed as i32);
        assert!(!window.get_article_starred(), "a sidebar selection");
        assert!(!window.get_star_action().enabled);

        // The removal of the feed of the open article, with its folder selected.
        let state = Rc::new(RefCell::new(test_state()));
        let (local_feed, _) = two_unfiled_sources(&mut state.borrow_mut());
        state.borrow_mut().select_folder(1, UNFILED_FOLDER_ID);
        let window = crate::ui_test::new_window();
        connect_toggle_star(&window, &state);
        crate::ui_test::show(&window);
        starred_window(&state, &window, "a1");
        remove_feed_in_window(&state, &window, local_feed as i32);
        assert!(!window.get_article_starred(), "remove_feed_in_window");
        assert!(!window.get_star_action().enabled);

        // The removal of the selected source.
        let state = Rc::new(RefCell::new(test_state()));
        two_unfiled_sources(&mut state.borrow_mut());
        let second = source_ids(&state.borrow())[1];
        state.borrow_mut().select_source(second);
        let window = crate::ui_test::new_window();
        connect_toggle_star(&window, &state);
        crate::ui_test::show(&window);
        starred_window(&state, &window, "b1");
        remove_source_in_window(&state, &window, second as i32);
        assert!(!window.get_article_starred(), "remove_source_in_window");
        assert!(!window.get_star_action().enabled);

        // A selection of the Starred row.
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        select_article_in_window(&f.state, &f.window, f.w.a1 as i32, OpenMark::Read);
        assert!(f.window.get_article_starred(), "a starred article of the Starred list");
        f.window.invoke_starred_selected();
        assert!(!f.window.get_article_starred(), "a selection of the Starred row");
        assert!(!f.window.get_star_action().enabled);

        // The removal of the feed of the open article, with the Starred row selected.
        select_article_in_window(&f.state, &f.window, f.w.b1 as i32, OpenMark::Read);
        assert!(f.window.get_article_starred());
        remove_feed_in_window(&f.state, &f.window, f.w.b as i32);
        assert!(!f.window.get_article_starred(), "remove_feed_in_window, Starred row");
        assert!(!f.window.get_star_action().enabled);

        // The removal of the source of the open article, with the Starred row selected.
        let (f, second, c1) = starred_two_sources();
        f.window.invoke_starred_selected();
        select_article_in_window(&f.state, &f.window, c1 as i32, OpenMark::Read);
        assert!(f.window.get_article_starred());
        remove_source_in_window(&f.state, &f.window, second as i32);
        assert!(!f.window.get_article_starred(), "remove_source_in_window, Starred row");
        assert!(!f.window.get_star_action().enabled);

        let (state, window, _) = star_fixture();
        starred_window(&state, &window, "g0");
        state.borrow_mut().clear_selection();
        ui_state::refresh(&window, &state.borrow());
        assert!(!window.get_article_starred(), "clear_selection");
        assert!(!window.get_star_action().enabled);
    }

    // ── Starred row ──

    /// The ids of the feeds and articles of `starred_state`.
    struct World {
        folder: i64,
        a: i64,
        b: i64,
        a1: i64,
        a2: i64,
        a3: i64,
        b1: i64,
        b2: i64,
    }

    /// The folder "News" with the feed `a`, and the unfiled feed `b`, in the local source.
    /// The articles, newest last: a3, a2, a1, b1, b2.
    /// a1, a3 and b1 are starred, and a3 is read, so two starred articles are unread.
    fn starred_state() -> (AppState, World) {
        let mut s = test_state();
        let folder = s.store.insert_folder("News").unwrap();
        let a = s.store.insert_feed("https://a.example/feed", Some(folder)).unwrap();
        let b = s.store.insert_feed("https://b.example/feed", None).unwrap();
        let dated = |feed, guid: &str, day| Article { published_at: Some(utc(2026, 6, day, 9, 0)), ..article(feed, guid) };
        s.store.upsert_articles(&[dated(a, "a3", 1), dated(a, "a2", 2), dated(a, "a1", 3)]).unwrap();
        s.store.upsert_articles(&[dated(b, "b1", 4), dated(b, "b2", 5)]).unwrap();
        let id = |s: &AppState, feed, guid: &str| stored_id(s, feed, guid);
        let w = World {
            folder,
            a,
            b,
            a1: id(&s, a, "a1"),
            a2: id(&s, a, "a2"),
            a3: id(&s, a, "a3"),
            b1: id(&s, b, "b1"),
            b2: id(&s, b, "b2"),
        };
        for starred in [w.a1, w.a3, w.b1] {
            s.store.set_starred(starred, true).unwrap();
        }
        s.store.mark_read(w.a3).unwrap();
        s.reload_sidebar();
        (s, w)
    }

    struct StarredFixture {
        state: Rc<RefCell<AppState>>,
        window: AppWindow,
        w: World,
    }

    /// The state of `starred_state` in a window with the selection, the list and the star connected.
    fn starred_fixture() -> StarredFixture {
        let (s, w) = starred_state();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        connect_navigate_article(&window, &state);
        connect_mark_all_read(&window, &state);
        connect_next_unread(&window, &state);
        connect_unread_filter(&window, &state);
        connect_toggle_star(&window, &state);
        connect_toggle_read(&window, &state);
        connect_mark_below_read(&window, &state);
        connect_select_feed_in_sidebar(&window, &state);
        connect_mark_feed_read(&window, &state);
        connect_copy_article_url(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        StarredFixture { state, window, w }
    }

    impl StarredFixture {
        fn click_starred_row(&self) {
            let areas = i_slint_backend_testing::ElementQuery::from_root(&self.window)
                .match_id("FeedList::main-area")
                .find_all();
            crate::ui_test::click(&areas[0]);
        }

        fn guids(&self) -> Vec<String> {
            guids(&self.state.borrow())
        }

        /// The count of the Starred row, and the count from the store.
        fn counts(&self) -> (i32, i32) {
            let s = self.state.borrow();
            (shown_unread(&s, SidebarKind::Starred, 0), s.store.unread_count_starred().unwrap())
        }
    }

    #[test]
    fn the_starred_row_is_the_first_sidebar_row_with_one_source_with_several_and_with_no_feeds() {
        let mut s = test_state();
        let row = |s: &AppState| s.feed_model.row_data(0).unwrap();
        assert_eq!(s.feed_model.row_count(), 1, "with no feeds");
        let first = row(&s);
        assert_eq!((first.kind, first.id, first.source_id, first.indent), (SidebarKind::Starred, 0, 0, 0));
        assert_eq!(first.title.as_str(), "Starred");

        s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();
        assert_eq!(levels(&s)[0], (SidebarKind::Starred, 0), "with one source");
        assert_eq!(s.feed_model.row_data(1).unwrap().kind, SidebarKind::Folder);

        let second = second_source(&s);
        s.store.insert_feed_in_source("https://b.example/feed", None, second).unwrap();
        s.reload_sidebar();
        assert_eq!(levels(&s)[..2], [(SidebarKind::Starred, 0), (SidebarKind::Source, 0)], "with several");
        assert_eq!(levels(&s).iter().filter(|(kind, _)| *kind == SidebarKind::Starred).count(), 1);
    }

    #[test]
    fn the_starred_row_has_no_chevron_no_context_menu_and_a_collapsed_source_never_hides_it() {
        let f = sidebar_fixture();
        f.window.invoke_source_toggled(LOCAL_SOURCE_ID as i32);
        f.window.invoke_source_toggled(f.second as i32);

        let state = f.state.borrow();
        assert_eq!(state.feed_model.row_data(0).unwrap().kind, SidebarKind::Starred);
        assert_eq!(state.feed_model.iter().filter(|i| i.kind == SidebarKind::Source).count(), 2);
        assert_eq!(state.feed_model.row_count(), 3, "the Starred row and the two collapsed sources");
        let rows = i_slint_backend_testing::ElementQuery::from_root(&f.window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
            .find_all();
        let menus: Vec<String> = rows.iter().map(|r| r.testable_property_value("has-context-menu").unwrap().into()).collect();
        assert_eq!(menus, ["false", "false", "true"], "Starred, the local source, the second source");
        let chevrons = i_slint_backend_testing::ElementQuery::from_root(&f.window)
            .match_id("FeedList::chevron")
            .find_all();
        assert_eq!(chevrons.len(), 2, "one for each source, none for the Starred row");
        assert_eq!(rows[0].accessible_expandable(), Some(false));
    }

    #[test]
    fn the_total_unread_count_does_not_include_the_starred_count() {
        let (s, _) = starred_state();

        assert_eq!(s.starred_unread, 2);
        assert_eq!(sidebar_total_unread(&s.source_states, &s.feed_unread), 4);
        assert_eq!(s.pane_texts().sidebar_detail, "4 unread");
    }

    #[test]
    fn the_starred_row_shows_its_unread_count_and_hides_it_at_zero() {
        let f = starred_fixture();
        let count_box = |f: &StarredFixture| {
            i_slint_backend_testing::ElementQuery::from_root(&f.window)
                .match_id("FeedList::count-box")
                .find_all()
                .remove(0)
        };
        assert_eq!(f.counts(), (2, 2));
        assert!(count_box(&f).size().width > 0.0, "shown at 2");

        f.window.invoke_starred_selected();
        f.window.invoke_mark_all_read();

        assert_eq!(f.counts(), (0, 0));
        assert_eq!(count_box(&f).size().width, 0.0, "hidden at 0");
    }

    #[test]
    fn a_click_on_the_starred_row_selects_it_shows_every_starred_article_and_opens_the_first_unread_else_the_top_one() {
        let f = starred_fixture();

        f.click_starred_row();

        assert_eq!(f.state.borrow().selected, Selection::Starred);
        assert!(f.window.get_selected_starred());
        assert_eq!(f.guids(), ["b1", "a1", "a3"], "unread first, then by date, from every feed");
        assert_eq!(f.window.get_selected_article_id(), f.w.b1 as i32, "the first unread article");
        assert!(f.window.get_article_has_content());
        assert!(f.state.borrow().current_articles[0].is_read, "the open article is read");
        assert_eq!(f.counts(), (1, 1));
        assert_eq!(f.window.get_focused_panel(), 0, "a click makes the sidebar the focused pane");

        f.state.borrow().store.mark_all_read_starred(&[]).unwrap();
        f.window.invoke_feed_selected(f.w.b as i32);
        f.click_starred_row();

        assert_eq!(f.window.get_selected_article_id(), f.w.b1 as i32, "all read: the top article");
    }

    #[test]
    fn the_starred_row_is_selectable_and_reports_its_selected_state() {
        let f = starred_fixture();
        let row = || {
            i_slint_backend_testing::ElementQuery::from_root(&f.window)
                .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
                .find_all()
                .remove(0)
        };
        assert_eq!(row().accessible_label().as_deref(), Some("Starred"));
        assert_eq!(row().accessible_item_selectable(), Some(true));
        assert_eq!(row().accessible_item_selected(), Some(false));
        assert_eq!(row().accessible_description().as_deref(), Some("2 unread"));
        assert_eq!(row().accessible_item_index(), Some(0));

        row().invoke_accessible_default_action();

        assert_eq!(row().accessible_item_selected(), Some(true));
        assert_eq!(f.state.borrow().selected, Selection::Starred);
    }

    /// A window with the Starred row, an unfiled folder and `feeds` feeds, with the arrow keys connected.
    fn long_sidebar(feeds: usize) -> (Rc<RefCell<AppState>>, AppWindow) {
        let mut s = test_state();
        for i in 0..feeds {
            s.store.insert_feed(&format!("https://f{i}.example/feed"), None).unwrap();
        }
        s.reload_sidebar();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        window.set_focused_panel(0);
        (state, window)
    }

    #[test]
    fn j_k_and_the_arrows_reach_the_starred_row_first_and_it_is_scrolled_into_view() {
        use slint::platform::Key;
        let (state, window) = long_sidebar(30);
        let first_row_y = |window: &AppWindow| {
            i_slint_backend_testing::ElementQuery::from_root(window)
                .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
                .find_all()
                .into_iter()
                .find(|row| row.accessible_item_index() == Some(0))
                .map(|row| row.absolute_position().y)
        };
        let header = i_slint_backend_testing::ElementQuery::from_root(&window)
            .match_type_name("PaneHeader")
            .find_all()
            .remove(0);
        let header_bottom = header.absolute_position().y + header.size().height;

        let last = state.borrow().feed_model.row_count() as i32 - 1;
        let last_feed = state.borrow().feed_model.row_data(last as usize).unwrap().id;
        window.invoke_feed_selected(last_feed);
        assert!(
            first_row_y(&window).is_none_or(|y| y < header_bottom),
            "the last row is selected, so the first row is above the view"
        );
        for _ in 0..last {
            crate::ui_test::press_key(&window, "k");
        }
        assert_eq!(state.borrow().selected, Selection::Starred, "K steps up to the Starred row");
        assert!(first_row_y(&window).is_some_and(|y| y >= header_bottom), "scrolled into view");

        crate::ui_test::press_key(&window, "j");
        assert_eq!(state.borrow().selected_row(), Some(1), "J steps on from the Starred row");
        crate::ui_test::press_key(&window, Key::UpArrow);
        assert_eq!(state.borrow().selected, Selection::Starred, "Up Arrow too");
        crate::ui_test::press_key(&window, Key::DownArrow);
        assert_eq!(state.borrow().selected_row(), Some(1), "Down Arrow too");
    }

    #[test]
    fn unstar_of_the_open_article_in_the_starred_list_then_a_use_of_the_filter_keeps_its_row_and_s_still_stars_it_again() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.invoke_article_selected(f.w.a1 as i32);
        crate::ui_test::press_key(&f.window, "s");
        assert!(!f.window.get_article_starred(), "unstarred");
        assert_eq!(f.guids(), ["b1", "a1", "a3"], "the row stays until the list loads again");

        f.window.invoke_toggle_unread_filter();

        assert!(f.state.borrow().unread_only);
        assert_eq!(f.guids(), ["b1", "a1"], "the unstarred open article keeps its row, and a3 is hidden");
        assert!(!f.state.borrow().store.get_articles_for_feed(f.w.a).unwrap().iter().any(|a| a.id == f.w.a1 && a.is_starred));
        assert_eq!(f.window.get_selected_article_id(), f.w.a1 as i32);

        crate::ui_test::press_key(&f.window, "s");

        assert!(f.window.get_article_starred(), "S stars it again");
        assert!(f.state.borrow().store.get_starred_articles(&[]).unwrap().iter().any(|a| a.id == f.w.a1));
    }

    #[test]
    fn the_starred_list_shows_all_starred_articles_by_default_and_the_filter_works_on_it() {
        let f = starred_fixture();

        f.window.invoke_starred_selected();
        assert!(!f.state.borrow().unread_only);
        assert_eq!(f.guids(), ["b1", "a1", "a3"]);
        assert!(f.window.get_unread_filter_action().enabled);

        f.window.invoke_toggle_unread_filter();
        assert!(f.window.get_unread_only());
        assert_eq!(f.guids(), ["b1", "a1"], "unread only, newest first");

        f.window.invoke_toggle_unread_filter();
        assert_eq!(f.guids(), ["b1", "a1", "a3"]);
    }

    #[test]
    fn each_selection_of_the_starred_row_sets_the_default_again() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.invoke_toggle_unread_filter();
        assert!(f.state.borrow().unread_only);

        f.window.invoke_starred_selected();

        assert!(!f.state.borrow().unread_only, "the same row again");
        assert_eq!(f.guids().len(), 3);

        f.window.invoke_toggle_unread_filter();
        f.window.invoke_feed_selected(f.w.a as i32);
        f.window.invoke_starred_selected();
        assert!(!f.window.get_unread_only(), "after another row");
    }

    #[test]
    fn the_starred_list_header_shows_starred_and_the_unread_count() {
        let f = starred_fixture();

        f.window.invoke_starred_selected();

        assert_eq!(f.window.get_list_header_title().as_str(), "Starred");
        assert_eq!(f.window.get_list_header_detail().as_str(), "2 unread");
        crate::ui_test::press_key(&f.window, "l");
        assert_eq!(f.window.get_list_header_detail().as_str(), "0 unread");
    }

    #[test]
    fn the_starred_rows_show_the_feed_icon_of_each_article() {
        let (mut s, w) = starred_state();
        let icon = slint::Image::from_rgba8(slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(8, 8));
        s.set_icon(w.a, Some(icon));
        let window = crate::ui_test::new_window();

        s.select_starred();
        ui_state::refresh(&window, &s);

        assert!(window.get_list_show_icons(), "the Starred row shows feed icons");
        let shown = |row| s.article_model.row_data(row).unwrap();
        assert_eq!((shown(0).feed_id, shown(0).has_icon), (w.b as i32, false), "b1 has no icon");
        assert_eq!((shown(1).feed_id, shown(1).has_icon), (w.a as i32, true), "a1");
        assert_eq!((shown(2).feed_id, shown(2).has_icon), (w.a as i32, true), "a3");
        s.select_feed(w.a);
        ui_state::refresh(&window, &s);
        assert!(!window.get_list_show_icons(), "a feed shows none");
    }

    #[test]
    fn the_starred_list_placeholders_are_no_starred_articles_and_no_unread_articles() {
        let (mut s, w) = starred_state();
        let placeholder = |s: &AppState| s.pane_texts().list_placeholder;
        for id in [w.a1, w.a3, w.b1] {
            s.store.set_starred(id, false).unwrap();
        }
        s.select_starred();
        assert_eq!(placeholder(&s), "No starred articles.");

        s.store.set_starred(w.a3, true).unwrap();
        s.select_starred();
        assert_eq!(placeholder(&s), "", "the list has a row");
        assert!(s.toggle_unread_filter());
        assert!(s.current_articles.is_empty());
        assert_eq!(placeholder(&s), "No unread articles.", "a3 is read, and the filter hides it");
        assert_eq!(list_placeholder(true, &Selection::Starred, 0, false, false), "No starred articles.");
        assert_eq!(list_placeholder(true, &Selection::Starred, 0, true, true), "No unread articles.");
    }

    #[test]
    fn with_no_feeds_the_starred_selection_shows_no_articles_yet() {
        let mut s = test_state();

        s.select_starred();

        assert_eq!(s.selected, Selection::Starred);
        assert_eq!(s.pane_texts().list_placeholder, "No articles yet.");
        assert_eq!(s.pane_texts().sidebar_placeholder, "No feeds yet. Use Add Feed or Import OPML.");
    }

    #[test]
    fn next_unread_on_the_starred_row_stays_in_the_list_and_is_disabled_when_no_starred_article_is_unread_with_the_reason() {
        let f = starred_fixture();
        f.click_starred_row();
        assert_eq!(f.window.get_selected_article_id(), f.w.b1 as i32);
        assert!(f.window.get_next_unread_action().enabled, "a1 is unread");

        f.window.invoke_next_unread();

        assert_eq!(f.state.borrow().selected, Selection::Starred, "the selection stays");
        assert_eq!(f.window.get_selected_article_id(), f.w.a1 as i32);
        let action = f.window.get_next_unread_action();
        assert_eq!((action.enabled, action.reason.as_str()), (false, "No unread articles."));

        f.window.invoke_next_unread();

        assert_eq!(f.state.borrow().selected, Selection::Starred, "no jump to a feed with unread articles");
        assert_eq!(f.window.get_selected_article_id(), f.w.a1 as i32);
    }

    // ── Next Unread and the open article ──

    /// A window for `state` with the selection, the list, Next Unread and the read toggle connected.
    fn open_article_fixture(s: AppState) -> StarredFixture {
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        connect_next_unread(&window, &state);
        connect_toggle_read(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        let w = World { folder: 0, a: 0, b: 0, a1: 0, a2: 0, a3: 0, b1: 0, b2: 0 };
        StarredFixture { state, window, w }
    }

    fn is_read(f: &StarredFixture, id: i64) -> bool {
        let s = f.state.borrow();
        let feeds = s.store.get_feeds().unwrap();
        let article = feeds.iter().flat_map(|feed| s.store.get_articles_for_feed(feed.id).unwrap()).find(|a| a.id == id);
        article.unwrap().is_read
    }

    /// Open the article, then set it unread, as U does.
    fn open_as_unread(f: &StarredFixture, id: i64) {
        f.window.invoke_article_selected(id as i32);
        f.window.invoke_toggle_read();
        assert_eq!(f.state.borrow().open_flags(), (false, false), "the open article is unread");
    }

    /// The feed `a` with a1, a2 and a3, newest last, and the feed `c` with c1.
    /// The articles a1 and a3 are read, and a2 and c1 are unread.
    fn two_feeds_state() -> (AppState, i64, i64, [i64; 3], i64) {
        let mut s = test_state();
        let a = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let c = s.store.insert_feed("https://c.example/feed", None).unwrap();
        let dated = |feed, guid: &str, day| Article { published_at: Some(utc(2026, 6, day, 9, 0)), ..article(feed, guid) };
        s.store.upsert_articles(&[dated(a, "a1", 1), dated(a, "a2", 2), dated(a, "a3", 3)]).unwrap();
        s.store.upsert_articles(&[dated(c, "c1", 4)]).unwrap();
        let ids = [stored_id(&s, a, "a1"), stored_id(&s, a, "a2"), stored_id(&s, a, "a3")];
        let c1 = stored_id(&s, c, "c1");
        s.store.mark_read(ids[0]).unwrap();
        s.store.mark_read(ids[2]).unwrap();
        s.reload_sidebar();
        (s, a, c, ids, c1)
    }

    #[test]
    fn next_unread_never_selects_the_open_article_and_the_wrap_skips_it() {
        let (mut s, a, c, ids, c1) = two_feeds_state();
        s.store.mark_read(ids[1]).unwrap();
        s.reload_sidebar();
        let f = open_article_fixture(s);
        f.window.invoke_feed_selected(a as i32);
        open_as_unread(&f, ids[2]);
        assert_eq!(f.state.borrow().current_articles[0].id, ids[2], "the open a3 is the first row");

        f.window.invoke_next_unread();

        assert_eq!(f.state.borrow().selected, Selection::Feed(c), "the scan wraps over a3 and finds nothing");
        assert_eq!(f.window.get_selected_article_id(), c1 as i32);
        assert!(!is_read(&f, ids[2]), "a3 is not read again");
    }

    #[test]
    fn next_unread_goes_to_the_next_row_with_another_unread_article_and_never_back_to_the_open_one() {
        let (s, a, c, ids, c1) = two_feeds_state();
        let f = open_article_fixture(s);
        f.window.invoke_feed_selected(a as i32);
        open_as_unread(&f, ids[1]);

        f.window.invoke_next_unread();

        assert_eq!(f.state.borrow().selected, Selection::Feed(c));
        assert_eq!(f.window.get_selected_article_id(), c1 as i32);
        assert!(!is_read(&f, ids[1]), "a2 is not read again");
        f.window.invoke_next_unread();
        let unfiled = Selection::Folder { source_id: LOCAL_SOURCE_ID, folder_id: UNFILED_FOLDER_ID };
        assert_eq!(f.state.borrow().selected, unfiled, "the folder row, where a2 is now the other unread article");
        assert_eq!(f.window.get_selected_article_id(), ids[1] as i32);
    }

    /// Two sources: the local one holds the folder "News" with the feeds `a` and `c`.
    /// The Source row is selected and a1 of `a` is open and unread.
    /// The list that the window shows has c1 read, while the store and the counts say it is unread.
    fn stale_folder_fixture() -> (StarredFixture, i64, i64, i64, i64) {
        let mut s = test_state();
        second_source(&s);
        let news = s.store.insert_folder("News").unwrap();
        let a = s.store.insert_feed("https://a.example/feed", Some(news)).unwrap();
        let c = s.store.insert_feed("https://c.example/feed", Some(news)).unwrap();
        let dated = |feed, guid: &str, day| Article { published_at: Some(utc(2026, 6, day, 9, 0)), ..article(feed, guid) };
        s.store.upsert_articles(&[dated(a, "a1", 5), dated(c, "c1", 2)]).unwrap();
        let (a1, c1) = (stored_id(&s, a, "a1"), stored_id(&s, c, "c1"));
        s.store.mark_read(c1).unwrap();
        s.reload_sidebar();
        let f = open_article_fixture(s);
        f.window.invoke_source_selected(LOCAL_SOURCE_ID as i32);
        open_as_unread(&f, a1);
        (f, news, c, a1, c1)
    }

    #[test]
    fn after_the_jump_to_a_folder_that_holds_the_feed_of_the_open_article_the_pick_skips_the_open_article() {
        let (f, news, _, a1, c1) = stale_folder_fixture();
        f.state.borrow().store.mark_unread(c1).unwrap();
        f.state.borrow_mut().reload_sidebar();

        f.window.invoke_next_unread();

        assert_eq!(f.state.borrow().selected, Selection::Folder { source_id: LOCAL_SOURCE_ID, folder_id: news });
        assert_eq!(f.state.borrow().current_articles[0].id, a1, "the list of the folder shows a1 first");
        assert_eq!(f.window.get_selected_article_id(), c1 as i32, "the pick skips a1");
        assert!(!is_read(&f, a1));
    }

    #[test]
    fn after_a_real_jump_to_the_folder_of_the_open_last_feed_the_pick_skips_the_open_article() {
        let mut s = test_state();
        let news = s.store.insert_folder("News").unwrap();
        let a = s.store.insert_feed("https://a.example/feed", Some(news)).unwrap();
        let c = s.store.insert_feed("https://c.example/feed", Some(news)).unwrap();
        let dated = |feed, guid: &str, day| Article { published_at: Some(utc(2026, 6, day, 9, 0)), ..article(feed, guid) };
        s.store.upsert_articles(&[dated(a, "a1", 1), dated(c, "c1", 2)]).unwrap();
        let (a1, c1) = (stored_id(&s, a, "a1"), stored_id(&s, c, "c1"));
        s.reload_sidebar();
        let f = open_article_fixture(s);
        f.window.invoke_feed_selected(c as i32);
        open_as_unread(&f, c1);

        f.window.invoke_next_unread();

        assert_eq!(f.state.borrow().selected, Selection::Folder { source_id: LOCAL_SOURCE_ID, folder_id: news });
        assert_eq!(f.state.borrow().current_articles[0].id, c1, "the list of the folder shows c1 first");
        assert_eq!(f.window.get_selected_article_id(), a1 as i32);
        assert!(!is_read(&f, c1), "c1 is not read again");
    }

    #[test]
    fn after_that_jump_with_no_other_unread_article_in_the_folder_nothing_is_selected_and_the_open_article_is_not_chosen() {
        let (f, news, c, a1, c1) = stale_folder_fixture();
        f.state.borrow_mut().apply_update(UiUpdate::UnreadCountChanged { feed_id: c, unread: 1 });

        f.window.invoke_next_unread();

        assert_eq!(f.state.borrow().selected, Selection::Folder { source_id: LOCAL_SOURCE_ID, folder_id: news });
        assert!(!is_read(&f, a1), "a1 is not chosen");
        assert!(is_read(&f, c1));
    }

    #[test]
    fn next_unread_with_no_other_unread_article_stays_enabled_and_does_nothing() {
        let (mut s, a, _, ids, c1) = two_feeds_state();
        s.store.mark_read(c1).unwrap();
        s.reload_sidebar();
        let f = open_article_fixture(s);
        f.window.invoke_feed_selected(a as i32);
        open_as_unread(&f, ids[1]);
        assert!(f.window.get_next_unread_action().enabled, "a2 is unread");

        f.window.invoke_next_unread();

        assert_eq!(f.state.borrow().selected, Selection::Feed(a), "no jump");
        assert_eq!(f.state.borrow().selected_article, Some(ids[1]));
        assert!(!is_read(&f, ids[1]), "a2 is not read again");
        assert!(f.window.get_next_unread_action().enabled);
    }

    #[test]
    fn next_unread_on_the_starred_row_stays_in_the_starred_list_and_skips_the_open_article() {
        let f = starred_fixture();
        f.click_starred_row();
        assert_eq!(f.window.get_selected_article_id(), f.w.b1 as i32);
        f.window.invoke_toggle_read();
        f.state.borrow_mut().mark_read_and_update(f.w.a1);
        assert!(f.window.get_next_unread_action().enabled, "b1 is unread");

        f.window.invoke_next_unread();

        assert_eq!(f.state.borrow().selected, Selection::Starred);
        assert_eq!(f.window.get_selected_article_id(), f.w.b1 as i32);
        assert!(!is_read(&f, f.w.b1), "b1 is not read again");
    }

    #[test]
    fn a_folder_row_whose_only_unread_article_is_the_open_one_is_not_a_candidate() {
        let (mut s, a, _, ids, c1) = two_feeds_state();
        s.store.mark_read(c1).unwrap();
        s.reload_sidebar();
        let f = open_article_fixture(s);
        f.window.invoke_feed_selected(a as i32);
        open_as_unread(&f, ids[1]);

        let s = f.state.borrow();
        let unfiled = s.sidebar_row(SidebarKind::Folder, LOCAL_SOURCE_ID as i32, UNFILED_FOLDER_ID as i32).unwrap();
        assert_eq!(s.feed_model.row_data(unfiled).unwrap().unread_count, 1, "the row counts a2");
        assert_eq!(s.next_unread_row(), None);
    }

    #[test]
    fn n_and_l_never_jump_into_the_starred_row_from_a_feed() {
        let (mut s, w) = starred_state();
        s.select_feed(w.b);
        s.store.mark_all_read_feed(w.b).unwrap();
        s.reload_sidebar();
        assert!(s.feed_model.row_data(0).unwrap().unread_count > 0, "the Starred row has unread articles");

        let next = s.next_unread_row().unwrap();

        assert_ne!(next, 0, "the search wraps past the Starred row");
        assert_eq!(s.feed_model.row_data(next).unwrap().kind, SidebarKind::Folder);
        assert_ne!(s.next_unread_row_of_selection_kind(), Some(0), "L never jumps into it");
        s.select_starred();
        assert_eq!(s.next_unread_row_of_selection_kind(), None, "L never jumps out of it");
    }

    #[test]
    fn n_from_a_feed_with_no_unread_article_jumps_to_a_folder_or_feed_and_not_to_the_starred_row() {
        let f = starred_fixture();
        f.state.borrow_mut().store.mark_all_read_feed(f.w.b).unwrap();
        f.state.borrow_mut().reload_sidebar();
        f.window.invoke_feed_selected(f.w.b as i32);

        f.window.invoke_next_unread();

        let selected = f.state.borrow().selected.clone();
        assert_eq!(selected, Selection::Folder { source_id: LOCAL_SOURCE_ID, folder_id: f.w.folder });
        assert_eq!(f.window.get_selected_article_id(), f.w.a1 as i32, "the first unread article of the folder");
    }

    #[test]
    fn l_on_the_starred_row_marks_every_shown_article_read_and_selects_no_other_row_and_no_article() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();

        f.window.invoke_mark_all_read();

        assert_eq!(f.state.borrow().selected, Selection::Starred, "no other row");
        assert_eq!(f.window.get_selected_article_id(), -1, "no article");
        assert!(f.state.borrow().current_articles.iter().all(|a| a.is_read));
        assert!(f.state.borrow().selected_article.is_none());
        let s = f.state.borrow();
        let a = s.store.get_articles_for_feed(f.w.a).unwrap();
        let unread: Vec<_> = a.iter().filter(|x| !x.is_read).map(|x| x.guid.as_str()).collect();
        assert_eq!(unread, ["a2"], "an unstarred article of a feed stays unread");
        assert_eq!(shown_unread(&s, SidebarKind::Feed, f.w.a), 1, "the feed count follows");
        assert_eq!(shown_unread(&s, SidebarKind::Starred, 0), 0);
    }

    #[test]
    fn l_on_the_starred_list_also_marks_an_unstarred_row_that_the_list_still_shows() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.state.borrow_mut().open_article(f.w.a1);
        assert_eq!(f.state.borrow_mut().toggle_star(), Some(false), "a1 is unread and unstarred, and its row stays");
        assert_eq!(f.guids(), ["b1", "a1", "a3"]);

        f.window.invoke_mark_all_read();

        let stored = f.state.borrow().store.get_articles_for_feed(f.w.a).unwrap();
        assert!(stored.iter().find(|a| a.id == f.w.a1).unwrap().is_read, "the store agrees with the list");
        assert!(!stored.iter().find(|a| a.id == f.w.a2).unwrap().is_read, "an article that the list never held");
    }

    #[test]
    fn the_menu_and_the_toolbar_actions_for_the_starred_selection_follow_the_existing_disabled_rules() {
        let f = starred_fixture();

        f.window.invoke_starred_selected();

        assert!(f.window.get_mark_all_read_action().enabled);
        assert!(f.window.get_unread_filter_action().enabled);
        for (name, action) in [
            ("Remove Feed", f.window.get_remove_feed_action()),
            ("Rename Folder", f.window.get_rename_folder_action()),
            ("Remove Source", f.window.get_remove_source_action()),
            ("Refresh Feed", f.window.get_refresh_feed_action()),
        ] {
            assert!(!action.enabled, "{name}");
        }
        assert_eq!(f.window.get_refresh_feed_action().reason.as_str(), "Select a feed first.");
        assert!(f.window.get_refresh_all_action().enabled);
    }

    #[test]
    fn star_and_unstar_change_the_starred_count_at_once_when_the_article_is_unread() {
        let f = starred_fixture();
        f.window.invoke_feed_selected(f.w.a as i32);
        f.state.borrow_mut().open_article(f.w.a2);
        ui_state::refresh(&f.window, &f.state.borrow());
        assert_eq!(f.counts(), (2, 2));

        crate::ui_test::press_key(&f.window, "s");
        assert_eq!(f.counts(), (3, 3), "a2 is unread, so the count rises at once");

        crate::ui_test::press_key(&f.window, "s");
        assert_eq!(f.counts(), (2, 2), "and falls at once");
    }

    #[test]
    fn star_and_unstar_on_a_read_article_change_no_starred_count() {
        let f = starred_fixture();
        f.window.invoke_feed_selected(f.w.a as i32);
        f.state.borrow_mut().open_article(f.w.a3);
        ui_state::refresh(&f.window, &f.state.borrow());
        assert_eq!(f.counts(), (2, 2));

        crate::ui_test::press_key(&f.window, "s");
        assert_eq!(f.counts(), (2, 2), "a3 is read and starred: Unstar");

        crate::ui_test::press_key(&f.window, "s");
        assert_eq!(f.counts(), (2, 2), "Star");
    }

    #[test]
    fn a_click_or_a_key_step_that_reads_a_starred_article_lowers_the_starred_count_by_one_and_an_unstarred_article_changes_nothing() {
        let f = starred_fixture();
        f.window.invoke_feed_selected(f.w.a as i32);
        assert_eq!(f.guids(), ["a1", "a2", "a3"]);

        f.window.invoke_article_selected(f.w.a1 as i32);
        assert_eq!(f.counts(), (1, 1), "a click on a starred unread article");

        crate::ui_test::press_key(&f.window, "j");
        assert_eq!(f.window.get_selected_article_id(), f.w.a2 as i32);
        assert_eq!(f.counts(), (1, 1), "a key step onto an unstarred article");

        f.window.invoke_feed_selected(f.w.b as i32);
        crate::ui_test::press_key(&f.window, "j");
        assert_eq!(f.window.get_selected_article_id(), f.w.b2 as i32);
        assert_eq!(f.counts(), (1, 1), "b2 is not starred");
        crate::ui_test::press_key(&f.window, "j");
        assert_eq!(f.window.get_selected_article_id(), f.w.b1 as i32, "a key step onto a starred unread article");
        assert_eq!(f.counts(), (0, 0));
    }

    #[test]
    fn the_click_and_key_read_paths_move_the_starred_count_by_a_delta_and_do_not_recount() {
        let f = starred_fixture();
        f.window.invoke_feed_selected(f.w.b as i32);
        f.state.borrow_mut().move_starred_unread(-1);
        assert_eq!(f.counts(), (1, 2), "the count is one lower than the store");

        f.window.invoke_article_selected(f.w.b1 as i32);

        assert_eq!(f.counts(), (0, 1), "the old count minus one, not the full count");

        f.window.invoke_feed_selected(f.w.a as i32);
        f.state.borrow_mut().move_starred_unread(2);
        assert_eq!(f.counts(), (2, 1));
        crate::ui_test::press_key(&f.window, "j");
        assert_eq!(f.window.get_selected_article_id(), f.w.a1 as i32);
        assert_eq!(f.counts(), (1, 0), "a key step is a delta too");
    }

    #[test]
    fn mark_all_read_of_a_feed_a_folder_a_source_and_the_starred_row_each_set_the_starred_count_to_the_full_count() {
        for (name, expected) in [("feed", 1), ("folder", 1), ("source", 0), ("starred", 0)] {
            let (mut s, w) = starred_state();
            match name {
                "feed" => s.select_feed(w.a),
                "folder" => s.select_folder(LOCAL_SOURCE_ID, w.folder),
                "source" => s.select_source(LOCAL_SOURCE_ID),
                _ => s.select_starred(),
            }
            s.starred_unread = 99;

            assert!(s.mark_all_read());

            assert_eq!(s.starred_unread, expected, "{name}");
            assert_eq!(s.store.unread_count_starred().unwrap(), expected, "{name}: the store agrees");
            assert_eq!(shown_unread(&s, SidebarKind::Starred, 0), expected, "{name}: the row");
        }
    }

    #[test]
    fn a_sidebar_reload_sets_the_starred_count_to_the_full_count() {
        let (mut s, _) = starred_state();
        s.starred_unread = 99;
        s.copy_counts();
        assert_eq!(shown_unread(&s, SidebarKind::Starred, 0), 99);

        s.reload_sidebar();

        assert_eq!(s.starred_unread, 2);
        assert_eq!(shown_unread(&s, SidebarKind::Starred, 0), 2);
    }

    #[test]
    fn the_starred_count_after_each_path_equals_a_full_count_of_the_store() {
        let f = starred_fixture();
        let check = |step: &str| {
            let (shown, stored) = f.counts();
            assert_eq!(shown, stored, "{step}");
            assert_eq!(f.state.borrow().starred_unread, stored, "{step}: the field");
        };
        f.window.invoke_feed_selected(f.w.a as i32);
        check("a feed");
        f.window.invoke_article_selected(f.w.a1 as i32);
        check("a click on a starred unread article");
        crate::ui_test::press_key(&f.window, "j");
        check("a key step onto an unstarred article");
        crate::ui_test::press_key(&f.window, "s");
        check("Star on a read article");
        crate::ui_test::press_key(&f.window, "s");
        check("Unstar on a read article");
        f.window.invoke_feed_selected(f.w.b as i32);
        f.state.borrow_mut().open_article(f.w.b2);
        ui_state::refresh(&f.window, &f.state.borrow());
        crate::ui_test::press_key(&f.window, "s");
        check("Star on an unread article");
        crate::ui_test::press_key(&f.window, "s");
        check("Unstar on an unread article");
        f.window.invoke_article_selected(f.w.b1 as i32);
        check("a click on b1");
        f.window.invoke_mark_all_read();
        check("Mark All Read");
    }

    #[test]
    fn removing_a_feed_with_the_starred_row_selected_reloads_the_list_and_closes_the_article_of_that_feed_only() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.invoke_article_selected(f.w.a1 as i32);

        remove_feed_in_window(&f.state, &f.window, f.w.b as i32);

        assert_eq!(f.guids(), ["a1", "a3"], "the articles of the removed feed are gone");
        assert_eq!(f.window.get_selected_article_id(), f.w.a1 as i32, "an article of another feed stays open");
        assert_eq!(f.state.borrow().selected, Selection::Starred);
        assert_eq!(f.counts(), (0, 0));

        remove_feed_in_window(&f.state, &f.window, f.w.a as i32);

        assert!(f.guids().is_empty());
        assert_eq!(f.window.get_selected_article_id(), -1, "the article of the removed feed closes");
        assert!(!f.window.get_article_has_content());
        assert!(f.state.borrow().selected_article.is_none());
        assert_eq!(f.state.borrow().selected, Selection::Starred);
    }

    #[test]
    fn a_feed_removal_with_the_starred_row_selected_keeps_the_open_article_that_is_no_longer_starred() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.state.borrow_mut().open_article(f.w.a1);
        assert_eq!(f.state.borrow_mut().toggle_star(), Some(false));

        remove_feed_in_window(&f.state, &f.window, f.w.b as i32);

        assert_eq!(f.guids(), ["a1", "a3"], "the unstarred open article keeps its row through the reload");
    }

    #[test]
    fn the_starred_list_drops_the_cached_summary_of_an_article_it_no_longer_holds() {
        let (mut s, w) = starred_state();
        let body = |guid: &str, day| Article {
            body: Some("Some text".into()),
            published_at: Some(utc(2026, 6, day, 9, 0)),
            ..article(w.a, guid)
        };
        s.store.upsert_articles(&[body("a1", 3), body("a3", 1)]).unwrap();
        s.select_starred();
        for row in 0..s.article_model.row_count() {
            s.article_model.row_data(row);
        }
        assert_eq!(s.article_model.cached_summaries(), 2, "a1 and a3 have a text");

        s.store.set_starred(w.a1, false).unwrap();
        s.reload_articles();

        assert_eq!(guids(&s), ["b1", "a3"]);
        for row in 0..s.article_model.row_count() {
            s.article_model.row_data(row);
        }
        assert_eq!(s.article_model.cached_summaries(), 1, "the summary of a1 is gone");
    }

    #[test]
    fn a_reload_of_the_starred_list_keeps_a_read_unstarred_row_and_shows_the_read_starred_rows() {
        let (mut s, w) = starred_state();
        s.select_starred();
        s.store.set_starred(w.a1, false).unwrap();
        s.store.mark_read(w.a1).unwrap();
        s.current_articles.iter_mut().filter(|a| a.id == w.a1).for_each(|a| {
            a.is_starred = false;
            a.is_read = true;
        });
        s.store.set_starred(w.b2, true).unwrap();

        s.reload_articles();

        assert_eq!(guids(&s), ["b2", "b1", "a1", "a3"], "a1 stays, a3 still shows, and b2 is new");
        s.store.set_starred(w.a3, false).unwrap();
        s.reload_articles();
        assert_eq!(guids(&s), ["b2", "b1", "a1"], "a3 was starred when listed, so it leaves once unstarred");
    }

    fn shown_row(f: &StarredFixture, id: i64) -> ArticleItem {
        let s = f.state.borrow();
        (0..s.article_model.row_count())
            .filter_map(|row| s.article_model.row_data(row))
            .find(|r| r.id == id as i32)
            .unwrap()
    }

    fn header_count(f: &StarredFixture) -> String {
        f.state.borrow().pane_texts().list_detail
    }

    /// Unstar `id` in the Starred list, as S does on the open article, and leave it unread and not open.
    fn keep_unread_unstarred(f: &StarredFixture, id: i64) {
        let mut s = f.state.borrow_mut();
        s.open_article(id);
        assert_eq!(s.toggle_star(), Some(false));
        s.close_article();
    }

    #[test]
    fn unstar_in_the_starred_list_keeps_the_row_and_shows_it_unstarred() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.invoke_article_selected(f.w.b1 as i32);
        assert!(shown_row(&f, f.w.b1).is_starred);

        crate::ui_test::press_key(&f.window, "s");

        assert_eq!(f.guids(), ["b1", "a1", "a3"], "the row stays");
        assert!(!shown_row(&f, f.w.b1).is_starred, "and shows no star");
        assert!(!f.state.borrow().store.get_starred_articles(&[]).unwrap().iter().any(|a| a.id == f.w.b1));
    }

    #[test]
    fn the_kept_row_is_not_counted_in_the_header_or_the_starred_count() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        assert_eq!((f.counts(), header_count(&f).as_str()), ((2, 2), "2 unread"));

        keep_unread_unstarred(&f, f.w.a1);

        assert!(!shown_row(&f, f.w.a1).is_read, "the kept row is unread");
        assert_eq!(f.counts(), (1, 1), "the Starred count");
        assert_eq!(header_count(&f), "1 unread", "the header counts b1 only");
        f.state.borrow_mut().reload_sidebar();
        assert_eq!(f.counts(), (1, 1), "a full count agrees");
    }

    #[test]
    fn the_layout_header_count_is_the_unread_starred_articles_of_the_list() {
        let unread_unstarred = Article { is_starred: false, is_read: false, ..article(1, "k") };
        let unread_starred = Article { is_starred: true, is_read: false, ..article(1, "s") };
        let read_starred = Article { is_starred: true, is_read: true, ..article(1, "r") };
        let list = [unread_unstarred, unread_starred, read_starred];

        assert_eq!(list_header(&Selection::Starred, &[], &list), ("Starred".to_string(), Some(1)));
    }

    #[test]
    fn reading_the_kept_row_by_a_click_changes_no_starred_count_and_no_header_count_but_changes_the_feed_folder_source_and_total_counts() {
        let (f, _, _) = starred_two_sources();
        f.window.invoke_starred_selected();
        keep_unread_unstarred(&f, f.w.a1);
        let source = f.state.borrow().source_states[0].source.id;
        let counts = |f: &StarredFixture| {
            let s = f.state.borrow();
            (
                shown_unread(&s, SidebarKind::Feed, f.w.a),
                shown_unread(&s, SidebarKind::Folder, f.w.folder),
                shown_unread(&s, SidebarKind::Source, source),
                sidebar_total_unread(&s.source_states, &s.feed_unread),
            )
        };
        let before = counts(&f);
        let starred_before = (f.counts(), header_count(&f));

        f.window.invoke_article_selected(f.w.a1 as i32);

        assert!(shown_row(&f, f.w.a1).is_read);
        assert_eq!((f.counts(), header_count(&f)), starred_before, "no Starred count and no header count");
        let after = counts(&f);
        assert_eq!(after, (before.0 - 1, before.1 - 1, before.2 - 1, before.3 - 1), "the four counts fall by one");
    }

    #[test]
    fn n_skips_the_kept_row() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        keep_unread_unstarred(&f, f.w.a1);
        f.window.invoke_article_selected(f.w.b1 as i32);
        assert_eq!(f.counts(), (0, 0), "no starred article is unread");

        f.window.invoke_next_unread();

        assert_eq!(f.window.get_selected_article_id(), f.w.b1 as i32, "N does not select a1");
        assert!(!shown_row(&f, f.w.a1).is_read);
    }

    #[test]
    fn star_on_the_kept_row_stars_it_again_and_it_counts_again() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        keep_unread_unstarred(&f, f.w.a1);
        assert_eq!((f.counts(), header_count(&f).as_str()), ((1, 1), "1 unread"));

        f.state.borrow_mut().open_article(f.w.a1);
        assert_eq!(f.state.borrow_mut().toggle_star(), Some(true));

        assert!(shown_row(&f, f.w.a1).is_starred);
        assert_eq!((f.counts(), header_count(&f).as_str()), ((2, 2), "2 unread"));
    }

    #[test]
    fn while_the_unstarred_article_is_open_a_use_of_the_filter_keeps_its_row_and_j_and_k_step_on_from_it() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.invoke_article_selected(f.w.a1 as i32);
        crate::ui_test::press_key(&f.window, "s");

        f.window.invoke_toggle_unread_filter();
        assert_eq!(f.guids(), ["b1", "a1"], "a1 is read and open, so it keeps its row");

        crate::ui_test::press_key(&f.window, "k");
        assert_eq!(f.window.get_selected_article_id(), f.w.b1 as i32, "K steps up from a1");
        crate::ui_test::press_key(&f.window, "j");
        assert_eq!(f.window.get_selected_article_id(), f.w.a1 as i32, "J steps back onto it");
        assert_eq!(f.guids(), ["b1", "a1"]);
    }

    #[test]
    fn when_it_is_no_longer_open_the_row_leaves_at_the_next_use_of_the_filter() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.invoke_article_selected(f.w.a1 as i32);
        crate::ui_test::press_key(&f.window, "s");
        f.window.invoke_article_selected(f.w.b1 as i32);
        assert_eq!(f.guids(), ["b1", "a1", "a3"], "the row stays until then");

        f.window.invoke_toggle_unread_filter();
        assert_eq!(f.guids(), ["b1"], "a1 is not open, and a3 is read");
        assert_eq!(f.window.get_selected_article_id(), f.w.b1 as i32, "the view still shows b1");
        assert_eq!(f.state.borrow().selected_article, Some(f.w.b1));

        f.window.invoke_toggle_unread_filter();
        assert_eq!(f.guids(), ["b1", "a3"], "it does not come back");
    }

    #[test]
    fn both_leave_the_list_at_the_next_selection_of_a_sidebar_row() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.invoke_article_selected(f.w.a1 as i32);
        crate::ui_test::press_key(&f.window, "s");
        f.window.invoke_article_selected(f.w.b1 as i32);
        crate::ui_test::press_key(&f.window, "s");
        assert_eq!(f.guids(), ["b1", "a1", "a3"], "one kept row is open and one is not");

        f.window.invoke_feed_selected(f.w.a as i32);
        f.window.invoke_starred_selected();

        assert_eq!(f.guids(), ["a3"], "no kept row comes back");
    }

    #[test]
    fn the_open_article_stays_in_the_view_when_its_row_leaves() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.invoke_article_selected(f.w.a1 as i32);
        crate::ui_test::press_key(&f.window, "s");
        f.window.invoke_article_selected(f.w.b1 as i32);
        assert_eq!(f.guids(), ["b1", "a1", "a3"]);

        f.window.invoke_toggle_unread_filter();

        assert_eq!(f.guids(), ["b1"], "the kept row of a1 left");
        assert_eq!(f.window.get_selected_article_id(), f.w.b1 as i32, "the view still shows b1");
        assert_eq!(f.state.borrow().selected_article, Some(f.w.b1));

        remove_feed_in_window(&f.state, &f.window, f.w.a as i32);
        assert_eq!(f.window.get_selected_article_id(), f.w.b1 as i32, "a removal of another feed keeps it");
        assert_eq!(f.state.borrow().selected_article, Some(f.w.b1));
    }

    #[test]
    fn a_sync_keeps_the_kept_row() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        keep_unread_unstarred(&f, f.w.a1);

        articles_added(&mut f.state.borrow_mut(), f.w.a, "new");
        assert_eq!(f.guids(), ["b1", "a1", "a3"], "the list is the same, and the new article is not starred");

        f.state.borrow_mut().reload_articles();
        assert_eq!(f.guids(), ["b1", "a1", "a3"], "a reload keeps the kept row too");
    }

    #[test]
    fn a_feed_removal_removes_the_kept_row_only_when_the_article_belongs_to_the_feed() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        keep_unread_unstarred(&f, f.w.a1);

        remove_feed_in_window(&f.state, &f.window, f.w.b as i32);
        assert_eq!(f.guids(), ["a1", "a3"], "the feed of b1 goes, and a1 stays");

        remove_feed_in_window(&f.state, &f.window, f.w.a as i32);
        assert!(f.guids().is_empty(), "the feed of a1 goes, and so does its row");
    }

    #[test]
    fn a_source_removal_removes_the_kept_row_only_when_the_article_belongs_to_the_source() {
        let (f, second, c1) = starred_two_sources();
        f.window.invoke_starred_selected();
        keep_unread_unstarred(&f, f.w.a1);
        keep_unread_unstarred(&f, c1);
        assert_eq!(f.guids(), ["c1", "b1", "a1", "a3"]);

        remove_source_in_window(&f.state, &f.window, second as i32);

        assert_eq!(f.guids(), ["b1", "a1", "a3"], "c1 goes with its source, and a1 stays");
    }

    #[test]
    fn mark_all_read_on_the_starred_list_marks_the_kept_row_too_and_no_row_keeps_the_unread_look() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        keep_unread_unstarred(&f, f.w.a1);
        assert!(!shown_row(&f, f.w.a1).is_read);

        f.window.invoke_mark_all_read();

        for id in [f.w.b1, f.w.a1, f.w.a3] {
            assert!(shown_row(&f, id).is_read, "row {id}");
        }
        let stored = f.state.borrow().store.get_articles_for_feed(f.w.a).unwrap();
        assert!(stored.iter().find(|a| a.id == f.w.a1).unwrap().is_read, "the store marks the kept row too");
        assert_eq!((f.counts(), header_count(&f).as_str()), ((0, 0), "0 unread"));
    }

    #[test]
    fn the_unread_filter_with_a_kept_unread_row_keeps_it_through_the_same_rules() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.invoke_toggle_unread_filter();
        keep_unread_unstarred(&f, f.w.a1);
        assert_eq!(f.guids(), ["b1", "a1"]);

        remove_feed_in_window(&f.state, &f.window, f.w.b as i32);
        assert_eq!(f.guids(), ["a1"], "a reload keeps the unread row");

        f.window.invoke_toggle_unread_filter();
        f.window.invoke_toggle_unread_filter();
        assert!(f.guids().is_empty(), "a use of the filter drops it, as it is not open");
    }

    #[test]
    fn the_starred_count_stops_at_zero_and_the_row_hides_it() {
        let (mut s, _) = starred_state();
        s.starred_unread = 0;
        s.copy_counts();

        s.move_starred_unread(-1);

        assert_eq!(s.starred_unread, 0);
        assert_eq!(shown_unread(&s, SidebarKind::Starred, 0), 0);
    }

    /// The fixture with a second source that holds a starred unread article.
    fn starred_two_sources() -> (StarredFixture, i64, i64) {
        let (mut s, w) = starred_state();
        let second = second_source(&s);
        let c = s.store.insert_feed_in_source("https://c.example/feed", None, second).unwrap();
        s.store.upsert_articles(&[Article { published_at: Some(utc(2026, 6, 6, 9, 0)), ..article(c, "c1") }]).unwrap();
        s.store.set_starred(stored_id(&s, c, "c1"), true).unwrap();
        s.reload_sidebar();
        let c1 = stored_id(&s, c, "c1");
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        connect_navigate_article(&window, &state);
        connect_mark_all_read(&window, &state);
        connect_toggle_star(&window, &state);
        connect_toggle_read(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        (StarredFixture { state, window, w }, second, c1)
    }

    #[test]
    fn removing_a_source_with_the_starred_row_selected_keeps_the_selection_and_selected_starred_true_and_closes_the_article_of_that_source_only() {
        let (f, second, _) = starred_two_sources();
        f.window.invoke_starred_selected();
        assert_eq!(f.guids(), ["c1", "b1", "a1", "a3"]);
        f.window.invoke_article_selected(f.w.a1 as i32);

        remove_source_in_window(&f.state, &f.window, second as i32);

        assert_eq!(f.state.borrow().selected, Selection::Starred, "the selection stays");
        assert!(f.window.get_selected_starred());
        assert_eq!(saved(&f.state.borrow(), "selected_starred").as_deref(), Some("true"));
        assert_eq!(f.guids(), ["b1", "a1", "a3"], "the list reloads without the articles of that source");
        assert_eq!(f.window.get_selected_article_id(), f.w.a1 as i32, "an article of another source stays open");
        assert_eq!(f.counts(), (1, 1));

        let (f, second, c1) = starred_two_sources();
        f.window.invoke_starred_selected();
        f.window.invoke_article_selected(c1 as i32);

        remove_source_in_window(&f.state, &f.window, second as i32);

        assert_eq!(f.window.get_selected_article_id(), -1, "the article of the removed source closes");
        assert!(!f.window.get_article_has_content());
        assert!(f.state.borrow().selected_article.is_none());
        assert_eq!(f.state.borrow().selected, Selection::Starred);
        assert!(f.window.get_selected_starred());
        assert!(!f.window.get_article_starred(), "the star state is reset");
    }

    #[test]
    fn a_sync_that_adds_articles_does_not_reload_the_starred_list() {
        let (mut s, w) = starred_state();
        s.select_starred();
        assert_eq!(guids(&s), ["b1", "a1", "a3"]);
        s.store.set_starred(w.a1, false).unwrap();

        s.apply_update(UiUpdate::ArticlesAdded { feed_id: w.a, articles: Vec::new() });

        assert_eq!(guids(&s), ["b1", "a1", "a3"], "the list is as it was");

        s.select_feed(w.a);
        s.store.set_starred(w.a2, true).unwrap();
        s.apply_update(UiUpdate::ArticlesAdded { feed_id: w.a, articles: Vec::new() });
        assert!(s.current_articles.iter().any(|a| a.id == w.a2 && a.is_starred), "a feed list does reload");
    }

    #[test]
    fn selecting_the_starred_row_saves_selected_starred_true_clears_the_other_keys_and_the_saved_article() {
        let mut s = test_state();
        s.select_feed(5);
        s.store.session_save("selected_article_id", "9").unwrap();

        s.select_starred();

        assert_eq!(saved_keys(&s), ["-1", "-2", "-1", "-1", "-1", "true"]);
    }

    #[test]
    fn selecting_any_other_row_saves_selected_starred_false() {
        let mut s = test_state();
        let selects: [fn(&mut AppState); 3] = [
            |s| s.select_feed(5),
            |s| s.select_folder(1, 3),
            |s| s.select_source(1),
        ];
        for select in selects {
            s.select_starred();
            assert_eq!(saved(&s, "selected_starred").as_deref(), Some("true"));

            select(&mut s);

            assert_eq!(saved(&s, "selected_starred").as_deref(), Some("false"));
        }
    }

    #[test]
    fn a_missing_or_invalid_selected_starred_means_false() {
        let s = test_state();
        assert!(!SavedSelection::load(&s.store).unwrap().starred, "missing");
        for (value, expected) in [("true", true), ("false", false), ("yes", false), ("TRUE", false), ("", false), ("1", false)] {
            s.store.session_save("selected_starred", value).unwrap();
            assert_eq!(SavedSelection::load(&s.store).unwrap().starred, expected, "{value:?}");
        }
    }

    #[test]
    fn restore_selects_the_starred_row_and_no_article() {
        let f = starred_fixture();
        let saved = SavedSelection { starred: true, article: f.w.a1 as i32, ..SavedSelection::NONE };

        restore_saved_selection(&f.state, &f.window, &saved);

        assert_eq!(f.state.borrow().selected, Selection::Starred);
        assert!(f.window.get_selected_starred());
        assert_eq!(f.window.get_selected_article_id(), -1, "no article");
        assert!(f.state.borrow().selected_article.is_none());
        assert_eq!(f.guids(), ["b1", "a1", "a3"], "the list shows");
        assert_eq!(f.counts(), (2, 2), "nothing was read");
    }

    // ── Mark as Unread ──

    /// A window and a state with one feed of three dated articles, newest first: g2, g1, g0.
    /// The feed is selected, and the keys and callbacks of the list are connected.
    fn read_fixture() -> (Rc<RefCell<AppState>>, AppWindow, i64) {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let dated = |guid: &str, day| Article { published_at: Some(utc(2026, 6, day, 9, 0)), ..article(feed, guid) };
        s.store.upsert_articles(&[dated("g0", 1), dated("g1", 2), dated("g2", 3)]).unwrap();
        s.reload_sidebar();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        connect_navigate_article(&window, &state);
        connect_mark_all_read(&window, &state);
        connect_toggle_star(&window, &state);
        connect_toggle_read(&window, &state);
        window.invoke_feed_selected(feed as i32);
        crate::ui_test::show(&window);
        (state, window, feed)
    }

    fn open_guid(state: &Rc<RefCell<AppState>>, window: &AppWindow, guid: &str) {
        let id = article_id(&state.borrow(), guid);
        window.invoke_article_selected(id);
    }

    fn read_flags(s: &AppState, feed: i64) -> Vec<(String, bool)> {
        let mut all = s.store.get_articles_for_feed(feed).unwrap();
        all.sort_by(|a, b| a.guid.cmp(&b.guid));
        all.into_iter().map(|a| (a.guid, a.is_read)).collect()
    }

    fn row_is_read(s: &AppState, guid: &str) -> bool {
        let id = s.current_articles.iter().find(|a| a.guid == guid).unwrap().id as i32;
        (0..s.article_model.row_count()).filter_map(|r| s.article_model.row_data(r)).find(|r| r.id == id).unwrap().is_read
    }

    #[test]
    fn u_marks_the_open_article_unread_and_u_again_marks_it_read_and_both_are_saved() {
        let (state, window, feed) = read_fixture();
        let id = article_id(&state.borrow(), "g1");
        window.invoke_article_selected(id);
        assert!(window.get_mark_unread_action().enabled);
        assert!(window.get_article_is_read(), "opening read it");

        crate::ui_test::press_key(&window, "u");

        assert!(!window.get_article_is_read());
        assert_eq!(
            read_flags(&state.borrow(), feed),
            [("g0".to_string(), false), ("g1".to_string(), false), ("g2".to_string(), false)],
            "saved as unread, and the others are untouched"
        );
        assert!(!state.borrow().current_articles.iter().find(|a| a.guid == "g1").unwrap().is_read);

        crate::ui_test::press_key(&window, "u");

        assert!(window.get_article_is_read());
        assert_eq!(read_flags(&state.borrow(), feed)[1], ("g1".to_string(), true));
    }

    #[test]
    fn the_article_stays_open_and_the_view_does_not_change() {
        let (state, window, _) = read_fixture();
        let id = article_id(&state.borrow(), "g1");
        window.invoke_article_selected(id);
        window.set_focused_panel(1);
        let before = (
            window.get_selected_article_id(),
            window.get_article_title(),
            window.get_article_published_at(),
            window.get_article_has_content(),
            state.borrow().store.session_load("selected_article_id").unwrap(),
        );

        crate::ui_test::press_key(&window, "u");

        let after = (
            window.get_selected_article_id(),
            window.get_article_title(),
            window.get_article_published_at(),
            window.get_article_has_content(),
            state.borrow().store.session_load("selected_article_id").unwrap(),
        );
        assert_eq!(before, after);
        assert_eq!(state.borrow().selected_article, Some(id as i64));
        assert_eq!(window.get_focused_panel(), 1);
    }

    #[test]
    fn the_row_gets_the_unread_look_and_the_read_look() {
        let (state, window, _) = read_fixture();
        let id = article_id(&state.borrow(), "g1");
        window.invoke_article_selected(id);
        assert!(row_is_read(&state.borrow(), "g1"));

        crate::ui_test::press_key(&window, "u");
        assert!(!row_is_read(&state.borrow(), "g1"), "the unread look");
        assert!(!row_is_read(&state.borrow(), "g2"), "g2 was never read");

        crate::ui_test::press_key(&window, "u");
        assert!(row_is_read(&state.borrow(), "g1"), "the read look");
    }

    #[test]
    fn every_count_changes_at_once_feed_folder_source_total_and_the_starred_row_when_starred() {
        let (f, _, _) = starred_two_sources();
        let source = f.state.borrow().source_states[0].source.id;
        let counts = |f: &StarredFixture| {
            let s = f.state.borrow();
            (
                shown_unread(&s, SidebarKind::Feed, f.w.a),
                shown_unread(&s, SidebarKind::Folder, f.w.folder),
                shown_unread(&s, SidebarKind::Source, source),
                sidebar_total_unread(&s.source_states, &s.feed_unread),
                f.counts().0,
            )
        };
        f.window.invoke_feed_selected(f.w.a as i32);
        f.window.invoke_article_selected(f.w.a1 as i32);
        let read = counts(&f);

        crate::ui_test::press_key(&f.window, "u");

        let unread = counts(&f);
        assert_eq!(unread, (read.0 + 1, read.1 + 1, read.2 + 1, read.3 + 1, read.4 + 1));
        f.state.borrow_mut().reload_sidebar();
        assert_eq!(counts(&f), unread, "a full count from the store agrees");

        crate::ui_test::press_key(&f.window, "u");

        assert_eq!(counts(&f), read);
    }

    #[test]
    fn u_on_a_starred_article_moves_the_starred_count_by_one_and_on_an_unstarred_article_not_at_all() {
        let f = starred_fixture();
        f.window.invoke_feed_selected(f.w.a as i32);
        assert_eq!(f.counts(), (2, 2));
        f.window.invoke_article_selected(f.w.a1 as i32);
        assert_eq!(f.counts(), (1, 1), "a1 is starred and now read");

        crate::ui_test::press_key(&f.window, "u");
        assert_eq!(f.counts(), (2, 2), "a starred article moves it by one");
        crate::ui_test::press_key(&f.window, "u");
        assert_eq!(f.counts(), (1, 1));

        f.window.invoke_article_selected(f.w.a2 as i32);
        crate::ui_test::press_key(&f.window, "u");
        assert_eq!(f.counts(), (1, 1), "an unstarred article does not");
        assert!(!shown_row(&f, f.w.a2).is_read);
    }

    #[test]
    fn u_on_the_kept_unstarred_row_changes_no_starred_count_and_no_header_count_but_changes_the_feed_folder_source_and_total_counts() {
        let (f, _, _) = starred_two_sources();
        f.window.invoke_starred_selected();
        f.window.invoke_article_selected(f.w.a1 as i32);
        crate::ui_test::press_key(&f.window, "s");
        assert!(!shown_row(&f, f.w.a1).is_starred, "a1 is the kept row, and it is read");
        let source = f.state.borrow().source_states[0].source.id;
        let counts = |f: &StarredFixture| {
            let s = f.state.borrow();
            (
                shown_unread(&s, SidebarKind::Feed, f.w.a),
                shown_unread(&s, SidebarKind::Folder, f.w.folder),
                shown_unread(&s, SidebarKind::Source, source),
                sidebar_total_unread(&s.source_states, &s.feed_unread),
            )
        };
        let before = counts(&f);
        let starred_before = (f.counts(), header_count(&f));

        crate::ui_test::press_key(&f.window, "u");

        assert!(!shown_row(&f, f.w.a1).is_read);
        assert_eq!((f.counts(), header_count(&f)), starred_before, "no Starred count and no header count");
        let after = counts(&f);
        assert_eq!(after, (before.0 + 1, before.1 + 1, before.2 + 1, before.3 + 1), "the four counts rise by one");
    }

    #[test]
    fn the_header_count_and_the_selected_row_count_follow_the_open_article() {
        let f = starred_fixture();
        f.window.invoke_feed_selected(f.w.a as i32);
        f.window.invoke_article_selected(f.w.a1 as i32);
        let both = |f: &StarredFixture| {
            (header_count(f), format!("{} unread", shown_unread(&f.state.borrow(), SidebarKind::Feed, f.w.a)))
        };
        assert_eq!(both(&f), ("1 unread".to_string(), "1 unread".to_string()));

        crate::ui_test::press_key(&f.window, "u");

        assert_eq!(both(&f), ("2 unread".to_string(), "2 unread".to_string()));

        crate::ui_test::press_key(&f.window, "u");

        assert_eq!(both(&f), ("1 unread".to_string(), "1 unread".to_string()));
    }

    #[test]
    fn an_article_set_unread_stays_unread_while_open_and_when_another_article_opens() {
        let (state, window, _) = read_fixture();
        let g1 = article_id(&state.borrow(), "g1");
        window.invoke_article_selected(g1);
        crate::ui_test::press_key(&window, "u");
        assert!(!row_is_read(&state.borrow(), "g1"), "open and unread");

        state.borrow_mut().reload_articles();
        assert!(!row_is_read(&state.borrow(), "g1"), "a reload does not read it");

        open_guid(&state, &window, "g0");

        assert!(!row_is_read(&state.borrow(), "g1"), "another article opens");
        assert!(row_is_read(&state.borrow(), "g0"));
    }

    #[test]
    fn a_click_on_its_own_row_a_key_step_from_another_row_onto_it_and_mark_all_read_mark_it_read() {
        let (state, window, _) = read_fixture();
        let g1 = article_id(&state.borrow(), "g1");

        window.invoke_article_selected(g1);
        crate::ui_test::press_key(&window, "u");
        window.invoke_article_selected(g1);
        assert!(row_is_read(&state.borrow(), "g1"), "a click on its own row");

        crate::ui_test::press_key(&window, "u");
        crate::ui_test::press_key(&window, "j");
        assert_eq!(window.get_selected_article_id(), article_id(&state.borrow(), "g0"));
        assert!(!row_is_read(&state.borrow(), "g1"), "a step off it leaves it unread");
        crate::ui_test::press_key(&window, "k");
        assert_eq!(window.get_selected_article_id(), g1);
        assert!(row_is_read(&state.borrow(), "g1"), "a key step from another row onto it");

        crate::ui_test::press_key(&window, "u");
        assert!(!row_is_read(&state.borrow(), "g1"));
        window.invoke_mark_all_read();
        assert!(row_is_read(&state.borrow(), "g1"), "Mark All Read");
        assert!(window.get_article_is_read());
    }

    #[test]
    fn mark_all_read_on_the_starred_row_marks_the_open_article_read_and_selects_no_article() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.invoke_article_selected(f.w.b1 as i32);
        crate::ui_test::press_key(&f.window, "u");
        assert!(!shown_row(&f, f.w.b1).is_read);

        f.window.invoke_mark_all_read();

        assert!(shown_row(&f, f.w.b1).is_read, "the open article is read");
        assert_eq!(f.window.get_selected_article_id(), f.w.b1 as i32, "no other article opens");
        assert_eq!(f.state.borrow().selected_article, Some(f.w.b1));
        assert!(f.window.get_article_is_read());
        assert_eq!(f.counts(), (0, 0));
    }

    /// Restore the saved article a2, stored as read or unread, in its feed or in its folder.
    fn restored(read: bool, unread_only_selection: bool) -> (StarredFixture, i64) {
        let f = starred_fixture();
        let id = f.w.a2;
        if read {
            f.state.borrow().store.mark_read(id).unwrap();
        }
        let saved = if unread_only_selection {
            SavedSelection { folder: f.w.folder as i32, folder_source: LOCAL_SOURCE_ID as i32, article: id as i32, ..SavedSelection::NONE }
        } else {
            SavedSelection { feed: f.w.a as i32, article: id as i32, ..SavedSelection::NONE }
        };
        restore_saved_selection(&f.state, &f.window, &saved);
        (f, id)
    }

    #[test]
    fn restore_opens_the_saved_article_and_leaves_its_read_state_as_saved() {
        for read in [true, false] {
            let (f, id) = restored(read, false);

            assert_eq!(f.state.borrow().selected_article, Some(id), "read: {read}");
            assert_eq!(f.window.get_selected_article_id(), id as i32);
            assert_eq!(shown_row(&f, id).is_read, read, "the row, read: {read}");
            assert_eq!(f.window.get_article_is_read(), read);
            let stored = f.state.borrow().store.get_articles_for_feed(f.w.a).unwrap();
            assert_eq!(stored.iter().find(|a| a.id == id).unwrap().is_read, read, "the store, read: {read}");
        }
    }

    #[test]
    fn restore_keeps_the_saved_read_article_in_a_filtered_list() {
        let (f, id) = restored(true, true);

        assert!(f.state.borrow().unread_only, "a folder hides read articles");
        assert!(f.state.borrow().current_articles.iter().any(|a| a.id == id), "the kept read article stays");
        assert_eq!(f.window.get_selected_article_id(), id as i32);
        assert!(!f.state.borrow().current_articles.iter().any(|a| a.id == f.w.a3), "a3 is read and not kept");
    }

    #[test]
    fn article_is_read_and_the_title_reset_on_every_close_path() {
        let read_open = |state: &Rc<RefCell<AppState>>, window: &AppWindow, guid: &str| {
            let id = article_id(&state.borrow(), guid);
            select_article_in_window(state, window, id, OpenMark::Read);
            assert!(window.get_article_is_read(), "{guid} is open and read");
            assert!(window.get_mark_unread_action().enabled);
        };
        let closed = |window: &AppWindow, path: &str| {
            assert!(!window.get_article_is_read(), "{path}");
            assert!(!window.get_mark_unread_action().enabled, "{path}");
        };

        let (state, window, feed) = read_fixture();
        read_open(&state, &window, "g1");
        window.invoke_feed_selected(feed as i32);
        closed(&window, "a sidebar selection");

        let state = Rc::new(RefCell::new(test_state()));
        let (local_feed, _) = two_unfiled_sources(&mut state.borrow_mut());
        state.borrow_mut().select_folder(1, UNFILED_FOLDER_ID);
        let window = crate::ui_test::new_window();
        crate::ui_test::show(&window);
        read_open(&state, &window, "a1");
        remove_feed_in_window(&state, &window, local_feed as i32);
        closed(&window, "remove_feed_in_window");

        let state = Rc::new(RefCell::new(test_state()));
        two_unfiled_sources(&mut state.borrow_mut());
        let second = source_ids(&state.borrow())[1];
        state.borrow_mut().select_source(second);
        let window = crate::ui_test::new_window();
        crate::ui_test::show(&window);
        read_open(&state, &window, "b1");
        remove_source_in_window(&state, &window, second as i32);
        closed(&window, "remove_source_in_window");

        let f = starred_fixture();
        f.window.invoke_starred_selected();
        read_open(&f.state, &f.window, "a1");
        f.window.invoke_starred_selected();
        closed(&f.window, "a selection of the Starred row");

        read_open(&f.state, &f.window, "b1");
        remove_feed_in_window(&f.state, &f.window, f.w.b as i32);
        closed(&f.window, "remove_feed_in_window, Starred row");

        let (state, window, _) = read_fixture();
        read_open(&state, &window, "g1");
        state.borrow_mut().clear_selection();
        ui_state::refresh(&window, &state.borrow());
        closed(&window, "clear_selection");
    }

    // ── A step that cannot move ──

    #[test]
    fn j_k_up_and_down_on_the_first_or_the_last_row_of_the_list_select_nothing_again_and_leave_an_unread_open_article_unread() {
        use slint::platform::Key;
        let (state, window, _) = read_fixture();
        window.set_focused_panel(1);
        for (guid, letter, arrow) in [("g2", "k", Key::UpArrow), ("g0", "j", Key::DownArrow)] {
            open_guid(&state, &window, guid);
            crate::ui_test::press_key(&window, "u");
            for key in [slint::SharedString::from(letter), arrow.into()] {
                crate::ui_test::press_key(&window, key.clone());
                assert!(!row_is_read(&state.borrow(), guid), "{guid} stays unread after {key:?}");
                assert_eq!(window.get_selected_article_id(), article_id(&state.borrow(), guid));
            }
        }
    }

    #[test]
    fn the_same_steps_in_the_article_view_change_nothing() {
        let (state, window, _) = read_fixture();
        window.set_focused_panel(2);
        for (guid, key) in [("g2", "k"), ("g0", "j")] {
            open_guid(&state, &window, guid);
            crate::ui_test::press_key(&window, "u");
            window.set_focused_panel(2);

            crate::ui_test::press_key(&window, key);

            assert!(!row_is_read(&state.borrow(), guid), "{guid}");
            assert_eq!(window.get_selected_article_id(), article_id(&state.borrow(), guid));
            assert_eq!(window.get_focused_panel(), 2);
        }
    }

    #[test]
    fn a_step_that_cannot_move_marks_no_article_read_and_keeps_the_kept_rows() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.invoke_article_selected(f.w.a1 as i32);
        crate::ui_test::press_key(&f.window, "s");
        f.window.invoke_toggle_unread_filter();
        crate::ui_test::press_key(&f.window, "u");
        let before = (f.guids(), f.counts());
        assert_eq!(before.0, ["b1", "a1"], "a1 is the kept unstarred row, last and open");

        crate::ui_test::press_key(&f.window, "j");

        assert_eq!((f.guids(), f.counts()), before, "the list and the counts stay");
        assert!(!shown_row(&f, f.w.a1).is_read);

        let (state, window, _) = read_fixture();
        open_guid(&state, &window, "g2");
        window.invoke_toggle_unread_filter();
        open_guid(&state, &window, "g1");
        let list = ["g2", "g1", "g0"].map(String::from);
        assert_eq!(guids(&state.borrow()), list, "the read g2 and g1 are kept");
        open_guid(&state, &window, "g2");
        crate::ui_test::press_key(&window, "u");

        crate::ui_test::press_key(&window, "k");

        assert_eq!(guids(&state.borrow()), list, "the kept read row stays");
        assert!(row_is_read(&state.borrow(), "g1"));
        assert!(!row_is_read(&state.borrow(), "g2"));
    }

    // ── A sidebar step that cannot move ──

    struct StepFixture {
        state: Rc<RefCell<AppState>>,
        window: AppWindow,
        feed: i64,
        last_feed: i64,
    }

    /// Three sources.
    /// The first has the folder "News" with a feed, the second has a feed, and the third has no feed.
    /// The sidebar rows are Starred, source 1, News, its feed, source 2, Unfiled, its feed and source 3.
    fn step_fixture() -> StepFixture {
        let mut s = test_state();
        let second = second_source(&s);
        s.store.insert_source(SourceKind::Local, "Third").unwrap();
        let folder = s.store.insert_folder("News").unwrap();
        let feed = s.store.insert_feed("https://a.example/feed", Some(folder)).unwrap();
        let last_feed = s.store.insert_feed_in_source("https://b.example/feed", None, second).unwrap();
        s.store.upsert_articles(&[article(feed, "a1"), article(feed, "a2")]).unwrap();
        s.store.upsert_articles(&[article(last_feed, "b1"), article(last_feed, "b2")]).unwrap();
        s.store.set_starred(stored_id(&s, feed, "a1"), true).unwrap();
        s.reload_sidebar();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        StepFixture { state, window, feed, last_feed }
    }

    impl StepFixture {
        /// Opens the first article of the shown list, and adds an article that only a reload shows.
        fn open_first_and_add_one(&self, feed: i64) -> (i32, Vec<String>) {
            let open = self.state.borrow().current_articles[0].id as i32;
            self.window.invoke_article_selected(open);
            let s = self.state.borrow_mut();
            s.store.upsert_articles(&[article(feed, "added")]).unwrap();
            s.store.set_starred(stored_id(&s, feed, "added"), true).unwrap();
            let before = guids(&s);
            (open, before)
        }

        fn press(&self, key: impl Into<slint::SharedString>) {
            self.window.set_focused_panel(0);
            crate::ui_test::press_key(&self.window, key);
        }

        fn assert_nothing_changed(&self, open: i32, list: &[String], selected: &Selection) {
            assert_eq!(self.window.get_selected_article_id(), open, "the article stays open");
            assert_eq!(guids(&self.state.borrow()), list, "the list does not load again");
            assert_eq!(&self.state.borrow().selected, selected, "the selection stays");
        }
    }

    #[test]
    fn in_the_sidebar_up_on_the_starred_row_and_down_on_the_last_row_do_not_select_reload_or_close_the_open_article() {
        use slint::platform::Key;
        let f = step_fixture();
        f.window.invoke_starred_selected();
        let (open, list) = f.open_first_and_add_one(f.feed);

        f.press(Key::UpArrow);
        f.press("k");

        f.assert_nothing_changed(open, &list, &Selection::Starred);
    }

    #[test]
    fn in_a_one_source_sidebar_down_on_the_last_row_does_nothing() {
        use slint::platform::Key;
        let (s, w) = starred_state();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        let last = {
            let s = state.borrow();
            let item = s.feed_model.row_data(s.feed_model.row_count() - 1).unwrap();
            assert_eq!(item.kind, SidebarKind::Feed);
            item
        };
        window.invoke_feed_selected(last.id);
        let open = state.borrow().current_articles[0].id as i32;
        window.invoke_article_selected(open);
        let selected = state.borrow().selected.clone();
        let list = guids(&state.borrow());
        state.borrow().store.upsert_articles(&[article(w.b, "added")]).unwrap();
        window.set_focused_panel(0);

        crate::ui_test::press_key(&window, Key::DownArrow);
        crate::ui_test::press_key(&window, "j");

        assert_eq!(window.get_selected_article_id(), open);
        assert_eq!(guids(&state.borrow()), list);
        assert_eq!(state.borrow().selected, selected);
    }

    #[test]
    fn a_sidebar_step_that_skips_source_rows_and_ends_on_a_source_row_at_the_end_selects_nothing_and_changes_nothing() {
        use slint::platform::Key;
        let f = step_fixture();
        f.window.invoke_feed_selected(f.last_feed as i32);
        let (open, list) = f.open_first_and_add_one(f.last_feed);
        let selected = f.state.borrow().selected.clone();

        f.press(Key::DownArrow);
        f.press("j");

        f.assert_nothing_changed(open, &list, &selected);
        assert_eq!(saved(&f.state.borrow(), "selected_article_id"), Some(open.to_string()));
    }

    #[test]
    fn a_sidebar_skip_never_turns_back_onto_the_selected_row() {
        let f = step_fixture();
        f.window.invoke_feed_selected(f.last_feed as i32);
        let s = f.state.borrow();
        let selected = s.selected_row().unwrap();

        let target = s.sidebar_step_target(1).unwrap();

        assert_eq!(target.kind, SidebarKind::Source);
        assert_eq!(s.sidebar_row(target.kind, target.source_id, target.id), Some(selected + 1));
        let up = s.sidebar_step_target(-1).unwrap();
        assert_eq!(s.sidebar_row(up.kind, up.source_id, up.id), Some(selected - 1), "up moves to the row above");
    }

    #[test]
    fn a_click_on_the_selected_sidebar_row_still_loads_the_list_again() {
        let f = step_fixture();
        f.window.invoke_starred_selected();
        let before = guids(&f.state.borrow());
        {
            let s = f.state.borrow_mut();
            s.store.upsert_articles(&[article(f.feed, "added")]).unwrap();
            s.store.set_starred(stored_id(&s, f.feed, "added"), true).unwrap();
        }

        let areas = i_slint_backend_testing::ElementQuery::from_root(&f.window)
            .match_id("FeedList::main-area")
            .find_all();
        crate::ui_test::click(&areas[0]);

        let after = guids(&f.state.borrow());
        assert_eq!(after.len(), before.len() + 1, "{before:?} then {after:?}");
        assert!(after.contains(&"added".to_string()));
    }

    #[test]
    fn a_sidebar_step_that_moves_still_selects_the_row_and_shows_its_list() {
        use slint::platform::Key;
        let f = step_fixture();
        f.window.invoke_starred_selected();
        let open = f.state.borrow().current_articles[0].id as i32;
        f.window.invoke_article_selected(open);

        f.press(Key::DownArrow);

        let s = f.state.borrow();
        assert_eq!(s.selected_row(), Some(2), "the folder row, past the source row");
        assert!(matches!(s.selected, Selection::Folder { .. }));
        assert_eq!(guids(&s), ["a2"], "the list shows unread articles only");
        drop(s);
        assert_eq!(f.window.get_selected_article_id(), -1, "the selection closed the article");

        f.press("k");

        assert_eq!(f.state.borrow().selected, Selection::Starred);
    }

    // ── Focus when the article closes ──

    /// A window with an article open, and the body text clicked so that it has the keyboard focus.
    fn focus_fixture(select: impl Fn(&MoveWorld) -> Selection) -> (MenuFixture, MoveWorld) {
        let mut s = test_state();
        let w = move_world(&mut s);
        let f = context_fixture(s);
        connect_selection(&f.window, &f.state);
        f.window.set_article_items(ModelRc::from(f.state.borrow().article_model.clone()));
        match select(&w) {
            Selection::Feed(id) => f.window.invoke_feed_selected(id as i32),
            Selection::Folder { source_id, folder_id } => {
                f.window.invoke_folder_selected(source_id as i32, folder_id as i32)
            }
            other => panic!("{other:?}"),
        }
        let first = f.state.borrow().current_articles[0].id as i32;
        f.window.invoke_article_selected(first);
        assert!(f.window.get_article_has_content());
        f.window.set_article_body(rich_text::article_body("A paragraph of the body text."));
        crate::ui_test::click_body_text(&f.window);
        (f, w)
    }

    fn j_steps_after(f: &MenuFixture) -> u32 {
        assert!(!f.window.get_article_has_content(), "the article closed");
        let steps = crate::ui_test::count_steps(&f.window);
        crate::ui_test::press_key(&f.window, "j");
        steps.get()
    }

    #[test]
    fn j_steps_after_a_feed_removal_closes_the_article_with_the_body_text_focused() {
        let (f, w) = focus_fixture(|w| Selection::Feed(w.a));

        remove_feed_in_window(&f.state, &f.window, w.a as i32);

        assert_eq!(j_steps_after(&f), 1);
    }

    #[test]
    fn j_steps_after_a_feed_move_closes_the_article_with_the_body_text_focused() {
        let (f, w) = focus_fixture(|w| Selection::Folder { source_id: 1, folder_id: w.news });
        let open_feed = {
            let s = f.state.borrow();
            s.current_articles.iter().find(|a| Some(a.id) == s.selected_article).unwrap().feed_id
        };

        move_feed_in_window(&f.state, &f.window, open_feed as i32, w.tech as i32);

        assert_eq!(j_steps_after(&f), 1);
    }

    #[test]
    fn j_steps_after_a_cleared_selection_closes_the_article_with_the_body_text_focused() {
        let (f, w) = focus_fixture(|_| Selection::Folder { source_id: 1, folder_id: UNFILED_FOLDER_ID });

        move_feed_in_window(&f.state, &f.window, w.u as i32, w.tech as i32);

        assert_eq!(f.state.borrow().selected, Selection::None);
        assert_eq!(j_steps_after(&f), 1);
    }

    #[test]
    fn j_steps_after_the_context_menu_moves_the_feed_that_closes_the_article_with_the_body_text_focused() {
        let (f, w) = focus_fixture(|w| Selection::Folder { source_id: 1, folder_id: w.news });
        let open_feed = {
            let s = f.state.borrow();
            s.current_articles.iter().find(|a| Some(a.id) == s.selected_article).unwrap().feed_id
        };

        choose_from_context_menu(&f, open_feed, "Tech");

        assert_eq!(folder_of(&f.state.borrow(), open_feed), Some(w.tech));
        assert_eq!(j_steps_after(&f), 1);
    }

    // ── Drag and drop ──

    /// The window of a feed list over a state with two folders, and one feed outside them.
    /// The sidebar rows are Starred, News, a, b, Tech, c, Unfiled and u.
    fn drag_fixture() -> (MenuFixture, MoveWorld) {
        let mut s = test_state();
        let w = move_world(&mut s);
        let fixture = context_fixture(s);
        connect_selection(&fixture.window, &fixture.state);
        fixture.window.set_article_items(ModelRc::from(fixture.state.borrow().article_model.clone()));
        (fixture, w)
    }

    /// The point in the middle of a sidebar row, in window coordinates.
    fn row_point(window: &AppWindow, row: usize) -> (f32, f32) {
        let rows = i_slint_backend_testing::ElementQuery::from_root(window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
            .find_all();
        let at = rows[row].absolute_position();
        (at.x + 100.0, at.y + 16.0)
    }

    fn row_of_feed(s: &AppState, feed: i64) -> usize {
        s.sidebar_row(SidebarKind::Feed, s.feed_source_id(feed as i32).unwrap(), feed as i32).unwrap()
    }

    fn row_of_folder(s: &AppState, folder: i64) -> usize {
        s.sidebar_row(SidebarKind::Folder, 1, folder as i32).unwrap()
    }

    /// Drags the row `from` over the row `over`, and holds the button.
    fn drag_over(window: &AppWindow, from: usize, over: usize) {
        let (x, y) = row_point(window, from);
        crate::ui_test::start_drag(window, x, y);
        let (x, y) = row_point(window, over);
        crate::ui_test::pointer_move(window, x, y);
    }

    fn release_on(window: &AppWindow, row: usize) {
        let (x, y) = row_point(window, row);
        crate::ui_test::pointer_release(window, x, y);
    }

    #[test]
    fn a_left_press_a_move_past_the_threshold_and_a_release_drag_a_feed_row_onto_a_folder_row_and_run_the_drop() {
        let (f, w) = drag_fixture();
        let (from, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };

        drag_over(&f.window, from, tech);
        assert_eq!(folder_of(&f.state.borrow(), w.a), Some(w.news), "nothing moves before the release");
        release_on(&f.window, tech);

        assert_eq!(folder_of(&f.state.borrow(), w.a), Some(w.tech));
    }

    #[test]
    fn a_sync_ends_a_sidebar_drag() {
        let (f, w) = drag_fixture();
        let (from, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };
        drag_over(&f.window, from, tech);
        assert_eq!(dragged_feed(&f.window), w.a as i32);

        apply_update_to_window(&mut f.state.borrow_mut(), UiUpdate::SourceSynced, &f.window);

        assert_eq!(dragged_feed(&f.window), -1);
    }

    #[test]
    fn removing_a_folder_ends_a_sidebar_drag() {
        let (f, w) = drag_fixture();
        let (from, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };
        drag_over(&f.window, from, tech);
        assert_eq!(dragged_feed(&f.window), w.a as i32);

        remove_folder_through_dialog(&f, w.tech);

        assert_eq!(dragged_feed(&f.window), -1);
    }

    /// The feed of the row that the sidebar drag started on, or -1.
    fn dragged_feed(window: &AppWindow) -> i32 {
        let root = i_slint_backend_testing::ElementHandle::find_by_element_id(window, "FeedList::root")
            .next()
            .expect("the feed list is shown");
        root.testable_property_value("dragged-feed-id").expect("the property exists").parse().unwrap()
    }

    #[test]
    fn the_first_can_drop_sees_the_dragged_feed_id_set() {
        let (f, w) = drag_fixture();
        let (from, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };
        let (x, y) = row_point(&f.window, from);
        crate::ui_test::start_drag(&f.window, x, y);
        assert_eq!(dragged_feed(&f.window), w.a as i32, "the state is set when the drag starts");

        let (x, y) = row_point(&f.window, tech);
        crate::ui_test::pointer_move(&f.window, x, y);

        assert_eq!(crate::ui_test::cursor_name(&f.window), "BuiltIn(Default)", "the first move already accepts");
    }

    #[test]
    fn a_click_on_a_feed_row_still_selects_it_and_a_right_click_still_opens_its_menu_and_the_row_sizes_are_as_before() {
        let (f, w) = drag_fixture();
        let rows = i_slint_backend_testing::ElementQuery::from_root(&f.window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
            .find_all();
        assert_eq!(rows.len(), 8);
        for row in &rows {
            assert_eq!(row.size().height, 32.0);
        }
        let areas = i_slint_backend_testing::ElementHandle::find_by_element_id(&f.window, "FeedList::main-area")
            .collect::<Vec<_>>();
        for (area, row) in areas.iter().zip(&rows) {
            assert_eq!(area.size(), row.size(), "the touch area still covers the whole row");
        }
        let row = row_of_feed(&f.state.borrow(), w.b);

        crate::ui_test::click(&areas[row]);
        assert_eq!(f.state.borrow().selected, Selection::Feed(w.b));

        areas[row].mock_single_click(slint::platform::PointerEventButton::Right);
        crate::ui_test::menu_entry(&f.window, "Remove Feed");
        crate::ui_test::menu_entry(&f.window, "Move to Folder");
    }

    /// Where the keyboard focus is, before a drag starts.
    #[derive(Clone, Copy, Debug)]
    enum Focus {
        /// The sidebar is the focused pane, and its pane scope has the focus.
        List,
        /// The article list is the focused pane.
        OtherPane,
        /// The body text had the focus when its article closed through a feed removal.
        ClosedArticle,
    }

    fn headers(window: &AppWindow) -> Vec<i_slint_backend_testing::ElementHandle> {
        i_slint_backend_testing::ElementQuery::from_root(window).match_type_name("PaneHeader").find_all()
    }

    fn put_focus(f: &MenuFixture, w: &MoveWorld, focus: Focus) {
        let window = &f.window;
        match focus {
            Focus::List => crate::ui_test::click(&headers(window)[0]),
            Focus::OtherPane => crate::ui_test::click(&headers(window)[1]),
            Focus::ClosedArticle => {
                window.invoke_feed_selected(w.u as i32);
                let first = f.state.borrow().current_articles[0].id as i32;
                window.invoke_article_selected(first);
                window.set_article_body(rich_text::article_body("A paragraph of the body text."));
                crate::ui_test::click_body_text(window);
                remove_feed_in_window(&f.state, window, w.u as i32);
                assert!(!window.get_article_has_content());
            }
        }
    }

    /// A drag of the feed `a` onto "Tech" with Escape pressed on the way, and a release on "Tech".
    fn escape_then_release(focus: Focus) {
        let (f, w) = drag_fixture();
        put_focus(&f, &w, focus);
        let (from, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };
        let steps = crate::ui_test::count_steps(&f.window);
        crate::ui_test::press_key(&f.window, "j");
        assert_eq!(steps.get(), 1, "{focus:?}: the key scope has the focus");

        drag_over(&f.window, from, tech);
        assert_eq!(dragged_feed(&f.window), w.a as i32, "{focus:?}");
        crate::ui_test::press_key(&f.window, slint::platform::Key::Escape);

        assert_eq!(dragged_feed(&f.window), -1, "{focus:?}: Escape ends the drag");
        release_on(&f.window, tech);
        assert_eq!(folder_of(&f.state.borrow(), w.a), Some(w.news), "{focus:?}: the release moves nothing");
        assert_eq!(dragged_feed(&f.window), -1, "{focus:?}");

        drag_over(&f.window, from, tech);
        release_on(&f.window, tech);
        assert_eq!(folder_of(&f.state.borrow(), w.a), Some(w.tech), "{focus:?}: the next drag works");
    }

    #[test]
    fn escape_during_an_in_window_drag_ends_it_and_a_release_on_a_folder_moves_nothing_and_the_mark_ends() {
        for focus in [Focus::List, Focus::OtherPane, Focus::ClosedArticle] {
            escape_then_release(focus);
        }
    }

    #[test]
    fn the_pointer_over_a_refused_row_is_the_no_drop_cursor() {
        let (f, w) = drag_fixture();
        let (from, news, source_feed_row, unfiled) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.news), row_of_feed(&s, w.b), row_of_folder(&s, -1))
        };
        drag_over(&f.window, from, news);
        assert_eq!(crate::ui_test::cursor_name(&f.window), "BuiltIn(NoDrop)", "the folder that holds the feed");
        let (x, y) = row_point(&f.window, source_feed_row);
        crate::ui_test::pointer_move(&f.window, x, y);
        assert_eq!(crate::ui_test::cursor_name(&f.window), "BuiltIn(NoDrop)", "a feed row of that folder");
        let (x, y) = row_point(&f.window, unfiled);
        crate::ui_test::pointer_move(&f.window, x, y);
        assert_eq!(crate::ui_test::cursor_name(&f.window), "BuiltIn(Default)", "a folder that accepts");
    }

    #[test]
    fn a_test_can_reach_the_testing_window_with_access_testing_window_for_the_cursor_and_a_native_drag() {
        let (f, w) = drag_fixture();
        let (from, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };
        i_slint_backend_testing::access_testing_window(f.window.window(), |t| t.set_simulate_native_drag(true));
        let (x, y) = row_point(&f.window, from);
        crate::ui_test::start_drag(&f.window, x, y);
        let (tx, ty) = row_point(&f.window, tech);
        let position = slint::LogicalPosition::new(tx, ty);

        let proposed = i_slint_backend_testing::access_testing_window(f.window.window(), |t| {
            t.simulate_native_drag_move(f.window.window(), position)
        });

        assert_eq!(format!("{proposed:?}"), "Move");
        let dropped = i_slint_backend_testing::access_testing_window(f.window.window(), |t| {
            t.simulate_native_drop(f.window.window(), position)
        });
        assert_eq!(format!("{dropped:?}"), "Move");
        assert_eq!(folder_of(&f.state.borrow(), w.a), Some(w.tech));
    }

    /// A sidebar taller than its pane: Tech first, News with 40 feeds, and an empty Zed last.
    fn tall_drag_fixture() -> (MenuFixture, i64, i64, i64, i64) {
        let mut s = test_state();
        let tech = s.store.insert_folder("Tech").unwrap();
        let news = s.store.insert_folder("News").unwrap();
        let zed = s.store.insert_folder("Zed").unwrap();
        let mut first = 0;
        for n in 0..40 {
            let id = s.store.insert_feed(&format!("https://f{n}.example/feed"), Some(news)).unwrap();
            if n == 0 {
                first = id;
            }
        }
        s.reload_sidebar();
        let fixture = context_fixture(s);
        connect_selection(&fixture.window, &fixture.state);
        (fixture, first, tech, news, zed)
    }

    fn scroll_list(window: &AppWindow, delta_y: f32) {
        let (x, y) = row_point(window, 3);
        window.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(x, y),
            delta_x: 0.0,
            delta_y,
        });
        i_slint_backend_testing::mock_elapsed_time(20);
    }

    /// The index of the shown sidebar row with this title.
    fn shown_sidebar_row(window: &AppWindow, title: &str) -> usize {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
            .find_all()
            .iter()
            .position(|r| r.accessible_label().is_some_and(|l| l == title))
            .unwrap_or_else(|| panic!("no shown row {title}"))
    }

    /// Starts the drag of the first News feed over "Tech", then scrolls.
    /// `far` scrolls to the end, so that the dragged row leaves the list.
    fn drag_and_scroll(far: bool) -> (MenuFixture, i64, i64, i64) {
        let (f, first, tech, _, zed) = tall_drag_fixture();
        let tech_row = row_of_folder(&f.state.borrow(), tech);
        let first_row = row_of_feed(&f.state.borrow(), first);
        drag_over(&f.window, first_row, tech_row);
        assert_eq!(dragged_feed(&f.window), first as i32);
        scroll_list(&f.window, if far { -100000.0 } else { -40.0 });
        assert_eq!(shown_row_exists(&f.window), !far, "the dragged row is hidden only by a far scroll");
        (f, first, tech, zed)
    }

    /// True while the row of the first News feed is in the list.
    /// The feed has no title, so its row shows its URL.
    fn shown_row_exists(window: &AppWindow) -> bool {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
            .find_all()
            .iter()
            .any(|r| r.accessible_label().is_some_and(|l| l.contains("f0.example")))
    }

    #[test]
    fn a_drag_goes_on_after_a_scroll_that_hides_the_dragged_row_and_a_drop_on_a_folder_moves_the_feed() {
        for far in [true, false] {
            let (f, first, tech, zed) = drag_and_scroll(far);
            let (target, expected) = if far { ("Zed", zed) } else { ("Tech", tech) };
            let row = shown_sidebar_row(&f.window, target);
            let (x, y) = row_point(&f.window, row);
            crate::ui_test::pointer_move(&f.window, x, y);
            assert_eq!(dragged_feed(&f.window), first as i32, "far: {far}: the scroll did not end the drag");

            crate::ui_test::pointer_release(&f.window, x, y);

            assert_eq!(folder_of(&f.state.borrow(), first), Some(expected), "far: {far}");
            assert_eq!(dragged_feed(&f.window), -1, "far: {far}");
        }
    }

    /// A second window, whose feed row drags plain text with no mark, as another app does.
    fn foreign_window(url: &str) -> AppWindow {
        let window = crate::ui_test::new_window();
        window.global::<crate::DragApi>().on_text_to_transfer(|text| {
            let mut transfer = slint::DataTransfer::default();
            transfer.set_plain_text(text);
            transfer
        });
        window.set_feed_items(ModelRc::new(slint::VecModel::from(vec![FeedListItem {
            kind: SidebarKind::Feed,
            id: 99,
            source_id: 1,
            title: "Foreign".into(),
            indent: 1,
            folder_id: -1,
            url: url.into(),
            ..Default::default()
        }])));
        crate::ui_test::show(&window);
        window
    }

    #[test]
    fn after_a_scroll_that_hides_the_dragged_row_and_a_release_outside_a_foreign_drop_is_refused() {
        let (f, first, _, zed) = drag_and_scroll(true);
        crate::ui_test::pointer_move(&f.window, 900.0, 300.0);
        crate::ui_test::pointer_release(&f.window, 900.0, 300.0);
        assert_eq!(dragged_feed(&f.window), first as i32, "the state is stale until the next press");
        let zed_row = shown_sidebar_row(&f.window, "Zed");
        let (zx, zy) = row_point(&f.window, zed_row);
        let position = slint::LogicalPosition::new(zx, zy);

        let other = foreign_window("https://f0.example/feed?token=1");
        i_slint_backend_testing::access_testing_window(other.window(), |t| t.set_simulate_native_drag(true));
        let (x, y) = row_point(&other, 0);
        crate::ui_test::start_drag(&other, x, y);
        let proposed = i_slint_backend_testing::access_testing_window(other.window(), |t| {
            t.simulate_native_drag_move(f.window.window(), position)
        });
        let dropped = i_slint_backend_testing::access_testing_window(other.window(), |t| {
            t.simulate_native_drop(f.window.window(), position)
        });

        assert_eq!(format!("{proposed:?}"), "None");
        assert_eq!(format!("{dropped:?}"), "None");
        assert_ne!(folder_of(&f.state.borrow(), first), Some(zed));
    }

    #[test]
    fn after_a_scroll_that_hides_the_dragged_row_and_a_release_outside_the_next_press_on_a_row_clears_the_drag_state() {
        let (f, first, tech, _) = drag_and_scroll(true);
        crate::ui_test::pointer_move(&f.window, 900.0, 300.0);
        crate::ui_test::pointer_release(&f.window, 900.0, 300.0);
        assert_eq!(dragged_feed(&f.window), first as i32, "the state is stale until the next press");
        let (x, y) = row_point(&f.window, 3);
        crate::ui_test::pointer_move(&f.window, x, y);
        assert_eq!(dragged_feed(&f.window), first as i32, "a hover is no proof");

        f.window.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {
            position: slint::LogicalPosition::new(x, y),
            button: slint::platform::PointerEventButton::Left,
        });
        assert_eq!(dragged_feed(&f.window), -1, "the press alone clears it");
        f.window.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {
            position: slint::LogicalPosition::new(x, y),
            button: slint::platform::PointerEventButton::Left,
        });
        assert!(matches!(f.state.borrow().selected, Selection::Feed(_)), "the press still selects the row");

        scroll_list(&f.window, 100000.0);
        let tech_row = shown_sidebar_row(&f.window, "Tech");
        let (x, y) = row_point(&f.window, 3);
        crate::ui_test::start_drag(&f.window, x, y);
        let (tx, ty) = row_point(&f.window, tech_row);
        crate::ui_test::pointer_move(&f.window, tx, ty);
        crate::ui_test::pointer_release(&f.window, tx, ty);
        assert_eq!(dragged_feed(&f.window), -1);
        let moved = f.state.borrow().store.get_feeds().unwrap().iter().filter(|x| x.folder_id == Some(tech)).count();
        assert_eq!(moved, 1, "a drag that starts with that press works");
    }

    #[test]
    fn a_middle_or_right_press_on_a_row_leaves_an_old_drag_state_and_a_left_press_clears_it() {
        for button in [slint::platform::PointerEventButton::Middle, slint::platform::PointerEventButton::Right] {
            let (f, first, _, _) = drag_and_scroll(true);
            crate::ui_test::pointer_move(&f.window, 900.0, 300.0);
            crate::ui_test::pointer_release(&f.window, 900.0, 300.0);
            assert_eq!(dragged_feed(&f.window), first as i32, "the state is old");
            let (x, y) = row_point(&f.window, 3);
            let position = slint::LogicalPosition::new(x, y);

            f.window.window().dispatch_event(slint::platform::WindowEvent::PointerPressed { position, button });
            f.window.window().dispatch_event(slint::platform::WindowEvent::PointerReleased { position, button });

            assert_eq!(dragged_feed(&f.window), first as i32, "{button:?} leaves the state");

            if button == slint::platform::PointerEventButton::Middle {
                f.window.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {
                    position,
                    button: slint::platform::PointerEventButton::Left,
                });
                assert_eq!(dragged_feed(&f.window), -1, "a left press then clears the state");
            }
        }
    }

    #[test]
    fn escape_after_a_scroll_that_hides_the_dragged_row_ends_the_drag_and_a_release_on_a_folder_moves_nothing() {
        let (f, first, _, zed) = drag_and_scroll(true);
        crate::ui_test::press_key(&f.window, slint::platform::Key::Escape);
        assert_eq!(dragged_feed(&f.window), -1);
        let row = shown_sidebar_row(&f.window, "Zed");
        let (x, y) = row_point(&f.window, row);
        crate::ui_test::pointer_move(&f.window, x, y);
        crate::ui_test::pointer_release(&f.window, x, y);
        assert_ne!(folder_of(&f.state.borrow(), first), Some(zed));
    }

    #[test]
    fn escape_reaches_an_open_menu_while_a_stale_drag_state_waits_for_a_press() {
        let (f, first, _, _) = drag_and_scroll(true);
        crate::ui_test::pointer_move(&f.window, 900.0, 300.0);
        crate::ui_test::pointer_release(&f.window, 900.0, 300.0);
        assert_eq!(dragged_feed(&f.window), first as i32);

        crate::ui_test::open_menu(&f.window, "Edit");
        crate::ui_test::menu_entry(&f.window, "Remove Feed");
        crate::ui_test::press_key(&f.window, slint::platform::Key::Escape);

        let still_open = i_slint_backend_testing::ElementQuery::from_root(&f.window)
            .match_accessible_label("Remove Feed")
            .find_first()
            .is_some();
        assert!(!still_open, "Escape closed the menu");
    }

    // ── Targets and refusals ──

    /// Drags the row `from` over the row `over`, and tells whether that row accepts the drop.
    /// The drag ends with a release outside the sidebar.
    fn drop_accepted(f: &MenuFixture, from: usize, over: usize) -> bool {
        drag_over(&f.window, from, over);
        let accepted = crate::ui_test::cursor_name(&f.window) == "BuiltIn(Default)";
        crate::ui_test::pointer_move(&f.window, 900.0, 300.0);
        crate::ui_test::pointer_release(&f.window, 900.0, 300.0);
        accepted
    }

    /// Three sources: the local one with News (feed a) and Tech, the second with Other (feed d) and the feed b outside a folder, and an empty third.
    struct Multi {
        news: i64,
        tech: i64,
        other: i64,
        a: i64,
        b: i64,
        d: i64,
        second: i64,
        third: i64,
    }

    fn multi_fixture() -> (MenuFixture, Multi) {
        let mut s = test_state();
        let second = second_source(&s);
        let third = s.store.insert_source(SourceKind::Local, "Third").unwrap();
        let news = s.store.insert_folder("News").unwrap();
        let tech = s.store.insert_folder("Tech").unwrap();
        let other = s.store.insert_folder_in_source("Other", second).unwrap();
        let a = s.store.insert_feed("https://a.example/feed", Some(news)).unwrap();
        let b = s.store.insert_feed_in_source("https://b.example/feed", None, second).unwrap();
        let d = s.store.insert_feed_in_source("https://d.example/feed", Some(other), second).unwrap();
        s.store.upsert_articles(&[article(a, "a1"), article(a, "a2")]).unwrap();
        s.reload_sidebar();
        let fixture = context_fixture(s);
        connect_selection(&fixture.window, &fixture.state);
        connect_mark_all_read(&fixture.window, &fixture.state);
        fixture.window.set_article_items(ModelRc::from(fixture.state.borrow().article_model.clone()));
        (fixture, Multi { news, tech, other, a, b, d, second, third })
    }

    fn kind_row(s: &AppState, kind: SidebarKind, source: i64, id: i64) -> usize {
        s.sidebar_row(kind, source as i32, id as i32).unwrap()
    }

    #[test]
    fn only_a_feed_row_starts_a_drag() {
        let (f, m) = multi_fixture();
        let rows = {
            let s = f.state.borrow();
            [
                ("Starred", 0, false),
                ("source", kind_row(&s, SidebarKind::Source, m.second, m.second), false),
                ("folder", kind_row(&s, SidebarKind::Folder, 1, m.news), false),
                ("unfiled", kind_row(&s, SidebarKind::Folder, m.second, -1), false),
                ("feed", row_of_feed(&s, m.a), true),
            ]
        };
        for (name, row, drags) in rows {
            let (x, y) = row_point(&f.window, row);
            crate::ui_test::start_drag(&f.window, x, y);
            assert_eq!(dragged_feed(&f.window) >= 0, drags, "{name}");
            crate::ui_test::pointer_release(&f.window, 900.0, 300.0);
            assert_eq!(dragged_feed(&f.window), -1, "{name}");
        }
    }

    #[test]
    fn a_folder_other_than_unfiled_is_a_target() {
        let (f, w) = drag_fixture();
        let (u, news, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.news), row_of_folder(&s, w.tech))
        };
        assert!(drop_accepted(&f, u, news));
        assert!(drop_accepted(&f, u, tech));
    }

    #[test]
    fn the_unfiled_folder_of_the_same_source_is_a_target_while_its_row_shows() {
        let (f, w) = drag_fixture();
        let (a, unfiled) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, -1))
        };
        assert!(drop_accepted(&f, a, unfiled));
    }

    #[test]
    fn a_feed_row_inside_a_folder_counts_as_that_folder_and_so_does_a_feed_row_in_unfiled() {
        let (f, w) = drag_fixture();
        let (a, c, u) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_feed(&s, w.c), row_of_feed(&s, w.u))
        };
        assert!(drop_accepted(&f, a, c), "a feed row in Tech");
        assert!(drop_accepted(&f, a, u), "a feed row in Unfiled");
    }

    #[test]
    fn the_folder_that_holds_the_feed_its_feed_rows_and_the_dragged_row_are_not_targets() {
        let (f, w) = drag_fixture();
        let (a, b, news) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_feed(&s, w.b), row_of_folder(&s, w.news))
        };
        assert!(!drop_accepted(&f, a, news));
        assert!(!drop_accepted(&f, a, b));
        assert!(!drop_accepted(&f, a, a));
    }

    #[test]
    fn a_feed_in_no_folder_has_unfiled_and_its_feed_rows_as_its_own_folder_so_they_are_not_targets() {
        let (f, w) = drag_fixture();
        let (u, unfiled) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, -1))
        };
        assert!(!drop_accepted(&f, u, unfiled));
        assert!(!drop_accepted(&f, u, u));
    }

    #[test]
    fn a_source_row_the_starred_row_and_a_folder_of_another_source_are_not_targets() {
        let (f, m) = multi_fixture();
        let (a, refused) = {
            let s = f.state.borrow();
            (
                row_of_feed(&s, m.a),
                [
                    ("Starred", 0),
                    ("source 1", kind_row(&s, SidebarKind::Source, 1, 1)),
                    ("source 2", kind_row(&s, SidebarKind::Source, m.second, m.second)),
                    ("folder of another source", kind_row(&s, SidebarKind::Folder, m.second, m.other)),
                    ("feed of another source", row_of_feed(&s, m.d)),
                    ("unfiled of another source", kind_row(&s, SidebarKind::Folder, m.second, -1)),
                    ("feed outside folders of another source", row_of_feed(&s, m.b)),
                    ("empty source", kind_row(&s, SidebarKind::Source, m.third, m.third)),
                ],
            )
        };
        let tech = kind_row(&f.state.borrow(), SidebarKind::Folder, 1, m.tech);
        assert!(drop_accepted(&f, a, tech), "the control: a folder of its source accepts");
        for (name, row) in refused {
            assert!(!drop_accepted(&f, a, row), "{name}");
        }
    }

    #[test]
    fn a_drop_on_a_refused_row_or_outside_a_target_changes_nothing() {
        let (f, w) = drag_fixture();
        let before = sidebar_rows(&f.state.borrow());
        let (a, news, b) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.news), row_of_feed(&s, w.b))
        };
        for over in [news, b] {
            drag_over(&f.window, a, over);
            release_on(&f.window, over);
        }
        drag_over(&f.window, a, a);
        crate::ui_test::pointer_move(&f.window, 900.0, 300.0);
        crate::ui_test::pointer_release(&f.window, 900.0, 300.0);
        drag_over(&f.window, a, a);
        crate::ui_test::pointer_move(&f.window, 100.0, 690.0);
        crate::ui_test::pointer_release(&f.window, 100.0, 690.0);

        assert_eq!(folder_of(&f.state.borrow(), w.a), Some(w.news));
        assert_eq!(sidebar_rows(&f.state.borrow()), before);
    }

    #[test]
    fn the_drag_allows_move_only() {
        let (f, _) = drag_fixture();
        let feed_rows: Vec<_> = i_slint_backend_testing::ElementHandle::find_by_element_id(&f.window, "FeedList::row")
            .collect();
        assert_eq!(feed_rows.len(), 8);
        for row in &feed_rows {
            assert_eq!(row.testable_property_value("drag-moves-only").unwrap(), "true");
        }
    }

    /// Makes each image that the dragged rows ask for show up in the list that it returns.
    fn record_drag_images(window: &AppWindow) -> Rc<RefCell<Vec<slint::Image>>> {
        let seen = Rc::new(RefCell::new(Vec::new()));
        window.global::<crate::DragApi>().on_feed_drag_image({
            let seen = seen.clone();
            move |has_icon, icon, tile, glyph| {
                let image = feed_drag_image(has_icon, &icon, tile, glyph);
                seen.borrow_mut().push(image.clone());
                image
            }
        });
        seen
    }

    fn drag_row_property(window: &AppWindow, row: usize, name: &str) -> String {
        i_slint_backend_testing::ElementHandle::find_by_element_id(window, "FeedList::row")
            .nth(row)
            .unwrap()
            .testable_property_value(name)
            .unwrap()
            .to_string()
    }

    fn solid_icon(width: u32, height: u32, rgba: [u8; 4]) -> slint::Image {
        let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(width, height);
        for pixel in buffer.make_mut_bytes().as_chunks_mut::<4>().0 {
            *pixel = rgba;
        }
        slint::Image::from_rgba8(buffer)
    }

    /// The straight RGBA pixel of an image.
    fn pixel_of(image: &slint::Image, x: u32, y: u32) -> [u8; 4] {
        let pixels = image.to_rgba8().expect("the image has pixels");
        let at = ((y * pixels.width() + x) * 4) as usize;
        pixels.as_bytes()[at..at + 4].try_into().unwrap()
    }

    fn near(a: [u8; 4], b: [u8; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2)
    }

    #[test]
    fn a_dragged_feed_with_an_icon_carries_it_with_its_longest_side_at_32_pixels() {
        let cases = [((128, 128), (32, 32)), ((16, 16), (32, 32)), ((128, 64), (32, 16)), ((40, 80), (16, 32))];
        for ((width, height), (want_width, want_height)) in cases {
            let (f, w) = drag_fixture();
            let seen = record_drag_images(&f.window);
            let color = [200, 30, 30, 255];
            f.state.borrow_mut().set_icon(w.a, Some(solid_icon(width, height, color)));
            let from = row_of_feed(&f.state.borrow(), w.a);

            let (x, y) = row_point(&f.window, from);
            crate::ui_test::start_drag(&f.window, x, y);

            let size = |name| drag_row_property(&f.window, from, name).parse::<u32>().unwrap();
            assert_eq!((size("drag-image-width"), size("drag-image-height")), (want_width, want_height), "{width}x{height}");
            let image = seen.borrow().last().cloned().expect("the row asked for the image");
            assert!(near(pixel_of(&image, want_width / 2, want_height / 2), color), "{width}x{height}: the icon, not a tile");
        }
    }

    #[test]
    fn a_dragged_feed_with_no_icon_carries_the_glyph_on_an_opaque_tile_in_light_and_in_dark() {
        use slint::language::ColorScheme::{Dark, Light};
        let mut tiles = Vec::new();
        for scheme in [Light, Dark] {
            let (f, w) = drag_fixture();
            f.window.global::<crate::Palette>().set_color_scheme(scheme);
            let seen = record_drag_images(&f.window);
            let from = row_of_feed(&f.state.borrow(), w.u);

            let (x, y) = row_point(&f.window, from);
            crate::ui_test::start_drag(&f.window, x, y);

            assert_eq!(drag_row_property(&f.window, from, "drag-image-width"), "32");
            assert_eq!(drag_row_property(&f.window, from, "drag-image-height"), "32");
            let image = seen.borrow().last().cloned().expect("the row asked for the image");
            let palette = f.window.global::<crate::Palette>();
            let channels = |c: slint::Color| [c.red(), c.green(), c.blue()].map(f32::from);
            let (fg, bg) = (channels(palette.get_foreground().color()), channels(palette.get_background().color()));
            let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| (a[i] * t + b[i] * (1.0 - t)).round() as u8);
            let tile = mix(fg, bg, 0.12);
            let tile = [tile[0], tile[1], tile[2], 255];
            assert!(near(pixel_of(&image, 3, 16), tile), "{scheme:?}: the tile is the plain row color and opaque");
            assert!(near(pixel_of(&image, 16, 0), tile), "{scheme:?}: the tile reaches its edge");
            assert_eq!(pixel_of(&image, 0, 0)[3], 0, "{scheme:?}: the corner is round");
            let ink = mix(fg, [tile[0], tile[1], tile[2]].map(f32::from), 0.7);
            let ink = [ink[0], ink[1], ink[2], 255];
            let mut glyph_pixels = 0;
            for y in 0..32 {
                for x in 0..32 {
                    glyph_pixels += u32::from(near(pixel_of(&image, x, y), ink));
                }
            }
            assert!(glyph_pixels >= 4, "{scheme:?}: the glyph shows in the secondary color, {glyph_pixels}");
            assert_eq!(pixel_of(&image, 16, 16)[3], 255, "{scheme:?}: the center is opaque");
            tiles.push(tile);
        }
        assert_ne!(tiles[0], tiles[1], "the tile follows the theme");
    }

    #[test]
    fn an_icon_that_gives_no_pixels_falls_back_to_the_glyph_tile() {
        let (f, w) = drag_fixture();
        let seen = record_drag_images(&f.window);
        f.state.borrow_mut().set_icon(w.a, Some(slint::Image::default()));
        assert!(f.state.borrow().feed_model.row_data(row_of_feed(&f.state.borrow(), w.a)).unwrap().has_icon);
        let from = row_of_feed(&f.state.borrow(), w.a);

        let (x, y) = row_point(&f.window, from);
        crate::ui_test::start_drag(&f.window, x, y);

        assert_eq!(drag_row_property(&f.window, from, "drag-image-width"), "32");
        let image = seen.borrow().last().cloned().unwrap();
        assert_eq!(pixel_of(&image, 3, 16)[3], 255, "a tile");
        assert_eq!(pixel_of(&image, 0, 0)[3], 0, "a round tile");
    }

    #[test]
    fn the_icon_sits_12_pixels_below_and_to_the_right_of_the_pointer() {
        let (f, w) = drag_fixture();
        let from = row_of_feed(&f.state.borrow(), w.a);
        let (x, y) = row_point(&f.window, from);
        crate::ui_test::start_drag(&f.window, x, y);

        assert_eq!(drag_row_property(&f.window, from, "drag-image-offset-x"), "-12");
        assert_eq!(drag_row_property(&f.window, from, "drag-image-offset-y"), "-12");
    }

    #[test]
    fn escape_and_a_sidebar_reload_remove_the_icon_of_a_drag_inside_the_window() {
        let rows_dragging_with_an_image = |f: &MenuFixture| {
            let rows = i_slint_backend_testing::ElementHandle::find_by_element_id(&f.window, "FeedList::row").count();
            (0..rows)
                .filter(|&row| {
                    drag_row_property(&f.window, row, "is-dragging") == "true"
                        && drag_row_property(&f.window, row, "drag-has-image") == "true"
                })
                .count()
        };
        for ending in ["escape", "reload"] {
            let (f, w) = drag_fixture();
            let (a, tech) = {
                let s = f.state.borrow();
                (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
            };
            drag_over(&f.window, a, tech);
            assert_eq!(drag_row_property(&f.window, a, "drag-has-image"), "true", "{ending}: the icon shows in the drag");
            assert_eq!(rows_dragging_with_an_image(&f), 1, "{ending}");

            match ending {
                "escape" => crate::ui_test::press_key(&f.window, slint::platform::Key::Escape),
                _ => f.window.invoke_folder_toggled(w.tech as i32),
            }

            assert_eq!(dragged_feed(&f.window), -1, "{ending}");
            assert_eq!(rows_dragging_with_an_image(&f), 0, "{ending}: no dragging row keeps its image");
        }
    }

    #[test]
    fn a_new_icon_of_the_feed_shows_at_the_next_drag() {
        let (f, w) = drag_fixture();
        let seen = record_drag_images(&f.window);
        let (from, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };
        drag_over(&f.window, from, tech);
        assert_eq!(drag_row_property(&f.window, from, "drag-image-height"), "32");
        let glyph = seen.borrow().last().cloned().unwrap();
        assert_eq!(pixel_of(&glyph, 0, 0)[3], 0, "the glyph tile");
        crate::ui_test::pointer_release(&f.window, 0.0, 0.0);
        assert_eq!(dragged_feed(&f.window), -1);

        f.state.borrow_mut().set_icon(w.a, Some(solid_icon(128, 64, [10, 200, 10, 255])));
        let (x, y) = row_point(&f.window, from);
        crate::ui_test::start_drag(&f.window, x, y);

        assert_eq!(drag_row_property(&f.window, from, "drag-image-height"), "16", "the new icon, not the old image");
        let image = seen.borrow().last().cloned().unwrap();
        assert!(near(pixel_of(&image, 16, 8), [10, 200, 10, 255]));
    }

    #[test]
    fn the_drag_image_is_built_only_for_the_dragged_row_and_only_when_a_drag_reads_it() {
        let (f, w) = drag_fixture();
        let seen = record_drag_images(&f.window);
        crate::ui_test::show(&f.window);
        let rows = i_slint_backend_testing::ElementHandle::find_by_element_id(&f.window, "FeedList::row").count();
        for row in 0..rows {
            let (x, y) = row_point(&f.window, row);
            crate::ui_test::pointer_move(&f.window, x, y);
        }
        assert_eq!(seen.borrow().len(), 0, "no image while nobody drags");

        let a = row_of_feed(&f.state.borrow(), w.a);
        assert_eq!(drag_row_property(&f.window, a, "drag-has-image"), "true", "a native drag reads it before it starts");
        seen.borrow_mut().clear();
        let tech = row_of_folder(&f.state.borrow(), w.tech);
        drag_over(&f.window, a, tech);
        let _ = drag_row_property(&f.window, a, "drag-has-image");

        let built = seen.borrow().len();
        assert!((1..=2).contains(&built), "one image for the dragged row: {built}");
    }

    #[test]
    fn the_drag_text_is_the_full_stored_url_with_its_query_string() {
        let url = "https://user:pw@feeds.example/a%20b/feed.xml?token=s3cr3t&x=1#frag";
        let mut s = test_state();
        let tech = s.store.insert_folder("Tech").unwrap();
        let news = s.store.insert_folder("News").unwrap();
        let feed = s.store.insert_feed(url, Some(news)).unwrap();
        s.store
            .update_feed_meta(feed, r2s2_core::store::FeedMetaUpdate { title: Some("A Title".into()), ..Default::default() })
            .unwrap();
        s.reload_sidebar();
        let item = s.feed_model.iter().find(|i| i64::from(i.id) == feed && i.kind == SidebarKind::Feed).unwrap();
        assert_eq!(item.url.as_str(), url, "the row holds the stored URL");
        let f = context_fixture(s);
        let seen = Rc::new(RefCell::new(Vec::new()));
        f.window.global::<crate::DragApi>().on_is_own_transfer({
            let seen = seen.clone();
            move |transfer| {
                seen.borrow_mut().push(transfer.plain_text().map(|t| t.to_string()).ok());
                transfer.user_data().is_some()
            }
        });
        let (from, over) = {
            let s = f.state.borrow();
            (row_of_feed(&s, feed), row_of_folder(&s, tech))
        };

        drag_over(&f.window, from, over);

        let seen = seen.borrow();
        assert!(!seen.is_empty(), "the target read the dragged data");
        assert!(seen.iter().all(|text| text.as_deref() == Some(url)), "{seen:?}");
    }

    #[test]
    fn a_drop_from_another_app_is_refused_also_when_its_text_is_a_feed_url() {
        let (f, w) = drag_fixture();
        let tech = row_of_folder(&f.state.borrow(), w.tech);
        let (zx, zy) = row_point(&f.window, tech);
        let position = slint::LogicalPosition::new(zx, zy);
        let url = "https://a.example/feed";
        let other = foreign_window(url);
        i_slint_backend_testing::access_testing_window(other.window(), |t| t.set_simulate_native_drag(true));
        let (x, y) = row_point(&other, 0);
        crate::ui_test::start_drag(&other, x, y);

        let proposed = i_slint_backend_testing::access_testing_window(other.window(), |t| {
            t.simulate_native_drag_move(f.window.window(), position)
        });
        let dropped = i_slint_backend_testing::access_testing_window(other.window(), |t| {
            t.simulate_native_drop(f.window.window(), position)
        });

        assert_eq!((format!("{proposed:?}"), format!("{dropped:?}")), ("None".into(), "None".into()));
        assert_eq!(folder_of(&f.state.borrow(), w.a), Some(w.news));
    }

    #[test]
    fn the_app_uses_the_feed_of_the_sidebar_drag_and_not_the_dropped_text() {
        let (f, w) = drag_fixture();
        let url_of_u = "https://u.example/feed";
        f.window.global::<crate::DragApi>().on_text_to_transfer(move |_| {
            let mut transfer = slint::DataTransfer::default();
            transfer.set_plain_text(url_of_u.into());
            transfer.set_user_data(Rc::new(FeedDragMark));
            transfer
        });
        let (a, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };

        drag_over(&f.window, a, tech);
        release_on(&f.window, tech);

        assert_eq!(folder_of(&f.state.borrow(), w.a), Some(w.tech));
        assert_eq!(folder_of(&f.state.borrow(), w.u), None, "the feed of the text does not move");
    }

    // ── Drops that move ──

    #[test]
    fn a_drop_on_a_folder_moves_the_feed_with_the_rules_of_a_move() {
        // To Unfiled: its row shows the feed.
        let (f, w) = drag_fixture();
        let (a, unfiled) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, -1))
        };
        drag_over(&f.window, a, unfiled);
        release_on(&f.window, unfiled);
        assert_eq!(folder_of(&f.state.borrow(), w.a), None);
        assert!(f.state.borrow().feed_model.iter().filter(|i| i.kind == SidebarKind::Feed && i64::from(i.id) == w.a).all(|i| i.folder_id == -1));

        // A selected feed stays selected, and its list does not load again.
        let (f, w) = drag_fixture();
        f.window.invoke_feed_selected(w.a as i32);
        let listed = f.state.borrow().current_articles.len();
        {
            let s = f.state.borrow();
            s.store.upsert_articles(&[article(w.a, "extra")]).unwrap();
        }
        let (a, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };
        drag_over(&f.window, a, tech);
        release_on(&f.window, tech);
        assert_eq!(f.state.borrow().selected, Selection::Feed(w.a));
        assert_eq!(f.state.borrow().current_articles.len(), listed, "the list does not load again");

        // The article of the feed that leaves the selected folder closes.
        let (f, w) = drag_fixture();
        f.window.invoke_folder_selected(1, w.news as i32);
        let open = f.state.borrow().current_articles[0].clone();
        f.window.invoke_article_selected(open.id as i32);
        assert!(f.window.get_article_has_content());
        let (from, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, open.feed_id), row_of_folder(&s, w.tech))
        };
        drag_over(&f.window, from, tech);
        release_on(&f.window, tech);
        assert!(!f.window.get_article_has_content());
        assert_eq!(f.state.borrow().selected, Selection::Folder { source_id: 1, folder_id: w.news });
    }

    #[test]
    fn a_drop_on_a_collapsed_folder_moves_the_feed_and_expands_the_folder() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.store.set_folder_expanded(w.tech, false).unwrap();
        s.reload_sidebar();
        let f = context_fixture(s);
        let (a, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };

        drag_over(&f.window, a, tech);
        release_on(&f.window, tech);

        assert_eq!(folder_of(&f.state.borrow(), w.a), Some(w.tech));
        let s = f.state.borrow();
        assert!(s.source_states[0].folder_states.iter().find(|fs| fs.folder.id == w.tech).unwrap().expanded);
        assert!(s.sidebar_row(SidebarKind::Feed, 1, w.a as i32).is_some());
    }

    #[test]
    fn a_drop_that_rebuilds_the_sidebar_runs_without_a_panic_and_leaves_no_drag_state() {
        let (f, w) = drag_fixture();
        let (a, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };
        let rows_before = f.state.borrow().feed_model.row_count();

        drag_over(&f.window, a, tech);
        release_on(&f.window, tech);

        assert_eq!(dragged_feed(&f.window), -1);
        assert!(f.state.try_borrow_mut().is_ok(), "no borrow stays");
        assert_eq!(f.state.borrow().feed_model.row_count(), rows_before);
        assert_eq!(folder_of(&f.state.borrow(), w.a), Some(w.tech));
    }

    #[test]
    fn the_drag_state_clears_on_a_drop_a_release_outside_and_a_pointer_exit() {
        for ending in ["drop", "release outside", "pointer exit"] {
            let (f, w) = drag_fixture();
            let (a, tech) = {
                let s = f.state.borrow();
                (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
            };
            drag_over(&f.window, a, tech);
            assert_eq!(dragged_feed(&f.window), w.a as i32, "{ending}");
            match ending {
                "drop" => release_on(&f.window, tech),
                "release outside" => {
                    crate::ui_test::pointer_move(&f.window, 900.0, 300.0);
                    crate::ui_test::pointer_release(&f.window, 900.0, 300.0);
                }
                _ => f.window.window().dispatch_event(slint::platform::WindowEvent::PointerExited),
            }
            assert_eq!(dragged_feed(&f.window), -1, "{ending}");
        }
    }

    #[test]
    fn a_drag_does_not_select_the_row_close_the_article_or_move_the_pane_focus() {
        let (f, w) = drag_fixture();
        f.window.invoke_feed_selected(w.b as i32);
        let open = f.state.borrow().current_articles[0].id as i32;
        f.window.invoke_article_selected(open);
        f.window.set_focused_panel(1);
        let (a, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };

        drag_over(&f.window, a, tech);
        release_on(&f.window, tech);

        assert_eq!(f.state.borrow().selected, Selection::Feed(w.b));
        assert_eq!(f.window.get_selected_article_id(), open);
        assert!(f.window.get_article_has_content());
        assert_eq!(f.window.get_focused_panel(), 1);
        assert_eq!(folder_of(&f.state.borrow(), w.a), Some(w.tech), "the drag still moved the feed");
    }

    #[test]
    fn the_drag_of_a_feed_that_is_selected_keeps_it_selected() {
        let (f, w) = drag_fixture();
        f.window.invoke_feed_selected(w.a as i32);
        let (a, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };

        drag_over(&f.window, a, tech);
        release_on(&f.window, tech);

        assert_eq!(f.state.borrow().selected, Selection::Feed(w.a));
        assert_eq!(f.window.get_selected_feed_id(), w.a as i32);
    }

    #[test]
    fn the_sidebar_does_not_scroll_while_a_drag_runs_to_the_edge() {
        let (f, first, _, _, _) = tall_drag_fixture();
        let top = |w: &AppWindow| {
            i_slint_backend_testing::ElementQuery::from_root(w)
                .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
                .find_all()[0]
                .absolute_position()
                .y
        };
        let before = top(&f.window);
        let from = row_of_feed(&f.state.borrow(), first);
        let (x, y) = row_point(&f.window, from);
        crate::ui_test::start_drag(&f.window, x, y);

        for _ in 0..20 {
            crate::ui_test::pointer_move(&f.window, 100.0, 695.0);
            i_slint_backend_testing::mock_elapsed_time(500);
        }
        crate::ui_test::pointer_move(&f.window, 100.0, 60.0);
        i_slint_backend_testing::mock_elapsed_time(5000);

        assert_eq!(top(&f.window), before);
    }

    #[test]
    fn the_row_under_the_pointer_is_right_at_a_scroll_offset_that_is_not_a_multiple_of_32() {
        let (f, first, _, _, _) = tall_drag_fixture();
        let from = row_of_feed(&f.state.borrow(), first);
        let (x, y) = row_point(&f.window, from);
        crate::ui_test::start_drag(&f.window, x, y);
        scroll_list(&f.window, -20.0);
        let rows = i_slint_backend_testing::ElementQuery::from_root(&f.window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
            .find_all();
        let header = headers(&f.window).remove(0);
        let offset = header.absolute_position().y + header.size().height + 6.0 - rows[0].absolute_position().y;
        assert!(offset.rem_euclid(32.0) > 1.0, "the offset is not a multiple of 32: {offset}");
        let mut checked = 0;
        for (row, element) in rows.iter().enumerate() {
            let label = element.accessible_label().unwrap();
            let at = element.absolute_position();
            if at.y < 40.0 {
                continue;
            }
            for dy in [3.0, 16.0, 29.0] {
                crate::ui_test::pointer_move(&f.window, at.x + 100.0, at.y + dy);
                let accepted = crate::ui_test::cursor_name(&f.window) == "BuiltIn(Default)";
                assert_eq!(accepted, label == "Tech" || label == "Zed", "row {row} {label} at {dy}");
            }
            checked += 1;
        }
        assert!(checked > 5);
    }

    #[test]
    fn escape_with_no_drag_running_keeps_today_s_behavior() {
        let (f, w) = drag_fixture();
        f.window.invoke_feed_selected(w.a as i32);
        f.window.set_focused_panel(0);
        crate::ui_test::open_menu(&f.window, "Edit");
        crate::ui_test::menu_entry(&f.window, "Remove Feed");

        crate::ui_test::press_key(&f.window, slint::platform::Key::Escape);

        let open = i_slint_backend_testing::ElementQuery::from_root(&f.window)
            .match_accessible_label("Remove Feed")
            .find_first()
            .is_some();
        assert!(!open, "the menu closes");
        assert_eq!(f.state.borrow().selected, Selection::Feed(w.a));
        assert_eq!(f.window.get_focused_panel(), 0);
        assert_eq!(dragged_feed(&f.window), -1);
    }

    // ── A reload in the middle of a drag ──

    #[test]
    fn a_sidebar_reload_in_the_middle_of_a_drag_leaves_no_drag_state_and_a_release_moves_nothing() {
        type Case = (&'static str, fn(&MenuFixture, &Multi));
        let cases: [Case; 9] = [
            ("mark all read key", |f, m| {
                f.window.invoke_feed_selected(m.a as i32);
                crate::ui_test::press_key(&f.window, "l");
            }),
            ("folder toggle", |f, m| f.window.invoke_folder_toggled(m.tech as i32)),
            ("source toggle", |f, m| f.window.invoke_source_toggled(m.second as i32)),
            ("feed move", |f, m| move_feed_in_window(&f.state, &f.window, m.d as i32, -1)),
            ("feed removal", |f, m| remove_feed_in_window(&f.state, &f.window, m.d as i32)),
            ("source removal", |f, m| remove_source_in_window(&f.state, &f.window, m.third as i32)),
            ("rename", |f, m| {
                f.window.invoke_rename_folder(m.tech as i32, "Tech".into());
                f.rename.borrow().last().unwrap().1.invoke_accepted("Techs".into());
            }),
            ("add feed", |f, _| add_feed_in_window(&f.state, &f.window, "https://new.example/feed")),
            ("opml import", |f, _| {
                import_opml_in_window(&f.state, &f.window, "<outline xmlUrl=\"https://opml.example/feed\"/>\n")
            }),
        ];
        for (name, action) in cases {
            let (f, m) = multi_fixture();
            let (a, tech) = {
                let s = f.state.borrow();
                (row_of_feed(&s, m.a), kind_row(&s, SidebarKind::Folder, 1, m.tech))
            };
            drag_over(&f.window, a, tech);
            assert_eq!(dragged_feed(&f.window), m.a as i32, "{name}");

            action(&f, &m);

            assert_eq!(dragged_feed(&f.window), -1, "{name}: the drag state is clear");
            let tech_row = shown_sidebar_row(&f.window, if name == "rename" { "Techs" } else { "Tech" });
            release_on(&f.window, tech_row);
            assert_eq!(folder_of(&f.state.borrow(), m.a), Some(m.news), "{name}: the release moves nothing");
        }
    }

    #[test]
    fn a_drop_after_a_scroll_that_hides_the_dragged_row_clears_the_state_with_no_reload() {
        let (f, first, tech, _, zed) = tall_drag_fixture();
        let moves = Rc::new(RefCell::new(Vec::new()));
        f.window.on_move_feed({
            let moves = moves.clone();
            move |feed, folder| moves.borrow_mut().push((feed, folder))
        });
        let (tech_row, first_row) = {
            let s = f.state.borrow();
            (row_of_folder(&s, tech), row_of_feed(&s, first))
        };
        drag_over(&f.window, first_row, tech_row);
        scroll_list(&f.window, -100000.0);
        let row = shown_sidebar_row(&f.window, "Zed");
        let (x, y) = row_point(&f.window, row);
        crate::ui_test::pointer_move(&f.window, x, y);

        crate::ui_test::pointer_release(&f.window, x, y);

        assert_eq!(*moves.borrow(), [(first as i32, zed as i32)]);
        assert_eq!(dragged_feed(&f.window), -1, "nothing reloaded, so only the drop clears the state");
    }

    #[test]
    fn the_band_above_the_list_is_no_row_at_a_scrolled_list() {
        let (f, _, tech, _, _) = tall_drag_fixture();
        let lone = {
            let mut s = f.state.borrow_mut();
            let id = s.store.insert_feed("https://lone.example/feed", Some(tech)).unwrap();
            s.reload_sidebar();
            id
        };
        let from = row_of_feed(&f.state.borrow(), lone);
        let (x, y) = row_point(&f.window, from);
        crate::ui_test::start_drag(&f.window, x, y);
        scroll_list(&f.window, -300.0);
        i_slint_backend_testing::mock_elapsed_time(2000);
        let header = headers(&f.window).remove(0);
        let top = header.absolute_position().y + header.size().height;
        let rows = i_slint_backend_testing::ElementQuery::from_root(&f.window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
            .find_all();
        let index = rows[0].accessible_item_index().unwrap() as f32;
        let offset = top + 6.0 + index * 32.0 - rows[0].absolute_position().y;
        assert!(offset > 100.0 && offset.rem_euclid(32.0) > 1.0, "the list is scrolled by {offset}");

        crate::ui_test::pointer_move(&f.window, 100.0, top + 2.0);

        assert_eq!(crate::ui_test::cursor_name(&f.window), "BuiltIn(NoDrop)", "the band is no row");
        crate::ui_test::pointer_move(&f.window, 100.0, top + 6.0 + 3.0);
        assert_eq!(crate::ui_test::cursor_name(&f.window), "BuiltIn(Default)", "the first visible row is a News feed row");
        crate::ui_test::pointer_move(&f.window, 100.0, top + 2.0);

        crate::ui_test::pointer_release(&f.window, 100.0, top + 2.0);

        assert_eq!(folder_of(&f.state.borrow(), lone), Some(tech), "a release in the band moves nothing");
    }

    // ── The mark and the dim ──

    fn find_element(window: &AppWindow, id: &str) -> Option<i_slint_backend_testing::ElementHandle> {
        i_slint_backend_testing::ElementHandle::find_by_element_id(window, id).next()
    }

    fn ring_of(window: &AppWindow) -> Option<i_slint_backend_testing::ElementHandle> {
        find_element(window, "FeedList::drop-ring")
    }

    fn tint_of(window: &AppWindow) -> Option<i_slint_backend_testing::ElementHandle> {
        find_element(window, "FeedList::drop-tint")
    }

    fn mark_area(window: &AppWindow) -> i_slint_backend_testing::ElementHandle {
        find_element(window, "FeedList::mark-area").expect("the mark area is shown")
    }

    fn shown_rows(window: &AppWindow) -> Vec<i_slint_backend_testing::ElementHandle> {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
            .find_all()
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    /// A testable length of an element, in pixels.
    fn length_of(element: &i_slint_backend_testing::ElementHandle, name: &str) -> f32 {
        let text = element.testable_property_value(name).unwrap_or_else(|| panic!("no property {name}"));
        text.trim_end_matches("px").parse().unwrap_or_else(|_| panic!("{name} is {text}"))
    }

    fn target_row(window: &AppWindow) -> i32 {
        find_element(window, "FeedList::root").unwrap().testable_property_value("target-row").unwrap().parse().unwrap()
    }

    /// Tells where the ring is, as its offsets from the corner of the list and its size.
    fn ring_rect(window: &AppWindow) -> (f32, f32, f32, f32) {
        let area = mark_area(window).absolute_position();
        let ring = ring_of(window).expect("the ring shows");
        let (at, size) = (ring.absolute_position(), ring.size());
        (at.x - area.x, at.y - area.y, size.width, size.height)
    }

    /// Checks the ring against the shown rows: it starts 1 pixel above the shown row `first`, and it spans `rows` rows.
    fn assert_ring_over(window: &AppWindow, first: usize, rows: usize) {
        let area = mark_area(window);
        let top = shown_rows(window)[first].absolute_position().y - area.absolute_position().y;
        let (x, y, width, height) = ring_rect(window);
        assert!(close(x, 2.0), "x {x}");
        assert!(close(width, area.size().width - 4.0), "width {width} of {}", area.size().width);
        assert!(close(y, top - 1.0), "y {y}, the row top {top}");
        assert!(close(height, rows as f32 * 32.0 + 2.0), "height {height}");
    }

    #[test]
    fn the_ring_is_x_2_width_pane_minus_4_y_first_row_minus_1_height_rows_times_32_plus_2_radius_9_border_2() {
        let (f, w) = drag_fixture();
        let (u, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.tech))
        };
        assert!(ring_of(&f.window).is_none(), "no ring before a drag");

        drag_over(&f.window, u, tech);

        assert_ring_over(&f.window, tech, 2);
        let ring = ring_of(&f.window).unwrap();
        assert_eq!(length_of(&ring, "radius"), 9.0);
        assert_eq!(length_of(&ring, "ring-width"), 2.0);
        let pane = find_element(&f.window, "FeedList::root").unwrap().size().width;
        assert!(close(ring.size().width, pane - 4.0), "the pane is {pane} wide");

        f.window.set_sidebar_width(180.0);
        i_slint_backend_testing::mock_elapsed_time(20);
        assert_ring_over(&f.window, tech, 2);
        let pane = find_element(&f.window, "FeedList::root").unwrap().size().width;
        assert!(close(pane, 180.0) && close(ring_of(&f.window).unwrap().size().width, 176.0), "the pane is {pane} wide");
    }

    #[test]
    fn the_tint_fills_the_block_inside_the_ring_under_the_6_pixel_inset() {
        let (f, w) = drag_fixture();
        let (u, news) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.news))
        };

        drag_over(&f.window, u, news);

        let area = mark_area(&f.window).absolute_position();
        let tint = tint_of(&f.window).expect("the tint shows");
        let (at, size) = (tint.absolute_position(), tint.size());
        let top = shown_rows(&f.window)[news].absolute_position().y;
        assert!(close(at.x - area.x, 6.0), "x {}", at.x - area.x);
        assert!(close(at.y, top + 1.0), "y {}, the row top {top}", at.y);
        assert!(close(size.width, mark_area(&f.window).size().width - 12.0), "width {}", size.width);
        assert!(close(size.height, 3.0 * 32.0 - 2.0), "height {}", size.height);
        assert_eq!(length_of(&tint, "radius"), 6.0);
    }

    #[test]
    fn the_ring_covers_the_folder_row_and_its_feed_rows_while_the_folder_is_expanded() {
        let (f, w) = drag_fixture();
        let (u, news, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.news), row_of_folder(&s, w.tech))
        };

        drag_over(&f.window, u, news);
        assert_ring_over(&f.window, news, 3);

        let (x, y) = row_point(&f.window, tech);
        crate::ui_test::pointer_move(&f.window, x, y);
        assert_ring_over(&f.window, tech, 2);
    }

    #[test]
    fn a_collapsed_folder_and_a_folder_with_no_feeds_mark_one_row() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let zed = s.store.insert_folder("Zed").unwrap();
        s.store.set_folder_expanded(w.tech, false).unwrap();
        s.reload_sidebar();
        let f = context_fixture(s);
        connect_selection(&f.window, &f.state);
        let (a, tech, zed) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.tech), row_of_folder(&s, zed))
        };
        assert_eq!(f.state.borrow().feed_model.row_data(tech).unwrap().block_len, 1);

        drag_over(&f.window, a, tech);
        assert_ring_over(&f.window, tech, 1);

        let (x, y) = row_point(&f.window, zed);
        crate::ui_test::pointer_move(&f.window, x, y);
        assert_ring_over(&f.window, zed, 1);
    }

    #[test]
    fn the_unfiled_folder_marks_its_row_and_its_feeds() {
        let (f, w) = drag_fixture();
        let (a, unfiled) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, -1))
        };

        drag_over(&f.window, a, unfiled);

        assert_ring_over(&f.window, unfiled, 2);
    }

    #[test]
    fn the_ring_is_the_same_over_the_folder_row_and_over_each_of_its_feed_rows() {
        let (f, w) = drag_fixture();
        let (u, news, a, b) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.news), row_of_feed(&s, w.a), row_of_feed(&s, w.b))
        };
        drag_over(&f.window, u, news);
        let folder_row = ring_rect(&f.window);

        for row in [a, b] {
            let (x, y) = row_point(&f.window, row);
            crate::ui_test::pointer_move(&f.window, x, y);
            assert_eq!(ring_rect(&f.window), folder_row, "the pointer is on row {row}");
        }
        assert_ring_over(&f.window, news, 3);
    }

    #[test]
    fn the_ring_counts_the_starred_row_in_its_row_index() {
        let (f, w) = drag_fixture();
        let (u, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.tech))
        };
        assert_eq!(f.state.borrow().feed_model.row_data(0).unwrap().kind, SidebarKind::Starred);
        assert_eq!(f.state.borrow().feed_model.row_data(tech).unwrap().block_start, tech as i32, "the index counts Starred");

        drag_over(&f.window, u, tech);

        assert_ring_over(&f.window, tech, 2);
        assert_eq!(tech, 4, "Starred, News, a, b, then Tech");
    }

    #[test]
    fn the_ring_is_right_with_one_source_and_with_two() {
        let (f, w) = drag_fixture();
        assert!(f.state.borrow().feed_model.iter().all(|i| i.kind != SidebarKind::Source), "one source shows no source row");
        let (u, news) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.news))
        };
        drag_over(&f.window, u, news);
        assert_ring_over(&f.window, news, 3);

        let (f, m) = multi_fixture();
        let (a, d, tech, unfiled) = {
            let s = f.state.borrow();
            (
                row_of_feed(&s, m.a),
                row_of_feed(&s, m.d),
                kind_row(&s, SidebarKind::Folder, 1, m.tech),
                kind_row(&s, SidebarKind::Folder, m.second, -1),
            )
        };
        assert!(f.state.borrow().feed_model.iter().any(|i| i.kind == SidebarKind::Source), "two sources show source rows");
        drag_over(&f.window, a, tech);
        assert_ring_over(&f.window, tech, 1);
        crate::ui_test::pointer_move(&f.window, 900.0, 300.0);
        crate::ui_test::pointer_release(&f.window, 900.0, 300.0);

        drag_over(&f.window, d, unfiled);
        assert_ring_over(&f.window, unfiled, 2);
    }

    /// A folder "Small" with the feed that the tests drag, and a folder "Big" with 40 feeds.
    fn big_block_fixture() -> (MenuFixture, usize, usize) {
        let mut s = test_state();
        let small = s.store.insert_folder("Small").unwrap();
        let big = s.store.insert_folder("Big").unwrap();
        let lone = s.store.insert_feed("https://lone.example/feed", Some(small)).unwrap();
        for n in 0..40 {
            s.store.insert_feed(&format!("https://big{n}.example/feed"), Some(big)).unwrap();
        }
        s.reload_sidebar();
        let (big_row, lone_row) = (row_of_folder(&s, big), row_of_feed(&s, lone));
        let f = context_fixture(s);
        connect_selection(&f.window, &f.state);
        (f, big_row, lone_row)
    }

    #[test]
    fn the_ring_follows_the_scroll_of_the_list() {
        let (f, big, lone) = big_block_fixture();
        drag_over(&f.window, lone, big);
        assert_ring_over(&f.window, big, 41);
        let before = ring_rect(&f.window).1;

        f.window.invoke_show_sidebar_row(20);
        i_slint_backend_testing::mock_elapsed_time(20);

        assert_ring_over(&f.window, shown_sidebar_row(&f.window, "Big"), 41);
        assert!(ring_rect(&f.window).1 < before - 8.0, "the ring moved up with the rows");
    }

    #[test]
    fn with_the_folder_row_above_the_top_the_visible_part_of_the_ring_and_the_tint_stays_inside_the_list() {
        let (f, big, lone) = big_block_fixture();
        drag_over(&f.window, lone, big);

        f.window.invoke_show_sidebar_row(30);
        i_slint_backend_testing::mock_elapsed_time(20);

        assert!(ring_of(&f.window).is_some() && tint_of(&f.window).is_some(), "the scroll left the target");

        let area = mark_area(&f.window);
        let (at, size) = (area.absolute_position(), area.size());
        let header = headers(&f.window).remove(0);
        let list = find_element(&f.window, "FeedList::list").unwrap();
        assert_eq!(area.testable_property_value("clips").unwrap(), "true");
        assert!(close(at.y, list.absolute_position().y) && close(size.height, list.size().height), "the area is the list, without the 6 pixel band");
        assert!(at.y >= header.absolute_position().y + header.size().height - 0.01, "below the header");
        let root = find_element(&f.window, "FeedList::root").unwrap();
        assert!(at.y + size.height <= root.absolute_position().y + root.size().height + 0.01, "above the pane bottom");
        for mark in [ring_of(&f.window).unwrap(), tint_of(&f.window).unwrap()] {
            let (top, bottom) = (mark.absolute_position().y, mark.absolute_position().y + mark.size().height);
            assert!(top < at.y, "the folder row is above the top, so the mark starts above the list");
            assert!(bottom > at.y + size.height, "the block runs past the pane bottom");
        }
    }

    #[test]
    fn the_mark_ends_when_the_pointer_leaves_the_area_with_no_can_drop_call() {
        let (f, w) = drag_fixture();
        let calls = Rc::new(std::cell::Cell::new(0));
        f.window.global::<crate::DragApi>().on_is_own_transfer({
            let calls = calls.clone();
            move |transfer| {
                calls.set(calls.get() + 1);
                transfer.user_data().is_some()
            }
        });
        let (u, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.tech))
        };
        drag_over(&f.window, u, tech);
        assert!(ring_of(&f.window).is_some() && tint_of(&f.window).is_some());
        let seen = calls.get();
        assert!(seen > 0, "the target asked the transfer");

        crate::ui_test::pointer_move(&f.window, 900.0, 300.0);

        assert_eq!(calls.get(), seen, "no can-drop call ran for the exit");
        assert!(ring_of(&f.window).is_none() && tint_of(&f.window).is_none());
        assert_eq!(target_row(&f.window), -1);
    }

    #[test]
    fn the_ring_and_the_tint_are_under_the_rows() {
        let (f, w) = drag_fixture();
        let (u, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.tech))
        };
        drag_over(&f.window, u, tech);

        let order: Vec<_> = i_slint_backend_testing::ElementQuery::from_root(&f.window)
            .match_descendants()
            .find_all()
            .iter()
            .filter_map(|e| e.id())
            .filter(|id| ["FeedList::drop-tint", "FeedList::drop-ring", "FeedList::row"].contains(&id.as_str()))
            .collect();

        assert_eq!(&order[..3], ["FeedList::drop-tint", "FeedList::drop-ring", "FeedList::row"], "{order:?}");
    }

    #[test]
    fn a_refused_target_shows_no_ring_and_no_tint() {
        let (f, m) = multi_fixture();
        let (a, tech, refused) = {
            let s = f.state.borrow();
            (
                row_of_feed(&s, m.a),
                kind_row(&s, SidebarKind::Folder, 1, m.tech),
                [
                    ("Starred", 0),
                    ("a source row", kind_row(&s, SidebarKind::Source, m.second, m.second)),
                    ("the folder of the feed", kind_row(&s, SidebarKind::Folder, 1, m.news)),
                    ("the dragged row", row_of_feed(&s, m.a)),
                    ("a folder of another source", kind_row(&s, SidebarKind::Folder, m.second, m.other)),
                    ("a feed of another source", row_of_feed(&s, m.d)),
                ],
            )
        };
        drag_over(&f.window, a, tech);
        assert!(ring_of(&f.window).is_some(), "the control: a folder of its source shows the ring");

        for (name, row) in refused {
            let (x, y) = row_point(&f.window, row);
            crate::ui_test::pointer_move(&f.window, x, y);
            assert!(ring_of(&f.window).is_none() && tint_of(&f.window).is_none(), "{name}");
            assert_eq!(target_row(&f.window), -1, "{name}");
            let (x, y) = row_point(&f.window, tech);
            crate::ui_test::pointer_move(&f.window, x, y);
            assert!(ring_of(&f.window).is_some(), "{name}: the ring is back over the folder");
        }
    }

    #[test]
    fn the_mark_ends_when_the_pointer_leaves_the_sidebar_reaches_a_refused_row_on_a_drop_and_on_a_release_outside() {
        let (f, w) = drag_fixture();
        let (u, news, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.news), row_of_folder(&s, w.tech))
        };
        let marked = |f: &MenuFixture| ring_of(&f.window).is_some() || tint_of(&f.window).is_some();
        let over = |f: &MenuFixture, row: usize| {
            let (x, y) = row_point(&f.window, row);
            crate::ui_test::pointer_move(&f.window, x, y);
        };
        drag_over(&f.window, u, tech);
        assert!(marked(&f), "over a target");

        crate::ui_test::pointer_move(&f.window, 900.0, 300.0);
        assert!(!marked(&f), "the pointer left the sidebar");
        over(&f, tech);
        assert!(marked(&f), "back over the target");
        over(&f, u);
        assert!(!marked(&f), "the pointer reached the dragged row");
        over(&f, tech);
        crate::ui_test::pointer_move(&f.window, 100.0, 690.0);
        assert!(!marked(&f), "the pointer left through the bottom");

        over(&f, tech);
        assert!(marked(&f));
        crate::ui_test::pointer_release(&f.window, 900.0, 300.0);
        assert!(!marked(&f), "a release outside");
        assert_eq!(target_row(&f.window), -1);
        assert_eq!(folder_of(&f.state.borrow(), w.u), None, "nothing moved");

        drag_over(&f.window, u, news);
        assert!(marked(&f));
        release_on(&f.window, news);
        assert!(!marked(&f), "a drop");
        assert_eq!(target_row(&f.window), -1);
        assert_eq!(folder_of(&f.state.borrow(), w.u), Some(w.news));
    }

    /// Small with the feed that the tests drag, Big with 40 feeds, and Other with 40 feeds.
    /// The sidebar rows are Starred, Small, the feed, Big and its feeds, then Other and its feeds.
    fn two_big_fixture() -> (MenuFixture, usize, i64, i64) {
        let mut s = test_state();
        let small = s.store.insert_folder("Small").unwrap();
        let big = s.store.insert_folder("Big").unwrap();
        let other = s.store.insert_folder("Other").unwrap();
        let lone = s.store.insert_feed("https://lone.example/feed", Some(small)).unwrap();
        for n in 0..40 {
            s.store.insert_feed(&format!("https://big{n}.example/feed"), Some(big)).unwrap();
            s.store.insert_feed(&format!("https://other{n}.example/feed"), Some(other)).unwrap();
        }
        s.reload_sidebar();
        let lone_row = row_of_feed(&s, lone);
        let f = context_fixture(s);
        connect_selection(&f.window, &f.state);
        (f, lone_row, big, other)
    }

    fn feeds_in(f: &MenuFixture, folder: i64) -> usize {
        f.state.borrow().store.get_feeds().unwrap().iter().filter(|x| x.folder_id == Some(folder)).count()
    }

    #[test]
    fn a_scroll_under_a_still_pointer_moves_the_ring_to_the_folder_under_it_and_a_release_moves_the_feed_there() {
        let (f, lone, big, other) = two_big_fixture();
        let pointer = row_point(&f.window, 10);
        drag_over(&f.window, lone, 10);
        let ring_before = ring_rect(&f.window);
        assert_eq!(ring_before.3, 41.0 * 32.0 + 2.0);
        let folder_at = |f: &MenuFixture| {
            let row = target_row(&f.window);
            assert!(row >= 0, "the ring shows");
            i64::from(f.state.borrow().feed_model.row_data(row as usize).unwrap().folder_id)
        };
        assert_eq!(folder_at(&f), big);

        f.window.invoke_show_sidebar_row(84);
        i_slint_backend_testing::mock_elapsed_time(20);

        assert!(ring_of(&f.window).is_some(), "the ring stays");
        assert_eq!(folder_at(&f), other, "the ring is on the folder under the pointer");
        crate::ui_test::pointer_release(&f.window, pointer.0, pointer.1);
        assert_eq!(feeds_in(&f, other), 41, "the release moves the feed to the same folder");
        assert_eq!(feeds_in(&f, big), 40);
    }

    #[test]
    fn a_scroll_under_a_still_pointer_to_a_refused_row_ends_the_ring_and_a_release_moves_nothing() {
        let (f, first, tech, news, _) = tall_drag_fixture();
        let (from, tech_row) = {
            let s = f.state.borrow();
            (row_of_feed(&s, first), row_of_folder(&s, tech))
        };
        let pointer = row_point(&f.window, tech_row);
        drag_over(&f.window, from, tech_row);
        assert!(ring_of(&f.window).is_some(), "the control: Tech accepts");

        f.window.invoke_show_sidebar_row(30);
        i_slint_backend_testing::mock_elapsed_time(20);

        assert!(ring_of(&f.window).is_none() && tint_of(&f.window).is_none(), "a News row is the folder of the feed");
        assert_eq!(target_row(&f.window), -1);
        crate::ui_test::pointer_release(&f.window, pointer.0, pointer.1);
        assert_eq!(folder_of(&f.state.borrow(), first), Some(news));
    }

    #[test]
    fn a_wheel_with_no_pointer_move_after_it_and_a_release_move_the_feed_to_the_folder_under_the_pointer() {
        let (f, lone, big, other) = two_big_fixture();
        let pointer = row_point(&f.window, 10);
        drag_over(&f.window, lone, 10);
        assert!(ring_of(&f.window).is_some());

        f.window.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(pointer.0, pointer.1),
            delta_x: 0.0,
            delta_y: -100000.0,
        });
        i_slint_backend_testing::mock_elapsed_time(20);
        assert!(ring_of(&f.window).is_none() && tint_of(&f.window).is_none(), "the wheel ends the mark");
        assert_eq!(target_row(&f.window), -1);
        crate::ui_test::pointer_move(&f.window, pointer.0, pointer.1);
        assert!(ring_of(&f.window).is_some(), "a pointer move at the same place brings it back");
        assert_eq!(ring_rect(&f.window).3, 41.0 * 32.0 + 2.0);
        assert_eq!(
            f.state.borrow().feed_model.row_data(target_row(&f.window) as usize).unwrap().folder_id,
            other as i32,
            "over the folder under the pointer"
        );
        crate::ui_test::pointer_release(&f.window, pointer.0, pointer.1);

        assert_eq!(feeds_in(&f, other), 41, "the feed went to the folder under the pointer");
        assert_eq!(feeds_in(&f, big), 40, "and not to the folder from before the wheel");
    }

    #[test]
    fn the_mark_ends_on_escape() {
        let (f, w) = drag_fixture();
        let (u, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.tech))
        };
        drag_over(&f.window, u, tech);
        assert!(ring_of(&f.window).is_some());

        crate::ui_test::press_key(&f.window, slint::platform::Key::Escape);

        assert!(ring_of(&f.window).is_none() && tint_of(&f.window).is_none());
        assert_eq!(target_row(&f.window), -1);
    }

    /// The colors of every row that the sidebar draws: its fill, title, count, chevron and folder icon.
    fn row_colors(window: &AppWindow) -> Vec<Vec<String>> {
        let names = ["fill-color", "title-color", "count-color", "chevron-color", "folder-icon-color"];
        i_slint_backend_testing::ElementHandle::find_by_element_id(window, "FeedList::row")
            .map(|row| names.iter().map(|n| row.testable_property_value(n).unwrap().to_string()).collect())
            .collect()
    }

    #[test]
    fn the_mark_changes_no_selection_fill_and_no_row_color() {
        for focus in [Focus::List, Focus::OtherPane] {
            let (f, w) = drag_fixture();
            put_focus(&f, &w, focus);
            f.window.invoke_feed_selected(w.c as i32);
            let (u, tech) = {
                let s = f.state.borrow();
                (row_of_feed(&s, w.u), row_of_folder(&s, w.tech))
            };
            let before = row_colors(&f.window);

            drag_over(&f.window, u, tech);

            assert!(ring_of(&f.window).is_some(), "the target holds the selected row");
            assert_eq!(row_colors(&f.window), before, "{focus:?}");
        }
    }

    /// The opacity of the icon, the title and the count of a sidebar row.
    /// A row with no icon has none, and a row with no count hides it, so that it reads 1.
    fn opacities(window: &AppWindow, row: usize) -> (Option<f32>, f32, f32) {
        let row = i_slint_backend_testing::ElementHandle::find_by_element_id(window, "FeedList::row").nth(row).unwrap();
        let of = |id: &str| {
            row.query_descendants()
                .match_id(id)
                .find_first()
                .map(|e| e.testable_property_value("shown-opacity").unwrap().parse::<f32>().unwrap())
        };
        (of("FeedList::feed-icon"), of("FeedList::title").unwrap(), of("FeedList::count").unwrap_or(1.0))
    }

    #[test]
    fn the_dragged_feed_row_shows_its_icon_and_title_at_70_percent_and_its_count_unchanged() {
        let (f, w) = drag_fixture();
        let (u, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.tech))
        };
        assert_eq!(opacities(&f.window, u), (Some(1.0), 1.0, 1.0), "no drag, no dim");
        assert!(f.state.borrow().feed_model.row_data(u).unwrap().unread_count > 0, "the count shows");

        drag_over(&f.window, u, tech);

        let (icon, title, count) = opacities(&f.window, u);
        assert!(close(icon.unwrap(), 0.7) && close(title, 0.7), "{icon:?} {title}");
        assert_eq!(count, 1.0);
    }

    #[test]
    fn a_folder_row_and_a_feed_row_with_the_same_id_dim_only_the_feed_row() {
        let (f, w) = drag_fixture();
        assert_eq!(w.news, w.a, "the folder News and the feed a have the same id");
        let (a, news) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.a), row_of_folder(&s, w.news))
        };

        drag_over(&f.window, a, row_of_folder(&f.state.borrow(), w.tech));

        assert!(close(opacities(&f.window, a).1, 0.7), "the feed row dims");
        assert_eq!(opacities(&f.window, news).1, 1.0, "the folder row does not");
    }

    #[test]
    fn a_selected_dragged_row_is_not_dimmed_with_the_accent_or_the_gray_selection() {
        for focus in [Focus::List, Focus::OtherPane] {
            let (f, w) = drag_fixture();
            put_focus(&f, &w, focus);
            f.window.invoke_feed_selected(w.u as i32);
            let (u, tech) = {
                let s = f.state.borrow();
                (row_of_feed(&s, w.u), row_of_folder(&s, w.tech))
            };
            let fills = row_colors(&f.window);
            assert_ne!(fills[u][0], "#00000000", "{focus:?}: the row is selected");

            drag_over(&f.window, u, tech);

            assert_eq!(opacities(&f.window, u), (Some(1.0), 1.0, 1.0), "{focus:?}");
            assert_eq!(row_colors(&f.window), fills, "{focus:?}: the row keeps its look");
        }
    }

    #[test]
    fn no_other_row_is_dimmed_and_the_dragged_row_is_back_after_a_drop_a_release_outside_and_a_pointer_exit() {
        let (f, w) = drag_fixture();
        let (u, a, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_feed(&s, w.a), row_of_folder(&s, w.tech))
        };
        let titles = |f: &MenuFixture| -> Vec<f32> {
            (0..f.state.borrow().feed_model.row_count()).map(|row| opacities(&f.window, row).1).collect()
        };
        let dimmed = |f: &MenuFixture| -> Vec<usize> {
            titles(f).iter().enumerate().filter(|(_, o)| **o < 1.0).map(|(row, _)| row).collect()
        };

        drag_over(&f.window, u, tech);
        assert_eq!(dimmed(&f), [u], "only the dragged row dims");

        crate::ui_test::pointer_move(&f.window, 900.0, 300.0);
        assert_eq!(dimmed(&f), [u], "the drag runs while the pointer is outside");
        crate::ui_test::pointer_release(&f.window, 900.0, 300.0);
        assert_eq!(dimmed(&f), Vec::<usize>::new(), "a release outside");

        drag_over(&f.window, a, tech);
        assert_eq!(dimmed(&f), [a]);
        release_on(&f.window, tech);
        assert_eq!(dimmed(&f), Vec::<usize>::new(), "a drop, after the sidebar was rebuilt");

        let (u, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.tech))
        };
        drag_over(&f.window, u, tech);
        assert_eq!(dimmed(&f), [u]);
        crate::ui_test::press_key(&f.window, slint::platform::Key::Escape);
        assert_eq!(dimmed(&f), Vec::<usize>::new(), "Escape ends the dim before the release");
        crate::ui_test::pointer_release(&f.window, 900.0, 300.0);
        assert_eq!(dimmed(&f), Vec::<usize>::new(), "Escape and a release");
    }

    #[test]
    fn a_stale_drag_state_does_not_dim_the_row_that_comes_back_into_view() {
        let (f, first, _, _) = drag_and_scroll(true);
        crate::ui_test::pointer_move(&f.window, 900.0, 300.0);
        crate::ui_test::pointer_release(&f.window, 900.0, 300.0);
        assert_eq!(dragged_feed(&f.window), first as i32, "the state is stale, since the row was gone at the release");

        scroll_list(&f.window, 100000.0);

        let row = shown_sidebar_row(&f.window, "https://f0.example/feed");
        assert_eq!(opacities(&f.window, row), (Some(1.0), 1.0, 1.0));
    }

    #[test]
    fn the_dim_changes_no_accessible_label_description_or_state() {
        let (f, w) = drag_fixture();
        f.window.invoke_feed_selected(w.b as i32);
        let (u, tech) = {
            let s = f.state.borrow();
            (row_of_feed(&s, w.u), row_of_folder(&s, w.tech))
        };
        let state = |f: &MenuFixture| -> Vec<_> {
            shown_rows(&f.window)
                .iter()
                .map(|r| {
                    (
                        r.accessible_label(),
                        r.accessible_description(),
                        r.accessible_role(),
                        r.accessible_item_selected(),
                        r.accessible_item_index(),
                        r.accessible_expanded(),
                        r.accessible_expandable(),
                        r.accessible_enabled(),
                    )
                })
                .collect()
        };
        let before = state(&f);

        drag_over(&f.window, u, tech);

        assert!(close(opacities(&f.window, u).1, 0.7), "the row is dimmed");
        assert_eq!(state(&f), before);
        assert_eq!(before[u].1.as_deref(), Some("1 unread"), "the description holds the count");
    }

    // ── Article context menu ──

    fn article_row_element(window: &AppWindow, title: &str) -> i_slint_backend_testing::ElementHandle {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_id("ArticleList::row")
            .match_accessible_label(title)
            .find_first()
            .unwrap_or_else(|| panic!("no row {title}"))
    }

    /// Right-clicks the row of the article with this title.
    fn open_article_menu(window: &AppWindow, title: &str) {
        crate::ui_test::close_menu(window);
        article_row_element(window, title).mock_single_click(slint::platform::PointerEventButton::Right);
    }

    /// Right-clicks a row, and chooses an item of its menu.
    fn choose_for_row(window: &AppWindow, title: &str, item: &str) {
        open_article_menu(window, title);
        crate::ui_test::click(&menu_item(window, item));
        crate::ui_test::close_menu(window);
    }

    fn click_row(window: &AppWindow, title: &str) {
        crate::ui_test::click(&article_row_element(window, title));
    }

    /// The stored article, from the feeds `a` and `b` of the world.
    fn stored_article(f: &StarredFixture, id: i64) -> Article {
        let s = f.state.borrow();
        [f.w.a, f.w.b]
            .into_iter()
            .flat_map(|feed| s.store.get_articles_for_feed(feed).unwrap())
            .find(|a| a.id == id)
            .unwrap()
    }

    /// The stored read and starred flags of every article of the world.
    fn world_flags(f: &StarredFixture) -> Vec<(i64, bool, bool)> {
        let w = &f.w;
        [w.a1, w.a2, w.a3, w.b1, w.b2]
            .into_iter()
            .map(|id| {
                let a = stored_article(f, id);
                (id, a.is_read, a.is_starred)
            })
            .collect()
    }

    fn feed_a_fixture() -> StarredFixture {
        let f = starred_fixture();
        f.window.invoke_feed_selected(f.w.a as i32);
        f
    }

    #[test]
    fn an_item_acts_on_the_row_that_the_menu_opened_on_and_not_on_the_open_article() {
        let f = feed_a_fixture();
        click_row(&f.window, "a1");
        assert_eq!(f.state.borrow().selected_article, Some(f.w.a1));
        let before = world_flags(&f);

        choose_for_row(&f.window, "a2", "Star");
        choose_for_row(&f.window, "a2", "Mark as Read");

        let after = world_flags(&f);
        let changed: Vec<_> = before.iter().zip(&after).filter(|(b, a)| b != a).map(|(_, a)| *a).collect();
        assert_eq!(changed, [(f.w.a2, true, true)], "only the row of the menu changed");
        assert_eq!(f.state.borrow().selected_article, Some(f.w.a1), "a1 stays open");
    }

    #[test]
    fn mark_as_unread_on_the_open_row_leaves_it_open_and_unread_and_the_view_and_pane_stay() {
        let f = feed_a_fixture();
        click_row(&f.window, "a1");
        assert!(f.window.get_article_is_read());
        f.window.set_focused_panel(0);

        choose_for_row(&f.window, "a1", "Mark as Unread");

        assert!(!stored_article(&f, f.w.a1).is_read);
        assert_eq!(f.state.borrow().selected_article, Some(f.w.a1), "the article stays open");
        assert_eq!(f.window.get_selected_article_id(), f.w.a1 as i32);
        assert!(!f.window.get_article_is_read(), "the view follows");
        assert_eq!(f.window.get_article_title().as_str(), "a1", "the view shows it");
        assert_eq!(f.window.get_focused_panel(), 0, "the pane stays");
    }

    #[test]
    fn mark_as_read_on_the_open_row_leaves_it_open_and_read() {
        let f = feed_a_fixture();
        click_row(&f.window, "a1");
        choose_for_row(&f.window, "a1", "Mark as Unread");

        choose_for_row(&f.window, "a1", "Mark as Read");

        assert!(stored_article(&f, f.w.a1).is_read);
        assert_eq!(f.state.borrow().selected_article, Some(f.w.a1));
        assert!(f.window.get_article_is_read());
    }

    #[test]
    fn mark_as_read_on_the_row_marks_an_article_read_that_mark_as_unread_set_unread() {
        let f = feed_a_fixture();
        click_row(&f.window, "a1");
        click_row(&f.window, "a2");
        assert!(stored_article(&f, f.w.a1).is_read, "the click read it");
        choose_for_row(&f.window, "a1", "Mark as Unread");
        assert!(!stored_article(&f, f.w.a1).is_read);

        choose_for_row(&f.window, "a1", "Mark as Read");

        assert!(stored_article(&f, f.w.a1).is_read);
        assert_eq!(f.state.borrow().selected_article, Some(f.w.a2), "a2 stays open");
    }

    #[test]
    fn star_and_unstar_on_the_open_row_change_the_view_star_at_once() {
        let f = feed_a_fixture();
        click_row(&f.window, "a2");
        assert!(!f.window.get_article_starred());

        choose_for_row(&f.window, "a2", "Star");
        assert!(f.window.get_article_starred(), "the view shows the star");
        assert!(stored_article(&f, f.w.a2).is_starred);

        choose_for_row(&f.window, "a1", "Unstar");
        assert!(f.window.get_article_starred(), "another row does not change the view");

        choose_for_row(&f.window, "a2", "Unstar");
        assert!(!f.window.get_article_starred());
        assert!(!stored_article(&f, f.w.a2).is_starred);
    }

    #[test]
    fn the_change_is_saved_at_once() {
        let f = feed_a_fixture();

        choose_for_row(&f.window, "a2", "Mark as Read");
        assert!(stored_article(&f, f.w.a2).is_read);
        choose_for_row(&f.window, "a2", "Star");
        assert!(stored_article(&f, f.w.a2).is_starred);
        choose_for_row(&f.window, "a2", "Mark as Unread");
        assert!(!stored_article(&f, f.w.a2).is_read);
        choose_for_row(&f.window, "a2", "Unstar");
        assert!(!stored_article(&f, f.w.a2).is_starred);
    }

    #[test]
    fn a_right_click_selects_no_row_opens_no_article_marks_nothing_read_and_changes_no_saved_key() {
        let f = feed_a_fixture();
        let keys = saved_keys(&f.state.borrow());
        let flags = world_flags(&f);

        for title in ["a1", "a2", "a3"] {
            open_article_menu(&f.window, title);
            crate::ui_test::close_menu(&f.window);
        }

        assert_eq!(f.state.borrow().selected_article, None);
        assert_eq!(f.window.get_selected_article_id(), -1);
        assert_eq!(world_flags(&f), flags);
        assert_eq!(saved_keys(&f.state.borrow()), keys);
        assert_eq!(f.state.borrow().selected, Selection::Feed(f.w.a));
    }

    #[test]
    fn the_row_the_feed_count_the_folder_the_source_the_total_and_the_header_change_at_once() {
        let f = feed_a_fixture();
        {
            let mut s = f.state.borrow_mut();
            second_source(&s);
            s.reload_sidebar();
        }
        ui_state::refresh(&f.window, &f.state.borrow());
        let counts = |f: &StarredFixture| {
            let s = f.state.borrow();
            (
                shown_unread(&s, SidebarKind::Feed, f.w.a),
                shown_unread(&s, SidebarKind::Folder, f.w.folder),
                shown_unread(&s, SidebarKind::Source, 1),
                f.window.get_sidebar_header_detail().to_string(),
                f.window.get_list_header_detail().to_string(),
            )
        };
        assert_eq!(counts(&f), (2, 2, 4, "4 unread".into(), "2 unread".into()));

        choose_for_row(&f.window, "a2", "Mark as Read");

        assert!(shown_row(&f, f.w.a2).is_read, "the row");
        assert_eq!(counts(&f), (1, 1, 3, "3 unread".into(), "1 unread".into()));

        choose_for_row(&f.window, "a2", "Mark as Unread");

        assert!(!shown_row(&f, f.w.a2).is_read);
        assert_eq!(counts(&f), (2, 2, 4, "4 unread".into(), "2 unread".into()));
    }

    #[test]
    fn the_starred_count_changes_only_for_a_starred_article_that_changes_its_read_state() {
        let f = feed_a_fixture();
        let starred = |f: &StarredFixture| {
            let (shown, stored) = f.counts();
            assert_eq!(shown, stored, "the row follows the store");
            shown
        };
        assert_eq!(starred(&f), 2, "a1 and b1");

        choose_for_row(&f.window, "a2", "Mark as Read");
        assert_eq!(starred(&f), 2, "a2 is not starred");

        choose_for_row(&f.window, "a1", "Mark as Read");
        assert_eq!(starred(&f), 1, "a1 is starred");

        choose_for_row(&f.window, "a3", "Mark as Unread");
        assert_eq!(starred(&f), 2, "a3 is starred and was read");

        choose_for_row(&f.window, "a2", "Mark as Unread");
        assert_eq!(starred(&f), 2, "a2 is not starred");

        choose_for_row(&f.window, "a2", "Star");
        assert_eq!(starred(&f), 3, "a2 is unread");

        choose_for_row(&f.window, "a1", "Mark as Unread");
        assert_eq!(starred(&f), 4, "a1 is starred and was read");

        choose_for_row(&f.window, "a1", "Unstar");
        assert_eq!(starred(&f), 3, "an unstarred unread row leaves the count");
    }

    #[test]
    fn a_read_row_stays_in_a_list_that_shows_unread_articles_only() {
        let f = starred_fixture();
        f.window.invoke_folder_selected(1, f.w.folder as i32);
        assert!(f.state.borrow().unread_only);
        assert_eq!(f.guids(), ["a1", "a2"], "a3 is read and hidden");

        choose_for_row(&f.window, "a1", "Mark as Read");

        assert_eq!(f.guids(), ["a1", "a2"], "the read row stays");
        assert!(shown_row(&f, f.w.a1).is_read);
        assert!(stored_article(&f, f.w.a1).is_read);
    }

    #[test]
    fn an_unstarred_row_stays_in_the_starred_list() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        assert_eq!(f.guids(), ["b1", "a1", "a3"]);

        choose_for_row(&f.window, "a1", "Unstar");

        assert_eq!(f.guids(), ["b1", "a1", "a3"], "the row stays");
        assert!(!shown_row(&f, f.w.a1).is_starred);
        assert!(!stored_article(&f, f.w.a1).is_starred);
    }

    #[test]
    fn the_menu_works_in_a_feed_a_folder_a_source_and_the_starred_list() {
        let f = starred_fixture();
        {
            let mut s = f.state.borrow_mut();
            let second = second_source(&s);
            let other = s.store.insert_feed_in_source("https://o.example/feed", None, second).unwrap();
            s.store.upsert_articles(&[article(other, "o1")]).unwrap();
            s.reload_sidebar();
        }
        let names = ["a feed", "a folder", "a source", "the Starred list"];
        for (index, name) in names.into_iter().enumerate() {
            match index {
                0 => f.window.invoke_feed_selected(f.w.a as i32),
                1 => f.window.invoke_folder_selected(1, f.w.folder as i32),
                2 => f.window.invoke_source_selected(1),
                _ => f.window.invoke_starred_selected(),
            }
            let first = f.state.borrow().current_articles[0].clone();
            let title = first.guid.clone();

            open_article_menu(&f.window, &title);
            let entries = open_menu_entries(&f.window);
            let entries: Vec<_> = entries.iter().map(|(t, e)| (t.as_str(), *e)).fold(Vec::new(), |mut u, e| {
                if !u.contains(&e) {
                    u.push(e);
                }
                u
            });
            let read = if first.is_read { "Mark as Unread" } else { "Mark as Read" };
            let star = if first.is_starred { "Unstar" } else { "Star" };
            assert_eq!(entries[..2], [(read, true), (star, true)], "{name}");
            assert_eq!(entries.len(), 7, "{name}");
            assert_eq!(entries[2].0, "Mark Below as Read", "{name}");
            let host = if first.feed_id == f.w.a { "a" } else { "b" };
            let select = format!("Select “https://{host}.example/feed” in Sidebar");
            assert_eq!((entries[3].0, entries[3].1), (select.as_str(), true), "{name}");
            let mark = format!("Mark All Read in “https://{host}.example/feed”");
            let has_unread = f.state.borrow().store.unread_count_for_feed(first.feed_id).unwrap() > 0;
            assert_eq!((entries[4].0, entries[4].1), (mark.as_str(), has_unread), "{name}");
            assert_eq!(entries[5..], [("Open in Browser", false), ("Copy Article URL", false)], "{name}: no link");
            crate::ui_test::close_menu(&f.window);

            choose_for_row(&f.window, &title, read);
            choose_for_row(&f.window, &title, star);

            let after = f.state.borrow().current_articles[0].clone();
            assert_eq!((after.is_read, after.is_starred), (!first.is_read, !first.is_starred), "{name}");
            let stored = f.state.borrow().store.get_articles_for_feed(first.feed_id).unwrap();
            let stored = stored.iter().find(|a| a.id == first.id).unwrap();
            assert_eq!((stored.is_read, stored.is_starred), (!first.is_read, !first.is_starred), "{name}: saved");
        }
    }

    #[test]
    fn a_menu_on_a_row_after_a_scroll_acts_on_that_row() {
        let f = starred_fixture();
        let dated = |i: u32| Article {
            published_at: Some(utc(2026, 7 + i / 28, 1 + i % 28, 9, 0)),
            ..article(f.w.a, &format!("g{i:02}"))
        };
        f.state.borrow().store.upsert_articles(&(0..40).map(dated).collect::<Vec<_>>()).unwrap();
        f.window.invoke_feed_selected(f.w.a as i32);
        assert_eq!(f.guids()[35], "g04");
        f.window.invoke_show_article_row(35);
        let starred_before: Vec<_> = f.state.borrow().store.get_articles_for_feed(f.w.a).unwrap().into_iter().filter(|a| a.is_starred).map(|a| a.guid).collect();

        choose_for_row(&f.window, "g04", "Star");

        let starred_after: Vec<_> = f.state.borrow().store.get_articles_for_feed(f.w.a).unwrap().into_iter().filter(|a| a.is_starred).map(|a| a.guid).collect();
        let added: Vec<_> = starred_after.iter().filter(|g| !starred_before.contains(g)).collect();
        assert_eq!(added, ["g04"]);
        assert_eq!(starred_after.len(), starred_before.len() + 1);
    }

    #[test]
    fn choosing_an_item_on_a_row_that_is_not_open_keeps_the_focused_pane_for_each_item() {
        let f = feed_a_fixture();
        click_row(&f.window, "a1");
        for pane in [0, 2] {
            for item in ["Star", "Unstar", "Mark as Read", "Mark as Unread"] {
                f.window.set_focused_panel(pane);
                choose_for_row(&f.window, "a2", item);
                assert_eq!(f.window.get_focused_panel(), pane, "{item} in pane {pane}");
            }
        }
        assert_eq!(f.state.borrow().selected_article, Some(f.w.a1));
    }

    #[test]
    fn an_item_for_an_article_that_is_not_in_the_list_does_nothing_and_does_not_panic() {
        let f = feed_a_fixture();
        let flags = world_flags(&f);
        let counts = f.counts();

        for id in [999_999, f.w.b1 as i32] {
            f.window.invoke_toggle_star_of(id);
            f.window.invoke_toggle_read_of(id);
        }

        assert_eq!(world_flags(&f), flags);
        assert_eq!(f.counts(), counts);
    }

    #[test]
    fn a_failed_write_of_an_article_item_changes_nothing_on_screen() {
        let db = TempDb(std::env::temp_dir().join(format!("r2s2-app-test-article-menu-{}.db", std::process::id())));
        let mut s = test_state();
        s.store = SqliteStore::open(&db.0).unwrap();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(feed, "x1"), article(feed, "x2")]).unwrap();
        s.reload_sidebar();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        connect_toggle_star(&window, &state);
        connect_toggle_read(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        window.invoke_feed_selected(feed as i32);
        let shown = |state: &Rc<RefCell<AppState>>| {
            let s = state.borrow();
            let rows: Vec<_> = (0..s.article_model.row_count()).filter_map(|r| s.article_model.row_data(r)).map(|r| (r.is_read, r.is_starred)).collect();
            (rows, shown_unread(&s, SidebarKind::Feed, feed), s.current_articles.iter().map(|a| (a.is_read, a.is_starred)).collect::<Vec<_>>())
        };
        let before = shown(&state);
        assert_eq!(before.1, 2);
        rusqlite::Connection::open(&db.0).unwrap().execute("DROP TABLE articles", []).unwrap();

        for item in ["Mark as Read", "Star"] {
            choose_for_row(&window, "x1", item);
        }

        assert_eq!(shown(&state), before);
    }

    #[test]
    fn the_context_menu_and_the_article_menu_run_one_code_path_for_star_and_mark_as_unread() {
        let snapshot = |f: &StarredFixture| {
            let s = f.state.borrow();
            let rows: Vec<_> = (0..s.article_model.row_count()).filter_map(|r| s.article_model.row_data(r)).map(|r| (r.id, r.is_read, r.is_starred)).collect();
            let sidebar: Vec<_> = s.feed_model.iter().map(|i| (i.title.to_string(), i.unread_count)).collect();
            (
                world_flags(f),
                rows,
                sidebar,
                f.window.get_article_starred(),
                f.window.get_article_is_read(),
                f.window.get_list_header_detail().to_string(),
                f.window.get_star_action().enabled,
            )
        };
        let through_the_article_menu = feed_a_fixture();
        click_row(&through_the_article_menu.window, "a2");
        crate::ui_test::click_menu_item(&through_the_article_menu.window, "Article", "Star");
        crate::ui_test::click_menu_item(&through_the_article_menu.window, "Article", "Mark as Unread");

        let through_the_context_menu = feed_a_fixture();
        click_row(&through_the_context_menu.window, "a2");
        choose_for_row(&through_the_context_menu.window, "a2", "Star");
        choose_for_row(&through_the_context_menu.window, "a2", "Mark as Unread");

        let (article, context) = (snapshot(&through_the_article_menu), snapshot(&through_the_context_menu));
        assert_eq!(article, context);
        assert!(article.0.contains(&(through_the_article_menu.w.a2, false, true)), "the change happened");
    }

    #[test]
    fn each_sidebar_row_context_menu_holds_the_items_of_its_kind() {
        let f = starred_fixture();
        let entries_of = |kind: SidebarKind, id: i64| {
            crate::ui_test::close_menu(&f.window);
            let row = f.state.borrow().feed_model.iter().position(|i| i.kind == kind && i64::from(i.id) == id).unwrap();
            feed_row_area(&f.window, row).mock_single_click(slint::platform::PointerEventButton::Right);
            let mut titles: Vec<String> = Vec::new();
            for (title, _) in open_menu_entries(&f.window) {
                if !titles.contains(&title) {
                    titles.push(title);
                }
            }
            crate::ui_test::close_menu(&f.window);
            titles
        };

        assert_eq!(entries_of(SidebarKind::Feed, f.w.a), ["Remove Feed", "Move to Folder", "Copy Feed URL"]);
        assert_eq!(entries_of(SidebarKind::Folder, f.w.folder), ["Rename Folder…", "Remove Folder"]);
        assert!(entries_of(SidebarKind::Starred, 0).is_empty(), "the Starred row has no menu");
    }

    // ── Mark Below as Read ──

    /// The title that stands for a separator in `article_menu_entries`.
    /// A separator is an entry of 9 pixels with no label.
    const SEPARATOR: &str = "-";

    /// The entries of the open menu in order, as (title, enabled), with the separators.
    fn article_menu_entries(window: &AppWindow) -> Vec<(String, bool)> {
        let query = |id: &str| i_slint_backend_testing::ElementQuery::from_root(window).match_id(id).find_all();
        let labels = query("MenuItemBase::label");
        let mut entries: Vec<(f32, String, bool)> = query("MenuItem::base")
            .iter()
            .filter_map(|base| {
                let y = base.absolute_position().y;
                if base.size().height < 5.0 {
                    return Some((y, SEPARATOR.to_string(), false));
                }
                let label = labels.iter().find(|l| (l.absolute_position().y - y).abs() < 0.5)?;
                Some((y, label.accessible_label()?.to_string(), item_enabled(label)))
            })
            .collect();
        entries.sort_by(|a, b| a.0.total_cmp(&b.0));
        entries.into_iter().map(|(_, title, enabled)| (title, enabled)).collect()
    }

    /// The entries of the context menu of a row, and then the menu is closed.
    fn context_entries(window: &AppWindow, title: &str) -> Vec<(String, bool)> {
        open_article_menu(window, title);
        let entries = article_menu_entries(window);
        crate::ui_test::close_menu(window);
        entries
    }

    /// Whether "Mark Below as Read" is enabled in the context menu of a row.
    fn below_enabled(window: &AppWindow, title: &str) -> bool {
        let entries = context_entries(window, title);
        entries.iter().find(|(t, _)| t == "Mark Below as Read").unwrap_or_else(|| panic!("no item in {entries:?}")).1
    }

    struct BelowFixture {
        state: Rc<RefCell<AppState>>,
        window: AppWindow,
        feed: i64,
        ids: Vec<i64>,
    }

    /// One feed with the articles "r0", "r1" and so on, newest first, selected in a window.
    /// The articles at the `read` indexes are read before the list loads.
    fn below_fixture(count: usize, read: &[usize]) -> BelowFixture {
        let mut s = test_state();
        let feed = s.store.insert_feed("https://r.example/feed", None).unwrap();
        let first = utc(2026, 1, 1, 0, 0);
        let batch: Vec<Article> = (0..count)
            .map(|i| Article {
                published_at: Some(first + chrono::Duration::minutes((count - i) as i64)),
                ..article(feed, &format!("r{i}"))
            })
            .collect();
        s.store.upsert_articles(&batch).unwrap();
        let stored = s.store.get_articles_for_feed(feed).unwrap();
        let ids: Vec<i64> = (0..count).map(|i| stored.iter().find(|a| a.guid == format!("r{i}")).unwrap().id).collect();
        for &i in read {
            s.store.mark_read(ids[i]).unwrap();
        }
        s.reload_sidebar();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        connect_navigate_article(&window, &state);
        connect_mark_all_read(&window, &state);
        connect_unread_filter(&window, &state);
        connect_toggle_star(&window, &state);
        connect_toggle_read(&window, &state);
        connect_mark_below_read(&window, &state);
        connect_mark_feed_read(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        window.invoke_feed_selected(feed as i32);
        BelowFixture { state, window, feed, ids }
    }

    impl BelowFixture {
        /// The stored read flag of each article, in the order of `ids`.
        fn stored_read(&self) -> Vec<bool> {
            let stored = self.state.borrow().store.get_articles_for_feed(self.feed).unwrap();
            self.ids.iter().map(|id| stored.iter().find(|a| a.id == *id).unwrap().is_read).collect()
        }

        /// The title and read flag of each row of the list, in the order that it shows.
        fn rows(&self) -> Vec<(String, bool)> {
            let s = self.state.borrow();
            (0..s.article_model.row_count())
                .filter_map(|row| s.article_model.row_data(row))
                .map(|r| (r.title.to_string(), r.is_read))
                .collect()
        }

        /// Adds an unread article that was published `seconds` after the start of the world, as a sync does.
        fn sync_in(&self, guid: &str, seconds: i64) {
            let mut s = self.state.borrow_mut();
            let published_at = Some(utc(2026, 1, 1, 0, 0) + chrono::Duration::seconds(seconds));
            s.store.upsert_articles(&[Article { published_at, ..article(self.feed, guid) }]).unwrap();
            apply_update_to_window(&mut s, UiUpdate::ArticlesAdded { feed_id: self.feed, articles: Vec::new() }, &self.window);
        }
    }

    #[test]
    fn the_menu_has_mark_below_as_read_right_after_star_with_no_separator_between() {
        let f = feed_a_fixture();
        let entries = context_entries(&f.window, "a1");
        assert_eq!(
            entries,
            [
                ("Mark as Read".to_string(), true),
                ("Unstar".to_string(), true),
                ("Mark Below as Read".to_string(), true),
                (SEPARATOR.to_string(), false),
                (SELECT_A.to_string(), true),
                (MARK_A.to_string(), true),
                (SEPARATOR.to_string(), false),
                ("Open in Browser".to_string(), false),
                (SEPARATOR.to_string(), false),
                ("Copy Article URL".to_string(), false),
            ]
        );
        assert!(entries[..3].iter().all(|(title, _)| title != SEPARATOR));
    }

    #[test]
    fn mark_below_marks_every_article_after_the_row_in_the_order_the_list_shows_kept_read_rows_included() {
        let f = below_fixture(6, &[0]);
        assert_eq!(f.rows().iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["r1", "r2", "r3", "r4", "r5", "r0"]);
        choose_for_row(&f.window, "r0", "Mark as Unread");
        click_row(&f.window, "r3");
        assert_eq!(f.stored_read(), [false, false, false, true, false, false], "r3 is read and open");

        choose_for_row(&f.window, "r1", "Mark Below as Read");

        assert_eq!(f.stored_read(), [true, false, true, true, true, true], "r0 is below r1 in the list, r1 stays");
        assert_eq!(
            f.rows(),
            [("r1".into(), false), ("r2".into(), true), ("r3".into(), true), ("r4".into(), true), ("r5".into(), true), ("r0".into(), true)]
        );
    }

    #[test]
    fn the_clicked_row_and_the_rows_above_it_stay_as_they_are() {
        let f = below_fixture(5, &[]);

        choose_for_row(&f.window, "r2", "Mark Below as Read");

        assert_eq!(f.stored_read(), [false, false, false, true, true]);
        assert_eq!(f.rows().iter().map(|r| r.1).collect::<Vec<_>>(), [false, false, false, true, true]);
    }

    #[test]
    fn the_marked_rows_stay_in_the_list_shown_as_read_also_under_the_unread_filter() {
        let f = starred_fixture();
        f.window.invoke_folder_selected(1, f.w.folder as i32);
        assert!(f.state.borrow().unread_only);
        assert_eq!(f.guids(), ["a1", "a2"]);

        choose_for_row(&f.window, "a1", "Mark Below as Read");

        assert_eq!(f.guids(), ["a1", "a2"], "the row stays");
        assert!(shown_row(&f, f.w.a2).is_read);
        assert!(stored_article(&f, f.w.a2).is_read);
        assert!(!shown_row(&f, f.w.a1).is_read);
        assert!(f.state.borrow().current_articles[1].is_read);
    }

    #[test]
    fn the_change_is_saved_at_once_and_every_count_changes_at_once() {
        let f = feed_a_fixture();
        {
            let mut s = f.state.borrow_mut();
            second_source(&s);
            s.reload_sidebar();
        }
        ui_state::refresh(&f.window, &f.state.borrow());
        let counts = |f: &StarredFixture| {
            let s = f.state.borrow();
            (
                shown_unread(&s, SidebarKind::Feed, f.w.a),
                shown_unread(&s, SidebarKind::Folder, f.w.folder),
                shown_unread(&s, SidebarKind::Source, 1),
                f.window.get_sidebar_header_detail().to_string(),
                f.window.get_list_header_detail().to_string(),
            )
        };
        assert_eq!(counts(&f), (2, 2, 4, "4 unread".into(), "2 unread".into()));

        choose_for_row(&f.window, "a1", "Mark Below as Read");

        assert!(stored_article(&f, f.w.a2).is_read, "saved");
        assert!(shown_row(&f, f.w.a2).is_read, "the row");
        assert_eq!(counts(&f), (1, 1, 3, "3 unread".into(), "1 unread".into()));
    }

    #[test]
    fn the_starred_count_and_the_header_count_change_only_for_the_articles_that_count_there() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        assert_eq!(f.guids(), ["b1", "a1", "a3"]);
        assert_eq!(f.counts(), (2, 2));
        assert_eq!(f.window.get_list_header_detail().as_str(), "2 unread");

        choose_for_row(&f.window, "b1", "Mark Below as Read");

        assert_eq!(f.counts(), (1, 1), "a1 is starred and unread");
        assert_eq!(f.window.get_list_header_detail().as_str(), "1 unread");

        let f = feed_a_fixture();
        choose_for_row(&f.window, "a1", "Mark Below as Read");

        assert!(stored_article(&f, f.w.a2).is_read);
        assert_eq!(f.counts(), (2, 2), "a2 is not starred, so the Starred count stays");
    }

    #[test]
    fn mark_below_does_not_count_an_unstarred_row_that_the_starred_list_keeps() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        choose_for_row(&f.window, "a1", "Unstar");
        assert_eq!(f.guids(), ["b1", "a1", "a3"], "a1 stays in the list");
        assert_eq!(f.counts(), (1, 1));
        assert_eq!(f.window.get_list_header_detail().as_str(), "1 unread");

        choose_for_row(&f.window, "b1", "Mark Below as Read");

        assert!(stored_article(&f, f.w.a1).is_read);
        assert!(shown_row(&f, f.w.a1).is_read);
        assert_eq!(f.counts(), (1, 1), "the unstarred row is not counted");
        assert_eq!(f.window.get_list_header_detail().as_str(), "1 unread");
    }

    #[test]
    fn the_open_article_becomes_read_when_its_row_is_below_the_clicked_row_and_not_when_it_is_above() {
        let f = below_fixture(5, &[]);
        click_row(&f.window, "r3");
        choose_for_row(&f.window, "r3", "Mark as Unread");
        assert!(!f.window.get_article_is_read());

        choose_for_row(&f.window, "r1", "Mark Below as Read");

        assert!(f.window.get_article_is_read(), "the open article is below the row");
        assert!(f.stored_read()[3]);
        assert_eq!(f.state.borrow().selected_article, Some(f.ids[3]));

        click_row(&f.window, "r1");
        choose_for_row(&f.window, "r1", "Mark as Unread");
        choose_for_row(&f.window, "r4", "Mark as Unread");
        assert!(!f.window.get_article_is_read());

        choose_for_row(&f.window, "r2", "Mark Below as Read");

        assert!(!f.window.get_article_is_read(), "the open article is above the row");
        assert!(!f.stored_read()[1]);
    }

    #[test]
    fn the_selection_the_open_article_and_the_focused_pane_do_not_change() {
        for pane in 0..3 {
            let f = below_fixture(4, &[]);
            click_row(&f.window, "r1");
            f.window.set_focused_panel(pane);
            let selected = f.state.borrow().selected.clone();

            choose_for_row(&f.window, "r0", "Mark Below as Read");

            assert!(f.stored_read()[3], "the item ran");
            assert_eq!(f.window.get_focused_panel(), pane, "pane {pane}");
            assert_eq!(f.state.borrow().selected, selected);
            assert_eq!(f.state.borrow().selected_article, Some(f.ids[1]));
            assert_eq!(f.window.get_selected_article_id(), f.ids[1] as i32);
        }
    }

    #[test]
    fn the_sidebar_rows_are_not_rebuilt_and_its_scroll_position_stays() {
        let f = below_fixture(4, &[]);
        {
            let s = f.state.borrow();
            let row = s.feed_model.iter().position(|i| i.kind == SidebarKind::Feed).unwrap();
            let mut item = s.feed_model.row_data(row).unwrap();
            item.title = "marker".into();
            s.feed_model.set_row_data(row, item);
        }

        choose_for_row(&f.window, "r0", "Mark Below as Read");

        let s = f.state.borrow();
        let feed_row = s.feed_model.iter().find(|i| i.kind == SidebarKind::Feed).unwrap();
        assert_eq!(feed_row.title.as_str(), "marker", "a rebuild would restore the stored title");
        assert_eq!(feed_row.unread_count, 1, "the count follows");
    }

    #[test]
    fn the_item_is_disabled_when_no_row_below_is_unread_and_for_the_last_row() {
        let f = feed_a_fixture();
        assert!(below_enabled(&f.window, "a1"), "a2 is below and unread");
        assert!(!below_enabled(&f.window, "a2"), "a3 below is read");
        assert!(!below_enabled(&f.window, "a3"), "the last row");

        let f = below_fixture(3, &[]);
        assert!(below_enabled(&f.window, "r0"));
        assert!(below_enabled(&f.window, "r1"));
        assert!(!below_enabled(&f.window, "r2"), "the last row");
    }

    #[test]
    fn the_disabled_item_shows_no_reason_in_the_context_menu_and_in_the_article_menu() {
        let f = feed_a_fixture();
        let titles: Vec<String> = context_entries(&f.window, "a3").into_iter().map(|(t, _)| t).collect();
        assert_eq!(titles, ["Mark as Unread", "Unstar", "Mark Below as Read", SEPARATOR, SELECT_A, MARK_A, SEPARATOR, "Open in Browser", SEPARATOR, "Copy Article URL"], "no reason text");

        click_row(&f.window, "a3");
        crate::ui_test::open_menu(&f.window, "Article");
        let entries = article_menu_entries(&f.window);
        let (below, enabled) = &entries[entries.len() - 4];
        assert_eq!((below.as_str(), *enabled), ("Mark Below as Read", false));
        let titles: Vec<&str> = entries.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(
            titles,
            ["Next Unread", "Mark All Read", "Open in Browser", "Unstar", "Mark as Unread", SEPARATOR, "Mark Below as Read", SELECT_A, MARK_A, "Copy Article URL"]
        );
        crate::ui_test::close_menu(&f.window);
        let action = f.window.get_mark_below_action();
        assert_eq!((action.enabled, action.reason.as_str()), (false, ""));
    }

    #[test]
    fn the_item_follows_each_path_that_changes_a_read_state() {
        let f = below_fixture(4, &[]);
        let check = |f: &BelowFixture, last: i32, step: &str| {
            assert_eq!(f.window.get_last_unread_row(), last, "{step}");
            assert_eq!(f.state.borrow().last_unread_row(), last, "{step}");
        };
        check(&f, 3, "start");

        click_row(&f.window, "r3");
        check(&f, 2, "a click on the last row");
        assert!(below_enabled(&f.window, "r1"));
        assert!(!below_enabled(&f.window, "r2"));

        let g = below_fixture(4, &[]);
        g.window.set_focused_panel(1);
        for step in 1..=3 {
            g.window.invoke_navigate_article(1);
            check(&g, 3, &format!("J, step {step}"));
        }
        g.window.invoke_navigate_article(1);
        check(&g, -1, "J onto the last row");

        g.window.invoke_toggle_unread_filter();
        g.window.invoke_toggle_unread_filter();
        check(&g, -1, "the filter with nothing unread");
        g.window.invoke_mark_all_read();
        check(&g, -1, "Mark All Read");

        choose_for_row(&g.window, "r2", "Mark as Unread");
        check(&g, 2, "Mark as Unread on a row");
        assert!(below_enabled(&g.window, "r1"), "r2 is below");
        assert!(!below_enabled(&g.window, "r2"));
        choose_for_row(&g.window, "r2", "Mark as Read");
        check(&g, -1, "Mark as Read of the last unread row");
        assert!(!below_enabled(&g.window, "r0"));

        g.sync_in("new", 600);
        check(&g, 0, "a sync that adds an unread article");
        assert_eq!(g.rows()[0], ("new".to_string(), false));
        choose_for_row(&g.window, "r2", "Mark as Unread");
        check(&g, 3, "r2 is the fourth row");
        g.window.invoke_toggle_unread_filter();
        check(&g, 1, "the filter hides the read rows");
        g.window.invoke_toggle_unread_filter();
        check(&g, 1, "the filter shows them again, unread rows first");
    }

    #[test]
    fn the_index_of_a_row_follows_the_rows_after_a_reload_that_adds_and_reorders_rows() {
        let f = below_fixture(4, &[]);
        assert!(below_enabled(&f.window, "r2"));
        assert!(!below_enabled(&f.window, "r3"));

        f.state.borrow().store.mark_read(f.ids[0]).unwrap();
        f.sync_in("new", 150);
        assert_eq!(f.rows().iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["r1", "new", "r2", "r3", "r0"]);

        assert!(below_enabled(&f.window, "r1"));
        assert!(below_enabled(&f.window, "new"), "r2 and r3 are below");
        assert!(below_enabled(&f.window, "r2"), "r3 is below");
        assert!(!below_enabled(&f.window, "r3"), "only the read r0 is below");
        assert!(!below_enabled(&f.window, "r0"), "the last row");
    }

    #[test]
    fn the_row_property_and_the_action_come_from_one_function() {
        let table: [(&[usize], &str, bool, bool, i32); 7] = [
            (&[], "r0", false, true, 2),
            (&[], "r1", false, true, 2),
            (&[], "r2", false, false, 1),
            (&[1], "r0", false, true, 1),
            (&[2], "r1", false, false, 0),
            (&[], "r2", true, false, 2),
            (&[], "r1", true, true, 2),
        ];
        for (read, open, unread_again, expected, last) in table {
            let f = below_fixture(3, read);
            click_row(&f.window, open);
            if unread_again {
                choose_for_row(&f.window, open, "Mark as Unread");
            }

            let action = f.window.get_mark_below_action().enabled;
            let item = below_enabled(&f.window, open);

            assert_eq!((action, item), (expected, expected), "{read:?} open {open} unread {unread_again}");
            assert_eq!(f.window.get_last_unread_row(), last, "{read:?} open {open}");
            assert_eq!(f.state.borrow().action_inputs().open_unread_below, expected);
        }
    }

    #[test]
    fn a_marked_open_article_with_no_row_in_the_list_gives_a_disabled_action() {
        let f = below_fixture(3, &[]);
        f.state.borrow_mut().selected_article = Some(999_999);

        let s = f.state.borrow();
        assert_eq!(s.last_unread_row(), 2);
        assert!(!s.action_inputs().open_unread_below);
        assert!(!crate::actions::actions(&s.action_inputs()).mark_below.enabled);
    }

    #[test]
    fn the_context_menu_entry_follows_last_unread_row_when_a_row_changes_under_it() {
        let f = feed_a_fixture();
        assert!(below_enabled(&f.window, "a1"));

        choose_for_row(&f.window, "a2", "Mark as Read");

        assert_eq!(f.window.get_last_unread_row(), 0);
        assert!(!below_enabled(&f.window, "a1"), "no unread row is below any more");

        choose_for_row(&f.window, "a2", "Mark as Unread");

        assert!(below_enabled(&f.window, "a1"));
    }

    #[test]
    fn a_list_of_20000_rows_marks_below_and_the_store_and_the_list_end_in_the_same_state() {
        let f = below_fixture(20_000, &[]);
        assert_eq!(f.window.get_last_unread_row(), 19_999);

        choose_for_row(&f.window, "r0", "Mark Below as Read");

        let stored = f.stored_read();
        assert!(!stored[0]);
        assert!(stored[1..].iter().all(|read| *read), "the store");
        let rows = f.rows();
        assert_eq!(rows.len(), 20_000);
        assert!(!rows[0].1);
        assert!(rows[1..].iter().all(|r| r.1), "the rows");
        assert!(f.state.borrow().current_articles[1..].iter().all(|a| a.is_read), "the list");
        let s = f.state.borrow();
        assert_eq!(shown_unread(&s, SidebarKind::Feed, f.feed), 1);
        assert_eq!(s.store.unread_count_for_feed(f.feed).unwrap(), 1);
    }

    #[test]
    fn a_reload_on_the_sync_path_while_the_menu_is_open_leaves_no_menu_entry_and_changes_nothing() {
        let f = below_fixture(4, &[]);
        open_article_menu(&f.window, "r0");
        assert_eq!(article_menu_entries(&f.window).len(), 10, "the menu is open");

        f.sync_in("new", 600);

        assert!(article_menu_entries(&f.window).is_empty(), "no entry is left");
        assert_eq!(f.stored_read(), [false; 4], "the menu changed nothing");
        assert!(f.rows().iter().all(|r| !r.1));
    }

    #[test]
    fn a_failed_write_of_mark_below_changes_nothing_on_screen() {
        let db = TempDb(std::env::temp_dir().join(format!("r2s2-app-test-mark-below-{}.db", std::process::id())));
        let mut s = test_state();
        s.store = SqliteStore::open(&db.0).unwrap();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(feed, "x1"), article(feed, "x2")]).unwrap();
        s.reload_sidebar();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        connect_mark_below_read(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        window.invoke_feed_selected(feed as i32);
        let shown = |state: &Rc<RefCell<AppState>>| {
            let s = state.borrow();
            let rows: Vec<_> = (0..s.article_model.row_count()).filter_map(|r| s.article_model.row_data(r)).map(|r| r.is_read).collect();
            (rows, shown_unread(&s, SidebarKind::Feed, feed), s.current_articles.iter().map(|a| a.is_read).collect::<Vec<_>>())
        };
        let before = shown(&state);
        assert_eq!(before.1, 2);
        rusqlite::Connection::open(&db.0).unwrap().execute("DROP TABLE articles", []).unwrap();

        choose_for_row(&window, "x1", "Mark Below as Read");

        assert_eq!(shown(&state), before);
    }

    #[test]
    fn the_article_menu_item_acts_on_the_open_article_and_is_disabled_with_none_open_or_none_below() {
        let f = below_fixture(4, &[]);
        let item = |f: &BelowFixture| {
            crate::ui_test::open_menu(&f.window, "Article");
            let entries = article_menu_entries(&f.window);
            crate::ui_test::close_menu(&f.window);
            entries.into_iter().find(|(t, _)| t == "Mark Below as Read").unwrap().1
        };
        assert!(!item(&f), "no article is open");

        click_row(&f.window, "r1");
        assert!(item(&f), "r2 and r3 are below the open row");

        crate::ui_test::click_menu_item(&f.window, "Article", "Mark Below as Read");

        assert_eq!(f.stored_read(), [false, true, true, true], "r0 above the open row stays");
        assert_eq!(f.state.borrow().selected_article, Some(f.ids[1]), "the article stays open");
        assert!(!item(&f), "none is unread below the open row any more");

        click_row(&f.window, "r3");
        assert!(!item(&f), "the last row");
    }

    #[test]
    fn mark_below_runs_one_code_path_for_the_article_menu_item_and_the_context_menu_item() {
        let snapshot = |f: &BelowFixture| {
            let s = f.state.borrow();
            let sidebar: Vec<_> = s.feed_model.iter().map(|i| (i.title.to_string(), i.unread_count)).collect();
            (
                f.stored_read(),
                f.rows(),
                sidebar,
                f.window.get_article_is_read(),
                f.window.get_last_unread_row(),
                f.window.get_mark_below_action().enabled,
                f.window.get_list_header_detail().to_string(),
                s.selected_article,
            )
        };
        let through_the_article_menu = below_fixture(5, &[]);
        click_row(&through_the_article_menu.window, "r1");
        crate::ui_test::click_menu_item(&through_the_article_menu.window, "Article", "Mark Below as Read");

        let through_the_context_menu = below_fixture(5, &[]);
        click_row(&through_the_context_menu.window, "r1");
        choose_for_row(&through_the_context_menu.window, "r1", "Mark Below as Read");

        let (article, context) = (snapshot(&through_the_article_menu), snapshot(&through_the_context_menu));
        assert_eq!(article, context);
        assert_eq!(article.0, [false, true, true, true, true], "the change happened");
    }

    #[test]
    fn mark_below_marks_read_an_article_that_mark_as_unread_set_unread() {
        let f = below_fixture(4, &[]);
        click_row(&f.window, "r2");
        choose_for_row(&f.window, "r2", "Mark as Unread");
        assert_eq!(f.stored_read(), [false; 4]);

        choose_for_row(&f.window, "r0", "Mark Below as Read");

        assert_eq!(f.stored_read(), [false, true, true, true], "r2 is read again");
        assert!(f.window.get_article_is_read());
    }

    // ── Select Feed in Sidebar ──

    /// The title of the item for the feed `a` of the world, which has no title.
    const SELECT_A: &str = "Select “https://a.example/feed” in Sidebar";
    const MARK_A: &str = "Mark All Read in “https://a.example/feed”";

    fn pane_scope_focused(window: &AppWindow) -> bool {
        i_slint_backend_testing::ElementRoot::root_element(window)
            .testable_property_value("pane-scope-focused")
            .is_some_and(|v| v == "true")
    }

    fn toolbar_button_focused(window: &AppWindow) -> bool {
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_type_name("ToolButton")
            .find_all()
            .iter()
            .any(|b| b.testable_property_value("focused").is_some_and(|v| v == "true"))
    }

    #[test]
    fn after_the_menu_closes_the_sidebar_pane_has_the_pane_scope_focus_also_when_a_toolbar_button_had_it() {
        let f = feed_a_fixture();
        crate::ui_test::press_key(&f.window, slint::platform::Key::Tab);
        assert!(toolbar_button_focused(&f.window), "a toolbar button holds the focus");
        assert!(!pane_scope_focused(&f.window));
        f.window.set_focused_panel(1);

        open_article_menu(&f.window, "a1");
        crate::ui_test::click(&menu_item(&f.window, SELECT_A));
        crate::ui_test::close_menu(&f.window);
        i_slint_backend_testing::mock_elapsed_time(10);

        assert_eq!(f.window.get_focused_panel(), 0, "the sidebar is the focused pane");
        assert!(pane_scope_focused(&f.window), "the pane scope has the keyboard focus");
        assert!(!toolbar_button_focused(&f.window), "the button gave it up");
    }

    #[test]
    fn show_sidebar_now_after_a_toggle_shows_the_sidebar_at_once_with_no_slide() {
        let window = crate::ui_test::new_window();
        crate::ui_test::show(&window);
        crate::ui_test::click_menu_item(&window, "View", "Hide Sidebar");
        i_slint_backend_testing::mock_elapsed_time(300);
        crate::ui_test::click_menu_item(&window, "View", "Show Sidebar");
        i_slint_backend_testing::mock_elapsed_time(300);
        crate::ui_test::click_menu_item(&window, "View", "Hide Sidebar");
        i_slint_backend_testing::mock_elapsed_time(300);
        assert_eq!(window.get_sidebar_drawn_width(), 0.0);

        window.invoke_show_sidebar_now();

        assert!(window.get_sidebar_visible());
        assert_eq!(window.get_sidebar_drawn_width(), 220.0, "no time has passed");
    }

    #[test]
    fn toggle_sidebar_still_slides_after_show_sidebar_now() {
        let window = crate::ui_test::new_window();
        crate::ui_test::show(&window);
        crate::ui_test::click_menu_item(&window, "View", "Hide Sidebar");
        i_slint_backend_testing::mock_elapsed_time(300);
        window.invoke_show_sidebar_now();
        assert_eq!(window.get_sidebar_drawn_width(), 220.0);

        crate::ui_test::click_menu_item(&window, "View", "Hide Sidebar");
        let at_once = window.get_sidebar_drawn_width();
        assert!(at_once > 0.0, "the hide slides: {at_once}");
        i_slint_backend_testing::mock_elapsed_time(300);
        assert_eq!(window.get_sidebar_drawn_width(), 0.0);

        crate::ui_test::click_menu_item(&window, "View", "Show Sidebar");
        let at_once = window.get_sidebar_drawn_width();
        assert!(at_once < 220.0, "the show slides: {at_once}");
        i_slint_backend_testing::mock_elapsed_time(300);
        assert_eq!(window.get_sidebar_drawn_width(), 220.0);
    }

    const SELECT_B: &str = "Select “https://b.example/feed” in Sidebar";
    const MARK_B: &str = "Mark All Read in “https://b.example/feed”";

    /// Chooses an item of the menu of a row, and lets the next turn of the event loop run.
    fn choose_select(f: &StarredFixture, row: &str, item: &str) {
        choose_for_row(&f.window, row, item);
        i_slint_backend_testing::mock_elapsed_time(10);
    }

    /// Clicks the sidebar row of a feed.
    fn click_feed_row(f: &StarredFixture, feed: i64) {
        let row = row_of_feed(&f.state.borrow(), feed);
        crate::ui_test::click(&feed_row_area(&f.window, row));
        i_slint_backend_testing::mock_elapsed_time(10);
    }

    /// The saved selection keys.
    fn saved_selection(f: &StarredFixture) -> Vec<Option<String>> {
        let s = f.state.borrow();
        ["selected_feed_id", "selected_folder_id", "selected_folder_source_id", "selected_source_id", "selected_article_id", "selected_starred"]
            .into_iter()
            .map(|key| s.store.session_load(key).unwrap())
            .collect()
    }

    /// What the window and the state show after a selection.
    #[derive(Debug, PartialEq)]
    struct Landing {
        selected: Selection,
        article: Option<i64>,
        window_article: i32,
        pane: i32,
        pane_scope: bool,
        guids: Vec<String>,
        header: (String, String),
        unread_only: bool,
        read: Vec<bool>,
        counts: (i32, i32),
        saved: Vec<Option<String>>,
    }

    fn landing(f: &StarredFixture) -> Landing {
        let s = f.state.borrow();
        Landing {
            selected: s.selected.clone(),
            article: s.selected_article,
            window_article: f.window.get_selected_article_id(),
            pane: f.window.get_focused_panel(),
            pane_scope: pane_scope_focused(&f.window),
            guids: guids(&s),
            header: (f.window.get_list_header_title().to_string(), f.window.get_list_header_detail().to_string()),
            unread_only: s.unread_only,
            read: s.current_articles.iter().map(|a| a.is_read).collect(),
            counts: (shown_unread(&s, SidebarKind::Feed, f.w.a), shown_unread(&s, SidebarKind::Starred, 0)),
            saved: {
                drop(s);
                saved_selection(f)
            },
        }
    }

    /// The sidebar row title of a feed, as the model holds it.
    fn row_title(f: &StarredFixture, feed: i64) -> String {
        let s = f.state.borrow();
        s.feed_model.iter().find(|i| i.kind == SidebarKind::Feed && i.id == feed as i32).unwrap().title.to_string()
    }

    #[test]
    fn the_menu_has_a_separator_then_select_in_sidebar_with_the_quoted_feed_name() {
        let f = feed_a_fixture();
        f.window.invoke_starred_selected();

        let entries = context_entries(&f.window, "b1");

        assert_eq!(entries[3..6], [(SEPARATOR.to_string(), false), (SELECT_B.to_string(), true), (MARK_B.to_string(), true)]);
        assert_eq!(entries.len(), 10, "the groups of Open in Browser and Copy Article URL follow");
        assert!(SELECT_B.contains('\u{201c}') && SELECT_B.contains('\u{201d}'), "the quotes are curly");
    }

    #[test]
    fn the_title_holds_the_feed_url_while_the_feed_has_no_title_and_follows_a_title_that_arrives() {
        let f = feed_a_fixture();
        assert_eq!(context_entries(&f.window, "a1")[4].0, SELECT_A);
        assert_eq!(context_entries(&f.window, "a1")[5].0, MARK_A);

        let title = UiUpdate::FeedMetaUpdated { feed_id: f.w.a, title: "Alpha".into(), site_url: None };
        apply_update_to_window(&mut f.state.borrow_mut(), title, &f.window);

        assert_eq!(context_entries(&f.window, "a1")[4].0, "Select “Alpha” in Sidebar");
        assert_eq!(context_entries(&f.window, "a2")[4].0, "Select “Alpha” in Sidebar");
        assert_eq!(context_entries(&f.window, "a2")[5].0, "Mark All Read in “Alpha”");
    }

    #[test]
    fn a_long_feed_url_as_the_name_is_not_cut_in_the_context_menu_title_and_in_the_article_menu_title() {
        let f = feed_a_fixture();
        let url = format!("https://{}.example/feed", "a-very-long-host-name".repeat(8));
        let feed = {
            let mut s = f.state.borrow_mut();
            let feed = s.store.insert_feed(&url, None).unwrap();
            s.store.upsert_articles(&[article(feed, "l1")]).unwrap();
            s.reload_sidebar();
            feed
        };
        f.window.invoke_feed_selected(feed as i32);
        let title = format!("Select “{url}” in Sidebar");

        let select = |entries: Vec<(String, bool)>| entries.into_iter().find(|(t, _)| t.starts_with("Select “")).unwrap().0;
        assert_eq!(select(context_entries(&f.window, "l1")), title);

        click_row(&f.window, "l1");
        crate::ui_test::open_menu(&f.window, "Article");
        assert_eq!(select(article_menu_entries(&f.window)), title);
    }

    #[test]
    fn choosing_select_in_sidebar_with_a_real_menu_click_resets_the_article_model_and_does_not_panic_and_the_list_is_loaded_again() {
        let f = feed_a_fixture();
        let date = Some(utc(2026, 6, 6, 9, 0));
        f.state.borrow().store.upsert_articles(&[Article { published_at: date, ..article(f.w.a, "a4") }]).unwrap();
        assert_eq!(f.guids(), ["a1", "a2", "a3"], "the list has not seen a4");

        choose_select(&f, "a2", SELECT_A);

        assert_eq!(f.guids(), ["a4", "a1", "a2", "a3"], "the list loaded again");
        assert_eq!(f.state.borrow().selected, Selection::Feed(f.w.a));
    }

    #[test]
    fn the_item_selects_the_feed_makes_the_sidebar_the_focused_pane_and_opens_its_first_unread_article() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.set_focused_panel(1);
        assert_eq!(f.guids(), ["b1", "a1", "a3"]);

        choose_select(&f, "a3", SELECT_A);

        assert_eq!(f.state.borrow().selected, Selection::Feed(f.w.a));
        assert_eq!(f.window.get_selected_feed_id(), f.w.a as i32, "the sidebar shows the row selected");
        assert_eq!(f.guids(), ["a1", "a2", "a3"]);
        assert_eq!(f.window.get_focused_panel(), 0);
        assert!(pane_scope_focused(&f.window));
        assert_eq!(f.state.borrow().selected_article, Some(f.w.a1), "the first unread article");
        assert_eq!(f.window.get_selected_article_id(), f.w.a1 as i32);
        assert!(f.window.get_article_has_content());
        assert!(stored_article(&f, f.w.a1).is_read, "it became read");
    }

    #[test]
    fn the_article_falls_back_to_the_top_article_when_none_is_unread_and_it_becomes_read() {
        let f = starred_fixture();
        f.state.borrow().store.mark_all_read_feed(f.w.a).unwrap();
        f.window.invoke_starred_selected();

        choose_select(&f, "a3", SELECT_A);

        assert_eq!(f.state.borrow().selected, Selection::Feed(f.w.a));
        assert_eq!(f.state.borrow().selected_article, Some(f.w.a1), "the top article");
        assert!(f.state.borrow().current_articles[0].is_read);
        assert!(f.window.get_article_is_read());
    }

    #[test]
    fn the_item_runs_the_lines_of_a_click_on_the_feed_row() {
        let by_click = starred_fixture();
        by_click.window.invoke_starred_selected();
        click_feed_row(&by_click, by_click.w.a);
        let clicked = landing(&by_click);

        let by_item = starred_fixture();
        by_item.window.invoke_starred_selected();
        choose_select(&by_item, "a3", SELECT_A);

        assert_eq!(landing(&by_item), clicked);
        assert_eq!(clicked.selected, Selection::Feed(by_item.w.a), "the click selected the feed");
        assert_eq!(clicked.article, Some(by_item.w.a1));
    }

    #[test]
    fn the_item_saves_the_selection_keys_as_a_click_does() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        assert_eq!(saved_selection(&f)[5].as_deref(), Some("true"));

        choose_select(&f, "a3", SELECT_A);

        let a = f.w.a.to_string();
        let keys: Vec<_> = saved_selection(&f).into_iter().map(Option::unwrap).collect();
        assert_eq!(keys[0], a);
        assert_eq!(keys[1..4], ["-2", "-1", "-1"]);
        assert_eq!(keys[5], "false");
    }

    #[test]
    fn the_item_expands_a_collapsed_folder_and_saves_the_state() {
        let f = starred_fixture();
        {
            let mut s = f.state.borrow_mut();
            s.store.set_folder_expanded(f.w.folder, false).unwrap();
            s.reload_sidebar();
            let rows: Vec<_> = s.feed_model.iter().filter(|i| i.kind == SidebarKind::Feed).map(|i| i.id).collect();
            assert_eq!(rows, [f.w.b as i32], "the feed a is hidden");
        }
        f.window.invoke_starred_selected();

        choose_select(&f, "a1", SELECT_A);

        assert!(f.state.borrow().store.get_folder_expanded(f.w.folder).unwrap(), "saved");
        let s = f.state.borrow();
        assert_eq!(s.selected, Selection::Feed(f.w.a));
        assert!(s.selected_row().is_some(), "the row shows and is selected");
        assert_eq!(f.window.get_selected_feed_id(), f.w.a as i32);
    }

    /// Two sources: the local one with the feeds a and b, and "Second" with the feed `s` that holds the starred article "s1".
    fn two_source_fixture() -> (StarredFixture, i64, i64) {
        let f = starred_fixture();
        let (second, feed) = {
            let mut s = f.state.borrow_mut();
            let second = second_source(&s);
            let feed = s.store.insert_feed_in_source("https://s.example/feed", None, second).unwrap();
            s.store.upsert_articles(&[article(feed, "s1")]).unwrap();
            let id = stored_id(&s, feed, "s1");
            s.store.set_starred(id, true).unwrap();
            s.reload_sidebar();
            (second, feed)
        };
        (f, second, feed)
    }

    #[test]
    fn the_item_expands_a_collapsed_source_and_saves_the_state_with_two_sources() {
        let (f, second, feed) = two_source_fixture();
        {
            let mut s = f.state.borrow_mut();
            s.store.set_source_expanded(second, false).unwrap();
            s.reload_sidebar();
            assert!(s.feed_model.iter().all(|i| i.kind != SidebarKind::Feed || i.id != feed as i32), "the feed is hidden");
        }
        f.window.invoke_starred_selected();

        choose_select(&f, "s1", "Select “https://s.example/feed” in Sidebar");

        let s = f.state.borrow();
        assert!(s.store.get_sources().unwrap().iter().find(|x| x.id == second).unwrap().expanded, "saved");
        assert_eq!(s.selected, Selection::Feed(feed));
        assert!(s.selected_row().is_some());
    }

    #[test]
    fn the_item_writes_no_source_state_with_one_source_and_logs_no_warning() {
        let f = starred_fixture();
        {
            let mut s = f.state.borrow_mut();
            s.store.set_source_expanded(LOCAL_SOURCE_ID, false).unwrap();
            s.reload_sidebar();
        }
        f.window.invoke_starred_selected();
        record_warnings();

        choose_select(&f, "a1", SELECT_A);

        let s = f.state.borrow();
        assert!(!s.store.get_sources().unwrap()[0].expanded, "the saved source state is as it was");
        assert_eq!(s.selected, Selection::Feed(f.w.a));
        assert_eq!(recorded_warnings(), Vec::<String>::new());
    }

    #[test]
    fn the_item_for_a_feed_in_unfiled_writes_no_folder_state_and_logs_no_warning() {
        let f = starred_fixture();
        {
            let mut s = f.state.borrow_mut();
            let unfiled = s.source_states[0].folder_states.iter_mut().find(|fs| fs.folder.id == UNFILED_FOLDER_ID).unwrap();
            unfiled.expanded = false;
        }
        f.window.invoke_starred_selected();
        record_warnings();

        choose_select(&f, "b1", SELECT_B);

        assert_eq!(f.state.borrow().selected, Selection::Feed(f.w.b));
        assert_eq!(recorded_warnings(), Vec::<String>::new(), "no write of folder -1");
    }

    #[test]
    fn the_item_does_not_reload_the_sidebar_when_nothing_is_collapsed() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        {
            let s = f.state.borrow();
            let row = s.sidebar_row(SidebarKind::Feed, 1, f.w.a as i32).unwrap();
            let mut item = s.feed_model.row_data(row).unwrap();
            item.title = "STALE".into();
            s.feed_model.set_row_data(row, item);
        }

        choose_select(&f, "a1", SELECT_A);

        assert_eq!(row_title(&f, f.w.a), "STALE", "no reload ran");
        assert_eq!(f.state.borrow().selected, Selection::Feed(f.w.a));
        assert!(!f.state.borrow_mut().expand_to_feed(f.w.a), "nothing to expand");
    }

    #[test]
    fn expand_to_feed_expands_the_folder_and_the_source_and_says_whether_it_rebuilt_the_sidebar() {
        let (f, second, feed) = two_source_fixture();
        let mut s = f.state.borrow_mut();
        s.store.set_source_expanded(LOCAL_SOURCE_ID, false).unwrap();
        s.store.set_folder_expanded(f.w.folder, false).unwrap();
        s.store.set_source_expanded(second, false).unwrap();
        s.reload_sidebar();
        assert!(s.sidebar_row(SidebarKind::Feed, 1, f.w.a as i32).is_none());

        assert!(s.expand_to_feed(f.w.a), "the folder and the source were shut");
        assert!(s.store.get_folder_expanded(f.w.folder).unwrap());
        assert!(s.store.get_sources().unwrap().iter().find(|x| x.id == LOCAL_SOURCE_ID).unwrap().expanded);
        assert!(s.sidebar_row(SidebarKind::Feed, 1, f.w.a as i32).is_some());
        assert!(!s.expand_to_feed(f.w.a), "nothing is shut now");
        assert!(!s.store.get_sources().unwrap().iter().find(|x| x.id == second).unwrap().expanded, "other sources stay");
        assert!(!s.expand_to_feed(feed + 100), "an unknown feed");
    }

    #[test]
    fn the_item_shows_a_hidden_sidebar_with_no_animation_and_keeps_the_saved_width() {
        let f = feed_a_fixture();
        let width = f.window.get_sidebar_width();
        crate::ui_test::click_menu_item(&f.window, "View", "Hide Sidebar");
        i_slint_backend_testing::mock_elapsed_time(300);
        assert_eq!(f.window.get_sidebar_drawn_width(), 0.0);

        choose_for_row(&f.window, "a1", SELECT_A);

        assert!(f.window.get_sidebar_visible());
        assert_eq!(f.window.get_sidebar_drawn_width(), width, "drawn in full before any time passes");
        assert_eq!(f.window.get_sidebar_width(), width);
    }

    #[test]
    fn the_item_shows_the_sidebar_and_a_saved_hidden_state_follows_at_quit() {
        let f = feed_a_fixture();
        crate::ui_test::click_menu_item(&f.window, "View", "Hide Sidebar");
        save_session(&f.window, &f.state.borrow().store);
        assert_eq!(f.state.borrow().store.session_load("sidebar_visible").unwrap().as_deref(), Some("false"));

        choose_select(&f, "a1", SELECT_A);

        save_session(&f.window, &f.state.borrow().store);
        assert_eq!(f.state.borrow().store.session_load("sidebar_visible").unwrap().as_deref(), Some("true"));
    }

    /// A sidebar of many rows: "Top" with 30 feeds, and "Bottom" with 30 feeds and the starred article "z1" in the last one.
    fn tall_starred_fixture() -> (StarredFixture, i64, i64) {
        let f = starred_fixture();
        let (bottom, last) = {
            let mut s = f.state.borrow_mut();
            let top = s.store.insert_folder("Top").unwrap();
            let bottom = s.store.insert_folder("Bottom").unwrap();
            for i in 0..30 {
                s.store.insert_feed(&format!("https://t{i}.example/feed"), Some(top)).unwrap();
            }
            let feeds: Vec<i64> = (0..30)
                .map(|i| s.store.insert_feed(&format!("https://u{i}.example/feed"), Some(bottom)).unwrap())
                .collect();
            let last = *feeds.last().unwrap();
            s.store.upsert_articles(&[article(last, "z1")]).unwrap();
            let id = stored_id(&s, last, "z1");
            s.store.set_starred(id, true).unwrap();
            s.store.set_folder_expanded(bottom, false).unwrap();
            s.reload_sidebar();
            (bottom, last)
        };
        f.window.invoke_starred_selected();
        (f, bottom, last)
    }

    fn feed_row_in_view(f: &StarredFixture, feed: i64) -> bool {
        let row = f.state.borrow().selected_row().unwrap_or_else(|| panic!("feed {feed} has no row"));
        sidebar_row_y(&f.window, row).is_some_and(|y| y >= sidebar_header_bottom(&f.window) && y + 32.0 <= 700.0)
    }

    #[test]
    fn the_sidebar_scrolls_to_the_row_of_a_tall_sidebar_also_after_an_expand() {
        let (f, bottom, last) = tall_starred_fixture();
        assert!(!f.state.borrow().store.get_folder_expanded(bottom).unwrap());

        choose_select(&f, "z1", "Select “https://u29.example/feed” in Sidebar");

        assert_eq!(f.state.borrow().selected, Selection::Feed(last));
        assert!(feed_row_in_view(&f, last), "the row is fully visible");
    }

    #[test]
    fn the_sidebar_scrolls_to_the_row_after_it_was_hidden_and_shown_by_the_item() {
        let (f, _, last) = tall_starred_fixture();
        crate::ui_test::click_menu_item(&f.window, "View", "Hide Sidebar");
        i_slint_backend_testing::mock_elapsed_time(300);

        choose_select(&f, "z1", "Select “https://u29.example/feed” in Sidebar");

        assert!(f.window.get_sidebar_visible());
        assert!(feed_row_in_view(&f, last), "the row is fully visible");
    }

    #[test]
    fn the_feed_that_is_already_selected_loads_its_list_again() {
        let f = feed_a_fixture();
        f.state.borrow().store.upsert_articles(&[Article { published_at: Some(utc(2026, 6, 6, 9, 0)), ..article(f.w.a, "a4") }]).unwrap();
        click_row(&f.window, "a2");

        choose_select(&f, "a2", SELECT_A);

        assert_eq!(f.guids(), ["a4", "a1", "a2", "a3"]);
        let a4 = stored_id(&f.state.borrow(), f.w.a, "a4");
        assert_eq!(f.state.borrow().selected_article, Some(a4), "the first unread article opens, as a click on the row does");
    }

    #[test]
    fn select_in_sidebar_works_from_the_starred_list_a_folder_a_source_and_a_feed_list() {
        for (index, name) in ["a feed", "a folder", "a source", "the Starred list"].into_iter().enumerate() {
            let f = starred_fixture();
            let (row, item, feed) = if index == 0 { ("b1", SELECT_B, f.w.b) } else { ("a1", SELECT_A, f.w.a) };
            match index {
                0 => f.window.invoke_feed_selected(f.w.b as i32),
                1 => f.window.invoke_folder_selected(1, f.w.folder as i32),
                2 => f.window.invoke_source_selected(1),
                _ => f.window.invoke_starred_selected(),
            }

            choose_select(&f, row, item);

            assert_eq!(f.state.borrow().selected, Selection::Feed(feed), "{name}");
            assert_eq!(f.window.get_selected_feed_id(), feed as i32, "{name}");
        }
    }

    #[test]
    fn the_item_works_with_one_source_and_with_two() {
        for sources in [1, 2] {
            let (f, second, _) = two_source_fixture();
            {
                let mut s = f.state.borrow_mut();
                if sources == 1 {
                    s.store.delete_source(second).unwrap();
                } else {
                    s.store.set_source_expanded(LOCAL_SOURCE_ID, false).unwrap();
                }
                s.store.set_folder_expanded(f.w.folder, false).unwrap();
                s.reload_sidebar();
                assert_eq!(s.source_states.len(), sources);
            }
            f.window.invoke_starred_selected();

            choose_select(&f, "a1", SELECT_A);

            let s = f.state.borrow();
            let row = s.selected_row().unwrap_or_else(|| panic!("{sources} sources: no row"));
            let indent = s.feed_model.row_data(row).unwrap().indent;
            assert_eq!(indent, if sources == 1 { 1 } else { 2 }, "{sources} sources");
            assert_eq!(s.selected, Selection::Feed(f.w.a), "{sources} sources");
        }
    }

    #[test]
    fn the_item_for_a_feed_that_is_gone_or_an_article_that_is_gone_does_nothing() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        let before = landing(&f);

        f.window.invoke_select_feed_in_sidebar(999_999);
        assert_eq!(landing(&f), before, "an unknown article");

        f.state.borrow_mut().source_states.clear();
        f.window.invoke_select_feed_in_sidebar(f.w.a1 as i32);
        assert_eq!(landing(&f), before, "a feed that no source lists");
    }

    #[test]
    fn the_item_closes_the_open_article_first_and_then_opens_the_first_unread_one() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        click_row(&f.window, "b1");
        assert_eq!(f.state.borrow().selected_article, Some(f.w.b1));

        choose_select(&f, "a3", SELECT_A);

        assert_eq!(f.state.borrow().selected_article, Some(f.w.a1), "b1 closed, a1 opened");
        assert_eq!(f.window.get_article_title().as_str(), "a1");
    }

    #[test]
    fn the_item_sets_the_default_filter_again_for_the_feed_also_when_the_list_was_filtered_before() {
        let f = feed_a_fixture();
        f.window.invoke_toggle_unread_filter();
        assert!(f.state.borrow().unread_only);
        assert_eq!(f.guids(), ["a1", "a2"]);

        choose_select(&f, "a1", SELECT_A);

        assert!(!f.state.borrow().unread_only, "a feed shows all articles by default");
        assert!(!f.window.get_unread_only());
        assert_eq!(f.guids(), ["a1", "a2", "a3"]);

        f.window.invoke_folder_selected(1, f.w.folder as i32);
        assert!(f.state.borrow().unread_only);
        choose_select(&f, "a2", SELECT_A);
        assert!(!f.state.borrow().unread_only);
    }

    #[test]
    fn a_drag_state_of_the_sidebar_is_cleared_when_the_item_reloads_the_sidebar() {
        let f = starred_fixture();
        {
            let mut s = f.state.borrow_mut();
            s.store.set_folder_expanded(f.w.folder, false).unwrap();
            s.reload_sidebar();
        }
        f.window.invoke_starred_selected();
        let from = row_of_feed(&f.state.borrow(), f.w.b);
        let (x, y) = row_point(&f.window, from);
        crate::ui_test::start_drag(&f.window, x, y);
        assert_eq!(dragged_feed(&f.window), f.w.b as i32, "a drag is on");

        f.window.invoke_select_feed_in_sidebar(f.w.a1 as i32);

        assert_eq!(dragged_feed(&f.window), -1, "the reload ended the drag");
    }

    /// The text and the state of the item of the Article menu that is `from_end` places from the end.
    fn article_menu_item(from_end: usize) -> impl Fn(&StarredFixture) -> (String, bool) {
        move |f| {
            crate::ui_test::open_menu(&f.window, "Article");
            let entries = article_menu_entries(&f.window);
            crate::ui_test::close_menu(&f.window);
            entries[entries.len() - 1 - from_end].clone()
        }
    }

    /// The text and the state of the Select item of the Article menu.
    fn article_menu_select() -> impl Fn(&StarredFixture) -> (String, bool) {
        article_menu_item(2)
    }

    #[test]
    fn the_article_menu_item_is_disabled_with_no_article_open_and_names_the_feed_of_the_open_article() {
        let f = feed_a_fixture();
        let item = article_menu_select();
        assert_eq!(item(&f), ("Select Feed in Sidebar".to_string(), false), "no article is open");
        assert!(!f.window.get_select_in_sidebar_action().enabled);

        click_row(&f.window, "a2");

        assert_eq!(item(&f), (SELECT_A.to_string(), true));
        assert_eq!(f.window.get_article_feed_name().as_str(), "https://a.example/feed");
        assert!(f.window.get_select_in_sidebar_action().enabled);
    }

    #[test]
    fn the_article_menu_title_follows_the_open_article_and_a_new_feed_title() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        let item = article_menu_select();
        click_row(&f.window, "a1");
        assert_eq!(item(&f).0, SELECT_A);

        click_row(&f.window, "b1");
        assert_eq!(item(&f).0, SELECT_B, "another article");

        let title = UiUpdate::FeedMetaUpdated { feed_id: f.w.b, title: "Beta".into(), site_url: None };
        apply_update_to_window(&mut f.state.borrow_mut(), title, &f.window);
        assert_eq!(item(&f).0, "Select “Beta” in Sidebar", "a new title");
    }

    #[test]
    fn select_in_sidebar_runs_one_code_path_for_the_article_menu_item_and_the_context_menu_item() {
        let through_the_article_menu = starred_fixture();
        through_the_article_menu.window.invoke_starred_selected();
        click_row(&through_the_article_menu.window, "a3");
        crate::ui_test::click_menu_item(&through_the_article_menu.window, "Article", SELECT_A);
        i_slint_backend_testing::mock_elapsed_time(10);

        let through_the_context_menu = starred_fixture();
        through_the_context_menu.window.invoke_starred_selected();
        click_row(&through_the_context_menu.window, "a3");
        choose_select(&through_the_context_menu, "a3", SELECT_A);

        let (article, context) = (landing(&through_the_article_menu), landing(&through_the_context_menu));
        assert_eq!(article, context);
        assert_eq!(article.selected, Selection::Feed(through_the_article_menu.w.a), "the change happened");
    }

    #[test]
    fn the_right_click_still_changes_no_selection_and_no_focus_until_the_item_runs() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        f.window.set_focused_panel(1);
        let before = landing(&f);

        open_article_menu(&f.window, "a3");
        assert!(article_menu_entries(&f.window).iter().any(|(t, _)| t == SELECT_A), "the menu is open");
        crate::ui_test::close_menu(&f.window);
        assert_eq!(landing(&f), before);

        choose_select(&f, "a3", SELECT_A);

        assert_ne!(landing(&f), before);
        assert_eq!(f.window.get_focused_panel(), 0);
    }

    // ── Mark All Read in the feed ──

    /// The `feed_has_unread` flag of each row of the list, in the order that it shows.
    fn row_flags(state: &Rc<RefCell<AppState>>) -> Vec<bool> {
        let s = state.borrow();
        (0..s.article_model.row_count()).filter_map(|row| s.article_model.row_data(row)).map(|r| r.feed_has_unread).collect()
    }

    /// The state of the "Mark All Read in" item in the context menu of a row.
    fn mark_feed_item(window: &AppWindow, title: &str) -> (String, bool) {
        context_entries(window, title).into_iter().find(|(t, _)| t.starts_with("Mark All Read in")).unwrap()
    }

    #[test]
    fn the_menu_has_mark_all_read_in_the_quoted_feed_name_after_select_with_no_separator_between() {
        let f = feed_a_fixture();

        let entries = context_entries(&f.window, "a1");

        assert_eq!(entries[3..6], [(SEPARATOR.to_string(), false), (SELECT_A.to_string(), true), (MARK_A.to_string(), true)]);
        assert_eq!(entries.len(), 10, "the groups of Open in Browser and Copy Article URL follow");
        assert!(MARK_A.contains('\u{201c}') && MARK_A.contains('\u{201d}'), "the quotes are curly");
    }

    #[test]
    fn a_long_feed_url_as_the_name_is_not_cut_in_the_mark_all_read_titles_of_both_menus() {
        let f = feed_a_fixture();
        let url = format!("https://{}.example/feed", "a-very-long-host-name".repeat(8));
        let feed = {
            let mut s = f.state.borrow_mut();
            let feed = s.store.insert_feed(&url, None).unwrap();
            s.store.upsert_articles(&[article(feed, "l1")]).unwrap();
            s.reload_sidebar();
            feed
        };
        f.window.invoke_feed_selected(feed as i32);
        let title = format!("Mark All Read in “{url}”");

        assert_eq!(mark_feed_item(&f.window, "l1").0, title);

        click_row(&f.window, "l1");
        crate::ui_test::open_menu(&f.window, "Article");
        let entries = article_menu_entries(&f.window);
        assert_eq!(entries.iter().find(|(t, _)| t.starts_with("Mark All Read in")).unwrap().0, title);
    }

    #[test]
    fn the_item_is_disabled_when_the_unread_count_of_the_feed_is_zero_and_enabled_when_it_is_not() {
        let f = below_fixture(2, &[]);
        assert!(mark_feed_item(&f.window, "r0").1);
        assert!(mark_feed_item(&f.window, "r1").1);

        let all_read = below_fixture(2, &[0, 1]);
        assert!(!mark_feed_item(&all_read.window, "r0").1);
        assert!(!mark_feed_item(&all_read.window, "r1").1);
        assert_eq!(mark_feed_item(&all_read.window, "r0").0, "Mark All Read in “https://r.example/feed”", "no reason text");
    }

    #[test]
    fn the_state_follows_a_count_that_reaches_zero_or_leaves_it_and_a_sync_that_adds_an_article() {
        let f = below_fixture(2, &[]);
        let enabled = |f: &BelowFixture| (mark_feed_item(&f.window, "r0").1, mark_feed_item(&f.window, "r1").1);
        assert_eq!(enabled(&f), (true, true));

        choose_for_row(&f.window, "r0", "Mark as Read");
        assert_eq!(enabled(&f), (true, true), "r1 is unread");
        choose_for_row(&f.window, "r1", "Mark as Read");
        assert_eq!(enabled(&f), (false, false), "the count reached zero and the list did not reload");
        assert_eq!(row_flags(&f.state), [false, false]);

        choose_for_row(&f.window, "r1", "Mark as Unread");
        assert_eq!(enabled(&f), (true, true), "the count left zero");

        let count = |unread| UiUpdate::UnreadCountChanged { feed_id: f.feed, unread };
        apply_update_to_window(&mut f.state.borrow_mut(), count(0), &f.window);
        assert_eq!(enabled(&f), (false, false), "a count that the sync sets to zero");
        apply_update_to_window(&mut f.state.borrow_mut(), count(3), &f.window);
        assert_eq!(enabled(&f), (true, true), "a count that the sync raises");
    }

    #[test]
    fn a_feed_that_falls_to_zero_through_mark_below_has_mark_all_read_in_disabled_on_its_rows() {
        let f = below_fixture(3, &[0]);
        choose_for_row(&f.window, "r1", "Mark as Read");
        assert_eq!(f.state.borrow().feed_unread[&f.feed], 1, "r2 is unread");
        assert_eq!(row_flags(&f.state), [true, true, true]);

        choose_for_row(&f.window, "r1", "Mark Below as Read");

        assert_eq!(f.state.borrow().feed_unread[&f.feed], 0);
        assert_eq!(row_flags(&f.state), [false, false, false]);
        assert!(!mark_feed_item(&f.window, "r0").1);
    }

    #[test]
    fn after_mark_all_read_on_a_folder_a_row_that_was_already_read_has_mark_all_read_in_disabled() {
        let f = below_fixture(3, &[0]);
        assert_eq!(row_flags(&f.state), [true, true, true]);

        f.window.invoke_mark_all_read();

        assert_eq!(f.rows().iter().map(|r| r.1).collect::<Vec<_>>(), [true, true, true]);
        assert_eq!(row_flags(&f.state), [false, false, false], "also the row that was read before");
        assert!(!mark_feed_item(&f.window, "r0").1, "r0 was read and is the last row");
    }

    #[test]
    fn a_folder_or_source_toggle_refreshes_the_flags_of_the_rows() {
        for toggle in ["folder", "source"] {
            let f = feed_a_fixture();
            assert_eq!(row_flags(&f.state), [true; 3]);
            f.state.borrow().store.mark_all_read_feed(f.w.a).unwrap();

            match toggle {
                "folder" => f.window.invoke_folder_toggled(f.w.folder as i32),
                _ => f.window.invoke_source_toggled(1),
            }

            assert_eq!(row_flags(&f.state), [false; 3], "{toggle}: the reload reads the store counts");
            assert!(!mark_feed_item(&f.window, "a1").1, "{toggle}");
        }
    }

    #[test]
    fn a_count_that_stays_above_zero_leaves_the_set_and_the_changed_feeds_empty() {
        let f = feed_a_fixture();
        let a = f.w.a;
        f.state.borrow_mut().set_feed_unread(a, 5);
        assert!(f.state.borrow().article_model.set_unread_feeds(f.state.borrow().feeds_with_unread()).is_empty());

        f.state.borrow_mut().set_feed_unread(a, 4);

        let s = f.state.borrow();
        assert!(s.article_model.set_unread_feeds(s.feeds_with_unread()).is_empty(), "5 to 4 notifies no row");
        assert!(changed_feeds(&s.feeds_with_unread(), &s.feeds_with_unread()).is_empty());
    }

    #[test]
    fn changed_feeds_gives_the_symmetric_difference_of_two_sets() {
        let set = |ids: &[i64]| ids.iter().copied().collect::<HashSet<i64>>();
        assert_eq!(changed_feeds(&set(&[1, 2, 3]), &set(&[2, 3, 4])), set(&[1, 4]));
        assert_eq!(changed_feeds(&set(&[]), &set(&[7])), set(&[7]));
        assert_eq!(changed_feeds(&set(&[7]), &set(&[])), set(&[7]));
        assert!(changed_feeds(&set(&[1, 2]), &set(&[2, 1])).is_empty());
    }

    #[test]
    fn set_unread_feeds_returns_only_the_rows_of_the_feeds_that_changed_and_a_second_call_with_the_same_set_returns_none() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        let guids = f.guids();
        let s = f.state.borrow();
        let rows_of = |feed: i64| -> Vec<usize> { rows_of_feeds(&s.article_model.rows.borrow(), &HashSet::from([feed])) };
        assert_eq!(rows_of(f.w.a).len(), 2, "a1 and a3 are starred");
        assert_eq!(rows_of(f.w.b).len(), 1, "b1");
        assert_eq!(guids.len(), 3);

        assert_eq!(s.article_model.set_unread_feeds(HashSet::from([f.w.a])), rows_of(f.w.b), "b left the set");
        assert!(s.article_model.set_unread_feeds(HashSet::from([f.w.a])).is_empty(), "the same set");
        assert_eq!(s.article_model.set_unread_feeds(HashSet::from([f.w.a, f.w.b])), rows_of(f.w.b), "b came back");
        assert!(s.article_model.set_unread_feeds(HashSet::from([f.w.a, f.w.b])).is_empty());
    }

    #[test]
    fn refresh_gives_each_row_the_flag_of_its_feed_in_the_row_data() {
        let (s, w) = starred_state();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        assert!(state.borrow().article_model.unread_feeds.borrow().is_empty(), "the model starts with no set");
        crate::ui_test::show(&window);

        window.invoke_starred_selected();

        let flags = |state: &Rc<RefCell<AppState>>| -> Vec<(i64, bool)> {
            let s = state.borrow();
            (0..s.article_model.row_count())
                .filter_map(|row| s.article_model.row_data(row))
                .map(|r| (i64::from(r.feed_id), r.feed_has_unread))
                .collect()
        };
        assert_eq!(flags(&state), [(w.b, true), (w.a, true), (w.a, true)], "the first refresh fills the set");

        state.borrow_mut().set_feed_unread(w.a, 0);
        assert_eq!(flags(&state), [(w.b, true), (w.a, true), (w.a, true)], "no refresh yet");
        ui_state::refresh(&window, &state.borrow());
        assert_eq!(flags(&state), [(w.b, true), (w.a, false), (w.a, false)]);
    }

    #[test]
    fn the_item_marks_every_article_of_the_feed_also_those_that_the_list_does_not_show() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        assert_eq!(f.guids(), ["b1", "a1", "a3"], "a2 is not starred, so the list does not show it");
        assert!(!stored_article(&f, f.w.a2).is_read);

        choose_for_row(&f.window, "a1", "Mark All Read in “https://a.example/feed”");

        assert_eq!(
            world_flags(&f),
            [(f.w.a1, true, true), (f.w.a2, true, false), (f.w.a3, true, true), (f.w.b1, false, true), (f.w.b2, false, false)]
        );
    }

    /// A list of one source with the feeds `a` and `b`, which shows unread articles only.
    fn source_list_fixture() -> StarredFixture {
        let f = starred_fixture();
        f.window.invoke_source_selected(1);
        assert_eq!(f.guids(), ["b2", "b1", "a1", "a2"]);
        f
    }

    #[test]
    fn the_rows_of_the_feed_stay_in_the_list_shown_as_read_and_other_feeds_do_not_change() {
        let f = source_list_fixture();

        choose_for_row(&f.window, "a2", "Mark All Read in “https://a.example/feed”");

        assert_eq!(f.guids(), ["b2", "b1", "a1", "a2"], "no row leaves");
        let read: Vec<bool> = [f.w.a1, f.w.a2, f.w.b1, f.w.b2].into_iter().map(|id| shown_row(&f, id).is_read).collect();
        assert_eq!(read, [true, true, false, false]);
        assert!(!stored_article(&f, f.w.b1).is_read && !stored_article(&f, f.w.b2).is_read);
    }

    #[test]
    fn the_open_article_becomes_read_when_it_belongs_to_the_feed_and_not_otherwise() {
        let f = source_list_fixture();
        click_row(&f.window, "a2");
        choose_for_row(&f.window, "a2", "Mark as Unread");
        assert!(!f.window.get_article_is_read());

        choose_for_row(&f.window, "b1", "Mark All Read in “https://b.example/feed”");
        assert!(!f.window.get_article_is_read(), "another feed");
        assert!(!stored_article(&f, f.w.a2).is_read);

        choose_for_row(&f.window, "b1", "Mark as Unread");
        choose_for_row(&f.window, "a1", "Mark All Read in “https://a.example/feed”");

        assert!(f.window.get_article_is_read(), "the view follows");
        assert!(stored_article(&f, f.w.a2).is_read);
        assert_eq!(f.state.borrow().selected_article, Some(f.w.a2), "the article stays open");
    }

    #[test]
    fn the_feed_the_folder_the_source_the_total_the_starred_row_and_the_header_change_at_once() {
        let f = feed_a_fixture();
        {
            let mut s = f.state.borrow_mut();
            second_source(&s);
            s.reload_sidebar();
        }
        ui_state::refresh(&f.window, &f.state.borrow());
        let counts = |f: &StarredFixture| {
            let s = f.state.borrow();
            (
                shown_unread(&s, SidebarKind::Feed, f.w.a),
                shown_unread(&s, SidebarKind::Folder, f.w.folder),
                shown_unread(&s, SidebarKind::Source, 1),
                shown_unread(&s, SidebarKind::Starred, 0),
                f.window.get_sidebar_header_detail().to_string(),
                f.window.get_list_header_detail().to_string(),
            )
        };
        assert_eq!(counts(&f), (2, 2, 4, 2, "4 unread".into(), "2 unread".into()));

        choose_for_row(&f.window, "a2", "Mark All Read in “https://a.example/feed”");

        assert_eq!(counts(&f), (0, 0, 2, 1, "2 unread".into(), "0 unread".into()));
    }

    #[test]
    fn the_starred_count_after_the_item_equals_the_store_count_of_unread_starred_articles() {
        let f = source_list_fixture();
        assert_eq!(f.counts(), (2, 2));

        choose_for_row(&f.window, "a1", "Mark All Read in “https://a.example/feed”");

        assert_eq!(f.counts(), (1, 1), "only b1 is left");
        choose_for_row(&f.window, "b1", "Mark All Read in “https://b.example/feed”");
        assert_eq!(f.counts(), (0, 0));
    }

    #[test]
    fn mark_all_read_in_a_feed_does_not_count_an_unstarred_row_that_the_starred_list_keeps() {
        let f = starred_fixture();
        f.window.invoke_starred_selected();
        choose_for_row(&f.window, "a1", "Unstar");
        assert_eq!(f.guids(), ["b1", "a1", "a3"], "the unstarred row stays");
        assert_eq!(f.counts(), (1, 1), "only b1 counts");

        choose_for_row(&f.window, "a1", "Mark All Read in “https://a.example/feed”");

        assert_eq!(f.counts(), (1, 1), "a1 is unstarred, so it never counted");
        assert_eq!(f.window.get_list_header_detail().as_str(), "1 unread");
        assert!(stored_article(&f, f.w.a1).is_read);
    }

    #[test]
    fn it_never_jumps_and_changes_no_selection_no_filter_no_open_article_and_no_pane_also_when_the_feed_is_selected() {
        let f = feed_a_fixture();
        click_row(&f.window, "a2");
        f.window.set_focused_panel(2);
        let before = landing(&f);

        choose_for_row(&f.window, "a1", "Mark All Read in “https://a.example/feed”");

        let after = landing(&f);
        assert_eq!(after.selected, Selection::Feed(f.w.a), "no jump to feed b");
        assert_eq!(
            (after.article, after.window_article, after.pane, after.unread_only, after.guids.clone(), after.saved.clone()),
            (before.article, before.window_article, 2, before.unread_only, before.guids.clone(), before.saved.clone())
        );
        assert!(after.read.iter().all(|read| *read), "the list is read");
    }

    #[test]
    fn the_item_does_not_reload_the_sidebar_and_its_scroll_stays() {
        let f = below_fixture(4, &[]);
        {
            let s = f.state.borrow();
            let row = s.feed_model.iter().position(|i| i.kind == SidebarKind::Feed).unwrap();
            let mut item = s.feed_model.row_data(row).unwrap();
            item.title = "marker".into();
            s.feed_model.set_row_data(row, item);
        }

        choose_for_row(&f.window, "r0", "Mark All Read in “https://r.example/feed”");

        let s = f.state.borrow();
        let feed_row = s.feed_model.iter().find(|i| i.kind == SidebarKind::Feed).unwrap();
        assert_eq!(feed_row.title.as_str(), "marker", "a rebuild would restore the stored title");
        assert_eq!(feed_row.unread_count, 0, "the count follows");
    }

    #[test]
    fn the_mark_all_read_item_button_and_l_keep_their_rules_and_the_jump() {
        let f = feed_a_fixture();
        assert!(f.window.get_mark_all_read_action().enabled);

        f.window.invoke_mark_all_read();

        assert_eq!(f.state.borrow().selected, Selection::Feed(f.w.b), "the old path jumps to the next feed with unread articles");
        assert!(stored_article(&f, f.w.a2).is_read);
        assert!(f.window.get_mark_all_read_action().enabled, "still enabled with a selection");
        assert!(f.window.get_mark_feed_read_action().enabled);
    }

    #[test]
    fn a_gone_article_does_nothing_and_a_failed_write_changes_nothing() {
        let f = feed_a_fixture();
        let before = (world_flags(&f), f.counts());
        assert!(!f.state.borrow_mut().mark_feed_read(99_999));
        f.window.invoke_mark_feed_read(99_999);
        assert_eq!((world_flags(&f), f.counts()), before);

        let db = TempDb(std::env::temp_dir().join(format!("r2s2-app-test-mark-feed-{}.db", std::process::id())));
        let mut s = test_state();
        s.store = SqliteStore::open(&db.0).unwrap();
        let feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(feed, "x1"), article(feed, "x2")]).unwrap();
        s.reload_sidebar();
        let window = crate::ui_test::new_window();
        window.set_feed_items(ModelRc::from(s.feed_model.clone()));
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        connect_selection(&window, &state);
        connect_mark_feed_read(&window, &state);
        ui_state::refresh(&window, &state.borrow());
        crate::ui_test::show(&window);
        window.invoke_feed_selected(feed as i32);
        let shown = |state: &Rc<RefCell<AppState>>| {
            let s = state.borrow();
            let rows: Vec<_> = (0..s.article_model.row_count()).filter_map(|r| s.article_model.row_data(r)).map(|r| (r.is_read, r.feed_has_unread)).collect();
            (rows, shown_unread(&s, SidebarKind::Feed, feed), s.current_articles.iter().map(|a| a.is_read).collect::<Vec<_>>())
        };
        let before = shown(&state);
        assert_eq!(before.1, 2);
        rusqlite::Connection::open(&db.0).unwrap().execute("DROP TABLE articles", []).unwrap();

        choose_for_row(&window, "x1", "Mark All Read in “https://a.example/feed”");

        assert_eq!(shown(&state), before);
    }

    #[test]
    fn the_article_menu_item_title_names_the_feed_or_feed_and_is_disabled_as_the_context_item() {
        let f = source_list_fixture();
        let item = article_menu_item(1);
        assert_eq!(item(&f), ("Mark All Read in Feed".to_string(), false), "no article is open");
        assert!(!f.window.get_mark_feed_read_action().enabled);
        assert!(!f.state.borrow().action_inputs().open_feed_unread);

        click_row(&f.window, "a2");
        assert_eq!(item(&f), (MARK_A.to_string(), true));
        assert_eq!(item(&f), mark_feed_item(&f.window, "a2"), "the same as the context item");
        assert!(f.window.get_mark_feed_read_action().enabled);

        choose_for_row(&f.window, "a1", "Mark All Read in “https://a.example/feed”");
        assert_eq!(item(&f), (MARK_A.to_string(), false), "the feed has no unread article");
        assert_eq!(item(&f), mark_feed_item(&f.window, "a2"), "the same as the context item");
        assert!(!f.state.borrow().action_inputs().open_feed_unread);

        click_row(&f.window, "b1");
        assert_eq!(item(&f), (MARK_B.to_string(), true), "another feed");
        let flags: Vec<bool> = ["b1", "b2"].iter().map(|t| mark_feed_item(&f.window, t).1).collect();
        assert_eq!(flags, [true, true]);
    }

    #[test]
    fn mark_feed_read_runs_one_code_path_for_the_article_menu_item_and_the_context_menu_item() {
        let snapshot = |f: &StarredFixture| {
            let s = f.state.borrow();
            (
                world_flags(f),
                f.counts(),
                s.selected.clone(),
                s.selected_article,
                f.window.get_focused_panel(),
                f.window.get_article_is_read(),
                f.window.get_list_header_detail().to_string(),
                row_flags(&f.state),
            )
        };
        let through_the_article_menu = source_list_fixture();
        click_row(&through_the_article_menu.window, "a1");
        crate::ui_test::click_menu_item(&through_the_article_menu.window, "Article", MARK_A);

        let through_the_context_menu = source_list_fixture();
        click_row(&through_the_context_menu.window, "a1");
        choose_for_row(&through_the_context_menu.window, "a1", MARK_A);

        let (article, context) = (snapshot(&through_the_article_menu), snapshot(&through_the_context_menu));
        assert_eq!(article, context);
        assert!(article.0[1].1, "the change happened");
    }

    #[test]
    fn mark_all_read_in_a_feed_works_in_a_feed_a_folder_a_source_and_the_starred_list() {
        for kind in 0..4 {
            let f = starred_fixture();
            match kind {
                0 => f.window.invoke_feed_selected(f.w.a as i32),
                1 => f.window.invoke_folder_selected(1, f.w.folder as i32),
                2 => f.window.invoke_source_selected(1),
                _ => f.window.invoke_starred_selected(),
            }
            let first = f.state.borrow().current_articles[0].clone();
            let feed_is_a = first.feed_id == f.w.a;
            let title = if feed_is_a { MARK_A } else { MARK_B };

            choose_for_row(&f.window, &first.guid, title);

            let flags = world_flags(&f);
            let of_feed: Vec<bool> = flags
                .iter()
                .filter(|(id, ..)| if feed_is_a { [f.w.a1, f.w.a2, f.w.a3].contains(id) } else { [f.w.b1, f.w.b2].contains(id) })
                .map(|(_, read, _)| *read)
                .collect();
            assert!(of_feed.iter().all(|read| *read), "kind {kind}: the feed is read");
            let others = flags.iter().filter(|(id, ..)| [f.w.b1, f.w.b2].contains(id) == feed_is_a).filter(|(_, r, _)| *r).count();
            let other_read_before = if feed_is_a { 0 } else { 1 };
            assert_eq!(others, other_read_before, "kind {kind}: the other feed is as it was");
        }
    }

    #[test]
    fn mark_all_read_in_a_feed_marks_read_an_article_that_mark_as_unread_set_unread() {
        let f = feed_a_fixture();
        click_row(&f.window, "a2");
        choose_for_row(&f.window, "a2", "Mark as Unread");
        assert!(!stored_article(&f, f.w.a2).is_read);

        choose_for_row(&f.window, "a3", MARK_A);

        assert!(stored_article(&f, f.w.a2).is_read, "the item skipped nothing");
        assert!(f.window.get_article_is_read());
    }

    // ── Open in Browser and Copy Article URL ──

    /// The text that a paste puts into a new Add Feed field.
    fn pasted_text() -> String {
        use slint::platform::{Key, WindowEvent};
        let dialog = AddFeedDialog::new().unwrap();
        dialog.show().unwrap();
        dialog.window().dispatch_event(WindowEvent::WindowActiveChanged(true));
        let modifier: slint::SharedString = Key::Control.into();
        for event in [
            WindowEvent::KeyPressed { text: modifier.clone() },
            WindowEvent::KeyPressed { text: "v".into() },
            WindowEvent::KeyReleased { text: "v".into() },
            WindowEvent::KeyReleased { text: modifier },
        ] {
            dialog.window().dispatch_event(event);
        }
        let field = i_slint_backend_testing::ElementHandle::find_by_element_id(&dialog, "AddFeedDialog::url")
            .next()
            .unwrap();
        field.accessible_value().unwrap_or_default().to_string()
    }

    #[test]
    fn a_second_text_input_pastes_what_the_helper_copied() {
        let window = crate::ui_test::new_window();
        window.set_clipboard_text("https://a.example/x?token=1&b=é".into());
        window.invoke_copy_clipboard_text();

        assert_eq!(pasted_text(), "https://a.example/x?token=1&b=é");
    }

    fn clipboard_helper_focused(window: &AppWindow) -> bool {
        i_slint_backend_testing::ElementRoot::root_element(window)
            .testable_property_value("clipboard-helper-focused")
            .is_some_and(|v| v == "true")
    }

    #[test]
    fn the_helper_takes_no_keyboard_focus_changes_no_pane_and_is_no_tab_stop() {
        let window = crate::ui_test::new_window();
        crate::ui_test::show(&window);
        window.set_focused_panel(1);
        let steps = crate::ui_test::count_steps(&window);

        window.set_clipboard_text("https://a.example/".into());
        window.invoke_copy_clipboard_text();

        assert!(!clipboard_helper_focused(&window));
        assert_eq!(window.get_focused_panel(), 1);
        crate::ui_test::press_key(&window, "j");
        assert_eq!(steps.get(), 1, "the keys still reach the pane scope");
        for _ in 0..40 {
            crate::ui_test::press_key(&window, "\t");
            assert!(!clipboard_helper_focused(&window), "Tab reached the helper");
        }
    }

    #[test]
    fn the_helper_copies_a_url_with_a_query_string_and_a_non_ascii_letter_and_a_second_copy_replaces_the_first() {
        let window = crate::ui_test::new_window();
        let copy = |text: &str| {
            window.set_clipboard_text(text.into());
            window.invoke_copy_clipboard_text();
        };

        copy("https://a.example/path?token=abc&x=1#top");
        assert_eq!(pasted_text(), "https://a.example/path?token=abc&x=1#top");
        copy("https://b.example/é?q=ü");
        assert_eq!(pasted_text(), "https://b.example/é?q=ü", "a longer text replaces a shorter one");
        copy("mailto:a@b.example");
        assert_eq!(pasted_text(), "mailto:a@b.example", "a shorter text replaces a longer one");
        copy("mailto:a@b.example");
        assert_eq!(pasted_text(), "mailto:a@b.example", "the same text again");
    }

    const LINK_A1: &str = "https://a.example/1";
    const LINK_A2: &str = "https://a.example/2?token=abc&n=é";

    /// `feed_a_fixture` with links, and a recording opener.
    /// a1 and a2 pass the link check, a3 has no link, b1 fails the check, and b2 holds an empty link.
    fn linked_fixture() -> (StarredFixture, Calls) {
        let f = feed_a_fixture();
        for (id, link) in [(f.w.a1, LINK_A1), (f.w.a2, LINK_A2), (f.w.b1, "file:///etc/passwd"), (f.w.b2, "")] {
            let article = Article { link: Some(link.to_string()), ..stored_article(&f, id) };
            f.state.borrow().store.upsert_articles(&[article]).unwrap();
        }
        let (calls, opener) = recording_opener();
        connect_open_in_browser(&f.window, &f.state, opener);
        f.window.invoke_feed_selected(f.w.a as i32);
        (f, calls)
    }

    /// The enabled state of an item in the context menu of a row.
    fn item_state(window: &AppWindow, row: &str, item: &str) -> bool {
        let entries = context_entries(window, row);
        entries.iter().find(|(t, _)| t == item).unwrap_or_else(|| panic!("no {item} in {entries:?}")).1
    }

    #[test]
    fn the_menu_has_open_in_browser_then_copy_article_url_in_two_groups_and_nothing_follows() {
        let (f, _) = linked_fixture();

        let entries = context_entries(&f.window, "a1");

        let tail: Vec<_> = entries[entries.len() - 4..].iter().map(|(t, e)| (t.as_str(), *e)).collect();
        assert_eq!(tail, [(SEPARATOR, false), ("Open in Browser", true), (SEPARATOR, false), ("Copy Article URL", true)]);
        assert_eq!(entries[entries.len() - 5].0, MARK_A, "the group of Select comes before");
        assert_eq!(entries.last().unwrap().0, "Copy Article URL", "no separator follows it");
    }

    #[test]
    fn the_whole_menu_order_and_separators_are_as_the_rule_says() {
        let (f, _) = linked_fixture();

        let titles: Vec<String> = context_entries(&f.window, "a2").into_iter().map(|(t, _)| t).collect();

        assert_eq!(
            titles,
            ["Mark as Read", "Star", "Mark Below as Read", SEPARATOR, SELECT_A, MARK_A, SEPARATOR, "Open in Browser", SEPARATOR, "Copy Article URL"]
        );
        assert_eq!(titles.iter().filter(|t| *t == SEPARATOR).count(), 3);
        assert_ne!(titles.first().unwrap(), SEPARATOR);
        assert_ne!(titles.last().unwrap(), SEPARATOR);
        assert!(titles.windows(2).all(|w| w[0] != SEPARATOR || w[1] != SEPARATOR), "no two in a row");
    }

    #[test]
    fn open_in_browser_opens_the_link_of_the_row_and_not_the_open_article() {
        let (f, calls) = linked_fixture();
        click_row(&f.window, "a1");
        assert_eq!(f.state.borrow().selected_article, Some(f.w.a1));

        choose_for_row(&f.window, "a2", "Open in Browser");

        assert_eq!(*calls.borrow(), [LINK_A2], "the link of the row of the menu");
        choose_for_row(&f.window, "a1", "Open in Browser");
        assert_eq!(*calls.borrow(), [LINK_A2, LINK_A1]);
    }

    #[test]
    fn open_in_browser_uses_the_check_of_a_click_on_a_body_link_and_refuses_a_bad_link_with_the_item_still_enabled() {
        let (f, calls) = linked_fixture();
        let (link_calls, link) = recording_opener();
        connect_open_link(&f.window, link);
        let urls = ["https://a.example/1", "http://a.example/2", "mailto:a@a.example", "file:///x", "javascript:1", "HTTP://a.example/3"];
        for url in urls {
            let article = Article { link: Some(url.to_string()), ..stored_article(&f, f.w.a3) };
            f.state.borrow().store.upsert_articles(&[article]).unwrap();
            f.window.invoke_feed_selected(f.w.a as i32);

            assert!(item_state(&f.window, "a3", "Open in Browser"), "{url}: the item stays enabled");
            choose_for_row(&f.window, "a3", "Open in Browser");
            f.window.invoke_open_link(url.into());
        }

        assert_eq!(*calls.borrow(), *link_calls.borrow(), "the same check");
        assert_eq!(calls.borrow().len(), 3);
    }

    #[test]
    fn open_in_browser_is_disabled_with_no_link_and_an_empty_link_counts_as_none() {
        let (f, calls) = linked_fixture();

        assert!(!item_state(&f.window, "a3", "Open in Browser"), "no link");
        choose_for_row(&f.window, "a3", "Open in Browser");
        f.window.invoke_open_article_in_browser(f.w.a3 as i32);
        assert!(calls.borrow().is_empty(), "no link, so nothing opens");

        f.window.invoke_feed_selected(f.w.b as i32);
        assert!(!item_state(&f.window, "b2", "Open in Browser"), "an empty link");
        f.window.invoke_open_article_in_browser(f.w.b2 as i32);
        assert!(calls.borrow().is_empty(), "an empty link, so nothing opens");
    }

    #[test]
    fn open_in_browser_does_not_select_the_row_or_mark_it_read() {
        let (f, calls) = linked_fixture();
        f.window.set_focused_panel(2);
        let saved = saved_selection(&f);
        let before = (world_flags(&f), landing(&f));

        choose_for_row(&f.window, "a1", "Open in Browser");

        assert_eq!(*calls.borrow(), [LINK_A1]);
        assert_eq!((world_flags(&f), landing(&f)), before);
        assert_eq!(saved_selection(&f), saved);
        assert_eq!((f.state.borrow().selected_article, f.window.get_focused_panel()), (None, 2));
        assert!(!stored_article(&f, f.w.a1).is_read);
    }

    #[test]
    fn copy_article_url_copies_the_stored_link_as_it_is_stored() {
        let (f, _) = linked_fixture();

        choose_for_row(&f.window, "a2", "Copy Article URL");
        assert_eq!(pasted_text(), LINK_A2, "a query string and a non-ASCII letter");

        choose_for_row(&f.window, "a1", "Copy Article URL");
        assert_eq!(pasted_text(), LINK_A1, "a second copy replaces the first");
    }

    #[test]
    fn copy_article_url_is_disabled_with_no_link_and_with_a_link_that_fails_the_check_and_open_in_browser_stays_enabled_for_the_same_link() {
        let (f, calls) = linked_fixture();
        choose_for_row(&f.window, "a1", "Copy Article URL");
        f.window.invoke_feed_selected(f.w.b as i32);

        assert!(!item_state(&f.window, "b1", "Copy Article URL"), "a link that fails the check");
        assert!(item_state(&f.window, "b1", "Open in Browser"), "the same link opens the item");
        assert!(!item_state(&f.window, "b2", "Copy Article URL"), "an empty link");
        assert!(!item_state(&f.window, "b2", "Open in Browser"));
        choose_for_row(&f.window, "b1", "Copy Article URL");
        f.window.invoke_copy_article_url(f.w.b1 as i32);
        assert_eq!(pasted_text(), LINK_A1, "a refused link copies nothing");
        assert!(calls.borrow().is_empty());

        f.window.invoke_feed_selected(f.w.a as i32);
        assert!(!item_state(&f.window, "a3", "Copy Article URL"), "no link");
        assert!(item_state(&f.window, "a2", "Copy Article URL"));
    }

    #[test]
    fn copy_article_url_does_not_select_the_row_or_change_the_open_article() {
        let (f, _) = linked_fixture();
        click_row(&f.window, "a1");
        f.window.set_focused_panel(2);
        let before = (world_flags(&f), landing(&f));

        choose_for_row(&f.window, "a2", "Copy Article URL");

        assert_eq!((world_flags(&f), landing(&f)), before);
        assert_eq!(f.state.borrow().selected_article, Some(f.w.a1));
        assert_eq!(f.window.get_focused_panel(), 2);
        assert_eq!(pasted_text(), LINK_A2);
    }

    #[test]
    fn a_copy_for_a_gone_article_changes_the_clipboard_not_at_all() {
        let (f, _) = linked_fixture();
        choose_for_row(&f.window, "a1", "Copy Article URL");

        f.window.invoke_copy_article_url(987_654);
        f.window.invoke_copy_article_url(f.w.b1 as i32);
        f.window.invoke_open_article_in_browser(987_654);

        assert_eq!(pasted_text(), LINK_A1);
        assert_eq!(f.window.get_clipboard_text().as_str(), LINK_A1);
    }

    #[test]
    fn the_article_menu_has_the_five_items_a_separator_and_the_four_new_items_in_order_with_no_other_separator() {
        let f = feed_a_fixture();
        crate::ui_test::open_menu(&f.window, "Article");

        let titles: Vec<String> = article_menu_entries(&f.window).into_iter().map(|(t, _)| t).collect();

        assert_eq!(
            titles,
            ["Next Unread", "Mark All Read", "Open in Browser", "Star", "Mark as Unread", SEPARATOR, "Mark Below as Read", "Select Feed in Sidebar", "Mark All Read in Feed", "Copy Article URL"]
        );
        assert_eq!(titles.iter().filter(|t| *t == SEPARATOR).count(), 1);
    }

    /// The title and the enabled state of the four new items of the Article menu.
    fn article_menu_new_items(f: &StarredFixture) -> Vec<(String, bool)> {
        crate::ui_test::open_menu(&f.window, "Article");
        let entries = article_menu_entries(&f.window);
        crate::ui_test::close_menu(&f.window);
        entries[entries.len() - 4..].to_vec()
    }

    #[test]
    fn the_article_menu_items_are_disabled_with_no_article_open_and_as_the_context_menu_item_for_the_open_article() {
        let (f, _) = linked_fixture();
        let none: Vec<_> = article_menu_new_items(&f).into_iter().map(|(_, enabled)| enabled).collect();
        assert_eq!(none, [false; 4], "no article is open");

        for (feed, guids) in [(f.w.a, ["a1", "a2", "a3"].as_slice()), (f.w.b, ["b1", "b2"].as_slice())] {
            for guid in guids {
                f.window.invoke_feed_selected(feed as i32);
                click_row(&f.window, guid);
                let titles = ["Mark Below as Read", "Select", "Mark All Read in", "Copy Article URL"];
                let context: Vec<_> = context_entries(&f.window, guid)
                    .into_iter()
                    .filter(|(t, _)| titles.iter().any(|name| t.starts_with(name)))
                    .collect();
                let article = article_menu_new_items(&f);
                let shown: Vec<_> = article.iter().map(|(t, e)| (t.replace("Feed", "“https://x”"), *e)).collect();
                assert_eq!(article.len(), 4);
                assert_eq!(
                    article.iter().map(|(_, e)| *e).collect::<Vec<_>>(),
                    context.iter().map(|(_, e)| *e).collect::<Vec<_>>(),
                    "{guid}: {shown:?} against {context:?}"
                );
                assert_eq!(article.iter().map(|(t, _)| t).collect::<Vec<_>>(), context.iter().map(|(t, _)| t).collect::<Vec<_>>(), "{guid}: the titles");
            }
        }
    }

    #[test]
    fn the_article_menu_open_in_browser_is_not_listed_twice() {
        let (f, _) = linked_fixture();
        click_row(&f.window, "a1");
        crate::ui_test::open_menu(&f.window, "Article");

        let entries = article_menu_entries(&f.window);

        assert_eq!(entries.iter().filter(|(t, _)| t == "Open in Browser").count(), 1);
        assert_eq!(entries[2], ("Open in Browser".to_string(), true), "it keeps its place in the first group");
        assert_eq!(context_entries(&f.window, "a1").iter().filter(|(t, _)| t == "Open in Browser").count(), 1);
    }

    #[test]
    fn the_article_menu_items_have_no_shortcut_keys_and_the_old_five_keep_theirs() {
        let f = feed_a_fixture();
        crate::ui_test::open_menu(&f.window, "Article");
        let shortcuts: Vec<String> = i_slint_backend_testing::ElementQuery::from_root(&f.window)
            .match_id("MenuItemBase::shortcut")
            .find_all()
            .iter()
            .map(|e| e.accessible_label().unwrap_or_default().to_string())
            .collect();

        assert_eq!(shortcuts, ["N", "L", "O", "S", "U", "", "", "", ""]);
    }

    /// What an action changed: the flags, the landing, the links that opened, and the text of the clipboard.
    #[derive(Debug, PartialEq)]
    struct Effects {
        flags: Vec<(i64, bool, bool)>,
        landing: Landing,
        opened: Vec<String>,
        clipboard: String,
    }

    fn effects(f: &StarredFixture, calls: &Calls) -> Effects {
        Effects { flags: world_flags(f), landing: landing(f), opened: calls.borrow().clone(), clipboard: pasted_text() }
    }

    #[test]
    fn the_four_article_menu_items_and_the_context_menu_items_run_one_code_path() {
        let actions =
            ["Open in Browser", "Unstar", "Mark as Unread", "Mark Below as Read", SELECT_A, MARK_A, "Copy Article URL"];
        for title in actions {
            let prepare = || {
                let (f, calls) = linked_fixture();
                click_row(&f.window, "a1");
                f.window.set_focused_panel(2);
                let before = effects(&f, &calls);
                (f, calls, before)
            };

            let (through_the_article_menu, article_calls, before) = prepare();
            crate::ui_test::click_menu_item(&through_the_article_menu.window, "Article", title);
            i_slint_backend_testing::mock_elapsed_time(10);

            let (through_the_context_menu, context_calls, _) = prepare();
            choose_select(&through_the_context_menu, "a1", title);

            let (article, context) = (
                effects(&through_the_article_menu, &article_calls),
                effects(&through_the_context_menu, &context_calls),
            );
            assert_eq!(article, context, "{title}");
            assert_ne!(article, before, "{title}: the change happened");
        }
    }

    #[test]
    fn no_shortcut_key_runs_a_new_action_and_no_key_opens_the_context_menu() {
        let (f, calls) = linked_fixture();
        click_row(&f.window, "a1");
        f.window.set_focused_panel(1);
        let before = effects(&f, &calls);

        for key in ["c", "y", "m", "b", "w", "x"] {
            crate::ui_test::press_key(&f.window, key);
            crate::ui_test::press_chord(&f.window, key, false);
            crate::ui_test::press_chord(&f.window, key, true);
            crate::ui_test::press_control_alt(&f.window, key);
        }
        crate::ui_test::press_key(&f.window, slint::platform::Key::Menu);
        crate::ui_test::press_chord(&f.window, "\u{f10}", true);

        assert!(article_menu_entries(&f.window).is_empty(), "no context menu is open");
        assert_eq!(effects(&f, &calls), before);
    }

    #[test]
    fn a_row_of_every_selection_kind_has_the_same_menu_and_two_sources_give_the_same_titles() {
        for two_sources in [false, true] {
            let (f, _) = linked_fixture();
            if two_sources {
                let mut s = f.state.borrow_mut();
                let second = second_source(&s);
                let other = s.store.insert_feed_in_source("https://o.example/feed", None, second).unwrap();
                s.store.upsert_articles(&[article(other, "o1")]).unwrap();
                s.reload_sidebar();
            }
            for kind in 0..4 {
                match kind {
                    0 => f.window.invoke_feed_selected(f.w.a as i32),
                    1 => f.window.invoke_folder_selected(1, f.w.folder as i32),
                    2 => f.window.invoke_source_selected(1),
                    _ => f.window.invoke_starred_selected(),
                }
                let first = f.state.borrow().current_articles[0].clone();
                let entries = context_entries(&f.window, &first.guid);
                let titles: Vec<&str> = entries.iter().map(|(t, _)| t.as_str()).collect();
                let host = if first.feed_id == f.w.a { "a" } else { "b" };
                assert_eq!(titles[3..], [
                    SEPARATOR,
                    format!("Select “https://{host}.example/feed” in Sidebar").as_str(),
                    format!("Mark All Read in “https://{host}.example/feed”").as_str(),
                    SEPARATOR,
                    "Open in Browser",
                    SEPARATOR,
                    "Copy Article URL",
                ], "{two_sources} {kind}");
                let link_ok = first.link.as_deref().is_some_and(is_web_link);
                let has_link = first.link.as_deref().is_some_and(|l| !l.is_empty());
                assert_eq!((entries[7].1, entries[9].1), (has_link, link_ok), "{two_sources} {kind}");
            }
        }
    }

    #[test]
    fn the_menu_of_an_article_row_holds_no_share_item_and_no_mark_above_as_read() {
        let (f, _) = linked_fixture();
        let titles: Vec<String> = context_entries(&f.window, "a1").into_iter().map(|(t, _)| t).collect();
        assert!(titles.iter().all(|t| !t.contains("Share") && !t.contains("Above")), "{titles:?}");
    }

    #[test]
    fn a_row_holds_has_link_and_link_ok_from_the_stored_link_and_no_link_text() {
        let mut s = test_state();
        let links = [None, Some(""), Some("https://a.example/1"), Some("file:///x"), Some("mailto:a@a.example"), Some("HTTP://a.example/3")];
        let feed = feed_with_linked_articles(&mut s, &links);
        s.load_feed(feed);

        let flags: Vec<(bool, bool)> = (0..links.len())
            .map(|n| {
                let id = i64::from(article_id(&s, &format!("g{n}")));
                let row = s.article_model.row_data(s.current_articles.iter().position(|a| a.id == id).unwrap()).unwrap();
                (row.has_link, row.link_ok)
            })
            .collect();

        assert_eq!(flags, [(false, false), (false, false), (true, true), (true, false), (true, true), (true, false)]);
    }

    #[test]
    fn the_article_url_to_copy_is_the_stored_link_when_it_passes_the_check_and_none_otherwise() {
        let mut s = test_state();
        let links = [None, Some(""), Some("https://a.example/1?t=é"), Some("file:///x")];
        let feed = feed_with_linked_articles(&mut s, &links);
        s.load_feed(feed);
        let url = |n: usize| s.article_url_to_copy(i64::from(article_id(&s, &format!("g{n}"))));

        assert_eq!([url(0), url(1), url(3)], [None, None, None]);
        assert_eq!(url(2).as_deref(), Some("https://a.example/1?t=é"));
        assert_eq!(s.article_url_to_copy(987_654), None, "an article that is not in the list");
    }

    #[test]
    fn the_action_inputs_of_the_open_article_hold_the_link_check_and_the_copy_action_follows_it() {
        let mut s = test_state();
        let feed = feed_with_linked_articles(&mut s, &[Some("https://a.example/1"), Some("file:///x"), None]);
        s.load_feed(feed);
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        let shown = |g: &str| {
            let id = article_id(&state.borrow(), g);
            select_article_in_window(&state, &window, id, OpenMark::Read);
            let s = state.borrow();
            (s.action_inputs().article_link_ok, actions_of(&s).copy_url.enabled, actions_of(&s).open_in_browser.enabled, window.get_copy_url_action().enabled)
        };

        assert_eq!(shown("g0"), (true, true, true, true));
        assert_eq!(shown("g1"), (false, false, true, false), "Open in Browser stays on for a link that fails the check");
        assert_eq!(shown("g2"), (false, false, false, false));
    }

    #[test]
    fn a_sync_that_changes_the_link_of_the_open_article_keeps_every_menu_and_the_toolbar_in_step_with_the_stored_link() {
        let cases = [("a1", "", false), ("a3", "https://a.example/new?t=é", true), ("a2", "file:///etc/passwd", false)];
        for (guid, new_link, link_ok) in cases {
            let (f, calls) = linked_fixture();
            click_row(&f.window, guid);
            let id = f.state.borrow().selected_article.unwrap();
            let changed = Article { link: Some(new_link.to_string()), ..stored_article(&f, id) };
            f.state.borrow().store.upsert_articles(&[changed]).unwrap();
            let update = UiUpdate::ArticlesAdded { feed_id: f.w.a, articles: Vec::new() };
            apply_update_to_window(&mut f.state.borrow_mut(), update, &f.window);
            assert_eq!(f.state.borrow().selected_article, Some(id), "{guid}: the article stays open");
            let has_link = !new_link.is_empty();

            crate::ui_test::open_menu(&f.window, "Article");
            let article = article_menu_entries(&f.window);
            crate::ui_test::close_menu(&f.window);
            let open = article.iter().find(|(t, _)| t == "Open in Browser").unwrap().1;
            let copy = article.iter().find(|(t, _)| t == "Copy Article URL").unwrap().1;
            assert_eq!((open, copy), (has_link, link_ok), "{guid}: the Article menu");
            assert_eq!(f.window.get_open_in_browser_action().enabled, has_link, "{guid}: the toolbar button");
            assert_eq!(item_state(&f.window, guid, "Open in Browser"), has_link, "{guid}: the context menu");
            assert_eq!(item_state(&f.window, guid, "Copy Article URL"), link_ok, "{guid}: the context menu");

            let clipboard = pasted_text();
            crate::ui_test::click_menu_item(&f.window, "Article", "Open in Browser");
            crate::ui_test::click_menu_item(&f.window, "Article", "Copy Article URL");
            let opened = if link_ok { vec![new_link.to_string()] } else { Vec::new() };
            assert_eq!(*calls.borrow(), opened, "{guid}: Open in Browser acts on the stored link");
            assert_eq!(pasted_text(), if link_ok { new_link } else { clipboard.as_str() }, "{guid}: Copy Article URL acts on the stored link");
        }
    }

    // ── Select the feed after Add Feed ──

    const NEW_URL: &str = "https://new.example/feed";

    /// The `drag_fixture` world with its folders closed, so that a row hides in a folder.
    fn add_fixture() -> (MenuFixture, MoveWorld) {
        let (f, w) = drag_fixture();
        {
            let mut s = f.state.borrow_mut();
            for folder in [w.news, w.tech] {
                s.store.set_folder_expanded(folder, false).unwrap();
            }
            s.reload_sidebar();
        }
        ui_state::refresh(&f.window, &f.state.borrow());
        (f, w)
    }

    fn feed_of_url(s: &AppState, url: &str) -> Option<i64> {
        s.store.get_feeds().unwrap().into_iter().find(|f| f.url == url).map(|f| f.id)
    }

    fn folder_open(s: &AppState, folder: i64) -> bool {
        s.store.get_folder_expanded(folder).unwrap()
    }

    /// The selection, the open article and the feed count, as the state, the window and the store hold them.
    fn add_snapshot(f: &MenuFixture) -> (Selection, Option<i64>, i32, i32, Vec<Option<String>>, usize) {
        let s = f.state.borrow();
        let saved = ["selected_feed_id", "selected_folder_id", "selected_source_id", "selected_article_id", "selected_starred"]
            .into_iter()
            .map(|key| s.store.session_load(key).unwrap())
            .collect();
        let (feed, article) = (f.window.get_selected_feed_id(), f.window.get_selected_article_id());
        (s.selected.clone(), s.selected_article, feed, article, saved, s.store.get_feeds().unwrap().len())
    }

    #[test]
    fn add_feed_opens_the_folder_and_selects_the_new_feed_with_no_article_open() {
        let (f, w) = add_fixture();
        f.window.invoke_folder_selected(1, w.tech as i32);
        f.window.set_focused_panel(1);
        assert!(!folder_open(&f.state.borrow(), w.tech));

        add_feed_in_window(&f.state, &f.window, NEW_URL);
        i_slint_backend_testing::mock_elapsed_time(10);

        let s = f.state.borrow();
        let new = feed_of_url(&s, NEW_URL).unwrap();
        assert_eq!(folder_of(&s, new), Some(w.tech));
        assert!(folder_open(&s, w.tech), "the folder is open and saved as open");
        assert_eq!(s.selected, Selection::Feed(new));
        assert_eq!(s.store.session_load("selected_feed_id").unwrap(), Some(new.to_string()));
        assert!(s.sidebar_row(SidebarKind::Feed, 1, new as i32).is_some(), "the row is in the sidebar");
        assert_eq!(f.window.get_selected_feed_id(), new as i32);
        assert_eq!(s.selected_article, None);
        assert_eq!(f.window.get_focused_panel(), 0, "the sidebar is the focused pane");
        assert!(pane_scope_focused(&f.window), "the pane scope has the keyboard focus");
    }

    #[test]
    fn add_feed_of_a_known_address_opens_its_folder_and_opens_its_first_unread_article() {
        let (f, w) = add_fixture();
        f.window.invoke_feed_selected(w.u as i32);

        add_feed_in_window(&f.state, &f.window, "https://a.example/feed");

        let s = f.state.borrow();
        assert!(folder_open(&s, w.news), "the folder is open and saved as open");
        assert_eq!(folder_of(&s, w.a), Some(w.news), "the feed stays in its folder");
        assert_eq!(s.store.get_feeds().unwrap().len(), 4, "no second feed");
        assert_eq!(s.selected, Selection::Feed(w.a));
        let a1 = article_of(&s, w.a, "a1");
        assert_eq!(s.selected_article, Some(a1));
        assert!(s.store.get_articles_for_feed(w.a).unwrap().iter().find(|a| a.id == a1).unwrap().is_read);
    }

    #[test]
    fn add_feed_of_a_known_address_with_white_space_selects_that_feed() {
        let (f, w) = add_fixture();
        f.window.invoke_feed_selected(w.u as i32);

        add_feed_in_window(&f.state, &f.window, "  https://c.example/feed \n");

        let s = f.state.borrow();
        assert_eq!(s.selected, Selection::Feed(w.c));
        assert_eq!(s.store.get_feeds().unwrap().len(), 4);
    }

    /// The URLs of the `AddFeed` commands that wait.
    fn fetched(rx: &mut tmpsc::UnboundedReceiver<SyncCommand>) -> Vec<String> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .map(|command| match command {
                SyncCommand::AddFeed(url) => url,
                _ => panic!("not an AddFeed"),
            })
            .collect()
    }

    fn watch_commands(f: &MenuFixture) -> tmpsc::UnboundedReceiver<SyncCommand> {
        let (tx, rx) = tmpsc::unbounded_channel();
        f.state.borrow_mut().tx_cmd = tx;
        rx
    }

    #[test]
    fn add_feed_of_a_near_address_selects_the_stored_feed_and_fetches_its_stored_url() {
        let (f, w) = add_fixture();
        let mut rx = watch_commands(&f);
        f.window.invoke_feed_selected(w.u as i32);

        add_feed_in_window(&f.state, &f.window, " http://WWW.a.example/feed/ ");

        let s = f.state.borrow();
        assert_eq!(s.selected, Selection::Feed(w.a));
        assert_eq!(s.store.get_feeds().unwrap().len(), 4, "no second feed");
        assert_eq!(feed_of_url(&s, "https://a.example/feed"), Some(w.a), "the stored URL stays");
        assert_eq!(fetched(&mut rx), ["https://a.example/feed"]);
    }

    #[test]
    fn add_feed_takes_the_feed_with_the_same_text_and_else_the_first_near_one_in_the_sidebar() {
        let (f, w) = add_fixture();
        // The unfiled row is below the folder rows, though its feed is the older one.
        let (low, high) = {
            let mut s = f.state.borrow_mut();
            let low = s.store.insert_feed("http://x.example/feed", None).unwrap();
            let high = s.store.insert_feed("https://x.example/feed", Some(w.tech)).unwrap();
            s.reload_sidebar();
            (low, high)
        };
        let mut rx = watch_commands(&f);

        add_feed_in_window(&f.state, &f.window, "https://www.x.example/feed");
        assert_eq!(f.state.borrow().selected, Selection::Feed(high));
        assert_eq!(fetched(&mut rx), ["https://x.example/feed"]);

        add_feed_in_window(&f.state, &f.window, "http://x.example/feed");
        assert_eq!(f.state.borrow().selected, Selection::Feed(low));
        assert_eq!(fetched(&mut rx), ["http://x.example/feed"]);
    }

    #[test]
    fn an_import_skips_a_near_address_and_keeps_the_folder_of_the_stored_feed() {
        let (f, w) = add_fixture();
        let mut rx = watch_commands(&f);

        import_opml_in_window(
            &f.state,
            &f.window,
            "<outline text=\"Other\">\n\
             <outline xmlUrl=\"http://www.a.example/feed\"/>\n\
             <outline xmlUrl=\"http://new.example/feed/\"/>\n\
             <outline xmlUrl=\"https://www.new.example/feed\"/>\n\
             </outline>\n",
        );

        let s = f.state.borrow();
        assert_eq!(s.store.get_feeds().unwrap().len(), 5, "one new feed");
        assert_eq!(folder_of(&s, w.a), Some(w.news));
        assert!(feed_of_url(&s, "http://new.example/feed/").is_some(), "the first address of the file");
        assert_eq!(
            fetched(&mut rx),
            ["https://a.example/feed", "http://new.example/feed/"]
        );
    }

    #[test]
    fn add_feed_closes_the_open_article_of_another_feed() {
        let (f, w) = add_fixture();
        f.window.invoke_feed_selected(w.u as i32);
        click_row(&f.window, "u1");
        assert_eq!(f.state.borrow().selected_article, Some(article_of(&f.state.borrow(), w.u, "u1")));

        add_feed_in_window(&f.state, &f.window, NEW_URL);

        assert_eq!(f.state.borrow().selected_article, None);
        assert_eq!(f.window.get_selected_article_id(), -1);
    }

    #[test]
    fn add_feed_shows_a_hidden_sidebar() {
        let (f, w) = add_fixture();
        f.window.invoke_feed_selected(w.u as i32);
        crate::ui_test::click_menu_item(&f.window, "View", "Hide Sidebar");
        i_slint_backend_testing::mock_elapsed_time(300);
        assert!(!f.window.get_sidebar_visible());

        add_feed_in_window(&f.state, &f.window, NEW_URL);

        assert!(f.window.get_sidebar_visible());
    }

    #[test]
    fn add_feed_scrolls_a_tall_sidebar_to_the_new_row() {
        for in_folder in [false, true] {
            let (f, bottom, _) = tall_starred_fixture();
            if in_folder {
                f.window.invoke_folder_selected(1, bottom as i32);
            }

            add_feed_in_window(&f.state, &f.window, NEW_URL);

            let new = feed_of_url(&f.state.borrow(), NEW_URL).unwrap();
            assert_eq!(f.state.borrow().selected, Selection::Feed(new));
            assert_eq!(folder_of(&f.state.borrow(), new), in_folder.then_some(bottom));
            assert!(feed_row_in_view(&f, new), "the row is fully visible, in a folder: {in_folder}");
        }
    }

    #[test]
    fn add_feed_of_a_known_feed_in_a_closed_source_opens_the_source_and_saves_it() {
        let (f, m) = multi_fixture();
        {
            let mut s = f.state.borrow_mut();
            s.store.set_source_expanded(m.second, false).unwrap();
            s.store.set_folder_expanded(m.other, false).unwrap();
            s.reload_sidebar();
        }
        f.window.invoke_starred_selected();

        add_feed_in_window(&f.state, &f.window, "https://d.example/feed");

        let s = f.state.borrow();
        assert!(folder_open(&s, m.other));
        let source = s.source_states.iter().find(|ss| ss.source.id == m.second).unwrap();
        assert!(source.source.expanded, "the source is open");
        assert!(s.store.get_sources().unwrap().iter().find(|x| x.id == m.second).unwrap().expanded, "and saved as open");
        assert_eq!(s.selected, Selection::Feed(m.d));
    }

    #[test]
    fn the_articles_of_an_added_feed_show_when_they_arrive_and_open_no_article() {
        let (f, w) = add_fixture();
        f.window.invoke_feed_selected(w.u as i32);
        add_feed_in_window(&f.state, &f.window, NEW_URL);
        let new = feed_of_url(&f.state.borrow(), NEW_URL).unwrap();
        f.state.borrow().store.upsert_articles(&[article(new, "n1")]).unwrap();

        let update = UiUpdate::ArticlesAdded { feed_id: new, articles: Vec::new() };
        apply_update_to_window(&mut f.state.borrow_mut(), update, &f.window);

        let s = f.state.borrow();
        assert_eq!(guids(&s), ["n1"]);
        assert_eq!(s.selected_article, None);
    }

    #[test]
    fn add_feed_with_a_refused_or_empty_address_changes_nothing() {
        for url in ["ftp://a.example/feed", "   ", ""] {
            let (f, w) = add_fixture();
            f.window.invoke_feed_selected(w.u as i32);
            click_row(&f.window, "u1");
            let before = add_snapshot(&f);
            assert!(before.1.is_some());

            add_feed_in_window(&f.state, &f.window, url);

            assert_eq!(add_snapshot(&f), before, "{url:?}");
        }
    }

    #[test]
    fn add_feed_that_fails_to_save_changes_nothing() {
        let (f, w) = add_fixture();
        f.window.invoke_feed_selected(w.u as i32);
        click_row(&f.window, "u1");
        f.state.borrow_mut().selected = Selection::Folder { source_id: 1, folder_id: 9999 };
        let before = add_snapshot(&f);

        add_feed_in_window(&f.state, &f.window, NEW_URL);

        assert_eq!(add_snapshot(&f), before);
        assert_eq!(feed_of_url(&f.state.borrow(), NEW_URL), None);
    }

    #[test]
    fn add_feed_selects_no_feed_that_no_source_lists() {
        let (f, m) = multi_fixture();
        {
            let mut s = f.state.borrow_mut();
            s.store.upsert_articles(&[article(m.d, "d1")]).unwrap();
            s.reload_sidebar();
        }
        f.window.invoke_folder_selected(m.second as i32, m.other as i32);
        click_row(&f.window, "d1");
        let before = add_snapshot(&f);
        assert!(before.1.is_some());

        add_feed_in_window(&f.state, &f.window, NEW_URL);

        let s = f.state.borrow();
        let new = feed_of_url(&s, NEW_URL).unwrap();
        assert!(s.listed_feed(new).is_none(), "no source lists the feed");
        let after = add_snapshot(&f);
        assert_eq!((after.0, after.1, after.2, after.3, after.4), (before.0, before.1, before.2, before.3, before.4));
    }

    #[test]
    fn an_opml_import_keeps_the_selection() {
        let (f, w) = add_fixture();
        f.window.invoke_feed_selected(w.u as i32);
        click_row(&f.window, "u1");
        let before = add_snapshot(&f);

        import_opml_in_window(&f.state, &f.window, "<outline xmlUrl=\"https://opml.example/feed\"/>\n");

        let after = add_snapshot(&f);
        assert_eq!((after.0, after.1, after.2, after.3, after.4), (before.0, before.1, before.2, before.3, before.4));
        assert_eq!(after.5, before.5 + 1);
    }

    // ── Article images ────────────────────────────────────────────────────────

    const PHOTO: &str = "https://img.example/photo.png";
    const PHOTO_BODY: &str = "Intro.\n\n![A photo](https://img.example/photo.png)";

    fn url(address: &str) -> Url {
        Url::parse(address).unwrap()
    }

    /// A state whose feed list holds one article with `body`, and one without an image.
    fn image_article(body: &str) -> (Rc<RefCell<AppState>>, ImageChannels, i32) {
        let (mut s, channels) = test_state_with_images();
        let feed = feed_with_linked_articles(&mut s, &[None, None]);
        let articles = [
            Article { body: Some(body.into()), ..article(feed, "g0") },
            Article { body: Some("Plain.".into()), ..article(feed, "g1") },
        ];
        s.store.upsert_articles(&articles).unwrap();
        s.load_feed(feed);
        let id = article_id(&s, "g0");
        (Rc::new(RefCell::new(s)), channels, id)
    }

    /// The article is open, its first build is done, and the channels are empty.
    fn built_article(window: &AppWindow) -> (Rc<RefCell<AppState>>, ImageChannels, i32, u64) {
        let (state, mut channels, id) = image_article(PHOTO_BODY);
        channels.opened();
        select_article_in_window(&state, window, id, OpenMark::Read);
        let request = channels.request();
        channels.opened();
        let generation = request.generation;
        let body = rich_text::article_body("Built.");
        apply_built(&mut state.borrow_mut(), Built { generation, body }, window);
        (state, channels, id, generation)
    }

    fn built(generation: u64, markdown: &str) -> Built {
        Built { generation, body: rich_text::article_body(markdown) }
    }

    #[test]
    fn opening_an_article_asks_for_its_images_and_closing_it_drops_them() {
        let (state, mut channels, id) = image_article(PHOTO_BODY);
        let window = crate::ui_test::new_window();
        channels.opened();

        select_article_in_window(&state, &window, id, OpenMark::Read);
        assert_eq!(channels.opened(), [[PHOTO]]);
        assert_eq!(window.get_article_body(), rich_text::article_body(PHOTO_BODY));
        assert_eq!(channels.request().text, PHOTO_BODY);

        state.borrow_mut().close_article();
        assert_eq!(channels.opened(), [Vec::<String>::new()]);
    }

    #[test]
    fn a_first_body_resolves_a_relative_link_and_reads_no_file() {
        let (state, mut channels, id) = image_article("![A photo](photo.png)");
        state.borrow_mut().current_articles.iter_mut().for_each(|a| {
            a.link = Some("https://img.example/post".into());
        });
        let window = crate::ui_test::new_window();
        channels.opened();

        select_article_in_window(&state, &window, id, OpenMark::Read);

        let expected = rich_text::article_body("![A photo](https://img.example/photo.png)");
        assert_eq!(window.get_article_body(), expected);
        assert_eq!(channels.opened(), [[PHOTO]]);
    }

    #[test]
    fn an_article_without_images_asks_for_no_build() {
        let (state, mut channels, _) = image_article("Words.");
        let window = crate::ui_test::new_window();
        let id = article_id(&state.borrow(), "g0");
        channels.opened();

        select_article_in_window(&state, &window, id, OpenMark::Read);

        assert_eq!(channels.opened(), [Vec::<String>::new()]);
        assert!(channels.requests().is_empty());
    }

    #[test]
    fn selecting_the_open_article_again_keeps_the_body_and_tries_again() {
        let window = crate::ui_test::new_window();
        let (state, mut channels, id, generation) = built_article(&window);

        select_article_in_window(&state, &window, id, OpenMark::Read);

        assert_eq!(window.get_article_body(), rich_text::article_body("Built."));
        assert_eq!(channels.opened(), [[PHOTO]]);
        assert_eq!(channels.request().generation, generation);
    }

    #[test]
    fn a_changed_text_or_link_of_the_open_article_sets_a_new_body() {
        let window = crate::ui_test::new_window();
        let (state, mut channels, id, generation) = built_article(&window);
        let changed = "New.\n\n![A photo](https://img.example/photo.png)";
        state.borrow_mut().current_articles.iter_mut().for_each(|a| {
            if a.id == i64::from(id) {
                a.body = Some(changed.into());
            }
        });

        select_article_in_window(&state, &window, id, OpenMark::Read);

        assert_eq!(window.get_article_body(), rich_text::article_body(changed));
        let request = channels.request();
        assert!(request.generation > generation);
        apply_built(&mut state.borrow_mut(), built(request.generation, "Built."), &window);

        state.borrow_mut().current_articles.iter_mut().for_each(|a| {
            a.link = Some("https://img.example/post".into());
        });
        select_article_in_window(&state, &window, id, OpenMark::Read);

        assert_eq!(window.get_article_body(), rich_text::article_body(changed));
        assert!(channels.request().generation > request.generation);
    }

    #[test]
    fn a_result_for_a_body_that_is_gone_changes_nothing() {
        let window = crate::ui_test::new_window();
        let (state, _channels, _, generation) = built_article(&window);
        let other = article_id(&state.borrow(), "g1");
        select_article_in_window(&state, &window, other, OpenMark::Read);

        apply_built(&mut state.borrow_mut(), built(generation, "Late."), &window);

        assert_eq!(window.get_article_body(), rich_text::article_body("Plain."));
    }

    #[test]
    fn an_image_of_another_article_asks_for_no_build() {
        let window = crate::ui_test::new_window();
        let (state, mut channels, ..) = built_article(&window);

        state.borrow_mut().images.arrived(&url("https://img.example/other.png"));
        assert!(channels.requests().is_empty());

        state.borrow_mut().images.arrived(&url(PHOTO));
        assert_eq!(channels.request().text, PHOTO_BODY);
    }

    #[test]
    fn arrivals_during_a_build_give_exactly_one_more_build() {
        let window = crate::ui_test::new_window();
        let (state, mut channels, _, generation) = built_article(&window);
        for _ in 0..3 {
            state.borrow_mut().images.arrived(&url(PHOTO));
        }
        assert_eq!(channels.requests().len(), 1);

        apply_built(&mut state.borrow_mut(), built(generation, "First."), &window);
        assert_eq!(window.get_article_body(), rich_text::article_body("First."));
        assert_eq!(channels.requests().len(), 1);

        apply_built(&mut state.borrow_mut(), built(generation, "Second."), &window);
        assert!(channels.requests().is_empty());
    }

    #[test]
    fn a_new_article_gets_its_build_after_the_running_one() {
        let window = crate::ui_test::new_window();
        let (state, mut channels, id) = image_article(PHOTO_BODY);
        select_article_in_window(&state, &window, id, OpenMark::Read);
        let old = channels.request();
        state.borrow_mut().current_articles.iter_mut().for_each(|a| {
            a.link = Some("https://img.example/post".into());
        });
        select_article_in_window(&state, &window, id, OpenMark::Read);
        assert!(channels.requests().is_empty(), "one request is out at a time");

        apply_built(&mut state.borrow_mut(), built(old.generation, "Old."), &window);

        assert_eq!(window.get_article_body(), rich_text::article_body(PHOTO_BODY));
        assert!(channels.request().generation > old.generation);
    }

    #[test]
    fn a_list_reload_keeps_the_text_of_the_open_body() {
        let window = crate::ui_test::new_window();
        let (state, mut channels, ..) = built_article(&window);
        state.borrow_mut().current_articles.clear();

        state.borrow_mut().images.arrived(&url(PHOTO));

        assert_eq!(channels.request().text, PHOTO_BODY);
    }

    #[test]
    fn a_built_body_holds_the_cached_images() {
        let (_dir, cache) = crate::ui_test::cache_with(&[PHOTO], 3, 3);
        let request = BuildRequest { generation: 7, text: PHOTO_BODY.into(), link: None };

        let built = build_body(&cache, request);

        assert_eq!(built.generation, 7);
        let expected = rich_text::article_body_with_images(PHOTO_BODY, None, Some(&cache));
        assert_eq!(built.body, expected);
        assert_ne!(built.body, rich_text::article_body(PHOTO_BODY));
    }

    /// Turns the images off or on, as the View menu item does.
    fn toggle_images(window: &AppWindow, state: &Rc<RefCell<AppState>>) {
        connect_toggle_images(window, state);
        window.invoke_toggle_images();
    }

    /// A body with a relative image, which images off links to the full address.
    const RELATIVE_BODY: &str = "![A photo](photo.png)";
    const POST: &str = "https://img.example/post";

    fn relative_article() -> (Rc<RefCell<AppState>>, ImageChannels, i32) {
        let (state, mut channels, id) = image_article(RELATIVE_BODY);
        state.borrow_mut().current_articles.iter_mut().for_each(|a| a.link = Some(POST.into()));
        channels.opened();
        (state, channels, id)
    }

    fn off_body(markdown: &str) -> slint::StyledText {
        rich_text::article_body_with_link(markdown, Some(POST))
    }

    #[test]
    fn images_off_stops_the_downloads_and_shows_the_alt_text_form_at_once() {
        let window = crate::ui_test::new_window();
        let (state, mut channels, id) = relative_article();
        select_article_in_window(&state, &window, id, OpenMark::Read);
        let out = channels.request();
        channels.opened();

        toggle_images(&window, &state);

        assert!(!window.get_images_visible());
        assert_eq!(channels.sent(), [None]);
        assert_eq!(window.get_article_body(), off_body(RELATIVE_BODY));

        state.borrow_mut().images.arrived(&url(PHOTO));
        apply_built(&mut state.borrow_mut(), built(out.generation, "Late."), &window);
        state.borrow_mut().images.arrived(&url(PHOTO));

        assert_eq!(window.get_article_body(), off_body(RELATIVE_BODY));
        assert!(channels.requests().is_empty());
        assert!(channels.sent().is_empty());
    }

    #[test]
    fn while_images_are_off_a_select_sends_nothing_and_asks_for_no_build() {
        let window = crate::ui_test::new_window();
        let (state, mut channels, id) = relative_article();
        toggle_images(&window, &state);
        assert_eq!(channels.sent(), [None]);

        select_article_in_window(&state, &window, id, OpenMark::Read);
        assert_eq!(window.get_article_body(), off_body(RELATIVE_BODY));

        window.set_article_body(rich_text::article_body("Kept."));
        select_article_in_window(&state, &window, id, OpenMark::Read);
        assert_eq!(window.get_article_body(), rich_text::article_body("Kept."));

        state.borrow_mut().close_article();
        assert!(channels.sent().is_empty());
        assert!(channels.requests().is_empty());
    }

    #[test]
    fn images_on_again_downloads_and_builds_for_the_open_article() {
        let window = crate::ui_test::new_window();
        let (state, mut channels, id) = relative_article();
        toggle_images(&window, &state);
        select_article_in_window(&state, &window, id, OpenMark::Read);
        channels.sent();

        toggle_images(&window, &state);

        assert!(window.get_images_visible());
        assert_eq!(channels.sent(), [Some(vec![PHOTO.to_owned()])]);
        let request = channels.request();
        assert_eq!(request.text, RELATIVE_BODY);
        apply_built(&mut state.borrow_mut(), built(request.generation, "Built."), &window);
        assert_eq!(window.get_article_body(), rich_text::article_body("Built."));
    }

    #[test]
    fn a_build_from_before_images_went_off_is_dropped_and_a_new_one_follows() {
        let window = crate::ui_test::new_window();
        let (state, mut channels, id) = relative_article();
        select_article_in_window(&state, &window, id, OpenMark::Read);
        let old = channels.request();
        channels.opened();

        // Off and on again, twice, while the build and the downloads are out.
        for _ in 0..4 {
            toggle_images(&window, &state);
        }

        let open = Some(vec![PHOTO.to_owned()]);
        assert_eq!(channels.sent(), [None, open.clone(), None, open]);
        assert!(channels.requests().is_empty(), "one request is out at a time");

        apply_built(&mut state.borrow_mut(), built(old.generation, "Old."), &window);

        let no_file = rich_text::article_body_with_images(RELATIVE_BODY, Some(POST), None);
        assert_eq!(window.get_article_body(), no_file);
        let request = channels.request();
        apply_built(&mut state.borrow_mut(), built(request.generation, "New."), &window);
        assert_eq!(window.get_article_body(), rich_text::article_body("New."));
        assert!(channels.requests().is_empty());
    }

    #[test]
    fn an_emoji_image_is_a_link_with_images_off_and_text_with_images_on() {
        let body = "![🙂](https://img.example/smile.png)";
        let window = crate::ui_test::new_window();
        let (state, mut channels, id) = image_article(body);
        select_article_in_window(&state, &window, id, OpenMark::Read);
        let text = slint::StyledText::from_plain_text("🙂");
        assert_eq!(window.get_article_body(), text);

        toggle_images(&window, &state);
        assert_eq!(window.get_article_body(), rich_text::article_body(body));
        assert_ne!(window.get_article_body(), text);

        // It has no address to download, so no build follows.
        toggle_images(&window, &state);
        assert_eq!(window.get_article_body(), text);
        assert!(channels.requests().is_empty());
    }

    #[test]
    fn the_image_choice_is_saved_and_restored() {
        let window = crate::ui_test::new_window();
        let (state, mut channels, id) = relative_article();
        let saved = || saved(&state.borrow(), "images_visible");

        toggle_images(&window, &state);
        assert_eq!(saved().as_deref(), Some("false"));
        toggle_images(&window, &state);
        assert_eq!(saved().as_deref(), Some("true"));

        for (value, shown) in [(None, true), (Some("no"), true), (Some("true"), true), (Some("false"), false)] {
            let window = crate::ui_test::new_window();
            let mut s = test_state();
            if let Some(value) = value {
                s.store.session_save("images_visible", value).unwrap();
            }
            restore_images_visible(&window, &mut s).unwrap();
            assert_eq!((s.images.shown, window.get_images_visible()), (shown, shown), "{value:?}");
        }

        // A start with the choice off.
        state.borrow().store.session_save("images_visible", "false").unwrap();
        restore_images_visible(&window, &mut state.borrow_mut()).unwrap();
        channels.sent();
        select_article_in_window(&state, &window, id, OpenMark::Read);

        assert_eq!(window.get_article_body(), off_body(RELATIVE_BODY));
        assert!(channels.sent().is_empty());
        assert!(channels.requests().is_empty());
    }

    /// A shown window with a list that scrolls, its last article open,
    /// and a body that is much taller than the view.
    fn scrolled_article() -> (AppWindow, Rc<RefCell<AppState>>, i32, u64) {
        let window = crate::ui_test::new_window();
        let (mut s, mut channels) = test_state_with_images();
        let feed = feed_with_linked_articles(&mut s, &[None; 30]);
        s.load_feed(feed);
        // The last row, so that the list has to scroll to show it.
        let last = s.current_articles.last_mut().unwrap();
        last.body = Some(PHOTO_BODY.into());
        let id = last.id as i32;
        window.set_article_items(ModelRc::from(s.article_model.clone()));
        let state = Rc::new(RefCell::new(s));
        crate::ui_test::show(&window);
        select_article_in_window(&state, &window, id, OpenMark::Read);
        let generation = channels.request().generation;
        let tall = "A paragraph of the body text.\n\n".repeat(150);
        apply_built(&mut state.borrow_mut(), built(generation, &tall), &window);
        window.set_focused_panel(2);
        for _ in 0..5 {
            crate::ui_test::press_key(&window, slint::platform::Key::DownArrow);
        }
        assert_eq!(view_scroll(&window), 200.0, "the view scrolled");
        (window, state, id, generation)
    }

    fn view_scroll(window: &AppWindow) -> f32 {
        // The scroll area takes in a new body as time passes.
        i_slint_backend_testing::mock_elapsed_time(100);
        let view = i_slint_backend_testing::ElementQuery::from_root(window)
            .match_type_name("ArticleView")
            .find_first()
            .expect("the article view");
        let top = view.testable_property_value("scroll-top").expect("a scroll offset");
        top.trim_end_matches("px").parse().unwrap()
    }

    /// Where each row of the list is, which moves as the list scrolls.
    fn list_rows(window: &AppWindow) -> Vec<f32> {
        i_slint_backend_testing::mock_elapsed_time(100);
        i_slint_backend_testing::ElementQuery::from_root(window)
            .match_id("ArticleList::row")
            .find_all()
            .iter()
            .map(|row| row.absolute_position().y)
            .collect()
    }

    #[test]
    fn a_click_on_the_row_of_the_open_article_keeps_the_scroll_offset() {
        let (window, state, id, _) = scrolled_article();

        select_article_in_window(&state, &window, id, OpenMark::Read);

        assert_eq!(view_scroll(&window), 200.0);
    }

    #[test]
    fn a_built_body_leaves_the_read_state_the_selection_the_focus_and_the_scrolls() {
        let (window, state, id, generation) = scrolled_article();
        window.set_focused_panel(1);
        // As U does.
        assert_eq!(state.borrow_mut().toggle_read(), Some(false));
        let look = |window: &AppWindow, state: &Rc<RefCell<AppState>>| {
            let read = state.borrow().current_articles.iter().find(|a| a.id == i64::from(id)).map(|a| a.is_read);
            (
                read,
                window.get_selected_article_id(),
                window.get_focused_panel(),
                list_rows(window),
                view_scroll(window),
                window.get_article_has_content(),
            )
        };
        let before = look(&window, &state);
        assert_eq!(before.0, Some(false));
        assert!(!before.3.is_empty(), "the list shows rows");

        let taller = "Another paragraph of the body text.\n\n".repeat(200);
        apply_built(&mut state.borrow_mut(), built(generation, &taller), &window);

        assert_eq!(window.get_article_body(), rich_text::article_body(&taller));
        assert_eq!(look(&window, &state), before);
    }

    #[test]
    fn the_image_folder_is_in_the_cache_folder_of_the_system() {
        let home = || Some(PathBuf::from("/home/u"));
        let cache_home = |value: &str| Some(OsString::from(value));
        let dir = |variable, macos| images_dir_in(home(), variable, macos);
        assert_eq!(
            dir(cache_home("/xdg"), true),
            PathBuf::from("/home/u/Library/Caches/R2S2/images")
        );
        assert_eq!(dir(cache_home("/xdg"), false), PathBuf::from("/xdg/R2S2/images"));
        for unset in [None, cache_home(""), cache_home("relative")] {
            assert_eq!(dir(unset, false), PathBuf::from("/home/u/.cache/R2S2/images"));
        }
    }

    // ── FreshRSS account ─────────────────────────────────────────────────────

    use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};

    struct SignInFixture {
        f: MenuFixture,
        sign_ins: Rc<SignIns>,
        account_commands: tmpsc::UnboundedReceiver<AccountCommand>,
        sync_commands: tmpsc::UnboundedReceiver<SyncCommand>,
    }

    /// A window with a Local feed in the folder News, with the sign-in items connected.
    fn sign_in_fixture() -> SignInFixture {
        let mut s = test_state();
        let (tx_sync, sync_commands) = tmpsc::unbounded_channel();
        s.tx_cmd = tx_sync;
        let news = s.store.insert_folder("News").unwrap();
        s.store.insert_feed("https://a.example/feed", Some(news)).unwrap();
        s.reload_sidebar();
        let f = menu_fixture(s);
        connect_selection(&f.window, &f.state);
        f.window.set_feed_items(ModelRc::from(f.state.borrow().feed_model.clone()));
        let (tx, account_commands) = tmpsc::unbounded_channel();
        let sign_ins = connect_sign_in(&f.window, &f.state, tx);
        SignInFixture { f, sign_ins, account_commands, sync_commands }
    }

    /// A FreshRSS source with a folder "Remote" that holds one feed with one article.
    struct Remote {
        source: i64,
        folder: i64,
        feed: i64,
    }

    const REMOTE_URL: &str = "https://remote.example/feed";

    fn add_account(f: &MenuFixture) -> Remote {
        let remote = {
            let mut s = f.state.borrow_mut();
            let source = s.store.add_freshrss_account("https://rss.example.com", "alice", "old-token").unwrap();
            let folder = s.store.insert_folder_in_source("Remote", source).unwrap();
            let feed = s.store.insert_feed_in_source(REMOTE_URL, Some(folder), source).unwrap();
            s.store.upsert_articles(&[article(feed, "r1")]).unwrap();
            s.reload_sidebar();
            Remote { source, folder, feed }
        };
        ui_state::refresh(&f.window, &f.state.borrow());
        remote
    }

    fn active(dialog: &impl ComponentHandle) {
        dialog.window().dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(true));
    }

    fn press(dialog: &impl ComponentHandle, key: slint::platform::Key) {
        let text: SharedString = key.into();
        dialog.window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text: text.clone() });
        dialog.window().dispatch_event(slint::platform::WindowEvent::KeyReleased { text });
    }

    impl SignInFixture {
        fn add_dialog(&self) -> AddAccountDialog {
            match self.sign_ins.dialog.borrow().as_ref() {
                Some(SignInDialog::Add(dialog, _)) => dialog.clone_strong(),
                _ => panic!("no Add dialog"),
            }
        }

        fn password_dialog(&self) -> ApiPasswordDialog {
            match self.sign_ins.dialog.borrow().as_ref() {
                Some(SignInDialog::Password(dialog, _)) => dialog.clone_strong(),
                _ => panic!("no password dialog"),
            }
        }

        fn open_add(&self) -> AddAccountDialog {
            self.f.click("File", "Add FreshRSS Account…");
            let dialog = self.add_dialog();
            active(&dialog);
            dialog
        }

        fn open_password(&self) -> ApiPasswordDialog {
            self.f.click("File", "Enter API Password…");
            let dialog = self.password_dialog();
            active(&dialog);
            dialog
        }

        /// The sign-ins since the last call: generation, address, user and password.
        fn sent(&mut self) -> Vec<(u64, String, String, String)> {
            std::iter::from_fn(|| self.account_commands.try_recv().ok())
                .filter_map(|command| match command {
                    AccountCommand::SignIn { generation, server_url, username, password } => {
                        Some((generation, server_url, username, password))
                    }
                    AccountCommand::Cancel | AccountCommand::SendMarks { .. } | AccountCommand::CancelSend => None,
                })
                .collect()
        }

        /// Fill the Add dialog, press Enter, and return the generation of the sign-in.
        fn submit(&mut self, dialog: &AddAccountDialog) -> u64 {
            dialog.set_server_url("rss.example.com/".into());
            dialog.set_user("alice".into());
            dialog.set_password("secret-pass".into());
            press(dialog, slint::platform::Key::Return);
            let sent = self.sent();
            assert_eq!(sent.len(), 1, "one sign-in");
            sent[0].0
        }

        fn answer(&self, generation: u64, result: Result<&str, FreshRssError>) {
            let done = SignInResult { generation, result: result.map(String::from) };
            apply_sign_in(&self.f.state, &self.f.window, &self.sign_ins, done);
        }

        fn account(&self) -> Option<FreshRssAccount> {
            self.f.state.borrow().account()
        }

        fn headers(&self) -> Vec<String> {
            let s = self.f.state.borrow();
            s.feed_model.iter().filter(|i| i.kind == SidebarKind::Source).map(|i| i.title.to_string()).collect()
        }
    }

    fn labels_of(dialog: &impl ComponentHandle) -> Vec<String> {
        ElementQuery::from_root(dialog)
            .match_predicate(|_| true)
            .find_all()
            .iter()
            .filter_map(|e| e.accessible_label())
            .map(String::from)
            .collect()
    }

    fn element(dialog: &impl ComponentHandle, role: AccessibleRole, label: &str) -> ElementHandle {
        ElementQuery::from_root(dialog)
            .match_predicate({
                let label = label.to_string();
                move |e| e.accessible_role() == Some(role) && e.accessible_label().is_some_and(|l| l == label.as_str())
            })
            .find_first()
            .unwrap_or_else(|| panic!("no {role:?} {label}"))
    }

    fn button_enabled(dialog: &impl ComponentHandle, label: &str) -> bool {
        element(dialog, AccessibleRole::Button, label).accessible_enabled() != Some(false)
    }

    fn field_description(dialog: &impl ComponentHandle, label: &str) -> String {
        element(dialog, AccessibleRole::TextInput, label).accessible_description().unwrap_or_default().into()
    }

    const WARNING: &str = "This address is not encrypted. Others on the network can read your password and articles.";

    #[test]
    fn the_add_dialog_has_its_texts_and_the_focus_on_the_url() {
        let fx = sign_in_fixture();
        let dialog = fx.open_add();

        let labels = labels_of(&dialog);
        for text in [
            "Server URL:",
            "User:",
            "API password:",
            "Set in your FreshRSS profile. Not the web password.",
            "Your Local feeds",
            "A Local feed that is also on the server moves to FreshRSS, with its articles and its read and starred marks.",
            "Cancel",
            "Sign In",
        ] {
            assert!(labels.iter().any(|l| l == text), "no {text:?} in {labels:?}");
        }
        assert!(!labels.iter().any(|l| l == WARNING || l == "Signing in…"), "{labels:?}");
        let url = element(&dialog, AccessibleRole::TextInput, "Server URL:");
        assert_eq!(url.accessible_placeholder_text().as_deref(), Some("https://rss.example.com"));
        assert!(dialog.get_url_has_focus());
    }

    #[test]
    fn sign_in_is_enabled_only_when_each_field_has_text() {
        let mut fx = sign_in_fixture();
        let dialog = fx.open_add();
        for (url, user, password) in [("", "u", "p"), ("a", "", "p"), ("a", "u", "")] {
            dialog.set_server_url(url.into());
            dialog.set_user(user.into());
            dialog.set_password(password.into());
            assert!(!button_enabled(&dialog, "Sign In"), "{url:?} {user:?} {password:?}");
            press(&dialog, slint::platform::Key::Return);
        }
        assert!(fx.sent().is_empty());

        dialog.set_password("p".into());
        assert!(button_enabled(&dialog, "Sign In"));
    }

    #[test]
    fn an_http_address_warns_before_sign_in() {
        let fx = sign_in_fixture();
        let dialog = fx.open_add();
        let warns = |typed: &str| {
            dialog.set_server_url(typed.into());
            labels_of(&dialog).iter().any(|l| l == WARNING)
        };
        assert!(warns("http://nas.local"));
        assert!(warns(" HTTP://nas.local"));
        for typed in ["https://nas.local", "nas.local", "http:/", ""] {
            assert!(!warns(typed), "{typed:?}");
        }
    }

    #[test]
    fn enter_signs_in_with_the_web_address_and_shows_the_check() {
        let mut fx = sign_in_fixture();
        let dialog = fx.open_add();
        dialog.set_server_url("rss.example.com/reader/".into());
        dialog.set_user("alice".into());
        dialog.set_password("secret-pass".into());

        press(&dialog, slint::platform::Key::Return);

        let sent = fx.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(
            (sent[0].1.as_str(), sent[0].2.as_str(), sent[0].3.as_str()),
            ("https://rss.example.com/reader", "alice", "secret-pass")
        );
        assert!(dialog.get_busy());
        assert!(dialog.get_cancel_has_focus());
        for label in ["Server URL:", "User:", "API password:"] {
            let field = element(&dialog, AccessibleRole::TextInput, label);
            assert_eq!(field.accessible_enabled(), Some(false), "{label}");
        }
        assert!(!button_enabled(&dialog, "Sign In"));
        let progress = element(&dialog, AccessibleRole::Text, "Signing in…");
        assert_eq!(progress.accessible_live_region(), Some(i_slint_backend_testing::AccessibleLiveness::Polite));
        assert!(fx.account().is_none(), "nothing is saved before the answer");
    }

    #[test]
    fn a_bad_address_shows_its_error_and_sends_nothing() {
        let mut fx = sign_in_fixture();
        let dialog = fx.open_add();
        dialog.set_server_url("https://user:pass@rss.example.com".into());
        dialog.set_user("alice".into());
        dialog.set_password("p".into());

        press(&dialog, slint::platform::Key::Return);

        assert!(fx.sent().is_empty());
        assert_eq!(dialog.get_error(), "This is not a web address. Enter an address such as https://rss.example.com.");
        assert!(dialog.get_url_has_focus());
    }

    #[test]
    fn each_failure_shows_its_text_and_moves_the_focus_and_saves_nothing() {
        use FreshRssError::*;
        #[derive(Debug, PartialEq)]
        enum Focus {
            Url,
            Password,
            SignIn,
        }
        let cases = [
            (SignInRefused, "Sign-in failed. Check the user and the API password.", Focus::Password),
            (Unreachable, "R2S2 cannot reach the server. Check the address and your connection.", Focus::Url),
            (
                NotFreshRss,
                "No FreshRSS API answers at this address. Check the address, and that FreshRSS allows API access.",
                Focus::Url,
            ),
            (Certificate, "R2S2 cannot trust the certificate of this server, so it did not sign in.", Focus::Url),
            (
                ServerStatus(503),
                "The server answered with error 503. Check that FreshRSS allows API access.",
                Focus::SignIn,
            ),
            (
                ServerStatus(500),
                "The server answered with error 500 (Internal Server Error). Try again later.",
                Focus::SignIn,
            ),
            (ServerStatus(599), "The server answered with error 599. Try again later.", Focus::SignIn),
        ];
        let mut fx = sign_in_fixture();
        let dialog = fx.open_add();
        for (cause, text, focus) in cases {
            let generation = fx.submit(&dialog);

            fx.answer(generation, Err(cause));

            assert_eq!(dialog.get_error(), text);
            assert!(!dialog.get_busy() && dialog.window().is_visible(), "{cause:?}");
            let focused = (dialog.get_url_has_focus(), dialog.get_password_has_focus(), dialog.get_sign_in_has_focus());
            let wanted = (focus == Focus::Url, focus == Focus::Password, focus == Focus::SignIn);
            assert_eq!(focused, wanted, "{cause:?}");
            let shown = element(&dialog, AccessibleRole::Text, text);
            assert_eq!(shown.accessible_live_region(), Some(i_slint_backend_testing::AccessibleLiveness::Polite));
            let described = |label| field_description(&dialog, label);
            assert_eq!(described("Server URL:"), if focus == Focus::Url { text } else { "" }, "{cause:?}");
            assert_eq!(described("API password:"), if focus == Focus::Password { text } else { "" }, "{cause:?}");
            assert!(fx.account().is_none(), "{cause:?}");
            assert!(fx.headers().is_empty());
        }
    }

    #[test]
    fn a_successful_sign_in_saves_the_account_and_shows_both_headers() {
        let mut fx = sign_in_fixture();
        assert!(fx.headers().is_empty(), "no header without an account");
        let dialog = fx.open_add();
        let generation = fx.submit(&dialog);

        fx.answer(generation, Ok("the-token"));

        assert!(!dialog.window().is_visible());
        let account = fx.account().expect("an account");
        assert_eq!(
            (account.server_url.as_str(), account.username.as_str(), account.auth_token.as_str()),
            ("https://rss.example.com", "alice", "the-token")
        );
        assert_eq!(fx.headers(), ["Local", "FreshRSS"]);
        assert!(!fx.f.window.get_add_account_action().enabled);
        assert!(fx.f.window.get_enter_password_action().enabled);
    }

    #[test]
    fn a_sign_in_that_cannot_be_saved_shows_why() {
        let mut fx = sign_in_fixture();
        let dialog = fx.open_add();
        let generation = fx.submit(&dialog);
        // A second account breaks the one-account index.
        fx.f.state.borrow().store.add_freshrss_account("https://other.example", "u", "t").unwrap();

        fx.answer(generation, Ok("the-token"));

        let error = dialog.get_error();
        assert!(error.starts_with("R2S2 could not save the account: "), "{error}");
        assert!(dialog.window().is_visible() && !dialog.get_busy());
    }

    #[test]
    fn a_new_token_that_cannot_be_saved_shows_why() {
        let mut fx = sign_in_fixture();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("test.db");
        fx.f.state.borrow_mut().store = SqliteStore::open(&path).unwrap();
        add_account(&fx.f);
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch("CREATE TRIGGER fail BEFORE UPDATE ON freshrss_accounts BEGIN SELECT RAISE(ABORT, 'no'); END;")
            .unwrap();
        let dialog = fx.open_password();
        dialog.set_password("p".into());
        press(&dialog, slint::platform::Key::Return);
        let generation = fx.sent().remove(0).0;

        fx.answer(generation, Ok("new-token"));

        let error = dialog.get_error();
        assert!(error.starts_with("R2S2 could not save the account: "), "{error}");
        assert!(dialog.window().is_visible() && !dialog.get_busy());
        assert_eq!(fx.account().unwrap().auth_token, "old-token");
    }

    #[test]
    fn every_way_out_of_the_add_dialog_drops_the_password() {
        type Way = (&'static str, fn(&mut SignInFixture, &AddAccountDialog));
        let ways: [Way; 5] = [
            ("success", |fx, d| {
                let generation = fx.submit(d);
                fx.answer(generation, Ok("token"));
            }),
            ("Cancel", |_, d| element(d, AccessibleRole::Button, "Cancel").invoke_accessible_default_action()),
            ("Escape", |_, d| press(d, slint::platform::Key::Escape)),
            ("close", |_, d| d.window().dispatch_event(slint::platform::WindowEvent::CloseRequested)),
            // A new dialog replaces this one.
            ("replace", |fx, _| fx.f.window.invoke_add_freshrss_account()),
        ];
        for (name, way) in ways {
            let mut fx = sign_in_fixture();
            let dialog = fx.open_add();
            dialog.set_password("secret-pass".into());

            way(&mut fx, &dialog);

            assert_eq!(dialog.get_password(), "", "{name}");
            assert!(!dialog.window().is_visible(), "{name}");
            let held = fx.sign_ins.dialog.borrow().is_some();
            assert_eq!(held, name == "replace", "{name}");
        }
    }

    #[test]
    fn every_way_out_of_the_password_dialog_drops_the_password() {
        type Way = (&'static str, fn(&mut SignInFixture, &ApiPasswordDialog, i64));
        let ways: [Way; 6] = [
            ("success", |fx, d, _| {
                press(d, slint::platform::Key::Return);
                let generation = fx.sent().remove(0).0;
                fx.answer(generation, Ok("token"));
            }),
            ("Cancel", |_, d, _| element(d, AccessibleRole::Button, "Cancel").invoke_accessible_default_action()),
            ("Escape", |_, d, _| press(d, slint::platform::Key::Escape)),
            ("close", |_, d, _| d.window().dispatch_event(slint::platform::WindowEvent::CloseRequested)),
            ("replace", |fx, _, _| fx.f.window.invoke_enter_api_password()),
            ("account gone", |fx, d, source| {
                remove_source_in_window(&fx.f.state, &fx.f.window, source as i32);
                press(d, slint::platform::Key::Return);
            }),
        ];
        for (name, way) in ways {
            let mut fx = sign_in_fixture();
            let remote = add_account(&fx.f);
            let dialog = fx.open_password();
            dialog.set_password("secret-pass".into());

            way(&mut fx, &dialog, remote.source);

            assert_eq!(dialog.get_password(), "", "{name}");
            assert!(!dialog.window().is_visible(), "{name}");
            let held = fx.sign_ins.dialog.borrow().is_some();
            assert_eq!(held, name == "replace", "{name}");
        }
    }

    #[test]
    fn no_column_of_the_database_holds_the_password() {
        let mut fx = sign_in_fixture();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("test.db");
        fx.f.state.borrow_mut().store = SqliteStore::open(&path).unwrap();
        let dialog = fx.open_add();
        let generation = fx.submit(&dialog);

        fx.answer(generation, Ok("the-token"));

        let db = rusqlite::Connection::open(&path).unwrap();
        let tables: Vec<String> = db
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let mut values = String::new();
        for table in tables {
            let mut stmt = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
            let columns = stmt.column_count();
            let mut rows = stmt.query([]).unwrap();
            while let Some(row) = rows.next().unwrap() {
                for column in 0..columns {
                    values.push_str(&format!("{:?} ", row.get_ref(column).unwrap().as_str()));
                }
            }
        }
        assert!(values.contains("the-token"), "{values}");
        assert!(!values.contains("secret-pass"), "{values}");
    }

    #[test]
    fn cancel_escape_and_the_close_button_stop_the_check_and_save_nothing() {
        type Way = (&'static str, fn(&AddAccountDialog));
        let ways: [Way; 3] = [
            ("Cancel", |d| element(d, AccessibleRole::Button, "Cancel").invoke_accessible_default_action()),
            ("Escape", |d| press(d, slint::platform::Key::Escape)),
            ("close", |d| d.window().dispatch_event(slint::platform::WindowEvent::CloseRequested)),
        ];
        for (name, way) in ways {
            let mut fx = sign_in_fixture();
            let dialog = fx.open_add();
            let generation = fx.submit(&dialog);

            way(&dialog);

            assert!(!dialog.window().is_visible(), "{name}");
            let cancels = std::iter::from_fn(|| fx.account_commands.try_recv().ok())
                .filter(|c| matches!(c, AccountCommand::Cancel))
                .count();
            assert_eq!(cancels, 1, "{name}");
            fx.answer(generation, Ok("late"));
            assert!(fx.account().is_none(), "{name}");
        }
    }

    #[test]
    fn the_answer_to_a_replaced_dialog_saves_nothing() {
        let mut fx = sign_in_fixture();
        let first = fx.open_add();
        let old = fx.submit(&first);
        let second = fx.open_add();
        assert!(!first.window().is_visible());
        let new = fx.submit(&second);

        fx.answer(old, Ok("old"));
        assert!(fx.account().is_none());

        fx.answer(new, Ok("new"));
        assert_eq!(fx.account().unwrap().auth_token, "new");
    }

    #[test]
    fn the_password_dialog_names_the_account_and_focuses_the_password() {
        let fx = sign_in_fixture();
        add_account(&fx.f);
        let dialog = fx.open_password();

        let labels = labels_of(&dialog);
        for text in ["Server URL:", "https://rss.example.com", "User:", "alice", "API password:", "Cancel", "Sign In"] {
            assert!(labels.iter().any(|l| l == text), "no {text:?} in {labels:?}");
        }
        assert!(!labels.iter().any(|l| l == WARNING), "{labels:?}");
        assert!(dialog.get_password_has_focus());
        assert!(!button_enabled(&dialog, "Sign In"));
    }

    #[test]
    fn the_password_dialog_warns_for_an_http_address() {
        let fx = sign_in_fixture();
        fx.f.state.borrow().store.add_freshrss_account("http://nas.local", "alice", "t").unwrap();
        fx.f.state.borrow_mut().reload_sidebar();
        ui_state::refresh(&fx.f.window, &fx.f.state.borrow());

        let dialog = fx.open_password();

        assert!(labels_of(&dialog).iter().any(|l| l == WARNING));
    }

    #[test]
    fn a_new_password_saves_the_token_only_on_success_and_keeps_the_data() {
        let mut fx = sign_in_fixture();
        let remote = add_account(&fx.f);
        let dialog = fx.open_password();
        dialog.set_password("secret-pass".into());
        press(&dialog, slint::platform::Key::Return);
        let (generation, address, user, password) = fx.sent().remove(0);
        assert_eq!(
            (address.as_str(), user.as_str(), password.as_str()),
            ("https://rss.example.com", "alice", "secret-pass")
        );
        assert!(dialog.get_busy() && dialog.get_cancel_has_focus());

        fx.answer(generation, Err(FreshRssError::SignInRefused));
        assert_eq!(dialog.get_error(), "Sign-in failed. Check the API password.");
        assert!(dialog.get_password_has_focus());
        assert_eq!(field_description(&dialog, "API password:"), "Sign-in failed. Check the API password.");
        assert_eq!(fx.account().unwrap().auth_token, "old-token");

        press(&dialog, slint::platform::Key::Return);
        let generation = fx.sent().remove(0).0;
        fx.answer(generation, Err(FreshRssError::Unreachable));
        assert_eq!(dialog.get_error(), "R2S2 cannot reach the server. Check your connection.");
        assert!(dialog.get_password_has_focus());

        press(&dialog, slint::platform::Key::Return);
        let generation = fx.sent().remove(0).0;
        fx.answer(generation, Ok("new-token"));
        assert!(!dialog.window().is_visible());
        let account = fx.account().unwrap();
        assert_eq!((account.source_id, account.auth_token.as_str()), (remote.source, "new-token"));
        let s = fx.f.state.borrow();
        assert_eq!(s.store.get_articles_for_feed(remote.feed).unwrap().len(), 1);
    }

    #[test]
    fn escape_on_the_password_dialog_saves_nothing() {
        let mut fx = sign_in_fixture();
        add_account(&fx.f);
        let dialog = fx.open_password();
        dialog.set_password("p".into());
        press(&dialog, slint::platform::Key::Return);
        let generation = fx.sent().remove(0).0;

        press(&dialog, slint::platform::Key::Escape);
        fx.answer(generation, Ok("late"));

        assert!(!dialog.window().is_visible());
        assert_eq!(fx.account().unwrap().auth_token, "old-token");
    }

    #[test]
    fn the_account_items_follow_the_account() {
        let fx = sign_in_fixture();
        let enabled = || {
            crate::ui_test::open_menu(&fx.f.window, "File");
            let entries = article_menu_entries(&fx.f.window);
            crate::ui_test::close_menu(&fx.f.window);
            let of = |title: &str| entries.iter().find(|(t, _)| t == title).expect("the item").1;
            (of("Add FreshRSS Account…"), of("Enter API Password…"))
        };
        assert_eq!(enabled(), (true, false), "without an account");

        add_account(&fx.f);

        assert_eq!(enabled(), (false, true), "with an account");
    }

    /// Right-clicks a sidebar row, and returns the entries of its menu.
    fn sidebar_context_entries(f: &MenuFixture, kind: SidebarKind, source: i64, id: i64) -> Vec<(String, bool)> {
        let row = kind_row(&f.state.borrow(), kind, source, id);
        ElementHandle::find_by_element_id(&f.window, "FeedList::main-area")
            .nth(row)
            .expect("the row")
            .mock_single_click(slint::platform::PointerEventButton::Right);
        let entries = article_menu_entries(&f.window);
        crate::ui_test::close_menu(&f.window);
        entries
    }

    #[test]
    fn the_context_menus_of_freshrss_rows() {
        let fx = sign_in_fixture();
        let r = add_account(&fx.f);
        let entries = |kind, id| sidebar_context_entries(&fx.f, kind, r.source, id);
        let off = |title: &str| (title.to_string(), false);
        let on = |title: &str| (title.to_string(), true);

        assert_eq!(
            entries(SidebarKind::Source, r.source),
            [on("Enter API Password…"), (SEPARATOR.to_string(), false), on("Remove Source")]
        );
        assert_eq!(entries(SidebarKind::Folder, r.folder), [off("Rename Folder…"), off("Remove Folder")]);
        fx.f.window.invoke_remove_folder(r.folder as i32);
        assert!(fx.f.removal.borrow().is_none(), "a FreshRSS folder gets no dialog");
        assert_eq!(
            entries(SidebarKind::Feed, r.feed),
            [off("Remove Feed"), off("Move to Folder"), (SEPARATOR.to_string(), false), on("Copy Feed URL")]
        );
    }

    #[test]
    fn both_copy_feed_url_entries_copy_the_stored_url_of_a_freshrss_feed() {
        let fx = sign_in_fixture();
        connect_copy_feed_url(&fx.f.window, &fx.f.state);
        let r = add_account(&fx.f);
        let url = fx.f.state.borrow().listed_feed(r.feed).unwrap().url.clone();
        fx.f.window.invoke_feed_selected(r.feed as i32);
        ui_state::refresh(&fx.f.window, &fx.f.state.borrow());
        assert!(fx.f.window.get_copy_feed_url_action().enabled);

        fx.f.click("Edit", "Copy Feed URL");
        assert_eq!(pasted_text(), url);

        fx.f.window.set_clipboard_text("cleared".into());
        fx.f.window.invoke_copy_clipboard_text();
        let row = kind_row(&fx.f.state.borrow(), SidebarKind::Feed, r.source, r.feed);
        ElementHandle::find_by_element_id(&fx.f.window, "FeedList::main-area")
            .nth(row)
            .unwrap()
            .mock_single_click(slint::platform::PointerEventButton::Right);
        crate::ui_test::click(&crate::ui_test::menu_entry(&fx.f.window, "Copy Feed URL"));
        assert_eq!(pasted_text(), url);
    }

    #[test]
    fn the_header_menu_item_opens_the_password_dialog() {
        let fx = sign_in_fixture();
        let r = add_account(&fx.f);
        let row = kind_row(&fx.f.state.borrow(), SidebarKind::Source, r.source, r.source);
        ElementHandle::find_by_element_id(&fx.f.window, "FeedList::main-area")
            .nth(row)
            .unwrap()
            .mock_single_click(slint::platform::PointerEventButton::Right);

        crate::ui_test::click(&crate::ui_test::menu_entry(&fx.f.window, "Enter API Password…"));

        fx.password_dialog();
    }

    #[test]
    fn the_edit_menu_cannot_change_freshrss_rows() {
        let fx = sign_in_fixture();
        let r = add_account(&fx.f);
        let w = &fx.f.window;

        w.invoke_feed_selected(r.feed as i32);
        ui_state::refresh(w, &fx.f.state.borrow());
        assert!(!w.get_remove_feed_action().enabled && !w.get_move_feed_action().enabled);

        w.invoke_folder_selected(r.source as i32, r.folder as i32);
        ui_state::refresh(w, &fx.f.state.borrow());
        assert!(!w.get_rename_folder_action().enabled);

        w.invoke_source_selected(r.source as i32);
        ui_state::refresh(w, &fx.f.state.borrow());
        assert!(w.get_remove_source_action().enabled);
    }

    #[test]
    fn a_freshrss_feed_row_does_not_drag() {
        let fx = sign_in_fixture();
        let r = add_account(&fx.f);
        let (local, remote) = {
            let s = fx.f.state.borrow();
            let local = s.store.get_local_feeds().unwrap()[0].id;
            (row_of_feed(&s, local), row_of_feed(&s, r.feed))
        };
        for (name, row, drags) in [("Local", local, true), ("FreshRSS", remote, false)] {
            let (x, y) = row_point(&fx.f.window, row);
            crate::ui_test::start_drag(&fx.f.window, x, y);
            assert_eq!(dragged_feed(&fx.f.window) >= 0, drags, "{name}");
            crate::ui_test::pointer_release(&fx.f.window, 900.0, 300.0);
        }
    }

    #[test]
    fn add_feed_with_a_freshrss_selection_adds_to_local_unfiled() {
        let fx = sign_in_fixture();
        let r = add_account(&fx.f);
        for (selection, url) in [
            (Selection::Source(r.source), "https://one.example/feed"),
            (Selection::Folder { source_id: r.source, folder_id: r.folder }, "https://two.example/feed"),
            (Selection::Feed(r.feed), "https://three.example/feed"),
        ] {
            fx.f.state.borrow_mut().selected = selection.clone();

            add_feed_in_window(&fx.f.state, &fx.f.window, url);

            let s = fx.f.state.borrow();
            let feed = s.store.get_feeds().unwrap().into_iter().find(|f| f.url == url).expect("the feed");
            assert_eq!((feed.source_id, feed.folder_id), (LOCAL_SOURCE_ID, None), "{selection:?}");
        }
    }

    #[test]
    fn add_feed_of_a_freshrss_url_selects_it_and_fetches_nothing() {
        let mut fx = sign_in_fixture();
        let r = add_account(&fx.f);

        add_feed_in_window(&fx.f.state, &fx.f.window, REMOTE_URL);

        let s = fx.f.state.borrow();
        assert_eq!(s.selected, Selection::Feed(r.feed));
        assert_eq!(s.store.get_feeds().unwrap().len(), 2);
        assert!(commands(&mut fx.sync_commands).is_empty());
    }

    #[test]
    fn add_feed_of_an_address_near_a_freshrss_url_selects_it_and_fetches_nothing() {
        let mut fx = sign_in_fixture();
        let r = add_account(&fx.f);
        let near = REMOTE_URL.replacen("https://", "http://www.", 1) + "/";

        add_feed_in_window(&fx.f.state, &fx.f.window, &near);

        let s = fx.f.state.borrow();
        assert_eq!(s.selected, Selection::Feed(r.feed));
        assert_eq!(s.store.get_feeds().unwrap().len(), 2);
        assert!(commands(&mut fx.sync_commands).is_empty());
    }

    #[test]
    fn an_import_of_an_address_near_a_freshrss_url_adds_and_fetches_nothing() {
        let mut fx = sign_in_fixture();
        add_account(&fx.f);
        let near = REMOTE_URL.replacen("https://", "http://", 1);

        import_opml_in_window(&fx.f.state, &fx.f.window, &format!("<outline xmlUrl=\"{near}\"/>\n"));

        assert_eq!(fx.f.state.borrow().store.get_feeds().unwrap().len(), 2);
        assert!(commands(&mut fx.sync_commands).is_empty());
    }

    #[test]
    fn an_import_shows_a_new_folder_when_it_adds_no_feed() {
        let fx = sign_in_fixture();
        add_account(&fx.f);

        import_opml_in_window(
            &fx.f.state,
            &fx.f.window,
            &format!("<outline text=\"Copies\">\n<outline xmlUrl=\"{REMOTE_URL}\"/>\n</outline>\n"),
        );

        let s = fx.f.state.borrow();
        let folder = s.store.get_folders().unwrap().into_iter().find(|f| f.name == "Copies").expect("the folder");
        assert!(s.sidebar_row(SidebarKind::Folder, LOCAL_SOURCE_ID as i32, folder.id as i32).is_some());
    }

    #[test]
    fn an_import_puts_its_folders_and_feeds_in_the_local_source() {
        let fx = sign_in_fixture();
        let r = add_account(&fx.f);
        fx.f.state.borrow_mut().selected = Selection::Source(r.source);

        import_opml_in_window(
            &fx.f.state,
            &fx.f.window,
            "<outline text=\"Remote\">\n<outline xmlUrl=\"https://new.example/feed\"/>\n</outline>\n",
        );

        let s = fx.f.state.borrow();
        let feed = s.store.get_feeds().unwrap().into_iter().find(|f| f.url == "https://new.example/feed").unwrap();
        let folder = s.store.get_folders().unwrap().into_iter().find(|f| Some(f.id) == feed.folder_id).unwrap();
        assert_eq!((feed.source_id, folder.source_id), (LOCAL_SOURCE_ID, LOCAL_SOURCE_ID));
    }

    #[test]
    fn remove_source_removes_the_account() {
        let fx = sign_in_fixture();
        let r = add_account(&fx.f);

        remove_source_in_window(&fx.f.state, &fx.f.window, r.source as i32);

        assert!(fx.account().is_none());
        assert!(fx.headers().is_empty());
        assert!(fx.f.window.get_add_account_action().enabled);
        assert_eq!(fx.f.state.borrow().store.get_feeds().unwrap().len(), 1);
    }

    #[test]
    fn a_saved_sign_in_asks_for_a_freshrss_sync() {
        let mut fx = sign_in_fixture();
        let (tx_cmd, mut rx_cmd) = tmpsc::unbounded_channel();
        fx.f.state.borrow_mut().tx_cmd = tx_cmd;
        let mut syncs = || {
            std::iter::from_fn(|| rx_cmd.try_recv().ok())
                .filter(|command| matches!(command, SyncCommand::SyncFreshRss))
                .count()
        };

        let dialog = fx.open_add();
        let generation = fx.submit(&dialog);
        fx.answer(generation, Err(FreshRssError::SignInRefused));
        assert_eq!(syncs(), 0, "a failed sign-in");
        let generation = fx.submit(&dialog);
        fx.answer(generation, Ok("token"));
        assert_eq!(syncs(), 1, "Add Account");

        let dialog = fx.open_password();
        dialog.set_password("p".into());
        press(&dialog, slint::platform::Key::Return);
        let generation = fx.sent().remove(0).0;
        fx.answer(generation, Ok("new-token"));
        assert_eq!(syncs(), 1, "Enter API Password");
    }

    /// The titles of the article rows.
    fn row_titles(s: &AppState) -> Vec<String> {
        s.article_model.rows.borrow().iter().map(|r| r.title.clone()).collect()
    }

    /// Do to the store what a FreshRSS sync can do, then give the window its update.
    fn synced(f: &MenuFixture, database: &tempfile::TempDir, statements: &str) {
        let connection = rusqlite::Connection::open(database.path().join("test.db")).unwrap();
        connection.execute_batch(&format!("PRAGMA foreign_keys = ON; {statements}")).unwrap();
        apply_update_to_window(&mut f.state.borrow_mut(), UiUpdate::SourceSynced, &f.window);
    }

    /// A window with the account of `add_account` in a database file, and articles "r1" and "r2" in its feed.
    fn synced_fixture() -> (MenuFixture, Remote, tempfile::TempDir) {
        let f = menu_fixture(test_state());
        connect_selection(&f.window, &f.state);
        let folder = tempfile::tempdir().unwrap();
        f.state.borrow_mut().store = SqliteStore::open(&folder.path().join("test.db")).unwrap();
        let remote = add_account(&f);
        {
            let mut s = f.state.borrow_mut();
            s.store.upsert_articles(&[article(remote.feed, "r2")]).unwrap();
            s.reload_sidebar();
        }
        (f, remote, folder)
    }

    /// What a sync writes when it moves a Local feed to the FreshRSS source.
    fn move_sql(feed: i64, source: i64) -> String {
        format!("UPDATE feeds SET source_id = {source}, remote_id = 'feed/9', folder_id = NULL WHERE id = {feed}")
    }

    /// A Local feed in no folder with the article "l1".
    fn add_local_unfiled(f: &MenuFixture) -> i64 {
        let mut s = f.state.borrow_mut();
        let feed = s.store.insert_feed("https://moving.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(feed, "l1")]).unwrap();
        s.reload_sidebar();
        feed
    }

    #[test]
    fn a_remove_feed_confirmation_of_a_feed_that_moved_removes_nothing() {
        let (f, remote, db) = synced_fixture();
        let local = add_local_unfiled(&f);
        f.window.invoke_feed_selected(local as i32);
        f.window.invoke_remove_feed(local as i32);
        let dialog = f.removal.borrow().as_ref().expect("the dialog opens").clone_strong();
        synced(&f, &db, &move_sql(local, remote.source));

        click_dialog_button(&dialog, "Remove");

        assert!(!dialog.window().is_visible());
        let s = f.state.borrow();
        assert!(s.store.get_feeds().unwrap().iter().any(|feed| feed.id == local));
        assert_eq!(s.selected, Selection::Feed(local));
        assert_eq!(row_titles(&s), ["l1"]);
    }

    #[test]
    fn a_selection_and_an_open_article_survive_a_move() {
        let (f, remote, db) = synced_fixture();
        let local = add_local_unfiled(&f);
        f.window.invoke_feed_selected(local as i32);
        open_first(&f);
        let open = f.window.get_selected_article_id();
        assert!(open >= 0);

        synced(&f, &db, &move_sql(local, remote.source));

        let s = f.state.borrow();
        assert_eq!(s.selected, Selection::Feed(local));
        assert_eq!(s.feed_source_id(local as i32), Some(remote.source as i32));
        assert_eq!(f.window.get_selected_article_id(), open);
    }

    #[test]
    fn an_unfiled_local_selection_clears_when_the_move_empties_it() {
        let (f, remote, db) = synced_fixture();
        let local = add_local_unfiled(&f);
        let others = f.state.borrow().store.get_local_feeds().unwrap();
        for other in others.iter().filter(|feed| feed.id != local) {
            f.state.borrow().store.delete_feed(other.id).unwrap();
        }
        f.window.invoke_folder_selected(LOCAL_SOURCE_ID as i32, UNFILED_FOLDER_ID as i32);
        assert_ne!(f.state.borrow().selected, Selection::None);

        synced(&f, &db, &move_sql(local, remote.source));

        assert_eq!(f.state.borrow().selected, Selection::None);
    }

    /// Open an article as a click on a sidebar row does after the selection.
    fn open_first(f: &MenuFixture) {
        f.window.invoke_open_first_article();
    }

    #[test]
    fn a_sync_keeps_the_filter_the_selection_the_kept_rows_and_the_open_article() {
        let (f, remote, db) = synced_fixture();
        f.window.invoke_folder_selected(remote.source as i32, remote.folder as i32);
        open_first(&f);
        let open = f.window.get_selected_article_id();
        assert!(open >= 0 && f.state.borrow().unread_only);

        synced(&f, &db, "UPDATE articles SET is_read = 1, is_starred = 1");

        let s = f.state.borrow();
        assert_eq!(s.selected, Selection::Folder { source_id: remote.source, folder_id: remote.folder });
        assert!(s.unread_only);
        assert_eq!(row_titles(&s).len(), 2, "the rows that the server marked read stay");
        assert_eq!(s.selected_article, Some(i64::from(open)));
        assert_eq!(f.window.get_selected_article_id(), open);
        assert!(f.window.get_article_starred() && f.window.get_article_is_read());
        assert_eq!(s.starred_unread, 0);
    }

    #[test]
    fn a_sync_brings_new_rows_titles_and_counts() {
        let (f, remote, db) = synced_fixture();
        f.window.invoke_feed_selected(remote.feed as i32);
        open_first(&f);

        synced(
            &f,
            &db,
            &format!(
                "UPDATE feeds SET title = 'Renamed' WHERE id = {0};
                 INSERT INTO articles (feed_id, guid, title) VALUES ({0}, 'r3', 'r3');",
                remote.feed
            ),
        );

        let s = f.state.borrow();
        assert!(row_titles(&s).contains(&"r3".to_string()));
        assert_eq!(s.article_model.row_data(0).unwrap().feed_name, "Renamed");
        assert!(s.feed_model.iter().any(|i| i.kind == SidebarKind::Feed && i.title == "Renamed"));
        assert_eq!(shown_unread(&s, SidebarKind::Feed, remote.feed), 2);
    }

    #[test]
    fn a_sync_that_removes_the_selection_clears_it() {
        for select in ["feed", "folder"] {
            let (f, remote, db) = synced_fixture();
            match select {
                "feed" => f.window.invoke_feed_selected(remote.feed as i32),
                _ => f.window.invoke_folder_selected(remote.source as i32, remote.folder as i32),
            }
            open_first(&f);
            assert!(f.window.get_selected_article_id() >= 0, "{select}");

            synced(
                &f,
                &db,
                match select {
                    "feed" => "DELETE FROM feeds WHERE url = 'https://remote.example/feed'",
                    _ => "DELETE FROM folders WHERE name = 'Remote'",
                },
            );

            let s = f.state.borrow();
            assert_eq!(s.selected, Selection::None, "{select}");
            assert_eq!(s.selected_article, None);
            assert!(row_titles(&s).is_empty());
            assert_eq!(
                (f.window.get_selected_feed_id(), f.window.get_selected_folder_id()),
                (-1, -2),
                "{select}"
            );
            assert_eq!(f.window.get_selected_article_id(), -1);
        }
    }

    #[test]
    fn a_sync_clears_an_unfiled_selection_that_only_another_source_still_has() {
        let (f, remote, db) = synced_fixture();
        {
            let mut s = f.state.borrow_mut();
            s.store.insert_feed("https://local.example/unfiled", None).unwrap();
            s.store.insert_feed_in_source("https://remote.example/unfiled", None, remote.source).unwrap();
            s.reload_sidebar();
        }
        f.window.invoke_folder_selected(remote.source as i32, UNFILED_FOLDER_ID as i32);
        assert_ne!(f.state.borrow().selected, Selection::None);

        synced(&f, &db, "DELETE FROM feeds WHERE url = 'https://remote.example/unfiled'");

        assert_eq!(f.state.borrow().selected, Selection::None);
    }

    #[test]
    fn a_sync_closes_an_open_article_that_leaves_the_selection() {
        let (f, remote, db) = synced_fixture();
        f.window.invoke_folder_selected(remote.source as i32, remote.folder as i32);
        open_first(&f);
        assert!(f.window.get_selected_article_id() >= 0);

        synced(&f, &db, "DELETE FROM articles");

        let s = f.state.borrow();
        assert_eq!(s.selected, Selection::Folder { source_id: remote.source, folder_id: remote.folder });
        assert_eq!(s.selected_article, None);
        assert_eq!(f.window.get_selected_article_id(), -1);
        assert!(!f.window.get_article_has_content());
    }

    #[test]
    fn the_starred_list_takes_new_stars_at_their_place_and_keeps_unstarred_rows() {
        let (f, _remote, db) = synced_fixture();
        synced(&f, &db, "UPDATE articles SET published_at = '2026-01-02T00:00:00Z' WHERE guid = 'r1';
                    UPDATE articles SET published_at = '2026-01-01T00:00:00Z', is_starred = 1 WHERE guid = 'r2'");
        f.window.invoke_starred_selected();
        assert_eq!(row_titles(&f.state.borrow()), ["r2"]);
        // Close the open article, so that only the sync keeps the row.
        f.state.borrow_mut().close_article();

        synced(&f, &db, "UPDATE articles SET is_starred = 1 - is_starred");

        let s = f.state.borrow();
        assert_eq!(row_titles(&s), ["r1", "r2"]);
        let starred: Vec<bool> = s.current_articles.iter().map(|a| a.is_starred).collect();
        assert_eq!(starred, [true, false]);
        assert_eq!(s.starred_unread, 1);
    }

    #[test]
    fn a_sign_in_for_a_removed_account_saves_nothing() {
        let mut fx = sign_in_fixture();
        let r = add_account(&fx.f);
        let dialog = fx.open_password();
        dialog.set_password("p".into());
        remove_source_in_window(&fx.f.state, &fx.f.window, r.source as i32);

        press(&dialog, slint::platform::Key::Return);

        assert!(fx.sent().is_empty());
        assert!(!dialog.window().is_visible());
        assert!(fx.account().is_none());
    }

    // ── Sync message panel ──

    use i_slint_backend_testing::ElementHandle as Element;
    use crate::ui_test::{click, find_by_id, press_control_alt, press_key};
    use slint::platform::PointerEventButton;

    /// A window over the feeds of `move_world` and a FreshRSS source.
    /// The sidebar rows are Starred, Local, News, a, b, Tech, c, Unfiled, u, FreshRSS, Remote and its feed.
    struct Blocked {
        f: MenuFixture,
        w: MoveWorld,
        remote: Remote,
        asked: Rc<Cell<u32>>,
    }

    fn blocked_fixture_with(setup: impl FnOnce(&mut AppState)) -> Blocked {
        let mut s = test_state();
        let w = move_world(&mut s);
        setup(&mut s);
        let f = context_fixture(s);
        connect_selection(&f.window, &f.state);
        connect_navigate_sidebar(&f.window, &f.state);
        connect_next_unread(&f.window, &f.state);
        connect_mark_all_read(&f.window, &f.state);
        f.window.set_article_items(ModelRc::from(f.state.borrow().article_model.clone()));
        let remote = add_account(&f);
        let asked = Rc::new(Cell::new(0));
        f.window.on_enter_api_password({
            let asked = asked.clone();
            move || asked.set(asked.get() + 1)
        });
        Blocked { f, w, remote, asked }
    }

    fn blocked_fixture() -> Blocked {
        blocked_fixture_with(|_| ())
    }

    impl Blocked {
        fn status(&self, error: Option<FreshRssError>) {
            let update = UiUpdate::FreshRssStatus { source_id: self.remote.source, error };
            apply_update_to_window(&mut self.f.state.borrow_mut(), update, &self.f.window);
            i_slint_backend_testing::mock_elapsed_time(20);
        }

        fn window(&self) -> &AppWindow {
            &self.f.window
        }

        fn rows(&self) -> Vec<Element> {
            i_slint_backend_testing::ElementQuery::from_root(self.window())
                .match_accessible_role(i_slint_backend_testing::AccessibleRole::ListItem)
                .find_all()
        }

        fn row(&self, title: &str) -> Element {
            self.rows().into_iter().find(|r| r.accessible_label().as_deref() == Some(title)).expect("the row is shown")
        }

        fn panel(&self) -> Option<Element> {
            Element::find_by_element_id(self.window(), "FeedList::panel").next()
        }

        fn list_height(&self) -> f32 {
            find_by_id(self.window(), "FeedList::list-area").size().height
        }

        fn button(&self) -> Option<Element> {
            Element::find_by_element_id(self.window(), "MessageBlock::button").next()
        }

        fn selected(&self) -> Selection {
            self.f.state.borrow().selected.clone()
        }
    }

    /// The texts of the shown elements with this id.
    fn texts(window: &AppWindow, id: &str) -> Vec<String> {
        Element::find_by_element_id(window, id)
            .filter_map(|e| e.accessible_label())
            .map(|l| l.to_string())
            .filter(|l| !l.is_empty())
            .collect()
    }

    fn block_texts(window: &AppWindow) -> (Vec<String>, Vec<String>) {
        (texts(window, "MessageBlock::heading-text"), texts(window, "MessageBlock::detail-text"))
    }

    #[test]
    fn each_cause_shows_its_heading_sentence_and_full_sentence() {
        use FreshRssError::*;
        let b = blocked_fixture();
        let cases = [
            (SignInRefused, "Sign-in failed", "Use File > Enter API Password. Your marks wait.",
             "Sign-in failed. Choose File > Enter API Password. Your marks wait until then."),
            (ServerStatus(500), "Server error", "Error 500. Your marks wait for the next sync.",
             "The server answered with error 500. Your marks wait for the next sync."),
            (Unreachable, "Server unreachable", "Your marks wait for the next sync.",
             "R2S2 cannot reach the server. Your marks wait for the next sync."),
            (Certificate, "Server unreachable", "The certificate is not trusted. Your marks wait for the next sync.",
             "R2S2 cannot trust the server certificate. Your marks wait for the next sync."),
            (NotFreshRss, "Server error", "No FreshRSS API answers. Check that FreshRSS allows API access. Your marks wait.",
             "No FreshRSS API answers. Check that FreshRSS allows API access. Your marks wait for the next sync."),
            (ServerStatus(503), "Server error", "The server answered with error 503. Check that FreshRSS allows API access. Your marks wait.",
             "The server answered with error 503. Check that FreshRSS allows API access. Your marks wait for the next sync."),
            (EmptyFeedList, "Server error", "The server sent no feeds. R2S2 keeps your feeds.",
             "The server sent no feeds. R2S2 keeps your feeds."),
        ];

        for (error, heading, detail, sentence) in cases {
            b.status(Some(error));

            assert_eq!(block_texts(b.window()), (vec![heading.to_string()], vec![detail.to_string()]), "{error:?}");
            let header = b.row("FreshRSS");
            assert_eq!(header.accessible_description().unwrap(), format!("1 unread. {sentence}"), "{error:?}");
            assert_eq!(b.button().is_some(), error == SignInRefused, "{error:?}");
        }
    }

    #[test]
    fn the_description_of_a_header_with_no_unread_article_is_the_sentence_alone() {
        let b = blocked_fixture();
        b.f.state.borrow_mut().set_feed_unread(b.remote.feed, 0);

        b.status(Some(FreshRssError::EmptyFeedList));

        let header = b.row("FreshRSS");
        assert_eq!(header.accessible_description().unwrap(), "The server sent no feeds. R2S2 keeps your feeds.");
    }

    #[test]
    fn the_panel_goes_after_a_sync_that_succeeds() {
        let b = blocked_fixture();
        let list = b.list_height();
        assert!(b.panel().is_none());
        b.status(Some(FreshRssError::SignInRefused));
        assert!(b.panel().is_some());

        b.status(None);

        assert_eq!(block_texts(b.window()), (vec![], vec![]));
        assert!(b.panel().is_none() && b.button().is_none());
        assert_eq!(b.list_height(), list);
        assert_eq!(b.row("FreshRSS").accessible_description().unwrap(), "1 unread");
    }

    #[test]
    fn the_panel_sits_under_the_list_at_the_bottom_of_the_sidebar() {
        let b = blocked_fixture();
        let list = b.list_height();

        b.status(Some(FreshRssError::SignInRefused));

        let panel = b.panel().unwrap();
        let (top, height) = (panel.absolute_position().y, panel.size().height);
        assert_eq!(top, list_bottom(b.window()));
        assert_eq!(top + height, b.window().window().size().height as f32);
        assert_eq!(b.list_height(), list - height);
        assert_eq!(panel.size().width, find_by_id(b.window(), "FeedList::list-area").size().width);
    }

    #[test]
    fn only_the_freshrss_header_gets_the_sentence_and_its_rows_keep_their_height() {
        let b = blocked_fixture();

        b.status(Some(FreshRssError::Unreachable));

        assert_eq!(b.row("Local").accessible_description().unwrap(), "5 unread");
        assert_eq!(b.row("Remote").accessible_description().unwrap(), "1 unread");
        assert_eq!(b.row("FreshRSS").size().height, 32.0);
    }

    #[test]
    fn the_panel_stays_while_the_source_is_collapsed_and_after_a_reload_of_the_sidebar() {
        let b = blocked_fixture();
        b.status(Some(FreshRssError::Unreachable));

        let top = b.row("FreshRSS").absolute_position().y;
        let chevron = Element::find_by_element_id(b.window(), "FeedList::chevron")
            .find(|e| (e.absolute_position().y - top).abs() < 32.0)
            .unwrap();
        click(&chevron);
        apply_update_to_window(&mut b.f.state.borrow_mut(), UiUpdate::SourceSynced, b.window());

        assert!(b.rows().iter().all(|r| r.accessible_label().as_deref() != Some("Remote")), "the source is collapsed");
        assert_eq!(block_texts(b.window()).0, ["Server unreachable"]);
    }

    #[test]
    fn the_panel_goes_with_the_source() {
        let b = blocked_fixture();
        b.status(Some(FreshRssError::SignInRefused));

        remove_source_in_window(&b.f.state, b.window(), b.remote.source as i32);
        i_slint_backend_testing::mock_elapsed_time(20);

        assert!(b.panel().is_none());
    }

    #[test]
    fn a_click_on_the_panel_selects_nothing_and_keeps_the_focused_pane() {
        let b = blocked_fixture();
        b.status(Some(FreshRssError::SignInRefused));
        b.window().set_focused_panel(1);
        let at = b.panel().unwrap().absolute_position();

        let position = slint::LogicalPosition::new(at.x + 100.0, at.y + 18.0);
        for event in [
            slint::platform::WindowEvent::PointerPressed { position, button: PointerEventButton::Left },
            slint::platform::WindowEvent::PointerReleased { position, button: PointerEventButton::Left },
        ] {
            b.window().window().dispatch_event(event);
        }

        assert_eq!((b.selected(), b.window().get_focused_panel()), (Selection::None, 1));
    }

    #[test]
    fn a_drag_over_the_panel_shows_no_mark_and_moves_nothing() {
        let b = blocked_fixture();
        b.status(Some(FreshRssError::SignInRefused));
        let from = row_of_feed(&b.f.state.borrow(), b.w.a);
        let at = b.panel().unwrap().absolute_position();
        let (x, y) = row_point(b.window(), from);

        crate::ui_test::start_drag(b.window(), x, y);
        crate::ui_test::pointer_move(b.window(), at.x + 100.0, at.y + 18.0);
        assert!(Element::find_by_element_id(b.window(), "FeedList::drop-ring").next().is_none());
        crate::ui_test::pointer_release(b.window(), at.x + 100.0, at.y + 18.0);

        assert_eq!(folder_of(&b.f.state.borrow(), b.w.a), Some(b.w.news));
    }

    /// Feeds enough in a Local folder and in the FreshRSS source that the list scrolls well past its height.
    fn long_fixture() -> Blocked {
        let b = blocked_fixture_with(|s| {
            let long = s.store.insert_folder("Long").unwrap();
            for i in 0..30 {
                s.store.insert_feed(&format!("https://long{i:02}.example/feed"), Some(long)).unwrap();
            }
            s.reload_sidebar();
        });
        {
            let s = b.f.state.borrow();
            for i in 0..8 {
                let url = format!("https://r{i}.example/feed");
                s.store.insert_feed_in_source(&url, Some(b.remote.folder), b.remote.source).unwrap();
            }
        }
        b.f.state.borrow_mut().reload_sidebar();
        i_slint_backend_testing::mock_elapsed_time(20);
        b
    }

    fn scroll_to_the_end(window: &AppWindow) {
        for _ in 0..60 {
            scroll_list(window, -47.0);
        }
    }

    /// The bottom edge of the sidebar list.
    fn list_bottom(window: &AppWindow) -> f32 {
        let area = find_by_id(window, "FeedList::list-area");
        area.absolute_position().y + area.size().height
    }

    #[test]
    fn the_last_row_and_the_selected_row_can_be_scrolled_into_view_above_the_panel() {
        let b = long_fixture();
        b.status(Some(FreshRssError::NotFreshRss));
        let last = b.f.state.borrow().feed_model.row_count() - 1;

        scroll_to_the_end(b.window());

        let shown = b.rows();
        let end = shown.last().unwrap();
        assert_eq!(end.accessible_item_index(), Some(last));
        assert!(end.absolute_position().y + 32.0 <= list_bottom(b.window()));

        for row in [0, 40, last, 3] {
            b.window().invoke_show_sidebar_row(row as i32);
            i_slint_backend_testing::mock_elapsed_time(50);
            let found = b.rows().into_iter().find(|r| r.accessible_item_index() == Some(row)).expect("the row shows");
            assert!(found.absolute_position().y + 32.0 <= list_bottom(b.window()), "row {row}");
        }
    }

    #[test]
    fn a_low_window_shrinks_the_list_and_the_panel_keeps_its_size() {
        let b = long_fixture();
        b.window().set_sidebar_width(180.0);
        b.status(Some(FreshRssError::ServerStatus(503)));
        let (height, list) = (b.panel().unwrap().size().height, b.list_height());

        b.window().window().set_size(slint::PhysicalSize::new(660, 400));
        i_slint_backend_testing::mock_elapsed_time(20);

        let panel = b.panel().unwrap();
        assert_eq!(panel.size().height, height);
        assert_eq!(panel.absolute_position().y + height, 400.0);
        assert!(b.list_height() < list && b.list_height() >= 64.0, "{}", b.list_height());
    }

    #[test]
    fn tab_never_reaches_the_panel_button() {
        let b = blocked_fixture();
        b.status(Some(FreshRssError::SignInRefused));
        find_by_id(b.window(), "PaneHeader::root").mock_single_click(PointerEventButton::Left);
        assert!(b.window().get_pane_scope_focused());

        for step in 0..20 {
            press_key(b.window(), slint::platform::Key::Tab);
            press_key(b.window(), slint::platform::Key::Space);

            assert_eq!(b.asked.get(), 0, "Tab step {step}");
        }
    }

    #[test]
    fn a_click_on_the_panel_button_does_what_the_menu_item_does_and_keeps_the_focused_pane() {
        let b = blocked_fixture();
        b.status(Some(FreshRssError::SignInRefused));
        b.window().set_focused_panel(1);

        click(&b.button().unwrap());

        assert_eq!((b.asked.get(), b.window().get_focused_panel()), (1, 1));
    }

    #[test]
    fn a_hidden_sidebar_takes_no_click_on_the_panel_button() {
        let b = blocked_fixture();
        b.status(Some(FreshRssError::SignInRefused));
        let button = b.button().unwrap();
        let (at, size) = (button.absolute_position(), button.size());
        // The right half stays over the sidebar for the first part of the slide.
        let click_there = || {
            for x in [at.x + size.width * 0.25, at.x + size.width * 0.75] {
                let position = slint::LogicalPosition::new(x, at.y + size.height / 2.0);
                for event in [
                    slint::platform::WindowEvent::PointerMoved { position },
                    slint::platform::WindowEvent::PointerPressed { position, button: PointerEventButton::Left },
                    slint::platform::WindowEvent::PointerReleased { position, button: PointerEventButton::Left },
                ] {
                    b.window().window().dispatch_event(event);
                }
            }
        };

        press_control_alt(b.window(), "s");
        assert!(!b.window().get_sidebar_visible());
        for _ in 0..6 {
            click_there();
            i_slint_backend_testing::mock_elapsed_time(40);
        }
        click_there();

        assert_eq!(b.asked.get(), 0);
    }

    #[test]
    fn the_screen_reader_default_action_presses_the_panel_button() {
        let b = blocked_fixture();
        b.status(Some(FreshRssError::SignInRefused));
        let button = b.button().unwrap();

        assert_eq!(button.accessible_role(), Some(i_slint_backend_testing::AccessibleRole::Button));
        assert_eq!(button.accessible_label().unwrap(), "Enter API Password…");
        button.invoke_accessible_default_action();

        assert_eq!(b.asked.get(), 1);
    }

    #[test]
    fn the_panel_button_opens_the_dialog_and_the_keys_work_after_the_panel_goes() {
        let fx = sign_in_fixture();
        connect_navigate_sidebar(&fx.f.window, &fx.f.state);
        let remote = add_account(&fx.f);
        let window = &fx.f.window;
        let status = |error| {
            let update = UiUpdate::FreshRssStatus { source_id: remote.source, error };
            apply_update_to_window(&mut fx.f.state.borrow_mut(), update, window);
            i_slint_backend_testing::mock_elapsed_time(20);
        };
        let activate = |active| {
            window.window().dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(active));
            i_slint_backend_testing::mock_elapsed_time(20);
        };
        activate(true);
        status(Some(FreshRssError::SignInRefused));
        find_by_id(window, "PaneHeader::root").mock_single_click(PointerEventButton::Left);
        assert!(window.get_pane_scope_focused());

        click(&Element::find_by_element_id(window, "MessageBlock::button").next().unwrap());
        let dialog = fx.password_dialog();
        activate(false);
        dialog.invoke_cancelled();
        activate(true);
        assert!(window.get_pane_scope_focused());
        status(None);
        press_key(window, "j");

        assert_ne!(fx.f.state.borrow().selected, Selection::None);
    }

    #[test]
    fn in_a_sidebar_of_180_pixels_the_panel_wraps_its_text_and_cuts_nothing() {
        let b = blocked_fixture();
        b.status(Some(FreshRssError::NotFreshRss));
        let detail = || {
            Element::find_by_element_id(b.window(), "MessageBlock::detail-text")
                .find(|e| e.accessible_label().is_some_and(|l| !l.is_empty()))
                .unwrap()
        };
        b.window().set_sidebar_width(400.0);
        i_slint_backend_testing::mock_elapsed_time(20);
        let wide = detail().size().height;

        b.window().set_sidebar_width(180.0);
        i_slint_backend_testing::mock_elapsed_time(20);

        let text = detail();
        assert!(text.size().height > wide, "more lines at 180 pixels: {} and {wide}", text.size().height);
        let panel = b.panel().unwrap();
        let bottom = text.absolute_position().y + text.size().height;
        assert!(bottom <= panel.absolute_position().y + panel.size().height - 2.0);
        assert!(text.absolute_position().x + text.size().width <= panel.absolute_position().x + 180.0);
    }

    // ── Remove Source with pending marks ─────────────────────────────────────

    const CONFIRM_TEXT: &str =
        "Its feeds, its folders and their articles are removed with it. This removes it from R2S2 only.";
    const SENDING_TEXT: &str = "R2S2 stops after 10 seconds at most. Cancel keeps the source.";

    /// The articles "r1" and "r2" of the account of `synced_fixture`, with the server ids 101 and 102.
    struct RemovalFixture {
        f: MenuFixture,
        remote: Remote,
        database: tempfile::TempDir,
        removal: Rc<AccountRemoval>,
        commands: tmpsc::UnboundedReceiver<AccountCommand>,
        /// The reply channel of the commands, until a test reads it.
        replies: Option<tmpsc::UnboundedReceiver<MarksSent>>,
        /// The `CancelSend` commands that `sent` has read.
        cancels: usize,
        sync_commands: tmpsc::UnboundedReceiver<SyncCommand>,
    }

    fn removal_fixture() -> RemovalFixture {
        let (mut f, remote, database) = synced_fixture();
        let (tx, commands) = tmpsc::unbounded_channel();
        let (tx_sent, replies) = tmpsc::unbounded_channel();
        let removal = AccountRemoval::new(tx, tx_sent);
        f.removal = connect_removal(&f.window, &f.state, &removal, &f.rename);
        let (tx_sync, sync_commands) = tmpsc::unbounded_channel();
        f.state.borrow_mut().tx_cmd = tx_sync;
        let replies = Some(replies);
        let r = RemovalFixture { f, remote, database, removal, commands, replies, cancels: 0, sync_commands };
        r.sql("UPDATE articles SET remote_id = CASE guid WHEN 'r1' THEN 101 ELSE 102 END");
        r
    }

    impl RemovalFixture {
        fn sql(&self, statements: &str) {
            let path = self.database.path().join("test.db");
            rusqlite::Connection::open(path).unwrap().execute_batch(statements).unwrap();
        }

        fn mark_read(&self, guid: &str) {
            self.sql(&format!("UPDATE articles SET is_read = 1, read_pending = 1 WHERE guid = '{guid}'"));
        }

        fn star(&self, guid: &str) {
            self.sql(&format!("UPDATE articles SET is_starred = 1, star_pending = 1 WHERE guid = '{guid}'"));
        }

        fn open(&self) -> RemoveAccountDialog {
            self.f.window.invoke_remove_source(self.remote.source as i32);
            let dialog = self.removal.open.borrow().as_ref().expect("the dialog opens").dialog.clone_strong();
            active(&dialog);
            dialog
        }

        /// The requests since the last call: generation, change and server ids.
        fn sent(&mut self) -> Vec<(u64, Mark, Vec<i64>)> {
            let mut sent = Vec::new();
            while let Ok(command) = self.commands.try_recv() {
                match command {
                    AccountCommand::SendMarks { generation, mark, remote_ids, .. } => {
                        sent.push((generation, mark, remote_ids));
                    }
                    AccountCommand::CancelSend => self.cancels += 1,
                    AccountCommand::SignIn { .. } | AccountCommand::Cancel => panic!("a sign-in command"),
                }
            }
            sent
        }

        /// The one request since the last call.
        fn request(&mut self) -> (u64, Mark, Vec<i64>) {
            let mut sent = self.sent();
            assert_eq!(sent.len(), 1, "one request");
            sent.remove(0)
        }

        fn answer(&self, generation: u64, result: Result<(), FreshRssError>) {
            self.removal.apply_sent(&self.f.state, &self.f.window, MarksSent { generation, result });
        }

        /// The FreshRSS syncs that were asked for since the last call.
        fn syncs(&mut self) -> usize {
            std::iter::from_fn(|| self.sync_commands.try_recv().ok())
                .filter(|command| matches!(command, SyncCommand::SyncFreshRss))
                .count()
        }

        fn has_source(&self) -> bool {
            self.f.state.borrow().account().is_some()
        }

        fn pending(&self) -> usize {
            self.f.state.borrow().store.pending_marks().unwrap().len()
        }

        fn removing(&self) -> bool {
            let path = self.database.path().join("test.db");
            let connection = rusqlite::Connection::open(path).unwrap();
            connection.query_row("SELECT removing FROM freshrss_accounts", [], |r| r.get(0)).unwrap()
        }
    }

    fn press_button(dialog: &RemoveAccountDialog, label: &str) {
        element(dialog, AccessibleRole::Button, label).invoke_accessible_default_action();
    }

    fn has_text(dialog: &RemoveAccountDialog, text: &str) -> bool {
        labels_of(dialog).iter().any(|l| l == text)
    }

    fn buttons_of(dialog: &RemoveAccountDialog) -> Vec<String> {
        ElementQuery::from_root(dialog)
            .match_predicate(|e| e.accessible_role() == Some(AccessibleRole::Button))
            .find_all()
            .iter()
            .filter_map(|e| e.accessible_label())
            .map(String::from)
            .collect()
    }

    #[test]
    fn the_confirmation_counts_the_pending_marks() {
        let lines = [
            None,
            Some("1 mark is not sent yet. R2S2 tries to send it first. If it cannot, the mark is lost."),
            Some("3 marks are not sent yet. R2S2 tries to send them first. Marks that it cannot send are lost."),
        ];
        for (line, marks) in lines.into_iter().zip([0, 1, 3]) {
            let r = removal_fixture();
            if marks > 0 {
                r.mark_read("r1");
            }
            if marks > 1 {
                r.star("r1");
                r.mark_read("r2");
            }

            let dialog = r.open();

            assert!(has_text(&dialog, "Remove the source “FreshRSS”?"));
            assert!(has_text(&dialog, "Its feeds, its folders and their articles are removed with it. 1 starred article goes with it. This removes it from R2S2 only.") == (marks > 1));
            assert!(has_text(&dialog, CONFIRM_TEXT) == (marks <= 1));
            assert_eq!(labels_of(&dialog).iter().find(|l| l.contains("not sent yet")).map(String::as_str), line);
            assert_eq!(buttons_of(&dialog), ["Cancel", "Remove"]);
            assert!(dialog.get_dismiss_has_focus());
        }
    }

    type Dismiss = fn(&RemovalFixture, &RemoveAccountDialog);

    /// Each way to leave the dialog while it confirms or sends.
    fn ways_out() -> [(&'static str, Dismiss); 6] {
        [
            ("Cancel", |_, d| press_button(d, "Cancel")),
            ("Enter", |_, d| press(d, slint::platform::Key::Return)),
            ("Escape", |_, d| press(d, slint::platform::Key::Escape)),
            ("close", |_, d| d.window().dispatch_event(slint::platform::WindowEvent::CloseRequested)),
            ("Quit", |r, _| {
                connect_quit(&r.f.window, &r.f.state, &r.removal);
                r.f.window.invoke_quit();
            }),
            ("main window close", |r, _| {
                connect_close(&r.f.window, &r.f.state, &r.removal);
                r.f.window.window().dispatch_event(slint::platform::WindowEvent::CloseRequested);
            }),
        ]
    }

    #[test]
    fn each_way_out_of_the_confirmation_keeps_the_source_and_ends_the_removal() {
        for (name, leave) in ways_out() {
            let mut r = removal_fixture();
            r.mark_read("r1");
            let dialog = r.open();
            assert!(r.removing(), "{name}: set when the confirmation opens");

            leave(&r, &dialog);

            assert!(!dialog.window().is_visible(), "{name}");
            assert!(r.removal.open.borrow().is_none(), "{name}");
            assert!(r.has_source() && !r.removing(), "{name}");
            assert_eq!((r.pending(), r.sent().len(), r.cancels), (1, 0, 0), "{name}");
        }
    }

    #[test]
    fn a_removal_of_a_feed_replaces_the_confirmation_and_ends_it() {
        let r = removal_fixture();
        let dialog = r.open();
        let feed = r.f.state.borrow().store.insert_feed("https://a.example/feed", None).unwrap();
        r.f.state.borrow_mut().reload_sidebar();

        r.f.window.invoke_remove_feed(feed as i32);

        assert!(!dialog.window().is_visible());
        assert!(r.removal.open.borrow().is_none());
        assert!(r.f.removal.borrow().is_some());
        assert!(!r.removing());

        let second = r.open();
        assert!(second.window().is_visible());
        assert!(r.f.removal.borrow().is_none(), "the feed dialog goes");
    }

    #[test]
    fn a_start_of_the_app_ends_a_removal_that_stayed_open() {
        let r = removal_fixture();
        r.open();
        assert!(r.removing());

        open_store(&r.database.path().join("test.db")).unwrap();

        assert!(!r.removing());
    }

    #[test]
    fn remove_with_no_pending_mark_deletes_at_once() {
        let mut r = removal_fixture();
        let dialog = r.open();

        press_button(&dialog, "Remove");

        assert!(!r.has_source());
        assert!(!dialog.window().is_visible());
        assert!(r.removal.open.borrow().is_none());
        assert_eq!((r.sent().len(), r.cancels), (0, 0));
        assert!(r.f.window.get_add_account_action().enabled);
    }

    #[test]
    fn remove_checks_the_marks_again_and_sends_them_before_the_delete() {
        let mut r = removal_fixture();
        let dialog = r.open();
        r.mark_read("r1");
        r.mark_read("r2");
        r.star("r2");

        press_button(&dialog, "Remove");

        let (generation, mark, ids) = r.request();
        assert_eq!((mark, ids), (Mark::Read(true), vec![101, 102]));
        assert!(r.has_source() && r.removing());
        assert!(dialog.window().is_visible());
        assert!(has_text(&dialog, SENDING_TEXT) && has_text(&dialog, "Sending 3 marks…"));
        let progress = element(&dialog, AccessibleRole::Text, "Sending 3 marks…");
        assert_eq!(progress.accessible_live_region(), Some(i_slint_backend_testing::AccessibleLiveness::Polite));
        assert!(!has_text(&dialog, CONFIRM_TEXT));
        assert_eq!(buttons_of(&dialog), ["Cancel"]);
        assert!(dialog.get_dismiss_has_focus());

        r.answer(generation, Ok(()));
        let (generation, mark, ids) = r.request();
        assert_eq!((mark, ids), (Mark::Starred(true), vec![102]));
        assert!(has_text(&dialog, "Sending 3 marks…"));
        assert!(r.has_source());
        assert_eq!(r.pending(), 1);

        r.answer(generation, Ok(()));
        assert!(!r.has_source());
        assert!(!dialog.window().is_visible());
        assert!(r.removal.open.borrow().is_none());
        assert!(!r.f.state.borrow().removal_sending);
        assert_eq!(r.sent().len(), 0);
    }

    #[test]
    fn an_answer_on_the_reply_channel_of_a_request_reaches_the_dialog() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        let dialog = r.open();
        press_button(&dialog, "Remove");
        let Ok(AccountCommand::SendMarks { generation, reply, .. }) = r.commands.try_recv() else {
            panic!("no request");
        };
        let answers = r.replies.take().unwrap();
        let mut pump = std::pin::pin!(connect_marks_sent(&r.f.window, &r.f.state, &r.removal, answers));

        // The test fails below when no one listens.
        reply.send(MarksSent { generation, result: Ok(()) }).ok();
        let polled = pump.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop()));

        assert!(polled.is_pending());
        assert!(!r.has_source());
        assert!(!dialog.window().is_visible());
    }

    #[test]
    fn a_mark_made_during_the_send_goes_out_before_the_delete() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        let dialog = r.open();
        press_button(&dialog, "Remove");
        let (generation, ..) = r.request();
        assert!(has_text(&dialog, "Sending 1 mark…"));
        r.mark_read("r2");

        r.answer(generation, Ok(()));

        assert!(r.has_source());
        let (generation, mark, ids) = r.request();
        assert_eq!((mark, ids), (Mark::Read(true), vec![102]));
        assert!(has_text(&dialog, "Sending 1 more mark…"));
        r.answer(generation, Ok(()));
        assert!(!r.has_source());
    }

    #[test]
    fn the_progress_counts_the_later_marks_once_the_first_ones_are_sent() {
        let keys = |ids: &[i64]| ids.iter().map(|&id| (id, false)).collect::<HashSet<MarkKey>>();
        let send = MarkSend { first: keys(&[1, 2]), seen: keys(&[1, 2]), sent: keys(&[1]), batch: None };
        assert_eq!(send.progress(&keys(&[2, 3])), "Sending 2 marks…");
        assert_eq!(send.progress(&keys(&[3, 4])), "Sending 2 more marks…");
        assert_eq!(send.progress(&keys(&[1])), "Sending 1 more mark…", "a sent mark that changed again");
    }

    #[test]
    fn each_way_out_of_the_send_keeps_the_source_and_the_unsent_marks() {
        for (name, leave) in ways_out() {
            let mut r = removal_fixture();
            r.mark_read("r1");
            r.star("r2");
            let dialog = r.open();
            press_button(&dialog, "Remove");
            let (generation, ..) = r.request();
            r.answer(generation, Ok(()));
            let (generation, ..) = r.request();

            leave(&r, &dialog);

            assert!(!dialog.window().is_visible(), "{name}");
            assert!(r.has_source() && !r.removing(), "{name}");
            assert_eq!(r.pending(), 1, "{name}: the sent mark stays sent");
            assert!(!r.f.state.borrow().removal_sending, "{name}");
            assert_eq!((r.sent().len(), r.cancels), (0, 1), "{name}");
            r.answer(generation, Ok(()));
            i_slint_backend_testing::mock_elapsed_time(20_000);
            assert!(r.has_source(), "{name}: a late answer and the time limit do nothing");
            assert_eq!(r.pending(), 1, "{name}");
        }
    }

    #[test]
    fn a_running_send_disables_the_removals_and_keeps_its_dialog() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        let local = r.f.state.borrow().store.insert_feed("https://a.example/feed", None).unwrap();
        r.f.state.borrow_mut().reload_sidebar();
        connect_selection(&r.f.window, &r.f.state);
        r.f.window.invoke_feed_selected(local as i32);
        assert!(r.f.window.get_remove_feed_action().enabled);
        let dialog = r.open();

        press_button(&dialog, "Remove");
        r.request();

        assert!(!r.f.window.get_remove_feed_action().enabled);
        r.f.window.invoke_source_selected(r.remote.source as i32);
        assert!(!r.f.window.get_remove_source_action().enabled);
        r.f.window.invoke_remove_feed(local as i32);
        r.f.window.invoke_remove_source(r.remote.source as i32);
        assert!(r.f.removal.borrow().is_none(), "no second dialog");
        assert!(dialog.window().is_visible() && has_text(&dialog, "Sending 1 mark…"));
        assert_eq!((r.sent().len(), r.cancels), (0, 0));

        press_button(&dialog, "Cancel");
        assert!(r.f.window.get_remove_source_action().enabled);
    }

    #[test]
    fn the_context_menus_disable_the_removals_while_a_send_runs() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let second = second_source(&s);
        s.reload_sidebar();
        let fixture = context_fixture(s);
        fixture.state.borrow_mut().removal_sending = true;
        ui_state::refresh(&fixture.window, &fixture.state.borrow());

        open_feed_menu(&fixture, w.a);
        assert_eq!(
            open_menu_entries(&fixture.window),
            [("Remove Feed".to_string(), false), ("Move to Folder".to_string(), true), ("Copy Feed URL".to_string(), true)]
        );
        crate::ui_test::close_menu(&fixture.window);
        let row = fixture.state.borrow().sidebar_row(SidebarKind::Source, second as i32, second as i32).unwrap();
        feed_row_area(&fixture.window, row).mock_single_click(slint::platform::PointerEventButton::Right);
        assert_eq!(open_menu_entries(&fixture.window), [("Remove Source".to_string(), false)]);
    }

    #[test]
    fn both_copy_feed_url_entries_stay_enabled_while_a_sync_runs_and_a_send_runs() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.select_feed(w.a);
        let fixture = context_fixture(s);
        for (sync_running, removal_sending) in [(true, false), (false, true)] {
            {
                let mut s = fixture.state.borrow_mut();
                s.sync_running = sync_running;
                s.removal_sending = removal_sending;
                ui_state::refresh(&fixture.window, &s);
            }
            assert!(fixture.window.get_copy_feed_url_action().enabled);
            open_feed_menu(&fixture, w.a);
            let entries = open_menu_entries(&fixture.window);
            assert!(entries.contains(&("Copy Feed URL".to_string(), true)), "{entries:?}");
            crate::ui_test::close_menu(&fixture.window);
        }
    }

    const REMOVED: &str = "The source is removed from R2S2. The server keeps the old state of these articles.";
    const REMOVED_ONE: &str = "The source is removed from R2S2. The server keeps the old state of this article.";

    /// A dialog that shows the failure of a send of two marks, with one of them taken.
    fn failed_send(error: FreshRssError) -> (RemovalFixture, RemoveAccountDialog) {
        let mut r = removal_fixture();
        r.mark_read("r1");
        r.star("r2");
        let dialog = r.open();
        press_button(&dialog, "Remove");
        let (generation, ..) = r.request();
        r.answer(generation, Ok(()));
        let (generation, ..) = r.request();
        r.answer(generation, Err(error));
        (r, dialog)
    }

    #[test]
    fn a_failed_send_removes_the_source_and_says_why() {
        use FreshRssError::*;
        for (error, cause) in [
            (SignInRefused, "The server refused the sign-in."),
            (Unreachable, "R2S2 could not reach the server."),
            (ServerStatus(503), "The server answered with error 503."),
            (NotFreshRss, "The server did not answer as FreshRSS."),
            (Certificate, "R2S2 cannot trust the certificate of the server."),
        ] {
            let (mut r, dialog) = failed_send(error);

            assert!(!r.has_source(), "{cause}");
            assert!(dialog.window().is_visible(), "{cause}");
            for text in ["1 of 2 marks was not sent", cause, REMOVED_ONE] {
                assert!(has_text(&dialog, text), "no {text:?} in {:?}", labels_of(&dialog));
            }
            assert!(!has_text(&dialog, SENDING_TEXT), "{cause}");
            assert_eq!(buttons_of(&dialog), ["Done"], "{cause}");
            assert!(dialog.get_dismiss_has_focus(), "{cause}");
            assert!(!r.f.state.borrow().removal_sending, "{cause}");
            assert_eq!((r.sent().len(), r.cancels), (0, 1), "{cause}");
        }
    }

    #[test]
    fn a_send_with_no_mark_taken_counts_all_its_marks() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        r.mark_read("r2");
        let dialog = r.open();
        press_button(&dialog, "Remove");
        let (generation, ..) = r.request();
        r.star("r1");

        r.answer(generation, Err(FreshRssError::Unreachable));

        assert!(has_text(&dialog, "3 marks were not sent"), "{:?}", labels_of(&dialog));
        assert!(has_text(&dialog, REMOVED));
    }

    type Leave = fn(&RemoveAccountDialog);

    #[test]
    fn done_enter_escape_and_close_end_a_failed_send() {
        let ways: [(&str, Leave); 4] = [
            ("Done", |d| press_button(d, "Done")),
            ("Enter", |d| press(d, slint::platform::Key::Return)),
            ("Escape", |d| press(d, slint::platform::Key::Escape)),
            ("close", |d| d.window().dispatch_event(slint::platform::WindowEvent::CloseRequested)),
        ];
        for (name, leave) in ways {
            let (r, dialog) = failed_send(FreshRssError::Unreachable);

            leave(&dialog);

            assert!(!dialog.window().is_visible(), "{name}");
            assert!(r.removal.open.borrow().is_none(), "{name}");
        }
    }

    #[test]
    fn a_failed_report_gives_its_whole_text_to_the_button_that_has_the_focus() {
        let (_r, dialog) = failed_send(FreshRssError::Unreachable);

        let done = element(&dialog, AccessibleRole::Button, "Done");

        assert_eq!(
            done.accessible_description().unwrap_or_default(),
            format!("1 of 2 marks was not sent. R2S2 could not reach the server. {REMOVED_ONE}")
        );
    }

    #[test]
    fn another_removal_leaves_the_report_of_a_failed_send_open() {
        let (r, report) = failed_send(FreshRssError::Unreachable);
        let local = r.f.state.borrow().store.insert_feed("https://a.example/feed", None).unwrap();
        r.f.state.borrow_mut().reload_sidebar();

        r.f.window.invoke_remove_feed(local as i32);

        assert!(report.window().is_visible());
        let feed_dialog = r.f.removal.borrow().as_ref().expect("the feed dialog opens").clone_strong();

        add_account(&r.f);
        let source = r.f.state.borrow().account().unwrap().source_id;
        r.f.window.invoke_remove_source(source as i32);
        let next = r.removal.open.borrow().as_ref().expect("the dialog opens").dialog.clone_strong();
        assert!(report.window().is_visible() && !feed_dialog.window().is_visible());

        press_button(&report, "Done");

        assert!(!report.window().is_visible());
        assert!(next.window().is_visible());
    }

    #[test]
    fn quit_and_a_main_window_close_end_the_report_of_a_failed_send() {
        for (name, leave) in ways_out().into_iter().filter(|(name, _)| ["Quit", "main window close"].contains(name)) {
            let (r, report) = failed_send(FreshRssError::Unreachable);

            leave(&r, &report);

            assert!(!report.window().is_visible(), "{name}");
        }
    }

    #[test]
    fn a_main_window_close_ends_each_report_of_a_failed_send() {
        let (mut r, first) = failed_send(FreshRssError::Unreachable);
        add_account(&r.f);
        r.sql("UPDATE articles SET remote_id = 201, is_read = 1, read_pending = 1 WHERE guid = 'r1'");
        let source = r.f.state.borrow().account().unwrap().source_id;
        r.f.window.invoke_remove_source(source as i32);
        let second = r.removal.open.borrow().as_ref().expect("the dialog opens").dialog.clone_strong();
        press_button(&second, "Remove");
        let (generation, ..) = r.request();
        r.answer(generation, Err(FreshRssError::Unreachable));
        assert!(first.window().is_visible() && second.window().is_visible());

        connect_close(&r.f.window, &r.f.state, &r.removal);
        r.f.window.window().dispatch_event(slint::platform::WindowEvent::CloseRequested);

        assert!(!first.window().is_visible() && !second.window().is_visible());
    }

    const NO_DELETE: &str = "CREATE TRIGGER fail BEFORE DELETE ON sources BEGIN SELECT RAISE(ABORT, 'no'); END";

    #[test]
    fn a_remove_with_no_mark_that_cannot_delete_keeps_the_source() {
        let mut r = removal_fixture();
        let dialog = r.open();
        r.sql(NO_DELETE);

        press_button(&dialog, "Remove");

        assert!(r.has_source() && !r.removing());
        assert!(!dialog.window().is_visible());
        assert_eq!((r.sent().len(), r.cancels, r.syncs()), (0, 0, 0));
    }

    #[test]
    fn a_good_send_that_cannot_delete_keeps_the_source_and_asks_for_a_sync() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        let dialog = r.open();
        press_button(&dialog, "Remove");
        let (generation, ..) = r.request();
        r.sql(NO_DELETE);

        r.answer(generation, Ok(()));

        assert!(r.has_source() && !r.removing());
        assert!(!dialog.window().is_visible());
        assert!(!r.f.state.borrow().removal_sending);
        assert_eq!((r.pending(), r.sent().len(), r.cancels, r.syncs()), (0, 0, 1, 1));
    }

    #[test]
    fn a_send_that_cannot_clear_a_taken_mark_keeps_the_source() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        let dialog = r.open();
        press_button(&dialog, "Remove");
        let (generation, ..) = r.request();
        r.sql("CREATE TRIGGER fail BEFORE UPDATE OF read_pending ON articles BEGIN SELECT RAISE(ABORT, 'no'); END");

        r.answer(generation, Ok(()));

        assert!(r.has_source() && !r.removing());
        assert!(!dialog.window().is_visible());
        assert!(!r.f.state.borrow().removal_sending);
        assert_eq!((r.pending(), r.sent().len(), r.cancels), (1, 0, 1));
    }

    #[test]
    fn a_failed_send_that_cannot_delete_keeps_the_source() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        let dialog = r.open();
        press_button(&dialog, "Remove");
        let (generation, ..) = r.request();
        r.sql(NO_DELETE);

        r.answer(generation, Err(FreshRssError::Unreachable));

        assert!(r.has_source() && !r.removing());
        assert!(!dialog.window().is_visible());
        assert!(r.removal.reports.borrow().is_empty());
        assert!(!r.f.state.borrow().removal_sending);
        assert_eq!((r.pending(), r.sent().len(), r.cancels), (1, 0, 1));
    }

    #[test]
    fn a_failed_send_with_no_mark_left_closes_as_a_good_one() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        let dialog = r.open();
        press_button(&dialog, "Remove");
        let (generation, ..) = r.request();
        // As a sync does that sent the mark first.
        r.sql("UPDATE articles SET read_pending = 0");

        r.answer(generation, Err(FreshRssError::Unreachable));

        assert!(!r.has_source());
        assert!(!dialog.window().is_visible());
        assert!(r.removal.open.borrow().is_none() && r.removal.reports.borrow().is_empty());
    }

    #[test]
    fn the_whole_send_stops_after_10_seconds() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        r.star("r2");
        let dialog = r.open();
        press_button(&dialog, "Remove");
        let (generation, ..) = r.request();
        i_slint_backend_testing::mock_elapsed_time(6_000);
        r.answer(generation, Ok(()));
        let (generation, ..) = r.request();

        i_slint_backend_testing::mock_elapsed_time(3_900);
        assert!(r.has_source(), "9.9 seconds after the start");
        i_slint_backend_testing::mock_elapsed_time(100);

        assert!(!r.has_source());
        assert!(has_text(&dialog, "1 of 2 marks was not sent"), "{:?}", labels_of(&dialog));
        assert!(has_text(&dialog, "The send did not finish in 10 seconds."));
        assert_eq!(buttons_of(&dialog), ["Done"]);
        assert_eq!((r.sent().len(), r.cancels), (0, 1));
        r.answer(generation, Ok(()));
        assert!(has_text(&dialog, "The send did not finish in 10 seconds."));
    }

    #[test]
    fn remove_from_the_keyboard_leaves_the_focus_on_cancel() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        let dialog = r.open();
        press(&dialog, slint::platform::Key::Tab);
        assert!(!dialog.get_dismiss_has_focus(), "Tab moves to Remove");

        press(&dialog, slint::platform::Key::Return);

        r.request();
        assert!(dialog.get_dismiss_has_focus());
        press(&dialog, slint::platform::Key::Escape);
        assert!(!dialog.window().is_visible());
    }

    #[test]
    fn an_answer_to_an_earlier_send_does_not_count_for_the_next_one() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        let first = r.open();
        press_button(&first, "Remove");
        let (earlier, ..) = r.request();
        press_button(&first, "Cancel");
        let second = r.open();
        press_button(&second, "Remove");
        r.request();

        r.answer(earlier, Ok(()));

        assert!(r.has_source());
        assert_eq!(r.pending(), 1);
        assert_eq!(r.sent().len(), 0);
    }

    #[test]
    fn a_send_that_cannot_read_the_marks_that_are_left_keeps_the_source() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        let dialog = r.open();
        press_button(&dialog, "Remove");
        let (generation, ..) = r.request();
        r.sql("ALTER TABLE articles RENAME COLUMN read_pending TO unreadable");

        r.answer(generation, Err(FreshRssError::Unreachable));

        r.sql("ALTER TABLE articles RENAME COLUMN unreadable TO read_pending");
        assert!(r.has_source() && !r.removing());
        assert_eq!(r.pending(), 1);
        assert!(!dialog.window().is_visible());
        assert!(!r.f.state.borrow().removal_sending);
        assert_eq!((r.sent().len(), r.cancels), (0, 1));
    }

    #[test]
    fn a_stopped_send_that_had_marks_taken_asks_for_a_freshrss_sync() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        r.star("r2");
        let dialog = r.open();
        press_button(&dialog, "Remove");
        r.request();
        press_button(&dialog, "Cancel");
        assert_eq!(r.syncs(), 0, "no mark was taken");

        let dialog = r.open();
        press_button(&dialog, "Remove");
        let (generation, ..) = r.sent().pop().expect("a request");
        r.answer(generation, Ok(()));
        assert_eq!(r.syncs(), 0, "not while it sends");
        press_button(&dialog, "Cancel");
        assert_eq!(r.syncs(), 1);
    }

    #[test]
    fn a_send_that_removes_the_source_asks_for_no_sync() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        let dialog = r.open();
        press_button(&dialog, "Remove");
        let (generation, ..) = r.request();

        r.answer(generation, Ok(()));

        assert!(!r.has_source());
        assert_eq!(r.syncs(), 0);
    }

    #[test]
    fn a_batch_of_the_send_does_not_cancel_a_drag_in_the_sidebar() {
        let mut r = removal_fixture();
        r.mark_read("r1");
        r.star("r2");
        let local = r.f.state.borrow().store.insert_feed("https://a.example/feed", None).unwrap();
        r.f.state.borrow_mut().reload_sidebar();
        r.f.window.set_feed_items(ModelRc::from(r.f.state.borrow().feed_model.clone()));
        ui_state::refresh(&r.f.window, &r.f.state.borrow());
        let dialog = r.open();
        let row = row_of_feed(&r.f.state.borrow(), local);
        let (x, y) = row_point(&r.f.window, row);
        crate::ui_test::start_drag(&r.f.window, x, y);
        assert_eq!(dragged_feed(&r.f.window), local as i32);

        press_button(&dialog, "Remove");
        let (generation, ..) = r.request();
        assert_eq!(dragged_feed(&r.f.window), local as i32, "after Remove");
        r.answer(generation, Ok(()));
        r.request();

        assert_eq!(dragged_feed(&r.f.window), local as i32, "after a batch");
    }

    #[test]
    fn the_heading_of_a_failed_send_counts_the_marks_that_are_left() {
        assert_eq!(failed_heading(3, 3), "3 marks were not sent");
        assert_eq!(failed_heading(2, 3), "2 of 3 marks were not sent");
        assert_eq!(failed_heading(1, 3), "1 of 3 marks was not sent");
        assert_eq!(failed_heading(1, 1), "1 mark was not sent");
    }

    // ── Remove Folder ──

    /// Right-clicks the sidebar row of a folder.
    fn open_folder_menu(fixture: &MenuFixture, source: i64, folder: i64) {
        crate::ui_test::close_menu(&fixture.window);
        let row = kind_row(&fixture.state.borrow(), SidebarKind::Folder, source, folder);
        feed_row_area(&fixture.window, row).mock_single_click(slint::platform::PointerEventButton::Right);
    }

    fn folder_dialog(fixture: &MenuFixture) -> ConfirmRemoveDialog {
        fixture.removal.borrow().as_ref().expect("the dialog opens").clone_strong()
    }

    /// Asks to remove a folder, and clicks Remove in the dialog.
    fn remove_folder_through_dialog(fixture: &MenuFixture, folder: i64) {
        fixture.window.invoke_remove_folder(folder as i32);
        click_dialog_button(&folder_dialog(fixture), "Remove");
    }

    fn folder_exists(state: &Rc<RefCell<AppState>>, folder: i64) -> bool {
        state.borrow().store.get_folders().unwrap().iter().any(|f| f.id == folder)
    }

    fn listed_guids(state: &Rc<RefCell<AppState>>) -> Vec<String> {
        let mut guids: Vec<String> = state.borrow().current_articles.iter().map(|a| a.guid.clone()).collect();
        guids.sort();
        guids
    }

    /// The `move_world` sidebar, with the article selection and the rows connected.
    fn remove_folder_fixture() -> (MenuFixture, MoveWorld) {
        let mut s = test_state();
        let w = move_world(&mut s);
        let fixture = context_fixture(s);
        connect_selection(&fixture.window, &fixture.state);
        (fixture, w)
    }

    #[test]
    fn the_edit_item_removes_the_selected_folder_through_the_dialog() {
        let (fixture, w) = remove_folder_fixture();
        fixture.window.invoke_folder_selected(1, w.news as i32);

        fixture.click("Edit", "Remove Folder");
        assert!(folder_exists(&fixture.state, w.news), "the dialog asks first");
        assert_eq!(fixture.removal_subject().as_deref(), Some("Remove the folder “News”?"));
        click_dialog_button(&folder_dialog(&fixture), "Remove");

        assert!(!folder_exists(&fixture.state, w.news));
        assert!(folder_exists(&fixture.state, w.tech));
    }

    #[test]
    fn the_remove_folder_callbacks_open_no_dialog_for_a_feed_or_unfiled() {
        let (fixture, w) = remove_folder_fixture();

        fixture.window.invoke_feed_selected(w.a as i32);
        fixture.window.invoke_remove_selected_folder();
        fixture.window.invoke_folder_selected(1, -1);
        fixture.window.invoke_remove_selected_folder();
        fixture.window.invoke_remove_folder(-1);

        assert!(fixture.removal.borrow().is_none());
    }

    #[test]
    fn the_folder_context_menu_removes_its_own_row_and_keeps_the_selection() {
        let (fixture, w) = remove_folder_fixture();
        fixture.window.invoke_folder_selected(1, w.tech as i32);

        open_folder_menu(&fixture, 1, w.news);
        crate::ui_test::click(&menu_item(&fixture.window, "Remove Folder"));
        assert_eq!(fixture.removal_subject().as_deref(), Some("Remove the folder “News”?"));
        click_dialog_button(&folder_dialog(&fixture), "Remove");

        assert!(!folder_exists(&fixture.state, w.news));
        assert!(folder_exists(&fixture.state, w.tech));
        assert_eq!(fixture.state.borrow().selected, Selection::Folder { source_id: 1, folder_id: w.tech });
    }

    #[test]
    fn the_context_menu_disables_remove_folder_for_unfiled_and_while_a_send_runs() {
        let (fixture, w) = remove_folder_fixture();
        let entries = |folder: i64| {
            open_folder_menu(&fixture, 1, folder);
            open_menu_entries(&fixture.window)
        };
        let off = |title: &str| (title.to_string(), false);
        let on = |title: &str| (title.to_string(), true);
        assert_eq!(entries(-1), [off("Rename Folder…"), off("Remove Folder")]);

        fixture.state.borrow_mut().removal_sending = true;
        ui_state::refresh(&fixture.window, &fixture.state.borrow());

        assert_eq!(entries(w.news), [on("Rename Folder…"), off("Remove Folder")]);
    }

    #[test]
    fn the_remove_folder_dialog_says_whether_the_folder_has_feeds_as_it_was_at_open() {
        let (fixture, w) = remove_folder_fixture();
        let empty = fixture.state.borrow().store.insert_folder("Empty").unwrap();
        fixture.state.borrow_mut().reload_sidebar();

        fixture.window.invoke_remove_folder(w.news as i32);
        let dialog = folder_dialog(&fixture);
        assert_eq!(dialog.get_heading(), "Remove Folder");
        assert_eq!(dialog.get_subject(), "Remove the folder “News”?");
        assert_eq!(dialog.get_detail(), "Its feeds move to Unfiled. This removes it from R2S2 only.");

        fixture.window.invoke_remove_folder(empty as i32);
        let dialog = folder_dialog(&fixture);
        assert_eq!(dialog.get_subject(), "Remove the folder “Empty”?");
        let detail = "It has no feeds. This removes it from R2S2 only.";
        assert_eq!(dialog.get_detail(), detail);

        move_feed_in_window(&fixture.state, &fixture.window, w.u as i32, empty as i32);
        assert_eq!(dialog.get_detail(), detail);
    }

    #[test]
    fn cancel_escape_and_enter_keep_the_folder_and_remove_removes_it() {
        let (fixture, w) = remove_folder_fixture();
        let open = || {
            fixture.window.invoke_remove_folder(w.news as i32);
            let dialog = folder_dialog(&fixture);
            dialog.window().dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(true));
            assert!(dialog.get_cancel_has_focus());
            dialog
        };
        let kept = |dialog: ConfirmRemoveDialog, way: &str| {
            assert!(!dialog.window().is_visible(), "{way}");
            assert!(folder_exists(&fixture.state, w.news), "{way}");
        };

        let dialog = open();
        click_dialog_button(&dialog, "Cancel");
        kept(dialog, "Cancel");
        for key in [slint::platform::Key::Escape, slint::platform::Key::Return] {
            let dialog = open();
            dialog.window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text: key.into() });
            dialog.window().dispatch_event(slint::platform::WindowEvent::KeyReleased { text: key.into() });
            kept(dialog, &format!("{key:?}"));
        }

        let dialog = open();
        click_dialog_button(&dialog, "Remove");
        assert!(!dialog.window().is_visible());
        assert!(!folder_exists(&fixture.state, w.news));
    }

    #[test]
    fn remove_folder_closes_each_rename_dialog_of_that_folder_and_no_other() {
        let (fixture, w) = remove_folder_fixture();
        let rename = |folder: i64| {
            fixture.window.invoke_rename_folder(folder as i32, "Name".into());
            fixture.rename.borrow().last().unwrap().1.clone_strong()
        };
        let news = rename(w.news);
        let tech = rename(w.tech);
        let news_again = rename(w.news);

        fixture.window.invoke_remove_folder(w.news as i32);
        click_dialog_button(&folder_dialog(&fixture), "Cancel");
        assert!(news.window().is_visible() && news_again.window().is_visible(), "a cancelled removal");

        remove_folder_through_dialog(&fixture, w.news);

        assert!(!news.window().is_visible() && !news_again.window().is_visible());
        assert!(tech.window().is_visible());
    }

    #[test]
    fn the_feeds_of_a_removed_folder_show_in_unfiled_and_the_counts_hold() {
        let mut s = test_state();
        let w = move_world(&mut s);
        s.store.delete_local_feed(w.u).unwrap();
        s.reload_sidebar();
        assert!(s.sidebar_row(SidebarKind::Folder, 1, -1).is_none(), "no Unfiled row before");
        let total = |s: &AppState| s.feed_unread.values().sum::<i32>();
        let before = total(&s);

        s.remove_folder(w.news);

        assert_eq!(
            sidebar_rows(&s),
            [
                (SidebarKind::Starred, 0, 0),
                (SidebarKind::Folder, w.tech, 2),
                (SidebarKind::Feed, w.c, 2),
                (SidebarKind::Folder, -1, 2),
                (SidebarKind::Feed, w.a, 1),
                (SidebarKind::Feed, w.b, 1),
            ]
        );
        assert_eq!(total(&s), before);
    }

    #[test]
    fn the_feeds_of_a_removed_folder_show_in_unfiled_of_their_own_source() {
        let mut s = test_state();
        let w = move_world(&mut s);
        let second = second_source(&s);
        let other = s.store.insert_folder_in_source("Other", second).unwrap();
        let o = s.store.insert_feed_in_source("https://o.example/feed", Some(other), second).unwrap();
        s.store.upsert_articles(&[article(o, "o1")]).unwrap();
        s.reload_sidebar();
        let unfiled = |s: &AppState, source: i64| s.sidebar_row(SidebarKind::Folder, source as i32, -1);
        assert!(unfiled(&s, second).is_none(), "no Unfiled row before");

        s.remove_folder(other);

        let row = unfiled(&s, second).expect("an Unfiled row");
        let feed = s.sidebar_row(SidebarKind::Feed, second as i32, o as i32).expect("the feed row");
        assert_eq!(feed, row + 1);
        assert_eq!(s.feed_model.row_data(row).unwrap().unread_count, 1);
        assert_eq!(shown_unread(&s, SidebarKind::Source, second), 1);
        assert_eq!(shown_unread(&s, SidebarKind::Source, 1), 5);
        assert_eq!(folder_of(&s, w.a), Some(w.news));
    }

    #[test]
    fn removing_the_selected_folder_selects_nothing_and_clears_its_saved_keys() {
        let (fixture, w) = remove_folder_fixture();
        fixture.window.invoke_folder_selected(1, w.news as i32);
        let open = article_of(&fixture.state.borrow(), w.a, "a1");
        select_article_in_window(&fixture.state, &fixture.window, open as i32, OpenMark::Keep);
        assert_eq!(fixture.window.get_selected_article_id(), open as i32);

        remove_folder_through_dialog(&fixture, w.news);

        let s = fixture.state.borrow();
        assert_eq!(s.selected, Selection::None);
        assert_eq!(s.selected_article, None);
        assert!(s.current_articles.is_empty());
        let window = &fixture.window;
        assert_eq!(
            (window.get_selected_folder_id(), window.get_selected_folder_source_id(), window.get_selected_article_id()),
            (-2, -1, -1)
        );
        assert!(!window.get_article_has_content());
        assert!(!window.get_remove_folder_action().enabled);
        assert_eq!(saved_keys(&s), ["-1", "-2", "-1", "-1", "-1", "false"]);
        let saved = SavedSelection::load(&s.store).unwrap();
        assert_eq!(restore_selection(&saved, &s.source_states), Selection::None);
    }

    /// Removes the folder of the selected feed, whose new row is below the rows that the list shows.
    fn remove_the_folder_of_the_selected_feed(collapsed: bool) {
        let (fixture, top, feeds) = tall_move_fixture();
        let bottom = folder_of(&fixture.state.borrow(), feeds[0]).unwrap();
        for i in 0..30 {
            let s = fixture.state.borrow();
            s.store.insert_feed(&format!("https://t{i}.example/feed"), Some(top)).unwrap();
        }
        let first = feeds[0];
        {
            let mut s = fixture.state.borrow_mut();
            s.store.set_folder_expanded(bottom, !collapsed).unwrap();
            s.reload_sidebar();
            s.select_feed(first);
            assert_eq!(s.selected_row().is_none(), collapsed);
        }
        assert!(sidebar_row_y(&fixture.window, 2).is_some(), "the list is at its top");

        remove_folder_through_dialog(&fixture, bottom);

        let s = fixture.state.borrow();
        assert_eq!(s.selected, Selection::Feed(first));
        let row = s.selected_row().expect("the row is listed");
        let y = sidebar_row_y(&fixture.window, row);
        let list_bottom = fixture.window.window().size().height as f32;
        assert!(y.is_some_and(|y| y >= sidebar_header_bottom(&fixture.window) && y < list_bottom), "{y:?}");
    }

    #[test]
    fn a_selected_feed_of_a_removed_folder_stays_selected_and_its_row_scrolls_into_view() {
        remove_the_folder_of_the_selected_feed(false);
    }

    #[test]
    fn a_selected_feed_of_a_removed_collapsed_folder_scrolls_into_view() {
        remove_the_folder_of_the_selected_feed(true);
    }

    #[test]
    fn a_selected_unfiled_folder_gains_the_articles_and_keeps_its_filter_and_open_article() {
        let (fixture, w) = remove_folder_fixture();
        let read = article_of(&fixture.state.borrow(), w.a, "a1");
        fixture.state.borrow().store.mark_read(read).unwrap();
        fixture.window.invoke_folder_selected(1, -1);
        let open = article_of(&fixture.state.borrow(), w.u, "u1");
        select_article_in_window(&fixture.state, &fixture.window, open as i32, OpenMark::Keep);
        fixture.state.borrow_mut().unread_only = true;
        assert_eq!(listed_guids(&fixture.state), ["u1"]);

        remove_folder_through_dialog(&fixture, w.news);

        assert_eq!(listed_guids(&fixture.state), ["b1", "u1"]);
        let s = fixture.state.borrow();
        assert_eq!(s.selected, Selection::Folder { source_id: 1, folder_id: -1 });
        assert!(s.unread_only);
        assert_eq!(s.selected_article, Some(open));
        assert_eq!(fixture.window.get_selected_article_id(), open as i32);
    }

    #[test]
    fn a_source_the_starred_row_and_another_folder_stay_selected_and_do_not_reload() {
        for case in ["source", "starred", "folder", "unfiled of another source"] {
            let mut s = test_state();
            let w = move_world(&mut s);
            let second = second_source(&s);
            let o = s.store.insert_feed_in_source("https://o.example/feed", None, second).unwrap();
            s.store.upsert_articles(&[article(o, "o1")]).unwrap();
            s.reload_sidebar();
            s.store.set_starred(article_of(&s, w.c, "c1"), true).unwrap();
            let (selection, feed) = match case {
                "source" => (Selection::Source(1), w.c),
                "starred" => (Selection::Starred, w.c),
                "folder" => (Selection::Folder { source_id: 1, folder_id: w.tech }, w.c),
                _ => (Selection::Folder { source_id: second, folder_id: -1 }, o),
            };
            match selection {
                Selection::Source(id) => s.select_source(id),
                Selection::Starred => s.select_starred(),
                Selection::Folder { source_id, folder_id } => s.select_folder(source_id, folder_id),
                _ => unreachable!(),
            }
            // A reload would list this article.
            s.store.upsert_articles(&[article(feed, "late")]).unwrap();
            let late = article_of(&s, feed, "late");
            s.store.set_starred(late, true).unwrap();
            let before: Vec<i64> = s.current_articles.iter().map(|a| a.id).collect();
            assert!(!before.is_empty(), "{case}");

            s.remove_folder(w.news);

            assert_eq!(s.selected, selection, "{case}");
            assert_eq!(s.current_articles.iter().map(|a| a.id).collect::<Vec<_>>(), before, "{case}");
        }
    }

    #[test]
    fn a_failed_write_of_remove_folder_changes_nothing_on_screen() {
        let db = TempDb(std::env::temp_dir().join(format!("r2s2-app-test-remove-folder-{}.db", std::process::id())));
        let mut s = test_state();
        s.store = SqliteStore::open(&db.0).unwrap();
        let w = move_world(&mut s);
        let fixture = context_fixture(s);
        connect_selection(&fixture.window, &fixture.state);
        fixture.window.invoke_folder_selected(1, w.news as i32);
        let open = article_of(&fixture.state.borrow(), w.a, "a1");
        select_article_in_window(&fixture.state, &fixture.window, open as i32, OpenMark::Keep);
        rusqlite::Connection::open(&db.0)
            .unwrap()
            .execute_batch("CREATE TRIGGER fail BEFORE DELETE ON folders BEGIN SELECT RAISE(ABORT, 'no'); END")
            .unwrap();
        let screen = || {
            let s = fixture.state.borrow();
            let window = &fixture.window;
            (
                sidebar_rows(&s),
                s.selected.clone(),
                saved_keys(&s),
                s.current_articles.iter().map(|a| a.id).collect::<Vec<_>>(),
                (window.get_selected_folder_id(), window.get_selected_article_id(), window.get_article_has_content()),
            )
        };
        let before = screen();
        fixture.window.invoke_rename_folder(w.news as i32, "News".into());
        let rename = fixture.rename.borrow().last().unwrap().1.clone_strong();

        remove_folder_through_dialog(&fixture, w.news);

        assert_eq!(screen(), before);
        assert!(rename.window().is_visible(), "the rename dialog stays");
        assert!(folder_exists(&fixture.state, w.news));
    }
}
