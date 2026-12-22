//! Reads the game's "Umamusume Details" screen: stats, aptitudes and skills.
//!
//! Positions are measured from the dialog's green title bar, in pixels of a
//! screenshot where that bar is 792 wide, and scaled to the real one. Numbers
//! and skill names are read by Tesseract, which has to be installed; the
//! aptitude grades are told apart by the colour of their letter.

use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU32, Ordering},
};

use anyhow::{Context, Result, bail};
use image::{GrayImage, Luma, RgbaImage, imageops};

use crate::{skills::Skills, trainees::Aptitudes};

/// The title bar's width in the screenshots the numbers below come from.
const BAR: f32 = 792.0;
/// Where each stat's number is: left of the first, distance to the next, width,
/// top and bottom.
const STAT_X: (f32, f32, f32) = (91.0, 150.9, 78.0);
/// How much further left than three digits a stat's cell starts.
const LEAD: f32 = 11.0;
const STAT_Y: (f32, f32) = (345.0, 394.0);
/// Centres of the grades, by column and by row: track, distance, style.
const GRADE_X: [f32; 4] = [295.0, 437.0, 580.0, 722.0];
const GRADE_Y: [f32; 3] = [434.0, 479.0, 524.0];
const GRADE_HALF: (f32, f32) = (10.6, 12.7);
/// The two columns of skill names, left and right edge, and the list's top and bottom.
const SKILL_X: [(f32, f32); 2] = [(82.0, 382.0), (462.0, 765.0)];
const SKILL_Y: (f32, f32) = (630.0, 1212.0);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub stats: Option<[u16; 5]>,
    pub aptitudes: Option<Aptitudes>,
    pub skills: Vec<u32>,
    /// The level shown beside a skill, as unique skills have.
    pub levels: BTreeMap<u32, u8>,
    /// Lines of the skill list that matched no skill.
    pub unknown: Vec<String>,
    /// Spark boxes of the Inspiration tab, block by block.
    pub blocks: Vec<crate::sparks::Block>,
    /// Set if the text couldn't be read at all.
    pub problem: Option<String>,
}

pub(crate) struct Panel {
    pub left: f32,
    pub top: f32,
    pub scale: f32,
}

impl Panel {
    /// Pixels of the screenshot for a rectangle in the reference layout.
    pub fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> (u32, u32, u32, u32) {
        let at = |v: f32, origin: f32| (origin + v * self.scale).max(0.0).round() as u32;
        let (x0, y0) = (at(x0, self.left), at(y0, self.top));
        let (x1, y1) = (at(x1, self.left), at(y1, self.top));
        (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
    }
}

/// The dialog's green title bar, which no other screen has at this width.
pub(crate) fn find_panel(shot: &RgbaImage) -> Option<Panel> {
    let green = |x: u32, y: u32| {
        let [r, g, b, _] = shot.get_pixel(x, y).0;
        g > 180 && r < 190 && b < 60 && g > r
    };
    let min_width = shot.width() / 8;
    let (mut top, mut left, mut right) = (None, u32::MAX, 0);
    for y in 0..shot.height() {
        let xs: Vec<u32> = (0..shot.width()).filter(|&x| green(x, y)).collect();
        if top.is_none() {
            if xs.len() as u32 >= min_width {
                top = Some(y);
            } else {
                continue;
            }
        }
        if y > top? + 20 {
            break;
        }
        if let (Some(&first), Some(&last)) = (xs.first(), xs.last()) {
            left = left.min(first);
            right = right.max(last);
        }
    }
    let width = (right + 1).checked_sub(left)? as f32;
    // A dialog, not a bar across the whole screen.
    if width < min_width as f32 || width > shot.width() as f32 * 0.6 {
        return None;
    }
    Some(Panel {
        left: left as f32,
        top: top? as f32,
        scale: width / BAR,
    })
}

/// `None` if this isn't an Uma details screen.
pub fn read(shot: &RgbaImage, skills: &Skills) -> Option<Reading> {
    let panel = find_panel(shot)?;
    let mut reading = Reading {
        aptitudes: Some(aptitudes(shot, &panel)),
        ..Reading::default()
    };
    match Tesseract::find() {
        Err(e) => reading.problem = Some(format!("{e:#}")),
        Ok(tesseract) => {
            reading.stats = stats(shot, &panel, &tesseract);
            // The stats are above both tabs; the list below is one or the other.
            if crate::spark_reader::read(shot, &panel, skills, &tesseract, &mut reading) {
                return Some(reading);
            }
            match skill_names(shot, &panel, &tesseract) {
                Ok(lines) => {
                    let matched = match_lines(&lines, skills);
                    reading.skills = matched.skills;
                    reading.levels = matched.levels;
                    reading.unknown = matched.unknown;
                }
                Err(e) => reading.problem = Some(format!("{e:#}")),
            }
        }
    }
    Some(reading)
}

// ---- Tesseract ----

pub(crate) struct Tesseract(PathBuf);

impl Tesseract {
    pub fn find() -> Result<Self> {
        let mut options: Vec<PathBuf> = Vec::new();
        if let Some(path) = env::var_os("UMAHELPER_TESSERACT") {
            options.push(path.into());
        }
        options.push("tesseract".into());
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(base) = env::var_os(var) {
                let base = PathBuf::from(base);
                options.push(base.join("Tesseract-OCR/tesseract.exe"));
                options.push(base.join("Programs/Tesseract-OCR/tesseract.exe"));
            }
        }
        for path in options {
            let mut command = Command::new(&path);
            command.arg("--version");
            hide_window(&mut command);
            if command.output().is_ok_and(|o| o.status.success()) {
                return Ok(Self(path));
            }
        }
        bail!(
            "Tesseract isn't installed, so numbers and skill names can't be read. \
             Install it (the UB Mannheim build for Windows) and try again"
        )
    }

    pub fn run(&self, image: &GrayImage, args: &[&str]) -> Result<String> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "umahelper-ocr-{}-{}.png",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let file = env::temp_dir().join(name);
        image
            .save(&file)
            .context("can't write a temporary picture")?;
        let mut command = Command::new(&self.0);
        command.arg(&file).arg("stdout").args(args);
        hide_window(&mut command);
        let output = command.output();
        let _ = fs::remove_file(&file);
        let output = output.context("can't run Tesseract")?;
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

#[cfg(windows)]
fn hide_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    command.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn hide_window(_: &mut Command) {}

// ---- Stats ----

fn stats(shot: &RgbaImage, panel: &Panel, tesseract: &Tesseract) -> Option<[u16; 5]> {
    let cell = |n: usize| {
        // Four digits start further left than three, so start a little early.
        let x = STAT_X.0 - LEAD + STAT_X.1 * n as f32;
        let (x, y, w, h) = panel.rect(x, STAT_Y.0, x + STAT_X.2 + LEAD, STAT_Y.1);
        let crop = imageops::crop_imm(shot, x, y, w, h).to_image();
        // The digits are brown, which keeps out the blue, purple and green of
        // the rank picture beside them, and its orange.
        let gray = GrayImage::from_fn(crop.width(), crop.height(), |x, y| {
            let [r, g, b, _] = crop.get_pixel(x, y).0;
            let brown = r > b.saturating_add(30) && r < 222 && g < 175 && b < 130;
            Luma([if brown { 0 } else { 255 }])
        });
        let factor = (3.0 / panel.scale).max(1.0);
        imageops::resize(
            &gray,
            (w as f32 * factor) as u32,
            (h as f32 * factor) as u32,
            imageops::FilterType::Lanczos3,
        )
    };
    let args = ["--psm", "7", "-c", "tessedit_char_whitelist=0123456789"];
    let mut stats = [0u16; 5];
    for (n, stat) in stats.iter_mut().enumerate() {
        let text = tesseract.run(&cell(n), &args).ok()?;
        let value: u16 = text.trim().parse().ok()?;
        // Stats go to 1200, and a little over with bonuses.
        if value == 0 || value > 2000 {
            return None;
        }
        *stat = value;
    }
    Some(stats)
}

// ---- Aptitudes ----

/// Each grade's letter colour, as a hue in degrees.
const GRADE_HUES: [(u8, f32); 7] = [
    (7, 24.0),  // A
    (6, 342.0), // B
    (5, 125.0), // C
    (4, 204.0), // D
    (3, 286.0), // E
    (2, 246.0), // F
    (8, 45.0),  // S
];

fn aptitudes(shot: &RgbaImage, panel: &Panel) -> Aptitudes {
    let grade = |column: usize, row: usize| {
        let (cx, cy) = (GRADE_X[column], GRADE_Y[row]);
        let (x, y, w, h) = panel.rect(
            cx - GRADE_HALF.0,
            cy - GRADE_HALF.1,
            cx + GRADE_HALF.0,
            cy + GRADE_HALF.1,
        );
        letter_grade(&imageops::crop_imm(shot, x, y, w, h).to_image())
    };
    Aptitudes {
        track: [grade(0, 0), grade(1, 0)],
        distance: [grade(0, 1), grade(1, 1), grade(2, 1), grade(3, 1)],
        style: [grade(0, 2), grade(1, 2), grade(2, 2), grade(3, 2)],
    }
}

/// The grade whose colour the letter in this picture has; gray is G.
fn letter_grade(letter: &RgbaImage) -> u8 {
    let mut hues = Vec::new();
    for pixel in letter.pixels() {
        let [r, g, b, _] = pixel.0.map(f32::from);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        if max <= 0.0 || (max - min) / max < 0.45 {
            continue;
        }
        let delta = max - min;
        let hue = if max == r {
            ((g - b) / delta).rem_euclid(6.0)
        } else if max == g {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        hues.push(hue * 60.0);
    }
    if hues.len() < 40 {
        return 1;
    }
    // Hues wrap around, so take the one the others are closest to.
    let distance = |a: f32, b: f32| {
        let d = (a - b).abs();
        d.min(360.0 - d)
    };
    let typical = hues
        .iter()
        .copied()
        .min_by(|&a, &b| {
            let cost = |c: f32| hues.iter().map(|&h| distance(h, c)).sum::<f32>();
            cost(a).total_cmp(&cost(b))
        })
        .unwrap_or(0.0);
    GRADE_HUES
        .iter()
        .min_by(|a, b| distance(a.1, typical).total_cmp(&distance(b.1, typical)))
        .map_or(1, |g| g.0)
}

// ---- Skills ----

/// One line of a skill name as Tesseract saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    text: String,
    /// 2 if it ends in ◎, 1 for ○, 0 if in neither.
    circle: u8,
}

fn skill_names(shot: &RgbaImage, panel: &Panel, tesseract: &Tesseract) -> Result<Vec<Line>> {
    let mut lines = Vec::new();
    for (left, right) in SKILL_X {
        let (x, y, w, h) = panel.rect(left, SKILL_Y.0, right, SKILL_Y.1);
        let crop = imageops::crop_imm(shot, x, y, w, h).to_image();
        // Dark brown text only, black on white, at a size Tesseract likes.
        let mask = GrayImage::from_fn(w, h, |x, y| {
            let [r, g, b, _] = crop.get_pixel(x, y).0;
            Luma([if r < 150 && g < 120 && b < 110 {
                0
            } else {
                255
            }])
        });
        let factor = 2.0 / panel.scale;
        let (w, h) = ((w as f32 * factor) as u32, (h as f32 * factor) as u32);
        let big = imageops::resize(&mask, w, h, imageops::FilterType::Lanczos3);
        // The ◎ and ○ are drawn thinner and lighter than the letters.
        let loose = GrayImage::from_fn(crop.width(), crop.height(), |x, y| {
            let [r, g, b, _] = crop.get_pixel(x, y).0;
            let light = (u32::from(r) + u32::from(g) + u32::from(b)) / 3;
            Luma([if light < 170 { 0 } else { 255 }])
        });
        let loose = imageops::resize(&loose, w, h, imageops::FilterType::Lanczos3);
        let tsv = tesseract.run(&big, &["--psm", "6", "tsv"])?;
        lines.extend(parse_lines(&tsv, &loose));
    }
    Ok(lines)
}

/// Lines of words from Tesseract's table, with the circle after each.
fn parse_lines(tsv: &str, picture: &GrayImage) -> Vec<Line> {
    struct Acc {
        words: Vec<String>,
        top: u32,
        bottom: u32,
        right: u32,
    }
    let mut order: Vec<(u32, u32, u32)> = Vec::new();
    let mut lines: std::collections::HashMap<(u32, u32, u32), Acc> = Default::default();
    for row in tsv.lines().skip(1) {
        let f: Vec<&str> = row.split('\t').collect();
        if f.len() < 12 || f[0] != "5" || f[11].trim().is_empty() {
            continue;
        }
        let n = |i: usize| f[i].parse::<u32>().unwrap_or(0);
        let key = (n(2), n(3), n(4));
        let acc = lines.entry(key).or_insert_with(|| {
            order.push(key);
            Acc {
                words: Vec::new(),
                top: u32::MAX,
                bottom: 0,
                right: 0,
            }
        });
        acc.words.push(f[11].trim().to_owned());
        acc.top = acc.top.min(n(7));
        acc.bottom = acc.bottom.max(n(7) + n(9));
        acc.right = acc.right.max(n(6) + n(8));
    }
    order
        .into_iter()
        .map(|key| {
            let acc = &lines[&key];
            Line {
                text: acc.words.join(" "),
                circle: circle_after(picture, acc.top, acc.bottom, acc.right),
            }
        })
        .collect()
}

/// Looks at the last mark on a line of the picture: a ◎ has ink in its middle, a
/// ○ doesn't. 0 if the last mark isn't about that shape.
fn circle_after(picture: &GrayImage, top: u32, bottom: u32, right: u32) -> u8 {
    let top = top.min(picture.height());
    let bottom = bottom.min(picture.height());
    let height = bottom.saturating_sub(top);
    if height < 8 {
        return 0;
    }
    let inked = |x: u32| (top..bottom).any(|y| picture.get_pixel(x, y).0[0] < 128);
    // The last run of columns with ink, where gaps of a few pixels join letters.
    // The mark follows the words; further right is the edge of the box.
    let limit = (right + height * 9 / 5).min(picture.width() - 1);
    let Some(end) = (0..=limit).rfind(|&x| inked(x)) else {
        return 0;
    };
    let mut start = end;
    let mut gap = 0;
    for x in (0..=end).rev() {
        if inked(x) {
            start = x;
            gap = 0;
        } else {
            gap += 1;
            if gap > height / 6 {
                break;
            }
        }
    }
    let width = end - start + 1;
    if width * 10 < height * 5 || width * 10 > height * 14 {
        return 0;
    }
    // Count the strokes across the middle of the mark: a ◎ has two on each
    // side, a ○ one.
    let (mut rows_top, mut rows_bottom) = (bottom, top);
    for y in top..bottom {
        if (start..=end).any(|x| picture.get_pixel(x, y).0[0] < 128) {
            rows_top = rows_top.min(y);
            rows_bottom = rows_bottom.max(y);
        }
    }
    let middle = (rows_top + rows_bottom) / 2;
    let strokes = (middle.saturating_sub(1)..=middle + 1)
        .map(|y| {
            let mut count = 0;
            let mut before = false;
            for x in start..=end {
                let now = picture.get_pixel(x, y.min(picture.height() - 1)).0[0] < 128;
                count += u32::from(now && !before);
                before = now;
            }
            count
        })
        .max()
        .unwrap_or(0);
    if strokes >= 3 { 2 } else { 1 }
}

/// Letters and digits only, lower case, and none of the circle marks.
pub(crate) fn simple(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub(crate) fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, &x) in a.iter().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, &y) in b.iter().enumerate() {
            let next = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(last + usize::from(x != y));
            last = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// The skills that the lines name, and the lines that name none. A name that
/// wraps onto a second line is tried both ways.
#[derive(Debug, Default)]
struct Matched {
    skills: Vec<u32>,
    levels: BTreeMap<u32, u8>,
    unknown: Vec<String>,
}

/// The number after "Lvl", if the text has one.
fn level_of(text: &str) -> Option<u8> {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.windows(2).find_map(|pair| {
        // The l's of "Lvl" are often read as I, | or 1.
        let tag = pair[0].to_ascii_lowercase();
        let tagged = tag.len() <= 4
            && tag.contains('v')
            && !tag.chars().any(|c| c.is_ascii_digit() && c != '1');
        let level: u8 = pair[1].parse().ok()?;
        (tagged && (1..=9).contains(&level)).then_some(level)
    })
}

/// A skill as it is looked for: id, plain name, circle (0, 1 or 2), rarity.
type Known = (u32, String, u8, u8);

fn match_lines(lines: &[Line], skills: &Skills) -> Matched {
    let known: Vec<Known> = skills
        .iter()
        .map(|(&id, s)| {
            let circle = if s.name.contains('◎') {
                2
            } else {
                u8::from(s.name.contains('○'))
            };
            (id, simple(&s.name), circle, s.rarity)
        })
        .filter(|(_, base, ..)| base.len() >= 4)
        .collect();
    // `at_least` is how long the name must be, to count only if it uses more
    // than a line already tried.
    let find = |text: &str, circle: u8, at_least: usize| -> Option<u32> {
        let text = simple(text);
        let mut best: Vec<(usize, usize, &Known)> = Vec::new();
        for entry in &known {
            let len = entry.1.len();
            if len < at_least {
                continue;
            }
            // The name, then maybe a mark or a level that was misread as letters.
            let cost = (len.saturating_sub(1)..=len + 4)
                .filter(|&n| n <= text.len())
                .map(|n| distance(&entry.1, &text[..n]))
                .min();
            let Some(cost) = cost else { continue };
            if cost <= (len / 8).max(1) && text.len() >= len.saturating_sub(1) {
                best.push((cost, len, entry));
            }
        }
        let cost = best.iter().map(|b| b.0).min()?;
        // Longer names first: "Corner Adept" also starts "Corner Adept Plus".
        let len = best.iter().filter(|b| b.0 == cost).map(|b| b.1).max()?;
        let mut same: Vec<_> = best
            .into_iter()
            .filter(|b| b.0 == cost && b.1 == len)
            .map(|b| b.2)
            .collect();
        if same.len() > 1 && circle > 0 {
            let marked: Vec<_> = same.iter().filter(|e| e.2 == circle).copied().collect();
            if !marked.is_empty() {
                same = marked;
            }
        }
        // Skills that share a name: the one a trainee has of her own.
        same.into_iter().max_by_key(|e| e.3).map(|e| e.0)
    };

    let mut found = BTreeSet::new();
    let mut matched = Matched::default();
    let mut n = 0;
    while n < lines.len() {
        let pair = lines.get(n + 1).and_then(|next| {
            let text = format!("{} {}", lines[n].text, next.text);
            let id = find(&text, next.circle, simple(&lines[n].text).len() + 1)?;
            Some((id, text))
        });
        let (id, text, used) = match pair {
            Some((id, text)) => (Some(id), text, 2),
            None => {
                let line = &lines[n];
                (find(&line.text, line.circle, 0), line.text.clone(), 1)
            }
        };
        match id {
            Some(id) => {
                found.insert(id);
                if let Some(level) = level_of(&text) {
                    matched.levels.insert(id, level);
                }
            }
            None if simple(&text).len() >= 4 => matched.unknown.push(text),
            None => {}
        }
        n += used;
    }
    matched.skills = found.into_iter().collect();
    matched
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::Skill;

    fn skill(name: &str, rarity: u8) -> Skill {
        Skill {
            name: name.into(),
            description: String::new(),
            rarity,
            fits: None,
            rarely: None,
            when: None,
            stats: None,
            icon: 0,
        }
    }

    fn line(text: &str, circle: u8) -> Line {
        Line {
            text: text.into(),
            circle,
        }
    }

    #[test]
    fn lines_become_skills() {
        let skills: Skills = [
            (1, skill("Right-Handed ○", 1)),
            (2, skill("Right-Handed ◎", 1)),
            (3, skill("Non-Standard Distance ◎", 1)),
            (4, skill("Focus", 1)),
            (5, skill("Red Shift/LP1211-M", 5)),
            (6, skill("Red Shift/LP1211-M", 1)),
        ]
        .into();
        let lines = [
            line("Red Shift/LP1211-M Lvl 5", 0),
            line("Right-Handed : 5", 2),
            line("Non-Standard", 0),
            line("Distance 2)", 2),
            line("Focus", 0),
            line("Something else entirely", 0),
        ];
        let matched = match_lines(&lines, &skills);
        assert_eq!(matched.skills, [2, 3, 4, 5]);
        assert_eq!(matched.unknown, ["Something else entirely"]);
        assert_eq!(matched.levels, BTreeMap::from([(5, 5)]));
        let matched = match_lines(&[line("Right-Handed O", 1)], &skills);
        assert_eq!(matched.skills, [1]);
        assert_eq!(level_of("Red Shift Lvl 5"), Some(5));
        assert_eq!(level_of("Red Shift LvI 3"), Some(3));
        assert_eq!(level_of("Straightaway Adept"), None);
        assert_eq!(level_of("Right-Handed : 5"), None);
    }

    #[test]
    fn grades_from_colours() {
        let letter = |rgb: [u8; 3]| {
            RgbaImage::from_pixel(10, 10, image::Rgba([rgb[0], rgb[1], rgb[2], 255]))
        };
        assert_eq!(letter_grade(&letter([240, 140, 50])), 7);
        assert_eq!(letter_grade(&letter([220, 100, 140])), 6);
        assert_eq!(letter_grade(&letter([120, 130, 220])), 2);
        assert_eq!(letter_grade(&letter([150, 150, 150])), 1);
    }

    #[test]
    #[ignore = "needs UMAHELPER_ONE_SHOT, UMAHELPER_MDB and Tesseract"]
    fn one_screenshot() {
        let Ok(path) = env::var("UMAHELPER_ONE_SHOT") else {
            return;
        };
        let db = rusqlite::Connection::open(env::var("UMAHELPER_MDB").unwrap()).unwrap();
        let skills = crate::skills::read(&db).unwrap();
        let shot = image::open(path).unwrap().into_rgba8();
        let reading = read(&shot, &skills).unwrap();
        println!("{reading:?}");
    }

    /// The two real screenshots of the same Uma, scrolled differently.
    #[test]
    #[ignore = "needs UMAHELPER_UMA_SHOTS, UMAHELPER_MDB and Tesseract"]
    fn real_screenshots() {
        let Ok(shots) = env::var("UMAHELPER_UMA_SHOTS") else {
            return;
        };
        let db = rusqlite::Connection::open(env::var("UMAHELPER_MDB").unwrap()).unwrap();
        let skills = crate::skills::read(&db).unwrap();
        let mut all = BTreeSet::new();
        let mut levels = Vec::new();
        for path in shots.split(',') {
            let shot = image::open(path).unwrap().into_rgba8();
            let reading = read(&shot, &skills).unwrap();
            assert_eq!(reading.problem, None);
            assert_eq!(reading.stats, Some([712, 669, 619, 427, 473]));
            let a = reading.aptitudes.unwrap();
            assert_eq!(a.track, [7, 4]);
            assert_eq!(a.distance, [6, 7, 7, 7]);
            assert_eq!(a.style, [7, 3, 2, 1]);
            println!("{:?}", reading.unknown);
            all.extend(reading.skills.clone());
            if let Some(level) = reading.levels.values().next() {
                levels.push(*level);
            }
        }
        assert_eq!(
            levels,
            [5],
            "only the first screenshot shows Red Shift's level"
        );
        let names: BTreeSet<_> = all.iter().map(|id| skills[id].name.as_str()).collect();
        println!("{names:?}");
        for wanted in [
            "Red Shift/LP1211-M",
            "Angling and Scheming",
            "Right-Handed ◎",
            "Standard Distance ◎",
            "Non-Standard Distance ◎",
            "Firm Course Menace",
            "Competitive Spirit ○",
            "Corner Adept ○",
            "Straightaway Adept",
            "Focus",
            "Iron Will",
            "In Body and Mind",
            "Hesitant Pace Chasers",
            "Changing Gears",
            "Revved Up Red-Hot",
            "Speed Eater",
            "Slipstream",
            "Wisdom of the Sun",
        ] {
            assert!(names.contains(wanted), "{wanted} wasn't found in {names:?}");
        }
        assert_eq!(names.len(), 18, "{names:?}");
    }
}
