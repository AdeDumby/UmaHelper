//! The "Stable" page: the player's own Umas, made from screenshots, with tags.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use eframe::egui::{self, Align2, Color32, FontId, Stroke, pos2, vec2};
use image::RgbaImage;

use crate::{
    art::{Art, Icon},
    cards,
    pick::Pick,
    ranks::{self, StatRank},
    skills::{self as skill_list, Skills},
    sparks::{self, Kind as SparkKind, Spark},
    stable::{STATS, Stable, StableUma, TAGS},
    textures::{Texture, Textures, game_font},
    trainees::Trainees,
    uma_reader::{self, Reading},
    umas_page::aptitude_table,
};

/// The title bar of the stats, as in the game.
const GREEN: Color32 = Color32::from_rgb(120, 205, 10);
const BROWN: Color32 = Color32::from_rgb(121, 64, 22);

/// The narrowest a card in the Stable list is made.
const CARD_WIDTH: f32 = 318.0;
const PORTRAIT: egui::Vec2 = vec2(48.0, 53.0);

/// What the chosen Uma's details are shown in.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Details {
    Hidden,
    /// A column on the right of the list.
    #[default]
    Side,
    /// Three columns over the whole page.
    Full,
}

#[derive(Default)]
pub struct StablePage {
    details_in: Details,
    file: PathBuf,
    shots_dir: PathBuf,
    stable: Stable,
    selected: Option<u64>,
    /// Choosing who the new Uma is.
    picking: bool,
    /// Screenshots dropped or pasted now go to the selected Uma.
    waiting: bool,
    confirm_delete: bool,
    /// Only those with this tag.
    filter: Option<String>,
    search: String,
    skill_search: String,
    tag_input: String,
    new_spark: (SparkKind, String),
    ui_textures: Textures,
    status: String,
    textures: HashMap<String, egui::TextureHandle>,
    art: Art,
}

impl StablePage {
    pub fn new(dir: &Path) -> Self {
        let file = dir.join("stable.json");
        let mut status = String::new();
        let stable = cards::load(&file).unwrap_or_else(|e: anyhow::Error| {
            status = format!("The saved stable couldn't be read: {e:#}");
            Stable::default()
        });
        Self {
            file,
            shots_dir: dir.join("stable"),
            stable,
            status,
            ..Self::default()
        }
    }

    pub fn umas(&self) -> &[StableUma] {
        &self.stable.umas
    }

    /// True while an Uma is waiting for screenshots.
    pub fn accepts_shots(&self) -> bool {
        self.waiting && self.selected.is_some()
    }

    /// Keeps the screenshot, and reads what it shows into the Uma.
    pub fn add_shot(&mut self, shot: &RgbaImage, skills: &Skills) {
        let Some(id) = self.selected else { return };
        if let Err(e) = self.stable.add_shot(id, &self.shots_dir, shot) {
            self.status = format!("Couldn't keep the screenshot: {e:#}");
            return;
        }
        self.status = match uma_reader::read(shot, skills) {
            None => "Kept, but this doesn't look like an Umamusume Details screen.".into(),
            Some(reading) => {
                if let Some(uma) = self.stable.get_mut(id) {
                    uma.apply(&reading);
                }
                describe(&reading, skills)
            }
        };
        self.save();
    }

    fn save(&mut self) {
        if let Err(e) = cards::save(&self.file, &self.stable) {
            self.status = format!("Couldn't save: {e:#}");
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, umas: &Trainees, skills: &Skills, art_dir: &Path) {
        let before = self.stable.clone();
        if self
            .selected
            .is_some_and(|id| self.stable.get_mut(id).is_none())
        {
            self.selected = None;
            self.waiting = false;
        }
        let chosen = self.selected.is_some() && !self.picking;
        let panel_shown = chosen && self.details_in == Details::Side;
        if panel_shown {
            egui::Panel::right("stable_detail")
                .exact_size(430.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .show(ui, |ui| self.details(ui, umas, skills, art_dir, false));
                });
        }
        ui.horizontal(|ui| {
            ui.heading("Stable");
            if chosen {
                ui.separator();
                ui.label("Details");
                for (mode, label) in [
                    (Details::Hidden, "Hide"),
                    (Details::Side, "Side"),
                    (Details::Full, "Full screen"),
                ] {
                    ui.selectable_value(&mut self.details_in, mode, label);
                }
            }
        });
        if !self.status.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, &self.status);
        }
        if self.picking {
            self.picker(ui, umas);
        } else if chosen && self.details_in == Details::Full {
            self.details(ui, umas, skills, art_dir, true);
        } else {
            self.list(ui, umas);
        }
        if self.stable != before {
            self.save();
        }
        // The side panel is laid out before the list, so a frame in which it
        // appeared or went away is drawn at the wrong width: draw it again.
        if panel_shown
            != (self.selected.is_some() && !self.picking && self.details_in == Details::Side)
        {
            ui.ctx().request_repaint();
        }
    }

    fn list(&mut self, ui: &mut egui::Ui, umas: &Trainees) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("+ New Uma").clicked() {
                self.picking = true;
                self.search.clear();
            }
            ui.selectable_value(&mut self.filter, None, "All");
            let mut tags: Vec<String> = TAGS.iter().map(|t| (*t).to_owned()).collect();
            for tag in self.stable.umas.iter().flat_map(|u| &u.tags) {
                if !tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                    tags.push(tag.clone());
                }
            }
            for tag in tags {
                let on = self.filter.as_deref() == Some(&tag);
                if ui.selectable_label(on, &tag).clicked() {
                    self.filter = if on { None } else { Some(tag) };
                }
            }
        });
        ui.separator();
        if self.stable.umas.is_empty() {
            ui.label(
                "No Umas yet. Press “+ New Uma”, choose who she is, then drop her screenshots.",
            );
        }
        let mut clicked = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            // Rows are laid out by hand: a wrapping layout lets a card that
            // doesn't fit run on under the side panel.
            let gap = 8.0;
            let room = ui.available_width() - 8.0;
            let columns = (((room + gap) / (CARD_WIDTH + gap)).floor() as usize).max(1);
            let width = ((room - gap * (columns - 1) as f32) / columns as f32).max(120.0);
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            let shown: Vec<&StableUma> = self
                .stable
                .umas
                .iter()
                .filter(|u| self.filter.as_ref().is_none_or(|f| u.has_tag(f)))
                .collect();
            for row in shown.chunks(columns) {
                ui.horizontal_top(|ui| {
                    for uma in row {
                        let on = self.selected == Some(uma.id);
                        if Self::card(&mut self.textures, ui, umas, uma, on, width) {
                            clicked = Some(uma.id);
                        }
                    }
                });
            }
        });
        if let Some(id) = clicked {
            self.selected = Some(id);
            self.waiting = false;
            self.confirm_delete = false;
        }
    }

    /// One Uma in a box with her picture, all of it clickable. True if clicked.
    fn card(
        textures: &mut HashMap<String, egui::TextureHandle>,
        ui: &mut egui::Ui,
        umas: &Trainees,
        uma: &StableUma,
        on: bool,
        width: f32,
    ) -> bool {
        let name = umas.get(uma.trainee).map_or_else(
            || "Unknown".to_owned(),
            |t| format!("{} {}", t.name, t.title),
        );
        let accent = ui.visuals().selection.bg_fill;
        let stroke = if on {
            Stroke::new(2.0, accent)
        } else {
            Stroke::new(2.0, ui.visuals().widgets.noninteractive.bg_stroke.color)
        };
        let fill = if on {
            accent.gamma_multiply(0.25)
        } else {
            ui.visuals().faint_bg_color
        };
        let frame = egui::Frame::new()
            .fill(fill)
            .stroke(stroke)
            .corner_radius(8.0)
            .inner_margin(8.0)
            .show(ui, |ui| {
                // The frame adds its margins (8 each side) and outline (2 each side).
                ui.set_width(width - 20.0);
                ui.set_min_height(58.0);
                ui.horizontal(|ui| {
                    portrait(textures, ui, &umas.picture(uma.trainee), PORTRAIT);
                    ui.vertical(|ui| {
                        ui.add(egui::Label::new(egui::RichText::new(name).strong()).truncate());
                        if uma.stats.iter().any(|&v| v > 0) {
                            let [s, st, p, g, w] = uma.stats;
                            ui.small(format!("{s} / {st} / {p} / {g} / {w}"));
                        }
                        if !uma.tags.is_empty() {
                            ui.small(uma.tags.join(", "));
                        }
                    });
                });
            });
        let id = ui.make_persistent_id(("stable_uma", uma.id));
        let response = ui
            .interact(frame.response.rect, id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.hovered() {
            let tint = Color32::from_white_alpha(14);
            ui.painter().rect_filled(frame.response.rect, 8.0, tint);
        }
        response.clicked()
    }

    fn picker(&mut self, ui: &mut egui::Ui, umas: &Trainees) {
        ui.horizontal(|ui| {
            ui.label("Who is she?");
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search a name"));
            if ui.button("Cancel").clicked() {
                self.picking = false;
            }
        });
        ui.separator();
        let search = self.search.to_lowercase();
        let mut chosen = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for t in umas.released() {
                let name = format!("{} {}", t.name, t.title);
                if !name.to_lowercase().contains(&search) {
                    continue;
                }
                ui.horizontal(|ui| {
                    portrait(
                        &mut self.textures,
                        ui,
                        &umas.picture(t.id),
                        vec2(32.0, 36.0),
                    );
                    if ui.button(name).clicked() {
                        chosen = Some(t.id);
                    }
                });
            }
        });
        if let Some(trainee) = chosen {
            let id = self.stable.add(trainee);
            self.selected = Some(id);
            self.waiting = true;
            self.picking = false;
            self.confirm_delete = false;
        }
    }

    fn details(
        &mut self,
        ui: &mut egui::Ui,
        umas: &Trainees,
        skills: &Skills,
        art_dir: &Path,
        full: bool,
    ) {
        let Some(id) = self.selected else { return };
        let Some(uma) = self.stable.umas.iter().find(|u| u.id == id).cloned() else {
            return;
        };
        let mut edited = uma.clone();
        // Hers differ from the outfit's, so until a screenshot says otherwise
        // she starts with the outfit's, which can be set by hand.
        if edited.aptitudes.is_none() {
            edited.aptitudes = umas.get(edited.trainee).and_then(|t| t.aptitudes);
        }
        let kinds = SkillKinds::of(umas, skills);
        if full {
            ui.columns(3, |columns| {
                let [first, second, third] = columns else {
                    return;
                };
                egui::ScrollArea::vertical()
                    .id_salt("stable_col_1")
                    .show(first, |ui| {
                        self.part_uma(ui, &mut edited, umas, skills, art_dir, id)
                    });
                egui::ScrollArea::vertical()
                    .id_salt("stable_col_2")
                    .show(second, |ui| {
                        self.spark_editor(ui, &mut edited, umas, skills)
                    });
                egui::ScrollArea::vertical()
                    .id_salt("stable_col_3")
                    .show(third, |ui| {
                        self.skill_editor(ui, &mut edited, skills, &kinds);
                    });
            });
        } else {
            self.part_uma(ui, &mut edited, umas, skills, art_dir, id);
            ui.separator();
            self.spark_editor(ui, &mut edited, umas, skills);
            ui.separator();
            self.skill_editor(ui, &mut edited, skills, &kinds);
        }
        if let Some(slot) = self.stable.get_mut(id) {
            *slot = edited;
        }
    }

    /// Draws her details window; saved in the "exports" folder, or put on the
    /// clipboard.
    fn details_picture(
        &self,
        uma: &StableUma,
        umas: &Trainees,
        skills: &Skills,
        art_dir: &Path,
        clipboard: bool,
    ) -> anyhow::Result<String> {
        if clipboard {
            let image = crate::details_sheet::render(uma, umas, skills, art_dir)?;
            let (width, height) = (image.width() as usize, image.height() as usize);
            arboard::Clipboard::new()?.set_image(arboard::ImageData {
                width,
                height,
                bytes: image.into_raw().into(),
            })?;
            return Ok("Her details window is on the clipboard.".to_owned());
        }
        let folder = art_dir.parent().unwrap_or(art_dir).join("exports");
        let path = crate::details_sheet::save(uma, umas, skills, art_dir, &folder)?;
        Ok(format!("Saved {}", path.display()))
    }

    /// The Uma herself: picture, tags, stats, aptitudes and her note.
    fn part_uma(
        &mut self,
        ui: &mut egui::Ui,
        edited: &mut StableUma,
        umas: &Trainees,
        skills: &Skills,
        art_dir: &Path,
        id: u64,
    ) {
        let name = umas.get(edited.trainee).map_or_else(
            || "Unknown".to_owned(),
            |t| format!("{} {}", t.name, t.title),
        );
        ui.horizontal(|ui| {
            portrait(
                &mut self.textures,
                ui,
                &umas.picture(edited.trainee),
                PORTRAIT,
            );
            ui.heading(name);
        });
        self.screenshots(ui, edited);
        ui.horizontal(|ui| {
            let make = ui.button("Make details screenshot");
            let copy = ui.button("Copy it");
            if make.clicked() || copy.clicked() {
                self.status =
                    match self.details_picture(edited, umas, skills, art_dir, copy.clicked()) {
                        Ok(done) => done,
                        Err(e) => format!("Couldn't make it: {e:#}"),
                    };
            }
        });
        ui.separator();
        self.tags(ui, edited);
        ui.separator();
        let letters: [Option<egui::TextureHandle>; 8] = std::array::from_fn(|i| {
            self.art
                .get(ui.ctx(), art_dir.to_owned(), Icon::Grade(i as u8 + 1))
        });
        let (ctx, dir) = (ui.ctx().clone(), art_dir.to_owned());
        let art = &mut self.art;
        stats_box(ui, &mut edited.stats, |n| {
            art.get(&ctx, dir.clone(), Icon::Rank(n))
        });
        if let Some(a) = &mut edited.aptitudes {
            ui.add_space(4.0);
            if let Some((group, i)) = aptitude_table(ui, a, &letters) {
                let grades: &mut [u8] = match group {
                    0 => &mut a.track,
                    1 => &mut a.distance,
                    _ => &mut a.style,
                };
                // G (1) up to S (8), and round again.
                grades[i] = grades[i] % 8 + 1;
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Rating");
            let mut rating = edited.rating.unwrap_or(0);
            if ui
                .add(
                    egui::DragValue::new(&mut rating)
                        .range(0..=99_999)
                        .speed(20),
                )
                .changed()
            {
                edited.rating = (rating > 0).then_some(rating);
            }
            ui.label("Epithet");
            ui.add(egui::TextEdit::singleline(&mut edited.epithet).desired_width(150.0));
        });
        ui.separator();
        ui.label("Note");
        ui.add(
            egui::TextEdit::multiline(&mut edited.note)
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        );
        ui.separator();
        self.deletion(ui, id);
    }

    fn screenshots(&mut self, ui: &mut egui::Ui, uma: &mut StableUma) {
        if self.waiting {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Waiting for screenshots: drop them here or press Ctrl+V. \
                 Send one for each screen (stats, skills, scrolling the list).",
            );
            if ui.button("Done").clicked() {
                self.waiting = false;
            }
        } else if ui.button("Add screenshots").clicked() {
            self.waiting = true;
        }
        let mut removed = None;
        ui.horizontal_wrapped(|ui| {
            for shot in &uma.shots {
                let path = self.shots_dir.join(shot);
                ui.vertical(|ui| {
                    portrait(&mut self.textures, ui, &path, vec2(60.0, 106.0));
                    if ui.small_button("remove").clicked() {
                        removed = Some(shot.clone());
                    }
                });
            }
        });
        if let Some(shot) = removed {
            uma.shots.retain(|s| *s != shot);
            self.textures
                .remove(&self.shots_dir.join(&shot).to_string_lossy().into_owned());
            let _ = std::fs::remove_file(self.shots_dir.join(shot));
        }
    }

    fn tags(&mut self, ui: &mut egui::Ui, uma: &mut StableUma) {
        ui.strong("Tags");
        ui.horizontal_wrapped(|ui| {
            for tag in TAGS {
                if ui.selectable_label(uma.has_tag(tag), tag).clicked() {
                    uma.toggle_tag(tag);
                }
            }
            for tag in uma.tags.clone() {
                if !TAGS.iter().any(|t| t.eq_ignore_ascii_case(&tag))
                    && ui.selectable_label(true, format!("{tag} ×")).clicked()
                {
                    uma.toggle_tag(&tag);
                }
            }
        });
        ui.horizontal(|ui| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.tag_input)
                    .hint_text("Another tag")
                    .desired_width(150.0),
            );
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.button("Add").clicked() || enter) && !self.tag_input.trim().is_empty() {
                if !uma.has_tag(&self.tag_input) {
                    uma.toggle_tag(&self.tag_input);
                }
                self.tag_input.clear();
            }
        });
    }

    fn skill_editor(
        &mut self,
        ui: &mut egui::Ui,
        uma: &mut StableUma,
        skills: &Skills,
        kinds: &SkillKinds,
    ) {
        ui.strong(format!("Skills ({})", uma.skills.len()));
        let mut removed = None;
        for kind in Kind::ALL {
            let ids: Vec<u32> = uma
                .skills
                .iter()
                .copied()
                .filter(|&id| kinds.kind(skills, id) == kind)
                .collect();
            if ids.is_empty() {
                continue;
            }
            ui.small(kind.label());
            for id in ids {
                ui.horizontal(|ui| {
                    let skill = skills.get(&id);
                    skill_list::draw_icon(ui, skill);
                    let color = skill_list::rarity_color(ui, skill.map_or(1, |s| s.rarity));
                    let name = skill.map_or("?", |s| s.name.as_str());
                    let text = egui::RichText::new(name).color(color);
                    let label = ui.add(egui::Label::new(text).extend());
                    if let Some(skill) = skill {
                        label.on_hover_text(skill.hover());
                    }
                    // A unique skill's level decides how strong it is.
                    if kind == Kind::Unique {
                        let level = uma.levels.entry(id).or_insert(1);
                        ui.add(egui::DragValue::new(level).range(1..=6).prefix("Lv "));
                    }
                    if ui.small_button("×").on_hover_text("Remove").clicked() {
                        removed = Some(id);
                    }
                });
            }
        }
        if let Some(id) = removed {
            uma.skills.retain(|&s| s != id);
            uma.levels.remove(&id);
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.skill_search)
                .hint_text("Add a skill: search its name"),
        );
        let search = self.skill_search.trim().to_lowercase();
        if search.len() >= 2 {
            let found: Vec<_> = skills
                .iter()
                .filter(|(id, s)| {
                    !uma.skills.contains(id) && s.name.to_lowercase().contains(&search)
                })
                .take(8)
                .collect();
            for (&id, skill) in found {
                if ui
                    .button(format!("+ {}", skill.name))
                    .on_hover_text(skill.hover())
                    .clicked()
                {
                    uma.skills.push(id);
                    self.skill_search.clear();
                }
            }
        }
    }

    fn spark_editor(
        &mut self,
        ui: &mut egui::Ui,
        uma: &mut StableUma,
        umas: &Trainees,
        skills: &Skills,
    ) {
        let stars = (
            self.ui_textures.get(ui.ctx(), Texture::StarFull),
            self.ui_textures.get(ui.ctx(), Texture::StarEmpty),
        );
        ui.strong("Sparks");
        spark_rows(ui, &mut uma.sparks, skills, &stars);
        self.add_spark(ui, &mut uma.sparks);
        // Each parent is told from her unique skill.
        for parent in &mut uma.parents {
            if parent.trainee.is_none()
                && let Some(unique) = parent.unique()
            {
                let unique = unique.to_lowercase();
                parent.trainee = umas
                    .all
                    .iter()
                    .find(|t| {
                        t.skills
                            .unique
                            .and_then(|id| skills.get(&id))
                            .is_some_and(|s| s.name.to_lowercase() == unique)
                    })
                    .map(|t| t.id);
            }
        }
        let mut removed = None;
        for (n, parent) in uma.parents.iter_mut().enumerate() {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.strong("Parent");
                match parent.trainee.and_then(|id| umas.get(id)) {
                    Some(t) => {
                        portrait(
                            &mut self.textures,
                            ui,
                            &umas.picture(t.id),
                            vec2(28.0, 28.0),
                        );
                        ui.label(format!("{} {}", t.name, t.title));
                    }
                    None => {
                        ui.label("(not identified)");
                    }
                }
                if ui.small_button("Remove parent").clicked() {
                    removed = Some(n);
                }
            });
            spark_rows(ui, &mut parent.sparks, skills, &stars);
        }
        if let Some(n) = removed {
            uma.parents.remove(n);
        }
    }

    fn add_spark(&mut self, ui: &mut egui::Ui, into: &mut Vec<Spark>) {
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("new_spark_kind")
                .selected_text(self.new_spark.0.label())
                .show_ui(ui, |ui| {
                    for kind in SparkKind::ALL {
                        ui.pick(&mut self.new_spark.0, kind, kind.label());
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut self.new_spark.1)
                    .hint_text("Name")
                    .desired_width(150.0),
            );
            if ui.button("Add").clicked() && !self.new_spark.1.trim().is_empty() {
                let spark = Spark {
                    kind: self.new_spark.0,
                    name: self.new_spark.1.trim().to_owned(),
                    stars: 1,
                    skill: None,
                };
                sparks::merge(into, &spark);
                self.new_spark.1.clear();
            }
        });
    }

    fn deletion(&mut self, ui: &mut egui::Ui, id: u64) {
        if self.confirm_delete {
            ui.horizontal(|ui| {
                if ui.button("Yes, delete her and her screenshots").clicked() {
                    self.stable.remove(id, &self.shots_dir);
                    self.selected = None;
                    self.waiting = false;
                    self.confirm_delete = false;
                }
                if ui.button("Keep").clicked() {
                    self.confirm_delete = false;
                }
            });
        } else if ui.button("Delete this Uma").clicked() {
            self.confirm_delete = true;
        }
    }
}

/// What sort of skill it is: only unique ones have a level.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Unique,
    /// Only one character has it: her starting and potential skills, and their evolutions.
    Character,
    /// Another Uma's unique skill, passed down as a spark.
    Inherited,
    General,
}

impl Kind {
    const ALL: [Self; 4] = [
        Self::Unique,
        Self::Character,
        Self::Inherited,
        Self::General,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Unique => "Unique skills",
            Self::Character => "Character skills",
            Self::Inherited => "Inherited uniques",
            Self::General => "General skills",
        }
    }
}

/// Which skills belong to a character, from the game's list of Umas.
struct SkillKinds {
    unique: std::collections::HashSet<u32>,
    unique_names: std::collections::HashSet<String>,
    character: std::collections::HashSet<u32>,
}

impl SkillKinds {
    fn of(umas: &Trainees, skills: &Skills) -> Self {
        let mut kinds = Self {
            unique: Default::default(),
            unique_names: Default::default(),
            character: Default::default(),
        };
        let mut owners: std::collections::HashMap<u32, std::collections::HashSet<u32>> =
            Default::default();
        for trainee in &umas.all {
            let own = &trainee.skills;
            kinds.unique.extend(own.unique);
            let unique = own.unique.and_then(|id| skills.get(&id));
            kinds.unique_names.extend(unique.map(|s| s.name.clone()));
            let mut ids: Vec<u32> = own.innate.clone();
            ids.extend(own.awakening.iter().map(|a| a.1));
            ids.extend(own.evolutions.iter().flatten().map(|e| e.skill));
            for id in ids {
                owners.entry(id).or_default().insert(trainee.character());
            }
        }
        // Many Umas share Corner Adept or Iron Will: those are general skills.
        kinds.character = owners
            .into_iter()
            .filter(|(_, who)| who.len() == 1)
            .map(|(id, _)| id)
            .collect();
        kinds
    }

    fn kind(&self, skills: &Skills, id: u32) -> Kind {
        if self.unique.contains(&id) {
            return Kind::Unique;
        }
        if self.character.contains(&id) {
            return Kind::Character;
        }
        // The inherited copy has its own id and the unique skill's name.
        let inherited = skills
            .get(&id)
            .is_some_and(|s| self.unique_names.contains(&s.name));
        if inherited {
            return Kind::Inherited;
        }
        Kind::General
    }
}

/// The five stats as the game shows them: a green bar with the names, then
/// each stat's letter and number. `picture` gives a rank's picture, if it has
/// been downloaded.
fn stats_box(
    ui: &mut egui::Ui,
    stats: &mut [u16; 5],
    mut picture: impl FnMut(u8) -> Option<egui::TextureHandle>,
) {
    egui::Frame::new()
        .fill(Color32::from_rgb(252, 251, 249))
        .stroke(Stroke::new(2.0, GREEN))
        .corner_radius(6.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.columns(5, |columns| {
                for (n, ui) in columns.iter_mut().enumerate() {
                    let (bar, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), 20.0),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(bar, 0.0, GREEN);
                    let font = FontId::new(12.0, game_font());
                    let center = bar.center();
                    ui.painter().text(
                        center,
                        Align2::CENTER_CENTER,
                        STATS[n],
                        font,
                        Color32::WHITE,
                    );
                    ui.add_space(4.0);
                    let rank = ranks::stat_rank(stats[n]);
                    ui.vertical_centered(|ui| {
                        rank_badge(ui, &rank, picture(rank.picture));
                        ui.scope(|ui| {
                            ui.style_mut().override_font_id = Some(FontId::new(17.0, game_font()));
                            ui.visuals_mut().override_text_color = Some(BROWN);
                            let widgets = &mut ui.visuals_mut().widgets;
                            for style in [
                                &mut widgets.inactive,
                                &mut widgets.hovered,
                                &mut widgets.active,
                            ] {
                                style.weak_bg_fill = Color32::TRANSPARENT;
                                style.bg_fill = Color32::TRANSPARENT;
                                style.bg_stroke = Stroke::NONE;
                            }
                            ui.add(egui::DragValue::new(&mut stats[n]).range(0..=2000));
                        });
                    });
                    ui.add_space(4.0);
                }
            });
        });
}

/// A stat's rank as the game draws it, or in text until it is downloaded.
fn rank_badge(ui: &mut egui::Ui, rank: &StatRank, texture: Option<egui::TextureHandle>) {
    let (rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), egui::Sense::hover());
    match texture {
        Some(texture) => {
            let uv = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
        }
        None => {
            let font = FontId::new(15.0, game_font());
            let color = Color32::from_rgb(230, 150, 30);
            let at = rect.center();
            ui.painter()
                .text(at, Align2::CENTER_CENTER, &rank.label, font, color);
        }
    }
}

/// What the reading found, in a line for the player.
fn describe(reading: &Reading, skills: &Skills) -> String {
    if let Some(problem) = &reading.problem {
        return format!("Kept, but not read: {problem}.");
    }
    let mut text = match reading.stats {
        Some(_) => "Read the stats and aptitudes".to_owned(),
        None => "Couldn't read the stats; check them below".to_owned(),
    };
    if !reading.blocks.is_empty() {
        let sparks: usize = reading.blocks.iter().map(|b| b.sparks.len()).sum();
        return format!(
            "Read {sparks} sparks in {} groups.{}",
            reading.blocks.len(),
            if reading.stats.is_some() {
                " Stats and aptitudes too."
            } else {
                ""
            }
        );
    }
    let names: Vec<&str> = reading
        .skills
        .iter()
        .filter_map(|id| skills.get(id).map(|s| s.name.as_str()))
        .collect();
    text += &format!(", {} skills on this screen.", names.len());
    if !reading.unknown.is_empty() {
        text += &format!(" Not recognised: {}.", reading.unknown.join(", "));
    }
    text
}

/// A spark as the game draws it: a coloured box with its stars.
fn spark_chip(
    ui: &mut egui::Ui,
    spark: &Spark,
    stars: &(egui::TextureHandle, egui::TextureHandle),
) -> egui::Response {
    let [r, g, b] = spark.kind.color();
    let fill = Color32::from_rgb(r, g, b);
    let ink = if spark.kind == SparkKind::White {
        Color32::from_rgb(110, 60, 20)
    } else {
        Color32::WHITE
    };
    let font = FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(spark.name.clone(), font, ink);
    let size = vec2(galley.size().x.max(56.0) + 16.0, galley.size().y + 22.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let fill = if response.hovered() {
        fill.gamma_multiply(0.9)
    } else {
        fill
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    ui.painter()
        .galley(rect.left_top() + vec2(8.0, 3.0), galley, ink);
    let uv = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    for n in 0..3u8 {
        let star = if n < spark.stars { &stars.0 } else { &stars.1 };
        let at = pos2(
            rect.left() + 8.0 + 15.0 * f32::from(n),
            rect.bottom() - 17.0,
        );
        let target = egui::Rect::from_min_size(at, vec2(14.0, 14.0));
        ui.painter().image(star.id(), target, uv, Color32::WHITE);
    }
    response
}

/// All the sparks of one Uma or parent, ordered blue, pink, green, white.
fn spark_rows(
    ui: &mut egui::Ui,
    list: &mut Vec<Spark>,
    skills: &Skills,
    stars: &(egui::TextureHandle, egui::TextureHandle),
) {
    list.sort_by_key(|s| SparkKind::ALL.iter().position(|&k| k == s.kind));
    let mut removed = None;
    ui.horizontal_wrapped(|ui| {
        for (n, spark) in list.iter_mut().enumerate() {
            let mut response = spark_chip(ui, spark, stars);
            if let Some(skill) = spark.skill.and_then(|id| skills.get(&id)) {
                response = response.on_hover_text(skill.hover());
            }
            if response.clicked() {
                spark.stars = spark.stars % 3 + 1;
            }
            if response.secondary_clicked() {
                removed = Some(n);
            }
        }
    });
    if let Some(n) = removed {
        list.remove(n);
    }
}

/// A picture from a file, kept as a texture.
pub(crate) fn portrait(
    textures: &mut HashMap<String, egui::TextureHandle>,
    ui: &mut egui::Ui,
    path: &Path,
    size: egui::Vec2,
) {
    let key = path.to_string_lossy().into_owned();
    if !textures.contains_key(&key)
        && let Ok(picture) = image::open(path)
    {
        let picture = picture.into_rgba8();
        let dimensions = [picture.width() as usize, picture.height() as usize];
        let pixels = egui::ColorImage::from_rgba_unmultiplied(dimensions, picture.as_raw());
        let texture = ui
            .ctx()
            .load_texture(&key, pixels, egui::TextureOptions::LINEAR);
        textures.insert(key.clone(), texture);
    }
    match textures.get(&key) {
        Some(texture) => {
            ui.add(egui::Image::new(texture).fit_to_exact_size(size));
        }
        None => {
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let fill = ui.visuals().extreme_bg_color;
            ui.painter().rect_filled(rect, 4.0, fill);
        }
    }
}
