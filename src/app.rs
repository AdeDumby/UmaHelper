//! The window: import a screenshot, check what was read, save it.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use eframe::egui;
use image::{RgbImage, RgbaImage};

use crate::{
    art::Icon,
    card_reader,
    cards::{self, Cards, Owned},
    cards_page::CardsPage,
    deck_page::DeckPage,
    download::{Downloads, Wanted},
    pick::Pick,
    race, reader,
    settings::{self, Settings},
    simulator_page::SimulatorPage,
    stable_page::StablePage,
    store::{ScreenKind, Store},
    team_page::TeamPage,
    textures::{Texture, Textures},
    timer::{self, Timer},
    trainees::{self, Trainees, Uma},
    umas_page::UmasPage,
    upgrades::Upgrades,
};

/// Fewer tiles than this and the screenshot isn't taken for an Uma list.
const MIN_TILES: usize = 3;

struct Data {
    store: Store,
    umas: Trainees,
    cards: Cards,
    upgrades: Upgrades,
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

/// One card under review.
struct CardRow {
    id: Option<u32>,
    limit_break: u8,
    /// 0 if it couldn't be read.
    level: u8,
    sure: bool,
    texture: egui::TextureHandle,
}

/// What was read off a screenshot.
enum Rows {
    None,
    Umas(Vec<Row>),
    Cards(Vec<CardRow>),
}

impl Rows {
    fn kind(&self) -> Option<ScreenKind> {
        match self {
            Self::None => None,
            Self::Umas(_) => Some(ScreenKind::UmaList),
            Self::Cards(_) => Some(ScreenKind::CardList),
        }
    }
}

struct Pending {
    shot: RgbaImage,
    texture: egui::TextureHandle,
    rows: Rows,
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Import,
    Umas,
    Stable,
    Cards,
    Deck,
    Team,
    Simulator,
    Settings,
}

pub struct App {
    dir: PathBuf,
    settings: Settings,
    /// True if the lists from the game are missing or out of date.
    needs_import: bool,
    import_error: String,
    settings_error: String,
    data: Result<Data>,
    page: Page,
    pending: Option<Pending>,
    kind: ScreenKind,
    status: String,
    downloads: Downloads,
    textures: Textures,
    umas_page: UmasPage,
    cards_page: CardsPage,
    deck_page: DeckPage,
    timer: Timer,
    team_page: TeamPage,
    simulator_page: SimulatorPage,
    stable_page: StablePage,
    alarm_test: String,
}

/// Every picture the app would like to have.
fn wanted(data: &Data) -> Vec<Wanted> {
    let cards = &data.cards;
    let umas = &data.umas;
    let icons = Icon::all().map(|i| (i.url(), cards.art_dir().join(i.file_name())));
    let skill_icons: std::collections::BTreeSet<u32> = cards
        .skills
        .values()
        .map(|s| s.icon)
        .filter(|&i| i != 0)
        .collect();
    let skill_icons = skill_icons.into_iter().map(|i| {
        (
            Icon::Skill(i).url(),
            cards.art_dir().join(Icon::Skill(i).file_name()),
        )
    });
    let portraits = umas
        .released()
        .map(|t| (trainees::picture_url(t.id), umas.picture(t.id)));
    let stands = umas
        .released()
        .map(|t| (trainees::stand_url(t.id), umas.stand(t.id)));
    // The game's sheet of rank medals.
    let medals = std::iter::once((
        "https://raw.githubusercontent.com/daftuyda/UmaTools/main/public/assets/Rank_tex.png"
            .to_owned(),
        cards.art_dir().join("rank_medals.png"),
    ));
    let pictures = cards
        .released()
        .map(|c| (cards::picture_url(c.id), cards.picture(c.id)));
    // Nothing is wanted before the first import.
    if cards.all.is_empty() && umas.all.is_empty() {
        return Vec::new();
    }
    icons
        .chain(skill_icons)
        .chain(portraits)
        .chain(stands)
        .chain(medals)
        .chain(pictures)
        .collect()
}

/// True before the first import, and again once the game has newer data.
fn needs_import(data: &Data, dir: &Path) -> bool {
    let changed = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).ok();
    let game = cards::default_database().and_then(|d| changed(&d));
    let ours = changed(&dir.join("cards.json"));
    data.cards.all.is_empty()
        || data.umas.all.is_empty()
        || outdated(data)
        || game.zip(ours).is_some_and(|(game, ours)| game > ours)
}

/// True if the lists were imported by an earlier version that kept less.
fn outdated(data: &Data) -> bool {
    let cards = &data.cards;
    !cards.all.is_empty()
        && (cards.skills.is_empty()
            || cards
                .skills
                .values()
                .any(|s| s.when.is_none() || s.stats.is_none() || s.icon == 0)
            || cards.all.iter().any(|c| c.characters.is_empty())
            || data
                .umas
                .all
                .iter()
                .any(|t| t.aptitudes.is_none() || t.skills.evolutions.is_none()))
}

impl App {
    pub fn new(dir: &Path) -> Self {
        let data = Store::open(dir).and_then(|store| {
            let umas = Trainees::open(dir)?;
            let cards = Cards::open(dir)?;
            let database = Some(dir.join("master.mdb"))
                .filter(|p| p.exists())
                .or_else(cards::default_database);
            let upgrades = Upgrades::open(dir, database.as_deref());
            race::reload(dir);
            Ok(Data {
                store,
                umas,
                cards,
                upgrades,
            })
        });
        let needs_import = data.as_ref().is_ok_and(|d| needs_import(d, dir));
        let stale = data.as_ref().is_ok_and(outdated);
        let mut app = Self {
            dir: dir.to_owned(),
            settings: Settings::open(dir),
            needs_import,
            import_error: String::new(),
            settings_error: String::new(),
            data,
            page: Page::Import,
            pending: None,
            kind: ScreenKind::UmaList,
            status: String::new(),
            downloads: Downloads::new(dir),
            textures: Textures::default(),
            umas_page: UmasPage::default(),
            cards_page: CardsPage::default(),
            deck_page: DeckPage::new(dir),
            timer: Timer::new(dir),
            team_page: TeamPage::new(dir),
            simulator_page: SimulatorPage::new(dir),
            stable_page: StablePage::new(dir),
            alarm_test: String::new(),
        };
        // After an update of the app, read the game again without being asked.
        if stale && cards::default_database().is_some() {
            app.import_game(None);
        }
        app
    }

    /// Reads the cards and Umas out of the game's database.
    fn import_game(&mut self, database: Option<&Path>) {
        let Ok(data) = &mut self.data else { return };
        let found = cards::default_database();
        let Some(path) = database.or(found.as_deref()) else {
            self.import_error = "Game database not found. Drop master.mdb on this window.".into();
            return;
        };
        let result = data.cards.import(path).and_then(|_| data.umas.import(path));
        match result {
            Ok(_) => {
                // Keep a copy, for the pages that read the database themselves.
                if let Some(path) = database {
                    let _ = fs::copy(path, self.dir.join("master.mdb"));
                }
                data.upgrades = Upgrades::rebuild(&self.dir, path);
                race::reload(&self.dir);
                self.simulator_page = SimulatorPage::new(&self.dir);
                self.import_error.clear();
                self.needs_import = needs_import(data, &self.dir);
            }
            Err(e) => self.import_error = format!("{e:#}"),
        }
        self.downloads.look_again();
    }

    /// A screenshot goes to the Uma waiting for one, or else to the import page.
    fn route_shot(&mut self, ctx: &egui::Context, loaded: Result<RgbaImage>) {
        if self.page == Page::Stable && self.stable_page.accepts_shots() {
            match loaded {
                Ok(shot) => {
                    if let Ok(data) = &self.data {
                        self.stable_page.add_shot(&shot, &data.cards.skills);
                    }
                }
                Err(e) => self.status = format!("Couldn't load the screenshot: {e:#}"),
            }
        } else {
            self.show_shot(ctx, loaded);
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

        let card_tiles = card_reader::read_card_list(&shot);
        let rows = if card_tiles.len() >= MIN_TILES {
            self.status.clear();
            let matcher = data.cards.matcher();
            if matcher.is_empty() {
                self.status = "Download the pictures first, to recognise the cards.".into();
            }
            Rows::Cards(
                card_tiles
                    .into_iter()
                    .map(|tile| CardRow {
                        id: matcher.find(&tile.art),
                        limit_break: tile.limit_break,
                        level: tile.level.unwrap_or(0),
                        sure: tile.sure,
                        texture: thumbnail(ctx, &tile.thumbnail),
                    })
                    .collect(),
            )
        } else {
            let tiles = reader::read_uma_list(&shot);
            if tiles.len() < MIN_TILES {
                self.status = "Not read automatically. Choose what it shows.".into();
                Rows::None
            } else {
                self.status.clear();
                let matcher = data.umas.matcher();
                if matcher.is_empty() {
                    self.status = "Download the pictures first, to recognise who is who.".into();
                }
                Rows::Umas(
                    tiles
                        .into_iter()
                        .map(|tile| Row {
                            id: matcher.find(&tile.face),
                            stars: tile.stars,
                            potential: tile.potential.unwrap_or(0),
                            owned: tile.owned,
                            texture: thumbnail(ctx, &tile.portrait),
                        })
                        .collect(),
                )
            }
        };
        if let Some(kind) = rows.kind() {
            self.kind = kind;
        }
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
                self.page = Page::Import;
                return;
            }
            let loaded = image::open(&path)
                .map(|i| i.into_rgba8())
                .with_context(|| format!("{}", path.display()));
            self.route_shot(ctx, loaded);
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
            self.route_shot(ctx, clipboard_image());
        }
    }

    /// Asks for whatever is still needed before screenshots can be read.
    fn setup_prompt(&mut self, ui: &mut egui::Ui) {
        if self.needs_import {
            ui.label("Import your game's card and Uma lists.");
            if ui.button("Import from the game").clicked() {
                self.import_game(None);
            }
            if !self.import_error.is_empty() {
                ui.label(&self.import_error);
            }
            ui.separator();
        } else if self.downloads.is_needed() {
            ui.label("Some pictures or card events are missing.");
            self.downloads.controls(ui);
            ui.separator();
        }
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("Settings");
        ui.horizontal(|ui| {
            ui.label("Card size in the list");
            let zoom = &mut self.settings.preferences.card_zoom;
            let slider = egui::Slider::new(zoom, settings::CARD_ZOOM)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(|s| {
                    let number = s.trim().trim_end_matches('%').parse::<f64>().ok()?;
                    Some(number / 100.0)
                });
            let response = ui.add(slider);
            // Saved once the handle is let go, not at every step of a drag.
            if response.drag_stopped() || (response.changed() && !response.dragged()) {
                self.settings_error = match self.settings.save() {
                    Ok(()) => String::new(),
                    Err(e) => format!("Couldn't save: {e:#}"),
                };
            }
        });
        if !self.settings_error.is_empty() {
            ui.label(&self.settings_error);
        }
        ui.separator();
        if ui.button("Import from the game").clicked() {
            self.import_game(None);
        }
        if !self.import_error.is_empty() {
            ui.label(&self.import_error);
        }
        self.downloads.controls(ui);
        if ui.button("Open picture folder").clicked() {
            self.downloads.open_folder();
        }
        ui.separator();
        if ui.button("Test the alarm (rings in 10 seconds)").clicked() {
            self.alarm_test = match timer::test_alarm() {
                Ok(()) => String::new(),
                Err(e) => format!("{e:#}"),
            };
        }
        if !self.alarm_test.is_empty() {
            ui.label(&self.alarm_test);
        }
    }

    fn import_page(&mut self, ui: &mut egui::Ui) {
        self.setup_prompt(ui);
        ui.label("Drop a screenshot here, or press Ctrl+V.");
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
                        ui.pick(&mut self.kind, kind, kind.label());
                    }
                });
            save = ui.button("Save").clicked();
            discard = ui.button("Discard").clicked();
        });

        let review = pending.rows.kind() == Some(self.kind);
        let (umas, cards) = (&data.umas, &data.cards);
        egui::ScrollArea::vertical().show(ui, |ui| match &mut pending.rows {
            Rows::Umas(rows) if review => review_umas(ui, umas, rows),
            Rows::Cards(rows) if review => review_cards(ui, cards, rows),
            _ => {
                ui.add(egui::Image::new(&pending.texture).shrink_to_fit());
            }
        });

        if save {
            let mut skipped = 0;
            let applied = match &pending.rows {
                Rows::Umas(rows) if review => {
                    for row in rows {
                        match row.id {
                            Some(id) => {
                                data.umas.mine.insert(id, reading(row));
                            }
                            None => skipped += 1,
                        }
                    }
                    data.umas.save_mine()
                }
                Rows::Cards(rows) if review => {
                    for row in rows {
                        match row.id {
                            Some(id) => {
                                let entry = card_reading(&data.cards, id, row);
                                data.cards.owned.insert(id, entry);
                            }
                            None => skipped += 1,
                        }
                    }
                    data.cards.save_owned()
                }
                _ => Ok(()),
            };
            match applied.and_then(|()| data.store.add(self.kind, &pending.shot)) {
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
                        (Page::Umas, Texture::NavUmas, "Uma Bank"),
                        (Page::Stable, Texture::NavStable, "Stable"),
                        (Page::Cards, Texture::NavCards, "Cards"),
                        (Page::Deck, Texture::NavDeck, "Deck"),
                        (Page::Team, Texture::NavTeam, "Team"),
                        (Page::Simulator, Texture::NavSimulator, "Race"),
                    ] {
                        self.nav_button(ui, page, icon, name);
                        ui.small(name);
                        ui.add_space(8.0);
                    }
                });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    ui.add_space(8.0);
                    ui.small("Settings");
                    self.nav_button(ui, Page::Settings, Texture::NavSettings, "Settings");
                    ui.add_space(16.0);
                    self.timer.show(ui, &mut self.textures);
                });
            });
    }

    fn nav_button(&mut self, ui: &mut egui::Ui, page: Page, icon: Texture, name: &str) {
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
    }
}

fn review_umas(ui: &mut egui::Ui, umas: &Trainees, rows: &mut [Row]) {
    egui::Grid::new("review").striped(true).show(ui, |ui| {
        for title in ["", "Uma", "Stars", "Potential", "Owned", "Change"] {
            ui.strong(title);
        }
        ui.end_row();
        for (n, row) in rows.iter_mut().enumerate() {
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
}

fn review_cards(ui: &mut egui::Ui, cards: &Cards, rows: &mut [CardRow]) {
    let label = |id: u32| {
        let card = cards.all.iter().find(|c| c.id == id);
        card.map(|c| format!("{} {} {}", c.rarity_label(), c.character, c.title))
            .unwrap_or_default()
    };
    egui::Grid::new("review").striped(true).show(ui, |ui| {
        for title in ["", "Card", "Limit break", "Level", "Change"] {
            ui.strong(title);
        }
        ui.end_row();
        for (n, row) in rows.iter_mut().enumerate() {
            ui.image(&row.texture);
            egui::ComboBox::from_id_salt(("card", n))
                .width(420.0)
                .selected_text(
                    row.id
                        .map_or_else(|| "Which card is this?".to_owned(), label),
                )
                .show_ui(ui, |ui| {
                    for card in cards.released() {
                        ui.pick(&mut row.id, Some(card.id), label(card.id));
                    }
                });
            ui.add(egui::DragValue::new(&mut row.limit_break).range(0..=4));
            ui.horizontal(|ui| {
                if ui
                    .add(egui::DragValue::new(&mut row.level).range(0..=50))
                    .changed()
                {
                    row.sure = true;
                }
                let too_high = row.id.is_some_and(|id| {
                    let cap = cards.all.iter().find(|c| c.id == id);
                    cap.is_some_and(|c| row.level > c.level_cap(row.limit_break))
                });
                if row.level == 0 || !row.sure || too_high {
                    ui.colored_label(ui.visuals().warn_fg_color, "please check");
                }
            });
            ui.label(card_change(cards, row));
            ui.end_row();
        }
    });
}

/// What to remember about a card: an unread level keeps the one known before,
/// and no level is above what the limit break allows.
fn card_reading(cards: &Cards, id: u32, row: &CardRow) -> Owned {
    let before = cards.owned.get(&id).map(|o| o.level);
    let level = if row.level > 0 {
        row.level
    } else {
        before.unwrap_or(1)
    };
    let card = cards.all.iter().find(|c| c.id == id);
    let cap = card.map_or(level, |c| c.level_cap(row.limit_break));
    Owned {
        limit_break: row.limit_break,
        level: level.min(cap),
    }
}

fn card_change(cards: &Cards, row: &CardRow) -> String {
    let Some(id) = row.id else {
        return "Left out".into();
    };
    let new = card_reading(cards, id, row);
    let Some(old) = cards.owned.get(&id) else {
        return "New".into();
    };
    let mut changes = Vec::new();
    if old.limit_break != new.limit_break {
        let (a, b) = (old.limit_break, new.limit_break);
        changes.push(format!("limit break {a} to {b}"));
    }
    if old.level != new.level {
        changes.push(format!("level {} to {}", old.level, new.level));
    }
    changes.join(", ")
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
                ui.pick(id, Some(trainee.id), label(trainee.id));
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
            crate::skills::set_art_dir(data.cards.art_dir());
            self.downloads.refresh(|| wanted(data));
            self.downloads.fetch_unprompted(&ctx);
        }
        if self.downloads.take_finished()
            && let Ok(data) = &mut self.data
        {
            data.cards.reload_choices();
        }
        self.sidebar(ui);

        egui::CentralPanel::default().show(ui, |ui| {
            if let Err(e) = &self.data {
                ui.label(format!("Couldn't open your log: {e:#}"));
                return;
            }
            let zoom = self.settings.preferences.card_zoom;
            match self.page {
                Page::Import => self.import_page(ui),
                Page::Umas => {
                    if let Ok(data) = &mut self.data {
                        self.umas_page.show(
                            ui,
                            &mut data.umas,
                            &data.cards.skills,
                            &data.cards.art_dir(),
                            &mut self.textures,
                            &data.upgrades,
                        );
                    }
                }
                Page::Cards => {
                    if let Ok(data) = &mut self.data {
                        self.cards_page.show(
                            ui,
                            &mut data.cards,
                            &mut self.textures,
                            zoom,
                            &self.downloads.events_state(),
                            &data.upgrades,
                        );
                    }
                }
                Page::Stable => {
                    if let Ok(data) = &self.data {
                        let art_dir = data.cards.art_dir();
                        self.stable_page
                            .show(ui, &data.umas, &data.cards.skills, &art_dir);
                    }
                }
                Page::Simulator => {
                    if let Ok(data) = &self.data {
                        let stable = self.stable_page.umas();
                        self.simulator_page.show(
                            ui,
                            &self.dir,
                            stable,
                            &data.umas,
                            &data.cards.skills,
                        );
                    }
                }
                Page::Team => {
                    if let Ok(data) = &self.data {
                        self.team_page.show(ui, &data.umas, self.stable_page.umas());
                    }
                }
                Page::Deck => {
                    if let Ok(data) = &mut self.data {
                        self.deck_page
                            .show(ui, &data.cards, &data.umas, &mut self.textures, zoom);
                    }
                }
                Page::Settings => self.settings_page(ui),
            }
        });
    }
}
