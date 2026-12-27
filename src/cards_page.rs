//! The "My cards" page.

use std::collections::{BTreeSet, HashMap, hash_map::Entry};

use eframe::egui;

use crate::{
    art::{Art, Icon},
    card_list::{self, Key, Sort},
    card_tile,
    cards::{Card, Cards, Kind, Owned},
    events,
    pick::Pick,
    scroll::LeftScroll,
    skill_score, skills,
    textures::{Texture, Textures, game_font},
    trainees::GROUPS,
    upgrades::{self, Upgrades},
};

/// A row takes as many cards as fit at this width (at the normal zoom), then
/// they stretch to fill it.
pub(crate) const MIN_TILE: f32 = 150.0;
pub(crate) const GAP: f32 = 8.0;
/// Width of the scrollbar and the space beside it.
pub(crate) const BAR_SPACE: f32 = 24.0;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
enum Tab {
    #[default]
    Boosts,
    Skills,
    Events,
}

#[derive(Default)]
pub struct CardsPage {
    search: String,
    /// Only cards with a skill that does this.
    only: Option<skill_score::Sort>,
    rarities: BTreeSet<u8>,
    kinds: BTreeSet<Kind>,
    owned_only: bool,
    /// Only cards whose tailored skills mostly suit this style.
    style: Option<usize>,
    /// The same for a distance.
    distance: Option<usize>,
    /// Only owned cards below the level their limit break allows.
    can_level: bool,
    /// Parts of skill or boost names the cards must have.
    ability: String,
    sort: Sort,
    ascending: bool,
    tab: Tab,
    pub status: String,
    /// Small copies for the grid.
    textures: HashMap<u32, egui::TextureHandle>,
    /// The selected card's full picture.
    large: Option<(u32, egui::TextureHandle)>,
    /// The card whose effects are shown.
    selected: Option<u32>,
    scroll: LeftScroll,
    art: Art,
}

impl CardsPage {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        cards: &mut Cards,
        textures: &mut Textures,
        zoom: f32,
        events_state: &str,
        upgrades: &Upgrades,
    ) {
        self.details(ui, cards, events_state, upgrades);
        ui.heading(format!("{} cards owned", cards.owned.len()));
        if !self.status.is_empty() {
            ui.label(&self.status);
        }

        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search a name"));
            ui.checkbox(&mut self.owned_only, "Owned only");
            ui.checkbox(&mut self.can_level, "Can level up");
        });
        ui.horizontal(|ui| {
            let hint = "Has skill or boost (commas for several)";
            let field = egui::TextEdit::singleline(&mut self.ability).hint_text(hint);
            ui.add(field.desired_width(280.0));
            ui.label("Only with a");
            let text = self.only.map_or("skill", skill_score::Sort::label);
            egui::ComboBox::from_id_salt("cards_only")
                .width(110.0)
                .selected_text(text)
                .show_ui(ui, |ui| {
                    ui.pick(&mut self.only, None, "skill");
                    for kind in skill_score::Sort::ALL {
                        ui.pick(&mut self.only, Some(kind), kind.label());
                    }
                });
            ui.label("skill");
            self.sort_controls(ui, cards);
        });
        ui.horizontal_wrapped(|ui| {
            let dir = cards.art_dir();
            for (rarity, label) in [(3, "SSR"), (2, "SR"), (1, "R")] {
                let icon = self.art.get(ui.ctx(), dir.clone(), Icon::Rarity(rarity));
                icon_toggle(ui, &mut self.rarities, rarity, label, icon);
            }
            ui.separator();
            for kind in Kind::ALL {
                let icon = self.art.get(ui.ctx(), dir.clone(), Icon::Type(kind));
                icon_toggle(ui, &mut self.kinds, kind, &format!("{kind:?}"), icon);
            }
            ui.separator();
            for (group, chosen) in [(2, &mut self.style), (1, &mut self.distance)] {
                let (title, names) = GROUPS[group];
                let text = chosen.map_or(title, |v| names[v]);
                egui::ComboBox::from_id_salt(("cards_lean", group))
                    .width(90.0)
                    .selected_text(text)
                    .show_ui(ui, |ui| {
                        ui.pick(chosen, None, title);
                        for (value, name) in names.iter().enumerate() {
                            ui.pick(chosen, Some(value), *name);
                        }
                    });
            }
        });
        ui.separator();

        let search = self.search.to_lowercase();
        let mut listed: Vec<Card> = cards
            .released()
            .filter(|c| self.rarities.is_empty() || self.rarities.contains(&c.rarity))
            .filter(|c| self.kinds.is_empty() || self.kinds.contains(&c.kind))
            .filter(|c| !self.owned_only || cards.owned.contains_key(&c.id))
            .filter(|c| !self.can_level || can_level(c, cards.owned.get(&c.id)))
            .filter(|c| card_list::has(c, &cards.skills, &cards.choices, &self.ability))
            .filter(|c| {
                [(2, self.style), (1, self.distance)]
                    .into_iter()
                    .all(|(group, wanted)| {
                        wanted.is_none_or(|v| {
                            card_list::leans(c, &cards.skills, &cards.choices, group, v)
                        })
                    })
            })
            .filter(|c| {
                self.only
                    .is_none_or(|k| card_list::kind_count(c, &cards.skills, &cards.choices, k) > 0)
            })
            .filter(|c| {
                let name = format!("{} {}", c.character, c.title).to_lowercase();
                name.contains(&search)
            })
            .cloned()
            .collect();
        if self.sort != Sort::Rarity || self.ascending {
            listed.sort_by_cached_key(|c| Ordered {
                sort: self.sort.clone(),
                ascending: self.ascending,
                key: self.key(cards, c),
            });
        }

        let (across, width) = columns(ui.available_width() - BAR_SPACE, MIN_TILE * zoom);
        let rows = listed.len().div_ceil(across);
        // Taken out while the tiles borrow the rest of the page.
        let mut scroll = std::mem::take(&mut self.scroll);
        ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
        scroll.show_rows(ui, width * card_tile::ASPECT, rows, |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    for card in listed.iter().skip(row * across).take(across) {
                        self.tile(ui, width, cards, textures, card);
                    }
                });
            }
        });
        self.scroll = scroll;
    }

    /// Click to select, double-click to mark as owned or not.
    fn tile(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
        cards: &mut Cards,
        textures: &mut Textures,
        card: &Card,
    ) {
        let picture = self.thumbnail(ui.ctx(), cards, card.id);
        let owned = cards.owned.get(&card.id).copied();
        let mut icon = |icon| self.art.get(ui.ctx(), cards.art_dir(), icon);
        let art = card_tile::Pictures {
            card: picture.as_ref(),
            rarity: icon(Icon::Rarity(card.rarity)),
            kind: icon(Icon::Type(card.kind)),
            diamond_full: textures.get(ui.ctx(), Texture::LimitBreakFull),
            diamond_empty: textures.get(ui.ctx(), Texture::LimitBreakEmpty),
        };
        let response = card_tile::show(ui, width, card, owned, &art);
        if response.clicked() {
            self.selected = Some(card.id);
        }
        if response.double_clicked() {
            self.set_owned(cards, card.id, owned.is_none().then_some(NEW));
        }
        self.sorted_by(ui, response.rect, cards, card);
        response.on_hover_text(format!("{} {}", card.character, card.title));
    }

    fn sort_controls(&mut self, ui: &mut egui::Ui, cards: &Cards) {
        ui.label("Sort by");
        let before = self.sort.clone();
        egui::ComboBox::from_id_salt("card_sort")
            .width(190.0)
            .height(400.0)
            .selected_text(self.sort.label())
            .show_ui(ui, |ui| {
                for sort in [
                    Sort::Rarity,
                    Sort::Level,
                    Sort::Name,
                    Sort::SkillCount,
                    Sort::BoostCount,
                ]
                .into_iter()
                .chain(skill_score::Sort::ALL.map(Sort::Kind))
                {
                    let label = sort.label().to_owned();
                    ui.pick(&mut self.sort, sort, label);
                }
                let names = card_list::boost_names(&cards.all);
                for name in ["Hint Levels", "Hint Frequency"] {
                    if names.contains(name) {
                        ui.pick(&mut self.sort, Sort::Boost(name.to_owned()), name);
                    }
                }
                ui.separator();
                for name in names {
                    let sort = Sort::Boost(name.to_owned());
                    ui.pick(&mut self.sort, sort, name);
                }
            });
        // Highest first, but names from A.
        if self.sort != before {
            self.ascending = self.sort == Sort::Name;
        }
        let direction = if self.ascending { "Asc" } else { "Desc" };
        if ui.button(direction).clicked() {
            self.ascending = !self.ascending;
        }
    }

    fn key(&self, cards: &Cards, card: &Card) -> Key {
        let owned = cards.owned.get(&card.id);
        Key {
            owned: owned.is_some(),
            value: self.sort.value(card, owned, &cards.choices, &cards.skills),
            name: format!("{} {}", card.character, card.title).to_lowercase(),
        }
    }

    /// The number a card is sorted by, above its bottom strip. Level is already
    /// on the strip.
    fn sorted_by(&self, ui: &egui::Ui, tile: egui::Rect, cards: &Cards, card: &Card) {
        let owned = cards.owned.get(&card.id);
        let Some(value) = self.sort.value(card, owned, &cards.choices, &cards.skills) else {
            return;
        };
        let text = match &self.sort {
            Sort::Rarity | Sort::Level | Sort::Name => return,
            Sort::SkillCount => format!("{value} skills"),
            Sort::BoostCount => format!("{value} boosts"),
            Sort::Kind(kind) => format!("{value} {}", kind.label()),
            Sort::Boost(name) => {
                let at = card_list::level(card, owned);
                let percent = card_list::boost(card, name, at).is_some_and(|b| b.1);
                amount(value, percent)
            }
        };
        let width = tile.width();
        let font = egui::FontId::new((width * 0.11).max(9.0), game_font());
        let painter = ui.painter();
        let text = painter.layout_no_wrap(text, font, egui::Color32::WHITE);
        let centre = egui::pos2(tile.center().x, tile.bottom() - width * 0.29);
        let place = egui::Rect::from_center_size(centre, text.size() + egui::vec2(10.0, 2.0));
        painter.rect_filled(place, 6.0, egui::Color32::from_black_alpha(190));
        painter.galley(place.min + egui::vec2(5.0, 1.0), text, egui::Color32::WHITE);
    }

    fn set_owned(&mut self, cards: &mut Cards, id: u32, entry: Option<Owned>) {
        match entry {
            Some(entry) => cards.owned.insert(id, entry),
            None => cards.owned.remove(&id),
        };
        if let Err(e) = cards.save_owned() {
            self.status = format!("Couldn't save: {e:#}");
        }
    }

    /// The right column: picture, level and limit break, then boosts.
    fn details(
        &mut self,
        ui: &mut egui::Ui,
        cards: &mut Cards,
        events_state: &str,
        upgrades: &Upgrades,
    ) {
        let width = (ui.available_width() * 0.32).clamp(260.0, 380.0);
        egui::Panel::right("card_details")
            .exact_size(width)
            .resizable(false)
            .show(ui, |ui| {
                let selected = self.selected;
                let Some(card) = cards.all.iter().find(|c| Some(c.id) == selected).cloned() else {
                    ui.label("Click a card to see it here.");
                    ui.label("Double-click to mark it as owned.");
                    return;
                };
                self.large_picture(ui, cards, &card);
                ui.separator();
                let level = self.level_controls(ui, cards, &card);
                self.card_needs(ui, cards, &card, upgrades);
                ui.separator();
                ui.horizontal(|ui| {
                    for tab in [Tab::Boosts, Tab::Skills, Tab::Events] {
                        ui.selectable_value(&mut self.tab, tab, format!("{tab:?}"));
                    }
                });
                match self.tab {
                    Tab::Boosts => boosts(ui, &card, level),
                    Tab::Skills => card_skills(ui, cards, &card),
                    Tab::Events => card_events(ui, cards, &card, events_state),
                }
            });
    }

    fn large_picture(&mut self, ui: &mut egui::Ui, cards: &Cards, card: &Card) {
        if self.large.as_ref().is_none_or(|(id, _)| *id != card.id) {
            self.large = load(ui.ctx(), cards, card.id, None).map(|t| (card.id, t));
        }
        let height = (ui.available_height() * 0.45).min(ui.available_width() * card_tile::ASPECT);
        ui.vertical_centered(|ui| {
            if let Some((id, texture)) = &self.large
                && *id == card.id
            {
                let size = egui::vec2(height / card_tile::ASPECT, height);
                ui.add(egui::Image::new(texture).fit_to_exact_size(size));
            }
            ui.strong(format!("{} {}", card.rarity_label(), card.character));
            ui.label(&card.title);
        });
    }

    /// What it takes to level an owned card, until it is at its top.
    fn card_needs(&mut self, ui: &mut egui::Ui, cards: &Cards, card: &Card, upgrades: &Upgrades) {
        let Some(owned) = cards.owned.get(&card.id) else {
            return;
        };
        let top = card.level_cap(4);
        if owned.level >= top {
            return;
        }
        let (here, max) = upgrades.card_needs(card.rarity, owned.level, owned.limit_break);
        let dir = cards.art_dir();
        if owned.level < card.level_cap(owned.limit_break) && !here.is_empty() {
            ui.strong(format!(
                "To reach level {}",
                card.level_cap(owned.limit_break)
            ));
            upgrades::show(ui, &mut self.art, &dir, upgrades, &here);
        }
        if !max.is_empty() {
            ui.strong(format!("To reach level {top} (all limit breaks)"));
            upgrades::show(ui, &mut self.art, &dir, upgrades, &max);
        }
    }

    /// Returns the level the boosts should be shown at.
    fn level_controls(&mut self, ui: &mut egui::Ui, cards: &mut Cards, card: &Card) -> u8 {
        let before = cards.owned.get(&card.id).copied();
        let mut entry = before;
        let mut owned = entry.is_some();
        if ui.checkbox(&mut owned, "I have this card").changed() {
            entry = owned.then_some(NEW);
        }
        if let Some(entry) = &mut entry {
            ui.horizontal(|ui| {
                ui.label("Limit break");
                for value in 0..=4 {
                    ui.pick(&mut entry.limit_break, value, value.to_string());
                }
            });
            let cap = card.level_cap(entry.limit_break);
            ui.horizontal(|ui| {
                ui.label("Level");
                ui.add(egui::DragValue::new(&mut entry.level).range(1..=cap));
                entry.level = entry.level.min(cap);
                if ui.button(format!("Max {cap}")).clicked() {
                    entry.level = cap;
                }
            });
        }
        if entry != before {
            self.set_owned(cards, card.id, entry);
        }
        entry.map_or_else(|| card.level_cap(4), |e| e.level)
    }

    /// Loaded when first shown.
    fn thumbnail(
        &mut self,
        ctx: &egui::Context,
        cards: &Cards,
        id: u32,
    ) -> Option<egui::TextureHandle> {
        if let Entry::Vacant(entry) = self.textures.entry(id) {
            entry.insert(load(ctx, cards, id, Some((360, 480)))?);
        }
        self.textures.get(&id).cloned()
    }
}

/// A card's place in the chosen order.
struct Ordered {
    sort: Sort,
    ascending: bool,
    key: Key,
}

impl Ord for Ordered {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.sort.compare(self.ascending, &self.key, &other.key)
    }
}

impl PartialOrd for Ordered {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Ordered {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Ordered {}

/// Whether an owned card is below its level cap.
fn can_level(card: &Card, owned: Option<&Owned>) -> bool {
    owned.is_some_and(|o| o.level < card.level_cap(o.limit_break))
}

fn card_skills(ui: &mut egui::Ui, cards: &Cards, card: &Card) {
    if card.hints.is_empty() && card.events.is_empty() {
        ui.label("None.");
        return;
    }
    let from_events: Vec<u32> = card_list::event_skills(card, &cards.choices)
        .into_iter()
        .collect();
    egui::ScrollArea::vertical()
        .id_salt(("skills", card.id))
        .auto_shrink(false)
        .show(ui, |ui| {
            for (title, list) in [
                ("Training hints", &card.hints),
                ("From events", &from_events),
            ] {
                if !list.is_empty() {
                    ui.strong(title);
                    ui.separator();
                    for &id in list {
                        let metres =
                            cards
                                .skills
                                .get(&id)
                                .and_then(|s| s.stats.as_ref())
                                .map(|t| {
                                    skill_score::worth(
                                        t,
                                        skill_score::meters(crate::deck::Build::default()),
                                        None,
                                    )
                                });
                        skills::show_worth(ui, &cards.skills, id, None, false, metres);
                    }
                }
            }
        });
}

fn card_events(ui: &mut egui::Ui, cards: &Cards, card: &Card, state: &str) {
    if card.events.is_empty() {
        ui.label("None.");
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt(("events", card.id))
        .auto_shrink(false)
        .show(ui, |ui| {
            // With nothing downloaded, say so rather than blaming each event.
            if cards.choices.is_empty() {
                ui.colored_label(ui.visuals().warn_fg_color, state);
                ui.add_space(4.0);
            }
            for event in &card.events {
                let title = if event.step > 0 {
                    format!("{}  {}/{}", event.title, event.step, event.steps)
                } else {
                    event.title.clone()
                };
                egui::CollapsingHeader::new(title)
                    .id_salt(event.id)
                    .show(ui, |ui| event_choices(ui, cards, event.id));
            }
            ui.add_space(8.0);
            ui.weak("Choices from umamusu.wiki, CC BY-SA.");
        });
}

fn event_choices(ui: &mut egui::Ui, cards: &Cards, id: u32) {
    let Some(info) = cards.choices.get(&id) else {
        if !cards.choices.is_empty() {
            ui.weak("The wiki doesn't list these choices.");
        }
        return;
    };
    if !info.note.is_empty() {
        ui.weak(events::readable(&info.note, &cards.skills));
    }
    for choice in &info.choices {
        if !choice.text.is_empty() {
            ui.strong(&choice.text);
        }
        ui.label(events::readable(&choice.effect, &cards.skills));
        ui.add_space(4.0);
    }
}

/// How many tiles go in a row this wide, and how wide each one is.
pub(crate) fn columns(room: f32, min_tile: f32) -> (usize, f32) {
    let across = ((room + GAP) / (min_tile + GAP)).floor().max(1.0);
    let width = (room + GAP) / across - GAP;
    (across as usize, width.max(40.0))
}

/// A card just ticked as owned.
const NEW: Owned = Owned {
    limit_break: 0,
    level: 1,
};

pub(crate) fn load(
    ctx: &egui::Context,
    cards: &Cards,
    id: u32,
    shrink_to: Option<(u32, u32)>,
) -> Option<egui::TextureHandle> {
    let mut image = image::open(cards.picture(id)).ok()?;
    if let Some((width, height)) = shrink_to {
        image = image.thumbnail(width, height);
    }
    let image = image.into_rgba8();
    // Smaller levels keep shrunk cards from shimmering.
    let options = egui::TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..egui::TextureOptions::LINEAR
    };
    let size = [image.width() as usize, image.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    Some(ctx.load_texture("card", pixels, options))
}

fn boosts(ui: &mut egui::Ui, card: &Card, level: u8) {
    ui.strong(format!("Boosts at level {level}"));
    if card.effects.is_empty() {
        ui.label("Import from the game again to see them.");
        return;
    }
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            egui::Grid::new("effects").striped(true).show(ui, |ui| {
                for effect in &card.effects {
                    if let Some(value) = effect.at(level) {
                        ui.label(&effect.name);
                        ui.label(amount(value, effect.percent));
                        ui.end_row();
                    }
                }
            });
            if let Some(unique) = &card.unique {
                ui.separator();
                let locked = if level < unique.level { "locked, " } else { "" };
                ui.strong(format!("Unique ({locked}level {})", unique.level));
                ui.label(&unique.description);
                for (name, value, percent) in &unique.bonuses {
                    ui.label(format!("{name} +{}", amount(*value, *percent)));
                }
            }
        });
}

pub(crate) fn amount(value: i32, percent: bool) -> String {
    if percent {
        format!("{value}%")
    } else {
        value.to_string()
    }
}

/// An on/off button for one value of a filter: the game's icon once it has
/// been downloaded, its name until then.
pub(crate) fn icon_toggle<T: Ord + Copy>(
    ui: &mut egui::Ui,
    chosen: &mut BTreeSet<T>,
    value: T,
    name: &str,
    icon: Option<egui::TextureHandle>,
) {
    let on = chosen.contains(&value);
    let response = match icon {
        Some(icon) => {
            let image = egui::Image::new(&icon).fit_to_exact_size([26.0, 26.0].into());
            ui.add(egui::Button::image(image).selected(on))
                .on_hover_text(name)
        }
        None => ui.selectable_label(on, name),
    };
    if response.clicked() && !chosen.remove(&value) {
        chosen.insert(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_can_level_up_until_its_limit_breaks_cap() {
        let card = Card {
            id: 30001,
            character: String::new(),
            title: String::new(),
            rarity: 3,
            kind: Kind::Speed,
            released: 0,
            effects: Vec::new(),
            unique: None,
            hints: Vec::new(),
            events: Vec::new(),
            characters: Vec::new(),
        };
        let owned = |limit_break, level| Owned { limit_break, level };
        assert!(can_level(&card, Some(&owned(0, 29))));
        assert!(!can_level(&card, Some(&owned(0, 30))));
        assert!(can_level(&card, Some(&owned(1, 30))));
        assert!(!can_level(&card, None));
    }

    #[test]
    fn rows_fill_the_width() {
        for (room, expected) in [(800.0, 5), (1370.0, 8), (100.0, 1)] {
            let (across, width) = columns(room, MIN_TILE);
            assert_eq!(across, expected);
            let used = across as f32 * (width + GAP) - GAP;
            assert!((used - room).abs() < 0.01);
        }
        assert_eq!(columns(1370.0, MIN_TILE * 0.5).0, 16);
    }
}
