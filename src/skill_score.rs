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

/// How much each style cares about a late start, in the order Front, Pace,
/// Late, End: a front runner who loses a moment is stuck behind, an End runner
/// has the whole race to make it up.
const DELAY_CARE: [f32; 4] = [4.0, 2.0, 1.0, 0.5];
/// Metres per metre of sight, by style: those at the back need to see the gaps.
const VISION_CARE: [f32; 4] = [0.05, 0.1, 0.2, 0.3];
/// Metres per (m/s of sideways speed times second), by style: the same reason.
const LANE_CARE: [f32; 4] = [2.0, 5.0, 10.0, 15.0];
/// How much a style gains from holding others back: a front runner has nobody
/// in front to hold.
const DEBUFF_CARE: [f32; 4] = [0.2, 0.7, 1.0, 1.0];
/// Slowing or hindering a rival helps only as far as that rival is the one in
/// the way.
const RIVAL_SHARE: f32 = 0.3;
/// The delay at the gate averages this many seconds (it is 0 to 0.1).
const AVERAGE_DELAY: f32 = 0.05;
/// Metres lost when a runner gets rushed, for the chance of it.
const RUSH_METRES: f32 = 30.0;

/// A weight for the style, or the average of the four when it isn't known.
fn care(table: [f32; 4], style: Option<usize>) -> f32 {
    match style.and_then(|s| table.get(s)) {
        Some(&c) => c,
        None => table.iter().sum::<f32>() / 4.0,
    }
}

/// What one effect is worth to the runner it lands on, in metres.
pub(crate) fn effect_metres(
    kind: u32,
    value: f32,
    duration: f32,
    meters: u32,
    style: Option<usize>,
) -> f32 {
    match kind {
        27 | 21 => value * duration,
        22 => value * duration * VELOCITY_KEPT,
        31 => {
            let t = duration.min(ACCEL_SECONDS);
            0.5 * value * t * t
        }
        9 => {
            let bar = meters as f32 + 0.8 * TYPICAL_STAMINA;
            value * bar * METRES_PER_HP * RECOVERY_USEFUL
        }
        kind @ 1..=5 => value * STAT_METRES[kind as usize - 1],
        // Sight, for as long as it lasts.
        8 => value * care(VISION_CARE, style) * duration / (meters as f32 / SPEED),
        28 => value * duration * care(LANE_CARE, style),
        // The delay is multiplied (10): under 1 is a better start.
        10 => (1.0 - value) * AVERAGE_DELAY * SPEED * care(DELAY_CARE, style),
        // Or set to a value (14): above the average is a worse start.
        14 => (AVERAGE_DELAY - value) * SPEED * care(DELAY_CARE, style),
        // Chance of rushing, in per cent: less is better.
        29 => -value / 100.0 * RUSH_METRES,
        _ => 0.0,
    }
}

/// What a skill does, for sorting and filtering by it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Speed,
    Acceleration,
    Recovery,
    Debuff,
    Start,
    Vision,
    Lane,
}

impl Sort {
    pub const ALL: [Self; 7] = [
        Self::Speed,
        Self::Acceleration,
        Self::Recovery,
        Self::Debuff,
        Self::Start,
        Self::Vision,
        Self::Lane,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Speed => "speed",
            Self::Acceleration => "acceleration",
            Self::Recovery => "recovery",
            Self::Debuff => "debuff",
            Self::Start => "start",
            Self::Vision => "vision",
            Self::Lane => "lane",
        }
    }

    /// The kinds of effect that count, on the runner herself.
    fn kinds(self) -> &'static [u32] {
        match self {
            Self::Speed => &[27, 22],
            Self::Acceleration => &[31],
            Self::Recovery => &[9],
            Self::Debuff => &[],
            Self::Start => &[10, 14],
            Self::Vision => &[8],
            Self::Lane => &[28],
        }
    }

    /// True if one of the skill's effects is of this kind and helps. A debuff
    /// is any effect on other runners that hinders them.
    pub fn matches(self, stats: &Stats) -> bool {
        stats.ways.iter().flat_map(|w| &w.effects).any(|e| {
            let metres = effect_metres(e.kind, e.value, 5.0, 2000, None);
            if matches!(e.target, 1 | 22) {
                self.kinds().contains(&e.kind) && metres > 0.0
            } else {
                self == Self::Debuff && metres < 0.0
            }
        })
    }
}

/// What a way of activating gives, kept apart by kind: recovery and lent
/// stats are told in their own units so they can be turned into stats later.
#[derive(Clone, Copy, Default, Debug)]
pub struct Parts {
    /// Metres from everything but the two below.
    pub metres: f32,
    /// Endurance recovered, as a fraction of the bar.
    pub recovery: f32,
    /// Stat points lent for the race, in the order of `STATS`.
    pub passive: [f32; 5],
}

impl Parts {
    /// All of it as metres, as `worth` counts it.
    fn total(&self, meters: u32) -> f32 {
        let bar = meters as f32 + 0.8 * TYPICAL_STAMINA;
        let healed = self.recovery * bar * METRES_PER_HP * RECOVERY_USEFUL;
        let lent: f32 = self
            .passive
            .iter()
            .zip(STAT_METRES)
            .map(|(v, m)| v * m)
            .sum();
        self.metres + healed + lent
    }
}

fn way_parts(way: &Way, meters: u32, style: Option<usize>) -> Parts {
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
    let mut parts = Parts::default();
    for effect in &way.effects {
        let mine = matches!(effect.target, 1 | 22);
        let sign = if mine {
            1.0
        } else {
            // On someone else it works the other way round: hindering a rival
            // helps, helping one hurts, and only a share of them matters.
            -RIVAL_SHARE * care(DEBUFF_CARE, style)
        };
        match effect.kind {
            9 if mine => parts.recovery += effect.value,
            kind @ 1..=5 if mine => parts.passive[kind as usize - 1] += effect.value,
            kind => {
                parts.metres += sign * effect_metres(kind, effect.value, duration, meters, style);
            }
        }
    }
    parts
}

/// What a skill gives in a race this long, by kind: its best way.
pub fn parts(stats: &Stats, meters: u32, style: Option<usize>) -> Parts {
    stats
        .ways
        .iter()
        .map(|w| way_parts(w, meters, style))
        .fold(Parts::default(), |best, p| {
            if p.total(meters) > best.total(meters) {
                p
            } else {
                best
            }
        })
}

/// What a skill is worth in a race this long, for a running style (Front,
/// Pace, Late or End; `None` for an average of them): the best of its ways.
pub fn worth(stats: &Stats, meters: u32, style: Option<usize>) -> f32 {
    parts(stats, meters, style).total(meters)
}

/// The skill's worth in the race the build describes, or nothing if it can't
/// work there.
pub fn value(skills: &Skills, id: u32, build: Build) -> f32 {
    let Some(stats) = skills.get(&id).and_then(|s| s.stats.as_ref()) else {
        return 0.0;
    };
    match suits(skills, id, build) {
        Suits::No => 0.0,
        _ => worth(stats, meters(build), build.style),
    }
}

impl Skill {
    /// A line for hover: what it is worth over a standard race.
    pub fn worth_line(&self, meters: u32) -> Option<String> {
        let stats = self.stats.as_ref()?;
        let metres = worth(stats, meters, None);
        (metres.abs() >= 0.05)
            .then(|| format!("About {metres:.1} m gained over {meters} m (rough)"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::Effect;

    #[test]
    fn skills_are_told_apart_by_what_they_do() {
        let mine = |kind, value| skill("", 5.0, vec![effect(kind, value)]);
        assert!(Sort::Acceleration.matches(&mine(31, 0.2)));
        assert!(!Sort::Acceleration.matches(&mine(27, 0.35)));
        assert!(Sort::Speed.matches(&mine(27, 0.35)));
        assert!(!Sort::Speed.matches(&mine(27, -0.1)));
        assert!(Sort::Start.matches(&mine(10, 0.4)));
        assert!(Sort::Vision.matches(&mine(8, 10.0)));
        let mut slows = mine(27, -0.2);
        slows.ways[0].effects[0].target = 9;
        assert!(Sort::Debuff.matches(&slows));
        assert!(!Sort::Speed.matches(&slows));
        // Helping a rival isn't a debuff.
        slows.ways[0].effects[0].value = 0.2;
        assert!(!Sort::Debuff.matches(&slows));
    }

    fn skill(condition: &str, base: f32, effects: Vec<Effect>) -> Stats {
        Stats {
            ways: vec![Way {
                condition: condition.into(),
                duration: (base > 0.0).then_some(base),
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
        assert!((worth(&stats, 2000, None) - 3.5).abs() < 0.01);
    }

    #[test]
    fn late_skills_are_cut_by_the_finish() {
        // At 85 % of 1200 m there are 180 m, about 10.6 s, left, but the skill lasts 6 s.
        let stats = skill("is_last_straight==1", 5.0, vec![effect(27, 0.5)]);
        let at_1200 = worth(&stats, 1200, None);
        assert!((at_1200 - 0.5 * 6.0).abs() < 0.01, "{at_1200}");
        // At 3000 m only 450 m are left, 26 s, so the 15 s still fit.
        let at_3000 = worth(&stats, 3000, None);
        assert!((at_3000 - 0.5 * 15.0).abs() < 0.01, "{at_3000}");
    }

    #[test]
    fn hindering_others_helps_the_ones_behind() {
        // A slowdown of rivals is worth more to an End runner than a front one.
        let mut stats = skill("phase==1", 5.0, vec![effect(21, -0.2)]);
        stats.ways[0].effects[0].target = 9;
        let front = worth(&stats, 2000, Some(0));
        let end = worth(&stats, 2000, Some(3));
        assert!(front > 0.0 && end > front * 4.0, "{front} {end}");
        // And the same effect as a buff to others is a loss.
        stats.ways[0].effects[0].value = 0.2;
        assert!(worth(&stats, 2000, Some(3)) == 0.0);
    }

    #[test]
    fn start_delay_matters_up_front_and_sight_at_the_back() {
        let delay = skill("", 0.0, vec![effect(10, 0.4)]);
        let (front, end) = (worth(&delay, 2000, Some(0)), worth(&delay, 2000, Some(3)));
        assert!(front > end * 7.0, "{front} {end}");
        let sight = skill("", 0.0, vec![effect(8, 10.0)]);
        let (front, end) = (worth(&sight, 2000, Some(0)), worth(&sight, 2000, Some(3)));
        assert!(end > front * 5.0, "{front} {end}");
        let lane = skill("", 5.0, vec![effect(28, 0.035)]);
        assert!(worth(&lane, 2000, Some(3)) > worth(&lane, 2000, Some(0)) * 5.0);
    }

    #[test]
    fn recovery_and_acceleration_count() {
        let heal = skill("phase==2", 0.0, vec![effect(9, 0.05)]);
        assert!(worth(&heal, 2000, None) > 1.0);
        let accel = skill("", 3.0, vec![effect(31, 0.2)]);
        assert!(worth(&accel, 2000, None) > 0.0);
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
        for sort in Sort::ALL {
            let n = skills
                .values()
                .filter(|s| s.stats.as_ref().is_some_and(|t| sort.matches(t)))
                .count();
            println!("{:12} {n}", sort.label());
            assert!(n > 0, "{}", sort.label());
        }
        let mut list: Vec<(f32, u8, &str)> = skills
            .values()
            .filter_map(|s| {
                Some((
                    worth(s.stats.as_ref()?, 2000, None),
                    s.rarity,
                    s.name.as_str(),
                ))
            })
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
