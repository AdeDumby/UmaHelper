//! The pictures in `assets/textures`, built into the program.

use std::collections::HashMap;

use eframe::egui;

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
    NavCards => "nav_cards.png",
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
