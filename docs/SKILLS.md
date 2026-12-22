# What skills do, and how to score them

Research notes for rating skills and the cards that give them. The numbers come
from the game's `master.mdb` (read by the program into `skills.json`); the
mechanics come from reading two fan projects, both GPL-3, which are not part of
this program: [uma-skill-tools](https://github.com/alpha123/uma-skill-tools)
(a race solver: `RaceSolver.ts`) and [UmaTools](https://github.com/daftuyda/UmaTools)
(`docs/guides/rating-system.md`, `public/assets/skills_all.json`).

## 1. The two kinds of "worth"

A skill is worth something in two different ways, and they should be kept apart:

1. **Rating points** (what the game's rating screen adds). In the database this is
   `grade_value`, scaled by how well the Uma's aptitude fits the skill: UmaTools
   uses buckets by the aptitude the skill is tied to: S/A is *good*, B/C
   *average*, D/E/F *bad*, anything lower *terrible*; a skill tied to no aptitude
   has one flat score. A gold skill replaces the white one it upgrades (no
   double count), and likewise ◎ replaces ○.
2. **Race value** (how many metres or how much time it really gains). This depends
   on the course, running style, when it can activate, and on the Uma.

Cost matters for both: a skill's cost is `single_mode_skill_need_point`, reduced
by hints (0, 10, 20, 30, 35, 40 % for hint levels 0 to 5) and 10 % more with
Fast Learner, rounded down.

## 2. What each effect does

The database holds up to two *ways* of activating a skill, each with up to three
effects, a duration and a cooldown. Values are stored times 10000. The kinds in
the game's data, with how often they appear among its 1,007 skills (counting
every effect slot):

| Kind | Name | Count | Values seen | Meaning |
| ---: | --- | ---: | --- | --- |
| 27 | Target speed | 604 | +0.025 to +0.55 | m/s added to the speed the runner tries to reach |
| 31 | Acceleration | 223 | −18 to +0.5 | m/s² added to acceleration |
| 9 | Recovery | 216 | −1 to +0.095 | endurance restored, as a fraction of the bar (0.015 is 1.5 %) |
| 1–5 | Speed, Stamina, Power, Guts, Wit | 201 | −40 to +100 | stat points while the skill is on (the ◎/○ aptitude skills, and passives) |
| 21 | Velocity | 42 | −0.3 to −0.025 | instant speed change (the × debuff skills) |
| 22 | Velocity (decays) | 25 | +0.035 to +0.45 | instant speed that fades by natural deceleration |
| 28 | Lane movement | 38 | +0.005 to +0.045 | sideways speed (getting out of traffic) |
| 8 | Vision | 34 | −10 to +15 | how far ahead the runner sees |
| 10, 14 | Start delay | 8 | 0.4 to 1.5 (×); 0.085 to 0.1 (set) | multiplies, or sets, the start delay |
| 13 | Calm-down time | 4 | 5 | lengthens how long a rushed runner stays rushed |
| 29 | Rushing chance | 2 | −3, +10 | the chance to be "rushed" |
| 6, 32, 35, 37, 501–503 | Runaway, others | 12 | | special cases (runaway, random gold skill, carnival bonus) |

Every skill's activation is described by a *precondition* and a *condition*,
using these variables (counts of use across all skills): `order_rate` 438,
`distance_type` 241, `running_style` 234, `order` 207, `phase_random` 202,
`phase` 193, `is_finalcorner` 159, `corner` 152, `distance_rate` 114,
`remain_distance` 105, then the long tail: `accumulatetime`, `track_id`,
`ground_type`, `change_order_onetime`, `is_overtake`, `is_lastspurt`,
`bashin_diff_behind` (distance to the runner behind), `blocked_side_continuetime`,
`slope`, `hp_per`, and others. Conditions with `_random` in the name pick a random
place in the stretch they name; the rest are "as soon as it's true". The
condition text is already used for the course filtering of skills (deck page); the
"depends on other runners" ones (`order`, `bashin_diff_*`, `is_overtake`,
`blocked_*`) can't be known from the course alone and are treated as possible.

## 3. How long and how much

- **Duration**: for nearly all skills (`ability_time_usage` 1, 735 of 743 with a
  duration) it is `base seconds × race length / 1000`. So a 5 s skill lasts 10 s in
  a 2000 m race and 15 s in 3000 m. The few other usages are fixed.
- **Cooldown**: 500 s in the database simply means "once per race".
- **Target speed**: a speed bonus adds to the speed the runner is aiming for; she
  gets there through acceleration, so short skills lose some of the benefit. The
  race solver adds it as a modifier on the target speed for the duration.
- **Acceleration**: added to the acceleration, which matters most for the first
  seconds after a skill triggers, while the runner is still below target speed.
- **Velocity (21/22)**: added directly to current speed, so it is felt at once;
  type 22 fades by natural deceleration.
- **Recovery**: restores endurance, which lets the runner keep the last spurt
  speed for longer; the solver recalculates the last-spurt state when it fires.
- **Base speed** of a race is `20 − (distance − 2000) / 1000` m/s, so a 1200 m
  race is 20.8 m/s and a 3200 m one is 18.8 m/s. A bonus of +0.35 m/s is therefore
  about 1.7 % at 2000 m.
- **Evolved skills** (rarity 6) have their duration scaled by a separate
  modifier, which another effect (kind 42) can raise.

A first, honest estimate of race value is the *distance gained*: for target speed
`value × duration` metres at most, for velocity the same, for acceleration much
less and depending on speed at the time, and recovery converted through how much
endurance changes the last spurt. UmaTools and uma-skill-tools both treat the
distance gained in a simulated race as the measure, which needs the activation
place, so it is best done per course.

## 4. Scoring plan

1. **Per skill, per course.** Take each way of activating; find where on the course
   it can fire (already done for fits and rarely); take the earliest and the
   likeliest place; work out effect × duration × the share of the race it covers.
2. **Aptitude buckets** for the rating-point side, exactly as UmaTools does (turf,
   dirt, sprint, mile, medium, long, front, pace, late, end).
3. **Cost efficiency**: points or metres per skill point, using the real cost with
   the hint discount.
4. **Cards**: a card's value is the sum over the skills it can hint (each with its
   hint chance), plus the skills it gives directly, each scored for the course and
   style the deck is built for, plus its stat bonuses (already shown).

What I haven't been able to verify from sources, and would check against the game
before relying on it: the meaning of target types other than 1 (self) (the data
has 9, 10, 18 to 23, which seem to be other runners ahead, behind or nearby),
how value scaling by skill level works for the rare skills with a `value_usage`
other than 1, and the exact conversion between endurance and speed.

## Worth by running style

`skill_score::worth` takes the running style (Front, Pace, Late, End; `None` averages them):

- Start delay (kinds 10 and 14) is weighted 4 / 2 / 1 / 0.5: a front runner loses the most from a late gate.
- Vision (8) is weighted 0.05 / 0.1 / 0.2 / 0.3 and lane movement (28) 2 / 5 / 10 / 15: the further back, the more it matters.
- Effects landing on other runners count the other way round (hindering rivals is a gain, helping them a loss), scaled by 0.3 (only some rivals are in the way) and by 0.2 / 0.7 / 1 / 1 by style.
- All weights are guesses, kept as constants at the top of the file.

## Stat targets

`src/targets.rs` gives the stats to aim for from the race length and running style: stamina (Prydwen's URA table, with the gold-skill rows added back at about 240 each; GameTora's PvP table agrees), guts (the point where guts beats stamina), and the baseline 1200 speed, 1200 power, 600 wit. Each gold recovery skill that will trigger lowers stamina by 200 (240 over 2400 m). Other lengths are interpolated.

## Effective average stats (EAS)

`src/eas.rs` adds to her shown stats what her skills (those that suit the race) give:

- Recovery (a fraction of the endurance bar) becomes stamina: fraction × (distance / (0.8 × style factor) + her stamina). A gold recovery of 0.055 comes to about 220 on 2400 m, matching GameTora's "about 200 per gold recovery".
- Skills that lend stats (kinds 1 to 5) add them as they are.
- Everything but lent stats is scaled by the chance the skill triggers, 100 - 9000 / Wit per cent (85% at 600 Wit).
- Every other gain in metres (see above) becomes Speed at 40 Speed per metre, from the community rule of thumb that 100 Speed is about 0.1 s, about 2.5 m, over a race.

The Race page compares EAS with the recommended stats, which therefore no longer need the gold-skill adjustment.

## Level-up costs

`src/upgrades.rs` keeps what the database says it takes to raise potential (`card_talent_upgrade`: shoes, each Uma's own sashes, Dream Glimmer) and support card levels (`support_card_level`, in support points; monies are twice that, which matches Game8's table). The monies for potential (20,000 / 100,000 / 150,000 / 200,000) aren't in the database and come from Game8. Icons come from the wiki's "Game Item Icons" category; three sashes (Hanshin J.F., Arima Kinen, M.C. Nambu Hai) have none there, so they show as text.

## Races and type-ahead

The Race page lists every Champions Meeting and every G1/G2/G3 race in the game
(read from `master.mdb`), each with how many skills work for it and how many are
made for it. Pick one to fill in the course, season, weather and ground.
Course shapes come from the downloaded course data; without it, corner and slope
conditions count as possible.

Every dropdown takes typing: press letters to jump to the first entry starting with
them (M then E goes to the Mejiros), Enter picks it.

The Cards page can be limited to cards with at least one speed, acceleration,
recovery, debuff, start, vision or lane skill, and sorted by how many they have.

Announced Champions Meetings that the game's data doesn't have yet are looked up
online (Game8's Champions Meeting guide) once each time the Race page is opened, kept
in `upcoming_cms.json`, and listed as "Upcoming … Cup" at the top. They disappear
when the game's data has the same course and conditions. If the page can't be reached
or changes shape, the last list kept is used.
