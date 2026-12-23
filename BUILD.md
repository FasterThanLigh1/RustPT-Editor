# Building RPT Designer

RPT Designer lives in `app/`: the Vue frontend in `app/src`, the Rust side in `app/src-tauri`. The builds are unsigned.

## Prerequisites

| | macOS | Windows 10/11 |
|---|---|---|
| Rust 1.92 or newer | `curl https://sh.rustup.rs -sSf \| sh` | rustup-init.exe from <https://rustup.rs> (choose the MSVC toolchain) |
| C/C++ build tools | `xcode-select --install` | Visual Studio Build Tools 2022, workload "Desktop development with C++" |
| WebView | built in | WebView2 runtime (preinstalled on Windows 11; on Windows 10 install the Evergreen runtime from Microsoft) |
| Node.js | LTS from <https://nodejs.org> | LTS from <https://nodejs.org> |

Check with `rustc --version`, `cargo --version`, `node --version` and `npm --version`.

## Run in development

```sh
cd app
npm install
npm run tauri dev
```

The first build compiles the Rust dependencies and takes several minutes.

## Build the installer

```sh
cd app
npm install
npm run tauri build
```

The output is under `target/release/bundle/` at the repository root:

- macOS: `macos/RPT Designer.app` and `dmg/RPT Designer_0.1.0_*.dmg`
- Windows: `msi/RPT Designer_0.1.0_x64_en-US.msi` and `nsis/RPT Designer_0.1.0_x64-setup.exe`

Because the builds are unsigned:

- On macOS, the first launch needs right-click › Open.
- On Windows, SmartScreen shows "Windows protected your PC". Choose More info › Run anyway.

## Release on GitHub

`.github/workflows/release.yml` builds the Windows x64 and macOS Apple Silicon installers and attaches them to a draft GitHub Release.

1. Commit your changes, then run `scripts/release.sh 1.2.0`. It refuses a version that is not above the current one, sets it in `tauri.conf.json`, `Cargo.toml` and `Cargo.lock`, commits, tags `v1.2.0` and pushes.
2. Wait for the Release workflow in the Actions tab, then open Releases, check the draft and choose Publish.

## Tests

From the repository root:

```sh
./scripts/fetch-fixtures.sh
cargo test
cd app && npx vue-tsc -b && npm test
```
