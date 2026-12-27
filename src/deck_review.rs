//! The "Deck reviewer": the decks saved for each Uma as a table. The Uma and
//! her six cards are the columns, every skill they can give a row, and each
//! cell says how that one gives it. The rows can be put in different orders.

use std::collections::{BTreeMap, HashMap};

use eframe::egui::{self, vec2};

use crate::{
    card_list,
    cards::{Card, Cards},
    cards_page::load,
    deck::{self, Library, RACE_BONUS_TARGET, SavedDeck, Suits},
    deck_page::race_label,
    pick::Pick,
    skill_score::{self, Sort},
    skills,
    trainees::Trainees,
};

/// What the skill rows are put in order by.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Order {
    #[default]
    Value,
    Cheapest,
    ValuePerPoint,
    Hint,
    Sources,
    Name,
}

impl Order {
    const ALL: [Self; 6] = [
        Self::Value,
        Self::Cheapest,
        Self::ValuePerPoint,
        Self::Hint,
        Self::Sources,
        Self::Name,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Value => "Most valuable",
            Self::Cheapest => "Cheapest",
            Self::ValuePerPoint => "Best value per point",
            Self::Hint => "Highest average hint",
            Self::Sources => "Most sources",
            Self::Name => "Name",
        }
    }
}

#[derive(Default)]
pub struct Review {
    /// Who the deck is for, and its number in her list.
    chosen: Option<(u32, usize)>,
    order: Order,
    /// Also the skills that can't activate in the deck's race.
    all: bool,
    only: Option<Sort>,
    textures: HashMap<u32, egui::TextureHandle>,
    uma_textures: HashMap<String, egui::TextureHandle>,
}

/// How one of the deck's members gives a skill.
#[derive(Clone, Copy, Default)]
struct Source {
    /// The level of hint training gives it at; 0 if it doesn't.
    hint: u8,
    event: bool,
    own: bool,
}

impl Source {
    fn any(self) -> bool {
        self.hint > 0 || self.event || self.own
    }

    fn text(self) -> String {
        let mut parts = Vec::new();
        if self.own {
            parts.push("Own".to_owned());
        }
        if self.hint > 0 {
            parts.push(format!("Hint Lv {}", self.hint));
        }
        if self.event {
            parts.push("Event".to_owned());
        }
        parts.join(" + ")
    }
}

/// A skill of the deck with its numbers and where each member gives it.
struct Row {
    id: u32,
    suits: Suits,
    /// In metres, for the deck's race.
    value: f32,
    /// Skill points to get it, with the base skill if it needs one and after
    /// any hint discount.
    best_cost: Option<u32>,
    /// What the skill alone costs, and the white skill it needs first.
    own_cost: Option<u32>,
    base: Option<(u32, u32)>,
    average_hint: f32,
    /// The Uma first, then the cards in the deck's order.
    from: Vec<Source>,
}

/// What a hint level takes off a skill's price, in percent.
fn discount(level: u8) -> u32 {
    match level {
        0 => 0,
        1 => 10,
        2 => 20,
        3 => 30,
        4 => 35,
        _ => 40,
    }
}

fn card_name(card: &Card) -> String {
    format!("{} {}", card.character, card.title)
}

/// Every skill the deck can bring to its race, and who gives it how.
fn gather(cards: &Cards, umas: &Trainees, trainee: u32, saved: &SavedDeck) -> Vec<Row> {
    let members: Vec<&Card> = saved
        .cards
        .iter()
        .filter_map(|id| cards.all.iter().find(|c| c.id == *id))
        .collect();
    let mut rows: BTreeMap<u32, Vec<Source>> = BTreeMap::new();
    let width = members.len() + 1;
    let mut give = |id: u32, slot: usize, edit: &dyn Fn(&mut Source)| {
        let row = rows
            .entry(id)
            .or_insert_with(|| vec![Source::default(); width]);
        edit(&mut row[slot]);
    };
    if let Some(own) = umas.get(trainee).map(|t| &t.skills) {
        let learned = own.awakening.iter().map(|&(_, id)| id);
        for id in own.unique.iter().chain(&own.innate).copied().chain(learned) {
            give(id, 0, &|s| s.own = true);
        }
    }
    for (n, card) in members.iter().enumerate() {
        let level = card_list::level(card, cards.owned.get(&card.id));
        // Hints start at level 1; the card's bonus raises them.
        let bonus = card_list::boost(card, "Hint Levels", level).map_or(0, |b| b.0);
        let hint = (1 + bonus).clamp(1, 5) as u8;
        for &id in &card.hints {
            give(id, n + 1, &|s| s.hint = hint);
        }
        for id in card_list::event_skills(card, &cards.choices) {
            give(id, n + 1, &|s| s.event = true);
        }
    }
    // Only hints bring a price down; what an event or her own list gives
    // is still given the price it would cost.
    let top_hint = |id: u32| {
        rows.get(&id)
            .and_then(|from| from.iter().map(|s| s.hint).max())
            .unwrap_or(0)
    };
    let price = |id: u32| -> Option<u32> {
        let cost = cards.skills.get(&id)?.stats.as_ref()?.cost?;
        Some(cost * (100 - discount(top_hint(id))) / 100)
    };
    // The base skill of a gold one isn't taken as hinted for certain: how
    // likely it is to come up in a run, from each card that hints it, sets how
    // much of the discount is counted.
    let expected_price = |id: u32| -> Option<u32> {
        let cost = cards.skills.get(&id)?.stats.as_ref()?.cost?;
        let mut chances: Vec<(u32, f32)> = Vec::new();
        for (n, card) in members.iter().enumerate() {
            let hint = rows.get(&id).map_or(0, |from| from[n + 1].hint);
            if hint == 0 {
                continue;
            }
            let level = card_list::level(card, cards.owned.get(&card.id));
            let more = card_list::boost(card, "Hint Frequency", level).map_or(0, |b| b.0);
            let events = HINTS_PER_RUN * (100 + more.max(0)) as f32 / 100.0;
            // Each hint picks one of the card's hint skills.
            let each = 1.0 / card.hints.len().max(1) as f32;
            chances.push((discount(hint), 1.0 - (1.0 - each).powf(events)));
        }
        // Counting the best discounts first, each only if the better ones missed.
        chances.sort_by_key(|c| std::cmp::Reverse(c.0));
        let (mut missed, mut expected) = (1.0_f32, 0.0_f32);
        for (off, chance) in chances {
            expected += missed * chance * off as f32;
            missed *= 1.0 - chance;
        }
        Some((cost as f32 * (100.0 - expected) / 100.0).round() as u32)
    };
    // A gold skill is learned on top of the white one it grows from.
    let base_of = |id: u32| -> Option<(u32, u32)> {
        let stats = cards.skills.get(&id)?.stats.as_ref()?;
        if cards.skills.get(&id)?.rarity != 2 {
            return None;
        }
        let (base, _) = cards
            .skills
            .iter()
            .filter(|(_, s)| s.rarity == 1)
            .filter_map(|(&other, s)| Some((other, s.stats.as_ref()?)))
            .filter(|(_, t)| {
                t.group == stats.group && t.group_rate > 0 && t.group_rate < stats.group_rate
            })
            .max_by_key(|(_, t)| t.group_rate)
            .map(|(other, t)| (other, t.group_rate))?;
        Some((base, expected_price(base)?))
    };
    rows.iter()
        .map(|(&id, from)| {
            let own_cost = price(id);
            let base = base_of(id);
            let best_cost = own_cost.map(|c| c + base.map_or(0, |b| b.1));
            let hints: Vec<f32> = from
                .iter()
                .filter(|s| s.hint > 0)
                .map(|s| f32::from(s.hint))
                .collect();
            let average_hint = if hints.is_empty() {
                0.0
            } else {
                hints.iter().sum::<f32>() / hints.len() as f32
            };
            Row {
                id,
                suits: deck::suits(&cards.skills, id, saved.build),
                value: skill_score::value(&cards.skills, id, saved.build),
                best_cost,
                own_cost,
                base,
                average_hint,
                from: from.clone(),
            }
        })
        .collect()
}

/// The first thing a skill does, as a few words.
fn effect(cards: &Cards, id: u32) -> String {
    let stats = cards.skills.get(&id).and_then(|s| s.stats.as_ref());
    let way = stats.and_then(|t| t.ways.iter().find(|w| !w.effects.is_empty()));
    way.map_or_else(String::new, |w| {
        let text: Vec<String> = w.effects.iter().map(skills::Effect::text).collect();
        match w.duration {
            Some(d) => format!("{} for {d}s", text.join(", ")),
            None => text.join(", "),
        }
    })
}

/// How many hints a card gives in a run, before its Hint Frequency; a rough figure.
const HINTS_PER_RUN: f32 = 8.0;

const NAME_WIDTH: f32 = 270.0;
const FIGURE_WIDTH: f32 = 66.0;
const ROW_HEIGHT: f32 = 38.0;

impl Review {
    pub fn show(&mut self, ui: &mut egui::Ui, library: &Library, cards: &Cards, umas: &Trainees) {
        if library.all().next().is_none() {
            ui.label(
                "No decks saved yet. Build one in the Deck viewer and use Save on its Saved tab.",
            );
            return;
        }
        if self
            .chosen
            .is_none_or(|(t, i)| library.of(t).get(i).is_none())
        {
            self.chosen = library.all().next().map(|(t, i, _)| (t, i));
        }
        egui::Panel::left("deck_review_list")
            .exact_size(220.0)
            .resizable(false)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.list(ui, library, umas));
            });
        let Some((trainee, index)) = self.chosen else {
            return;
        };
        let Some(saved) = library.of(trainee).get(index) else {
            return;
        };
        self.deck(ui, cards, umas, trainee, saved);
    }

    fn list(&mut self, ui: &mut egui::Ui, library: &Library, umas: &Trainees) {
        let mut last = None;
        for (trainee, index, saved) in library.all() {
            if last != Some(trainee) {
                last = Some(trainee);
                ui.add_space(6.0);
                let name = umas.get(trainee).map_or_else(
                    || "Unknown".to_owned(),
                    |t| format!("{} {}", t.name, t.title),
                );
                ui.strong(name);
            }
            let text = format!("{}\n{}", saved.name, race_label(saved.build));
            let here = self.chosen == Some((trainee, index));
            if ui.selectable_label(here, text).clicked() {
                self.chosen = Some((trainee, index));
            }
        }
    }

    fn deck(
        &mut self,
        ui: &mut egui::Ui,
        cards: &Cards,
        umas: &Trainees,
        trainee: u32,
        saved: &SavedDeck,
    ) {
        let uma = umas.get(trainee).map_or_else(
            || "Unknown".to_owned(),
            |t| format!("{} {}", t.name, t.title),
        );
        ui.horizontal(|ui| {
            ui.heading(&saved.name);
            ui.label(format!("{uma} · {}", race_label(saved.build)));
        });
        let members: Vec<&Card> = saved
            .cards
            .iter()
            .filter_map(|id| cards.all.iter().find(|c| c.id == *id))
            .collect();
        let mut rows = gather(cards, umas, trainee, saved);
        self.controls(ui, cards, saved, &rows);
        if !self.all {
            rows.retain(|r| r.suits != Suits::No);
        }
        if let Some(kind) = self.only {
            rows.retain(|r| {
                let stats = cards.skills.get(&r.id).and_then(|s| s.stats.as_ref());
                stats.is_some_and(|t| kind.matches(t))
            });
        }
        self.sort(cards, &mut rows);

        let source_width = ((ui.available_width() - NAME_WIDTH - 3.0 * FIGURE_WIDTH - 24.0)
            / (members.len() + 1) as f32)
            .clamp(64.0, 130.0);
        self.header(ui, cards, umas, trainee, &members, source_width);
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(
            ui,
            ROW_HEIGHT,
            rows.len(),
            |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (n, row) in rows[range.clone()].iter().enumerate() {
                    self.row(ui, cards, row, range.start + n, source_width);
                }
            },
        );
    }

    fn controls(&mut self, ui: &mut egui::Ui, cards: &Cards, saved: &SavedDeck, rows: &[Row]) {
        let totals = deck::totals(cards, &saved.cards);
        let race = totals.deck.get("Race Bonus").map_or(0, |t| t.0);
        let works = rows.iter().filter(|r| r.suits != Suits::No).count();
        let tailored = rows.iter().filter(|r| r.suits == Suits::Tailored).count();
        let color = if race >= RACE_BONUS_TARGET {
            egui::Color32::from_rgb(120, 200, 80)
        } else {
            ui.visuals().warn_fg_color
        };
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(color, format!("Race Bonus {race}%"));
            ui.label(format!(
                "· {works} of {} skills can activate, {tailored} made for this race",
                rows.len()
            ));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Sort by");
            egui::ComboBox::from_id_salt("review_order")
                .selected_text(self.order.label())
                .show_ui(ui, |ui| {
                    for order in Order::ALL {
                        ui.pick(&mut self.order, order, order.label());
                    }
                });
            ui.label("Only");
            egui::ComboBox::from_id_salt("review_kind")
                .width(110.0)
                .selected_text(self.only.map_or("any skill", Sort::label))
                .show_ui(ui, |ui| {
                    ui.pick(&mut self.only, None, "any skill");
                    for kind in Sort::ALL {
                        ui.pick(&mut self.only, Some(kind), kind.label());
                    }
                });
            ui.checkbox(&mut self.all, "Show skills that can't activate");
        });
    }

    fn sort(&self, cards: &Cards, rows: &mut [Row]) {
        let name = |r: &Row| skills::name(&cards.skills, r.id);
        match self.order {
            Order::Value => rows.sort_by(|a, b| b.value.total_cmp(&a.value)),
            Order::Cheapest => rows.sort_by_key(|r| r.best_cost.unwrap_or(u32::MAX)),
            Order::ValuePerPoint => {
                let per = |r: &Row| r.value / r.best_cost.map_or(f32::MAX, |c| c.max(1) as f32);
                rows.sort_by(|a, b| per(b).total_cmp(&per(a)));
            }
            Order::Hint => rows.sort_by(|a, b| b.average_hint.total_cmp(&a.average_hint)),
            Order::Sources => {
                rows.sort_by_key(|r| std::cmp::Reverse(r.from.iter().filter(|s| s.any()).count()))
            }
            Order::Name => rows.sort_by_key(name),
        }
    }

    /// The Uma and her cards, one above each column.
    fn header(
        &mut self,
        ui: &mut egui::Ui,
        cards: &Cards,
        umas: &Trainees,
        trainee: u32,
        members: &[&Card],
        source_width: f32,
    ) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                vec2(NAME_WIDTH, 112.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_size(vec2(NAME_WIDTH, 112.0));
                    ui.add_space(70.0);
                    ui.strong("Skill");
                },
            );
            for title in ["Worth", "Cost", "Avg hint"] {
                ui.allocate_ui_with_layout(
                    vec2(FIGURE_WIDTH, 112.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_min_size(vec2(FIGURE_WIDTH, 112.0));
                        ui.add_space(70.0);
                        ui.strong(title);
                    },
                );
            }
            ui.allocate_ui_with_layout(
                vec2(source_width, 112.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_size(vec2(source_width, 112.0));
                    let tile = vec2(64.0, 86.0);
                    crate::stable_page::portrait(
                        &mut self.uma_textures,
                        ui,
                        &umas.picture(trainee),
                        tile,
                    );
                    ui.small("Uma");
                },
            );
            for card in members {
                if let std::collections::hash_map::Entry::Vacant(slot) =
                    self.textures.entry(card.id)
                    && let Some(picture) = load(ui.ctx(), cards, card.id, Some((360, 480)))
                {
                    slot.insert(picture);
                }
                ui.allocate_ui_with_layout(
                    vec2(source_width, 112.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_min_size(vec2(source_width, 112.0));
                        let size = vec2(64.0, 86.0);
                        match self.textures.get(&card.id) {
                            Some(texture) => {
                                ui.add(egui::Image::new(texture).fit_to_exact_size(size))
                            }
                            None => {
                                ui.add_sized(size, egui::Label::new(&card.character).truncate())
                            }
                        }
                        .on_hover_text(card_name(card));
                        ui.add(
                            egui::Label::new(egui::RichText::new(&card.character).size(11.0))
                                .truncate(),
                        );
                    },
                );
            }
        });
    }

    fn row(&self, ui: &mut egui::Ui, cards: &Cards, row: &Row, n: usize, source_width: f32) {
        let skill = cards.skills.get(&row.id);
        let rect = ui.available_rect_before_wrap();
        let band = egui::Rect::from_min_size(rect.min, vec2(rect.width(), ROW_HEIGHT));
        if n.is_multiple_of(2) {
            ui.painter()
                .rect_filled(band, 0.0, ui.visuals().faint_bg_color);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                vec2(NAME_WIDTH, ROW_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_size(vec2(NAME_WIDTH, ROW_HEIGHT));
                    ui.add_space(4.0);
                    skills::draw_icon(ui, skill);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let dim = row.suits == Suits::No;
                        let mut color = skills::rarity_color(ui, skill.map_or(1, |s| s.rarity));
                        if dim {
                            color = color.gamma_multiply(0.5);
                        }
                        let label = ui.add(
                            egui::Label::new(
                                egui::RichText::new(skills::name(&cards.skills, row.id))
                                    .size(15.0)
                                    .color(color),
                            )
                            .truncate(),
                        );
                        if let Some(skill) = skill {
                            label.on_hover_text(skill.hover());
                        }
                        let mut line = effect(cards, row.id);
                        if row.suits == Suits::Tailored {
                            line = format!("Made for it · {line}");
                        }
                        ui.add(
                            egui::Label::new(egui::RichText::new(line).size(12.0).weak())
                                .truncate(),
                        );
                    });
                },
            );
            let figure = |ui: &mut egui::Ui, text: String| {
                ui.allocate_ui_with_layout(
                    vec2(FIGURE_WIDTH, ROW_HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_size(vec2(FIGURE_WIDTH, ROW_HEIGHT));
                        ui.label(text)
                    },
                );
            };
            figure(ui, format!("{:+.1} m", row.value));
            ui.allocate_ui_with_layout(
                vec2(FIGURE_WIDTH, ROW_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_size(vec2(FIGURE_WIDTH, ROW_HEIGHT));
                    let total = row
                        .best_cost
                        .map_or_else(|| "?".to_owned(), |c| c.to_string());
                    let Some((base, base_cost)) = row.base else {
                        ui.label(total);
                        return;
                    };
                    // A gold skill: the total, then what it is made of.
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let label = ui.label(total);
                        let own = row.own_cost.unwrap_or(0);
                        let parts = format!("{base_cost} + {own}");
                        ui.label(egui::RichText::new(parts).size(11.5).weak());
                        let base = skills::name(&cards.skills, base);
                        label.on_hover_text(format!("{base}: {base_cost} on average, as its hints may or may not come\nThis skill: {own}"));
                    });
                },
            );
            figure(
                ui,
                if row.average_hint > 0.0 {
                    format!("{:.1}", row.average_hint)
                } else {
                    "-".to_owned()
                },
            );
            for source in &row.from {
                ui.allocate_ui_with_layout(
                    vec2(source_width, ROW_HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_size(vec2(source_width, ROW_HEIGHT));
                        if source.any() {
                            ui.add(
                                egui::Label::new(egui::RichText::new(source.text()).size(13.0))
                                    .truncate(),
                            );
                        }
                    },
                );
            }
        });
    }
}
