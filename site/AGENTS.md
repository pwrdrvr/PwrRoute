# site/: PwrRoute's marketing site

Jekyll, built by `.github/workflows/pages.yml` with GitHub's own
`actions/jekyll-build-pages` (the github-pages gem, so only its whitelisted
plugins) and served at <https://pwrdrvr.com/PwrRoute/>. The organization site
`pwrdrvr.github.io` carries the `pwrdrvr.com` domain, so this project site
needs no CNAME; never add one. `baseurl` is `/PwrRoute`: every internal link
goes through `relative_url`, and the workflow fails on one that doesn't
resolve. There is no JavaScript; keep it that way, so every download works
with scripts off.

- `index.html` is the landing page; `compare/` holds the hub and one page per
  rival, all on `_layouts/compare.html`.
- `_data/compare.yml` is every fact about another product, plus the speed
  numbers, with the date checked. Table cells come only from there.
- Downloads are the stable-name aliases in `_config.yml` → `download`, the
  same names as the README's buttons. Never hardcode a release URL in a page.
- Styles are `assets/css/site.css`, on the app's dark tokens
  (`design/pwrroute.css`).

## Build it locally

```bash
LANG=en_US.UTF-8 jekyll build -s site -d /tmp/pwrroute-site   # github-pages gem
mkdir -p /tmp/serve && ln -sfn /tmp/pwrroute-site /tmp/serve/PwrRoute
python3 -m http.server 4391 --bind 127.0.0.1 -d /tmp/serve      # check the port is free first
# then http://127.0.0.1:4391/PwrRoute/
```

## Screenshots

`bash scripts/site/screenshots.sh` (macOS) renders the `screens` example with
`--app-icons --marketing` (a release build that is the default browser) over
its contrived fixtures and writes every image in `assets/screenshots/` plus
`assets/social/og-card.png`. The README uses the same files. Never put a real
link, Activity entry or trace in an image: URLs are private data. Look at
every image before committing; when the window changes, rerun the script.

## Comparison claims

- Every claim about another product needs a source: its site, store page,
  docs, README, release notes or source. Put the date checked in
  `_data/compare.yml` and update `checked` when you recheck.
- Say "Not documented" when the sources are silent, never "No".
- Every page says where the rival is ahead. Keep that section honest: it is
  why the rest is believed.
- Claims about PwrRoute must be true of `pwrroute_version` in
  `_data/compare.yml`, which the pages name beside the release marked
  Latest. Known limits as of 0.19.0: the direct Chromium handoff is macOS
  only (Chrome, Chromium and Edge, every channel, when running); Sent from
  matching is macOS only; no regex in visual rules (JS configs only); no
  window-title matching; no Safari profiles; no Safe Links unwrapping;
  Linux ships .deb and .tar.gz only; no picker; no browser extension.
- Finicky's configuration API (`crates/pwrroute-engine/assets`) ships inside
  PwrRoute, MIT, Copyright John Sterling. Never say PwrRoute contains no
  Finicky code; say it runs Finicky's configuration API unchanged.
- Don't name competitors' trademarks in a way that implies endorsement, and
  don't use their logos.

## Speed numbers

The numbers in `_data/compare.yml` → `speed` come from one Mac's
`~/Library/Logs/PwrRoute/main.log` (and `main.old.log`): the per-link
`total=` timing, from receipt to the browser's acknowledgement, which the log
records without the URL. To re-measure, take every `outcome=opened` line's
`total=`, and report the count, median, p99, share under 100 ms, the worst,
and the date range. Say which browser the links went to. Don't round a number
in your favor, and don't claim a speedup on Windows or Linux.
