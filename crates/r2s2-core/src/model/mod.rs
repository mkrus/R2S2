use chrono::{DateTime, Utc};

/// Sentinel ID for the synthetic "Unfiled" folder (feeds with no folder_id).
pub const UNFILED_FOLDER_ID: i64 = -1;

/// Permanent ID of the built-in Local source. Never deletable.
pub const LOCAL_SOURCE_ID: i64 = 1;

/// Which kind of subscription source this is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceKind {
    Local,
    FreshRss,
}

impl SourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SourceKind::Local => "local",
            SourceKind::FreshRss => "freshrss",
        }
    }
}

impl std::str::FromStr for SourceKind {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> anyhow::Result<Self> {
        match s {
            "local" => Ok(SourceKind::Local),
            "freshrss" => Ok(SourceKind::FreshRss),
            other => anyhow::bail!("unknown source kind: {other}"),
        }
    }
}

/// A subscription source.
#[derive(Debug, Clone)]
pub struct Source {
    pub id: i64,
    pub kind: SourceKind,
    pub name: String,
    pub expanded: bool,
}

/// The login of a FreshRSS source.
/// It has no `Debug`, so the token cannot reach a log.
#[derive(Clone, PartialEq, Eq)]
pub struct FreshRssAccount {
    pub source_id: i64,
    /// The web address of the server, without the API path.
    pub server_url: String,
    pub username: String,
    pub auth_token: String,
}

/// A feed folder (maps to an OPML outline group).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub id: i64,
    pub source_id: i64,
    pub name: String,
    pub position: i32,
}

/// A single RSS/Atom subscription.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feed {
    pub id: i64,
    pub source_id: i64,
    pub folder_id: Option<i64>,
    pub url: String,
    pub title: Option<String>,
    pub site_url: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    /// When the last icon attempt ended, a success or not.
    pub icon_attempted_at: Option<DateTime<Utc>>,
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
}

/// In-memory folder node including its child feeds and expand state.
#[derive(Debug, Clone)]
pub struct FolderState {
    pub folder: Folder,
    pub feeds: Vec<Feed>,
    pub expanded: bool,
}

/// In-memory source node including its folder states.
#[derive(Debug, Clone)]
pub struct SourceState {
    pub source: Source,
    pub folder_states: Vec<FolderState>,
}

/// What is currently selected in the left pane.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Selection {
    #[default]
    None,
    Source(i64),
    Folder { source_id: i64, folder_id: i64 },
    Feed(i64),
    /// The fixed "Starred" row.
    Starred,
}

/// Result returned by navigation logic (`next_unread`, `prev_unread`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigateTo {
    pub feed_id: i64,
    pub article_id: i64,
}
