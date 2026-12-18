#!/bin/sh
# Renders every state of every design, in the light and the dark theme.
V=/Users/Shared/Developer/slint/target/release/slint-viewer
cd "$(dirname "$0")"
for t in light dark; do
  for d in a b c; do
    $V --edition 1.19 --style fluent-$t --component Targets --screenshot renders/$d-targets-$t.png --size 830x984 design_$d.slint
    $V --edition 1.19 --style fluent-$t --component Edge --screenshot renders/$d-edge-$t.png --size 960x540 design_$d.slint
    $V --edition 1.19 --style fluent-$t --component More --screenshot renders/$d-more-$t.png --size 1570x500 design_$d.slint
  done
  $V --edition 1.19 --style fluent-$t --component Refused --screenshot renders/refused-$t.png --size 1100x556 shared.slint
  $V --edition 1.19 --style fluent-$t --component Dragged --screenshot renders/dragged-$t.png --size 830x2436 shared.slint
  $V --edition 1.19 --style fluent-$t --component MenuContext --screenshot renders/menu-context-$t.png --size 880x520 shared.slint
  $V --edition 1.19 --style fluent-$t --component MenuEdit --screenshot renders/menu-edit-$t.png --size 880x470 shared.slint
  $V --edition 1.19 --style fluent-$t --component MenuMore --screenshot renders/menu-more-$t.png --size 880x400 shared.slint
done
