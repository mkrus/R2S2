#!/bin/sh
# Make R2S2.icns again from the three SVG drawings next to this script.
# Needs rsvg-convert (librsvg) and iconutil (macOS).
# 16 pixels use r2s2-16.svg, 32 pixels use r2s2-32.svg, 64 pixels and up use r2s2.svg.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
set_dir="$work/R2S2.iconset"
mkdir "$set_dir"

draw() {
    case "$1" in
        16) src=r2s2-16.svg ;;
        32) src=r2s2-32.svg ;;
        *) src=r2s2.svg ;;
    esac
    rsvg-convert -w "$1" -h "$1" "$here/$src" -o "$set_dir/$2.png"
}

draw 16 icon_16x16
draw 32 icon_16x16@2x
draw 32 icon_32x32
draw 64 icon_32x32@2x
draw 128 icon_128x128
draw 256 icon_128x128@2x
draw 256 icon_256x256
draw 512 icon_256x256@2x
draw 512 icon_512x512
draw 1024 icon_512x512@2x

iconutil -c icns "$set_dir" -o "$here/R2S2.icns"
