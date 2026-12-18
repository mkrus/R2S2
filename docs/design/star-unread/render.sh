#!/bin/sh
# Renders every state of every design, in the light and the dark theme.
V=/Users/Shared/Developer/slint/target/release/slint-viewer
cd "$(dirname "$0")"
for d in a b c mix; do
  for t in light dark; do
    for p in "Main main 1000x560" "Unfocused unfocused 1000x560" "AfterUnread after-unread 1000x560" "Starred starred 1000x560" "StarredFocused starred-focused 1000x560" "Sources sources 1000x560" "Feed feed 1000x560" "Narrow narrow 650x560" "NarrowBar narrow-bar 650x560" "NarrowFeed narrow-feed 650x560" "Wide wide 1600x560" "Sides sides 880x330" "View view 560x700"; do
      set -- $p
      $V --edition 1.19 --style fluent-$t --component $1 --screenshot renders/$d-$2-$t.png --size $3 design_$d.slint
    done
  done
done
# The long sidebar, scrolled down, light only.
$V --edition 1.19 --style fluent-light --component LongSideStates --screenshot renders/mix-long-side-light.png --size 660x560 design_mix.slint
