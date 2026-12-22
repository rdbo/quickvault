<div align="center">

<img src="docs/logo/logo.svg" alt="QuickVault logo" width="128" height="128">

# QuickVault

**An offline-first, end-to-end encrypted password manager.**<br>
No account, no server and no Internet connection required. Sync is optional and explicit.

[![CI](https://github.com/rdbo/quickvault/actions/workflows/ci.yml/badge.svg)](https://github.com/rdbo/quickvault/actions/workflows/ci.yml)
[![License: AGPL-3.0-or-later](https://img.shields.io/badge/license-AGPL--3.0--or--later-blue.svg)](LICENSE)
[![Rust 1.98.1](https://img.shields.io/badge/rust-1.98.1-orange.svg?logo=rust)](rust-toolchain.toml)
![Platforms](https://img.shields.io/badge/platforms-Linux%20%C2%B7%20Android%20%C2%B7%20Windows-informational)
[![Release](https://img.shields.io/github/v/release/rdbo/quickvault)](https://github.com/rdbo/quickvault/releases/latest)

<br>

<img src="docs/images/hero.png" alt="QuickVault on the desktop and on a phone" width="900">

</div>

> [!WARNING]
> QuickVault has had two security audits, both run by AI agents. Every
> finding and what was done about it is tracked in
> [security audits](docs/SECURITY-AUDITS.md), along with the code that
> no audit has covered yet. The vault, archive and snapshot formats have
> been frozen since 1.0, so every later version opens files from 1.0. Keep
> backups (archives, or the recovery phrase) and read the
> [security status](#security-design) before you rely on it.

## Contents

- [Why QuickVault](#why-quickvault)
- [Features](#features)
- [Screenshots](#screenshots)
- [Getting started](#getting-started)
- [Command-line client](#command-line-client)
- [Syncing between devices](#syncing-between-devices)
- [Security design](#security-design)
- [Architecture](#architecture)
- [Project status](#project-status)
- [Contributing](#contributing)
- [License](#license)

## Why QuickVault

Most password managers assume an account and a cloud. QuickVault starts
from the other end: a complete vault is a single encrypted file on your
device, and everything works with the network unplugged. When you want your
secrets on another device, you sync **directly over your local network** by
scanning a one-use QR code. No account, no relay and nothing stored about
the other device. A self-hosted remote-sync server was designed (as untrusted storage
that only ever sees ciphertext) but is not planned for now.

- **Offline is the default, not a fallback.** Reads and edits never wait
  for the network, and nothing depends on an account or a server.
- **One UI everywhere.** The same app runs on Linux, Android and Windows
  and adapts from a three-pane desktop layout down to a phone.
- **Edits are never silently lost.** Concurrent edits from different
  devices are kept whole and shown as conflicts for you to resolve, and
  every change is kept in history.
- **Specs first.** Behaviour is defined in [normative specifications](specs/README.md)
  before it's implemented, including the threat model.

## Features

| | |
|---|---|
| 🔐 **Encrypted vault** | One SQLite file of encrypted objects. Argon2id key derivation, XChaCha20-Poly1305, an authenticated manifest and rollback anchors. |
| 🗂️ **Organize** | Nested groups; logins, secure notes, cards, Wi-Fi networks and custom items; custom fields; colors; fast full search over non-secret fields. |
| 🧭 **Spaces** | Beside the Vault, the same encrypted vault holds a **Tasks** Kanban board, **Canvas** whiteboards, **Files** (folders of files with small thumbnails, made when a photo or video is added) and **Notes** with formatting and checklists that save as you type. They sync, version and trash like any item. |
| 📎 **Attachments** | Files up to 2 GiB, stored in encrypted, padded 64 KiB chunks, with in-memory previews for images and media. |
| ⏱️ **Two-factor codes** | Set up from a scanned QR code, a typed setup key or a pasted `otpauth://` link. The current code shows at a glance and copies from the list; the setup key never shows. |
| 🎲 **Generator** | Random passwords and word passphrases with strength estimates. |
| 🕓 **History & recovery** | Every edit kept in history; trash; local snapshots; 24-word recovery phrase; key rotation; a full `verify` pass. |
| 🔄 **LAN sync** | Peer-to-peer over the local network with one-use QR or typed codes. Post-quantum hybrid key exchange (X-Wing). |
| ⚖️ **Conflicts** | Causal, whole-record merging. Concurrent versions stay intact until you pick one. |
| 📦 **Archives** | Authenticated encrypted archives for backups, or for exchanging a vault through Syncthing, Dropbox or a USB stick. |
| 📱 **Android** | Fingerprint (or screen-lock) quick unlock for each vault, backed by hardware keys; exact-match autofill; in-app QR scanner; `FLAG_SECURE`. |
| 🧹 **Secret hygiene** | Secrets held in zeroizing containers, clipboard cleared after 20 s, reveal times out after 30 s, auto-lock after 5 minutes idle or on screen lock. |
| ⌨️ **CLI** | `qv`, a full scriptable client for the same vaults, with JSON output. |

## Screenshots

<p align="center">
  <img src="docs/images/desktop-dark.png" alt="Desktop app, dark theme: sidebar with types and groups, item list, and a GitHub login" width="900">
  <br>
  <em>Sidebar, item list and item details under QuickVault's own title bar.</em>
</p>

<table>
  <tr>
    <td width="50%"><img src="docs/images/desktop-light.png" alt="A payment card in the light theme, with the number masked"></td>
    <td width="50%"><img src="docs/images/desktop-generator.png" alt="Password generator with a generated 24-character password"></td>
  </tr>
  <tr>
    <td align="center"><em>Light theme, card item</em></td>
    <td align="center"><em>Password generator</em></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/desktop-unlock.png" alt="Lock screen asking for the master password"></td>
    <td width="50%"><img src="docs/images/desktop-sync.png" alt="Sync screen with Show a code and Type a code"></td>
  </tr>
  <tr>
    <td align="center"><em>Lock screen</em></td>
    <td align="center"><em>LAN sync: no account, no server</em></td>
  </tr>
</table>

<p align="center">
  <img src="docs/images/phone-unlock.png" alt="Phone layout: lock screen" width="200">
  <img src="docs/images/phone-list.png" alt="Phone layout: item list with quick copy buttons" width="200">
  <img src="docs/images/phone-item.png" alt="Phone layout: Wi-Fi item showing a join QR code" width="200">
  <img src="docs/images/phone-generator.png" alt="Phone layout: passphrase generator" width="200">
  <br>
  <em>The same UI at phone width, with bottom tabs. Wi-Fi items show a QR code other phones can scan to join.</em>
</p>

### Tasks, Canvas, Files and Notes

<table>
  <tr>
    <td width="50%"><img src="docs/images/desktop-tasks.png" alt="Tasks space: a Kanban board with To do, Doing and Done columns, color labels and a task linked to a Vault item"></td>
    <td width="50%"><img src="docs/images/desktop-canvas.png" alt="Canvas space: a whiteboard with a home network diagram and a Vault item placed on it"></td>
  </tr>
  <tr>
    <td align="center"><em>Tasks: a Kanban board; a task can link to a Vault item</em></td>
    <td align="center"><em>Canvas: whiteboards, with Vault items as chips</em></td>
  </tr>
</table>

<p align="center">
  <img src="docs/images/desktop-files.png" alt="Files space: folders and files with photo and video thumbnails" width="660">
  <img src="docs/images/phone-files.png" alt="Phone layout: the Files space" width="200">
  <br>
  <em>Files: folders of encrypted files with thumbnails, previewed in memory. Add several at once or drop them on the window, write text files, or take a photo or recording straight into a folder.</em>
</p>

<p align="center">
  <img src="docs/images/desktop-notes.png" alt="Notes space: note cards with colors, pinned notes first" width="660">
  <img src="docs/images/phone-notes.png" alt="Phone layout: the Notes space" width="200">
  <br>
  <em>Notes: notes that save as you type, with bold, italic, larger text, lists and checklists, pins, colors and search across titles and text. Switch spaces with the button next to the vault name, Ctrl+1 to Ctrl+5, or the first tab on a phone.</em>
</p>

All screenshots show a throwaway demo vault filled with made-up data.

## Getting started

### Install a release

Prebuilt packages are on [GitHub Releases](https://github.com/rdbo/quickvault/releases/latest),
with a `SHA256SUMS` file:

| Platform | Package |
|----------|---------|
| Android (arm64, API 29+) | `quickvault-<version>-android-arm64.apk` |
| Windows 10/11 (x86_64) | `quickvault-<version>-windows-x86_64.exe` (app), `qv-<version>-windows-x86_64.exe` (CLI) |
| Debian 12+, Ubuntu 24.04+ | `quickvault_<version>_amd64.deb` |
| Alpine 3.22 / Edge | `quickvault-<version>-r0-alpine-3.22-x86_64.apk` / `…-alpine-edge-x86_64.apk` |

[`docs/RELEASE.md`](docs/RELEASE.md) has the install commands and explains
signing and checksums. The notes for each release are in
[`docs/release-notes/`](docs/release-notes/).

> [!NOTE]
> If you update from 1.1.x on Android, select QuickVault as the autofill
> service again. Android turns it off because the service's class name
> changed in 1.2.

To build from source instead, read on.

### Prerequisites

- [Rust](https://rustup.rs/). The toolchain is pinned in
  [`rust-toolchain.toml`](rust-toolchain.toml) (1.98.1) and `rustup` picks it
  up automatically.
- **Linux desktop app:** GTK 3, WebKitGTK 4.1, libxdo and the AppIndicator
  development libraries. For example, on Debian or Ubuntu:

  ```sh
  sudo apt install libgtk-3-dev libwebkit2gtk-4.1-dev libxdo-dev libayatana-appindicator3-dev
  ```

### Build and run

```sh
git clone https://github.com/rdbo/quickvault.git
cd quickvault

# Desktop app (Linux; Windows uses WebView2). The page is built first:
sh crates/qv-ui/setup-tools.sh   # once: wasm32 target, wasm-bindgen-cli 0.2.129
sh crates/qv-ui/build.sh
cargo run --locked --release -p qv-app --features desktop --bin quickvault

# Command-line client
cargo install --locked --path crates/qv-cli   # installs `qv`
```

Create a vault from the welcome screen by giving it a name and a master
password. The app then shows your 24-word recovery phrase. Write it down:
it's the only way back in if you forget the master password.

Vaults are stored in `~/.local/share/quickvault/vaults` and private app
state in `$XDG_STATE_HOME/quickvault` (`%LOCALAPPDATA%\QuickVault` on
Windows).

### Android

Android (arm64, API 29+) builds use a pinned SDK/NDK recipe, JDK 21 and
tauri-cli 2.12.4:

```sh
sh scripts/setup-android.sh --accept-licenses
eval "$(sh scripts/setup-android.sh --print-env)"
cargo install --locked tauri-cli --version 2.12.4
sh crates/qv-ui/setup-tools.sh
sh crates/qv-app/scripts/build-android.sh   # APKs land in crates/qv-app/dist/
```

See [`crates/qv-app/README.md`](crates/qv-app/README.md) for platform details,
quick unlock, autofill and the validation tooling.

## Command-line client

`qv` works on the same vault files as the app. Secrets are never taken as
arguments or environment variables: they're prompted for without echo,
generated, or (for the master password only) read with `--password-stdin`.

```console
$ qv init ~/vaults/personal.qvault --name Personal
$ export QVAULT_PATH=~/vaults/personal.qvault

$ qv add Email/Proton --username alice@example.com --url https://proton.me --generate
$ qv ls -r
$ qv search proton
$ qv show Email/Proton
$ qv copy Email/Proton              # copied; cleared after 20 seconds
$ qv totp Email/Proton

$ qv history Email/Proton
$ qv snapshot ls
$ qv verify
```

Run `qv --help` or `qv <command> --help` for everything else: groups, trash,
attachments, conflicts, archive export and merge, password change, recovery
and key rotation. The full reference is [spec 0011](specs/0011-cli.md).

## Syncing between devices

Sync is always something you start; nothing happens in the background.

```mermaid
sequenceDiagram
    autonumber
    participant A as Device A
    participant B as Device B
    A->>A: Sync → "Show a code"<br/>(one-use, valid 10 minutes)
    B->>A: Scan the QR, or type the 26-character code
    Note over A,B: Hybrid X-Wing handshake, then both sides<br/>prove they hold the vault key
    A-->>B: Exchange missing encrypted records, both ways
    Note over A,B: The code is spent. Neither device<br/>stores anything about the other.
```

- **Sync** two copies of the same vault: `qv lan open` on one device,
  `qv lan sync` on the other, or **Show a code** / **Scan a code** in the app.
- **Add a new device** with `qv lan join --new`, or **Join from another
  device** on the app's lock screen. The new device proves itself with the
  vault password (both screens show a comparison code) or with the recovery
  words.
- **Without a network,** export an encrypted archive and merge it on the
  other device. Archives open only with the vault key and are authenticated
  before anything parses them.

## Security design

QuickVault's [threat model](specs/0001-threat-model.md) assumes stolen vault
files, hostile networks, malicious sync peers and an untrusted server. In
brief:

- **Key hierarchy.** Your master password (Argon2id) or recovery phrase
  unwraps a random vault key. Key derivation, data encryption, wrapping and
  signature profiles are versioned independently, so each can evolve
  without migrating the others ([spec 0002](specs/0002-cryptography.md)).
- **Authenticate before parsing.** Every record, manifest and archive is
  authenticated before it's decoded. Untrusted input is size-bounded before
  allocation, and attacker-supplied files never reach the SQLite parser
  ([spec 0004](specs/0004-local-storage.md)).
- **Rollback detection.** An authenticated manifest covers every live version,
  retained history and tombstone, and a per-device anchor detects a vault
  file that has been swapped for an older copy.
- **Post-quantum ready.** LAN sync uses X-Wing (X25519 + ML-KEM-768).
  The (not planned) remote-sync design adds Ed25519 + ML-DSA-65 signatures
  and hybrid TLS.
- **Memory hygiene.** Application secrets live in zeroizing containers,
  are never logged or put in error messages, and core dumps are disabled.
  Webview and OS copies are cleaned up on a best-effort basis, and the
  limits are documented ([spec 0008](specs/0008-memory-and-side-channels.md)).
- **No home-made cryptography.** Only reviewed crates, pinned exactly.
  Dependencies are checked with `cargo deny` and `cargo vet`, and CI
  fuzzes the decoders on every push.

- **No listening sockets.** The app runs fully in process: the page and
  the Rust backend talk through one bounded IPC command, and previews
  stream over an in-process scheme.

> [!NOTE]
> A written spec, a passing test suite or a finished audit doesn't prove
> that something is secure. An outside reviewer ran many DeepSeek agent
> instances against QuickVault and reported 32 findings, from build
> hardening and LAN enrollment to clipboard and media handling; each one
> has been fixed or answered. A separate agent session then reviewed the
> redesigned LAN protocol and found two issues, both fixed.
> [Security audits](docs/SECURITY-AUDITS.md) lists every finding, its fix
> and what is still open: an outside audit of the redesigned LAN protocol,
> the code added since 1.0, several pinned security-critical crates and
> attended device checks. Each version's [release notes](docs/release-notes/)
> list its known limitations.

## Architecture

QuickVault is a Cargo workspace of small crates. Frontends talk only to
`qv-core`, and the cryptography and data model never depend on a frontend.

```mermaid
flowchart TD
    page["<b>qv-ui</b><br/>Leptos page (WebAssembly)"]
    app["<b>qv-app</b><br/>Tauri app · Linux / Android / Windows"]
    cli["<b>qv-cli</b><br/>the qv command"]
    core["<b>qv-core</b><br/>sessions · authorization · search · policy"]
    sync["<b>qv-sync</b><br/>causal merge · LAN sync"]
    store["<b>qv-store</b><br/>hardened SQLite · manifests · archives"]
    model["<b>qv-model</b><br/>records · version vectors · TOTP"]
    protocol["<b>qv-protocol</b><br/>bounded wire messages"]
    crypto["<b>qv-crypto</b><br/>keys · AEAD · KDF · X-Wing · zeroizing memory"]
    platform["<b>qv-platform</b><br/>clipboard · lock signals · file pickers · keystore"]
    win["<b>qv-win</b><br/>Win32 bindings"]
    encoding["<b>qv-encoding</b><br/>deterministic bounded CBOR"]

    page -. "one IPC command" .-> app
    app --> core
    cli --> core
    core --> sync
    core --> store
    core --> platform
    sync --> store
    sync --> protocol
    store --> model
    store --> crypto
    model --> crypto
    protocol --> encoding
    crypto --> encoding
    platform -.-> win
```

| Crate | Role |
|-------|------|
| [`qv-encoding`](crates/qv-encoding) | Bounded, deterministic CBOR; validates hostile input before typed reads |
| [`qv-crypto`](crates/qv-crypto) | Crypto profiles, key hierarchy, protected memory, password generator, LAN handshake keys |
| [`qv-model`](crates/qv-model) | Records and payloads, version vectors, merge, group tree, TOTP |
| [`qv-store`](crates/qv-store) | The hardened vault file, encrypted objects, manifests, anchors, archives, `verify` |
| [`qv-protocol`](crates/qv-protocol) | Key-free LAN wire format: frames, messages, QR and code formats |
| [`qv-sync`](crates/qv-sync) | Causal merge candidates and the LAN sync exchange over TCP |
| [`qv-core`](crates/qv-core) | Sessions, locking, mutation authorization, search index, snapshots, sync windows |
| [`qv-platform`](crates/qv-platform) | OS adapters: clipboard, lock/sleep signals, file pickers, Android keystore |
| [`qv-win`](crates/qv-win) | Windows-only Win32 FFI; the only crate allowed `unsafe` |
| [`qv-cli`](crates/qv-cli) | The `qv` command-line client |
| [`qv-app`](crates/qv-app) | The shared app for desktop and phone: controller and Tauri backend |
| [`qv-ui`](crates/qv-ui) | The app's page, in Leptos (WebAssembly); renders frames, holds no vault state |
| [`qv-ui-api`](crates/qv-ui-api) | The page/backend protocol: requests, actions and frames |

[`ARCHITECTURE.md`](ARCHITECTURE.md) covers trust boundaries, the key
lifecycle and the main flows in depth.

## Project status

QuickVault 1.0 (2026-11-16) shipped the offline vault and LAN sync on
Linux, Android and Windows. The current release is **2.3.0** (2026-12-22).
In 1.2 the app moved from Dioxus to Tauri 2 with a Leptos page, and it added
easier two-factor setup, a fingerprint unlock for each vault, and lists that
scroll continuously. 1.3 takes photos, videos and voice notes inside the app,
encrypted into the vault without ever touching a file. 2.0 adds spaces
beside the Vault: a Kanban task board, whiteboards, a file manager with
thumbnails, and notes, all stored as ordinary encrypted items in the same
vault formats. 2.1 duplicates tasks into any column and tracks how long
each task has been in its column, when it started and when it was done.
2.2 lets you allow screenshots of the app on Android, after a warning.
2.3 opens PDFs and archives (ZIP, TAR) inside the app and adds formatting and
checklists to notes.

| Phase | Scope | State |
|-------|-------|-------|
| 1 | Offline core, encrypted vault, history and recovery, Linux CLI | ✅ Released |
| 2 | Linux and Android apps, LAN sync, conflicts, archive exchange | ✅ Released; attended device checks still open |
| 3 | Windows | ✅ Released; attended Windows checklist still open |
| 4 | Optional self-hosted server and remote sync | ⏸️ Not planned (design kept in the specs) |
| Later | Automatic sync, import/export from other managers, iOS/macOS, browser extension | 💭 Future |

Changes are listed in [`CHANGELOG.md`](CHANGELOG.md) and the release notes
in [`docs/release-notes/`](docs/release-notes/). The roadmap is in
[`plans/0002-roadmap`](plans/0002-roadmap/PLAN.md), and the 1.0 release
plan, with its open gates, is [plan 0056](plans/0056-release-1-0/PLAN.md).

## Contributing

QuickVault is developed spec-first:

1. **Specs are normative.** A behaviour change starts as an amendment in
   [`specs/`](specs/README.md).
2. **Plans before code.** Non-trivial work gets a plan in [`plans/`](plans/README.md).
   Cryptography, storage or wire formats, protocols and secret handling go
   through design, implementation and an independent review.
3. **Every change passes the gates:**

   ```sh
   sh scripts/check-spdx.sh
   cargo fmt --check
   cargo clippy --all-targets --locked -- -D warnings
   cargo test --locked
   ```

   The app backend also needs `--features desktop` (or `validation`) for
   Clippy and tests, and the page is linted for WebAssembly with
   `cargo clippy --locked -p qv-ui --target wasm32-unknown-unknown -- -D warnings`.
   Dependency changes also run `cargo deny check` and `cargo vet --locked`.

Every source file starts with `// SPDX-License-Identifier: AGPL-3.0-or-later`.
`unsafe` is forbidden outside `qv-win`, and `unwrap`/`expect`/`panic!` are
denied outside tests. Read [`AGENTS.md`](AGENTS.md) for the full
contributor workflow.

## License

QuickVault is free software, licensed under the
[GNU Affero General Public License v3.0 or later](LICENSE).
