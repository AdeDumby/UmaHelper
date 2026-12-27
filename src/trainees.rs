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
use rusqlite::{Connection, OpenFlags, OptionalExtension};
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
    /// Missing in lists imported before aptitudes were kept.
    #[serde(default)]
    pub aptitudes: Option<Aptitudes>,
    #[serde(default)]
    pub skills: TraineeSkills,
    /// When she first appears in a scouting banner, in seconds since 1970.
    pub released: i64,
}

/// Her own skills, by id.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TraineeSkills {
    /// As at her highest star count.
    pub unique: Option<u32>,
    /// Hers from the start.
    pub innate: Vec<u32>,
    /// The potential level that unlocks each, and the skill.
    pub awakening: Vec<(u8, u32)>,
    /// `None` in lists imported before evolutions were kept.
    #[serde(default)]
    pub evolutions: Option<Vec<Evolution>>,
}

/// A better form one of her potential skills can take during a career.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evolution {
    /// The potential level of the skill it grows from.
    pub potential: u8,
    pub skill: u32,
    /// When the game gets it, in seconds since 1970.
    pub released: i64,
    /// All of these must be met; any one wording within each will do.
    pub conditions: Vec<Vec<String>>,
}

/// Grades from 1 (G) to 8 (S), in the order of `TRACKS`, `DISTANCES`, `STYLES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Aptitudes {
    pub track: [u8; 2],
    pub distance: [u8; 4],
    pub style: [u8; 4],
}

impl Aptitudes {
    /// The three groups, in the same order as `GROUPS`.
    pub fn groups(&self) -> [&[u8]; 3] {
        [&self.track, &self.distance, &self.style]
    }
}

pub const GROUPS: [(&str, &[&str]); 3] = [
    ("Track", &["Turf", "Dirt"]),
    ("Distance", &["Sprint", "Mile", "Medium", "Long"]),
    ("Style", &["Front", "Pace", "Late", "End"]),
];

pub fn grade(value: u8) -> char {
    let letters = ['G', 'F', 'E', 'D', 'C', 'B', 'A', 'S'];
    let index = usize::from(value).checked_sub(1);
    index.and_then(|i| letters.get(i).copied()).unwrap_or('?')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Uma {
    pub stars: u8,
    pub potential: Option<u8>,
    pub owned: bool,
}

/// Items ticked off in the list of everything still needed, and the Umas it was made for.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Done {
    pub items: std::collections::BTreeSet<u32>,
    pub umas: std::collections::BTreeSet<u32>,
}

pub struct Trainees {
    dir: PathBuf,
    pub done: Done,
    pub all: Vec<Trainee>,
    /// What screenshots and the player have said, by trainee id.
    pub mine: BTreeMap<u32, Uma>,
}

impl Trainee {
    /// The character's id, which her outfits share: the outfit id without its
    /// last two digits.
    pub fn character(&self) -> u32 {
        self.id / 100
    }
}

impl Trainees {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir.join("umas"))?;
        Ok(Self {
            dir: dir.to_owned(),
            done: load(&dir.join("needs_done.json")).unwrap_or_default(),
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

    pub fn save_done(&self) -> Result<()> {
        save(&self.dir.join("needs_done.json"), &self.done)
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

    /// Her standing art, which has no background.
    pub fn stand(&self, id: u32) -> PathBuf {
        self.dir.join("umas").join(format!("{id}_stand.png"))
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
        Matcher::new(faces, SURE)
    }
}

pub fn picture_url(id: u32) -> String {
    format!(
        "https://umamusu.wiki/w/thumb.php?f=Game_Playable_Icon_{id}.png&width={}",
        PORTRAIT.0
    )
}

/// Her standing art: a square with a see-through background.
pub fn stand_url(id: u32) -> String {
    format!(
        "https://umamusu.wiki/w/thumb.php?f=Game_Asset_chara_stand_{}_{id}.png&width=480",
        id / 100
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
    known: Vec<(u32, GrayImage)>,
    /// How alike is alike enough.
    sure: f32,
}

impl Matcher {
    pub fn new(known: Vec<(u32, GrayImage)>, sure: f32) -> Self {
        Self { known, sure }
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }

    /// Whose picture is found in this part of a tile, which is a few pixels
    /// larger than the known part so that it can be slid into place.
    pub fn find(&self, window: &GrayImage) -> Option<u32> {
        let mut best = (self.sure, None);
        for (id, face) in &self.known {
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
    // Aptitudes are the same at every star count, so any of her rows will do.
    let mut query = db.prepare(
        "select c.id, n.text, t.text, coalesce(min(g.start_date), 9223372036854775807),
             r.proper_ground_turf, r.proper_ground_dirt,
             r.proper_distance_short, r.proper_distance_mile,
             r.proper_distance_middle, r.proper_distance_long,
             r.proper_running_style_nige, r.proper_running_style_senko,
             r.proper_running_style_sashi, r.proper_running_style_oikomi
         from card_data c
         join card_rarity_data r on r.card_id = c.id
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
            skills: TraineeSkills::default(),
            aptitudes: Some(Aptitudes {
                track: [r.get(4)?, r.get(5)?],
                distance: [r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?],
                style: [r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?],
            }),
        })
    })?;
    let mut all: Vec<Trainee> = rows.collect::<rusqlite::Result<_>>()?;
    for trainee in &mut all {
        trainee.skills = read_skills(&db, trainee.id)?;
    }
    Ok(all)
}

fn read_skills(db: &Connection, id: u32) -> Result<TraineeSkills> {
    let unique = db
        .prepare_cached(
            "select s.skill_id1 from card_rarity_data r join skill_set s on s.id = r.skill_set
             where r.card_id = ?1 order by r.rarity desc limit 1",
        )?
        .query_row([id], |r| r.get(0))
        .optional()?;
    let mut skills = TraineeSkills {
        unique,
        ..Default::default()
    };
    let mut query = db.prepare_cached(
        "select a.need_rank, a.skill_id from card_data c
         join available_skill_set a on a.available_skill_set_id = c.available_skill_set_id
         where c.id = ?1 order by a.need_rank, a.id",
    )?;
    let mut rows = query.query([id])?;
    while let Some(r) = rows.next()? {
        match r.get(0)? {
            0 => skills.innate.push(r.get(1)?),
            rank => skills.awakening.push((rank, r.get(1)?)),
        }
    }
    skills.evolutions = Some(read_evolutions(db, id)?);
    Ok(skills)
}

fn read_evolutions(db: &Connection, id: u32) -> Result<Vec<Evolution>> {
    // Category 290 words the conditions. Rows sharing a number are alternatives.
    let mut query = db.prepare_cached(
        "select d.rank, d.skill_id, d.start_date, c.num, t.text
         from skill_upgrade_description d
         join skill_upgrade_condition c on c.description_id = d.id
         join text_data t on t.category = 290 and t.\"index\" = c.id
         where d.card_id = ?1 order by d.rank, d.id, c.num, c.sub_num",
    )?;
    let mut rows = query.query([id])?;
    let mut evolutions: Vec<Evolution> = Vec::new();
    let mut number = 0;
    while let Some(r) = rows.next()? {
        let (potential, skill): (u8, u32) = (r.get(0)?, r.get(1)?);
        let (num, text): (u32, String) = (r.get(3)?, r.get(4)?);
        if evolutions.last().is_none_or(|e| e.skill != skill) {
            evolutions.push(Evolution {
                potential,
                skill,
                released: r.get(2)?,
                conditions: Vec::new(),
            });
            number = 0;
        }
        if let Some(evolution) = evolutions.last_mut() {
            if num != number {
                evolution.conditions.push(Vec::new());
                number = num;
            }
            if let Some(any) = evolution.conditions.last_mut() {
                any.push(text);
            }
        }
    }
    Ok(evolutions)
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
        let known = vec![(1, face(&portrait(7))), (2, face(&portrait(31)))];
        let matcher = Matcher::new(known, SURE);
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
        // Special Week: turf A, dirt G; F C A A; G A A C.
        let expected = Aptitudes {
            track: [7, 1],
            distance: [2, 5, 7, 7],
            style: [1, 7, 7, 5],
        };
        assert_eq!(first.aptitudes, Some(expected));
        assert_eq!(first.skills.innate, [200512, 201352, 200732]);
        assert_eq!(first.skills.awakening.len(), 4);
        assert!(first.skills.unique.is_some());
        let evolutions = first.skills.evolutions.as_ref().unwrap();
        let levels: Vec<_> = evolutions.iter().map(|e| e.potential).collect();
        assert_eq!(levels, [3, 5]);
        // Win the Japan Cup or two G1 races, and reach 800 Wit.
        let shape: Vec<_> = evolutions[1].conditions.iter().map(Vec::len).collect();
        assert_eq!(shape, [2, 1]);
    }
}
