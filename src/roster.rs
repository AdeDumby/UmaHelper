//! The Umas seen so far. An Uma is recognised again by her portrait; names are
//! typed in once by the player.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use image::RgbImage;
use serde::{Deserialize, Serialize};

use crate::reader::{Tile, similarity};

/// Portraits at least this alike are the same Uma in the same outfit.
pub const SAME: f32 = 0.9;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Uma {
    pub id: u32,
    pub name: String,
    pub stars: u8,
    pub potential: Option<u8>,
    pub owned: bool,
}

/// One tile as confirmed by the player.
pub struct Confirmed<'a> {
    /// The Uma it was recognised as, if any.
    pub id: Option<u32>,
    pub name: String,
    pub stars: u8,
    pub potential: Option<u8>,
    pub owned: bool,
    pub portrait: &'a RgbImage,
}

pub struct Roster {
    dir: PathBuf,
    pub umas: Vec<Uma>,
    portraits: Vec<RgbImage>,
}

impl Roster {
    pub fn open(dir: &Path) -> Result<Self> {
        let folder = dir.join("portraits");
        fs::create_dir_all(&folder)
            .with_context(|| format!("can't create {}", folder.display()))?;
        let file = dir.join("umas.json");
        let umas: Vec<Uma> = if file.exists() {
            serde_json::from_slice(&fs::read(&file)?)
                .with_context(|| format!("can't read {}", file.display()))?
        } else {
            Vec::new()
        };
        let portraits = umas
            .iter()
            .map(|uma| {
                let file = folder.join(format!("{}.png", uma.id));
                let image =
                    image::open(&file).with_context(|| format!("can't read {}", file.display()))?;
                Ok(image.into_rgb8())
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            dir: dir.to_owned(),
            umas,
            portraits,
        })
    }

    pub fn find(&self, portrait: &RgbImage) -> Option<&Uma> {
        self.umas
            .iter()
            .zip(&self.portraits)
            .map(|(uma, known)| {
                let score = similarity(known.iter().copied(), portrait.iter().copied());
                (uma, score)
            })
            .filter(|&(_, score)| score >= SAME)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(uma, _)| uma)
    }

    pub fn portrait(&self, id: u32) -> Option<&RgbImage> {
        let index = self.umas.iter().position(|u| u.id == id)?;
        self.portraits.get(index)
    }

    /// Adds new Umas, updates known ones and saves.
    pub fn apply(&mut self, tiles: &[Confirmed]) -> Result<()> {
        for tile in tiles {
            let index = tile
                .id
                .and_then(|id| self.umas.iter().position(|u| u.id == id));
            let id = match index {
                Some(i) => self.umas[i].id,
                None => self.umas.iter().map(|u| u.id).max().unwrap_or(0) + 1,
            };
            let uma = Uma {
                id,
                name: tile.name.trim().to_owned(),
                stars: tile.stars,
                potential: tile.potential,
                owned: tile.owned,
            };
            match index {
                Some(i) => self.umas[i] = uma,
                None => {
                    let file = self.dir.join("portraits").join(format!("{id}.png"));
                    tile.portrait.save(file)?;
                    self.umas.push(uma);
                    self.portraits.push(tile.portrait.clone());
                }
            }
        }
        self.save()
    }

    pub fn save(&self) -> Result<()> {
        let tmp = self.dir.join("umas.json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(&self.umas)?)?;
        fs::rename(tmp, self.dir.join("umas.json"))?;
        Ok(())
    }
}

impl<'a> Confirmed<'a> {
    /// The reading of a tile, matched against what is already known.
    pub fn new(tile: &'a Tile, roster: &Roster) -> Self {
        let known = roster.find(&tile.portrait);
        Self {
            id: known.map(|u| u.id),
            name: known.map(|u| u.name.clone()).unwrap_or_default(),
            stars: tile.stars,
            potential: tile.potential,
            owned: tile.owned,
            portrait: &tile.portrait,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(seed: u32) -> Tile {
        Tile {
            stars: 3,
            potential: Some(2),
            owned: true,
            portrait: RgbImage::from_fn(50, 42, |x, y| {
                let v = ((x * seed + y * y * (seed + 3)) % 251) as u8;
                image::Rgb([v, v / 2, 255 - v])
            }),
        }
    }

    #[test]
    fn a_second_reading_updates_instead_of_duplicating() {
        let dir = tempfile::tempdir().unwrap();
        let mut roster = Roster::open(dir.path()).unwrap();
        let (first, other) = (tile(7), tile(31));
        let mut row = Confirmed::new(&first, &roster);
        row.name = "Special Week".into();
        roster.apply(&[row]).unwrap();

        let mut roster = Roster::open(dir.path()).unwrap();
        let mut again = Confirmed::new(&first, &roster);
        assert_eq!(again.name, "Special Week");
        again.stars = 4;
        let new = Confirmed::new(&other, &roster);
        assert_eq!(new.id, None);
        roster.apply(&[again, new]).unwrap();

        assert_eq!(roster.umas.len(), 2);
        assert_eq!(roster.umas[0].stars, 4);
    }
}
