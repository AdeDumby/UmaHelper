//! Which Umas the list shows. An empty choice means "any".

use std::collections::BTreeSet;

use crate::roster::Uma;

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

#[cfg(test)]
mod tests {
    use super::*;

    fn uma(stars: u8, potential: Option<u8>) -> Uma {
        Uma {
            id: 1,
            name: String::new(),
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
}
