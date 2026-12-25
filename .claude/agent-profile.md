# Agent profile

## Owner

The person who decides, and the name the agents use for them.

- Owner: Mike Krus

## Rules file

The file every agent reads first, and the sections in it that each kind of rule lives in.

- Rules file: `AGENTS.md`.
  The owner's global `~/.claude/CLAUDE.md` holds the comment and writing rules, as bullets without sections.
- Testing: "Testing"
- Comments: the comment bullets in the owner's global `~/.claude/CLAUDE.md`
- Writing: the writing bullets in the owner's global `~/.claude/CLAUDE.md`: ASD-STE100, one sentence per line, American spelling, short sentences
- Commits: "Commits"
- Review: "Review"
- Docs follow code: "Docs follow code"
- Done means: "Done means"
- Decisions: "Decisions"

## Paths

- Spec: `docs/spec/`, one file per area.
- Spec format: `docs/spec/README.md`
- Planned-rule marker: **Not built**
- Decisions: none
- Glossary: none
- Workflows: none
- API docs: none
- Runbooks: `deploy/freshrss/README.md`
- Architecture: none
- Designs: `docs/design/`, one folder per feature
- Milestones: `docs/plan/milestones/`, archived to `docs/history/milestones/`
- Milestone tables: `docs/plan/milestones/README.md`
- Product summary: `README.md`
- Flakes registry: none

## Commands

Run from the folder named in brackets.
No script, Makefile or CI workflow defines these.
They are the plain Cargo commands for this workspace.

- Fast tier (before each commit): `cargo test --workspace`, then `cargo clippy --workspace --all-targets` (root)
- One test: `cargo test -p r2s2-core <name>` for the core crate, `cargo test -p r2s2 <name>` for the app crate (root)
- Typecheck: `cargo check --workspace --all-targets` (root).
  It also compiles the `.slint` files, through `crates/r2s2-slint/build.rs`.
- Lint: `cargo clippy --workspace --all-targets` (root).
  It gives no warnings for r2s2.
  The warning "Accesskit disabled for winit 0.31 port" comes from Slint's build script.
- Gate (before a push and before work is presented): the fast tier with no clippy warnings for r2s2, then `cargo build --release -p r2s2` (root)
- Full tier: none
- Extended gate: none
- Doc link check: none
- Generators: none.
  The build compiles the `.slint` files; nothing is checked in.

## Write paths

The folders each role may change.
The reviewer checks each diff against this table.

| Role | Writes to |
|---|---|
| Clarification | its reply only |
| Specification | `docs/spec/` |
| UI design | `docs/design/` |
| UI design review | its reply only |
| Planning | `docs/plan/` and `docs/history/milestones/` |
| Coding | `crates/`, `deploy/`, `Cargo.toml`, `Cargo.lock`, and `docs/spec/` only to move the rules its step makes true from Planned to Behavior, to replace the Behavior lines those rules name, and to rewrite a Behavior line that its step makes false, in the step's own commit |
| Review | its reply only |
| Documentation | `README.md`, and `docs/` outside `docs/spec/`, `docs/design/`, `docs/plan/` and `docs/history/` |
| Test maintenance | the `#[cfg(test)]` modules in `crates/*/src/` |

## UI

The facts for the UI design stage.

- Platforms and toolkit: a desktop app for macOS and Linux, in Rust with Slint.
  `db_path` in `crates/r2s2-slint/src/app.rs` has a branch for each.
- Guidelines: Slint's std-widgets in the platform's style, with no outside guide
- Accessibility target: WCAG 2.2 AA.
  The list rows set an accessible role, label, description and state.
- Themes: light and dark, from the system setting, through the style's `Palette`
- Theme and component files: `crates/r2s2-slint/ui/`.
  `main.slint` is the window, `types.slint` holds the shared types, and each pane and dialog has its own file.
- Render method: PNG screenshots from `slint-viewer`.
  Use the `-light` and `-dark` style names, such as `fluent-light` and `fluent-dark`.
- Screenshot command: build the viewer once with `cargo build --release -p slint-viewer` (`/Users/Shared/Developer/slint`).
  Then run `target/release/slint-viewer --edition 1.19 --style <style> --screenshot <out.png> --size <W>x<H> <file.slint>`.
- Priorities: the ui-design defaults.

## Never

- Never read the app's database: it holds the owner's data.
  It is `~/Library/Application Support/R2S2/r2s2.db` on macOS, and `$XDG_DATA_HOME/R2S2/r2s2.db` or `~/.local/share/R2S2/r2s2.db` on Linux.
- Never push, and never change the remote: the owner pushes.

## Git

- Commit author: `mike@hupahup.com`
- Commit prefixes: `feat:`, `fix:`, `refactor:`, `build:`, `chore:`, `perf:`, `docs:`, with a scope such as `(slint)`, `(core)`, `(sync)` or `(deps)`
- Subagents work in the worktree the brief names, with plain `git`.
- The coordinator's history tool: plain `git`
- Branches start from: `master`
- Issues: optional, on GitHub, read with `gh issue view <n>`, filed with `gh issue create`.
  A request comes as an issue number or in the owner's words.
  File an issue only when the owner says so.
- Pull requests: none.
  The history has no merge commits and no pull request numbers.
- Merge: the owner merges

## Protected tests

Tests that must exist and must never be deleted or loosened.

none: no rules file names one.

## Extra checks

### Clarification

Questions this product always raises, on top of the generic list.

- **Sources:** with one source, the sidebar hides the source headers.
  With two or more, it shows them.
  A sidebar change must work in both.

### Planning flags

Changes a plan must call out.

- a schema change: a new `migrate_vN` step in `crates/r2s2-core/src/db/schema.rs`, and what it does to existing rows;
- a Slint version change: the local Slint checkout must have that version;
- a new tokio API: it can need a new tokio feature in the crate's `Cargo.toml`.

### Review

Checklist items on top of the generic ones.

- **Rust:** the checklist in `.claude/skills/review-rust/SKILL.md`.

### Documentation

none

## Known traps

Facts about this code base that cost time when forgotten.

### Coding

- Slint comes from the local checkout `/Users/Shared/Developer/slint`, through `[patch.crates-io]` in `Cargo.toml`.
  The branch checked out there decides which Slint features exist.
  It must have `StyledText.default-style` and `StyledText::from_markdown_with_images`, as the local branch `r2s2-text-images` does.
  Read its `AGENTS.md` before a change in it.
  A clone without that checkout doesn't build.
- The `.slint` files use edition 1.19, from `crates/r2s2-slint/slint-project.json`.
- The code isn't rustfmt-clean: `cargo fmt --all -- --check` reports 132 diffs.
  Don't run `cargo fmt` on whole files.
  Format only the lines you change.
- The sync loop runs on its own thread, with a current-thread tokio runtime and its own SQLite connection.
  It talks to the UI only through the `SyncCommand` and `UiUpdate` channels.
  `AppState::apply_update` applies each update on the UI thread.
- `FeedFetcher::fetch` returns `impl Future`, so there is no `dyn FeedFetcher`.
  The sync loop is generic over the fetcher type.
- The sidebar unread counts come from `AppState::feed_unread`.
  Change a count through `AppState::set_feed_unread`, not through the rows.
- Folder id -1 is the synthetic "Unfiled" folder (`UNFILED_FOLDER_ID`).
  The window uses feed id -1 and folder id -2 for "nothing selected".
- `cargo run` opens the owner's real database, fetches every feed, and saves the window size.
  The app has no option for another database.

### Tests

- Tests live in a `#[cfg(test)]` module at the end of each source file.
  There are no `tests/` folders.
- Store tests use `SqliteStore::open_in_memory()`.
- Sync loop tests run on paused tokio time, with `#[tokio::test(start_paused = true)]`.
- Fetch tests use a one-request local server, and a client that ignores proxy settings (`local_fetcher` in `crates/r2s2-core/src/feed/fetcher.rs`).
- Window tests drive the real `AppWindow` under the Slint testing backend, with no event loop.
  They and their helpers are in `crates/r2s2-slint/src/ui_test.rs`.
  They read sizes, colors, tooltips and accessible properties, and they click and press keys.
  Element search needs debug info.
  `crates/r2s2-slint/build.rs` turns it on for debug builds only, so window tests do not work with `--release`.
  A pixel look in the real renderer is not tested, so it is an owner check.

## Progress log

Whether the spec-flow hook logs task, agent, session, turn and wait events for this project.
The value is `on` or `off`.
A missing line means off.

The chart of a run also needs the log on.
A missing chart line means off.
Its task subjects reach the milestone file or the issue.

The HTML progress page goes to `charts/` in the plugin data folder.
A `- Progress chart folder:` line names another folder, such as `~/charts`.
A missing line means the default.

- Progress log: on
- Progress chart: on
- Progress chart folder:
