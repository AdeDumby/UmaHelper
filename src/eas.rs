//! Effective average stats: the stats she shows, plus what her skills are
//! worth in stats, so a runner can be set against `targets` honestly.
//!
//! Skills only work when their wit check passes, 100 - 9000 / Wit per cent of
//! the time, so what they give is scaled by that (lent stats excepted).
//! Recovery is told in stamina and skills lent stats are added as they are.
//! Everything else is a gain in metres (see `skill_score`), turned into Speed.

use crate::{
    deck::{Build, Suits, suits},
    skill_score::{meters, parts},
    skills::{Skills, Stats},
    stable::StableUma,
};

/// Community rule of thumb: 100 Speed is about 0.1 s, about 2.5 m, over a race.
const SPEED_PER_METRE: f32 = 40.0;
/// How much endurance a point of Stamina gives, by style (Front, Pace, Late, End).
const STYLE_HP: [f32; 4] = [0.95, 0.89, 1.0, 0.995];

/// The chance a skill's wit check passes: 100 - 9000 / Wit, in per cent.
pub fn chance(wit: f32) -> f32 {
    if wit <= 90.0 {
        0.0
    } else {
        (1.0 - 90.0 / wit).min(1.0)
    }
}

/// What a skill adds to each stat, over a race this long, for a style, when
/// its wit check passes with this chance. Lent stats come without a check.
pub fn bonus(stats: &Stats, meters: u32, style: usize, stamina: f32, chance: f32) -> [f32; 5] {
    let p = parts(stats, meters, Some(style));
    let mut out = p.passive;
    out[0] += p.metres * SPEED_PER_METRE * chance;
    // The bar is the distance plus 0.8 per point of Stamina (times the
    // style's factor); a recovery is a fraction of it, so this many points.
    let factor = 0.8 * STYLE_HP[style.min(3)];
    out[1] += p.recovery * (meters as f32 / factor + stamina) * chance;
    out
}

/// Her stats with everything her skills add in this race.
pub fn effective(uma: &StableUma, skills: &Skills, build: Build) -> [f32; 5] {
    let meters = meters(build);
    let style = build.style.unwrap_or(2);
    let chance = chance(f32::from(uma.stats[4]));
    let mut out = uma.stats.map(f32::from);
    for id in &uma.skills {
        let Some(stats) = skills.get(id).and_then(|s| s.stats.as_ref()) else {
            continue;
        };
        if suits(skills, *id, build) == Suits::No {
            continue;
        }
        let add = bonus(stats, meters, style, f32::from(uma.stats[1]), chance);
        for (o, a) in out.iter_mut().zip(add) {
            *o += a;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::{Effect, Way};

    fn one(condition: &str, base: f32, effects: Vec<Effect>) -> Stats {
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
    fn a_gold_recovery_is_about_two_hundred_stamina() {
        let gold = one("", 0.0, vec![effect(9, 0.055)]);
        let add = bonus(&gold, 2400, 2, 1000.0, 1.0);
        assert!((190.0..260.0).contains(&add[1]), "{add:?}");
        assert_eq!(add[0], 0.0);
    }

    #[test]
    fn wit_sets_how_often_skills_work() {
        assert!((chance(600.0) - 0.85).abs() < 1e-6);
        assert_eq!(chance(50.0), 0.0);
        let fast = one("phase==0", 5.0, vec![effect(27, 0.35)]);
        let sure = bonus(&fast, 2000, 0, 800.0, 1.0)[0];
        let half = bonus(&fast, 2000, 0, 800.0, 0.5)[0];
        assert!((half * 2.0 - sure).abs() < 0.01);
    }

    #[test]
    fn lent_stats_and_speed_skills_add_up() {
        let lent = one("", 0.0, vec![effect(1, 60.0)]);
        assert_eq!(bonus(&lent, 2000, 0, 800.0, 0.5)[0], 60.0);
        let fast = one("phase==0", 5.0, vec![effect(27, 0.35)]);
        let add = bonus(&fast, 2000, 0, 800.0, 1.0);
        assert!((add[0] - 140.0).abs() < 1.0, "{add:?}");
    }
}
