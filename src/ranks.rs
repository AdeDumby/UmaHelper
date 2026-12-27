//! The letter the game shows beside a stat, from its value. Ranges are those
//! listed by fan sites. The pictures are numbered as the game numbers them:
//! 0 is G, then each "+" on its own, up to SS+ at 17, and from 18 the ranks
//! above 1200: UG, UG1 ... UG9, UF, ... US9 at 97.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatRank {
    /// Which picture, 0 to 97.
    pub picture: u8,
    /// The whole rank in text, such as "B+" or "UG3".
    pub label: String,
}

const LETTERS: [char; 8] = ['G', 'F', 'E', 'D', 'C', 'B', 'A', 'S'];

/// Where each of the 18 ranks from G to SS+ begins: 50 wide up to C, then 100
/// wide up to A+, then 50 wide again.
const STARTS: [u16; 18] = [
    0, 50, 100, 150, 200, 250, 300, 350, 400, 500, 600, 700, 800, 900, 1000, 1050, 1100, 1150,
];

pub fn stat_rank(value: u16) -> StatRank {
    let picture = if value >= 1200 {
        // UG to US, each in ten steps, the first from 1200.
        let over = (value - 1200).min(799);
        let group = usize::from(over / 100).min(7);
        18 + 10 * group as u8 + ((over % 100) / 10) as u8
    } else {
        STARTS.iter().rposition(|&s| value >= s).unwrap_or(0) as u8
    };
    StatRank {
        picture,
        label: label(picture),
    }
}

fn label(picture: u8) -> String {
    if picture >= 18 {
        let group = usize::from(picture - 18) / 10;
        let step = (picture - 18) % 10;
        let number = if step > 0 {
            step.to_string()
        } else {
            String::new()
        };
        return format!("U{}{number}", LETTERS[group]);
    }
    // 0 to 15 go G, G+, F, F+ ... S, S+, two to a letter.
    let (letter, plus) = match picture {
        0..=15 => (LETTERS[usize::from(picture) / 2], picture % 2 == 1),
        16 => return "SS".into(),
        _ => return "SS+".into(),
    };
    format!("{letter}{}", if plus { "+" } else { "" })
}

/// Where each rank of a whole Uma's rating begins, from G to US9, as an older game version
/// had them. The game's own table, read from its database, replaces these when there is one.
const RATING_STARTS: [u32; 98] = [
    0, 300, 600, 900, 1300, 1800, 2300, 2900, 3500, 4900, 6500, 8200, 10000, 12100, 14500, 15900,
    17500, 19200, 19600, 20000, 20400, 20800, 21200, 21600, 22100, 22500, 23000, 23400, 23900,
    24300, 24800, 25300, 25800, 26300, 26800, 27300, 27800, 28300, 28800, 29400, 29900, 30400,
    31000, 31500, 32100, 32700, 33200, 33800, 34400, 35000, 35600, 36200, 36800, 37500, 38100,
    38700, 39400, 40000, 40700, 41300, 42000, 42700, 43400, 44000, 44700, 45400, 46200, 46900,
    47600, 48300, 49000, 49800, 50500, 51300, 52000, 52800, 53600, 54400, 55200, 55900, 56700,
    57500, 58400, 59200, 60000, 60800, 61700, 62500, 63400, 64200, 65100, 66000, 66800, 67700,
    68600, 69500, 70400, 71400,
];

/// The thresholds read from the game's `single_mode_rank` table.
static GAME_STARTS: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

/// Uses the game's own rating thresholds, given in order from G.
pub fn use_rating_starts(starts: Vec<u32>) {
    if let Ok(mut live) = GAME_STARTS.lock() {
        *live = starts;
    }
}

/// The name of the rank a whole Uma's rating has, such as "A+" or "UG1".
pub fn rating_label(rating: u32) -> String {
    rank_name(rating_rank(rating))
}

/// The name of a medal, counting from G as 0: past US9 come the Legend ranks, LG to LS24,
/// with twenty-five to a letter.
fn rank_name(rank: usize) -> String {
    if rank < 98 {
        return label(rank as u8);
    }
    let (group, step) = ((rank - 98) / 25, (rank - 98) % 25);
    let number = if step > 0 {
        step.to_string()
    } else {
        String::new()
    };
    format!("L{}{number}", LETTERS[group.min(7)])
}

/// The picture for a whole Uma's rating: the same lettering as a stat's, 0 to
/// 17 for G to SS+, then UG 18, UG1 19 and on. Past US9 come the Legend ranks, up to 297.
pub fn rating_rank(rating: u32) -> usize {
    let live = GAME_STARTS.lock().map(|l| l.clone()).unwrap_or_default();
    let starts: &[u32] = if live.len() >= RATING_STARTS.len() {
        &live
    } else {
        &RATING_STARTS
    };
    starts
        .iter()
        .rposition(|&s| rating >= s)
        .unwrap_or(0)
        .min(crate::medals::COUNT - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratings_have_ranks() {
        assert_eq!(rating_rank(20007), 19);
        assert_eq!(rank_name(rating_rank(19600)), "UG");
        assert_eq!(rank_name(rating_rank(10000)), "A");
        assert_eq!(rank_name(98), "LG");
        assert_eq!(rank_name(98 + 25 + 3), "LF3");
        assert_eq!(rating_rank(0), 0);
    }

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
            (1049, "S"),
            (1050, "S+"),
            (1099, "S+"),
            (1100, "SS"),
            (1149, "SS"),
            (1150, "SS+"),
            (1199, "SS+"),
            (1200, "UG"),
            (1209, "UG"),
            (1210, "UG1"),
            (1250, "UG5"),
            (1290, "UG9"),
            (1299, "UG9"),
            (1300, "UF"),
            (2000, "US9"),
        ] {
            assert_eq!(stat_rank(value).label, label, "{value}");
        }
        assert_eq!(stat_rank(0).picture, 0);
        assert_eq!(stat_rank(712).picture, 11);
        assert_eq!(stat_rank(1199).picture, 17);
        assert_eq!(stat_rank(1200).picture, 18);
        assert_eq!(stat_rank(2000).picture, 97);
    }
}
