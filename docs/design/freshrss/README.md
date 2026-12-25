# FreshRSS account: designs

## Request

R2S2 gets a FreshRSS source that syncs with a FreshRSS server.
This page draws the screens of that source: two dialogs, the error message on the source header,
Remove Source and the menu items.
It does not choose a design.
The owner chooses.

## Rules covered

The Planned rules of [main-window.md](../../spec/main-window.md#planned):

- the File menu items, the disabled actions and the context menu of the FreshRSS header;
- the Add FreshRSS Account dialog;
- the message on the source header;
- Remove Source on the FreshRSS source.

And from [freshrss.md](../../spec/freshrss.md): the pending marks, and the move of a Local feed.

The sync, the Starred list and the feed icons add no new screen.
The toolbar already shows "Syncing…" for a sync.

## States

- **Menus:** no account; an account; no Local feed; a FreshRSS feed, folder or header selected.
- **Add dialog:** empty; `http://` warning; checking; invalid URL; sign-in refused; unreachable; not a FreshRSS API;
  server error with its HTTP status; a 503; certificate failure; long URL.
- **Password dialog:** empty; checking; refused; unreachable; server error; `http://`.
- **Header:** no error; the three errors; selected in a focused and an unfocused sidebar; collapsed;
  sidebar at 180 pixels; a Local source with no feed; a FreshRSS source with no feed;
  a certificate failure; an answer that is not from FreshRSS; a 503; a long translation (C only).
- **Remove Source:** 3, 1 and no pending mark; sending; a mark made during the send;
  a failed send for each cause, with a part count and a singular.

Not drawn: the file dialog of Export OPML, which is the system's, and the first sync, which shows as any sync.

## Project habits

| Habit | Where | Verdict |
|---|---|---|
| A std `Dialog` in its own window, Cancel, Escape closes | `add_feed_dialog.slint` | Kept. |
| The affirmative button is "OK" | `add_feed_dialog.slint`, `rename_folder_dialog.slint` | Broken: "Sign In" names the result. The Apple HIG "Alerts" page and the GNOME HIG "Dialogs" page ask for a verb. |
| A field with a placeholder and no label | `add_feed_dialog.slint` | Broken: three fields need labels that stay (WCAG 3.3.2). |
| The affirmative button is disabled while a field is empty | `add_feed_dialog.slint` | Kept. |
| A dialog has a fixed preferred height | `add_feed_dialog.slint` | Broken: these dialogs grow with their warning and error. |
| Confirmation: Cancel has the focus, "Remove" has no special style | `confirm_remove_dialog.slint` | Kept. The HIG "Alerts" page uses no destructive style for an action the user chose. |
| A disabled menu item shows no reason | main-window.md, Menu bar | Kept, as the spec says. |
| Sidebar rows are 32 pixels apart | main-window.md, Sidebar | Broken by all three: a message in words needs more height. |
| Colors come from `Palette` and `Sel`, with no error red | `common.slint` | Kept. A warning is an icon and words, so it does not depend on color. |

## Common to all designs

### Menus

Renders: [light](renders/menus-light.png), [dark](renders/menus-dark.png).
These are drawings, because the viewer cannot open a std menu.

- **File:** "Add Feed…", "Import OPML…", "Export OPML…", a separator, "Add FreshRSS Account…", "Enter API Password…",
  a separator, "Quit".
- **Context menu of the FreshRSS header:** "Enter API Password…", a separator, "Remove Source".
- **FreshRSS feeds and folders:** "Remove Feed", "Move to Folder" and "Rename Folder…" are listed and disabled.
  The Local header still has no context menu.

The title "Enter API Password…" stays as it is.

### Remove Source

One dialog holds the confirmation, the send and the result.

1. It gives the number of pending marks before Remove.
   With none, the dialog has no such line.
2. Remove checks the pending marks again, and the send takes each mark made until then.
   With none, Remove deletes at once.
3. While it sends, the dialog stays open and shows "Sending 3 marks…".
   The send has its own request, and does not wait for a sync run.
   Cancel aborts: the source stays, and unsent marks stay pending.
4. The user can still mark articles.
   After each batch the send checks again, and sends the new marks, as "Sending 1 more mark…".
   It deletes the source only when no mark is pending.
   All of this takes 10 seconds at most.
5. A sync run that is under way drops its results for a removed source.
6. Quit during the send acts as Cancel.
7. A good send closes the dialog and removes the source.
   A failed send removes the source, and the dialog says why, with "Done".
   At the 10 second limit, it counts the marks that are left.

Items 2 to 6 are New rules, except that the planned rule already asks for the send.

| Light | Dark |
|---|---|
| ![Remove Source, light](renders/removal-light.png) | ![Remove Source, dark](renders/removal-dark.png) |

### Keyboard and screen reader

| Dialog | Initial focus | Enter | Escape |
|---|---|---|---|
| Add | Server URL | Signs in when the button is enabled | As Cancel |
| Enter API Password | Password | The same | As Cancel |
| Remove, confirm | Cancel | Presses Cancel | As Cancel |
| Remove, sending | Cancel | Presses Cancel | Aborts, as Cancel |
| Remove, failed | Done | Closes | Closes |

- During a check, the fields are disabled and Cancel has the focus.
  Cancel or Escape stops the check, saves nothing and closes.
- After a failure, the focus goes to the field that the error is about:
  the URL for an invalid URL, unreachable, not a FreshRSS API and certificate;
  the password for a refused sign-in; "Sign In" for a server error.
  In the password dialog it goes to the password field.
- The error and the progress text are polite live regions (`accessible-live-region`).
  The focused field also takes the error as its accessible description.
- The FreshRSS header has the label "FreshRSS".
  Its accessible description holds the count and the message:
  "57 unread. Sign-in failed. Choose File > Enter API Password. Your marks wait until then."

### Dialog size

A dialog takes its height from its content, and grows when a warning or an error appears.
Text wraps, and is never cut.

### Header messages

| Cause | Full sentence |
|---|---|
| Sign-in | Sign-in failed. Choose File > Enter API Password. Your marks wait until then. |
| Server | The server answered with error 500. Your marks wait for the next sync. |
| Unreachable | R2S2 cannot reach the server. Your marks wait for the next sync. |
| Certificate failure | R2S2 cannot trust the server certificate. Your marks wait for the next sync. |
| Not a FreshRSS answer | No FreshRSS API answers. Check that FreshRSS allows API access. Your marks wait for the next sync. |
| 503 | The server answered with error 503. Check that FreshRSS allows API access. Your marks wait for the next sync. |

A certificate failure is an unreachable server, and an answer that is not from FreshRSS is a server error.
Each has its own sentence.

**Note for planning (unverified):** FreshRSS may answer 503 when API access is off.
A 503 is a server error with its own text: "The server answered with error 503. Check that FreshRSS allows API access."
The header adds that the marks wait.

## Design A: one short line on the header

- **Add dialog:** the takeover notice at the top, a label over each field, errors above the buttons.
- **Password dialog:** "user at URL", and one field.
- **Header message:** an icon and two words under the name: "Sign-in failed", "Server error" or "Server unreachable".
  The row is 48 pixels high.
  A tooltip and the accessible description hold the full sentence.
  A click on the second line selects the source only.

| Dialogs | Sidebar |
|---|---|
| ![A dialogs, light](renders/a-dialogs-light.png) | ![A sidebar, light](renders/a-sidebar-light.png) |
| ![A dialogs, dark](renders/a-dialogs-dark.png) | ![A sidebar, dark](renders/a-sidebar-dark.png) |

- **Readability:** the short line is clear and fits at 180 pixels.
  A long translation would be cut (not drawn).
- **Usability:** the screen does not say how to fix a sign-in error, or that marks wait.
- **Discoverability:** the action is in the File menu. The explanation needs the pointer.
- **Accessibility:** a sighted keyboard user cannot see the full sentence.
  The action itself has a menu path.
- **Platform:** not checked against a guide.
- **Maintainability:** small: one line and one row height.
- **Hidden interactions:** the tooltip (the screen reader description is the other way);
  the context menu (the File menu is the visible way).

## Design B: a block under the header

- **Add dialog:** labels beside the fields, and the takeover notice in a box over the buttons.
- **Password dialog:** the server URL and the user as plain text that wraps, then the password.
- **Header message:** a block under the header row, with a heading and one sentence.
  For a sign-in error it has the button "Enter API Password…", which is a New rule.
  Without the button, the sentence still names the menu item.
  The block stays when the source is collapsed.

| Dialogs | Sidebar |
|---|---|
| ![B dialogs, light](renders/b-dialogs-light.png) | ![B sidebar, light](renders/b-sidebar-light.png) |
| ![B dialogs, dark](renders/b-dialogs-dark.png) | ![B sidebar, dark](renders/b-sidebar-dark.png) |

- **Readability:** good: a heading, then the detail.
- **Usability:** with the button, the fix is one click.
- **Discoverability:** all is on the screen.
- **Accessibility:** the button needs a Tab stop inside the list, which has none today.
- **Platform:** close to the GNOME HIG "Banners" pattern, for an ongoing state with an optional button.
- **Maintainability:** largest: a new row kind that selection, key steps and drags must skip.
- **Hidden interactions:** none.

## Design C: the header holds the full sentence

- **Add dialog:** a label over each field, the takeover notice just above the buttons,
  and each error under the field it is about.
  A server error shows above the buttons.
- **Password dialog:** as A.
- **Header message:** the header row grows, and shows the full sentence with an icon.
  It has no tooltip and no button.
  The chevron, the title and the count stay on the first line.
  It is one row. A click on the first line selects the source, and expands or collapses it, as today.
  A click on the message selects the source only.

| Dialogs | Sidebar |
|---|---|
| ![C dialogs, light](renders/c-dialogs-light.png) | ![C sidebar, light](renders/c-sidebar-light.png) |
| ![C dialogs, dark](renders/c-dialogs-dark.png) | ![C sidebar, dark](renders/c-sidebar-dark.png) |

- **Readability:** the whole message is visible, but it takes 3 to 5 lines at 180 pixels, and 6 for the long translation.
- **Usability:** the screen says how to fix it. An error sits next to its field.
- **Discoverability:** all is on the screen, and the fix is named.
- **Accessibility:** no hover, and no new Tab stop.
- **Platform:** not checked against a guide.
- **Maintainability:** moderate: a row height that follows wrapped text, a first line that stays at the top,
  and two click areas in one row.
- **Hidden interactions:** none.

## Contrast

Sampled from the renders, as WCAG ratios.
Text needs 4.5:1, and an icon or a control mark needs 3:1.

| Pair | Designs | Light | Dark |
|---|---|---|---|
| Body text, warning text and icon on a dialog | all | 17.01 | 17.04 |
| Secondary hint text | all | 8.36 | 8.78 |
| Placeholder | all | 5.73 | 9.53 |
| "Sign In" and "Done" on the primary button | all | 6.31 | 11.67 |
| Header message on a plain row | A, C | 17.01 | 17.04 |
| Header message on the focused selection | A, C | 6.31 | 11.67 |
| Header message on the unfocused selection | A, C | 13.32 | 11.90 |
| Block heading / detail text | B | 15.73 / 8.03 | 13.97 / 7.59 |
| Button label in the block | B | 17.01 | 11.73 |
| Block border (decoration) | B | 3.33 | 1.27 |
| **Field border against the dialog (Slint's style)** | all | **1.11, fails** | **1.48, fails** |
| Disabled button label (exempt) | all | 2.58 | 3.32 |
| Disabled menu item (exempt) | all | 2.66 | 3.35 |

## Limits the owner must accept

- **Field borders fail 3:1** in both themes, in all designs.
  The designs keep the std `LineEdit` of the style. Each field has a visible label.
- **Large text is not supported.**
  The app and these designs use fixed pixel sizes.
- **A screen reader may get nothing.**
  The build warns "Accesskit disabled for winit 0.31 port". I did not check its effect.

## Custom components

- A: a second line in the header row.
- B: a message block row, with a std `Button`.
- C: wrapping text in the header row.
- All: the dialogs use std `Dialog`, `LineEdit`, `Button` and `Spinner`.

## Comparison

| Priority | A | B | C |
|---|---|---|---|
| Readability | Short, partial | Full, boxed | Full, tall |
| Usability | Fix not shown | One click | Fix named |
| Discoverability | Detail on hover | On screen | On screen |
| Light and dark | Borders fail | Borders fail | Borders fail |
| Accessibility | Hover detail | New Tab stop | No new stop |
| Platform | Unchecked | Banner-like | Unchecked |
| Maintainability | Small | Largest | Moderate |

## Recommendation

C, because it shows the whole message in words with no hover, no new control and no new row kind.
Its renders, with Remove Source and the menus above, are the complete recommended design.

## New rules

The spec does not give these.
I did not write them into it.

All designs:

1. The source and its header are named "FreshRSS".
2. The URL field takes the web address of FreshRSS, and the app adds the API path.
   An address with no scheme gets `https://`.
3. "Sign In" is disabled until each field of its dialog has text.
4. Cancel or Escape during a check stops it and saves nothing.
5. The dialog error texts, for each cause in "States".
   A certificate that the system does not trust is refused, with no way to accept it.
6. The password dialog names the server and the user, and shows the `http://` warning.
7. The header texts. A certificate failure counts as unreachable.
   An answer that is not from FreshRSS counts as a server error.
   Each of the two has its own sentence, and so does a 503, which names the API access setting.
8. The accessible description of the header holds the count and the full sentence.
9. The focus, Enter, Escape and live region rules above.
10. A dialog grows to fit its warning and error.
11. The File menu order and its two separators.
12. The Remove Source confirmation gives the number of pending marks.
    Remove checks them again, and sends each mark made until then.
13. The dialog stays open while it sends.
    The send has its own request, and does not wait for a sync run.
    Cancel, Escape and closing the window abort: the source stays, unsent marks stay pending,
    and marks already sent stay sent.
14. After each batch the send checks for pending marks, the ones made while it runs included.
    It deletes the source only when none is pending.
    All of this stops 10 seconds after the send starts, at most.
    A sync run that is under way drops its results for a removed source.
15. Quit during the send aborts it.
16. The failed send texts, for each cause, with the part count and the singular.
    The count is of the marks that are left.
17. Export OPML that cannot write its file says "R2S2 could not save the OPML file." with the system's reason.
    A file that was there before stays as it was.

One design only:

18. A: a header with a message is 48 pixels high, and has a tooltip with the full sentence.
    A click on its second line selects the source, and does not expand or collapse it.
19. B: the block is not a row for selection, key steps or drags, and shows while the source is collapsed.
20. B: the button "Enter API Password…" in the block.
21. C: a header with a message grows with its wrapped text.
    The chevron, the title and the count stay on the first line.
    A click on the message selects the source, and does not expand or collapse it.

Rules 18 and 21 change the 32 pixel row line of the Sidebar section, and so does the block of B.
They also change its line "A click on a source row selects the source, and expands or collapses it."

Not a rule of any design, but the owner may want it: after a failed send, offer "Keep Source".
The planned rule says the app says so and then deletes, so the designs do that.

## Risks

- **The message can be out of view.** The FreshRSS source comes after Local.
  A long Local list scrolls its header away, and a hidden sidebar hides it.
- **Row height.** `feed_list.slint` assumes 32 pixels per row in `row-at`,
  and draws the drop mark at `block-start * 32px`.
  Drop targets are all Local, above the FreshRSS header, so both should stay right. A test must prove it.
  The `ListView` scroll, `ensure-row-visible` and the scrollbar size with unequal rows are not checked.
- **No feeds at all.** The centered "No feeds yet" text shares the sidebar with two headers and a tall message.
  In a short window they may overlap.
- **Dialog growth.** I did not check that an open Slint dialog grows when an error appears.
  If it does not, the dialog must reserve the space.
- **Lost marks.** A failed send deletes marks with the source.
  Cancel is the only way to keep them, before the send ends.
- **The send beside a sync run.** Both talk to the server at the same time.
  A test must prove that the run writes nothing for a removed source.
  How the sync thread runs the two at once is not checked.
- **Marks during the send.** The last check and the delete must leave no gap for a new mark.
  A user who marks without a pause can use up the 10 seconds, and then loses the marks that are left.
- **A second removal.** Today a second removal dialog hides the first.
  It must not drop a running send.
- **Takeover.** The notice does not name the feeds that move, and the move cannot be undone.
- **Dialogs are separate windows.** The main window stays usable behind them.
  I did not check whether the app can make one modal.

## Not checked

- The real std `Dialog` window: the renders draw its frame and put std widgets inside it.
- The spinner's motion, the native menu bar, Linux and the focus moves.
- The sidebar rows are a copy of `feed_list.slint`, not the real component.
- I read only the Apple HIG "Alerts" page, the GNOME HIG "Dialogs" and "Banners" pages,
  and FreshRSS ["Mobile access"](https://freshrss.github.io/FreshRSS/en/users/06_Mobile_access.html) for the API password.

## Render

`render.sh` draws each PNG with `slint-viewer`, in `fluent-light` and `fluent-dark`.

## Chosen

The owner chose design B, the block under the header with the "Enter API Password…" button.
The owner gave no reason.
The designs and the weighing above stay as the record of what was weighed.

- **Renders:** `b-dialogs-*`, `b-sidebar-*`, `removal-*` and `menus-*`.
- **New rules accepted:** 1 to 17, 19 and 20.
  Rules 18 and 21 do not apply, because A and C are not chosen.
- **Remove Source:** no "Keep Source" after a failed send. The planned rule stays.
- **Limits accepted:**
  - the field borders of the std style are faint, and fail 3:1;
  - large text is not supported;
  - screen reader support is not checked.
