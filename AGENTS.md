# ArcVault - AI Agent Development Guide

## Project Overview

ArcVault is a macOS desktop app for creating Windows-compatible ZIP files.
Built with Tauri 2 + SvelteKit 5 + Tailwind 4.

## Architecture

```
arcvault/
├── src/                    # SvelteKit frontend
│   ├── routes/+page.svelte # Main UI
│   ├── routes/licenses/    # Third-Party Licenses window
│   ├── routes/about/       # About window (version + build time)
│   ├── lib/built.ts        # Formats the build time line of the About window
│   └── app.html            # HTML template
├── src-tauri/              # Tauri/Rust backend
│   ├── src/lib.rs          # Tauri command definitions, menu
│   ├── src/update.rs       # Check for Updates… (tauri-plugin-updater, all in Rust)
│   ├── src/pending_zip.rs  # <name>.processing.zip until the ZIP is complete
│   ├── src/jobs.rs         # Archive jobs vs. installing an update (one lock)
│   ├── Cargo.toml          # Rust dependencies
│   └── capabilities/       # Tauri permissions
└── static/                 # Static files
```

## Important Technical Decisions

### ZIP Compression Method

- Uses Rust `zip` crate instead of `ditto` command
- Reason: `ditto` does not set UTF-8 Language Encoding Flag (bit 11), causing garbled Japanese filenames on Windows
- The `zip` crate automatically sets this flag

### A ZIP Gets Its Name When It Is Complete

`zip_folder` / `zip_files` write to `<name>.processing.zip` (`src-tauri/src/pending_zip.rs`) and
rename it to `<name>.zip` after the archive is finalized, so the app dying halfway does not
leave a truncated `<name>.zip`. A job that fails deletes its `.processing.zip`; one left by a
crash stays (it cannot be told from another process's running job), and the next job then uses
`<name>_1.processing.zip`. The free final name (`<name>_1.zip`, ...) is picked at the rename, not at
the start, and reserved with an empty file because a rename replaces an existing target.

### Tauri Commands

Defined in `src-tauri/src/lib.rs`:

Each of `zip_folder` / `zip_files` / `unzip_archive` holds a `jobs::Job` while it runs (see
"Updates").

- `zip_folder`: Compress a single folder to ZIP
- `zip_files`: Compress multiple files/folders to ZIP
- `unzip_archive`: Extract a ZIP (Archive/Extract tabbed UI). Decodes Shift-JIS (CP932) filenames to avoid mojibake on Windows-made ZIPs, supports password-protected archives (ZipCrypto + AES), and can optionally convert Shift-JIS text files to UTF-8
- `get_downloads_dir`: Get Downloads folder path
- `get_desktop_dir`: Get Desktop folder path
- `get_parent_dir`: Get parent directory path
- `third_party_notices`: Return the embedded `THIRD-PARTY-NOTICES.txt` (for the licenses window)
- `about_info` (`src-tauri/src/about.rs`): Name, version, build time and time zone abbreviation for the About window

### Excluded Files

Automatically excluded from ZIP:
- `.DS_Store`
- `__MACOSX`
- Files starting with `._`

## Development Commands

```bash
# Development server
pnpm tauri dev

# Frontend build only
pnpm build

# Rust backend build only
cd src-tauri && cargo build --release

# Full app build
pnpm tauri build

# Icon generation
pnpm tauri icon /path/to/icon.png

# Release: bump the version and push it; the push triggers the GitHub Actions build
pnpm release

# Build, sign, notarize and staple the .app, then install it in /Applications (macOS only)
pnpm local-deploy
```

`pnpm local-deploy` (`scripts/local-deploy.sh` + `scripts/notarize-app.sh`, copied from
cyberneura/stashling) signs with `Developer ID Application: Cyberneura K.K.` and notarizes with
the Keychain profile `cyberneura-notary` (override with `NOTARY_PROFILE`). It checks the
notarization credentials before building, does not let Tauri notarize (the notarization
`APPLE_*` variables and `APPLE_CERTIFICATE*` are unset, so the Keychain identity signs), notarizes and staples once after the build, and swaps the app into `/Applications` with `mv`
from the same volume, putting the previous version back on failure. It is also in `.j-menu.yaml`.

## Release

- `.github/workflows/release.yml` runs on every push to `main` (and on `workflow_dispatch`
  as a retry). A `plan` job reads `src-tauri/tauri.conf.json` and asks the GitHub API whether
  `v<version>` is already a published Release: 404 means release, 200 means nothing to do,
  anything else fails the run rather than guessing. Only then do `test`, `build` and `publish`
  run. The decision is "is this version released", not "did the diff touch the version", so
  squash / rebase / direct push all behave the same, and a failed release is retried by
  pushing the fix (no path filter for the same reason).
- `build` makes macOS (universal dmg plus the `Arcvault.app.tar.gz` update file, Developer ID
  signed + notarized) and Windows (unsigned NSIS exe) via `tauri-apps/tauri-action` into a draft
  Release. `src-tauri/tauri.release.conf.json` (passed with `--config`, CI only) turns on
  `bundle.createUpdaterArtifacts`; in `tauri.conf.json` it would make every local build require
  `TAURI_SIGNING_PRIVATE_KEY`. `--bundles app,dmg` is needed on macOS because `--bundles dmg`
  alone makes no `.app.tar.gz`. Both legs need `TAURI_SIGNING_PRIVATE_KEY` /
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (the updater key, kept in 1Password; losing it means
  installed apps can no longer be updated), checked before the build. tauri-action picks a
  Release by tag without looking at `draft`, so the build job refuses to upload when
  `v<version>` is already published. tauri-action notarizes only the
  `.app`, so the macOS leg then notarizes and staples the dmg with `notarytool` / `stapler` and
  swaps it for the unnotarized one in the draft (by the `releaseId` tauri-action reports); `publish` flips the draft to
  published only after both legs succeed.
- tauri-action's own `latest.json` is off (`includeUpdaterJson: false`): both matrix legs read,
  extend and re-upload it without a lock, so one platform can vanish. `publish` instead downloads
  the draft's update files and `.sig`s, and `scripts/make-latest-json.sh` verifies every
  signature against `plugins.updater.pubkey` (key id, Ed25519 over the file, trusted comment,
  `version:` equal to the release) before writing it; then it is attached and the Release
  published. A key that does not match `pubkey` is only a warning in the build, so this check is
  what stops such a release. Publishing marks the Release Latest only when no newer version is
  Latest already, since Check for Updates follows `releases/latest`. A draft left by a failed run is reused by the
  re-run of the same version.
- `pull_request` runs only the `test` job (`plan` is skipped, so `build` / `publish` are
  skipped with it). The PR concurrency group is per commit so PR checks never queue behind
  a release; releases serialise in one group with `queue: max` so a burst of pushes cannot
  drop a version.
- macOS signing: a macOS-only step imports the Developer ID `.p12` (from `APPLE_CERTIFICATE`
  / `APPLE_CERTIFICATE_PASSWORD` secrets) into a throwaway keychain; then tauri-action signs
  and notarizes the `.app` (and the follow-up step notarizes the dmg) using `APPLE_SIGNING_IDENTITY` / `APPLE_ID` / `APPLE_PASSWORD` (app-specific)
  / `APPLE_TEAM_ID`. `tauri.conf.json` keeps `signingIdentity: "-"` (ad-hoc) for local builds;
  `APPLE_SIGNING_IDENTITY` overrides it in CI (tauri-cli precedence: env wins over config), so
  CI produces a Developer ID build. The Apple env vars are only passed on the macOS matrix leg.
  Missing secrets make the macOS job fail.
- `tauri-action` is pinned to a commit SHA (not `@v0`) because it receives the Apple signing
  secrets; a moved tag would be a supply-chain risk.
- `pnpm release [patch|minor|major]` (`scripts/release.sh`, default `patch`) bumps the
  version in `src-tauri/tauri.conf.json` and `package.json`, commits `chore: release
  vX.Y.Z`, pushes to main, then finds the run started by that push (by head SHA) and
  watches it. It refuses to run unless the tree is clean and `HEAD == origin/main`. The
  push is what releases; editing the version by hand and pushing does the same thing.
- `package.json` `version` is cosmetic here (tauri-action reads the version from
  `tauri.conf.json`), but the script keeps both in sync.
- Note: the script is named `release`, not `publish`, because `pnpm publish` is a
  built-in pnpm command (npm registry publish) and cannot be shadowed by a script.
- Homebrew: the cask lives in `ytyng/homebrew-tap` (`brew install --cask ytyng/tap/arcvault`).
  The tap updates itself hourly from the latest published Release, so nothing here pushes
  to it and no tap token is needed in this repository.

## Updates

Check for Updates… (macOS app menu after About and Third-Party Licenses; the Help menu on Windows,
in the same order) is the only check: there is no automatic one. `src-tauri/src/update.rs` does it
all in Rust, so the webview has no updater permission and there is no npm package for it:

- It reads `plugins.updater.endpoints` in `tauri.conf.json`
  (`releases/latest/download/latest.json`) and asks "Install and Restart / Later". Nothing is
  downloaded or installed without that answer.
- The menu item is the progress display (`Downloading Update… NN%`, then `Installing Update…`)
  and stays disabled while it runs; an `AtomicBool` also stops clicks queued before it was
  disabled. The check times out after 30 s and the download after 15 min (the plugin has no
  timeout of its own, and a stalled connection would leave the item disabled).
- The download is verified against `plugins.updater.pubkey`. `requireSignedVersion` is on, so a
  signature without `version:` in its trusted comment, or with another version, is refused.
- **Archive jobs**: the restart (and on Windows the NSIS installer, which closes the app) would
  cut an archive off half written. `jobs.rs` keeps one lock over the running jobs and the update:
  after "Install and Restart", the update stops with a message if a job is running, and once it
  goes ahead new jobs are refused with an error until it ends (they are allowed again when the
  update fails).
  The lock is per process: on Windows, where several ArcVault processes can run, the installer
  can still close another process in the middle of a job.
- On macOS the update is offered only when the executable is inside `<name>.app/Contents/MacOS`.
  Elsewhere (`pnpm tauri dev` runs `target/debug/arcvault`) the plugin would install over the
  executable's own directory, so the app says it cannot update itself.
- On macOS the app restarts with `AppHandle::restart()`. It reuses the launch arguments, which
  is fine because the app opens nothing it is given at launch. On Windows the plugin runs the
  NSIS installer, which relaunches the app, and exits the process. The plugin's default
  `on_before_exit` (clear every resource, hide the windows) is replaced by one that only saves
  `settings.json` (the process then exits without the store's own save on exit), so a refused
  installer start leaves the app usable and shows the error.
- Dialogs get the main window as parent (sheets on macOS). Without one, rfd shows a
  `CFUserNotification` system alert that is not tied to the window. ⌘Q is swallowed while one of
  them is open (see "Quitting with ⌘Q").

Do not replace the key pair after a release: installed apps verify with the public key built into
them. To try an update locally, generate a throwaway key (`pnpm tauri signer generate --ci -p <pw>
-w <file>`), build the new version with `TAURI_SIGNING_PRIVATE_KEY=<file>`,
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD=<pw>`, `--bundles app --config src-tauri/tauri.release.conf.json`
and a `--config` file that sets that key's `pubkey`, and the old one with a lower `version`, an
`http://127.0.0.1:<port>/latest.json` endpoint and `dangerousInsecureTransportProtocol: true`.
Write `latest.json` by hand (`darwin-aarch64` / `darwin-x86_64` pointing at the `.app.tar.gz`,
with the `.sig` file's content) and serve it with the `.app.tar.gz`.

## Third-Party Licenses

- `THIRD-PARTY-NOTICES.txt` (repository root) is generated by
  `scripts/generate-third-party-notices.sh` (`pnpm notices`) and committed. `lib.rs` embeds it
  with `include_str!`, and the "Third-Party Licenses" menu item opens the `licenses` window
  (`src/routes/licenses/`, capability `src-tauri/capabilities/licenses.json`). On macOS the
  item sits right below "About Arcvault" in the app menu (Tauri's default menu with its About
  item replaced and one item inserted); on Windows the app has only a Help menu (About +
  Third-Party Licenses).
- **When you add or update a dependency, run `pnpm notices` again and commit the result.**
  `cargo test` fails if a direct dependency is missing from the file or its version does not
  match `Cargo.lock` / `pnpm-lock.yaml`.
- Rust crates come from cargo-about (`cargo install cargo-about --locked --features cli`;
  without `--features cli` no binary is installed). `src-tauri/about.toml` limits `targets`
  to what is shipped (macOS aarch64 / x86_64 and Windows x86_64). Do not widen `accepted`
  to make a new crate pass; a GPL / LGPL / AGPL dependency changes the distribution terms
  and needs a human decision.
- npm packages are `dependencies` in `package.json` plus `BUNDLED_RUNTIME` in the script
  (svelte / @sveltejs/kit / esm-env, which are bundled into the web view even though they
  come in through devDependencies). If the frontend dependencies change a lot, re-check what
  is bundled with `pnpm exec vite build --sourcemap true` and the `node_modules` paths in the
  source maps.

## About window

About (the app menu on macOS, the Help menu on Windows) opens the app's own `about` window
(`src/routes/about/`, capability `src-tauri/capabilities/about.json`), not the standard About
panel. It shows two lines, the format shared by all the desktop apps:

```
Version 0.3.0
(2026-12-03 10:20 JST)
```

The second line is the build time in the **local time zone of the machine showing it**.
Releases are built by GitHub Actions in UTC, so the build machine's local time must not be
embedded. The standard panel (`PredefinedMenuItem::about`) can only show one
"Version X (Y)" line, which is why it is not used.

- `src-tauri/build.rs` embeds `ARCVAULT_BUILT_AT`, the build time in seconds since 1970 (UTC;
  `SOURCE_DATE_EPOCH` if set). Do not embed a formatted string: it could no longer be converted
  to local time. On release builds a `rerun-if-changed` on a nonexistent path makes build.rs
  run every time; development builds leave it out, so their time can be old.
- The zone abbreviation comes from Rust: `about::zone_abbreviation` calls `localtime_r` at the
  build time and reads `tm_zone` from the system's tzdata (`JST`, `PDT`, `+04` where the zone
  has no letters). **Do not switch it to `Intl`**: `Intl.DateTimeFormat(undefined,
  { timeZoneName: "short" })` depends on the display language, and an English-language Mac in
  Tokyo gets `GMT+9` from it.
- Windows has no abbreviations, so `zone` is `None` there and `builtLine` falls back to the
  WebView's `Intl` name.
- The date and time are built in the page from `Date`'s local getters (`builtLine` in
  `src/lib/built.ts`), tested by `pnpm test:about` (`tests/built.test.mts`, run in the
  release workflow's `test` job) with dates made from local values, since CI runs in UTC.

## Quitting with ⌘Q (macOS)

⌘Q does not quit at once: it shows a "Quit <productName>?" sheet on the main window, and Quit or
a second ⌘Q quits. Clicking Quit in the app menu still quits without asking. Ported from
cyberneura/dagscape (`src-tauri/src/quit.rs`):

- An `NSEvent` local monitor (keyDown), installed in `setup` on the main thread, sees ⌘Q before
  the menu's key equivalent and drops it. It matches the character ⌘ produces (the menu's layer),
  falls back to the Q key position for non-ASCII layouts, lets Shift / Option / Control through,
  and ignores key repeat (holding ⌘Q must not answer the question).
- While another sheet (the file or folder picker) is on the main window, ⌘Q is only swallowed:
  the question would be hidden behind it and a second ⌘Q would quit unseen.
- `Menu::default`'s Quit calls `terminate:` directly and cannot tell a click from ⌘Q, so
  `replace_quit` swaps it for a plain `Quit <productName>` item **without a shortcut** whose click calls
  `app.exit(0)`. With a shortcut, a ⌘Q the monitor does not see (a menu being tracked) would quit
  without asking. The menu therefore no longer shows "⌘Q".
- The Dock's Quit, logging out and shutting down go through `terminate:` and are not affected.
- Closing the main window also closes About and Third-Party Licenses (`on_window_event`), so the
  app quits instead of living on with no window to put the sheet on.
- Known limitation, shared with dagscape: the dialog's answer arrives on another thread, so a ⌘Q
  in the instant between clicking Cancel and the flag being cleared still quits.
- Windows keeps the default behaviour.

## Svelte 5 Runes

This project uses Svelte 5. State management uses Runes:

```svelte
let files = $state<string[]>([]);
let isDragging = $state(false);
```

## Tauri Plugins

Plugins in use:
- `tauri-plugin-store`: Settings persistence
- `tauri-plugin-dialog`: Native save dialog
- `tauri-plugin-opener`: Open files/URLs
- `tauri-plugin-updater`: Check for Updates… (Rust only; no capability, no npm package)

When adding new plugins:
1. Add dependency to `src-tauri/Cargo.toml`
2. Initialize plugin in `run()` at `src-tauri/src/lib.rs`
3. Add permission to `src-tauri/capabilities/default.json`
4. Add npm package to `package.json`

## Testing

Rust unit tests live in `src-tauri/src/lib.rs` (`cd src-tauri && cargo test`, after
`pnpm build` so that `frontendDist` exists). They also check that `THIRD-PARTY-NOTICES.txt`
is up to date with the lock files. `src-tauri/src/about.rs` has tests for the embedded
build time. The About window's date formatting is tested by `pnpm test:about`.

## Notes

- Path separator uses `/` (macOS-only app)
- Tauri commands are called from frontend using `invoke`
- Settings are saved to `settings.json` via `@tauri-apps/plugin-store`

## macOS app icon

Run `bash scripts/generate-macos-icons.sh` with Xcode on macOS. Fixed artwork,
layout measurements, size-specific sources and the verification command are in
`resources/app-icons/README.md`. Small @1x backgrounds reach the canvas edges;
the glyph fits inside the central 80%. Larger backgrounds have 10% outer margins.
Do not replace the generated ICNS with `tauri icon` / `iconutil`: preserve the
ARGB small entries and the matching Assets.car / CFBundleIconName registration.
Native rendering is verified by `.github/workflows/macos-icons.yml`.
