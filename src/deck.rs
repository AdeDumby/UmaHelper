//! The rules behind the deck builder: which skills can work in the race being
//! built for, what a deck adds up to, and which cards may go in together.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    card_list,
    cards::{Card, Cards},
    skills::Skills,
};

pub const SIZE: usize = 6;
/// The deck's Race Bonus that guides suggest for the current scenario.
pub const RACE_BONUS_TARGET: i32 = 34;

const TRACKS: usize = 2;
const DISTANCES: usize = 4;
const STYLES: usize = 4;

/// The race a deck is for. `None` means any. Numbers count from 0, in the
/// order of `trainees::GROUPS`.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
    pub track: Option<usize>,
    pub distance: Option<usize>,
    pub style: Option<usize>,
}

fn bit(track: usize, distance: usize, style: usize) -> u32 {
    1 << ((track * DISTANCES + distance) * STYLES + style)
}

/// The races matching the parts that `keep` accepts.
fn races(keep: impl Fn(usize, usize, usize) -> bool) -> u32 {
    let mut mask = 0;
    for track in 0..TRACKS {
        for distance in 0..DISTANCES {
            for style in 0..STYLES {
                if keep(track, distance, style) {
                    mask |= bit(track, distance, style);
                }
            }
        }
    }
    mask
}

impl Build {
    /// One bit for each race it covers.
    pub fn mask(self) -> u32 {
        races(|t, d, s| {
            self.track.is_none_or(|x| x == t)
                && self.distance.is_none_or(|x| x == d)
                && self.style.is_none_or(|x| x == s)
        })
    }
}

/// Whether a condition as the database writes it can hold in this race.
/// Alternatives are split by `@`, and the parts of one by `&`. Only the parts
/// about the race itself are looked at.
fn possible(condition: &str, track: usize, distance: usize, style: usize) -> bool {
    condition.split('@').any(|alternative| {
        alternative.split('&').all(|part| {
            for (name, value) in [
                ("ground_type", track),
                ("distance_type", distance),
                ("running_style", style),
            ] {
                let Some(rest) = part.strip_prefix(name) else {
                    continue;
                };
                // The database counts from 1.
                let code = (value + 1).to_string();
                if let Some(wanted) = rest.strip_prefix("==") {
                    return wanted == code;
                }
                if let Some(unwanted) = rest.strip_prefix("!=") {
                    return unwanted != code;
                }
            }
            true
        })
    })
}

/// The races a skill can work in, from its ways of activating, each a
/// precondition and a condition. All but the first may be empty.
pub fn fits(ways: &[(String, String)]) -> u32 {
    races(|t, d, s| {
        ways.iter().enumerate().any(|(n, (before, when))| {
            (n == 0 || !when.is_empty()) && possible(before, t, d, s) && possible(when, t, d, s)
        })
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suits {
    /// It can't work in this race.
    No,
    /// It works here as it does anywhere.
    Yes,
    /// It works here, and is limited to some styles, distances or tracks
    /// that were asked for.
    Tailored,
}

pub fn suits(skills: &Skills, id: u32, build: Build) -> Suits {
    let Some(fits) = skills.get(&id).and_then(|s| s.fits) else {
        return Suits::Yes;
    };
    if fits & build.mask() == 0 {
        return Suits::No;
    }
    // Limited in one respect: some value of it never fits.
    let limited = |of: fn(Build, usize) -> Build, count| {
        (0..count).any(|value| fits & of(Build::default(), value).mask() == 0)
    };
    let tailored = build.style.is_some()
        && limited(
            |b, v| Build {
                style: Some(v),
                ..b
            },
            STYLES,
        )
        || build.distance.is_some()
            && limited(
                |b, v| Build {
                    distance: Some(v),
                    ..b
                },
                DISTANCES,
            )
        || build.track.is_some()
            && limited(
                |b, v| Build {
                    track: Some(v),
                    ..b
                },
                TRACKS,
            );
    if tailored {
        Suits::Tailored
    } else {
        Suits::Yes
    }
}

/// A card's skills that can work in the race, tailored ones first.
pub fn card_skills(cards: &Cards, card: &Card, build: Build) -> Vec<(u32, Suits)> {
    let mut all: BTreeSet<u32> = card_list::event_skills(card, &cards.choices);
    all.extend(&card.hints);
    let mut list: Vec<(u32, Suits)> = all
        .into_iter()
        .map(|id| (id, suits(&cards.skills, id, build)))
        .filter(|&(_, suits)| suits != Suits::No)
        .collect();
    list.sort_by_key(|&(_, suits)| suits != Suits::Tailored);
    list
}

/// A deck being put together, as saved between runs.
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Deck {
    pub trainee: Option<u32>,
    pub build: Build,
    pub cards: Vec<u32>,
}

impl Deck {
    /// Adds a card, or takes it out if it is already in. A card replaces one
    /// of the same character, and a borrowed card replaces the other borrowed
    /// one, as the game only allows one. Returns false if there is no room.
    pub fn toggle(&mut self, cards: &Cards, id: u32) -> bool {
        if let Some(at) = self.cards.iter().position(|&c| c == id) {
            self.cards.remove(at);
            return true;
        }
        let character = |id: u32| cards.all.iter().find(|c| c.id == id).map(|c| &c.character);
        let borrowed = !cards.owned.contains_key(&id);
        let replaced = self.cards.iter().position(|&other| {
            character(other) == character(id) || borrowed && !cards.owned.contains_key(&other)
        });
        match replaced {
            Some(at) => self.cards[at] = id,
            None if self.cards.len() < SIZE => self.cards.push(id),
            None => return false,
        }
        true
    }
}

/// One boost over a whole deck.
#[derive(Debug, PartialEq, Eq)]
pub enum Total {
    Sum(i32),
    /// Boosts that only mean something card by card.
    Each(Vec<i32>),
}

/// Every boost the deck's cards have, at the levels they are used at.
pub fn totals(cards: &Cards, deck: &[u32]) -> BTreeMap<String, (Total, bool)> {
    let mut totals = BTreeMap::new();
    let chosen: Vec<&Card> = deck
        .iter()
        .filter_map(|&id| cards.all.iter().find(|c| c.id == id))
        .collect();
    for name in card_list::boost_names(&cards.all) {
        let values: Vec<(i32, bool)> = chosen
            .iter()
            .filter_map(|card| {
                let level = card_list::level(card, cards.owned.get(&card.id));
                card_list::boost(card, name, level)
            })
            .collect();
        let Some(&(_, percent)) = values.first() else {
            continue;
        };
        let values = values.into_iter().map(|v| v.0);
        // These two work on one card's own training, not the deck's.
        let total = if matches!(name, "Friendship Bonus" | "Specialty Priority") {
            Total::Each(values.collect())
        } else {
            Total::Sum(values.sum())
        };
        totals.insert(name.to_owned(), (total, percent));
    }
    totals
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(distance: usize, style: usize) -> Build {
        Build {
            track: None,
            distance: Some(distance),
            style: Some(style),
        }
    }

    fn skill(ways: &[(&str, &str)]) -> Skills {
        let ways: Vec<(String, String)> = ways
            .iter()
            .map(|&(a, b)| (a.to_owned(), b.to_owned()))
            .collect();
        let skill = crate::skills::Skill {
            name: String::new(),
            description: String::new(),
            rarity: 1,
            fits: Some(fits(&ways)),
        };
        Skills::from([(1, skill)])
    }

    #[test]
    fn a_skill_is_kept_only_where_it_can_work() {
        let pace = skill(&[("", "running_style==2&phase==1")]);
        assert_eq!(suits(&pace, 1, build(1, 1)), Suits::Tailored);
        assert_eq!(suits(&pace, 1, build(1, 0)), Suits::No);
        // With no style asked for, it isn't special.
        assert_eq!(suits(&pace, 1, Build::default()), Suits::Yes);

        let any = skill(&[("", "corner!=0")]);
        assert_eq!(suits(&any, 1, build(0, 3)), Suits::Yes);

        // Either way of activating is enough.
        let both = skill(&[
            ("", "distance_type==3&order<=2@distance_type==4"),
            ("", "distance_type==1"),
        ]);
        assert_eq!(suits(&both, 1, build(0, 0)), Suits::Tailored);
        assert_eq!(suits(&both, 1, build(1, 0)), Suits::No);

        let not_medium = skill(&[("", "distance_type!=3")]);
        assert_eq!(suits(&not_medium, 1, build(2, 0)), Suits::No);
        assert_eq!(suits(&not_medium, 1, build(3, 0)), Suits::Tailored);
    }

    #[test]
    fn counts_of_other_runners_are_not_the_players_style() {
        let crowd = skill(&[("", "running_style_count_same_rate>=40")]);
        assert_eq!(suits(&crowd, 1, build(0, 0)), Suits::Yes);
    }
}
