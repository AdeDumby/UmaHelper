//! Skills: their names and descriptions from the game's database, and how they
//! are listed.

use std::collections::BTreeMap;

use anyhow::Result;
use eframe::egui::{self, Color32};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::deck;
#[derive(Clone, Debug, Default, Serialize, Deserialize, Clone, Debug, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,
    pub description: String,
    /// 1 is white, 2 gold, 3 and up unique.
    pub rarity: u8,
    /// The races it can work in, as `deck::Build::mask` numbers them. `None`
    /// in lists imported before this was kept.
    #[serde(default)]
    pub fits: Option<u32>,
    /// Those of them where the running style makes it unlikely to activate.
    #[serde(default)]
    pub rarely: Option<u32>,
    /// Each way of activating, as a precondition and a condition. `None` in
    /// lists imported before this was kept.
    #[serde(default)]
    pub when: Option<Vec<(String, String)>>,
    /// The numbers behind it, for working out what it is worth. `None` in
    /// lists imported before they were kept.
    #[serde(default)]
    pub stats: Option<Stats>,
    /// The picture the game draws with it; 0 in lists imported before it was kept.
    #[serde(default)]
    pub icon: u32,
}

/// What a skill does, as the game's database has it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    /// Evaluation points in the Umamusume's rating.
    pub points: u32,
    /// What it costs in skill points, as it comes before any hint discount.
    pub cost: Option<u32>,
    /// Skills of one group replace each other: ○ and ◎ versions, for one.
    pub group: u32,
    /// Its place in the group.
    pub group_rate: i32,
    pub category: u32,
    /// Running styles, distances and the like it is tagged with.
    pub tags: Vec<u32>,
    /// The game's priority between skills that could activate together.
    pub priority: u32,
    /// Each way it can activate; most skills have one.
    pub ways: Vec<Way>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Way {
    pub precondition: String,
    pub condition: String,
    /// Seconds at a 1000 m race; `None` for a lasting effect.
    pub duration: Option<f32>,
    /// Whether the duration grows with the race's length (it does for most).
    pub scales: bool,
    /// Seconds before it can activate again; the game's 500 means once.
    pub cooldown: f32,
    pub effects: Vec<Effect>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    /// The game's number for what it changes; `effect_name` tells it.
    pub kind: u32,
    /// In the game's own units: m/s for speeds, m/s² for acceleration, a
    /// fraction of the endurance bar for recovery.
    pub value: f32,
    /// Who it affects, with `target_value`.
    pub target: u32,
    pub target_value: i64,
}

/// What the game's numbers for an effect stand for.
pub fn effect_name(kind: u32) -> &'static str {
    match kind {
        1 => "Speed",
        2 => "Stamina",
        3 => "Power",
        4 => "Guts",
        5 => "Wit",
        6 => "Runaway",
        8 => "Vision",
        9 => "Recovery",
        10 | 14 => "Start delay",
        13 => "Calm-down time",
        21 => "Velocity",
        22 => "Velocity (decays)",
        27 => "Target speed",
        28 => "Lane movement",
        29 => "Rushing chance",
        31 => "Acceleration",
        501 | 502 => "Carnival bonus",
        _ => "Other",
    }
}

impl Effect {
    /// The effect as a short phrase, such as "Target speed +0.35".
    pub fn text(&self) -> String {
        format!("{} {:+}", effect_name(self.kind), self.value)
    }
}

impl Stats {
    /// All the ways in a line, for showing on hover.
    pub fn summary(&self) -> String {
        let ways: Vec<String> = self
            .ways
            .iter()
            .filter(|w| !w.effects.is_empty())
            .map(|w| {
                let effects: Vec<String> = w.effects.iter().map(Effect::text).collect();
                match w.duration {
                    Some(d) => format!("{} for {d}s", effects.join(", ")),
                    None => effects.join(", "),
                }
            })
            .collect();
        let mut text = ways.join(" | ");
        text += &format!("\n{} points", self.points);
        if let Some(cost) = self.cost {
            text += &format!(", {cost} skill points");
        }
        text
    }
}

/// Reads the numbers of every skill, or nothing if this database has no such
/// columns.
fn read_stats(db: &Connection) -> Option<std::collections::HashMap<u32, Stats>> {
    let costs: std::collections::HashMap<u32, u32> = db
        .prepare("select id, need_skill_point from single_mode_skill_need_point")
        .ok()
        .map(|mut q| {
            q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .map(|rows| rows.flatten().collect())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let mut query = db.prepare("select * from skill_data").ok()?;
    let rows = query
        .query_map([], |r| {
            let number = |name: &str| r.get::<_, i64>(name);
            let text = |name: &str| r.get::<_, String>(name);
            let id = number("id")? as u32;
            let mut ways = Vec::new();
            for way in 1..=2 {
                let time = number(&format!("float_ability_time_{way}"))?;
                let mut effects = Vec::new();
                for slot in 1..=3 {
                    let at = format!("{way}_{slot}");
                    let kind = number(&format!("ability_type_{at}"))?;
                    if kind == 0 {
                        continue;
                    }
                    effects.push(Effect {
                        kind: kind as u32,
                        value: number(&format!("float_ability_value_{at}"))? as f32 / 10000.0,
                        target: number(&format!("target_type_{at}"))? as u32,
                        target_value: number(&format!("target_value_{at}"))?,
                    });
                }
                if effects.is_empty() && time <= 0 {
                    continue;
                }
                ways.push(Way {
                    precondition: text(&format!("precondition_{way}"))?,
                    condition: text(&format!("condition_{way}"))?,
                    duration: (time > 0).then(|| time as f32 / 10000.0),
                    scales: number(&format!("ability_time_usage_{way}"))? == 1,
                    cooldown: number(&format!("float_cooldown_time_{way}"))? as f32 / 10000.0,
                    effects,
                });
            }
            // Tags are written like "101/301/403".
            let tags = text("tag_id")?
                .split('/')
                .filter_map(|t| t.parse().ok())
                .collect();
            let stats = Stats {
                points: number("grade_value")?.max(0) as u32,
                cost: costs.get(&id).copied(),
                group: number("group_id")? as u32,
                group_rate: number("group_rate")? as i32,
                category: number("skill_category")? as u32,
                tags,
                priority: number("priority")?.max(0) as u32,
                ways,
            };
            Ok((id, stats))
        })
        .ok()?;
    Some(rows.flatten().collect())
}

impl Skill {
    /// The description, with the numbers behind it when they are known.
    pub fn hover(&self) -> String {
        match &self.stats {
            Some(stats) => {
                let mut text = format!("{}\n\n{}", self.description, stats.summary());
                if let Some(line) = self.worth_line(2000) {
                    text += &format!("\n{line}");
                }
                text
            }
            None => self.description.clone(),
        }
    }
}

pub type Skills = BTreeMap<u32, Skill>;

static ART_DIR: std::sync::RwLock<Option<std::path::PathBuf>> = std::sync::RwLock::new(None);

thread_local! {
    static ICONS: std::cell::RefCell<std::collections::HashMap<u32, egui::TextureHandle>> =
        std::cell::RefCell::default();
}

/// Where the downloaded pictures are kept, so skills can draw their icons anywhere.
pub fn set_art_dir(dir: std::path::PathBuf) {
    if let Ok(mut slot) = ART_DIR.write()
        && slot.as_ref() != Some(&dir)
    {
        *slot = Some(dir);
    }
}

/// The skill's icon, or `None` until it has been downloaded.
pub fn icon(ctx: &egui::Context, skill: &Skill) -> Option<egui::TextureHandle> {
    if skill.icon == 0 {
        return None;
    }
    if let Some(found) = ICONS.with(|i| i.borrow().get(&skill.icon).cloned()) {
        return Some(found);
    }
    let dir = ART_DIR.read().ok()?.clone()?;
    let texture = crate::art::Icon::Skill(skill.icon).load(ctx, &dir)?;
    ICONS.with(|i| i.borrow_mut().insert(skill.icon, texture.clone()));
    Some(texture)
}

/// The icon at the height of a line of text.
pub fn draw_icon(ui: &mut egui::Ui, skill: Option<&Skill>) {
    let size = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
    if let Some(texture) = skill.and_then(|s| icon(ui.ctx(), s)) {
        ui.image((texture.id(), egui::vec2(size, size)));
    }
}

pub fn read(db: &Connection) -> Result<Skills> {
    // In `text_data`, category 47 names skills and 48 describes them.
    let mut query = db.prepare(
        "select d.id, d.rarity, n.text, coalesce(t.text, ''),
                d.precondition_1, d.condition_1, d.precondition_2, d.condition_2, d.icon_id
         from skill_data d
         join text_data n on n.category = 47 and n.\"index\" = d.id
         left join text_data t on t.category = 48 and t.\"index\" = d.id",
    )?;
    let rows = query.query_map([], |r| {
        let text = |n| r.get::<_, String>(n);
        let first = (text(4)?, text(5)?);
        let second = (text(6)?, text(7)?);
        let ways = vec![first, second];
        let (fits, rarely) = deck::fits(&ways);
        let skill = Skill {
            fits: Some(fits),
            rarely: Some(rarely),
            when: Some(ways),
            rarity: r.get(1)?,
            name: r.get(2)?,
            description: r.get(3)?,
            stats: None,
            icon: r.get(8)?,
        };
        Ok((r.get(0)?, skill))
    })?;
    let mut skills: Skills = rows.collect::<rusqlite::Result<_>>()?;
    if let Some(mut stats) = read_stats(db) {
        for (id, skill) in &mut skills {
            skill.stats = stats.remove(id);
        }
    }
    Ok(skills)
}

pub fn name(skills: &Skills, id: u32) -> String {
    skills
        .get(&id)
        .map_or_else(|| format!("Skill {id}"), |s| s.name.clone())
}

/// White skills in plain text, gold ones gold, unique ones pink.
pub fn rarity_color(ui: &egui::Ui, rarity: u8) -> Color32 {
    match rarity {
        1 => ui.visuals().strong_text_color(),
        2 => Color32::from_rgb(232, 180, 60),
        _ => Color32::from_rgb(222, 130, 214),
    }
}

/// One skill by name, described on hover. A `dim` one isn't unlocked yet.
pub fn show(ui: &mut egui::Ui, skills: &Skills, id: u32, tag: Option<&str>, dim: bool) {
    show_worth(ui, skills, id, tag, dim, None);
}

/// As `show`, with what the skill is worth in metres after its name.
pub fn show_worth(
    ui: &mut egui::Ui,
    skills: &Skills,
    id: u32,
    tag: Option<&str>,
    dim: bool,
    metres: Option<f32>,
) {
    let rarity = skills.get(&id).map_or(1, |s| s.rarity);
    let mut color = rarity_color(ui, rarity);
    if dim {
        color = color.gamma_multiply(0.5);
    }
    ui.horizontal_wrapped(|ui| {
        draw_icon(ui, skills.get(&id));
        let label = ui.colored_label(color, name(skills, id));
        if let Some(skill) = skills.get(&id) {
            label.on_hover_text(skill.hover());
        }
        if let Some(limits) = skills.get(&id).and_then(deck::limits) {
            ui.weak(limits);
        }
        if let Some(metres) = metres {
            ui.weak(format!("{metres:+.1} m"));
        }
        if let Some(tag) = tag {
            ui.weak(tag);
        }
    });
}

#[cfg(test)]
mod tests {
    use std::env;

    use super::*;

    #[test]
    #[ignore = "needs UMAHELPER_MDB"]
    fn numbers_of_real_skills() {
        let Ok(path) = env::var("UMAHELPER_MDB") else {
            return;
        };
        let db = Connection::open(path).unwrap();
        let skills = read(&db).unwrap();
        assert!(skills.values().all(|s| s.stats.is_some()));
        // Corner Recovery ○:
        let stats = skills[&200532].stats.as_ref().unwrap();
        println!("{} {stats:#?}", skills[&200532].name);
        let unique = skills[&100021].stats.as_ref().unwrap();
        println!("{} {unique:#?}", skills[&100021].name);
        let way = &stats.ways[0];
        assert_eq!(way.duration, Some(1.2));
        assert!(way.effects.iter().any(|e| e.kind == 31 && e.value == 0.2));
        assert!(stats.cost.is_some());
        println!("{}", skills[&100021].hover());
    }
}
