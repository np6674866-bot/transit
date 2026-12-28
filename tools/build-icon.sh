#!/usr/bin/env bash
# Erzeugt die Programmsymbole aus assets/logo*.svg (braucht ImageMagick und librsvg2-bin).
# Kleine Größen bekommen einen kräftigeren Rand, damit er sichtbar bleibt.
set -euo pipefail
cd "$(dirname "$0")/../assets"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
for n in 16 20 24; do rsvg-convert -w $n -h $n logo-klein.svg -o "$tmp/$n.png"; done
for n in 32 40 48; do rsvg-convert -w $n -h $n logo-mittel.svg -o "$tmp/$n.png"; done
for n in 64 128 256; do rsvg-convert -w $n -h $n logo.svg -o "$tmp/$n.png"; done
convert "$tmp"/{256,128,64,48,40,32,24,20,16}.png icon.ico
convert "$tmp/64.png" -depth 8 rgba:icon-64.rgba
cp "$tmp/256.png" icon.png
rsvg-convert -w 48 -h 48 logo-klein.svg -o logo-tab.png
