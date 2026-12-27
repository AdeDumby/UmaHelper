//! Searching and ordering the cards by what they can do: their boosts (the
//! numbers, such as Friendship Bonus) and their skills.

use std::{cmp::Ordering, collections::BTreeSet};

use crate::{
    cards::{Card, Owned},
    deck,
    events::{self, Events},
    skill_score,
    skills::{self, Skills},
    trainees,
};

/// The level a card's numbers are read at: yours, or the highest there is for
/// one you don't have.
pub fn level(card: &Card, owned: Option<&Owned>) -> u8 {
    owned.map_or_else(|| card.level_cap(4), |o| o.level)
}

/// A boost's value at a level, the card's unique bonus included, and whether
/// it's a percentage. `None` if the card doesn't have it there.
pub fn boost(card: &Card, name: &str, level: u8) -> Option<(i32, bool)> {
    let effect = card.effects.iter().find(|e| e.name == name);
    let own = effect.and_then(|e| Some((e.at(level)?, e.percent)));
    let unique = card.unique.as_ref().filter(|u| level >= u.level);
    let extra = unique.and_then(|u| u.bonuses.iter().find(|b| b.0 == name));
    match (own, extra) {
        (None, None) => None,
        (Some((value, percent)), extra) => Some((value + extra.map_or(0, |e| e.1), percent)),
        (None, Some(&(_, value, percent))) => Some((value, percent)),
    }
}

/// Every boost any card has, by name.
pub fn boost_names(cards: &[Card]) -> BTreeSet<&str> {
    let names = cards.iter().flat_map(|c| {
        let unique = c.unique.iter().flat_map(|u| &u.bonuses);
        let own = c.effects.iter().map(|e| e.name.as_str());
        own.chain(unique.map(|b| b.0.as_str()))
    });
    names.collect()
}

/// The skills a card's events can give, as far as they are known.
pub fn event_skills(card: &Card, choices: &Events) -> BTreeSet<u32> {
    card.events
        .iter()
        .filter_map(|e| choices.get(&e.id))
        .flat_map(|e| &e.choices)
        .flat_map(|c| events::skills_in(&c.effect))
        .collect()
}

/// Every skill a card can give, from training or events.
fn all_skills(card: &Card, choices: &Events) -> BTreeSet<u32> {
    let mut all = event_skills(card, choices);
    all.extend(&card.hints);
    all
}

/// Whether most of the card's skills that are tailored to a style or a distance (`group` 1
/// or 2 of `trainees::GROUPS`) are tailored to this one: it has some, and no other value
/// has more.
pub fn leans(card: &Card, skills: &Skills, choices: &Events, group: usize, value: usize) -> bool {
    let count = trainees::GROUPS.get(group).map_or(0, |g| g.1.len());
    let mut counts = vec![0_usize; count];
    for skill in all_skills(card, choices)
        .into_iter()
        .filter_map(|id| skills.get(&id))
    {
        for (v, n) in counts.iter_mut().enumerate() {
            if deck::tailored_to(skill, group, v) == Some(true) {
                *n += 1;
            }
        }
        // A skill that isn't limited counts for nothing.
    }
    counts
        .get(value)
        .is_some_and(|&n| n > 0 && counts.iter().all(|&o| o <= n))
}

/// How many of the card's skills do this kind of thing.
pub fn kind_count(
    card: &Card,
    skills: &Skills,
    choices: &Events,
    kind: skill_score::Sort,
) -> usize {
    all_skills(card, choices)
        .into_iter()
        .filter(|id| {
            let stats = skills.get(id).and_then(|s| s.stats.as_ref());
            stats.is_some_and(|t| kind.matches(t))
        })
        .count()
}

/// Whether the card has everything asked for: parts of skill or boost names,
/// separated by commas.
pub fn has(card: &Card, names: &Skills, choices: &Events, wanted: &str) -> bool {
    let wanted = wanted.to_lowercase();
    let mut terms = wanted
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .peekable();
    if terms.peek().is_none() {
        return true;
    }
    let mut known: Vec<String> = all_skills(card, choices)
        .into_iter()
        .map(|id| skills::name(names, id))
        .collect();
    known.extend(card.effects.iter().map(|e| e.name.clone()));
    known.extend(
        card.unique
            .iter()
            .flat_map(|u| &u.bonuses)
            .map(|b| b.0.clone()),
    );
    let known: Vec<String> = known.iter().map(|n| n.to_lowercase()).collect();
    terms.all(|term| known.iter().any(|name| name.contains(term)))
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub enum Sort {
    /// As the database has them: SSR first.
    #[default]
    Rarity,
    Level,
    Name,
    SkillCount,
    BoostCount,
    /// By how many of its skills do this.
    Kind(skill_score::Sort),
    /// By how much of one boost.
    Boost(String),
}

impl Sort {
    pub fn label(&self) -> &str {
        match self {
            Self::Rarity => "Rarity",
            Self::Level => "Level",
            Self::Name => "Name",
            Self::SkillCount => "Number of skills",
            Self::BoostCount => "Number of boosts",
            Self::Kind(skill_score::Sort::Speed) => "Most speed skills",
            Self::Kind(skill_score::Sort::Acceleration) => "Most acceleration skills",
            Self::Kind(skill_score::Sort::Recovery) => "Most recovery skills",
            Self::Kind(skill_score::Sort::Debuff) => "Most debuff skills",
            Self::Kind(skill_score::Sort::Start) => "Most start skills",
            Self::Kind(skill_score::Sort::Vision) => "Most vision skills",
            Self::Kind(skill_score::Sort::Lane) => "Most lane skills",
            Self::Boost(name) => name,
        }
    }

    /// The number a card is ordered by, if it has one for this order.
    pub fn value(
        &self,
        card: &Card,
        owned: Option<&Owned>,
        choices: &Events,
        skills: &Skills,
    ) -> Option<i32> {
        let at = level(card, owned);
        match self {
            Self::Rarity => Some(i32::from(card.rarity)),
            Self::Level => owned.map(|o| i32::from(o.level)),
            Self::Name => None,
            Self::SkillCount => Some(all_skills(card, choices).len() as i32),
            Self::BoostCount => {
                let names = boost_names(std::slice::from_ref(card));
                let held = names.iter().filter(|n| boost(card, n, at).is_some());
                Some(held.count() as i32)
            }
            Self::Kind(kind) => Some(kind_count(card, skills, choices, *kind) as i32),
            Self::Boost(name) => boost(card, name, at).map(|(value, _)| value),
        }
    }

    /// Puts cards in order, each given as what it is ordered by. Except by
    /// rarity, yours come first; and cards without a value last, whichever the direction; ties keep
    /// the order they came in.
    pub fn compare(&self, ascending: bool, a: &Key, b: &Key) -> Ordering {
        let turn = |order: Ordering| if ascending { order } else { order.reverse() };
        let main = match (self, a.value, b.value) {
            (Self::Name, ..) => turn(a.name.cmp(&b.name)),
            (_, Some(x), Some(y)) => turn(x.cmp(&y)),
            (_, x, y) => y.is_some().cmp(&x.is_some()),
        };
        // By rarity the whole list is shown as it is, yours or not.
        let yours_first = match self {
            Self::Rarity => Ordering::Equal,
            _ => b.owned.cmp(&a.owned),
        };
        yours_first.then(main)
    }
}

pub struct Key {
    pub owned: bool,
    pub value: Option<i32>,
    pub name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yours_come_first_and_missing_values_last_either_way() {
        let key = |owned, value: Option<i32>, name: &str| Key {
            owned,
            value,
            name: name.into(),
        };
        let cards = [
            key(false, Some(9), "Ann"),
            key(true, None, "Bea"),
            key(true, Some(5), "Cat"),
            key(true, Some(8), "Dee"),
        ];
        let order = |sort: Sort, ascending| {
            let mut sorted: Vec<&Key> = cards.iter().collect();
            sorted.sort_by(|a, b| sort.compare(ascending, a, b));
            sorted.iter().map(|k| k.name.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(order(Sort::Level, false), ["Dee", "Cat", "Bea", "Ann"]);
        assert_eq!(order(Sort::Level, true), ["Cat", "Dee", "Bea", "Ann"]);
        assert_eq!(order(Sort::Name, true), ["Bea", "Cat", "Dee", "Ann"]);
    }

    /// `UMAHELPER_MDB=master.mdb cargo test -- --ignored abilities`
    #[test]
    #[ignore = "needs the game's database"]
    fn abilities_of_a_real_card() {
        let database = std::env::var("UMAHELPER_MDB").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut cards = crate::cards::Cards::open(dir.path()).unwrap();
        cards.import(std::path::Path::new(&database)).unwrap();
        let card = cards.all.iter().find(|c| c.id == 30001).unwrap();
        let none = Events::new();

        assert!(has(card, &cards.skills, &none, ""));
        assert!(has(card, &cards.skills, &none, "homestretch, friendship"));
        assert!(!has(
            card,
            &cards.skills,
            &none,
            "homestretch, no such thing"
        ));
        // Mood Effect is 40% at level 30, as the card's panel shows.
        assert_eq!(boost(card, "Mood Effect", 30), Some((40, true)));
        assert_eq!(
            Sort::SkillCount.value(card, None, &none, &Skills::default()),
            Some(7)
        );
        assert!(boost_names(&cards.all).contains("Friendship Bonus"));
    }
}
