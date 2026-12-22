//! The "Race Simulator" page. For now: pick a course and its conditions and
//! see the race laid out as a map, with its phases, slopes and corners.

use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, pos2, vec2};

use crate::{
    cards,
    course::{self, Course},
    deck::{self, Build, Suits},
    eas,
    layouts::{self, Layout, Layouts},
    pick::Pick,
    race,
    races_page::RacesPage,
    skills::Skills,
    stable::{STATS, StableUma},
    targets, team,
    trainees::{GROUPS, Trainees, grade},
};

/// The grade an aptitude should have to run well.
const GOOD_GRADE: u8 = 7;

const SEASONS: [&str; 4] = ["Spring", "Summer", "Autumn", "Winter"];
const WEATHERS: [&str; 4] = ["Sunny", "Cloudy", "Rainy", "Snowy"];
const GROUNDS: [&str; 4] = ["Firm", "Good", "Yielding", "Soft"];
const PHASES: [(&str, Color32); 4] = [
    ("Early-Race", Color32::from_rgb(60, 130, 230)),
    ("Mid-Race", Color32::from_rgb(70, 200, 90)),
    ("Late-Race", Color32::from_rgb(240, 150, 40)),
    ("Last Spurt", Color32::from_rgb(235, 80, 100)),
];
const LAYOUT_FILE: &str = layouts::FILE;
const UP: Color32 = Color32::from_rgb(225, 70, 70);
const DOWN: Color32 = Color32::from_rgb(70, 110, 220);

pub struct SimulatorPage {
    courses: Option<Result<Vec<Course>, String>>,
    /// Course id.
    course: u32,
    track_id: u32,
    dirt: bool,
    season: usize,
    weather: usize,
    ground: usize,
    /// The Stable Uma entered, by id, and the style she runs in.
    entrant: Option<u64>,
    style: Option<usize>,
    /// The stats she should have, in the order of `STATS`.
    minimums: [u16; 5],
    minimums_file: PathBuf,
    layouts: Layouts,
    /// The race chosen from the list, if one was.
    race: Option<u32>,
    races: RacesPage,
    looking: Option<mpsc::Receiver<bool>>,
    looked: bool,
    /// The download of the course data, while it runs.
    fetching: Option<mpsc::Receiver<Result<(), String>>>,
    /// Why the last download failed.
    fetch_error: String,
    /// Whether a download has been tried since the app started.
    fetched: bool,
}

impl SimulatorPage {
    pub fn new(dir: &Path) -> Self {
        let file = dir.join("race_minimums.json");
        Self {
            minimums: cards::load(&file).unwrap_or_default(),
            minimums_file: file,
            layouts: Layouts::open(&dir.join(LAYOUT_FILE)),
            ..Self::default()
        }
    }
}

impl Default for SimulatorPage {
    fn default() -> Self {
        Self {
            courses: None,
            entrant: None,
            style: None,
            minimums: [0; 5],
            minimums_file: PathBuf::new(),
            layouts: Layouts::default(),
            race: None,
            races: RacesPage::default(),
            looking: None,
            looked: false,
            fetching: None,
            fetch_error: String::new(),
            fetched: false,
            // Nakayama 2000m turf, as in the current Champions Meeting.
            course: 10504,
            track_id: 10005,
            dirt: false,
            season: 0,
            weather: 0,
            ground: 0,
        }
    }
}

fn load(dir: &Path) -> Result<Vec<Course>, String> {
    let ours = dir.join("master.mdb");
    let db = Some(ours)
        .filter(|p| p.exists())
        .or_else(cards::default_database)
        .ok_or("The game's database wasn't found. Drop master.mdb on this window once.")?;
    let db = rusqlite::Connection::open(db).map_err(|e| e.to_string())?;
    course::read(&db).map_err(|e| format!("{e:#}"))
}

impl SimulatorPage {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        dir: &Path,
        stable: &[StableUma],
        umas: &Trainees,
        skills: &Skills,
    ) {
        let courses = self.courses.get_or_insert_with(|| load(dir)).clone();
        self.course_data(ui.ctx(), dir);
        egui::ScrollArea::vertical().show(ui, |ui| {
            self.page(ui, courses, stable, umas, skills);
        });
    }

    /// Fetches the corners and slopes once, and takes them in when they come.
    /// Takes the course and conditions of a race from the list.
    fn pick_race(&mut self, race: &race::Race) {
        self.track_id = race.track_id;
        self.dirt = race.track == 1;
        self.course = race.course;
        let (season, weather, ground) = race.conditions();
        let zero = |v: Option<u32>, old: usize| v.map_or(old, |v| (v as usize).saturating_sub(1));
        self.season = zero(season, self.season);
        self.weather = zero(weather, self.weather);
        self.ground = zero(ground, self.ground);
        self.race = Some(race.id);
    }

    /// Looks up announced Champions Meetings once a run, quietly.
    fn announced(&mut self, ctx: &egui::Context, dir: &Path) {
        if let Some(receive) = &self.looking
            && let Ok(result) = receive.try_recv()
        {
            self.looking = None;
            if result {
                crate::race::reload(dir);
            }
        }
        if self.looking.is_none() && !self.looked {
            self.looked = true;
            let (send, receive) = mpsc::channel();
            self.looking = Some(receive);
            let (ctx, dir) = (ctx.clone(), dir.to_path_buf());
            std::thread::spawn(move || {
                let _ = send.send(crate::upcoming::fetch(&dir).is_ok());
                ctx.request_repaint();
            });
        }
    }

    fn course_data(&mut self, ctx: &egui::Context, dir: &Path) {
        self.announced(ctx, dir);
        let file = dir.join(LAYOUT_FILE);
        if let Some(receive) = &self.fetching
            && let Ok(result) = receive.try_recv()
        {
            self.fetching = None;
            match result {
                Ok(()) => {
                    self.layouts = Layouts::open(&file);
                    crate::race::reload(dir);
                    self.fetch_error.clear();
                }
                Err(e) => self.fetch_error = e,
            }
        }
        if self.fetching.is_none() && !self.fetched && self.layouts.is_empty() {
            self.fetched = true;
            let (send, receive) = mpsc::channel();
            self.fetching = Some(receive);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let result = layouts::fetch(&file).map_err(|e| format!("{e:#}"));
                let _ = send.send(result);
                ctx.request_repaint();
            });
        }
    }

    fn page(
        &mut self,
        ui: &mut egui::Ui,
        courses: Result<Vec<Course>, String>,
        stable: &[StableUma],
        umas: &Trainees,
        skills: &Skills,
    ) {
        ui.heading("Race simulator");
        let courses = match courses {
            Ok(courses) => courses,
            Err(e) => {
                ui.colored_label(ui.visuals().warn_fg_color, e);
                return;
            }
        };
        let mut picked = None;
        egui::CollapsingHeader::new("Choose a race")
            .default_open(true)
            .show(ui, |ui| {
                let size = vec2(ui.available_width(), 340.0);
                ui.allocate_ui(size, |ui| picked = self.races.show(ui, skills));
            });
        if let Some(race) = picked {
            self.pick_race(&race);
        }
        let before = (
            self.track_id,
            self.dirt,
            self.course,
            self.season,
            self.weather,
            self.ground,
        );
        self.choices(ui, &courses);
        if before
            != (
                self.track_id,
                self.dirt,
                self.course,
                self.season,
                self.weather,
                self.ground,
            )
        {
            self.race = None;
        }
        let Some(course) = courses.iter().find(|c| c.id == self.course) else {
            return;
        };
        ui.add_space(6.0);
        let conditions = [
            SEASONS[self.season],
            WEATHERS[self.weather],
            &format!("{} ground", GROUNDS[self.ground]),
        ];
        let named = self
            .race
            .and_then(race::find)
            .map(|r| format!("{} | ", r.name));
        let title = format!(
            "{}{} {} | {} {}m, {}, {}",
            named.unwrap_or_default(),
            course.surface(),
            course.class(),
            course.track,
            course.meters,
            course.turn.name(),
            conditions.join(", "),
        );
        ui.label(egui::RichText::new(title).size(18.0).strong());
        let shape = course.shape(&self.layouts);
        if shape.is_none() {
            if self.fetching.is_some() {
                ui.weak("Fetching the corners and slopes...");
            } else if !self.fetch_error.is_empty() {
                let error = format!(
                    "Couldn't fetch the corners and slopes: {}",
                    self.fetch_error
                );
                ui.colored_label(ui.visuals().warn_fg_color, error);
                if ui.button("Try again").clicked() {
                    self.fetched = false;
                    self.fetch_error.clear();
                }
            } else {
                ui.weak("This course isn't in the online data, so only its phases are shown.");
            }
        }
        ui.add_space(8.0);
        map(ui, course, shape.as_ref());
        ui.add_space(12.0);
        self.entrant(ui, course, stable, umas, skills);
    }

    fn entrant(
        &mut self,
        ui: &mut egui::Ui,
        course: &Course,
        stable: &[StableUma],
        umas: &Trainees,
        skills: &Skills,
    ) {
        let name = |u: &StableUma| {
            let who = umas.get(u.trainee);
            let tags = if u.tags.is_empty() {
                String::new()
            } else {
                format!(" ({})", u.tags.join(", "))
            };
            format!(
                "{}{tags}",
                who.map_or_else(
                    || "Unknown".to_owned(),
                    |t| format!("{} {}", t.name, t.title)
                )
            )
        };
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("Entrant");
            let shown = stable
                .iter()
                .find(|u| Some(u.id) == self.entrant)
                .map_or_else(|| "Pick one from your Stable".to_owned(), name);
            egui::ComboBox::from_id_salt("sim_entrant")
                .width(360.0)
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for uma in stable {
                        if ui
                            .pick(&mut self.entrant, Some(uma.id), name(uma))
                            .clicked()
                        {
                            self.style = None;
                        }
                    }
                });
        });
        if stable.is_empty() {
            ui.weak("Your Stable is empty. Add an Uma there first.");
        }
        let Some(uma) = stable.iter().find(|u| Some(u.id) == self.entrant) else {
            return;
        };
        let style = self
            .style
            .unwrap_or_else(|| team::best_style(uma.aptitudes.as_ref()));
        ui.horizontal(|ui| {
            ui.label("Running style");
            egui::ComboBox::from_id_salt("sim_style")
                .width(90.0)
                .selected_text(GROUPS[2].1[style])
                .show_ui(ui, |ui| {
                    for (n, label) in GROUPS[2].1.iter().enumerate() {
                        ui.pick(&mut self.style, Some(n), *label);
                    }
                });
        });
        self.aptitudes(ui, uma, course, style);
        let build = Build {
            track: Some(usize::from(course.dirt)),
            distance: Some(course.distance_group()),
            style: Some(style),
            event: self.race.or_else(|| course.event()),
        };
        self.stats(ui, uma, skills, course.meters, build);
        let build = Build {
            track: Some(usize::from(course.dirt)),
            distance: Some(course.distance_group()),
            style: Some(style),
            event: self.race.or_else(|| course.event()),
        };
        skills_here(ui, uma, skills, build);
    }

    fn aptitudes(&self, ui: &mut egui::Ui, uma: &StableUma, course: &Course, style: usize) {
        ui.add_space(4.0);
        let Some(a) = &uma.aptitudes else {
            ui.weak("No aptitudes yet: send her Umamusume Details screenshot in the Stable.");
            return;
        };
        let wanted = [
            (course.surface(), a.track[usize::from(course.dirt)]),
            (course.class(), a.distance[course.distance_group()]),
            (GROUPS[2].1[style], a.style[style]),
        ];
        ui.horizontal(|ui| {
            ui.label("Aptitudes");
            for (label, value) in wanted {
                let color = if value >= GOOD_GRADE {
                    Color32::from_rgb(90, 200, 100)
                } else {
                    Color32::from_rgb(235, 110, 90)
                };
                let mark = if value >= GOOD_GRADE { "✔" } else { "✘" };
                ui.colored_label(color, format!("{mark} {label} {}", grade(value)));
            }
        });
        if wanted.iter().all(|w| w.1 >= GOOD_GRADE) {
            ui.weak("A or better in all three.");
        } else {
            ui.weak("Below A in at least one: she will run worse than her stats say.");
        }
    }

    fn stats(
        &mut self,
        ui: &mut egui::Ui,
        uma: &StableUma,
        skills: &Skills,
        meters: u32,
        build: Build,
    ) {
        ui.add_space(4.0);
        let before = self.minimums;
        let aim = targets::stats(meters, build.style.unwrap_or(2), 0);
        let effective = eas::effective(uma, skills, build);
        ui.horizontal(|ui| {
            ui.label("Effective average stats, with the minimum you want");
            if ui.button("Use the recommended").clicked() {
                self.minimums = aim;
            }
        });
        ui.horizontal(|ui| {
            for (n, label) in STATS.iter().enumerate() {
                ui.vertical(|ui| {
                    ui.small(*label);
                    let have = effective[n].round() as u16;
                    let need = self.minimums[n];
                    let enough = have >= need;
                    let color = if enough {
                        Color32::from_rgb(90, 200, 100)
                    } else {
                        Color32::from_rgb(235, 110, 90)
                    };
                    ui.colored_label(color, format!("{have} / {}", aim[n]))
                        .on_hover_text(format!(
                            "Shown {}, skills add {:+}",
                            uma.stats[n],
                            have as i32 - i32::from(uma.stats[n])
                        ));
                    ui.add(
                        egui::DragValue::new(&mut self.minimums[n])
                            .range(0..=2000)
                            .prefix("min "),
                    );
                    if !enough {
                        ui.small(format!("short by {}", need - have));
                    }
                });
                ui.add_space(8.0);
            }
        });
        if effective
            .iter()
            .zip(self.minimums)
            .all(|(h, m)| h.round() as u16 >= m)
        {
            ui.weak("She meets every minimum.");
        }
        if self.minimums != before
            && let Err(e) = cards::save(&self.minimums_file, &self.minimums)
        {
            ui.colored_label(ui.visuals().warn_fg_color, format!("Couldn't save: {e:#}"));
        }
    }

    fn choices(&mut self, ui: &mut egui::Ui, courses: &[Course]) {
        let mut tracks: Vec<(u32, &str)> =
            courses.iter().map(|c| (c.track_id, &*c.track)).collect();
        tracks.dedup();
        let track_name = tracks
            .iter()
            .find(|t| t.0 == self.track_id)
            .map_or("", |t| t.1);
        ui.horizontal(|ui| {
            ui.label("Racecourse");
            egui::ComboBox::from_id_salt("sim_track")
                .width(130.0)
                .selected_text(track_name)
                .show_ui(ui, |ui| {
                    for (id, name) in &tracks {
                        ui.pick(&mut self.track_id, *id, *name);
                    }
                });
            ui.label("Surface");
            egui::ComboBox::from_id_salt("sim_surface")
                .width(70.0)
                .selected_text(if self.dirt { "Dirt" } else { "Turf" })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.dirt, false, "Turf");
                    ui.selectable_value(&mut self.dirt, true, "Dirt");
                });
            let here: Vec<&Course> = courses
                .iter()
                .filter(|c| c.track_id == self.track_id && c.dirt == self.dirt)
                .collect();
            // Changing the track or surface may leave nothing selected.
            if !here.iter().any(|c| c.id == self.course)
                && let Some(first) = here.first()
            {
                self.course = first.id;
            }
            let name = |c: &Course| match c.layout_name() {
                Some(layout) => format!("{}m, {layout}", c.meters),
                None => format!("{}m", c.meters),
            };
            let shown = here
                .iter()
                .find(|c| c.id == self.course)
                .map_or_else(String::new, |c| name(c));
            ui.label("Course");
            egui::ComboBox::from_id_salt("sim_course")
                .width(150.0)
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for c in &here {
                        ui.pick(&mut self.course, c.id, name(c));
                    }
                });
            if here.is_empty() {
                ui.weak("No such course in the game.");
            }
        });
        ui.horizontal(|ui| {
            for (label, id, names, value) in [
                ("Season", "sim_season", &SEASONS, &mut self.season),
                ("Weather", "sim_weather", &WEATHERS, &mut self.weather),
                ("Ground", "sim_ground", &GROUNDS, &mut self.ground),
            ] {
                ui.label(label);
                egui::ComboBox::from_id_salt(id)
                    .width(90.0)
                    .selected_text(names[*value])
                    .show_ui(ui, |ui| {
                        for (i, name) in names.iter().enumerate() {
                            ui.pick(value, i, *name);
                        }
                    });
                ui.add_space(6.0);
            }
        });
    }
}

/// Her skills that can work in this race, and those that can't. Unique skills
/// show their level.
fn skills_here(ui: &mut egui::Ui, uma: &StableUma, skills: &Skills, build: Build) {
    let mut works = Vec::new();
    let mut not = Vec::new();
    for &id in &uma.skills {
        match deck::suits(skills, id, build) {
            Suits::No => not.push(id),
            Suits::Yes | Suits::Tailored => works.push(id),
        }
    }
    ui.add_space(4.0);
    ui.strong(format!(
        "{} of her {} skills can activate here",
        works.len(),
        uma.skills.len()
    ));
    if build.event.is_none() {
        ui.weak("Judged by surface, distance and style only: this course's layout isn't entered.");
    }
    let chip = |ui: &mut egui::Ui, id: u32, dim: bool| {
        let skill = skills.get(&id);
        let mut text = skill.map_or("?".to_owned(), |s| s.name.clone());
        if let Some(level) = uma.levels.get(&id) {
            text += &format!(" Lv {level}");
        }
        let text = egui::RichText::new(text);
        let text = if dim { text.weak() } else { text };
        crate::skills::draw_icon(ui, skill);
        let label = ui.label(text);
        if let Some(skill) = skill {
            label.on_hover_text(skill.hover());
        }
    };
    ui.horizontal_wrapped(|ui| {
        for &id in &works {
            chip(ui, id, false);
            ui.add_space(6.0);
        }
    });
    if !not.is_empty() {
        ui.add_space(4.0);
        ui.label(format!("Won't work here ({})", not.len()));
        ui.horizontal_wrapped(|ui| {
            for &id in &not {
                chip(ui, id, true);
                ui.add_space(6.0);
            }
        });
    }
}

/// The phases, which the game fixes by the race's length.
fn phase_edges(meters: u32) -> [u32; 5] {
    [0, meters / 6, meters * 2 / 3, meters * 5 / 6, meters]
}

/// The parts of the course in order: corners, and the straights between.
fn segments(course: &Course, shape: Option<&Layout>) -> Vec<(u32, u32, String)> {
    let Some(shape) = shape else {
        return Vec::new();
    };
    let mut parts = Vec::new();
    let mut at = 0;
    let last = shape.corners.len().saturating_sub(1);
    for (n, &(start, end, number)) in shape.corners.iter().enumerate() {
        if start > at {
            parts.push((at, start, "Straight".to_owned()));
        }
        let name = if n == last {
            "FCor.".to_owned()
        } else {
            format!("{number}C")
        };
        parts.push((start, end, name));
        at = end;
    }
    if at < course.meters {
        parts.push((at, course.meters, "Final Straight".to_owned()));
    }
    parts
}

fn map(ui: &mut egui::Ui, course: &Course, shape: Option<&Layout>) {
    let width = (ui.available_width() - 16.0).max(300.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 250.0), Sense::hover());
    let painter = ui.painter_at(rect.expand(2.0));
    let meters = course.meters;
    let x = |m: u32| rect.left() + rect.width() * m as f32 / meters as f32;
    let strip = |top: f32, height: f32, from: u32, to: u32| {
        Rect::from_min_max(
            pos2(x(from), rect.top() + top),
            pos2(x(to), rect.top() + top + height),
        )
    };
    let label = |at: Pos2, text: &str, size: f32, color: Color32| {
        painter.text(
            at,
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(size),
            color,
        );
    };
    let edge = Stroke::new(1.0, Color32::from_black_alpha(120));

    // Phases.
    let edges = phase_edges(meters);
    for (n, (name, color)) in PHASES.into_iter().enumerate() {
        let part = strip(0.0, 80.0, edges[n], edges[n + 1]);
        painter.rect_filled(part, 0.0, color.gamma_multiply(0.75));
        painter.rect_stroke(part, 0.0, edge, egui::StrokeKind::Inside);
        label(part.center(), name, 15.0, Color32::WHITE);
    }

    // Slopes.
    for (list, color, text, up) in [
        (shape.map(|s| s.uphill.as_slice()), UP, "Uphill ↑", true),
        (
            shape.map(|s| s.downhill.as_slice()),
            DOWN,
            "Downhill ↓",
            false,
        ),
    ] {
        for &(from, to) in list.unwrap_or_default() {
            let top = if up { 84.0 } else { 98.0 };
            let part = strip(top, 12.0, from, to);
            painter.rect_filled(part, 3.0, color);
            let at = pos2(part.center().x, part.center().y + 14.0);
            if part.width() > 50.0 {
                label(at, text, 11.0, color);
            }
        }
    }

    // Corners and straights.
    let parts = segments(course, shape);
    if parts.is_empty() {
        let part = strip(130.0, 44.0, 0, meters);
        painter.rect_filled(part, 4.0, Color32::from_gray(60));
        label(
            part.center(),
            "No corner data for this course",
            14.0,
            Color32::from_gray(190),
        );
    }
    for (n, (from, to, name)) in parts.iter().enumerate() {
        let part = strip(130.0, 44.0, *from, *to);
        let straight = name.contains("Straight");
        let color = match (straight, n % 2) {
            (true, _) => Color32::from_rgb(150, 215, 50),
            (false, 0) => Color32::from_rgb(40, 165, 120),
            _ => Color32::from_rgb(30, 140, 105),
        };
        painter.rect_filled(part, 3.0, color);
        painter.rect_stroke(part, 3.0, edge, egui::StrokeKind::Inside);
        let text = if straight {
            Color32::from_rgb(20, 70, 20)
        } else {
            Color32::WHITE
        };
        label(part.center(), name, 14.0, text);
    }

    // Distances: where each phase and segment begins, then a ruler.
    let mut marks: Vec<u32> = edges[1..4].to_vec();
    marks.extend(parts.iter().skip(1).map(|p| p.0));
    marks.sort_unstable();
    marks.dedup();
    let weak = ui.visuals().weak_text_color();
    let text = ui.visuals().text_color();
    let mut last_label = None::<f32>;
    for m in marks {
        let at = pos2(x(m), rect.top() + 190.0);
        if last_label.is_none_or(|l| at.x - l > 34.0) {
            label(at, &m.to_string(), 12.0, text);
            last_label = Some(at.x);
        }
    }
    let ruler = rect.top() + 215.0;
    painter.line_segment(
        [pos2(rect.left(), ruler), pos2(rect.right(), ruler)],
        Stroke::new(1.0, weak),
    );
    for m in (0..=meters).step_by(100) {
        let tall = m % 500 == 0;
        let room = m + 100 <= meters;
        let len = if tall { 8.0 } else { 4.0 };
        painter.line_segment(
            [pos2(x(m), ruler), pos2(x(m), ruler + len)],
            Stroke::new(1.0, weak),
        );
        if tall && room {
            label(pos2(x(m), ruler + 18.0), &format!("{m}m"), 11.0, weak);
        }
    }

    // What lies under the pointer.
    if let Some(pointer) = response.hover_pos() {
        let m = (((pointer.x - rect.left()) / rect.width()) * meters as f32)
            .clamp(0.0, meters as f32) as u32;
        painter.line_segment(
            [
                pos2(pointer.x, rect.top()),
                pos2(pointer.x, rect.bottom() - 28.0),
            ],
            Stroke::new(1.5, Color32::WHITE),
        );
        let phase = edges[1..4].iter().filter(|&&e| m >= e).count();
        let mut tip = vec![
            format!("{m}m from the start, {} to go", meters - m),
            PHASES[phase].0.to_owned(),
        ];
        if let Some((_, _, name)) = parts.iter().find(|p| m >= p.0 && m < p.1) {
            tip.push(name.clone());
        }
        if let Some(shape) = shape {
            let within = |list: &[(u32, u32)]| list.iter().any(|s| m >= s.0 && m < s.1);
            if within(&shape.uphill) {
                tip.push("Uphill".to_owned());
            }
            if within(&shape.downhill) {
                tip.push("Downhill".to_owned());
            }
        }
        response.on_hover_text(tip.join("\n"));
    }
}
