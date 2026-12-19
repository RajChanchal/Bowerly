//! Groups faceprints into people, one face at a time.
//!
//! Each person keeps the running sum of their faceprints; a new face joins
//! the person whose average it is most similar to, if that is close enough,
//! else it starts a new person. Merging two people adds their sums.

/// Cosine similarity needed to join a person. Measured on SFace: the same
/// person scores ~0.5–0.95, different people rarely above ~0.4.
pub const MATCH: f32 = 0.45;

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub id: i64,
    /// Sum of the person's (unit-length) faceprints.
    pub sum: Vec<f32>,
    pub count: u32,
}

impl Person {
    /// Cosine similarity of `print` (unit length) to this person's average.
    pub fn similarity(&self, print: &[f32]) -> f32 {
        let n = dot(&self.sum, &self.sum).sqrt();
        if n == 0.0 {
            0.0
        } else {
            dot(&self.sum, print) / n
        }
    }

    pub fn add(&mut self, print: &[f32]) {
        if self.sum.len() != print.len() {
            self.sum = vec![0.0; print.len()];
        }
        self.sum.iter_mut().zip(print).for_each(|(s, p)| *s += p);
        self.count += 1;
    }
}

#[derive(Debug, Default)]
pub struct People {
    pub people: Vec<Person>,
}

impl People {
    /// The best matching person and the similarity, if any is above `MATCH`.
    pub fn best(&self, print: &[f32]) -> Option<(usize, f32)> {
        self.people
            .iter()
            .enumerate()
            .map(|(i, p)| (i, p.similarity(print)))
            .filter(|(_, s)| *s >= MATCH)
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// Byte encoding for the database (little-endian f32s).
pub fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn from_blob(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::engine::normalize;

    #[test]
    fn joins_the_closest_person_or_none() {
        let mut ps = People::default();
        let mut a = Person {
            id: 1,
            sum: vec![],
            count: 0,
        };
        a.add(&normalize(vec![1.0, 0.0, 0.0]));
        let mut b = Person {
            id: 2,
            sum: vec![],
            count: 0,
        };
        b.add(&normalize(vec![0.0, 1.0, 0.0]));
        ps.people = vec![a, b];
        assert_eq!(
            ps.best(&normalize(vec![0.9, 0.2, 0.1])).map(|x| x.0),
            Some(0)
        );
        assert_eq!(
            ps.best(&normalize(vec![0.1, 0.9, 0.0])).map(|x| x.0),
            Some(1)
        );
        assert!(ps.best(&normalize(vec![0.0, 0.0, 1.0])).is_none());
    }

    #[test]
    fn blobs_round_trip() {
        let v = vec![0.5, -1.25, 3.0];
        assert_eq!(from_blob(&to_blob(&v)), v);
    }
}
