//! The window: import a screenshot, check what was read, save it.

use std::{collections::BTreeSet, path::Path};

use anyhow::{Context, Result};
use eframe::egui;
use image::{RgbImage, RgbaImage};

use crate::{
    cards::Cards,
    cards_page::CardsPage,
    filter::Filter,
    reader::{self, Tile},
    roster::{Confirmed, Roster},
    store::{ScreenKind, Store},
};

/// Fewer tiles than this and the screenshot isn't taken for an Uma list.
const MIN_TILES: usize = 3;

struct Data {
    store: Store,
    roster: Roster,
    cards: Cards,
}

/// One tile under review.
struct Row {
    tile: Tile,
    id: Option<u32>,
    name: String,
    stars: u8,
    potential: u8,
    owned: bool,
    texture: egui::TextureHandle,
}

struct Pending {
    shot: RgbaImage,
    texture: egui::TextureHandle,
    rows: Vec<Row>,
}

#[derive(PartialEq)]
enum Page {
    Import,
    Umas,
    Cards,
}

pub struct App {
    data: Result<Data>,
    page: Page,
    pending: Option<Pending>,
    kind: ScreenKind,
    status: String,
    portraits: Vec<(u32, egui::TextureHandle)>,
    filter: Filter,
    cards_page: CardsPage,
}

impl App {
    pub fn new(dir: &Path) -> Self {
        let data = Store::open(dir).and_then(|store| {
            let roster = Roster::open(dir)?;
            let cards = Cards::open(dir)?;
            Ok(Data {
                store,
                roster,
                cards,
            })
        });
        Self {
            data,
            page: Page::Import,
            pending: None,
            kind: ScreenKind::UmaList,
            status: String::new(),
            portraits: Vec::new(),
            filter: Filter::default(),
            cards_page: CardsPage::default(),
        }
    }

    fn show_shot(&mut self, ctx: &egui::Context, loaded: Result<RgbaImage>) {
        let Ok(data) = &self.data else { return };
        let shot = match loaded {
            Ok(shot) => shot,
            Err(e) => {
                self.status = format!("Couldn't load the screenshot: {e:#}");
                return;
            }
        };
        let size = [shot.width() as usize, shot.height() as usize];
        let pixels = egui::ColorImage::from_rgba_unmultiplied(size, shot.as_raw());
        let texture = ctx.load_texture("pending", pixels, Default::default());

        let mut tiles = reader::read_uma_list(&shot);
        if tiles.len() < MIN_TILES {
            tiles.clear();
            self.status = "Not read automatically. Choose what it shows.".into();
        } else {
            self.kind = ScreenKind::UmaList;
            self.status = format!("Uma list: {} tiles read.", tiles.len());
        }
        let rows = tiles
            .into_iter()
            .map(|tile| {
                let known = Confirmed::new(&tile, &data.roster);
                Row {
                    id: known.id,
                    name: known.name,
                    stars: tile.stars,
                    potential: tile.potential.unwrap_or(0),
                    owned: tile.owned,
                    texture: thumbnail(ctx, &tile.portrait),
                    tile,
                }
            })
            .collect();
        self.pending = Some(Pending {
            shot,
            texture,
            rows,
        });
        self.page = Page::Import;
    }

    fn take_input(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()));
        if let Some(path) = dropped {
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("mdb"))
            {
                if let Ok(data) = &mut self.data {
                    self.cards_page.import(&mut data.cards, &path);
                    self.page = Page::Cards;
                }
                return;
            }
            let loaded = image::open(&path)
                .map(|i| i.into_rgba8())
                .with_context(|| format!("{}", path.display()));
            self.show_shot(ctx, loaded);
        }
        // egui swallows the Ctrl+V press to paste text, so watch for the release.
        let pasted = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(e, egui::Event::Key { key: egui::Key::V, pressed: false, modifiers, .. }
                    if modifiers.command)
            })
        });
        // Ctrl+V in a name field pastes text, not a screenshot.
        if pasted && !ctx.egui_wants_keyboard_input() {
            self.show_shot(ctx, clipboard_image());
        }
    }

    fn import_page(&mut self, ui: &mut egui::Ui) {
        ui.label("Drop a screenshot here, or press Ctrl+V.");
        if let Ok(data) = &self.data {
            ui.label(format!("{} screenshots saved", data.store.entries.len()));
        }
        ui.label(&self.status);
        let Ok(data) = &mut self.data else { return };
        let Some(pending) = &mut self.pending else {
            return;
        };

        let (mut save, mut discard) = (false, false);
        ui.horizontal(|ui| {
            egui::ComboBox::from_label("Screen type")
                .selected_text(self.kind.label())
                .show_ui(ui, |ui| {
                    for kind in ScreenKind::ALL {
                        ui.selectable_value(&mut self.kind, kind, kind.label());
                    }
                });
            save = ui.button("Save").clicked();
            discard = ui.button("Discard").clicked();
        });

        let review = self.kind == ScreenKind::UmaList && !pending.rows.is_empty();
        egui::ScrollArea::vertical().show(ui, |ui| {
            if !review {
                ui.add(egui::Image::new(&pending.texture).shrink_to_fit());
                return;
            }
            egui::Grid::new("review").striped(true).show(ui, |ui| {
                for title in ["", "Name", "Stars", "Potential", "Owned", "Change"] {
                    ui.strong(title);
                }
                ui.end_row();
                for row in &mut pending.rows {
                    ui.image(&row.texture);
                    ui.text_edit_singleline(&mut row.name);
                    ui.add(egui::DragValue::new(&mut row.stars).range(1..=5));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut row.potential).range(0..=5));
                        if row.potential == 0 {
                            ui.colored_label(ui.visuals().warn_fg_color, "please check");
                        }
                    });
                    ui.checkbox(&mut row.owned, "");
                    ui.label(change(&data.roster, row));
                    ui.end_row();
                }
            });
        });

        if save {
            let confirmed: Vec<_> = pending
                .rows
                .iter()
                .filter(|_| review)
                .map(|row| Confirmed {
                    id: row.id,
                    name: row.name.clone(),
                    stars: row.stars,
                    potential: (row.potential > 0).then_some(row.potential),
                    owned: row.owned,
                    portrait: &row.tile.portrait,
                })
                .collect();
            let saved = data
                .roster
                .apply(&confirmed)
                .and_then(|()| data.store.add(self.kind, &pending.shot));
            match saved {
                Ok(()) => {
                    self.status = "Saved.".into();
                    self.pending = None;
                    self.portraits.clear();
                }
                Err(e) => self.status = format!("Couldn't save: {e:#}"),
            }
        } else if discard {
            self.pending = None;
            self.status.clear();
        }
    }

    fn umas_page(&mut self, ui: &mut egui::Ui) {
        let Ok(data) = &mut self.data else { return };
        let owned = data.roster.umas.iter().filter(|u| u.owned).count();
        ui.heading(format!("{owned} Umas owned"));
        choices(ui, "Stars", &mut self.filter.stars);
        choices(ui, "Potential", &mut self.filter.potential);
        if self.filter.is_active() {
            let shown = data
                .roster
                .umas
                .iter()
                .filter(|u| u.owned && self.filter.matches(u))
                .count();
            ui.horizontal(|ui| {
                ui.label(format!("{shown} shown"));
                if ui.button("Clear filters").clicked() {
                    self.filter = Filter::default();
                }
            });
        }
        ui.separator();
        ui.label(&self.status);
        if self.portraits.len() != data.roster.umas.len() {
            self.portraits = data
                .roster
                .umas
                .iter()
                .filter_map(|u| Some((u.id, thumbnail(ui.ctx(), data.roster.portrait(u.id)?))))
                .collect();
        }
        let mut renamed = false;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("umas").striped(true).show(ui, |ui| {
                let filter = &self.filter;
                let listed = data.roster.umas.iter_mut();
                for uma in listed.filter(|u| u.owned && filter.matches(u)) {
                    if let Some((_, texture)) = self.portraits.iter().find(|p| p.0 == uma.id) {
                        ui.image(texture);
                    }
                    renamed |= ui.text_edit_singleline(&mut uma.name).lost_focus();
                    ui.label(format!("{} stars", uma.stars));
                    ui.label(match uma.potential {
                        Some(level) => format!("Potential {level}"),
                        None => "Potential unknown".into(),
                    });
                    ui.end_row();
                }
            });
        });
        if renamed && let Err(e) = data.roster.save() {
            self.status = format!("Couldn't save: {e:#}");
        }
    }
}

/// A row of on/off buttons for the values 1 to 5.
fn choices(ui: &mut egui::Ui, label: &str, chosen: &mut BTreeSet<u8>) {
    ui.horizontal(|ui| {
        ui.label(label);
        for value in 1..=5 {
            let on = chosen.contains(&value);
            if ui.selectable_label(on, value.to_string()).clicked() && !chosen.remove(&value) {
                chosen.insert(value);
            }
        }
    });
}

/// What saving this row would do to the roster.
fn change(roster: &Roster, row: &Row) -> String {
    let Some(old) = row
        .id
        .and_then(|id| roster.umas.iter().find(|u| u.id == id))
    else {
        return "New".into();
    };
    let mut changes = Vec::new();
    if old.owned != row.owned {
        changes.push(
            if row.owned {
                "now owned"
            } else {
                "no longer owned"
            }
            .to_owned(),
        );
    }
    if old.stars != row.stars {
        changes.push(format!("stars {} to {}", old.stars, row.stars));
    }
    if old.potential.unwrap_or(0) != row.potential {
        let before = old.potential.unwrap_or(0);
        changes.push(format!("potential {before} to {}", row.potential));
    }
    changes.join(", ")
}

fn thumbnail(ctx: &egui::Context, image: &RgbImage) -> egui::TextureHandle {
    let size = [image.width() as usize, image.height() as usize];
    let pixels = egui::ColorImage::from_rgb(size, image.as_raw());
    ctx.load_texture("portrait", pixels, Default::default())
}

fn clipboard_image() -> Result<RgbaImage> {
    let data = arboard::Clipboard::new()?
        .get_image()
        .context("there is no image on the clipboard")?;
    RgbaImage::from_raw(
        data.width as u32,
        data.height as u32,
        data.bytes.into_owned(),
    )
    .context("the clipboard image is incomplete")
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.take_input(&ctx);

        egui::Panel::left("pages")
            .exact_size(72.0)
            .resizable(false)
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    for (page, icon, name) in [
                        (Page::Import, "📥", "Import"),
                        (Page::Umas, "🐎", "Umas"),
                        (Page::Cards, "🎴", "Cards"),
                    ] {
                        let on = self.page == page;
                        let icon = egui::RichText::new(icon).size(28.0);
                        let button =
                            egui::Button::selectable(on, icon).min_size([56.0, 48.0].into());
                        if ui.add(button).on_hover_text(name).clicked() {
                            self.page = page;
                        }
                        ui.small(name);
                        ui.add_space(8.0);
                    }
                });
            });

        egui::CentralPanel::default().show(ui, |ui| {
            if let Err(e) = &self.data {
                ui.label(format!("Couldn't open your log: {e:#}"));
                return;
            }
            match self.page {
                Page::Import => self.import_page(ui),
                Page::Umas => self.umas_page(ui),
                Page::Cards => {
                    if let Ok(data) = &mut self.data {
                        self.cards_page.show(ui, &mut data.cards);
                    }
                }
            }
        });
    }
}
