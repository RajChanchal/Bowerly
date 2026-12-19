## What and why

<!-- What does this change, and why? Link the issue: "Closes #123". -->

## How it was tested

<!-- Steps you followed, and on which OS. -->

## Screenshots

<!-- For UI changes: before and after, in English and in Sindhi (right-to-left). Delete if not a UI change. -->

## Checklist

- [ ] All checks pass locally:
      `npm run i18n:check -- --strict && npm run typecheck && npm run lint && npm test` and, in `src-tauri/`,
      `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
- [ ] New or changed behaviour has tests
- [ ] No hardcoded user-visible text; new keys are in every `src/locales/*.json`
- [ ] UI uses logical (RTL-safe) utilities and was checked in English and Sindhi, light and dark
- [ ] No new network access (see "The offline rule" in CONTRIBUTING.md)
- [ ] `CHANGELOG.md` updated under **Unreleased** for user-visible changes

By opening this pull request, I agree that my contribution is licensed under the project's MIT license.
