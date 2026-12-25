#!/bin/sh
# Renders every state of every design, in the light and the dark theme.
V=/Users/Shared/Developer/slint/target/release/slint-viewer
cd "$(dirname "$0")"
shot() {
  $V --edition 1.19 --style fluent-$1 --component $2 --screenshot renders/$3-$1.png --size $4 $5
}
for t in light dark; do
  shot $t Dialogs a-dialogs 1280x2300 design_a.slint
  shot $t Sidebars a-sidebar 1100x1150 design_a.slint
  shot $t Dialogs b-dialogs 1400x2200 design_b.slint
  shot $t Sidebars b-sidebar 1100x1700 design_b.slint
  shot $t Dialogs c-dialogs 1280x2300 design_c.slint
  shot $t Sidebars c-sidebar 1100x2160 design_c.slint
  shot $t Removal removal 1280x910 removal.slint
  shot $t Menus menus 1420x400 menus.slint
done
