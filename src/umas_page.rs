//! The "My Umas" page: every Uma in the game, the ones you have in colour.

use std::collections::{BTreeSet, HashMap, hash_map::Entry};

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2,
};

use crate::{
    download::Downloads,
    filter::Filter,
    scroll::LeftScroll,
    trainees::{Trainee, Trainees, Uma},
};

const TILE: f32 = 112.0;
/// Height of a portrait for each unit of width.
const ASPECT: f32 = 160.0 / 144.0;
/// Room under a portrait for stars and potential.
const UNDER: f32 = 34.0;
const GAP: f32 = 8.0;
const BAR_SPACE: f32 = 24.0;

#[derive(Default)]
pub struct UmasPage {
    search: String,
    filter: Filter,
    owned_only: bool,
    selected: Option<u32>,
    pub status: String,
    textures: HashMap<u32, egui::TextureHandle>,
    scroll: LeftScroll,
}

impl UmasPage {
    /// Returns true if the player asked to import from the game.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        umas: &mut Trainees,
        downloads: &mut Downloads,
    ) -> bool {
        self.details(ui, umas);
        let owned = umas.mine.values().filter(|u| u.owned).count();
        ui.heading(format!("{owned} Umas owned"));
        let import = downloads.toolbar(ui);
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search a name"));
            ui.checkbox(&mut self.owned_only, "Owned only");
        });
        ui.horizontal(|ui| {
            choices(ui, "Stars", &mut self.filter.stars);
            ui.separator();
            choices(ui, "Potential", &mut self.filter.potential);
        });
        ui.separator();

        let search = self.search.to_lowercase();
        let filter = &self.filter;
        let mut listed: Vec<Trainee> = umas
            .released()
            .filter(|t| {
                let mine = umas.mine.get(&t.id).filter(|u| u.owned);
                let wanted = self.owned_only || filter.is_active();
                (!wanted || mine.is_some_and(|u| filter.matches(u)))
                    && format!("{} {}", t.name, t.title)
                        .to_lowercase()
                        .contains(&search)
            })
            .cloned()
            .collect();
        // Yours first, best first, as the game sorts them.
        listed.sort_by_key(|t| {
            let mine = umas.mine.get(&t.id).filter(|u| u.owned);
            let rank = mine.map(|u| (u.stars, u.potential));
            (std::cmp::Reverse(rank), t.id)
        });

        let across = ((ui.available_width() - BAR_SPACE) / (TILE + GAP)).max(1.0) as usize;
        let rows = listed.len().div_ceil(across);
        let mut scroll = std::mem::take(&mut self.scroll);
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        scroll.show_rows(ui, TILE * ASPECT + UNDER, rows, |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    for trainee in listed.iter().skip(row * across).take(across) {
                        self.tile(ui, umas, trainee);
                    }
                });
            }
        });
        self.scroll = scroll;
        import
    }

    fn tile(&mut self, ui: &mut egui::Ui, umas: &Trainees, trainee: &Trainee) {
        let size = vec2(TILE, TILE * ASPECT + UNDER);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        if response.clicked() {
            self.selected = Some(trainee.id);
        }
        if !ui.is_rect_visible(rect) {
            return;
        }
        let mine = umas.mine.get(&trainee.id).copied();
        let owned = mine.filter(|u| u.owned);
        let picture = Rect::from_min_size(rect.min, vec2(TILE, TILE * ASPECT));
        let texture = self.texture(ui.ctx(), umas, trainee.id);
        let weak = ui.visuals().weak_text_color();
        let text = ui.visuals().text_color();
        let painter = ui.painter();
        match texture {
            Some(texture) => {
                let tint = match owned {
                    Some(_) => Color32::WHITE,
                    None => Color32::from_gray(90),
                };
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(texture.id(), picture, uv, tint);
            }
            None => {
                painter.rect_filled(picture, 8.0, Color32::from_rgb(58, 62, 80));
                let name = painter.layout(
                    trainee.name.clone(),
                    FontId::proportional(13.0),
                    if owned.is_some() { text } else { weak },
                    TILE - 8.0,
                );
                let at = picture.center() - name.size() / 2.0;
                painter.galley(at, name, text);
            }
        }
        if let Some(uma) = owned {
            let middle = picture.bottom() + 9.0;
            stars(painter, pos2(picture.center().x, middle), uma.stars);
            let potential = match uma.potential {
                Some(level) => format!("Potential Lvl {level}"),
                None => "Potential ?".into(),
            };
            painter.text(
                pos2(picture.center().x, middle + 16.0),
                Align2::CENTER_CENTER,
                potential,
                FontId::proportional(12.0),
                text,
            );
        }
        if self.selected == Some(trainee.id) {
            let outline = Stroke::new(3.0, Color32::from_rgb(120, 220, 60));
            painter.rect_stroke(picture, 10.0, outline, StrokeKind::Outside);
        }
        response.on_hover_text(format!("{} {}", trainee.name, trainee.title));
    }

    /// The right column, where what was read can be corrected by hand.
    fn details(&mut self, ui: &mut egui::Ui, umas: &mut Trainees) {
        let width = (ui.available_width() * 0.28).clamp(240.0, 340.0);
        egui::Panel::right("uma_details")
            .exact_size(width)
            .resizable(false)
            .show(ui, |ui| {
                let Some(trainee) = self.selected.and_then(|id| umas.get(id)).cloned() else {
                    ui.label("Click an Uma to see her here.");
                    return;
                };
                ui.vertical_centered(|ui| {
                    if let Some(texture) = self.texture(ui.ctx(), umas, trainee.id) {
                        let size = vec2(180.0, 180.0 * ASPECT);
                        ui.add(egui::Image::new(&texture).fit_to_exact_size(size));
                    }
                    ui.strong(&trainee.name);
                    ui.label(&trainee.title);
                });
                ui.separator();

                let before = umas.mine.get(&trainee.id).copied();
                let mut uma = before.unwrap_or(Uma {
                    stars: 3,
                    potential: Some(1),
                    owned: false,
                });
                let mut changed = ui.checkbox(&mut uma.owned, "I have her").changed();
                if uma.owned {
                    ui.horizontal(|ui| {
                        ui.label("Stars");
                        for value in 1..=5 {
                            changed |= ui
                                .selectable_value(&mut uma.stars, value, value.to_string())
                                .changed();
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Potential");
                        for value in 1..=5 {
                            changed |= ui
                                .selectable_value(
                                    &mut uma.potential,
                                    Some(value),
                                    value.to_string(),
                                )
                                .changed();
                        }
                    });
                }
                if changed {
                    umas.mine.insert(trainee.id, uma);
                    if let Err(e) = umas.save_mine() {
                        self.status = format!("Couldn't save: {e:#}");
                    }
                }
            });
    }

    /// Loaded when first shown.
    fn texture(
        &mut self,
        ctx: &egui::Context,
        umas: &Trainees,
        id: u32,
    ) -> Option<egui::TextureHandle> {
        if let Entry::Vacant(entry) = self.textures.entry(id) {
            let image = image::open(umas.picture(id)).ok()?.into_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
            entry.insert(ctx.load_texture("uma", pixels, egui::TextureOptions::LINEAR));
        }
        self.textures.get(&id).cloned()
    }
}

/// Five stars, the filled ones gold.
fn stars(painter: &Painter, centre: egui::Pos2, filled: u8) {
    for n in 0..5u8 {
        let at = centre + vec2((f32::from(n) - 2.0) * 16.0, 0.0);
        let color = if n < filled {
            Color32::from_rgb(255, 196, 40)
        } else {
            Color32::from_gray(90)
        };
        let points: Vec<_> = (0..10u8)
            .map(|k| {
                let angle = f32::from(k) * std::f32::consts::PI / 5.0;
                let radius = if k % 2 == 0 { 8.0 } else { 3.8 };
                at + vec2(angle.sin(), -angle.cos()) * radius
            })
            .collect();
        // A star isn't convex: draw it as triangles round its middle.
        for k in 0..10 {
            let triangle = vec![at, points[k], points[(k + 1) % 10]];
            painter.add(Shape::convex_polygon(triangle, color, Stroke::NONE));
        }
    }
}

/// A row of on/off buttons for the values 1 to 5.
fn choices(ui: &mut egui::Ui, label: &str, chosen: &mut BTreeSet<u8>) {
    ui.label(label);
    for value in 1..=5 {
        let on = chosen.contains(&value);
        if ui.selectable_label(on, value.to_string()).clicked() && !chosen.remove(&value) {
            chosen.insert(value);
        }
    }
}
