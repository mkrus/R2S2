# Known gaps

Each gap below is known and open.

## Accessibility

- Accessible names, roles and descriptions reach no assistive technology.
  Slint 1.20.0 has AccessKit off in the port of its winit backend to winit 0.31.
  The switch is in `internal/backends/winit/build.rs` of the Slint checkout that `[patch.crates-io]` in `Cargo.toml` names.
  The accessible properties are set in the `.slint` files, and they reach no user while AccessKit is off.
- A keyboard user cannot learn why an action is disabled.
  A disabled button takes no focus, and its tooltip shows on hover only.
  The menus show the disabled state, with no reason.
- The splitter drag target is 5 pixels wide (`SplitterSize` in `crates/r2s2-slint/ui/splitter.slint`).
  WCAG 2.5.8 asks for 24 pixels.
  The keys and Reset Pane Widths are the other ways to set a width.

## Appearance

- The std `Spinner` in the toolbar cannot be recolored.
  In cupertino dark, its arc is 2.8:1 on the toolbar.
  The text "Syncing…" carries the state.
- Tooltip colors come from the style.
  The contrast of the rendered tooltip is not checked.
  `docs/design/main-window-cleanup/README.md` measured a drawing of it.

## Feedly

- The UI has no caller for the Feedly login.
  `SyncCommand::ConnectFeedly` and the Feedly code in `r2s2-core` stay.
