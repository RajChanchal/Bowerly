//! The user's categories (Categories page), stored as presets: named sets of
//! categories, exactly one of them active. The active preset is what a sort
//! runs with. The built-in preset is seeded from `categories.default.json`.
//!
//! Ids are stable once made (they key the cache and the move history), so a
//! rename only changes `folder_name`. Built-in categories have no folder name
//! of their own until the user gives one: the app shows the translated name.
//! Every custom name ever saved is also kept in `category_names`, so History
//! can still name a category after it was deleted.

use super::{Db, DbError};
use crate::classify::categories::{
    Category, CategorySet, Method, NEEDS_REVIEW, SCREENSHOTS, SENSITIVE,
};
use crate::classify::kind::FileKind;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Longest folder name accepted (characters).
pub const MAX_NAME: usize = 60;
/// Longest English description accepted (characters).
pub const MAX_DESCRIPTION: usize = 400;

/// Kept even when the user tries to delete them: the sensitive-file check and
/// "Sort by file type" send files to these ids.
const SYSTEM: &[&str] = &[SENSITIVE, SCREENSHOTS];
/// Never used for a new category.
const RESERVED: &[&str] = &[NEEDS_REVIEW, "keep_in_place", "showcase"];

#[derive(Debug, thiserror::Error)]
pub enum CategoryError {
    /// A short code the UI translates, and what went wrong.
    #[error("{1}")]
    Rule(&'static str, String),
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<rusqlite::Error> for CategoryError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Db(e.into())
    }
}

fn rule(code: &'static str, msg: impl Into<String>) -> CategoryError {
    CategoryError::Rule(code, msg.into())
}

type R<T> = Result<T, CategoryError>;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CategoryRow {
    pub id: String,
    pub method: Method,
    pub description: String,
    pub kinds: Vec<FileKind>,
    /// The user's folder name; `None` = the translated name of a built-in.
    pub folder_name: Option<String>,
    /// Ships with Bowerly (has a translated name and can be restored).
    pub builtin: bool,
    /// Can be renamed but not deleted.
    pub system: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PresetRow {
    pub id: i64,
    /// Empty for the built-in preset until renamed (the UI shows "Default").
    pub name: String,
    pub builtin: bool,
    pub active: bool,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoriesState {
    pub presets: Vec<PresetRow>,
    /// The active preset's categories, in order.
    pub categories: Vec<CategoryRow>,
    /// Every custom folder name known (the active preset's win), for naming
    /// categories in History and the Showcase.
    pub names: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryInput {
    /// `None` makes a new category.
    pub id: Option<String>,
    /// Used for a new category only; an existing one keeps its method.
    pub method: Method,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub kinds: Vec<FileKind>,
    #[serde(default)]
    pub folder_name: Option<String>,
}

fn method_str(m: Method) -> &'static str {
    match m {
        Method::Vision => "vision",
        Method::Text => "text",
        Method::Rule => "rule",
    }
}

fn parse_method(s: &str) -> Method {
    match s {
        "vision" => Method::Vision,
        "text" => Method::Text,
        _ => Method::Rule,
    }
}

fn bundled_ids() -> HashSet<String> {
    CategorySet::bundled_default()
        .categories
        .into_iter()
        .map(|c| c.id)
        .collect()
}

/// Seeds the built-in preset on a new (or reset) database.
pub(super) fn ensure_seeded(conn: &mut Connection) -> Result<(), DbError> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM category_presets", [], |r| r.get(0))?;
    if n > 0 {
        return Ok(());
    }
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO category_presets (name, builtin, active) VALUES ('', 1, 1)",
        [],
    )?;
    let id = tx.last_insert_rowid();
    insert_defaults(&tx, id)?;
    tx.commit()?;
    Ok(())
}

fn insert_defaults(tx: &Transaction, preset: i64) -> Result<(), rusqlite::Error> {
    let mut st = tx.prepare(
        "INSERT INTO categories (preset_id, id, position, method, description, kinds)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (i, c) in CategorySet::bundled_default().categories.iter().enumerate() {
        st.execute(params![
            preset,
            c.id,
            i as i64,
            method_str(c.method),
            c.description,
            serde_json::to_string(&c.kinds).unwrap_or_else(|_| "[]".into()),
        ])?;
    }
    Ok(())
}

fn active_preset(conn: &Connection) -> R<i64> {
    conn.query_row(
        "SELECT id FROM category_presets WHERE active = 1",
        [],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| rule("notFound", "no active category preset"))
}

fn rows(conn: &Connection, preset: i64) -> R<Vec<CategoryRow>> {
    let bundled = bundled_ids();
    let mut st = conn.prepare(
        "SELECT id, method, description, kinds, folder_name FROM categories
         WHERE preset_id = ?1 ORDER BY position, id",
    )?;
    let list = st
        .query_map([preset], |r| {
            let id: String = r.get(0)?;
            let kinds: String = r.get(3)?;
            Ok(CategoryRow {
                builtin: bundled.contains(&id),
                system: SYSTEM.contains(&id.as_str()),
                method: parse_method(&r.get::<_, String>(1)?),
                description: r.get(2)?,
                kinds: serde_json::from_str(&kinds).unwrap_or_default(),
                folder_name: r.get(4)?,
                id,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(list)
}

fn to_set(rows: &[CategoryRow]) -> CategorySet {
    CategorySet {
        categories: rows
            .iter()
            .map(|r| Category {
                id: r.id.clone(),
                method: r.method,
                description: r.description.clone(),
                kinds: r.kinds.clone(),
            })
            .collect(),
    }
}

/// Lowercase ASCII words joined by `_` (what the prompt shows the model).
fn slug(text: &str) -> String {
    let mut out = String::new();
    for word in text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if out.len() + word.len() + 1 > 32 {
            break;
        }
        if !out.is_empty() {
            out.push('_');
        }
        out.push_str(&word.to_ascii_lowercase());
    }
    out
}

/// A new, never-used id, readable when the name or description allows.
fn new_id(conn: &Connection, folder_name: &str, description: &str) -> R<String> {
    let first_words: String = description
        .split_whitespace()
        .take(4)
        .collect::<Vec<_>>()
        .join(" ");
    let base = [slug(folder_name), slug(&first_words)]
        .into_iter()
        .find(|s| s.len() >= 3 && !s.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or_else(|| "custom".into());
    let mut taken: HashSet<String> = bundled_ids();
    taken.extend(RESERVED.iter().map(|s| s.to_string()));
    let mut st = conn.prepare("SELECT id FROM categories UNION SELECT id FROM category_names")?;
    for id in st.query_map([], |r| r.get::<_, String>(0))? {
        taken.insert(id?);
    }
    if !taken.contains(&base) {
        return Ok(base);
    }
    Ok((2..)
        .map(|n| format!("{base}_{n}"))
        .find(|id| !taken.contains(id))
        .expect("an unused suffix exists"))
}

fn clean_name(name: Option<&str>) -> Option<String> {
    name.map(|n| n.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|n| !n.is_empty())
}

/// Rules the whole set must keep after any change.
fn check(rows: &[CategoryRow]) -> R<()> {
    for m in [Method::Vision, Method::Text] {
        if rows.iter().filter(|r| r.method == m).count() < 2 {
            return Err(rule(
                "categoryNeedsTwo",
                "images and documents each need at least two AI categories",
            ));
        }
    }
    let mut names = HashSet::new();
    for r in rows {
        if let Some(n) = &r.folder_name
            && !names.insert(n.to_lowercase())
        {
            return Err(rule(
                "categoryNameTaken",
                format!("two categories are named {n}"),
            ));
        }
    }
    to_set(rows).validate().map_err(|e| rule("invalid", e))
}

fn write_rows(tx: &Transaction, preset: i64, rows: &[CategoryRow]) -> R<()> {
    check(rows)?;
    tx.execute("DELETE FROM categories WHERE preset_id = ?1", [preset])?;
    let mut ins = tx.prepare(
        "INSERT INTO categories (preset_id, id, position, method, description, kinds, folder_name)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    let mut keep = tx.prepare(
        "INSERT INTO category_names (id, name) VALUES (?1, ?2)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name",
    )?;
    for (i, r) in rows.iter().enumerate() {
        ins.execute(params![
            preset,
            r.id,
            i as i64,
            method_str(r.method),
            r.description,
            serde_json::to_string(&r.kinds).unwrap_or_else(|_| "[]".into()),
            r.folder_name,
        ])?;
        if let Some(n) = &r.folder_name {
            keep.execute(params![r.id, n])?;
        }
    }
    Ok(())
}

/// Applies `change` to the active preset's categories in one transaction.
fn edit_active<T>(
    db: &Db,
    change: impl FnOnce(&Connection, &mut Vec<CategoryRow>) -> R<T>,
) -> R<T> {
    let mut conn = db.conn();
    let tx = conn.transaction()?;
    let preset = active_preset(&tx)?;
    let mut list = rows(&tx, preset)?;
    let out = change(&tx, &mut list)?;
    write_rows(&tx, preset, &list)?;
    tx.commit()?;
    Ok(out)
}

impl Db {
    /// What a sort runs with: the active preset.
    pub fn active_categories(&self) -> R<CategorySet> {
        let conn = self.conn();
        let preset = active_preset(&conn)?;
        Ok(to_set(&rows(&conn, preset)?))
    }

    pub fn categories_state(&self) -> R<CategoriesState> {
        let conn = self.conn();
        let preset = active_preset(&conn)?;
        let categories = rows(&conn, preset)?;
        let mut st = conn.prepare(
            "SELECT p.id, p.name, p.builtin, p.active, COUNT(c.id) FROM category_presets p
             LEFT JOIN categories c ON c.preset_id = p.id
             GROUP BY p.id ORDER BY p.builtin DESC, p.name COLLATE NOCASE, p.id",
        )?;
        let presets = st
            .query_map([], |r| {
                Ok(PresetRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    builtin: r.get::<_, i64>(2)? != 0,
                    active: r.get::<_, i64>(3)? != 0,
                    count: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut names: HashMap<String, String> = HashMap::new();
        let mut st = conn.prepare("SELECT id, name FROM category_names")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (id, name) = row?;
            names.insert(id, name);
        }
        for c in &categories {
            match &c.folder_name {
                Some(n) => names.insert(c.id.clone(), n.clone()),
                // A built-in shown by its translated name again.
                None => names.remove(&c.id),
            };
        }
        Ok(CategoriesState {
            presets,
            categories,
            names,
        })
    }

    /// Adds or edits a category of the active preset; returns its id.
    pub fn save_category(&self, input: CategoryInput) -> R<String> {
        let name = clean_name(input.folder_name.as_deref());
        if name.as_ref().is_some_and(|n| n.chars().count() > MAX_NAME) {
            return Err(rule("invalid", "folder name too long"));
        }
        let description = input.description.trim().to_string();
        if description.chars().count() > MAX_DESCRIPTION {
            return Err(rule("invalid", "description too long"));
        }
        edit_active(self, |conn, list| {
            let (index, method) = match &input.id {
                Some(id) => {
                    let i = list
                        .iter()
                        .position(|r| &r.id == id)
                        .ok_or_else(|| rule("notFound", format!("no category {id}")))?;
                    (i, list[i].method)
                }
                None => {
                    if name.is_none() {
                        return Err(rule("categoryNameMissing", "a new category needs a name"));
                    }
                    let id = new_id(conn, name.as_deref().unwrap_or_default(), &description)?;
                    // New categories go to the end of their group.
                    let at = list
                        .iter()
                        .rposition(|r| r.method == input.method)
                        .map_or(list.len(), |i| i + 1);
                    list.insert(
                        at,
                        CategoryRow {
                            id,
                            method: input.method,
                            description: String::new(),
                            kinds: vec![],
                            folder_name: None,
                            builtin: false,
                            system: false,
                        },
                    );
                    (at, input.method)
                }
            };
            if !list[index].builtin && name.is_none() {
                return Err(rule("categoryNameMissing", "this category needs a name"));
            }
            if method != Method::Rule && description.is_empty() {
                return Err(rule(
                    "categoryDescriptionMissing",
                    "AI categories need a description",
                ));
            }
            if method == Method::Rule {
                let id = list[index].id.clone();
                // A kind belongs to one category: picking it here takes it from the others.
                for r in list
                    .iter_mut()
                    .filter(|r| r.method == Method::Rule && r.id != id)
                {
                    r.kinds.retain(|k| !input.kinds.contains(k));
                }
                let mut kinds = input.kinds.clone();
                kinds.sort_by_key(|k| k.as_str());
                kinds.dedup();
                if kinds.is_empty() && !list[index].builtin {
                    return Err(rule("categoryKindsMissing", "pick at least one file type"));
                }
                list[index].kinds = kinds;
            } else {
                list[index].description = description.clone();
            }
            list[index].folder_name = name.clone();
            Ok(list[index].id.clone())
        })
    }

    pub fn delete_category(&self, id: &str) -> R<()> {
        if SYSTEM.contains(&id) {
            return Err(rule("categorySystem", format!("{id} can't be deleted")));
        }
        edit_active(self, |_, list| {
            let before = list.len();
            list.retain(|r| r.id != id);
            if list.len() == before {
                return Err(rule("notFound", format!("no category {id}")));
            }
            Ok(())
        })
    }

    /// New order for one group (`method`); other groups keep their places.
    pub fn reorder_categories(&self, method: Method, ids: &[String]) -> R<()> {
        edit_active(self, |_, list| {
            let slots: Vec<usize> = (0..list.len())
                .filter(|&i| list[i].method == method)
                .collect();
            let mut group: Vec<CategoryRow> = slots.iter().map(|&i| list[i].clone()).collect();
            let wanted: HashSet<&String> = ids.iter().collect();
            if group.len() != ids.len() || !group.iter().all(|r| wanted.contains(&r.id)) {
                return Err(rule(
                    "invalid",
                    "the order must list the group's categories once",
                ));
            }
            group.sort_by_key(|r| ids.iter().position(|i| i == &r.id));
            for (slot, row) in slots.into_iter().zip(group) {
                list[slot] = row;
            }
            Ok(())
        })
    }

    /// Puts the shipped categories back in the active preset (custom ones go).
    pub fn restore_default_categories(&self) -> R<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let preset = active_preset(&tx)?;
        tx.execute("DELETE FROM categories WHERE preset_id = ?1", [preset])?;
        insert_defaults(&tx, preset)?;
        tx.commit()?;
        Ok(())
    }

    /// A new preset with a copy of the active one's categories; it becomes active.
    pub fn create_category_preset(&self, name: &str) -> R<i64> {
        let name = preset_name(name)?;
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let from = active_preset(&tx)?;
        tx.execute(
            "UPDATE category_presets SET active = 0 WHERE active = 1",
            [],
        )?;
        tx.execute(
            "INSERT INTO category_presets (name, builtin, active) VALUES (?1, 0, 1)",
            [&name],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO categories (preset_id, id, position, method, description, kinds, folder_name)
             SELECT ?1, id, position, method, description, kinds, folder_name
             FROM categories WHERE preset_id = ?2",
            params![id, from],
        )?;
        tx.commit()?;
        Ok(id)
    }

    pub fn rename_category_preset(&self, id: i64, name: &str) -> R<()> {
        let name = preset_name(name)?;
        let n = self.conn().execute(
            "UPDATE category_presets SET name = ?1 WHERE id = ?2",
            params![name, id],
        )?;
        if n == 0 {
            return Err(rule("notFound", "no such preset"));
        }
        Ok(())
    }

    pub fn activate_category_preset(&self, id: i64) -> R<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let exists: bool = tx
            .query_row("SELECT 1 FROM category_presets WHERE id = ?1", [id], |_| {
                Ok(true)
            })
            .optional()?
            .unwrap_or(false);
        if !exists {
            return Err(rule("notFound", "no such preset"));
        }
        tx.execute(
            "UPDATE category_presets SET active = 0 WHERE active = 1",
            [],
        )?;
        tx.execute("UPDATE category_presets SET active = 1 WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// Deletes a preset the user made. If it was active, the built-in one is used.
    pub fn delete_category_preset(&self, id: i64) -> R<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let builtin: Option<bool> = tx
            .query_row(
                "SELECT builtin FROM category_presets WHERE id = ?1",
                [id],
                |r| Ok(r.get::<_, i64>(0)? != 0),
            )
            .optional()?;
        match builtin {
            None => return Err(rule("notFound", "no such preset")),
            Some(true) => {
                return Err(rule(
                    "categorySystem",
                    "the built-in preset can't be deleted",
                ));
            }
            Some(false) => {}
        }
        tx.execute("DELETE FROM category_presets WHERE id = ?1", [id])?;
        let active: i64 = tx.query_row(
            "SELECT COUNT(*) FROM category_presets WHERE active = 1",
            [],
            |r| r.get(0),
        )?;
        if active == 0 {
            tx.execute(
                "UPDATE category_presets SET active = 1
                 WHERE id = (SELECT id FROM category_presets ORDER BY builtin DESC, id LIMIT 1)",
                [],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn preset_name(name: &str) -> R<String> {
    let name = clean_name(Some(name))
        .ok_or_else(|| rule("categoryNameMissing", "a preset needs a name"))?;
    if name.chars().count() > MAX_NAME {
        return Err(rule("invalid", "preset name too long"));
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Db {
        Db::open_in_memory().unwrap()
    }

    fn input(method: Method, name: &str, description: &str) -> CategoryInput {
        CategoryInput {
            id: None,
            method,
            description: description.into(),
            kinds: vec![],
            folder_name: Some(name.into()),
        }
    }

    #[test]
    fn a_new_database_uses_the_shipped_categories() {
        let db = db();
        let set = db.active_categories().unwrap();
        let bundled = CategorySet::bundled_default();
        assert_eq!(set.ai_hash(), bundled.ai_hash());
        assert_eq!(set.categories.len(), bundled.categories.len());
        let state = db.categories_state().unwrap();
        assert_eq!(state.presets.len(), 1);
        assert!(state.presets[0].builtin && state.presets[0].active);
        assert!(
            state
                .categories
                .iter()
                .all(|c| c.builtin && c.folder_name.is_none())
        );
    }

    #[test]
    fn adds_a_readable_category_that_the_ai_is_asked_about() {
        let db = db();
        let id = db
            .save_category(input(
                Method::Text,
                "Tax papers",
                "Tax returns and FBR notices.",
            ))
            .unwrap();
        assert_eq!(id, "tax_papers");
        let set = db.active_categories().unwrap();
        let task = set.task(crate::inference::TaskKind::Document, vec![]);
        assert!(task.categories.iter().any(|c| c.id == "tax_papers"));
        // It goes last among documents, before the file-type categories.
        let pos = |id: &str| set.categories.iter().position(|c| c.id == id).unwrap();
        assert!(pos("tax_papers") > pos("other_documents"));
        assert!(pos("tax_papers") < pos("images"));
        assert_ne!(set.ai_hash(), CategorySet::bundled_default().ai_hash());
        assert_eq!(
            db.categories_state().unwrap().names["tax_papers"],
            "Tax papers"
        );
    }

    #[test]
    fn sindhi_names_take_the_id_from_the_description() {
        let db = db();
        let id = db
            .save_category(input(
                Method::Vision,
                "شاديءَ جون تصويرون",
                "Wedding photos and events",
            ))
            .unwrap();
        assert_eq!(id, "wedding_photos_and_events");
        let again = db
            .save_category(input(
                Method::Vision,
                "ٻيون تصويرون",
                "Wedding photos and events, again",
            ))
            .unwrap();
        assert_eq!(again, "wedding_photos_and_events_2");
    }

    #[test]
    fn rules_are_enforced() {
        let db = db();
        let code = |r: R<String>| match r {
            Err(CategoryError::Rule(c, _)) => c,
            other => panic!("expected a rule error, got {other:?}"),
        };
        assert_eq!(
            code(db.save_category(input(Method::Text, "Receipts", ""))),
            "categoryDescriptionMissing"
        );
        assert_eq!(
            code(db.save_category(input(Method::Text, "  ", "x"))),
            "categoryNameMissing"
        );
        db.save_category(input(Method::Text, "Receipts", "Shop receipts."))
            .unwrap();
        assert_eq!(
            code(db.save_category(input(Method::Text, "receipts", "Other receipts."))),
            "categoryNameTaken"
        );
        assert_eq!(
            code(db.save_category(input(Method::Rule, "Ebooks", ""))),
            "categoryKindsMissing"
        );
        // Images need two AI categories: deleting down to one is refused.
        db.delete_category("screenshots_junk").unwrap();
        assert!(matches!(
            db.delete_category("photos"),
            Err(CategoryError::Rule("categoryNeedsTwo", _))
        ));
        assert!(matches!(
            db.delete_category(SENSITIVE),
            Err(CategoryError::Rule("categorySystem", _))
        ));
    }

    #[test]
    fn a_file_type_belongs_to_one_category() {
        let db = db();
        let mut ebooks = input(Method::Rule, "Ebooks and audio", "");
        ebooks.kinds = vec![FileKind::Audio];
        let id = db.save_category(ebooks).unwrap();
        let set = db.active_categories().unwrap();
        assert_eq!(set.rule_category(FileKind::Audio), id);
        let audio = set.categories.iter().find(|c| c.id == "audio").unwrap();
        assert!(audio.kinds.is_empty());
    }

    #[test]
    fn renaming_a_builtin_and_clearing_the_name_again() {
        let db = db();
        let mut edit = input(Method::Vision, "Camera roll", "");
        edit.id = Some("photos".into());
        edit.description = "Photos taken with a camera.".into();
        db.save_category(edit.clone()).unwrap();
        let state = db.categories_state().unwrap();
        let photos = state.categories.iter().find(|c| c.id == "photos").unwrap();
        assert_eq!(photos.folder_name.as_deref(), Some("Camera roll"));
        assert_eq!(photos.description, "Photos taken with a camera.");
        assert_eq!(state.names["photos"], "Camera roll");
        edit.folder_name = None;
        db.save_category(edit).unwrap();
        let state = db.categories_state().unwrap();
        assert!(!state.names.contains_key("photos"), "translated name again");
    }

    #[test]
    fn reorders_within_a_group_only() {
        let db = db();
        let before = db.active_categories().unwrap();
        let mut vision: Vec<String> = before
            .categories
            .iter()
            .filter(|c| c.method == Method::Vision)
            .map(|c| c.id.clone())
            .collect();
        vision.reverse();
        db.reorder_categories(Method::Vision, &vision).unwrap();
        let after = db.active_categories().unwrap();
        assert_eq!(after.categories[0].id, "screenshots_junk");
        assert_eq!(after.categories[3].id, before.categories[3].id);
        assert!(db.reorder_categories(Method::Vision, &vision[..2]).is_err());
    }

    #[test]
    fn presets_copy_switch_and_fall_back() {
        let db = db();
        let work = db.create_category_preset("  Work  ").unwrap();
        db.save_category(input(
            Method::Text,
            "Clients",
            "Client briefs and proposals.",
        ))
        .unwrap();
        assert!(
            db.active_categories()
                .unwrap()
                .categories
                .iter()
                .any(|c| c.id == "clients")
        );
        let builtin = db
            .categories_state()
            .unwrap()
            .presets
            .iter()
            .find(|p| p.builtin)
            .unwrap()
            .id;
        db.activate_category_preset(builtin).unwrap();
        assert!(
            !db.active_categories()
                .unwrap()
                .categories
                .iter()
                .any(|c| c.id == "clients")
        );
        // History can still name it.
        assert_eq!(db.categories_state().unwrap().names["clients"], "Clients");
        db.rename_category_preset(work, "Office").unwrap();
        db.activate_category_preset(work).unwrap();
        db.delete_category_preset(work).unwrap();
        let state = db.categories_state().unwrap();
        assert_eq!(state.presets.len(), 1);
        assert!(state.presets[0].active);
        assert!(matches!(
            db.delete_category_preset(builtin),
            Err(CategoryError::Rule("categorySystem", _))
        ));
    }

    #[test]
    fn restore_brings_back_the_shipped_set() {
        let db = db();
        db.delete_category("medical").unwrap();
        db.save_category(input(Method::Text, "Clients", "Client briefs."))
            .unwrap();
        db.restore_default_categories().unwrap();
        assert_eq!(
            db.active_categories().unwrap().ai_hash(),
            CategorySet::bundled_default().ai_hash()
        );
    }
}
