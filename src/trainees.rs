//! Every Uma that can be trained (one per outfit, as in the game's list), which
//! of them the player has, and recognising them in a screenshot.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use image::{GrayImage, RgbaImage, buffer::ConvertBuffer, imageops};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::{
    cards::{load, save},
    reader::similarity,
};

/// Portraits are downloaded at this size.
const PORTRAIT: (u32, u32) = (144, 160);
/// The part of a portrait that is compared: the face, clear of the frame and of
/// the stars the game draws over it. Left, top, width, height.
const FACE: (u32, u32, u32, u32) = (26, 32, 92, 68);
/// How alike a face must be to count as recognised. Right answers on real
/// screenshots score above 0.9, the best wrong one well below.
const SURE: f32 = 0.8;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Trainee {
    pub id: u32,
    pub name: String,
    pub title: String,
    /// When she first appears in a scouting banner, in seconds since 1970.
    pub released: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Uma {
    pub stars: u8,
    pub potential: Option<u8>,
    pub owned: bool,
}

pub struct Trainees {
    dir: PathBuf,
    pub all: Vec<Trainee>,
    /// What screenshots and the player have said, by trainee id.
    pub mine: BTreeMap<u32, Uma>,
}

impl Trainees {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir.join("umas"))?;
        Ok(Self {
            dir: dir.to_owned(),
            all: load(&dir.join("trainees.json"))?,
            mine: load(&dir.join("my_umas.json"))?,
        })
    }

    /// Replaces the list with the one in the game's database.
    pub fn import(&mut self, database: &Path) -> Result<usize> {
        let all = read_database(database)
            .with_context(|| format!("can't import {}", database.display()))?;
        ensure!(!all.is_empty(), "there are no Umas in that database");
        save(&self.dir.join("trainees.json"), &all)?;
        self.all = all;
        Ok(self.released().count())
    }

    pub fn save_mine(&self) -> Result<()> {
        save(&self.dir.join("my_umas.json"), &self.mine)
    }

    pub fn released(&self) -> impl Iterator<Item = &Trainee> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(i64::MAX, |d| d.as_secs() as i64);
        self.all.iter().filter(move |t| t.released <= now)
    }

    pub fn get(&self, id: u32) -> Option<&Trainee> {
        self.all.iter().find(|t| t.id == id)
    }

    pub fn picture(&self, id: u32) -> PathBuf {
        self.dir.join("umas").join(format!("{id}.png"))
    }

    /// Faces to compare with, from the portraits downloaded so far.
    pub fn matcher(&self) -> Matcher {
        let faces = self
            .released()
            .filter_map(|t| {
                let portrait = image::open(self.picture(t.id)).ok()?.into_rgba8();
                Some((t.id, face(&portrait)))
            })
            .collect();
        Matcher { faces }
    }
}

pub fn picture_url(id: u32) -> String {
    format!(
        "https://umamusu.wiki/w/thumb.php?f=Game_Playable_Icon_{id}.png&width={}",
        PORTRAIT.0
    )
}

/// The compared part of a portrait, at half size.
fn face(portrait: &RgbaImage) -> GrayImage {
    let gray: GrayImage = portrait.convert();
    let mut sized = imageops::resize(&gray, PORTRAIT.0, PORTRAIT.1, imageops::Triangle);
    let (x, y, width, height) = FACE;
    let part = imageops::crop(&mut sized, x, y, width, height).to_image();
    imageops::resize(&part, width / 2, height / 2, imageops::Triangle)
}

pub struct Matcher {
    faces: Vec<(u32, GrayImage)>,
}

impl Matcher {
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// The trainee whose face is found in this part of a tile, which is a few
    /// pixels larger than a face so that it can be slid into place.
    pub fn find(&self, window: &GrayImage) -> Option<u32> {
        let mut best = (SURE, None);
        for (id, face) in &self.faces {
            for y in 0..=window.height().saturating_sub(face.height()) {
                for x in 0..=window.width().saturating_sub(face.width()) {
                    let part = imageops::crop_imm(window, x, y, face.width(), face.height());
                    let part = part.to_image();
                    let score = similarity(part.iter().copied(), face.iter().copied());
                    if score >= best.0 {
                        best = (score, Some(*id));
                    }
                }
            }
        }
        best.1
    }
}

/// Reads every trainee from the game's `master.mdb`, which is only read.
fn read_database(path: &Path) -> Result<Vec<Trainee>> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    // Category 6 names characters, 5 titles outfits. Ids of 9000000 and up
    // are not for players. Without a banner she isn't out yet.
    let mut query = db.prepare(
        "select c.id, n.text, t.text, coalesce(min(g.start_date), 9223372036854775807)
         from card_data c
         join text_data n on n.category = 6 and n.\"index\" = c.chara_id
         join text_data t on t.category = 5 and t.\"index\" = c.id
         left join gacha_available a on a.card_id = c.id
         left join gacha_data g on g.id = a.gacha_id
         where c.id < 9000000
         group by c.id order by c.id",
    )?;
    let rows = query.query_map([], |r| {
        Ok(Trainee {
            id: r.get(0)?,
            name: r.get(1)?,
            title: r.get(2)?,
            released: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn portrait(seed: u32) -> RgbaImage {
        RgbaImage::from_fn(PORTRAIT.0, PORTRAIT.1, |x, y| {
            let v = (((x / 6) * seed + (y / 6) * (y / 6) * (seed + 3)) % 251) as u8;
            image::Rgba([v, v, v, 255])
        })
    }

    #[test]
    fn finds_the_right_face_a_few_pixels_off() {
        let matcher = Matcher {
            faces: vec![(1, face(&portrait(7))), (2, face(&portrait(31)))],
        };
        let gray: GrayImage = portrait(31).convert();
        let (x, y, width, height) = FACE;
        let around = imageops::crop_imm(&gray, x - 2, y - 6, width + 8, height + 8).to_image();
        let window = imageops::resize(&around, 50, 38, imageops::Triangle);
        assert_eq!(matcher.find(&window), Some(2));
        assert_eq!(matcher.find(&GrayImage::new(50, 38)), None);
    }

    #[test]
    #[ignore = "needs the game's database"]
    fn real_database() {
        let path = std::env::var("UMAHELPER_MDB").unwrap();
        let all = read_database(Path::new(&path)).unwrap();
        let out = all.iter().filter(|t| t.released < 1_797_300_000).count();
        println!("{} trainees, {out} released", all.len());
        let first = &all[0];
        assert_eq!((first.id, first.name.as_str()), (100101, "Special Week"));
        assert!(out > 100);
    }
}
