# ClipStack

A clipboard manager that remembers everything you copy, finds it instantly, and can sync it
between your devices with end-to-end encryption.

Tauri 2, Rust, React, TypeScript, SQLite. Optional sync server: axum and PostgreSQL.
Design decisions and their trade-offs are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Download

| | File | Notes |
|---|---|---|
| Windows 10 and 11, 64-bit | [ClipStack-0.1.0-setup.exe](release/ClipStack-0.1.0-setup.exe) | Installer. Recommended |
| Windows 10 and 11, 64-bit | [ClipStack.exe](release/ClipStack.exe) | Runs without installing |
| macOS, Linux | No download yet | [Build it yourself](#build-from-source). Not tested |

The files are not code-signed, so Windows SmartScreen may warn about them. If you trust where you got
them, choose **More info**, then **Run anyway**. To check a file, compare its hash with
[SHA256SUMS.txt](release/SHA256SUMS.txt):

```
Get-FileHash release\ClipStack-0.1.0-setup.exe
```

ClipStack needs [Microsoft Edge WebView2](https://developer.microsoft.com/en-us/microsoft-edge/webview2/).
Windows 11 includes it, and the installer adds it if it is missing.
Closing the window keeps ClipStack running in the tray. Quit from the tray icon's menu.

| Default shortcut | Action |
|---|---|
| Ctrl+Shift+V | Open history |
| Ctrl+Shift+Space | Quick search over any app |

Shortcuts can be changed in Settings. Search accepts filters:
`type:code app:chrome in:projects is:pinned on:yesterday after:2026-01-31 invoice`

## Build from source

| Needed | Download |
|---|---|
| Node.js 20.19 or newer | [nodejs.org](https://nodejs.org/en/download) |
| Rust, stable | [rust-lang.org](https://www.rust-lang.org/tools/install) |
| Windows: C++ Build Tools, "Desktop development with C++" | [visualstudio.microsoft.com](https://visualstudio.microsoft.com/visual-cpp-build-tools/) |
| macOS, Linux: system libraries | [Tauri prerequisites](https://tauri.app/start/prerequisites/) |
| Only for the sync server and its tests: Docker | [docker.com](https://www.docker.com/products/docker-desktop/) |

Open a new terminal after installing these. Then, in this folder:

```
npm install
npm run tauri dev
```

To make the app and an installer:

```
npm run tauri build
```

They are written to `target/release` and `target/release/bundle`. Copy them to `release/` to update the downloads above. The first build takes several minutes.

If the build stops with "output path is not a writable directory" (seen with the project on a Windows
Desktop, where new folders are marked read-only), keep build files elsewhere. In PowerShell:

```
$env:CARGO_TARGET_DIR = "$HOME\clipstack-target"
```

## Sync server

```
POSTGRES_PASSWORD=choose-one docker compose up
```

In PowerShell, set it first: `$env:POSTGRES_PASSWORD = "choose-one"`, then `docker compose up`.

Then open Settings, Sync, and use `http://localhost:8787`. Any other address must use HTTPS, so
put a reverse proxy in front of the server for real use.

| Variable | Meaning | Default |
|---|---|---|
| `DATABASE_URL` | PostgreSQL connection string | required |
| `LISTEN` | Address and port | `127.0.0.1:8787` |
| `ALLOW_REGISTRATION` | `false` closes sign-up | `true` |
| `QUOTA_MB` | Storage per account | `1024` |
| `TRUST_PROXY` | `true` reads client addresses from your proxy, for rate limits | `false` |

## Test

```
npm test
cargo test -p clipstack-core
cargo test -p clipstack
cargo run -p clipstack-core --example bench_search -- 50000
```

Server tests need a disposable PostgreSQL database in `TEST_DATABASE_URL`:

```
docker run -d --name clipstack-test-pg -e POSTGRES_PASSWORD=test -e POSTGRES_DB=clipstack -p 127.0.0.1:55432:5432 postgres:17-alpine
TEST_DATABASE_URL=postgres://postgres:test@127.0.0.1:55432/clipstack cargo test -p clipstack-server
```

`CLIPSTACK_DATA_DIR=<folder>` starts a separate copy with its own history and keys, which lets you
try two devices on one computer.

## Platform support

| | Windows | macOS, Linux |
|---|---|---|
| Capture | On change | Polled twice a second |
| Source app, private-content markers | Yes | No |
| RTF | Yes | No |
| Text expansion | Yes | No |
| Paste into the previous app | Yes | Simulated; macOS asks for permission. Not on all Wayland desktops |
