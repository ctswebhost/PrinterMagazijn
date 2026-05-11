# PrinterMagazijn 2.0

Tauri-based werkorder auto-printer for the magazijn-PC of Coffee Tech Solutions.
Replaces the Electron v1 app — smaller, faster, and split into a background
Windows service plus a tray UI so it can run from boot before any user logs in.

## Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│  printermagazijn-service.exe   (Windows Service, starts at boot)│
│  ─ async-imap IDLE on magazijn@coffee-ts.com                    │
│  ─ Filter rules → Edge (HTML→PDF) → SumatraPDF (print)          │
│  ─ Job store, retries, archive                                  │
│  ─ Local TCP IPC server on 127.0.0.1:47823                      │
└─────────────────────────────────────────────────────────────────┘
                              ▲
                              │ JSON-over-TCP (line-delimited)
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│  printermagazijn.exe   (Tauri tray UI, starts at user login)    │
│  ─ HTML/CSS/JS frontend (WebView2)                              │
│  ─ Tray icon + windows: Dashboard, Taken, Logboek, Settings…    │
│  ─ Updates via tauri-plugin-updater → GitHub Releases           │
└─────────────────────────────────────────────────────────────────┘
```

## Folder layout

```
app/
├── Cargo.toml             ← workspace
├── README.md
├── shared/                ← types shared between service & UI (pm-shared crate)
├── service/               ← printermagazijn-service binary
│   └── src/
│       ├── main.rs
│       ├── listener.rs    ← IMAP IDLE loop  (TODO: port from Node)
│       ├── printer.rs     ← Edge + SumatraPDF pipeline
│       ├── state.rs       ← shared state, config, job store
│       ├── ipc.rs         ← TCP IPC server
│       ├── logging.rs
│       └── windows_service_runner.rs  ← SCM integration
├── src-tauri/             ← Tauri host (printermagazijn binary)
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── build.rs
│   ├── capabilities/
│   └── src/
│       ├── main.rs
│       ├── lib.rs          ← tray, window, plugin setup
│       ├── ipc_client.rs   ← TCP client to the service
│       └── commands.rs     ← `#[tauri::command]` bridge for frontend
├── src/                   ← frontend (HTML/CSS/JS)
│   ├── index.html
│   └── assets/
├── resources/             ← bundled with installer
│   └── SumatraPDF.exe     ← put here before local build (workflow downloads it for CI)
└── .github/workflows/
    └── release.yml        ← auto-build & GitHub Release
```

## Development setup

Prerequisites:
* Rust toolchain (`rustup`) — stable
* Microsoft Edge (any recent version, for HTML→PDF; pre-installed on Win10/11)
* SumatraPDF portable (`resources/SumatraPDF.exe`) — download from
  https://www.sumatrapdfreader.org/free-pdf-reader (CI downloads it automatically)
* WebView2 runtime — included on Windows 10/11 by default

```pwsh
# 1. Build everything
cargo build --workspace

# 2. Run the service in foreground (development mode, prints to stdout)
cargo run --bin printermagazijn-service

# 3. In a separate shell — run the tray UI
cargo tauri dev
```

## Building installers locally

```pwsh
cargo tauri build
# → produces src-tauri/target/release/bundle/nsis/PrinterMagazijn_2.0.0_x64-setup.exe
```

## Auto-builder (GitHub Actions)

The workflow at `.github/workflows/release.yml`:

* **On every push to `main`** → verification build (artifacts kept for 90 days)
* **On every `v*` tag** → builds the installer + service binary, creates a
  GitHub Release, uploads everything, and generates `latest.json` for the
  Tauri updater plugin.

### One-time setup before your first push

1. Generate updater signing keys locally:
   ```pwsh
   cargo tauri signer generate -w ./private.key
   ```
2. Add two repository secrets:
   * `TAURI_SIGNING_PRIVATE_KEY`          = contents of `private.key`
   * `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` = password you set
3. Copy the **public key** from `private.key.pub` into
   `src-tauri/tauri.conf.json` under `plugins.updater.pubkey`.
4. Replace `CHANGE-ME-ORG/printermagazijn` in `tauri.conf.json` with your
   real GitHub org/repo path.

### Cutting a release

```pwsh
git tag v2.0.0
git push origin v2.0.0
```

GitHub Actions takes over from there. Every installed PrinterMagazijn will
notice the new version within 24h and prompt to install it — or you can
trigger it from the tray menu (`Controleer op updates`).

## Installation on the magazijn-PC

1. Download `PrinterMagazijn_*_x64-setup.exe` from the latest GitHub Release.
2. Run the installer.
3. After install, register the service (one-time, as administrator):
   ```pwsh
   sc.exe create PrinterMagazijnService binPath= "\"C:\Program Files\PrinterMagazijn\printermagazijn-service.exe\" --service" start= auto
   sc.exe start PrinterMagazijnService
   ```
   (Or use the helper script the installer drops in the install folder.)
4. The tray app starts automatically on next user login.

## Roadmap

* [ ] Port the Node `listener.js` to Rust (`service/src/listener.rs`)
* [ ] Wire up filter rule evaluation against parsed messages
* [ ] Persistent job store (sqlite via `rusqlite`)
* [ ] Frontend re-wiring: replace mockup data with real Tauri `invoke()` calls
* [ ] Installer post-install script to register & start the Windows service
* [ ] System-tray notifications and sound playback (during non-quiet hours)
