//! One sync of the FreshRSS source.
//!
//! It sends the pending marks, reads the server, and then writes everything in one transaction.
//! So a failed or incomplete answer deletes nothing.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::Connection;

use super::api::{FreshRssApi, FreshRssError, IdList, Mark, ServerFeed, ServerItem};
use super::moves::{self, LocalFeed};
use crate::db::queries::{self, RemoteArticle, RemoteFeed};
use crate::db::SqliteStore;
use crate::feed::html::{html_to_display_text, title_to_plain_text};
use crate::model::{Article, Feed, FreshRssAccount};

/// The age of the read articles that a sync brings.
const READ_AGE: TimeDelta = TimeDelta::days(30);

/// The category of the server whose feeds are in no folder.
const NO_FOLDER: &str = "Uncategorized";

/// The most marks that one request sends.
const MARKS_PER_REQUEST: usize = 100;

/// The new server articles that a sync did not store.
/// The next syncs do not ask for them again, while the reason holds.
#[derive(Default)]
pub struct Dropped {
    /// The server URL and the user name that the ids belong to.
    account: (String, String),
    /// The server id of the feed with no place in the source, or `None` for an old read article.
    items: HashMap<i64, Option<String>>,
}

/// What the server holds, as one sync read it.
struct Server {
    /// The titles are as the app stores them.
    feeds: Vec<ServerFeed>,
    /// The server ids of the feeds that a Local feed matches and that have an article.
    with_article: HashSet<String>,
    unread: HashSet<i64>,
    starred: HashSet<i64>,
    /// The stored articles that had a server copy when the sync asked the server.
    stored: Vec<RemoteArticle>,
    /// The new articles.
    items: Vec<NewArticle>,
    /// The ids of the stored articles that the server purged.
    purged: HashSet<i64>,
}

/// An article of the server that the app does not have yet.
struct NewArticle {
    remote_id: i64,
    feed_remote_id: String,
    /// With no id and no feed id yet.
    article: Article,
}

/// What a sync left in the source.
#[derive(Debug)]
pub struct Synced {
    pub feeds: Vec<Feed>,
    /// Whether the sync wrote a change of a feed, a folder or an article.
    pub changed: bool,
}

/// Sync the FreshRSS source.
/// `None` with no account, or when the account went away while the sync ran.
pub async fn sync<A: FreshRssApi>(
    store: &SqliteStore,
    api: &A,
    dropped: &mut Dropped,
    now: DateTime<Utc>,
) -> anyhow::Result<Option<Synced>> {
    let Some(account) = store.get_freshrss_account()? else { return Ok(None) };
    send_marks(store, api, &account).await?;
    let server = read_server(store, api, &account, dropped, now).await?;
    store.immediate(|conn| write(conn, account.source_id, &server))
}

/// Send the pending marks, grouped by the change.
/// A batch that the server does not take stays pending.
async fn send_marks<A: FreshRssApi>(store: &SqliteStore, api: &A, account: &FreshRssAccount) -> anyhow::Result<()> {
    let marks = queries::pending_marks(store.connection())?;
    if marks.is_empty() {
        return Ok(());
    }
    let token = api.edit_token(account).await?;
    for batch in mark_batches(&marks) {
        api.edit_tag(account, &token, &batch.remote_ids, batch.mark).await?;
        store.clear_pending_marks(batch.mark, &batch.article_ids)?;
    }
    Ok(())
}

/// The pending marks that one request sends.
#[derive(Debug, PartialEq)]
pub struct MarkBatch {
    pub mark: Mark,
    pub article_ids: Vec<i64>,
    /// The server ids of the same articles.
    pub remote_ids: Vec<i64>,
}

/// Group pending marks by the change, in batches of one request each.
pub fn mark_batches(marks: &[(Mark, i64, i64)]) -> impl Iterator<Item = MarkBatch> + '_ {
    [Mark::Read(true), Mark::Read(false), Mark::Starred(true), Mark::Starred(false)].into_iter().flat_map(|mark| {
        let of_mark: Vec<(i64, i64)> =
            marks.iter().filter(|(m, _, _)| *m == mark).map(|&(_, id, remote)| (id, remote)).collect();
        let batches: Vec<MarkBatch> = of_mark
            .chunks(MARKS_PER_REQUEST)
            .map(|batch| MarkBatch {
                mark,
                article_ids: batch.iter().map(|&(id, _)| id).collect(),
                remote_ids: batch.iter().map(|&(_, remote)| remote).collect(),
            })
            .collect();
        batches
    })
}

async fn read_server<A: FreshRssApi>(
    store: &SqliteStore,
    api: &A,
    account: &FreshRssAccount,
    dropped: &mut Dropped,
    now: DateTime<Utc>,
) -> anyhow::Result<Server> {
    let key = (account.server_url.clone(), account.username.clone());
    if dropped.account != key {
        *dropped = Dropped { account: key, ..Dropped::default() };
    }
    let mut feeds = api.feeds(account).await?;
    if feeds.is_empty() && store.get_feeds()?.iter().any(|f| f.source_id == account.source_id) {
        return Err(FreshRssError::EmptyFeedList.into());
    }
    for feed in &mut feeds {
        feed.title = server_title(&feed.title).unwrap_or_default();
    }
    let (stored_feeds, local) = load_feeds(store.connection(), account.source_id)?;
    let mut with_article = HashSet::new();
    let matched = matched_new_feeds(&stored_feeds, &local, &feeds);
    for feed in feeds.iter().filter(|feed| matched.contains(feed.remote_id.as_str())) {
        // A feed with a Local URL never shows, so its ids have no use.
        if local.iter().any(|l| l.url == feed.url) {
            continue;
        }
        if !api.item_ids(account, IdList::All, Some(&feed.remote_id)).await?.is_empty() {
            with_article.insert(feed.remote_id.clone());
        }
    }
    let since = IdList::ReadSince((now - READ_AGE).timestamp());
    let mut unread: HashSet<i64> = api.item_ids(account, IdList::Unread, None).await?.into_iter().collect();
    let starred: HashSet<i64> = api.item_ids(account, IdList::Starred, None).await?.into_iter().collect();
    let mut read: HashSet<i64> = api.item_ids(account, since, None).await?.into_iter().collect();
    for feed in feeds.iter().filter(|feed| feed.own_stream) {
        unread.extend(api.item_ids(account, IdList::Unread, Some(&feed.remote_id)).await?);
        read.extend(api.item_ids(account, since, Some(&feed.remote_id)).await?);
    }

    let stored = queries::remote_articles(store.connection(), account.source_id)?;
    let held: HashSet<i64> = stored.iter().map(|a| a.remote_id).collect();
    // An article that left the unread or the starred list, and is in no list, can be purged.
    let left: HashSet<i64> = stored
        .iter()
        .filter(|a| (!a.is_read && !unread.contains(&a.remote_id)) || (a.is_starred && !starred.contains(&a.remote_id)))
        .filter(|a| ![&unread, &starred, &read].iter().any(|list| list.contains(&a.remote_id)))
        .map(|a| a.remote_id)
        .collect();
    // Read again, because the Local feeds can change while the server answers.
    let (stored_feeds, local) = load_feeds(store.connection(), account.source_id)?;
    let hidden = hidden_feeds(&stored_feeds, &local, &feeds, &with_article);
    let placed = place_feeds(&stored_feeds, &local, &feeds, &hidden);
    let shown: HashSet<&str> =
        feeds.iter().zip(&placed).filter(|(_, p)| p.url.is_some()).map(|(f, _)| f.remote_id.as_str()).collect();
    let mut new: Vec<i64> =
        unread.iter().chain(&starred).chain(&read).copied().filter(|id| !held.contains(id)).collect();
    new.sort_unstable();
    new.dedup();
    new.retain(|id| match dropped.items.get(id) {
        None => true,
        Some(None) => unread.contains(id) || starred.contains(id),
        Some(Some(feed)) => shown.contains(feed.as_str()),
    });
    let wanted: Vec<i64> = new.iter().chain(&left).copied().collect();
    let items = if wanted.is_empty() { Vec::new() } else { api.items(account, &wanted).await? };

    let found: HashSet<i64> = items.iter().map(|item| item.remote_id).collect();
    let purged = stored
        .iter()
        .filter(|a| left.contains(&a.remote_id) && !found.contains(&a.remote_id))
        .map(|a| a.id)
        .collect();
    let oldest = (now - READ_AGE).timestamp();
    let mut new_articles = Vec::new();
    for item in items.into_iter().filter(|item| !held.contains(&item.remote_id)) {
        let (is_read, is_starred) = (!unread.contains(&item.remote_id), starred.contains(&item.remote_id));
        if !shown.contains(item.feed_remote_id.as_str()) {
            dropped.items.insert(item.remote_id, Some(item.feed_remote_id));
        } else if is_read && !is_starred && item.published.is_some_and(|time| time < oldest) {
            dropped.items.insert(item.remote_id, None);
        } else {
            new_articles.push(new_article(item, is_read, is_starred));
        }
    }
    Ok(Server { feeds, with_article, unread, starred, stored, items: new_articles, purged })
}

fn new_article(item: ServerItem, is_read: bool, is_starred: bool) -> NewArticle {
    let body = html_to_display_text(&item.content);
    let article = Article {
        id: 0,
        feed_id: 0,
        guid: item.remote_id.to_string(),
        title: server_title(&item.title),
        link: (!item.link.is_empty()).then_some(item.link),
        body: (!body.is_empty()).then_some(body),
        published_at: item.published.and_then(|time| DateTime::from_timestamp(time, 0)),
        is_read,
        is_starred,
    };
    NewArticle { remote_id: item.remote_id, feed_remote_id: item.feed_remote_id, article }
}

/// A feed of the FreshRSS source as stored.
struct Stored {
    id: i64,
    url: String,
    remote_id: Option<String>,
    title: Option<String>,
}

/// The feeds of the source, and all other feeds, which are the Local ones.
fn load_feeds(conn: &Connection, source_id: i64) -> anyhow::Result<(Vec<Stored>, Vec<LocalFeed>)> {
    let mut remote_ids = queries::feed_remote_ids(conn, source_id)?;
    let (mut stored, mut local) = (Vec::new(), Vec::new());
    for feed in queries::get_feeds(conn)? {
        if feed.source_id == source_id {
            let remote_id = remote_ids.remove(&feed.id);
            stored.push(Stored { id: feed.id, url: feed.url, remote_id, title: feed.title });
        } else {
            local.push(LocalFeed { url: feed.url, title: feed.title });
        }
    }
    Ok((stored, local))
}

/// Where a listed feed goes.
struct Placed<'a> {
    /// The index of its stored feed.
    matched: Option<usize>,
    /// The URL that it takes, or `None` when it does not show.
    url: Option<&'a str>,
}

/// The listed feeds with no stored feed that a Local feed matches, by their server ids.
fn matched_new_feeds<'a>(stored: &[Stored], local: &[LocalFeed], feeds: &'a [ServerFeed]) -> HashSet<&'a str> {
    let matches = match_feeds(stored, feeds);
    moves::candidates(local, feeds.iter().zip(matches).filter(|(_, m)| m.is_none()).map(|(feed, _)| feed))
}

/// The new feeds that the source does not store:
/// a Local feed matches them, and the sync found no article of them.
fn hidden_feeds<'a>(
    stored: &[Stored],
    local: &[LocalFeed],
    feeds: &'a [ServerFeed],
    with_article: &HashSet<String>,
) -> HashSet<&'a str> {
    let mut hidden = matched_new_feeds(stored, local, feeds);
    hidden.retain(|&id| !with_article.contains(id));
    hidden
}

/// The place of each listed feed, so that no two feeds have the same URL.
/// A `hidden` feed has no place, and keeps no URL from another feed.
fn place_feeds<'a>(
    stored: &'a [Stored],
    local: &'a [LocalFeed],
    feeds: &'a [ServerFeed],
    hidden: &HashSet<&str>,
) -> Vec<Placed<'a>> {
    let local: HashSet<&str> = local.iter().map(|feed| feed.url.as_str()).collect();
    let matches = match_feeds(stored, feeds);
    let mut urls: Vec<Option<&str>> =
        feeds.iter().zip(&matches).map(|(feed, m)| m.map(|_| feed.url.as_str())).collect();
    // A kept feed whose new URL is taken keeps its old URL, which can be the new URL of another one.
    let blocked = |urls: &[Option<&str>]| {
        (0..urls.len()).find_map(|l| {
            let old = stored[matches[l]?].url.as_str();
            let url = urls[l]?;
            let taken = local.contains(url)
                || (0..urls.len()).any(|other| {
                    other != l
                        && urls[other] == Some(url)
                        && (other < l || matches[other].is_some_and(|s| stored[s].url == url))
                });
            (url != old && taken).then_some((l, old))
        })
    };
    while let Some((l, old)) = blocked(&urls) {
        urls[l] = Some(old);
    }
    let mut used: HashSet<&str> = local.iter().copied().chain(urls.iter().flatten().copied()).collect();
    for (l, feed) in feeds.iter().enumerate() {
        // A new feed whose URL is taken does not show.
        if matches[l].is_none() && !hidden.contains(feed.remote_id.as_str()) && used.insert(&feed.url) {
            urls[l] = Some(&feed.url);
        }
    }
    matches.into_iter().zip(urls).map(|(matched, url)| Placed { matched, url }).collect()
}

/// Whether a stored feed is a listed feed.
type Rule<'a> = &'a dyn Fn(&Stored, &ServerFeed) -> bool;

/// The stored feed of each listed feed, one to one, by the first rule that finds one.
fn match_feeds(stored: &[Stored], feeds: &[ServerFeed]) -> Vec<Option<usize>> {
    let same_url = |s: &Stored, f: &ServerFeed| s.url == f.url;
    let same_id = |s: &Stored, f: &ServerFeed| s.remote_id.as_deref() == Some(f.remote_id.as_str());
    let same_id_and_title =
        |s: &Stored, f: &ServerFeed| same_id(s, f) && s.title.as_deref() == Some(f.title.as_str());
    let rules: [Rule; 3] = [&same_id_and_title, &same_url, &same_id];

    let mut matches = vec![None; feeds.len()];
    let mut taken = vec![false; stored.len()];
    for rule in rules {
        for (l, feed) in feeds.iter().enumerate() {
            if matches[l].is_none()
                && let Some(s) = (0..stored.len()).find(|&s| !taken[s] && rule(&stored[s], feed))
            {
                matches[l] = Some(s);
                taken[s] = true;
            }
        }
    }
    matches
}

/// The title of a server article or feed.
/// The server sends `&`, `<` and `>` of a title as wide look-alikes.
/// They come back after the tags go, so that a `<` is not read as a tag.
fn server_title(title: &str) -> Option<String> {
    let title = title_to_plain_text(title).replace('\u{ff06}', "&").replace('\u{ff1c}', "<").replace('\u{ff1e}', ">");
    (!title.is_empty()).then_some(title)
}

fn write(conn: &Connection, source_id: i64, server: &Server) -> anyhow::Result<Option<Synced>> {
    if queries::get_freshrss_account(conn)?.is_none_or(|account| account.source_id != source_id) {
        return Ok(None);
    }
    // New rows take ids above each id that this write deletes,
    // so that no id of the open list means another feed or article.
    let mut next_feed = queries::next_id(conn, "feeds")?;
    let mut next_article = queries::next_id(conn, "articles")?;
    let written = queries::total_changes(conn)?;

    let feed_ids = write_feeds(conn, source_id, server, &mut next_feed)?;

    for article in &server.stored {
        let (read, starred) =
            (!server.unread.contains(&article.remote_id), server.starred.contains(&article.remote_id));
        if !server.purged.contains(&article.id) {
            queries::set_server_state(conn, article.id, read, starred)?;
        }
    }
    for &id in &server.purged {
        queries::drop_server_copy(conn, id)?;
    }

    for new in &server.items {
        let Some(&feed_id) = feed_ids.get(new.feed_remote_id.as_str()) else { continue };
        let article = Article { id: next_article, feed_id, ..new.article.clone() };
        queries::insert_remote_article(conn, &article, new.remote_id)?;
        next_article += 1;
    }

    let feeds = queries::get_feeds(conn)?.into_iter().filter(|f| f.source_id == source_id).collect();
    let changed = queries::total_changes(conn)? != written;
    Ok(Some(Synced { feeds, changed }))
}

/// Make the feeds and folders of the source follow the server list.
/// Returns the feed id of each listed feed that the source now has, by server id.
fn write_feeds<'a>(
    conn: &Connection,
    source_id: i64,
    server: &'a Server,
    next_feed: &mut i64,
) -> anyhow::Result<HashMap<&'a str, i64>> {
    let feeds = server.feeds.as_slice();
    let (stored, local) = load_feeds(conn, source_id)?;
    let hidden = hidden_feeds(&stored, &local, feeds, &server.with_article);
    let placed = place_feeds(&stored, &local, feeds, &hidden);
    // The deletes go first, because a kept or a new feed can take the URL of a deleted one.
    for (s, feed) in stored.iter().enumerate() {
        if !placed.iter().any(|p| p.matched == Some(s)) {
            queries::delete_feed(conn, feed.id)?;
        }
    }
    // Feeds can trade URLs, so each feed that moves first gets a URL of its own.
    for p in &placed {
        if let (Some(s), Some(url)) = (p.matched, p.url)
            && url != stored[s].url
        {
            queries::set_feed_url(conn, stored[s].id, &format!("moving:{}", stored[s].id))?;
        }
    }

    let mut folders: HashMap<String, i64> = queries::get_folders(conn)?
        .into_iter()
        .filter(|folder| folder.source_id == source_id)
        .map(|folder| (folder.name, folder.id))
        .collect();
    let mut used_folders = HashSet::new();
    let mut feed_ids = HashMap::new();
    for (feed, p) in feeds.iter().zip(&placed) {
        let Some(url) = p.url else { continue };
        let folder_id = match feed.category.as_deref() {
            Some(name) if !name.is_empty() && name != NO_FOLDER => Some(match folders.get(name) {
                Some(&id) => id,
                None => {
                    let id = queries::insert_folder_in_source(conn, name, source_id)?;
                    folders.insert(name.to_string(), id);
                    id
                }
            }),
            _ => None,
        };
        used_folders.extend(folder_id);
        let site_url = url::Url::parse(&feed.site_url)
            .is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
            .then_some(feed.site_url.as_str());
        let title = (!feed.title.is_empty()).then_some(feed.title.as_str());
        let values = RemoteFeed { url, title, site_url, folder_id, remote_id: &feed.remote_id };
        let feed_id = match p.matched {
            Some(s) => {
                queries::update_remote_feed(conn, stored[s].id, &values)?;
                stored[s].id
            }
            None => {
                let id = *next_feed;
                queries::insert_remote_feed(conn, id, source_id, &values)?;
                *next_feed += 1;
                id
            }
        };
        feed_ids.insert(feed.remote_id.as_str(), feed_id);
    }
    for folder in queries::get_folders(conn)? {
        if folder.source_id == source_id && !used_folders.contains(&folder.id) {
            queries::delete_folder(conn, folder.id)?;
        }
    }
    Ok(feed_ids)
}

#[cfg(test)]
pub(crate) mod fake {
    use std::sync::Mutex;

    use super::*;

    /// A call name, and what runs inside it.
    type During = (&'static str, Box<dyn FnOnce() + Send>);

    /// What a fake server holds, and what it got.
    #[derive(Default)]
    pub(crate) struct Fake {
        pub feeds: Vec<ServerFeed>,
        pub unread: Vec<i64>,
        pub starred: Vec<i64>,
        /// The ids that the read list gives.
        pub read: Vec<i64>,
        pub items: Vec<ServerItem>,
        /// The call that fails, and how.
        pub fail: Option<(&'static str, FreshRssError)>,
        /// Runs once, inside the first call with this name.
        pub during: Option<During>,
        /// The name of each call.
        pub calls: Vec<&'static str>,
        /// Each accepted change.
        pub edits: Vec<(Mark, Vec<i64>)>,
        /// The ids of each request for items.
        pub asked: Vec<Vec<i64>>,
        /// The time of each request for the read list.
        pub since: Vec<i64>,
    }

    impl Fake {
        /// The ids of `list` in one feed, or in the reading list, which has no feed with its own stream.
        fn stream(&self, list: &[i64], feed: Option<&str>) -> Vec<i64> {
            let shows = |id: &i64| {
                let of = self.items.iter().find(|i| i.remote_id == *id).map(|i| i.feed_remote_id.as_str());
                match feed {
                    Some(feed) => of == Some(feed),
                    None => !self.feeds.iter().any(|f| f.own_stream && Some(f.remote_id.as_str()) == of),
                }
            };
            list.iter().copied().filter(shows).collect()
        }
    }

    #[derive(Default)]
    pub(crate) struct FakeApi(pub Mutex<Fake>);

    impl FakeApi {
        pub fn with(change: impl FnOnce(&mut Fake)) -> Self {
            let api = Self::default();
            api.set(change);
            api
        }

        pub fn set(&self, change: impl FnOnce(&mut Fake)) {
            change(&mut self.0.lock().unwrap());
        }

        pub fn calls(&self) -> Vec<&'static str> {
            self.0.lock().unwrap().calls.clone()
        }

        pub fn edits(&self) -> Vec<(Mark, Vec<i64>)> {
            self.0.lock().unwrap().edits.clone()
        }

        fn call<T>(&self, name: &'static str, answer: impl FnOnce(&mut Fake) -> T) -> Result<T, FreshRssError> {
            let mut fake = self.0.lock().unwrap();
            fake.calls.push(name);
            if let Some((_, run)) = fake.during.take_if(|(at, _)| *at == name) {
                run();
            }
            match fake.fail {
                Some((at, error)) if at == name => Err(error),
                _ => Ok(answer(&mut fake)),
            }
        }
    }

    impl FreshRssApi for FakeApi {
        async fn sign_in(&self, _: &str, _: &str, _: &str) -> Result<String, FreshRssError> {
            self.call("sign_in", |_| "t".into())
        }

        async fn edit_token(&self, _: &FreshRssAccount) -> Result<String, FreshRssError> {
            self.call("token", |_| "tok".into())
        }

        async fn feeds(&self, _: &FreshRssAccount) -> Result<Vec<ServerFeed>, FreshRssError> {
            self.call("feeds", |f| f.feeds.clone())
        }

        async fn item_ids(
            &self,
            _: &FreshRssAccount,
            list: IdList,
            feed: Option<&str>,
        ) -> Result<Vec<i64>, FreshRssError> {
            match list {
                IdList::Unread => self.call("unread", |f| f.stream(&f.unread, feed)),
                IdList::Starred => self.call("starred", |f| f.starred.clone()),
                IdList::All => self.call("all", |f| {
                    f.items.iter().filter(|i| Some(i.feed_remote_id.as_str()) == feed).map(|i| i.remote_id).collect()
                }),
                IdList::ReadSince(since) => self.call("read", |f| {
                    f.since.push(since);
                    f.stream(&f.read, feed)
                }),
            }
        }

        async fn items(&self, _: &FreshRssAccount, ids: &[i64]) -> Result<Vec<ServerItem>, FreshRssError> {
            self.call("items", |f| {
                let mut asked = ids.to_vec();
                asked.sort_unstable();
                f.asked.push(asked);
                f.items.iter().filter(|i| ids.contains(&i.remote_id)).cloned().collect()
            })
        }

        async fn edit_tag(&self, _: &FreshRssAccount, _: &str, ids: &[i64], mark: Mark) -> Result<(), FreshRssError> {
            self.call("edit", |f| f.edits.push((mark, ids.to_vec())))
        }
    }

    pub(crate) fn feed(number: u32, url: &str, title: &str, category: &str) -> ServerFeed {
        ServerFeed {
            remote_id: format!("feed/{number}"),
            url: url.into(),
            title: title.into(),
            site_url: String::new(),
            category: Some(category.into()),
            own_stream: false,
        }
    }

    pub(crate) fn item(id: i64, feed: u32, title: &str) -> ServerItem {
        ServerItem {
            remote_id: id,
            feed_remote_id: format!("feed/{feed}"),
            title: title.into(),
            link: format!("https://a.example/{id}"),
            published: Some(Utc::now().timestamp() - 60),
            content: format!("<p>Body {id}</p>"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::*;
    use super::*;
    use crate::store::FeedMetaUpdate;

    fn store() -> SqliteStore {
        let store = SqliteStore::open_in_memory().unwrap();
        store.add_freshrss_account("https://rss.example.com", "u", "t").unwrap();
        store
    }

    async fn run(store: &SqliteStore, api: &FakeApi) -> anyhow::Result<Option<Synced>> {
        sync(store, api, &mut Dropped::default(), Utc::now()).await
    }

    /// The ids that each request for items asked for, over `syncs` syncs of one run of the app.
    async fn asked(store: &SqliteStore, api: &FakeApi, dropped: &mut Dropped, syncs: usize) -> Vec<Vec<i64>> {
        api.set(|f| f.asked.clear());
        for _ in 0..syncs {
            sync(store, api, dropped, Utc::now()).await.unwrap();
        }
        api.0.lock().unwrap().asked.clone()
    }

    async fn ok(store: &SqliteStore, api: &FakeApi) {
        run(store, api).await.unwrap().expect("an account");
    }

    async fn changed(store: &SqliteStore, api: &FakeApi) -> bool {
        run(store, api).await.unwrap().expect("an account").changed
    }

    fn cause(result: anyhow::Result<Option<Synced>>) -> FreshRssError {
        *result.unwrap_err().downcast_ref::<FreshRssError>().expect("a FreshRSS cause")
    }

    /// The articles of the FreshRSS source, by server id.
    fn articles(store: &SqliteStore) -> HashMap<String, Article> {
        let source = store.get_freshrss_account().unwrap().unwrap().source_id;
        store.get_articles_for_source(source).unwrap().into_iter().map(|a| (a.guid.clone(), a)).collect()
    }

    fn article(store: &SqliteStore, id: i64) -> Article {
        articles(store).remove(&id.to_string()).unwrap_or_else(|| panic!("no article {id}"))
    }

    /// The FreshRSS feeds, as the title, URL and folder name.
    fn feeds(store: &SqliteStore) -> Vec<(String, String, String)> {
        let folders: HashMap<i64, String> = store.get_folders().unwrap().into_iter().map(|f| (f.id, f.name)).collect();
        let source = store.get_freshrss_account().unwrap().unwrap().source_id;
        let mut feeds: Vec<_> = store
            .get_feeds()
            .unwrap()
            .into_iter()
            .filter(|f| f.source_id == source)
            .map(|f| {
                let folder = f.folder_id.map(|id| folders[&id].clone()).unwrap_or_default();
                (f.title.unwrap_or_default(), f.url, folder)
            })
            .collect();
        feeds.sort();
        feeds
    }

    fn triple(title: &str, url: &str, folder: &str) -> (String, String, String) {
        (title.into(), url.into(), folder.into())
    }

    fn feed_id(store: &SqliteStore, url: &str) -> i64 {
        store.get_feeds().unwrap().into_iter().find(|f| f.url == url).unwrap_or_else(|| panic!("no feed {url}")).id
    }

    /// The server ids of the articles of a feed.
    fn guids(store: &SqliteStore, url: &str) -> Vec<String> {
        let mut guids: Vec<String> =
            store.get_articles_for_feed(feed_id(store, url)).unwrap().into_iter().map(|a| a.guid).collect();
        guids.sort();
        guids
    }

    const A: &str = "https://a.example/feed";
    const B: &str = "https://b.example/feed";

    /// Two feeds with one unread article each: 1 in A, and 2 in B.
    fn two_feeds() -> FakeApi {
        FakeApi::with(|f| {
            f.feeds = vec![feed(1, A, "A", "News"), feed(2, B, "B", "Uncategorized")];
            f.unread = vec![1, 2];
            f.items = vec![item(1, 1, "One"), item(2, 2, "Two")];
        })
    }

    #[tokio::test]
    async fn a_first_sync_brings_feeds_folders_and_articles() {
        let store = store();
        let old = Utc::now().timestamp() - 31 * 24 * 3600;
        let api = two_feeds();
        api.set(|f| {
            f.starred = vec![3, 5];
            f.read = vec![3, 4, 6, 7];
            f.items.extend([item(3, 1, "Starred"), item(4, 1, "Read"), item(5, 2, "Old starred")]);
            f.items.extend([item(6, 1, "Old read"), item(7, 9, "No such feed")]);
            f.items[4].published = Some(old);
            f.items[5].published = Some(old);
            f.items[3].link = String::new();
        });

        ok(&store, &api).await;

        assert_eq!(feeds(&store), [triple("A", A, "News"), triple("B", B, "")]);
        let names: Vec<_> = store.get_folders().unwrap().into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["News"]);
        let stored = articles(&store);
        let mut ids: Vec<&str> = stored.keys().map(String::as_str).collect();
        ids.sort();
        assert_eq!(ids, ["1", "2", "3", "4", "5"]);
        let state = |id: &str| (stored[id].is_read, stored[id].is_starred);
        assert_eq!(state("1"), (false, false));
        assert_eq!(state("3"), (true, true));
        assert_eq!(state("4"), (true, false));
        assert_eq!(state("5"), (true, true));
        assert_eq!(stored["4"].link, None);
        assert_eq!(stored["1"].link.as_deref(), Some("https://a.example/1"));
        assert_eq!(stored["1"].body.as_deref(), Some("Body 1"));
        assert!(stored["1"].published_at.is_some());
        assert_eq!(api.calls(), ["feeds", "unread", "starred", "read", "items"]);
    }

    #[tokio::test]
    async fn a_title_gets_its_three_wide_characters_back_after_the_tags_go() {
        let store = store();
        let api = FakeApi::with(|f| {
            f.feeds = vec![feed(1, "https://a.example/?x=1&y=2", "R\u{ff06}D \u{ff0f} \u{ff1c}b\u{ff1e}", "Q&A")];
            f.unread = vec![1];
            f.items = vec![item(1, 1, "\u{ff1c}b\u{ff1e} \u{ff06}amp; \u{ff0f}")];
            f.items[0].link = "https://a.example/?a=1&b=2".into();
        });

        ok(&store, &api).await;

        assert_eq!(feeds(&store), [triple("R&D \u{ff0f} <b>", "https://a.example/?x=1&y=2", "Q&A")]);
        assert_eq!(article(&store, 1).title.as_deref(), Some("<b> &amp; \u{ff0f}"));
        assert_eq!(article(&store, 1).link.as_deref(), Some("https://a.example/?a=1&b=2"));
    }

    #[tokio::test]
    async fn an_empty_html_url_keeps_the_stored_site_link() {
        let store = store();
        let api = two_feeds();
        api.set(|f| f.feeds[0].site_url = "https://a.example/".into());
        let sites = |feeds: Vec<Feed>| -> Vec<(String, Option<String>)> {
            feeds.into_iter().map(|f| (f.url, f.site_url)).collect()
        };
        let stored = sites(run(&store, &api).await.unwrap().unwrap().feeds);
        assert_eq!(stored, [(A.into(), Some("https://a.example/".into())), (B.into(), None)]);

        for site in ["", "javascript:alert(1)"] {
            api.set(|f| f.feeds[0].site_url = site.into());
            assert_eq!(sites(run(&store, &api).await.unwrap().unwrap().feeds), stored, "{site:?}");
        }
    }

    #[tokio::test]
    async fn a_stored_article_takes_the_state_of_the_server_and_not_its_text() {
        let store = store();
        let api = two_feeds();
        api.set(|f| {
            f.items[0].published = Some(0);
            f.starred = vec![2];
        });
        ok(&store, &api).await;

        api.set(|f| {
            f.unread = vec![];
            f.starred = vec![1];
            f.items[0].title = "Changed".into();
            f.items[0].content = "<p>Changed</p>".into();
        });
        ok(&store, &api).await;

        let one = article(&store, 1);
        assert_eq!((one.is_read, one.is_starred), (true, true));
        assert_eq!((one.title.as_deref(), one.body.as_deref()), (Some("One"), Some("Body 1")));
        let two = article(&store, 2);
        assert_eq!((two.is_read, two.is_starred), (true, false));

        api.set(|f| f.unread = vec![1]);
        ok(&store, &api).await;
        assert!(!article(&store, 1).is_read);
    }

    #[tokio::test]
    async fn a_mark_that_the_user_makes_while_the_sync_reads_wins() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("r2s2.db");
        let store = SqliteStore::open(&path).unwrap();
        store.add_freshrss_account("https://rss.example.com", "u", "t").unwrap();
        let api = two_feeds();
        ok(&store, &api).await;
        let id = article(&store, 1).id;

        api.set(|f| {
            f.during = Some(("read", Box::new(move || SqliteStore::open(&path).unwrap().mark_read(id).unwrap())));
        });
        assert!(!changed(&store, &api).await, "the pending mark keeps its state");

        assert!(article(&store, 1).is_read);
        assert_eq!(api.edits(), []);
    }

    #[tokio::test]
    async fn pending_marks_go_out_grouped_by_change_and_are_then_cleared() {
        let store = store();
        let api = two_feeds();
        ok(&store, &api).await;
        let (one, two) = (article(&store, 1).id, article(&store, 2).id);
        store.mark_read(one).unwrap();
        store.mark_read(two).unwrap();
        store.set_starred(two, true).unwrap();
        assert_eq!(api.edits(), [], "a mark waits for the next sync");

        api.set(|f| {
            f.unread = vec![];
            f.starred = vec![2];
        });
        ok(&store, &api).await;
        assert_eq!(api.edits(), [(Mark::Read(true), vec![1, 2]), (Mark::Starred(true), vec![2])]);

        store.mark_unread(one).unwrap();
        store.set_starred(two, false).unwrap();
        api.set(|f| {
            f.edits.clear();
            f.unread = vec![1];
            f.starred = vec![];
        });
        ok(&store, &api).await;
        assert_eq!(api.edits(), [(Mark::Read(false), vec![1]), (Mark::Starred(false), vec![2])]);

        api.set(|f| f.edits.clear());
        ok(&store, &api).await;
        assert_eq!(api.edits(), []);
    }

    #[tokio::test]
    async fn a_mark_stays_pending_after_a_failed_send_and_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("r2s2.db");
        let store = SqliteStore::open(&path).unwrap();
        store.add_freshrss_account("https://rss.example.com", "u", "t").unwrap();
        let api = two_feeds();
        ok(&store, &api).await;
        store.mark_read(article(&store, 1).id).unwrap();

        for fail in [("token", FreshRssError::Unreachable), ("edit", FreshRssError::NotFreshRss)] {
            api.set(|f| f.fail = Some(fail));
            assert_eq!(cause(run(&store, &api).await), fail.1);
            assert!(article(&store, 1).is_read);
        }
        drop(store);

        let store = SqliteStore::open(&path).unwrap();
        api.set(|f| {
            f.fail = None;
            f.unread = vec![2];
        });
        ok(&store, &api).await;

        assert_eq!(api.edits(), [(Mark::Read(true), vec![1])]);
        assert!(article(&store, 1).is_read);
    }

    #[tokio::test]
    async fn a_mark_that_changes_during_its_send_stays_pending() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("r2s2.db");
        let store = SqliteStore::open(&path).unwrap();
        store.add_freshrss_account("https://rss.example.com", "u", "t").unwrap();
        let api = two_feeds();
        ok(&store, &api).await;
        let id = article(&store, 1).id;
        store.mark_read(id).unwrap();

        // The server takes "read" after the user marked the article unread again.
        api.set(|f| {
            f.during = Some(("edit", Box::new(move || SqliteStore::open(&path).unwrap().mark_unread(id).unwrap())));
            f.unread = vec![2];
        });
        ok(&store, &api).await;
        assert!(!article(&store, 1).is_read);

        ok(&store, &api).await;
        assert_eq!(api.edits()[1], (Mark::Read(false), vec![1]));
    }

    #[tokio::test]
    async fn a_purged_article_stays_and_loses_its_mark() {
        let store = store();
        let api = two_feeds();
        api.set(|f| f.starred = vec![2]);
        ok(&store, &api).await;
        // The server no longer has either article.
        let id = article(&store, 2).id;
        api.set(|f| {
            f.unread = vec![];
            f.starred = vec![];
            f.items.clear();
        });
        ok(&store, &api).await;

        let two = article(&store, 2);
        assert_eq!((two.is_read, two.is_starred), (false, true));
        store.mark_read(id).unwrap();
        store.set_starred(id, false).unwrap();
        api.set(|f| f.edits.clear());
        ok(&store, &api).await;
        assert_eq!(api.edits(), [], "an article with no server copy gets no mark");
    }

    #[tokio::test]
    async fn a_mark_made_on_an_article_while_the_sync_finds_it_purged_is_dropped() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("r2s2.db");
        let store = SqliteStore::open(&path).unwrap();
        store.add_freshrss_account("https://rss.example.com", "u", "t").unwrap();
        let api = two_feeds();
        ok(&store, &api).await;
        let id = article(&store, 1).id;

        api.set(|f| {
            f.unread = vec![2];
            f.items.remove(0);
            f.during =
                Some(("items", Box::new(move || SqliteStore::open(&path).unwrap().set_starred(id, true).unwrap())));
        });
        ok(&store, &api).await;
        ok(&store, &api).await;

        assert!(article(&store, 1).is_starred);
        assert_eq!(api.edits(), []);
    }

    #[tokio::test]
    async fn a_purged_article_that_comes_back_gets_its_server_copy_again() {
        let store = store();
        let api = two_feeds();
        ok(&store, &api).await;
        let items = api.0.lock().unwrap().items.clone();
        api.set(|f| {
            f.unread = vec![];
            f.items.clear();
        });
        ok(&store, &api).await;

        api.set(|f| {
            f.unread = vec![1, 2];
            f.items = items;
        });
        ok(&store, &api).await;

        assert_eq!(articles(&store).len(), 2);
        store.mark_read(article(&store, 1).id).unwrap();
        api.set(|f| f.unread = vec![2]);
        ok(&store, &api).await;
        assert_eq!(api.edits(), [(Mark::Read(true), vec![1])]);
    }

    #[tokio::test]
    async fn a_failed_answer_writes_nothing() {
        let store = store();
        let api = two_feeds();
        ok(&store, &api).await;
        let before = (feeds(&store), articles(&store));

        api.set(|f| {
            f.feeds = vec![feed(2, B, "Renamed", "Other")];
            f.unread = vec![3];
            f.items.push(item(3, 2, "Three"));
        });
        store.insert_feed("https://c.example/feed", None).unwrap();
        api.set(|f| f.feeds.push(feed(3, "http://c.example/feed", "C", "Other")));
        for call in ["feeds", "all", "unread", "starred", "read", "items"] {
            api.set(|f| f.fail = Some((call, FreshRssError::ServerStatus(500))));
            assert_eq!(cause(run(&store, &api).await), FreshRssError::ServerStatus(500), "{call}");
            assert_eq!((feeds(&store), articles(&store)), before, "{call}");
        }
    }

    #[tokio::test]
    async fn an_unsubscribed_feed_goes_with_its_starred_articles_and_folders_follow() {
        let store = store();
        let api = two_feeds();
        api.set(|f| f.starred = vec![1]);
        ok(&store, &api).await;

        api.set(|f| f.feeds = vec![feed(2, B, "B", "Tech")]);
        ok(&store, &api).await;

        assert_eq!(feeds(&store), [triple("B", B, "Tech")]);
        let names: Vec<_> = store.get_folders().unwrap().into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["Tech"]);
        let ids: Vec<String> = articles(&store).into_keys().collect();
        assert_eq!(ids, ["2"]);
        assert!(store.get_starred_articles(&[]).unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_empty_list_fails_only_while_the_source_has_feeds() {
        let store = store();
        store.insert_feed("https://local.example/feed", None).unwrap();
        let api = FakeApi::default();
        ok(&store, &api).await;

        let listed = two_feeds();
        ok(&store, &listed).await;
        let before = (feeds(&store), articles(&store));

        assert_eq!(cause(run(&store, &api).await), FreshRssError::EmptyFeedList);
        assert_eq!((feeds(&store), articles(&store)), before);
    }

    #[test]
    fn mark_batches_group_by_change_and_hold_one_request_each() {
        let mut marks: Vec<(Mark, i64, i64)> = (1..=101).map(|id| (Mark::Read(true), id, id + 1000)).collect();
        marks.push((Mark::Starred(false), 7, 1007));

        let batches: Vec<MarkBatch> = mark_batches(&marks).collect();

        let sizes: Vec<_> = batches.iter().map(|b| (b.mark, b.article_ids.len(), b.remote_ids.len())).collect();
        assert_eq!(sizes, [(Mark::Read(true), 100, 100), (Mark::Read(true), 1, 1), (Mark::Starred(false), 1, 1)]);
        assert_eq!((batches[1].article_ids[0], batches[1].remote_ids[0]), (101, 1101));
    }

    #[tokio::test]
    async fn with_no_account_a_sync_asks_nothing() {
        let store = SqliteStore::open_in_memory().unwrap();
        let api = two_feeds();
        assert!(run(&store, &api).await.unwrap().is_none());
        assert_eq!(api.calls(), Vec::<&str>::new());
    }

    #[tokio::test]
    async fn the_results_for_a_removed_account_are_dropped() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("r2s2.db");
        let store = SqliteStore::open(&path).unwrap();
        let source = store.add_freshrss_account("https://rss.example.com", "u", "t").unwrap();
        let api = two_feeds();
        api.set(|f| {
            f.during = Some((
                "items",
                Box::new(move || SqliteStore::open(&path).unwrap().delete_source(source).unwrap()),
            ));
        });

        assert!(run(&store, &api).await.unwrap().is_none());

        assert!(store.get_feeds().unwrap().is_empty());
        assert!(store.get_folders().unwrap().is_empty());
    }

    /// A name, and what changes on the server.
    type Change = (&'static str, fn(&mut Fake));

    #[tokio::test]
    async fn a_sync_reports_a_change_only_when_it_wrote_one() {
        let store = store();
        let api = two_feeds();
        api.set(|f| f.feeds[0].site_url = "https://a.example/".into());
        assert!(changed(&store, &api).await, "the first sync");
        assert!(!changed(&store, &api).await, "the same answer");

        let changes: [Change; 6] = [
            ("a state", |f| f.starred = vec![1]),
            ("a feed title", |f| f.feeds[0].title = "New".into()),
            ("a folder", |f| f.feeds[1].category = Some("Tech".into())),
            ("a new article", |f| {
                f.unread.push(3);
                f.items.push(item(3, 1, "Three"));
            }),
            ("a purged article", |f| {
                f.unread.retain(|&id| id != 2);
                f.items.retain(|i| i.remote_id != 2);
            }),
            ("a feed that goes", |f| f.feeds.truncate(1)),
        ];
        for (name, change) in changes {
            api.set(change);
            assert!(changed(&store, &api).await, "{name}");
            assert!(!changed(&store, &api).await, "after {name}");
        }
    }

    #[tokio::test]
    async fn an_article_that_is_still_in_a_list_is_not_asked_for() {
        let (store, api) = (store(), two_feeds());
        api.set(|f| f.starred = vec![2]);
        ok(&store, &api).await;
        // Article 1 is read now, and article 2 has no star now.
        api.set(|f| {
            f.unread = vec![2];
            f.read = vec![1];
            f.starred.clear();
        });

        assert_eq!(asked(&store, &api, &mut Dropped::default(), 1).await, Vec::<Vec<i64>>::new());

        assert!(article(&store, 1).is_read);
        assert!(!article(&store, 2).is_starred);
        assert_eq!(queries::remote_articles(store.connection(), 2).unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_feed_that_shows_only_in_its_feed_syncs_like_the_others() {
        let store = store();
        let api = two_feeds();
        api.set(|f| {
            f.feeds[0].own_stream = true;
            f.unread = vec![1, 2];
            f.read = vec![3];
            f.items.push(item(3, 1, "Three"));
        });

        ok(&store, &api).await;
        ok(&store, &api).await;

        assert_eq!(guids(&store, A), ["1", "3"]);
        assert!(!article(&store, 1).is_read);
        assert!(article(&store, 3).is_read);
    }

    #[tokio::test]
    async fn an_earlier_feed_does_not_take_the_url_of_a_later_one_that_stays() {
        let store = store();
        let api = two_feeds();
        ok(&store, &api).await;
        api.set(|f| f.feeds[0].url = B.into());

        ok(&store, &api).await;

        assert_eq!(feeds(&store), [triple("A", A, "News"), triple("B", B, "")]);
    }

    #[tokio::test]
    async fn a_new_feed_does_not_take_a_url_that_is_taken() {
        let store = store();
        let local = store.insert_feed(C, None).unwrap();
        let api = two_feeds();
        ok(&store, &api).await;
        // A wants a Local URL, a new feed wants the URL that A keeps, and two new feeds want one URL.
        api.set(|f| {
            f.feeds[0].url = C.into();
            f.feeds.push(feed(3, A, "Three", "News"));
            f.feeds.push(feed(4, "https://d.example/feed", "Four", "News"));
            f.feeds.push(feed(5, "https://d.example/feed", "Five", "News"));
        });

        ok(&store, &api).await;

        let titles: Vec<String> = feeds(&store).into_iter().map(|(title, ..)| title).collect();
        assert_eq!(titles, ["A", "B", "Four"]);
        assert_eq!(feed_id(&store, C), local);
    }

    #[tokio::test]
    async fn the_results_for_a_replaced_account_are_dropped() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("r2s2.db");
        let store = SqliteStore::open(&path).unwrap();
        let source = store.add_freshrss_account("https://rss.example.com", "u", "t").unwrap();
        let api = two_feeds();
        api.set(|f| {
            f.during = Some((
                "items",
                Box::new(move || {
                    let store = SqliteStore::open(&path).unwrap();
                    store.delete_source(source).unwrap();
                    let other = store.add_freshrss_account("https://other.example.com", "u", "t").unwrap();
                    assert_ne!(other, source);
                }),
            ));
        });

        assert!(run(&store, &api).await.unwrap().is_none());

        assert!(store.get_feeds().unwrap().is_empty());
        assert!(store.get_folders().unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_empty_server_title_is_stored_as_no_title() {
        let store = store();
        let api = two_feeds();
        api.set(|f| f.feeds[0].title = String::new());

        ok(&store, &api).await;

        let id = feed_id(&store, A);
        let feed = store.get_feeds().unwrap().into_iter().find(|f| f.id == id).unwrap();
        assert_eq!(feed.title, None);
    }

    /// Feed A with article 1 and feed B with article 2, then the server list that `change` leaves.
    async fn after(change: impl FnOnce(&mut Vec<ServerFeed>), titles: [&str; 2]) -> SqliteStore {
        let store = store();
        let api = two_feeds();
        api.set(|f| {
            f.feeds[0].title = titles[0].into();
            f.feeds[1].title = titles[1].into();
        });
        ok(&store, &api).await;
        api.set(|f| change(&mut f.feeds));
        ok(&store, &api).await;
        store
    }

    const C: &str = "https://c.example/feed";

    #[tokio::test]
    async fn a_renamed_feed_and_a_changed_url_keep_the_articles() {
        let store = after(|f| f[0].title = "New name".into(), ["A", "B"]).await;
        assert_eq!(guids(&store, A), ["1"]);
        assert_eq!(feeds(&store)[1], triple("New name", A, "News"));

        let store = after(|f| f[0].url = C.into(), ["A", "B"]).await;
        assert_eq!(guids(&store, C), ["1"]);
    }

    #[tokio::test]
    async fn a_feed_that_takes_the_url_of_a_dropped_feed_keeps_its_articles() {
        // The server dropped feed 2, and feed 1 moved to its URL.
        let take = |f: &mut Vec<ServerFeed>| {
            f.truncate(1);
            f[0].url = B.into();
        };
        for title in ["A", "R\u{ff06}D"] {
            let store = after(take, [title, "B"]).await;
            assert_eq!(guids(&store, B), ["1"], "{title}");
            assert_eq!(feeds(&store).len(), 1);
            assert_eq!(articles(&store).len(), 1);
        }
    }

    #[tokio::test]
    async fn a_renamed_feed_that_moves_to_the_url_of_a_dropped_feed_takes_its_articles() {
        // The server dropped feed 2, and feed 1 moved to its URL with a new title.
        let take = |f: &mut Vec<ServerFeed>| {
            f.truncate(1);
            f[0].url = B.into();
            f[0].title = "New name".into();
        };

        let store = after(take, ["A", "B"]).await;

        assert_eq!(feeds(&store), [triple("New name", B, "News")]);
        assert_eq!(guids(&store, B), ["2"], "the row of feed 2 stays, and the row of feed 1 goes");
        assert_eq!(articles(&store).len(), 1);
    }

    #[tokio::test]
    async fn a_renumbered_list_keeps_the_articles_with_their_urls() {
        let store = after(
            |f| {
                f[0].remote_id = "feed/2".into();
                f[1].remote_id = "feed/1".into();
            },
            ["A", "B"],
        )
        .await;
        assert_eq!((guids(&store, A), guids(&store, B)), (vec!["1".into()], vec!["2".into()]));

        // Feed A is gone, and B has the id that A had.
        let store = after(
            |f| {
                f.remove(0);
                f[0].remote_id = "feed/1".into();
            },
            ["A", "B"],
        )
        .await;
        assert_eq!(guids(&store, B), ["2"]);
        assert_eq!(articles(&store).len(), 1);
    }

    /// The title, URL and server article ids of each FreshRSS feed, after both articles got a star.
    async fn after_starred(change: impl FnOnce(&mut Vec<ServerFeed>)) -> Vec<(String, String, Vec<String>)> {
        let store = store();
        let api = two_feeds();
        api.set(|f| f.starred = vec![1, 2]);
        ok(&store, &api).await;
        api.set(|f| change(&mut f.feeds));
        ok(&store, &api).await;
        assert!(articles(&store).values().all(|a| a.is_starred));
        feeds(&store).into_iter().map(|(title, url, _)| (title, url.clone(), guids(&store, &url))).collect()
    }

    fn with_ids(title: &str, url: &str, id: &str) -> (String, String, Vec<String>) {
        (title.into(), url.into(), vec![id.into()])
    }

    #[tokio::test]
    async fn two_feeds_that_swap_urls_keep_their_articles() {
        let feeds = after_starred(|f| {
            f[0].url = B.into();
            f[1].url = A.into();
        })
        .await;
        assert_eq!(feeds, [with_ids("A", B, "1"), with_ids("B", A, "2")]);
    }

    #[tokio::test]
    async fn a_feed_that_takes_the_old_url_of_a_moved_feed_keeps_its_own_articles() {
        // A moves to C, and B takes the URL of A.
        let feeds = after_starred(|f| {
            f[0].url = C.into();
            f[1].url = A.into();
        })
        .await;
        assert_eq!(feeds, [with_ids("A", C, "1"), with_ids("B", A, "2")]);

        // A takes the URL of B, and B moves to C.
        let feeds = after_starred(|f| {
            f[0].url = B.into();
            f[1].url = C.into();
        })
        .await;
        assert_eq!(feeds, [with_ids("A", B, "1"), with_ids("B", C, "2")]);
    }

    #[tokio::test]
    async fn a_feed_that_cannot_move_keeps_the_feed_that_wants_its_url_in_place() {
        let store = store();
        store.insert_feed(C, None).unwrap();
        let api = two_feeds();
        ok(&store, &api).await;
        // A wants the URL of B, and B wants a Local URL.
        api.set(|f| {
            f.feeds[0].url = B.into();
            f.feeds[1].url = C.into();
        });

        ok(&store, &api).await;

        assert_eq!(feeds(&store), [triple("A", A, "News"), triple("B", B, "")]);
    }

    #[tokio::test]
    async fn a_server_feed_with_a_local_url_does_not_show() {
        let store = store();
        store.insert_feed(A, None).unwrap();
        let api = two_feeds();

        ok(&store, &api).await;
        ok(&store, &api).await;

        assert_eq!(feeds(&store), [triple("B", B, "")]);
        assert!(store.get_folders().unwrap().is_empty());
        assert_eq!(articles(&store).len(), 1);
        assert!(!api.calls().contains(&"all"), "its ids have no use");
    }

    const NEAR_A: &str = "http://www.a.example/feed/";

    fn local_feed(store: &SqliteStore, url: &str, title: &str) -> i64 {
        let id = store.insert_feed(url, None).unwrap();
        store.update_feed_meta(id, FeedMetaUpdate { title: Some(title.into()), ..Default::default() }).unwrap();
        id
    }

    fn titles(store: &SqliteStore) -> Vec<String> {
        feeds(store).into_iter().map(|(title, ..)| title).collect()
    }

    #[tokio::test]
    async fn an_empty_new_server_feed_that_a_local_feed_matches_is_not_stored() {
        let store = store();
        local_feed(&store, NEAR_A, "Mine");
        local_feed(&store, "https://local.example/feed", "R&D");
        let api = two_feeds();
        api.set(|f| {
            f.feeds = vec![
                feed(1, A, "A", "News"),
                feed(2, B, "R\u{ff06}D", "Tech"),
                feed(3, C, "C", "Uncategorized"),
            ];
            f.unread.clear();
            f.items.clear();
        });

        ok(&store, &api).await;

        assert_eq!(titles(&store), ["C"]);
        assert!(store.get_folders().unwrap().is_empty());
        assert_eq!(api.calls(), ["feeds", "all", "all", "unread", "starred", "read"]);
    }

    #[tokio::test]
    async fn a_server_feed_with_an_article_that_a_local_feed_matches_shows() {
        let store = store();
        local_feed(&store, NEAR_A, "Mine");
        local_feed(&store, "https://local.example/feed", "B");
        let api = two_feeds();
        // Old read articles, which no other list gives.
        api.set(|f| f.unread.clear());

        ok(&store, &api).await;

        assert_eq!(titles(&store), ["A", "B"]);
    }

    #[tokio::test]
    async fn a_stored_empty_feed_stays_when_a_local_feed_matches_it() {
        let store = store();
        let api = two_feeds();
        api.set(|f| {
            f.unread.clear();
            f.items.clear();
        });
        ok(&store, &api).await;
        local_feed(&store, NEAR_A, "B");

        ok(&store, &api).await;

        assert_eq!(titles(&store), ["A", "B"]);
        assert!(!api.calls().contains(&"all"));
    }

    #[tokio::test]
    async fn a_hidden_server_feed_does_not_keep_its_url_from_another_new_one() {
        let store = store();
        local_feed(&store, "https://local.example/feed", "Mine");
        let api = two_feeds();
        api.set(|f| {
            f.feeds = vec![feed(1, A, "Mine", "News"), feed(2, A, "Two", "News")];
            f.unread = vec![2];
            f.items.remove(0);
        });

        ok(&store, &api).await;

        assert_eq!(titles(&store), ["Two"]);
        assert_eq!(guids(&store, A), ["2"]);
    }

    #[tokio::test]
    async fn a_hidden_server_feed_shows_when_its_local_feed_goes() {
        let store = store();
        let local = local_feed(&store, NEAR_A, "Mine");
        let api = two_feeds();
        api.set(|f| {
            f.unread = vec![2];
            f.items.remove(0);
        });
        ok(&store, &api).await;
        assert_eq!(titles(&store), ["B"]);

        store.delete_feed(local).unwrap();
        ok(&store, &api).await;

        assert_eq!(titles(&store), ["A", "B"]);
    }

    #[tokio::test]
    async fn a_local_feed_added_during_a_sync_hides_the_server_feed_until_its_ids_are_read() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("r2s2.db");
        let store = SqliteStore::open(&path).unwrap();
        store.add_freshrss_account("https://rss.example.com", "u", "t").unwrap();
        let api = two_feeds();
        api.set(|f| {
            f.during = Some((
                "items",
                Box::new(move || {
                    SqliteStore::open(&path).unwrap().insert_feed(NEAR_A, None).unwrap();
                }),
            ));
        });

        ok(&store, &api).await;
        assert_eq!(titles(&store), ["B"]);

        ok(&store, &api).await;
        assert_eq!(titles(&store), ["A", "B"]);
        assert_eq!(guids(&store, A), ["1"]);
    }

    #[tokio::test]
    async fn a_url_that_changes_to_a_local_url_waits_until_the_local_feed_goes() {
        let store = store();
        let local = store.insert_feed(C, None).unwrap();
        let api = two_feeds();
        ok(&store, &api).await;
        api.set(|f| f.feeds[0].url = C.into());

        ok(&store, &api).await;
        ok(&store, &api).await;

        assert_eq!(guids(&store, A), ["1"]);
        assert_eq!(feed_id(&store, C), local);
        store.delete_feed(local).unwrap();
        ok(&store, &api).await;
        assert_eq!(guids(&store, C), ["1"]);
    }

    fn old_read_and_hidden() -> (SqliteStore, i64, FakeApi) {
        let store = store();
        let local = store.insert_feed(A, None).unwrap();
        let api = two_feeds();
        api.set(|f| {
            f.unread = vec![1];
            f.read = vec![2];
            f.items[1].published = Some(Utc::now().timestamp() - 31 * 24 * 3600);
        });
        (store, local, api)
    }

    #[tokio::test]
    async fn an_article_that_a_sync_drops_is_not_asked_for_again() {
        let (store, _, api) = old_read_and_hidden();

        assert_eq!(asked(&store, &api, &mut Dropped::default(), 3).await, [[1, 2]]);
    }

    #[tokio::test]
    async fn a_dropped_article_is_asked_for_again_when_its_reason_goes() {
        let (store, local, api) = old_read_and_hidden();
        let dropped = &mut Dropped::default();
        asked(&store, &api, dropped, 1).await;

        store.delete_feed(local).unwrap();
        assert_eq!(asked(&store, &api, dropped, 2).await, [[1]], "the feed of article 1 shows");
        assert_eq!(guids(&store, A), ["1"]);

        api.set(|f| f.starred = vec![2]);
        assert_eq!(asked(&store, &api, dropped, 2).await, [[2]], "article 2 has a star");
        assert_eq!(guids(&store, B), ["2"]);
    }

    #[tokio::test]
    async fn another_account_asks_for_the_dropped_articles() {
        let (store, _, api) = old_read_and_hidden();
        let dropped = &mut Dropped::default();
        asked(&store, &api, dropped, 1).await;

        store.connection().execute("UPDATE freshrss_accounts SET username = 'other'", []).unwrap();

        assert_eq!(asked(&store, &api, dropped, 1).await, [[1, 2]]);
    }

    #[tokio::test]
    async fn the_read_list_is_asked_for_the_last_30_days() {
        let (store, api) = (store(), two_feeds());
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();

        sync(&store, &api, &mut Dropped::default(), now).await.unwrap();

        assert_eq!(api.0.lock().unwrap().since, [1_800_000_000 - 30 * 24 * 3600]);
    }

    #[tokio::test]
    async fn marks_go_out_in_batches_of_100() {
        let store = store();
        let api = two_feeds();
        api.set(|f| {
            f.unread = (1..=101).collect();
            f.items = (1..=101).map(|id| item(id, 1, "x")).collect();
        });
        ok(&store, &api).await;
        for article in articles(&store).values() {
            store.mark_read(article.id).unwrap();
        }

        ok(&store, &api).await;

        let sizes: Vec<usize> = api.edits().iter().map(|(_, ids)| ids.len()).collect();
        assert_eq!(sizes, [100, 1]);
    }

    #[tokio::test]
    async fn a_read_starred_article_that_the_server_purges_keeps_its_star() {
        let store = store();
        let api = two_feeds();
        api.set(|f| {
            f.unread = vec![];
            f.starred = vec![1];
        });
        ok(&store, &api).await;
        api.set(|f| {
            f.starred = vec![];
            f.items.clear();
        });

        ok(&store, &api).await;

        assert!(article(&store, 1).is_starred);
        assert!(queries::remote_articles(store.connection(), 2).unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_new_row_does_not_take_the_id_of_a_deleted_one() {
        let store = store();
        let api = two_feeds();
        ok(&store, &api).await;
        let (feed_b, article_b) = (feed_id(&store, B), article(&store, 2).id);

        api.set(|f| {
            f.feeds[1] = feed(3, C, "C", "News");
            f.unread = vec![1, 3];
            f.items.push(item(3, 3, "Three"));
        });
        ok(&store, &api).await;

        assert!(feed_id(&store, C) > feed_b);
        assert!(article(&store, 3).id > article_b);
    }
}
