//! Every support card in the game, read from its `master.mdb`, and which of
//! them the player owns. The database file is only ever read.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    card_reader,
    events::Events,
    skills::{self, Skills},
    trainees::Matcher,
};

#[derive(Hash, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Speed,
    Stamina,
    Power,
    Guts,
    Wit,
    Pal,
    Group,
}

impl Kind {
    pub const ALL: [Self; 7] = [
        Self::Speed,
        Self::Stamina,
        Self::Power,
        Self::Guts,
        Self::Wit,
        Self::Pal,
        Self::Group,
    ];

    /// From the database's `support_card_type` and `command_id` columns.
    fn from_codes(card_type: i64, command: i64) -> Option<Self> {
        Some(match (card_type, command) {
            (2, _) => Self::Pal,
            (3, _) => Self::Group,
            (1, 101) => Self::Speed,
            (1, 105) => Self::Stamina,
            (1, 102) => Self::Power,
            (1, 103) => Self::Guts,
            (1, 106) => Self::Wit,
            _ => return None,
        })
    }
}

/// The levels the database gives values for, after the value at level 1.
const BREAKPOINTS: [u8; 11] = [1, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Effect {
    pub name: String,
    pub percent: bool,
    /// The value at each of `BREAKPOINTS`, or -1 where none is given.
    points: [i32; 11],
}

impl Effect {
    /// The value at a level, or `None` if the effect isn't unlocked yet.
    /// Between two given values it rises evenly, rounded down.
    pub fn at(&self, level: u8) -> Option<i32> {
        let given = BREAKPOINTS
            .into_iter()
            .zip(self.points)
            .filter(|&(_, value)| value >= 0);
        let (from, low) = given.clone().take_while(|&(l, _)| l <= level).last()?;
        let Some((to, high)) = given.clone().find(|&(l, _)| l > level) else {
            return Some(low);
        };
        Some(low + (high - low) * i32::from(level - from) / i32::from(to - from))
    }
}

/// A card's own extra effect.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Unique {
    /// Active from this level on.
    pub level: u8,
    /// The game's short description, including any condition.
    pub description: String,
    /// Plain bonuses as name, value and whether it's a percentage. Conditional
    /// ones are only described.
    pub bonuses: Vec<(String, i32, bool)>,
}

/// The limit break and level of a card the player has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Saved")]
pub struct Owned {
    pub limit_break: u8,
    pub level: u8,
}

/// Earlier versions saved only the limit break.
#[derive(Deserialize)]
#[serde(untagged)]
enum Saved {
    LimitBreak(u8),
    Both { limit_break: u8, level: u8 },
}

impl From<Saved> for Owned {
    fn from(saved: Saved) -> Self {
        match saved {
            Saved::LimitBreak(limit_break) => Self {
                limit_break,
                level: 1,
            },
            Saved::Both { limit_break, level } => Self { limit_break, level },
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Card {
    pub id: u32,
    pub character: String,
    pub title: String,
    /// 1 is R, 2 is SR, 3 is SSR.
    pub rarity: u8,
    pub kind: Kind,
    /// Release time, in seconds since the Unix epoch.
    pub released: i64,
    /// Empty in lists imported by earlier versions.
    #[serde(default)]
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub unique: Option<Unique>,
    /// Skills it can give a hint for in training.
    #[serde(default)]
    pub hints: Vec<u32>,
    #[serde(default)]
    pub events: Vec<Event>,
    /// The ids of everyone on the card: several for a group card. Empty in
    /// lists imported by earlier versions.
    #[serde(default)]
    pub characters: Vec<u32>,
}

/// A training event a card can bring.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    /// The game's story id.
    pub id: u32,
    pub title: String,
    /// Where it comes in the card's chain, and how long the chain is; 0 for a
    /// random event shared by every card of the character.
    pub step: u8,
    pub steps: u8,
}

impl Card {
    /// The highest level a limit break allows.
    pub fn level_cap(&self, limit_break: u8) -> u8 {
        15 + 5 * self.rarity + 5 * limit_break
    }

    pub fn rarity_label(&self) -> &'static str {
        match self.rarity {
            1 => "R",
            2 => "SR",
            _ => "SSR",
        }
    }
}

/// Where the Steam version keeps its database.
pub fn default_database() -> Option<PathBuf> {
    let home = directories::UserDirs::new()?.home_dir().to_owned();
    let path = home.join("AppData/LocalLow/Cygames/Umamusume/master/master.mdb");
    path.exists().then_some(path)
}

fn read_database(path: &Path) -> Result<Vec<Card>> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    // The rating ranks are the game's own, whatever version it is on.
    if let Ok(mut ranks) = db.prepare("select min_value from single_mode_rank order by id")
        && let Ok(rows) = ranks.query_map([], |r| r.get::<_, u32>(0))
    {
        crate::ranks::use_rating_starts(rows.flatten().collect());
    }
    // In `text_data`, category 76 is a card's title and 77 its character.
    let mut query = db.prepare(
        "select s.id, s.rarity, s.support_card_type, s.command_id, s.start_date,
                title.text, chara.text
         from support_card_data s
         join text_data title on title.category = 76 and title.\"index\" = s.id
         join text_data chara on chara.category = 77 and chara.\"index\" = s.id
         order by s.rarity desc, s.id",
    )?;
    let rows = query.query_map([], |r| {
        Ok((
            (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?),
            (r.get(4)?, r.get(5)?, r.get(6)?),
        ))
    })?;
    let mut cards = Vec::new();
    for row in rows {
        let ((id, rarity, card_type, command), (released, title, character)) = row?;
        let kind = Kind::from_codes(card_type, command)
            .with_context(|| format!("card {id} has an unknown type"))?;
        cards.push(Card {
            id,
            character,
            title,
            rarity,
            kind,
            released,
            effects: Vec::new(),
            unique: None,
            hints: Vec::new(),
            events: Vec::new(),
            characters: Vec::new(),
        });
    }
    for card in &mut cards {
        read_effects(&db, card).with_context(|| format!("card {}", card.id))?;
        read_training(&db, card).with_context(|| format!("card {}", card.id))?;
        read_characters(&db, card).with_context(|| format!("card {}", card.id))?;
    }
    Ok(cards)
}

fn read_characters(db: &Connection, card: &mut Card) -> Result<()> {
    // `support_card_group` lists who else is on a group card.
    let mut query = db.prepare_cached(
        "select chara_id from support_card_data where id = ?1
         union select chara_id from support_card_group where support_card_id = ?1
         order by 1",
    )?;
    card.characters = query
        .query_map([card.id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(())
}

/// The hints and events a card brings to training.
fn read_training(db: &Connection, card: &mut Card) -> Result<()> {
    let mut hints = db.prepare_cached(
        "select hint_value_1 from single_mode_hint_gain
         where support_card_id = ?1 and hint_gain_type = 0 order by hint_group, id",
    )?;
    card.hints = hints
        .query_map([card.id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;

    // Category 181 titles events. A gallery flag of 2 marks the ones players
    // see. The card's chain comes first, then the character's shared events.
    let mut events = db.prepare_cached(
        "select d.story_id, t.text,
                case when d.support_card_id = ?1 then d.show_progress_1 else 0 end,
                case when d.support_card_id = ?1 then d.show_progress_2 else 0 end
         from single_mode_story_data d
         join text_data t on t.category = 181 and t.\"index\" = d.story_id
         where d.gallery_flag = 2
           and (d.support_card_id = ?1
                or (d.support_card_id = 0 and d.support_chara_id =
                    (select chara_id from support_card_data where id = ?1)))
         order by d.support_card_id = 0, d.story_id",
    )?;
    let rows = events.query_map([card.id], |r| {
        Ok(Event {
            id: r.get(0)?,
            title: r.get(1)?,
            step: r.get(2)?,
            steps: r.get(3)?,
        })
    })?;
    card.events = rows.collect::<rusqlite::Result<_>>()?;
    Ok(())
}

/// Whether the game shows an effect type as a percentage.
fn is_percent(kind: i64) -> bool {
    matches!(kind, 1 | 2 | 8 | 15 | 16 | 18 | 25..=28 | 30 | 31)
}

/// The text of a `text_data` entry, if there is one.
fn text(db: &Connection, category: u32, index: i64) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "select text from text_data where category = ?1 and \"index\" = ?2",
            [i64::from(category), index],
            |r| r.get(0),
        )
        .optional()?)
}

fn read_effects(db: &Connection, card: &mut Card) -> Result<()> {
    // Category 151 names the effect types, 155 describes unique effects.
    let name = |kind| -> Result<String> {
        Ok(text(db, 151, kind)?.unwrap_or_else(|| format!("Effect {kind}")))
    };

    let mut query = db.prepare_cached(
        "select e.type, e.init, e.limit_lv5, e.limit_lv10, e.limit_lv15, e.limit_lv20,
                e.limit_lv25, e.limit_lv30, e.limit_lv35, e.limit_lv40, e.limit_lv45,
                e.limit_lv50
         from support_card_data s
         join support_card_effect_table e on e.id = s.effect_table_id
         where s.id = ?1 order by e.type",
    )?;
    let mut rows = query.query([card.id])?;
    while let Some(r) = rows.next()? {
        let kind: i64 = r.get(0)?;
        let mut points = [-1; 11];
        for (n, point) in points.iter_mut().enumerate() {
            *point = r.get(n + 1)?;
        }
        card.effects.push(Effect {
            name: name(kind)?,
            percent: is_percent(kind),
            points,
        });
    }

    let unique = db
        .query_row(
            "select u.lv, u.type_0, u.value_0, u.type_1, u.value_1
             from support_card_data s
             join support_card_unique_effect u on u.id = s.unique_effect_id
             where s.id = ?1",
            [card.id],
            |r| {
                let first: (i64, i32) = (r.get(1)?, r.get(2)?);
                let second: (i64, i32) = (r.get(3)?, r.get(4)?);
                Ok((r.get::<_, u8>(0)?, [first, second]))
            },
        )
        .optional()?;
    if let Some((level, parts)) = unique {
        let mut bonuses = Vec::new();
        // Types from 101 up are conditional and have other meanings.
        for (kind, value) in parts {
            if (1..100).contains(&kind) {
                bonuses.push((name(kind)?, value, is_percent(kind)));
            }
        }
        card.unique = Some(Unique {
            level,
            description: text(db, 155, i64::from(card.id))?.unwrap_or_default(),
            bonuses,
        });
    }
    Ok(())
}

pub struct Cards {
    dir: PathBuf,
    pub all: Vec<Card>,
    /// The cards the player has, by card id.
    pub owned: BTreeMap<u32, Owned>,
    /// Every skill, the Umas' too.
    pub skills: Skills,
    /// What the events' choices give, once downloaded.
    pub choices: Events,
}

pub fn load<T: DeserializeOwned + Default>(file: &Path) -> Result<T> {
    if !file.exists() {
        return Ok(T::default());
    }
    serde_json::from_slice(&fs::read(file)?)
        .with_context(|| format!("can't read {}", file.display()))
}

pub fn save(file: &Path, value: &impl Serialize) -> Result<()> {
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(tmp, file)?;
    Ok(())
}

impl Cards {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir.join("pictures"))?;
        fs::create_dir_all(dir.join("art"))?;
        Ok(Self {
            dir: dir.to_owned(),
            all: load(&dir.join("cards.json"))?,
            owned: load(&dir.join("owned_cards.json"))?,
            skills: load(&dir.join("skills.json"))?,
            // A damaged download is only a reason to fetch it again.
            choices: load(&dir.join("events.json")).unwrap_or_default(),
        })
    }

    /// Call after the events have been downloaded.
    pub fn reload_choices(&mut self) {
        self.choices = load(&self.dir.join("events.json")).unwrap_or_default();
    }

    /// Replaces the card list with the one in the game's database.
    pub fn import(&mut self, database: &Path) -> Result<usize> {
        let cards = read_database(database)
            .with_context(|| format!("can't import {}", database.display()))?;
        ensure!(!cards.is_empty(), "there are no cards in that database");
        let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let skills = skills::read(&db)?;
        save(&self.dir.join("skills.json"), &skills)?;
        self.skills = skills;
        save(&self.dir.join("cards.json"), &cards)?;
        self.all = cards;
        Ok(self.all.len())
    }

    pub fn save_owned(&self) -> Result<()> {
        save(&self.dir.join("owned_cards.json"), &self.owned)
    }

    /// Cards that are out. The database also holds upcoming ones.
    pub fn released(&self) -> impl Iterator<Item = &Card> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(i64::MAX, |d| d.as_secs() as i64);
        self.all.iter().filter(move |c| c.released <= now)
    }

    /// The picture with the game's frame around it.
    pub fn picture(&self, id: u32) -> PathBuf {
        self.dir.join("pictures").join(format!("{id}-card.png"))
    }

    /// Pictures to compare with, from those downloaded so far.
    pub fn matcher(&self) -> Matcher {
        let known = self
            .released()
            .filter_map(|c| {
                let picture = image::open(self.picture(c.id)).ok()?.into_rgba8();
                Some((c.id, card_reader::art_of(&picture)))
            })
            .collect();
        // On real screenshots right answers score above 0.8, wrong below 0.55.
        Matcher::new(known, 0.65)
    }

    pub fn art_dir(&self) -> PathBuf {
        self.dir.join("art")
    }
}

pub fn picture_url(id: u32) -> String {
    format!("https://umamusu.wiki/w/thumb.php?f=Support_Card_{id}_Card.png&width=360")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database(dir: &Path) -> PathBuf {
        let path = dir.join("master.mdb");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "create table support_card_data
               (id, rarity, support_card_type, command_id, start_date);
             create table text_data (category, \"index\", text);
             alter table support_card_data add column effect_table_id;
             alter table support_card_data add column unique_effect_id;
             alter table support_card_data add column chara_id;
             create table support_card_effect_table
               (id, type, init, limit_lv5, limit_lv10, limit_lv15, limit_lv20, limit_lv25,
                limit_lv30, limit_lv35, limit_lv40, limit_lv45, limit_lv50);
             create table support_card_unique_effect (id, lv, type_0, value_0, type_1, value_1);
             create table single_mode_hint_gain
               (id, support_card_id, hint_group, hint_gain_type, hint_value_1);
             create table single_mode_story_data
               (story_id, support_card_id, support_chara_id, gallery_flag,
                show_progress_1, show_progress_2);
             create table support_card_group (support_card_id, chara_id);
             insert into support_card_group values (30021, 9004), (30021, 1001);
             create table skill_data
               (id, rarity, precondition_1, condition_1, precondition_2, condition_2, icon_id);
             insert into skill_data values (200512, 1, '', 'running_style==2', '', '', 10011);
             insert into text_data values (47, 200512, 'Steadfast'), (48, 200512, 'Faster.');
             insert into single_mode_hint_gain values (1, 30028, 1, 0, 200512), (2, 30028, 2, 1, 4);
             insert into single_mode_story_data values (801001001, 0, 1001, 2, 0, 0),
               (830028001, 30028, 0, 2, 1, 3), (830028009, 30028, 0, 0, 0, 0);
             insert into text_data values (181, 801001001, 'Shared'), (181, 830028001, 'First'),
               (181, 830028009, 'Unseen');
             insert into support_card_data values (30028, 3, 1, 101, 0, 1, 1, 1001);
             insert into support_card_data values (30021, 3, 2, 0, 99999999999, 2, 2, 9004);
             insert into support_card_effect_table
               values (1, 1, 10, -1, -1, -1, -1, 20, 20, -1, -1, 25, -1);
             insert into support_card_unique_effect values (1, 30, 8, 5, 101, 100);
             insert into text_data values (151, 1, 'Friendship Bonus'), (151, 8, 'Training');
             insert into text_data values (76, 30028, '[Fire]'), (77, 30028, 'Kitasan Black');
             insert into text_data values (76, 30021, '[Desk]'), (77, 30021, 'Tazuna');",
        )
        .unwrap();
        path
    }

    #[test]
    fn imports_cards_and_remembers_what_is_owned() {
        let dir = tempfile::tempdir().unwrap();
        let path = database(dir.path());
        let mut cards = Cards::open(dir.path()).unwrap();
        assert_eq!(cards.import(&path).unwrap(), 2);
        let owned = Owned {
            limit_break: 2,
            level: 33,
        };
        cards.owned.insert(30028, owned);
        cards.save_owned().unwrap();

        let cards = Cards::open(dir.path()).unwrap();
        let released: Vec<_> = cards.released().map(|c| (c.id, c.kind)).collect();
        assert_eq!(released, [(30028, Kind::Speed)]);
        assert_eq!(cards.owned.get(&30028), Some(&owned));

        let card = cards.all.iter().find(|c| c.id == 30028).unwrap();
        assert_eq!(card.effects[0].at(1), Some(10));
        assert_eq!(card.effects[0].at(13), Some(15));
        assert_eq!(card.effects[0].at(50), Some(25));
        assert_eq!(card.level_cap(2), 40);
        assert_eq!(card.hints, [200512]);
        assert_eq!(card.characters, [1001]);
        let group = cards.all.iter().find(|c| c.id == 30021).unwrap();
        assert_eq!(group.characters, [1001, 9004]);
        let events: Vec<_> = card.events.iter().map(|e| (&*e.title, e.step)).collect();
        assert_eq!(events, [("First", 1), ("Shared", 0)]);
        assert_eq!(cards.skills[&200512].name, "Steadfast");
        let unique = card.unique.as_ref().unwrap();
        assert_eq!(unique.bonuses, [("Training".to_owned(), 5, true)]);
    }

    #[test]
    fn an_effect_is_locked_until_its_first_value() {
        let mut points = [-1; 11];
        points[9] = 40;
        points[10] = 80;
        let effect = Effect {
            name: String::new(),
            percent: false,
            points,
        };
        assert_eq!(effect.at(44), None);
        assert_eq!(effect.at(45), Some(40));
        assert_eq!(effect.at(47), Some(56));
    }

    #[test]
    fn the_old_owned_format_still_loads() {
        let owned: BTreeMap<u32, Owned> = serde_json::from_str(r#"{"30028": 3}"#).unwrap();
        let expected = Owned {
            limit_break: 3,
            level: 1,
        };
        assert_eq!(owned[&30028], expected);
    }

    /// `UMAHELPER_MDB=master.mdb cargo test -- --ignored real_database`
    #[test]
    #[ignore = "needs the game's database"]
    fn real_database() {
        let path = std::env::var("UMAHELPER_MDB").unwrap();
        let cards = read_database(Path::new(&path)).unwrap();
        for kind in Kind::ALL {
            let count = cards.iter().filter(|c| c.kind == kind).count();
            println!("{kind:?}: {count}");
        }
        println!("{} cards", cards.len());
        let kitasan = cards.iter().find(|c| c.id == 30028).unwrap();
        assert_eq!((kitasan.kind, kitasan.rarity), (Kind::Speed, 3));
        for level in [30, 50] {
            println!("{} at {level}", kitasan.character);
            for e in &kitasan.effects {
                println!("  {}: {:?}", e.name, e.at(level));
            }
        }
        println!("  {:?}", kitasan.unique);
    }
}
