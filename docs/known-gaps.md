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
- The gray of a selected row in an unfocused pane is 1.26:1 to 1.43:1 against the pane, as on macOS.
  The row also sets its accessible selected state, which reaches no assistive technology while AccessKit is off.
- In cupertino dark, the unread dot is 2.1:1 on that gray, under the 3:1 for a non-text mark.
  The bold title also marks an unread article.
- A focused pane with no selected row shows no focus, because the selected row is the only focus mark of a pane.
  This is so with an empty list, with no article selected after the app starts, and in the article view, which has no rows.
  WCAG 2.4.7 asks for a visible focus.
- A click in the article body text makes the view the focused pane only at the next key press.
  Until then, the pane that had the focus keeps its selected row on the accent.
  Slint's `StyledText` takes the keyboard focus, and it gives no focus property or callback to read.
- After a click in the article body text, the window can lose the keyboard focus.
  This happens when the article closes, for example after Remove Feed.
  Slint drops the focus of the hidden body text at the next key, and that key does nothing.
  The keys work again after a click in a pane.
- The sidebar slide honors the system reduced-motion setting on Windows only.
  Slint's winit backend reads that setting on Windows only, so on macOS and Linux the sidebar always slides.

## Menus

- On macOS, the menu bar shows only the r2s2 app menu while the Add Feed or Rename Folder dialog has focus.
  Slint gives each window its own menu bar, and each dialog is a window with no `MenuBar`.
  A native macOS app keeps its menus while a dialog is open, and disables the items that do not apply.
- The owner check that N and L do not fire in a dialog text field ran on macOS only.
  It passes because the Article menu is gone while a dialog has focus.
  If Slint keeps the main menu while a dialog has focus, the check must run again.

## Feedly

- The UI has no caller for the Feedly login.
  `SyncCommand::ConnectFeedly` and the Feedly code in `r2s2-core` stay.
