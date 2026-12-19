# Help

Everything Bowerly does happens on this device.{{#issuesUrl}} If your question isn't answered here, open an issue on [GitHub]({{issuesUrl}}).{{/issuesUrl}}{{^issuesUrl}}{{#contactUrl}} If your question isn't answered here, [contact us]({{contactUrl}}).{{/contactUrl}}{{/issuesUrl}}

## How sorting works

### What happens when I sort a folder?

Sorting has three steps, and nothing moves until the last one:

1. **Analyze.** Drop a folder on the **Sort** page, or click **Choose folder…**. Turn on **Include subfolders** to sort the files inside folders too.
2. **Review.** You see every file with the category Bowerly suggests. Change any category you disagree with, or pick **Leave in place** for files that should stay where they are.
3. **Move.** Bowerly creates category folders (such as “Photos” or “Invoices & Receipts”) **inside the folder you chose**, and moves each file into its folder.

Files are moved, never copied, and never leave the folder you picked.

### Analyze with AI, or Sort by file type?

- **Analyze with AI** gives the best results. A local AI model looks at each image and reads the start of each document, then picks a category. It needs a downloaded model (see **Choosing an AI model** below).
- **Sort by file type** needs no AI and is much faster, which helps with thousands of files. Images, screenshots, PDFs, documents, videos and so on each get their own folder.

### What does the AI look at?

- **Images** (JPG, PNG, HEIC, WebP, GIF…): the model looks at a small copy of the picture and decides between **Photos**, **Useful Screenshots** (receipts, tickets, chats with important information, codes, maps…) and **Junk Screenshots**.
- **Documents** (PDF, Word, Excel, PowerPoint, text, CSV…): Bowerly reads the first part of the text and picks a category such as **Invoices & Receipts**, **Contracts** or **Study & Work**.
- **Everything else** (videos, music, archives, installers, code, fonts): sorted by file type, without AI.

The model runs on your computer. Nothing is uploaded.

### Can I change the categories?

Yes, on the **Categories** page:

- **Add** your own categories, **rename** any folder, **reorder** them, or **delete** the ones you don't need. Images and documents each keep at least two categories, so the AI always has a choice.
- For **AI categories**, write a short description **in English** of what goes there (for example “Electricity, gas and water bills”). The AI reads it to decide, and English gives the best results whatever your app language.
- For **Other files**, pick the file types that go there (videos, archives…).
- **Category sets** let you keep different setups, such as one for work and one for a phone's photos. Save the current categories as a new set, switch between sets, or restore Bowerly's default categories at any time.

Changes apply to your next sort. Files already sorted stay where they are.

### What is “Needs Review”?

Files Bowerly isn't sure about go to a **Needs Review** folder instead of a wrong guess. That happens when the AI's confidence is below the level set in **Settings → Sorting → Confidence needed**, or when a file can't be read: scanned PDFs without text, or formats Bowerly can't open yet. Password-protected files are never opened; they go to the folder for their file type (for example **PDFs**). In the review step you can still give these files a category yourself.

### Which files does Bowerly leave alone?

Hidden files, system files, links and aliases, apps and libraries, files that are in use or still downloading, files you have no permission to read, and folders an earlier sort already created. Also anything on your list in **Settings → Privacy → Excluded folders and files**, and, if you chose **Skip sensitive files**, files that look like they hold passwords or keys. The review step lists them under **Skipped files**.

### What happens to files with passwords or keys?

Bowerly recognises them without the AI: by name (like "passwords" or "seed phrase"), by type (like `.kdbx`, `.pem` or `.env`), or by labels such as "Password" or "PIN" in their first lines. Their contents are never sent to the AI. They go to a **Sensitive** folder. In **Settings → Privacy** you can choose to leave them where they are instead, or choose **File names and details only** so that no file contents are read at all.

### Can I stop an analysis halfway?

Yes. **Pause** waits until you **Resume**. **Stop and review** ends the analysis, and the files analyzed so far can still be moved.

### Why is sorting the same folder again so fast?

Bowerly remembers the AI's answer for each file (by its content, so a renamed file is still recognized). To make it look at every file again, use **Settings → Storage → Remembered AI results → Clear**.

## Undo and History

### How do I undo a sort?

Right after a sort, click **Undo this sort**. Later, open **History**: **Undo last sort** at the top, **Undo** on any sort, or open a sort's **Files** and use **Undo this file** for a single file. Files go back to exactly where they were.

### What if I changed or moved a file after sorting?

Before undoing, Bowerly checks every file and asks about the ones that need a decision:

- **Changed since it was sorted:** choose **Skip** or **Restore anyway**.
- **Another file is now in its original place:** choose **Skip** or **Restore with new name** (for example “photo-01.jpg”).
- **No longer in its sorted folder** (moved or deleted): it can't be restored, and it is marked missing.

Nothing is ever overwritten.

### What happens to the folders Bowerly created?

Undo removes the category folders and “-duplicates” folders Bowerly created, but only when they end up empty. Folders that still hold anything are kept.

### What if the app closes or the power goes out during a move?

Each move is written to Bowerly's history before and after it happens, so the history always matches the disk. At the next start Bowerly checks any unfinished sort, records where each file really is, and shows the sort in History as **Interrupted**. You can undo it like any other sort.

### Can I export or delete my history?

**Settings → History → Export history** saves every sorted file, with its old and new place, as CSV or JSON. **Delete history** forgets all past sorts. Your files stay where they are, but those sorts can no longer be undone.

## Duplicate names

### When does a name conflict happen?

When the category folder already has a file with the same name, or when two files in the same sort would end up with the same name. Bowerly compares names the way your computer does: “Photo.JPG” and “photo.jpg” count as the same name. Conflicts are shown **before** anything moves.

### What are my choices?

- **Create a duplicates folder:** the file goes into a folder named after it, next to the existing file. For “photo.jpg” that is “photo-duplicates”. If that folder already has the same name, numbering is used inside it.
- **Rename with a number:** the file is moved as “photo-01.jpg”, “photo-02.jpg”…, using the first free number.
- **Skip this file:** it stays where it is.

Tick **Apply to all remaining conflicts** to use the same choice for the rest.

### What does “Identical content” mean?

Bowerly compared the two files byte by byte (by their hashes) and they are exactly the same file. “Same name, different content” means only the names match.

### Can Bowerly decide without asking?

Yes: **Settings → Sorting → When a name is already taken**. Choose **Always ask**, **Always create duplicates folder** or **Always rename with number**.

## Using the Showcase

### What is the Showcase for?

Finding files and sharing them with other apps. Show files from **A folder** (any folder, optionally with subfolders), **Sorted by Bowerly**, **Pinned** or **Recent**. Showing a folder changes nothing in it.

### How do I put a file into another app or a website?

**Drag it out.** Press on a file and drag it into a chat, an email, a website's upload area, or a Finder/Explorer window. Dragging always copies: the original file stays where it is. If several files are selected, dragging one drags them all. (On Linux, use **Copy file** instead.)

### What's the difference between Copy file and Copy path?

Open a file's menu (**⋯**) or right-click it:

- **Copy file** puts the file itself on the clipboard. Paste it into a chat, an email or a folder.
- **Copy path** copies where the file is, as text (for example “/Users/you/Pictures/photo.jpg”). With several files selected, you get one path per line.

### How do I select several files?

Tick their checkboxes, ⌘-click (Ctrl-click on Windows) to add or remove one, or Shift-click to select a range. ⌘A / Ctrl+A selects everything shown; Esc clears the selection. While files are selected, a click selects or unselects a file instead of previewing it. Then use **Copy file**, **Copy paths**, **Copy to…** or **Move to…**.

### What are Pinned and Recent?

- **Pinned:** files you pin (from the file's menu, **Pin**) stay one click away until you **Unpin** them.
- **Recent:** files you opened, copied or dragged out. Use **Remove from Recent** for one file, or **Clear recent** for all.

If a pinned or recent file was moved or deleted outside Bowerly, it is marked **Missing**.

### How does Preview work?

Click a file to preview it. Use ← and → to go to the previous or next file, and Space to select or unselect it. From the preview you can **Open** the file, **Show in folder** or **Copy path**.

### What do Copy to… and Move to… do?

They copy or move the selected files into another folder. Nothing is overwritten: if a name is taken, a number is added. Moves appear in **History** and can be undone; copies leave the originals untouched.

### How do I find photos of a person (People)?

1. Open **People** and click **Download face finder** (about 37 MB, once). After that it works offline.
2. Click **Find people**. Bowerly looks for faces in the folder's photos and groups them by person.
3. Pick a person to see only their photos.

Use **Name or merge** to give a person a name, or to merge two groups that are the same person. If a photo is in the wrong group, select it and choose **Not {name}**. Very small faces in big group photos can be missed.

Faces, faceprints and names stay on this device. **Settings → Faces → Delete face data** removes them all; your photos aren't touched.

## Choosing an AI model

### Which model should I pick?

Bowerly offers free, open models that run offline. It marks one as **Recommended** for your computer's memory and graphics.

- **Lightweight:** the smallest download and the fastest. A good choice for most computers.
- **Balanced:** more accurate, a bit slower.
- **Most accurate:** the best results, but it needs plenty of memory and is slow without a graphics chip.

The setup cards show each model's size, memory needed and license.

### How do I switch, add or delete a model?

Open **Settings → AI model**. **Download** adds a model, **Use this model** makes it the one Bowerly sorts with, and **Delete** frees its disk space. The total disk space used is shown there too.

### Can Bowerly use a model I already downloaded?

Yes, if it's one of the exact model files Bowerly offers, for example downloaded for another app or copied from another computer. In the setup, or in **Settings → AI model**, click **Use a file on this computer…** and choose the model file. Bowerly checks the file against its known checksum (this takes a few seconds), finds the matching vision file in the same folder or asks you for it, and then reads both where they are. Nothing is copied, so no extra disk space is used, and the files are never changed or moved.

The file name doesn't matter, but the contents must match exactly: a different build or quantisation of the same model is refused. If you later move or delete the file, choose it again or download the model. **Stop using** in Settings makes Bowerly forget the file, and the file itself stays where it is.

### Do I need the internet?

Only to download a model, once. Downloads come from Hugging Face, can be paused and resumed, and are checked against a known checksum before use. After that Bowerly works fully offline. On a computer without internet, use a model file copied from elsewhere (see above).

### Can I sort without any model?

Yes. Choose **Sort by file type** on the Sort page. It needs no model at all.

## Troubleshooting

### It says no AI model is set up

Open **Settings → AI model** and download a model, or click **Use this model** on one you already have. Until then, **Sort by file type** still works.

### The model won't load, or sorting is very slow

Close other large apps to free memory, or switch to a smaller model in **Settings → AI model**. If the graphics chip can't be used, Bowerly automatically falls back to the processor, which is slower. You can also lower **Files at the same time** in **Settings → Sorting**.

### The download fails or stops

Check your internet connection and free disk space, then click **Resume** or **Retry**. Downloads continue where they stopped. If the checksum doesn't match, the file is downloaded again, because a damaged model is never used.

### Bowerly won't sort a folder

To protect your computer, Bowerly refuses system folders, the home folder itself, and its own data folder. Pick one of your own folders, such as Downloads or Desktop. On macOS, the system may ask for permission to access Desktop, Documents or Downloads: click **Allow**. If you clicked “Don't Allow”, turn it back on in **System Settings → Privacy & Security → Files and Folders**.

### Some files couldn't be moved

The results list says why: the file was no longer there, it changed after it was analyzed, a file with that name appeared, or there was no permission. Close the app using the file and sort the folder again; files already sorted are left alone.

### Thumbnails are missing or wrong

Some file types show only an icon, depending on your system (for now, Windows shows pictures only for common formats such as JPG, PNG and WebP). If thumbnails look outdated, use **Settings → Storage → Thumbnails → Clear**. They are made again as you scroll.

### Dragging out doesn't work

Use **Copy file** from the file's menu, then paste where you need it. On Linux, dragging out isn't available.

### How do I start over completely?

**Settings → Start over → Reset app** removes everything Bowerly stored (settings, history, thumbnails, face data and, if you choose, downloaded models) and restarts at the setup. Your sorted files stay where they are.

### Where can I get help or report a problem?

{{#issuesUrl}}Report problems on [GitHub]({{issuesUrl}}). {{/issuesUrl}}{{^issuesUrl}}{{#contactUrl}}Report problems through [Contact / Support]({{contactUrl}}), which is also on the About page. {{/contactUrl}}{{^contactUrl}}Bowerly is developed by {{publisher}}; see the About page. {{/contactUrl}}{{/issuesUrl}}**Settings → Storage → Open folder** shows Bowerly's data folder.{{#translateUrl}} Want Bowerly in your language? See the [translation guide]({{translateUrl}}).{{/translateUrl}}
