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
    /// A potential or level-up material, by the game's item id.
    Item(u32),
    /// A skill's picture, by the game's `icon_id`.
    Skill(u32),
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
            .chain(ITEM_ICONS.iter().map(|i| Self::Item(i.0)))
    }

    /// Where the wiki keeps the file.
    fn path(self) -> &'static str {
        match self {
            Self::Rank(_) | Self::Skill(_) => "",
            Self::Item(id) => ITEM_ICONS.iter().find(|i| i.0 == id).map_or("", |i| i.1),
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

    /// Whether the wiki has the icon at all.
    pub fn exists(self) -> bool {
        !matches!(self, Self::Item(id) if !ITEM_ICONS.iter().any(|i| i.0 == id))
    }

    pub fn url(self) -> String {
        match self {
            // The stat letters, with their "+", are only on GameTora.
            Self::Rank(n) => {
                format!("https://media.gametora.com/umamusume/ui/rank/simple/{n:02}.png")
            }
            Self::Skill(id) => format!("https://media.gametora.com/umamusume/skills/icon/{id}.png"),
            _ => format!("https://umamusu.wiki/w/images/{}", self.path()),
        }
    }

    pub fn file_name(self) -> String {
        match self {
            Self::Rank(n) => format!("stat_rank_{n:02}.png"),
            Self::Skill(id) => format!("skill_icon_{id}.png"),
            _ => self.path()["0/00/".len()..].to_owned(),
        }
    }
}

/// Item ids (the game's, plus 10001 monies and 10002 support points) and where
/// the wiki keeps each icon. Three sashes have none on the wiki.
const ITEM_ICONS: &[(u32, &str)] = &[
    (1, "b/bd/ShortShoes_GameIcon.png"),
    (4, "8/8e/MileShoes.png"),
    (7, "8/8a/MediumShoes_GameIcon.png"),
    (10, "2/29/LongShoes_GameIcon.png"),
    (13, "d/d1/DirtShoes_GameIcon.png"),
    (44, "1/1f/DreamGlitter_icon.png"),
    (69, "5/51/FebStakes_garland.png"),
    (70, "2/2e/Takamatsunomiya_garland.png"),
    (71, "3/3d/OsakaHai_garland.png"),
    (72, "e/ec/OkaSho_garland.png"),
    (73, "6/6e/SatsukiSho_garland.png"),
    (74, "f/f1/TennoShoSpring_garland.png"),
    (75, "b/b1/NHKMC_garland.png"),
    (76, "5/52/VictoriaMile_garland.png"),
    (77, "d/d3/Oaks_garland.png"),
    (78, "b/b9/JapanDerby_garland.png"),
    (79, "f/fa/YasudaKinen_garland.png"),
    (80, "c/cc/TakarazukaKinen_garland.png"),
    (81, "1/12/SprintersStakes_garland.png"),
    (82, "f/f4/ShuukaSho_garland.png"),
    (83, "6/6f/KikkaSho_garland.png"),
    (84, "b/b4/TennoShoAutumn_garland.png"),
    (85, "5/51/MileCS_garland.png"),
    (86, "0/02/QECup_garland.png"),
    (87, "f/f8/JapanCup_garland.png"),
    (88, "f/f0/ChampionsCup_garland.png"),
    (90, "f/f1/AsahiHaiFS_garland.png"),
    (92, "9/97/HopefulStakes_garland.png"),
    (101, "6/69/JapanDirtDerby_garland.png"),
    (102, "e/ef/JBCSprint_garland.png"),
    (103, "8/83/JBCClassic_garland.png"),
    (104, "8/85/LadiesClassic_garland.png"),
    (105, "e/ed/TeioSho_garland.png"),
    (106, "5/5d/TokyoDaishoten_garland.png"),
    (175, "f/fd/KawasakiKinen_garland.png"),
    (176, "2/20/ZenNippon_GameIcon.png"),
    (177, "1/1c/KashiwaKinen_garland.png"),
    (10001, "4/42/Money_GameIcon.png"),
    (10002, "1/1b/SupportPoints_GameIcon.png"),
];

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
        self.textures
            .get(&icon)
            .cloned()
            .or_else(|| icon.load(ctx, &dir))
            .inspect(|t| {
                self.textures.insert(icon, t.clone());
            })
    }
}

impl Icon {
    /// Reads the downloaded picture, if it is there.
    pub fn load(self, ctx: &egui::Context, dir: &std::path::Path) -> Option<egui::TextureHandle> {
        let icon = self;
        let image = image::open(dir.join(icon.file_name())).ok()?.into_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        // Smaller levels keep the shrunk picture clean.
        let options = egui::TextureOptions {
            mipmap_mode: Some(egui::TextureFilter::Linear),
            ..egui::TextureOptions::LINEAR
        };
        Some(ctx.load_texture(icon.file_name(), pixels, options))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_its_own_file() {
        let names: std::collections::HashSet<String> = Icon::all().map(Icon::file_name).collect();
        assert_eq!(names.len(), 18 + 98 + ITEM_ICONS.len());
        assert!(
            names
                .iter()
                .all(|n| n.ends_with(".png") && !n.contains('/'))
        );
    }
}
