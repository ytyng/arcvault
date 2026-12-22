# ArcVault

![](./src-tauri/icons/128x128@2x.png)

A macOS desktop application for creating Windows-compatible ZIP files.

## Screenshots

| Archive | Extract |
| --- | --- |
| ![Archive tab: drop files or folders to create a ZIP](./docs/images/screenshot-archive.png) | ![Extract tab: drop .zip files to extract](./docs/images/screenshot-extract.png) |

## Features

- **Windows Compatible**: Sets UTF-8 Language Encoding Flag (bit 11) to prevent garbled filenames on Windows
- **Drag & Drop**: Simply drop folders or files to create ZIP archives
- **Instant Folder Compression**: Single folder drops are immediately compressed
- **Multiple Files Support**: Combine multiple files/folders into one ZIP
- **Flexible Output Location**: Choose from source location, Downloads, Desktop, or custom path
- **macOS Junk Exclusion**: Automatically excludes `.DS_Store`, `__MACOSX`, and `._` prefixed files
- **Extraction**: Drop a `.zip` to extract it, with Shift-JIS (CP932) filenames decoded without mojibake
- **Password Protected Archives**: Prompts for a password when the archive is encrypted
- **Optional Text Conversion**: Converts Shift-JIS text files to UTF-8 during extraction
- **Check for Updates…**: Checks the latest GitHub Release from the menu (macOS: the app menu; Windows: Help) and installs it after you confirm. There is no automatic check

## Download

### Homebrew (macOS)

```bash
brew install --cask ytyng/tap/arcvault
```

### Manual download

Prebuilt binaries are available on the [latest GitHub Release](https://github.com/ytyng/arcvault/releases/latest):

- **macOS**: `Arcvault_x.x.x_universal.dmg` (Intel / Apple Silicon universal)
- **Windows**: `Arcvault_x.x.x_x64-setup.exe` (NSIS installer)

> **Note (macOS)**: The app is signed with a Developer ID certificate and
> notarized by Apple, so it launches without a Gatekeeper warning.
>
> **Note (Windows)**: The installer is unsigned, so SmartScreen may warn you.
> Click "More info" → "Run anyway".

## Tech Stack

- **Frontend**: SvelteKit 5 + Tailwind CSS 4
- **Backend**: Tauri 2 (Rust)
- **ZIP Compression**: Rust zip crate (Deflate compression)

## Development Setup

### Requirements

- Node.js 20+
- pnpm
- Rust (rustup)
- Xcode Command Line Tools

### Installation

```bash
pnpm install
```

### Development Server

```bash
pnpm tauri dev
```

### Build

```bash
pnpm build
pnpm tauri build
```

### Install a local build (macOS)

```bash
pnpm local-deploy
```

Builds the app, signs it with the Cyberneura Developer ID, notarizes and staples it, and installs
it in `/Applications`. It needs the signing certificate and the `cyberneura-notary` notarytool
Keychain profile.

### Release

Releases follow the version in `src-tauri/tauri.conf.json` on `main`. Every push
to `main` runs `.github/workflows/release.yml`, which checks whether `v<version>`
is already a published GitHub Release; if not, it builds and publishes one.
A push whose version is already released does nothing. `pnpm release` bumps the
version, commits and pushes it, then watches the run:

```bash
# Bumps the patch version by default; pass minor / major to bump those.
# Requires an authenticated gh CLI and a clean tree on main.
pnpm release           # 0.1.0 -> 0.1.1
pnpm release minor     # 0.1.0 -> 0.2.0
pnpm release major     # 0.1.0 -> 1.0.0
```

This builds a macOS universal dmg (Developer ID signed; both the app and the dmg are notarized) and an
unsigned Windows NSIS installer, then publishes them to the `v<version>` Release.
If a run fails, fix the cause and push: the version is still unreleased, so the
next push picks it up. No re-bump is needed.

The Homebrew cask in [ytyng/homebrew-tap](https://github.com/ytyng/homebrew-tap)
follows the latest release on its own (an hourly workflow in the tap), so a new
version reaches `brew install --cask ytyng/tap/arcvault` on the tap's next successful run.

macOS signing requires these repository secrets (set once via `gh secret set`):
`APPLE_CERTIFICATE` (base64 of the Developer ID `.p12`), `APPLE_CERTIFICATE_PASSWORD`,
`APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` (an app-specific password),
and `APPLE_TEAM_ID`. Both platforms also need `TAURI_SIGNING_PRIVATE_KEY` and
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, the key that signs the update files for Check for Updates
(made with `pnpm tauri signer generate`; its public key is `plugins.updater.pubkey` in
`src-tauri/tauri.conf.json`). Losing it means installed apps can no longer be updated.

## Usage

1. Launch the app
2. Drag & drop folders or files onto the window
3. Folders are immediately compressed to ZIP
4. Files are added to a list; click "Create Zip" to compress

### Settings

- **Output Location**: Source location / Downloads / Desktop / Custom
- **Include parent folder**: When ON, preserves folder structure inside ZIP

## License

MIT. See [LICENSE](LICENSE).

## Third-party licenses

[`THIRD-PARTY-NOTICES.txt`](THIRD-PARTY-NOTICES.txt) lists the licenses of the libraries
bundled into the app: every Rust crate compiled into the macOS and Windows binaries, and
the npm packages bundled into the web view. It is compiled into the app and shown by
"Third-Party Licenses" in the menu (macOS: the app menu, right below "About Arcvault";
Windows: the Help menu). Regenerate it after adding or updating a dependency; the Rust
tests fail if it is out of date.

```bash
cargo install cargo-about --locked --features cli   # once
pnpm notices
```
