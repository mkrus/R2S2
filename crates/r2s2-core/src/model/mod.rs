use chrono::{DateTime, Utc};

/// Sentinel ID for the synthetic "Unfiled" folder (feeds with no folder_id).
pub const UNFILED_FOLDER_ID: i64 = -1;

/// A feed folder (maps to an OPML outline group or Feedly category).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub id: i64,
    pub name: String,
    pub position: i32,
}

/// A single RSS/Atom subscription.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feed {
    pub id: i64,
    pub folder_id: Option<i64>,
    pub url: String,
    pub title: Option<String>,
    pub site_url: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub feedly_id: Option<String>,
    pub position: i32,
}

/// A single article/entry from a feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Article {
    pub id: i64,
    pub feed_id: i64,
    pub guid: String,
    pub title: Option<String>,
    pub link: Option<String>,
    /// Plain text body, converted from HTML at parse time.
    pub body: Option<String>,
    pub published_at: Option<DateTime<Utc>>,
    pub is_read: bool,
    pub is_starred: bool,
    pub feedly_entry_id: Option<String>,
}

/// In-memory folder node including its child feeds and expand state.
#[derive(Debug, Clone)]
pub struct FolderState {
    pub folder: Folder,
    pub feeds: Vec<Feed>,
    pub expanded: bool,
    pub unread_count: i32,
}

/// What is currently selected in the left pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    None,
    Folder(i64),
    Feed(i64),
}

impl Default for Selection {
    fn default() -> Self {
        Self::None
    }
}

/// Result returned by navigation logic (`next_unread`, `prev_unread`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigateTo {
    pub feed_id: i64,
    pub article_id: i64,
}
