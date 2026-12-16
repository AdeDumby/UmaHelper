//! The "Team" page: who can still be picked on the left, the five races of
//! Team Trials on the right.

use std::{
    collections::{HashMap, hash_map::Entry},
    path::{Path, PathBuf},
};

use eframe::egui::{self, vec2};

use crate::{
    cards,
    scroll::LeftScroll,
    stable::StableUma,
    team::{self, PER_RACE, RACES, Team},
    trainees::{Aptitudes, GROUPS, Trainees, grade},
};

const ROW: f32 = 60.0;
/// The size of a portrait in the list; the team's are smaller.
const PORTRAIT: egui::Vec2 = vec2(48.0, 53.0);
const SMALL: egui::Vec2 = vec2(32.0, 36.0);

#[derive(Default)]
pub struct TeamPage {
    file: PathBuf,
    team: Team,
    /// The race being picked for; `None` for any with room.
    race: Option<usize>,
    search: String,
    status: String,
    textures: HashMap<u32, egui::TextureHandle>,
    scroll: LeftScroll,
}

impl TeamPage {
    pub fn new(dir: &Path) -> Self {
        let file = dir.join("team.json");
        let mut status = String::new();
        let team = cards::load(&file).unwrap_or_else(|e: anyhow::Error| {
            status = format!("The saved team couldn't be read: {e:#}");
            Team::default()
        });
        Self {
            file,
            team,
            status,
            ..Self::default()
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, umas: &Trainees, stable: &[StableUma]) {
        let before = self.team.clone();
        self.races(ui, umas, stable);
        ui.heading("Team Trials");
        self.choices(ui);
        if !self.status.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, &self.status);
        }
        ui.separator();
        self.list(ui, umas, stable);

        if self.team != before {
            self.status.clear();
            if let Err(e) = cards::save(&self.file, &self.team) {
                self.status = format!("Couldn't save: {e:#}");
            }
        }
    }

    fn choices(&mut self, ui: &mut egui::Ui) {
        // A full race can't be picked for.
        if self.race.is_some_and(|r| !self.team.open(r)) {
            self.race = (0..RACES.len()).find(|&r| self.team.open(r));
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.race, None, "All open");
            for (race, (name, ..)) in RACES.into_iter().enumerate() {
                let label = format!("{name} {}/{PER_RACE}", self.team.race(race).len());
                ui.add_enabled_ui(self.team.open(race), |ui| {
                    ui.selectable_value(&mut self.race, Some(race), label);
                });
            }
        });
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(&mut self.search).hint_text("Search a name");
            ui.add(field.desired_width(200.0));
        });
    }

    /// Every Uma of the Stable, with a button for each race she could go to.
    fn list(&mut self, ui: &mut egui::Ui, umas: &Trainees, stable: &[StableUma]) {
        let open: Vec<usize> = match self.race {
            Some(race) => vec![race],
            None => (0..RACES.len()).filter(|&r| self.team.open(r)).collect(),
        };
        if stable.is_empty() {
            ui.label("Your Stable is empty. Add your Umas there first.");
            return;
        }
        let search = self.search.to_lowercase();
        let name_of = |u: &StableUma| {
            umas.get(u.trainee).map_or_else(
                || "Unknown".to_owned(),
                |t| format!("{} {}", t.name, t.title),
            )
        };
        let aptitudes = |u: &StableUma| u.aptitudes.or_else(|| umas.get(u.trainee)?.aptitudes);
        // Her grades for a race, the weaker of the two first.
        let grades = |u: &StableUma, race: usize| {
            let (_, track, distance) = RACES[race];
            aptitudes(u).map_or((0, 0), |a| {
                let (t, d) = (a.track[track], a.distance[distance]);
                (t.min(d), t.max(d))
            })
        };
        let mut listed: Vec<&StableUma> = stable
            .iter()
            .filter(|u| name_of(u).to_lowercase().contains(&search))
            .collect();
        listed.sort_by_cached_key(|u| {
            let best = open.iter().map(|&r| grades(u, r)).max();
            (std::cmp::Reverse(best), name_of(u))
        });
        if listed.is_empty() {
            ui.label("Nobody by that name.");
            return;
        }

        let mut chosen = None;
        let mut scroll = std::mem::take(&mut self.scroll);
        scroll.show_rows(ui, ROW, listed.len(), |ui, range| {
            for n in range {
                let uma = listed[n];
                let character = umas.get(uma.trainee).map(|t| t.character());
                let used = character.is_some_and(|c| self.team.has(umas, c));
                let apt = aptitudes(uma);
                ui.allocate_ui(vec2(ui.available_width(), ROW), |ui| {
                    ui.horizontal(|ui| {
                        self.portrait(ui, umas, uma.trainee, PORTRAIT);
                        ui.vertical(|ui| {
                            let name = egui::RichText::new(name_of(uma));
                            let name = if used { name.weak() } else { name };
                            ui.label(name);
                            ui.horizontal(|ui| {
                                if used {
                                    ui.weak("Already in the team");
                                    return;
                                }
                                for &race in &open {
                                    let (name, track, distance) = RACES[race];
                                    let fits = apt.is_some_and(|a| team::suited(&a, race));
                                    let label = apt.map_or_else(
                                        || format!("+ {name}"),
                                        |a| {
                                            let t = grade(a.track[track]);
                                            let d = grade(a.distance[distance]);
                                            format!("+ {name} {t}/{d}")
                                        },
                                    );
                                    let label = egui::RichText::new(label);
                                    let label = if fits { label } else { label.weak() };
                                    let hint = format!("{} / {name}", GROUPS[0].1[track]);
                                    if ui.button(label).on_hover_text(hint).clicked() {
                                        chosen = Some((race, uma.id, uma.trainee, apt));
                                    }
                                }
                            });
                        });
                    });
                });
            }
        });
        self.scroll = scroll;

        if let Some((race, id, trainee, apt)) = chosen
            && self.team.add(umas, race, trainee, Some(id), apt.as_ref())
            && self.race == Some(race)
            && !self.team.open(race)
        {
            // On to the next race with room.
            self.race = (1..RACES.len())
                .map(|step| (race + step) % RACES.len())
                .find(|&r| self.team.open(r));
        }
    }

    /// The right column: the team, race by race.
    fn races(&mut self, ui: &mut egui::Ui, umas: &Trainees, stable: &[StableUma]) {
        egui::Panel::right("team_panel")
            .exact_size(360.0)
            .resizable(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(format!(
                        "{} of {}",
                        self.team.count(),
                        RACES.len() * PER_RACE
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Empty the team").clicked() {
                            self.team = Team::default();
                        }
                    });
                });
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        for race in 0..RACES.len() {
                            ui.separator();
                            self.one_race(ui, umas, stable, race);
                        }
                    });
            });
    }

    fn one_race(&mut self, ui: &mut egui::Ui, umas: &Trainees, stable: &[StableUma], race: usize) {
        let (name, ..) = RACES[race];
        ui.strong(name);
        let members = self.team.race(race).to_vec();
        let mut removed = None;
        for (place, member) in members.iter().enumerate() {
            let trainee = umas.get(member.trainee);
            let aptitudes: Option<Aptitudes> = member
                .uma
                .and_then(|id| stable.iter().find(|u| u.id == id)?.aptitudes)
                .or(member.aptitudes)
                .or_else(|| trainee.and_then(|t| t.aptitudes));
            ui.horizontal(|ui| {
                self.portrait(ui, umas, member.trainee, SMALL);
                let called = trainee.map_or("?", |t| &t.name);
                let response = ui.add_sized([150.0, 18.0], egui::Label::new(called).truncate());
                if let Some(t) = trainee {
                    response.on_hover_text(format!("{} {}", t.name, t.title));
                }
                let (_, styles) = GROUPS[2];
                let label = |i: usize| match aptitudes {
                    Some(a) => format!("{} ({})", styles[i], grade(a.style[i])),
                    None => styles[i].to_owned(),
                };
                let mut style = member.style.min(styles.len() - 1);
                egui::ComboBox::from_id_salt(("team_style", race, place))
                    .width(90.0)
                    .selected_text(label(style))
                    .show_ui(ui, |ui| {
                        for i in 0..styles.len() {
                            ui.selectable_value(&mut style, i, label(i));
                        }
                    });
                if style != member.style {
                    self.team.set_style(race, place, style);
                }
                if ui.button("×").on_hover_text("Take out").clicked() {
                    removed = Some(place);
                }
            });
        }
        for _ in members.len()..PER_RACE {
            if ui.button(format!("+ Pick for {name}")).clicked() {
                self.race = Some(race);
            }
        }
        if let Some(place) = removed {
            self.team.remove(race, place);
        }
    }

    fn portrait(&mut self, ui: &mut egui::Ui, umas: &Trainees, id: u32, size: egui::Vec2) {
        if let Entry::Vacant(entry) = self.textures.entry(id)
            && let Ok(picture) = image::open(umas.picture(id))
        {
            let picture = picture.into_rgba8();
            let dimensions = [picture.width() as usize, picture.height() as usize];
            let pixels = egui::ColorImage::from_rgba_unmultiplied(dimensions, picture.as_raw());
            let name = format!("team_uma_{id}");
            entry.insert(
                ui.ctx()
                    .load_texture(name, pixels, egui::TextureOptions::LINEAR),
            );
        }
        match self.textures.get(&id) {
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
}
