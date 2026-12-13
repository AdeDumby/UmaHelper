//! The window: import a screenshot, say what it shows, save it.

use anyhow::{Context, Result};
use eframe::egui;
use image::RgbaImage;

use crate::store::{ScreenKind, Store};

pub struct App {
    store: Result<Store>,
    pending: Option<(RgbaImage, egui::TextureHandle)>,
    kind: ScreenKind,
    status: String,
}

impl App {
    pub fn new(store: Result<Store>) -> Self {
        Self {
            store,
            pending: None,
            kind: ScreenKind::UmaList,
            status: String::new(),
        }
    }

    fn show(&mut self, ctx: &egui::Context, loaded: Result<RgbaImage>) {
        match loaded {
            Ok(shot) => {
                let size = [shot.width() as usize, shot.height() as usize];
                let pixels = egui::ColorImage::from_rgba_unmultiplied(size, shot.as_raw());
                let texture = ctx.load_texture("pending", pixels, Default::default());
                self.pending = Some((shot, texture));
                self.status.clear();
            }
            Err(e) => self.status = format!("Couldn't load the screenshot: {e:#}"),
        }
    }

    fn take_input(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()));
        if let Some(path) = dropped {
            let loaded = image::open(&path)
                .map(|i| i.into_rgba8())
                .with_context(|| format!("{}", path.display()));
            self.show(ctx, loaded);
        }
        // egui swallows the Ctrl+V press to paste text, so watch for the release.
        let pasted = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(e, egui::Event::Key { key: egui::Key::V, pressed: false, modifiers, .. }
                    if modifiers.command)
            })
        });
        if pasted {
            self.show(ctx, clipboard_image());
        }
    }
}

fn clipboard_image() -> Result<RgbaImage> {
    let data = arboard::Clipboard::new()?
        .get_image()
        .context("there is no image on the clipboard")?;
    RgbaImage::from_raw(
        data.width as u32,
        data.height as u32,
        data.bytes.into_owned(),
    )
    .context("the clipboard image is incomplete")
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.take_input(&ctx);

        egui::Panel::left("history").show(ui, |ui| {
            ui.heading("Saved");
            if let Ok(store) = &self.store {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (n, entry) in store.entries.iter().enumerate().rev() {
                        ui.label(format!("{}. {}", n + 1, entry.kind.label()));
                    }
                });
            }
        });

        egui::CentralPanel::default().show(ui, |ui| {
            let store = match &mut self.store {
                Ok(store) => store,
                Err(e) => {
                    ui.label(format!("Couldn't open your log: {e:#}"));
                    return;
                }
            };
            ui.label("Drop a screenshot here, or press Ctrl+V.");
            if !self.status.is_empty() {
                ui.label(&self.status);
            }
            let Some((shot, texture)) = &self.pending else {
                return;
            };
            let (mut save, mut discard) = (false, false);
            ui.horizontal(|ui| {
                egui::ComboBox::from_label("Screen type")
                    .selected_text(self.kind.label())
                    .show_ui(ui, |ui| {
                        for kind in ScreenKind::ALL {
                            ui.selectable_value(&mut self.kind, kind, kind.label());
                        }
                    });
                save = ui.button("Save").clicked();
                discard = ui.button("Discard").clicked();
            });
            ui.add(egui::Image::new(texture).shrink_to_fit());

            if save {
                match store.add(self.kind, shot) {
                    Ok(()) => {
                        self.status = "Saved.".into();
                        self.pending = None;
                    }
                    Err(e) => self.status = format!("Couldn't save: {e:#}"),
                }
            } else if discard {
                self.pending = None;
            }
        });
    }
}
