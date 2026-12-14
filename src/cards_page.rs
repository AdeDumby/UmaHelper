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
    art::{Art, Icon},
    card_tile,
    cards::{self, Card, Cards, Kind, Owned},
    scroll::LeftScroll,
};

/// Cards in a row of the grid.
const ACROSS: usize = 5;
const GAP: f32 = 8.0;
/// Width of the scrollbar and the space beside it.
const BAR_SPACE: f32 = 24.0;

/// Progress of the picture download: a message, and whether it has finished.
type Progress = (String, bool);

#[derive(Default)]
pub struct CardsPage {
    search: String,
    rarities: BTreeSet<u8>,
    kinds: BTreeSet<Kind>,
    owned_only: bool,
    status: String,
    /// Small copies for the grid.
    textures: HashMap<u32, egui::TextureHandle>,
    /// The selected card's full picture.
    large: Option<(u32, egui::TextureHandle)>,
    download: Option<mpsc::Receiver<Progress>>,
    /// The card whose effects are shown.
    selected: Option<u32>,
    scroll: LeftScroll,
    art: Art,
}

impl CardsPage {
    pub fn import(&mut self, cards: &mut Cards, path: &Path) {
        self.status = match cards.import(path) {
            Ok(n) => format!("Imported {n} cards."),
            Err(e) => format!("{e:#}"),
        };
    }

    fn start_download(&mut self, cards: &Cards, ctx: egui::Context) {
        // The few icons first, then the cards.
        let icons = Icon::all().map(|i| (i.url(), cards.art_dir().join(i.file_name())));
        let pictures = cards
            .released()
            .map(|c| (cards::picture_url(c.id), cards.picture(c.id)));
        let missing: Vec<_> = icons
            .chain(pictures)
            .filter(|(_, file)| !file.exists())
            .collect();
        let (send, receive) = mpsc::channel();
        self.download = Some(receive);
        thread::spawn(move || {
            let total = missing.len();
            let (mut failed, mut in_a_row) = (0, 0);
            let mut last_error = String::new();
            for (n, (url, file)) in missing.into_iter().enumerate() {
                match cards::download_picture(&url, &file) {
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
                // Show pictures as they arrive.
                self.large = None;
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

        let width = (ui.available_width() - BAR_SPACE) / ACROSS as f32 - GAP;
        let width = width.clamp(60.0, 180.0);
        let rows = listed.len().div_ceil(ACROSS);
        // Taken out while the tiles borrow the rest of the page.
        let mut scroll = std::mem::take(&mut self.scroll);
        ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
        scroll.show_rows(ui, width * card_tile::ASPECT, rows, |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    for card in listed.iter().skip(row * ACROSS).take(ACROSS) {
                        self.tile(ui, width, cards, card);
                    }
                });
            }
        });
        self.scroll = scroll;
    }

    /// Click to select, double-click to mark as owned or not.
    fn tile(&mut self, ui: &mut egui::Ui, width: f32, cards: &mut Cards, card: &Card) {
        let picture = self.thumbnail(ui.ctx(), cards, card.id);
        let owned = cards.owned.get(&card.id).copied();
        let selected = self.selected == Some(card.id);
        let mut icon = |icon| self.art.get(ui.ctx(), cards.art_dir(), icon);
        let art = card_tile::Pictures {
            card: picture.as_ref(),
            rarity: icon(Icon::Rarity(card.rarity)),
            kind: icon(Icon::Type(card.kind)),
        };
        let response = card_tile::show(ui, width, card, owned, &art, selected);
        if response.clicked() {
            self.selected = Some(card.id);
        }
        if response.double_clicked() {
            self.set_owned(cards, card.id, owned.is_none().then_some(NEW));
        }
        response.on_hover_text(format!("{} {}", card.character, card.title));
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
    fn details(&mut self, ui: &mut egui::Ui, cards: &mut Cards) {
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
                ui.separator();
                boosts(ui, &card, level);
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
                    ui.selectable_value(&mut entry.limit_break, value, value.to_string());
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

/// A card just ticked as owned.
const NEW: Owned = Owned {
    limit_break: 0,
    level: 1,
};

fn load(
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
    let size = [image.width() as usize, image.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    Some(ctx.load_texture("card", pixels, egui::TextureOptions::LINEAR))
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

fn amount(value: i32, percent: bool) -> String {
    if percent {
        format!("{value}%")
    } else {
        value.to_string()
    }
}

/// An on/off button for one value of a filter: the game's icon once it has
/// been downloaded, its name until then.
fn icon_toggle<T: Ord + Copy>(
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
