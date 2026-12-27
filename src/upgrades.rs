//! What it takes to raise an Uma's potential or a support card's level: the
//! amounts come from the game's database (kept in `upgrades.json`), except the
//! monies for potential, which the database doesn't hold. Those are the
//! amounts listed on Game8's Potential Levels guide.

use std::{collections::BTreeMap, path::Path};

use anyhow::Result;
use eframe::egui;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::{
    art::{Art, Icon},
    cards::{load, save},
};

/// Pretend item numbers, for what the game doesn't count as items.
pub const MONEY: u32 = 10001;
pub const SUPPORT_POINTS: u32 = 10002;
pub const COPIES: u32 = 10003;

/// Monies for each step of potential, from level 1 to 2 up to 4 to 5.
const POTENTIAL_MONEY: [u32; 4] = [20_000, 100_000, 150_000, 200_000];
/// A support card level costs this many monies for each support point.
const MONEY_PER_POINT: u32 = 2;
/// Copies it takes to limit break a card all four times.
const LIMIT_BREAKS: u8 = 4;

/// One kind of thing and how many of it.
pub type Cost = (u32, u32);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Upgrades {
    /// Item names, by the game's item number.
    pub names: BTreeMap<u32, String>,
    /// By the Uma's id: for each potential level above 1, what raising her to
    /// it takes.
    pub potential: BTreeMap<u32, Vec<(u8, Vec<Cost>)>>,
    /// Support points needed to reach each level, from rarity R, SR, SSR; the
    /// position is the level.
    pub points: Vec<Vec<u32>>,
}

fn add(into: &mut Vec<Cost>, item: u32, count: u32) {
    if count == 0 {
        return;
    }
    match into.iter_mut().find(|c| c.0 == item) {
        Some(c) => c.1 += count,
        None => into.push((item, count)),
    }
}

/// Adds up costs, keeping one entry for each kind of thing, in item order.
pub fn merge(into: &mut Vec<Cost>, from: &[Cost]) {
    for &(item, count) in from {
        add(into, item, count);
    }
    into.sort_by_key(|c| c.0);
}

impl Upgrades {
    /// Reads the file kept before, or else the game's database.
    pub fn open(dir: &Path, database: Option<&Path>) -> Self {
        let file = dir.join("upgrades.json");
        if let Ok(found) = load::<Self>(&file)
            && !found.potential.is_empty()
        {
            return found;
        }
        database.map_or_else(Self::default, |db| Self::rebuild(dir, db))
    }

    /// Reads the database again and keeps what it says.
    pub fn rebuild(dir: &Path, database: &Path) -> Self {
        let Ok(found) = Self::read(database) else {
            return Self::default();
        };
        let _ = save(&dir.join("upgrades.json"), &found);
        found
    }

    fn read(database: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut names = BTreeMap::new();
        let mut query = db.prepare("select \"index\", text from text_data where category = 23")?;
        for row in query.query_map([], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?)))? {
            let (id, name) = row?;
            names.insert(id, name);
        }
        names.insert(MONEY, "Monies".into());
        names.insert(SUPPORT_POINTS, "Support Points".into());
        names.insert(COPIES, "Copies".into());
        // Which group of costs each Uma has.
        let mut group_of = BTreeMap::new();
        let mut query = db.prepare("select id, talent_group_id from card_data")?;
        for row in query.query_map([], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, u32>(1)?)))? {
            let (card, group) = row?;
            group_of.insert(card, group);
        }
        let mut steps: BTreeMap<u32, Vec<(u8, Vec<Cost>)>> = BTreeMap::new();
        let mut query = db.prepare("select * from card_talent_upgrade order by talent_level")?;
        let columns: Vec<String> = query
            .column_names()
            .iter()
            .map(|c| (*c).to_owned())
            .collect();
        let at = |name: &str| columns.iter().position(|c| c == name);
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let group: u32 = row.get(at("talent_group_id").unwrap_or(1))?;
            let level: u8 = row.get(at("talent_level").unwrap_or(2))?;
            let mut costs = Vec::new();
            for n in 1..=6 {
                let item = at(&format!("item_id_{n}"));
                let num = at(&format!("item_num_{n}"));
                if let (Some(item), Some(num)) = (item, num) {
                    add(&mut costs, row.get(item)?, row.get(num)?);
                }
            }
            steps.entry(group).or_default().push((level, costs));
        }
        let potential = group_of
            .into_iter()
            .filter_map(|(card, group)| Some((card, steps.get(&group)?.clone())))
            .collect();
        let mut points = vec![Vec::new(); 3];
        let mut query = db.prepare(
            "select rarity, level, total_exp from support_card_level order by rarity, level",
        )?;
        for row in query.query_map([], |r| {
            Ok((
                r.get::<_, u32>(0)? as usize,
                r.get::<_, u32>(1)? as usize,
                r.get::<_, u32>(2)?,
            ))
        })? {
            let (rarity, level, exp) = row?;
            if let Some(list) = points.get_mut(rarity.saturating_sub(1)) {
                if list.len() < level {
                    list.resize(level, 0);
                }
                list.push(exp);
            }
        }
        Ok(Self {
            names,
            potential,
            points,
        })
    }

    /// What raising her potential from `now` takes: a step up, and all the way
    /// to 5. `None` if the database didn't say.
    pub fn potential_needs(&self, uma: u32, now: u8) -> Option<(Vec<Cost>, Vec<Cost>)> {
        let steps = self.potential.get(&uma)?;
        let mut next = Vec::new();
        let mut all = Vec::new();
        for (level, items) in steps.iter().filter(|(l, _)| *l > now) {
            let money = POTENTIAL_MONEY
                .get(usize::from(*level).saturating_sub(2))
                .copied()
                .unwrap_or(0);
            for into in [&mut all]
                .into_iter()
                .chain((*level == now + 1).then_some(&mut next))
            {
                for (item, count) in items {
                    add(into, *item, *count);
                }
                add(into, MONEY, money);
            }
        }
        (!all.is_empty()).then_some((next, all))
    }

    /// What a card of this rarity at this level needs to reach its current
    /// cap, and to reach the top of all four limit breaks (with the copies).
    pub fn card_needs(&self, rarity: u8, level: u8, limit_break: u8) -> (Vec<Cost>, Vec<Cost>) {
        let table = self.points.get(usize::from(rarity).saturating_sub(1));
        let points_to = |to: u8| -> u32 {
            let at = |l: u8| table.and_then(|t| t.get(usize::from(l))).copied();
            at(to)
                .zip(at(level))
                .map_or(0, |(a, b)| a.saturating_sub(b))
        };
        let cap = |lb: u8| 15 + 5 * rarity + 5 * lb;
        let make = |to: u8, copies: u8| {
            let mut costs = Vec::new();
            let points = points_to(to);
            add(&mut costs, SUPPORT_POINTS, points);
            add(&mut costs, MONEY, points * MONEY_PER_POINT);
            add(&mut costs, COPIES, u32::from(copies));
            costs
        };
        (
            make(cap(limit_break), 0),
            make(cap(LIMIT_BREAKS), LIMIT_BREAKS.saturating_sub(limit_break)),
        )
    }
}

/// With a thousands separator.
fn grouped(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The costs one to a line: its icon with some room round it, then its name, then how many.
pub fn show(ui: &mut egui::Ui, art: &mut Art, art_dir: &Path, upgrades: &Upgrades, costs: &[Cost]) {
    show_ticking(ui, art, art_dir, upgrades, costs, None);
}

/// The same, with a box on the left of each line. Ticking one adds it to `ticked`, and
/// lines already in there aren't shown. Says whether something was ticked.
pub fn show_ticking(
    ui: &mut egui::Ui,
    art: &mut Art,
    art_dir: &Path,
    upgrades: &Upgrades,
    costs: &[Cost],
    mut ticked: Option<&mut std::collections::BTreeSet<u32>>,
) -> bool {
    let mut changed = false;
    for &(item, count) in costs {
        if ticked.as_ref().is_some_and(|t| t.contains(&item)) {
            continue;
        }
        let icon = Icon::Item(item);
        let name = upgrades.names.get(&item).map_or("?", String::as_str);
        let texture = icon
            .exists()
            .then(|| art.get(ui.ctx(), art_dir.to_owned(), icon))
            .flatten();
        ui.horizontal(|ui| {
            if let Some(ticked) = ticked.as_mut() {
                let mut done = false;
                if ui.checkbox(&mut done, "").changed() && done {
                    ticked.insert(item);
                    changed = true;
                }
            } else {
                ui.add_space(4.0);
            }
            let size = egui::vec2(32.0, 32.0);
            if let Some(texture) = texture {
                ui.add(egui::Image::new(&texture).fit_to_exact_size(size));
            } else {
                ui.add_space(size.x);
            }
            ui.add_space(6.0);
            ui.label(name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.strong(grouped(count));
            });
        });
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Upgrades {
        let mut up = Upgrades::default();
        up.potential.insert(
            1,
            vec![
                (2, vec![(10, 15)]),
                (3, vec![(10, 30), (78, 5)]),
                (4, vec![(10, 60)]),
                (5, vec![(10, 100)]),
            ],
        );
        up.points = vec![vec![], vec![], vec![0, 0, 10, 30, 60]];
        up
    }

    #[test]
    fn potential_adds_up_the_steps_and_the_monies() {
        let up = sample();
        let (next, all) = up.potential_needs(1, 1).unwrap();
        assert_eq!(next, [(10, 15), (MONEY, 20_000)]);
        let shoes = all.iter().find(|c| c.0 == 10).unwrap().1;
        let money = all.iter().find(|c| c.0 == MONEY).unwrap().1;
        assert_eq!((shoes, money), (205, 470_000));
        let (next, all) = up.potential_needs(1, 4).unwrap();
        assert_eq!(next, [(10, 100), (MONEY, 200_000)]);
        assert_eq!(next, all);
        assert!(up.potential_needs(1, 5).is_none());
    }

    #[test]
    fn card_levels_cost_the_points_between_and_twice_that_in_monies() {
        let mut up = sample();
        // A made-up SSR table: level 30 needs 100 points, 35 needs 150, and so on.
        let mut table = vec![0; 31];
        table[1] = 0;
        table[20] = 40;
        table[30] = 100;
        table.extend([110, 120, 130, 140, 150]);
        up.points[2] = table;
        let (here, max) = up.card_needs(3, 20, 0);
        assert_eq!(here, [(SUPPORT_POINTS, 60), (MONEY, 120)]);
        // Up to level 50 isn't in the made-up table: no points, four copies.
        assert_eq!(max, [(COPIES, 4)]);
        assert_eq!(grouped(1234567), "1,234,567");
        assert_eq!(grouped(999), "999");
    }
}

#[cfg(test)]
mod real {
    use super::*;

    /// Needs the game's database: set UMAHELPER_MDB.
    #[test]
    #[ignore = "needs UMAHELPER_MDB"]
    fn the_database_is_read() {
        let path = std::env::var("UMAHELPER_MDB").unwrap();
        let up = Upgrades::read(Path::new(&path)).unwrap();
        let (next, all) = up.potential_needs(100101, 1).unwrap();
        assert_eq!(next[0], (10, 15));
        let sashes = all.iter().filter(|c| c.0 >= 69 && c.0 < 200).count();
        assert!(sashes >= 3, "{all:?}");
        assert_eq!(all.iter().find(|c| c.0 == MONEY).unwrap().1, 470_000);
        // SSR level 30 costs 23,885 points: Game8 says the same.
        let (here, _) = up.card_needs(3, 1, 0);
        assert_eq!(here[0], (SUPPORT_POINTS, 23_885));
        assert_eq!(here[1], (MONEY, 47_770));
        assert!(up.names[&78].contains("Derby"));
    }
}
