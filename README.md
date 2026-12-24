<div align="center">

<img src="branding/logo.svg" alt="Bowerly logo" width="128" height="128">

# Bowerly

**Collect, arrange, display, just like a bowerbird.**

<sub>Sort it. Show it. Offline.</sub>

<br>

[![CI](https://github.com/ubedthaheem/bowerly/actions/workflows/ci.yml/badge.svg)](https://github.com/ubedthaheem/bowerly/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/ubedthaheem/bowerly?include_prereleases&sort=semver&label=release)](https://github.com/ubedthaheem/bowerly/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Windows-lightgrey)](#requirements)

[![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](https://tauri.app)
[![React 19](https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black)](https://react.dev)
[![Rust](https://img.shields.io/badge/Rust-1.92%2B-000000?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![llama.cpp](https://img.shields.io/badge/AI-llama.cpp%20%28local%29-8A2BE2)](https://github.com/ggml-org/llama.cpp)
[![Offline](https://img.shields.io/badge/network-offline%20by%20design-2ea44f)](#privacy-and-security-model)
[![Languages](https://img.shields.io/badge/i18n-English%20%7C%20%D8%B3%D9%86%DA%8C%D9%8A-orange)](#translations)

[Getting started](#getting-started) · [How it works](#how-it-works) · [Translations](TRANSLATING.md) · [Contributing](CONTRIBUTING.md) · [Report a bug](https://github.com/ubedthaheem/bowerly/issues)

</div>

---

Bowerly is a desktop app that sorts a messy folder (Downloads, Desktop, a phone dump) into tidy category folders using an AI model that runs **entirely on your computer**. Then it lets you browse the result and drag files straight into other apps.

- **Offline by design:** no accounts, no telemetry. The only network use is the AI model download, and only when you click Download.
- **Safe:** every sort is a dry run you review first. Nothing is ever overwritten, every move is recorded, and any sort can be undone.
- **Private:** files that look like they hold passwords or keys never reach the AI, and Privacy mode can stop Bowerly from reading file contents at all.
- **Multilingual:** English and Sindhi (right-to-left) to start. A new language needs one JSON file and one registry entry.

Bowerly is free and open source under the [MIT license](LICENSE). It is developed by **Ubaid Thaheem**.

### Download

Get the latest installers from **[Releases](https://github.com/ubedthaheem/bowerly/releases/latest)**:

| Platform | File |
|---|---|
| macOS, Apple Silicon (M1 and later) | `Bowerly_<version>_aarch64.dmg` |
| macOS, Intel | `Bowerly_<version>_x64.dmg` |
| Windows 10/11 (64-bit) | `Bowerly_<version>_x64-setup.exe` (or the `.msi`) |

macOS 13 or later is required. The first launch downloads an AI model (about 1.9 GB for the default), after which Bowerly works fully offline.

> **The installers are not code-signed yet**, so your system will warn you the first time:
> - **macOS:** open Bowerly once, close the warning, then go to **System Settings → Privacy & Security** and click **Open Anyway**.
> - **Windows:** when SmartScreen says "Windows protected your PC", click **More info → Run anyway**.
>
> Each release lists SHA-256 checksums (`SHA256SUMS-*.txt`) so you can check your download.

### Screenshots

**English**

| Analyse | Review the plan |
|---|---|
| ![The AI looking at each file in a Downloads folder](screens/en-analyze.png) | ![The plan: 18 files going into 11 folders, before anything moves](screens/en-review.png) |
| **Showcase** | **Categories** |
| ![Sorted photos shown as a grid of thumbnails](screens/en-showcase.png) | ![The Categories page, where you add, rename, reorder and remove categories](screens/en-categories.png) |
| **History** | |
| ![History of sorts, each with an Undo button](screens/en-history.png) | |

**سنڌي (Sindhi, right to left)**

| Sort | Showcase |
|---|---|
| ![Sort screen in Sindhi](screens/sd-sort.png) | ![Showcase in Sindhi](screens/sd-showcase.png) |
| **Categories** | **About** |
| ![Categories page in Sindhi](screens/sd-categories.png) | ![About page in Sindhi](screens/sd-about.png) |

<sub>The sample photos come from [Unsplash](https://unsplash.com) via [Lorem Picsum](https://picsum.photos). The documents are made-up examples.</sub>

---

## Contents

- [Download](#download)
- [How it works](#how-it-works)
- [Tech stack](#tech-stack)
- [Requirements](#requirements)
- [Getting started](#getting-started)
- [Project layout](#project-layout)
- [Everyday commands](#everyday-commands)
- [Testing](#testing)
- [Translations](#translations)
- [Contributing](#contributing)
- [Name, logo and bundle ID](#name-logo-and-bundle-id)
- [Privacy and security model](#privacy-and-security-model)
- [Where Bowerly keeps its data](#where-bowerly-keeps-its-data)
- [Packaging and releases](#packaging-and-releases)
- [Troubleshooting development](#troubleshooting-development)
- [License](#license)

## How it works

1. **Scan:** walks the chosen folder (optionally its subfolders). It skips hidden and system files, links, app bundles, files still downloading, folders an earlier sort created, and anything on the user's exclusion list.
2. **Classify:** images go to a vision-language model. PDFs and Office/OpenDocument files have a short excerpt extracted and classified by the same model. Everything else (videos, archives, …) is sorted by extension rules with no AI. Sensitive files (passwords, keys) and password-protected files are routed by rule and never sent to the model.
3. **Review:** the user sees the plan, changes any category, and resolves name conflicts (a `-duplicates` folder, or `-01`/`-02` numbering).
4. **Move:** an intent log in SQLite records each move before it happens, so a crash or power loss is reconciled at the next start. History powers Undo and the Showcase.

The AI runs in-process through [llama.cpp](https://github.com/ggml-org/llama.cpp) (`llama-cpp-2` crate): Metal on macOS, Vulkan on Windows, with an automatic CPU fallback. There is no local server and no open port.

## Tech stack

| Layer | Technology |
|---|---|
| Shell | [Tauri 2](https://tauri.app) |
| UI | React 19, TypeScript, Vite, Tailwind CSS v4, shadcn/ui (Radix), Motion |
| State / routing | TanStack Router, TanStack Query, Zustand, TanStack Virtual |
| i18n | i18next / react-i18next, Intl formatting, full RTL |
| Core | Rust (edition 2024): tokio, rusqlite (bundled SQLite), BLAKE3, lopdf, calamine, zip |
| AI | llama.cpp via `llama-cpp-2` (+ `mtmd` for vision); Qwen3-VL GGUF models from Hugging Face |
| Faces (optional) | OpenCV YuNet + SFace ONNX models via `tract-onnx` (pure Rust) |

## Requirements

### All platforms

| Tool | Version | Notes |
|---|---|---|
| Node.js | 22 LTS or newer | Development uses Node 25 |
| npm | 10+ | Comes with Node |
| Rust | 1.92+ (`rust-version` in `src-tauri/Cargo.toml`) | Install with [rustup](https://rustup.rs) |
| CMake | 3.24+ | Builds llama.cpp |
| A C/C++ toolchain with Clang | | llama.cpp and the bindings generator (bindgen) need it |

### macOS

- Xcode Command Line Tools: `xcode-select --install` (Clang, Metal headers).
- CMake: `brew install cmake`.
- Apple Silicon is the main target. Intel Macs build too, but run the model on the CPU.

### Windows

- [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload.
- **LLVM/Clang** (`winget install LLVM.LLVM`), with `LIBCLANG_PATH` pointing at its `bin` folder if bindgen can't find it.
- CMake (`winget install Kitware.CMake`).
- The **Vulkan SDK** from [LunarG](https://vulkan.lunarg.com/), because llama.cpp is built with the Vulkan backend on Windows. Make sure `VULKAN_SDK` is set (the installer does this).
- WebView2 is preinstalled on Windows 10/11.

### Linux (development only, not a release target yet)

- Tauri's [Linux prerequisites](https://tauri.app/start/prerequisites/#linux) (WebKitGTK 4.1, etc.), plus `cmake` and `clang`. The model runs on the CPU.

## Getting started

```bash
git clone https://github.com/ubedthaheem/bowerly.git
cd bowerly
npm install
npm run tauri dev
```

The first `tauri dev` compiles llama.cpp and every Rust dependency, which takes several minutes. Later runs are incremental. The window opens at the setup wizard: pick a language, check the hardware summary, choose a model (Qwen3-VL 2B is the light default, about 1.9 GB) and download it. After that, the app opens on the Sort page.

> **Tip:** to test without downloading a model, choose **Sort by file type** on the Sort page. It needs no AI.

`npm run dev` starts only the Vite UI in a browser. Calls to the Rust core are replaced by stubs there, which is useful for layout work but not for anything that touches files.

### Tauri dev notes

- Don't press **Cmd+R / Ctrl+R** in the dev window. Reloading the WebView loses the in-memory job state. Restart `npm run tauri dev` instead.
- Changes to Rust code rebuild and restart the app automatically. Changes to `settings.json` handling or app-level state need a restart before a behaviour can be called a bug.
- Logs are written to the logs folder (see [below](#where-bowerly-keeps-its-data)) and to the terminal.

## Project layout

```
bowerly/
├─ .github/             ← CI and release workflows, issue and pull-request templates
├─ branding/            ← everything brand-specific (see "Name, logo and bundle ID")
├─ content/<lang>/      ← long-form pages per language: help.md, privacy.md
├─ public/              ← static assets copied as-is
├─ scripts/             ← i18n-check.mjs, gen-licenses.mjs
├─ src/                 ← React app
│  ├─ components/       ← shared UI (shadcn/ui in components/ui)
│  ├─ features/         ← one folder per page: sort, showcase, history, settings, help, privacy, about, setup
│  ├─ i18n/             ← languages.json (the language registry) and setup
│  ├─ lib/              ← api.ts (typed Tauri calls), format.ts, brand.ts, content.ts
│  ├─ locales/          ← en.json, sd.json, …
│  ├─ generated/        ← third-party.json (generated; do not edit)
│  └─ styles/           ← globals.css (Tailwind v4, @theme tokens)
└─ src-tauri/           ← Rust core
   ├─ src/
   │  ├─ commands/      ← thin Tauri command layer
   │  ├─ classify/      ← routing, categories, screenshot heuristics, sensitive-file pre-check
   │  ├─ core/          ← planner, mover, undo, reconcile, naming (no Tauri dependency)
   │  ├─ db/            ← SQLite schema, migrations, history, cache, faces
   │  ├─ inference/     ← llama.cpp engine, prompts, self-test
   │  ├─ jobs/          ← analysis and move jobs (progress, pause, cancel)
   │  ├─ showcase/      ← browsing, thumbnails, drag-out, clipboard
   │  ├─ extract.rs     ← document text extraction (excerpts only)
   │  ├─ scan.rs        ← folder scanning and exclusions
   │  ├─ shell.rs       ← macOS app menu and tray icon
   │  ├─ download.rs    ← model downloader: the only network code
   │  └─ logging.rs     ← path redaction for logs
   ├─ resources/        ← categories.default.json, model catalog, self-test image
   ├─ capabilities/     ← Tauri permissions (minimal)
   ├─ tests/            ← integration tests (pipeline, offline guarantee, live model)
   └─ tauri.conf.json   ← window, CSP, bundle settings
```

## Everyday commands

Run from the repository root unless noted.

| Command | What it does |
|---|---|
| `npm run tauri dev` | Run the desktop app with hot reload |
| `npm run dev` | UI only, in a browser (stubs instead of Rust) |
| `npm run typecheck` | TypeScript (`tsc -b`) |
| `npm run lint` | ESLint |
| `npm test` | Vitest unit tests |
| `npm run i18n:check -- --strict` | Missing/unused translation keys for every language |
| `npm run licenses` | Regenerate `src/generated/third-party.json` |
| `npm run icons` | Regenerate app icons from `branding/icon-source.svg` and the macOS tray icon from `branding/tray-icon.svg` |
| `npm run tauri build` | Production build and installers for the current OS |
| `cargo fmt --check` *(in `src-tauri/`)* | Rust formatting |
| `cargo clippy --all-targets -- -D warnings` *(in `src-tauri/`)* | Rust lints |
| `cargo test` *(in `src-tauri/`)* | Rust unit and integration tests |

Before sending a change, all of these should pass:

```bash
npm run i18n:check -- --strict && npm run typecheck && npm run lint && npm test
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

## Testing

- **Rust unit tests** live next to the code (`#[cfg(test)]`). They cover the planner, mover, both duplicate options, undo (changed and missing files), crash reconciliation, classifier routing, extraction, the sensitive-file pre-check, and log/database hygiene.
- **Integration tests** in `src-tauri/tests/`:
  - `sort_pipeline.rs`: scan → analyze → plan → move → reopen → undo, end to end on a real SQLite file.
  - `offline.rs`: the offline guarantee. Network code may exist only in `download.rs`, the CSP and capabilities may not reach the network, and a real analysis run opens no internet socket.
  - `live_inference.rs`: opt-in tests against a real downloaded model.
- **Frontend tests** use Vitest (`src/**/*.test.ts`).

Tests that need a real model are `#[ignore]`d. Point them at an app-data `models` folder to run them:

```bash
cd src-tauri
BOWERLY_MODELS_DIR="$HOME/Library/Application Support/io.github.ubedthaheem.bowerly/models" \
  cargo test --release --test live_inference --test offline -- --ignored --nocapture
```

There is also a command-line runner for trying classification on any folder without the UI: `cargo run --release --example analyze_folder -- <folder>` (see the file header for options).

## Translations

- UI strings are in `src/locales/<code>.json`. English (`en.json`) is the source and the fallback.
- Languages are registered in `src/i18n/languages.json`: code, native and English name, direction (`ltr`/`rtl`), font stacks, and review status.
- Long-form pages are Markdown in `content/<code>/help.md` and `privacy.md`. A `needsNativeReview: true` front-matter flag shows a notice on the page. `{{appName}}`, `{{publisher}}` and similar placeholders are filled from `branding/branding.json`.
- `npm run i18n:check -- --strict` reports missing and unused keys per language.

To add a language (for example Urdu):

1. Copy `src/locales/en.json` to `src/locales/ur.json` and translate the values (keep the keys and `{{placeholders}}`).
2. Add an entry to `src/i18n/languages.json` (`"dir": "rtl"` for right-to-left scripts, plus a font stack that covers the script).
3. Optionally add `content/ur/help.md` and `privacy.md`. Missing pages fall back to English.
4. Run `npm run i18n:check -- --strict`.

No code changes are needed. Rules for UI code: never hardcode user-visible text, use Tailwind's logical utilities (`ms-`/`me-`/`ps-`/`pe-`/`start-`/`end-`, `text-start`) instead of left/right, and wrap file names and numbers in `<bdi>` where they sit inside text of the other direction. Sindhi shows numbers with Latin digits through `src/lib/format.ts`.

The full guide for translators is in **[TRANSLATING.md](TRANSLATING.md)**.

## Contributing

Bug reports, ideas, translations and pull requests are welcome. Windows testing especially helps, since development happens on macOS. Read **[CONTRIBUTING.md](CONTRIBUTING.md)** first. In short:

- For anything bigger than a small fix, open an issue first so the approach can be agreed.
- Run every check in [Everyday commands](#everyday-commands) before opening a pull request. CI runs them too.
- No hardcoded text, logical (RTL-safe) utilities, and new strings in English plus every shipped language (see [Translations](#translations)).
- Leave private file names and paths out of bug reports. Logs hide them by default.
- Security problems go through [SECURITY.md](SECURITY.md), not public issues.

Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md). Contributions are accepted under the project's MIT license. The name, logo and bundle ID stay as they are (see [TRADEMARKS.md](TRADEMARKS.md)), and the fonts in `branding/fonts/` have their own terms (see [License](#license)). Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## Name, logo and bundle ID

The code is MIT-licensed, but the name **Bowerly**, its logo and icons, and the bundle ID `io.github.ubedthaheem.bowerly` are the project's identity. Contribute as you would to any open-source app, but please don't change these in pull requests. If you publish your own build or fork, give it its own name, icons and bundle ID. The details are in **[TRADEMARKS.md](TRADEMARKS.md)**.

For maintainers, everything brand-specific lives in [`branding/`](branding/):

| File | Purpose |
|---|---|
| `branding.json` | App name, taglines, bundle ID, publisher and copyright holder (with Sindhi versions under `i18n.sd`), license, and project/support links |
| `logo.svg` | Logo used in the app (sidebar, About, splash) |
| `icon-source.svg` | Source for the platform app icons |
| `tray-icon.svg` | macOS menu-bar (tray) glyph: one black shape that macOS tints for light and dark menu bars. Windows uses the app icon |
| `tokens.css` | Brand colours (Tailwind v4 theme tokens) |
| `fonts.css`, `fonts/` | Brand fonts (AMBILE Ubaid for headings, MB Lateefi Sans for Sindhi body text) and their notice |

After changing `icon-source.svg` or `tray-icon.svg`, run `npm run icons` to regenerate every icon in `src-tauri/icons/`.

`bundleId` must equal `identifier` in `src-tauri/tauri.conf.json`, and a test enforces it. The tests in `src/lib/brand.test.ts` keep `branding.json`, `tauri.conf.json`, `Cargo.toml`, `package.json` and the English taglines consistent.

## Privacy and security model

- **Offline guarantee:**
  - The WebView's Content Security Policy only allows `'self'` and IPC to the Rust core.
  - The only Rust module with network code is `download.rs`, which accepts only Hugging Face hosts over HTTPS, and only for user-started model downloads.
  - `tests/offline.rs` enforces all of this.
- **Models already on the computer:** "Use a file on this computer…" (setup and Settings) accepts only files whose SHA-256 matches `models.json`, under any name. Bowerly records their location in `models/<id>/linked.json` and reads them in place, without copying, changing or moving them. **Stop using** deletes only `linked.json`. The code is in `model_link.rs` and `models.rs`.
- **Minimal reading:**
  - Documents send at most the first 3 pages, 4,000 characters.
  - Spreadsheets send sheet names, the header row and 5 sample rows.
  - Images are downscaled to 768 px.
  - Extracted text exists in memory only while that file is classified.
  - The classification cache stores only the content hash, model, category and confidence.
- **Sensitive files** are recognised without AI:
  - by name: password, login, credential, secret, wallet, seed phrase, private key, …
  - by type: `.kdbx`, `.pem`, `.key`, `.p12`, `.env`, …
  - by field labels in their first lines: Password, PIN, API key, ….
  
  They go to a **Sensitive** folder, or are skipped, depending on Privacy mode, and their content is never sent to the model.
- **Password-protected files** (encrypted PDF/Office/ODF) are recognised from their headers. They are never opened or unlocked, and are sorted by type.
- **Settings → Privacy:**
  - Privacy mode: Analyze content, File names and details only, or Skip sensitive files.
  - Never-read file types.
  - Excluded folders/files and name patterns.
  - Opt-in logging of file paths. Log lines show `[hidden .pdf]` instead of names by default, and error payloads that could echo file text are never logged.
- **Never touched:** system folders, the home folder itself, and Bowerly's own data folder are refused as sort targets. Files are never overwritten.

## Where Bowerly keeps its data

| | macOS | Windows |
|---|---|---|
| App data (settings, history DB, cache, thumbnails, models) | `~/Library/Application Support/io.github.ubedthaheem.bowerly/` | `%APPDATA%\io.github.ubedthaheem.bowerly\` |
| Logs | `~/Library/Logs/io.github.ubedthaheem.bowerly/` | `%LOCALAPPDATA%\io.github.ubedthaheem.bowerly\logs\` |

**Settings → Storage → Open folder** opens it. **Settings → Start over → Reset app** erases it, with the option to keep downloaded models. To test the first-run wizard again during development, use Reset app, or quit the app and delete the folder.

## Packaging and releases

`npm run tauri build` on each OS produces unsigned installers in `src-tauri/target/release/bundle/`: a `.dmg` on macOS, and an `.exe` (NSIS) and `.msi` on Windows. Each platform must be built on that platform, because llama.cpp is compiled with Metal on macOS and Vulkan on Windows. Add `-- --bundles dmg` or `-- --bundles nsis,msi` to build only some installer types.

**CI.** [`.github/workflows/ci.yml`](.github/workflows/ci.yml) runs the UI checks and the Rust checks (on macOS) for every pull request and every push to `main`. [`.github/workflows/release.yml`](.github/workflows/release.yml) builds the macOS (Apple Silicon and Intel) and Windows installers when a `v*` tag is pushed, and attaches them to a draft GitHub release.

**Mac App Store.** [`scripts/build-appstore.sh`](scripts/build-appstore.sh) builds a universal (Apple Silicon + Intel) app with the App Sandbox ([`src-tauri/tauri.appstore.conf.json`](src-tauri/tauri.appstore.conf.json), [`src-tauri/entitlements.appstore.plist`](src-tauri/entitlements.appstore.plist)), signs it, packages it as a `.pkg` and, with `UPLOAD=1`, uploads it to App Store Connect. Read the script's header for the certificates, profile and variables it needs. In the sandbox, folders the user picks stay usable between launches through security-scoped bookmarks ([`src-tauri/src/access.rs`](src-tauri/src/access.rs)); outside it that code does nothing, so the DMG works as before. The sandboxed app keeps its data in `~/Library/Containers/io.github.ubedthaheem.bowerly/`, so it doesn't share history or models with the DMG build. Store texts and review notes are in [`appstore/metadata/`](appstore/metadata), screenshots in [`appstore/screenshots/`](appstore/screenshots) (made by `python3 scripts/appstore-screenshots.py` from the browser-preview captures in [`appstore/captures/`](appstore/captures)).

## Troubleshooting development

| Symptom | Fix |
|---|---|
| `Unable to find libclang` | Install LLVM/Clang. On Windows set `LIBCLANG_PATH` to LLVM's `bin` folder |
| CMake errors while building `llama-cpp-sys-2` | Check `cmake --version` (3.24+). On Windows, build from a "Developer PowerShell for VS" |
| Vulkan not found (Windows) | Install the LunarG Vulkan SDK and open a new terminal so `VULKAN_SDK` is set |
| The first build is very slow | Expected: llama.cpp and the release profile use LTO. Later builds are incremental |
| "Model failed to load" on the GPU | Bowerly falls back to the CPU automatically. Check the log for the GPU error |
| The UI shows stub data | You ran `npm run dev` (browser). Use `npm run tauri dev` |

## License

Bowerly's code is released under the **[MIT license](LICENSE)**, © 2026 Ubaid Thaheem.

**Name and logo.** The MIT license covers the code, not the name Bowerly, its logo and icons, or its bundle ID. Forks that are published must use their own. See [TRADEMARKS.md](TRADEMARKS.md).

**Fonts.** The Sindhi fonts in `branding/fonts/` (AMBILE Ubaid and MB Lateefi Sans) are designed by Ubaid Thaheem and are not covered by the MIT license. Anyone may use them, in WOFF/WOFF2 format, in software and web applications, including forks of Bowerly. Other uses need the designer's permission. See [branding/fonts/NOTICE.md](branding/fonts/NOTICE.md).

Bowerly bundles open-source software. The full list with licenses is generated at build time (`npm run licenses`) and shown under **About → Third-party licenses**. Downloaded AI models keep their own licenses (Apache-2.0 for Qwen3-VL), and these are shown in the app before download.
