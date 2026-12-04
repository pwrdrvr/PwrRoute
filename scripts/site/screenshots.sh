#!/usr/bin/env bash
# Regenerates PwrRoute's product-page screenshots and social card from the
# `screens` example's fixture data: contrived, never this machine's links.
# The pages live in the pwrdrvr.github.io repo (pwrdrvr.com/pwrroute/), not
# here, so the images never enter this repo's history; this README shows them
# from there.
#
#   bash scripts/site/screenshots.sh ~/pwrdrvr/pwrdrvr.github.io/public/pwrroute
#
# Writes OUT/screenshots/*.webp and OUT/og-card.png. macOS only (the headless
# renderer is Metal). Needs ImageMagick (`magick`), libwebp (`cwebp`) and
# Google Chrome. `--app-icons` draws the browsers' own icons from what this Mac
# has installed, so install Chrome, Edge, Firefox, Safari and Slack first or
# those rows keep their letter badges.
set -euo pipefail

[[ $# -eq 1 ]] || { echo "usage: $0 OUT_DIR (pwrdrvr.github.io/public/pwrroute)" >&2; exit 2; }
repo="$(cd "$(dirname "$0")/../.." && pwd)"
dest="$(mkdir -p "$1" && cd "$1" && pwd)"
out="$dest/screenshots"
mkdir -p "$out"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
chrome="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"

for tool in magick cwebp; do
  command -v "$tool" >/dev/null || { echo "needs $tool (brew install imagemagick webp)" >&2; exit 1; }
done
[[ -x "$chrome" ]] || { echo "needs Google Chrome in /Applications" >&2; exit 1; }

cd "$repo"
cargo build -p pwrroute-app --example screens
screens="${CARGO_TARGET_DIR:-$repo/target}/debug/examples/screens"
"$screens" "$work/dark" --app-icons --marketing >/dev/null
"$screens" "$work/light" --app-icons --marketing --light >/dev/null

webp() { cwebp -quiet -q 82 -m 6 "$1" -o "$2"; }
# An image's width or height, so crops and masks follow the window's real size.
width() { magick identify -format '%w' "$1"; }
height() { magick identify -format '%h' "$1"; }

# Only this run's images: a shot that was dropped or renamed must not stay
# published from an earlier run.
rm -f "$out"/*.webp

# Whole screens: the example's name, then the site's.
while read -r shot name; do
  webp "$work/dark/$shot.png" "$out/$name.webp"
done <<'EOF'
app-0-overview-routing overview
app-1a rules
app-2b-add-rule add-rule
app-2a test-link
app-2b activity
importer-review finicky-import
tray-1a tray
tray-send-next tray-send-next
tray-hold-next tray-hold-next
tray-quick-rule tray-quick-rule
EOF
webp "$work/light/app-0-overview-routing.png" "$out/overview-light.webp"

# Settings panes are tall: keep the top, where each pane says what it is.
while read -r shot name height; do
  magick "$work/dark/$shot.png" -crop "$(width "$work/dark/$shot.png")x$height+0+0" +repage "$work/$name.png"
  webp "$work/$name.png" "$out/$name.webp"
done <<'EOF'
settings-1a local-agents 1560
settings-privacy privacy 1240
settings-sync sync 1500
EOF

# The hero: the Overview with the tray's Send panel over its corner.
round() { # in out width height radius
  magick "$1" \( +clone -alpha extract -fill black -colorize 100 -fill white \
    -draw "roundrectangle 0,0 $(($3 - 1)),$(($4 - 1)) $5,$5" \) \
    -alpha off -compose CopyOpacity -composite "$2"
}
shadow() { magick "$1" \( +clone -background black -shadow "$3" \) +swap -background none -layers merge +repage "$2"; }
# The window is cut to 1590px tall (its top, down to the routing map); the
# tray hangs off its lower right, 400px in from the window's right edge.
overview="$work/dark/app-0-overview-routing.png"
tray_src="$work/dark/tray-send-next.png"
win_w=$(width "$overview")
tray_w=$(width "$tray_src")
tray_h=$(height "$tray_src")
magick "$overview" -crop "${win_w}x1590+0+0" +repage "$work/win-raw.png"
round "$work/win-raw.png" "$work/win.png" "$win_w" 1590 28
shadow "$work/win.png" "$work/win-sh.png" 60x40+0+24
round "$tray_src" "$work/tray.png" "$tray_w" "$tray_h" 24
shadow "$work/tray.png" "$work/tray-sh.png" 75x36+0+22
magick -size "$((win_w + tray_w))x$((1590 + tray_h))" xc:none "$work/win-sh.png" -geometry +0+0 -composite \
  "$work/tray-sh.png" -geometry "+$((win_w - 400))+$((1590 - tray_h + 186))" -composite -trim +repage "$work/hero.png"
cwebp -quiet -q 84 -m 6 -alpha_q 100 "$work/hero.png" -o "$out/hero.webp"

# The social card, from its HTML source beside copies of what it shows.
mkdir -p "$work/card"
cp "$repo/scripts/site/og-card.html" "$out/hero.webp" "$work/card/"
cp "$repo/packaging/icon/PwrRoute.svg" "$work/card/favicon.svg"
"$chrome" --headless=new --hide-scrollbars --virtual-time-budget=4000 --window-size=1200,630 \
  --screenshot="$dest/og-card.png" "file://$work/card/og-card.html" 2>/dev/null

echo "Wrote $(ls "$out" | wc -l | tr -d ' ') screenshots to $out and $dest/og-card.png."
echo "Look at each one before committing there: the fixtures change with the app."
