//! Particular races, and whether a skill's conditions can come true in one.
//! The course is walked a metre at a time, looking for a place where every
//! condition about the course holds. What depends on the other runners is
//! taken to be possible.

pub struct Race {
    pub id: u16,
    pub name: &'static str,
    pub details: &'static str,
    /// As `trainees::GROUPS` numbers them.
    pub track: usize,
    pub distance: usize,
    meters: u32,
    /// The rest as the game's database numbers them.
    track_id: u32,
    rotation: u32,
    season: u32,
    weather: u32,
    ground_condition: u32,
    /// Where each corner starts and ends, with its number. The last one is
    /// the final corner.
    corners: &'static [(u32, u32, u32)],
    uphill: &'static [(u32, u32)],
    downhill: &'static [(u32, u32)],
}

/// The layout is read off the game's course chart, so ends are near, not exact.
pub const RACES: &[Race] = &[Race {
    id: 23,
    name: "CM23 Pisces Cup 2",
    details: "Nakayama 2000m, right-handed, spring, sunny, firm",
    track: 0,
    distance: 2,
    meters: 2000,
    track_id: 10005,
    rotation: 1,
    season: 1,
    weather: 1,
    ground_condition: 1,
    corners: &[
        (375, 625, 1),
        (625, 875, 2),
        (1200, 1450, 3),
        (1450, 1690, 4),
    ],
    uphill: &[(125, 232), (325, 520), (1817, 1934)],
    downhill: &[(542, 1023)],
}];

/// Where a course's corners and slopes are, in metres.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// Start, end and number of each corner; the last is the final corner.
    pub corners: &'static [(u32, u32, u32)],
    pub uphill: &'static [(u32, u32)],
    pub downhill: &'static [(u32, u32)],
}

/// The layout of a course that has been entered, if it has.
pub fn layout_of(track_id: u32, meters: u32, track: usize) -> Option<Layout> {
    let race = RACES
        .iter()
        .find(|r| r.track_id == track_id && r.meters == meters && r.track == track)?;
    Some(Layout {
        corners: race.corners,
        uphill: race.uphill,
        downhill: race.downhill,
    })
}

/// The particular race that is run on this course, if it has been entered.
pub fn event_for(track_id: u32, meters: u32, track: usize) -> Option<u16> {
    let race = RACES
        .iter()
        .find(|r| r.track_id == track_id && r.meters == meters && r.track == track)?;
    Some(race.id)
}

pub fn find(id: u16) -> Option<&'static Race> {
    RACES.iter().find(|r| r.id == id)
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
        let number = |have: u32| Some(compare(have, op, value));
        // Back straights lie between corners.
        let first = self.corners.first().map_or(0, |c| c.0);
        let front = corner == 0 && (at < first || at >= final_end);
        match name {
            "ground_type" => number(self.track as u32 + 1),
            "distance_type" => number(self.distance as u32 + 1),
            "track_id" => number(self.track_id),
            "rotation" => number(self.rotation),
            "season" => number(self.season),
            "weather" => number(self.weather),
            "ground_condition" => number(self.ground_condition),
            "is_basis_distance" => flag(self.meters.is_multiple_of(400)),
            // Champions Meetings are run as top grade races.
            "grade" => number(100),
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
            "slope" => number(if within(self.uphill) {
                1
            } else if within(self.downhill) {
                2
            } else {
                0
            }),
            "up_slope_random" => flag(within(self.uphill)),
            "down_slope_random" => flag(within(self.downhill)),
            "distance_rate" => number(at * 100 / self.meters),
            "distance_rate_after_random" => Some(at * 100 / self.meters >= value),
            "remain_distance" => number(self.meters - at),
            "is_lastspurt" => flag(phase >= 2),
            _ => None,
        }
    }

    /// Whether this set of conditions, joined by `&`, can all be true at once.
    fn somewhere(&self, alternative: &str, style: Option<usize>) -> bool {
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
        RACES[0].can_activate(&ways, Some(1))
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
        for race in RACES {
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
