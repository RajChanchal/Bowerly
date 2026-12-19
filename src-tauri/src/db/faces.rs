//! Faces, the photos they were found in, and the people they belong to.

use super::{Db, DbError};
use crate::faces::cluster::{People, Person, from_blob, to_blob};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::collections::BTreeMap;

/// A photo as analysed.
pub struct FileRow<'a> {
    pub path: &'a str,
    pub name: &'a str,
    pub size: u64,
    pub mtime_ms: Option<i64>,
    /// Size of the image the boxes refer to.
    pub width: u32,
    pub height: u32,
}

pub struct NewFace {
    pub bbox: [f32; 4],
    pub score: f32,
    pub print: Vec<f32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonView {
    pub id: i64,
    pub name: Option<String>,
    /// The person's largest face in this folder (for the avatar).
    pub cover_face_id: i64,
    /// Photos in this folder they appear in.
    pub paths: Vec<String>,
}

/// Per person while gathering: name, (widest face width, its id), photo paths.
type Gathered = (Option<String>, (f32, i64), Vec<String>);

pub struct FaceBox {
    pub path: String,
    pub bbox: [f32; 4],
    pub width: u32,
    pub height: u32,
}

impl Db {
    /// True if `path` was analysed and hasn't changed since.
    pub fn face_file_fresh(
        &self,
        path: &str,
        size: u64,
        mtime_ms: Option<i64>,
    ) -> Result<bool, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT 1 FROM face_files WHERE path = ?1 AND size = ?2 AND mtime_ms IS ?3",
                params![path, size as i64, mtime_ms],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// Analysed photos with this name, size and time (a moved file's old paths).
    pub fn face_file_twins(
        &self,
        name: &str,
        size: u64,
        mtime_ms: Option<i64>,
    ) -> Result<Vec<String>, DbError> {
        let c = self.conn();
        let mut st = c.prepare(
            "SELECT path FROM face_files WHERE size = ?1 AND mtime_ms IS ?2 AND name = ?3",
        )?;
        let rows = st
            .query_map(params![size as i64, mtime_ms, name], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(rows)
    }

    /// Points a moved photo's faces at its new path.
    pub fn relink_face_file(&self, from: &str, to: &str) -> Result<(), DbError> {
        let c = self.conn();
        c.execute("DELETE FROM face_files WHERE path = ?1", [to])?;
        c.execute(
            "UPDATE face_files SET path = ?2 WHERE path = ?1",
            [from, to],
        )?;
        Ok(())
    }

    pub fn load_people(&self) -> Result<People, DbError> {
        let c = self.conn();
        let mut st = c.prepare("SELECT id, centroid, face_count FROM people")?;
        let people = st
            .query_map([], |r| {
                Ok(Person {
                    id: r.get(0)?,
                    sum: from_blob(&r.get::<_, Vec<u8>>(1)?),
                    count: r.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(People { people })
    }

    /// Stores one analysed photo and its faces, assigning each face to the
    /// closest person (or a new one). `people` is updated to match.
    pub fn record_faces(
        &self,
        file: &FileRow<'_>,
        faces: &[NewFace],
        people: &mut People,
    ) -> Result<(), DbError> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        tx.execute("DELETE FROM face_files WHERE path = ?1", [file.path])?;
        tx.execute(
            "INSERT INTO face_files (path, name, size, mtime_ms, width, height, face_count)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                file.path,
                file.name,
                file.size as i64,
                file.mtime_ms,
                file.width,
                file.height,
                faces.len() as i64
            ],
        )?;
        let mut touched = vec![];
        for f in faces {
            let idx = match people.best(&f.print) {
                Some((i, _)) => i,
                None => {
                    tx.execute(
                        "INSERT INTO people (centroid) VALUES (?1)",
                        [to_blob(&f.print)],
                    )?;
                    people.people.push(Person {
                        id: tx.last_insert_rowid(),
                        sum: vec![],
                        count: 0,
                    });
                    people.people.len() - 1
                }
            };
            people.people[idx].add(&f.print);
            touched.push(idx);
            tx.execute(
                "INSERT INTO faces (path, x, y, w, h, score, embedding, person_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    file.path,
                    f.bbox[0],
                    f.bbox[1],
                    f.bbox[2],
                    f.bbox[3],
                    f.score,
                    to_blob(&f.print),
                    people.people[idx].id
                ],
            )?;
        }
        touched.sort_unstable();
        touched.dedup();
        for i in touched {
            let p = &people.people[i];
            tx.execute(
                "UPDATE people SET centroid = ?2, face_count = ?3 WHERE id = ?1",
                params![p.id, to_blob(&p.sum), p.count],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// People who appear in photos under `folder`, most photos first.
    pub fn people_in(&self, folder: &str) -> Result<Vec<PersonView>, DbError> {
        let prefix = format!(
            "{}{}",
            folder.trim_end_matches(std::path::MAIN_SEPARATOR),
            std::path::MAIN_SEPARATOR
        );
        let c = self.conn();
        let mut st = c.prepare(
            "SELECT f.person_id, p.name, f.path, f.id, f.w FROM faces f
             JOIN people p ON p.id = f.person_id
             WHERE substr(f.path, 1, length(?1)) = ?1
             ORDER BY f.path",
        )?;
        let mut by: BTreeMap<i64, Gathered> = BTreeMap::new();
        let rows = st.query_map([&prefix], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, f64>(4)? as f32,
            ))
        })?;
        for row in rows {
            let (pid, name, path, fid, w) = row?;
            let e = by.entry(pid).or_insert((name, (0.0, fid), vec![]));
            if w > e.1.0 {
                e.1 = (w, fid);
            }
            // Rows come sorted by path, so a repeat is always the last one.
            if e.2.last() != Some(&path) {
                e.2.push(path);
            }
        }
        let mut out: Vec<PersonView> = by
            .into_iter()
            .map(|(id, (name, (_, cover), paths))| PersonView {
                id,
                name,
                cover_face_id: cover,
                paths,
            })
            .collect();
        out.sort_by(|a, b| {
            b.name
                .is_some()
                .cmp(&a.name.is_some())
                .then(b.paths.len().cmp(&a.paths.len()))
        });
        Ok(out)
    }

    pub fn face_box(&self, face_id: i64) -> Result<Option<FaceBox>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT f.path, f.x, f.y, f.w, f.h, ff.width, ff.height
                 FROM faces f JOIN face_files ff ON ff.path = f.path WHERE f.id = ?1",
                [face_id],
                |r| {
                    Ok(FaceBox {
                        path: r.get(0)?,
                        bbox: [
                            r.get::<_, f64>(1)? as f32,
                            r.get::<_, f64>(2)? as f32,
                            r.get::<_, f64>(3)? as f32,
                            r.get::<_, f64>(4)? as f32,
                        ],
                        width: r.get(5)?,
                        height: r.get(6)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn rename_person(&self, id: i64, name: Option<&str>) -> Result<bool, DbError> {
        Ok(self.conn().execute(
            "UPDATE people SET name = ?2 WHERE id = ?1",
            params![id, name],
        )? > 0)
    }

    /// Moves every face of `from` to `into` and removes `from`.
    pub fn merge_people(&self, into: i64, from: i64) -> Result<(), DbError> {
        if into == from {
            return Ok(());
        }
        let mut c = self.conn();
        let tx = c.transaction()?;
        let get = |id: i64| {
            tx.query_row(
                "SELECT centroid, face_count, name FROM people WHERE id = ?1",
                [id],
                |r| {
                    Ok((
                        from_blob(&r.get::<_, Vec<u8>>(0)?),
                        r.get::<_, u32>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                },
            )
        };
        let (a, an, aname) = get(into)?;
        let (b, bn, bname) = get(from)?;
        let sum: Vec<f32> = if a.len() == b.len() {
            a.iter().zip(&b).map(|(x, y)| x + y).collect()
        } else {
            a
        };
        tx.execute(
            "UPDATE faces SET person_id = ?1 WHERE person_id = ?2",
            [into, from],
        )?;
        tx.execute(
            "UPDATE people SET centroid = ?2, face_count = ?3, name = ?4 WHERE id = ?1",
            params![into, to_blob(&sum), an + bn, aname.or(bname)],
        )?;
        tx.execute("DELETE FROM people WHERE id = ?1", [from])?;
        tx.commit()?;
        Ok(())
    }

    /// "Not this person": takes the person's faces in `paths` away from them
    /// (they stay unassigned, so a later scan won't put them back) and
    /// updates the person's average. A person left with no faces is removed.
    /// Returns how many faces were taken away.
    pub fn remove_from_person(&self, person: i64, paths: &[String]) -> Result<u32, DbError> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        let (mut sum, mut count) = tx.query_row(
            "SELECT centroid, face_count FROM people WHERE id = ?1",
            [person],
            |r| Ok((from_blob(&r.get::<_, Vec<u8>>(0)?), r.get::<_, u32>(1)?)),
        )?;
        let mut removed = 0u32;
        {
            let mut faces =
                tx.prepare("SELECT id, embedding FROM faces WHERE person_id = ?1 AND path = ?2")?;
            let mut clear = tx.prepare("UPDATE faces SET person_id = NULL WHERE id = ?1")?;
            for p in paths {
                let found: Vec<(i64, Vec<f32>)> = faces
                    .query_map(params![person, p], |r| {
                        Ok((r.get(0)?, from_blob(&r.get::<_, Vec<u8>>(1)?)))
                    })?
                    .collect::<Result<_, _>>()?;
                for (id, print) in found {
                    if print.len() == sum.len() {
                        sum.iter_mut().zip(&print).for_each(|(s, x)| *s -= x);
                    }
                    clear.execute([id])?;
                    count = count.saturating_sub(1);
                    removed += 1;
                }
            }
        }
        let left: u32 = tx.query_row(
            "SELECT COUNT(*) FROM faces WHERE person_id = ?1",
            [person],
            |r| r.get(0),
        )?;
        if left == 0 {
            tx.execute("DELETE FROM people WHERE id = ?1", [person])?;
        } else {
            tx.execute(
                "UPDATE people SET centroid = ?2, face_count = ?3 WHERE id = ?1",
                params![person, to_blob(&sum), count.max(left)],
            )?;
        }
        tx.commit()?;
        Ok(removed)
    }

    /// Deletes every face, faceprint and person. Returns the photo count.
    pub fn delete_face_data(&self) -> Result<usize, DbError> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        tx.execute("DELETE FROM faces", [])?;
        tx.execute("DELETE FROM people", [])?;
        let n = tx.execute("DELETE FROM face_files", [])?;
        tx.commit()?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::engine::normalize;

    fn file(path: &str) -> FileRow<'_> {
        FileRow {
            path,
            name: path.rsplit('/').next().unwrap(),
            size: 10,
            mtime_ms: Some(1),
            width: 100,
            height: 100,
        }
    }

    fn face(v: Vec<f32>, w: f32) -> NewFace {
        NewFace {
            bbox: [0.0, 0.0, w, w],
            score: 0.9,
            print: normalize(v),
        }
    }

    #[test]
    fn groups_faces_into_people_and_merges() {
        let db = Db::open_in_memory().unwrap();
        let mut people = db.load_people().unwrap();
        db.record_faces(
            &file("/p/a.jpg"),
            &[face(vec![1.0, 0.0], 50.0), face(vec![0.0, 1.0], 60.0)],
            &mut people,
        )
        .unwrap();
        db.record_faces(
            &file("/p/b.jpg"),
            &[face(vec![0.95, 0.1], 80.0)],
            &mut people,
        )
        .unwrap();
        db.record_faces(
            &file("/elsewhere/c.jpg"),
            &[face(vec![1.0, 0.05], 90.0)],
            &mut people,
        )
        .unwrap();
        assert!(db.face_file_fresh("/p/a.jpg", 10, Some(1)).unwrap());
        assert!(!db.face_file_fresh("/p/a.jpg", 11, Some(1)).unwrap());

        let ps = db.people_in("/p").unwrap();
        assert_eq!(ps.len(), 2);
        assert_eq!(ps[0].paths, ["/p/a.jpg", "/p/b.jpg"]);
        let cover = db.face_box(ps[0].cover_face_id).unwrap().unwrap();
        assert_eq!(cover.path, "/p/b.jpg");

        db.rename_person(ps[1].id, Some("Sara")).unwrap();
        db.merge_people(ps[0].id, ps[1].id).unwrap();
        let ps = db.people_in("/p").unwrap();
        assert_eq!(ps.len(), 1);
        assert_eq!(ps[0].name.as_deref(), Some("Sara"));
        // Reloaded centroids keep matching.
        let reloaded = db.load_people().unwrap();
        assert_eq!(reloaded.people.len(), 1);
        assert_eq!(reloaded.people[0].count, 4);

        db.relink_face_file("/p/b.jpg", "/q/b.jpg").unwrap();
        assert_eq!(db.people_in("/q").unwrap().len(), 1);
        assert_eq!(db.delete_face_data().unwrap(), 3);
        assert!(db.people_in("/p").unwrap().is_empty());
    }

    #[test]
    fn not_this_person_unassigns_and_drops_empty_people() {
        let db = Db::open_in_memory().unwrap();
        let mut people = db.load_people().unwrap();
        for p in ["/p/a.jpg", "/p/b.jpg"] {
            db.record_faces(&file(p), &[face(vec![1.0, 0.0], 60.0)], &mut people)
                .unwrap();
        }
        let id = db.people_in("/p").unwrap()[0].id;
        assert_eq!(db.remove_from_person(id, &["/p/b.jpg".into()]).unwrap(), 1);
        let ps = db.people_in("/p").unwrap();
        assert_eq!(ps[0].paths, ["/p/a.jpg"]);
        assert_eq!(db.load_people().unwrap().people[0].count, 1);
        assert_eq!(db.remove_from_person(id, &["/p/a.jpg".into()]).unwrap(), 1);
        assert!(db.people_in("/p").unwrap().is_empty());
        assert!(db.load_people().unwrap().people.is_empty());
    }
}
