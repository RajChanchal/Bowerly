# Privacy Policy

> **Template notice:** this policy describes how Bowerly is built. If you distribute Bowerly, have it reviewed for your jurisdiction before you publish it.

_Last updated: December 2026_

## The short version

Bowerly works **entirely on your device**. Your files and what's inside them are never uploaded anywhere. There are no accounts, no analytics and no telemetry.

**Bowerly reads parts of your files on your device to sort them. Nothing is uploaded. For highly sensitive files, use Privacy mode.**

## What Bowerly does with your files

- Bowerly reads the files in the folder **you** choose, so it can classify them. Images are looked at by an AI model that runs on your computer. Documents have a short piece of their text read locally.
- Bowerly then **moves** files into category folders inside that same folder. It never copies them elsewhere and never uploads them.
- All AI processing happens on your computer. No file, picture, text or file name is sent to any server.
- Only the minimum is read: the first pages of a document (a few thousand characters at most), and for spreadsheets just the sheet names, column headers and a few sample rows. The text is kept in memory only while that one file is being classified, then discarded. It is never written to the logs, the database, the cache or temporary files.

## Sensitive files and Privacy mode

- Files that look like they hold **passwords or keys** are recognised without the AI: by their name (for example "passwords", "login", "wallet", "seed phrase", "private key"), by their type (password databases such as `.kdbx`, key files such as `.pem` and `.key`, `.env` files) or by labels such as "Password", "PIN" or "API key" in their first lines. Their contents are **never sent to the AI**. They go to a **Sensitive** folder, or stay where they are if you choose so.
- **Password-protected files** (encrypted PDFs and Office files, password databases) are never opened or unlocked. They are sorted by file type only.
- In **Settings → Privacy** you choose the **Privacy mode**: *Analyze content* (the default), *File names and details only* (file contents are never read), or *Skip sensitive files* (they are left where they are). You can also keep any type of file from being read, and add folders, files or name patterns that Bowerly never reads or moves.

## Network activity

Bowerly makes exactly one kind of network connection: **downloading an AI model from Hugging Face** (huggingface.co and its download servers), and only when you click **Download**. The same goes for the optional face finder in the Showcase. That request contains the model's file name, like any normal web download. It contains nothing about you or your files.

There is no update check, crash reporting, advertising or analytics, and fonts are not loaded from the web. The app's interface itself is blocked from reaching the network.

## What is stored on your device

| Data | Why | Where |
|---|---|---|
| Settings (language, theme, preferences) | So Bowerly remembers your choices | App data folder |
| Move history database (file names, original and new paths, categories, dates) | Powers Undo, History and the Showcase. Note that it contains the names and paths of the files you sorted | App data folder |
| Remembered AI results (a fingerprint of each file's content, the model used and the category it picked; no file contents) | Sorting the same files again is fast | App data folder |
| Thumbnail cache | Fast previews in the Showcase | App data folder |
| Downloaded AI models | Needed to classify files offline | App data folder |
| Pinned and recent files, recent folders (paths only) | One-click access in the Showcase | App data folder |
| Face data (where faces are in your photos, a "faceprint" of each — 128 numbers, not a picture — and the names you give people) | Only if you use **Find people** in the Showcase: lets you filter photos by person | App data folder |
| Log files (technical messages; file names and paths only if you turn on **Settings → Privacy → Write file paths to the logs**, which is off by default) | Finding the cause when something goes wrong. They never leave your device unless you send them yourself | Logs folder |

The app data folder is (**Settings → Storage → Open folder** opens it):

- **macOS:** `~/Library/Application Support/{{bundleId}}`
- **macOS, Mac App Store version:** everything, logs included, is inside `~/Library/Containers/{{bundleId}}`
- **Windows:** `%APPDATA%\{{bundleId}}`

The logs folder is `~/Library/Logs/{{bundleId}}` on macOS and `%LOCALAPPDATA%\{{bundleId}}\logs` on Windows.

## Deleting your data

- **Settings → History → Delete history** removes the move history.
- **Settings → Storage → Thumbnails → Clear** removes thumbnails, and **Remembered AI results → Clear** forgets the AI's answers.
- **Settings → AI model → Delete** removes a downloaded model.
- **Showcase → Recent → Clear recent** forgets recently used files and folders; **Unpin** removes a pin.
- **Settings → Faces → Delete face data** forgets every face, faceprint and name. Your photos are not touched.
- **Settings → Start over → Reset app** removes everything Bowerly stored, including the logs. You can choose to keep downloaded AI models. Uninstalling Bowerly and deleting the app data and logs folders does the same.

Deleting history never touches your actual files. They stay where they are.

## Children

Bowerly collects no personal data from anyone, including children.

## Changes

If this policy changes, the new version ships with the app and is shown on this page.

## Contact

Bowerly is developed by {{publisher}}.{{#repoUrl}} It is open source: anyone can read its [source code]({{repoUrl}}) and check what it does with your files.{{/repoUrl}}{{#issuesUrl}} Questions? Open an issue on the project's [GitHub page]({{issuesUrl}}).{{/issuesUrl}}{{^issuesUrl}}{{#contactUrl}} Questions? [Contact us]({{contactUrl}}).{{/contactUrl}}{{/issuesUrl}}
