/// Which way the camera looks. Session/rendering state, not part of a panel
/// or the room. Saved with the project so reopening restores the context.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum View {
    Perspective,
    Front,
    Rear,
    Top,
    Bottom,
}

/// How collisions are treated. Basic forbids overlaps and leaving the room;
/// Advanced permits both and marks the affected panels as conflicting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum CollisionMode {
    Basic,
    Advanced,
}
