//! The "Deck reviewer": the decks saved for each Uma, looked over in detail:
//! what they add up to, which card gives which skill, and which skills are
//! worth the most in the race each deck is for.

use std::collections::{BTreeMap, HashMap};

use eframe::egui::{self, vec2};

use crate::{
    cards::{Card, Cards},
    cards_page::{amount, load},
    deck::{self, Build, Library, RACE_BONUS_TARGET, SavedDeck, Suits},
    deck_page::race_label,
    skill_score::{self, Sort},
    skills,
    trainees::Trainees,
};

/// How many of the most valuable skills are listed.
const TOP: usize = 20;

#[derive(Default)]
pub struct Review {
    /// Who the deck is for, and its number in her list.
    chosen: Option<(u32, usize)>,
    textures: HashMap<u32, egui::TextureHandle>,
}

/// One skill of the deck: what it is worth here, and who offers it.
struct Found {
    id: u32,
    suits: Suits,
    value: f32,
    /// Names of the cards that give it; empty if only the Uma has it.
    from: Vec<String>,
    hers: bool,
}

fn card_name(card: &Card) -> String {
    format!("{} {}", card.character, card.title)
}

/// Every skill the deck can bring to its race, with where each comes from.
fn gather(cards: &Cards, umas: &Trainees, trainee: u32, saved: &SavedDeck) -> Vec<Found> {
    let mut found: BTreeMap<u32, Found> = BTreeMap::new();
    let build = saved.build;
    let entry = |found: &'_ mut BTreeMap<u32, Found>, id: u32| {
        found.entry(id).or_insert_with(|| Found {
            id,
            suits: deck::suits(&cards.skills, id, build),
            value: skill_score::value(&cards.skills, id, build),
            from: Vec::new(),
            hers: false,
        });
    };
    for card in saved
        .cards
        .iter()
        .filter_map(|id| cards.all.iter().find(|c| c.id == *id))
    {
        for (id, _) in deck::card_skills(cards, card, Build::default()) {
            entry(&mut found, id);
            if let Some(f) = found.get_mut(&id) {
                f.from.push(card_name(card));
            }
        }
    }
    if let Some(own) = umas.get(trainee).map(|t| &t.skills) {
        let learned = own.awakening.iter().map(|&(_, id)| id);
        for id in own.unique.iter().chain(&own.innate).copied().chain(learned) {
            entry(&mut found, id);
            if let Some(f) = found.get_mut(&id) {
                f.hers = true;
            }
        }
    }
    found.into_values().collect()
}

fn where_from(found: &Found) -> Option<String> {
    let mut parts = Vec::new();
    if found.hers {
        parts.push("her own".to_owned());
    }
    parts.extend(found.from.iter().cloned());
    match parts.len() {
        0 => None,
        _ => Some(format!("from {}", parts.join(", "))),
    }
}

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
            .exact_size(250.0)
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
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| self.deck(ui, cards, umas, trainee, saved));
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
        ui.heading(&saved.name);
        ui.label(format!("{uma} · {}", race_label(saved.build)));
        ui.add_space(6.0);
        let chosen: Vec<&Card> = saved
            .cards
            .iter()
            .filter_map(|id| cards.all.iter().find(|c| c.id == *id))
            .collect();
        let found = gather(cards, umas, trainee, saved);
        self.pictures(ui, cards, &chosen, saved.build);
        ui.add_space(8.0);
        ui.columns(2, |columns| {
            summary(&mut columns[0], cards, saved, &found);
            top_skills(&mut columns[1], cards, &found);
        });
        ui.add_space(8.0);
        by_card(ui, cards, saved.build, &chosen);
    }

    /// The cards, each with how many skills it brings here.
    fn pictures(&mut self, ui: &mut egui::Ui, cards: &Cards, chosen: &[&Card], build: Build) {
        ui.horizontal_wrapped(|ui| {
            for card in chosen {
                if let std::collections::hash_map::Entry::Vacant(slot) =
                    self.textures.entry(card.id)
                    && let Some(picture) = load(ui.ctx(), cards, card.id, Some((360, 480)))
                {
                    slot.insert(picture);
                }
                let own = deck::card_skills(cards, card, build);
                let tailored = own.iter().filter(|s| s.1 == Suits::Tailored).count();
                let worth: f32 = own
                    .iter()
                    .map(|&(id, _)| skill_score::value(&cards.skills, id, build))
                    .sum();
                ui.vertical(|ui| {
                    ui.set_width(112.0);
                    let size = vec2(96.0, 128.0);
                    match self.textures.get(&card.id) {
                        Some(texture) => ui.add(egui::Image::new(texture).fit_to_exact_size(size)),
                        None => ui.add_sized(size, egui::Label::new(&card.character).truncate()),
                    }
                    .on_hover_text(card_name(card));
                    ui.small(format!("{} skills work", own.len()));
                    ui.small(format!("{tailored} made for it"));
                    ui.small(format!("worth {:.0} m", worth.max(0.0)));
                });
            }
        });
    }
}

/// What the deck adds up to.
fn summary(ui: &mut egui::Ui, cards: &Cards, saved: &SavedDeck, found: &[Found]) {
    ui.strong("Overview");
    let totals = deck::totals(cards, &saved.cards);
    let race = totals.deck.get("Race Bonus").map_or(0, |t| t.0);
    let color = if race >= RACE_BONUS_TARGET {
        egui::Color32::from_rgb(120, 200, 80)
    } else {
        ui.visuals().warn_fg_color
    };
    ui.colored_label(
        color,
        format!("Race Bonus {race}%, of {RACE_BONUS_TARGET}% suggested"),
    );
    egui::Grid::new("review_totals")
        .striped(true)
        .show(ui, |ui| {
            for (name, (value, percent)) in &totals.deck {
                if name != "Race Bonus" {
                    ui.label(name);
                    ui.label(amount(*value, *percent));
                    ui.end_row();
                }
            }
        });
    ui.add_space(6.0);
    let works = found.iter().filter(|f| f.suits != Suits::No).count();
    let tailored = found.iter().filter(|f| f.suits == Suits::Tailored).count();
    let shared = found.iter().filter(|f| f.from.len() > 1).count();
    let total: f32 = found.iter().map(|f| f.value).sum();
    ui.label(format!(
        "{works} of {} skills can activate here",
        found.len()
    ));
    ui.label(format!("{tailored} are made for this race"));
    ui.label(format!("{shared} are offered by more than one card"));
    ui.label(format!("Together worth about {total:.0} m"));
    ui.add_space(6.0);
    ui.strong("Skills that work, by kind");
    for kind in Sort::ALL {
        let of_kind = found
            .iter()
            .filter(|f| f.suits != Suits::No)
            .filter(|f| {
                let stats = cards.skills.get(&f.id).and_then(|s| s.stats.as_ref());
                stats.is_some_and(|t| kind.matches(t))
            })
            .count();
        ui.label(format!("{}: {of_kind}", kind.label()));
    }
}

/// The skills worth the most in this race, with who gives each.
fn top_skills(ui: &mut egui::Ui, cards: &Cards, found: &[Found]) {
    ui.strong(format!("Most valuable skills (top {TOP})"));
    let mut list: Vec<&Found> = found.iter().filter(|f| f.suits != Suits::No).collect();
    list.sort_by(|a, b| b.value.total_cmp(&a.value));
    for f in list.into_iter().take(TOP) {
        let tag = where_from(f);
        skills::show_worth(
            ui,
            &cards.skills,
            f.id,
            tag.as_deref(),
            false,
            Some(f.value),
        );
    }
}

/// Each card's own skills for this race, worth first.
fn by_card(ui: &mut egui::Ui, cards: &Cards, build: Build, chosen: &[&Card]) {
    ui.strong("Which card gives what");
    for card in chosen {
        let mut own = deck::card_skills(cards, card, build);
        own.sort_by(|a, b| {
            let value = |id| skill_score::value(&cards.skills, id, build);
            value(b.0).total_cmp(&value(a.0))
        });
        egui::CollapsingHeader::new(format!("{} ({} skills)", card_name(card), own.len()))
            .id_salt(("review_card", card.id))
            .default_open(true)
            .show(ui, |ui| {
                for (id, suits) in own {
                    let metres = skill_score::value(&cards.skills, id, build);
                    let tag = (suits == Suits::Tailored).then_some("made for it");
                    skills::show_worth(ui, &cards.skills, id, tag, false, Some(metres));
                }
            });
    }
}
