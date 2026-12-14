//! Reads the Uma list by image matching.
//!
//! All distances are in pixels of a 2560x1440 game image. A screenshot is
//! cropped to the game (black bars removed) and scaled to that height first.
//! Each tile is found by its row of five stars; everything else is measured
//! from there.

use image::{GrayImage, RgbImage, RgbaImage, buffer::ConvertBuffer, imageops};

use crate::templates::{DIGIT_HEIGHT, DIGIT_WIDTH, DIGITS, LVL, LVL_HEIGHT, LVL_WIDTH};

const HEIGHT: u32 = 1440;
const COLUMN_PITCH: i32 = 151;
const COLUMNS: i32 = 5;
/// The word "Lvl" above the stars, relative to the middle of the tile and the
/// middle of the stars. It pins a tile down to the pixel.
const LVL_AT: (i32, i32) = (20, -29);
/// Where the digit is, from the top left of "Lvl".
const DIGIT_AT: (i32, i32) = (28, 2);
/// Star centres, relative to the middle of the tile.
const STARS: [i32; 5] = [-43, -21, 0, 21, 42];

/// Size of the portrait thumbnail kept shown while checking a screenshot.
pub const PORTRAIT_WIDTH: u32 = 50;
pub const PORTRAIT_HEIGHT: u32 = 42;

#[derive(Clone, Debug)]
pub struct Tile {
    pub stars: u8,
    /// `None` if no digit matched well enough.
    pub potential: Option<u8>,
    /// Grayed-out tiles are Umas you don't have.
    pub owned: bool,
    pub portrait: RgbImage,
    /// Gray, half size: where the face is, with a little room around it.
    pub face: GrayImage,
}

/// Returns the tiles that are fully visible, top to bottom, left to right.
/// A screenshot that isn't an Uma list gives an empty or very short list.
pub fn read_uma_list(shot: &RgbaImage) -> Vec<Tile> {
    let Some(image) = normalise(shot) else {
        return Vec::new();
    };
    let found = star_rows(&image);
    let Some(first) = first_column(&found) else {
        return Vec::new();
    };

    let mut anchors: Vec<(i32, i32)> = Vec::new();
    for &(x, y) in &found {
        let column = (x - first + COLUMN_PITCH / 2).div_euclid(COLUMN_PITCH);
        let exact = first + column * COLUMN_PITCH;
        if (0..COLUMNS).contains(&column)
            && (x - exact).abs() <= 16
            && let Some((ax, ay)) = lvl_anchor(&image, exact, y)
            && !anchors
                .iter()
                .any(|&(bx, by)| (bx - ax).abs() < 60 && (by - ay).abs() < 60)
        {
            anchors.push((ax, ay));
        }
    }
    anchors.sort_by_key(|&(x, y)| (y / 60, x));
    anchors
        .into_iter()
        .filter_map(|(x, y)| tile(&image, x, y))
        .collect()
}

/// Removes black bars and scales the game to the reference height.
pub fn normalise(shot: &RgbaImage) -> Option<RgbImage> {
    let lit = |x: u32, y: u32| shot.get_pixel(x, y).0[..3].iter().any(|&c| c > 40);
    let row = |y: &u32| (0..shot.width()).step_by(7).any(|x| lit(x, *y));
    let column = |x: &u32| (0..shot.height()).step_by(7).any(|y| lit(*x, y));
    let top = (0..shot.height()).find(row)?;
    let bottom = (0..shot.height()).rfind(row)?;
    let left = (0..shot.width()).find(column)?;
    let right = (0..shot.width()).rfind(column)?;

    let (width, height) = (right - left + 1, bottom - top + 1);
    if height < 400 {
        return None;
    }
    let cropped: RgbImage = imageops::crop_imm(shot, left, top, width, height)
        .to_image()
        .convert();
    if height == HEIGHT {
        return Some(cropped);
    }
    let scaled = (u64::from(width) * u64::from(HEIGHT) / u64::from(height)) as u32;
    Some(imageops::resize(
        &cropped,
        scaled,
        HEIGHT,
        imageops::FilterType::CatmullRom,
    ))
}

fn pixel(image: &RgbImage, x: i32, y: i32) -> [i32; 3] {
    let x = x.clamp(0, image.width() as i32 - 1) as u32;
    let y = y.clamp(0, image.height() as i32 - 1) as u32;
    image.get_pixel(x, y).0.map(i32::from)
}

/// A filled star, either bright (owned) or dimmed (not owned).
fn is_gold([r, g, b]: [i32; 3]) -> bool {
    r > 120 && g > 95 && r - b > 85
}

fn is_empty_star([r, g, b]: [i32; 3]) -> bool {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    max - min < 32 && max > 105 && max < 243
}

/// How many stars are filled, if a row of five stars is centred here.
fn stars_at(image: &RgbImage, x: i32, y: i32) -> Option<u8> {
    let mut filled = 0;
    for (n, dx) in STARS.into_iter().enumerate() {
        let samples = [-4, 0, 4].map(|dy| pixel(image, x + dx, y + dy));
        if samples.iter().filter(|&&p| is_gold(p)).count() >= 2 {
            // Filled stars come first, without holes.
            if filled != n as u8 {
                return None;
            }
            filled += 1;
        } else if samples.iter().filter(|&&p| is_empty_star(p)).count() < 2 {
            return None;
        }
    }
    (filled > 0).then_some(filled)
}

/// The notches under and between the stars must differ from the stars.
fn has_notches(image: &RgbImage, x: i32, y: i32) -> bool {
    let differs = |dx: i32| {
        let notch = pixel(image, x + dx, y + 15);
        let star = pixel(image, x + dx - 10, y);
        is_gold(notch) != is_gold(star) || (!is_gold(notch) && !is_empty_star(notch))
    };
    [-32, -11, 10, 31]
        .into_iter()
        .filter(|&dx| differs(dx))
        .count()
        >= 3
}

/// Centres of everything shaped like a row of stars.
fn star_rows(image: &RgbImage) -> Vec<(i32, i32)> {
    let (width, height) = (image.width() as i32, image.height() as i32);
    let columns = (width / 2) as usize;
    let mut hit = vec![false; columns * (height / 2) as usize];
    for y in 0..height / 2 {
        for x in 0..width / 2 {
            let (px, py) = (x * 2, y * 2);
            hit[y as usize * columns + x as usize] =
                stars_at(image, px, py).is_some() && has_notches(image, px, py);
        }
    }

    // Group neighbouring hits and keep the groups the size of a star row.
    let mut rows = Vec::new();
    for start in 0..hit.len() {
        if !hit[start] {
            continue;
        }
        hit[start] = false;
        let mut stack = vec![start];
        let mut points = Vec::new();
        while let Some(i) = stack.pop() {
            let (x, y) = ((i % columns) as i32, (i / columns) as i32);
            points.push((x * 2, y * 2));
            for ny in y - 2..=y + 2 {
                for nx in x - 2..=x + 2 {
                    if nx < 0 || ny < 0 || nx >= columns as i32 || ny >= height / 2 {
                        continue;
                    }
                    let n = ny as usize * columns + nx as usize;
                    if hit[n] {
                        hit[n] = false;
                        stack.push(n);
                    }
                }
            }
        }
        let xs = points.iter().map(|p| p.0);
        let ys = points.iter().map(|p| p.1);
        let spread_x = xs.clone().max().unwrap() - xs.clone().min().unwrap();
        let spread_y = ys.clone().max().unwrap() - ys.clone().min().unwrap();
        if points.len() >= 30 && spread_x <= 60 && (10..=28).contains(&spread_y) {
            let n = points.len() as i32;
            rows.push((xs.sum::<i32>() / n, ys.sum::<i32>() / n));
        }
    }
    rows
}

/// The x position of the leftmost column that explains the most star rows.
fn first_column(found: &[(i32, i32)]) -> Option<i32> {
    let fits = |first: i32| {
        found
            .iter()
            .filter(|&&(x, _)| (0..COLUMNS).any(|c| (x - first - c * COLUMN_PITCH).abs() <= 3))
            .count()
    };
    found
        .iter()
        .flat_map(|&(x, _)| (0..COLUMNS).map(move |c| x - c * COLUMN_PITCH))
        .max_by_key(|&first| (fits(first), first))
}

/// The darkest colour channel of each pixel in a box, row by row.
fn darkest(image: &RgbImage, left: i32, top: i32, width: u32, height: u32) -> Vec<u8> {
    (0..height as i32)
        .flat_map(|row| (0..width as i32).map(move |col| (col, row)))
        .map(|(col, row)| {
            let [r, g, b] = pixel(image, left + col, top + row);
            r.min(g).min(b) as u8
        })
        .collect()
}

/// The exact middle of the tile and of its stars, found from the "Lvl" near a
/// rough star row.
fn lvl_anchor(image: &RgbImage, x: i32, y: i32) -> Option<(i32, i32)> {
    let mut best = (0.0, 0, 0);
    for dy in -14..=10 {
        for dx in -6..=6 {
            let (left, top) = (x + LVL_AT.0 + dx, y + LVL_AT.1 + dy);
            let window = darkest(image, left, top, LVL_WIDTH, LVL_HEIGHT);
            let score = similarity(window.iter().copied(), LVL.iter().copied());
            if score > best.0 {
                best = (score, x + dx, y + dy);
            }
        }
    }
    (best.0 > 0.6).then_some((best.1, best.2))
}

fn tile(image: &RgbImage, x: i32, y: i32) -> Option<Tile> {
    // Skip tiles cut off by the top of the image or by the list's edge.
    if y < 150 || x - 60 < 0 || x + 70 >= image.width() as i32 {
        return None;
    }
    let stars = [0, -2, 2, -4, 4]
        .into_iter()
        .filter_map(|dy| stars_at(image, x, y + dy))
        .max()?;
    let first_star = pixel(image, x + STARS[0], y);
    let portrait = imageops::crop_imm(image, (x - 50) as u32, (y - 128) as u32, 100, 84);
    let face = imageops::crop_imm(image, (x - 51).max(0) as u32, (y - 133) as u32, 100, 76);
    let face: GrayImage = face.to_image().convert();
    Some(Tile {
        face: imageops::resize(&face, 50, 38, imageops::FilterType::Triangle),
        stars,
        potential: potential(image, x, y),
        owned: first_star[0] > 205,
        portrait: imageops::resize(
            &portrait.to_image(),
            PORTRAIT_WIDTH,
            PORTRAIT_HEIGHT,
            imageops::FilterType::Triangle,
        ),
    })
}

/// How alike two equally long pixel runs are, ignoring brightness and contrast:
/// 1.0 is identical.
pub fn similarity(a: impl Iterator<Item = u8> + Clone, b: impl Iterator<Item = u8> + Clone) -> f32 {
    let mean = |v: &mut dyn Iterator<Item = u8>| {
        let (sum, n) = v.fold((0u32, 0u32), |(s, n), x| (s + u32::from(x), n + 1));
        sum as f32 / n.max(1) as f32
    };
    let (mean_a, mean_b) = (mean(&mut a.clone()), mean(&mut b.clone()));
    let (mut both, mut only_a, mut only_b) = (0.0, 0.0, 0.0);
    for (x, y) in a.zip(b) {
        let (x, y) = (f32::from(x) - mean_a, f32::from(y) - mean_b);
        both += x * y;
        only_a += x * x;
        only_b += y * y;
    }
    if only_a == 0.0 || only_b == 0.0 {
        0.0
    } else {
        both / (only_a * only_b).sqrt()
    }
}

fn potential(image: &RgbImage, x: i32, y: i32) -> Option<u8> {
    let mut best = (0.0, 0);
    for dy in -2..=2 {
        for dx in -2..=2 {
            let left = x + LVL_AT.0 + DIGIT_AT.0 + dx;
            let window = darkest(
                image,
                left,
                y + LVL_AT.1 + DIGIT_AT.1 + dy,
                DIGIT_WIDTH,
                DIGIT_HEIGHT,
            );
            for (digit, template) in (1u8..).zip(&DIGITS) {
                let score = similarity(window.iter().copied(), template.iter().copied());
                if score > best.0 {
                    best = (score, digit);
                }
            }
        }
    }
    (best.0 > 0.4).then_some(best.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_image_has_no_tiles() {
        let shot = RgbaImage::from_pixel(1280, 800, image::Rgba([200, 180, 90, 255]));
        assert!(read_uma_list(&shot).is_empty());
    }

    /// Prints what is read from real screenshots. They aren't in the repository:
    /// `UMAHELPER_SHOTS=a.jpg,b.jpg cargo test --release -- --ignored --nocapture`
    #[test]
    #[ignore = "needs local screenshots"]
    fn print_real_screenshots() {
        let paths = std::env::var("UMAHELPER_SHOTS").unwrap();
        for path in paths.split(',') {
            let shot = image::open(path).unwrap().into_rgba8();
            let start = std::time::Instant::now();
            let tiles = read_uma_list(&shot);
            println!("{path}: {} tiles in {:?}", tiles.len(), start.elapsed());
            for row in tiles.chunks(5) {
                let text: Vec<_> = row
                    .iter()
                    .map(|t| {
                        let have = if t.owned { "" } else { " missing" };
                        format!("{}* P{}{have}", t.stars, t.potential.unwrap_or(0))
                    })
                    .collect();
                println!("  {}", text.join(" | "));
            }
        }
    }

    /// Reads the screenshots again at a smaller size, as from another window:
    /// each tile must be recognised as itself and as no other.
    /// Every tile of real screenshots must be recognised, and as the same Uma
    /// at other screen sizes. The portraits are Cygames' and not in the
    /// repository: they are the ones the app downloads.
    #[test]
    #[ignore = "needs local screenshots, portraits and the game's database"]
    fn real_screenshots_are_recognised() {
        let paths = std::env::var("UMAHELPER_SHOTS").unwrap();
        let portraits = std::env::var("UMAHELPER_PORTRAITS").unwrap();
        let database = std::env::var("UMAHELPER_MDB").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut umas = crate::trainees::Trainees::open(dir.path()).unwrap();
        umas.import(std::path::Path::new(&database)).unwrap();
        for trainee in &umas.all {
            let file = std::path::Path::new(&portraits).join(format!("{}.png", trainee.id));
            if file.exists() {
                std::fs::copy(file, umas.picture(trainee.id)).unwrap();
            }
        }
        let matcher = umas.matcher();
        for path in paths.split(',') {
            let shot = image::open(path).unwrap().into_rgba8();
            let ids: Vec<_> = read_uma_list(&shot)
                .iter()
                .map(|t| matcher.find(&t.face))
                .collect();
            println!("{path}: {ids:?}");
            assert!(ids.iter().all(Option::is_some), "not all recognised");
            for (w, h) in [(1920, 1200), (1680, 1050), (1440, 900), (1280, 800)] {
                let small = imageops::resize(&shot, w, h, imageops::FilterType::Triangle);
                let again: Vec<_> = read_uma_list(&small)
                    .iter()
                    .map(|t| matcher.find(&t.face))
                    .collect();
                assert_eq!(again, ids, "{path} at {w}x{h}");
            }
        }
    }
}
