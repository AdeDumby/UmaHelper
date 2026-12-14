//! Fetches the game's pictures from umamusu.wiki into the data folder, once
//! each: a picture that is already on disk is never asked for again. They belong
//! to Cygames, so they stay on this PC.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use eframe::egui;

/// A picture the app wants: where it is and where to keep it.
pub type Wanted = (String, PathBuf);

enum Progress {
    /// How much is done, from 0 to 1.
    At(f32),
    /// Finished, with what went wrong if anything did.
    Done(String),
}

pub struct Downloads {
    folder: PathBuf,
    missing: Vec<Wanted>,
    looked: Option<Instant>,
    running: Option<mpsc::Receiver<Progress>>,
    done: f32,
    error: String,
}

impl Downloads {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            missing: Vec::new(),
            looked: None,
            running: None,
            done: 0.0,
            error: String::new(),
        }
    }

    /// Call before drawing. Looks at the disk about once a second.
    pub fn refresh(&mut self, wanted: impl FnOnce() -> Vec<Wanted>) {
        if let Some(receive) = &self.running {
            while let Ok(progress) = receive.try_recv() {
                match progress {
                    Progress::At(done) => self.done = done,
                    Progress::Done(error) => {
                        self.error = error;
                        self.running = None;
                        self.looked = None;
                        break;
                    }
                }
            }
        }
        if self
            .looked
            .is_none_or(|t| t.elapsed() > Duration::from_secs(1))
        {
            let mut all = wanted();
            all.retain(|(_, file)| !file.exists());
            self.missing = all;
            self.looked = Some(Instant::now());
        }
    }

    /// Call after an import, which changes what is wanted.
    pub fn look_again(&mut self) {
        self.looked = None;
    }

    /// True if there are pictures to fetch, or some are being fetched.
    pub fn is_needed(&self) -> bool {
        self.running.is_some() || !self.missing.is_empty()
    }

    /// The download button, or how far along the download is.
    pub fn controls(&mut self, ui: &mut egui::Ui) {
        if self.running.is_some() {
            ui.add(egui::ProgressBar::new(self.done).desired_width(240.0));
        } else if ui
            .add_enabled(
                !self.missing.is_empty(),
                egui::Button::new("Download pictures"),
            )
            .on_hover_text("from umamusu.wiki")
            .clicked()
        {
            self.start(ui.ctx().clone());
        }
        if !self.error.is_empty() {
            ui.label(&self.error);
        }
    }

    pub fn open_folder(&mut self) {
        if let Err(e) = open_folder(&self.folder) {
            self.error = format!("{e:#}");
        }
    }

    fn start(&mut self, ctx: egui::Context) {
        let missing = self.missing.clone();
        self.done = 0.0;
        self.error.clear();
        let (send, receive) = mpsc::channel();
        self.running = Some(receive);
        thread::spawn(move || {
            let total = missing.len();
            let (mut failed, mut in_a_row) = (0, 0);
            let mut last_error = String::new();
            for (n, (url, file)) in missing.into_iter().enumerate() {
                match fetch(&url, &file) {
                    Ok(()) => in_a_row = 0,
                    Err(e) => {
                        failed += 1;
                        in_a_row += 1;
                        last_error = format!("{e:#}");
                    }
                }
                // The wiki is run by fans: give up early, and never hurry.
                if in_a_row >= 5 {
                    break;
                }
                let _ = send.send(Progress::At((n + 1) as f32 / total as f32));
                ctx.request_repaint();
                thread::sleep(Duration::from_millis(500));
            }
            let error = if failed == 0 {
                String::new()
            } else {
                format!("Some pictures didn't download: {last_error}")
            };
            let _ = send.send(Progress::Done(error));
            ctx.request_repaint();
        });
    }
}

fn fetch(url: &str, to: &Path) -> Result<()> {
    let mut response = ureq::get(url)
        .header("User-Agent", "UmaHelper (github.com/AdeDumby/UmaHelper)")
        .call()?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(5_000_000)
        .read_to_vec()?;
    // Don't keep an error page as if it were a picture.
    image::load_from_memory(&bytes).context("that is not a picture")?;
    let tmp = to.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, to)?;
    Ok(())
}

fn open_folder(folder: &Path) -> Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    Command::new(program)
        .arg(folder)
        .spawn()
        .with_context(|| format!("can't open {}", folder.display()))?;
    Ok(())
}
