//! The list of every Champions Meeting and G1, G2 and G3 race, with how many
//! skills can work in each. Part of the Race page.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use eframe::egui::{self, Color32, RichText};

use crate::{
    deck::{Build, Suits, suits},
    pick::Pick,
    race::{self, Race},
    scroll::LeftScroll,
    skills::Skills,
    trainees::GROUPS,
};

const GROUPS_SHOWN: [&str; 4] = ["CM", "G1", "G2", "G3"];
const ROW: f32 = 26.0;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum By {
    #[default]
    Name,
    Works,
    Distance,
}

/// For one race: skills that can work, those made for it.
type Count = (u32, u32);

#[derive(Default)]
struct Counts {
    by_race: HashMap<u32, Count>,
    /// How many skills are counted.
    pool: u32,
    done: bool,
}

struct Job {
    /// What it was started for.
    key: (Option<usize>, usize, usize),
    counts: Arc<Mutex<Counts>>,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct RacesPage {
    search: String,
    /// CM, G1, G2, G3.
    groups: [bool; 4],
    surface: Option<usize>,
    distance: Option<usize>,
    style: Option<usize>,
    by: By,
    started: bool,
    job: Option<Job>,
    scroll: LeftScroll,
}

/// The skills the counts are about: the ones anyone can learn.
fn in_pool(skills: &Skills) -> Vec<u32> {
    skills
        .iter()
        .filter(|(_, s)| s.rarity <= 2 && s.when.is_some())
        .map(|(&id, _)| id)
        .collect()
}

impl RacesPage {
    fn start(&mut self, skills: &Skills, races: &[Arc<Race>], ctx: &egui::Context) {
        let key = (self.style, races.len(), skills.len());
        if self.job.as_ref().is_some_and(|j| j.key == key) {
            return;
        }
        if let Some(old) = &self.job {
            old.cancel.store(true, Ordering::Relaxed);
        }
        let counts = Arc::new(Mutex::new(Counts::default()));
        let cancel = Arc::new(AtomicBool::new(false));
        self.job = Some(Job {
            key,
            counts: counts.clone(),
            cancel: cancel.clone(),
        });
        let (skills, races, style) = (skills.clone(), races.to_vec(), self.style);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let pool = in_pool(&skills);
            if let Ok(mut c) = counts.lock() {
                c.pool = pool.len() as u32;
            }
            for (n, race) in races.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let build = Build {
                    track: Some(race.track),
                    distance: Some(race.distance),
                    style,
                    event: Some(race.id),
                };
                let (mut works, mut made) = (0, 0);
                for &id in &pool {
                    match suits(&skills, id, build) {
                        Suits::No => {}
                        Suits::Yes => works += 1,
                        Suits::Tailored => {
                            works += 1;
                            made += 1;
                        }
                    }
                }
                if let Ok(mut c) = counts.lock() {
                    c.by_race.insert(race.id, (works, made));
                    c.done = n + 1 == races.len();
                }
                if n % 10 == 0 {
                    ctx.request_repaint();
                }
            }
            ctx.request_repaint();
        });
    }

    /// Shows the list; returns the race clicked, if any.
    pub fn show(&mut self, ui: &mut egui::Ui, skills: &Skills) -> Option<Arc<Race>> {
        if !self.started {
            self.started = true;
            self.groups = [true; 4];
        }
        let races = race::all();
        if skills.values().any(|s| s.when.is_none()) {
            ui.weak("Import from the game (in Settings) first, to count skills by race.");
        } else {
            self.start(skills, &races, ui.ctx());
        }
        let (counts, pool, done) = self
            .job
            .as_ref()
            .and_then(|j| j.counts.lock().ok())
            .map(|c| (c.by_race.clone(), c.pool, c.done))
            .unwrap_or_default();
        self.filters(ui);
        let search = self.search.to_lowercase();
        let mut list: Vec<&Arc<Race>> = races
            .iter()
            .filter(|r| {
                let at = GROUPS_SHOWN.iter().position(|g| *g == r.group).unwrap_or(0);
                self.groups[at]
                    && self.surface.is_none_or(|s| r.track == s)
                    && self.distance.is_none_or(|d| r.distance == d)
                    && (search.is_empty()
                        || format!("{} {}", r.name, r.details)
                            .to_lowercase()
                            .contains(&search))
            })
            .collect();
        match self.by {
            By::Name => {}
            By::Works => list.sort_by_key(|r| std::cmp::Reverse(counts.get(&r.id).map(|c| c.0))),
            By::Distance => list.sort_by_key(|r| (r.meters, r.track)),
        }
        ui.weak(format!(
            "{} races{}",
            list.len(),
            if done || counts.is_empty() {
                String::new()
            } else {
                format!(", counting skills... {} of {}", counts.len(), races.len())
            }
        ));
        let mut clicked = None;
        let mut scroll = std::mem::take(&mut self.scroll);
        ui.spacing_mut().item_spacing.y = 2.0;
        scroll.show_rows(ui, ROW + 2.0, list.len(), |ui, range| {
            for race in &list[range] {
                if Self::row(ui, race, counts.get(&race.id).copied(), pool) {
                    clicked = Some(Arc::clone(race));
                }
            }
        });
        self.scroll = scroll;
        clicked
    }

    fn filters(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search a race or racecourse")
                    .desired_width(200.0),
            );
            for (on, name) in self.groups.iter_mut().zip(GROUPS_SHOWN) {
                ui.toggle_value(on, name);
            }
            ui.separator();
            for (label, id, names, value) in [
                ("Surface", "races_surface", GROUPS[0].1, &mut self.surface),
                (
                    "Distance",
                    "races_distance",
                    GROUPS[1].1,
                    &mut self.distance,
                ),
                ("Style", "races_style", GROUPS[2].1, &mut self.style),
            ] {
                ui.label(label);
                egui::ComboBox::from_id_salt(id)
                    .width(80.0)
                    .selected_text(value.map_or("Any", |v| names[v]))
                    .show_ui(ui, |ui| {
                        ui.pick(value, None, "Any");
                        for (n, name) in names.iter().enumerate() {
                            ui.pick(value, Some(n), *name);
                        }
                    });
            }
            ui.separator();
            ui.label("Order");
            egui::ComboBox::from_id_salt("races_by")
                .width(120.0)
                .selected_text(match self.by {
                    By::Name => "Name",
                    By::Works => "Skills that work",
                    By::Distance => "Distance",
                })
                .show_ui(ui, |ui| {
                    ui.pick(&mut self.by, By::Name, "Name");
                    ui.pick(&mut self.by, By::Works, "Skills that work");
                    ui.pick(&mut self.by, By::Distance, "Distance");
                });
        });
    }

    fn row(ui: &mut egui::Ui, race: &Race, count: Option<Count>, pool: u32) -> bool {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        let painter = ui.painter_at(rect);
        let text = ui.visuals().text_color();
        let weak = ui.visuals().weak_text_color();
        let color = match race.group {
            "CM" => Color32::from_rgb(235, 150, 60),
            "G1" => Color32::from_rgb(90, 160, 235),
            "G2" => Color32::from_rgb(235, 100, 130),
            _ => Color32::from_rgb(110, 200, 120),
        };
        let mid = rect.left_center();
        painter.text(
            mid + egui::vec2(8.0, 0.0),
            egui::Align2::LEFT_CENTER,
            race.group,
            egui::FontId::proportional(13.0),
            color,
        );
        painter.text(
            mid + egui::vec2(48.0, 0.0),
            egui::Align2::LEFT_CENTER,
            &race.name,
            egui::FontId::proportional(14.0),
            text,
        );
        painter.text(
            mid + egui::vec2(rect.width() * 0.45, 0.0),
            egui::Align2::LEFT_CENTER,
            &race.details,
            egui::FontId::proportional(12.0),
            weak,
        );
        let shown = match count {
            Some((works, made)) => format!("{works} of {pool}  ({made} made for it)"),
            None => "...".to_owned(),
        };
        painter.text(
            rect.right_center() - egui::vec2(8.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            RichText::new(shown).text(),
            egui::FontId::proportional(13.0),
            text,
        );
        response.clicked()
    }
}
