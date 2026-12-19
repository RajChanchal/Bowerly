# Security policy

Bowerly moves people's files and promises that nothing leaves their computer. Problems with either promise are taken seriously.

## Supported versions

Bowerly is young, so only the latest release gets security fixes.

| Version | Supported |
|---|---|
| Latest release (0.1.x) | ✅ |
| Older releases | ❌ |

## Reporting a vulnerability

**Don't report security problems in public issues, discussions or pull requests.**

Report them privately through GitHub:

1. Go to the [Security tab](https://github.com/ubedthaheem/bowerly/security) of the repository.
2. Click **Report a vulnerability** ([direct link](https://github.com/ubedthaheem/bowerly/security/advisories/new)).
3. Describe the problem, the affected version and OS, and the steps to reproduce it. A proof of concept helps.

Only the maintainer can see the report. You can discuss it there, and fixes can be prepared in a private fork before anything is published.

## What happens next

Bowerly has one maintainer, so these are goals rather than guarantees:

- an acknowledgement within **7 days**,
- a first assessment (confirmed or not, and how serious) within **14 days**,
- a fix in a new release as soon as practical, depending on severity.

Once the fix is released, a GitHub Security Advisory is published. Reporters are credited unless they ask not to be.

## What counts as a security issue

Examples that are in scope:

- **A network connection** the user didn't ask for: anything other than the user-started model download from Hugging Face. That includes ways around the Content Security Policy.
- **File safety:** overwriting, deleting or losing a user's file; moving files outside the folder the user chose; following links or path tricks (`..`, junctions, unusual Unicode) to reach other locations.
- **Undo or history problems** that restore a file over another file, or destroy data.
- **Model downloads** accepted without matching their SHA-256 checksum, or downloaded from a host other than Hugging Face.
- **Leaking private data:** file names, paths or contents written where they shouldn't be (for example logs with path logging turned off), or sensitive files (passwords, keys) sent to the AI model.
- **Code execution** through crafted files (images, PDFs, Office documents, archives) or crafted model files.
- **The IPC layer:** the WebView reaching Rust commands or files it shouldn't.

Usually out of scope:

- problems that need an attacker who already controls the user's account or machine,
- unsigned test builds triggering macOS Gatekeeper or Windows SmartScreen warnings,
- what the AI model says about a file (a wrong category is a bug, not a vulnerability),
- vulnerabilities in dependencies with no demonstrated effect on Bowerly. Report those upstream, but tell us if Bowerly is affected.

## For the maintainer

Private reporting must be turned on once: **Settings → Code security → Private vulnerability reporting → Enable**.
