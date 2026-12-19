# Name, logo and bundle ID

Bowerly's code is open source under the [MIT license](LICENSE). You can use, study, change and share it, as with any other MIT project.

The MIT license covers the code. It does not cover Bowerly's **identity**:

- the name **Bowerly** and the tagline;
- the logo, the app icon and the menu-bar (tray) icon in `branding/`;
- the bundle ID `io.github.ubedthaheem.bowerly`.

These stay with the project and its developer, Ubaid Thaheem, so that people always know which app is the official one and where it comes from.

## Contributing to Bowerly

Contribute as you would to any open-source app: fix bugs, add features, improve translations and docs, and open pull requests. Please don't change the identity in a pull request:

- Leave `appName`, `bundleId`, `publisher`, `copyrightHolder` and the links in `branding/branding.json` as they are.
- Leave `identifier` in `src-tauri/tauri.conf.json` as it is. Changing it moves every user's data folder, so their history and model would disappear.
- Leave `branding/logo.svg`, `branding/icon-source.svg`, `branding/tray-icon.svg` and `src-tauri/icons/` as they are.

If you think the logo, icons or brand colours could be better, open an issue to suggest it.

## Publishing your own build or fork

You may fork Bowerly and publish your own build, as the MIT license allows. If you do, give it its own identity:

- a different name, not "Bowerly" or something easily confused with it;
- your own logo and icons;
- your own bundle ID (for example `io.github.yourname.yourapp`), in `branding/branding.json` and `src-tauri/tauri.conf.json`;
- your own name as publisher, and your own links for support and issues.

Keep the MIT copyright notice in `LICENSE`, as the license requires. You may say your app is "based on Bowerly" and link to this repository.

The Sindhi fonts in `branding/fonts/` have their own terms, which allow their use in forks. See [branding/fonts/NOTICE.md](branding/fonts/NOTICE.md).

## Official builds

Official builds are published only on this repository's [Releases](https://github.com/ubedthaheem/bowerly/releases) page.

Questions? Open an issue.
