//! Every support card in the game, read from its `master.mdb`, and which of
//! them the player owns. The database file is only ever read.

use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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
}

impl Card {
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
        });
    }
    Ok(cards)
}

pub struct Cards {
    dir: PathBuf,
    pub all: Vec<Card>,
    /// Card id to limit break (0 to 4), for the cards the player has.
    pub owned: BTreeMap<u32, u8>,
}

fn load<T: DeserializeOwned + Default>(file: &Path) -> Result<T> {
    if !file.exists() {
        return Ok(T::default());
    }
    serde_json::from_slice(&fs::read(file)?)
        .with_context(|| format!("can't read {}", file.display()))
}

fn save(file: &Path, value: &impl Serialize) -> Result<()> {
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(tmp, file)?;
    Ok(())
}

impl Cards {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir.join("pictures"))?;
        Ok(Self {
            dir: dir.to_owned(),
            all: load(&dir.join("cards.json"))?,
            owned: load(&dir.join("owned_cards.json"))?,
        })
    }

    /// Replaces the card list with the one in the game's database.
    pub fn import(&mut self, database: &Path) -> Result<usize> {
        let cards = read_database(database)
            .with_context(|| format!("can't import {}", database.display()))?;
        ensure!(!cards.is_empty(), "there are no cards in that database");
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

    pub fn picture(&self, id: u32) -> PathBuf {
        self.dir.join("pictures").join(format!("{id}.png"))
    }
}

/// Downloads one card picture from umamusu.wiki, whose file names use the same
/// ids as the game. The pictures belong to Cygames: they are kept on this PC
/// only.
pub fn download_picture(id: u32, to: &Path) -> Result<()> {
    let url = format!("https://umamusu.wiki/w/thumb.php?f=Support_Card_{id}.png&width=180");
    let mut response = ureq::get(&url)
        .header("User-Agent", "UmaHelper (github.com/AdeDumby/UmaHelper)")
        .call()?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(5_000_000)
        .read_to_end(&mut bytes)?;
    // Don't keep an error page as if it were a picture.
    image::load_from_memory(&bytes).context("that is not a picture")?;
    let tmp = to.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, to)?;
    Ok(())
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
             insert into support_card_data values (30028, 3, 1, 101, 0);
             insert into support_card_data values (30021, 3, 2, 0, 99999999999);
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
        cards.owned.insert(30028, 2);
        cards.save_owned().unwrap();

        let cards = Cards::open(dir.path()).unwrap();
        let released: Vec<_> = cards.released().map(|c| (c.id, c.kind)).collect();
        assert_eq!(released, [(30028, Kind::Speed)]);
        assert_eq!(cards.owned.get(&30028), Some(&2));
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
    }
}
