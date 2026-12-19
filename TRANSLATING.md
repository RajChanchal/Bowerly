# Translating Bowerly

Thank you for helping bring Bowerly to more people. You don't need to be a programmer: every piece of text is in plain JSON and Markdown files, and a new language needs no code changes.

Bowerly ships in **English** and **Sindhi** (right-to-left). The Sindhi text is a draft that still needs review by native speakers. Corrections are as welcome as new languages.

## What there is to translate

| File | What it holds |
|---|---|
| `src/locales/<code>.json` | Every button, label and message in the app. `en.json` is the source. |
| `content/<code>/help.md` | The Help page (optional: English is shown until it exists). |
| `content/<code>/privacy.md` | The Privacy Policy (optional, same fallback). |
| `src/i18n/languages.json` | One entry per language: its name, direction and fonts. |

## Improving an existing translation

1. Find the text in `src/locales/sd.json` (or the language you're fixing). Searching for the English text in `en.json` gives you the key.
2. Change only the value on the right. Keep the key, and keep everything in `{{double braces}}` exactly as it is.
3. Open a pull request, or an [issue](https://github.com/ubedthaheem/bowerly/issues) with the key, the current text and your correction if you'd rather not use Git.

## Adding a language

Urdu (`ur`) is used as the example here; use your language's [ISO 639-1 code](https://en.wikipedia.org/wiki/List_of_ISO_639-1_codes).

1. **Copy** `src/locales/en.json` to `src/locales/ur.json` and translate the values.
2. **Set** the `_meta` block at the top: `"language": "Urdu"` and `"needsNativeReview": true` until a second native speaker has checked it.
3. **Register** the language in `src/i18n/languages.json` by copying the Sindhi entry and changing:
   - `code`, `englishName`, `nativeName` (the name in its own script);
   - `dir`: `"rtl"` for right-to-left scripts (Arabic, Urdu, Persian, Hebrew…), otherwise `"ltr"`;
   - `intlLocale`: the locale used for numbers and dates. Bowerly shows Latin digits (0–9), so add `-u-nu-latn` to locales that would otherwise use other digits (for example `ur-PK-u-nu-latn`);
   - `fontStack` / `headingFontStack`: fonts that cover the script. The bundled Noto Naskh Arabic covers Arabic-script languages; other scripts may need a font added under `branding/fonts/`;
   - `reviewStatus`: `"needs-native-review"` or `"complete"`.
4. **Optionally** translate `content/en/help.md` and `privacy.md` into `content/ur/`. Keep the `##` / `###` heading structure (the Help page is built from it) and the `{{placeholders}}`. Add `needsNativeReview: true` front matter while the text is a draft:

   ```markdown
   ---
   needsNativeReview: true
   ---
   ```

5. **Check** your work:

   ```bash
   npm install
   npm run i18n:check -- --strict
   ```

   This lists keys your file is missing and keys English no longer has. It does not check placeholders, so compare those by eye.

6. **Look at it** in the app with `npm run tauri dev` (see the [README](README.md#getting-started)), switch to your language in Settings, and go through every page, including the first-run wizard (Settings → Start over → Reset app).

## Rules that keep translations working

- **Placeholders** such as `{{count}}`, `{{name}}` or `{{publisher}}` are replaced by the app. Move them anywhere in the sentence, but don't translate or remove them.
- **Plurals**: keys ending in `_one`, `_other` (and `_zero`, `_two`, `_few`, `_many` in languages that have them) are chosen by number. Provide the forms your language uses; see [the plural rules](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html).
- **The name "Bowerly"** is never translated or transliterated.
- **Keyboard keys and file types** (`Ctrl`, `.pdf`, `*.kdbx`) stay as they are.
- **Keep it short** where the English is short: buttons and labels have limited room.
- **Menus outside the window**: the `shell` keys label the macOS menu bar (About, Settings…, Edit, Window) and the tray icon menu (Show, Quit). The system draws these menus, so keep them short and follow the wording your language's operating system uses for the same commands.
- **Tone**: plain, friendly and calm. Bowerly speaks to people who may not be technical.

## Need help?

Open an [issue](https://github.com/ubedthaheem/bowerly/issues) and tell us which language you'd like to work on, so efforts aren't duplicated.
