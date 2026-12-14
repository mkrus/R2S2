use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use tokio::sync::mpsc as tmpsc;

use r2s2_core::db::SqliteStore;
use r2s2_core::feed::fetcher::HttpFetcher;
use r2s2_core::logic::feeds::{add_feed as core_add_feed, build_source_states};
use r2s2_core::model::{Article, Feed, Selection, SourceState, LOCAL_SOURCE_ID, UNFILED_FOLDER_ID};
use r2s2_core::sync::{spawn_sync_loop, SyncCommand, UiUpdate};

use crate::rich_text;
use crate::ui_state;
use crate::{AddFeedDialog, AppWindow, ArticleItem, FeedListItem, RenameFolderDialog, SidebarKind};

/// Apply an update from the sync loop, then copy the app state to the window.
fn apply_update_to_window(state: &mut AppState, update: UiUpdate, window: &AppWindow) {
    state.apply_update(update);
    ui_state::apply(window, &ui_state::ui_state(state));
}

// ── AppState ──────────────────────────────────────────────────────────────────

pub(crate) struct AppState {
    store: SqliteStore,
    feed_model: Rc<VecModel<FeedListItem>>,
    article_model: Rc<VecModel<ArticleItem>>,
    tx_cmd: tmpsc::UnboundedSender<SyncCommand>,
    source_states: Vec<SourceState>,
    /// The unread count of each feed, by feed id.
    feed_unread: HashMap<i64, i32>,
    current_articles: Vec<Article>,
    current_article_link: Option<String>,
    selected: Selection,
    /// True from `UiUpdate::SyncStarted` to `UiUpdate::SyncDone`.
    pub(crate) sync_running: bool,
}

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
        let Ok(source_states) = build_source_states(sources, folders, feeds, &self.store)
            .inspect_err(|e| log::error!("reload_sidebar: build_source_states: {e}"))
        else {
            return;
        };
        self.source_states = source_states;
        self.feed_unread = feed_unread;

        let items = build_feed_items(&self.source_states, &self.feed_unread);
        self.feed_model.set_vec(items);
    }

    /// Set the unread count of a feed, and update the counts in the sidebar.
    /// This also updates the folder and source of a feed that the sidebar doesn't show.
    fn set_feed_unread(&mut self, feed_id: i64, unread: i32) {
        self.feed_unread.insert(feed_id, unread);
        let items = build_feed_items(&self.source_states, &self.feed_unread);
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

    fn load_feed(&mut self, feed_id: i64) {
        self.selected = Selection::Feed(feed_id);
        self.reload_articles();
    }

    fn load_folder(&mut self, source_id: i64, folder_id: i64) {
        self.selected = Selection::Folder { source_id, folder_id };
        self.reload_articles();
    }

    /// Read the articles of the current selection from the DB into `article_model`.
    fn reload_articles(&mut self) {
        let articles = match self.selected {
            Selection::Feed(feed_id) => self.store.get_articles_for_feed(feed_id),
            Selection::Folder { source_id, folder_id } => {
                self.store.get_articles_for_folder(folder_id, source_id)
            }
            Selection::None | Selection::Source(_) => return,
        };
        self.current_articles = articles
            .inspect_err(|e| log::warn!("reload_articles: {e}"))
            .unwrap_or_default();
        let items: Vec<ArticleItem> = self.current_articles.iter().map(article_to_item).collect();
        self.article_model.set_vec(items);
    }

    /// The sidebar row of a feed or folder, if the sidebar shows it.
    /// A row is named by its kind, the source that lists it, and its id.
    fn sidebar_row(&self, kind: SidebarKind, source_id: i32, id: i32) -> Option<usize> {
        self.feed_model
            .iter()
            .position(|item| item.kind == kind && item.source_id == source_id && item.id == id)
    }

    /// The source of a folder id that the sidebar lists.
    /// The "Unfiled" folder, and an id that no source lists, give the local source.
    fn folder_source_id(&self, folder_id: i32) -> i32 {
        if folder_id as i64 == UNFILED_FOLDER_ID {
            return LOCAL_SOURCE_ID as i32;
        }
        self.source_states
            .iter()
            .flat_map(|ss| &ss.folder_states)
            .find(|fs| fs.folder.id == folder_id as i64)
            .map_or(LOCAL_SOURCE_ID as i32, |fs| fs.folder.source_id as i32)
    }

    /// The source that lists a feed.
    fn feed_source_id(&self, feed_id: i32) -> Option<i32> {
        self.feed_model
            .iter()
            .find(|item| item.kind == SidebarKind::Feed && item.id == feed_id)
            .map(|item| item.source_id)
    }

    /// The sidebar row of the selected feed or folder.
    fn selected_sidebar_row(
        &self,
        feed_id: i32,
        folder_source_id: i32,
        folder_id: i32,
    ) -> Option<usize> {
        self.feed_source_id(feed_id)
            .and_then(|source_id| self.sidebar_row(SidebarKind::Feed, source_id, feed_id))
            .or_else(|| self.sidebar_row(SidebarKind::Folder, folder_source_id, folder_id))
    }

    /// Mark every article of the selected feed or folder as read.
    /// The "Unfiled" folder marks the unfiled articles of its own source.
    fn mark_all_read(&mut self) {
        let result = match self.selected {
            Selection::Feed(id) => self.store.mark_all_read_feed(id),
            Selection::Folder { folder_id, source_id } if folder_id == UNFILED_FOLDER_ID => {
                self.store.mark_all_read_unfiled_for_source(source_id)
            }
            Selection::Folder { folder_id, .. } => self.store.mark_all_read_folder(folder_id),
            Selection::None | Selection::Source(_) => return,
        };
        if let Err(e) = result {
            log::warn!("mark_all_read: {e}");
            return;
        }
        // Update in-memory article list and model.
        for a in self.current_articles.iter_mut() { a.is_read = true; }
        for i in 0..self.article_model.row_count() {
            if let Some(mut item) = self.article_model.row_data(i)
                && !item.is_read
            {
                item.is_read = true;
                self.article_model.set_row_data(i, item);
            }
        }
        // Zero out unread counts in the sidebar.
        self.reload_sidebar();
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
            Selection::None | Selection::Source(_) => false,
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
            UiUpdate::SourceAdded { .. } => self.reload_sidebar(),
            UiUpdate::SyncStarted => self.sync_running = true,
            UiUpdate::SyncDone => self.sync_running = false,
        }
    }

    fn mark_read_and_update(&mut self, article_id: i64) {
        if let Err(e) = self.store.mark_read(article_id) {
            log::warn!("mark_read: {e}");
            return;
        }

        if let Some(a) = self.current_articles.iter_mut().find(|a| a.id == article_id) {
            a.is_read = true;
        }

        for i in 0..self.article_model.row_count() {
            if let Some(mut item) = self.article_model.row_data(i)
                && item.id == article_id as i32
            {
                item.is_read = true;
                self.article_model.set_row_data(i, item);
                break;
            }
        }

        let feed_id = self
            .current_articles
            .iter()
            .find(|a| a.id == article_id)
            .map(|a| a.feed_id);
        if let Some(fid) = feed_id {
            let unread = self.store.unread_count_for_feed(fid).unwrap_or(0);
            self.set_feed_unread(fid, unread);
        }
    }

    /// Add the feeds of an OPML document, and ask the sync loop to fetch them.
    fn import_opml(&mut self, xml: &str) {
        let mut added_urls: Vec<String> = Vec::new();
        for folder in r2s2_core::feed::opml::parse_opml(xml) {
            let folder_id: Option<i64> = match &folder.name {
                Some(name) => self.store.insert_folder(name).ok(),
                None => None,
            };
            for url in folder.feed_urls {
                match core_add_feed(&url, folder_id, &self.store) {
                    Ok(_) => added_urls.push(url),
                    Err(e) => log::warn!("import_opml: {url}: {e}"),
                }
            }
        }

        if !added_urls.is_empty() {
            self.reload_sidebar();
            for url in added_urls {
                self.send_command(SyncCommand::AddFeed(url));
            }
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
fn current_folder_id(s: &AppState) -> Option<i64> {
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

/// Select the saved feed, folder and article, through the window callbacks.
/// A saved folder takes the source that lists it; the "Unfiled" folder takes the local source.
fn restore_selection(
    state: &RefCell<AppState>,
    window: &AppWindow,
    feed_id: i32,
    folder_id: i32,
    article_id: i32,
) {
    if feed_id >= 0 {
        window.invoke_feed_selected(feed_id);
    } else if folder_id >= -1 {
        let source_id = state.borrow().folder_source_id(folder_id);
        window.invoke_folder_selected(source_id, folder_id);
    }
    if article_id >= 0 {
        window.invoke_article_selected(article_id);
    }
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
            (Some(width), Some(height)) => Some(slint::LogicalSize::new(width, height)),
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
/// A folder or source shows the total of its feeds, also when it is collapsed.
/// When only one source exists, source headers are omitted (visual unchanged).
fn build_feed_items(
    source_states: &[SourceState],
    unread: &HashMap<i64, i32>,
) -> Vec<FeedListItem> {
    let multi_source = source_states.len() > 1;
    let folder_indent: i32 = if multi_source { 1 } else { 0 };
    let feed_indent: i32 = if multi_source { 2 } else { 1 };
    let feed_unread = |feed: &Feed| unread.get(&feed.id).copied().unwrap_or(0);
    let mut items: Vec<FeedListItem> = Vec::new();

    for ss in source_states {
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
            });
        }

        if !multi_source || ss.source.expanded {
            for state in &ss.folder_states {
                items.push(FeedListItem {
                    kind: SidebarKind::Folder,
                    id: state.folder.id as i32,
                    source_id: state.folder.source_id as i32,
                    title: state.folder.name.clone().into(),
                    unread_count: state.feeds.iter().map(feed_unread).sum(),
                    is_expanded: state.expanded,
                    indent: folder_indent,
                });
                if state.expanded {
                    items.extend(state.feeds.iter().map(|feed| FeedListItem {
                        kind: SidebarKind::Feed,
                        id: feed.id as i32,
                        source_id: feed.source_id as i32,
                        title: feed.title.clone().unwrap_or_else(|| feed.url.clone()).into(),
                        unread_count: feed_unread(feed),
                        is_expanded: false,
                        indent: feed_indent,
                    }));
                }
            }
        }
    }
    items
}

pub fn article_to_item(article: &Article) -> ArticleItem {
    ArticleItem {
        id: article.id as i32,
        feed_id: article.feed_id as i32,
        title: article.title.clone().unwrap_or_default().into(),
        published_at: article
            .published_at
            .map(|dt| dt.format("%b %d, %Y").to_string())
            .unwrap_or_default()
            .into(),
        is_read: article.is_read,
        is_starred: article.is_starred,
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


// ── Entry point ───────────────────────────────────────────────────────────────

pub fn run() -> anyhow::Result<()> {
    let path = db_path();
    log::info!("database: {}", path.display());

    let store = SqliteStore::open(&path)?;

    let sidebar_w: f32 = store
        .session_load("sidebar_width")?
        .and_then(|s| s.parse().ok())
        .unwrap_or(220.0);
    let article_list_w: f32 = store
        .session_load("article_list_width")?
        .and_then(|s| s.parse().ok())
        .unwrap_or(320.0);
    let window_state = WindowState::load(&store)?;
    let saved_feed_id: i32 = store
        .session_load("selected_feed_id")?
        .and_then(|s| s.parse().ok())
        .unwrap_or(-1);
    let saved_folder_id: i32 = store
        .session_load("selected_folder_id")?
        .and_then(|s| s.parse().ok())
        .unwrap_or(-2);
    let saved_article_id: i32 = store
        .session_load("selected_article_id")?
        .and_then(|s| s.parse().ok())
        .unwrap_or(-1);

    let (tx_cmd, rx_cmd) = tmpsc::unbounded_channel::<SyncCommand>();

    let feed_model: Rc<VecModel<FeedListItem>> = Rc::new(VecModel::default());
    let article_model: Rc<VecModel<ArticleItem>> = Rc::new(VecModel::default());

    let window = AppWindow::new()?;
    window.set_sidebar_width(sidebar_w);
    window.set_article_list_width(article_list_w);
    window.set_feed_items(ModelRc::from(feed_model.clone()));
    window.set_article_items(ModelRc::from(article_model.clone()));

    let state = Rc::new(RefCell::new(AppState {
        store,
        feed_model,
        article_model,
        tx_cmd,
        source_states: Vec::new(),
        feed_unread: HashMap::new(),
        current_articles: Vec::new(),
        current_article_link: None,
        selected: Selection::None,
        sync_running: false,
    }));

    state.borrow_mut().reload_sidebar();

    // ── Callbacks ─────────────────────────────────────────────────────────────

    window.on_feed_selected({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            let mut s = state.borrow_mut();
            s.load_feed(id as i64);
            if let Err(e) = s.store.session_save("selected_feed_id", &id.to_string()) {
                log::warn!("session_save: {e}");
            }
            if let Err(e) = s.store.session_save("selected_folder_id", "-2") {
                log::warn!("session_save: {e}");
            }
            if let Err(e) = s.store.session_save("selected_article_id", "-1") {
                log::warn!("session_save: {e}");
            }
            if let Some(win) = window_weak.upgrade() {
                win.set_selected_feed_id(id);
                win.set_selected_folder_id(-2);
                win.set_selected_folder_source_id(-1);
                win.set_selected_article_id(-1);
                win.set_article_has_content(false);
                if let Some(row) = s
                    .feed_source_id(id)
                    .and_then(|source_id| s.sidebar_row(SidebarKind::Feed, source_id, id))
                {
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
            s.load_folder(source_id as i64, id as i64);
            if let Err(e) = s.store.session_save("selected_folder_id", &id.to_string()) {
                log::warn!("session_save: {e}");
            }
            if let Err(e) = s.store.session_save("selected_feed_id", "-1") {
                log::warn!("session_save: {e}");
            }
            if let Err(e) = s.store.session_save("selected_article_id", "-1") {
                log::warn!("session_save: {e}");
            }
            if let Some(win) = window_weak.upgrade() {
                win.set_selected_folder_id(id);
                win.set_selected_folder_source_id(source_id);
                win.set_selected_feed_id(-1);
                win.set_selected_article_id(-1);
                win.set_article_has_content(false);
                if let Some(row) = s.sidebar_row(SidebarKind::Folder, source_id, id) {
                    win.invoke_show_sidebar_row(row as i32);
                }
            }
        }
    });

    window.on_folder_toggled({
        let state = state.clone();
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
        }
    });

    // ── Remove feed ───────────────────────────────────────────────────────────

    window.on_remove_feed({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |feed_id| {
            let mut s = state.borrow_mut();
            if let Err(e) = s.store.delete_feed(feed_id as i64) {
                log::warn!("remove_feed: {e}");
                return;
            }
            s.reload_sidebar();
            if let Some(win) = window_weak.upgrade()
                && win.get_selected_feed_id() == feed_id
            {
                win.set_selected_feed_id(-1);
                win.set_selected_article_id(-1);
                win.set_article_has_content(false);
                s.current_articles.clear();
                s.article_model.set_vec(vec![]);
            }
        }
    });

    // ── Source toggle / remove ────────────────────────────────────────────────

    window.on_source_toggled({
        let state = state.clone();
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
        }
    });

    window.on_remove_source({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |source_id| {
            let mut s = state.borrow_mut();
            if let Err(e) = s.store.delete_source(source_id as i64) {
                log::warn!("remove_source: {e}");
                return;
            }
            s.reload_sidebar();
            if let Some(win) = window_weak.upgrade() {
                win.set_selected_feed_id(-1);
                win.set_selected_folder_id(-2);
                win.set_selected_folder_source_id(-1);
                win.set_selected_article_id(-1);
                win.set_article_has_content(false);
                s.current_articles.clear();
                s.article_model.set_vec(vec![]);
            }
        }
    });

    // ── Rename folder ─────────────────────────────────────────────────────────

    let rename_folder_dialog: Rc<RefCell<Option<RenameFolderDialog>>> =
        Rc::new(RefCell::new(None));

    window.on_rename_folder({
        let state = state.clone();
        let dialog_holder = rename_folder_dialog.clone();
        let window_weak = window.as_weak();
        move |folder_id, current_name| {
            let Ok(dialog) = RenameFolderDialog::new() else { return };

            dialog.on_accepted({
                let state = state.clone();
                move |new_name| {
                    let new_name = new_name.to_string();
                    if new_name.is_empty() { return; }
                    let mut s = state.borrow_mut();
                    match s.store.rename_folder(folder_id as i64, &new_name) {
                        Ok(()) => s.reload_sidebar(),
                        Err(e) => log::warn!("rename_folder: {e}"),
                    }
                }
            });

            dialog.set_current_name(current_name);
            dialog.show().ok();
            if let Some(parent) = window_weak.upgrade() {
                center_dialog_on_parent(&parent, &dialog, 360.0, 110.0);
            }
            *dialog_holder.borrow_mut() = Some(dialog);
        }
    });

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
                move |url| {
                    let url = url.to_string();
                    if url.is_empty() { return; }
                    let mut s = state.borrow_mut();
                    let folder_id = current_folder_id(&s);
                    match core_add_feed(&url, folder_id, &s.store) {
                        Ok(_) => {
                            s.reload_sidebar();
                            s.send_command(SyncCommand::AddFeed(url));
                        }
                        Err(e) => log::warn!("add_feed: {e}"),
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
        move || {
            let state = state.clone();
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

                state.borrow_mut().import_opml(&xml);
            }).ok();
        }
    });

    window.on_article_selected({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |id| {
            let mut s = state.borrow_mut();
            if let Some(row) = s.current_articles.iter().position(|a| a.id == id as i64) {
                let article = s.current_articles[row].clone();
                let title: SharedString = article.title.clone().unwrap_or_default().into();
                let body = rich_text::article_body(article.body.as_deref().unwrap_or_default());
                let pub_at: SharedString = article
                    .published_at
                    .map(|dt| dt.format("%b %d, %Y").to_string())
                    .unwrap_or_default()
                    .into();
                let was_read = article.is_read;
                s.current_article_link = article.link.clone();
                if let Err(e) = s.store.session_save("selected_article_id", &id.to_string()) {
                    log::warn!("session_save: {e}");
                }
                if let Some(win) = window_weak.upgrade() {
                    win.set_selected_article_id(id);
                    win.set_article_title(title);
                    win.set_article_body(body);
                    win.set_article_published_at(pub_at);
                    win.set_article_has_content(true);
                    win.invoke_show_article_row(row as i32);
                }
                if !was_read {
                    s.mark_read_and_update(id as i64);
                }
            }
        }
    });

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
            let next_id = s.current_articles[next_idx].id;
            // Release the borrow before firing the shared on_article_selected logic.
            drop(s);
            win.invoke_article_selected(next_id as i32);
        }
    });

    window.on_navigate_sidebar({
        let state = state.clone();
        let window_weak = window.as_weak();
        move |delta| {
            let s = state.borrow();
            let Some(win) = window_weak.upgrade() else { return };
            let count = s.feed_model.row_count();
            if count == 0 { return; }

            let current_idx = s.selected_sidebar_row(
                win.get_selected_feed_id(),
                win.get_selected_folder_source_id(),
                win.get_selected_folder_id(),
            );
            let mut next_idx = step(current_idx, delta, count);

            // Skip SidebarKind::Source rows.
            while let Some(item) = s.feed_model.row_data(next_idx) {
                if item.kind != SidebarKind::Source { break; }
                let Some(candidate) =
                    next_idx.checked_add_signed(delta as isize).filter(|&c| c < count)
                else {
                    break;
                };
                next_idx = candidate;
            }

            if let Some(item) = s.feed_model.row_data(next_idx) {
                drop(s);
                if item.kind == SidebarKind::Folder {
                    win.invoke_folder_selected(item.source_id, item.id);
                } else if item.kind == SidebarKind::Feed {
                    win.invoke_feed_selected(item.id);
                }
            }
        }
    });

    window.on_mark_all_read({
        let state = state.clone();
        move || state.borrow_mut().mark_all_read()
    });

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
                    let found = (0..len)
                        .map(|offset| (start + offset) % len)
                        .find(|&i| !s.current_articles[i].is_read);
                    if let Some(idx) = found {
                        let next_id = s.current_articles[idx].id;
                        drop(s);
                        win.invoke_article_selected(next_id as i32);
                        return;
                    }
                }
            }

            // 2. No unread in current source — find the next sidebar item with
            //    unread_count > 0, starting after the currently selected entry.
            let next_source: Option<(SidebarKind, i32, i32)> = {
                let s = state.borrow();
                let count = s.feed_model.row_count();
                if count == 0 { return; }
                let current_sidebar_idx = s.selected_sidebar_row(
                    win.get_selected_feed_id(),
                    win.get_selected_folder_source_id(),
                    win.get_selected_folder_id(),
                );
                let start = current_sidebar_idx.map(|i| i + 1).unwrap_or(0);
                (0..count)
                    .map(|offset| (start + offset) % count)
                    .find(|&i| {
                        s.feed_model.row_data(i).is_some_and(|item| {
                            item.unread_count > 0 && item.kind != SidebarKind::Source
                        })
                    })
                    .and_then(|i| {
                        s.feed_model.row_data(i).map(|item| (item.kind, item.source_id, item.id))
                    })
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
                if let Some(idx) = s.current_articles.iter().position(|a| !a.is_read) {
                    let next_id = s.current_articles[idx].id;
                    drop(s);
                    win.invoke_article_selected(next_id as i32);
                }
            }
        }
    });

    window.on_open_in_browser({
        let state = state.clone();
        move || {
            if let Some(link) = state.borrow().current_article_link.clone()
                && let Err(e) = open::that(&link)
            {
                log::warn!("open_in_browser: {e}");
            }
        }
    });

    window.on_open_link(|url| {
        // Feed content picks the URL, so only open web and mail links.
        if !["https://", "http://", "mailto:"].iter().any(|scheme| url.starts_with(scheme)) {
            log::warn!("open_link: refusing {url}");
            return;
        }
        if let Err(e) = open::that(url.as_str()) {
            log::warn!("open_link: {e}");
        }
    });

    // ── Feedly ────────────────────────────────────────────────────────────────

    window.on_connect_feedly({
        let state = state.clone();
        move || {
            let client_id = std::env::var("FEEDLY_CLIENT_ID").unwrap_or_default();
            let client_secret = std::env::var("FEEDLY_CLIENT_SECRET").unwrap_or_default();
            if client_id.is_empty() || client_secret.is_empty() {
                log::error!(
                    "connect_feedly: set FEEDLY_CLIENT_ID and FEEDLY_CLIENT_SECRET env vars"
                );
                return;
            }
            state.borrow().send_command(SyncCommand::ConnectFeedly { client_id, client_secret });
        }
    });

    // ── Sync loop ─────────────────────────────────────────────────────────────

    let fetcher = Arc::new(HttpFetcher::new()?);
    let mut rx_update = spawn_sync_loop(path, fetcher, rx_cmd);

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

    // ── Run window ────────────────────────────────────────────────────────────

    // Restore the saved selection (callbacks are now registered).
    restore_selection(&state, &window, saved_feed_id, saved_folder_id, saved_article_id);

    // Save window size and panel widths when the window is about to close.
    // This fires for both the title-bar X button and Cmd-Q on macOS.
    window.window().on_close_requested({
        let state = state.clone();
        let window_weak = window.as_weak();
        move || {
            if let Some(win) = window_weak.upgrade() {
                let window_state = WindowState::of(win.window());
                let sw = win.get_sidebar_width();
                let alw = win.get_article_list_width();
                let s = state.borrow();
                if let Err(e) = window_state.save(&s.store) {
                    log::warn!("session_save: {e}");
                }
                if let Err(e) = s.store.session_save("sidebar_width", &sw.to_string()) {
                    log::warn!("session_save: {e}");
                }
                if let Err(e) = s.store.session_save("article_list_width", &alw.to_string()) {
                    log::warn!("session_save: {e}");
                }
                log::info!("session save: {window_state:?} sidebar={sw} list={alw}");
            }
            slint::CloseRequestResponse::HideWindow
        }
    });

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

#[cfg(test)]
mod tests {
    use r2s2_core::model::FeedlyCredentials;

    use super::*;

    fn test_state() -> AppState {
        let (tx_cmd, _rx_cmd) = tmpsc::unbounded_channel();
        let mut state = AppState {
            store: SqliteStore::open_in_memory().unwrap(),
            feed_model: Rc::new(VecModel::default()),
            article_model: Rc::new(VecModel::default()),
            tx_cmd,
            source_states: Vec::new(),
            feed_unread: HashMap::new(),
            current_articles: Vec::new(),
            current_article_link: None,
            selected: Selection::None,
            sync_running: false,
        };
        state.reload_sidebar();
        state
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
            feedly_entry_id: None,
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
        let creds = FeedlyCredentials {
            access_token: "access".into(),
            refresh_token: "refresh".into(),
            token_expires_at: None,
            feedly_user_id: "user".into(),
        };
        s.store.insert_feedly_source("Feedly", &creds).unwrap();
        let feed_id = s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.store.upsert_articles(&[article(feed_id, "a"), article(feed_id, "b")]).unwrap();
        s.store.set_source_expanded(LOCAL_SOURCE_ID, false).unwrap();
        s.reload_sidebar();
        assert_eq!(shown_unread(&s, SidebarKind::Source, LOCAL_SOURCE_ID), 2);

        s.apply_update(UiUpdate::UnreadCountChanged { feed_id, unread: 5 });

        assert_eq!(shown_unread(&s, SidebarKind::Source, LOCAL_SOURCE_ID), 5);
    }

    fn feedly_source(s: &AppState) -> i64 {
        let creds = FeedlyCredentials {
            access_token: "access".into(),
            refresh_token: "refresh".into(),
            token_expires_at: None,
            feedly_user_id: "user".into(),
        };
        s.store.insert_feedly_source("Feedly", &creds).unwrap()
    }

    /// Two sources, each with an unfiled feed that has two articles.
    /// Returns the feed ids, the local one first.
    fn two_unfiled_sources(s: &mut AppState) -> (i64, i64) {
        let feedly = feedly_source(s);
        let local_feed = s.store.insert_feed("https://a.example/feed", None).unwrap();
        let feedly_feed = s
            .store
            .insert_feed_in_source("https://b.example/feed", None, feedly)
            .unwrap();
        s.store.upsert_articles(&[article(local_feed, "a1"), article(local_feed, "a2")]).unwrap();
        s.store.upsert_articles(&[article(feedly_feed, "b1")]).unwrap();
        s.reload_sidebar();
        (local_feed, feedly_feed)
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
        let (local_feed, feedly_feed) = two_unfiled_sources(&mut s);
        let feedly = s.feed_source_id(feedly_feed as i32).unwrap();

        let rows = unfiled_rows(&s);
        assert_eq!(rows.iter().map(|r| r.source_id).collect::<Vec<_>>(), [1, feedly]);
        let local_row = s.sidebar_row(SidebarKind::Folder, 1, -1).unwrap();
        let feedly_row = s.sidebar_row(SidebarKind::Folder, feedly, -1).unwrap();
        assert_ne!(local_row, feedly_row);
        assert_eq!(s.feed_source_id(local_feed as i32), Some(1));
    }

    #[test]
    fn each_unfiled_folder_selects_its_own_articles() {
        let mut s = test_state();
        two_unfiled_sources(&mut s);
        let feedly = unfiled_rows(&s)[1].source_id as i64;

        s.load_folder(1, UNFILED_FOLDER_ID);
        assert_eq!(s.article_model.row_count(), 2);

        s.load_folder(feedly, UNFILED_FOLDER_ID);
        assert_eq!(s.article_model.row_count(), 1);
        assert_eq!(s.selected, Selection::Folder { source_id: feedly, folder_id: UNFILED_FOLDER_ID });
    }

    #[test]
    fn mark_all_read_of_an_unfiled_folder_stays_in_its_source() {
        let mut s = test_state();
        let (local_feed, feedly_feed) = two_unfiled_sources(&mut s);
        let feedly = unfiled_rows(&s)[1].source_id as i64;

        s.load_folder(feedly, UNFILED_FOLDER_ID);
        s.mark_all_read();

        assert_eq!(s.store.unread_count_for_feed(feedly_feed).unwrap(), 0);
        assert_eq!(s.store.unread_count_for_feed(local_feed).unwrap(), 2);
        assert_eq!(s.selected, Selection::Folder { source_id: feedly, folder_id: UNFILED_FOLDER_ID });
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
        let (_, feedly_feed) = two_unfiled_sources(&mut s);

        s.apply_update(UiUpdate::UnreadCountChanged { feed_id: feedly_feed, unread: 4 });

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
        assert_eq!(s.selected_sidebar_row(feed_id as i32, 1, folder_id as i32), Some(feed_row));
        assert_eq!(s.selected_sidebar_row(-1, 1, folder_id as i32), Some(folder_row));
    }

    #[test]
    fn restore_selects_a_saved_folder_of_a_second_source() {
        let mut s = test_state();
        let feedly = feedly_source(&s);
        let folder_id = s.store.insert_folder_in_source("News", feedly).unwrap();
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

        restore_selection(&state, &window, -1, folder_id as i32, -1);

        assert_eq!(asked.get(), (feedly as i32, folder_id as i32));
        let s = state.borrow();
        assert_eq!(s.selected, Selection::Folder { source_id: feedly, folder_id });
        let row = s.selected_sidebar_row(-1, feedly as i32, folder_id as i32);
        assert!(row.is_some());
    }

    #[test]
    fn restore_selects_the_unfiled_folder_of_the_local_source() {
        let mut s = test_state();
        feedly_source(&s);
        s.store.insert_feed("https://a.example/feed", None).unwrap();
        s.reload_sidebar();
        let state = Rc::new(RefCell::new(s));
        let window = crate::ui_test::new_window();
        let asked = Rc::new(std::cell::Cell::new((0, 0)));
        window.on_folder_selected({
            let asked = asked.clone();
            move |source_id, id| asked.set((source_id, id))
        });

        restore_selection(&state, &window, -1, -1, -1);

        assert_eq!(asked.get(), (1, -1));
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
    fn source_added_reloads_the_sidebar() {
        let mut s = test_state();
        let creds = r2s2_core::model::FeedlyCredentials {
            access_token: String::new(),
            refresh_token: String::new(),
            token_expires_at: None,
            feedly_user_id: String::new(),
        };
        let source_id = s.store.insert_feedly_source("Feedly", &creds).unwrap();

        s.apply_update(UiUpdate::SourceAdded { source_id });

        assert!(s
            .feed_model
            .iter()
            .any(|item| item.kind == SidebarKind::Source && item.id == source_id as i32));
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
}
