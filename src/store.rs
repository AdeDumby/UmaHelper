//! Local log of imported screenshots. Everything stays on this PC.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use image::RgbaImage;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScreenKind {
    UmaList,
    CardList,
    CareerResult,
    TeamTrials,
    PullResult,
}

impl ScreenKind {
    pub const ALL: [Self; 5] = [
        Self::UmaList,
        Self::CardList,
        Self::CareerResult,
        Self::TeamTrials,
        Self::PullResult,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::UmaList => "Uma list",
            Self::CardList => "Card list",
            Self::CareerResult => "Career result",
            Self::TeamTrials => "Team Trials composition",
            Self::PullResult => "Pull result",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub kind: ScreenKind,
    /// File name inside the store's `screenshots` folder.
    pub file: String,
    /// Seconds since the Unix epoch.
    pub added: u64,
}

pub struct Store {
    dir: PathBuf,
    pub entries: Vec<Entry>,
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir.join("screenshots"))
            .with_context(|| format!("can't create {}", dir.display()))?;
        let log = dir.join("log.json");
        let entries = if log.exists() {
            // A damaged log is reported, never silently replaced.
            serde_json::from_slice(&fs::read(&log)?)
                .with_context(|| format!("can't read {}", log.display()))?
        } else {
            Vec::new()
        };
        Ok(Self {
            dir: dir.to_owned(),
            entries,
        })
    }

    pub fn add(&mut self, kind: ScreenKind, shot: &RgbaImage) -> Result<()> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
        let file = format!("{}.png", now.as_nanos());
        shot.save(self.dir.join("screenshots").join(&file))?;
        self.entries.push(Entry {
            kind,
            file,
            added: now.as_secs(),
        });
        // Write to a temporary file first so a crash can't truncate the log.
        let tmp = self.dir.join("log.json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(&self.entries)?)?;
        fs::rename(tmp, self.dir.join("log.json"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_survive_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path()).unwrap();
        let shot = RgbaImage::new(4, 4);
        store.add(ScreenKind::CardList, &shot).unwrap();
        store.add(ScreenKind::PullResult, &shot).unwrap();

        let reopened = Store::open(dir.path()).unwrap();
        let kinds: Vec<_> = reopened.entries.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, [ScreenKind::CardList, ScreenKind::PullResult]);
    }

    #[test]
    fn damaged_log_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("log.json"), "not json").unwrap();
        assert!(Store::open(dir.path()).is_err());
    }
}
