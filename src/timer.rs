//! The countdown for an independent training, on a button in the sidebar.

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::{
    alarm, cards,
    textures::{Texture, Textures},
};

pub const TRAINING: Duration = Duration::from_secs(50 * 60);
/// How long a second click has to confirm stopping.
const CONFIRM: Duration = Duration::from_secs(3);

/// What is saved, so that closing the program doesn't lose the countdown.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// When the training ends, in seconds since 1970.
    ends: Option<u64>,
}

#[derive(Debug, PartialEq)]
enum State {
    Idle,
    /// With this many seconds to go.
    Running(u64),
    Done,
}

fn state(ends: Option<u64>, now: u64) -> State {
    match ends {
        None => State::Idle,
        Some(ends) if ends > now => State::Running(ends - now),
        Some(_) => State::Done,
    }
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

fn set_alarm(tag: &str, seconds: u64) -> anyhow::Result<()> {
    alarm::set(
        tag,
        UNIX_EPOCH + Duration::from_secs(now() + seconds),
        "Training finished",
        "Your independent training is done.",
    )
}

/// Rings in a few seconds, to check that Windows lets it.
pub fn test_alarm() -> anyhow::Result<()> {
    set_alarm("test", 10)
}

#[derive(Default)]
pub struct Timer {
    file: PathBuf,
    saved: Saved,
    /// When "stop" was first clicked.
    stopping: Option<std::time::Instant>,
    error: Option<String>,
}

impl Timer {
    pub fn new(dir: &Path) -> Self {
        let file = dir.join("timer.json");
        Self {
            saved: cards::load(&file).unwrap_or_default(),
            file,
            ..Self::default()
        }
    }

    fn click(&mut self) {
        self.error = None;
        match state(self.saved.ends, now()) {
            State::Idle => {
                self.saved.ends = Some(now() + TRAINING.as_secs());
                if let Err(e) = set_alarm("training", TRAINING.as_secs()) {
                    self.error = Some(format!("The countdown runs, but won't ring: {e:#}"));
                }
            }
            State::Running(_) if self.stopping.is_none() => {
                self.stopping = Some(std::time::Instant::now());
                return;
            }
            State::Running(_) => {
                self.saved.ends = None;
                if let Err(e) = alarm::cancel("training") {
                    self.error = Some(format!("The alarm may still ring: {e:#}"));
                }
            }
            State::Done => self.saved.ends = None,
        }
        self.stopping = None;
        if let Err(e) = cards::save(&self.file, &self.saved) {
            self.error = Some(format!("Couldn't save the countdown: {e:#}"));
        }
    }

    /// The button and the words under it, laid out from the bottom up.
    pub fn show(&mut self, ui: &mut egui::Ui, textures: &mut Textures) {
        if self.stopping.is_some_and(|at| at.elapsed() > CONFIRM) {
            self.stopping = None;
        }
        let state = state(self.saved.ends, now());
        let (label, hint) = match state {
            State::Idle => ("Train".to_owned(), "Start a 50 minute training"),
            State::Running(_) if self.stopping.is_some() => {
                ("Stop?".to_owned(), "Click again to stop")
            }
            State::Running(left) => (format!("{}:{:02}", left / 60, left % 60), "Stop"),
            State::Done => ("Done!".to_owned(), "Click to clear"),
        };
        if state == State::Done {
            ui.colored_label(ui.visuals().warn_fg_color, label);
        } else {
            ui.small(label);
        }
        let texture = textures.get(ui.ctx(), Texture::NavTimer);
        let image = egui::Image::new(&texture)
            .fit_to_exact_size([32.0, 32.0].into())
            .tint(ui.visuals().text_color());
        let button = egui::Button::image(image)
            .selected(matches!(state, State::Running(_)))
            .min_size([56.0, 48.0].into());
        if ui.add(button).on_hover_text(hint).clicked() {
            self.click();
        }
        if matches!(state, State::Running(_)) {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        if let Some(error) = self.error.clone() {
            egui::Window::new("Timer")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    ui.label(error);
                    if ui.button("OK").clicked() {
                        self.error = None;
                    }
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_down_then_stays_done() {
        assert_eq!(state(None, 100), State::Idle);
        assert_eq!(state(Some(160), 100), State::Running(60));
        assert_eq!(state(Some(100), 100), State::Done);
        assert_eq!(state(Some(100), 5000), State::Done);
    }
}
