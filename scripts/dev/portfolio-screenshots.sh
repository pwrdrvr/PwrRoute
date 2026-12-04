#!/usr/bin/env bash
# Renders PwrRoute's portfolio screenshots into OUT_DIR as NN-slug.png, with
# a manifest.md (pixel sizes, captions, commit). Print size: every PNG is a
# direct render at least 3000 px on its long side, window content only,
# over the fictional data in crates/pwrroute-app/examples/portfolio/.
#
#   bash scripts/dev/portfolio-screenshots.sh OUT_DIR [--dark]
#
# macOS only (the headless renderer is Metal). Light unless --dark.
set -euo pipefail

out=${1:?usage: portfolio-screenshots.sh OUT_DIR [--dark]}
# Where the caller meant, before the cd below: a relative OUT_DIR is theirs.
mkdir -p "$out"
out=$(cd "$out" && pwd)
# One flag, never an empty array: macOS's bash 3.2 calls "${a[@]}" of an
# empty array unbound under set -u.
palette=light
theme=--light
if [[ "${2:-}" == --dark ]]; then
  palette=dark
  theme=--dark-theme=tangerine-dark
fi

cd "$(dirname "$0")/../.."

if [[ "$(uname -s)" != Darwin ]]; then
  echo "The screens example renders with Metal: macOS only." >&2
  exit 1
fi

cargo build --locked -p pwrroute-app --example screens
bin="${CARGO_TARGET_DIR:-target}/debug/examples/screens"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The headless renderer draws at 2x; the zoom makes up the rest. 1.5 is a
# View > Zoom step; the two small windows go past the last step (2.0) as
# a plain scale factor, same layout.
"$bin" "$work" "$theme" --zoom=1.5 --portfolio \
  --only=pf-rules,pf-rule-editor,pf-test-link,pf-activity,pf-activity-no-rule >/dev/null
"$bin" "$work" "$theme" --raw-zoom=3.5 --portfolio --only=pf-approval >/dev/null
"$bin" "$work" "$theme" --raw-zoom=2.5 --only=first-run-plain >/dev/null

# file | rendered as | caption
shots=(
  "01-rules|pf-rules|The Rules screen: three rewrites and the ordered rules list, each rule with its match patterns, saved examples, target browser and profile, and today's link count."
  "02-rule-editor|pf-rule-editor|The Rules screen with rule 1 selected: its pattern and sender fields, and the Open in lanes offering each browser's profiles and private window, Google Chrome's Work profile chosen."
  "03-test-link|pf-test-link|Test a link: a link sent from Mail traced step by step through two rewrites that fire, the rewrite and rules that do not match, and rule 3, ending at the browser it would open in."
  "04-activity|pf-activity|Activity: eight recently dispatched links with sender, deciding rule, browser and profile, and time taken, one expanded to its trace (a rewrite, then rule 3, then Firefox)."
  "05-activity-no-rule|pf-activity-no-rule|Activity with the link no rule chose expanded: its trace says PwrRoute's default took it because no rule matched, and offers Add a rule."
  "06-agent-approval|pf-approval|The approval window for a new local agent (MCP client) asking for access: the Reader, Opener and Editor role cards, what the chosen role can and cannot do, and Deny or Allow as Reader."
  "07-first-run|first-run-plain|The first-run window: where every other link should go (Google Chrome, Personal), then the step that makes PwrRoute the default browser."
)

commit=$(git rev-parse HEAD)
# [workspace.package]'s version, the first `version =` in Cargo.toml.
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
dirty=""
if [[ -n "$(git status --porcelain --untracked-files=no)" ]]; then
  dirty=" (with uncommitted changes)"
fi
{
  echo "# PwrRoute portfolio screenshots"
  echo
  echo "- App: PwrRoute v$version, commit \`$commit\`$dirty."
  echo "- Rendered $(date +%F) by \`scripts/dev/portfolio-screenshots.sh\` with the headless Metal renderer (\`crates/pwrroute-app/examples/screens.rs --portfolio\`), $palette palette."
  echo "- Lossless RGBA PNG, opaque, window content only (no title bar buttons, shadow or desktop). Each file is a direct render at its final size; nothing is upscaled."
  echo "- Fictional data only: example.com, .org, .net and acme.example hosts, Work and Personal profiles, letter badges instead of app icons. Routing status, the default browser and the release build line are contrived; nothing is read from the machine."
  echo
  echo "| File | Pixels | Caption |"
  echo "| --- | --- | --- |"
  for shot in "${shots[@]}"; do
    IFS='|' read -r name rendered caption <<<"$shot"
    cp "$work/$rendered.png" "$out/$name.png"
    size=$(sips -g pixelWidth -g pixelHeight "$out/$name.png" | awk '/pixel/ {print $2}' | paste -sd x -)
    echo "| \`$name.png\` | ${size/x/ x } | $caption |"
  done
} >"$out/manifest.md"

echo "Wrote ${#shots[@]} PNGs and manifest.md to $out"
