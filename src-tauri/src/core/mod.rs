//! Pure core logic for moving files: naming rules, the planner, the
//! intent-logged mover, crash reconciliation and undo. No Tauri dependency,
//! so it is unit-tested headless and reusable on other targets.

pub mod fsops;
pub mod mover;
pub mod naming;
pub mod planner;
pub mod reconcile;
pub mod undo;
