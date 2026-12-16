//! The game's rarity badges, type icons and grade letters, downloaded from umamusu.wiki to
//! this PC like the card pictures. They belong to Cygames, so they are not
//! part of the program.

use std::{collections::HashMap, path::PathBuf};

use eframe::egui;

use crate::cards::Kind;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Rarity(u8),
    Type(Kind),
    /// An aptitude letter, from 1 (G) to 8 (S).
    Grade(u8),
    /// A stat's rank, 0 (G) to 97 (US9), as `ranks::StatRank` numbers them.
    Rank(u8),
}

impl Icon {
    pub fn all() -> impl Iterator<Item = Self> {
        let rarities = [1, 2, 3].map(Self::Rarity);
        let grades = [1, 2, 3, 4, 5, 6, 7, 8].map(Self::Grade);
        rarities
            .into_iter()
            .chain(Kind::ALL.map(Self::Type))
            .chain(grades)
            .chain((0..=97).map(Self::Rank))
    }

    /// Where the wiki keeps the file.
    fn path(self) -> &'static str {
        match self {
            Self::Rank(_) => "",
            Self::Rarity(3) => "7/7a/Support_Rarity_SSR_Badge.png",
            Self::Rarity(2) => "8/87/Support_Rarity_SR_Badge.png",
            Self::Rarity(_) => "a/a2/Support_Rarity_R_Badge.png",
            Self::Type(Kind::Speed) => "0/00/Support_Type_Speed.png",
            Self::Type(Kind::Stamina) => "7/74/Support_Type_Stamina.png",
            Self::Type(Kind::Power) => "3/32/Support_Type_Power.png",
            Self::Type(Kind::Guts) => "9/93/Support_Type_Guts.png",
            Self::Type(Kind::Wit) => "9/9a/Support_Type_Wit.png",
            Self::Type(Kind::Pal) => "e/e4/Support_Type_Pal.png",
            Self::Type(Kind::Group) => "8/83/Support_Type_Group.png",
            Self::Grade(1) => "d/db/Rank_G.png",
            Self::Grade(2) => "d/d0/Rank_F.png",
            Self::Grade(3) => "a/ad/Rank_E.png",
            Self::Grade(4) => "9/93/Rank_D.png",
            Self::Grade(5) => "5/56/Rank_C.png",
            Self::Grade(6) => "d/df/Rank_B.png",
            Self::Grade(7) => "4/49/Rank_A.png",
            Self::Grade(_) => "7/7e/Rank_S.png",
        }
    }

    pub fn url(self) -> String {
        match self {
            // The stat letters, with their "+", are only on GameTora.
            Self::Rank(n) => {
                format!("https://media.gametora.com/umamusume/ui/rank/simple/{n:02}.png")
            }
            _ => format!("https://umamusu.wiki/w/images/{}", self.path()),
        }
    }

    pub fn file_name(self) -> String {
        match self {
            Self::Rank(n) => format!("stat_rank_{n:02}.png"),
            _ => self.path()["0/00/".len()..].to_owned(),
        }
    }
}

#[derive(Default)]
pub struct Art {
    textures: HashMap<Icon, egui::TextureHandle>,
}

impl Art {
    /// `None` until the icon has been downloaded.
    pub fn get(
        &mut self,
        ctx: &egui::Context,
        dir: PathBuf,
        icon: Icon,
    ) -> Option<egui::TextureHandle> {
        if let Some(texture) = self.textures.get(&icon) {
            return Some(texture.clone());
        }
        let image = image::open(dir.join(icon.file_name())).ok()?.into_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        // Smaller levels keep the shrunk picture clean.
        let options = egui::TextureOptions {
            mipmap_mode: Some(egui::TextureFilter::Linear),
            ..egui::TextureOptions::LINEAR
        };
        let texture = ctx.load_texture(icon.file_name(), pixels, options);
        self.textures.insert(icon, texture.clone());
        Some(texture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_its_own_file() {
        let names: std::collections::HashSet<String> = Icon::all().map(Icon::file_name).collect();
        assert_eq!(names.len(), 18 + 98);
        assert!(
            names
                .iter()
                .all(|n| n.ends_with(".png") && !n.contains('/'))
        );
    }
}
