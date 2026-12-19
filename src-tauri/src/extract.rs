//! Text extraction for document classification. Reads only the start of each
//! document (first pages / slides / sheets) and returns a short excerpt: for
//! spreadsheets just sheet names, the header row and a few sample rows.
//! Password-protected files are recognised from their headers and never
//! opened further: no password, not even an empty one, is tried.
//! The excerpt is returned in memory only; nothing here writes to disk.
//! Pure Rust; no external tools. Parsers that might panic on hostile files
//! run under `catch_unwind`.

use std::io::Read;
use std::path::Path;

/// Characters sent to the model. More costs time and rarely changes the answer.
pub const MAX_CHARS: usize = 4000;
const PDF_PAGES: u32 = 3;
const SLIDES: usize = 5;
const SHEETS: usize = 3;
/// Header row + a few sample rows per sheet.
const SHEET_ROWS: usize = 6;
/// Columns and characters per cell sent from each row.
const SHEET_COLS: usize = 20;
const CELL_CHARS: usize = 60;
/// Bytes read from plain-text formats.
const TEXT_READ_BYTES: u64 = 64 * 1024;
/// Office XML parts larger than this are cut (zip bombs, giant documents).
const XML_READ_BYTES: u64 = 8 * 1024 * 1024;
const PDF_MAX_BYTES: u64 = 200 * 1024 * 1024;
const SHEET_MAX_BYTES: u64 = 100 * 1024 * 1024;
/// Fewer meaningful characters than this = "no text" (e.g. a scanned PDF).
const MIN_TEXT_CHARS: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub enum Extracted {
    Text(String),
    /// Readable, but no usable text (scanned PDF, image-only document, empty file).
    NoText,
    /// Password-protected.
    Encrypted,
    /// Format we can't read (legacy .doc, iWork, …).
    Unsupported,
    TooLarge,
    Failed(String),
}

pub fn extract(path: &Path, ext: &str) -> Extracted {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let res = std::panic::catch_unwind(|| match ext {
        "txt" | "text" | "md" | "markdown" | "csv" | "tsv" => read_text(path).map(|t| finish(&t)),
        "rtf" => read_text(path).map(|t| finish(&rtf_to_text(&t))),
        // Password-protected OOXML is an OLE container, not a zip.
        "docx" | "pptx" | "xlsx" | "xlsm" | "xlsb" if is_ole(path) => Ok(Extracted::Encrypted),
        "odt" | "odp" | "ods" if odf_encrypted(path) => Ok(Extracted::Encrypted),
        "pdf" if pdf_encrypted(path) => Ok(Extracted::Encrypted),
        "docx" => office(
            path,
            &["word/document.xml"],
            Some(&["w:t"]),
            &["w:p", "w:br", "w:tab"],
        ),
        "pptx" => pptx(path),
        "odt" | "odp" => office(
            path,
            &["content.xml"],
            None,
            &["text:p", "text:h", "text:line-break", "text:tab"],
        ),
        "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" => sheets(path),
        "pdf" if size > PDF_MAX_BYTES => Ok(Extracted::TooLarge),
        "pdf" => pdf(path),
        _ => Ok(Extracted::Unsupported),
    });
    match res {
        Ok(Ok(e)) => e,
        Ok(Err(e)) => Extracted::Failed(e),
        Err(_) => Extracted::Failed("parser panicked".into()),
    }
}

type R = Result<Extracted, String>;

/// Normalises whitespace, cuts to MAX_CHARS, and decides Text vs NoText.
pub fn finish(raw: &str) -> Extracted {
    let mut out = String::with_capacity(raw.len().min(MAX_CHARS * 4));
    let mut blank_lines = 0;
    for line in raw.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            blank_lines += 1;
            if blank_lines > 1 {
                continue;
            }
        } else {
            blank_lines = 0;
        }
        out.push_str(&line);
        out.push('\n');
        if out.chars().count() > MAX_CHARS {
            break;
        }
    }
    let text: String = out.trim().chars().take(MAX_CHARS).collect();
    let meaningful = text.chars().filter(|c| c.is_alphanumeric()).count();
    if meaningful < MIN_TEXT_CHARS {
        Extracted::NoText
    } else {
        Extracted::Text(text)
    }
}

fn read_text(path: &Path) -> Result<String, String> {
    let mut buf = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(TEXT_READ_BYTES).read_to_end(&mut buf))
        .map_err(|e| e.to_string())?;
    Ok(decode(&buf))
}

/// UTF-8 / UTF-16 (BOM) / Windows-1252 fallback.
pub fn decode(buf: &[u8]) -> String {
    if let Some((enc, bom_len)) = encoding_rs::Encoding::for_bom(buf) {
        return enc
            .decode_without_bom_handling(&buf[bom_len..])
            .0
            .into_owned();
    }
    match std::str::from_utf8(buf) {
        Ok(s) => s.to_string(),
        // A read cut mid-character is still UTF-8.
        Err(e) if e.error_len().is_none() => {
            String::from_utf8_lossy(&buf[..e.valid_up_to()]).into_owned()
        }
        Err(_) => encoding_rs::WINDOWS_1252
            .decode_without_bom_handling(buf)
            .0
            .into_owned(),
    }
}

// ---------------------------------------------------------------- Office XML

fn read_zip_part(zip: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let entry = zip.by_name(name).ok()?;
    let mut buf = Vec::new();
    entry.take(XML_READ_BYTES).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<std::fs::File>, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    zip::ZipArchive::new(f).map_err(|e| e.to_string())
}

fn office(path: &Path, parts: &[&str], text_tags: Option<&[&str]>, breaks: &[&str]) -> R {
    let mut zip = match open_zip(path) {
        Ok(z) => z,
        // Password-protected OOXML is an OLE container, not a zip.
        Err(_) if is_ole(path) => return Ok(Extracted::Encrypted),
        Err(e) => return Err(e),
    };
    let mut text = String::new();
    for part in parts {
        if let Some(xml) = read_zip_part(&mut zip, part) {
            text.push_str(&xml_text(&xml, text_tags, breaks));
            text.push('\n');
        }
    }
    Ok(finish(&text))
}

fn pptx(path: &Path) -> R {
    let mut zip = match open_zip(path) {
        Ok(z) => z,
        Err(_) if is_ole(path) => return Ok(Extracted::Encrypted),
        Err(e) => return Err(e),
    };
    let mut slides: Vec<(u32, String)> = zip
        .file_names()
        .filter_map(|n| n.ok())
        .filter_map(|n| {
            let num = n
                .strip_prefix("ppt/slides/slide")?
                .strip_suffix(".xml")?
                .parse()
                .ok()?;
            Some((num, n.to_string()))
        })
        .collect();
    slides.sort();
    let mut text = String::new();
    for (_, name) in slides.into_iter().take(SLIDES) {
        if let Some(xml) = read_zip_part(&mut zip, &name) {
            text.push_str(&xml_text(&xml, Some(&["a:t"]), &["a:p", "a:br"]));
            text.push('\n');
        }
    }
    Ok(finish(&text))
}

/// ODF encryption is declared in the manifest (`manifest:encryption-data`).
fn odf_encrypted(path: &Path) -> bool {
    open_zip(path)
        .ok()
        .and_then(|mut z| read_zip_part(&mut z, "META-INF/manifest.xml"))
        .is_some_and(|m| m.contains("encryption-data"))
}

/// A PDF is encrypted when its trailer has an `/Encrypt` entry. The trailer
/// sits at the end (or, in linearized files, also near the start), so only
/// those parts are read. Such files are not opened: owner-restricted PDFs
/// that open without a password are treated the same, by design.
fn pdf_encrypted(path: &Path) -> bool {
    use std::io::{Seek, SeekFrom};
    const WINDOW: u64 = 64 * 1024;
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut has = |from: u64| {
        let mut buf = Vec::new();
        f.seek(SeekFrom::Start(from)).is_ok()
            && (&mut f).take(WINDOW).read_to_end(&mut buf).is_ok()
            && buf.windows(8).any(|w| w == b"/Encrypt")
    };
    has(len.saturating_sub(WINDOW)) || (len > WINDOW && has(0))
}

fn is_ole(path: &Path) -> bool {
    let mut sig = [0u8; 8];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut sig))
        .is_ok()
        && sig == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]
}

/// Minimal, allocation-light XML text scanner. Collects character data
/// (inside `text_tags` if given, else everywhere), adding a newline at each
/// `breaks` element. Enough for Office/ODF bodies; not a general XML parser.
pub fn xml_text(xml: &str, text_tags: Option<&[&str]>, breaks: &[&str]) -> String {
    let mut out = String::new();
    let mut depth_in_text = 0usize;
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        let chunk = &rest[..lt];
        if (text_tags.is_none() || depth_in_text > 0) && !chunk.is_empty() {
            out.push_str(&unescape(chunk));
        }
        rest = &rest[lt..];
        // Comments, CDATA, processing instructions.
        if let Some(r) = rest.strip_prefix("<!--") {
            rest = r.find("-->").map_or("", |i| &r[i + 3..]);
            continue;
        }
        if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let end = r.find("]]>").unwrap_or(r.len());
            if text_tags.is_none() || depth_in_text > 0 {
                out.push_str(&r[..end]);
            }
            rest = r.get(end + 3..).unwrap_or("");
            continue;
        }
        let Some(gt) = rest.find('>') else { break };
        let tag = &rest[1..gt];
        rest = &rest[gt + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        let closing = tag.starts_with('/');
        let self_closing = tag.ends_with('/');
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        if let Some(tags) = text_tags
            && tags.contains(&name)
            && !self_closing
        {
            if closing {
                depth_in_text = depth_in_text.saturating_sub(1);
            } else {
                depth_in_text += 1;
            }
        }
        if breaks.contains(&name) && (closing || self_closing) {
            out.push(if name.ends_with("tab") { '\t' } else { '\n' });
        }
    }
    out
}

pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let Some(semi) = rest[..rest.len().min(12)].find(';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..semi];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => ent
                .strip_prefix("#x")
                .or_else(|| ent.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------- RTF

/// Strips RTF control words and skips non-text destinations (font tables,
/// pictures, metadata). Handles `\'hh` (cp1252) and `\uN` escapes.
pub fn rtf_to_text(rtf: &str) -> String {
    const SKIP: &[&str] = &[
        "fonttbl",
        "colortbl",
        "stylesheet",
        "info",
        "pict",
        "header",
        "footer",
        "listtable",
        "listoverridetable",
        "themedata",
        "datastore",
        "xmlnstbl",
        "generator",
    ];
    let b = rtf.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    let mut depth = 0i32;
    let mut skip_until: Option<i32> = None; // skip while depth >= this
    let mut uc_skip = 0usize; // ANSI fallback chars to skip after \uN
    while i < b.len() {
        let c = b[i];
        match c {
            b'{' => {
                depth += 1;
                i += 1;
                if skip_until.is_none() {
                    // `{\*\dest …}` or a known non-text destination.
                    let after = &rtf[i..];
                    let word: String = after
                        .trim_start_matches('\\')
                        .chars()
                        .take_while(|c| c.is_ascii_alphabetic())
                        .collect();
                    if after.starts_with("\\*") || SKIP.contains(&word.as_str()) {
                        skip_until = Some(depth);
                    }
                }
            }
            b'}' => {
                if skip_until == Some(depth) {
                    skip_until = None;
                }
                depth -= 1;
                i += 1;
            }
            b'\\' => {
                i += 1;
                let Some(&n) = b.get(i) else { break };
                if n == b'\'' {
                    let hex = rtf
                        .get(i + 1..i + 3)
                        .and_then(|h| u8::from_str_radix(h, 16).ok());
                    i += 3;
                    if skip_until.is_none() {
                        if uc_skip > 0 {
                            uc_skip -= 1;
                        } else if let Some(h) = hex {
                            out.push_str(
                                &encoding_rs::WINDOWS_1252
                                    .decode_without_bom_handling(&[h])
                                    .0,
                            );
                        }
                    }
                } else if n.is_ascii_alphabetic() {
                    let start = i;
                    while i < b.len() && b[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word = &rtf[start..i];
                    let num_start = i;
                    if i < b.len() && (b[i] == b'-' || b[i].is_ascii_digit()) {
                        i += 1;
                        while i < b.len() && b[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                    let num: Option<i32> = rtf[num_start..i].parse().ok();
                    if i < b.len() && b[i] == b' ' {
                        i += 1;
                    }
                    if skip_until.is_some() {
                        continue;
                    }
                    match word {
                        "par" | "line" | "row" | "sect" | "page" => out.push('\n'),
                        "tab" | "cell" => out.push('\t'),
                        "u" => {
                            if let Some(n) = num {
                                let cp = if n < 0 { (n + 65536) as u32 } else { n as u32 };
                                if let Some(ch) = char::from_u32(cp) {
                                    out.push(ch);
                                }
                                uc_skip = 1;
                            }
                        }
                        _ => {}
                    }
                } else {
                    // Escaped symbol: \\ \{ \} or control symbol like \~
                    if skip_until.is_none() {
                        match n {
                            b'\\' | b'{' | b'}' => out.push(n as char),
                            b'~' => out.push(' '),
                            _ => {}
                        }
                    }
                    i += 1;
                }
            }
            b'\r' | b'\n' => i += 1,
            _ => {
                let ch = rtf[i..].chars().next().unwrap_or(' ');
                i += ch.len_utf8();
                if skip_until.is_none() {
                    if uc_skip > 0 {
                        uc_skip -= 1;
                    } else {
                        out.push(ch);
                    }
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------- spreadsheets

fn sheets(path: &Path) -> R {
    use calamine::{Data, Reader, open_workbook_auto_from_rs};
    if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) > SHEET_MAX_BYTES {
        return Ok(Extracted::TooLarge);
    }
    // calamine needs a cloneable reader; workbooks are read whole anyway.
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut wb = match open_workbook_auto_from_rs(std::io::Cursor::new(bytes)) {
        Ok(wb) => wb,
        Err(e) => {
            let msg = e.to_string();
            if msg.to_lowercase().contains("password") || msg.to_lowercase().contains("encrypt") {
                return Ok(Extracted::Encrypted);
            }
            return Err(msg);
        }
    };
    let names = wb.sheet_names();
    let mut text = String::new();
    for (i, name) in names.iter().enumerate().take(SHEETS) {
        let Some(Ok(range)) = wb.worksheet_range_at(i) else {
            continue;
        };
        text.push_str(&format!("[Sheet: {name}]\n"));
        for row in range.rows().take(SHEET_ROWS) {
            let cells: Vec<String> = row
                .iter()
                .filter(|c| !matches!(c, Data::Empty))
                .take(SHEET_COLS)
                .map(|c| c.to_string().chars().take(CELL_CHARS).collect())
                .collect();
            if !cells.is_empty() {
                text.push_str(&cells.join(" | "));
                text.push('\n');
            }
        }
        if text.chars().count() > MAX_CHARS {
            break;
        }
    }
    Ok(finish(&text))
}

// ---------------------------------------------------------------- PDF

fn pdf(path: &Path) -> R {
    let doc = match lopdf::Document::load(path) {
        Ok(d) => d,
        Err(e) => {
            // lopdf already tried the empty user password.
            let msg = e.to_string();
            let lower = msg.to_lowercase();
            if lower.contains("password") || lower.contains("decrypt") || lower.contains("encrypt")
            {
                return Ok(Extracted::Encrypted);
            }
            return Err(msg);
        }
    };
    let pages: Vec<u32> = doc
        .get_pages()
        .keys()
        .copied()
        .take(PDF_PAGES as usize)
        .collect();
    if pages.is_empty() {
        return Ok(Extracted::NoText);
    }
    // Per-page chunks: one broken page doesn't lose the others.
    let text: String = doc
        .extract_text_chunks(&pages)
        .into_iter()
        .filter_map(Result::ok)
        .collect::<Vec<_>>()
        .join("\n");
    Ok(finish(&text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const LOREM: &str = "Invoice number 1042. Total due: 120.00 USD. Payment terms: 30 days.";

    fn zip_with(path: &Path, files: &[(&str, &str)]) {
        let f = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        for (name, body) in files {
            z.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(body.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    fn text_of(e: Extracted) -> String {
        match e {
            Extracted::Text(t) => t,
            other => panic!("expected text, got {other:?}"),
        }
    }

    #[test]
    fn plain_text_and_encodings() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.txt");
        std::fs::write(&p, format!("  {LOREM}\n\n\n\nسنڌي متن   هتي آهي")).unwrap();
        let t = text_of(extract(&p, "txt"));
        assert!(t.starts_with("Invoice number"));
        assert!(t.contains("\n\nسنڌي متن هتي آهي"), "{t:?}");
        // UTF-16 LE with BOM
        let mut bytes = vec![0xFF, 0xFE];
        for u in LOREM.encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode(&bytes), LOREM);
        // Windows-1252
        assert_eq!(decode(b"caf\xe9 receipt"), "café receipt");
    }

    #[test]
    fn short_or_empty_is_no_text() {
        assert_eq!(finish("   \n  ab  \n"), Extracted::NoText);
        assert_eq!(finish(""), Extracted::NoText);
    }

    #[test]
    fn truncates_to_max_chars() {
        let long = "word ".repeat(5000);
        let t = text_of(finish(&long));
        assert!(t.chars().count() <= MAX_CHARS);
    }

    #[test]
    fn docx_reads_only_text_runs() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.docx");
        let xml = format!(
            r#"<?xml version="1.0"?><w:document><w:body><w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">{LOREM} </w:t></w:r><w:r><w:t>Tom &amp; Jerry &#x263A;</w:t></w:r></w:p><w:p><w:r><w:t>Line two</w:t></w:r></w:p></w:body></w:document>"#
        );
        zip_with(&p, &[("word/document.xml", &xml)]);
        let t = text_of(extract(&p, "docx"));
        assert!(t.contains("Tom & Jerry ☺"), "{t}");
        assert!(t.contains("\nLine two"), "{t}");
        assert!(!t.contains("w:"), "{t}");
    }

    #[test]
    fn pptx_slides_in_order() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.pptx");
        let s = |t: &str| format!("<p:sld><a:p><a:r><a:t>{t}</a:t></a:r></a:p></p:sld>");
        zip_with(
            &p,
            &[
                (
                    "ppt/slides/slide10.xml",
                    &s("Tenth slide about quarterly results"),
                ),
                (
                    "ppt/slides/slide2.xml",
                    &s("Second slide about the project roadmap"),
                ),
                (
                    "ppt/slides/slide1.xml",
                    &s("First slide: Annual review 2026"),
                ),
            ],
        );
        let t = text_of(extract(&p, "pptx"));
        let (a, b, c) = (
            t.find("First").unwrap(),
            t.find("Second").unwrap(),
            t.find("Tenth").unwrap(),
        );
        assert!(a < b && b < c, "{t}");
    }

    #[test]
    fn odt_collects_body_text() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.odt");
        let xml = format!(
            "<office:document-content><office:body><office:text><text:h>Lease agreement</text:h><text:p>{LOREM}</text:p></office:text></office:body></office:document-content>"
        );
        zip_with(&p, &[("content.xml", &xml)]);
        let t = text_of(extract(&p, "odt"));
        assert!(t.starts_with("Lease agreement\n"), "{t}");
    }

    #[test]
    fn rtf_strips_controls_and_tables() {
        let rtf = r"{\rtf1\ansi{\fonttbl{\f0 Times New Roman;}}{\colortbl;\red0\green0\blue0;}{\*\generator Riched20;}\f0 Rental \b agreement\b0\par Caf\'e9 \u1587?\u1606?\u1676? ok\par}";
        let t = rtf_to_text(rtf);
        assert!(t.contains("Rental agreement\n"), "{t:?}");
        assert!(t.contains("Café سنڌ ok"), "{t:?}");
        assert!(!t.contains("Times") && !t.contains("Riched"), "{t:?}");
    }

    #[test]
    fn spreadsheet_via_csv_and_unsupported() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.csv");
        std::fs::write(
            &p,
            "date,amount,description\n2026-01-01,12.50,Groceries at market\n",
        )
        .unwrap();
        assert!(text_of(extract(&p, "csv")).contains("Groceries"));
        let p = d.path().join("a.doc");
        std::fs::write(&p, b"\xD0\xCF\x11\xE0junk").unwrap();
        assert_eq!(extract(&p, "doc"), Extracted::Unsupported);
    }

    #[test]
    fn corrupt_files_fail_gracefully() {
        let d = tempfile::tempdir().unwrap();
        for ext in ["docx", "pdf", "xlsx", "pptx"] {
            let p = d.path().join(format!("bad.{ext}"));
            std::fs::write(&p, b"this is not really a document").unwrap();
            assert!(matches!(extract(&p, ext), Extracted::Failed(_)), "{ext}");
        }
    }

    #[test]
    fn password_protected_files_are_not_opened() {
        let d = tempfile::tempdir().unwrap();
        // OOXML with a password is an OLE container.
        let docx = d.path().join("locked.docx");
        std::fs::write(
            &docx,
            [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0],
        )
        .unwrap();
        assert_eq!(extract(&docx, "docx"), Extracted::Encrypted);
        assert_eq!(extract(&docx, "xlsx"), Extracted::Encrypted);
        // ODF declares encryption in its manifest.
        let odt = d.path().join("locked.odt");
        zip_with(
            &odt,
            &[
                (
                    "META-INF/manifest.xml",
                    "<manifest:file-entry><manifest:encryption-data/></manifest:file-entry>",
                ),
                ("content.xml", "binary"),
            ],
        );
        assert_eq!(extract(&odt, "odt"), Extracted::Encrypted);
        // A PDF trailer with /Encrypt is never handed to the parser.
        let pdf = d.path().join("locked.pdf");
        std::fs::write(
            &pdf,
            "%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R /Encrypt 5 0 R >>\n%%EOF",
        )
        .unwrap();
        assert_eq!(extract(&pdf, "pdf"), Extracted::Encrypted);
    }

    #[test]
    fn spreadsheets_send_headers_and_a_few_rows() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("big.xlsx");
        let cell = |r: usize, c: &str, v: &str| {
            format!("<c r=\"{c}{r}\" t=\"inlineStr\"><is><t>{v}</t></is></c>")
        };
        let mut rows = String::new();
        for r in 1..=100 {
            let (a, b) = if r == 1 {
                ("Name".to_string(), "Notes".to_string())
            } else {
                (format!("person{r}"), "y".repeat(500))
            };
            rows.push_str(&format!(
                "<row r=\"{r}\">{}{}</row>",
                cell(r, "A", &a),
                cell(r, "B", &b)
            ));
        }
        let sheet = format!(
            "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>{rows}</sheetData></worksheet>"
        );
        zip_with(
            &p,
            &[
                (
                    "[Content_Types].xml",
                    "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/></Types>",
                ),
                (
                    "_rels/.rels",
                    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>",
                ),
                (
                    "xl/workbook.xml",
                    "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"People\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
                ),
                (
                    "xl/_rels/workbook.xml.rels",
                    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>",
                ),
                ("xl/worksheets/sheet1.xml", &sheet),
            ],
        );
        let text = text_of(extract(&p, "xlsx"));
        assert!(
            text.starts_with("[Sheet: People]\nName | Notes\nperson2 | "),
            "{text}"
        );
        assert_eq!(
            text.lines().count(),
            1 + SHEET_ROWS,
            "sheet name + header + samples"
        );
        assert!(!text.contains("person7"), "only a few sample rows");
        assert!(
            text.lines()
                .all(|l| l.chars().count() <= 2 * CELL_CHARS + 20),
            "cells are cut"
        );
    }

    #[test]
    fn pdf_text_and_scanned() {
        use lopdf::content::{Content, Operation};
        use lopdf::{Document, Object, Stream, dictionary};
        let make = |text: Option<&str>, path: &Path| {
            let mut doc = Document::with_version("1.5");
            let pages_id = doc.new_object_id();
            let font_id = doc.add_object(
                dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
            );
            let resources_id =
                doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font_id } });
            let ops = match text {
                Some(t) => vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 12.into()]),
                    Operation::new("Td", vec![50.into(), 700.into()]),
                    Operation::new("Tj", vec![Object::string_literal(t)]),
                    Operation::new("ET", vec![]),
                ],
                None => vec![],
            };
            let content = Content { operations: ops };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let page_id = doc.add_object(
                dictionary! { "Type" => "Page", "Parent" => pages_id, "Contents" => content_id },
            );
            doc.objects.insert(
                pages_id,
                Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1, "Resources" => resources_id, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()] }),
            );
            let catalog_id =
                doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
            doc.trailer.set("Root", catalog_id);
            doc.save(path).unwrap();
        };
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("invoice.pdf");
        make(Some(LOREM), &p);
        assert!(text_of(extract(&p, "pdf")).contains("Total due"));
        let p = d.path().join("scan.pdf");
        make(None, &p);
        assert_eq!(extract(&p, "pdf"), Extracted::NoText);
    }
}
