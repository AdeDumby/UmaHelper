//! Fetches the game's pictures and card events from umamusu.wiki into the data
//! folder. A picture that is already on disk is never asked for again; events are
//! fetched again after a new import. They stay on this PC.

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

use crate::{cards::save, events};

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
    events_missing: bool,
    /// Whether the unasked downloads have run since the app started.
    asked_unprompted: bool,
    /// Set when a download ends, until the app has seen it.
    finished: bool,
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
            events_missing: false,
            finished: false,
            asked_unprompted: false,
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
                        self.finished = true;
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
            // Older than the card list means the game has had an update since.
            let written = |name| {
                let file = self.folder.join(name);
                fs::metadata(file).and_then(|m| m.modified()).ok()
            };
            let events = written("events.json");
            self.events_missing =
                written("cards.json").is_some_and(|cards| events.is_none_or(|e| e < cards));
            self.looked = Some(Instant::now());
        }
    }

    /// Call after an import, which changes what is wanted.
    pub fn look_again(&mut self) {
        self.looked = None;
    }

    /// True if there are pictures to fetch, or some are being fetched.
    pub fn is_needed(&self) -> bool {
        self.running.is_some() || !self.missing.is_empty() || self.events_missing
    }

    /// True once after each download.
    pub fn take_finished(&mut self) -> bool {
        std::mem::take(&mut self.finished)
    }

    /// The pages look broken without the badges and letters, or without what
    /// event choices give, and both are only a few requests: fetch them without
    /// being asked, once each time the app starts.
    pub fn fetch_unprompted(&mut self, ctx: &egui::Context) {
        if self.asked_unprompted || self.running.is_some() {
            return;
        }
        let art: Vec<Wanted> = self
            .missing
            .iter()
            .filter(|(url, _)| url.contains("/w/images/") || url.contains("/skills/icon/"))
            .cloned()
            .collect();
        let events = self.events_file();
        if !art.is_empty() || events.is_some() {
            self.asked_unprompted = true;
            self.start(ctx.clone(), art, events);
        }
    }

    /// Where to put the events, if they need fetching.
    fn events_file(&self) -> Option<PathBuf> {
        self.events_missing.then(|| self.folder.join("events.json"))
    }

    /// Why there are no events yet, for the page that shows them.
    pub fn events_state(&self) -> String {
        if self.running.is_some() {
            "Downloading the choices...".into()
        } else if self.error.is_empty() {
            "Choices aren't downloaded yet: see Settings.".into()
        } else {
            self.error.clone()
        }
    }

    /// The download button, or how far along the download is.
    pub fn controls(&mut self, ui: &mut egui::Ui) {
        if self.running.is_some() {
            ui.add(egui::ProgressBar::new(self.done).desired_width(240.0));
        } else if ui
            .add_enabled(
                !self.missing.is_empty() || self.events_missing,
                egui::Button::new("Download pictures and events"),
            )
            .on_hover_text("from umamusu.wiki")
            .clicked()
        {
            let events = self.events_missing.then(|| self.folder.join("events.json"));
            self.start(ui.ctx().clone(), self.missing.clone(), events);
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

    fn start(&mut self, ctx: egui::Context, missing: Vec<Wanted>, events: Option<PathBuf>) {
        self.done = 0.0;
        self.error.clear();
        let (send, receive) = mpsc::channel();
        self.running = Some(receive);
        thread::spawn(move || {
            let total = missing.len();
            let (mut failed, mut in_a_row) = (0, 0);
            let mut last_error = String::new();
            let events_error = events.and_then(|file| fetch_events(&file).err());
            for (n, (url, file)) in missing.into_iter().enumerate() {
                match fetch(&url, &file) {
                    Ok(()) => in_a_row = 0,
                    // Not every outfit has standing art, nor every rank a letter: note it, so it isn't asked for again.
                    Err(e)
                        if url.contains("chara_stand")
                            && format!("{e:#}").contains("http status: 4") =>
                    {
                        let _ = std::fs::write(&file, b"");
                    }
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
                let _ = send.send(Progress::At((n + 1) as f32 / total.max(1) as f32));
                ctx.request_repaint();
                thread::sleep(Duration::from_millis(500));
            }
            let error = if let Some(e) = events_error {
                format!("The card events didn't download: {e:#}")
            } else if failed == 0 {
                String::new()
            } else {
                format!("Some pictures didn't download: {last_error}")
            };
            let _ = send.send(Progress::Done(error));
            ctx.request_repaint();
        });
    }
}

const BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0 Safari/537.36";
const AGENT: &str = "UmaHelper (github.com/AdeDumby/UmaHelper)";

fn fetch_events(to: &Path) -> Result<()> {
    let events = events::fetch(|query| {
        let mut response = ureq::get("https://umamusu.wiki/w/api.php")
            .header("User-Agent", AGENT)
            .query_pairs(query.iter().copied())
            .call()?;
        Ok(response.body_mut().read_to_vec()?)
    })?;
    save(to, &events)
}

fn fetch(url: &str, to: &Path) -> Result<()> {
    let mut response = match ureq::get(url).header("User-Agent", AGENT).call() {
        Ok(response) => response,
        // Some picture hosts only serve what looks like a browser.
        Err(_) => ureq::get(url)
            .header("User-Agent", BROWSER)
            .header("Referer", "https://gametora.com/")
            .header("Accept", "image/png,image/*;q=0.8")
            .call()?,
    };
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
