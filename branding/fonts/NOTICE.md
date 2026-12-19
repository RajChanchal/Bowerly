# Fonts in this folder

| File | Family | Used for | Designer |
|---|---|---|---|
| `AMBILEUbaid.woff2` | AMBILE Ubaid 1.000 | Sindhi headings | Ubaid Thaheem |
| `MBLateefiSans.woff2` | MB Lateefi Sans 1.00 | Sindhi body text | Ubaid Thaheem |

## License

Both fonts are designed by Ubaid Thaheem, who holds all rights to them. They are **not** covered
by the MIT license in the repository's `LICENSE` file.

The designer grants everyone permission to use these fonts, in WOFF or WOFF2 format, in software
and web applications, including Bowerly, forks of Bowerly, and other projects. This includes
bundling and redistributing the `.woff2` files as part of such an application.

Any other use, for example distributing the fonts on their own or in other formats, needs the
designer's permission.

## Notes

`MBLateefiSans.woff2` was converted, unchanged, from `MBLateefiSans.ttf` (fontTools, WOFF2).

To replace either font: drop another `.woff2` here, update `branding/fonts.css`, and change
`fontStack` / `headingFontStack` in `src/i18n/languages.json`. If a file is removed, Sindhi text
falls back to Noto Naskh Arabic automatically.
