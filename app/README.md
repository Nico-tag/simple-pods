# The app

The code of Simple-pods. What it does and how to install it: [README](../README.md). What it stores and what a report holds: [PRIVACY](../PRIVACY.md). Which AirPods and Beats it knows: [MODELS](../MODELS.md). How to contribute: [CONTRIBUTING](../CONTRIBUTING.md).

## Build
On Windows, with Visual Studio's C++ tools, Rust and Node:

```bash
cd ui && npm ci && cd ..
./ui/node_modules/.bin/tauri build --no-bundle
```

`target/release/simple-pods.exe` is the program and its own installer: with "Setup" in its file name it opens as the installer. From Linux: Rust with the targets `aarch64-pc-windows-msvc` and `x86_64-pc-windows-msvc`, cargo-xwin, LLVM (clang, lld, llvm-rc) and Node.

```bash
cd ui && npm ci && cd ..
./build-windows.sh x86_64
```

`cargo test --workspace` runs everything that needs no Windows, on Linux too. `simple-pods --demo` runs the app with imaginary AirPods.

| Folder | What |
|---|---|
| `crates/core` | Reads the broadcast, follows your pair, decides what to do. No Windows calls |
| `crates/win` | Everything that talks to Windows |
| `crates/probe` | Simple-pods Lab: experiments with real AirPods, a console program with a log |
| `src-tauri` | The app: loop, windows, tray, settings. `src/world.rs`: the simulated laptop, iPhone and pair |
| `ui` | The windows and the installer's |

Please don't run `cargo fmt`: the code has its own line style.

## Where reports go
One line: `PAGE` in `src-tauri/src/report.rs`, a Tally form with the hidden fields `what`, `about` and `log`. The text, the versions and the last part of the log go into its address, at most 7,800 characters; no file is needed. The app itself sends nothing: it opens the browser. Empty, the button only saves a file. It can also be GitHub's page for a new issue, with the form `.github/ISSUE_TEMPLATE/feedback.yml` in this folder; then the app saves the file first.

## Change the look
- Colours, fonts, corners: `ui/src/theme/theme.css`, the only file with any.
- The case and buds: `ui/src/art/` draws them (light and materials in `shaders.ts`, motion in `index.ts`, headphones in one piece in `pieces.ts`). Keep the function `createArt`, replace the rest. `ui/dev/art.html` is a bench for single angles.
- Their shapes: `ui/models/shapes.py`. `python3 models/build.py` (needs numpy, 30 s) writes `src/art/models/`, one file per kind of earbuds; `node models/stills.cjs` then renews the fallback pictures.
- `cd ui && npm run dev`, then open `http://localhost:5183/?view=popup&mock=case`. `view` is `popup`, `flyout`, `setup` or `report`; the `mock` states are in `ui/src/mock.ts`.
- **Pictures for documents:** add `&turn=30`. It holds the picture at three quarters from the front, the lid open. Not a frame out of the turning animation: most of those show it from the side.

## Licence
GNU General Public License, version 3 or later: `LICENSE`. The licence covers the code, not the name Simple-pods. Copyright © 2026 Nicolás Tagliabue. Libraries and their licences: `THIRD-PARTY.txt`, renewed with `python3 third-party.py`. Sources of the facts about the broadcast: [NOTICE](../NOTICE.md).
