//! Skills: their names and descriptions from the game's database, and how they
//! are listed.

use std::collections::BTreeMap;

use anyhow::Result;
use eframe::egui::{self, Color32};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::deck;

#[derive(Clone, Debug, Serialize, Deserialize)]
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
}

pub type Skills = BTreeMap<u32, Skill>;

pub fn read(db: &Connection) -> Result<Skills> {
    // In `text_data`, category 47 names skills and 48 describes them.
    let mut query = db.prepare(
        "select d.id, d.rarity, n.text, coalesce(t.text, ''),
                d.precondition_1, d.condition_1, d.precondition_2, d.condition_2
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
        };
        Ok((r.get(0)?, skill))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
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
    let rarity = skills.get(&id).map_or(1, |s| s.rarity);
    let mut color = rarity_color(ui, rarity);
    if dim {
        color = color.gamma_multiply(0.5);
    }
    ui.horizontal_wrapped(|ui| {
        let label = ui.colored_label(color, name(skills, id));
        if let Some(skill) = skills.get(&id) {
            label.on_hover_text(&skill.description);
        }
        if let Some(limits) = skills.get(&id).and_then(deck::limits) {
            ui.weak(limits);
        }
        if let Some(tag) = tag {
            ui.weak(tag);
        }
    });
}
