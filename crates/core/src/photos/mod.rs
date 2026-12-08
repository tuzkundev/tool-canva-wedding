pub mod prep;
pub mod slot_assignment;
pub mod tone;
pub mod tone_assignment;

use serde::{Deserialize, Serialize};

/// Shape of a photo or an image slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    Portrait,
    Landscape,
    Square,
}
