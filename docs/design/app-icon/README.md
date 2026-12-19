# App icon: four drafts

## Request

Issue #12 asks for a proper macOS app.
The bundle `R2S2.app` has no icon, and the repository has no app icon art.
The owner decided that the art belongs to the project, and that the owner chooses it from two or three drafts.
The icon is an `.icns` file, with one look for the light and the dark appearance.
The owner had three options: drafts by the design agent, art that the owner supplies, and the Lucide `rss` glyph on a tile.
The owner chose the drafts.

After the first three drafts, the owner asked for a change to C:
"can you try and use a small feed reader icon rather than just a dot in C? the smallest version might just be a dot, the second smallest use one arc only?"
The owner added: "make the R a little smaller if needed".
The owner then chose D, and asked to keep only the SVG drawings of B.

The four drafts are:

- A: the feed symbol on an orange tile.
- B: the three panes of the window on a blue tile.
- C: a white R with an orange dot, on a slate tile.
- D: C with a small feed symbol in place of the dot.
  It has a dot at 16 pixels, a dot and one arc at 32 pixels, and a dot and two arcs from 64 pixels.

This page records how the four drafts were weighed.
The owner's choice is in "Chosen".

## Summary

- **A, Signal:** the feed symbol (a dot and two arcs) in white on an orange tile.
  It reads as "feed" at once.
  At 16 pixels it shows a dot and two arcs, but the gaps between them are faint.
  Its largest weakness: the symbol is the common feed sign, so it says little that is its own.
- **B, Panes:** the three panes of the window on a blue tile.
  The selected row has the unread dot, like the app.
  It tells most about the app.
  Its largest weakness: it is busy, so it needs a separate simple drawing up to 64 pixels.
  It is also a fragment of the UI that can drift from the app.
- **C, Monogram:** a white "R" with an orange dot after it, on a slate tile.
  The dot is the unread dot of the list.
  It has the highest contrast of A, B and C, and its R is about as readable at 16 pixels as A.
  Its largest weakness: the slate tile is dark, so on a dark background it nearly merges with it, and a letter says nothing about feeds.
- **D, R and feed:** C's R with a small orange feed symbol at its foot, on the same slate tile.
  The symbol grows with the size.
  It is a dot at 16 pixels, a dot and one arc at 32 pixels, and a dot and two arcs from 64 pixels.
  The R is 10 percent smaller than in C at 32 pixels and above, to give the symbol room.
  Its largest weaknesses are the tile edge on a dark background, as in C (1.16 to 1 at the bottom), and the thin arcs of the symbol.
  The arcs fade first at small sizes.
  It also needs three drawings.
- The owner chose D.
  I recommended D, because it says both "R2S2" and "feed" at the first look, and it keeps the contrast of C.
  At 16 pixels D has C's R and a dot, almost as in C, and it is as readable as A.
  A is the pick if the owner wants the simplest mark, and a tile with an edge that is easier to see on dark.
  I did not search for similar icons, so I make no claim that any draft is unique.

All art is drawn for this page, as paths, in `render.py`.
There is no third-party glyph and no font.
None of the drafts has a dome, a droid body or a blue and silver pattern.
So none looks like the film character that the name sounds like.
The wave symbol in A and D is the common feed sign; I drew it with my own geometry and did not trace any logo.

## Rules it covers

All rules are in `docs/spec/macos-app.md`, under "Planned", from commit e4be53f.

- **Icon:** the bundle has an app icon, as an `.icns` file in `crates/r2s2-slint/`, with one look for the light and the dark appearance.
- **Icon:** the Dock and Finder show it.
- **Icon:** the art belongs to the project.
  This is why every draft is drawn here, with no outside glyph and no font.
- **Build:** the table names the icon by its path from the workspace root.
  This does not change the drafts.

The owner's decisions that bear on the look: the name is R2S2, the category is News, and the scope is macOS only.

## States

An icon has no empty, loading or error state.
The states that matter are the size, the background and the system's drawing of the file.

| State | What it shows | Renders |
|---|---|---|
| Master | The icon at 1024 pixels, on a transparent background | `renders/<draft>-1024.png` |
| All sizes, light and dark | 16, 32, 64, 128, 256, 512 and 1024 pixels at true size, on a light and on a dark background | `renders/<draft>-sizes-light.png`, `renders/<draft>-sizes-dark.png` |
| Small sizes enlarged | The 16 and 32 pixel versions enlarged with no smoothing, on both backgrounds, and 64 pixels for D | `renders/<draft>-small-zoom.png` |
| Side by side | The four drafts between plain neutral tiles, at 128, 64 and 32 pixels, on both backgrounds | `renders/compare-light.png`, `renders/compare-dark.png` |

The sizes map to the places where the icon shows:

- 128 pixels is the Dock at the default size on a Retina screen, the app switcher and the About panel.
- 64 and 32 pixels are Finder lists and small Dock sizes.
- 16 pixels is the smallest Finder list and a window proxy icon.
- 256 to 1024 pixels are Finder's preview, Quick Look and a large Dock.

Light and dark background colors in the sheets are `#EDEDEF` and `#26262A`.
They stand in for the light and dark Dock and Finder.
The real Dock is translucent, so its color depends on the wallpaper.

## Shape and margins

- The canvas is 1024 by 1024 pixels.
  The macOS row in the section "Specifications" of the Apple HIG page "App icons" gives 1024 by 1024 pixels as the size.
- The tile is 824 by 824 pixels, centered, with 100 pixels of margin on each side.
  This is the number of Apple's older macOS icon template.
  **I could not read it on the HIG page**, so it is unverified.
- The tile is the superellipse that has the equation |x|^5 + |y|^5 = 1, scaled to 824 pixels and drawn in `render.py`.
  It is a squircle with smooth corners, as the older Apple icons have.
  **I did not measure it against Apple's shape**, so the match is unverified.
  A coder or the owner can swap the path with no change to the art.
- Each draft has a soft drop shadow below the tile, like the older template.
  The shadow is left out of the small drawings (16 and 32 pixels, and 64 for B), where it only blurs the edge.
- Each draft has a 2 pixel inner light rim on the tile edge, so that the tile edge stays visible on a dark background.
- The section "Icon shape" of the HIG page says that macOS icons are square and that the system applies the mask.
  The sections "Layer design" and "Icon formats" point to Icon Composer for layered icons.
  The section "Appearances" says that people can choose a default, dark, clear or tinted look.
  The owner decided on a plain `.icns` with one look, so these drafts draw their own mask.
  **I did not check how macOS 27 draws an `.icns` icon.**
  It can add its own container or tint.
  A Quick Look thumbnail of an `.icns` of draft A on this Mac shows the icon as drawn, with no extra container.
  A thumbnail is not the Dock, so the owner must check the Dock.

## Project habits and my verdict

- **Blue selection and unread dot.**
  The app marks the selected row and an unread row with the system blue and a dot.
  Kept in B, as the selected row with its dot.
  Kept in C, as an orange dot that stands for unread.
  Not used in A, which stands for the feed.
- **Light and dark renders.**
  The screenshots in `docs/screenshots/` come in a light and a dark version.
  Kept: each draft has a light and a dark sheet.
- **The WCAG 2.2 AA text target.**
  Not used for the art, because the art has no text.
  I use the 3 to 1 ratio of WCAG 1.4.11 (non-text contrast) for the main shape against its tile.
- **Neutral window chrome that follows the system.**
  Not copied.
  An icon has one look, so it uses fixed colors.
- **The `slint-viewer` render method.**
  It does not apply to a picture.
  Renders come from SVG through `rsvg-convert`.

## Design A: Signal

Idea: the feed symbol, bold, in white on an orange tile.
Orange is the usual color of feeds, so the icon says "feed reader" with no text.

![A at 1024 pixels](renders/a-signal-1024.png)

- **Main shape:** a dot and two quarter arcs, with round caps.
  The arc strokes are 86 units thick at 1024 pixels.
  The shape is about 60 percent of the tile, and is centered by its bounds.
- **Tile:** an orange gradient from `#F2672A` at the top to `#C93C0E` at the bottom.
- **Small sizes:** at 32 pixels and below, a simpler drawing has thicker strokes (120 units) and a bigger dot.
  Without it, the arcs fuse at 16 pixels.
  At 16 pixels the dot and the two arcs still show, but the gaps between them are faint.
- **Contrast of the main shape against its tile:** white against `#F2672A` is 3.11 to 1, and against `#C93C0E` is 5.08 to 1.
  The least is above the 3 to 1 target, but only just, at the top.
- **Tile against the background:** against the light background it is 2.66 to 1 at the top and 4.34 to 1 at the bottom.
  Against the dark background it is 4.84 to 1 at the top and 2.97 to 1 at the bottom.
  The tile is below 3 to 1 at one edge in each theme, so the rim and the shadow help the edge.
  A saturated orange is still easy to see on both.
- **Light and dark:** one look.
  It stays clear on both backgrounds.

| Sheet | Light | Dark |
|---|---|---|
| All sizes | ![](renders/a-signal-sizes-light.png) | ![](renders/a-signal-sizes-dark.png) |

Small sizes enlarged, light and dark in one image:

![A at 16 and 32 pixels, enlarged](renders/a-signal-small-zoom.png)

Weak points:

- The symbol is the common feed sign, so the icon does not stand out from other feed readers in the Dock.
- Orange next to the orange of other apps in the Dock can look alike.
- It says nothing of R2S2 or of the three-pane layout.
- The top edge has the least contrast of the four drafts.

## Design B: Panes

Idea: the window of the app, drawn as a simple card on a blue tile.
The card has the sidebar, the list and the article.
The selected row of the list is blue with a white dot, like the unread dot and the selection in the app.

![B at 1024 pixels](renders/b-panes-1024.png)

- **Main shape:** a white rounded card, 640 by 520 units.
  It has a pale blue sidebar, a list with one selected row, and an article column with a heading and lines.
- **Tile:** a blue gradient from `#2F86F5` to `#0B57C9`.
  It matches the app's accent blue.
- **Small sizes:** up to 64 pixels, a simpler drawing has a bigger card and only a sidebar, one selected block and three bars.
  The full drawing has about 30 small shapes and is noise below 128 pixels.
  This is the draft with the most extra drawing work.
- **Contrast of the main shape against its tile:** white against `#2F86F5` is 3.59 to 1, and against `#0B57C9` is 6.52 to 1.
  The selected row (`#0B57C9`) against the white card is 6.52 to 1.
  The gray lines are decoration and carry no meaning, so they have no contrast target.
- **Tile against the background:** against the light background it is 3.07 to 1 at the top and 5.58 to 1 at the bottom.
  Against the dark background it is 4.20 to 1 at the top and 2.31 to 1 at the bottom.
  The bottom edge is the weakest on the dark background.
- **Light and dark:** one look.
  The white card is the brightest part on both.

| Sheet | Light | Dark |
|---|---|---|
| All sizes | ![](renders/b-panes-sizes-light.png) | ![](renders/b-panes-sizes-dark.png) |

Small sizes enlarged, light and dark in one image:

![B at 16 and 32 pixels, enlarged](renders/b-panes-small-zoom.png)

Weak points:

- At 16 and 32 pixels it reads as "a window", not as "a feed reader".
- It is a picture of the UI, so it looks like many app icons that show a window.
- The HIG page "App icons", section "Design", says: "Prefer illustrations to photos and avoid replicating UI components."
  It also says: "If your app has an interface that people recognize, don't just replicate standard UI components or use app screenshots in your icon."
  B draws a simplified version of the app's own panes, not standard controls, so it is a gray case.
  The same section asks for "a minimal number of shapes", and B has about 30.
- It can drift from the app: a new pane or a new layout makes the icon wrong, with no test that can tell.
- It needs the most work: two drawings, and a small part count to keep in step.
- Blue next to the blue of other apps (Mail, Safari) can look alike.

## Design C: Monogram

Idea: a white letter "R" built from strokes, followed by an orange dot.
The dot is the unread dot of the list, so the mark reads as "R", "unread".
It is a stroke drawing: no font, and no outline of a font.

![C at 1024 pixels](renders/c-monogram-1024.png)

- **Main shape:** an "R" of rounded strokes, 112 units thick, with a flat-left stem.
  An orange circle with a 64 unit radius sits at the foot.
- **Tile:** a slate gradient from `#475169` to `#2A3144`.
- **Small sizes:** at 32 pixels and below, a thicker R (130 units) and a bigger dot (82 units).
  At 16 pixels the dot is about 2 pixels wide.
  It shows as a small orange spot.
- **Contrast of the main shape against its tile:** white against `#475169` is 7.93 to 1, and against `#2A3144` is 12.95 to 1.
  The orange dot (`#FF8A3D`) against the tile is 3.38 to 1 at the top and 5.52 to 1 at the bottom.
  The dot is an accent, and the R carries the meaning, so the dot may not be seen and the icon still reads.
- **Tile against the background:** against the light background it is 6.78 to 1 at the top and 11.08 to 1 at the bottom.
  Against the dark background it is 1.90 to 1 at the top and 1.16 to 1 at the bottom.
  **On the dark background the tile nearly merges with it.**
  The 2 pixel rim and the shadow are what keep the edge visible.
  The renders show that the rim works at 128 pixels, and is weak at 32 pixels and below.
- **Light and dark:** one look.
  It is strong on light and weaker on dark.

| Sheet | Light | Dark |
|---|---|---|
| All sizes | ![](renders/c-monogram-sizes-light.png) | ![](renders/c-monogram-sizes-dark.png) |

Small sizes enlarged, light and dark in one image:

![C at 16 and 32 pixels, enlarged](renders/c-monogram-small-zoom.png)

Weak points:

- The tile edge is weak on a dark background, as above.
- A letter says nothing about feeds, so the Dock label does that work.
  The HIG page "App icons", section "Design", allows a mnemonic such as the first letter of the app name, and warns against other text.
- The dot as unread only works for a reader who knows the app.
- Dark tiles with a white letter are common, and a letter for an app named "R2S2" is a half of the name.

## Design D: R and feed

Idea: C's white R, with a small orange feed symbol in place of the dot.
The symbol is a dot with arcs, as in A, but small.
The owner asked for three drawings.
The R has a dot at 16 pixels, a dot and one arc at 32 pixels, and a dot and two arcs from 64 pixels.
The tile and the orange are C's.

![D at 1024 pixels](renders/d-r-feed-1024.png)

- **Main shape:** an "R" of rounded strokes, 100 units thick, and an orange symbol at its foot.
  The symbol is a dot of 36 units radius and two arcs of 108 and 196 units radius, 42 units thick.
  The gap between the leg of the R and the dot is 44 units, and the arcs are clear of the R.
  The whole mark is centered by its bounds, so the R sits left of the center and the symbol right of it.
- **Tile:** C's slate gradient from `#475169` to `#2A3144`.
- **Three drawings:**
  - 16 pixels (`svg/d-r-feed-16.svg`): the R and a dot.
  - 32 pixels (`svg/d-r-feed-32.svg`): the R and a dot with one arc.
    The dot has a 62 unit radius, and the arc has a 150 unit radius and is 74 units thick.
  - 64 pixels and up (`svg/d-r-feed.svg`): the R and a dot with two arcs.
    Only this drawing has the drop shadow.
- **Size of the R against C:** the R is smaller than C's, as the owner allowed, only where the symbol needs room.
  - Full drawing: 500 units high and 100 thick, against 556 and 112 in C, so 10 percent smaller.
  - 32 pixel drawing: 550 units high and 130 thick, against 614 and 130 in C, so 10 percent smaller.
  - 16 pixel drawing: 614 units high, the same as C, because it has only a dot.
    The dot has 84 units radius against 82 in C.
    D centers the mark by its bounds, so the drawing is almost the same as C's.
  - It is the same letter at each size, and it is thicker at 32 pixels and below, as in C.
- **Contrast of the main shape against its tile:** the same as C.
  White against `#475169` is 7.93 to 1, and against `#2A3144` is 12.95 to 1.
  The orange symbol (`#FF8A3D`) against the tile is 3.38 to 1 at the top and 5.52 to 1 at the bottom.
  Both meet 3 to 1.
- **Tile against the background:** the same as C.
  Against the light background it is 6.78 to 1 at the top and 11.08 to 1 at the bottom.
  Against the dark background it is 1.90 to 1 at the top and 1.16 to 1 at the bottom.
  **On the dark background the tile nearly merges with it.**
  The rim and the shadow keep the edge visible at 128 pixels, and are weak at 32 pixels and below.
- **How it holds:**
  - At 16 pixels the R reads, and the dot is a small orange spot.
  - At 32 pixels the R reads, and the dot with one arc reads as a small signal sign.
  - At 64 pixels both arcs show, with a gap of about 3 pixels between them.
    I did not need a 64 pixel drawing with one arc.
- **Light and dark:** one look.
  It is strong on light and weaker on dark.

| Sheet | Light | Dark |
|---|---|---|
| All sizes | ![](renders/d-r-feed-sizes-light.png) | ![](renders/d-r-feed-sizes-dark.png) |

Small sizes enlarged, with 64 pixels, light and dark in one image:

![D at 16, 32 and 64 pixels, enlarged](renders/d-r-feed-small-zoom.png)

Weak points:

- The tile edge is weak on a dark background, as in C.
- The arcs are thin (42 units, about 2.6 pixels at 64 pixels), so the symbol is the first part to fade at small sizes.
- At 32 pixels the one arc and the dot are small.
- The look of the mark changes from 16 to 32 to 64 pixels.
- It needs three drawings to keep in step, one more than A, B and C.
- The R is smaller than in C, so the letter has less weight in the mark.
- The symbol is the common feed sign, as in A.

## Side by side

The four drafts at 128, 64 and 32 pixels between plain neutral tiles.
The neutral tiles are a light gray square and a mid gray circle that I drew only for this.

| Light | Dark |
|---|---|
| ![](renders/compare-light.png) | ![](renders/compare-dark.png) |

## Comparison

| Priority | A, Signal | B, Panes | C, Monogram | D, R and feed |
|---|---|---|---|---|
| First look | Clear: a feed | Busy: a window | Clear: a letter | Clear: a letter and a feed sign |
| Small sizes (16 and 32) | Dot and arcs show, faint gaps at 16 | Weak: a blue window | R is readable, dot faint | R is readable, dot and one arc at 32 |
| Shape contrast (white on tile) | 3.11 to 1 at the top | 3.59 to 1 at the top | 7.93 to 1 at the top | 7.93 to 1 at the top |
| Tile against the dark background, least | 2.97 to 1, below 3 | 2.31 to 1, below 3 | 1.16 to 1, below 3, nearly merges | 1.16 to 1, below 3, nearly merges |
| Tile against the light background, least | 2.66 to 1, below 3 | 3.07 to 1, meets 3 | 6.78 to 1, meets 3 | 6.78 to 1, meets 3 |
| Meaning | Feed | The app's layout | The name, unread | The name, feed |
| Own mark, not the common feed sign | No | Partly | Yes | Partly |
| Drawings to keep | 2 | 2, the busy one has many parts | 2 | 3 |
| Drift from the app | None | Can drift | None | None |

## Recommendation

D: from 64 pixels it says "R" and "feed" together, and it keeps C's contrast.
At 16 pixels it has C's R and a dot, almost as in C, and it reads about as well as A.
Its cost is the dark-background edge of C's tile, and one more drawing.
A is the pick if the owner wants the simplest mark.
A is the weaker on contrast, and its tile edge is below 3 to 1 on both backgrounds.
D has C's tile and contrast, and adds the feed meaning that C lacks, so I weigh D against A and not against C.

## New rules

The spec does not give these.
I did not write them into the spec.

For D, the chosen draft:

- The owner decided that the three SVG drawings live next to the `.icns` file in `crates/r2s2-slint/`.
  The coding step puts them there.
- The mark has three drawings by size.
  `iconutil` gets the 32 pixel drawing for both `32x32` and `16x16@2x`.
  `render.py` does this now, and a later script must do the same.
- The build steps in `README.md` stay two commands.
  Remaking the `.icns` is a separate, rare step.
  It needs its own line in the README or in `docs/`, and no new build step for `cargo bundle`.
- `render.py` reads the drawings in `docs/design/app-icon/svg/`, not those next to the `.icns`.
  The remake step needs a path for the drawings, or one copy of them.

For the other drafts, as the record:

- **B:** a rule that an icon change comes with a layout change of the window, or that the icon is left as is.
  Without it the icon drifts.
  B has no `.icns` file, and its SVG drawings and renders stay.
- **A and C:** none.

## Risks

- **The Dock:** I did not see any draft in the real Dock, in Finder or in the app switcher, on macOS 27.
  The sheets use a flat light and a flat dark background, and the Dock is translucent.
- **macOS 27 and a plain `.icns`:** I did not check how the system draws an `.icns` icon that does not fill the standard shape.
  I also did not check whether it adds a container.
  A Quick Look thumbnail showed no container.
- **The margins and the corner shape:** the margins are from Apple's older template, and the corner is my own squircle.
  Neither is checked against Apple's page or shape.
- **The whole `.icns`:** each draft built into an `.icns` with `iconutil` without error.
  I unpacked the `.icns` of B with `iconutil -c iconset`.
  It had all ten pictures.
  Eight matched the drawings pixel for pixel, and `icon_16x16` and `icon_32x32` matched the simple drawing with small edge differences that `iconutil` makes.
  I did not unpack the `.icns` of D, and I did not put one into a bundle, because the bundle does not exist yet.
- **Trademark:** I did not search for similar icons or logos.
  A, D and the common feed sign are the most likely to look like another product.
- **Scope:** this page has four drafts.
  D came from the owner's change request after the first three.
  The step-back check gives no flag.
  It is one picture, with no change to code.
  The cheaper option (the Lucide glyph on a tile) was offered to the owner and not chosen.

## Files

- `render.py`: draws the SVGs and makes every render.
  Run `python3 docs/design/app-icon/render.py`.
  It needs `rsvg-convert` (in `/opt/homebrew/bin`).
  With `--icns` it also builds an `.icns` per draft with `iconutil`, in a temporary folder, as a check.
  With `--icns-dir DIR` it writes the `.icns` files to `DIR`, and `--icns-draft NAME` keeps one draft.
  Make the `.icns` of D again with `python3 docs/design/app-icon/render.py --icns-dir <folder> --icns-draft d-r-feed`.
  For D it uses the 16 pixel drawing at 16 pixels, the 32 pixel drawing at 32 pixels, and the full drawing from 64 pixels.
  For B it uses the simple drawing up to 64 pixels.
- `svg/a-signal.svg`, `svg/b-panes.svg`, `svg/c-monogram.svg`, `svg/d-r-feed.svg`: the 1024 pixel drawings.
- `svg/a-signal-small.svg`, `svg/b-panes-small.svg`, `svg/c-monogram-small.svg`: the simple drawings for the small sizes.
- `svg/d-r-feed-32.svg` and `svg/d-r-feed-16.svg`: the drawings of D for 32 and 16 pixels.
- `renders/<draft>-1024.png`: the masters, with a transparent background.
- `renders/<draft>-sizes-light.png`, `renders/<draft>-sizes-dark.png`: all sizes at true size.
- `renders/<draft>-small-zoom.png`: 16 and 32 pixels, enlarged, and 64 pixels for D.
- `renders/compare-light.png`, `renders/compare-dark.png`: the four drafts side by side.

## Chosen

Draft D, the R with the small feed symbol, as drawn in the three D drawings.
It has a dot at 16 pixels, a dot with one arc at 32 pixels, and a dot with two arcs from 64 pixels.

- **Chosen by:** the owner, with the words "use the R with the small feed icon".
- **Known weak point:** the dark tile edge, which the owner was told of before the choice.
  On a dark background the tile is 1.90 to 1 at the top and 1.16 to 1 at the bottom, so it nearly merges.
- **Changes asked:** the R a little smaller than in C, if needed, so that the symbol has room.
  D has it, 10 percent smaller at 32 pixels and above.
- **Where the files live:** the three SVG drawings go next to the `.icns` file in `crates/r2s2-slint/`.
  The coding step puts them there.
- **Draft B:** it has no `.icns` file, and its SVG drawings and renders stay.
- **Drafts A, B and C** stay on this page, with their drawings and renders, as the record.
