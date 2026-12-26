//! Which server feeds a Local feed matches, and which of their articles are one.

use std::collections::{HashMap, HashSet};

use super::api::ServerFeed;
use crate::db::queries::ArticleLink;
use crate::logic::feeds::url_key;

/// A feed of the Local source.
pub(super) struct LocalFeed {
    pub id: i64,
    pub url: String,
    pub title: Option<String>,
    /// The article links that one article of the feed has, empty until they are loaded.
    pub links: HashSet<String>,
}

/// A feed of the server list.
pub(super) struct Listed<'a> {
    pub feed: &'a ServerFeed,
    /// The article links that one article of the feed has on the server, or `None` when the sync did not read them.
    pub links: Option<&'a HashSet<String>>,
}

/// The server ids of the feeds that a Local feed matches by its URL or its title.
pub(super) fn candidates<'a>(local: &[LocalFeed], feeds: impl Iterator<Item = &'a ServerFeed>) -> HashSet<&'a str> {
    let urls: HashSet<String> = local.iter().map(|feed| url_key(&feed.url)).collect();
    let titles: HashSet<String> = local.iter().filter_map(|feed| compare_title(feed.title.as_deref()?)).collect();
    feeds
        .filter(|feed| {
            urls.contains(&url_key(&feed.url)) || compare_title(&feed.title).is_some_and(|title| titles.contains(&title))
        })
        .map(|feed| feed.remote_id.as_str())
        .collect()
}

/// Whether a Local feed and a listed feed are one feed.
type Rule = fn(&LocalFeed, &Listed) -> bool;

fn same_url(local: &LocalFeed, listed: &Listed) -> bool {
    local.url == listed.feed.url
}

fn near_url(local: &LocalFeed, listed: &Listed) -> bool {
    url_key(&local.url) == url_key(&listed.feed.url)
}

/// The same title and a shared link.
/// A feed with links that are not read can share one, so it counts.
fn title_and_link(local: &LocalFeed, listed: &Listed) -> bool {
    same_title(local, listed.feed) && listed.links.is_none_or(|links| !links.is_disjoint(&local.links))
}

fn same_title(local: &LocalFeed, feed: &ServerFeed) -> bool {
    let ours = local.title.as_deref().and_then(compare_title);
    ours.is_some() && ours == compare_title(&feed.title)
}

/// What some rules found, and the feeds that they left.
struct Found {
    /// The indexes of each Local feed and listed feed that are one.
    pairs: Vec<(usize, usize)>,
    local_left: Vec<bool>,
    listed_left: Vec<bool>,
}

/// Run each rule over all feeds that no earlier rule found.
/// A pair counts only when each of its feeds has one partner.
fn run(rules: &[Rule], local: &[LocalFeed], listed: &[Listed]) -> Found {
    let mut found =
        Found { pairs: Vec::new(), local_left: vec![true; local.len()], listed_left: vec![true; listed.len()] };
    for rule in rules {
        let mut partners = Vec::new();
        for l in (0..local.len()).filter(|&l| found.local_left[l]) {
            for s in (0..listed.len()).filter(|&s| found.listed_left[s]) {
                if rule(&local[l], &listed[s]) {
                    partners.push((l, s));
                }
            }
        }
        let alone = |l: usize, s: usize| partners.iter().all(|&(a, b)| (a == l) == (b == s));
        found.pairs.extend(partners.iter().copied().filter(|&(l, s)| alone(l, s)));
        for &(l, s) in &partners {
            found.local_left[l] = false;
            found.listed_left[s] = false;
        }
    }
    found
}

/// The indexes of each Local feed and listed feed that are one feed.
pub(super) fn pairs(local: &[LocalFeed], listed: &[Listed]) -> Vec<(usize, usize)> {
    run(&[same_url, near_url, title_and_link], local, listed).pairs
}

/// The stored listed feeds whose links decide whether a new listed feed is one with a Local feed by its title.
/// `new` tells for each listed feed whether the app does not have it yet.
pub(super) fn title_blockers(local: &[LocalFeed], listed: &[Listed], new: &[bool]) -> Vec<usize> {
    let found = run(&[same_url, near_url], local, listed);
    let left = |s: &usize| found.listed_left[*s];
    (0..listed.len())
        .filter(left)
        .filter(|&s| !new[s])
        .filter(|&s| {
            (0..local.len()).filter(|&l| found.local_left[l] && same_title(&local[l], listed[s].feed)).any(|l| {
                (0..listed.len()).filter(left).any(|other| new[other] && same_title(&local[l], listed[other].feed))
            })
        })
        .collect()
}

/// The links that exactly one of the articles has.
pub(super) fn unique_links<'a>(links: impl Iterator<Item = &'a str>) -> HashSet<String> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for link in links.filter(|link| !link.is_empty()) {
        *count.entry(link).or_default() += 1;
    }
    count.into_iter().filter(|&(_, n)| n == 1).map(|(link, _)| link.to_string()).collect()
}

/// The articles of a moved feed that are one with a server article, as pairs of the article id and the server id.
/// `stored` holds every stored article of the feed, and `server` the server id and link of each new article of it.
/// A server id that another stored article has as its guid matches nothing, because a feed has each guid once.
pub(super) fn article_matches(stored: &[ArticleLink], server: &[(i64, &str)]) -> Vec<(i64, i64)> {
    let ours = unique_links(stored.iter().map(|a| a.link.as_str()));
    let theirs = unique_links(server.iter().map(|&(_, link)| link));
    stored
        .iter()
        .filter(|a| a.unmatched && ours.contains(&a.link) && theirs.contains(&a.link))
        .filter_map(|a| server.iter().find(|&&(_, link)| link == a.link).map(|&(remote_id, _)| (a.id, remote_id)))
        .filter(|&(id, remote_id)| !stored.iter().any(|a| a.id != id && a.guid == remote_id.to_string()))
        .collect()
}

/// A title as a compare reads it, or `None` for an empty one, which matches no title.
/// FreshRSS sends some characters of a title as look-alikes, which count as the plain ones.
fn compare_title(title: &str) -> Option<String> {
    let plain = |c| match c {
        '\u{ff06}' => '&',
        '\u{ff1c}' => '<',
        '\u{ff1e}' => '>',
        '\u{2019}' => '\'',
        '\u{ff02}' => '"',
        '\u{ff3e}' => '^',
        '\u{ff1f}' => '?',
        '\u{ff3c}' => '\\',
        '\u{ff0f}' => '/',
        '\u{ff0c}' => ',',
        '\u{ff1b}' => ';',
        _ => c,
    };
    (!title.is_empty()).then(|| title.chars().map(plain).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::freshrss::sync::fake::feed;

    fn local(url: &str, title: Option<&str>) -> LocalFeed {
        LocalFeed { id: 0, url: url.into(), title: title.map(String::from), links: HashSet::new() }
    }

    fn linked(url: &str, title: &str, links: &[&str]) -> LocalFeed {
        LocalFeed { links: set(links), ..local(url, Some(title)) }
    }

    fn set(links: &[&str]) -> HashSet<String> {
        links.iter().map(|link| link.to_string()).collect()
    }

    /// The pairs, where each server feed comes with the links that the sync read.
    fn found(local: &[LocalFeed], feeds: &[(ServerFeed, Option<HashSet<String>>)]) -> Vec<(usize, usize)> {
        let listed: Vec<Listed> = feeds.iter().map(|(feed, links)| Listed { feed, links: links.as_ref() }).collect();
        pairs(local, &listed)
    }

    fn server(url: &str, title: &str, links: &[&str]) -> (ServerFeed, Option<HashSet<String>>) {
        (feed(1, url, title, ""), Some(set(links)))
    }

    const A: &str = "https://a.example/feed";
    const NEAR_A: &str = "http://www.a.example/feed/";
    const B: &str = "https://b.example/feed";
    const C: &str = "https://c.example/feed";

    #[test]
    fn each_rule_finds_a_pair() {
        let ours = [local(A, None), local("http://b.example/feed", None), linked(C, "Title", &["l", "m"])];
        let theirs = [
            server(A, "x", &[]),
            server(B, "y", &[]),
            server("https://other.example/feed", "Title", &["m", "n"]),
        ];

        assert_eq!(found(&ours, &theirs), [(0, 0), (1, 1), (2, 2)]);
    }

    #[test]
    fn a_title_alone_or_a_link_alone_is_no_pair() {
        let ours = [linked(A, "Title", &["l"]), linked(B, "Other", &["m"])];
        let theirs = [server("https://x.example/", "Title", &["m"]), server("https://y.example/", "Third", &["l"])];

        assert_eq!(found(&ours, &theirs), []);
    }

    #[test]
    fn the_rules_run_in_order_over_all_feeds() {
        // The near URL of the first Local feed does not take the server feed of the second.
        let ours = [local(NEAR_A, None), local(A, None)];
        assert_eq!(found(&ours, &[server(A, "x", &[])]), [(1, 0)]);

        // The title and link of the first Local feed do not take it either.
        let ours = [linked(C, "Title", &["l"]), local(NEAR_A, None)];
        assert_eq!(found(&ours, &[server(A, "Title", &["l"])]), [(1, 0)]);
    }

    #[test]
    fn a_feed_that_a_rule_finds_takes_no_part_in_a_later_one() {
        // Two server feeds have the near URL, so the Local feed moves to neither, nor by its title.
        let ours = [linked(NEAR_A, "Title", &["l"])];
        let theirs = [server(A, "x", &[]), server("https://a.example/feed/", "y", &[]), server(B, "Title", &["l"])];
        assert_eq!(found(&ours, &theirs), []);

        // The server feed of a pair takes no other Local feed by its title.
        let ours = [local(A, None), linked(C, "Title", &["l"])];
        assert_eq!(found(&ours, &[server(A, "Title", &["l"])]), [(0, 0)]);
    }

    #[test]
    fn two_partners_on_a_side_make_no_pair() {
        let ours = [local(NEAR_A, None), local("http://a.example/feed", None)];
        assert_eq!(found(&ours, &[server(A, "x", &[])]), []);

        let ours = [local(A, None)];
        let theirs = [server("http://a.example/feed", "x", &[]), server("https://www.a.example/feed", "y", &[])];
        assert_eq!(found(&ours, &theirs), []);

        let ours = [linked(A, "Title", &["l", "m"])];
        let theirs = [server(B, "Title", &["l"]), server(C, "Title", &["m"])];
        assert_eq!(found(&ours, &theirs), []);

        // A third feed outside the group does not change another pair.
        let ours = [local(NEAR_A, None), local("http://a.example/feed", None), local(B, None)];
        assert_eq!(found(&ours, &[server(A, "x", &[]), server(B, "y", &[])]), [(2, 1)]);
    }

    #[test]
    fn feeds_with_links_that_are_not_read_count_as_partners_by_title() {
        let ours = [linked(A, "Title", &["l"])];
        let theirs = [server(B, "Title", &["l"]), (feed(2, C, "Title", ""), None)];

        assert_eq!(found(&ours, &theirs), []);
    }

    #[test]
    fn a_stored_feed_is_read_only_while_its_title_is_left_to_a_local_and_a_new_feed() {
        let ours = [local(A, Some("One")), local(B, Some("Two")), local("https://d.example/", Some("Three"))];
        let feeds = [
            // Stored, with the title of a Local feed and a new feed.
            feed(1, "https://s1.example/", "One", ""),
            feed(2, "https://n1.example/", "One", ""),
            // Rule 1 takes the Local feed of this title.
            feed(3, "https://s2.example/", "Two", ""),
            feed(4, B, "Two", ""),
            // No new feed has this title.
            feed(5, "https://s3.example/", "Three", ""),
        ];
        let listed: Vec<Listed> = feeds.iter().map(|feed| Listed { feed, links: None }).collect();

        assert_eq!(title_blockers(&ours, &listed, &[false, true, false, true, false]), [0]);
    }

    #[test]
    fn an_article_matches_only_by_a_link_that_is_unique_on_both_sides() {
        let stored = |id: i64, link: &str, unmatched| {
            ArticleLink { id, guid: format!("guid {id}"), link: link.into(), unmatched }
        };
        let ours = [
            stored(1, "https://a.example/1", true),
            stored(2, "https://a.example/shared", true),
            stored(3, "https://a.example/shared", true),
            stored(4, "https://a.example/twice-there", true),
            stored(5, "", true),
            stored(6, "https://a.example/6", true),
            // The server copy of article 8 is stored, so article 7 cannot take another one.
            stored(7, "https://a.example/7", true),
            stored(8, "https://a.example/7", false),
            stored(9, "https://a.example/9", false),
        ];
        let theirs = [
            (101, "https://a.example/1"),
            (102, "https://a.example/shared"),
            (103, "https://a.example/twice-there"),
            (104, "https://a.example/twice-there"),
            (105, ""),
            (106, "https://a.example/6/"),
            (107, "https://a.example/7"),
            (109, "https://a.example/9"),
        ];

        assert_eq!(article_matches(&ours, &theirs), [(1, 101)]);
    }

    fn matched(local: &[LocalFeed], feeds: &[ServerFeed]) -> Vec<String> {
        let mut ids: Vec<String> = candidates(local, feeds.iter()).into_iter().map(String::from).collect();
        ids.sort();
        ids
    }

    #[test]
    fn each_wide_form_compares_as_its_plain_character_on_both_sides() {
        let forms = [
            ('\u{ff06}', '&'),
            ('\u{ff1c}', '<'),
            ('\u{ff1e}', '>'),
            ('\u{2019}', '\''),
            ('\u{ff02}', '"'),
            ('\u{ff3e}', '^'),
            ('\u{ff1f}', '?'),
            ('\u{ff3c}', '\\'),
            ('\u{ff0f}', '/'),
            ('\u{ff0c}', ','),
            ('\u{ff1b}', ';'),
        ];
        for (wide, plain) in forms {
            let (wide, plain) = (format!("a{wide}b"), format!("a{plain}b"));
            for (ours, theirs) in [(&wide, &plain), (&plain, &wide)] {
                let feeds = [feed(1, "https://server.example/", theirs, "")];
                let ours = [local("https://local.example/", Some(ours))];
                assert_eq!(matched(&ours, &feeds), ["feed/1"], "{theirs}");
            }
        }
    }

    #[test]
    fn a_near_url_or_an_equal_title_matches_and_no_title_matches_no_title() {
        let ours = [
            local("http://www.a.example/feed/", None),
            local("https://b.example/feed", Some("")),
            local("https://c.example/feed", Some("Title")),
        ];
        let feeds = [
            feed(1, "https://A.example/feed/", "Other", ""),
            feed(2, "https://x.example/feed", "", ""),
            feed(3, "https://y.example/feed", "Title", ""),
            feed(4, "https://z.example/feed", "title", ""),
        ];

        assert_eq!(matched(&ours, &feeds), ["feed/1", "feed/3"]);
    }
}
