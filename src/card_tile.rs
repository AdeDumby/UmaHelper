//! One card drawn the way the game lays it out: frame by rarity, rarity at the
//! top left, type at the top right, limit break and level along the bottom.
//! Frame, badge and icon are the game's once downloaded; until then they are
//! drawn here. The limit break diamonds are in `assets/textures`.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Mesh, Painter, Rect, Response, Sense, Shape,
    Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::cards::{Card, Kind, Owned};

const FRAME: f32 = 4.0;

/// The wiki's framed pictures are 360 by 480 with see-through margins; these
/// are the edges of the card inside one.
const PICTURE: [f32; 2] = [360.0, 480.0];
const BODY_MIN: [f32; 2] = [10.0, 5.0];
const BODY_MAX: [f32; 2] = [351.0, 467.0];

/// The picture inside the card's frame, as parts of the card's width: how far
/// in from each side and from the bottom, and how round its corners are.
const INSET: f32 = 9.0 / 341.0;
const INSET_BOTTOM: f32 = 11.0 / 341.0;
const ROUND: f32 = 0.08;

/// Height of a tile for each unit of width, as for the cards.
pub const ASPECT: f32 = (BODY_MAX[1] - BODY_MIN[1]) / (BODY_MAX[0] - BODY_MIN[0]);

/// Whatever has been downloaded for one tile.
pub struct Pictures<'a> {
    pub card: Option<&'a egui::TextureHandle>,
    pub rarity: Option<egui::TextureHandle>,
    pub kind: Option<egui::TextureHandle>,
    pub diamond_full: egui::TextureHandle,
    pub diamond_empty: egui::TextureHandle,
}

pub fn show(
    ui: &mut Ui,
    width: f32,
    card: &Card,
    owned: Option<Owned>,
    pictures: &Pictures,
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
        bottom_band(&painter, rect, owned, pictures);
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
fn bottom_band(painter: &Painter, card: Rect, owned: Owned, pictures: &Pictures) {
    let width = card.width();
    let inner = Rect::from_min_max(
        pos2(card.left() + width * INSET, card.top()),
        pos2(
            card.right() - width * INSET,
            card.bottom() - width * INSET_BOTTOM,
        ),
    );
    let height = width * 0.17;
    let band = Rect::from_min_max(pos2(inner.left(), inner.bottom() - height), inner.max);
    let corner = (width * ROUND).round() as u8;
    let corners = CornerRadius {
        sw: corner,
        se: corner,
        ..CornerRadius::ZERO
    };
    painter.rect_filled(band, corners, Color32::from_white_alpha(185));
    let step = width * 0.118;
    // The diamond pictures are 60 by 76.
    let size = vec2(step, step * 76.0 / 60.0);
    for n in 0..4u8 {
        let centre = pos2(
            band.left() + 1.0 + step * (f32::from(n) + 0.5),
            band.center().y,
        );
        let texture = if n < owned.limit_break {
            &pictures.diamond_full
        } else {
            &pictures.diamond_empty
        };
        image(
            painter,
            texture,
            Rect::from_center_size(centre, size),
            Color32::WHITE,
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
