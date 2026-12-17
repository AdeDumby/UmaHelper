//! A rough worth for each skill, in metres gained over a race, so skills and
//! the cards that give them can be compared. See `docs/SKILLS.md`.
//!
//! The constants are guesses that are easy to tune: they are all here.

use crate::{
    deck::{Build, Suits, suits},
    skills::{Skill, Skills, Stats, Way},
};

/// A typical racing speed, in m/s, for how far a skill can run before the end.
const SPEED: f32 = 17.0;
/// Acceleration only helps for a few seconds, until the runner is back up to speed.
const ACCEL_SECONDS: f32 = 4.0;
/// Fraction of an instant speed bonus (21, 22) that is kept as it wears off.
const VELOCITY_KEPT: f32 = 0.5;
/// Metres a point of endurance buys in the last spurt.
const METRES_PER_HP: f32 = 0.84;
/// A typical Stamina stat, for working out the size of the endurance bar.
const TYPICAL_STAMINA: f32 = 600.0;
/// Most runners have enough endurance anyway, so recovery is worth a part.
const RECOVERY_USEFUL: f32 = 0.1;
/// Metres for each stat point, for the skills that lend stats. Rough.
const STAT_METRES: [f32; 5] = [0.03, 0.01, 0.015, 0.005, 0.005];

/// The shortest and longest of each distance class, for a typical race.
pub const CLASS_METERS: [u32; 4] = [1200, 1600, 2000, 2800];

/// How long the race is, going by what the build asks for.
pub fn meters(build: Build) -> u32 {
    build
        .event
        .and_then(crate::race::find)
        .map(|r| r.meters)
        .or_else(|| build.distance.and_then(|d| CLASS_METERS.get(d).copied()))
        .unwrap_or(2000)
}

/// Where in the race (0 to 1) a skill typically fires, from its conditions.
fn start_fraction(way: &Way, meters: u32) -> f32 {
    let text = format!("{}&{}", way.precondition, way.condition);
    let mut at = 0.0_f32;
    let mut stated = false;
    for token in text.split(['&', '@']) {
        let token = token.trim();
        let number = |after: &str| {
            token
                .strip_prefix(after)?
                .trim_start_matches(['=', '>', '<'])
                .parse::<f32>()
                .ok()
        };
        let here = if let Some(n) = number("phase_laterhalf_random") {
            Some([0.08, 0.5, 0.75, 0.92][n.clamp(0.0, 3.0) as usize])
        } else if let Some(n) = number("phase_firsthalf_random").or_else(|| number("phase_random"))
        {
            Some([0.08, 0.3, 0.72, 0.9][n.clamp(0.0, 3.0) as usize])
        } else if let Some(n) = number("phase") {
            Some([0.0, 1.0 / 6.0, 2.0 / 3.0, 5.0 / 6.0][n.clamp(0.0, 3.0) as usize])
        } else if token.starts_with("is_finalcorner") || token.starts_with("is_last_straight") {
            Some(if token.starts_with("is_last") {
                0.85
            } else {
                0.75
            })
        } else if token.starts_with("is_lastspurt") {
            Some(0.7)
        } else if let Some(n) =
            number("distance_rate_after_random").or_else(|| number("distance_rate"))
        {
            Some(n / 100.0)
        } else {
            number("remain_distance").map(|n| (1.0 - n / meters as f32).clamp(0.0, 1.0))
        };
        if let Some(h) = here {
            at = at.max(h);
            stated = true;
        }
    }
    if stated { at } else { 0.5 }
}

/// What one way of activating is worth over a race of this length, in metres.
fn way_worth(way: &Way, meters: u32) -> f32 {
    let remaining = (1.0 - start_fraction(way, meters)) * meters as f32 / SPEED;
    let seconds = |scales: bool, base: f32| {
        let full = if scales {
            base * meters as f32 / 1000.0
        } else {
            base
        };
        full.min(remaining)
    };
    let duration = way.duration.map_or(remaining, |d| seconds(way.scales, d));
    let mut total = 0.0;
    for effect in &way.effects {
        // Effects on other runners are not worth anything to this one.
        let others = !matches!(effect.target, 1 | 22);
        if others && !matches!(effect.kind, 1..=5) {
            continue;
        }
        total += match effect.kind {
            27 => effect.value * duration,
            21 => effect.value * duration,
            22 => effect.value * duration * VELOCITY_KEPT,
            31 => {
                let t = duration.min(ACCEL_SECONDS);
                0.5 * effect.value * t * t
            }
            9 => {
                let bar = meters as f32 + 0.8 * TYPICAL_STAMINA;
                effect.value * bar * METRES_PER_HP * RECOVERY_USEFUL
            }
            kind @ 1..=5 => effect.value * STAT_METRES[kind as usize - 1],
            _ => 0.0,
        };
    }
    total
}

/// What a skill is worth in a race this long, whatever the Uma's style: the
/// best of its ways.
pub fn worth(stats: &Stats, meters: u32) -> f32 {
    stats
        .ways
        .iter()
        .map(|w| way_worth(w, meters))
        .fold(0.0, f32::max)
}

/// The skill's worth in the race the build describes, or nothing if it can't
/// work there.
pub fn value(skills: &Skills, id: u32, build: Build) -> f32 {
    let Some(stats) = skills.get(&id).and_then(|s| s.stats.as_ref()) else {
        return 0.0;
    };
    match suits(skills, id, build) {
        Suits::No => 0.0,
        _ => worth(stats, meters(build)),
    }
}

impl Skill {
    /// A line for hover: what it is worth over a standard race.
    pub fn worth_line(&self, meters: u32) -> Option<String> {
        let stats = self.stats.as_ref()?;
        let metres = worth(stats, meters);
        (metres.abs() >= 0.05)
            .then(|| format!("About {metres:.1} m gained over {meters} m (rough)"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::Effect;

    fn skill(condition: &str, base: f32, effects: Vec<Effect>) -> Stats {
        Stats {
            ways: vec![Way {
                condition: condition.into(),
                duration: Some(base),
                scales: true,
                cooldown: 500.0,
                effects,
                ..Way::default()
            }],
            ..Stats::default()
        }
    }

    fn effect(kind: u32, value: f32) -> Effect {
        Effect {
            kind,
            value,
            target: 1,
            target_value: 0,
        }
    }

    #[test]
    fn target_speed_is_speed_times_time() {
        // +0.35 m/s for 5 s at 1000 m, so 10 s at 2000 m, from the start.
        let stats = skill("phase==0", 5.0, vec![effect(27, 0.35)]);
        assert!((worth(&stats, 2000) - 3.5).abs() < 0.01);
    }

    #[test]
    fn late_skills_are_cut_by_the_finish() {
        // At 85 % of 1200 m there are 180 m, about 10.6 s, left, but the skill lasts 6 s.
        let stats = skill("is_last_straight==1", 5.0, vec![effect(27, 0.5)]);
        let at_1200 = worth(&stats, 1200);
        assert!((at_1200 - 0.5 * 6.0).abs() < 0.01, "{at_1200}");
        // At 3000 m only 450 m are left, 26 s, so the 15 s still fit.
        let at_3000 = worth(&stats, 3000);
        assert!((at_3000 - 0.5 * 15.0).abs() < 0.01, "{at_3000}");
    }

    #[test]
    fn effects_on_others_are_ignored() {
        let mut stats = skill("", 5.0, vec![effect(27, 0.35)]);
        stats.ways[0].effects[0].target = 9;
        assert_eq!(worth(&stats, 2000), 0.0);
    }

    #[test]
    fn recovery_and_acceleration_count() {
        let heal = skill("phase==2", 0.0, vec![effect(9, 0.05)]);
        assert!(worth(&heal, 2000) > 1.0);
        let accel = skill("", 3.0, vec![effect(31, 0.2)]);
        assert!(worth(&accel, 2000) > 0.0);
    }
}

#[cfg(test)]
mod real {
    use std::env;

    use super::*;

    #[test]
    #[ignore = "needs UMAHELPER_MDB"]
    fn ranking_of_real_skills() {
        let Ok(path) = env::var("UMAHELPER_MDB") else {
            return;
        };
        let db = rusqlite::Connection::open(path).unwrap();
        let skills = crate::skills::read(&db).unwrap();
        let mut list: Vec<(f32, u8, &str)> = skills
            .values()
            .filter_map(|s| Some((worth(s.stats.as_ref()?, 2000), s.rarity, s.name.as_str())))
            .collect();
        list.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (v, r, n) in list.iter().take(25) {
            println!("{v:6.1} r{r} {n}");
        }
        println!("...");
        for (v, r, n) in list.iter().filter(|x| x.1 == 2).take(10) {
            println!("{v:6.1} r{r} {n}");
        }
        let zero = list.iter().filter(|x| x.0.abs() < 0.05).count();
        println!("{zero} of {} are worth nothing", list.len());
    }
}
