//! Draws one Uma as the game's "Umamusume Details" window, with every skill
//! listed, as a picture. Nothing is taken from a screen: it is drawn from what
//! the stable has kept, with the game's own letters and icons from the art
//! folder (a missing one is simply left blank).

use std::path::Path;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use anyhow::{Context, Result};
use image::{DynamicImage, Rgba, RgbaImage, imageops::FilterType};

use crate::{
    art::Icon,
    ranks,
    skills::Skills,
    stable::{STATS, StableUma},
    trainees::{GROUPS, Trainees},
};

/// Everything is laid out in the game window's own pixels, then drawn at `SCALE` times.
const SCALE: f32 = 2.0;
const FONT: &[u8] = include_bytes!("../assets/fonts/MPLUSRounded1c-Bold-latin.ttf");
const HEAVY: &[u8] = include_bytes!("../assets/fonts/MPLUSRounded1c-ExtraBold-latin.ttf");
/// The game's lettering is narrower than the stand-in font, so letters are drawn this much taller.
const TALL: f32 = 1.1;

type Color = [u8; 4];

const BROWN: Color = [121, 64, 22, 255];
const GREEN: Color = [120, 205, 10, 255];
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
    font: FontRef<'static>,
    body: FontRef<'static>,
    heavy: FontRef<'static>,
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
            body: FontRef::try_from_slice(FONT).context("the font")?,
            heavy: FontRef::try_from_slice(HEAVY).context("the heavy font")?,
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
            y: base * TALL,
        }
    }

    /// Switches between the regular lettering and the heavier one.
    fn heavy(&mut self, on: bool) {
        self.font = if on {
            self.heavy.clone()
        } else {
            self.body.clone()
        };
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

    fn centered(&mut self, cx: f32, y: f32, size: f32, color: Color, text: &str) {
        let width = self.glyph_width(text, size);
        self.text(cx - width / 2.0, y, size, color, text);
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

/// The game's own window, in the pixels of the screenshots it was measured on.
const PANEL_W: f32 = 792.0;
const TITLE_H: f32 = 68.0;
const PROFILE_BOTTOM: f32 = 294.0;
const STATS_TOP: f32 = 307.0;
const TABS_TOP: f32 = 563.0;
const LIST_TOP: f32 = 628.0;
const PLATE_W: f32 = 363.0;
const PLATE_H: f32 = 59.0;
const ROW_STEP: f32 = 83.7;
const LIST_PAD: f32 = 14.0;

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

    /// A convex shape with a coloured edge: the edge colour first, then the fill shrunk inside it.
    fn edged(&mut self, points: &[(f32, f32)], fill: Color, edge: Color, inset: f32) {
        self.polygon(points, edge);
        let n = points.len() as f32;
        let (cx, cy) = points
            .iter()
            .fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n));
        let reach = points
            .iter()
            .map(|p| ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt())
            .fold(0.0, f32::max);
        let k = ((reach - inset) / reach).max(0.1);
        let inner: Vec<(f32, f32)> = points
            .iter()
            .map(|p| (cx + (p.0 - cx) * k, cy + (p.1 - cy) * k))
            .collect();
        self.polygon(&inner, fill);
    }

    /// A box shaded through several colours from its left to its right.
    fn stops(&mut self, r: Rect, radius: f32, stops: &[(f32, Color)]) {
        let r2 = Rect {
            x: r.x * SCALE,
            y: r.y * SCALE,
            w: r.w * SCALE,
            h: r.h * SCALE,
        };
        let radius = radius * SCALE;
        for py in (r2.y.floor() as i32 - 1)..(r2.y + r2.h).ceil() as i32 + 1 {
            for px in (r2.x.floor() as i32 - 1)..(r2.x + r2.w).ceil() as i32 + 1 {
                let c = inside(r2, radius, px as f32 + 0.5, py as f32 + 0.5);
                if c > 0.0 {
                    let t = ((px as f32 - r2.x) / r2.w).clamp(0.0, 1.0);
                    let k = stops
                        .iter()
                        .position(|s| s.0 >= t)
                        .unwrap_or(stops.len() - 1);
                    let color = if k == 0 {
                        stops[0].1
                    } else {
                        let (a, b) = (stops[k - 1], stops[k]);
                        mix(a.1, b.1, (t - a.0) / (b.0 - a.0).max(0.001))
                    };
                    self.blend(px, py, color, c);
                }
            }
        }
    }

    /// A box shaded from one side to the other.
    fn sideways(&mut self, r: Rect, radius: f32, left: Color, right: Color) {
        let r2 = Rect {
            x: r.x * SCALE,
            y: r.y * SCALE,
            w: r.w * SCALE,
            h: r.h * SCALE,
        };
        let radius = radius * SCALE;
        for py in (r2.y.floor() as i32 - 1)..(r2.y + r2.h).ceil() as i32 + 1 {
            for px in (r2.x.floor() as i32 - 1)..(r2.x + r2.w).ceil() as i32 + 1 {
                let c = inside(r2, radius, px as f32 + 0.5, py as f32 + 0.5);
                if c > 0.0 {
                    let t = (px as f32 - r2.x) / r2.w;
                    self.blend(px, py, mix(left, right, t), c);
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

/// The slanted pencil and the leaf-topped carrot are shapes with no picture
/// to take from the game, so they are drawn here.
fn rotated(points: &[(f32, f32)], cx: f32, cy: f32, degrees: f32) -> Vec<(f32, f32)> {
    let (s, c) = degrees.to_radians().sin_cos();
    points
        .iter()
        .map(|&(x, y)| (cx + x * c - y * s, cy + x * s + y * c))
        .collect()
}

fn title_bar(c: &mut Canvas) {
    c.round(
        rect(0.0, 0.0, PANEL_W, TITLE_H + 14.0),
        14.0,
        [164, 227, 20, 255],
        [122, 201, 18, 255],
    );
    // The diamond lattice that fades out towards the middle.
    for row in 0..5 {
        for col in 0..11 {
            let cx = 8.0 + col as f32 * 18.0 + if row % 2 == 1 { 9.0 } else { 0.0 };
            let cy = 6.0 + row as f32 * 14.0;
            let fade = 1.0 - col as f32 / 11.0;
            let color = [96, 178, 8, (150.0 * fade) as u8];
            c.polygon(
                &[
                    (cx, cy - 8.0),
                    (cx + 8.0, cy),
                    (cx, cy + 8.0),
                    (cx - 8.0, cy),
                ],
                color,
            );
        }
    }
    let width = c.glyph_width("Umamusume Details", 28.0);
    c.edged_text(
        PANEL_W / 2.0 - width / 2.0,
        33.0,
        28.0,
        (WHITE, [86, 150, 10, 255]),
        0.9,
        "Umamusume Details",
    );
}

fn carrot(c: &mut Canvas) {
    let body = rotated(
        &[
            (-9.0, -20.0),
            (9.0, -20.0),
            (4.0, 14.0),
            (0.0, 24.0),
            (-4.0, 14.0),
        ],
        43.0,
        115.0,
        38.0,
    );
    c.edged(&body, [244, 244, 248, 255], [120, 122, 134, 255], 3.0);
    for angle in [-28.0, 0.0, 28.0] {
        let leaf = rotated(
            &[(0.0, -16.0), (-6.0, -28.0), (0.0, -38.0), (6.0, -28.0)],
            43.0 + 4.0,
            115.0 - 8.0,
            38.0 + angle,
        );
        c.edged(&leaf, [226, 228, 234, 255], [120, 122, 134, 255], 2.0);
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

fn profile(c: &mut Canvas, uma: &StableUma, umas: &Trainees) {
    c.round(
        rect(0.0, TITLE_H, PANEL_W, PROFILE_BOTTOM - TITLE_H),
        0.0,
        [222, 219, 213, 255],
        [206, 203, 198, 255],
    );
    // A faint light strip near the bottom of the picture.
    c.flat(rect(293.0, 248.0, 434.0, 27.0), 4.0, [255, 255, 255, 60]);
    carrot(c);

    // Her picture in its gold ring.
    c.circle(152.0, 175.0, 86.0, [236, 178, 36, 255]);
    c.circle(152.0, 175.0, 79.0, [255, 238, 150, 255]);
    c.circle(152.0, 175.0, 73.0, [248, 192, 52, 255]);
    c.cropped(
        &umas.picture(uma.trainee),
        rect(76.0, 99.0, 152.0, 152.0),
        true,
        0.1,
    );
    if let Some(rating) = uma.rating {
        c.flat(rect(72.0, 261.0, 162.0, 30.0), 15.0, [250, 247, 242, 235]);
        c.centered(153.0, 276.0, 21.5, BROWN, &group_digits(rating));
        medal(c, 303.0, 125.0, &ranks::rating_label(rating));
        c.centered(303.0, 179.0, 17.5, BROWN, "Epithet");
    }

    if let Some(t) = umas.get(uma.trainee) {
        c.centered(527.0, 111.0, 21.5, BROWN, &t.title);
        c.centered(527.0, 148.0, 24.7, BROWN, &t.name);
    }
    c.flat(rect(350.0, 176.5, 423.0, 1.2), 0.0, [255, 255, 255, 220]);

    // The epithet ribbon.
    if !uma.epithet.is_empty() {
        let (l, r, t, b) = (363.0, 620.0, 191.0, 228.0);
        c.polygon(
            &[
                (l, t),
                (r, t),
                (r - 12.0, (t + b) / 2.0),
                (r, b),
                (l, b),
                (l + 12.0, (t + b) / 2.0),
            ],
            [196, 120, 0, 255],
        );
        c.polygon(
            &[
                (l + 3.0, t + 3.0),
                (r - 3.0, t + 3.0),
                (r - 14.0, (t + b) / 2.0),
                (r - 3.0, b - 5.0),
                (l + 3.0, b - 5.0),
                (l + 14.0, (t + b) / 2.0),
            ],
            [255, 190, 28, 255],
        );
        c.flat(
            rect(l + 14.0, t + 3.0, r - l - 28.0, 14.0),
            0.0,
            [255, 214, 82, 255],
        );
        {
            let w = c.glyph_width(&uma.epithet, 17.8);
            c.edged_text(
                (l + r) / 2.0 - w / 2.0,
                (t + b) / 2.0 - 2.0,
                17.8,
                (WHITE, [190, 110, 0, 255]),
                0.7,
                &uma.epithet,
            );
        }
    }

    // "Change", the share button and the pencil.
    share(c);
    let change = rect(641.0, 181.0, 134.0, 48.0);
    c.flat(rect(641.0, 184.0, 134.0, 48.0), 24.0, [150, 140, 160, 255]);
    c.flat(change, 24.0, [96, 88, 108, 255]);
    c.round(
        rect(643.0, 183.0, 130.0, 44.0),
        22.0,
        [255, 255, 255, 255],
        [232, 230, 238, 255],
    );
    c.centered(708.0, 205.0, 21.1, BROWN, "Change");
    c.circle(749.0, 270.0, 26.0, [96, 88, 108, 255]);
    c.circle(749.0, 268.0, 24.0, [248, 247, 250, 255]);
    c.circle(749.0, 268.0, 21.0, [112, 98, 100, 255]);
    let pencil = rotated(
        &[
            (-3.5, -12.0),
            (3.5, -12.0),
            (3.5, 6.0),
            (0.0, 12.0),
            (-3.5, 6.0),
        ],
        749.0,
        268.0,
        45.0,
    );
    c.polygon(&pencil, [138, 82, 46, 255]);
    c.polygon(
        &rotated(&[(-3.5, 6.0), (3.5, 6.0), (0.0, 12.0)], 749.0, 268.0, 45.0),
        [244, 214, 160, 255],
    );
}

/// The green button with the share arrow, top right of her picture.
fn share(c: &mut Canvas) {
    let (x, y) = (746.0, 122.0);
    c.circle(x, y + 2.0, 32.0, [60, 120, 10, 255]);
    c.circle(x, y, 32.0, WHITE);
    c.round(
        rect(x - 28.0, y - 28.0, 56.0, 56.0),
        28.0,
        [150, 226, 30, 255],
        [90, 184, 8, 255],
    );
    c.outline(rect(x - 12.0, y - 9.0, 24.0, 20.0), 4.0, 3.0, WHITE);
    c.polygon(
        &[(x + 1.0, y - 14.0), (x + 15.0, y - 3.0), (x + 1.0, y + 8.0)],
        WHITE,
    );
    c.flat(rect(x - 6.0, y - 5.0, 12.0, 5.0), 1.0, WHITE);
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

/// The two green chevrons beside the aptitudes, half outside the window.
fn arrows(c: &mut Canvas) {
    let y = 476.0;
    for (x, step) in [(30.0, -1.0), (762.0, 1.0)] {
        let shape = [(x, y - 36.0), (x + step * 22.0, y), (x, y + 36.0)];
        stroke(c, &shape, 11.0, [104, 160, 20, 255]);
        stroke(c, &shape, 7.0, WHITE);
        stroke(c, &shape, 3.5, [168, 226, 40, 255]);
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

/// The small white pictures beside the five stat names, each drawn in a 26 by 26 box.
fn stat_icon(c: &mut Canvas, n: usize, x: f32, y: f32) {
    let at = |pts: &[(f32, f32)]| -> Vec<(f32, f32)> {
        pts.iter().map(|&(px, py)| (x + px, y + py)).collect()
    };
    let cut = [121, 213, 35, 255];
    match n {
        // Speed: a boot, with the stripes of its sole.
        0 => {
            c.polygon(
                &at(&[
                    (8.0, 1.0),
                    (18.0, 0.0),
                    (19.0, 11.0),
                    (26.0, 15.0),
                    (26.0, 22.0),
                    (1.0, 22.0),
                    (1.0, 14.0),
                    (7.0, 12.0),
                ]),
                WHITE,
            );
            for k in 0..2 {
                let o = k as f32 * 4.0;
                c.polygon(
                    &at(&[
                        (3.0, 16.0 + o),
                        (24.0, 16.0 + o - 1.0),
                        (24.0, 17.2 + o),
                        (3.0, 18.2 + o),
                    ]),
                    cut,
                );
            }
        }
        // Stamina: a heart.
        1 => {
            c.circle(x + 7.5, y + 8.0, 7.0, WHITE);
            c.circle(x + 18.5, y + 8.0, 7.0, WHITE);
            c.polygon(&at(&[(0.8, 10.5), (25.2, 10.5), (13.0, 24.0)]), WHITE);
        }
        // Power: a flexed arm.
        2 => {
            c.polygon(
                &at(&[
                    (2.0, 1.0),
                    (10.0, 0.0),
                    (11.0, 9.0),
                    (16.0, 7.0),
                    (23.0, 10.0),
                    (25.0, 17.0),
                    (20.0, 23.0),
                    (1.0, 23.0),
                ]),
                WHITE,
            );
            c.polygon(
                &at(&[(13.0, 13.0), (19.0, 11.0), (21.0, 16.0), (17.0, 19.0)]),
                cut,
            );
        }
        // Guts: a flame with a hollow in it.
        3 => {
            c.polygon(
                &at(&[
                    (13.0, 0.0),
                    (17.0, 6.0),
                    (22.0, 12.0),
                    (22.0, 18.0),
                    (18.0, 23.0),
                    (13.0, 25.0),
                    (8.0, 23.0),
                    (4.0, 18.0),
                    (4.0, 12.0),
                    (8.0, 8.0),
                    (9.0, 13.0),
                    (12.0, 9.0),
                ]),
                WHITE,
            );
            c.polygon(
                &at(&[
                    (13.0, 12.0),
                    (17.0, 17.0),
                    (16.0, 21.0),
                    (13.0, 22.0),
                    (10.0, 21.0),
                    (9.0, 17.0),
                ]),
                cut,
            );
        }
        // Wit: a mortarboard and its tassel.
        _ => {
            c.polygon(
                &at(&[(13.0, 1.0), (26.0, 8.0), (13.0, 15.0), (0.0, 8.0)]),
                WHITE,
            );
            c.polygon(
                &at(&[
                    (5.0, 12.0),
                    (13.0, 17.0),
                    (21.0, 12.0),
                    (21.0, 19.0),
                    (13.0, 23.0),
                    (5.0, 19.0),
                ]),
                WHITE,
            );
            c.flat(rect(x + 23.0, y + 9.0, 2.0, 10.0), 1.0, WHITE);
        }
    }
}

fn stats(c: &mut Canvas, uma: &StableUma, art: &Path) {
    let outer = rect(18.0, STATS_TOP, PANEL_W - 36.0, 90.0);
    c.flat(outer, 8.0, [255, 255, 255, 255]);
    c.outline(outer, 8.0, 3.0, GREEN);
    let column = outer.w / 5.0;
    c.round(
        rect(18.0, STATS_TOP, outer.w, 31.0),
        8.0,
        [126, 214, 40, 255],
        [116, 208, 30, 255],
    );
    c.flat(
        rect(18.0, STATS_TOP + 14.0, outer.w, 17.0),
        0.0,
        [121, 213, 35, 255],
    );
    for (n, name) in STATS.iter().enumerate() {
        let x = 18.0 + n as f32 * column;
        let group = 24.0 + 7.0 + c.glyph_width(name, 24.0);
        let left = x + (column - group) / 2.0;
        stat_icon(c, n, left, STATS_TOP + 5.0);
        c.text(left + 31.0, STATS_TOP + 16.0, 24.0, WHITE, name);
        if n > 0 {
            // The dotted line between two columns.
            for k in 0..14 {
                c.flat(
                    rect(x - 0.5, STATS_TOP + 33.0 + k as f32 * 4.6, 1.2, 2.6),
                    0.0,
                    [128, 200, 60, 255],
                );
            }
            c.flat(
                rect(x - 0.5, STATS_TOP + 3.0, 1.2, 28.0),
                0.0,
                [94, 200, 24, 255],
            );
        }
        let rank = ranks::stat_rank(uma.stats[n]);
        c.picture(
            &art.join(Icon::Rank(rank.picture).file_name()),
            rect(x + 8.0, STATS_TOP + 37.0, 50.0, 50.0),
            false,
        );
        let number = uma.stats[n].to_string();
        let w = c.glyph_width(&number, 31.0);
        c.shaded(
            x + 99.0 - w / 2.0,
            STATS_TOP + 62.0,
            31.0,
            1.17,
            ([184, 112, 58, 255], [129, 70, 27, 255]),
            &number,
        );
    }
}

fn aptitudes(c: &mut Canvas, uma: &StableUma, art: &Path) {
    let Some(a) = &uma.aptitudes else {
        return;
    };
    for (row, ((label, names), grades)) in GROUPS.iter().zip(a.groups()).enumerate() {
        let middle = 433.0 + row as f32 * 45.0;
        c.centered(106.0, middle, 24.0, BROWN, label);
        for (i, (name, &grade)) in names.iter().zip(grades).enumerate() {
            let x = 186.0 + i as f32 * 142.7;
            let pill = rect(x, middle - 17.5, 134.0, 35.0);
            c.flat(pill, 5.0, [225, 214, 200, 255]);
            c.flat(
                rect(x + 2.0, middle - 15.5, 130.0, 31.0),
                3.5,
                [252, 250, 247, 255],
            );
            let width = c.glyph_width(name, 19.0);
            let left = (x + 50.0 - width / 2.0).max(x + 8.0);
            c.text(left, middle, 19.0, BROWN, name);
            c.picture(
                &art.join(Icon::Grade(grade).file_name()),
                rect(x + 94.0, middle - 15.0, 30.0, 30.0),
                false,
            );
        }
    }
}

fn tabs(c: &mut Canvas) {
    let strip = rect(12.0, TABS_TOP, 767.0, 46.0);
    c.flat(
        rect(12.0, TABS_TOP + 3.0, 767.0, 46.0),
        23.0,
        [186, 180, 192, 255],
    );
    c.flat(strip, 23.0, [150, 146, 158, 255]);
    c.round(
        rect(13.0, TABS_TOP + 1.0, 765.0, 43.0),
        21.5,
        [252, 252, 253, 255],
        [236, 235, 240, 255],
    );
    c.round(
        rect(13.0, TABS_TOP + 1.0, 255.0, 43.0),
        21.5,
        [146, 224, 40, 255],
        [106, 190, 10, 255],
    );
    c.round(
        rect(240.0, TABS_TOP + 1.0, 28.0, 43.0),
        0.0,
        [146, 224, 40, 255],
        [106, 190, 10, 255],
    );
    c.flat(
        rect(268.0, TABS_TOP + 3.0, 1.5, 39.0),
        0.0,
        [200, 198, 206, 255],
    );
    c.flat(
        rect(524.0, TABS_TOP + 3.0, 1.5, 39.0),
        0.0,
        [200, 198, 206, 255],
    );
    let y = TABS_TOP + 23.0;
    c.centered(143.0, y, 22.0, WHITE, "Skills");
    c.centered(396.0, y, 22.0, BROWN, "Inspiration");
    c.centered(647.0, y, 22.0, BROWN, "Career Info");
}

/// Brown lettering with the pale halo the game puts round skill names.
fn halo(c: &mut Canvas, x: f32, y: f32, size: f32, text: &str) {
    for step in 0..16 {
        let a = step as f32 / 16.0 * std::f32::consts::TAU;
        c.text(
            x + a.cos() * 1.3,
            y + a.sin() * 1.3,
            size,
            [255, 255, 255, 215],
            text,
        );
    }
    c.text(x, y, size, BROWN, text);
}

fn plate(c: &mut Canvas, uma: &StableUma, skills: &Skills, art: &Path, id: u32, x: f32, y: f32) {
    let skill = skills.get(&id);
    let rarity = skill.map_or(1, |s| s.rarity);
    let unique = matches!(rarity, 3 | 4);
    let (left, right, edge) = match rarity {
        1 | 5 => (
            [232, 229, 244, 255],
            [188, 185, 214, 255],
            [165, 158, 198, 255],
        ),
        2 => (
            [255, 196, 52, 255],
            [255, 238, 150, 255],
            [226, 160, 40, 255],
        ),
        _ => (
            [255, 210, 236, 255],
            [176, 188, 255, 255],
            [150, 130, 205, 255],
        ),
    };
    if unique {
        // Her own skill glows through the colours of a rainbow.
        let shadow = [
            (0.0, [176, 206, 150, 255]),
            (0.25, [140, 190, 230, 255]),
            (0.55, [160, 150, 225, 255]),
            (1.0, [214, 140, 200, 255]),
        ];
        let rim = [
            (0.0, [186, 236, 96, 255]),
            (0.2, [110, 226, 226, 255]),
            (0.45, [124, 156, 255, 255]),
            (0.75, [190, 130, 250, 255]),
            (1.0, [255, 120, 210, 255]),
        ];
        let fill = [
            (0.0, [226, 247, 168, 255]),
            (0.1, [190, 242, 214, 255]),
            (0.22, [186, 232, 255, 255]),
            (0.4, [198, 206, 255, 255]),
            (0.62, [220, 200, 250, 255]),
            (0.82, [244, 194, 244, 255]),
            (1.0, [255, 176, 222, 255]),
        ];
        c.stops(rect(x, y + 6.0, PLATE_W, PLATE_H), 8.0, &shadow);
        c.stops(rect(x, y, PLATE_W, PLATE_H), 8.0, &rim);
        c.stops(
            rect(x + 2.0, y + 2.0, PLATE_W - 4.0, PLATE_H - 4.0),
            6.5,
            &fill,
        );
    } else {
        c.flat(rect(x, y + 6.0, PLATE_W, PLATE_H), 8.0, edge);
        c.sideways(rect(x, y, PLATE_W, PLATE_H), 8.0, left, right);
    }
    c.flat(
        rect(x + 3.0, y + 1.0, PLATE_W - 6.0, 1.5),
        0.75,
        [255, 255, 255, 120],
    );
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
    let size = 18.0;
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
        let w = c.glyph_width(&label, 18.0);
        halo(c, x + PLATE_W - 14.0 - w, middle, 18.0, &label);
    }
}

fn close_button(c: &mut Canvas, top: f32) {
    let b = rect(237.0, top, 318.0, 84.0);
    c.flat(rect(b.x, b.y + 5.0, b.w, b.h), 16.0, [170, 164, 190, 255]);
    c.flat(b, 16.0, [86, 80, 112, 255]);
    c.round(
        rect(b.x + 2.0, b.y + 2.0, b.w - 4.0, b.h - 4.0),
        14.0,
        [255, 255, 255, 255],
        [228, 226, 234, 255],
    );
    // The lighter slanted band on its right.
    c.polygon(
        &[
            (b.x + 210.0, b.y + 3.0),
            (b.x + b.w - 16.0, b.y + 3.0),
            (b.x + b.w - 3.0, b.y + 16.0),
            (b.x + b.w - 3.0, b.y + b.h - 5.0),
            (b.x + 150.0, b.y + b.h - 5.0),
        ],
        [255, 255, 255, 140],
    );
    c.centered(396.0, top + 44.0, 29.0, BROWN, "Close");
}

/// Draws the window and returns it as a picture with a see-through outside.
pub fn render(uma: &StableUma, umas: &Trainees, skills: &Skills, art: &Path) -> Result<RgbaImage> {
    let list = ordered(uma, skills);
    let rows = list.len().div_ceil(2).max(1);
    let list_height = LIST_PAD + rows as f32 * ROW_STEP - (ROW_STEP - PLATE_H - 6.0) + 6.0;
    let button_top = LIST_TOP + list_height + 39.0;
    let height = button_top + 84.0 + 34.0;
    let mut c = Canvas::new((PANEL_W * SCALE) as u32, (height * SCALE) as u32)?;

    // The window and its edge.
    c.flat(rect(0.0, 0.0, PANEL_W, height), 14.0, [198, 195, 198, 255]);
    c.flat(
        rect(1.0, 1.0, PANEL_W - 2.0, height - 2.0),
        13.0,
        [226, 225, 226, 255],
    );
    c.flat(rect(2.0, 2.0, PANEL_W - 4.0, height - 4.0), 12.0, WHITE);
    title_bar(&mut c);
    profile(&mut c, uma, umas);
    stats(&mut c, uma, art);
    aptitudes(&mut c, uma, art);
    arrows(&mut c);
    tabs(&mut c);

    c.flat(
        rect(12.0, LIST_TOP, PANEL_W - 24.0, list_height),
        8.0,
        [242, 243, 242, 255],
    );
    for (n, &id) in list.iter().enumerate() {
        let (col, row) = (n % 2, n / 2);
        plate(
            &mut c,
            uma,
            skills,
            art,
            id,
            24.0 + col as f32 * 378.0,
            LIST_TOP + LIST_PAD + row as f32 * ROW_STEP,
        );
    }
    close_button(&mut c, button_top);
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
