# Changelog

All notable changes to Bowerly are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and Bowerly uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-19

The first public release.

### Added

**Setup**
- A first-run wizard: language (English or Sindhi, applied at once, with right-to-left layout for Sindhi), a privacy summary, and hardware detection (RAM, GPU or Apple Silicon, free disk space).
- A model picker with openly licensed Qwen3-VL vision models from a `models.json` catalog, with a recommendation for the detected hardware.
- A model download with progress, speed, time left, pause and resume, retry, and SHA-256 verification. Offline PCs can use model files copied from elsewhere (**Use a file on this computer…**).
- A self-test that loads the model and classifies a bundled sample image.

**Sorting**
- Sort any folder, optionally with its subfolders, by drag and drop or Browse.
- On-device AI through llama.cpp, running in the app's own process: Metal on macOS, Vulkan on Windows, CPU fallback. No server, no open port.
- Images go to the vision model, with screenshot detection (photo, useful screenshot, junk screenshot). PDFs and Office/OpenDocument files are classified from a short text excerpt. Other files are sorted by type.
- **Sort by file type**, a mode that needs no AI model.
- Privacy controls: sensitive files (passwords, keys) and password-protected files never reach the model, Privacy mode can stop Bowerly from reading file contents, and folders, files and patterns can be excluded.
- A dry-run review of every file with its proposed category and confidence. Low-confidence files go to **Needs Review**.
- Conflict handling that never overwrites: a `{name}-duplicates` folder or `-01`/`-02` numbering, with a byte-identical badge and **Apply to all**. The default is set in Settings.
- Pause, stop, and moving only what was analysed after a stop.
- A category editor: add, edit, delete and reorder categories, each with a folder name and a description, and save them as category sets.

**History and undo**
- Every move is recorded in a local SQLite database before it happens, and interrupted sorts are reconciled at the next start.
- Undo the last sort, any earlier sort, or a single file, with clear warnings when a file has changed, gone missing, or its old place is taken.
- History with search and filters, export to CSV or JSON, and Delete history.

**Showcase**
- A gallery and list of sorted files, or of any folder, with background thumbnails that stay smooth for 10,000+ files.
- Native drag-out of files into other apps and websites (copy only), Copy path, Copy file, Copy to / Move to, Reveal, Open, and Preview with arrow-key navigation.
- Multi-select, Recent folders and Pinned files, and missing files marked as **Missing**.
- People (optional): on-device face grouping with a separately downloaded face pack.

**App**
- Settings for language, theme, model management, sorting defaults, privacy, thumbnail cache, history, storage and Reset app.
- Help, Privacy Policy and About pages in English and Sindhi, with an auto-generated list of third-party licenses.
- A macOS app menu (About, Settings, Quit) and a tray icon (Show, Quit), labelled in the app's language.
- English and Sindhi, with full right-to-left support. A new language needs one JSON file and one registry entry.
- Light and dark themes that follow the system.

**Project**
- MIT license, contributing guide, code of conduct, security policy, translation guide, and issue and pull-request templates.
- CI on every pull request (lint, type check, unit tests, translation check, Rust format, Clippy and tests) and a release workflow that builds macOS (Apple Silicon and Intel) and Windows installers into a draft GitHub release.

### Known gaps

- The Sindhi translation is a machine-assisted draft that still needs review by a native speaker.
- Windows builds have not yet been tested on clean machines (see `docs/PACKAGING.md` §5.4).

[0.1.0]: https://github.com/ubedthaheem/bowerly/releases/tag/v0.1.0
