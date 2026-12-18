//! The stats a runner should reach for a race of a given length.
//!
//! Stamina and guts come from Prydwen's URA training guide (the stamina rows
//! that assume gold recovery skills have them added back, about 240 each),
//! checked against GameTora's PvP table. Speed, power and wit are the
//! baseline build that guide assumes. Lengths in between are interpolated.

/// Metres, then the stamina needed by Front, Pace, Late and End with no
/// recovery skill.
const STAMINA: [(u32, [u32; 4]); 6] = [
    (1400, [460, 520, 490, 500]),
    (1800, [700, 790, 740, 750]),
    (2400, [980, 1100, 1020, 1040]),
    (2600, [1160, 1200, 1200, 1230]),
    (3200, [1420, 1550, 1460, 1480]),
    (3600, [1740, 1880, 1810, 1830]),
];

/// Metres, then the guts above which guts beats stamina.
const GUTS: [(u32, u32); 5] = [
    (1400, 210),
    (1800, 260),
    (2400, 320),
    (3000, 380),
    (3600, 440),
];

/// What one gold recovery skill saves, in stamina.
const GOLD_SAVES: u32 = 200;
const GOLD_SAVES_LONG: u32 = 240;
const SPEED: u32 = 1200;
const POWER: u32 = 1200;
const WIT: u32 = 600;

/// The value at `x` on a line through the points, carried on past the ends
/// with the slope of the nearest segment.
fn along(points: &[(u32, f32)], x: u32) -> f32 {
    let x = x as f32;
    let (a, b) = match points.iter().position(|p| p.0 as f32 >= x) {
        Some(0) => (points[0], points[1]),
        Some(i) => (points[i - 1], points[i]),
        None => (points[points.len() - 2], points[points.len() - 1]),
    };
    let slope = (b.1 - a.1) / (b.0 as f32 - a.0 as f32);
    a.1 + slope * (x - a.0 as f32)
}

/// Stamina for a race this long, for a running style (Front, Pace, Late,
/// End), with this many gold recovery skills that will really trigger.
pub fn stamina(meters: u32, style: usize, golds: u32) -> u16 {
    let points: Vec<(u32, f32)> = STAMINA
        .iter()
        .map(|(m, s)| (*m, s[style.min(3)] as f32))
        .collect();
    let base = along(&points, meters).max(100.0);
    let saves = golds
        * if meters > 2400 {
            GOLD_SAVES_LONG
        } else {
            GOLD_SAVES
        };
    (base - saves as f32).max(0.0).round() as u16
}

fn guts(meters: u32) -> u16 {
    let points: Vec<(u32, f32)> = GUTS.iter().map(|(m, g)| (*m, *g as f32)).collect();
    along(&points, meters).max(0.0).round() as u16
}

/// Speed, stamina, power, guts and wit to aim for.
pub fn stats(meters: u32, style: usize, golds: u32) -> [u16; 5] {
    [
        SPEED as u16,
        stamina(meters, style, golds),
        POWER as u16,
        guts(meters),
        WIT as u16,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_numbers_come_back() {
        assert_eq!(stamina(1400, 0, 0), 460);
        assert_eq!(stamina(2400, 1, 0), 1100);
        assert_eq!(stamina(3200, 3, 2), 1000);
        assert_eq!(stamina(1800, 0, 1), 500);
    }

    #[test]
    fn lengths_in_between_are_between() {
        let s = stamina(2000, 2, 0);
        assert!(s > 740 && s < 1020, "{s}");
        assert!(stamina(1200, 0, 0) < 460);
        assert!(stamina(1000, 0, 0) >= 100);
        assert_eq!(guts(2100), 290);
    }

    #[test]
    fn longer_needs_more() {
        for style in 0..4 {
            let mut last = 0;
            for m in (1000..=3600).step_by(200) {
                let s = stamina(m, style, 0);
                assert!(s >= last, "{m} {style}: {s} < {last}");
                last = s;
            }
        }
    }
}
