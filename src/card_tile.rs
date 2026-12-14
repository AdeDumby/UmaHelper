//! One card drawn the way the game lays it out: frame by rarity, rarity at the
//! top left, type at the top right, limit break and level along the bottom.
//! Frame, badge and icon are the game's once downloaded; until then they are
//! drawn here. The limit break diamonds are always drawn here.

use eframe::egui::{
    self, Align2, Color32, FontId, Mesh, Painter, Rect, Response, Sense, Shape, Stroke, StrokeKind,
    Ui, pos2, vec2,
};

use crate::cards::{Card, Kind, Owned};

const FRAME: f32 = 4.0;

/// The wiki's framed pictures are 360 by 480 with see-through margins; these
/// are the edges of the card inside one.
const PICTURE: [f32; 2] = [360.0, 480.0];
const BODY_MIN: [f32; 2] = [10.0, 5.0];
const BODY_MAX: [f32; 2] = [351.0, 467.0];

/// Height of a tile for each unit of width, as for the cards.
pub const ASPECT: f32 = (BODY_MAX[1] - BODY_MIN[1]) / (BODY_MAX[0] - BODY_MIN[0]);

/// Whatever has been downloaded for one tile.
pub struct Pictures<'a> {
    pub card: Option<&'a egui::TextureHandle>,
    pub rarity: Option<egui::TextureHandle>,
    pub kind: Option<egui::TextureHandle>,
}

pub fn show(
    ui: &mut Ui,
    width: f32,
    card: &Card,
    owned: Option<Owned>,
    pictures: &Pictures,
    selected: bool,
) -> Response {
    let size = vec2(width, width * ASPECT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    // Cards you don't have are grayed out, like Umas.
    let tint = if owned.is_some() {
        Color32::WHITE
    } else {
        Color32::from_gray(105)
    };
    let painter = ui.painter_at(rect.expand(6.0));
    let inner = rect.shrink(FRAME);
    match pictures.card {
        Some(texture) => image(&painter, texture, around(rect), tint),
        None => {
            frame(&painter, rect, card.rarity);
            painter.rect_filled(inner, 2.0, Color32::from_rgb(58, 62, 80));
            let font = FontId::proportional(13.0);
            let name = painter.layout(
                card.character.clone(),
                font,
                Color32::WHITE,
                inner.width() - 8.0,
            );
            let at = inner.center() - name.size() / 2.0;
            painter.galley(at, name, Color32::WHITE);
            if owned.is_none() {
                painter.rect_filled(rect, 6.0, Color32::from_black_alpha(150));
            }
        }
    }

    let side = width * 0.23;
    match &pictures.rarity {
        Some(texture) => {
            let at = rect.min + vec2(width * 0.025, -width * 0.015);
            image(
                &painter,
                texture,
                Rect::from_min_size(at, vec2(side, side)),
                tint,
            );
        }
        None => {
            let (label, color) = match card.rarity {
                3 => ("SSR", Color32::from_rgb(128, 92, 214)),
                2 => ("SR", Color32::from_rgb(184, 134, 20)),
                _ => ("R", Color32::from_rgb(110, 114, 132)),
            };
            let at = Rect::from_min_size(rect.min + vec2(2.0, 2.0), vec2(34.0, 19.0));
            badge(&painter, at, color, label);
        }
    }

    let side = width * 0.2;
    match &pictures.kind {
        Some(texture) => {
            let at = pos2(rect.right() - side, rect.top());
            image(
                &painter,
                texture,
                Rect::from_min_size(at, vec2(side, side)),
                tint,
            );
        }
        None => {
            let (label, color) = type_badge(card.kind);
            let at = pos2(rect.right() - 30.0, rect.top() + 2.0);
            badge(
                &painter,
                Rect::from_min_size(at, vec2(28.0, 26.0)),
                color,
                label,
            );
        }
    }

    if let Some(owned) = owned {
        bottom_band(&painter, inner, owned);
    }
    if selected {
        let outline = Stroke::new(3.0, Color32::from_rgb(120, 220, 60));
        painter.rect_stroke(rect, width * 0.09, outline, StrokeKind::Outside);
    }
    response
}

/// Where to draw a framed picture so that its card fills `rect`.
fn around(rect: Rect) -> Rect {
    let scale = rect.width() / (BODY_MAX[0] - BODY_MIN[0]);
    let min = rect.min - vec2(BODY_MIN[0], BODY_MIN[1]) * scale;
    Rect::from_min_size(min, vec2(PICTURE[0], PICTURE[1]) * scale)
}

fn image(painter: &Painter, texture: &egui::TextureHandle, at: Rect, tint: Color32) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(texture.id(), at, uv, tint);
}

pub fn type_badge(kind: Kind) -> (&'static str, Color32) {
    match kind {
        Kind::Speed => ("SPD", Color32::from_rgb(40, 150, 235)),
        Kind::Stamina => ("STA", Color32::from_rgb(235, 90, 70)),
        Kind::Power => ("PWR", Color32::from_rgb(240, 150, 30)),
        Kind::Guts => ("GUT", Color32::from_rgb(230, 80, 150)),
        Kind::Wit => ("WIT", Color32::from_rgb(40, 170, 120)),
        Kind::Pal => ("PAL", Color32::from_rgb(215, 160, 20)),
        Kind::Group => ("GRP", Color32::from_rgb(90, 180, 60)),
    }
}

fn badge(painter: &Painter, rect: Rect, color: Color32, label: &str) {
    painter.rect_filled(rect, 6.0, color);
    let outline = Stroke::new(1.5, Color32::WHITE);
    painter.rect_stroke(rect, 6.0, outline, StrokeKind::Inside);
    let font = FontId::proportional(11.0);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        Color32::WHITE,
    );
}

/// Rainbow for SSR, gold for SR, silver for R.
fn frame(painter: &Painter, rect: Rect, rarity: u8) {
    if rarity < 3 {
        let color = if rarity == 2 {
            Color32::from_rgb(240, 196, 70)
        } else {
            Color32::from_rgb(178, 182, 198)
        };
        painter.rect_filled(rect, 6.0, color);
        return;
    }
    let mut mesh = Mesh::default();
    let corners = [
        (rect.left_top(), Color32::from_rgb(255, 130, 220)),
        (rect.right_top(), Color32::from_rgb(110, 225, 255)),
        (rect.right_bottom(), Color32::from_rgb(180, 255, 140)),
        (rect.left_bottom(), Color32::from_rgb(190, 140, 255)),
    ];
    for (at, color) in corners {
        mesh.colored_vertex(at, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Four diamonds for the limit break, then the level.
fn bottom_band(painter: &Painter, inner: Rect, owned: Owned) {
    let width = inner.width();
    let height = width * 0.14;
    let band = Rect::from_min_max(pos2(inner.left(), inner.bottom() - height), inner.max);
    painter.rect_filled(band, 0.0, Color32::from_white_alpha(215));
    let step = width * 0.118;
    for n in 0..4u8 {
        let centre = pos2(
            band.left() + 1.0 + step * (f32::from(n) + 0.5),
            band.center().y,
        );
        diamond(
            painter,
            centre,
            vec2(step * 0.5, height * 0.55),
            n < owned.limit_break,
        );
    }
    let font = FontId::proportional((width * 0.14).clamp(10.0, 24.0));
    let at = pos2(band.right() - 3.0, band.center().y);
    let brown = Color32::from_rgb(132, 72, 24);
    let text = format!("Lvl {}", owned.level);
    // Drawn twice, slightly apart, to make it bold.
    painter.text(at, Align2::RIGHT_CENTER, &text, font.clone(), brown);
    painter.text(
        at - vec2(0.6, 0.0),
        Align2::RIGHT_CENTER,
        &text,
        font,
        brown,
    );
}

/// A cut gem: white rim, then four facets.
fn diamond(painter: &Painter, centre: egui::Pos2, half: egui::Vec2, filled: bool) {
    let corners = |scale: f32| {
        [
            centre + vec2(0.0, -half.y * scale),
            centre + vec2(half.x * scale, 0.0),
            centre + vec2(0.0, half.y * scale),
            centre + vec2(-half.x * scale, 0.0),
        ]
    };
    let shape = |points: &[egui::Pos2], color| {
        painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
    };
    let edge = if filled {
        Color32::from_rgb(40, 130, 160)
    } else {
        Color32::from_rgb(120, 120, 124)
    };
    shape(&corners(1.08), edge);
    shape(&corners(0.93), Color32::WHITE);
    let [top, right, bottom, left] = corners(0.72);
    let facets = if filled {
        [
            (top, left, Color32::from_rgb(150, 240, 245)),
            (top, right, Color32::from_rgb(60, 205, 230)),
            (bottom, left, Color32::from_rgb(40, 190, 220)),
            (bottom, right, Color32::from_rgb(20, 150, 200)),
        ]
    } else {
        [
            (top, left, Color32::from_gray(185)),
            (top, right, Color32::from_gray(165)),
            (bottom, left, Color32::from_gray(160)),
            (bottom, right, Color32::from_gray(145)),
        ]
    };
    for (a, b, color) in facets {
        shape(&[centre, a, b], color);
    }
}
