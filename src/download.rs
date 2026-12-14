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

/// Progress of a download: a message, and whether it has finished.
type Progress = (String, bool);

pub struct Downloads {
    folder: PathBuf,
    missing: Vec<Wanted>,
    total: usize,
    looked: Option<Instant>,
    running: Option<mpsc::Receiver<Progress>>,
    pub status: String,
}

impl Downloads {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            missing: Vec::new(),
            total: 0,
            looked: None,
            running: None,
            status: String::new(),
        }
    }

    /// Call before drawing. Looks at the disk about once a second.
    pub fn refresh(&mut self, wanted: impl FnOnce() -> Vec<Wanted>) {
        if let Some(receive) = &self.running {
            while let Ok((message, done)) = receive.try_recv() {
                self.status = message;
                if done {
                    self.running = None;
                    self.looked = None;
                    break;
                }
            }
        }
        if self
            .looked
            .is_none_or(|t| t.elapsed() > Duration::from_secs(1))
        {
            let mut all = wanted();
            self.total = all.len();
            all.retain(|(_, file)| !file.exists());
            self.missing = all;
            self.looked = Some(Instant::now());
        }
    }

    /// Call after an import, which changes what is wanted.
    pub fn look_again(&mut self) {
        self.looked = None;
    }

    /// The buttons shared by the pages. Returns true to import from the game.
    pub fn toolbar(&mut self, ui: &mut egui::Ui) -> bool {
        let mut import = false;
        ui.horizontal(|ui| {
            import = ui.button("Import from the game").clicked();
            if self.running.is_some() {
                ui.spinner();
            } else if !self.missing.is_empty() {
                let label = format!("Download {} pictures", self.missing.len());
                if ui
                    .button(label)
                    .on_hover_text("from umamusu.wiki")
                    .clicked()
                {
                    self.start(ui.ctx().clone());
                }
            }
            if ui.button("Open picture folder").clicked()
                && let Err(e) = open_folder(&self.folder)
            {
                self.status = format!("{e:#}");
            }
            let saved = self.total - self.missing.len();
            ui.weak(format!("{saved} of {} pictures saved", self.total));
        });
        ui.label(&self.status);
        import
    }

    fn start(&mut self, ctx: egui::Context) {
        let missing = self.missing.clone();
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
                let _ = send.send((format!("Downloading {} of {total}", n + 1), false));
                ctx.request_repaint();
                thread::sleep(Duration::from_millis(500));
            }
            let message = if failed == 0 {
                format!("Downloaded {total} pictures.")
            } else {
                format!("{failed} pictures failed, the last with: {last_error}")
            };
            let _ = send.send((message, true));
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
