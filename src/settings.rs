//! The player's preferences.

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::cards::{load, save};

/// How small and how large the cards in the list can be made.
pub const CARD_ZOOM: std::ops::RangeInclusive<f32> = 0.5..=1.5;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// 1 is the normal card size.
    pub card_zoom: f32,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { card_zoom: 1.0 }
    }
}

pub struct Settings {
    file: PathBuf,
    pub preferences: Preferences,
}

impl Settings {
    pub fn open(dir: &Path) -> Self {
        let file = dir.join("settings.json");
        // Preferences that can't be read are no reason not to start.
        let mut preferences: Preferences = load(&file).unwrap_or_default();
        preferences.card_zoom = preferences
            .card_zoom
            .clamp(*CARD_ZOOM.start(), *CARD_ZOOM.end());
        Self { file, preferences }
    }

    pub fn save(&self) -> Result<()> {
        save(&self.file, &self.preferences)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zoom_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = Settings::open(dir.path());
        assert_eq!(settings.preferences.card_zoom, 1.0);
        settings.preferences.card_zoom = 0.6;
        settings.save().unwrap();
        assert_eq!(Settings::open(dir.path()).preferences.card_zoom, 0.6);
    }
}
