# R2S2

R2S2 is a desktop feed reader, written in Rust with the Slint UI toolkit.
`crates/r2s2-core` holds the store, the feed fetch and parse code, the sync loop and the Feedly login.
`crates/r2s2-slint` holds the app and its `.slint` files.
Mike Krus owns the project and makes the decisions.
The agent facts, such as paths, commands and known traps, are in `.claude/agent-profile.md`.

## Testing

- Each fix and each new behavior comes with a test.
- Prove that the test can fail.
  Run it against the old code, or against a small change to the new code that breaks it.
- Put tests in the `#[cfg(test)]` module at the end of the source file.
- Tests never reach a real host or the owner's data.
  Use the in-memory store, paused tokio time, and local test servers.
- Never delete or loosen a test to make a change pass.

## Commits

- Each task ends in one commit.
- Use a conventional prefix with a scope, such as `fix(slint):` or `refactor(core):`.
  The prefixes in use are `feat`, `fix`, `refactor`, `perf`, `build`, `chore` and `docs`.
- Write the subject as a command, such as "Keep the selected row visible".
- The body says what changed and why.
  Write it in Simplified Technical English, with one sentence per line.
- Never commit secrets or local settings.
- Only the owner decides when to push.

## Review

- Each commit gets a strict review before the next task starts.
- Check each finding against the code.
  Accept or reject it, and give the reason.
- Fix the accepted findings, check them, and amend the commit.
- Review again, for up to 5 rounds.
  A round that accepts no finding ends the review.

## Docs follow code

- A change to what the app does updates its spec file in `docs/spec/` before the code changes.
- A change also updates each page in `README.md` or `docs/` that describes the changed behavior, in the same commit.
- Docs and comments describe how things are now.
  The history belongs in git.

## Done means

- `cargo test --workspace` passes.
- `cargo clippy --workspace --all-targets` gives no warnings for r2s2.
- Before a push, `cargo build --release -p r2s2` passes too.
- Each new behavior has a test that was seen to fail without it.
- The review has ended.
- The report names each check that could not run, such as a step that needs the Feedly login or the owner's screen.

## Decisions

- The owner decides what to build, and how the app looks and behaves.
- When a choice is the owner's, give the options and recommend one.
- Ask before an action that leaves this computer or is hard to undo.
  Examples are a push, a new remote, a history rewrite, and the deletion of a branch.
- When the work grows past what was asked, stop and ask.
