# Milestone 8: macOS app bundle and app icon

Spec: `docs/spec/macos-app.md`, all **Not built** rules, in "Bundle", "Signing", "Data", "Icon" and "Build".
Spec commits: `e4be53f` (bundle), `ab0cb21` (icon).
Design: `docs/design/app-icon/README.md`, draft D, chosen by the owner.
The design page is the record.
This plan does not change it.
Issue: [#12](https://github.com/mkrus/R2S2/issues/12).
Decision record: none (the project has none).
Branch: `macos-app`, from `master` (`db0e843`).
The branch has the spec and design commits `e4be53f`, `efcc21c` and `ab0cb21`.

## The request

"Make proper macOS app: add support in cargo to create app bundle, add app icon" (issue #12).
The owner decided:

1. The bundle is for the owner's own Macs, with an ad-hoc signature.
   There is no Developer ID signature and no notarization.
2. `cargo bundle` makes the bundle, from a settings table in `crates/r2s2-slint/Cargo.toml`.
   The README gives two commands: `cargo bundle --release -p r2s2 --format osx`, then one `codesign` command.
   Each builder installs cargo-bundle.
3. The name is R2S2, the identifier is `com.hupahup.r2s2`, the category is News, and the version comes from the workspace.
   The data stays in the same folder.
4. macOS only: no `.dmg` file and no Linux icon.
5. The icon is draft D: a dot at 16 pixels, one arc at 32, and two arcs from 64.
6. The three SVG drawings sit next to the `.icns` file, and they are the source.

## The problem

- `cargo build --release -p r2s2` makes a plain binary.
  The Dock shows a generic icon, and the macOS menu bar shows the process name `r2s2`.
- The repository has no icon art and no bundle settings.
- cargo-bundle does not sign the bundle.
- A wrong icon path gives a bundle with no icon and no error.
  A PNG as the icon fails with "No matching IconType".
  The icon must be an `.icns` file.

## Scope

- The `[package.metadata.bundle]` table, with no new Rust code for the bundle.
- The icon folder, with the three SVG drawings, the `.icns` file and the script that makes the `.icns` file again.
- Tests that fail when the table, the icon path or the `.icns` file is wrong.
- The README steps, and the known-gaps lines.
- The spec move.

## Not in this milestone

- Developer ID signing, notarization, a `.dmg` file, and a Linux icon.
- An Icon Composer `.icon` file or an asset catalog.
- A dark variant of the icon: the `.icns` file has one look.
- A script or build step that runs `cargo bundle` and `codesign`.
  The README holds the two commands.
- A minimum macOS version in the bundle.
  The bundle has no `LSMinimumSystemVersion`.
- A change to `docs/design/`.
  The drawings are copied from it, and it stays as made.
- A change to the data path, or to the code of the app.
- A new Rust dependency.

## Facts that shape the plan

Checked by the coordinator on the real crate and the Slint checkout, with cargo-bundle 0.11.0, in a `git archive` copy of `ab0cb21`:

- The table `name = "R2S2"`, `identifier = "com.hupahup.r2s2"`, `category = "News"` and `icon = ["<path from the workspace root>"]` works.
- `cargo bundle --release -p r2s2 --format osx`, from the workspace root, makes one bundle: `target/release/bundle/osx/R2S2.app`.
  It holds `Contents/MacOS/r2s2`, `Contents/Info.plist` and `Contents/Resources/<icon file>`.
  A clean release build takes about 1 minute 10 seconds.
- The icon keeps its file name in the bundle, so `CFBundleIconFile` is the file name of the `.icns` file.
- `Info.plist` has `CFBundleName` and `CFBundleDisplayName` "R2S2", `CFBundleIdentifier` `com.hupahup.r2s2`, `CFBundleShortVersionString` `0.1.0`, `CFBundleVersion` (the build time), and `LSApplicationCategoryType` `public.app-category.news`.
  It has no `LSMinimumSystemVersion`.
- `codesign --force --sign -`, then `codesign --verify`, passes.
  cargo-bundle does not sign.
- The binary links only system libraries, so the bundle needs no `Frameworks` folder.
- `Cargo.lock` does not change.
  The only warning is the known AccessKit one.
- A 1024 by 1024 PNG as the icon fails with "No matching IconType".
  An `.icns` file from `iconutil` works.
- A path that does not resolve gives a bundle with no icon, and no error.

Read in the code:

- `crates/r2s2-slint/Cargo.toml` is the `r2s2` package.
  It has `version.workspace = true`, and the workspace version is `0.1.0`.
  cargo-bundle takes the package version, so the table needs no version key.
- `crates/r2s2-slint/build.rs` embeds the `.slint` resources, so the binary holds them.
- `docs/design/app-icon/render.py` draws its SVG files from its own code into `docs/design/app-icon/svg/`.
  It does not read drawings from another folder.
  It can write one `.icns` file (`--icns-dir`, `--icns-draft`).
  It needs `rsvg-convert` and `iconutil`.
- In `render.py`, `src_for` picks the drawing for D by the size of the picture: 16 pixels, 32 pixels, or more.
  `main` builds the iconset from the pictures of 16, 32, 128, 256 and 512 pixels, each with an `@2x` picture.
  So the `@2x` picture of 16 points has 32 pixels and shows one arc.
  The `@2x` picture of 32 points has 64 pixels and shows two arcs.
- The three drawings of D are `d-r-feed-16.svg`, `d-r-feed-32.svg` and `d-r-feed.svg` in `docs/design/app-icon/svg/`.
  The large drawing has a blurred shadow, and `rsvg-convert` draws it.
- Tests live in a `#[cfg(test)]` module at the end of a source file.
  `crates/r2s2-slint/src/main.rs` declares `#[cfg(test)] mod ui_test;` in lines 8 and 9, and that code is in `src/ui_test.rs`.
  It has no inline test module.
  Tests run on Linux too, so a test cannot run `cargo bundle`, `iconutil` or `codesign`.
- `README.md`, "License", says "The app icons come from Lucide".
  That is about the icons inside the window.
- `docs/known-gaps.md`, "Menus", says that the macOS menu bar shows "the r2s2 app menu".
  A plain binary shows that name.
  The bundle should show "R2S2".
- The profile's write paths: Coding writes `crates/`, `Cargo.toml`, `Cargo.lock`, and the spec lines that its step makes true.
  Documentation writes `README.md` and `docs/` outside the spec, design, plan and history folders.

Unverified, and the owner checks them on the real bundle:

- The Dock, the app menu and the About panel show "R2S2" from the bundle.
- How macOS 27 draws a plain `.icns` file in the Dock and in Finder.
- Whether macOS asks for Local Network access when the bundled app fetches a feed on the local network.
  A program started from a terminal uses the permission of the terminal.
- cargo-bundle 0.12.0.
  `cargo install cargo-bundle` installs it now, so the README asks for 0.11.0.

## Design, by part

### Part 1: The icon folder

Folder: `crates/r2s2-slint/icon/`.
Names:

| File | What it is |
|---|---|
| `r2s2.svg` | The drawing for 64 pixels and up. A byte copy of `docs/design/app-icon/svg/d-r-feed.svg`. |
| `r2s2-32.svg` | The drawing for 32 pixels. A copy of `d-r-feed-32.svg`. |
| `r2s2-16.svg` | The drawing for 16 pixels. A copy of `d-r-feed-16.svg`. |
| `R2S2.icns` | The icon that the table names. Made from the three drawings by `make-icns.sh`. |
| `make-icns.sh` | The script that makes `R2S2.icns` again. |

The copies are the source from now on.
The design page can differ from them after a later change.
The coder checks each copy with `cmp` once, and does not link the two folders.

`make-icns.sh`:

- The owner did not ask for it.
  It is a choice of this plan.
  It follows from the owner's decision that the drawings next to the `.icns` file are the source: a source needs a way to make the `.icns` file again.
  Without the script, the `.icns` file would be the only source in practice.
- It runs from any folder, and it finds the drawings next to itself.
- It needs `rsvg-convert` (from librsvg) and `iconutil`.
  A header comment of a few lines says so, and says what the script does.
- It makes an iconset in a temporary folder, with `rsvg-convert -w N -h N`.
  The picture of 16 pixels comes from `r2s2-16.svg`.
  The pictures of 32 pixels come from `r2s2-32.svg`.
  The pictures of 64 pixels and up come from `r2s2.svg`.
- The iconset names are the ten that `iconutil` knows: `icon_16x16`, `icon_16x16@2x`, up to `icon_512x512@2x` (1024 pixels).
- It writes `R2S2.icns` next to itself, with `iconutil -c icns`.
- It uses `set -eu`, and it removes the temporary folder on exit.

Where it is written down:

- The header comment of the script.
- The README, in "Build and run", one short paragraph: change a drawing, run the script, commit the `.icns` file (step 1).

Nothing else calls the script.
The bundle needs the `.icns` file only, so a builder who does not change the icon needs neither tool.

### Part 2: The bundle table

In `crates/r2s2-slint/Cargo.toml`, after `[dev-dependencies]`:

```toml
[package.metadata.bundle]
name = "R2S2"
identifier = "com.hupahup.r2s2"
icon = ["crates/r2s2-slint/icon/R2S2.icns"]
category = "News"
```

- No `version` key.
  cargo-bundle then takes the package version, which is the workspace version.
- No other key.
  The coordinator's run worked with these keys.

### Part 3: The tests

In `crates/r2s2-slint/src/main.rs`, an inline `#[cfg(test)] mod bundle_tests { ... }` at the end of the file, after `fn main`.
It is separate from the `mod ui_test;` line, which stays.
It reads `Cargo.toml` of the crate with `include_str!`, and it takes the text of the `[package.metadata.bundle]` table, up to the next line that starts with `[`.
It adds no dependency, so it does not parse TOML.
Each test below is a function of its own.

| Test | What it checks | What it catches |
|---|---|---|
| `bundle_table_names_the_app` | The table has the lines `name = "R2S2"`, `identifier = "com.hupahup.r2s2"` and `category = "News"`. | A wrong name, identifier or category. |
| `bundle_table_takes_the_workspace_version` | The table has no `version` line, and the package section of the crate has `version.workspace = true`. | A wrong version: a version of its own in the table. |
| `bundle_icon_path_resolves_from_the_workspace_root` | The table has one `icon` path, it does not start with `.` or `/`, and `CARGO_MANIFEST_DIR/../../<path>` is a file. | A bundle with no icon, because the path does not resolve. |
| `icon_file_is_an_icns_with_all_sizes` | The file starts with the bytes `icns`, the length in its header equals the file size, and it holds a picture for each size from 16 to 1024 pixels. The picture of 1024 pixels is a PNG with a header of 1024 by 1024. | A PNG as the icon, a cut file, and a missing size. |
| `icon_drawings_sit_next_to_the_icns` | The three SVG files exist in the folder of the `.icns` file, and each starts with an `<svg` tag. | A drawing that is lost or moved. |

The coordinator read the real file that `iconutil` made for draft D.
It holds `ic04` (16 pixels) and `ic05` (32 pixels), which are ARGB data and not PNG.
It holds `ic11` (32), `ic12` (64), `ic07` (128), `ic13` (256), `ic08` (256), `ic14` (512), `ic09` (512) and `ic10` (1024), which are PNG.
It also has an `info` block, and it has no `icp4` and no `icp5`.
The test checks for these ten picture types, and it reads the PNG header only of `ic10`.

Proof that each test can fail, run once and then undone:

- Change the name in the table: the first test fails.
- Add a `version = "9.9.9"` line to the table: the second test fails.
- Change `icon/` to `icons/` in the path: the third test fails.
- Replace `R2S2.icns` with a PNG, in a scratch copy: the fourth test fails.
- Cut the file, in a scratch copy: the length check of the fourth test fails.
- Move one SVG away: the fifth test fails.

These tests do not prove the bundle.
Only a real `cargo bundle` on macOS proves the plist keys, the icon file in `Contents/Resources`, and the signature.
Those are in the verify list of step 1.
No test runs them, because the tests run on Linux, and a build of the app takes over a minute.
That is a stated gap, and it stays in "Risks".

### Part 4: README (step 1) and known-gaps (step 2)

Step 1 changes `README.md`, "Build and run":

- A paragraph "macOS app", after the `cargo run` block.
  It says that the build makes a plain binary, and that these two commands make an app bundle.
- Install: `cargo install cargo-bundle --version 0.11.0`.
  Without the version, Cargo installs the newest one, 0.12.0, which is untested.
- The two commands, in one code block, run from the workspace root:
  `cargo bundle --release -p r2s2 --format osx`, then `codesign --force --sign - target/release/bundle/osx/R2S2.app`.
- Why `--format osx`: without it, cargo-bundle also makes a `.dmg` file.
- Why the workspace root: a path that does not resolve gives a bundle with no icon and no error.
- The signature is ad-hoc.
  The bundle is for the Macs of the one who builds it.
  It has no Developer ID signature and no notarization, so a copy that comes from a download or a chat may not open on another Mac.
- Copy the bundle to `/Applications`, or to another place.
- The bundle uses the same database as the plain binary.
- The icon paragraph of Part 1.

Step 1 also changes `README.md`, "License": the sentence "The app icons come from Lucide" says "The icons in the window come from Lucide".
A sentence after it says that the app icon of the bundle is drawn for this project.

The proof that the two commands work comes first in step 1, in verify 1.
The README quotes only commands that the coder ran.

Step 2 changes `docs/known-gaps.md`:

- "Menus": the line about "the r2s2 app menu" says that a plain binary shows `r2s2`, and the bundle shows `R2S2`.
  Check 2 must confirm it first.
- A new short section "macOS app": the bundle has an ad-hoc signature, no minimum system version, and no Linux icon.
- The Local Network line, only if check 5 finds a prompt or a block.

The write-path exception:
the profile gives `README.md` and `docs/` outside `docs/spec/` to the documentation role.
Step 1 edits `README.md`, and step 2 edits `docs/known-gaps.md`, in a coding step, as milestones 2 to 7 did, because `AGENTS.md` says "Docs follow code".
The m5 and m7 plans name the same exception.
The brief for the coding agent must say so.
The milestone table row is not for either step: `docs/plan/` is outside the Coding role.

### Part 5: The spec move

The coding agent moves each rule that the code and the checks have made true, and writes the Behavior lines.
Step 1 moves the rules that its tests and its verify list prove.
Step 2 moves the rest, after the owner checks.

| Rule | Moves in |
|---|---|
| Bundle: `cargo bundle ... --format osx` makes `R2S2.app` | step 1 |
| Bundle: binary at `Contents/MacOS/r2s2` | step 1 |
| Bundle: name, identifier, category and the plist keys | step 1 |
| Bundle: version from the workspace | step 1 |
| Bundle: no `.dmg` file, no Linux icon | step 1 |
| Bundle: the Dock, Finder and app menu show "R2S2", the About panel shows name and version | step 2, after checks 2 and 3 |
| Signing: ad-hoc signature, and `codesign --verify` passes | step 1, because the verify list runs it |
| Signing: no Developer ID, no notarization | step 1 |
| Data: the same database | step 2, after check 4 |
| Icon: the bundle shows the icon in the Dock and in Finder (the first sentence of the rule) | step 2, after check 1 |
| Icon: `Info.plist` has `CFBundleIconFile`, and `Contents/Resources` holds the file (the second sentence) | step 1 |
| Icon: one look for light and dark, the art, the three drawings | step 1 |
| Icon: the SVG drawings are next to the `.icns` file | step 1 |
| Build: the icon path from the workspace root | step 1 |
| Build: the README has the two commands | step 1, with the README lines |

The icon rule "The bundle shows the icon in the Dock and in Finder.
Info.plist has CFBundleIconFile, and Contents/Resources holds the file." is one bullet.
Step 1 writes the second sentence as a Behavior line, and leaves the first one in Planned.
Step 2 moves the first one.

Behavior lines:

- "The workspace makes no app bundle and has no app icon": step 1 replaces it.
  The new line says that `cargo bundle` makes the bundle with the icon, and that a plain `cargo build` still makes the plain binary.
- "Slint's winit backend adds the macOS app menu, with a default About item.
  The app sets no text for it.": step 2 rewrites it with the result of checks 2 and 3.
  If the bundle shows "R2S2" and the version in the About panel with no code, the line says so.
  If it does not, step 2 stops, and the coordinator tells the owner.
  That is a new need, and it is not in this milestone.

### Flags

- Decision record: none.
- Migration: none.
- API change: none.
- New setting: the bundle table, which is not a runtime setting.
- New environment variable: none.
- Runbook: none.
- New dependency: none.
  The tests parse text, and cargo-bundle is a tool of the builder.
- Slint version change: none.
- tokio API: none.
- Write-path exception: step 1 edits `README.md`, and step 2 edits `docs/known-gaps.md` (Part 4).

## Tests that must exist

| Rule | Test or check |
|---|---|
| Name, identifier, category | `bundle_table_names_the_app`, and the plist check in verify 1 |
| Version from the workspace | `bundle_table_takes_the_workspace_version`, and the plist check in verify 1 |
| Icon path from the workspace root | `bundle_icon_path_resolves_from_the_workspace_root`, and the `Contents/Resources` check in verify 1 |
| The `.icns` file holds all sizes | `icon_file_is_an_icns_with_all_sizes` |
| Drawings next to the `.icns` file | `icon_drawings_sit_next_to_the_icns` |
| `.icns` made from the drawings | a new run of `make-icns.sh` gives the committed `R2S2.icns`, by `cmp`: step 1 |
| Signature | `codesign --verify`: step 1 verify 1 |
| Binary in the bundle | `ls`: step 1 verify 1 |
| No `.dmg` file | `ls target/release/bundle`: step 1 verify 1 |
| Dock, About, data, Local Network | owner checks 1 to 5 |

Failure path: the third test is the failure path that costs the most, so its proof comes first.

## Delivery

Each step is one commit on the branch `macos-app`.
Both steps pass the gate: `cargo test --workspace`, then `cargo clippy --workspace --all-targets` with no warnings for r2s2.
Before a push: `cargo build --release -p r2s2`.
Nobody runs `cargo run`, starts the bundle, reaches a real host, or reads the owner's database.
No step runs `cargo fmt`.
The owner pushes.

### Step 1: `build(slint): Add the cargo-bundle settings and the R2S2 app icon`

- Proof first: the table alone, with the icon path, makes a bundle that `codesign` signs, and the two README commands run as written.
  The coordinator ran this in a copy, so this is a check in the worktree before the README text.
- Files:
  - `crates/r2s2-slint/Cargo.toml`: the table (Part 2).
  - `crates/r2s2-slint/icon/`: the three drawings, `make-icns.sh` and `R2S2.icns` (Part 1).
  - `crates/r2s2-slint/src/main.rs`: the test module (Part 3).
  - `README.md`: the lines of Part 4.
  - `docs/spec/macos-app.md`: the spec move of step 1 (Part 5).
- Make `R2S2.icns` by running the script.
  Then copy the `icon/` folder to a scratch folder, and run the script of the copy.
  The script writes next to itself, so the committed file stays as it is.
  Compare the `R2S2.icns` of the copy with the committed one by `cmp`.
  The coordinator made the file twice from the three D drawings, with `rsvg-convert` and `iconutil`.
  The two files were byte for byte the same, and the same as the file from `render.py`.
  So the new run must give the same bytes.
  No test guards a later change of a drawing without a new `.icns` file, because `iconutil` runs on macOS only (see "Risks").
- Tests: Part 3, with the five proofs.
- Verify 1, on the real bundle, after the tests pass.
  The first command shows the missing-icon trap.
  It writes to the same `target/release/bundle/osx/R2S2.app`, so it comes first, and the list ends with a good, signed bundle for the owner checks:
  - Run `cargo bundle --release -p r2s2 --format osx` from `crates/r2s2-slint/` once, and see that the icon is missing.
    This proves the trap that the README names.
  - `cargo bundle --release -p r2s2 --format osx` from the workspace root, and `ls target/release/bundle`, which holds only `osx`.
  - `codesign --force --sign - target/release/bundle/osx/R2S2.app`, then `codesign --verify --verbose target/release/bundle/osx/R2S2.app`.
  - `plutil -p target/release/bundle/osx/R2S2.app/Contents/Info.plist` shows the keys of "Facts that shape the plan", and `CFBundleIconFile` is `R2S2.icns`.
  - `Contents/MacOS` shows `r2s2`, and `Contents/Resources` shows `R2S2.icns`.
  - The coder does not start the bundle.
- `git status` must show no change of `Cargo.lock`.
- Done when, the spec move: the rules marked "step 1" in Part 5, the Behavior line replaced, and the README has the lines of Part 4.
- First caller: the command in the README runs the table.
  Nothing in code calls it, and nothing ships a service with no caller.

### Step 2: `docs: Record the owner checks of the app bundle`

- Role: the coding agent, with the write-path exception of Part 4.
  It runs only after the owner reports owner checks 1 to 6.
- Files: `docs/spec/macos-app.md` and `docs/known-gaps.md`.
- It moves the rules marked "step 2" in Part 5, and it rewrites the Behavior line about the app menu.
  A rule whose check failed stays Planned, and the coordinator tells the owner.
- `docs/known-gaps.md`: the "Menus" line, the "macOS app" section, and the Local Network line if check 5 finds a prompt or a block.
- Gate: `cargo test --workspace`.
  The spec and the known gaps have no test, so the review is the check.

## Owner checks

By hand, on the real bundle from step 1, with no risk to the data.
The path `target/release/bundle/osx/R2S2.app` starts from the worktree of the branch, `/Users/mike/Code/R2S2/.claude/worktrees/macos-app`, because the bundle is built there until the merge.
After the merge, a new build starts from the main checkout.
Checks 1, 2, 3 and 5 use another home folder, so the app opens a new empty database and not the real one.
Make the folder first: `mkdir -p /tmp/r2s2-home`.

Start: `open -n --env HOME=/tmp/r2s2-home target/release/bundle/osx/R2S2.app`.
`open --env VAR=value` is in the manual page of `open` on macOS 27.
The coordinator started a dummy Rust bundle with `open -n -W --env HOME=<folder> <app>`, and `std::env::home_dir()` gave that folder.
The owner's first sign is still the sidebar: it must be empty.
If the sidebar shows the real feeds, quit the app at once, and do no other check.
An app that `open` starts uses the Local Network permission of the bundle, and a start from a terminal uses the permission of the terminal.
So check 5 needs `open`.
Never double-click the bundle, and never run `open` without `--env`, except in checks 4 and 6.
Those two open the real database.

1. **Icon.**
   The Dock and Finder show the D icon: the white R with the small orange feed symbol, on the dark tile.
   Look at the Dock at a small and a large size, and at the Finder list view, icon view and Get Info panel.
   Check how macOS 27 draws the plain icon: whether it adds a plate behind it, and whether the tile looks too small.
   Check the tile edge on a dark Dock and a light Dock.
   The Dock can keep an old icon, so if it shows a generic one, run `killall Dock` and look again.
2. **Name.**
   The Dock tooltip, the title of the app menu and the Force Quit list show "R2S2", not "r2s2".
3. **About.**
   The About item of the app menu shows "R2S2" and the version `0.1.0`.
4. **Data.**
   This check opens the real database.
   First copy the folder `~/Library/Application Support/R2S2` to a safe place.
   Then start the bundle with a double-click, and see that the feeds of the plain binary are there.
   Quit the app before you start the plain binary, because both use the same file.
5. **Local Network.**
   With `HOME=/tmp/r2s2-home`, add a feed that a computer on the local network serves (a LAN address and not `localhost`).
   See whether macOS asks for Local Network access for R2S2, and whether the fetch works after the answer.
   Tell the coordinator what you saw.
6. **Where it lives.**
   Do this after check 4, and after its copy of the data folder.
   This check starts the app from Finder, so it opens the real database too.
   Copy the bundle to `/Applications`, or to another place, and start it from Finder.
   See that macOS does not block it.

## Progress

Create these tasks, one set for each step `s1` and `s2`.
The build, verify and report tasks carry `metadata.stage` and `metadata.step`.

| Task | `metadata.stage` | `metadata.step` |
|---|---|---|
| Build step N | `build` | `sN` |
| Verify step N (gate, and the verify list) | `verify` | `sN` |
| Report step N | `report` | `sN` |

The review loop creates its own review task, with `metadata.stage` `review`.
The coordinator then sets that task's `metadata.step` with one `TaskUpdate`.
Step 2 starts only after the owner reports owner checks 1 to 6.

Parallel strands: none.

- Step 2 needs the owner checks, which need the bundle of step 1.
- There are two steps, and the second depends on the first.

## Risks

- **No test builds the bundle.**
  The tests run on Linux.
  A wrong plist key, a missing signature or a missing icon in `Contents/Resources` shows only in verify 1 and in the owner checks.
  The static tests catch the three causes that the owner named: a wrong name, a wrong version and a wrong icon path.
  A cargo-bundle change that drops a key is not caught.
- **cargo-bundle version.**
  The coordinator ran 0.11.0.
  Version 0.12.0 is on crates.io, and it is untested.
  The README asks for 0.11.0 with `--version`, because `cargo install` takes the newest.
- **The icon in macOS 27 is unverified.**
  Newer macOS can draw an old-style `.icns` icon with a plate or a smaller body.
  The art has the template margin already, so it can look small.
  The fix would be an Icon Composer file, which is out of scope and needs Xcode tools.
  Owner check 1 decides this.
- **The dark tile edge.**
  The design page records it: 1.16 to 1 against a dark background at the bottom.
  The owner chose D with that weakness known.
- **The About panel.**
  The Behavior line says the app sets no About text.
  If the bundle's About panel shows no version, the fix is code, and it is not in this milestone.
  Step 2 stops there.
- **No test guards a stale `.icns` file.**
  A later change of a drawing with no new `.icns` file passes every test.
  `iconutil` runs on macOS only, and `rsvg-convert` also runs on Linux, so the tests, which run on Linux too, cannot make the file again, because they lack `iconutil`.
  The review of a change in `icon/` is the guard.
- **Two sources of the drawings.**
  `render.py` still draws its own D drawings, and the project copies are the source of the icon.
  After a later change in `render.py`, the two can differ.
  The spec says this is the intent.
- **No minimum system version.**
  The bundle has no `LSMinimumSystemVersion`, so macOS does not stop an old system from opening it.
  The owner's Macs are the only target.
- **Step-back.**
  The change is small: one table, three SVG files, one `.icns` file, one script, one test module, and docs.
  The app code does not change, and the tool is the one the owner chose.
  A cheaper design does not exist: a plain binary has no icon.
  The proportion is right.
- **The `.icns` file is a binary file in git.**
  It changes rarely, so the size cost is small.
