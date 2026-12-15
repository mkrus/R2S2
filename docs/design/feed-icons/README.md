# Feed icons: sidebar rows and article list rows

This is the design record for the planned rules "Feed icons", "Sidebar rows" and "Article list rows" in `docs/spec/main-window.md`.
It holds three designs, the renders of each, and a list of what each one costs.
The owner chooses.

## The request

> change the list of items to look closer to this [Image #1]. Only use source icons if a folder is selected (not a single feed where all the icons would be the same)
>
> change the subscription list to look closer to this [Image #2]. Use the source icons

The two reference images show the target.
The article list has a gutter, a square site icon, a top line with the feed name and the time, then a bold title and a gray summary on 3 lines.
The sidebar has a folder icon with a chevron, feed rows with the icon of the site, and a rounded selection that sits inside the pane.

## Choices for the owner

The three designs A, B and C differ only in scale.
Every other choice is separate, and applies to any scale.
All renders of A, B and C (`a-*`, `b-*`, `c-*`) carry one shared look: the icon as given, and a generic glyph for no icon.
The looks that differ are in the `looks-*` sheets and in two named renders: `a-letter-main-*` (letter tile) and `b-tile-main-*` (light backing tile).

| # | Choice | Options | Recommendation | Look at | Spec change? |
|---|---|---|---|---|---|
| 1 | Scale | A: icon 46, sidebar pitch 32.<br>B: icon 40, pitch 30.<br>C: icon 32, pitch 28 | A | `a-main-*`, `b-main-*`, `c-main-*` | No: the spec leaves sizes to this record |
| 2 | No-icon look | A generic feed glyph, or a letter tile | Glyph | `looks-*`, `a-letter-main-*` (letter), `a-main-*` (glyph) | No: the spec leaves it to this record |
| 3 | Site-icon look | As given, on a light tile, with a 1 pixel ring, or on a field behind every icon | As given | `looks-*`, `looks-small-*`, `b-tile-main-*` (tile), `g-ring-main-*` (ring) | The ring and the field: the spec names two looks |
| 4 | Icon that is not square | Whole in the square, cropped to fill, or whole on a field | Whole on a field | `g-edge-*`, `a-edge-*`, `a-edge-crop-*` | Yes: a new rule |
| 5 | Enlargement cap | No cap, or at most 2 times the stored size | No cap | `a-edge-cap-*`, `looks-small-*` | Yes: a new rule |
| 6 | Read title color | Secondary color (the spec today), or the text color | The text color | `g-main-*`, `g-read-secondary-*` | Yes: one Behavior line |
| 7 | Sidebar minimum width | 140 pixels (the spec today), or 180 | 180 | `g-narrow-*`, `g-narrow-180-*` | Yes: one Layout line |

Choices 1 and 2 stay within the planned rules.
The recommended mix, `g-*`, is the sizes of A, the glyph, the icon as given, whole on a field, and a read title in the text color.
The recommendation also includes the 180 pixel sidebar minimum (choice 7), and no cap.
The `g-narrow-180-*` renders show the 180 pixel sidebar.
The `g-narrow-*` renders show the mix at 140 pixels, which is the spec today.
The recommended mix already needs spec edits for choices 4 and 6.
The cheapest path has one scale, one look and the planned rules, with no spec edit and the 140 pixel minimum.

## Rules it covers

All rules are in the "Planned" section of `docs/spec/main-window.md`.
The owner's decisions that bear on the look are these.

1. Article list icons show while the selected sidebar row is a folder, "Unfiled" or a source header.
   A single feed shows no icons and no icon gutter.
2. Article row: a top line with the feed name at the left and the time or date at the right, then the title and the summary on 3 lines.
   One layout in every view, and a fixed height of about 90 pixels.
3. Times: "20:05" for today, "Jun 05, 2024" for any other day.
4. The unread dot stays, in a narrow gutter before the icon, or before the text when there is no icon.
   An unread title is bold, a read title regular.
5. Sidebar: the feed icon on feed rows, a folder icon on folder rows and "Unfiled", rows tall enough for the icons, a rounded selection inset from the pane edges, one font weight for folders and feeds.
   Source header rows stay as they are.
   The rules hold with one source and with two or more.
6. The folder icon follows the chevron in every state.
   A feed icon keeps its own colors.
7. Icons are decorative: no accessible label and no role.
8. The stored icon is at most 128 by 128 pixels.

The spec leaves these open, and the designs settle them:

- the no-icon look: a generic feed glyph, or a letter tile;
- the look of a site icon: as the site gives it, or on a light backing tile;
- the row height near 90 pixels, the icon sizes, the gutter and dot sizes, and the sidebar row heights.

## States

Every design shows these states, in the light and dark Fluent styles.
Each also has a Cupertino render of the main state, because the owner works on macOS.
Each render is 920 pixels high, so that about 10 article rows show.

| State | What it shows | Renders |
|---|---|---|
| Main | Two sources, the folder "Tech" selected, the list has focus, a selected article, mixed icons | `*-main-*` |
| Single feed | A feed is selected: the list has no icons and no icon gutter, and the dot gutter stays | `*-single-*` |
| One source | No source header: folders and feeds one level up, the same rows | `*-one-source-*` |
| Narrow | The minimum widths: sidebar 140 and list 160 | `*-narrow-*` |
| Narrow, wider sidebar | Sidebar 180 and list 160, the option of choice 7 | `*-narrow-180-*` |
| Sidebar focus, a feed | A feed row is selected with focus: the feed icon keeps its colors, the list shows no icons | `*-side-feed-*` |
| Sidebar focus, a folder | A folder row is selected with focus: the folder icon and chevron take the selected-row text color | `*-side-folder-*` |
| Folder with one feed | A folder that holds one feed is selected: the list still shows icons | `g-one-feed-folder-*` |
| Letter tile and light tile | The look variants of A and B | `a-letter-main-*`, `b-tile-main-*` |
| Source selected | A source header is selected with focus: rounded inset selection, no icon | `a-source-*`, `g-source-*` |
| Edge cases | An article with no date, a title of 4 lines or more, feed names that start with an emoji, a CJK character or an address, and icons stored at 16 by 16, 32 by 32 and 128 by 48 | `*-edge-*` |
| macOS look | The main state in the Cupertino style | `*-cupertino-main-*` |
| Looks | The no-icon looks and the three site-icon looks, on the pane and on a selected row | `looks-*`, and `looks-cupertino-*` for macOS |
| Small icons | The 16, 32 and 128 by 48 icons at each size, with each look and rule | `looks-small-*` |
| Read title | The read title in the text color (A), and in the secondary color (G) | `a-read-full-*`, `g-read-secondary-*` |
| Non-square and small icon rules | Cropped, on a field, and capped | `a-edge-crop-*`, `a-edge-field-*`, `a-edge-cap-*` |
| Ring look | The recommended mix with a ring | `g-ring-main-*`, `g-ring-edge-*` |
| Recommended mix | The sizes of A with the glyph look, the field rule and the read title in the text color | `g-*` |

The sample data shows these cases in the main state:

- a long title that takes all 3 lines, so the summary is hidden;
- a short title that leaves 2 lines for the summary;
- an article with an empty summary, which shows the title alone;
- a feed name that is too long, so the name is cut and the date shows whole;
- a time ("20:05") and dates ("Dec 14, 2026");
- a read row and an unread row;
- site icons that are dark, transparent, white on a transparent field, and white-backed, plus feeds with no icon;
- a 16 by 16 icon ("Tiny Notes"), a 32 by 32 icon ("Mid Mail") and a non-square icon ("Wide Angle"), stored at their own size, as the spec says.

States that the renders do not draw:

- Empty list, first run and loading: the placeholder text and the missing loading state do not change.
- Large text: Slint has no system text scale here, so it is not drawn.
  See "Risks".
- Hover: a screenshot cannot hover.
- The scrollbar: the renders use plain layouts and omit the `ListView` scrollbar.
  See "Risks".
- The row context menus do not change.

The renders have no pane header, no toolbar and no article view.
They are not part of this change.
The window of each render is the two panes at the default widths, 220 and 320 pixels.

## Project habits and the verdict on each

| Habit | Verdict | Reason |
|---|---|---|
| Colors from `Palette`, no fixed colors | Kept, with one exception | The light backing tile is a fixed `#F5F5F7` in both themes, by the nature of the option.<br>A tile that follows the theme would be dark in dark mode and would not fix a dark icon |
| Secondary text is the text color at 70% alpha | Kept | 8.4:1 in light and 8.9:1 in dark on the pane |
| The selected-row text is black or white by the lightness of the accent (`Sel.text`) | Kept | The icons that follow the text color use it too: the folder icon, the chevron, the glyph and the letter |
| Unfocused selection is the text color at 12% over the pane | Kept | Used for both panes, and now rounded in the sidebar |
| Lucide icons from the repo, with their license | Kept for the chevrons | `folder.svg` and `rss.svg` are stand-ins in `icons/stand-in/`, drawn from memory.<br>The app's `crates/r2s2-slint/ui/icons/lucide/` has no folder or rss file, and no upstream copy is on this computer.<br>The code must take both from the upstream Lucide set, with its license file |
| Full-width selection in the article list | Kept | The spec asks for a rounded inset selection only in the sidebar |
| Hairline under each article row (`Palette.border`) | Kept | It carries no meaning: the row gap and the row text do the work.<br>The dark border has about 1.3:1 |
| The dot space stays on a read row | Kept | The titles line up |
| Chevron slot of 24 pixels, chevron icon 14 pixels | Kept | Meets the 24 pixel target of WCAG 2.5.8 |
| Bold folder titles (700), regular feed titles | Broken | The spec asks for one weight for both |
| Sidebar rows of 28 and 26 pixels | Broken | The icons need 28 to 32 pixels |
| An empty 24 pixel chevron slot on a feed row, and a 16 pixel indent step | Broken | The owner's sidebar reference has no empty slot on feed rows.<br>A feed row now has no slot and a 12 pixel step.<br>Its icon sits 10 pixels right of the icon of its folder.<br>The folder and source chevron keep the 24 pixel target |
| Feed name dropped below 240 pixels | Broken | The spec removes the threshold.<br>The name is cut with an ellipsis instead |
| A 12 pixel time, a 13 pixel title | Kept | The same sizes as today |

No outside guide was used.
The profile names only Slint std-widgets in the platform style.
The sidebar sizes come from the owner's reference image.
Its rows are about 32 pixels high at 1x, and its icons about 20 pixels.
The article icon in that image is about 48 pixels at 1x, and the row about 86.

## The three designs

The three designs differ in the scale of the icons.
The looks are separate choices, drawn in "Choices that do not depend on the scale".
The `looks-*` renders show the looks at both sizes: as given, ring, backing tile, glyph and letter.
The sheet draws eight stand-in icons made for this record: dark, transparent, white on transparent, white-backed, and more.

### Sizes

| Size | A | B | C |
|---|---|---|---|
| Article row | 90 | 90 | 90 |
| Article icon, as given | 46, radius 8 | 40, radius 7 | 32, radius 6 |
| Article icon on a light tile (look variant) | 46 tile, 35 art | 40 tile, 30 art | 32 tile, 24 art |
| Gutter, dot | 20, 8 | 18, 8 | 16, 7 |
| Gap between the icon and the text | 10 | 10 | 10 |
| Row padding: top, bottom, right | 10, 10, 12 | 10, 10, 12 | 10, 10, 12 |
| Text column, default list width (320) | 232 | 240 | 250 |
| Text column, minimum list width (160) | 72 | 80 | 90 |
| Sidebar row pitch, folder and feed | 32 | 30 | 28 |
| Sidebar selection height | 30 | 28 | 26 |
| Sidebar source row pitch | 32 (as today) | 32 | 32 |
| Sidebar icon, as given | 20, radius 5 | 18, radius 4 | 16, radius 4 |
| Sidebar selection | inset 6, radius 6, 2 pixels between rows | same | same |
| Look in every scale render | as the site gives it, glyph for no icon | same | same |

All sizes are in logical pixels.
The row text is the same in all three.
The top line is 12 pixels, with the feed name semi-bold and the time regular.
The title and the summary are 13 pixels.
The top line is 16 pixels high, so the 3 text lines start at 28 pixels.
In the viewer one line of 13 pixel text is about 15 pixels.
So the 3 lines end at about 73, and the row of 90 leaves 17 pixels.
A folder or source row keeps a 24 pixel chevron slot.
A feed row has no slot.
Its icon sits 10 pixels to the right of the icon of its folder, and each level indents 12 pixels.
The letter is at least 12 pixels at every tile size, the smallest text size, so it fills a 16 pixel tile.

### Design A: large icons

The icon is 46 pixels, and the sidebar rows have a pitch of 32 pixels, with a selection of 30 and a 20 pixel icon.
It is the closest to the owner's reference image in size.
The renders of A draw the icon as given, and a glyph for a feed with no icon.
The look variant with a letter tile is `a-letter-main-*`.

| Light | Dark |
|---|---|
| ![A main, light](renders/a-main-light.png) | ![A main, dark](renders/a-main-dark.png) |
| ![A single feed, light](renders/a-single-light.png) | ![A single feed, dark](renders/a-single-dark.png) |
| ![A one source, light](renders/a-one-source-light.png) | ![A one source, dark](renders/a-one-source-dark.png) |
| ![A narrow, light](renders/a-narrow-light.png) | ![A narrow, dark](renders/a-narrow-dark.png) |
| ![A narrow with sidebar 180, light](renders/a-narrow-180-light.png) | ![A narrow with sidebar 180, dark](renders/a-narrow-180-dark.png) |
| ![A sidebar focus on a feed, light](renders/a-side-feed-light.png) | ![A sidebar focus on a feed, dark](renders/a-side-feed-dark.png) |
| ![A sidebar focus on a folder, light](renders/a-side-folder-light.png) | ![A sidebar focus on a folder, dark](renders/a-side-folder-dark.png) |
| ![A source header selected, light](renders/a-source-light.png) | ![A source header selected, dark](renders/a-source-dark.png) |
| ![A edge cases, light](renders/a-edge-light.png) | ![A edge cases, dark](renders/a-edge-dark.png) |
| ![A macOS look, light](renders/a-cupertino-main-light.png) | ![A macOS look, dark](renders/a-cupertino-main-dark.png) |

Pros and cons of the scale:

1. Readability: the icon is large, and the text column is 232 pixels at the default list width.
   A title of 80 characters takes 3 lines.
   At the minimum list width the text column is 72 pixels.
2. Usability: the sidebar rows are 32 pixels, an easy target.
3. Discoverability: nothing is hidden, and nothing is new.
4. Light and dark: both drawn.
5. Accessibility: icons are decorative, so the 3:1 rule for graphics does not apply to them.
   The text pairs are 4.5:1 or more in Fluent and Cupertino.
   The unread dot is a shape, held to 3:1 and not to 4.5:1.
6. Platform conformance: the sidebar pitch of 32 pixels and the 20 pixel icon match the reference image, whose pitch is about 32.
   This holds for size only.
   The reference's TidBITS icon sits on a visible tile, so it is not shown that the icon as given matches the reference.
7. Maintainability: the same components as B and C.
   Only the sizes change.

Weakness: it uses the most space, and it enlarges a small favicon the most (2.9 times for 16 pixels).

### Design B: medium icons

The article icon is 40 pixels with no inset, and the sidebar rows have a pitch of 30 pixels, with a selection of 28 and an 18 pixel icon.
The renders of B draw the icon as given, and a glyph for a feed with no icon.
The look variant with a light backing tile is `b-tile-main-*`: the tile is 40 pixels, the icon inside it is 30, and the sidebar art is about 14.

| Light | Dark |
|---|---|
| ![B main, light](renders/b-main-light.png) | ![B main, dark](renders/b-main-dark.png) |
| ![B single feed, light](renders/b-single-light.png) | ![B single feed, dark](renders/b-single-dark.png) |
| ![B one source, light](renders/b-one-source-light.png) | ![B one source, dark](renders/b-one-source-dark.png) |
| ![B narrow, light](renders/b-narrow-light.png) | ![B narrow, dark](renders/b-narrow-dark.png) |
| ![B narrow with sidebar 180, light](renders/b-narrow-180-light.png) | ![B narrow with sidebar 180, dark](renders/b-narrow-180-dark.png) |
| ![B sidebar focus on a feed, light](renders/b-side-feed-light.png) | ![B sidebar focus on a feed, dark](renders/b-side-feed-dark.png) |
| ![B sidebar focus on a folder, light](renders/b-side-folder-light.png) | ![B sidebar focus on a folder, dark](renders/b-side-folder-dark.png) |
| ![B edge cases, light](renders/b-edge-light.png) | ![B edge cases, dark](renders/b-edge-dark.png) |
| ![B macOS look, light](renders/b-cupertino-main-light.png) | ![B macOS look, dark](renders/b-cupertino-main-dark.png) |

Pros and cons of the scale:

1. Readability: the text column is 240 pixels, and 80 at the minimum list width.
   The icon is 40 pixels in the article list and 18 in the sidebar.
2. Usability: the sidebar rows are 30 pixels.
3. Discoverability: as A.
4. Light and dark: as A.
5. Accessibility: as A.
6. Platform conformance: between A and C in size.
7. Maintainability: as A.

Weakness: it sits between A and C and has no strong point of its own.
It enlarges a 16 pixel favicon 2.5 times, and a 32 pixel icon 1.25 times.
With the tile look, the 14 pixel art in the sidebar is the smallest of any design.

### Design C: small icons

The article icon is 32 pixels, and the sidebar rows are 28 pixels with a 16 pixel icon.
It keeps the most room for text.
Today's article rows are 48 pixels high and these are 90, so every scale changes the density.
The renders of C draw the icon as given, and a glyph for a feed with no icon.

| Light | Dark |
|---|---|
| ![C main, light](renders/c-main-light.png) | ![C main, dark](renders/c-main-dark.png) |
| ![C single feed, light](renders/c-single-light.png) | ![C single feed, dark](renders/c-single-dark.png) |
| ![C one source, light](renders/c-one-source-light.png) | ![C one source, dark](renders/c-one-source-dark.png) |
| ![C narrow, light](renders/c-narrow-light.png) | ![C narrow, dark](renders/c-narrow-dark.png) |
| ![C narrow with sidebar 180, light](renders/c-narrow-180-light.png) | ![C narrow with sidebar 180, dark](renders/c-narrow-180-dark.png) |
| ![C sidebar focus on a feed, light](renders/c-side-feed-light.png) | ![C sidebar focus on a feed, dark](renders/c-side-feed-dark.png) |
| ![C sidebar focus on a folder, light](renders/c-side-folder-light.png) | ![C sidebar focus on a folder, dark](renders/c-side-folder-dark.png) |
| ![C edge cases, light](renders/c-edge-light.png) | ![C edge cases, dark](renders/c-edge-dark.png) |
| ![C macOS look, light](renders/c-cupertino-main-light.png) | ![C macOS look, dark](renders/c-cupertino-main-dark.png) |

Pros and cons of the scale:

1. Readability: the text column is 250 pixels, and 90 at the minimum list width.
   The 16 pixel sidebar icons hold little detail, and many look like colored dots.
2. Usability: the 28 pixel sidebar rows pass the 24 pixel target.
   An icon this small is a weak cue for a quick scan.
3. Discoverability: as A.
4. Light and dark: as A.
5. Accessibility: as A.
6. Platform conformance: the least like the reference image.
7. Maintainability: as A.

With the whole-in-the-square rule, "Wide Angle" is only an orange tip at 32 pixels and at 16 pixels, the worst of the three.
The field rule helps only a little at this size.

Weakness: the icons are small, so they are a weaker cue than the owner's reference shows.
It enlarges a 16 pixel favicon 2 times, and a 32 pixel icon not at all.

## Choices that do not depend on the scale

These choices are the owner's.
They apply to any of the three designs.
The renders draw them at the sizes of A.

### Site-icon looks

The spec names two looks: as the site gives it, and on a light backing tile.
This record adds two more: a ring, and a field.
The ring is the icon as given, with a 1 pixel ring in the text color at 20%.
The field is a tile in the text color at 12% behind every icon, so every icon has the same tile shape.
Neither needs a fixed color.
The `looks-*` sheets (light, dark and Cupertino) show all four.
The `looks-small-*` sheets show them for small icons.
The ring also shows in `g-ring-main-*` and `g-ring-edge-*`, and the light tile in `b-tile-main-*`.
The field has no other render.

| Look | What it does | Weakness |
|---|---|---|
| As given | The icon shows as it is, like the reference | It cannot guarantee a visible icon: a dark glyph on a transparent field is 1.09:1 on the dark pane, and a white one is 1.04:1 on the light pane |
| Ring | The ring frames the icon, so a vanished icon still shows its square and the rows line up | It does not make the glyph visible.<br>The ring is 1.6:1 on the light pane and 1.9:1 on the dark pane, and it adds a thin line to every icon.<br>A square ring around a round icon, such as "Mid Mail", leaves empty corners |
| Field | Every icon gets the same tile shape, and the colors of the icon do not change | It does not make a dark glyph readable: the field is only about 1.3:1 from it.<br>A field is also a tile, so it can look like the no-icon placeholder |
| Light backing tile | The glyph shows in both themes | A fixed light color, 15.7:1 to the dark pane, less art, and a white glyph is lost |

The ring, the field and the tile cost a spec line each, except the tile, which the spec names.
For example: "A site icon shows with a 1 pixel ring in the text color at 20%."

At the minimum list width the feed name is only "…", so the icon is the only identifier.
An icon that vanishes in one theme then identifies nothing.
See the `*-narrow-*` renders.

### Icons that are not square

The spec keeps the aspect of the stored icon, so a wide or tall icon is possible.
Three rules are drawn, in the article list and in the sidebar.
`a-edge-*` draws the whole icon in the square, `a-edge-crop-*` draws the crop, and `a-edge-field-*` and `g-edge-*` draw the field.

| Rule | What it does | Weakness |
|---|---|---|
| Whole in the square | The icon shrinks to fit the square, and the rest is empty | A wide icon is small, such as 46 by 17 pixels, and its ends can vanish |
| Cropped to fill | The center fills the square | It cuts the sides of a wordmark, so "Wide Angle" shows only two of its four marks |
| Whole on a field | The icon fits whole on a field in the text color at 12%, the same field as the no-icon tile | The field is a tile, so a wide icon looks like a placeholder with a mark on it |

The field and crop rules are new rules.
The field keeps the whole mark and the shape of the row, and the crop loses the meaning of the mark.

### Scaling and small favicons

The renders and the app use the Slint default `image-rendering: smooth`, which is linear interpolation.
A 16 pixel icon at 46 pixels is soft, with visible steps (the "Tiny Notes" rows).
The option `pixelated` gives hard blocks and is not drawn.

The candidate order of the spec puts `apple-touch-icon` first.
Such an icon is usually 120 to 180 pixels, and is stored at 128.
So a 16 or 32 pixel icon is the fallback case, from `rel=icon` or `/favicon.ico`.
It is less common than a large icon, and it still happens.

An enlargement cap is an option for the owner.
An icon is drawn at 2 times its stored size at most, centered on a field in the text color at 12%.
The `a-edge-cap-*` renders and `looks-small-*` show it at 46 and 20 pixels.
A 16 pixel icon is then 32 pixels in A's 46 pixel square, and a 32 pixel icon is unchanged.
The cost: a small icon looks smaller than its neighbors and sits in a tile.
A row then mixes a capped icon on a gray tile with uncapped icons that have none.
It is a new rule, and the factor 2 is a suggestion.

How the scales weigh a small favicon:

| Scale | Enlarges a 16 pixel icon | Enlarges a 32 pixel icon |
|---|---|---|
| A | 2.9 times | 1.4 times |
| B | 2.5 times | 1.25 times |
| C | 2 times | 1 time |

### Read rows

Today a read title is regular and in the secondary text color.
The summary is regular and in the secondary text color at the same size.
So in a read row they differ only by their position (`g-read-secondary-*`, the "Firefox 162" row).
The variant `a-read-full-*` and the recommended mix `g-main-*` draw a read title in the text color, regular, with the summary still secondary.
A read title and an unread title then differ in weight, and a read title and the summary differ in color.
This changes the Behavior line "A read title is regular, in the secondary text color", so it is the owner's choice.
The owner's reference image does not show a read row, so it cannot say what the owner wants.

### A selected source header

The `a-source-*` and `g-source-*` renders show the source header "Local" selected, with focus.
It has the rounded inset selection and no icon.
The article list shows icons, as for a folder.
The title keeps its 14 pixel, 800 weight.

## Contrast

The numbers come from the pixels of the Fluent and Cupertino renders, and use the WCAG relative luminance.
Fluent colors are the pane `#FAFAFA` and `#1C1C1C`, and the accent `#005FB8` in light and `#60CDFF` in dark.
Cupertino colors are the pane `#F0F0F0` and `#262626`, and the accent `#326CCF` in both themes.
That accent is the accent of this Mac in the viewer.
The Cupertino text colors come from `styling.slint` of the Slint checkout: `#1C1C1E` and `#F2F2F7`.
So the Cupertino numbers are computed from those colors and the measured accent, not read from text pixels.
The real accent follows the system, so the accent pairs need a new check for another accent.

| Pair | Fluent light | Fluent dark | Cupertino light | Cupertino dark | Used for |
|---|---|---|---|---|---|
| Title (text color) on the pane | 16.8 | 17.0 | 14.9 | 13.6 | Unread title, folder and feed titles, read title in the text color |
| Secondary text (70% alpha) on the pane | 8.4 | 8.9 | 5.9 | 7.4 | Feed name, time, summary, read title, count, chevron, folder icon |
| Title on the unfocused selection | 13.2 | 11.9 | 11.8 | 9.6 | Selected row in a pane that has no focus |
| Secondary text on the unfocused selection | 7.3 | 6.8 | 5.2 | 5.6 | Same |
| Selected-row text on the accent | 6.3 | 11.7 | 5.0 | 5.0 | Selected row with focus, and the dot, folder icon and chevron on it |
| Unread dot (accent) on the pane | 6.0 | 9.5 | 4.4 | 3.0 | Unread dot on a normal row (a shape: 3:1 is the target) |
| Letter or glyph (70% alpha) on the no-icon tile | 7.3 | 6.8 | 5.2 | 5.6 | No-icon tile on the pane |
| Letter or glyph on the no-icon tile on a focused selected row (tile is selected-row text at 6%) | 5.6 | 10.3 | 4.5 | 4.5 | No-icon tile on the accent |
| Letter or glyph on the no-icon tile on an unfocused selected row (tile is text at 8%) | 6.6 | 5.6 | 4.8 | 4.7 | No-icon tile on the unfocused selection |
| No-icon tile on the pane | 1.33 | 1.43 | 1.26 | 1.42 | The tile edge, which is decorative |
| Unread dot (accent) on an unfocused selection | 4.6 | 6.6 | 3.5 | 2.1 | Cupertino dark is existing behavior, listed in `docs/known-gaps.md`, with no fix drawn |
| Light backing tile on the pane | 1.04 | 15.7 | 1.05 | 13.9 | B only: the border (text at 20%) is 1.6, 1.9, 1.5 and 1.85 |

A focused selected row uses the selected-row text color for the feed name, the time and the summary.
So they meet 4.5:1 there: 6.3, 11.7, 5.0 and 5.0.

Two tile values were too low at first.
With the tile at 22% on a focused selected row, the letter had 4.0:1 in Fluent light.
At 14% it still had 3.9:1 in Cupertino.
So that tile is 6%, and it is almost the color of the row.
With the tile at 12% on an unfocused selected row, the letter had 4.3:1 in Cupertino dark.
So that tile is 8%.
The glyph or letter carries the look in both cases.
The Cupertino dark unread dot on the pane has 3.0:1, the minimum for a shape.

Site icons are decorative, so they have no contrast target.
These numbers show how well the stand-in icons stay visible on the Fluent panes:

| Stand-in icon | On the light pane | On the dark pane | On a light backing tile |
|---|---|---|---|
| Dark glyph, transparent field | 15.0 | 1.09 (vanishes) | 14.4 |
| White glyph, transparent field | 1.04 (vanishes) | 17.0 | 1.09 (vanishes) |
| Dark opaque tile | 8.6 | 1.9 | 8.2 |
| Black opaque tile | 19.2 | 1.2 | 18.4 |
| Purple glyph, transparent field | 7.0 | 2.3 | 6.7 |

On the Cupertino panes the dark glyph has 13.7 in light and 1.03 in dark.
The white glyph has 1.14 in light and 15.1 in dark.
A transparent icon with a dark glyph is a common case, and the dark theme loses it as given.
A backing tile saves it, and loses a transparent icon with a white glyph in both themes.
No look covers both.

## Comparison

The comparison has two parts, because the scale and the looks are separate choices.

### Scales

| Aspect | A | B | C |
|---|---|---|---|
| Article icon, sidebar icon | 46, 20 | 40, 18 | 32, 16 |
| Sidebar pitch, selection | 32, 30 | 30, 28 | 28, 26 |
| Text column, default and minimum list width | 232 and 72 | 240 and 80 | 250 and 90 |
| Sidebar name room at 140 pixels (feed row) | About 2 to 5 letters | About 2 to 5 letters | About 3 to 6 letters |
| A 16 pixel favicon (the fallback case) | Enlarged 2.9 times | Enlarged 2.5 times | Enlarged 2 times |
| Match to the reference image in size | Closest | Between | Smallest |
| Maintainability | Same components | Same | Same |

At the default width the three scales read about the same, and the scale trades icon size against text room.
At the minimum list width they differ: the text columns are 72, 80 and 90 pixels.
A pays the most: its title breaks inside words, such as "SoundSour" and "ce 6.3", and it hides the feed name beside a date.
C pays the least.
The fallback favicon is a minor weight, since a large `apple-touch-icon` is tried first.

### Looks

| Aspect | As given | Ring | Field | Light tile | Glyph (no icon) | Letter (no icon) |
|---|---|---|---|---|---|---|
| Readability | A dark glyph is 1.09:1 on the dark pane, and a white one 1.04:1 on the light pane | Same, but the icon square shows | Same (about 1.3:1), but every icon has a tile | Dark glyphs show, white ones are lost | One look for every feed, and it does not need data | Tells feeds apart by letter, and some share a letter |
| Light and dark | Both drawn | Both drawn | Both drawn | Bright tiles in dark (15.7:1) | Both drawn | Both drawn |
| Accessibility | Decorative | Decorative | Decorative | Decorative | 4.5:1 or more | 4.5:1 or more, and the letter has no role |
| Platform conformance | Shows the icon as it is | A thin frame | A tile, like the reference's TidBITS tile | Differs from the reference | Common for a feed | Common for a contact |
| Maintainability | No fixed color | No fixed color, one overlay | No fixed color, one background | One fixed color and a border | No data | A letter to compute, with its cases: emoji, CJK, address |
| Spec change | No | Yes | Yes | No | No | No |

It is not shown whether the icon as given matches the reference for dark transparent icons, because the reference's TidBITS icon sits on a visible tile.
As given cannot guarantee a visible icon.
At the minimum list width the feed name is cut too, so nothing then identifies the feed.
The tile fixes dark glyphs and costs a fixed color.
The ring and the field are cheaper and need no fixed color, but they only frame the icon.

## Recommendation

The recommended mix is `g-*`: the sizes of A, the generic glyph for no icon, the icon as given, a non-square icon whole on a field, and a read title in the text color.
The reasons:

- Scale A matches the owner's sidebar reference in size: its pitch is about 32 pixels, and its icon about 20.
  This holds for size only.
  The reference's TidBITS icon sits on a visible tile that is lighter than the pane.
  So the image does not show that "as given" is closer to it than a field or a light tile.
- As given leaves a share of icons invisible in one theme: dark glyphs in the dark theme (1.09:1), and white glyphs in the light theme (1.04:1).
  The share is not measured.
  Real icons are not drawn here, so only the stand-ins show it.
  At the minimum list width the name is cut too, so nothing then identifies the feed.
  A wider sidebar minimum (choice 7) helps the sidebar and not the list.
- The fixes weigh like this:
  - The light tile shows dark glyphs and loses white ones, and it costs a fixed light color, and less art.
  - The ring and the field cost no fixed color and need a spec line, but they only frame the icon.
  - Doing nothing is the cheapest and fits the planned rules.
  The recommendation keeps "as given" for that reason, and the owner may weigh the loss differently.
- The glyph needs no letter, so it avoids the cases of a name that starts with a digit, an emoji, a CJK character or a URL.
  The letter also needs a 12 pixel text inside a 20 pixel tile.
  The glyph looks the same before the first icon fetch ends and after it fails.
  That is true by construction, and no render draws it.
  A letter tile does not have this property.
- The read title in the text color gives a read row two levels: a title, and a gray summary.
  It needs one spec line.
  The secondary color, as the spec says today, keeps the two the same except by position.
- A field behind a non-square icon keeps the whole mark.
  It needs a new rule.

- The 180 pixel sidebar minimum (choice 7) is part of the recommendation.
  At 140 pixels a feed row shows 2 to 5 letters, so the sidebar cannot name a feed.
  The cost is one Layout line.
  The window minimum of 600 pixels is built on 140 plus 160, so the minimum article view shrinks by 40 pixels, or the window minimum rises to 640.
  The owner decides which.
  The mix without it is the cheaper path.

If the owner sees small favicons that are too soft, the cap (choice 5) or a smaller scale softens them.

### Recommended mix

| Light | Dark |
|---|---|
| ![G main, light](renders/g-main-light.png) | ![G main, dark](renders/g-main-dark.png) |
| ![G single feed, light](renders/g-single-light.png) | ![G single feed, dark](renders/g-single-dark.png) |
| ![G one source, light](renders/g-one-source-light.png) | ![G one source, dark](renders/g-one-source-dark.png) |
| ![G narrow, light](renders/g-narrow-light.png) | ![G narrow, dark](renders/g-narrow-dark.png) |
| ![G narrow with sidebar 180, light](renders/g-narrow-180-light.png) | ![G narrow with sidebar 180, dark](renders/g-narrow-180-dark.png) |
| ![G sidebar focus on a feed, light](renders/g-side-feed-light.png) | ![G sidebar focus on a feed, dark](renders/g-side-feed-dark.png) |
| ![G sidebar focus on a folder, light](renders/g-side-folder-light.png) | ![G sidebar focus on a folder, dark](renders/g-side-folder-dark.png) |
| ![G source header selected, light](renders/g-source-light.png) | ![G source header selected, dark](renders/g-source-dark.png) |
| ![G folder with one feed, light](renders/g-one-feed-folder-light.png) | ![G folder with one feed, dark](renders/g-one-feed-folder-dark.png) |
| ![G edge cases, light](renders/g-edge-light.png) | ![G edge cases, dark](renders/g-edge-dark.png) |
| ![G macOS look, light](renders/g-cupertino-main-light.png) | ![G macOS look, dark](renders/g-cupertino-main-dark.png) |
| ![G macOS look, folder selected with focus, light](renders/g-cupertino-side-folder-light.png) | ![G macOS look, folder selected with focus, dark](renders/g-cupertino-side-folder-dark.png) |
| ![G macOS look, narrow, light](renders/g-cupertino-narrow-light.png) | ![G macOS look, narrow, dark](renders/g-cupertino-narrow-dark.png) |
| ![G read title in the secondary color, light](renders/g-read-secondary-light.png) | ![G read title in the secondary color, dark](renders/g-read-secondary-dark.png) |
| ![G with a ring, main, light](renders/g-ring-main-light.png) | ![G with a ring, main, dark](renders/g-ring-main-dark.png) |
| ![G with a ring, edge cases, light](renders/g-ring-edge-light.png) | ![G with a ring, edge cases, dark](renders/g-ring-edge-dark.png) |

### Variants of A for the choices above

| Light | Dark |
|---|---|
| ![A with the letter tile, light](renders/a-letter-main-light.png) | ![A with the letter tile, dark](renders/a-letter-main-dark.png) |
| ![B with the light backing tile, light](renders/b-tile-main-light.png) | ![B with the light backing tile, dark](renders/b-tile-main-dark.png) |
| ![A read title in the text color, light](renders/a-read-full-light.png) | ![A read title in the text color, dark](renders/a-read-full-dark.png) |
| ![A non-square icon cropped, light](renders/a-edge-crop-light.png) | ![A non-square icon cropped, dark](renders/a-edge-crop-dark.png) |
| ![A non-square icon on a field, light](renders/a-edge-field-light.png) | ![A non-square icon on a field, dark](renders/a-edge-field-dark.png) |
| ![A enlargement cap, light](renders/a-edge-cap-light.png) | ![A enlargement cap, dark](renders/a-edge-cap-dark.png) |

## New rules

The spec does not give these.
They are not written into the spec.

1. Selected row with focus: the no-icon tile is the selected-row text color at 6%.
   The glyph or letter is the selected-row text color.
   On a selected row in a pane with no focus, the tile is the text color at 8%.
   On other rows the tile is the text color at 12%.
   The glyph or letter is then the secondary text color.
   All designs need it.
2. The letter of the letter tile: the first character of the feed name, in upper case.
   That can be an emoji or a CJK character, as the edge render shows.
   When the feed has no title, the name is its URL.
   The letter must then come from the host, and not from the "h" of "https".
   The letter is at least 12 pixels at every tile size, and it has no accessible role.
   It is needed by the letter look only.
3. The backing tile: a fixed `#F5F5F7` with a 1 pixel border in the text color at 20%, in both themes.
   The icon is inset by 12% of the tile size, and keeps its aspect.
   It is needed by the tile look only.
4. The icon is drawn whole, in a square, with its aspect kept and rounded corners.
   The spec stores the aspect of the image, so the display needs this rule.
   All designs need it.
5. The sidebar layout: a feed row has no chevron slot, and each level indents 12 pixels.
   A feed icon sits 10 pixels right of the icon of its folder.
   A folder or source row keeps its 24 pixel chevron slot.
   All designs need it.
6. The summary in the spoken description: today's description has the feed name and the date.
   The spec does not say whether the summary joins it.
   The designs draw no change.
7. The sidebar minimum width of 180 pixels, not 140 (choice 7).
   At 140 pixels a feed row shows 2 to 5 letters of its name, even with no empty slot.
   This changes the layout line "the sidebar shrinks down to 140 pixels" in the spec.
8. The ring look (choice 3): a 1 pixel ring in the text color at 20% around a site icon.
   The spec names only two looks, so it needs a spec line.
9. The rule for a non-square icon (choice 4): whole in the square, cropped to fill, or whole on a field in the text color at 12%.
10. The enlargement cap (choice 5): an icon is drawn at 2 times its stored size at most, centered on the same field.
    It is optional.
11. The feed name is hidden when it has less than 14 pixels.
    The spec says the name is cut with an ellipsis, and with no room there is nothing to cut.
    The time always shows whole.
12. The read title (choice 6): in the text color and regular, instead of secondary.
    It changes the Behavior line "A read title is regular, in the secondary text color".
    It is optional.

## Risks

- A fixed row of 90 pixels: with a larger system font or a font with a taller line, the 3 lines and the top line do not fit.
  In the viewer the 3 lines end 17 pixels above the row end, and 10 of those are padding.
  A larger text size is not tested.
- At the minimum widths (sidebar 140, list 160) the text column is 72 pixels in A, 80 in B and 90 in C.
  Beside a date, the feed name has no room in A and B and is hidden: the time keeps its whole text inside the 12 pixel padding.
  C keeps an ellipsis beside a date, and a few letters beside a time.
  Nothing then remains of the name, so the icon is the only identifier, and it vanishes when an icon is invisible in that theme.
  The title breaks inside words, such as "SoundSour" and "ce 6.3", because a word is wider than the column.
  See the `*-narrow-*` renders.
  The spec removes the width threshold, so this is the cost of that rule.
  A larger list minimum is not an option here, because the Layout section fixes it at 160.
- At the 140 pixel sidebar minimum a feed row shows 2 to 5 letters of its name, and "Tech" is cut as well.
  The 12 pixel step and the missing slot on feed rows win about 26 pixels, but the icons still cost 24.
  A 180 pixel minimum (choice 7) shows about 8 letters.
- Small favicons look soft, with visible pixel steps.
  The spec does not enlarge the stored file, but the row draws it at the icon size.
  The renders and the app use the Slint default `image-rendering: smooth`.
  The `.slint` files of the app set no `image-rendering`.
  The option `pixelated` would give hard blocks, which is worse for a favicon, so it is not drawn.
  A 16 pixel icon is the fallback case, since `apple-touch-icon` comes first.
  A non-square icon shrinks to the width of the square and is small, unless the field rule or the crop is used.
- On a focused selected row an icon as given can lose its contrast.
  A dark glyph on the accent is 2.5:1 in Fluent light.
  A white glyph on the Fluent dark accent `#60CDFF` is about 1.8:1.
  The light tile avoids both.
- The viewer shares the 3 lines between the title and the summary with a probe text for the line height.
  It uses a clipped box for the title and a clipped box for the summary.
  It works in `slint-viewer`.
  The renderer of the app is not checked.
  The rounded clip of an image, the ring overlay and the crop need a check there.
- The Cupertino contrast is measured from the accent pixel and computed from the style colors, as the Contrast section says.
  Its lowest text figures are 4.5:1, for the letter on a focused selected row.
- The icons are drawings made for this record, so no real site shows.
  Real icons are less clean: some have a white square on a dark theme, and some are blurry.
- The designs stay inside the planned rules, and the new rules above are the only growth.
  The step-back check gives the verdict to proceed.
- The owner faces 7 choices.
  The "Choices for the owner" table lists them, with the recommendation for each.
  The recommended mix already needs spec edits (choices 4 and 6).
  The cheapest path is one scale, one look and the planned rules.
- The scrollbar is not drawn.
  A test `ListView` in the Fluent style shows a thin scrollbar at the right edge, about 6 pixels right of a time that has 12 pixels of padding.
  It does not overlap the time at rest, at every width, since the time now keeps its whole text inside the padding.
  Fluent widens the bar on hover, and that is not checked.
  The right padding of the row may need to grow.

## Chosen

The owner took the recommended mix as a whole.

1. Scale A: article icon 46, sidebar pitch 32, sidebar icon 20.
2. No-icon look: the generic glyph.
3. Site-icon look: as the site gives it.
4. Icon that is not square: whole on a field in the text color at 12%.
5. Enlargement cap: none.
6. Read title: the full text color, regular.
7. Sidebar minimum: 180 pixels.
   The window minimum width rises from 600 to 640 pixels.
   The list and the article view keep their minimums, 160 and 290 pixels.

The renders of the chosen design are the `g-*` files.
The `g-narrow-180-*` renders show the 180 pixel sidebar minimum.
The other designs, looks and options stay in this record as what was weighed.

The owner also decided one rule outside this design.
When the title or the feed name of a row is cut, the row tooltip shows the full feed name with the full title.

## Files

- `common.slint`: the sample data, the site icon, the sidebar rows, the article rows and the shared window.
- `design_a.slint`, `design_b.slint`, `design_c.slint`: the sizes and looks of each design, with one component for each state.
  `design_a.slint` also holds the recommended mix and the variants of A.
- `looks.slint`: the sheet of the looks (as given, ring, field, light tile, glyph and letter), and the sheet of the small and non-square icons.
- `icons/`: eleven stand-in site icons made for this record (eight at 128 by 128, plus 16 by 16, 32 by 32 and 128 by 48).
- `icons/lucide/`: the chevrons and the Lucide license, as in the earlier design record.
- `icons/stand-in/`: `folder.svg` and `rss.svg`, drawn from memory.
  They are stand-ins, and they are not Lucide files.
  Nobody should copy them into `crates/`.
- `renders/`: the PNG screenshots.

The screenshots come from `slint-viewer --edition 1.19 --style fluent-light`, `fluent-dark`, `cupertino-light` and `cupertino-dark`, with `--component` for each state.
For example, run this from this folder:
`slint-viewer --edition 1.19 --style fluent-dark --component AMain --screenshot renders/a-main-dark.png --size 541x920 design_a.slint`.
