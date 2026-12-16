//! The letter the game shows beside a stat, from its value. Ranges are those
//! listed by fan wikis; the wiki's pictures exist only for G to S, so the
//! "+" and the ranks above are drawn by the program.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatRank {
    /// The letter's picture, 1 (G) to 8 (S), if there is one for it.
    pub letter: Option<u8>,
    pub plus: bool,
    /// The whole rank in text, such as "B+" or "UG3".
    pub label: String,
}

const LETTERS: [char; 8] = ['G', 'F', 'E', 'D', 'C', 'B', 'A', 'S'];

/// Where each of G to S, and its "+" if it has one, begins.
const STEPS: [(u16, u8, bool); 17] = [
    (0, 1, false),
    (50, 1, true),
    (100, 2, false),
    (150, 2, true),
    (200, 3, false),
    (250, 3, true),
    (300, 4, false),
    (350, 4, true),
    (400, 5, false),
    (500, 5, true),
    (600, 6, false),
    (700, 6, true),
    (800, 7, false),
    (900, 7, true),
    (1000, 8, false),
    (1100, 0, false),
    (1150, 0, true),
];

pub fn stat_rank(value: u16) -> StatRank {
    if value > 1200 {
        // UG to US, each in nine steps.
        let over = value - 1201;
        let group = usize::from(over / 100).min(7);
        let step = (over % 100) / 11;
        let mut label = format!("U{}", LETTERS[group]);
        if step > 0 {
            label += &step.to_string();
        }
        return StatRank {
            letter: None,
            plus: false,
            label,
        };
    }
    let &(_, letter, plus) = STEPS.iter().rfind(|s| value >= s.0).unwrap_or(&STEPS[0]);
    if letter == 0 {
        let label = if plus { "SS+" } else { "SS" };
        return StatRank {
            letter: None,
            plus: false,
            label: label.to_owned(),
        };
    }
    let name = LETTERS[usize::from(letter) - 1];
    StatRank {
        letter: Some(letter),
        plus,
        label: format!("{name}{}", if plus { "+" } else { "" }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_have_the_letters_the_game_shows() {
        // From a real screenshot.
        for (value, label) in [(712, "B+"), (669, "B"), (619, "B"), (427, "C"), (473, "C")] {
            assert_eq!(stat_rank(value).label, label, "{value}");
        }
        for (value, label) in [
            (1, "G"),
            (49, "G"),
            (50, "G+"),
            (100, "F"),
            (499, "C"),
            (500, "C+"),
            (999, "A+"),
            (1000, "S"),
            (1099, "S"),
            (1100, "SS"),
            (1149, "SS"),
            (1150, "SS+"),
            (1200, "SS+"),
            (1201, "UG"),
            (1300, "UG9"),
            (1301, "UF"),
            (2000, "US9"),
        ] {
            assert_eq!(stat_rank(value).label, label, "{value}");
        }
        assert_eq!(stat_rank(712).letter, Some(6));
        assert!(stat_rank(712).plus);
        assert_eq!(stat_rank(1100).letter, None);
    }
}
