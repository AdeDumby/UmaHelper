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

use crate::{art::Icon, ranks, skills::Skills, stable::StableUma, trainees::Trainees};

/// Everything is laid out in the game window's own pixels, then drawn at `SCALE` times.
const SCALE: f32 = 1.0;
/// Room beside the window for the arrows that stick out of it.
const MARGIN: i32 = 14;
const FONT: &[u8] = include_bytes!("../assets/fonts/Hind-SemiBold-latin.ttf");
/// The digits keep this face; it matches the game's numbers.
const DIGITS: &[u8] = include_bytes!("../assets/fonts/Nunito-Bold-latin.ttf");
const HEAVY: &[u8] = include_bytes!("../assets/fonts/Hind-Bold-latin.ttf");
/// How much taller than the font's own shape letters are drawn.
const TALL: f32 = 1.0;
/// The game's lettering is narrower than Hind, so it is drawn this much taller.
const TEXT_TALL: f32 = 1.1;

type Color = [u8; 4];

const BROWN: Color = [121, 64, 22, 255];
const WHITE: Color = [255, 255, 255, 255];

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

struct Canvas {
    image: RgbaImage,
    /// Pixels of see-through margin to the left of the window.
    dx: i32,
    font: FontRef<'static>,
    body: FontRef<'static>,
    heavy: FontRef<'static>,
    digits: FontRef<'static>,
    /// How much taller than wide letters are drawn at the moment.
    tall: f32,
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
            image: RgbaImage::new(width + 2 * MARGIN as u32, height),
            dx: MARGIN,
            font: FontRef::try_from_slice(FONT).context("the font")?,
            body: FontRef::try_from_slice(FONT).context("the font")?,
            heavy: FontRef::try_from_slice(HEAVY).context("the heavy font")?,
            digits: FontRef::try_from_slice(DIGITS).context("the digit font")?,
            tall: TALL,
        })
    }

    fn blend(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        let x = x + self.dx;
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

    /// A box's outline, `width` thick, drawn as a ring over whatever is below.
    fn outline(&mut self, r: Rect, radius: f32, width: f32, color: Color) {
        let scaled = |q: Rect| Rect {
            x: q.x * SCALE,
            y: q.y * SCALE,
            w: q.w * SCALE,
            h: q.h * SCALE,
        };
        let outer = scaled(Rect {
            x: r.x - width / 2.0,
            y: r.y - width / 2.0,
            w: r.w + width,
            h: r.h + width,
        });
        let inner = scaled(Rect {
            x: r.x + width / 2.0,
            y: r.y + width / 2.0,
            w: r.w - width,
            h: r.h - width,
        });
        let (ro, ri) = (
            (radius + width / 2.0) * SCALE,
            (radius - width / 2.0).max(0.0) * SCALE,
        );
        for py in (outer.y.floor() as i32 - 1)..(outer.y + outer.h).ceil() as i32 + 1 {
            for px in (outer.x.floor() as i32 - 1)..(outer.x + outer.w).ceil() as i32 + 1 {
                let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                let c = inside(outer, ro, fx, fy) - inside(inner, ri, fx, fy);
                if c > 0.0 {
                    self.blend(px, py, color, c);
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
        self.cropped(path, r, round, 0.0);
    }

    /// As `picture`, with a share of each side cut away first (a frame, say).
    fn cropped(&mut self, path: &Path, r: Rect, round: bool, margin: f32) {
        let Ok(image) = image::open(path) else {
            return;
        };
        let image = if margin > 0.0 {
            let (iw, ih) = (image.width() as f32, image.height() as f32);
            image.crop_imm(
                (iw * margin) as u32,
                (ih * margin) as u32,
                (iw * (1.0 - 2.0 * margin)) as u32,
                (ih * (1.0 - 2.0 * margin)) as u32,
            )
        } else {
            image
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

    /// `size` is the font's em in design units, as a type designer counts it.
    fn scale(&self, size: f32) -> PxScale {
        let height = self.font.height_unscaled();
        let em = self.font.units_per_em().unwrap_or(height);
        let base = size * SCALE * height / em;
        PxScale {
            x: base,
            y: base * self.tall,
        }
    }

    /// Switches between the regular lettering and the heavier one.
    fn heavy(&mut self, on: bool) {
        self.tall = TEXT_TALL;
        self.font = if on {
            self.heavy.clone()
        } else {
            self.body.clone()
        };
    }

    /// Switches to the face used for the big numbers.
    fn digits(&mut self) {
        self.tall = TALL;
        self.font = self.digits.clone();
    }

    fn glyph_width(&self, text: &str, size: f32) -> f32 {
        let scaled = self.font.as_scaled(self.scale(size));
        text.chars()
            .map(|c| scaled.h_advance(scaled.glyph_id(c)))
            .sum::<f32>()
            / SCALE
    }

    /// Text with its left edge at `x` and its middle at `y`.
    fn text(&mut self, x: f32, y: f32, size: f32, color: Color, text: &str) {
        self.shaded(x, y, size, 1.0, (color, color), text);
    }

    /// Text shaded from `colors.0` at its top to `colors.1` at its foot, `tall`
    /// times as tall again as usual.
    fn shaded(&mut self, x: f32, y: f32, size: f32, tall: f32, colors: (Color, Color), text: &str) {
        let mut scale = self.scale(size);
        scale.y *= tall;
        let font = self.font.clone();
        let scaled = font.as_scaled(scale);
        let mut pen = x * SCALE;
        let base = y * SCALE + (scaled.ascent() + scaled.descent()) / 2.0;
        let cap = scale.y * 0.52;
        let (top, foot) = (y * SCALE - cap / 2.0 * 1.45, y * SCALE + cap / 2.0 * 1.45);
        for c in text.chars() {
            let id = scaled.glyph_id(c);
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen, base));
            pen += scaled.h_advance(id);
            let Some(outline) = font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, coverage| {
                let py = bounds.min.y as i32 + gy as i32;
                let t = (py as f32 - top) / (foot - top);
                self.blend(
                    bounds.min.x as i32 + gx as i32,
                    py,
                    mix(colors.0, colors.1, t),
                    coverage,
                );
            });
        }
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

/// The skills as the window lists them: her unique ones first, then gold, then the rest.
fn ordered(uma: &StableUma, skills: &Skills) -> Vec<u32> {
    let mut list = uma.skills.clone();
    list.sort_by_key(|id| match skills.get(id).map_or(1, |s| s.rarity) {
        3 | 4 => 0,
        5 => 1,
        2 => 2,
        _ => 3,
    });
    list
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Canvas {
    /// A filled shape, from corner points in design units.
    fn polygon(&mut self, points: &[(f32, f32)], color: Color) {
        let scaled: Vec<(f32, f32)> = points
            .iter()
            .map(|&(x, y)| (x * SCALE, y * SCALE))
            .collect();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in &scaled {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        const N: i32 = 3;
        for py in y0.floor() as i32..=y1.ceil() as i32 {
            for px in x0.floor() as i32..=x1.ceil() as i32 {
                let mut hits = 0;
                for sy in 0..N {
                    for sx in 0..N {
                        let fx = px as f32 + (sx as f32 + 0.5) / N as f32;
                        let fy = py as f32 + (sy as f32 + 0.5) / N as f32;
                        if contains(&scaled, fx, fy) {
                            hits += 1;
                        }
                    }
                }
                if hits > 0 {
                    self.blend(px, py, color, hits as f32 / (N * N) as f32);
                }
            }
        }
    }

    /// White lettering with a dark edge in `edge`, left edge at `x`.
    fn edged_text(
        &mut self,
        x: f32,
        y: f32,
        size: f32,
        colors: (Color, Color),
        width: f32,
        text: &str,
    ) {
        self.heavy(true);
        for step in 0..12 {
            let a = step as f32 / 12.0 * std::f32::consts::TAU;
            self.text(
                x + a.cos() * width,
                y + a.sin() * width,
                size,
                colors.1,
                text,
            );
        }
        self.text(x, y, size, colors.0, text);
        self.heavy(false);
    }
}

/// Whether a point is inside a shape (even-odd rule).
fn contains(points: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut inside = false;
    let mut j = points.len() - 1;
    for i in 0..points.len() {
        let (xi, yi) = points[i];
        let (xj, yj) = points[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// The game's own window, in the pixels of the screenshots it was measured on.
const PANEL_W: f32 = 792.0;
const LIST_TOP: f32 = 628.0;
const FIRST_PLATE: f32 = 647.0;
const PLATE_H: f32 = 65.0;
const ROW_STEP: f32 = 83.67;
const STATS_TOP: f32 = 307.0;

/// Pieces of the window cut from the game's own screenshots.
struct Sprites {
    list: Vec<(&'static str, RgbaImage)>,
}

macro_rules! sprite_list {
    ($($name:literal),* $(,)?) => {
        vec![$(($name, image::load_from_memory(include_bytes!(concat!("../assets/ui/", $name, ".png")))
            .map(|i| i.into_rgba8()).unwrap_or_default())),*]
    };
}

impl Sprites {
    fn load() -> Self {
        Self {
            list: sprite_list![
                "title",
                "stats",
                "aptitudes",
                "tabs",
                "close",
                "plate_white",
                "plate_gold",
                "plate_rainbow",
                "bg",
                "carrot",
                "medal",
                "ribbon",
                "change",
                "share",
                "pencil",
                "ring",
            ],
        }
    }

    fn get(&self, name: &str) -> &RgbaImage {
        &self
            .list
            .iter()
            .find(|s| s.0 == name)
            .expect("a known sprite")
            .1
    }
}

impl Canvas {
    /// Lays a cut-out picture on the window with its top left corner at `x`, `y`.
    fn sprite(&mut self, image: &RgbaImage, x: f32, y: f32) {
        self.sprite_rows(image, x, y, 0..image.height());
    }

    /// Only some rows of a picture, which stay where they would have been.
    fn sprite_rows(&mut self, image: &RgbaImage, x: f32, y: f32, rows: std::ops::Range<u32>) {
        for (px, py, pixel) in image
            .enumerate_pixels()
            .filter(|(_, py, _)| rows.contains(py))
        {
            self.blend(
                (x * SCALE) as i32 + px as i32,
                (y * SCALE) as i32 + py as i32,
                pixel.0,
                1.0,
            );
        }
    }

    /// Her standing art, or failing that her icon with its frame taken off, placed like the
    /// game does: the tips of her ears `EAR_GAP` apart, centred on the ring, `top` high. Inside
    /// the ring she is cut off by its edge; above it her ears stick out.
    fn character(&mut self, stand: &Path, icon: &Path, centre: (f32, f32), radius: f32, top: f32) {
        let art = match image::open(stand) {
            Ok(art) => art.into_rgba8(),
            Err(_) => match image::open(icon) {
                Ok(icon) => cut_out(&icon.into_rgba8()),
                Err(_) => return,
            },
        };
        let Some((x0, y0, x1, y1)) = visible_box(&art) else {
            return;
        };
        let (scale, mid) = ears(&art, (x0, y0, x1, y1)).map_or_else(
            || {
                let scale = (centre.1 + radius - top) / (y1 - y0 + 1) as f32 * 1.17;
                (scale, (x0 + x1) as f32 / 2.0)
            },
            |(spacing, mid)| (EAR_GAP / spacing, mid),
        );
        let size = (
            (art.width() as f32 * scale).max(1.0) as u32,
            (art.height() as f32 * scale).max(1.0) as u32,
        );
        let fitted = imageops::resize(&art, size.0, size.1, FilterType::Lanczos3);
        // Her middle sits a little left of the ring's.
        let left = centre.0 - 9.0 - mid * scale;
        let up = top - y0 as f32 * scale;
        for (px, py, pixel) in fitted.enumerate_pixels() {
            let (x, y) = (left + px as f32 + 0.5, up + py as f32 + 0.5);
            let d = ((x - centre.0).powi(2) + (y - centre.1).powi(2)).sqrt();
            let in_ring = (radius + 0.5 - d).clamp(0.0, 1.0);
            // Above the ring's middle she isn't cut off at all, as the ring runs behind her.
            let keep = if y < centre.1 { 1.0 } else { in_ring };
            // The top of her fades out gradually instead of ending sharply.
            let fade = ((y - top) / EAR_FADE).clamp(0.0, 1.0);
            let keep = keep * fade * fade * (3.0 - 2.0 * fade);
            if keep > 0.0 && pixel.0[3] > 0 {
                self.blend(
                    (left + px as f32) as i32 * SCALE as i32,
                    (up + py as f32) as i32 * SCALE as i32,
                    pixel.0,
                    keep,
                );
            }
        }
    }

    /// Lettering with a coloured edge round it, middle at `cx`.
    fn halo_centered(&mut self, cx: f32, y: f32, size: f32, color: Color, halo: Color, text: &str) {
        let width = self.glyph_width(text, size);
        self.halo_text(cx - width / 2.0, y, size, color, halo, text);
    }

    fn halo_text(&mut self, x: f32, y: f32, size: f32, color: Color, halo: Color, text: &str) {
        for step in 0..16 {
            let a = step as f32 / 16.0 * std::f32::consts::TAU;
            self.text(x + a.cos() * 1.3, y + a.sin() * 1.3, size, halo, text);
        }
        self.text(x, y, size, color, text);
    }
}

fn medal(c: &mut Canvas, cx: f32, cy: f32, label: &str) {
    c.circle(cx, cy, 43.0, [212, 200, 240, 255]);
    c.circle(cx, cy, 39.0, [250, 246, 255, 255]);
    c.round(
        rect(cx - 36.0, cy - 36.0, 72.0, 72.0),
        36.0,
        [150, 120, 232, 255],
        [96, 170, 240, 255],
    );
    c.outline(
        rect(cx - 30.0, cy - 30.0, 60.0, 60.0),
        30.0,
        1.5,
        [220, 210, 255, 200],
    );
    let letters: String = label.chars().filter(|c| c.is_alphabetic()).collect();
    let sup: String = label.chars().filter(|c| !c.is_alphabetic()).collect();
    let size = 50.0;
    let width = c.glyph_width(&letters, size);
    let x = cx - width / 2.0 - 2.0;
    c.edged_text(
        x,
        cy - 3.0,
        size,
        (WHITE, [82, 44, 150, 255]),
        2.2,
        &letters,
    );
    if !sup.is_empty() {
        c.edged_text(
            x + width - 8.0,
            cy - 29.0,
            25.0,
            (WHITE, [82, 44, 150, 255]),
            1.6,
            &sup,
        );
    }
    // The RANK ribbon with notched ends.
    let (l, r, t, b) = (cx - 41.0, cx + 41.0, cy + 20.0, cy + 39.0);
    c.polygon(
        &[
            (l, t),
            (r, t),
            (r - 4.0, (t + b) / 2.0),
            (r, b),
            (l, b),
            (l + 4.0, (t + b) / 2.0),
        ],
        [78, 48, 138, 255],
    );
    c.edged_text(
        cx - c.glyph_width("RANK", 16.5) / 2.0,
        (t + b) / 2.0 + 0.5,
        16.5,
        (WHITE, [180, 150, 235, 255]),
        0.5,
        "RANK",
    );
}

fn profile(c: &mut Canvas, sp: &Sprites, uma: &StableUma, umas: &Trainees) {
    c.sprite(sp.get("bg"), 0.0, 68.0);
    c.sprite(sp.get("carrot"), 16.0, 78.0);

    let white = [255, 255, 255, 235];
    c.heavy(true);
    if let Some(rating) = uma.rating {
        let pill = rect(72.0, 261.0, 162.0, 30.0);
        c.flat(rect(71.0, 260.0, 164.0, 32.0), 16.0, [236, 231, 224, 150]);
        c.round(pill, 15.0, [255, 254, 252, 235], [246, 243, 238, 235]);
        let score = group_digits(rating);
        c.digits();
        let w = c.glyph_width(&score, 23.0);
        c.shaded(
            153.0 - w / 2.0,
            276.0,
            23.0,
            1.0,
            ([190, 116, 60, 255], [128, 70, 28, 255]),
            &score,
        );
        c.heavy(true);
    }

    // The gold ring, and her in front of it with her ears sticking out above.
    // Her ears go over the top of the ring and the foot of the ring goes over her.
    let ring = sp.get("ring");
    let half = (181.3 - 84.0) as u32;
    c.sprite_rows(ring, 56.0, 84.0, 0..half);
    c.heavy(false);
    c.character(
        &umas.stand(uma.trainee),
        &umas.picture(uma.trainee),
        (152.0, 181.3),
        77.0,
        73.0,
    );
    c.sprite_rows(ring, 56.0, 84.0, half..ring.height());

    c.heavy(true);
    if let Some(rating) = uma.rating {
        let label = ranks::rating_label(rating);
        if label == "UG1" {
            c.sprite(sp.get("medal"), 252.0, 74.0);
        } else {
            medal(c, 303.0, 125.0, &label);
        }
        c.halo_centered(303.0, 179.0, 20.0, BROWN, white, "Epithet");
    }
    if let Some(t) = umas.get(uma.trainee) {
        c.halo_centered(527.0, 111.0, 24.0, BROWN, white, &t.title);
        c.halo_centered(527.0, 148.0, 27.9, BROWN, white, &t.name);
    }
    c.heavy(false);

    if !uma.epithet.is_empty() {
        c.sprite(sp.get("ribbon"), 358.0, 186.0);
        c.heavy(true);
        let w = c.glyph_width(&uma.epithet, 20.5);
        c.halo_text(
            491.0 - w / 2.0,
            209.0,
            20.5,
            WHITE,
            [190, 110, 0, 255],
            &uma.epithet,
        );
        c.heavy(false);
    }
    c.sprite(sp.get("change"), 636.0, 176.0);
    c.sprite(sp.get("share"), 706.0, 84.0);
    c.sprite(sp.get("pencil"), 720.0, 240.0);
}

/// Takes the frame and the backdrop off her icon, keeping only her: hair, skin, the blue
/// of her clothes and anything dark. Pale, greyish and lavender pixels are the frame.
fn cut_out(icon: &RgbaImage) -> RgbaImage {
    let (w, h) = (icon.width() as usize, icon.height() as usize);
    let mut mask: Vec<bool> = icon
        .pixels()
        .map(|p| {
            let [r, g, b, a] = p.0.map(i32::from);
            let (lo, hi) = (r.min(g).min(b), r.max(g).max(b));
            a > 40 && (r > b + 12 || hi - lo > 80 || hi < 115)
        })
        .collect();
    mask = grow(&grow(&mask, w, h, 2, true), w, h, 2, false);
    // Whatever the outside can't reach is part of her (eyes, a pale ribbon).
    let mut outside = vec![false; w * h];
    let mut queue: Vec<(usize, usize)> = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).collect();
    queue.extend((0..h).flat_map(|y| [(0, y), (w - 1, y)]));
    while let Some((x, y)) = queue.pop() {
        if outside[y * w + x] || mask[y * w + x] {
            continue;
        }
        outside[y * w + x] = true;
        if x > 0 {
            queue.push((x - 1, y));
        }
        if y > 0 {
            queue.push((x, y - 1));
        }
        if x + 1 < w {
            queue.push((x + 1, y));
        }
        if y + 1 < h {
            queue.push((x, y + 1));
        }
    }
    let mut mask: Vec<bool> = outside.iter().map(|o| !o).collect();
    // Her pale clothes at the bottom reach the edge, so fill each lower row across.
    let rows: Vec<usize> = (0..h)
        .filter(|y| mask[y * w..(y + 1) * w].iter().any(|m| *m))
        .collect();
    if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
        let from = first + (last - first) * 58 / 100;
        for y in from..=*last {
            let row = &mut mask[y * w..(y + 1) * w];
            if let (Some(l), Some(r)) = (row.iter().position(|m| *m), row.iter().rposition(|m| *m))
            {
                row[l..=r].fill(true);
            }
        }
    }
    let kept = mask.iter().filter(|m| **m).count();
    // If that took nearly everything or nearly nothing, the picture wasn't what was expected.
    if kept * 10 < w * h || kept * 10 > w * h * 9 {
        return icon.clone();
    }
    let soft = grow(&mask, w, h, 1, true);
    let mut out = icon.clone();
    for (x, y, p) in out.enumerate_pixels_mut() {
        let i = y as usize * w + x as usize;
        p.0[3] = if mask[i] {
            p.0[3]
        } else if soft[i] {
            p.0[3] / 3
        } else {
            0
        };
    }
    out
}

/// Spreads (`outwards`) or shrinks a mask by `n` pixels.
fn grow(mask: &[bool], w: usize, h: usize, n: usize, outwards: bool) -> Vec<bool> {
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(n), (x + n).min(w - 1));
            let (y0, y1) = (y.saturating_sub(n), (y + n).min(h - 1));
            let mut any = false;
            let mut all = true;
            for yy in y0..=y1 {
                for xx in x0..=x1 {
                    if mask[yy * w + xx] {
                        any = true;
                    } else {
                        all = false;
                    }
                }
            }
            out[y * w + x] = if outwards { any } else { all };
        }
    }
    out
}

/// How far apart the tips of her ears are in the game's window.
const EAR_GAP: f32 = 63.0;
/// Over how many pixels the top of her ears fades in.
const EAR_FADE: f32 = 22.0;

/// How far apart the tips of her ears are in a picture, and where their middle is.
fn ears(art: &RgbaImage, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> Option<(f32, f32)> {
    let reach = (y1 - y0) as f32 * 0.1;
    let tops: Vec<Option<u32>> = (x0..=x1)
        .map(|x| (y0..=y1).find(|&y| art.get_pixel(x, y).0[3] > 100))
        .collect();
    let mut groups: Vec<(f32, u32)> = Vec::new();
    let mut last = None;
    for (i, top) in tops.iter().enumerate() {
        if top.is_none_or(|t| (t - y0) as f32 > reach) {
            continue;
        }
        let x = (x0 as usize + i) as f32;
        match (last, groups.last_mut()) {
            (Some(prev), Some((sum, n))) if i - prev <= 3 => {
                *sum += x;
                *n += 1;
            }
            _ => groups.push((x, 1)),
        }
        last = Some(i);
    }
    let (first, end) = (groups.first()?, groups.last()?);
    let (l, r) = (first.0 / first.1 as f32, end.0 / end.1 as f32);
    (groups.len() >= 2 && r - l > 8.0).then_some((r - l, (l + r) / 2.0))
}

/// The corners of the part of a picture that isn't see-through.
fn visible_box(image: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let mut found: Option<(u32, u32, u32, u32)> = None;
    for (x, y, p) in image.enumerate_pixels() {
        if p.0[3] > 40 {
            let b = found.get_or_insert((x, y, x, y));
            *b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
    }
    found
}

/// A line of some thickness through points.
fn stroke(c: &mut Canvas, points: &[(f32, f32)], width: f32, color: Color) {
    for pair in points.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt();
        let (nx, ny) = (-dy / len * width / 2.0, dx / len * width / 2.0);
        c.polygon(
            &[
                (x0 + nx, y0 + ny),
                (x1 + nx, y1 + ny),
                (x1 - nx, y1 - ny),
                (x0 - nx, y0 - ny),
            ],
            color,
        );
    }
    for &(x, y) in points {
        c.circle(x, y, width / 2.0, color);
    }
}

/// The two chevrons beside the aptitudes: thick, pale inside, with a green edge, half outside the window.
fn arrows(c: &mut Canvas) {
    for side in [-1.0_f32, 1.0] {
        let at = |x: f32, y: f32| if side < 0.0 { (x, y) } else { (PANEL_W - x, y) };
        let shape = [at(25.0, 449.0), at(3.0, 476.0), at(25.0, 503.0)];
        stroke(c, &shape, 18.0, [96, 168, 8, 255]);
        stroke(c, &shape, 14.0, [236, 234, 242, 255]);
        let inner = [at(25.0, 449.5), at(5.0, 474.0)];
        stroke(c, &inner, 6.0, [250, 249, 253, 255]);
        let low = [at(6.0, 479.0), at(25.0, 502.5)];
        stroke(c, &low, 5.0, [218, 214, 228, 255]);
    }
}

fn group_digits(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn stats(c: &mut Canvas, sp: &Sprites, uma: &StableUma, art: &Path) {
    c.sprite(sp.get("stats"), 14.0, 303.0);
    let column = (PANEL_W - 36.0) / 5.0;
    for n in 0..5 {
        let x = 18.0 + n as f32 * column;
        let rank = ranks::stat_rank(uma.stats[n]);
        c.picture(
            &art.join(Icon::Rank(rank.picture).file_name()),
            rect(x + 8.0, STATS_TOP + 37.0, 50.0, 50.0),
            false,
        );
        let number = uma.stats[n].to_string();
        c.digits();
        let w = c.glyph_width(&number, 28.5);
        c.shaded(
            x + 100.0 - w / 2.0,
            STATS_TOP + 60.0,
            28.5,
            1.0,
            ([184, 112, 58, 255], [129, 70, 27, 255]),
            &number,
        );
    }
    c.heavy(false);
}

fn aptitudes(c: &mut Canvas, sp: &Sprites, uma: &StableUma, art: &Path) {
    c.sprite(sp.get("aptitudes"), 44.0, 410.0);
    let Some(a) = &uma.aptitudes else {
        return;
    };
    for (row, grades) in a.groups().iter().enumerate() {
        let middle = 433.0 + row as f32 * 45.0;
        for (i, &grade) in grades.iter().enumerate() {
            let x = 186.0 + i as f32 * 142.7;
            c.picture(
                &art.join(Icon::Grade(grade).file_name()),
                rect(x + 94.0, middle - 15.0, 30.0, 30.0),
                false,
            );
        }
    }
}

/// Brown lettering with the pale halo the game puts round skill names.
fn halo(c: &mut Canvas, x: f32, y: f32, size: f32, text: &str) {
    c.halo_text(x, y, size, BROWN, [255, 255, 255, 215], text);
}

fn plate(
    c: &mut Canvas,
    sp: &Sprites,
    uma: &StableUma,
    skills: &Skills,
    art: &Path,
    (id, x, y): (u32, f32, f32),
) {
    let skill = skills.get(&id);
    let rarity = skill.map_or(1, |s| s.rarity);
    let unique = matches!(rarity, 3 | 4);
    let sprite = match rarity {
        2 => "plate_gold",
        3 | 4 => "plate_rainbow",
        _ => "plate_white",
    };
    c.sprite(sp.get(sprite), x - 2.0, y - 2.0);
    if let Some(skill) = skill {
        c.picture(
            &art.join(Icon::Skill(skill.icon).file_name()),
            rect(x + 7.0, y + 9.0, 41.0, 41.0),
            false,
        );
    }
    let name = skill.map_or_else(|| format!("Skill {id}"), |s| s.name.clone());
    let (text, suffix) = split_mark(&name);
    let room = if unique { 205.0 } else { 235.0 };
    let size = 21.2;
    let (tx, middle) = (x + 66.0, y + 30.0);
    if c.glyph_width(text, size) > room {
        // Too long for one line: break after as many words as fit.
        let words: Vec<&str> = text.split(' ').collect();
        let mut cut = 1;
        while cut < words.len() && c.glyph_width(&words[..=cut].join(" "), size) <= room {
            cut += 1;
        }
        halo(c, tx, middle - 11.0, size, &words[..cut].join(" "));
        halo(c, tx, middle + 11.0, size, &words[cut..].join(" "));
    } else {
        halo(c, tx, middle, size, text);
        if let Some(m) = suffix {
            let after = tx + c.glyph_width(text, size) + 5.0;
            mark(c, after, middle, size, BROWN, m);
        }
    }
    if let Some(level) = uma.levels.get(&id).filter(|_| unique) {
        let label = format!("Lvl {level}");
        let w = c.glyph_width(&label, 21.2);
        halo(c, x + 363.0 - 14.0 - w, middle, 21.2, &label);
    }
}

/// Draws the window and returns it as a picture with a see-through outside.
pub fn render(uma: &StableUma, umas: &Trainees, skills: &Skills, art: &Path) -> Result<RgbaImage> {
    let sp = Sprites::load();
    let list = ordered(uma, skills);
    let rows = list.len().div_ceil(2).max(1);
    let last_plate = FIRST_PLATE + (rows - 1) as f32 * ROW_STEP;
    let list_bottom = last_plate + PLATE_H + 5.0;
    let button_top = list_bottom + 39.0;
    let height = (button_top + 84.0 + 34.0).round();
    let mut c = Canvas::new((PANEL_W * SCALE) as u32, (height * SCALE) as u32)?;

    c.flat(rect(0.0, 0.0, PANEL_W, height), 14.0, [198, 195, 198, 255]);
    c.flat(
        rect(1.0, 1.0, PANEL_W - 2.0, height - 2.0),
        13.0,
        [226, 225, 226, 255],
    );
    c.flat(
        rect(2.0, 2.0, PANEL_W - 4.0, height - 4.0),
        12.0,
        [250, 251, 250, 255],
    );
    profile(&mut c, &sp, uma, umas);
    c.sprite(sp.get("title"), 0.0, 0.0);
    stats(&mut c, &sp, uma, art);
    aptitudes(&mut c, &sp, uma, art);
    arrows(&mut c);
    c.sprite(sp.get("tabs"), 8.0, 559.0);

    c.flat(
        rect(9.0, LIST_TOP, PANEL_W - 18.0, list_bottom - LIST_TOP),
        8.0,
        [242, 243, 242, 255],
    );
    for (n, &id) in list.iter().enumerate() {
        let (col, row) = (n % 2, n / 2);
        plate(
            &mut c,
            &sp,
            uma,
            skills,
            art,
            (
                id,
                24.0 + col as f32 * 378.0,
                FIRST_PLATE + row as f32 * ROW_STEP,
            ),
        );
    }
    c.sprite(sp.get("close"), 229.0, button_top - 7.0);
    // Pictures cut from the screenshots bring their corners along; trim them to the window's shape.
    let window = rect(0.0, 0.0, PANEL_W * SCALE, height * SCALE);
    for (x, y, pixel) in c.image.enumerate_pixels_mut() {
        let wx = x as i32 - MARGIN;
        if (0..(PANEL_W * SCALE) as i32).contains(&wx) {
            let keep = inside(window, 13.0 * SCALE, wx as f32 + 0.5, y as f32 + 0.5);
            pixel.0[3] = (f32::from(pixel.0[3]) * keep) as u8;
        }
    }
    Ok(c.image)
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
