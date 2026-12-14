//! The window: import a screenshot, check what was read, save it.

use std::path::Path;

use anyhow::{Context, Result};
use eframe::egui;
use image::{RgbImage, RgbaImage};

use crate::{
    art::Icon,
    cards::{self, Cards},
    cards_page::CardsPage,
    download::{Downloads, Wanted},
    reader,
    store::{ScreenKind, Store},
    textures::{Texture, Textures},
    trainees::{self, Trainees, Uma},
    umas_page::UmasPage,
};

/// Fewer tiles than this and the screenshot isn't taken for an Uma list.
const MIN_TILES: usize = 3;

struct Data {
    store: Store,
    umas: Trainees,
    cards: Cards,
}

/// One tile under review.
struct Row {
    /// The Uma she was recognised as, or chosen by the player.
    id: Option<u32>,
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

#[derive(Clone, Copy, PartialEq)]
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
    downloads: Downloads,
    textures: Textures,
    umas_page: UmasPage,
    cards_page: CardsPage,
}

/// Every picture the app would like to have.
fn wanted(data: &Data) -> Vec<Wanted> {
    let cards = &data.cards;
    let umas = &data.umas;
    let icons = Icon::all().map(|i| (i.url(), cards.art_dir().join(i.file_name())));
    let portraits = umas
        .released()
        .map(|t| (trainees::picture_url(t.id), umas.picture(t.id)));
    let pictures = cards
        .released()
        .map(|c| (cards::picture_url(c.id), cards.picture(c.id)));
    // Nothing is wanted before the first import.
    if cards.all.is_empty() && umas.all.is_empty() {
        return Vec::new();
    }
    icons.chain(portraits).chain(pictures).collect()
}

impl App {
    pub fn new(dir: &Path) -> Self {
        let data = Store::open(dir).and_then(|store| {
            let umas = Trainees::open(dir)?;
            let cards = Cards::open(dir)?;
            Ok(Data { store, umas, cards })
        });
        Self {
            data,
            page: Page::Import,
            pending: None,
            kind: ScreenKind::UmaList,
            status: String::new(),
            downloads: Downloads::new(dir),
            textures: Textures::default(),
            umas_page: UmasPage::default(),
            cards_page: CardsPage::default(),
        }
    }

    /// Reads the cards and Umas out of the game's database.
    fn import_game(&mut self, database: Option<&Path>) {
        let Ok(data) = &mut self.data else { return };
        let found = cards::default_database();
        let Some(path) = database.or(found.as_deref()) else {
            let message = "Game database not found. Drop master.mdb on this window.";
            self.cards_page.status = message.into();
            self.umas_page.status = message.into();
            return;
        };
        self.cards_page.import(&mut data.cards, path);
        self.umas_page.status = match data.umas.import(path) {
            Ok(n) => format!("Imported {n} Umas."),
            Err(e) => format!("{e:#}"),
        };
        self.downloads.look_again();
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
        let matcher = data.umas.matcher();
        if tiles.len() < MIN_TILES {
            tiles.clear();
            self.status = "Not read automatically. Choose what it shows.".into();
        } else {
            self.kind = ScreenKind::UmaList;
            self.status = format!("Uma list: {} tiles read.", tiles.len());
            if matcher.is_empty() {
                self.status +=
                    " To recognise who is who, import and download the pictures on My Umas first.";
            }
        }
        let rows = tiles
            .into_iter()
            .map(|tile| Row {
                id: matcher.find(&tile.face),
                stars: tile.stars,
                potential: tile.potential.unwrap_or(0),
                owned: tile.owned,
                texture: thumbnail(ctx, &tile.portrait),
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
                self.import_game(Some(&path));
                self.page = Page::Cards;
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
        let umas = &data.umas;
        egui::ScrollArea::vertical().show(ui, |ui| {
            if !review {
                ui.add(egui::Image::new(&pending.texture).shrink_to_fit());
                return;
            }
            egui::Grid::new("review").striped(true).show(ui, |ui| {
                for title in ["", "Uma", "Stars", "Potential", "Owned", "Change"] {
                    ui.strong(title);
                }
                ui.end_row();
                for (n, row) in pending.rows.iter_mut().enumerate() {
                    ui.image(&row.texture);
                    choose_uma(ui, n, umas, &mut row.id);
                    ui.add(egui::DragValue::new(&mut row.stars).range(1..=5));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut row.potential).range(0..=5));
                        if row.potential == 0 {
                            ui.colored_label(ui.visuals().warn_fg_color, "please check");
                        }
                    });
                    ui.checkbox(&mut row.owned, "");
                    ui.label(change(umas, row));
                    ui.end_row();
                }
            });
        });

        if save {
            let mut skipped = 0;
            for row in pending.rows.iter().filter(|_| review) {
                match row.id {
                    Some(id) => {
                        data.umas.mine.insert(id, reading(row));
                    }
                    None => skipped += 1,
                }
            }
            let saved = data
                .umas
                .save_mine()
                .and_then(|()| data.store.add(self.kind, &pending.shot));
            match saved {
                Ok(()) => {
                    self.status = "Saved.".into();
                    if skipped > 0 {
                        self.status += &format!(" {skipped} without a name were left out.");
                    }
                    self.pending = None;
                }
                Err(e) => self.status = format!("Couldn't save: {e:#}"),
            }
        } else if discard {
            self.pending = None;
            self.status.clear();
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("pages")
            .exact_size(72.0)
            .resizable(false)
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    for (page, icon, name) in [
                        (Page::Import, Texture::NavImport, "Import"),
                        (Page::Umas, Texture::NavUmas, "Umas"),
                        (Page::Cards, Texture::NavCards, "Cards"),
                    ] {
                        let texture = self.textures.get(ui.ctx(), icon);
                        let image = egui::Image::new(&texture)
                            .fit_to_exact_size([32.0, 32.0].into())
                            .tint(ui.visuals().text_color());
                        let button = egui::Button::image(image)
                            .selected(self.page == page)
                            .min_size([56.0, 48.0].into());
                        if ui.add(button).on_hover_text(name).clicked() {
                            self.page = page;
                        }
                        ui.small(name);
                        ui.add_space(8.0);
                    }
                });
            });
    }
}

/// A list of every Uma, to name a tile or to correct its name.
fn choose_uma(ui: &mut egui::Ui, row: usize, umas: &Trainees, id: &mut Option<u32>) {
    let label = |id: u32| {
        umas.get(id)
            .map(|t| format!("{} {}", t.name, t.title))
            .unwrap_or_default()
    };
    egui::ComboBox::from_id_salt(("uma", row))
        .width(300.0)
        .selected_text(id.map_or_else(|| "Who is this?".to_owned(), label))
        .show_ui(ui, |ui| {
            for trainee in umas.released() {
                ui.selectable_value(id, Some(trainee.id), label(trainee.id));
            }
        });
}

fn reading(row: &Row) -> Uma {
    Uma {
        stars: row.stars,
        potential: (row.potential > 0).then_some(row.potential),
        owned: row.owned,
    }
}

/// What saving this row would do to the profile.
fn change(umas: &Trainees, row: &Row) -> String {
    let Some(id) = row.id else {
        return "Left out".into();
    };
    let new = reading(row);
    let Some(old) = umas.mine.get(&id) else {
        return "New".into();
    };
    let mut changes = Vec::new();
    if old.owned != new.owned {
        changes.push(
            if new.owned {
                "now owned"
            } else {
                "no longer owned"
            }
            .to_owned(),
        );
    }
    if old.stars != new.stars {
        changes.push(format!("stars {} to {}", old.stars, new.stars));
    }
    if old.potential != new.potential {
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
        if let Ok(data) = &self.data {
            self.downloads.refresh(|| wanted(data));
        }
        self.sidebar(ui);

        let mut import = false;
        egui::CentralPanel::default().show(ui, |ui| {
            if let Err(e) = &self.data {
                ui.label(format!("Couldn't open your log: {e:#}"));
                return;
            }
            match self.page {
                Page::Import => self.import_page(ui),
                Page::Umas => {
                    if let Ok(data) = &mut self.data {
                        import = self.umas_page.show(
                            ui,
                            &mut data.umas,
                            &mut self.downloads,
                            &mut self.textures,
                        );
                    }
                }
                Page::Cards => {
                    if let Ok(data) = &mut self.data {
                        import = self.cards_page.show(
                            ui,
                            &mut data.cards,
                            &mut self.downloads,
                            &mut self.textures,
                        );
                    }
                }
            }
        });
        if import {
            self.import_game(None);
        }
    }
}
