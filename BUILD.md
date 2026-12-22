# Building RPT Viewer

RPT Viewer lives in `app/`: the Vue frontend in `app/src`, the Rust side in `app/src-tauri`. The builds are unsigned.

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

- macOS: `macos/RPT Viewer.app` and `dmg/RPT Viewer_0.1.0_*.dmg`
- Windows: `msi/RPT Viewer_0.1.0_x64_en-US.msi` and `nsis/RPT Viewer_0.1.0_x64-setup.exe`

Because the builds are unsigned:

- On macOS, the first launch needs right-click › Open.
- On Windows, SmartScreen shows "Windows protected your PC". Choose More info › Run anyway.

## Tests

From the repository root:

```sh
./scripts/fetch-fixtures.sh
cargo test
cd app && npx vue-tsc -b && npm test
```
