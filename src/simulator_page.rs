//! The "Race Simulator" page. For now: pick a course and its conditions and
//! see the race laid out as a map, with its phases, slopes and corners.

use std::path::Path;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, pos2, vec2};

use crate::{
    cards,
    course::{self, Course},
};

const SEASONS: [&str; 4] = ["Spring", "Summer", "Autumn", "Winter"];
const WEATHERS: [&str; 4] = ["Sunny", "Cloudy", "Rainy", "Snowy"];
const GROUNDS: [&str; 4] = ["Firm", "Good", "Yielding", "Soft"];
const PHASES: [(&str, Color32); 4] = [
    ("Early-Race", Color32::from_rgb(60, 130, 230)),
    ("Mid-Race", Color32::from_rgb(70, 200, 90)),
    ("Late-Race", Color32::from_rgb(240, 150, 40)),
    ("Last Spurt", Color32::from_rgb(235, 80, 100)),
];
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
}

impl Default for SimulatorPage {
    fn default() -> Self {
        Self {
            courses: None,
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
    pub fn show(&mut self, ui: &mut egui::Ui, dir: &Path) {
        let courses = self.courses.get_or_insert_with(|| load(dir)).clone();
        ui.heading("Race simulator");
        let courses = match courses {
            Ok(courses) => courses,
            Err(e) => {
                ui.colored_label(ui.visuals().warn_fg_color, e);
                return;
            }
        };
        self.choices(ui, &courses);
        let Some(course) = courses.iter().find(|c| c.id == self.course) else {
            return;
        };
        ui.add_space(6.0);
        let conditions = [
            SEASONS[self.season],
            WEATHERS[self.weather],
            &format!("{} ground", GROUNDS[self.ground]),
        ];
        let title = format!(
            "{} {} | {} {}m, {}, {}",
            course.surface(),
            course.class(),
            course.track,
            course.meters,
            course.turn.name(),
            conditions.join(", "),
        );
        ui.label(egui::RichText::new(title).size(18.0).strong());
        if course.shape().is_none() {
            let note = "Corners and slopes of this course haven't been entered yet, \
                        so only its phases are shown.";
            ui.weak(note);
        }
        ui.add_space(8.0);
        map(ui, course);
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
                        ui.selectable_value(&mut self.track_id, *id, *name);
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
                        ui.selectable_value(&mut self.course, c.id, name(c));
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
                            ui.selectable_value(value, i, *name);
                        }
                    });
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
fn segments(course: &Course) -> Vec<(u32, u32, String)> {
    let Some(shape) = course.shape() else {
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

fn map(ui: &mut egui::Ui, course: &Course) {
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
    let shape = course.shape();
    for (list, color, text, up) in [
        (shape.map(|s| s.uphill), UP, "Uphill ↑", true),
        (shape.map(|s| s.downhill), DOWN, "Downhill ↓", false),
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
    let parts = segments(course);
    if parts.is_empty() {
        let part = strip(130.0, 44.0, 0, meters);
        painter.rect_filled(part, 4.0, Color32::from_gray(60));
        label(
            part.center(),
            "Corners not entered",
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
            if within(shape.uphill) {
                tip.push("Uphill".to_owned());
            }
            if within(shape.downhill) {
                tip.push("Downhill".to_owned());
            }
        }
        response.on_hover_text(tip.join("\n"));
    }
}
