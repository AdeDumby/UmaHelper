//! The rules behind the deck builder: which skills can work in the race being
//! built for, what a deck adds up to, and which cards may go in together.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    card_list,
    cards::{Card, Cards},
    race,
    skills::{Skill, Skills},
    trainees::GROUPS,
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
    /// A particular race, by its id (see `race::all`).
    #[serde(default)]
    pub event: Option<u32>,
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
/// Alternatives are split by `@`, and the parts of one by `&`. With `placed`,
/// it also has to suit where the style usually runs.
fn possible(condition: &str, track: usize, distance: usize, style: usize, placed: bool) -> bool {
    condition.split('@').any(|alternative| {
        let race = alternative.split('&').all(|part| {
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
        });
        race && !(placed && out_of_place(alternative, style))
    })
}

/// Whether a style is seldom where this asks her to be. A Front Runner is
/// seldom in the back half of the field, and an End Closer is seldom near the
/// front before the late race. `order_rate` is how far back she is, in percent.
fn out_of_place(condition: &str, style: usize) -> bool {
    let number = |part: &str, name: &str| {
        part.strip_prefix(name)
            .and_then(|rest| rest.parse::<u32>().ok())
    };
    let parts = || condition.split('&');
    match style {
        0 => parts().any(|p| {
            [">=", ">"]
                .iter()
                .any(|op| number(p, &format!("order_rate{op}")).is_some_and(|n| n >= 50))
        }),
        3 => {
            let early = parts()
                .any(|p| p.starts_with("phase") && (p.ends_with("==0") || p.ends_with("==1")));
            let ahead = parts()
                .any(|p| p == "order==1" || number(p, "order_rate<=").is_some_and(|n| n <= 40));
            early && ahead
        }
        _ => false,
    }
}

/// The races a skill can work in, from its ways of activating, each a
/// precondition and a condition. All but the first may be empty. The second
/// mask is those of them where the running style makes it unlikely.
pub fn fits(ways: &[(String, String)]) -> (u32, u32) {
    let within = |placed| {
        races(|t, d, s| {
            ways.iter().enumerate().any(|(n, (before, when))| {
                (n == 0 || !matches!(when.as_str(), "" | "0"))
                    && possible(before, t, d, s, placed)
                    && possible(when, t, d, s, placed)
            })
        })
    };
    let game = within(false);
    (game, game & !within(true))
}

/// Says which styles, distances or tracks a skill is no use to.
pub fn limits(skill: &Skill) -> Option<String> {
    let fits = skill.fits?;
    let usable = fits & !skill.rarely.unwrap_or(0);
    let mut notes = Vec::new();
    // Style first, then distance, then track.
    for (group, (_, names)) in GROUPS.into_iter().enumerate().rev() {
        let at = |value| {
            let mut build = Build::default();
            *[&mut build.track, &mut build.distance, &mut build.style][group] = Some(value);
            build.mask()
        };
        let works = |mask: u32| -> Vec<&str> {
            let values = names.iter().enumerate();
            let kept = values.filter(|&(value, _)| mask & at(value) != 0);
            kept.map(|(_, &name)| name).collect()
        };
        let (game, likely) = (works(fits), works(usable));
        if game.len() < names.len() {
            notes.push(format!("{} only", game.join(" or ")));
        }
        let seldom: Vec<&str> = game.into_iter().filter(|n| !likely.contains(n)).collect();
        if !seldom.is_empty() {
            notes.push(format!("not for {}", seldom.join(" or ")));
        }
    }
    (!notes.is_empty()).then(|| format!("({})", notes.join(", ")))
}

/// For a skill that only works for some styles or distances (`group` 1 or 2 of
/// `trainees::GROUPS`): whether it works for this value of them. `None` for a skill that
/// isn't limited in that respect.
pub fn tailored_to(skill: &Skill, group: usize, value: usize) -> Option<bool> {
    let fits = skill.fits? & !skill.rarely.unwrap_or(0);
    let at = |v| {
        let mut build = Build::default();
        *[&mut build.track, &mut build.distance, &mut build.style][group] = Some(v);
        build.mask()
    };
    let count = GROUPS.get(group)?.1.len();
    (0..count)
        .any(|v| fits & at(v) == 0)
        .then(|| fits & at(value) != 0)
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
    let Some(skill) = skills.get(&id) else {
        return Suits::Yes;
    };
    let Some(fits) = skill.fits else {
        return Suits::Yes;
    };
    if fits & !skill.rarely.unwrap_or(0) & build.mask() == 0 {
        return Suits::No;
    }
    let race = build.event.and_then(race::find);
    if let (Some(race), Some(ways)) = (race, &skill.when) {
        if !race.can_activate(ways, build.style) {
            return Suits::No;
        }
        if race.asks_for_this(ways, build.style) {
            return Suits::Tailored;
        }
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
    /// The card already in the deck that shows someone this one also shows.
    pub fn clash<'a>(&self, cards: &'a Cards, card: &Card) -> Option<&'a Card> {
        self.cards
            .iter()
            .filter_map(|&id| cards.all.iter().find(|c| c.id == id))
            .find(|other| {
                other.id != card.id && card.characters.iter().any(|c| other.characters.contains(c))
            })
    }

    /// Takes out any card that shows this character, who is being trained.
    pub fn leave_out(&mut self, cards: &Cards, character: u32) {
        self.cards.retain(|&id| {
            let card = cards.all.iter().find(|c| c.id == id);
            card.is_none_or(|c| !c.characters.contains(&character))
        });
    }

    /// Adds a card, or takes it out if it is already in. A borrowed card
    /// replaces the other borrowed one, as the game only allows one.
    pub fn toggle(&mut self, cards: &Cards, id: u32) -> Result<(), Refused> {
        if let Some(at) = self.cards.iter().position(|&c| c == id) {
            self.cards.remove(at);
            return Ok(());
        }
        let Some(card) = cards.all.iter().find(|c| c.id == id) else {
            return Ok(());
        };
        let borrowed = !cards.owned.contains_key(&id);
        let other = self
            .cards
            .iter()
            .position(|c| borrowed && !cards.owned.contains_key(c));
        // The one being replaced doesn't count against it.
        let mut rest = self.clone();
        if let Some(at) = other {
            rest.cards.remove(at);
        }
        if let Some(clash) = rest.clash(cards, card) {
            return Err(Refused::SameUma(clash.id));
        }
        match other {
            Some(at) => self.cards[at] = id,
            None if self.cards.len() < SIZE => self.cards.push(id),
            None => return Err(Refused::Full),
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Full,
    /// This card in the deck already shows one of the same Umas.
    SameUma(u32),
}

/// How many decks can be saved for each Uma.
pub const SAVED_PER_UMA: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDeck {
    pub name: String,
    pub build: Build,
    pub cards: Vec<u32>,
}

/// The saved decks, by trainee id.
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library(BTreeMap<u32, Vec<SavedDeck>>);

impl Library {
    pub fn of(&self, trainee: u32) -> &[SavedDeck] {
        self.0.get(&trainee).map_or(&[], Vec::as_slice)
    }

    /// Saves the deck for its trainee, under the first free number. Returns
    /// false if she has no room left, or the deck has nobody or no cards.
    pub fn add(&mut self, deck: &Deck) -> bool {
        let Some(trainee) = deck.trainee else {
            return false;
        };
        if deck.cards.is_empty() || self.of(trainee).len() >= SAVED_PER_UMA {
            return false;
        }
        let list = self.0.entry(trainee).or_default();
        let name = (1..)
            .map(|n| format!("Deck {n}"))
            .find(|name| list.iter().all(|d| &d.name != name))
            .unwrap_or_default();
        list.push(SavedDeck {
            name,
            build: deck.build,
            cards: deck.cards.clone(),
        });
        true
    }

    /// Every saved deck with who it is for and its number in her list.
    pub fn all(&self) -> impl Iterator<Item = (u32, usize, &SavedDeck)> {
        self.0.iter().flat_map(|(&trainee, list)| {
            list.iter()
                .enumerate()
                .map(move |(index, deck)| (trainee, index, deck))
        })
    }

    pub fn get_mut(&mut self, trainee: u32, index: usize) -> Option<&mut SavedDeck> {
        self.0.get_mut(&trainee)?.get_mut(index)
    }

    pub fn remove(&mut self, trainee: u32, index: usize) {
        if let Some(list) = self.0.get_mut(&trainee)
            && index < list.len()
        {
            list.remove(index);
        }
    }
}

/// What a deck's boosts come to, each with whether it's a percentage.
#[derive(Debug, Default)]
pub struct Totals {
    /// Boosts that count whatever is trained, added up over the deck.
    pub deck: BTreeMap<String, (i32, bool)>,
    /// Boosts that only work for their own card, or on a training the card
    /// is at: each card's value, in the deck's order.
    pub cards: BTreeMap<String, (Vec<Option<i32>>, bool)>,
}

/// Whether a boost counts for the whole run wherever its card is: the race and
/// fan bonuses, and the stats the trainee starts with.
fn counts_for_the_deck(name: &str) -> bool {
    matches!(
        name,
        "Race Bonus"
            | "Fan Bonus"
            | "Initial Speed"
            | "Initial Stamina"
            | "Initial Power"
            | "Initial Guts"
            | "Initial Wit"
    )
}

/// Every boost the deck's cards have, at the levels they are used at.
pub fn totals(cards: &Cards, deck: &[u32]) -> Totals {
    let chosen: Vec<&Card> = deck
        .iter()
        .filter_map(|&id| cards.all.iter().find(|c| c.id == id))
        .collect();
    let mut totals = Totals::default();
    for name in card_list::boost_names(&cards.all) {
        let values: Vec<Option<(i32, bool)>> = chosen
            .iter()
            .map(|card| {
                let level = card_list::level(card, cards.owned.get(&card.id));
                card_list::boost(card, name, level)
            })
            .collect();
        let Some(&(_, percent)) = values.iter().flatten().next() else {
            continue;
        };
        let values = values.into_iter().map(|v| v.map(|v| v.0));
        if counts_for_the_deck(name) {
            let sum = values.flatten().sum();
            totals.deck.insert(name.to_owned(), (sum, percent));
        } else {
            totals
                .cards
                .insert(name.to_owned(), (values.collect(), percent));
        }
    }
    totals
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_for_one_style_is_tailored_to_it() {
        let front = Skill {
            fits: Some(
                Build {
                    style: Some(0),
                    ..Build::default()
                }
                .mask(),
            ),
            ..Skill::default()
        };
        assert_eq!(tailored_to(&front, 2, 0), Some(true));
        assert_eq!(tailored_to(&front, 2, 3), Some(false));
        // Not limited by distance.
        assert_eq!(tailored_to(&front, 1, 0), None);
    }

    fn build(distance: usize, style: usize) -> Build {
        Build {
            track: None,
            distance: Some(distance),
            style: Some(style),
            event: None,
        }
    }

    fn skill(ways: &[(&str, &str)]) -> Skills {
        let ways: Vec<(String, String)> = ways
            .iter()
            .map(|&(a, b)| (a.to_owned(), b.to_owned()))
            .collect();
        let (fits, rarely) = fits(&ways);
        let skill = crate::skills::Skill {
            name: String::new(),
            description: String::new(),
            rarity: 1,
            fits: Some(fits),
            rarely: Some(rarely),
            when: Some(ways),
            stats: None,
            icon: 0,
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

        // The database writes some missing second ways as 0.
        let one = skill(&[("", "running_style==2"), ("", "0")]);
        assert_eq!(suits(&one, 1, build(0, 0)), Suits::No);

        let not_medium = skill(&[("", "distance_type!=3")]);
        assert_eq!(suits(&not_medium, 1, build(2, 0)), Suits::No);
        assert_eq!(suits(&not_medium, 1, build(3, 0)), Suits::Tailored);
    }

    #[test]
    fn counts_of_other_runners_are_not_the_players_style() {
        let crowd = skill(&[("", "running_style_count_same_rate>=40")]);
        assert_eq!(suits(&crowd, 1, build(0, 0)), Suits::Yes);
    }

    #[test]
    fn placement_rules_out_what_the_game_allows() {
        let back = skill(&[("", "phase==1&order_rate>=50")]);
        assert_eq!(suits(&back, 1, build(1, 0)), Suits::No);
        assert_eq!(suits(&back, 1, build(1, 2)), Suits::Yes);
        assert_eq!(limits(&back[&1]).unwrap(), "(not for Front)");

        let ahead = skill(&[("", "phase_random==1&order_rate<=40")]);
        assert_eq!(suits(&ahead, 1, build(1, 3)), Suits::No);
        assert_eq!(suits(&ahead, 1, build(1, 1)), Suits::Yes);

        let closer = skill(&[("", "running_style==4&distance_type==2")]);
        assert_eq!(limits(&closer[&1]).unwrap(), "(End only, Mile only)");
    }

    /// `UMAHELPER_MDB=master.mdb cargo test -- --ignored named_in_descriptions`
    #[test]
    #[ignore = "needs the game's database"]
    fn limits_named_in_descriptions_are_followed() {
        let path = std::env::var("UMAHELPER_MDB").unwrap();
        let db = rusqlite::Connection::open(path).unwrap();
        let skills = crate::skills::read(&db).unwrap();
        let named = [
            ("(Sprint)", Some(0), None),
            ("(Mile)", Some(1), None),
            ("(Medium)", Some(2), None),
            ("(Long)", Some(3), None),
            ("(Front Runner)", None, Some(0)),
            ("(Pace Chaser)", None, Some(1)),
            ("(Late Surger)", None, Some(2)),
            ("(End Closer)", None, Some(3)),
        ];
        let mut wrong = Vec::new();
        let mut checked = 0;
        for (id, skill) in &skills {
            for (tag, distance, style) in named {
                if !skill.description.contains(tag) {
                    continue;
                }
                checked += 1;
                for d in 0..DISTANCES {
                    for s in 0..STYLES {
                        let named_here =
                            distance.is_none_or(|x| x == d) && style.is_none_or(|x| x == s);
                        if !named_here && suits(&skills, *id, build(d, s)) != Suits::No {
                            wrong.push((skill.name.clone(), tag, d, s));
                        }
                    }
                }
            }
        }
        println!("{checked} skills checked");
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn nobody_appears_twice_in_a_deck() {
        let dir = tempfile::tempdir().unwrap();
        let mut cards = Cards::open(dir.path()).unwrap();
        let card = |id, characters: &[u32]| Card {
            id,
            character: String::new(),
            title: String::new(),
            rarity: 3,
            kind: crate::cards::Kind::Speed,
            released: 0,
            effects: Vec::new(),
            unique: None,
            hints: Vec::new(),
            events: Vec::new(),
            characters: characters.to_vec(),
        };
        cards.all = vec![card(1, &[1001]), card(2, &[1002, 1001]), card(3, &[1002])];
        for id in 1..=3 {
            let owned = crate::cards::Owned {
                limit_break: 0,
                level: 1,
            };
            cards.owned.insert(id, owned);
        }
        let mut deck = Deck::default();
        assert_eq!(deck.toggle(&cards, 1), Ok(()));
        // A group card shares one of its members.
        assert_eq!(deck.toggle(&cards, 2), Err(Refused::SameUma(1)));
        assert_eq!(deck.toggle(&cards, 3), Ok(()));
        deck.leave_out(&cards, 1001);
        assert_eq!(deck.cards, [3]);
    }

    #[test]
    fn each_uma_keeps_ten_decks() {
        let mut library = Library::default();
        let mut deck = Deck {
            trainee: Some(100101),
            build: build(1, 2),
            cards: vec![30001],
        };
        for _ in 0..SAVED_PER_UMA {
            assert!(library.add(&deck));
        }
        assert!(!library.add(&deck));
        // A freed number is used again.
        library.remove(100101, 2);
        assert!(library.add(&deck));
        assert_eq!(library.of(100101).last().unwrap().name, "Deck 3");
        deck.trainee = Some(100201);
        assert!(library.add(&deck));
        deck.trainee = None;
        assert!(!library.add(&deck));

        let text = serde_json::to_string(&library).unwrap();
        assert_eq!(serde_json::from_str::<Library>(&text).unwrap(), library);
    }
}
