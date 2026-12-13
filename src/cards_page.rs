//! The "My cards" page.

use std::{
    collections::{BTreeSet, HashMap, hash_map::Entry},
    path::Path,
    sync::mpsc,
    thread,
    time::Duration,
};

use eframe::egui;

use crate::cards::{self, Card, Cards, Kind};

const ROW_HEIGHT: f32 = 64.0;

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
        egui::ScrollArea::vertical().show_rows(ui, ROW_HEIGHT, listed.len(), |ui, range| {
            for card in &listed[range] {
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), ROW_HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| changed |= self.row(ui, cards, card),
                );
            }
        });
        if changed && let Err(e) = cards.save_owned() {
            self.status = format!("Couldn't save: {e:#}");
        }
    }

    /// Returns whether ownership changed.
    fn row(&mut self, ui: &mut egui::Ui, cards: &mut Cards, card: &Card) -> bool {
        let mut limit_break = cards.owned.get(&card.id).copied();
        let before = limit_break;

        let mut owned = limit_break.is_some();
        if ui.checkbox(&mut owned, "").changed() {
            limit_break = owned.then_some(0);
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
            ui.strong(format!("{} {}", card.rarity_label(), card.character));
            ui.label(format!("{:?} {}", card.kind, card.title));
        });
        if let Some(level) = &mut limit_break {
            ui.label("Limit break");
            for value in 0..=4 {
                ui.selectable_value(level, value, value.to_string());
            }
        }

        match limit_break {
            Some(level) => cards.owned.insert(card.id, level),
            None => cards.owned.remove(&card.id),
        };
        before != limit_break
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

/// An on/off button for one value of a filter.
fn toggle<T: Ord + Copy>(ui: &mut egui::Ui, chosen: &mut BTreeSet<T>, value: T, label: &str) {
    let on = chosen.contains(&value);
    if ui.selectable_label(on, label).clicked() && !chosen.remove(&value) {
        chosen.insert(value);
    }
}
