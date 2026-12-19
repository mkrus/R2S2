# macOS app bundle

The R2S2.app bundle and its app icon, for the owner's own Macs.
Code: `crates/r2s2-slint/Cargo.toml` and `README.md`.

## Behavior

- `cargo build --release -p r2s2` makes the plain binary `target/release/r2s2`.
  The workspace makes no app bundle and has no app icon.
- The data path comes from the home folder, not from the place of the binary.
  On macOS the database is in the `R2S2` folder of `~/Library/Application Support`.
- Slint's winit backend adds the macOS app menu, with a default About item.
  The app sets no text for it.

## Planned

### Bundle

- **Not built:** `cargo bundle --release -p r2s2 --format osx` makes `target/release/bundle/osx/R2S2.app`.
  This replaces the Behavior line "The workspace makes no app bundle and has no app icon", for the bundle.
  The settings are in a `[package.metadata.bundle]` table in `crates/r2s2-slint/Cargo.toml`.
  Without `--format osx`, cargo-bundle also makes a `.dmg` file on macOS, so every command uses `--format osx`.
- **Not built:** The bundle holds the binary at `Contents/MacOS/r2s2`.
- **Not built:** The table sets the name to "R2S2", the identifier to `com.hupahup.r2s2`, and the category to "News".
  `Info.plist` then has `CFBundleName` and `CFBundleDisplayName` set to "R2S2".
  It has `CFBundleIdentifier` set to `com.hupahup.r2s2`, and `LSApplicationCategoryType` set to `public.app-category.news`.
- **Not built:** The bundle version is the workspace version in `Cargo.toml`.
  `CFBundleShortVersionString` equals it, and the table holds no version of its own.
- **Not built:** The Dock, Finder and the title of the app menu show the name "R2S2".
  The About panel shows the name and the version.
- **Not built:** The app has no `.dmg` file and no Linux icon.

### Signing

- **Not built:** The bundle has an ad-hoc signature, made with `codesign --force --sign - target/release/bundle/osx/R2S2.app`.
  `cargo bundle` does not sign, so this is a second step.
  `codesign --verify` passes on the signed bundle.
- **Not built:** The bundle has no Developer ID signature and no notarization.
  It is for the Macs of the owner only.

### Data

- **Not built:** The bundle opens the same database as the plain binary, so it shows the feeds that exist now.
  The data folder does not change.

### Icon

- **Not built:** The bundle has an app icon, as an `.icns` file in `crates/r2s2-slint/`.
  This replaces the Behavior line "The workspace makes no app bundle and has no app icon", for the icon.
  The icon has one look for the light and the dark appearance.
- **Not built:** The bundle shows the icon in the Dock and in Finder.
  `Info.plist` has `CFBundleIconFile`, and `Contents/Resources` holds the file.
- **Not built:** The icon art belongs to the project.
  It shows a white R with a small orange feed symbol at its foot, on a dark slate tile.
  The drawing is in [the app icon design page](../design/app-icon/README.md), as draft D.
- **Not built:** The icon has three drawings, one for each range of picture size.
  Sizes are pixels of the pictures in the `.icns` file, so a 16 point picture for a Retina screen has 32 pixels.
  The drawing for 16 pixels has a dot as its feed symbol.
  The drawing for 32 pixels has a dot with one arc.
  The drawing for 64 pixels and up has a dot with two arcs.
- **Not built:** The three SVG drawings are next to the `.icns` file in `crates/r2s2-slint/`, and the `.icns` file is made from them.
  These drawings are the source of the icon.
  The design page is the record of the choice, and it can differ from them after a later change.

### Build

- **Not built:** The table names the icon by its path from the workspace root.
  cargo-bundle resolves that path against the folder that the command runs in, so the command runs from the workspace root.
  A path that does not resolve gives a bundle with no icon and no error.
- **Not built:** `README.md` has the build steps for the bundle, in two commands.
  The first is `cargo bundle --release -p r2s2 --format osx`.
  The second is the `codesign` command of the Signing section.
  Each builder installs `cargo-bundle`, and the README says so.
