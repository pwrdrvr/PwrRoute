# Contributing to PwrRoute

Thanks for helping improve PwrRoute. The project is MIT-licensed; by
submitting a contribution, you agree that it may be distributed under that
license.

Use [GitHub Issues](https://github.com/pwrdrvr/PwrRoute/issues) for
reproducible bugs and focused feature proposals. Do not report vulnerabilities
publicly; follow [SECURITY.md](SECURITY.md) instead.

Read [AGENTS.md](AGENTS.md) before starting a change; it and the
`AGENTS.md` beside each crate hold the rules each part of the code keeps.

For anything bigger than a small fix, open an issue first so we can agree on
the shape before you spend time on it. The design in [design/](design/)
decides how screens look and behave.

## Development setup

PwrRoute is a Cargo workspace. `rust-toolchain.toml` pins Rust 1.100.1, and rustup
installs it on first use. The lint chain needs cargo-deny, cargo-about,
Node.js 22 or newer for the dependency-free CI classifier tests, and
Python 3.9 or newer for the mocked macOS packaging checks.

```bash
git clone https://github.com/pwrdrvr/PwrRoute.git
cd PwrRoute
node scripts/ci/cargo-deny.cjs install
node scripts/ci/cargo-about.cjs install
cargo run -p pwrroute-app
```

The installers build [cargo-deny](https://github.com/huntharo/cargo-deny) and
[cargo-about](https://github.com/huntharo/cargo-about) with `--locked` at the
commits in [cargo-deny.rev](scripts/ci/cargo-deny.rev) and
[cargo-about.rev](scripts/ci/cargo-about.rev). The cargo-about build enables
its `cli` feature. Both forks pin the optimized SPDX scanner. Other builds
of the same versions can use a different scanner.
Rerun the installers after a pin change or when setting up another worktree.
Use `check` in place of `install` to verify Cargo's Git source, revision and
the executable checksum. Lint and both notice generators run the verified
binaries under `.local/` directly, so global installs can stay on your PATH.

When updating the cargo-about pin, compare both the workspace and Velopack notices.
Regenerate `licenses/velopack.txt` first with `scripts/release/velopack-notices.sh`,
then run `cargo xtask licenses` to include it in the combined notices.

On Linux, install GPUI's system libraries first with
`scripts/ci/install-linux-deps.sh` (Debian and Ubuntu).

On macOS, PwrAgent's **Start** action (from
`.codex/environments/environment.toml`) runs `bash scripts/dev/start.sh`.
It builds the debug app, quits the running PwrRoute copy, then bundles and
launches this checkout's app with `--make-default`. macOS may ask you to
approve the default-browser change. It uses your usual rules and settings.

The app stays at `<worktree>/target/dev/PwrRoute.app` across rebuilds, even
when `CARGO_TARGET_DIR` points to a shared build cache. Each worktree has its
own app path; switching worktrees may require approving another default
change. To build that bundle without launching or requesting ownership, run
`cargo xtask bundle --debug --app-only`. A normal launch never requests
ownership automatically, and `--dry-run` ignores `--make-default`.

Browser-profile scans save names, directory IDs and default markers to
`profiles.json` in PwrRoute's data folder. Installed and debug builds share
that file. If a later profile-index read is denied, known profiles remain
usable from this cache; Settings and launch diagnostics identify cached use.
The cache requires at least one successful read with this version of the app.
Rescan refreshes it when access is available; it does not contain raw browser
indexes, browsing history or credentials. Delete the file to forget it.

### GPUI hot reload

Install the external Dioxus CLI (`dx`) 0.7.10 to match the pinned Subsecond
version. Quit the running PwrRoute from its app menu before launching, since
a second instance normally activates the first and exits. To keep it running,
use a fresh directory for `PWRROUTE_E2E_ROUTER_DIR` and a separate
`PWRROUTE_MCP_ENDPOINT` for the debug copy (a short socket path on Unix or a
unique named pipe on Windows).

From the workspace root, run the bare debug app with dry-run routing:

```sh
dx serve --hot-patch --package pwrroute-app --bin pwrroute --features hot-reload --platform desktop --bundle server --profile pwrroute-hot-reload --codesign false --open false --args=--dry-run
```

The `pwrroute-hot-reload` profile inherits `dev`. The app's `Render::render`
edits can update the open window in place. A change in another workspace
crate may still require a restart.

## Repository map

- `crates/pwrroute-app` — the GPUI window, tray and first-run window;
  binary `pwrroute`. It hosts the router and the MCP server.
- `crates/pwrroute-engine` — the rules engine: Finicky v4 configs in QuickJS,
  `rules.json`, the trace and the Finicky importer.
- `crates/pwrroute-router` — the dispatch pipeline, recent dispatches,
  single instance and IPC.
- `crates/pwrroute-browsers` — the browser catalog, detection, profiles and
  launching.
- `crates/pwrroute-os` — link receipt and default-browser registration per
  OS.
- `crates/pwrroute-mcp` — the MCP server for local agents.
- `e2e` — Desktop E2E against the built app.
- `xtask` — lint, test, license notices, release checks and packaging.
- `packaging` — the macOS `Info.plist` template and the Linux desktop entry.
- `licenses`, `about.toml`, `deny.toml` — license gate and notice generation.
- `design` — the checked-in mirror of the Claude Design project; see
  `design/SOURCE.md`.

## How it's built

| Layer | Stack | Where it lives |
|---|---|---|
| Desktop app | Rust + GPUI (gpui-kit) | `crates/pwrroute-app/` |
| Rules engine | Rust + QuickJS (rquickjs) + oxc, running Finicky's config API | `crates/pwrroute-engine/` |
| Resident router | Rust: dispatch, trace buffer, single instance, IPC | `crates/pwrroute-router/` |
| Browsers | Rust: catalog, profiles, launch plans, Chromium's singleton socket | `crates/pwrroute-browsers/` |
| OS edge | Rust + objc2 (macOS), registry (Windows), xdg (Linux) | `crates/pwrroute-os/` |
| Local agent access | MCP over a per-user socket (a named pipe on Windows), with per-agent roles | `crates/pwrroute-mcp/` |

## Checks

Run the checks from the repository root:

```bash
cargo xtask lint
cargo xtask test
```

`cargo xtask lint` runs every check CI's Typecheck job runs, cheapest first:
rustfmt, CI classifier tests, clippy with warnings denied, cargo-deny and the
THIRD_PARTY_LICENSES check. Add a new repository-wide check to that chain in
`xtask/src/main.rs`,
not as a separate CI step.

For a documentation-only change, `cargo xtask lint` is the expected baseline.
If you skip a broader check, explain why in the pull request.

## Architecture and conventions

- Routing decisions come from Finicky's configuration API, run unchanged in
  the engine. Change routing behavior there, not in a Rust reimplementation.
- No `unsafe` outside a module that exists for it and says why.
- Treat URLs as private data. Keep full URLs in memory; logs on disk carry
  timings, never URL contents.
- Change the OS default browser only through an explicit action in the app
  or a launch with `--make-default` (including PwrAgent's Start action).

## Releases

Releases are cut by pushing a `vX.Y.Z` tag that matches the workspace version
in `Cargo.toml` and a `CHANGELOG.md` section; `cargo xtask release-check --tag
vX.Y.Z` verifies both. CI, preview builds, and signing secrets are in
[.github/workflows/README.md](.github/workflows/README.md).

## Pull requests

- Keep each PR focused on one coherent change.
- Use a Conventional Commit-style title: `type(scope): description`.
- Prefer `app`, `engine`, `router`, `rules`, `mcp`, `release`, `docs`, or `tests`
  when one of those scopes describes the change.
- Include tests for behavior changes, or state why the change is
  documentation-only.
- Record the commands and manual checks you ran.

If a dependency changes, regenerate and review the committed notices:

```bash
cargo xtask licenses
cargo xtask licenses --check
```

A new license id in `deny.toml` is a legal decision; make it in its own
commit and say why.

## Code derived from Finicky

Parts of PwrRoute are ported from [Finicky](https://github.com/johnste/finicky)
(MIT, Copyright (c) 2015-2025 John Sterling). Keep the Finicky notice in
`LICENSE` intact, keep any copyright header a ported file carries, and do not
use Finicky's name or icon as PwrRoute branding.

## Conduct

Participation is governed by [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

## Security

Do not report vulnerabilities in public issues or pull requests. Use GitHub
private vulnerability reporting, or email security@pwrdrvr.com. The full
policy, including what to put in a report, is in [SECURITY.md](SECURITY.md).
