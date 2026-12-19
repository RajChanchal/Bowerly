//! Self-test: classify a bundled receipt screenshot with the real model.

use super::{
    CategorySpec, Classification, EngineHandle, InferenceError, Input, Task, TaskKind,
    prepare_image,
};

const SAMPLE_PNG: &[u8] = include_bytes!("../../resources/selftest/receipt-screenshot.png");
pub const EXPECTED: &str = "screenshot_useful";

pub fn image_task() -> Task {
    let c = |id: &str, d: &str| CategorySpec {
        id: id.into(),
        description: d.into(),
    };
    Task {
        kind: TaskKind::Image,
        categories: vec![
            c(
                "photo",
                "A photograph of people, places, animals, food, objects or events taken with a camera.",
            ),
            c(
                "screenshot_useful",
                "A screenshot with information worth keeping: receipts, tickets, order confirmations, important chats, codes, notes, documents, maps or instructions.",
            ),
            c(
                "screenshot_junk",
                "A screenshot with nothing worth keeping: accidental captures, home screens, app or website interfaces, memes, feeds or games.",
            ),
        ],
        hints: vec![],
    }
}

pub async fn run(engine: &EngineHandle) -> Result<Classification, InferenceError> {
    let img =
        image::load_from_memory(SAMPLE_PNG).map_err(|e| InferenceError::Run(e.to_string()))?;
    engine
        .classify(image_task(), Input::Image(prepare_image(&img)))
        .await
}

#[cfg(test)]
mod tests {
    #[test]
    fn sample_image_decodes() {
        let img = image::load_from_memory(super::SAMPLE_PNG).unwrap();
        assert!(
            img.width() > 0 && img.height() > img.width(),
            "portrait phone screenshot"
        );
    }
}
