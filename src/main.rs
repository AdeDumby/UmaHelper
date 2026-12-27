// No console window behind the app on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alarm;
mod app;
mod art;
mod card_list;
mod card_reader;
mod card_tile;
mod cards;
mod cards_page;
mod course;
mod deck;
mod deck_page;
mod deck_review;
mod details_sheet;
mod download;
mod eas;
mod events;
mod filter;
mod layouts;
mod medals;
mod pick;
mod race;
mod races_page;
mod ranks;
mod reader;
mod scroll;
mod settings;
mod simulator_page;
mod skill_score;
mod skills;
mod spark_reader;
mod sparks;
mod stable;
mod stable_page;
mod store;
mod targets;
mod team;
mod team_page;
mod templates;
mod textures;
mod timer;
mod trainees;
mod uma_reader;
mod umas_page;
mod upcoming;
mod upgrades;

use anyhow::Context;

fn main() -> anyhow::Result<()> {
    let dirs =
        directories::ProjectDirs::from("", "", "UmaHelper").context("no user data folder found")?;
    let app = app::App::new(dirs.data_dir());
    eframe::run_native(
        "UmaHelper",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_inner_size([1280.0, 800.0])
                .with_min_inner_size([960.0, 600.0]),
            ..Default::default()
        },
        Box::new(|creation| {
            textures::install_fonts(&creation.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("can't open the window: {e}"))
}
