//! English prompts, the GBNF grammar that constrains output to valid JSON
//! with one of the allowed category ids, and output parsing.

use super::{CategorySpec, InferenceError, Task, TaskKind};

/// Output is just `{"category": …, "confidence": …}`. (A free-text "reason"
/// was tried in the M3 spike: models ignore length limits, and forcing them
/// with a grammar produced garbled text. It also cost ~30 tokens per file.)
pub const MAX_OUTPUT_TOKENS: usize = 40;

pub fn validate(task: &Task) -> Result<(), InferenceError> {
    if task.categories.len() < 2 {
        return Err(InferenceError::InvalidTask(
            "need at least two categories".into(),
        ));
    }
    for c in &task.categories {
        let ok = !c.id.is_empty()
            && c.id.len() <= 64
            && c.id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !ok {
            return Err(InferenceError::InvalidTask(format!(
                "bad category id {:?}",
                c.id
            )));
        }
    }
    Ok(())
}

/// User-turn text. Image prompts get the media marker where the image goes.
pub fn user_prompt(task: &Task, input_text: Option<(&str, &str)>, media_marker: &str) -> String {
    let mut p = String::new();
    match task.kind {
        TaskKind::Image => {
            p.push_str(media_marker);
            p.push_str("\nYou are sorting a person's files. Look at this image and choose the ONE category that fits it best.\n");
        }
        TaskKind::Document => {
            p.push_str("You are sorting a person's files. Read this excerpt from a document and choose the ONE category that fits it best.\n");
        }
    }
    p.push_str("\nCategories:\n");
    for c in &task.categories {
        p.push_str(&format!("- {}: {}\n", c.id, one_line(&c.description)));
    }
    if !task.hints.is_empty() {
        p.push_str("\nHints (may be wrong):\n");
        for h in &task.hints {
            p.push_str(&format!("- {}\n", one_line(h)));
        }
    }
    if let Some((name, text)) = input_text {
        p.push_str(&format!(
            "\nFile name: {}\n<document>\n{}\n</document>\n",
            one_line(name),
            text
        ));
    }
    p.push_str("\nAnswer with JSON only: {\"category\": \"<id>\", \"confidence\": <0 to 1>}");
    p
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// GBNF: exactly one JSON object, category limited to the given ids.
pub fn grammar(categories: &[CategorySpec]) -> String {
    let alts = categories
        .iter()
        .map(|c| format!("\"\\\"{}\\\"\"", c.id))
        .collect::<Vec<_>>()
        .join(" | ");
    format!(
        r#"root ::= "{{" ws "\"category\":" ws category "," ws "\"confidence\":" ws conf ws "}}"
category ::= {alts}
conf ::= "0" ("." [0-9] [0-9]?)? | "1" (".0" "0"?)?
ws ::= [ ]?
"#
    )
}

#[derive(Debug, PartialEq)]
pub struct Parsed {
    pub category: String,
    pub confidence: f32,
}

pub fn parse(output: &str, categories: &[CategorySpec]) -> Result<Parsed, InferenceError> {
    #[derive(serde::Deserialize)]
    struct Raw {
        category: String,
        confidence: f32,
    }
    let start = output
        .find('{')
        .ok_or_else(|| InferenceError::Parse(output.into()))?;
    let end = output
        .rfind('}')
        .ok_or_else(|| InferenceError::Parse(output.into()))?;
    let raw: Raw = serde_json::from_str(&output[start..=end])
        .map_err(|e| InferenceError::Parse(format!("{e}: {output}")))?;
    if !categories.iter().any(|c| c.id == raw.category) {
        return Err(InferenceError::Parse(format!(
            "unknown category {}",
            raw.category
        )));
    }
    Ok(Parsed {
        category: raw.category,
        confidence: raw.confidence.clamp(0.0, 1.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cats() -> Vec<CategorySpec> {
        vec![
            CategorySpec {
                id: "photo".into(),
                description: "A photo of people, places or things.".into(),
            },
            CategorySpec {
                id: "screenshot_useful".into(),
                description: "Receipts, tickets, codes.".into(),
            },
        ]
    }

    #[test]
    fn grammar_lists_only_given_ids() {
        let g = grammar(&cats());
        assert!(
            g.contains(r#"category ::= "\"photo\"" | "\"screenshot_useful\"""#),
            "{g}"
        );
        assert!(!g.contains("reason"));
    }

    #[test]
    fn validates_ids() {
        let mut t = Task {
            kind: TaskKind::Image,
            categories: cats(),
            hints: vec![],
        };
        assert!(validate(&t).is_ok());
        t.categories[0].id = "Bad Id\"".into();
        assert!(validate(&t).is_err());
        t.categories.truncate(1);
        assert!(validate(&t).is_err());
    }

    #[test]
    fn prompt_is_english_and_contains_marker_and_categories() {
        let t = Task {
            kind: TaskKind::Image,
            categories: cats(),
            hints: vec!["Looks like a screenshot".into()],
        };
        let p = user_prompt(&t, None, "<__media__>");
        assert!(p.starts_with("<__media__>"));
        assert!(p.contains("- photo: A photo"));
        assert!(p.contains("Hints"));
        let d = Task {
            kind: TaskKind::Document,
            categories: cats(),
            hints: vec![],
        };
        let p = user_prompt(&d, Some(("bill.pdf", "Total due: 42")), "<__media__>");
        assert!(!p.contains("<__media__>"));
        assert!(p.contains("File name: bill.pdf"));
    }

    #[test]
    fn parses_output() {
        let p = parse(r#"{"category": "photo", "confidence": 0.82}"#, &cats()).unwrap();
        assert_eq!(
            p,
            Parsed {
                category: "photo".into(),
                confidence: 0.82
            }
        );
        assert!(parse(r#"{"category": "nope", "confidence": 1}"#, &cats()).is_err());
        assert!(parse("garbage", &cats()).is_err());
    }
}
