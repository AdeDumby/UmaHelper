//! Reads the Support Card List by image matching.
//!
//! Distances are in pixels of the game image scaled to 1440 high, as for the
//! Uma list. Each tile is found by the "Lvl" on its bottom strip; everything
//! else is measured from there.

use image::{GrayImage, RgbImage, RgbaImage, imageops};

use crate::{
    reader::{normalise, similarity},
    templates::{
        CARD_DIGIT_HEIGHT, CARD_DIGIT_WIDTH, CARD_DIGITS, CARD_LVL, CARD_LVL_HEIGHT, CARD_LVL_WIDTH,
    },
};

const TILE_WIDTH: u32 = 135;
const TILE_HEIGHT: u32 = 181;
/// "Lvl" starts this far right of the tile's left edge, for two digits and for
/// one: the text is set against the right edge.
const LVL_LEFT: [u32; 2] = [70, 83];
/// "Lvl" starts this far below the tile's top.
const LVL_TOP: u32 = 156;
/// The part of a tile's picture that is compared, clear of the badges and the
/// bottom strip. Left, top, width, height.
const ART: (u32, u32, u32, u32) = (10, 39, 114, 102);
/// Room around it to slide the known picture into place.
const SLIDE: u32 = 4;
/// Digits cut from a real screenshot; the others are only drawn to look alike.
const SEEN_DIGITS: [u8; 5] = [0, 1, 3, 4, 5];

#[derive(Clone, Debug)]
pub struct CardTile {
    pub limit_break: u8,
    /// `None` if the number couldn't be made out.
    pub level: Option<u8>,
    /// False if the player should look at the level.
    pub sure: bool,
    /// Gray, half size: the picture, with a little room around it.
    pub art: GrayImage,
    pub thumbnail: RgbImage,
}

/// The tiles that are fully visible, top to bottom, left to right. Anything that
/// isn't a card list gives an empty or very short list.
pub fn read_card_list(shot: &RgbaImage) -> Vec<CardTile> {
    let Some(image) = normalise(shot) else {
        return Vec::new();
    };
    let blue = GrayImage::from_fn(image.width(), image.height(), |x, y| {
        image::Luma([image.get_pixel(x, y).0[2]])
    });
    let mut found = labels(&blue);
    found.sort_by_key(|&(x, y)| (y / 60, x));
    found
        .into_iter()
        .filter_map(|(x, y)| tile(&image, &blue, x, y))
        .collect()
}

/// A template with its mean taken out, for comparing many places quickly.
struct Pattern {
    width: u32,
    height: u32,
    values: Vec<f32>,
    norm: f32,
}

impl Pattern {
    fn new(image: &GrayImage) -> Self {
        let n = image.as_raw().len() as f32;
        let mean = image.as_raw().iter().map(|&v| f32::from(v)).sum::<f32>() / n;
        let values: Vec<_> = image
            .as_raw()
            .iter()
            .map(|&v| f32::from(v) - mean)
            .collect();
        let norm = values.iter().map(|v| v * v).sum::<f32>().sqrt();
        Self {
            width: image.width(),
            height: image.height(),
            values,
            norm,
        }
    }

    /// Normalised cross-correlation with the part of `image` at x, y.
    fn at(&self, image: &GrayImage, x: u32, y: u32) -> f32 {
        let stride = image.width() as usize;
        let pixels = image.as_raw();
        // Summed as whole numbers: rounding would make nonsense of flat areas.
        let (mut dot, mut sum, mut squares) = (0.0, 0u64, 0u64);
        for row in 0..self.height as usize {
            let start = (y as usize + row) * stride + x as usize;
            let line = &pixels[start..start + self.width as usize];
            let pattern = &self.values[row * self.width as usize..];
            for (&pixel, &value) in line.iter().zip(pattern) {
                dot += f32::from(pixel) * value;
                sum += u64::from(pixel);
                squares += u64::from(pixel) * u64::from(pixel);
            }
        }
        let n = self.values.len() as u64;
        let variance = (squares * n - sum * sum) as f32 / n as f32;
        // Lettering on the strip varies far more than this.
        if variance < n as f32 * 100.0 || self.norm == 0.0 {
            0.0
        } else {
            dot / (variance.sqrt() * self.norm)
        }
    }
}

/// Where each "Lvl" is: looked for at half size first, then placed exactly.
fn labels(blue: &GrayImage) -> Vec<(u32, u32)> {
    let full = GrayImage::from_raw(CARD_LVL_WIDTH, CARD_LVL_HEIGHT, CARD_LVL.to_vec())
        .expect("the template has the size it says");
    let half = |i: &GrayImage| {
        imageops::resize(
            i,
            i.width() / 2,
            i.height() / 2,
            imageops::FilterType::Triangle,
        )
    };
    let (small, coarse) = (half(blue), Pattern::new(&half(&full)));
    let exact = Pattern::new(&full);
    if small.width() <= coarse.width || small.height() <= coarse.height {
        return Vec::new();
    }

    let mut candidates = Vec::new();
    for y in 0..small.height() - coarse.height {
        for x in 0..small.width() - coarse.width {
            if coarse.at(&small, x, y) > 0.55 {
                candidates.push((x * 2, y * 2));
            }
        }
    }

    let mut scored = Vec::new();
    for (cx, cy) in candidates {
        for y in cy.saturating_sub(1)..=cy + 1 {
            for x in cx.saturating_sub(1)..=cx + 1 {
                if x + exact.width <= blue.width() && y + exact.height <= blue.height() {
                    let score = exact.at(blue, x, y);
                    // A row half hidden behind the list's bottom bar scores lower.
                    if score > 0.85 {
                        scored.push((score, x, y));
                    }
                }
            }
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut found: Vec<(u32, u32)> = Vec::new();
    for (_, x, y) in scored {
        if !found
            .iter()
            .any(|&(a, b)| a.abs_diff(x) < 60 && b.abs_diff(y) < 40)
        {
            found.push((x, y));
        }
    }
    found
}

/// The digit glyphs right of a "Lvl", each as ink bounds: left, top, width,
/// height.
fn glyphs(image: &RgbImage, x: u32, y: u32) -> Vec<(u32, u32, u32, u32)> {
    // Brown: dark in blue and redder than green, which the frame beside it,
    // lime or cyan, is not.
    let dark = |px: u32, py: u32| {
        px < image.width() && py < image.height() && {
            let [r, g, b] = image.get_pixel(px, py).0;
            b < 150 && r > g
        }
    };
    let rows = y.saturating_sub(1)..y + CARD_LVL_HEIGHT + 1;
    let mut glyphs: Vec<(u32, u32, u32, u32)> = Vec::new();
    let mut start = None;
    for px in x + CARD_LVL_WIDTH..=x + 66 {
        let inked = px < x + 66 && rows.clone().any(|py| dark(px, py));
        match (inked, start) {
            (true, None) => start = Some(px),
            (false, Some(from)) => {
                start = None;
                let inked_row = |py: &u32| (from..px).any(|cx| dark(cx, *py));
                let (Some(top), Some(bottom)) = (
                    rows.clone().find(inked_row),
                    rows.clone().rev().find(inked_row),
                ) else {
                    continue;
                };
                let (width, height) = (px - from, bottom - top + 1);
                // The frame's edge is further off than a second digit.
                let apart = glyphs.last().is_some_and(|g| from - (g.0 + g.2) > 4);
                if width >= 3 && height >= 9 && !apart {
                    glyphs.push((from, top, width, height));
                }
            }
            _ => {}
        }
    }
    glyphs.truncate(2);
    glyphs
}

/// The number in those glyphs, and whether to trust it.
fn number(blue: &GrayImage, glyphs: &[(u32, u32, u32, u32)]) -> (Option<u8>, bool) {
    let mut value = 0;
    let mut sure = true;
    for &(x, y, width, height) in glyphs {
        let ink = imageops::crop_imm(blue, x, y, width, height).to_image();
        let wide = ((width * CARD_DIGIT_HEIGHT + height / 2) / height).clamp(1, CARD_DIGIT_WIDTH);
        let sized = imageops::resize(
            &ink,
            wide,
            CARD_DIGIT_HEIGHT,
            imageops::FilterType::Triangle,
        );
        let mut cell = GrayImage::from_pixel(CARD_DIGIT_WIDTH, CARD_DIGIT_HEIGHT, [255].into());
        imageops::replace(
            &mut cell,
            &sized,
            i64::from((CARD_DIGIT_WIDTH - wide) / 2),
            0,
        );
        let best = (0u8..)
            .zip(&CARD_DIGITS)
            .map(|(digit, t)| (similarity(cell.iter().copied(), t.iter().copied()), digit))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match best {
            Some((score, digit)) if score > 0.55 => {
                value = value * 10 + digit;
                sure &= score > 0.75 && SEEN_DIGITS.contains(&digit);
            }
            _ => return (None, false),
        }
    }
    if (1..=50).contains(&value) {
        (Some(value), sure)
    } else {
        (None, false)
    }
}

fn tile(image: &RgbImage, blue: &GrayImage, x: u32, y: u32) -> Option<CardTile> {
    let digits = glyphs(image, x, y);
    let left = x.checked_sub(*LVL_LEFT.get(2usize.checked_sub(digits.len())?)?)?;
    let top = y.checked_sub(LVL_TOP)?;
    if left < SLIDE || left + TILE_WIDTH > image.width() || top + TILE_HEIGHT > image.height() {
        return None;
    }
    let (level, sure) = number(blue, &digits);

    // Filled diamonds are cyan, and come first.
    let cyan = |n: u8| {
        let centre = left + 11 + (f32::from(n) * 16.1).round() as u32;
        let mut difference = 0;
        for py in y + 5..y + 12 {
            for px in centre - 3..centre + 4 {
                let [r, _, b] = image.get_pixel(px, py).0;
                difference += i32::from(b) - i32::from(r);
            }
        }
        difference / 49 > 60
    };
    let limit_break = (0..4).take_while(|&n| cyan(n)).count() as u8;

    let art = imageops::crop_imm(
        image,
        left + ART.0 - SLIDE,
        top + ART.1 - SLIDE,
        ART.2 + 2 * SLIDE,
        ART.3 + 2 * SLIDE,
    );
    let art: GrayImage = image::buffer::ConvertBuffer::convert(&art.to_image());
    let whole = imageops::crop_imm(image, left, top, TILE_WIDTH, TILE_HEIGHT).to_image();
    Some(CardTile {
        limit_break,
        level,
        sure,
        art: imageops::resize(
            &art,
            (ART.2 + 2 * SLIDE) / 2,
            (ART.3 + 2 * SLIDE) / 2,
            imageops::FilterType::Triangle,
        ),
        thumbnail: imageops::thumbnail(&whole, TILE_WIDTH / 3, TILE_HEIGHT / 3),
    })
}

/// The same part of a downloaded picture, at the same half size.
pub fn art_of(picture: &RgbaImage) -> GrayImage {
    // Where the card sits inside the wiki's 360 by 480 picture.
    let body = imageops::crop_imm(picture, 10, 5, 341, 462).to_image();
    let gray: GrayImage = image::buffer::ConvertBuffer::convert(&body);
    let mut sized = imageops::resize(
        &gray,
        TILE_WIDTH,
        TILE_HEIGHT,
        imageops::FilterType::Triangle,
    );
    let part = imageops::crop(&mut sized, ART.0, ART.1, ART.2, ART.3).to_image();
    imageops::resize(&part, ART.2 / 2, ART.3 / 2, imageops::FilterType::Triangle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_areas_match_nothing() {
        let pattern = Pattern::new(&GrayImage::from_fn(27, 18, |x, y| [(x * y) as u8].into()));
        let white = GrayImage::from_pixel(40, 30, [253].into());
        assert_eq!(pattern.at(&white, 3, 3), 0.0);
    }

    #[test]
    fn a_plain_image_has_no_tiles() {
        let shot = RgbaImage::from_pixel(1280, 800, image::Rgba([200, 180, 90, 255]));
        assert!(read_card_list(&shot).is_empty());
    }

    /// The card list screenshot and the card pictures are Cygames' and not in
    /// the repository; the pictures are the ones the app downloads.
    #[test]
    #[ignore = "needs a local screenshot, pictures and the game's database"]
    fn a_real_screenshot_is_read() {
        let path = std::env::var("UMAHELPER_CARD_SHOT").unwrap();
        let pictures = std::env::var("UMAHELPER_CARDS").unwrap();
        let database = std::env::var("UMAHELPER_MDB").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut cards = crate::cards::Cards::open(dir.path()).unwrap();
        cards.import(std::path::Path::new(&database)).unwrap();
        for card in &cards.all {
            let file = std::path::Path::new(&pictures).join(format!("{}-card.png", card.id));
            if file.exists() {
                std::fs::copy(file, cards.picture(card.id)).unwrap();
            }
        }
        let matcher = cards.matcher();
        let shot = image::open(path).unwrap().into_rgba8();
        let expected = [
            (30001, 0, 30),
            (30081, 1, 1),
            (30105, 1, 1),
            (30127, 0, 1),
            (30076, 2, 40),
            (30003, 1, 35),
            (30024, 3, 40),
            (30057, 3, 45),
            (30022, 2, 40),
            (30007, 1, 35),
            (30044, 1, 35),
            (30090, 0, 30),
            (30009, 1, 35),
            (30010, 0, 30),
            (30066, 4, 50),
            (30023, 1, 35),
            (30011, 0, 30),
            (30012, 0, 30),
            (30033, 1, 35),
            (30039, 0, 1),
        ];
        for (width, height) in [
            (2560, 1600),
            (1920, 1200),
            (1680, 1050),
            (1440, 900),
            (1280, 800),
        ] {
            let sized = imageops::resize(&shot, width, height, imageops::FilterType::Triangle);
            let start = std::time::Instant::now();
            let read: Vec<_> = read_card_list(&sized)
                .iter()
                .map(|t| {
                    let id = matcher.find(&t.art).unwrap_or(0);
                    (id, t.limit_break, t.level.unwrap_or(0))
                })
                .collect();
            println!("{width}x{height} in {:?}: {read:?}", start.elapsed());
            assert_eq!(read, expected, "at {width}x{height}");
        }
    }
}
