//! The Team Trials team: five races, three Umas in each, and nobody twice.

use serde::{Deserialize, Serialize};

use crate::trainees::{Aptitudes, Trainees};

pub const PER_RACE: usize = 3;
const A: u8 = 7;

/// The five races, each with its track and distance as `trainees::GROUPS`
/// numbers them. The dirt race is run over a mile.
pub const RACES: [(&str, usize, usize); 5] = [
    ("Sprint", 0, 0),
    ("Mile", 0, 1),
    ("Medium", 0, 2),
    ("Long", 0, 3),
    ("Dirt", 1, 1),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub trainee: u32,
    /// Running style, counting from Front.
    pub style: usize,
    /// The Stable Uma it is, when picked from there.
    #[serde(default)]
    pub uma: Option<u64>,
    /// Hers, as the Stable had them when she was picked.
    #[serde(default)]
    pub aptitudes: Option<Aptitudes>,
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    /// In the order of `RACES`.
    races: [Vec<Member>; 5],
}

/// Whether she has at least A for both the track and the distance.
pub fn suited(aptitudes: &Aptitudes, race: usize) -> bool {
    let (_, track, distance) = RACES[race];
    aptitudes.track[track] >= A && aptitudes.distance[distance] >= A
}

/// The style she is best at, the earlier one if two are as good.
pub fn best_style(aptitudes: Option<&Aptitudes>) -> usize {
    let Some(aptitudes) = aptitudes else { return 0 };
    let grades = aptitudes.style;
    (0..grades.len())
        .max_by_key(|&i| (grades[i], grades.len() - i))
        .unwrap_or(0)
}

impl Team {
    pub fn race(&self, race: usize) -> &[Member] {
        &self.races[race]
    }

    pub fn open(&self, race: usize) -> bool {
        self.races[race].len() < PER_RACE
    }

    pub fn count(&self) -> usize {
        self.races.iter().map(Vec::len).sum()
    }

    /// Whether this character is running somewhere, in any outfit.
    pub fn has(&self, umas: &Trainees, character: u32) -> bool {
        let mut members = self.races.iter().flatten();
        members.any(|m| {
            umas.get(m.trainee)
                .is_some_and(|t| t.character() == character)
        })
    }

    /// Returns false if the race is full or she is already in the team.
    pub fn add(
        &mut self,
        umas: &Trainees,
        race: usize,
        trainee: u32,
        uma: Option<u64>,
        aptitudes: Option<&Aptitudes>,
    ) -> bool {
        let Some(her) = umas.get(trainee) else {
            return false;
        };
        if !self.open(race) || self.has(umas, her.character()) {
            return false;
        }
        let aptitudes = aptitudes.or(her.aptitudes.as_ref()).copied();
        self.races[race].push(Member {
            trainee,
            style: best_style(aptitudes.as_ref()),
            uma,
            aptitudes,
        });
        true
    }

    pub fn set_style(&mut self, race: usize, place: usize, style: usize) {
        if let Some(member) = self.races[race].get_mut(place) {
            member.style = style;
        }
    }

    pub fn remove(&mut self, race: usize, place: usize) {
        if place < self.races[race].len() {
            self.races[race].remove(place);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suits_a_race_with_two_as() {
        let aptitudes = Aptitudes {
            track: [7, 2],
            distance: [1, 8, 7, 6],
            style: [4, 7, 7, 2],
        };
        let suited: Vec<bool> = (0..RACES.len()).map(|r| suited(&aptitudes, r)).collect();
        assert_eq!(suited, [false, true, true, false, false]);
        assert_eq!(best_style(Some(&aptitudes)), 1);
    }
}
