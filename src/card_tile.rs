//! One card drawn the way the game lays it out: frame by rarity, rarity at the
//! top left, type at the top right, limit break and level along the bottom.
//! The badges are drawn here, not copied from the game.

use eframe::egui::{
    self, Align2, Color32, FontId, Mesh, Painter, Rect, Response, Sense, Shape, Stroke, StrokeKind,
    Ui, pos2, vec2,
};

use crate::cards::{Card, Kind, Owned};

const FRAME: f32 = 4.0;

/// Height of a tile for each unit of width, as for the card pictures.
pub const ASPECT: f32 = 4.0 / 3.0;

pub fn show(
    ui: &mut Ui,
    width: f32,
    card: &Card,
    owned: Option<Owned>,
    picture: Option<&egui::TextureHandle>,
    selected: bool,
) -> Response {
    let size = vec2(width, width * ASPECT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter_at(rect.expand(3.0));
    frame(&painter, rect, card.rarity);
    let inner = rect.shrink(FRAME);
    match picture {
        Some(texture) => {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(texture.id(), inner, uv, Color32::WHITE);
        }
        None => {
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
        }
    }
    if owned.is_none() {
        // Grayed out, like Umas you don't have.
        painter.rect_filled(rect, 4.0, Color32::from_black_alpha(150));
    }

    let (label, color) = match card.rarity {
        3 => ("SSR", Color32::from_rgb(128, 92, 214)),
        2 => ("SR", Color32::from_rgb(184, 134, 20)),
        _ => ("R", Color32::from_rgb(110, 114, 132)),
    };
    let rarity = Rect::from_min_size(rect.min + vec2(2.0, 2.0), vec2(34.0, 19.0));
    badge(&painter, rarity, color, label);

    let (label, color) = type_badge(card.kind);
    let kind = Rect::from_min_size(
        pos2(rect.right() - 30.0, rect.top() + 2.0),
        vec2(28.0, 26.0),
    );
    badge(&painter, kind, color, label);

    if let Some(owned) = owned {
        bottom_band(&painter, inner, owned);
    }
    if selected {
        let outline = Stroke::new(3.0, Color32::from_rgb(120, 220, 60));
        painter.rect_stroke(rect, 6.0, outline, StrokeKind::Outside);
    }
    response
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
    let band = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 20.0), inner.max);
    painter.rect_filled(band, 0.0, Color32::from_white_alpha(225));
    let step = (band.width() * 0.12).min(14.0);
    for n in 0..4u8 {
        let centre = pos2(
            band.left() + 3.0 + step / 2.0 + f32::from(n) * step,
            band.center().y,
        );
        let fill = if n < owned.limit_break {
            Color32::from_rgb(40, 190, 230)
        } else {
            Color32::from_rgb(180, 180, 190)
        };
        let (w, h) = (step * 0.45, 7.0);
        let points = vec![
            centre + vec2(0.0, -h),
            centre + vec2(w, 0.0),
            centre + vec2(0.0, h),
            centre + vec2(-w, 0.0),
        ];
        painter.add(Shape::convex_polygon(points, fill, Stroke::NONE));
    }
    let font = FontId::proportional((band.width() * 0.12).clamp(11.0, 15.0));
    painter.text(
        pos2(band.right() - 3.0, band.center().y),
        Align2::RIGHT_CENTER,
        format!("Lvl {}", owned.level),
        font,
        Color32::from_rgb(90, 60, 40),
    );
}
