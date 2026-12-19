# Contributing to Bowerly

Thanks for helping. Bowerly is a small project with one maintainer, so clear issues and focused pull requests go a long way. Everyone taking part agrees to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Ways to help

- **Report a bug** or **suggest a feature** with the [issue forms](https://github.com/ubedthaheem/bowerly/issues/new/choose).
- **Translate** Bowerly into your language, or review the Sindhi draft. See [TRANSLATING.md](TRANSLATING.md).
- **Test on Windows.** Development happens on macOS, so Windows reports and fixes are especially welcome: installers, Vulkan/GPU detection, drag-out, paths, and RTL rendering.
- **Fix an issue.** Comment on it first so two people don't work on the same thing.

Security problems are the exception: don't open a public issue. Follow [SECURITY.md](SECURITY.md).

## Before you start

For anything bigger than a small fix, **open an issue first** so the approach can be agreed before you spend time on it. This matters most for anything that touches:

- how files are moved, renamed or undone,
- the database schema,
- network access (see [The offline rule](#the-offline-rule)),
- the AI model catalog or prompts.

## Setting up

Follow the [Requirements](README.md#requirements) and [Getting started](README.md#getting-started) sections of the README. In short:

```bash
git clone https://github.com/ubedthaheem/bowerly.git
cd bowerly
npm install
npm run tauri dev
```

The first build compiles llama.cpp and takes several minutes. To try sorting without downloading a model, choose **Sort by file type** on the Sort page.

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains how the pieces fit together.

## Making a change

1. Fork the repository and create a branch from `main` (for example `fix/undo-missing-file`).
2. Keep the change focused: one fix or feature per pull request.
3. Add or update tests for behaviour you change (see [Tests](#tests)).
4. Run every check (below) and make sure all of them pass.
5. Open a pull request and fill in the template. Link the issue it closes.

CI runs the same checks on every pull request, on macOS.

### Checks

```bash
npm run i18n:check -- --strict && npm run typecheck && npm run lint && npm test
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

### If you change the UI

- Test it in `npm run tauri dev` in **English and in Sindhi**. Sindhi is right-to-left, so it shows layout bugs that English hides. Switch the language in Settings; no restart is needed.
- Check light and dark themes, a small window (the minimum is 720 × 520), and keyboard-only use.
- Include before/after screenshots in the pull request.

## Code rules

### UI (React, TypeScript, Tailwind CSS v4)

- **No hardcoded user-visible text.** Every string goes through a translation key (`t("…")`). Add new keys to `src/locales/en.json` **and** every other locale file. If you can't write a translation, copy the English text into the other files and say so in the pull request.
- **RTL-safe layout.** Use Tailwind's logical utilities (`ms-*`, `me-*`, `ps-*`, `pe-*`, `start-*`, `end-*`, `text-start`, `border-s`, `rounded-e-*`), never `ml-*`, `mr-*`, `left-*`, `right-*` or `text-left`. Mirror direction icons (arrows, chevrons) in RTL.
- **Mixed-direction text.** Wrap file names, paths and numbers in `<bdi>` when they sit inside text in the other direction.
- **Numbers and dates** go through `src/lib/format.ts`, so every language formats them correctly (Sindhi uses Latin digits).
- **Tailwind v4 only.** Theme tokens live in CSS (`@theme` in `src/styles/globals.css` and `branding/tokens.css`). There is no `tailwind.config.js`; don't add one.
- **Brand values** (app name, links, publisher) come from `branding/branding.json` through `src/lib/brand.ts`, never typed into components.
- **Don't change the identity.** Pull requests must not change the app name, bundle ID, publisher, logo or icons (`branding/branding.json`, `src-tauri/tauri.conf.json` → `identifier`, `branding/*.svg`, `src-tauri/icons/`). Suggest design changes in an issue instead. See [TRADEMARKS.md](TRADEMARKS.md).
- Calls to Rust go through the typed wrappers in `src/lib/api.ts`.

### Rust core

- **Never overwrite or delete a user's file.** Moves go through the planner and mover in `src-tauri/src/core/`, which record each move in SQLite first. Conflicts are resolved with a `-duplicates` folder or `-01`/`-02` numbering, never by replacing a file.
- File-system access happens only in Bowerly's own validated commands. Don't add the Tauri `fs` plugin or broaden `capabilities/default.json`.
- Logs must not contain private paths or file names. Use the helpers in `logging.rs`.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` must be clean.

### The offline rule

Bowerly makes **no network connections** except the model download that the user starts in the setup wizard or Settings. Network code may exist only in `src-tauri/src/download.rs`, and only for Hugging Face hosts over HTTPS. `src-tauri/tests/offline.rs` enforces this, together with the Content Security Policy and capabilities. No telemetry, analytics, crash reporting, update checks or remote fonts. If a feature seems to need the network, open an issue to discuss it first.

## Tests

- **Rust unit tests** sit next to the code (`#[cfg(test)]`). Changes to moving, naming, duplicate handling, undo or reconciliation need tests, including the failure cases (missing file, changed file, occupied destination).
- **Integration tests** are in `src-tauri/tests/`. Tests that need a real model are `#[ignore]`d. The README explains how to run them.
- **Frontend tests** use Vitest (`src/**/*.test.ts`).

## Translations

Translations are welcome from everyone, including people who don't write code. A new language needs only one JSON file and one entry in `src/i18n/languages.json`. The step-by-step guide is in [TRANSLATING.md](TRANSLATING.md).

## Reporting bugs

The bug-report form asks for the details that help most. Please:

- leave out private file names and paths (Bowerly's logs hide them by default),
- say which OS and version, which Bowerly version (shown on the About page) and which AI model you use,
- attach the relevant part of the log file if you can. [Where Bowerly keeps its data](README.md#where-bowerly-keeps-its-data) shows where the logs are.

## Pull request checklist

- [ ] The change is focused and linked to an issue (when it isn't a small fix).
- [ ] All checks pass locally.
- [ ] New or changed behaviour has tests.
- [ ] New strings are in every locale file, and no text is hardcoded.
- [ ] The UI was checked in English and Sindhi (RTL), light and dark.
- [ ] `CHANGELOG.md` has an entry under **Unreleased** for user-visible changes.

## License

Bowerly is released under the [MIT license](LICENSE). By contributing, you agree that your contributions are licensed under the same terms. The name Bowerly, its logo and its bundle ID are not covered by the license; see [TRADEMARKS.md](TRADEMARKS.md).

The fonts in `branding/fonts/` are **not** MIT-licensed. They have their own terms, described in `branding/fonts/NOTICE.md`. Don't add other fonts or assets unless their license allows redistribution, and say where they come from in the pull request.
