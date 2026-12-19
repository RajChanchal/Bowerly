//! Finding people in photos, fully offline.
//!
//! Two small ONNX models run in-process with `tract` (pure Rust, no extra
//! runtime): YuNet finds faces and their five landmarks, SFace turns each
//! aligned face into a 128-number "faceprint". Faceprints of the same person
//! point the same way (high cosine similarity), so people are found by
//! grouping them (`cluster`). Nothing leaves the device; the faceprints live in
//! the local database and can be deleted from Settings.

pub mod cluster;
pub mod engine;

use crate::models::{License, ModelEntry, ModelFile};

/// Folder name (under the models dir) and download id of the face models.
pub const PACK_ID: &str = "face-pack";

/// The face models, pinned to a commit so their hashes can't drift.
pub fn pack() -> ModelEntry {
    ModelEntry {
        id: PACK_ID.into(),
        name: "Face finder (YuNet + SFace)".into(),
        family: "OpenCV Zoo".into(),
        params: "-".into(),
        quant: "fp32".into(),
        tier: "lite".into(),
        speed: 5,
        accuracy: 4,
        ram_min_gb: 1,
        ram_recommended_gb: 1,
        homepage: "https://github.com/opencv/opencv_zoo".into(),
        license: License {
            id: "MIT AND Apache-2.0".into(),
            name: "YuNet: MIT; SFace: Apache License 2.0".into(),
            url: "https://huggingface.co/opencv/face_recognition_sface".into(),
        },
        files: vec![
            ModelFile {
                role: "detector".into(),
                file_name: "face_detection_yunet_2023mar.onnx".into(),
                url: "https://huggingface.co/opencv/face_detection_yunet/resolve/3cc26e7f1014a5ee5d74a42acee58bafc9d0a310/face_detection_yunet_2023mar.onnx".into(),
                sha256: "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4".into(),
                size: 232_589,
            },
            ModelFile {
                role: "recognizer".into(),
                file_name: "face_recognition_sface_2021dec.onnx".into(),
                url: "https://huggingface.co/opencv/face_recognition_sface/resolve/3d7082438a6e4551e840c9b2bb60b71e8da4b524/face_recognition_sface_2021dec.onnx".into(),
                sha256: "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79".into(),
                size: 38_696_353,
            },
        ],
    }
}
