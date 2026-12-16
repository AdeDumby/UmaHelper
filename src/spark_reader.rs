//! Reads the Inspiration tab of the details screen: each spark is a coloured
//! box with a name and up to three gold stars under it.
//!
//! The stars are found first, being the easiest thing to find; each box is
//! then read around them. The colour of a box tells its kind.

use image::{GrayImage, Luma, Rgba, RgbaImage, imageops};

use crate::{
    skills::Skills,
    sparks::{APTITUDES, Block, Kind, STATS, Spark},
    uma_reader::{Panel, Reading, Tesseract, distance, simple},
};

/// The list's top and bottom, as in the skill tab.
const LIST_Y: (f32, f32) = (630.0, 1212.0);
/// Where stars can be: anything further left is the parent's portrait.
const STAR_X: (f32, f32) = (250.0, 700.0);
/// The two columns of boxes: where the name starts and ends, and where to
/// look at the box's colour.
const COLUMNS: [(f32, f32, f32); 2] = [(189.0, 445.0, 437.0), (500.0, 757.0, 748.0)];
/// Distance from a box's stars up to the middle of its name.
const NAME_ABOVE: f32 = 23.0;
/// Rows of boxes are this far apart.
const ROW: f32 = 66.0;
/// A heading ("Sparks") is a green bar this wide.
const HEADING: f32 = 500.0;

struct Found {
    column: usize,
    y: f32,
    stars: u8,
}

fn is_gold(p: Rgba<u8>) -> bool {
    p[0] > 225 && p[1] > 170 && p[2] < 110
}

/// Whether the shot is the Inspiration tab; if so, the sparks go in `reading`.
/// The Skills tab has no stars in these places.
pub fn read(
    shot: &RgbaImage,
    panel: &Panel,
    skills: &Skills,
    tesseract: &Tesseract,
    reading: &mut Reading,
) -> bool {
    let found = find_boxes(shot, panel);
    let boxes: Vec<(&Found, Kind)> = found.iter().map(|f| (f, kind_at(shot, panel, f))).collect();
    if found.len() < 2 || boxes.iter().all(|(_, kind)| *kind == Kind::White) {
        return false;
    }
    let heading = has_heading(shot, panel);
    let mut sparks = Vec::new();
    for (f, kind) in boxes {
        let text = name_at(shot, panel, f, kind, tesseract);
        if simple(&text).len() < 3 {
            continue;
        }
        let (name, skill) = canonical(&text, kind, skills);
        sparks.push((
            (f.y / (8.0 * panel.scale)).round(),
            f.column,
            Spark {
                kind,
                name,
                stars: f.stars,
                skill,
            },
        ));
    }
    sparks.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    // A gap bigger than a row between boxes is the start of another block.
    let mut blocks: Vec<Block> = Vec::new();
    let mut last = f32::MIN;
    for (y, _, spark) in sparks {
        if blocks.is_empty() || (y - last) * 8.0 > ROW * 1.3 {
            blocks.push(Block {
                own: heading && blocks.is_empty(),
                sparks: Vec::new(),
            });
        }
        last = y;
        if let Some(block) = blocks.last_mut() {
            block.sparks.push(spark);
        }
    }
    reading.blocks = blocks;
    true
}

/// The star blobs, grouped into boxes.
fn find_boxes(shot: &RgbaImage, panel: &Panel) -> Vec<Found> {
    let (x, y, w, h) = panel.rect(STAR_X.0, LIST_Y.0, STAR_X.1, LIST_Y.1);
    let (x1, y1) = ((x + w).min(shot.width()), (y + h).min(shot.height()));
    if x >= x1 || y >= y1 {
        return Vec::new();
    }
    let (w, h) = ((x1 - x) as usize, (y1 - y) as usize);
    let gold: Vec<bool> = (0..w * h)
        .map(|i| is_gold(*shot.get_pixel(x + (i % w) as u32, y + (i / w) as u32)))
        .collect();
    let mut seen = vec![false; w * h];
    let size = 18.0 * panel.scale;
    let mut stars: Vec<(f32, f32)> = Vec::new();
    for start in 0..w * h {
        if !gold[start] || seen[start] {
            continue;
        }
        let (mut stack, mut cells) = (vec![start], Vec::new());
        seen[start] = true;
        while let Some(i) = stack.pop() {
            cells.push(i);
            let (cx, cy) = (i % w, i / w);
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let (nx, ny) = (cx as i32 + dx, cy as i32 + dy);
                if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                    continue;
                }
                let n = ny as usize * w + nx as usize;
                if gold[n] && !seen[n] {
                    seen[n] = true;
                    stack.push(n);
                }
            }
        }
        let xs = cells.iter().map(|i| i % w);
        let ys = cells.iter().map(|i| i / w);
        let (bw, bh) = (
            xs.clone().max().unwrap_or(0) - xs.clone().min().unwrap_or(0) + 1,
            ys.clone().max().unwrap_or(0) - ys.clone().min().unwrap_or(0) + 1,
        );
        if (bw as f32) < size * 0.7
            || (bw as f32) > size * 1.3
            || (bh as f32) < size * 0.7
            || (bh as f32) > size * 1.3
        {
            continue;
        }
        let cx = xs.sum::<usize>() as f32 / cells.len() as f32 + x as f32;
        let cy = ys.sum::<usize>() as f32 / cells.len() as f32 + y as f32;
        stars.push((cx, cy));
    }
    let middle = panel.left + 450.0 * panel.scale;
    let mut boxes: Vec<Found> = Vec::new();
    for (sx, sy) in stars {
        let column = usize::from(sx > middle);
        match boxes
            .iter_mut()
            .find(|b| b.column == column && (b.y - sy).abs() < 8.0 * panel.scale)
        {
            Some(b) => b.stars += 1,
            None => boxes.push(Found {
                column,
                y: sy,
                stars: 1,
            }),
        }
    }
    for b in &mut boxes {
        b.stars = b.stars.min(3);
    }
    boxes
}

/// Whether the green "Sparks" heading is in view, which means the first block
/// is the Uma's own.
fn has_heading(shot: &RgbaImage, panel: &Panel) -> bool {
    let (x, y, w, h) = panel.rect(80.0, LIST_Y.0, 780.0, LIST_Y.1);
    let (x1, y1) = ((x + w).min(shot.width()), (y + h).min(shot.height()));
    let need = (HEADING * panel.scale) as usize;
    (y..y1).step_by(2).any(|row| {
        (x..x1)
            .filter(|&col| {
                let [r, g, b, _] = shot.get_pixel(col, row).0;
                g > 180 && r < 190 && b < 60
            })
            .count()
            >= need
    })
}

fn kind_at(shot: &RgbaImage, panel: &Panel, f: &Found) -> Kind {
    let (x, y, ..) = panel.rect(COLUMNS[f.column].2, 0.0, COLUMNS[f.column].2 + 1.0, 1.0);
    let py = (f.y - NAME_ABOVE * panel.scale).max(0.0) as u32;
    let [r, g, b, _] = shot
        .get_pixel(x.min(shot.width() - 1), py.min(shot.height() - 1))
        .0;
    let _ = y;
    let (r, g, b) = (
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max <= 0.0 || (max - min) / max < 0.25 {
        return Kind::White;
    }
    let d = max - min;
    let mut hue = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    if hue < 0.0 {
        hue += 360.0;
    }
    match hue {
        170.0..230.0 => Kind::Blue,
        70.0..150.0 => Kind::Green,
        h if !(20.0..=300.0).contains(&h) => Kind::Pink,
        _ => Kind::White,
    }
}

fn name_at(
    shot: &RgbaImage,
    panel: &Panel,
    f: &Found,
    kind: Kind,
    tesseract: &Tesseract,
) -> String {
    let (left, right, _) = COLUMNS[f.column];
    let top = f.y - panel.scale * (NAME_ABOVE + 14.0) - panel.top;
    let (x, y, w, h) = panel.rect(left, top / panel.scale, right, top / panel.scale + 28.0);
    let (x1, y1) = ((x + w).min(shot.width()), (y + h).min(shot.height()));
    if x >= x1 || y >= y1 {
        return String::new();
    }
    let crop = imageops::crop_imm(shot, x, y, x1 - x, y1 - y).to_image();
    // White on the coloured boxes, dark brown on the white ones.
    let mask = GrayImage::from_fn(crop.width(), crop.height(), |cx, cy| {
        let [r, g, b, _] = crop.get_pixel(cx, cy).0;
        let ink = if kind == Kind::White {
            r < 150 && g < 120 && b < 110
        } else {
            r.min(g).min(b) > 225
        };
        Luma([if ink { 0 } else { 255 }])
    });
    let factor = 3.0 / panel.scale;
    let big = imageops::resize(
        &mask,
        (mask.width() as f32 * factor) as u32,
        (mask.height() as f32 * factor) as u32,
        imageops::FilterType::Lanczos3,
    );
    tesseract
        .run(&big, &["--psm", "7"])
        .map(|t| t.trim().to_owned())
        .unwrap_or_default()
}

/// The name as the game spells it, when it is one we know.
fn canonical(text: &str, kind: Kind, skills: &Skills) -> (String, Option<u32>) {
    let plain = simple(text);
    let close = |a: &str, b: &str| {
        let limit = if b.len() >= 9 { 2 } else { 1 };
        distance(a, b) <= limit
    };
    match kind {
        Kind::Blue => (pick(&plain, &STATS, text), None),
        Kind::Pink => (pick(&plain, &APTITUDES, text), None),
        Kind::Green | Kind::White => {
            // The circle after a name is often read as a letter or two.
            let mut best: Option<(usize, u8, u32, &str)> = None;
            for (&id, skill) in skills.iter() {
                let name = simple(&skill.name);
                if name.len() < 4 {
                    continue;
                }
                let mut d = distance(&plain, &name);
                if d > 2 && plain.len() > name.len() && plain.len() - name.len() <= 2 {
                    d = distance(&plain[..name.len()], &name);
                }
                if !close(&plain[..plain.len().min(name.len())], &name) && d > 1 {
                    continue;
                }
                let wanted = kind == Kind::Green;
                // White sparks are ordinary skills, the green one a unique.
                let fits = (skill.rarity >= 3) == wanted;
                let key = (d, u8::from(!fits) * 2 + u8::from(skill.name.contains('◎')));
                if best.is_none_or(|b| (b.0, b.1) > key) {
                    best = Some((key.0, key.1, id, &skill.name));
                }
            }
            match best {
                Some((_, _, id, name)) => (name.to_owned(), Some(id)),
                None => (clean(text), None),
            }
        }
    }
}

fn clean(text: &str) -> String {
    text.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '!' && c != '.')
        .trim()
        .to_owned()
}

fn pick(plain: &str, options: &[&str], text: &str) -> String {
    options
        .iter()
        .min_by_key(|o| distance(plain, &simple(o)))
        .filter(|o| distance(plain, &simple(o)) <= 2)
        .map_or_else(|| clean(text), |o| (*o).to_owned())
}

#[cfg(test)]
mod tests {
    use std::env;

    use crate::uma_reader;

    /// Two real screenshots of the Inspiration tab, scrolled differently.
    #[test]
    #[ignore = "needs UMAHELPER_SPARK_SHOTS, UMAHELPER_MDB and Tesseract"]
    fn real_screenshots() {
        let Ok(shots) = env::var("UMAHELPER_SPARK_SHOTS") else {
            return;
        };
        let db = rusqlite::Connection::open(env::var("UMAHELPER_MDB").unwrap()).unwrap();
        let skills = crate::skills::read(&db).unwrap();
        let mut texts = Vec::new();
        for path in shots.split(',') {
            let shot = image::open(path).unwrap().into_rgba8();
            let reading = uma_reader::read(&shot, &skills).unwrap();
            assert_eq!(reading.problem, None);
            assert!(reading.skills.is_empty(), "this is not the Skills tab");
            let mut out = Vec::new();
            for block in &reading.blocks {
                let line: Vec<String> = block
                    .sparks
                    .iter()
                    .map(|s| format!("{:?}:{}:{}", s.kind, s.name, s.stars))
                    .collect();
                out.push(format!("own={} {}", block.own, line.join(" | ")));
            }
            texts.push(out);
        }
        for t in &texts {
            println!("{}", t.join("\n"));
        }
    }
}
