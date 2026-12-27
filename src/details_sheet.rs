//! Draws one Uma as the game's "Umamusume Details" window, with every skill
//! listed, as a picture. Nothing is taken from a screen: it is drawn from what
//! the stable has kept, with the game's own letters and icons from the art
//! folder (a missing one is simply left blank).

use std::path::Path;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use anyhow::{Context, Result};
use image::{
    DynamicImage, Rgba, RgbaImage,
    imageops::{self, FilterType},
};

use crate::{
    art::Icon,
    ranks,
    skills::Skills,
    stable::{STATS, StableUma},
    trainees::{GROUPS, Trainees},
};

/// Everything is laid out for a window this wide, then drawn at `SCALE` times.
const WIDTH: f32 = 750.0;
const SCALE: f32 = 2.0;
const FONT: &[u8] = include_bytes!("../assets/fonts/MPLUSRounded1c-ExtraBold-latin.ttf");

type Color = [u8; 4];

const BROWN: Color = [121, 64, 22, 255];
const GREEN: Color = [120, 205, 10, 255];
const GREEN_DARK: Color = [58, 128, 6, 255];
const WHITE: Color = [255, 255, 255, 255];
const PLATE_TEXT: Color = [90, 58, 52, 255];

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

struct Canvas {
    image: RgbaImage,
    font: FontRef<'static>,
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| (f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t).round() as u8)
}

/// How much of a pixel lies inside a rounded box, from its distance to the edge.
fn inside(rect: Rect, radius: f32, px: f32, py: f32) -> f32 {
    let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let (hx, hy) = (rect.w / 2.0 - radius, rect.h / 2.0 - radius);
    let (dx, dy) = ((px - cx).abs() - hx, (py - cy).abs() - hy);
    let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    let distance = outside + dx.max(dy).min(0.0) - radius;
    (0.5 - distance).clamp(0.0, 1.0)
}

impl Canvas {
    fn new(width: u32, height: u32) -> Result<Self> {
        Ok(Self {
            image: RgbaImage::new(width, height),
            font: FontRef::try_from_slice(FONT).context("the font")?,
        })
    }

    fn blend(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
            return;
        };
        if x >= self.image.width() || y >= self.image.height() {
            return;
        }
        let under = self.image.get_pixel(x, y).0;
        let alpha = f32::from(color[3]) / 255.0 * coverage;
        let out_alpha = alpha + f32::from(under[3]) / 255.0 * (1.0 - alpha);
        if out_alpha <= 0.0 {
            return;
        }
        let channel = |i: usize| {
            let over = f32::from(color[i]) * alpha;
            let below = f32::from(under[i]) * f32::from(under[3]) / 255.0 * (1.0 - alpha);
            ((over + below) / out_alpha).round().clamp(0.0, 255.0) as u8
        };
        let pixel = Rgba([
            channel(0),
            channel(1),
            channel(2),
            (out_alpha * 255.0).round() as u8,
        ]);
        self.image.put_pixel(x, y, pixel);
    }

    /// A rounded box filled from `top` to `bottom`, in design units.
    fn round(&mut self, r: Rect, radius: f32, top: Color, bottom: Color) {
        let r = Rect {
            x: r.x * SCALE,
            y: r.y * SCALE,
            w: r.w * SCALE,
            h: r.h * SCALE,
        };
        let radius = radius * SCALE;
        for py in (r.y.floor() as i32 - 1)..(r.y + r.h).ceil() as i32 + 1 {
            for px in (r.x.floor() as i32 - 1)..(r.x + r.w).ceil() as i32 + 1 {
                let coverage = inside(r, radius, px as f32 + 0.5, py as f32 + 0.5);
                if coverage > 0.0 {
                    let color = mix(top, bottom, (py as f32 - r.y) / r.h);
                    self.blend(px, py, color, coverage);
                }
            }
        }
    }

    fn flat(&mut self, r: Rect, radius: f32, color: Color) {
        self.round(r, radius, color, color);
    }

    /// A box's outline, `width` thick.
    fn outline(&mut self, r: Rect, radius: f32, width: f32, color: Color) {
        let outer = Rect {
            x: r.x - width / 2.0,
            y: r.y - width / 2.0,
            w: r.w + width,
            h: r.h + width,
        };
        self.flat(outer, radius + width / 2.0, color);
        let inner = Rect {
            x: r.x + width / 2.0,
            y: r.y + width / 2.0,
            w: r.w - width,
            h: r.h - width,
        };
        self.erase(inner, (radius - width / 2.0).max(0.0));
    }

    /// Makes a box see-through again.
    fn erase(&mut self, r: Rect, radius: f32) {
        let r = Rect {
            x: r.x * SCALE,
            y: r.y * SCALE,
            w: r.w * SCALE,
            h: r.h * SCALE,
        };
        let radius = radius * SCALE;
        for py in (r.y.floor() as i32 - 1)..(r.y + r.h).ceil() as i32 + 1 {
            for px in (r.x.floor() as i32 - 1)..(r.x + r.w).ceil() as i32 + 1 {
                let c = inside(r, radius, px as f32 + 0.5, py as f32 + 0.5);
                if c > 0.0
                    && let (Ok(x), Ok(y)) = (u32::try_from(px), u32::try_from(py))
                    && x < self.image.width()
                    && y < self.image.height()
                {
                    let pixel = self.image.get_pixel_mut(x, y);
                    pixel.0[3] = (f32::from(pixel.0[3]) * (1.0 - c)) as u8;
                }
            }
        }
    }

    fn circle(&mut self, cx: f32, cy: f32, radius: f32, color: Color) {
        let d = radius * 2.0;
        self.flat(
            Rect {
                x: cx - radius,
                y: cy - radius,
                w: d,
                h: d,
            },
            radius,
            color,
        );
    }

    /// A picture file fitted into a box; `round` cuts it to a circle.
    fn picture(&mut self, path: &Path, r: Rect, round: bool) {
        let Ok(image) = image::open(path) else {
            return;
        };
        let (w, h) = ((r.w * SCALE) as u32, (r.h * SCALE) as u32);
        let fitted = DynamicImage::ImageRgba8(image.into_rgba8())
            .resize(w.max(1), h.max(1), FilterType::Lanczos3)
            .into_rgba8();
        let ox = (r.x * SCALE) as i32 + ((w - fitted.width()) / 2) as i32;
        let oy = (r.y * SCALE) as i32 + ((h - fitted.height()) / 2) as i32;
        for (x, y, pixel) in fitted.enumerate_pixels() {
            let mut coverage = 1.0;
            if round {
                let circle = Rect {
                    x: 0.0,
                    y: 0.0,
                    w: w as f32,
                    h: h as f32,
                };
                coverage = inside(circle, w as f32 / 2.0, x as f32 + 0.5, y as f32 + 0.5);
            }
            self.blend(ox + x as i32, oy + y as i32, pixel.0, coverage);
        }
    }

    fn glyph_width(&self, text: &str, size: f32) -> f32 {
        let scaled = self.font.as_scaled(PxScale::from(size * SCALE));
        text.chars()
            .map(|c| scaled.h_advance(scaled.glyph_id(c)))
            .sum::<f32>()
            / SCALE
    }

    /// Text with its left edge at `x` and its middle at `y`.
    fn text(&mut self, x: f32, y: f32, size: f32, color: Color, text: &str) {
        let scale = PxScale::from(size * SCALE);
        let font = self.font.clone();
        let scaled = font.as_scaled(scale);
        let mut pen = x * SCALE;
        let base = y * SCALE + (scaled.ascent() + scaled.descent()) / 2.0;
        for c in text.chars() {
            let id = scaled.glyph_id(c);
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen, base));
            pen += scaled.h_advance(id);
            let Some(outline) = font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, coverage| {
                self.blend(
                    bounds.min.x as i32 + gx as i32,
                    bounds.min.y as i32 + gy as i32,
                    color,
                    coverage,
                );
            });
        }
    }

    fn centered(&mut self, cx: f32, y: f32, size: f32, color: Color, text: &str) {
        let width = self.glyph_width(text, size);
        self.text(cx - width / 2.0, y, size, color, text);
    }

    /// White lettering with a dark edge, as on the window's title bar.
    fn title(&mut self, cx: f32, y: f32, size: f32, text: &str) {
        let width = self.glyph_width(text, size);
        for (dx, dy) in [
            (-1.5, 0.0),
            (1.5, 0.0),
            (0.0, -1.5),
            (0.0, 1.5),
            (1.1, 1.1),
            (-1.1, -1.1),
            (1.1, -1.1),
            (-1.1, 1.1),
        ] {
            self.text(cx - width / 2.0 + dx, y + dy, size, GREEN_DARK, text);
        }
        self.text(cx - width / 2.0, y, size, WHITE, text);
    }
}

/// The ○ ◎ × the game puts after some names aren't in the font, so they are
/// drawn. Returns the name without them, and what was cut off.
fn split_mark(name: &str) -> (&str, Option<char>) {
    match name.chars().last() {
        Some(c @ ('○' | '◎' | '×')) => (name[..name.len() - c.len_utf8()].trim_end(), Some(c)),
        _ => (name, None),
    }
}

fn mark(canvas: &mut Canvas, x: f32, y: f32, size: f32, color: Color, mark: char) {
    let r = size * 0.42;
    let cx = x + r;
    match mark {
        '○' => canvas.outline(
            Rect {
                x: cx - r,
                y: y - r,
                w: 2.0 * r,
                h: 2.0 * r,
            },
            r,
            size * 0.14,
            color,
        ),
        '◎' => {
            for (k, width) in [(r, size * 0.13), (r * 0.5, size * 0.12)] {
                canvas.outline(
                    Rect {
                        x: cx - k,
                        y: y - k,
                        w: 2.0 * k,
                        h: 2.0 * k,
                    },
                    k,
                    width,
                    color,
                );
            }
        }
        _ => {
            for step in 0..=20 {
                let t = step as f32 / 20.0 * 2.0 - 1.0;
                for sign in [-1.0, 1.0] {
                    canvas.circle(cx + t * r * 0.8, y + sign * t * r * 0.8, size * 0.07, color);
                }
            }
        }
    }
}

fn plate_colors(rarity: u8) -> (Color, Color, Color) {
    match rarity {
        1 => (
            [214, 212, 238, 255],
            [166, 160, 204, 255],
            [120, 116, 168, 255],
        ),
        2 => (
            [255, 244, 176, 255],
            [255, 184, 46, 255],
            [214, 140, 20, 255],
        ),
        _ => (
            [255, 206, 232, 255],
            [176, 184, 255, 255],
            [140, 120, 200, 255],
        ),
    }
}

/// The skills as the window lists them: her unique ones first, then gold, then the rest.
fn ordered(uma: &StableUma, skills: &Skills) -> Vec<u32> {
    let rarity = |id: &u32| skills.get(id).map_or(1, |s| s.rarity);
    let mut list = uma.skills.clone();
    list.sort_by_key(|id| std::cmp::Reverse(rarity(id).max(1)));
    // Unique (3) first, gold (2) next; the rest keep the order she has them in.
    list
}

/// Draws the window and returns it as a picture with a see-through outside.
pub fn render(uma: &StableUma, umas: &Trainees, skills: &Skills, art: &Path) -> Result<RgbaImage> {
    let list = ordered(uma, skills);
    let rows = list.len().div_ceil(2);
    let skills_top = 590.0;
    let list_height = 22.0 + rows as f32 * 72.0;
    let height = skills_top + list_height + 30.0;
    let mut c = Canvas::new((WIDTH * SCALE) as u32, (height * SCALE) as u32)?;

    // The window.
    c.flat(
        Rect {
            x: 0.0,
            y: 0.0,
            w: WIDTH,
            h: height,
        },
        18.0,
        WHITE,
    );
    c.round(
        Rect {
            x: 0.0,
            y: 0.0,
            w: WIDTH,
            h: 66.0,
        },
        18.0,
        [150, 226, 30, 255],
        [112, 196, 8, 255],
    );
    c.round(
        Rect {
            x: 0.0,
            y: 40.0,
            w: WIDTH,
            h: 26.0,
        },
        0.0,
        [128, 208, 14, 255],
        [112, 196, 8, 255],
    );
    c.title(WIDTH / 2.0, 34.0, 30.0, "Umamusume Details");

    // Who she is.
    c.flat(
        Rect {
            x: 0.0,
            y: 66.0,
            w: WIDTH,
            h: 210.0,
        },
        0.0,
        [226, 222, 214, 255],
    );
    c.circle(135.0, 175.0, 84.0, [226, 176, 40, 255]);
    c.circle(135.0, 175.0, 76.0, [255, 225, 120, 255]);
    let trainee = umas.get(uma.trainee);
    c.picture(
        &umas.picture(uma.trainee),
        Rect {
            x: 63.0,
            y: 103.0,
            w: 144.0,
            h: 144.0,
        },
        true,
    );
    if let Some(t) = trainee {
        c.centered(500.0, 150.0, 27.0, [60, 40, 30, 255], &t.title);
        c.centered(500.0, 190.0, 34.0, [60, 40, 30, 255], &t.name);
    }

    // Stats.
    let top = 288.0;
    c.flat(
        Rect {
            x: 16.0,
            y: top,
            w: WIDTH - 32.0,
            h: 92.0,
        },
        8.0,
        [252, 251, 249, 255],
    );
    c.outline(
        Rect {
            x: 16.0,
            y: top,
            w: WIDTH - 32.0,
            h: 92.0,
        },
        8.0,
        3.0,
        GREEN,
    );
    let column = (WIDTH - 32.0) / 5.0;
    for (n, name) in STATS.iter().enumerate() {
        let x = 16.0 + n as f32 * column;
        c.flat(
            Rect {
                x: x + 1.5,
                y: top + 1.5,
                w: column - 3.0,
                h: 26.0,
            },
            0.0,
            GREEN,
        );
        c.centered(x + column / 2.0, top + 14.0, 17.0, WHITE, name);
        let rank = ranks::stat_rank(uma.stats[n]);
        c.picture(
            &art.join(Icon::Rank(rank.picture).file_name()),
            Rect {
                x: x + 8.0,
                y: top + 36.0,
                w: 46.0,
                h: 46.0,
            },
            false,
        );
        c.text(x + 58.0, top + 60.0, 36.0, BROWN, &uma.stats[n].to_string());
    }

    // Aptitudes.
    if let Some(a) = &uma.aptitudes {
        for (row, ((label, names), grades)) in GROUPS.iter().zip(a.groups()).enumerate() {
            let y = 399.0 + row as f32 * 43.0;
            c.centered(100.0, y + 17.0, 25.0, BROWN, label);
            for (i, (name, &grade)) in names.iter().zip(grades).enumerate() {
                let x = 176.0 + i as f32 * 135.0;
                let pill = Rect {
                    x,
                    y,
                    w: 126.0,
                    h: 34.0,
                };
                c.flat(pill, 7.0, [250, 248, 244, 255]);
                c.outline(pill, 7.0, 2.0, [226, 220, 210, 255]);
                c.centered(x + 56.0, y + 17.0, 22.0, BROWN, name);
                c.picture(
                    &art.join(Icon::Grade(grade).file_name()),
                    Rect {
                        x: x + 92.0,
                        y: y + 3.0,
                        w: 28.0,
                        h: 28.0,
                    },
                    false,
                );
            }
        }
    }

    // The tabs, with Skills chosen.
    let tabs = Rect {
        x: 12.0,
        y: 534.0,
        w: WIDTH - 24.0,
        h: 44.0,
    };
    c.flat(tabs, 23.0, [232, 230, 228, 255]);
    c.outline(tabs, 23.0, 2.0, [200, 198, 196, 255]);
    c.round(
        Rect {
            x: 14.0,
            y: tabs.y + 2.0,
            w: 240.0,
            h: 42.0,
        },
        21.0,
        [150, 226, 30, 255],
        [112, 196, 8, 255],
    );
    c.centered(134.0, tabs.y + 23.0, 23.0, WHITE, "Skills");
    c.centered(WIDTH / 2.0, tabs.y + 23.0, 23.0, BROWN, "Inspiration");
    c.centered(WIDTH - 126.0, tabs.y + 23.0, 23.0, BROWN, "Career Info");

    // Skills.
    c.flat(
        Rect {
            x: 12.0,
            y: skills_top,
            w: WIDTH - 24.0,
            h: list_height,
        },
        10.0,
        [236, 234, 230, 255],
    );
    for (n, id) in list.iter().enumerate() {
        let (col, row) = (n % 2, n / 2);
        let plate = Rect {
            x: 22.0 + col as f32 * 356.0,
            y: skills_top + 12.0 + row as f32 * 72.0,
            w: 344.0,
            h: 58.0,
        };
        let skill = skills.get(id);
        let (top, bottom, edge) = plate_colors(skill.map_or(1, |s| s.rarity));
        c.flat(
            Rect {
                y: plate.y + 4.0,
                ..plate
            },
            6.0,
            edge,
        );
        c.round(plate, 6.0, top, bottom);
        if let Some(skill) = skill {
            c.picture(
                &art.join(Icon::Skill(skill.icon).file_name()),
                Rect {
                    x: plate.x + 8.0,
                    y: plate.y + 6.0,
                    w: 44.0,
                    h: 44.0,
                },
                false,
            );
        }
        let name = skills
            .get(id)
            .map_or_else(|| format!("Skill {id}"), |s| s.name.clone());
        let (text, suffix) = split_mark(&name);
        let mut size = 21.0;
        let room = if uma.levels.contains_key(id) {
            190.0
        } else {
            270.0
        };
        // Long names shrink to fit, and then break in two.
        while c.glyph_width(text, size) > room && size > 15.0 {
            size -= 1.0;
        }
        let x = plate.x + 64.0;
        let middle = plate.y + 29.0;
        if c.glyph_width(text, size) > room {
            let words: Vec<&str> = text.split(' ').collect();
            let half = words.len().div_ceil(2);
            c.text(x, middle - 11.0, 18.0, PLATE_TEXT, &words[..half].join(" "));
            c.text(x, middle + 11.0, 18.0, PLATE_TEXT, &words[half..].join(" "));
        } else {
            c.text(x, middle, size, PLATE_TEXT, text);
            if let Some(m) = suffix {
                let after = x + c.glyph_width(text, size) + 6.0;
                mark(&mut c, after, middle, size, PLATE_TEXT, m);
            }
        }
        if let Some(level) = uma.levels.get(id) {
            c.text(
                plate.x + plate.w - 76.0,
                middle,
                21.0,
                PLATE_TEXT,
                &format!("Lvl {level}"),
            );
        }
    }
    // Where the picture came out blank, the window outside her corners is see-through.
    Ok(imageops::crop_imm(&c.image, 0, 0, c.image.width(), c.image.height()).to_image())
}

/// Draws and saves her window as a PNG in `folder`, named for her; returns where.
pub fn save(
    uma: &StableUma,
    umas: &Trainees,
    skills: &Skills,
    art: &Path,
    folder: &Path,
) -> Result<std::path::PathBuf> {
    let image = render(uma, umas, skills, art)?;
    std::fs::create_dir_all(folder)?;
    let name = umas
        .get(uma.trainee)
        .map_or_else(|| "uma".to_owned(), |t| format!("{} {}", t.name, t.title));
    let clean: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        .collect();
    let path = folder.join(format!("{} details.png", clean.trim()));
    image.save(&path)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_split_from_names() {
        assert_eq!(split_mark("Corner Adept ○"), ("Corner Adept", Some('○')));
        assert_eq!(split_mark("Focus"), ("Focus", None));
    }

    #[test]
    fn colours_mix() {
        assert_eq!(
            mix([0, 0, 0, 255], [100, 200, 50, 255], 0.5),
            [50, 100, 25, 255]
        );
    }
}
