//! The "Deck" page: cards ranked for one race on the left, the six chosen and
//! what they add up to on the right.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, hash_map::Entry},
    path::{Path, PathBuf},
};

use eframe::egui::{self, Color32, Rect, pos2, vec2};

use crate::{
    art::{Art, Icon},
    card_list, card_tile,
    cards::{self, Card, Cards, Kind, Owned},
    cards_page::{BAR_SPACE, GAP, MIN_TILE, amount, columns, icon_toggle, load},
    deck::{
        self, Build, Deck, Library, RACE_BONUS_TARGET, Refused, SAVED_PER_UMA, SavedDeck, Suits,
    },
    deck_review::Review,
    pick::Pick,
    race,
    scroll::LeftScroll,
    skill_score::{self, Sort},
    skills,
    textures::{Texture, Textures, game_font},
    trainees::{GROUPS, Trainees, grade},
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Order {
    #[default]
    Tailored,
    Skills,
    Value,
    /// Most skills of this kind that work.
    Kind(Sort),
    Friendship,
    Training,
    Race,
    Specialty,
    HintLevels,
    HintFrequency,
}

impl Order {
    const ALL: [Self; 16] = [
        Self::Tailored,
        Self::Skills,
        Self::Value,
        Self::Kind(Sort::Speed),
        Self::Kind(Sort::Acceleration),
        Self::Kind(Sort::Recovery),
        Self::Kind(Sort::Debuff),
        Self::Kind(Sort::Start),
        Self::Kind(Sort::Vision),
        Self::Kind(Sort::Lane),
        Self::Friendship,
        Self::Training,
        Self::Race,
        Self::Specialty,
        Self::HintLevels,
        Self::HintFrequency,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Kind(Sort::Speed) => "Most speed skills that work",
            Self::Kind(Sort::Acceleration) => "Most acceleration skills that work",
            Self::Kind(Sort::Recovery) => "Most recovery skills that work",
            Self::Kind(Sort::Debuff) => "Most debuff skills that work",
            Self::Kind(Sort::Start) => "Most start skills that work",
            Self::Kind(Sort::Vision) => "Most vision skills that work",
            Self::Kind(Sort::Lane) => "Most lane skills that work",
            Self::Tailored => "Skills made for this race",
            Self::Skills => "Skills that work",
            Self::Value => "Skill value (rough metres)",
            Self::Friendship => "Friendship Bonus",
            Self::Training => "Training Effectiveness",
            Self::Race => "Race Bonus",
            Self::Specialty => "Specialty Priority",
            Self::HintLevels => "Hint Levels",
            Self::HintFrequency => "Hint Frequency",
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Tab {
    #[default]
    Totals,
    Skills,
    Saved,
}

/// A card in the list, with what it brings to this race.
struct Listed<'a> {
    card: &'a Card,
    skills: Vec<(u32, Suits)>,
    tailored: usize,
    /// What its skills are worth here, in tenths of a metre.
    value: i32,
    /// How many of its skills that work are of each `Sort::ALL` kind.
    kinds: [i32; 7],
}

impl Listed<'_> {
    /// Bigger is better.
    fn rank(&self, order: Order, owned: Option<&Owned>) -> (i32, i32, u8) {
        let boost = |name| {
            let level = card_list::level(self.card, owned);
            card_list::boost(self.card, name, level).map_or(0, |b| b.0)
        };
        let count = self.skills.len() as i32;
        let (first, second) = match order {
            Order::Tailored => (self.tailored as i32, count),
            Order::Skills => (count, self.tailored as i32),
            Order::Value => (self.value, count),
            Order::Kind(sort) => (
                self.kinds[Sort::ALL.iter().position(|&k| k == sort).unwrap_or(0)],
                self.value,
            ),
            _ => (boost(order.label()), self.tailored as i32),
        };
        (first, second, self.card.rarity)
    }
}

/// Putting a deck together, or looking over the saved ones.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum View {
    #[default]
    Viewer,
    Reviewer,
}

#[derive(Default)]
pub struct DeckPage {
    view: View,
    review: Review,
    file: PathBuf,
    deck: Deck,
    library_file: PathBuf,
    library: Library,
    /// A saved deck whose "Delete" has been clicked once.
    deleting: Option<usize>,
    search: String,
    kinds: BTreeSet<Kind>,
    borrow: bool,
    order: Order,
    /// Show only cards, and skills, that do this.
    only: Option<Sort>,
    tab: Tab,
    status: String,
    textures: HashMap<u32, egui::TextureHandle>,
    scroll: LeftScroll,
    art: Art,
}

impl DeckPage {
    pub fn new(dir: &Path) -> Self {
        let file = dir.join("deck.json");
        let library_file = dir.join("decks.json");
        let mut status = String::new();
        let library = cards::load(&library_file).unwrap_or_else(|e: anyhow::Error| {
            // Set aside rather than written over by the next save.
            let aside = library_file.with_extension("damaged");
            status = match std::fs::rename(&library_file, &aside) {
                Ok(()) => format!("Saved decks couldn't be read, kept as {}.", aside.display()),
                Err(_) => format!("Saved decks couldn't be read: {e:#}"),
            };
            Library::default()
        });
        Self {
            library,
            library_file,
            status,
            // A damaged file only means starting the deck again.
            deck: cards::load(&file).unwrap_or_default(),
            file,
            ..Self::default()
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        cards: &Cards,
        umas: &Trainees,
        textures: &mut Textures,
        zoom: f32,
    ) {
        let before = self.deck.clone();
        let library_before = self.library.clone();
        // Cards showing the Uma herself can't be in her deck.
        if let Some(trainee) = self.deck.trainee.and_then(|id| umas.get(id)) {
            self.deck.leave_out(cards, trainee.character());
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.view, View::Viewer, "Deck viewer");
            ui.selectable_value(&mut self.view, View::Reviewer, "Deck reviewer");
        });
        if self.view == View::Reviewer {
            self.review.show(ui, &self.library, cards, umas);
            return;
        }
        self.panel(ui, cards, umas, textures);
        self.race(ui, umas);
        self.filters(ui, cards);
        if !self.status.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, &self.status);
        }
        ui.separator();
        self.list(ui, cards, umas, textures, zoom);

        if self.library != library_before
            && let Err(e) = cards::save(&self.library_file, &self.library)
        {
            self.status = format!("Couldn't save: {e:#}");
        }
        if self.deck.trainee != before.trainee {
            self.deleting = None;
        }
        if self.deck != before {
            if self.deck.cards != before.cards {
                self.status.clear();
            }
            if let Err(e) = cards::save(&self.file, &self.deck) {
                self.status = format!("Couldn't save: {e:#}");
            }
        }
    }

    /// Who is trained, and for which race.
    fn race(&mut self, ui: &mut egui::Ui, umas: &Trainees) {
        let label = |id: u32| {
            umas.get(id)
                .map(|t| format!("{} {}", t.name, t.title))
                .unwrap_or_default()
        };
        let mine = umas
            .released()
            .filter(|t| umas.mine.get(&t.id).is_some_and(|u| u.owned));
        let before = self.deck.trainee;
        ui.horizontal(|ui| {
            ui.label("Uma");
            egui::ComboBox::from_id_salt("deck_uma")
                .width(320.0)
                .height(400.0)
                .selected_text(before.map_or_else(|| "Anyone".to_owned(), label))
                .show_ui(ui, |ui| {
                    ui.pick(&mut self.deck.trainee, None, "Anyone");
                    for trainee in mine {
                        let id = Some(trainee.id);
                        ui.pick(&mut self.deck.trainee, id, label(trainee.id));
                    }
                });
        });
        let aptitudes = self
            .deck
            .trainee
            .and_then(|id| umas.get(id))
            .and_then(|t| t.aptitudes);
        // A newly chosen Uma starts at what she is best at.
        if self.deck.trainee != before
            && let Some(aptitudes) = aptitudes
        {
            let best =
                |grades: &[u8]| (0..grades.len()).max_by_key(|&i| (grades[i], grades.len() - i));
            let event = self.deck.build.event;
            let race = event.and_then(race::find);
            self.deck.build = Build {
                track: race
                    .as_ref()
                    .map(|r| r.track)
                    .or_else(|| best(&aptitudes.track)),
                distance: race
                    .as_ref()
                    .map(|r| r.distance)
                    .or_else(|| best(&aptitudes.distance)),
                style: best(&aptitudes.style),
                event,
            };
        }
        ui.horizontal(|ui| {
            ui.label("Race");
            let build = &mut self.deck.build;
            let before = build.event;
            let chosen = before.and_then(race::find);
            egui::ComboBox::from_id_salt("deck_event")
                .width(220.0)
                .selected_text(chosen.as_ref().map_or("Any", |r| r.name.as_str()))
                .show_ui(ui, |ui| {
                    ui.pick(&mut build.event, None, "Any");
                    for race in race::all() {
                        ui.pick(
                            &mut build.event,
                            Some(race.id),
                            format!("{} {}", race.group, race.name),
                        );
                    }
                });
            if let Some(race) = build.event.and_then(race::find) {
                if build.event != before {
                    build.track = Some(race.track);
                    build.distance = Some(race.distance);
                }
                ui.weak(&race.details);
            }
        });
        let build = &mut self.deck.build;
        let settled = build.event.is_some();
        let chosen = [&mut build.track, &mut build.distance, &mut build.style];
        ui.horizontal(|ui| {
            for (n, ((group, names), chosen)) in GROUPS.into_iter().zip(chosen).enumerate() {
                let label = |i: usize| match aptitudes {
                    Some(a) => format!("{} ({})", names[i], grade(a.groups()[n][i])),
                    None => names[i].to_owned(),
                };
                ui.label(group);
                // A particular race settles its track and distance.
                ui.add_enabled_ui(n == 2 || !settled, |ui| {
                    egui::ComboBox::from_id_salt(("deck_race", n))
                        .width(105.0)
                        .selected_text(chosen.map_or_else(|| "Any".to_owned(), label))
                        .show_ui(ui, |ui| {
                            ui.pick(chosen, None, "Any");
                            for i in 0..names.len() {
                                ui.pick(chosen, Some(i), label(i));
                            }
                        });
                });
                ui.add_space(6.0);
            }
        });
    }

    fn filters(&mut self, ui: &mut egui::Ui, cards: &Cards) {
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(&mut self.search).hint_text("Search a name");
            ui.add(field.desired_width(200.0));
            ui.label("Best first by");
            egui::ComboBox::from_id_salt("deck_order")
                .width(200.0)
                .selected_text(self.order.label())
                .show_ui(ui, |ui| {
                    for order in Order::ALL {
                        ui.pick(&mut self.order, order, order.label());
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label("Only with a skill that works for");
            let text = self.only.map_or("anything", Sort::label);
            egui::ComboBox::from_id_salt("deck_only")
                .width(120.0)
                .selected_text(text)
                .show_ui(ui, |ui| {
                    ui.pick(&mut self.only, None, "anything");
                    for sort in Sort::ALL {
                        ui.pick(&mut self.only, Some(sort), sort.label());
                    }
                });
        });
        ui.horizontal_wrapped(|ui| {
            let dir = cards.art_dir();
            for kind in Kind::ALL {
                let icon = self.art.get(ui.ctx(), dir.clone(), Icon::Type(kind));
                icon_toggle(ui, &mut self.kinds, kind, &format!("{kind:?}"), icon);
            }
            ui.separator();
            ui.checkbox(&mut self.borrow, "Show cards to borrow");
        });
    }

    fn list(
        &mut self,
        ui: &mut egui::Ui,
        cards: &Cards,
        umas: &Trainees,
        textures: &mut Textures,
        zoom: f32,
    ) {
        if cards.owned.is_empty() && !self.borrow {
            ui.label("Add your cards first, from a screenshot or the Cards page.");
            return;
        }
        if cards.skills.values().any(|s| s.when.is_none()) {
            let text = "Import from the game (in Settings) first, to filter skills by race.";
            ui.colored_label(ui.visuals().warn_fg_color, text);
            return;
        }
        let herself = self.deck.trainee.and_then(|id| umas.get(id));
        let herself = herself.map(|t| t.character());
        let search = self.search.to_lowercase();
        let build = self.deck.build;
        let mut listed: Vec<Listed> = cards
            .released()
            .filter(|c| self.borrow || cards.owned.contains_key(&c.id))
            .filter(|c| self.kinds.is_empty() || self.kinds.contains(&c.kind))
            .filter(|c| herself.is_none_or(|h| !c.characters.contains(&h)))
            .filter(|c| {
                let name = format!("{} {}", c.character, c.title).to_lowercase();
                name.contains(&search)
            })
            .map(|card| {
                let skills = deck::card_skills(cards, card, build);
                let tailored = skills.iter().filter(|s| s.1 == Suits::Tailored).count();
                let value = skills
                    .iter()
                    .map(|&(id, _)| skill_score::value(&cards.skills, id, build))
                    .sum::<f32>();
                let mut kinds = [0; 7];
                for &(id, _) in &skills {
                    let Some(stats) = cards.skills.get(&id).and_then(|s| s.stats.as_ref()) else {
                        continue;
                    };
                    for (n, sort) in Sort::ALL.into_iter().enumerate() {
                        kinds[n] += i32::from(sort.matches(stats));
                    }
                }
                Listed {
                    card,
                    skills,
                    kinds,
                    tailored,
                    value: (value * 10.0).round() as i32,
                }
            })
            .collect();
        if let Some(only) = self.only {
            let at = Sort::ALL.iter().position(|&k| k == only).unwrap_or(0);
            listed.retain(|l| l.kinds[at] > 0);
        }
        let order = self.order;
        listed
            .sort_by_cached_key(|l| std::cmp::Reverse(l.rank(order, cards.owned.get(&l.card.id))));

        let (across, width) = columns(ui.available_width() - BAR_SPACE, MIN_TILE * zoom);
        let rows = listed.len().div_ceil(across);
        let mut scroll = std::mem::take(&mut self.scroll);
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        scroll.show_rows(ui, width * card_tile::ASPECT, rows, |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    for entry in listed.iter().skip(row * across).take(across) {
                        self.listed_tile(ui, width, cards, textures, entry);
                    }
                });
            }
        });
        self.scroll = scroll;
    }

    /// Click to put in the deck or take out.
    fn listed_tile(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
        cards: &Cards,
        textures: &mut Textures,
        entry: &Listed,
    ) {
        let card = entry.card;
        let owned = cards.owned.get(&card.id).copied();
        let response = self.tile(ui, width, cards, textures, card, owned);
        if response.clicked() {
            match self.deck.toggle(cards, card.id) {
                Ok(()) => self.status.clear(),
                Err(Refused::Full) => {
                    self.status = "The deck is full. Click one of its cards to take it out.".into();
                }
                Err(Refused::SameUma(other)) => {
                    let other = cards.all.iter().find(|c| c.id == other);
                    let name = other.map_or("another card", |c| &c.character);
                    self.status = format!("{name} in the deck already shows the same Uma.");
                }
            }
        }

        let text = match self.order {
            Order::Tailored if self.deck.build != Build::default() => {
                format!("{} for this race", entry.tailored)
            }
            Order::Tailored | Order::Skills => format!("{} skills", entry.skills.len()),
            Order::Kind(sort) => {
                let n = Sort::ALL.iter().position(|&k| k == sort).unwrap_or(0);
                format!("{} {}", entry.kinds[n], sort.label())
            }
            order => {
                let level = card_list::level(card, owned.as_ref());
                card_list::boost(card, order.label(), level)
                    .map_or_else(|| "-".to_owned(), |(v, percent)| amount(v, percent))
            }
        };
        pill(ui, response.rect, width * 0.29, &text);
        let state = if self.deck.cards.contains(&card.id) {
            Some("In deck")
        } else {
            self.deck.clash(cards, card).map(|_| "Same Uma")
        };
        if let Some(state) = state {
            pill(ui, response.rect, response.rect.height() * 0.62, state);
        }

        response.on_hover_ui(|ui| {
            ui.strong(format!("{} {}", card.character, card.title));
            for (heading, wanted) in [
                ("Made for this race", Suits::Tailored),
                ("Also work", Suits::Yes),
            ] {
                let mut list = entry.skills.iter().filter(|s| s.1 == wanted).peekable();
                if list.peek().is_some() {
                    ui.add_space(4.0);
                    ui.weak(heading);
                    for &(id, _) in list {
                        let metres = skill_score::value(&cards.skills, id, Build::default());
                        skills::show_worth(ui, &cards.skills, id, None, false, Some(metres));
                    }
                }
            }
        });
    }

    fn tile(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
        cards: &Cards,
        textures: &mut Textures,
        card: &Card,
        owned: Option<Owned>,
    ) -> egui::Response {
        if let Entry::Vacant(entry) = self.textures.entry(card.id)
            && let Some(picture) = load(ui.ctx(), cards, card.id, Some((360, 480)))
        {
            entry.insert(picture);
        }
        let mut icon = |icon| self.art.get(ui.ctx(), cards.art_dir(), icon);
        let art = card_tile::Pictures {
            card: self.textures.get(&card.id),
            rarity: icon(Icon::Rarity(card.rarity)),
            kind: icon(Icon::Type(card.kind)),
            diamond_full: textures.get(ui.ctx(), Texture::LimitBreakFull),
            diamond_empty: textures.get(ui.ctx(), Texture::LimitBreakEmpty),
        };
        card_tile::show(ui, width, card, owned, &art)
    }

    /// The right column: the six places, then what they add up to.
    fn panel(
        &mut self,
        ui: &mut egui::Ui,
        cards: &Cards,
        umas: &Trainees,
        textures: &mut Textures,
    ) {
        egui::Panel::right("deck_panel")
            .exact_size(360.0)
            .resizable(false)
            .show(ui, |ui| {
                self.slots(ui, cards, textures);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, Tab::Totals, "Totals");
                    ui.selectable_value(&mut self.tab, Tab::Skills, "Skills");
                    let kept = self.deck.trainee.map_or(0, |t| self.library.of(t).len());
                    let label = if kept > 0 {
                        format!("Saved ({kept})")
                    } else {
                        "Saved".to_owned()
                    };
                    ui.selectable_value(&mut self.tab, Tab::Saved, label);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Empty the deck").clicked() {
                            self.deck.cards.clear();
                        }
                    });
                });
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| match self.tab {
                        Tab::Totals => self.totals(ui, cards),
                        Tab::Skills => deck_skills(ui, cards, umas, &self.deck, self.only),
                        Tab::Saved => self.saved(ui, cards),
                    });
            });
    }

    fn totals(&mut self, ui: &mut egui::Ui, cards: &Cards) {
        let deck = &self.deck.cards;
        if deck.is_empty() {
            ui.label("Click cards in the list to add them.");
            return;
        }
        let mut kinds: BTreeMap<Kind, usize> = BTreeMap::new();
        for card in cards.all.iter().filter(|c| deck.contains(&c.id)) {
            *kinds.entry(card.kind).or_default() += 1;
        }
        let kinds: Vec<String> = kinds.iter().map(|(k, n)| format!("{n} {k:?}")).collect();
        ui.label(kinds.join(", "));

        let totals = deck::totals(cards, deck);
        let race = totals.deck.get("Race Bonus").map_or(0, |t| t.0);
        let color = if race >= RACE_BONUS_TARGET {
            Color32::from_rgb(120, 200, 80)
        } else {
            ui.visuals().warn_fg_color
        };
        let text = format!("Race Bonus {race}%, of {RACE_BONUS_TARGET}% suggested");
        ui.colored_label(color, text);
        egui::Grid::new("deck_totals").striped(true).show(ui, |ui| {
            for (name, (value, percent)) in &totals.deck {
                if name != "Race Bonus" {
                    ui.label(name);
                    ui.label(amount(*value, *percent));
                    ui.end_row();
                }
            }
        });

        ui.add_space(8.0);
        ui.strong("Card by card");
        ui.weak("These work only for their own card, or where it trains.");
        egui::Grid::new("card_boosts")
            .striped(true)
            .spacing(vec2(4.0, 3.0))
            .min_col_width(30.0)
            .show(ui, |ui| {
                // Each column is headed by its card.
                ui.label("");
                for id in deck {
                    let size = vec2(30.0, 40.0);
                    match self.textures.get(id) {
                        Some(texture) => {
                            ui.add(egui::Image::new(texture).fit_to_exact_size(size));
                        }
                        None => {
                            ui.allocate_space(size);
                        }
                    }
                }
                ui.end_row();
                for (name, (values, percent)) in &totals.cards {
                    let label = egui::RichText::new(name).size(11.5);
                    ui.add_sized([112.0, 14.0], egui::Label::new(label).truncate())
                        .on_hover_text(name);
                    for value in values {
                        let text = value.map_or_else(String::new, |v| amount(v, *percent));
                        ui.label(egui::RichText::new(text).size(11.5));
                    }
                    ui.end_row();
                }
            });
        ui.add_space(8.0);
        ui.weak("Conditional unique effects aren't counted.");
    }

    /// The selected Uma's saved decks.
    fn saved(&mut self, ui: &mut egui::Ui, cards: &Cards) {
        let Some(trainee) = self.deck.trainee else {
            ui.label("Pick an Uma above to save decks for her.");
            return;
        };
        let kept = self.library.of(trainee).len();
        let room = kept < SAVED_PER_UMA && !self.deck.cards.is_empty();
        ui.horizontal(|ui| {
            let save = egui::Button::new("Save this deck");
            if ui.add_enabled(room, save).clicked() {
                self.library.add(&self.deck);
                self.deleting = None;
            }
            ui.weak(format!("{kept} of {SAVED_PER_UMA}"));
        });

        for index in 0..self.library.of(trainee).len() {
            let Some(saved) = self.library.of(trainee).get(index).cloned() else {
                break;
            };
            ui.separator();
            let current = saved.cards == self.deck.cards && saved.build == self.deck.build;
            ui.horizontal(|ui| {
                if let Some(entry) = self.library.get_mut(trainee, index) {
                    let name = egui::TextEdit::singleline(&mut entry.name);
                    ui.add(name.desired_width(170.0).char_limit(40));
                }
                ui.weak(race_label(saved.build));
            });
            self.saved_cards(ui, cards, &saved);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!current, egui::Button::new("Load"))
                    .clicked()
                {
                    self.deck.build = saved.build;
                    self.deck.cards = saved.cards.clone();
                }
                let replace = !current && !self.deck.cards.is_empty();
                let button = egui::Button::new("Replace with current");
                if ui.add_enabled(replace, button).clicked()
                    && let Some(entry) = self.library.get_mut(trainee, index)
                {
                    entry.build = self.deck.build;
                    entry.cards = self.deck.cards.clone();
                }
                // Asked twice, as there is no undoing it.
                let sure = self.deleting == Some(index);
                let label = if sure { "Really delete?" } else { "Delete" };
                if ui.button(label).clicked() {
                    if sure {
                        self.library.remove(trainee, index);
                        self.deleting = None;
                    } else {
                        self.deleting = Some(index);
                    }
                }
            });
        }
    }

    /// A saved deck's cards, small, named on hover.
    fn saved_cards(&mut self, ui: &mut egui::Ui, cards: &Cards, saved: &SavedDeck) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for &id in &saved.cards {
                let Some(card) = cards.all.iter().find(|c| c.id == id) else {
                    continue;
                };
                if let Entry::Vacant(entry) = self.textures.entry(id)
                    && let Some(picture) = load(ui.ctx(), cards, id, Some((360, 480)))
                {
                    entry.insert(picture);
                }
                let size = vec2(48.0, 64.0);
                let response = match self.textures.get(&id) {
                    Some(texture) => ui.add(egui::Image::new(texture).fit_to_exact_size(size)),
                    None => ui.add_sized(size, egui::Label::new(&card.character).truncate()),
                };
                response.on_hover_text(format!("{} {}", card.character, card.title));
            }
        });
    }

    fn slots(&mut self, ui: &mut egui::Ui, cards: &Cards, textures: &mut Textures) {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        let width = (ui.available_width() - 2.0 * GAP) / 3.0;
        let mut removed = None;
        for row in 0..deck::SIZE / 3 {
            ui.horizontal(|ui| {
                for n in row * 3..row * 3 + 3 {
                    let chosen = self.deck.cards.get(n);
                    let Some(card) = chosen.and_then(|&id| cards.all.iter().find(|c| c.id == id))
                    else {
                        empty_slot(ui, width);
                        continue;
                    };
                    let owned = cards.owned.get(&card.id).copied();
                    // A borrowed card is taken to be fully raised.
                    let shown = owned.unwrap_or(Owned {
                        limit_break: 4,
                        level: card.level_cap(4),
                    });
                    let response = self.tile(ui, width, cards, textures, card, Some(shown));
                    if owned.is_none() {
                        pill(ui, response.rect, width * 0.29, "Borrowed");
                    }
                    if response.clicked() {
                        removed = Some(card.id);
                    }
                    response.on_hover_text(format!(
                        "{} {}\nClick to take out.",
                        card.character, card.title
                    ));
                }
            });
        }
        if let Some(id) = removed {
            self.deck.cards.retain(|&c| c != id);
        }
    }
}

/// The race a deck is for, in a few words.
/// A race's name if the deck is for one, then its surface, distance and style.
pub(crate) fn race_label(build: Build) -> String {
    let parts = [build.track, build.distance, build.style];
    let named: Vec<&str> = GROUPS
        .iter()
        .zip(parts)
        .filter_map(|((_, names), part)| names.get(part?).copied())
        .collect();
    let named = named.join(", ");
    match build.event.and_then(race::find) {
        Some(race) => format!("{} · {named}", race.name),
        None => named,
    }
}

fn empty_slot(ui: &mut egui::Ui, width: f32) {
    let size = vec2(width, width * card_tile::ASPECT);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, ui.visuals().extreme_bg_color);
    let font = egui::FontId::proportional(28.0);
    let color = ui.visuals().weak_text_color();
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, "+", font, color);
}

/// A short label over a tile, its middle this far above the bottom.
fn pill(ui: &egui::Ui, tile: Rect, above: f32, text: &str) {
    let width = tile.width();
    let font = egui::FontId::new((width * 0.11).max(9.0), game_font());
    let painter = ui.painter();
    let text = painter.layout_no_wrap(text.to_owned(), font, Color32::WHITE);
    let centre = pos2(tile.center().x, tile.bottom() - above);
    let place = Rect::from_center_size(centre, text.size() + vec2(10.0, 2.0));
    painter.rect_filled(place, 6.0, Color32::from_black_alpha(200));
    painter.galley(place.min + vec2(5.0, 1.0), text, Color32::WHITE);
}

/// The deck's skills and the Uma's own, sorted by what they are worth in this
/// race.
fn deck_skills(ui: &mut egui::Ui, cards: &Cards, umas: &Trainees, deck: &Deck, only: Option<Sort>) {
    // With how many cards offer each.
    let mut found: BTreeMap<u32, usize> = BTreeMap::new();
    for card in cards.all.iter().filter(|c| deck.cards.contains(&c.id)) {
        for (id, _) in deck::card_skills(cards, card, Build::default()) {
            *found.entry(id).or_default() += 1;
        }
    }
    if let Some(trainee) = deck.trainee.and_then(|id| umas.get(id)) {
        let own = &trainee.skills;
        let learned = own.awakening.iter().map(|&(_, id)| id);
        for id in own.unique.iter().chain(&own.innate).copied().chain(learned) {
            found.entry(id).or_default();
        }
    }
    if found.is_empty() {
        ui.label("None yet.");
        return;
    }
    let rarity = |id| cards.skills.get(&id).map_or(1, |s| s.rarity);
    let mut list: Vec<(u32, usize, Suits)> = found
        .into_iter()
        .map(|(id, count)| (id, count, deck::suits(&cards.skills, id, deck.build)))
        .collect();
    // Worth the most first, then those more cards offer.
    let worth = |id| (skill_score::value(&cards.skills, id, deck.build) * 10.0) as i32;
    list.sort_by_key(|&(id, count, _)| std::cmp::Reverse((worth(id), rarity(id), count)));
    if let Some(only) = only {
        let does = |id| {
            let stats = cards.skills.get(&id).and_then(|s| s.stats.as_ref());
            stats.is_some_and(|t| only.matches(t))
        };
        list.retain(|s| does(s.0));
    }
    let useful = list.iter().filter(|s| s.2 != Suits::No).count();
    ui.label(format!("{useful} of {} can activate here.", list.len()));
    ui.add_space(4.0);
    for (heading, wanted) in [
        ("Made for this race", Suits::Tailored),
        ("Also work", Suits::Yes),
        ("No use here", Suits::No),
    ] {
        let part: Vec<_> = list.iter().filter(|s| s.2 == wanted).collect();
        if part.is_empty() {
            continue;
        }
        ui.strong(format!("{heading} ({})", part.len()));
        ui.separator();
        for &&(id, count, _) in &part {
            let tag = match count {
                0 => Some("her own".to_owned()),
                1 => None,
                n => Some(format!("{n} cards")),
            };
            let metres =
                (wanted != Suits::No).then(|| skill_score::value(&cards.skills, id, deck.build));
            skills::show_worth(
                ui,
                &cards.skills,
                id,
                tag.as_deref(),
                wanted == Suits::No,
                metres,
            );
        }
        ui.add_space(8.0);
    }
}
