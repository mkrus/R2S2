# R2S2

R2S2 is a desktop feed reader, written in Rust with the [Slint](https://slint.dev) UI toolkit.

## Features

- Reads RSS, Atom and JSON feeds.
- Groups feeds in folders, and imports OPML files.
- Shows three panes: the sidebar with folders and feeds, the article list, and the article view.
- Refreshes all feeds every 15 minutes, and on demand.
- Keeps unread counts, and marks an article read when it opens.
- Works with the keyboard as well as with the mouse.

## Build and run

You need Rust 1.96 or later.

The `[patch.crates-io]` section of `Cargo.toml` builds Slint from a local checkout.
Its three paths are on the author's machine.
Point them at your own Slint checkout before you build.
R2S2 is built and tested against that checkout, which is a Slint development branch.
Without that section, Cargo uses a published Slint release, which is not tested.

```sh
cargo run --release -p r2s2
```

Set `RUST_LOG=info` to see the log.

The app keeps its data in one SQLite file:

- macOS: `~/Library/Application Support/R2S2/r2s2.db`
- Other systems: `$XDG_DATA_HOME/R2S2/r2s2.db`, or `~/.local/share/R2S2/r2s2.db`

## Keyboard

| Key | Action |
|---|---|
| N | Go to the next unread article |
| L | Mark all read, then go to the next row of the same kind with unread articles |
| J, K, Down, Up | Go to the next or the previous row |
| Left, Right | Move between the panes |
| Control+N | Add a feed |
| Control+R | Refresh all feeds |
| Control+Alt+S | Hide or show the sidebar |

On macOS, Control is Command.
The menus show the other shortcuts.

## Project layout

- `crates/r2s2-core`: the store, the feed fetch and parse code, the sync loop and the Feedly login.
- `crates/r2s2-slint`: the app and its `.slint` files.
- `docs/spec/`: what the app does.
- `docs/known-gaps.md`: the known open problems.
  For example, the app has no menu item for the Feedly login yet.

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
```

The tests use an in-memory store and the Slint testing backend.
They reach no real host, and they need no display.
`AGENTS.md` holds the project rules.

## License

R2S2 is under the MIT license, in `LICENSE`.
The toolbar icons come from [Lucide](https://lucide.dev), under the ISC license in `crates/r2s2-slint/ui/icons/lucide/LICENSE`.
