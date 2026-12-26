//! Which server feeds a Local feed matches.

use std::collections::HashSet;

use super::api::ServerFeed;
use crate::logic::feeds::url_key;

/// A feed of the Local source.
pub(super) struct LocalFeed {
    pub url: String,
    pub title: Option<String>,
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
        LocalFeed { url: url.into(), title: title.map(String::from) }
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
