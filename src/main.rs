// No console window behind the app on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cards;
mod cards_page;
mod filter;
mod reader;
mod roster;
mod scroll;
mod store;
mod templates;

use anyhow::Context;

fn main() -> anyhow::Result<()> {
    let dirs =
        directories::ProjectDirs::from("", "", "UmaHelper").context("no user data folder found")?;
    let app = app::App::new(dirs.data_dir());
    eframe::run_native(
        "UmaHelper",
        eframe::NativeOptions::default(),
        Box::new(|_| Ok(Box::new(app))),
    )
    .map_err(|e| anyhow::anyhow!("can't open the window: {e}"))
}
