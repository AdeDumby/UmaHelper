//! Which Umas the list shows, and in what order. An empty filter means "any".

use std::{cmp::Ordering, collections::BTreeSet};

use crate::trainees::{Aptitudes, Uma};

#[derive(Default)]
pub struct Filter {
    pub stars: BTreeSet<u8>,
    pub potential: BTreeSet<u8>,
}

impl Filter {
    pub fn matches(&self, uma: &Uma) -> bool {
        (self.stars.is_empty() || self.stars.contains(&uma.stars))
            && (self.potential.is_empty()
                || uma.potential.is_some_and(|p| self.potential.contains(&p)))
    }

    pub fn is_active(&self) -> bool {
        !self.stars.is_empty() || !self.potential.is_empty()
    }
}

/// Which aptitudes are being looked for, and how good they have to be.
pub struct Aptitude {
    /// Chosen places in each group of `trainees::GROUPS`.
    pub chosen: [BTreeSet<usize>; 3],
    pub at_least: u8,
}

impl Default for Aptitude {
    fn default() -> Self {
        Self {
            chosen: Default::default(),
            at_least: 7, // A
        }
    }
}

impl Aptitude {
    /// Any one of the choices in a group will do, and every group with a choice
    /// has to be satisfied.
    pub fn matches(&self, aptitudes: Option<&Aptitudes>) -> bool {
        if !self.is_active() {
            return true;
        }
        aptitudes.is_some_and(|a| {
            self.chosen.iter().zip(a.groups()).all(|(chosen, grades)| {
                chosen.is_empty() || chosen.iter().any(|&i| grades[i] >= self.at_least)
            })
        })
    }

    pub fn is_active(&self) -> bool {
        self.chosen.iter().any(|c| !c.is_empty())
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Sort {
    #[default]
    Stars,
    Potential,
    Name,
}

impl Sort {
    pub const ALL: [Self; 3] = [Self::Stars, Self::Potential, Self::Name];

    /// The direction it starts in: best first, but names from A.
    pub fn starts_ascending(self) -> bool {
        self == Self::Name
    }

    /// Compares two Umas, given as name and what you have of her. Yours always
    /// come first; `ascending` only turns round the order within each group.
    pub fn compare(
        self,
        ascending: bool,
        a: (&str, Option<&Uma>),
        b: (&str, Option<&Uma>),
    ) -> Ordering {
        let group = b.1.is_some().cmp(&a.1.is_some());
        let stars = |u: Option<&Uma>| u.map(|u| u.stars);
        let potential = |u: Option<&Uma>| u.and_then(|u| u.potential);
        let name = a.0.cmp(b.0);
        // Ties keep the best, then the first by name, in either direction.
        let (main, tie) = match self {
            Self::Stars => (
                stars(a.1).cmp(&stars(b.1)),
                potential(b.1).cmp(&potential(a.1)).then(name),
            ),
            Self::Potential => (
                potential(a.1).cmp(&potential(b.1)),
                stars(b.1).cmp(&stars(a.1)).then(name),
            ),
            Self::Name => (name, Ordering::Equal),
        };
        let main = if ascending { main } else { main.reverse() };
        group.then(main).then(tie)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uma(stars: u8, potential: Option<u8>) -> Uma {
        Uma {
            stars,
            potential,
            owned: true,
        }
    }

    #[test]
    fn choices_widen_within_a_group_and_narrow_across_groups() {
        let mut filter = Filter::default();
        assert!(filter.matches(&uma(3, None)));

        filter.stars.extend([3, 4]);
        assert!(filter.matches(&uma(4, Some(1))));
        assert!(!filter.matches(&uma(5, Some(1))));

        filter.potential.insert(5);
        assert!(filter.matches(&uma(3, Some(5))));
        assert!(!filter.matches(&uma(3, Some(4))));
        assert!(!filter.matches(&uma(3, None)));
    }

    #[test]
    fn aptitudes_must_reach_the_grade_in_every_chosen_group() {
        let hers = Aptitudes {
            track: [7, 1],
            distance: [2, 5, 7, 7],
            style: [1, 7, 7, 5],
        };
        let mut wanted = Aptitude::default();
        assert!(wanted.matches(None));

        wanted.chosen[1].extend([1, 2]); // Mile or Medium
        assert!(wanted.matches(Some(&hers)));
        assert!(!wanted.matches(None));
        wanted.chosen[0].insert(1); // and Dirt
        assert!(!wanted.matches(Some(&hers)));
        wanted.at_least = 1;
        assert!(wanted.matches(Some(&hers)));
    }

    #[test]
    fn yours_come_first_in_every_order() {
        let (low, high) = (uma(3, Some(5)), uma(5, Some(1)));
        let list = [("Ann", None), ("Bea", Some(&low)), ("Cat", Some(&high))];
        let order = |sort: Sort, ascending| {
            let mut list = list;
            list.sort_by(|&a, &b| sort.compare(ascending, a, b));
            list.map(|(name, _)| name)
        };
        assert_eq!(order(Sort::Stars, false), ["Cat", "Bea", "Ann"]);
        assert_eq!(order(Sort::Stars, true), ["Bea", "Cat", "Ann"]);
        assert_eq!(order(Sort::Potential, false), ["Bea", "Cat", "Ann"]);
        assert_eq!(order(Sort::Name, true), ["Bea", "Cat", "Ann"]);
        assert_eq!(order(Sort::Name, false), ["Cat", "Bea", "Ann"]);
    }
}
