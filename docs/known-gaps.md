# Known gaps

Each gap below is known and open.

## Accessibility

- Accessible names, roles and descriptions reach no assistive technology.
  Slint 1.20.0 has AccessKit off in the port of its winit backend to winit 0.31.
  The switch is in `internal/backends/winit/build.rs` of the Slint checkout that `[patch.crates-io]` in `Cargo.toml` names.
  The accessible properties are set in the `.slint` files, and they reach no user while AccessKit is off.
- The article body sets no accessible text.
  So a screen reader would get no body text and no alt text of an image, also with AccessKit on.
- The feed icons in the sidebar and the article list, and the folder icon in the sidebar, are decorative, with no accessible text.
- A keyboard user cannot learn why an action is disabled.
  A disabled button takes no focus, and its tooltip shows on hover only.
  The menus show the disabled state, with no reason.
- A click on the article title, or Open in Browser, with a link that fails the link check shows no change.
  That covers the toolbar button, the Article menu item and the item in the context menu of an article row.
  The action stays enabled and shows no reason, so the user cannot tell why nothing opened.
  Copy Article URL is disabled for such a link, and also shows no reason.
- The splitter drag target is 5 pixels wide (`SplitterSize` in `crates/r2s2-slint/ui/splitter.slint`).
  WCAG 2.5.8 asks for 24 pixels.
  The keys and Reset Pane Widths are the other ways to set a width.
- The field borders of the FreshRSS sign-in dialogs are faint, and under the 3:1 of WCAG 1.4.11.
  A drawing of the dialogs measured 1.11:1 in light and 1.48:1 in dark (`docs/design/freshrss/README.md`).
  Each field has a visible label.
- Large text is not supported, because the app uses fixed pixel sizes.
- The "Enter API Password…" button under the sidebar list takes no keyboard focus.
  The File menu item is the keyboard way.

## Appearance

- On macOS, the text is tighter than the same text in a native app.
  Slint uses the system font without its optical size for small text, and without its letter spacing.
  At 18 pixels, a line that is 610 pixels wide in a native app is 530 pixels wide in Slint.
  `StyledText` has no letter spacing property, so the article body cannot correct it.
- The std `Spinner` in the toolbar cannot be recolored.
  In cupertino dark, its arc is 2.8:1 on the toolbar.
  The text "Syncing…" carries the state.
- `StyledText` underlines the space at the end of each wrapped line of the article title.
  The stub looks like a rendering fault.
- The look of the two header buttons of the article list is not tested in the real renderer.
  That covers the capsule, the disc, the glyphs, the dim disabled glyph and the focus ring.
  The window tests read the element tree, not pixels.
- No test reads the pixels of the real renderer for some looks.
  The owner checked them by hand on macOS.
  No check ran on Linux.
  - The rounded selected row of the article list.
  - The title of the article view with a link.
  - The star in a row, the Starred row and the Star button.
  - The ring, the tint and the dim of a feed drag.
  - The context menu of an article row, in light and dark, and the look of the row while the menu is open.
- The screenshots in `docs/screenshots/` show the article body at 15 pixels, with the natural line height of the font.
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
- The sidebar slide honors the system reduced-motion setting on Windows only.
  Slint's winit backend reads that setting on Windows only, so on macOS and Linux the sidebar always slides.
- A small favicon looks soft.
  The core never enlarges a stored icon.
  But the row scales up a stored icon that is smaller than its slot, to fit the slot.
  The slot is 20 pixels in the sidebar and 46 pixels in the article list, so a 16 pixel favicon is scaled up.
  The scaling is the default smooth one.
  The image at the pointer during a feed drag also scales a small icon up, to fit 32 pixels.
- A square site icon with a transparent background can vanish, because the row draws it with no backing.
  This happens to a dark icon on the dark pane, and to a white icon on the light pane.
  In Fluent, a dark icon is 1.09:1 on the dark pane, and a white icon is 1.04:1 on the light pane.
  In Cupertino, a dark icon is 1.03:1 on the dark pane, and a white icon is 1.14:1 on the light pane.
  The app builds with the Fluent style, unless `SLINT_STYLE` is set at build time.
  This holds in the sidebar and in the article list.
  The image at the pointer during a feed drag has no backing either for a feed that has an icon.
  So it can vanish over a surface of its own color.
  A feed with no icon has a solid tile there.
- On a focused selected row, a site icon shown as the site gives it can lose its contrast against the accent.
  A dark icon is 2.5:1 on the Fluent light accent.
  A white icon is about 1.8:1 on the Fluent dark accent.
- The place of the list scrollbars rests on the Fluent style: a 14 pixel bar with a 2 pixel thumb, 4 pixels from the bar edge.
  The tests read the place of the thumb at rest, in both lists.
  No test reaches the hover look or the cut of the bar at the pane edge on the screen.
  In another style the bar can be cut at the pane edge, and the position tests fail.
  With `SLINT_STYLE=cupertino`, the 8 pixel thumb covers 3 pixels of the selection, and the clip cuts 1 pixel of it.
  With `cosmic`, the clip cuts 3 pixels of the 8 pixel thumb.
  The `material` style has no `ScrollBar::thumb` element, so the tests find no thumb.

## Layout

- In some lists in an article, each bullet or number is alone on its line, with the text of the item below it.
  This happens when an item has more content after a nested list or quote.
  Slint's `StyledText` breaks the line after the bullet when the Markdown list has blank lines between its blocks (slint-ui/slint#15651).
  The app writes its lists without blank lines, but Markdown needs one after a nested list or quote.
- In a list in an article, a wrapped line starts at the left edge, not under the text of its item.
  A second paragraph in an item starts under the bullet or number.
  Slint's `StyledText` writes the bullet and the indent of a nested list into the text (slint-ui/slint#15651).
  It has no indent for wrapped lines.
- The article row has a fixed height of 90 pixels, and its top line has a fixed height of 16 pixels.
  The title and the summary take up to 3 lines, and a line is as tall as one line of 13 pixel text.
  A font with a taller line, such as a fallback font for CJK text or emoji, makes the lines taller.
  The row and the top line do not grow with such a font, so the 3 lines may not fit.

## Memory

- The app holds the decoded icon of each listed feed while it runs.
  The app loads them from the stored icons at start, and a new icon replaces the old one.
  When the sidebar reloads, the app drops the icon of a feed that no source lists.
  The article list keeps its own map of image handles until its next load.
  The handles share the decoded pixels with the sidebar map.
  A sidebar reload does not drop that map.
  No cap limits the total.
  Each icon is at most 128 by 128 pixels, so its decoded pixels take up to 64 KB for each feed.

## Article images

- A crafted WebP image can take much more memory than the limits of the app allow.
  It can hold a picture of up to 16383 by 16383 pixels, whatever size its header names, or very large code tables.
  The `image-webp` crate has no limit for either.
  The worst measured file took a footprint of 881 MB, and the most resident memory was 1283 MB.
  The app converts one WebP image at a time, so only one such file is decoded at once.
  An animation frame with alpha can also make the crate panic.
  The app catches the panic, and the image stays in its alt text form.
  A crafted image can also show, in some cases with wrong pixels.
- A WebP image over about 22 million pixels stays in its alt text form, and an animated one over about 16 million.
  The decoder of WebP needs more memory for each pixel than the other decoders.
- An image of at most 2 by 2 pixels shows its alt text form until it arrives, and then nothing.
  A text selection after it then moves, because the length of the text changes.
  Copied text can hold an invisible character in its place.
  The spaces on both sides of it stay.
- In a list item, an empty line can stay for such an image.
  This happens when a nested list or quote follows the image, or when the image follows a heading or a code block.
- In rare cases, the text around such an image cannot be written as Markdown again.
  Then the whole article shows its images in their alt text form.
- A list item that holds only such an image goes too, so the later numbers of an ordered list move down by one.
- An image shows at the pixel size of its converted file, not at the size that the web page gives it.
  The stored text of an article keeps no width or height.
  An image wider than the text shrinks to the text width.
- The view does not scroll when an image arrives, so the text below the image moves.
- A change of the Hide Images choice builds the body again, with text of another height.
  So it can move the view or a text selection.
  This follows from the code, and nobody saw it on a screen.
- An animated image (GIF, WebP or PNG) shows one still picture only.
- An image that fails to download or convert stays in its alt text form, with no message.
  The log names the failure.
- The images of a removed feed stay in the cache until the size limit drops them.
- The cache takes 200 MB at most, and the oldest downloads go first.
  When the converted images of one article take more than that, the ones that the app downloaded first go.
  They then show in their alt text form, and the next open downloads them again.
- No limit holds for the total pixels of the images of one article.
  50 images of 1360 by 8000 pixels are 544 million pixels to decode for each build of the body.
  All of them show only when their files fit in the 200 MB of the cache.
- The app builds the body again after an image arrives.
  Each build decodes all the cached images of the article, one at a time, and keeps only the bytes of their files.
  Images that arrive during a build share the next one.
  A test on macOS used a release build and 50 JPEG photos of 1600 by 1000 pixels.
  It took 10.5 seconds of CPU time over about 14 seconds from a local server that waited 0.5 to 1.5 seconds before each answer.
  It took 3.5 seconds when the server answered at once, and about 0.9 seconds from the cache.
  Each CPU time includes the start of the app, about 0.4 seconds, and not the CPU time of the server.
  With all images shown and no input, the app used almost no CPU.
- In that test, the resident memory of the app was about 620 MB after the downloads, and about 290 MB from the cache.

## Moving a feed

- On macOS, the native drag has no test: its Escape cancel, its pointer shapes and the look of the image at the pointer.
  The owner checked them by hand on macOS.
  No check ran on Linux.
- On macOS, the image at the pointer is a little soft on a Retina screen.
  The image must have the size that it shows at, because the toolkit gives macOS no scale for it.
- In a drag inside the window, the image at the pointer goes away when a scroll hides the dragged row.
  The row that gives the image is gone.
- A scroll can hide the dragged row, and the drag can then end outside a target.
  Then no cut-title tooltip shows until the next press of the left button on a sidebar row.
  When the row comes back into view during the same drag, it is not dimmed.
- In a drag inside the window, a wheel scroll ends the mark of the target until the next pointer move.
  A release still drops on the folder under the pointer.
- During a drag, the scrollbar thumb, drawn over the mark, can cross the 2 pixel ring at the right edge of the pane.
  At rest the thumb covers 1 pixel of the ring, and a hovered thumb covers more.
- The drag has no keyboard path.
  The Move to Folder item of the Edit menu and of the context menu is the other way.
- The drag text is the feed URL.
  On macOS, a private URL with a token in its query string leaves the window when the user drops the row on another app.
- Two folders of one name look alike in the Move to Folder menu.

## Menus

- On macOS, the menu bar shows only the app menu while the Add Feed, Rename Folder, Remove, Remove Source, FreshRSS sign-in or failed-export dialog has focus.
  The app menu has the title "R2S2" in the bundle, and "r2s2" in the plain binary.
  Slint gives each window its own menu bar, and each dialog is a window with no `MenuBar`.
  A native macOS app keeps its menus while a dialog is open, and disables the items that do not apply.
- The owner check that N, L, O, S, U and Return do not act on the article from a dialog text field ran on macOS only.
  It passes because the Article menu is gone while a dialog has focus.
  If Slint keeps the main menu while a dialog has focus, the check must run again.
- The context menu of an article row opens by a right-click only.
  An article row takes no keyboard focus.
  The Article menu has Mark Below as Read, Select Feed in Sidebar, Mark All Read in Feed and Copy Article URL for the open article.
  These four items have no key, so the way to them is the menu bar.
  U, S and O reach the other three actions for the open article: Mark as Unread, Star and Open in Browser.
- A sync that reloads the article list closes the context menu that Slint draws.
  A window test pins this.
  No test reaches the native menu of macOS.
  Each item takes an article id, and changes nothing for an id that left the list.
- The tooltip of an article row or a sidebar row can stay on screen beside an open context menu of that row.
  The tooltip shows for a cut title, and on an article row also for a cut or hidden feed name.
  The tooltip changes its state only on a mouse event, and the menu does not close it.
  A pointer that rests on the row after the right-click gives no event.
  This follows from the Slint source, and nobody checked it on a screen.
- No test reads the real clipboard.
  The window tests read the copy in the testing backend.
  The owner checked Copy Article URL into another app on macOS.
  No check ran on Linux.

## FreshRSS source

- The move of a Local feed to FreshRSS cannot be undone.
  A wrong match of two feeds or two articles mixes them, and a copy of the database is the only way back.
  The Add FreshRSS Account dialog does not say this.
- A feed with another path or host moves only when its title is the same and it shares a unique article link.
  Else it stays in Local, and when the server has articles it shows twice.
- A server link that differs from the Local link does not match.
  Both copies of the article stay, and the read state and star of the Local copy do not go to the server.
  The same holds for a link that two articles of the feed share, and for an article with no link.
- A server feed that shows in the FreshRSS source takes no Local feed later.
  This holds for a feed that an account already stored before R2S2 moved Local feeds.
  It also holds for an unclear match, and for an equal title with no shared link.
  Remove Source and a new add of the account is the way to run the match again,
  and it deletes the data of the source from R2S2.
- Remove Source, an unsubscribe on the server and "hidden" on the server delete a moved feed with its old articles,
  the starred ones too.
  The old articles with no server copy exist nowhere else.
- Each sync reads all articles of each server feed that a Local feed keeps hidden, to decide whether it can move.
  It also reads all articles of a stored server feed that can block a move by the same title.
  The first sync that moves feeds also reads all their server articles, of any age, so it can be large.
- A new server feed with no article on the server does not show when a Local feed has its title, its URL or a near URL.
  A near URL matches by rule 2 of the [URL rules](spec/main-window.md#refresh).
  This also hides another feed that only has the same title, until the server has an article for it.
  The app gives no sign of a feed that it hides.
- A feed that changes its URL on the server to the URL of a Local feed keeps its old URL, and shows twice.
- A feed that changes both its URL and its name between two syncs can lose its stored articles to another feed.
  [docs/spec/freshrss.md](spec/freshrss.md#feeds-and-sources) names the two cases.
- When the server numbers its feeds anew, two feeds with the same name may not keep their own articles.
- While the server lists no feed, each sync fails, and the app keeps its feeds.
  Subscribe to a feed on the server, or use Remove Source.
- The app finds the folder for feeds with no folder by the name "Uncategorized".
  A server that renames or translates that category gives a folder of that name.
  Nobody checked this on a server.
- A stored article is not fetched again, so a later change of its title or content does not arrive.
- The server replaces some characters in titles with wide look-alikes.
  The app restores `&`, `<` and `>` only.
- A FreshRSS article can end with enclosures, such as a picture or an audio link, that a Local fetch does not show.
- A failed send before Remove Source loses the pending marks.
  Marks that you make during the send count against its 10 seconds.
- When the database fails during a Remove Source, the dialog closes and the source stays, with only a log line.
- With no feed in either source, the "No feeds yet" text can overlap the two source headers in a low window.
  Nobody checked this on a screen.
- The client was built from the answers and the source of one FreshRSS version, 1.31.1, with small test feeds.
- No check of the FreshRSS account ran on Linux.

## macOS app

- The signature is ad-hoc.
  A copy of the bundle from a download may not open on another Mac.
- The bundle names no minimum macOS version.
- The app has no icon on Linux.
- No test builds the bundle, because the tests also run on Linux.
  A change in cargo-bundle shows only in a real build.
- No test sees a drawing that changed without a new `R2S2.icns`, because `iconutil` is a macOS tool.
- The edge of the dark tile has a low contrast against a dark background.
  It is 1.90 to 1 at the top and 1.16 to 1 at the bottom (`docs/design/app-icon/README.md`).

## FreshRSS server

- The backups of the server stay on the same host.
  A lost disk loses the server data.
- The check for a newer FreshRSS version is manual.
  The runbook asks for it once each month.
