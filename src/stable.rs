//! The player's own Umas: the ones they've trained, with stats, skills, tags
//! and the screenshots they were made from.

use std::{collections::BTreeMap, fs, path::Path};

use anyhow::{Context, Result};
use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::{
    sparks::{self, Parent, Spark},
    trainees::Aptitudes,
    uma_reader::Reading,
};

/// Suggested tags; any other can be typed.
pub const TAGS: [&str; 5] = [
    "Parent",
    "Team Trials",
    "Champions Meeting",
    "Race",
    "Practice",
];

pub const STATS: [&str; 5] = ["Speed", "Stamina", "Power", "Guts", "Wit"];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StableUma {
    pub id: u64,
    /// Which outfit she is, as in `Trainees`.
    pub trainee: u32,
    pub tags: Vec<String>,
    /// In the order of `STATS`.
    pub stats: [u16; 5],
    /// Missing until a details screenshot has been read.
    #[serde(default)]
    pub aptitudes: Option<Aptitudes>,
    /// Skill ids.
    pub skills: Vec<u32>,
    /// The level some skills have, by skill id; unique skills especially.
    #[serde(default)]
    pub levels: BTreeMap<u32, u8>,
    /// What she can pass on.
    #[serde(default)]
    pub sparks: Vec<Spark>,
    /// The parents she was made from, with what they passed to her.
    #[serde(default)]
    pub parents: Vec<Parent>,
    /// File names, in the stable's screenshot folder.
    pub shots: Vec<String>,
    pub note: String,
    /// The rating the game gives her, as the details window shows it.
    #[serde(default)]
    pub rating: Option<u32>,
    /// The title she carries, such as "Miss Perfect".
    #[serde(default)]
    pub epithet: String,
}

impl StableUma {
    /// Takes in what a screenshot showed: its numbers replace hers, its skills
    /// are added to the ones she has.
    pub fn apply(&mut self, reading: &Reading) {
        if let Some(stats) = reading.stats {
            self.stats = stats;
        }
        // They are read from colours, so a screen that isn't the details one
        // (every grade G) is left out.
        if let Some(a) = reading
            .aptitudes
            .filter(|a| a.groups().iter().any(|g| g.iter().any(|&v| v > 1)))
        {
            self.aptitudes = Some(a);
        }
        for block in &reading.blocks {
            if block.own {
                for spark in &block.sparks {
                    sparks::merge(&mut self.sparks, spark);
                }
            } else {
                sparks::merge_parent(&mut self.parents, block);
            }
        }
        self.levels.extend(&reading.levels);
        for &skill in &reading.skills {
            if !self.skills.contains(&skill) {
                self.skills.push(skill);
            }
        }
    }

    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t.eq_ignore_ascii_case(tag))
    }

    /// Adds the tag, or takes it off if she has it.
    pub fn toggle_tag(&mut self, tag: &str) {
        let tag = tag.trim();
        if tag.is_empty() {
            return;
        }
        if self.has_tag(tag) {
            self.tags.retain(|t| !t.eq_ignore_ascii_case(tag));
        } else {
            self.tags.push(tag.to_owned());
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stable {
    pub umas: Vec<StableUma>,
}

impl Stable {
    /// Adds her and returns her id.
    pub fn add(&mut self, trainee: u32) -> u64 {
        let id = self.umas.iter().map(|u| u.id).max().map_or(1, |m| m + 1);
        self.umas.push(StableUma {
            id,
            trainee,
            ..StableUma::default()
        });
        id
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut StableUma> {
        self.umas.iter_mut().find(|u| u.id == id)
    }

    /// Removes her, with her screenshots.
    pub fn remove(&mut self, id: u64, shots_dir: &Path) {
        if let Some(uma) = self.umas.iter().find(|u| u.id == id) {
            for shot in &uma.shots {
                let _ = fs::remove_file(shots_dir.join(shot));
            }
        }
        self.umas.retain(|u| u.id != id);
    }

    /// Saves a screenshot for her and returns its file name.
    pub fn add_shot(&mut self, id: u64, shots_dir: &Path, shot: &RgbaImage) -> Result<()> {
        fs::create_dir_all(shots_dir)?;
        let uma = self.get_mut(id).context("that Uma is gone")?;
        let mut n = uma.shots.len() + 1;
        let name = loop {
            let name = format!("{id}-{n}.png");
            if !uma.shots.contains(&name) {
                break name;
            }
            n += 1;
        };
        shot.save(shots_dir.join(&name))
            .with_context(|| format!("can't save {name}"))?;
        uma.shots.push(name);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_not_reused_and_tags_toggle() {
        let mut stable = Stable::default();
        let a = stable.add(100101);
        let b = stable.add(100201);
        stable.umas.retain(|u| u.id != a);
        assert_eq!(stable.add(100301), b + 1);
        let uma = stable.get_mut(b).unwrap();
        uma.toggle_tag("Parent");
        uma.toggle_tag("  ");
        assert!(uma.has_tag("parent"));
        uma.toggle_tag("PARENT");
        assert!(uma.tags.is_empty());
    }

    #[test]
    fn readings_add_skills_and_replace_stats() {
        let mut uma = StableUma {
            skills: vec![1, 2],
            ..StableUma::default()
        };
        let reading = Reading {
            stats: Some([1, 2, 3, 4, 5]),
            aptitudes: Some(Aptitudes {
                track: [7, 4],
                distance: [6, 7, 7, 7],
                style: [7, 3, 2, 1],
            }),
            skills: vec![2, 3],
            ..Reading::default()
        };
        uma.apply(&Reading {
            levels: BTreeMap::from([(2, 5)]),
            ..reading.clone()
        });
        assert_eq!(uma.levels[&2], 5);
        assert_eq!(
            (uma.stats, uma.skills.clone()),
            ([1, 2, 3, 4, 5], vec![1, 2, 3])
        );
        assert!(uma.aptitudes.is_some());
        // A screenshot whose numbers weren't read leaves the stats alone.
        uma.apply(&Reading {
            skills: vec![4],
            ..Reading::default()
        });
        assert_eq!((uma.stats[0], uma.skills.len()), (1, 4));
    }

    #[test]
    fn screenshots_are_kept_and_removed_with_her() {
        let dir = tempfile::tempdir().unwrap();
        let mut stable = Stable::default();
        let id = stable.add(100101);
        let shot = RgbaImage::new(4, 4);
        stable.add_shot(id, dir.path(), &shot).unwrap();
        stable.add_shot(id, dir.path(), &shot).unwrap();
        assert_eq!(
            stable.umas[0].shots,
            [format!("{id}-1.png"), format!("{id}-2.png")]
        );
        stable.remove(id, dir.path());
        assert!(stable.umas.is_empty());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
