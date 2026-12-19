//! Face detection (YuNet), alignment, and faceprints (SFace).

use image::{RgbImage, imageops};
use std::path::Path;
use tract_onnx::prelude::*;

/// YuNet's input edge. Photos are letterboxed into this square.
const DET: usize = 640;
/// Detections below this score are dropped (also filters most animals/statues).
const MIN_SCORE: f32 = 0.7;
const NMS_IOU: f32 = 0.3;
/// Faces narrower than this (in the analysed image) give unreliable faceprints.
pub const MIN_FACE_PX: f32 = 48.0;

/// ArcFace's reference landmarks in a 112×112 crop: eyes, nose, mouth corners.
const REF: [[f32; 2]; 5] = [
    [38.2946, 51.6963],
    [73.5318, 51.5014],
    [56.0252, 71.7366],
    [41.5493, 92.3655],
    [70.7299, 92.2041],
];

#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    /// x, y, width, height in the analysed image's pixels.
    pub bbox: [f32; 4],
    pub landmarks: [[f32; 2]; 5],
    pub score: f32,
}

type Plan = Arc<TypedRunnableModel>;

pub struct Engine {
    det: Plan,
    rec: Plan,
}

impl Engine {
    pub fn load(detector: &Path, recognizer: &Path) -> TractResult<Self> {
        let det = tract_onnx::onnx()
            .model_for_path(detector)?
            .with_input_fact(0, f32::fact([1, 3, DET, DET]).into())?
            .into_optimized()?
            .into_runnable()?;
        let rec = tract_onnx::onnx()
            .model_for_path(recognizer)?
            .with_input_fact(0, f32::fact([1, 3, 112, 112]).into())?
            .into_optimized()?
            .into_runnable()?;
        Ok(Self { det, rec })
    }

    /// Faces in `img`, best first, overlapping duplicates removed.
    pub fn detect(&self, img: &RgbImage) -> TractResult<Vec<Face>> {
        let scale = DET as f32 / img.width().max(img.height()).max(1) as f32;
        let (w, h) = (
            ((img.width() as f32 * scale) as u32).max(1),
            ((img.height() as f32 * scale) as u32).max(1),
        );
        let small = imageops::resize(img, w, h, imageops::FilterType::Triangle);
        let mut input = tract_ndarray::Array4::<f32>::zeros((1, 3, DET, DET));
        for (x, y, p) in small.enumerate_pixels() {
            // BGR, 0–255, top-left aligned.
            let (x, y) = (x as usize, y as usize);
            input[[0, 0, y, x]] = p[2] as f32;
            input[[0, 1, y, x]] = p[1] as f32;
            input[[0, 2, y, x]] = p[0] as f32;
        }
        let out = self.det.run(tvec!(Tensor::from(input).into()))?;
        // Outputs: cls_8/16/32, obj_8/16/32, bbox_8/16/32, kps_8/16/32.
        let mut found = vec![];
        for (k, stride) in [8usize, 16, 32].into_iter().enumerate() {
            let cls = out[k].to_plain_array_view::<f32>()?;
            let obj = out[3 + k].to_plain_array_view::<f32>()?;
            let bb = out[6 + k].to_plain_array_view::<f32>()?;
            let kp = out[9 + k].to_plain_array_view::<f32>()?;
            let (Some(cls), Some(obj), Some(bb), Some(kp)) =
                (cls.as_slice(), obj.as_slice(), bb.as_slice(), kp.as_slice())
            else {
                continue;
            };
            let cols = DET / stride;
            let s = stride as f32;
            for i in 0..cls.len().min(obj.len()) {
                let score = (cls[i].clamp(0.0, 1.0) * obj[i].clamp(0.0, 1.0)).sqrt();
                if score < MIN_SCORE {
                    continue;
                }
                let (r, c) = ((i / cols) as f32, (i % cols) as f32);
                let cx = (c + bb[i * 4]) * s;
                let cy = (r + bb[i * 4 + 1]) * s;
                let bw = bb[i * 4 + 2].exp() * s;
                let bh = bb[i * 4 + 3].exp() * s;
                let mut landmarks = [[0f32; 2]; 5];
                for (n, l) in landmarks.iter_mut().enumerate() {
                    *l = [
                        (kp[i * 10 + 2 * n] + c) * s / scale,
                        (kp[i * 10 + 2 * n + 1] + r) * s / scale,
                    ];
                }
                found.push(Face {
                    bbox: [
                        (cx - bw / 2.0) / scale,
                        (cy - bh / 2.0) / scale,
                        bw / scale,
                        bh / scale,
                    ],
                    landmarks,
                    score,
                });
            }
        }
        Ok(nms(found))
    }

    /// The unit-length 128-number faceprint of one detected face.
    pub fn faceprint(&self, img: &RgbImage, face: &Face) -> TractResult<Vec<f32>> {
        let crop = align(img, &face.landmarks);
        let input = tract_ndarray::Array4::from_shape_fn((1, 3, 112, 112), |(_, c, y, x)| {
            crop.get_pixel(x as u32, y as u32)[c] as f32
        });
        let out = self.rec.run(tvec!(Tensor::from(input).into()))?;
        let v: Vec<f32> = out[0]
            .to_plain_array_view::<f32>()?
            .iter()
            .copied()
            .collect();
        Ok(normalize(v))
    }
}

pub fn normalize(mut v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
    v
}

pub fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let x1 = a[0].max(b[0]);
    let y1 = a[1].max(b[1]);
    let x2 = (a[0] + a[2]).min(b[0] + b[2]);
    let y2 = (a[1] + a[3]).min(b[1] + b[3]);
    let inter = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    let union = a[2] * a[3] + b[2] * b[3] - inter;
    if union <= 0.0 { 0.0 } else { inter / union }
}

/// Keeps the best of each group of overlapping boxes.
pub fn nms(mut faces: Vec<Face>) -> Vec<Face> {
    faces.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut keep: Vec<Face> = vec![];
    for f in faces {
        if keep.iter().all(|k| iou(&k.bbox, &f.bbox) < NMS_IOU) {
            keep.push(f);
        }
    }
    keep
}

/// Similarity transform (rotation + uniform scale + shift) that best maps
/// `src` onto `dst` (least squares). Returns (a, b, tx, ty) for
/// `dst = [a -b; b a]·src + t`.
pub fn similarity(src: &[[f32; 2]; 5], dst: &[[f32; 2]; 5]) -> (f32, f32, f32, f32) {
    let mean = |p: &[[f32; 2]; 5]| {
        let (x, y) = p.iter().fold((0.0, 0.0), |(x, y), q| (x + q[0], y + q[1]));
        (x / 5.0, y / 5.0)
    };
    let (sx, sy) = mean(src);
    let (dx, dy) = mean(dst);
    let (mut a, mut b, mut n) = (0f32, 0f32, 0f32);
    for (s, d) in src.iter().zip(dst) {
        let (x, y) = (s[0] - sx, s[1] - sy);
        let (u, v) = (d[0] - dx, d[1] - dy);
        a += x * u + y * v;
        b += x * v - y * u;
        n += x * x + y * y;
    }
    if n == 0.0 {
        return (1.0, 0.0, dx - sx, dy - sy);
    }
    let (a, b) = (a / n, b / n);
    (a, b, dx - (a * sx - b * sy), dy - (b * sx + a * sy))
}

/// The face, rotated upright and scaled to SFace's 112×112 template.
pub fn align(img: &RgbImage, landmarks: &[[f32; 2]; 5]) -> RgbImage {
    let (a, b, tx, ty) = similarity(landmarks, &REF);
    let det = a * a + b * b;
    let (ia, ib) = (a / det, -b / det);
    let mut out = RgbImage::new(112, 112);
    for y in 0..112u32 {
        for x in 0..112u32 {
            let (u, v) = (x as f32 - tx, y as f32 - ty);
            if let Some(p) = sample(img, ia * u - ib * v, ib * u + ia * v) {
                out.put_pixel(x, y, p);
            }
        }
    }
    out
}

/// Bilinear sample; `None` outside the image (left black).
fn sample(img: &RgbImage, x: f32, y: f32) -> Option<image::Rgb<u8>> {
    if x < 0.0 || y < 0.0 || x >= (img.width() - 1) as f32 || y >= (img.height() - 1) as f32 {
        return None;
    }
    let (x0, y0) = (x as u32, y as u32);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let mut o = [0u8; 3];
    for (c, v) in o.iter_mut().enumerate() {
        let g = |xx, yy| img.get_pixel(xx, yy)[c] as f32;
        *v = (g(x0, y0) * (1.0 - fx) * (1.0 - fy)
            + g(x0 + 1, y0) * fx * (1.0 - fy)
            + g(x0, y0 + 1) * (1.0 - fx) * fy
            + g(x0 + 1, y0 + 1) * fx * fy)
            .round() as u8;
    }
    Some(image::Rgb(o))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(x: f32, score: f32) -> Face {
        Face {
            bbox: [x, 0.0, 10.0, 10.0],
            landmarks: [[0.0; 2]; 5],
            score,
        }
    }

    #[test]
    fn nms_keeps_the_best_of_overlapping_boxes() {
        let kept = nms(vec![face(0.0, 0.8), face(1.0, 0.9), face(50.0, 0.75)]);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].score, 0.9);
    }

    #[test]
    fn similarity_recovers_a_known_transform() {
        // dst = 2·rot(90°)·src + (5, 7)
        let src = [[1.0, 0.0], [0.0, 1.0], [2.0, 3.0], [4.0, 1.0], [3.0, 3.0]];
        let dst = src.map(|[x, y]| [-2.0 * y + 5.0, 2.0 * x + 7.0]);
        let (a, b, tx, ty) = similarity(&src, &dst);
        assert!((a - 0.0).abs() < 1e-4 && (b - 2.0).abs() < 1e-4);
        assert!((tx - 5.0).abs() < 1e-3 && (ty - 7.0).abs() < 1e-3);
    }

    /// Runs the real models when BOWERLY_FACE_MODELS points at a folder with them.
    #[test]
    #[ignore = "needs the face models on disk"]
    fn finds_and_matches_a_face() {
        let dir = std::path::PathBuf::from(std::env::var("BOWERLY_FACE_MODELS").unwrap());
        let e = Engine::load(&dir.join("yunet.onnx"), &dir.join("sface.onnx")).unwrap();
        let img = image::open(dir.join("selfie.jpg")).unwrap().to_rgb8();
        let faces = e.detect(&img).unwrap();
        assert!(!faces.is_empty());
        let a = e.faceprint(&img, &faces[0]).unwrap();
        let flipped = imageops::flip_horizontal(&img);
        // The same person in the mirrored photo: the face whose centre mirrors faces[0]'s.
        let cx = img.width() as f32 - (faces[0].bbox[0] + faces[0].bbox[2] / 2.0);
        let fb = e.detect(&flipped).unwrap();
        let twin = fb
            .iter()
            .min_by(|a, b| {
                let d = |f: &Face| {
                    (f.bbox[0] + f.bbox[2] / 2.0 - cx).abs() + (f.bbox[1] - faces[0].bbox[1]).abs()
                };
                d(a).total_cmp(&d(b))
            })
            .unwrap();
        let b = e.faceprint(&flipped, twin).unwrap();
        let other = e.faceprint(&img, &faces[faces.len() / 2]).unwrap();
        let diff: f32 = a.iter().zip(&other).map(|(x, y)| x * y).sum();
        assert!(diff < 0.45, "different people shouldn't match, got {diff}");
        let sim: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
        assert!(sim > 0.5, "same face mirrored should match, got {sim}");
    }
}
