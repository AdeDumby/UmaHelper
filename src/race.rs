//! Particular races, and whether a skill's conditions can come true in one.
//! The course is walked a metre at a time, looking for a place where every
//! condition about the course holds. What depends on the other runners is
//! taken to be possible.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex, RwLock},
};

use anyhow::Result;
use rusqlite::Connection;

use crate::layouts::{Layout, Layouts};

pub struct Race {
    pub id: u32,
    pub name: String,
    pub details: String,
    /// "CM", "G1", "G2" or "G3".
    pub group: &'static str,
    /// As `trainees::GROUPS` numbers them.
    pub track: usize,
    pub distance: usize,
    pub meters: u32,
    /// The game's `race_course_set`.
    pub course: u32,
    /// The rest as the game's database numbers them.
    pub track_id: u32,
    rotation: u32,
    grade: u32,
    /// What the race fixes; career races leave these to chance.
    season: Option<u32>,
    weather: Option<u32>,
    ground_condition: Option<u32>,
    /// Where each corner starts and ends, with its number. The last one is
    /// the final corner. Empty (and `known_shape` false) if not known.
    corners: Vec<(u32, u32, u32)>,
    uphill: Vec<(u32, u32)>,
    downhill: Vec<(u32, u32)>,
    known_shape: bool,
    /// What `somewhere` has found out already, since many skills share their
    /// conditions.
    memo: Mutex<HashMap<(String, Option<usize>), bool>>,
}

/// CM23 Pisces Cup 2 is not in the database yet; its layout is read off the
/// game's course chart, so ends are near, not exact.
fn hand_made() -> Race {
    Race {
        id: 23,
        name: "CM23 Pisces Cup 2".into(),
        details: "Nakayama 2000m, right-handed, spring, sunny, firm".into(),
        group: "CM",
        track: 0,
        distance: 2,
        meters: 2000,
        course: 10504,
        track_id: 10005,
        rotation: 1,
        grade: 100,
        season: Some(1),
        weather: Some(1),
        ground_condition: Some(1),
        corners: vec![
            (375, 625, 1),
            (625, 875, 2),
            (1200, 1450, 3),
            (1450, 1690, 4),
        ],
        uphill: vec![(125, 232), (325, 520), (1817, 1934)],
        downhill: vec![(542, 1023)],
        known_shape: true,
        memo: Mutex::default(),
    }
}

/// Every race the program knows, once the database has been read.
static CATALOG: RwLock<Vec<Arc<Race>>> = RwLock::new(Vec::new());

/// All the races, the hand-entered one first.
pub fn all() -> Vec<Arc<Race>> {
    let found = CATALOG.read().map(|c| c.clone()).unwrap_or_default();
    if found.is_empty() {
        vec![Arc::new(hand_made())]
    } else {
        found
    }
}

pub fn find(id: u32) -> Option<Arc<Race>> {
    all().into_iter().find(|r| r.id == id)
}

impl Race {
    /// The season, weather and ground the race fixes, as the database numbers
    /// them (from 1); none for the races of the career, which leave them open.
    pub fn conditions(&self) -> (Option<u32>, Option<u32>, Option<u32>) {
        (self.season, self.weather, self.ground_condition)
    }
}

/// Reads the races again from the game's database in the data folder (or
/// wherever the game keeps it), with the downloaded course data.
pub fn reload(dir: &Path) {
    let database = Some(dir.join("master.mdb"))
        .filter(|p| p.exists())
        .or_else(crate::cards::default_database);
    let Some(database) = database else { return };
    let layouts = Layouts::open(&dir.join(crate::layouts::FILE));
    if let Ok(db) = Connection::open(database) {
        let _ = install(&db, &layouts, &crate::upcoming::load(dir));
    }
}

/// Reads every Champions Meeting and G1, G2 and G3 race in the game.
pub fn install(
    db: &Connection,
    layouts: &Layouts,
    announced: &[crate::upcoming::Meeting],
) -> Result<usize> {
    let mut races = read(db, layouts)?;
    races.extend(announced_races(db, layouts, announced, &races));
    // The hand-entered CM only stands in until the game's data has it.
    let hand = hand_made();
    if !races
        .iter()
        .any(|r| r.group == "CM" && r.name.starts_with(&format!("CM{} ", hand.id)))
    {
        races.push(hand);
    }
    // Champions Meetings first, the newest on top; future ones appear by themselves.
    let number = |r: &Race| {
        if r.name.starts_with("Upcoming ") {
            return Some(u32::MAX);
        }
        let n = r.name.strip_prefix("CM").and_then(|n| n.split(' ').next());
        n.and_then(|n| n.parse::<u32>().ok())
    };
    races.sort_by_key(|r| std::cmp::Reverse(number(r).filter(|_| r.group == "CM")));
    let count = races.len();
    if let Ok(mut catalog) = CATALOG.write() {
        *catalog = races.into_iter().map(Arc::new).collect();
    }
    Ok(count)
}

/// The announced meetings the game's data doesn't have yet, on the courses
/// they are run on. Those it can't place on a course are left out.
fn announced_races(
    db: &Connection,
    layouts: &Layouts,
    announced: &[crate::upcoming::Meeting],
    known: &[Race],
) -> Vec<Race> {
    let mut out: Vec<Race> = Vec::new();
    for (n, m) in announced.iter().enumerate() {
        let found = db.query_row(
            "select c.id, c.race_track_id, c.inout from race_course_set c
             join text_data t on t.category = 34 and t.\"index\" = c.race_track_id
             where t.text like ?1 and c.distance = ?2 and c.ground = ?3 and c.turn = ?4
               and (?5 = 0 or c.inout = ?5 or c.inout = 1)
             order by (c.inout = ?5) desc",
            rusqlite::params![
                format!("{} %", m.track),
                m.meters,
                if m.dirt { 2 } else { 1 },
                m.turn,
                m.inout
            ],
            |r| Ok((r.get::<_, u32>(0)?, r.get::<_, u32>(1)?)),
        );
        let Ok((course, track_id)) = found else {
            continue;
        };
        let same = |r: &Race| {
            r.group == "CM"
                && r.course == course
                && r.conditions() == (Some(m.season), Some(m.weather), Some(m.ground))
        };
        if known.iter().chain(out.iter()).any(same) {
            continue;
        }
        let shape = layouts.get(course);
        let turn = if m.turn == 1 {
            "right-handed"
        } else {
            "left-handed"
        };
        let details = format!(
            "{} {} {}m, {turn} (announced)",
            m.track,
            if m.dirt { "dirt" } else { "turf" },
            m.meters
        );
        out.push(Race {
            id: 900_000 + n as u32,
            name: format!("Upcoming {}", m.cup),
            details,
            group: "CM",
            track: usize::from(m.dirt),
            distance: match m.meters {
                0..=1400 => 0,
                1401..=1800 => 1,
                1801..=2400 => 2,
                _ => 3,
            },
            meters: m.meters,
            course,
            track_id,
            rotation: m.turn,
            grade: 100,
            season: Some(m.season),
            weather: Some(m.weather),
            ground_condition: Some(m.ground),
            corners: shape.map(|l| l.corners.clone()).unwrap_or_default(),
            uphill: shape.map(|l| l.uphill.clone()).unwrap_or_default(),
            downhill: shape.map(|l| l.downhill.clone()).unwrap_or_default(),
            known_shape: shape.is_some(),
            memo: Mutex::default(),
        });
    }
    out
}

struct Row {
    id: u32,
    name: String,
    group: &'static str,
    course: u32,
    meters: u32,
    dirt: bool,
    track_id: u32,
    track: String,
    turn: u32,
    grade: u32,
    conditions: Option<(u32, u32, u32)>,
}

fn read(db: &Connection, layouts: &Layouts) -> Result<Vec<Race>> {
    let from = "from race r
         join race_course_set c on c.id = r.course_set
         left join text_data n on n.category = 32 and n.\"index\" = r.id
         left join text_data t on t.category = 34 and t.\"index\" = c.race_track_id";
    let columns = "r.id, coalesce(n.text, ''), r.course_set, c.distance, c.ground,
         c.race_track_id, coalesce(t.text, ''), c.turn, r.grade";
    let row = |group: &'static str, conditions| {
        move |r: &rusqlite::Row| -> rusqlite::Result<Row> {
            Ok(Row {
                id: r.get(0)?,
                name: r.get(1)?,
                group,
                course: r.get(2)?,
                meters: r.get(3)?,
                dirt: r.get::<_, u32>(4)? == 2,
                track_id: r.get(5)?,
                track: r.get::<_, String>(6)?.replace(" Racecourse", ""),
                turn: r.get(7)?,
                grade: r.get(8)?,
                conditions,
            })
        }
    };
    let mut rows = Vec::new();
    // The Champions Meetings: the first round of each, with its conditions.
    let mut query = db.prepare(&format!(
        "select {columns}, k.champions_id, d.season, d.weather, d.ground, cup.text
         {from}
         join race_instance i on i.race_id = r.id
         join champions_race_condition k on k.race_instance_id = i.id and k.round_id = 0
         join race_condition d on d.id = k.race_condition_id
         left join text_data cup on cup.category = 206 and cup.\"index\" = k.champions_id
         group by k.champions_id
         order by k.champions_id"
    ))?;
    let mut meetings = std::collections::BTreeSet::new();
    for found in query.query_map([], |r| {
        let base = row("CM", None)(r)?;
        let number: u32 = r.get(9)?;
        let conditions = (r.get(10)?, r.get(11)?, r.get(12)?);
        let cup: Option<String> = r.get(13)?;
        Ok((
            number,
            cup,
            Row {
                conditions: Some(conditions),
                ..base
            },
        ))
    })? {
        let (number, cup, mut base) = found?;
        meetings.insert(base.id);
        base.name = format!("CM{number} {}", cup.unwrap_or(base.name));
        rows.push(base);
    }
    // The graded races of the career, once for each course they are run on.
    let mut query = db.prepare(&format!(
        "select {columns} {from}
         where r.grade in (100, 200, 300)
           and r.id in (select i.race_id from single_mode_program p
                        join race_instance i on i.id = p.race_instance_id)
         order by r.grade, r.id"
    ))?;
    let mut seen = std::collections::HashSet::new();
    for found in query.query_map([], |r| {
        let group = match r.get::<_, u32>(8)? {
            100 => "G1",
            200 => "G2",
            _ => "G3",
        };
        row(group, None)(r)
    })? {
        let found = found?;
        if !meetings.contains(&found.id) && seen.insert((found.name.clone(), found.course)) {
            rows.push(found);
        }
    }
    Ok(rows
        .into_iter()
        .map(|r| {
            let shape = layouts.get(r.course);
            let class = match r.meters {
                0..=1400 => 0,
                1401..=1800 => 1,
                1801..=2400 => 2,
                _ => 3,
            };
            let turn = match r.turn {
                1 => ", right-handed",
                2 => ", left-handed",
                _ => ", straight",
            };
            let details = format!(
                "{} {} {}m{turn}",
                r.track,
                if r.dirt { "dirt" } else { "turf" },
                r.meters
            );
            Race {
                id: r.id,
                name: r.name,
                details,
                group: r.group,
                track: usize::from(r.dirt),
                distance: class,
                meters: r.meters,
                course: r.course,
                track_id: r.track_id,
                rotation: r.turn,
                grade: r.grade,
                season: r.conditions.map(|c| c.0),
                weather: r.conditions.map(|c| c.1),
                ground_condition: r.conditions.map(|c| c.2),
                corners: shape.map(|l| l.corners.clone()).unwrap_or_default(),
                uphill: shape.map(|l| l.uphill.clone()).unwrap_or_default(),
                downhill: shape.map(|l| l.downhill.clone()).unwrap_or_default(),
                known_shape: shape.is_some(),
                memo: Mutex::default(),
            }
        })
        .collect())
}

/// The layout of a course that has been entered by hand, if it has.
pub fn layout_of(track_id: u32, meters: u32, track: usize) -> Option<Layout> {
    let race = hand_made();
    (race.track_id == track_id && race.meters == meters && race.track == track).then_some(Layout {
        corners: race.corners,
        uphill: race.uphill,
        downhill: race.downhill,
    })
}

/// The particular race that is run on this course, if it has been entered by
/// hand (the others are picked from the list).
pub fn event_for(track_id: u32, meters: u32, track: usize) -> Option<u32> {
    let race = hand_made();
    (race.track_id == track_id && race.meters == meters && race.track == track).then_some(race.id)
}

/// The conditions that are about this race and no other.
const PARTICULAR: [&str; 6] = [
    "season",
    "weather",
    "ground_condition",
    "rotation",
    "track_id",
    "is_basis_distance",
];

fn split(part: &str) -> Option<(&str, &str, u32)> {
    let at = part.find(['=', '!', '<', '>'])?;
    let (name, rest) = part.split_at(at);
    let digits = rest.find(|c: char| c.is_ascii_digit())?;
    let (op, value) = rest.split_at(digits);
    Some((name, op, value.parse().ok()?))
}

fn compare(have: u32, op: &str, want: u32) -> bool {
    match op {
        "==" => have == want,
        "!=" => have != want,
        ">=" => have >= want,
        "<=" => have <= want,
        ">" => have > want,
        "<" => have < want,
        _ => true,
    }
}

impl Race {
    /// Which of the four phases this metre is in, and how far through it.
    fn phase(&self, at: u32) -> (u32, u32) {
        let edges = [0, self.meters / 6, self.meters * 2 / 3, self.meters * 5 / 6];
        let phase = edges.iter().rposition(|&e| at >= e).unwrap_or(0);
        let end = edges.get(phase + 1).copied().unwrap_or(self.meters);
        let through = (at - edges[phase]) * 100 / (end - edges[phase]);
        (phase as u32, through)
    }

    fn corner(&self, at: u32) -> u32 {
        let found = self.corners.iter().find(|c| at >= c.0 && at < c.1);
        found.map_or(0, |c| c.2)
    }

    /// Whether one condition holds at this metre. `None` if it isn't about
    /// the race or the course.
    fn holds(&self, name: &str, op: &str, value: u32, at: u32) -> Option<bool> {
        let (phase, through) = self.phase(at);
        let corner = self.corner(at);
        let within = |list: &[(u32, u32)]| list.iter().any(|s| at >= s.0 && at < s.1);
        let (final_start, final_end) = self.corners.last().map_or((0, 0), |c| (c.0, c.1));
        let flag = |yes: bool| Some(compare(u32::from(yes), op, value));
        // Corners and slopes can't be told until the course data is here.
        if !self.known_shape
            && matches!(
                name,
                "corner"
                    | "corner_random"
                    | "all_corner_random"
                    | "straight_random"
                    | "straight_front_type"
                    | "last_straight_random"
                    | "is_last_straight"
                    | "is_last_straight_onetime"
                    | "is_finalcorner"
                    | "is_finalcorner_random"
                    | "is_finalcorner_laterhalf"
                    | "slope"
                    | "up_slope_random"
                    | "down_slope_random"
            )
        {
            return None;
        }
        let number = |have: u32| Some(compare(have, op, value));
        // Back straights lie between corners.
        let first = self.corners.first().map_or(0, |c| c.0);
        let front = corner == 0 && (at < first || at >= final_end);
        match name {
            "ground_type" => number(self.track as u32 + 1),
            "distance_type" => number(self.distance as u32 + 1),
            "track_id" => number(self.track_id),
            "rotation" => number(self.rotation),
            "season" => self.season.and_then(number),
            "weather" => self.weather.and_then(number),
            "ground_condition" => self.ground_condition.and_then(number),
            "is_basis_distance" => flag(self.meters.is_multiple_of(400)),
            "grade" => number(self.grade),
            "is_dirtgrade" => flag(false),
            "phase" => number(phase),
            "phase_random" => number(phase),
            "phase_firsthalf_random" => Some(phase == value && through < 50),
            "phase_laterhalf_random" => Some(phase == value && through >= 50),
            "corner" => number(corner),
            "corner_random" => Some(corner == value),
            "all_corner_random" => flag(corner != 0),
            "straight_random" => flag(corner == 0),
            "straight_front_type" => Some(corner == 0 && front == (value == 1)),
            "last_straight_random" | "is_last_straight" | "is_last_straight_onetime" => {
                flag(at >= final_end)
            }
            "is_finalcorner" => flag(at >= final_start),
            "is_finalcorner_random" => flag(at >= final_start && at < final_end),
            "is_finalcorner_laterhalf" => {
                flag(at >= (final_start + final_end) / 2 && at < final_end)
            }
            "slope" => number(if within(&self.uphill) {
                1
            } else if within(&self.downhill) {
                2
            } else {
                0
            }),
            "up_slope_random" => flag(within(&self.uphill)),
            "down_slope_random" => flag(within(&self.downhill)),
            "distance_rate" => number(at * 100 / self.meters),
            "distance_rate_after_random" => Some(at * 100 / self.meters >= value),
            "remain_distance" => number(self.meters - at),
            "is_lastspurt" => flag(phase >= 2),
            _ => None,
        }
    }

    /// Whether this set of conditions, joined by `&`, can all be true at once.
    fn somewhere(&self, alternative: &str, style: Option<usize>) -> bool {
        let key = (alternative.to_owned(), style);
        if let Some(&known) = self
            .memo
            .lock()
            .ok()
            .and_then(|m| m.get(&key).copied())
            .as_ref()
        {
            return known;
        }
        let found = self.look_for(alternative, style);
        if let Ok(mut memo) = self.memo.lock() {
            memo.insert(key, found);
        }
        found
    }

    fn look_for(&self, alternative: &str, style: Option<usize>) -> bool {
        let parts: Vec<_> = alternative.split('&').filter_map(split).collect();
        let styled = parts.iter().all(|&(name, op, value)| {
            name != "running_style" || style.is_none_or(|s| compare(s as u32 + 1, op, value))
        });
        styled
            && (0..=self.meters).any(|at| {
                parts
                    .iter()
                    .all(|&(name, op, value)| self.holds(name, op, value, at) != Some(false))
            })
    }

    /// The alternatives of a skill's ways of activating that can happen here.
    fn alive<'a>(
        &self,
        ways: &'a [(String, String)],
        style: Option<usize>,
    ) -> impl Iterator<Item = &'a str> {
        ways.iter()
            .enumerate()
            .filter(|(n, (_, when))| *n == 0 || !matches!(when.as_str(), "" | "0"))
            .filter(move |(_, (before, _))| before.split('@').any(|a| self.somewhere(a, style)))
            .flat_map(|(_, (_, when))| when.split('@'))
            .filter(move |a| self.somewhere(a, style))
    }

    pub fn can_activate(&self, ways: &[(String, String)], style: Option<usize>) -> bool {
        self.alive(ways, style).next().is_some()
    }

    /// Whether it asks for something particular to this race, such as its
    /// season or its direction.
    pub fn asks_for_this(&self, ways: &[(String, String)], style: Option<usize>) -> bool {
        self.alive(ways, style).any(|alternative| {
            let mut parts = alternative.split('&').filter_map(split);
            parts.any(|p| PARTICULAR.contains(&p.0))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn can(condition: &str) -> bool {
        let ways = [(String::new(), condition.to_owned())];
        hand_made().can_activate(&ways, Some(1))
    }

    #[test]
    fn the_race_and_its_course_are_checked() {
        for yes in [
            "season==1",
            "rotation==1",
            "track_id==10005",
            "is_basis_distance==1",
            "phase==0&slope==1",
            "phase==1&down_slope_random==1",
            "corner==4&phase>=2",
            "straight_front_type==2&phase==1",
            "order_rate<=40&phase_random==1",
            "season==2@weather==1",
        ] {
            assert!(can(yes), "{yes}");
        }
        for no in [
            "season==2",
            "rotation==2",
            "ground_condition==3",
            "distance_type==2",
            "phase>=2&slope==2",
            "phase==0&corner!=0&remain_distance<=200",
            "running_style==3&phase==1",
        ] {
            assert!(!can(no), "{no}");
        }
    }

    #[test]
    #[ignore = "needs the game's database"]
    fn announced_meetings_find_their_course() {
        use crate::upcoming::Meeting;
        let db = rusqlite::Connection::open(std::env::var("UMAHELPER_MDB").unwrap()).unwrap();
        let meeting = |track: &str, meters, inout| Meeting {
            cup: "Test Cup".into(),
            track: track.into(),
            dirt: false,
            meters,
            turn: 1,
            inout,
            season: 4,
            weather: 1,
            ground: 1,
        };
        let found = announced_races(
            &db,
            &Layouts::default(),
            &[meeting("Nakayama", 2500, 2), meeting("Atlantis", 2000, 0)],
            &[],
        );
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].course, found[0].name.as_str()),
            (10506, "Upcoming Test Cup")
        );
    }

    /// How long all the races take, for one running style.
    #[test]
    #[ignore = "needs the game's database"]
    fn every_race_is_counted_quickly() {
        use crate::deck::{Build, Suits, suits};
        let path = std::env::var("UMAHELPER_MDB").unwrap();
        let db = rusqlite::Connection::open(path).unwrap();
        let skills = crate::skills::read(&db).unwrap();
        let count = install(&db, &Layouts::default(), &[]).unwrap();
        let started = std::time::Instant::now();
        let mut works = 0;
        for race in all() {
            let build = Build {
                track: Some(race.track),
                distance: Some(race.distance),
                style: Some(2),
                event: Some(race.id),
            };
            works += skills
                .iter()
                .filter(|(_, s)| s.rarity <= 2)
                .filter(|(id, _)| suits(&skills, **id, build) != Suits::No)
                .count();
        }
        println!("{count} races, {works} in {:?}", started.elapsed());
    }

    /// `UMAHELPER_MDB=master.mdb cargo test -- --ignored counts_for_each_race --nocapture`
    #[test]
    #[ignore = "needs the game's database"]
    fn counts_for_each_race() {
        use crate::deck::{Build, Suits, suits};
        let path = std::env::var("UMAHELPER_MDB").unwrap();
        let db = rusqlite::Connection::open(path).unwrap();
        let skills = crate::skills::read(&db).unwrap();
        // Skills that support cards hint.
        let mut query = db
            .prepare(
                "select distinct hint_value_1 from single_mode_hint_gain
                 where hint_gain_type = 0 and support_card_id > 0",
            )
            .unwrap();
        let hinted: Vec<u32> = query
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for race in all() {
            for style in 0..4 {
                let build = Build {
                    track: Some(race.track),
                    distance: Some(race.distance),
                    style: Some(style),
                    event: Some(race.id),
                };
                let of = |want| {
                    let found = hinted
                        .iter()
                        .filter(|&&id| suits(&skills, id, build) == want);
                    found.map(|id| skills[id].name.clone()).collect::<Vec<_>>()
                };
                let (tailored, plain) = (of(Suits::Tailored), of(Suits::Yes));
                println!(
                    "{} style {style}: {} of {} work, {} made for it: {tailored:?}",
                    race.name,
                    tailored.len() + plain.len(),
                    hinted.len(),
                    tailored.len(),
                );
            }
        }
    }
}
