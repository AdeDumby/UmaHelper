//! A list with its scrollbar on the left. egui only draws one on the right.

use eframe::egui::{self, Sense, Ui, pos2, scroll_area::ScrollBarVisibility, vec2};

const BAR_WIDTH: f32 = 12.0;
const MIN_HANDLE: f32 = 24.0;

#[derive(Default)]
pub struct LeftScroll {
    /// Where a drag on the bar asked to scroll to.
    jump_to: Option<f32>,
}

impl LeftScroll {
    /// Shows `rows` rows of one height, drawing only the visible ones.
    pub fn show_rows(
        &mut self,
        ui: &mut Ui,
        row_height: f32,
        rows: usize,
        add_rows: impl FnOnce(&mut Ui, std::ops::Range<usize>),
    ) {
        ui.horizontal_top(|ui| {
            let height = ui.available_height();
            let (track, response) =
                ui.allocate_exact_size(vec2(BAR_WIDTH, height), Sense::click_and_drag());

            let mut area = egui::ScrollArea::vertical()
                .auto_shrink(false)
                .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden);
            if let Some(offset) = self.jump_to.take() {
                area = area.vertical_scroll_offset(offset);
            }
            let output = ui
                .vertical(|ui| area.show_rows(ui, row_height, rows, add_rows))
                .inner;

            let visible = output.inner_rect.height();
            let hidden = output.content_size.y - visible;
            if hidden <= 0.0 {
                return;
            }
            let handle = (track.height() * visible / output.content_size.y).max(MIN_HANDLE);
            let travel = (track.height() - handle).max(1.0);
            if let Some(pointer) = response.interact_pointer_pos() {
                // The handle's middle follows the pointer.
                let along = (pointer.y - track.top() - handle / 2.0) / travel;
                self.jump_to = Some(along.clamp(0.0, 1.0) * hidden);
                ui.ctx().request_repaint();
            }
            let top =
                track.top() + travel * (output.state.clamped_offset().y / hidden).clamp(0.0, 1.0);
            let bar = egui::Rect::from_min_size(pos2(track.left() + 2.0, top), vec2(8.0, handle));
            let style = ui.style().interact(&response);
            ui.painter()
                .rect_filled(track, 4.0, ui.visuals().extreme_bg_color);
            ui.painter().rect_filled(bar, 4.0, style.fg_stroke.color);
        });
    }
}
