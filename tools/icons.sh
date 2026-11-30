#!/usr/bin/env bash
# Makes the app icon's PNGs from design/icon/*.svg: Chromium draws the SVG at 512 px on a transparent
# ground (ImageMagick's own SVG renderer gets the gradients wrong), ImageMagick scales down. 16 and 24 px
# come from the simplified quaideck-small.svg (brand README §8).
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

render() { # <svg> <out.png>
  printf '<!doctype html><html><body style="margin:0;background:transparent"><img src="file://%s" width="512" height="512"></body></html>' "$PWD/$1" > "$work/page.html"
  chromium --headless=new --disable-gpu --hide-scrollbars --default-background-color=00000000 \
    --window-size=512,512 --screenshot="$2" "file://$work/page.html" >/dev/null 2>&1
}

render design/icon/quaideck.svg "$work/big.png"
render design/icon/quaideck-small.svg "$work/small.png"

out=src-tauri/icons
cp "$work/big.png" "$out/icon.png"
cp "$work/big.png" "$out/512x512.png"
for s in 256 128 64 48 32; do convert "$work/big.png" -resize ${s}x${s} "PNG32:$out/${s}x${s}.png"; done
cp "$out/256x256.png" "$out/128x128@2x.png"
for s in 24 16; do convert "$work/small.png" -resize ${s}x${s} "PNG32:$out/${s}x${s}.png"; done
cp design/icon/quaideck.svg public/quaideck.svg
echo "icons written to $out"
