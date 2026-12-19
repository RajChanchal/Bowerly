//! Sensitive-file pre-check: no AI involved. Files that likely hold
//! passwords, keys or wallet secrets are recognised by name, by type, or by a
//! few label patterns in the first lines of their text, and are routed by
//! rule (Sensitive folder, or left in place) without their content ever
//! reaching the model.

use std::io::Read;
use std::path::Path;

/// File types that are credential stores or key material. Never opened.
const SECRET_EXTS: &[&str] = &[
    "kdbx",
    "kdb",
    "pem",
    "key",
    "p12",
    "pfx",
    "jks",
    "keystore",
    "ppk",
    "env",
    "keychain",
    "keychain-db",
    "1pif",
    "psafe3",
    "kwallet",
    "ovpn",
    "htpasswd",
    "netrc",
];

/// Exact file names (lowercased) of well-known key files.
const SECRET_NAMES: &[&str] = &[
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    "credentials",
    "wallet.dat",
];

/// Single name words that mark a file as sensitive.
const SECRET_WORDS: &[&str] = &[
    "password",
    "passwords",
    "passwd",
    "pwd",
    "passcode",
    "passcodes",
    "credential",
    "credentials",
    "creds",
    "login",
    "logins",
    "secret",
    "secrets",
    "wallet",
    "mnemonic",
    "seedphrase",
    "privatekey",
    "apikey",
    "apikeys",
    "2fa",
    "keystore",
    "keychain",
    // Sindhi / Urdu spellings of "password".
    "پاسورڊ",
    "پاسورڈ",
];

/// Two-word phrases (adjacent name words).
const SECRET_PAIRS: &[(&str, &str)] = &[
    ("private", "key"),
    ("private", "keys"),
    ("seed", "phrase"),
    ("seed", "words"),
    ("recovery", "phrase"),
    ("recovery", "codes"),
    ("recovery", "key"),
    ("backup", "codes"),
    ("api", "key"),
    ("api", "keys"),
    ("pass", "word"),
    ("پاس", "ورڊ"),
    ("پاس", "ورڈ"),
];

/// Splits a file name into lowercase words: on punctuation, spaces, digits
/// boundaries and camelCase ("myPasswords-2024" → my, passwords, 2024).
fn words(stem: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for ch in stem.chars() {
        if !ch.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        if ch.is_uppercase() && prev_lower && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        prev_lower = ch.is_lowercase();
        cur.extend(ch.to_lowercase());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// By name and extension only (no I/O).
pub fn name_looks_sensitive(name: &str, ext: Option<&str>) -> bool {
    let lower = name.to_lowercase();
    if SECRET_NAMES.contains(&lower.as_str()) {
        return true;
    }
    let stem = match ext {
        Some(e) => &name[..name.len().saturating_sub(e.len() + 1)],
        None => name,
    };
    let w = words(stem);
    w.iter().any(|t| SECRET_WORDS.contains(&t.as_str()))
        || w.windows(2)
            .any(|p| SECRET_PAIRS.contains(&(p[0].as_str(), p[1].as_str())))
}

/// By type. `.key` is also Apple Keynote's single-file format (a zip), so a
/// `.key` file is only a key if it isn't a zip; that needs its first 4 bytes.
pub fn type_looks_sensitive(path: &Path, ext: Option<&str>) -> bool {
    match ext {
        Some("key") => !starts_with_zip_magic(path),
        Some(e) => SECRET_EXTS.contains(&e),
        None => false,
    }
}

fn starts_with_zip_magic(path: &Path) -> bool {
    let mut sig = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut sig))
        .is_ok()
        && sig == *b"PK\x03\x04"
}

/// Labels that, used as a field name ("Password: …", a "PIN" column),
/// mark the text as holding secrets.
const LABELS: &[&str] = &[
    "password",
    "passwords",
    "passwd",
    "passcode",
    "pin",
    "pin code",
    "api key",
    "api_key",
    "apikey",
    "api secret",
    "secret key",
    "client secret",
    "access key",
    "access token",
    "private key",
    "seed phrase",
    "recovery phrase",
    "پاسورڊ",
];

/// Phrases that are a strong signal anywhere in the excerpt.
const STRONG: &[&str] = &[
    "-----begin private key-----",
    "-----begin rsa private key-----",
    "-----begin openssh private key-----",
    "-----begin ec private key-----",
    "-----begin pgp private key block-----",
    "seed phrase",
    "recovery phrase",
    "mnemonic phrase",
];

/// How much of the start of the text counts as its "header".
const HEADER_LINES: usize = 8;

/// Text pre-check on an excerpt that is already in memory. Looks at the
/// header lines (document title area, spreadsheet column names) for field
/// labels, and at the whole excerpt for private-key blocks and seed phrases.
pub fn text_looks_sensitive(text: &str) -> bool {
    let lower = text.to_lowercase();
    if STRONG.iter().any(|s| lower.contains(s)) {
        return true;
    }
    lower
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(HEADER_LINES)
        .any(line_has_label)
}

/// A label counts when it is a whole field: a spreadsheet cell, or followed
/// by `:` / `=` ("Password: x"). "Password policy" does not count.
fn line_has_label(line: &str) -> bool {
    // Spreadsheet rows are joined with " | "; tabs and commas separate CSV/TSV.
    let cells = line.split(['|', '\t', ',', ';']).map(str::trim);
    for cell in cells {
        let field = cell.trim_matches(|c: char| !c.is_alphanumeric() && c != ' ' && c != '_');
        if LABELS.contains(&field) {
            return true;
        }
        if let Some((key, _)) = cell.split_once([':', '=']) {
            let key = key
                .trim()
                .trim_start_matches(|c: char| !c.is_alphanumeric());
            if LABELS.contains(&key) || LABELS.iter().any(|l| key.ends_with(&format!(" {l}"))) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for n in [
            "passwords.xlsx",
            "My Passwords 2024.docx",
            "bank-login.txt",
            "github_credentials.csv",
            "seed phrase.txt",
            "Wallet backup.pdf",
            "id_rsa",
            "Private Key.txt",
            "AWS-API-Key.txt",
            "recovery-codes.pdf",
            "myPasswords.txt",
            "پاسورڊ.txt",
        ] {
            assert!(
                name_looks_sensitive(n, crate::classify::kind::extension(n).as_deref()),
                "{n}"
            );
        }
        for n in [
            "holiday.jpg",
            "Invoice 42.pdf",
            "sunflower seeds.jpg",
            "keyboard shortcuts.pdf",
            "compass.png",
            "secretary notes.docx",
            "passport scan.pdf",
        ] {
            assert!(
                !name_looks_sensitive(n, crate::classify::kind::extension(n).as_deref()),
                "{n}"
            );
        }
    }

    #[test]
    fn types() {
        let d = tempfile::tempdir().unwrap();
        let pem = d.path().join("server.key");
        std::fs::write(&pem, "-----BEGIN PRIVATE KEY-----\nabc\n").unwrap();
        let keynote = d.path().join("Talk.key");
        std::fs::write(&keynote, b"PK\x03\x04rest").unwrap();
        assert!(type_looks_sensitive(&pem, Some("key")));
        assert!(
            !type_looks_sensitive(&keynote, Some("key")),
            "Keynote is a zip"
        );
        assert!(type_looks_sensitive(Path::new("x.kdbx"), Some("kdbx")));
        assert!(type_looks_sensitive(Path::new("prod.env"), Some("env")));
        assert!(!type_looks_sensitive(Path::new("a.pdf"), Some("pdf")));
    }

    #[test]
    fn content_labels() {
        assert!(text_looks_sensitive(
            "[Sheet: Accounts]\nSite | Username | Password\nmail | me | x"
        ));
        assert!(text_looks_sensitive("Bank\nPIN: 1234\n"));
        assert!(text_looks_sensitive("service,user,api key\nfoo,bar,baz"));
        assert!(text_looks_sensitive("Wi-Fi password = hunter2"));
        assert!(text_looks_sensitive(
            "notes\n\n-----BEGIN OPENSSH PRIVATE KEY-----\nb3Blbn..."
        ));
        assert!(!text_looks_sensitive(
            "Password policy\nUse long passphrases and never reuse them."
        ));
        assert!(!text_looks_sensitive(
            "Invoice 42\nTotal due: 120 USD\nThank you."
        ));
        assert!(!text_looks_sensitive("Pinned items | Count\nA | 2"));
    }

    #[test]
    fn labels_below_the_header_are_ignored() {
        let mut text = String::new();
        for i in 0..20 {
            text.push_str(&format!("Line {i} about the quarterly report.\n"));
        }
        text.push_str("Password: x\n");
        assert!(!text_looks_sensitive(&text));
    }
}
