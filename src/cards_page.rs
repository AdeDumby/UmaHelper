//! The "My cards" page.

use std::{
    collections::{BTreeSet, HashMap, hash_map::Entry},
    path::Path,
    sync::mpsc,
    thread,
    time::Duration,
};

use eframe::egui;

use crate::{
    cards::{self, Card, Cards, Kind, Owned},
    scroll::LeftScroll,
};

const ROW_HEIGHT: f32 = 72.0;

/// Progress of the picture download: a message, and whether it has finished.
type Progress = (String, bool);

#[derive(Default)]
pub struct CardsPage {
    search: String,
    rarities: BTreeSet<u8>,
    kinds: BTreeSet<Kind>,
    owned_only: bool,
    status: String,
    textures: HashMap<u32, egui::TextureHandle>,
    download: Option<mpsc::Receiver<Progress>>,
    /// The card whose effects are shown.
    selected: Option<u32>,
    scroll: LeftScroll,
}

impl CardsPage {
    pub fn import(&mut self, cards: &mut Cards, path: &Path) {
        self.status = match cards.import(path) {
            Ok(n) => format!("Imported {n} cards."),
            Err(e) => format!("{e:#}"),
        };
    }

    fn start_download(&mut self, cards: &Cards, ctx: egui::Context) {
        let missing: Vec<_> = cards
            .released()
            .map(|c| (c.id, cards.picture(c.id)))
            .filter(|(_, file)| !file.exists())
            .collect();
        let (send, receive) = mpsc::channel();
        self.download = Some(receive);
        thread::spawn(move || {
            let total = missing.len();
            let (mut failed, mut in_a_row) = (0, 0);
            let mut last_error = String::new();
            for (n, (id, file)) in missing.into_iter().enumerate() {
                match cards::download_picture(id, &file) {
                    Ok(()) => in_a_row = 0,
                    Err(e) => {
                        failed += 1;
                        in_a_row += 1;
                        last_error = format!("{e:#}");
                    }
                }
                // The wiki is run by fans: give up early, and never hurry.
                if in_a_row >= 5 {
                    break;
                }
                let _ = send.send((format!("Downloading {} of {total}", n + 1), false));
                ctx.request_repaint();
                thread::sleep(Duration::from_millis(500));
            }
            let message = if failed == 0 {
                format!("Downloaded {total} pictures.")
            } else {
                format!("{failed} pictures failed, the last with: {last_error}")
            };
            let _ = send.send((message, true));
            ctx.request_repaint();
        });
    }

    pub fn show(&mut self, ui: &mut egui::Ui, cards: &mut Cards) {
        if let Some(receive) = &self.download {
            while let Ok((message, done)) = receive.try_recv() {
                self.status = message;
                if done {
                    self.download = None;
                    break;
                }
            }
        }

        self.details(ui, cards);
        ui.heading(format!("{} cards owned", cards.owned.len()));
        ui.horizontal(|ui| {
            if ui.button("Import from the game").clicked() {
                match cards::default_database() {
                    Some(path) => self.import(cards, &path),
                    None => {
                        self.status =
                            "Game database not found. Drop master.mdb on this window.".into()
                    }
                }
            }
            if !cards.all.is_empty() {
                if self.download.is_some() {
                    ui.spinner();
                } else if ui.button("Download pictures from umamusu.wiki").clicked() {
                    self.start_download(cards, ui.ctx().clone());
                }
            }
        });
        ui.label(&self.status);

        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search a name"));
            ui.checkbox(&mut self.owned_only, "Owned only");
        });
        ui.horizontal_wrapped(|ui| {
            for (rarity, label) in [(3, "SSR"), (2, "SR"), (1, "R")] {
                toggle(ui, &mut self.rarities, rarity, label);
            }
            ui.separator();
            for kind in Kind::ALL {
                toggle(ui, &mut self.kinds, kind, &format!("{kind:?}"));
            }
        });
        ui.separator();

        let search = self.search.to_lowercase();
        let listed: Vec<Card> = cards
            .released()
            .filter(|c| self.rarities.is_empty() || self.rarities.contains(&c.rarity))
            .filter(|c| self.kinds.is_empty() || self.kinds.contains(&c.kind))
            .filter(|c| !self.owned_only || cards.owned.contains_key(&c.id))
            .filter(|c| {
                let name = format!("{} {}", c.character, c.title).to_lowercase();
                name.contains(&search)
            })
            .cloned()
            .collect();

        let mut changed = false;
        // Taken out while the rows borrow the rest of the page.
        let mut scroll = std::mem::take(&mut self.scroll);
        scroll.show_rows(ui, ROW_HEIGHT, listed.len(), |ui, range| {
            for card in &listed[range] {
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), ROW_HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| changed |= self.row(ui, cards, card),
                );
            }
        });
        self.scroll = scroll;
        if changed && let Err(e) = cards.save_owned() {
            self.status = format!("Couldn't save: {e:#}");
        }
    }

    /// The side panel with the selected card's effects at its level.
    fn details(&mut self, ui: &mut egui::Ui, cards: &Cards) {
        let selected = self.selected;
        let Some(card) = cards.all.iter().find(|c| Some(c.id) == selected) else {
            return;
        };
        let owned = cards.owned.get(&card.id);
        egui::Panel::right("card_details")
            .default_size(280.0)
            .show(ui, |ui| {
                if ui.button("Close").clicked() {
                    self.selected = None;
                }
                ui.heading(format!("{} {}", card.rarity_label(), card.character));
                ui.label(&card.title);
                let level = match owned {
                    Some(o) => {
                        ui.strong(format!("Level {}, limit break {}", o.level, o.limit_break));
                        o.level
                    }
                    None => {
                        let cap = card.level_cap(4);
                        ui.strong(format!("Not owned: shown at level {cap}"));
                        cap
                    }
                };
                ui.separator();
                if card.effects.is_empty() {
                    ui.label("Import from the game again to see effects.");
                    return;
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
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
            });
    }

    /// Returns whether ownership changed.
    fn row(&mut self, ui: &mut egui::Ui, cards: &mut Cards, card: &Card) -> bool {
        let mut entry = cards.owned.get(&card.id).copied();
        let before = entry;

        let mut owned = entry.is_some();
        if ui.checkbox(&mut owned, "").changed() {
            entry = owned.then_some(Owned {
                limit_break: 0,
                level: 1,
            });
        }
        let size = egui::vec2(45.0, 60.0);
        match self.picture(ui.ctx(), cards, card.id) {
            Some(texture) => {
                ui.add(egui::Image::new(&texture).fit_to_exact_size(size));
            }
            None => {
                ui.allocate_space(size);
            }
        }
        ui.vertical(|ui| {
            let name = format!("{} {}", card.rarity_label(), card.character);
            let selected = self.selected == Some(card.id);
            if ui.selectable_label(selected, name).clicked() {
                self.selected = Some(card.id);
            }
            let title = format!("{:?} {}", card.kind, card.title);
            ui.add(egui::Label::new(title).truncate());
            if let Some(entry) = &mut entry {
                ui.horizontal(|ui| {
                    ui.label("Limit break");
                    for value in 0..=4 {
                        ui.selectable_value(&mut entry.limit_break, value, value.to_string());
                    }
                    let cap = card.level_cap(entry.limit_break);
                    ui.label("Level");
                    ui.add(egui::DragValue::new(&mut entry.level).range(1..=cap));
                    entry.level = entry.level.min(cap);
                    if ui.button(format!("Max {cap}")).clicked() {
                        entry.level = cap;
                    }
                });
            }
        });

        match entry {
            Some(entry) => cards.owned.insert(card.id, entry),
            None => cards.owned.remove(&card.id),
        };
        before != entry
    }

    /// Loaded when first shown.
    fn picture(
        &mut self,
        ctx: &egui::Context,
        cards: &Cards,
        id: u32,
    ) -> Option<egui::TextureHandle> {
        if let Entry::Vacant(entry) = self.textures.entry(id) {
            let image = image::open(cards.picture(id)).ok()?.into_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
            entry.insert(ctx.load_texture("card", pixels, egui::TextureOptions::LINEAR));
        }
        self.textures.get(&id).cloned()
    }
}

fn amount(value: i32, percent: bool) -> String {
    if percent {
        format!("{value}%")
    } else {
        value.to_string()
    }
}

/// An on/off button for one value of a filter.
fn toggle<T: Ord + Copy>(ui: &mut egui::Ui, chosen: &mut BTreeSet<T>, value: T, label: &str) {
    let on = chosen.contains(&value);
    if ui.selectable_label(on, label).clicked() && !chosen.remove(&value) {
        chosen.insert(value);
    }
}
