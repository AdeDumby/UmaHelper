//! The pictures in `assets/textures` and the font in `assets/fonts`, built into
//! the program.

use std::{collections::HashMap, sync::Arc};

use eframe::egui;

/// The rounded lettering used where the game uses its own.
pub fn game_font() -> egui::FontFamily {
    egui::FontFamily::Name("game".into())
}

/// Call once, before anything is drawn.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let bytes = include_bytes!("../assets/fonts/MPLUSRounded1c-ExtraBold-latin.ttf");
    let data = Arc::new(egui::FontData::from_static(bytes));
    fonts.font_data.insert("rounded".into(), data);
    // egui's own fonts follow, for letters this one doesn't have.
    let mut family = vec!["rounded".to_owned()];
    family.extend(fonts.families[&egui::FontFamily::Proportional].clone());
    fonts.families.insert(game_font(), family);
    ctx.set_fonts(fonts);
}

macro_rules! textures {
    ($($name:ident => $file:literal),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Texture {
            $($name),*
        }

        impl Texture {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$name),*];

            fn bytes(self) -> &'static [u8] {
                match self {
                    $(Self::$name => include_bytes!(concat!("../assets/textures/", $file))),*
                }
            }
        }
    };
}

textures! {
    LimitBreakFull => "lb_full.png",
    LimitBreakEmpty => "lb_empty.png",
    NavImport => "nav_import.png",
    NavUmas => "nav_umas.png",
    NavStable => "nav_stable.png",
    NavCards => "nav_cards.png",
    NavDeck => "nav_deck.png",
    NavTeam => "nav_team.png",
    NavSimulator => "nav_simulator.png",
    NavSettings => "nav_settings.png",
    NavTimer => "nav_timer.png",
    StarFull => "star_full.png",
    StarEmpty => "star_empty.png",
}

#[derive(Default)]
pub struct Textures {
    loaded: HashMap<Texture, egui::TextureHandle>,
}

impl Textures {
    pub fn get(&mut self, ctx: &egui::Context, which: Texture) -> egui::TextureHandle {
        self.loaded
            .entry(which)
            .or_insert_with(|| {
                // Checked by a test, so this can't fail in a built program.
                let image = image::load_from_memory(which.bytes())
                    .expect("a bundled picture is broken")
                    .into_rgba8();
                let size = [image.width() as usize, image.height() as usize];
                let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                let name = format!("{which:?}");
                ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR)
            })
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_picture_opens() {
        for &texture in Texture::ALL {
            assert!(
                image::load_from_memory(texture.bytes()).is_ok(),
                "{texture:?}"
            );
        }
    }
}
