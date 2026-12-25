# Spec format

The spec states what the app does, one file per area.
Code and spec must agree.
A change to the app updates its spec file first.

## File layout

Each spec file has these parts, in this order:

1. A title and one sentence that names the area and its code.
2. **Behavior**: what the code does today, in short bullets, grouped by feature.
3. **Planned**: rules that the code does not meet yet.
   Each bullet starts with the marker **Not built**.

## Rules

- State each rule once, in the file that owns it.
  Link to the owner file from other files.
- A planned rule moves to **Behavior** in the commit that makes it true.
  The marker goes away in that commit.
- A planned rule that changes a line in **Behavior** names that line.
  The line stays until the code changes.
- Use the same words for the same thing in every file.
- Write in ASD-STE100, one sentence per line, American spelling.

## Files

| File | Area |
|---|---|
| [main-window.md](main-window.md) | The main window: menus, toolbar, and the three panes |
| [macos-app.md](macos-app.md) | The macOS app bundle, its signing and its app icon |
| [freshrss.md](freshrss.md) | The FreshRSS source: its login, its sync and its marks |
| [freshrss-server.md](freshrss-server.md) | The FreshRSS server of the owner: deployment, access, backups and updates |
