//! The "My Umas" page: every Uma in the game, the ones you have in colour.

use std::{
    collections::{BTreeSet, HashMap, hash_map::Entry},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Rect, Sense, Stroke, StrokeKind, pos2, vec2,
};

use crate::{
    art::{Art, Icon},
    filter::{Aptitude, Filter, Sort},
    pick::Pick,
    scroll::LeftScroll,
    skills::{self as skill_list, Skills},
    textures::{Texture, Textures, game_font},
    trainees::{Aptitudes, Evolution, GROUPS, Trainee, Trainees, Uma, grade},
    upgrades::{self, Upgrades},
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
    aptitude: Aptitude,
    owned_only: bool,
    sort: Sort,
    ascending: bool,
    selected: Option<u32>,
    pub status: String,
    textures: HashMap<u32, egui::TextureHandle>,
    art: Art,
    scroll: LeftScroll,
}

impl UmasPage {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        umas: &mut Trainees,
        skills: &Skills,
        art_dir: &Path,
        textures: &mut Textures,
        upgrades: &Upgrades,
    ) {
        self.details(ui, umas, skills, art_dir, upgrades);
        let owned = umas.mine.values().filter(|u| u.owned).count();
        ui.heading(format!("Uma Bank: {owned} Umas owned"));
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search a name"));
            ui.checkbox(&mut self.owned_only, "Owned only");
            ui.separator();
            ui.label("Sort by");
            for sort in Sort::ALL {
                if ui
                    .selectable_label(self.sort == sort, format!("{sort:?}"))
                    .clicked()
                {
                    self.sort = sort;
                    self.ascending = sort.starts_ascending();
                }
            }
            let direction = if self.ascending { "Asc" } else { "Desc" };
            if ui.button(direction).clicked() {
                self.ascending = !self.ascending;
            }
        });
        ui.horizontal(|ui| {
            choices(ui, "Stars", &mut self.filter.stars);
            ui.separator();
            choices(ui, "Potential", &mut self.filter.potential);
        });
        aptitude_choices(ui, &mut self.aptitude);
        if self.aptitude.is_active() && umas.released().any(|t| t.aptitudes.is_none()) {
            ui.label("Import from the game again to get everyone's aptitudes.");
        }
        ui.separator();

        let search = self.search.to_lowercase();
        let (filter, aptitude) = (&self.filter, &self.aptitude);
        let mut listed: Vec<Trainee> = umas
            .released()
            .filter(|t| {
                let mine = umas.mine.get(&t.id).filter(|u| u.owned);
                let wanted = self.owned_only || filter.is_active();
                (!wanted || mine.is_some_and(|u| filter.matches(u)))
                    && aptitude.matches(t.aptitudes.as_ref())
                    && format!("{} {}", t.name, t.title)
                        .to_lowercase()
                        .contains(&search)
            })
            .cloned()
            .collect();
        let (sort, ascending) = (self.sort, self.ascending);
        listed.sort_by(|a, b| {
            let of = |t: &Trainee| umas.mine.get(&t.id).filter(|u| u.owned);
            let names = [a, b].map(|t| format!("{} {}", t.name, t.title).to_lowercase());
            sort.compare(ascending, (&names[0], of(a)), (&names[1], of(b)))
        });

        let across = ((ui.available_width() - BAR_SPACE) / (TILE + GAP)).max(1.0) as usize;
        let rows = listed.len().div_ceil(across);
        let mut scroll = std::mem::take(&mut self.scroll);
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        scroll.show_rows(ui, TILE * ASPECT + UNDER, rows, |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    for trainee in listed.iter().skip(row * across).take(across) {
                        self.tile(ui, umas, textures, trainee);
                    }
                });
            }
        });
        self.scroll = scroll;
    }

    fn tile(
        &mut self,
        ui: &mut egui::Ui,
        umas: &Trainees,
        textures: &mut Textures,
        trainee: &Trainee,
    ) {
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
        let full = textures.get(ui.ctx(), Texture::StarFull);
        let empty = textures.get(ui.ctx(), Texture::StarEmpty);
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
            let centre = pos2(picture.center().x, middle);
            stars(painter, centre, uma.stars, &full, &empty);
            let at = pos2(picture.center().x, middle + 16.0);
            potential_label(painter, at, uma.potential);
        }
        if self.selected == Some(trainee.id) {
            let outline = Stroke::new(3.0, Color32::from_rgb(120, 220, 60));
            painter.rect_stroke(picture, 10.0, outline, StrokeKind::Outside);
        }
        response.on_hover_text(format!("{} {}", trainee.name, trainee.title));
    }

    /// The right column, where what was read can be corrected by hand.
    fn details(
        &mut self,
        ui: &mut egui::Ui,
        umas: &mut Trainees,
        skills: &Skills,
        art_dir: &Path,
        upgrades: &Upgrades,
    ) {
        // Wide enough for four aptitudes side by side.
        egui::Panel::right("uma_details")
            .exact_size(380.0)
            .resizable(false)
            .show(ui, |ui| {
                let Some(trainee) = self.selected.and_then(|id| umas.get(id)).cloned() else {
                    self.everything_needed(ui, umas, art_dir, upgrades);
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
                if let Some(aptitudes) = &trainee.aptitudes {
                    let letters = std::array::from_fn(|i| {
                        let letter = Icon::Grade(i as u8 + 1);
                        self.art.get(ui.ctx(), art_dir.to_owned(), letter)
                    });
                    let _ = aptitude_table(ui, aptitudes, &letters);
                    ui.separator();
                }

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
                            changed |= ui.pick(&mut uma.stars, value, value.to_string()).changed();
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Potential");
                        for value in 1..=5 {
                            changed |= ui
                                .pick(&mut uma.potential, Some(value), value.to_string())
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
                ui.separator();
                if uma.owned
                    && let Some(level) = uma.potential.filter(|&p| p < 5)
                    && let Some((next, all)) = upgrades.potential_needs(trainee.id, level)
                {
                    ui.strong(format!("To reach potential {}", level + 1));
                    upgrades::show(ui, &mut self.art, art_dir, upgrades, &next);
                    ui.add_space(4.0);
                    ui.strong("To reach potential 5");
                    upgrades::show(ui, &mut self.art, art_dir, upgrades, &all);
                    ui.separator();
                }
                uma_skills(ui, skills, &trainee, uma);
            });
    }

    /// With nobody picked: all it takes to bring every Uma owned to potential 5.
    fn everything_needed(
        &mut self,
        ui: &mut egui::Ui,
        umas: &mut Trainees,
        art_dir: &Path,
        upgrades: &Upgrades,
    ) {
        let (mut next, mut all) = (Vec::new(), Vec::new());
        let (mut owned, mut unknown) = (0, 0);
        let mut climbing = std::collections::BTreeSet::new();
        for (id, uma) in umas.mine.iter().filter(|(_, u)| u.owned) {
            owned += 1;
            let Some(level) = uma.potential else {
                unknown += 1;
                continue;
            };
            if level >= 5 {
                continue;
            }
            if let Some((step, rest)) = upgrades.potential_needs(*id, level) {
                climbing.insert(*id);
                upgrades::merge(&mut next, &step);
                upgrades::merge(&mut all, &rest);
            }
        }
        // Ticked items come back when an Uma joins the list.
        if climbing != umas.done.umas {
            if !climbing.is_subset(&umas.done.umas) {
                umas.done.items.clear();
            }
            umas.done.umas.clone_from(&climbing);
            if let Err(e) = umas.save_done() {
                self.status = format!("Couldn't save: {e:#}");
            }
        }
        egui::ScrollArea::vertical()
            .id_salt("everything_needed")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.strong("Click an Uma to see her here.");
                ui.separator();
                ui.strong("Raising every Uma you have to potential 5");
                if owned == 0 {
                    ui.label("You don't have any Uma yet.");
                    return;
                }
                ui.label(format!(
                    "{} of your {owned} Umas still have a way to go.",
                    climbing.len()
                ));
                if unknown > 0 {
                    ui.label(format!(
                        "{unknown} have no potential set, and are left out."
                    ));
                }
                if all.is_empty() {
                    return;
                }
                let mut changed = false;
                ui.add_space(4.0);
                ui.strong("For one step each");
                changed |= upgrades::show_ticking(
                    ui,
                    &mut self.art,
                    art_dir,
                    upgrades,
                    &next,
                    Some(&mut umas.done.items),
                );
                ui.add_space(4.0);
                ui.strong("For all of it");
                changed |= upgrades::show_ticking(
                    ui,
                    &mut self.art,
                    art_dir,
                    upgrades,
                    &all,
                    Some(&mut umas.done.items),
                );
                if changed && let Err(e) = umas.save_done() {
                    self.status = format!("Couldn't save: {e:#}");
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

/// Her unique skill, those she starts with, and those potential unlocks.
fn uma_skills(ui: &mut egui::Ui, skills: &Skills, trainee: &Trainee, uma: Uma) {
    let own = &trainee.skills;
    // Without a known potential nothing is shown as locked.
    let potential = uma.potential.filter(|_| uma.owned);
    egui::ScrollArea::vertical()
        .id_salt(("uma_skills", trainee.id))
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.strong("Skills");
            ui.add_space(4.0);
            if let Some(id) = own.unique {
                skill_list::show(ui, skills, id, Some("Unique"), false);
            }
            for &id in &own.innate {
                skill_list::show(ui, skills, id, None, false);
            }
            for &(level, id) in &own.awakening {
                let locked = potential.is_some_and(|p| p < level);
                let tag = format!("Potential {level}");
                skill_list::show(ui, skills, id, Some(&tag), locked);
                let evolutions = own.evolutions.iter().flatten();
                for evolution in evolutions.filter(|e| e.potential == level && is_out(e)) {
                    ui.indent(evolution.skill, |ui| {
                        let tag = Some("Evolved");
                        skill_list::show(ui, skills, evolution.skill, tag, locked);
                        for (n, any) in evolution.conditions.iter().enumerate() {
                            let text = format!("{}. {}", n + 1, any.join("\nor: "));
                            let text = egui::RichText::new(text).size(11.5);
                            ui.add(egui::Label::new(text).wrap());
                        }
                    });
                }
            }
        });
}

fn is_out(evolution: &Evolution) -> bool {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.is_ok_and(|now| evolution.released <= now.as_secs() as i64)
}

fn aptitude_choices(ui: &mut egui::Ui, wanted: &mut Aptitude) {
    ui.horizontal_wrapped(|ui| {
        for ((label, names), chosen) in GROUPS.iter().zip(&mut wanted.chosen) {
            ui.label(*label);
            for (i, name) in names.iter().enumerate() {
                let on = chosen.contains(&i);
                if ui.selectable_label(on, *name).clicked() && !chosen.remove(&i) {
                    chosen.insert(i);
                }
            }
            ui.separator();
        }
        egui::ComboBox::from_id_salt("at_least")
            .width(60.0)
            .selected_text(format!("{} or better", grade(wanted.at_least)))
            .show_ui(ui, |ui| {
                for value in (1..=8).rev() {
                    let text = grade(value).to_string();
                    ui.pick(&mut wanted.at_least, value, text);
                }
            });
    });
}

/// The aptitudes as the game shows them: a row for each group, a box for each
/// aptitude with its grade letter. `letters` are G to S, where downloaded.
pub fn aptitude_table(
    ui: &mut egui::Ui,
    aptitudes: &Aptitudes,
    letters: &[Option<egui::TextureHandle>; 8],
) -> Option<(usize, usize)> {
    const ROW: f32 = 28.0;
    const BETWEEN: f32 = 5.0;
    const LABEL: f32 = 66.0;
    let brown = Color32::from_rgb(121, 64, 22);
    let border = Stroke::new(1.5, Color32::from_rgb(222, 212, 198));
    let font = FontId::new(12.0, game_font());
    let mut clicked = None;

    egui::Frame::new()
        .fill(Color32::from_rgb(252, 251, 249))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(6, 8))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = BETWEEN;
            for (group, ((label, names), grades)) in
                GROUPS.iter().zip(aptitudes.groups()).enumerate()
            {
                let width = ui.available_width();
                let (row, _) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
                let painter = ui.painter();
                let at = pos2(row.left() + LABEL / 2.0, row.center().y);
                painter.text(at, Align2::CENTER_CENTER, *label, font.clone(), brown);

                // Every row has room for four, so the boxes line up.
                let each = (width - LABEL - 3.0 * BETWEEN) / 4.0;
                for (i, (name, &value)) in names.iter().zip(grades).enumerate() {
                    let left = row.left() + LABEL + i as f32 * (each + BETWEEN);
                    let place = Rect::from_min_size(pos2(left, row.top()), vec2(each, ROW));
                    let id = ui.make_persistent_id(("aptitude", group, i));
                    if ui.interact(place, id, Sense::click()).clicked() {
                        clicked = Some((group, i));
                    }
                    painter.rect(place, 6.0, Color32::WHITE, border, StrokeKind::Inside);
                    let letter = vec2(17.0, 17.0);
                    let drawn = vec2(23.0, 23.0);
                    let middle = pos2(place.right() - letter.x / 2.0 - 2.0, place.center().y);
                    let text_at = pos2((place.left() + middle.x - letter.x / 2.0) / 2.0, middle.y);
                    painter.text(text_at, Align2::CENTER_CENTER, *name, font.clone(), brown);
                    let index = usize::from(value).saturating_sub(1);
                    match letters.get(index).and_then(Option::as_ref) {
                        Some(texture) => {
                            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                            let square = Rect::from_center_size(middle, drawn);
                            painter.image(texture.id(), square, uv, Color32::WHITE);
                        }
                        None => {
                            let text = grade(value);
                            painter.text(middle, Align2::CENTER_CENTER, text, font.clone(), brown);
                        }
                    }
                }
            }
        });
    clicked
}

/// Five stars, each a little over its neighbour as in the game.
fn stars(
    painter: &Painter,
    centre: egui::Pos2,
    filled: u8,
    full: &egui::TextureHandle,
    empty: &egui::TextureHandle,
) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    for n in 0..5u8 {
        let at = centre + vec2((f32::from(n) - 2.0) * 17.0, 0.0);
        let texture = if n < filled { full } else { empty };
        let place = Rect::from_center_size(at, vec2(20.0, 20.0));
        painter.image(texture.id(), place, uv, Color32::WHITE);
    }
}

/// "Potential Lvl" with a white edge: orange from level 3, purple below.
fn potential_label(painter: &Painter, at: egui::Pos2, potential: Option<u8>) {
    let (text, color) = match potential {
        Some(level) => {
            let color = if level >= 3 {
                Color32::from_rgb(222, 132, 20)
            } else {
                Color32::from_rgb(124, 116, 186)
            };
            (format!("Potential Lvl {level}"), color)
        }
        None => ("Potential ?".into(), Color32::from_gray(110)),
    };
    let font = FontId::new(12.5, game_font());
    let write = |offset, color| {
        let at = at + offset;
        painter.text(at, Align2::CENTER_CENTER, &text, font.clone(), color);
    };
    // The edge is the same words, nudged all the way round.
    for step in 0..12u8 {
        let angle = f32::from(step) * std::f32::consts::TAU / 12.0;
        write(vec2(angle.cos(), angle.sin()) * 1.7, Color32::WHITE);
    }
    write(vec2(0.0, 0.0), color);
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
