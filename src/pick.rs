//! Items for the drop-down lists, which jump to what is being typed: open a
//! list, type "me" and it scrolls to the first entry starting with those
//! letters and marks it; Enter takes it.

use eframe::egui::{self, Align, Event, Key, Order, Response};

/// What has been typed in an open list.
#[derive(Clone, Default)]
struct Typed {
    text: String,
    /// When the last letter came.
    at: f64,
    frame: u64,
    /// Whether this frame brought a change, so the list scrolls once.
    changed: bool,
    enter: bool,
    /// Whether an entry has been marked this frame already.
    marked: bool,
}

pub trait Pick {
    /// Like `selectable_value`, but also follows what is typed while the
    /// list is open.
    fn pick<T: PartialEq>(
        &mut self,
        current: &mut T,
        value: T,
        label: impl Into<String>,
    ) -> Response;
}

impl Pick for egui::Ui {
    fn pick<T: PartialEq>(
        &mut self,
        current: &mut T,
        value: T,
        label: impl Into<String>,
    ) -> Response {
        let label = label.into();
        let selected = *current == value;
        // Only lists that float over the page listen to the keyboard.
        let floating = self.layer_id().order != Order::Middle;
        let mut hit = false;
        let mut take = false;
        if floating {
            let id = self.make_persistent_id("typed");
            let mut typed: Typed = self.data_mut(|d| d.get_temp(id)).unwrap_or_default();
            let frame = self.ctx().cumulative_frame_nr();
            if typed.frame != frame {
                let now = self.input(|i| i.time);
                typed.frame = frame;
                typed.marked = false;
                typed.changed = false;
                if now - typed.at > 1.5 {
                    typed.text.clear();
                }
                let events = self.input(|i| i.events.clone());
                for event in events {
                    match event {
                        Event::Text(text) if !text.chars().any(char::is_control) => {
                            typed.text.push_str(&text);
                            typed.at = now;
                            typed.changed = true;
                        }
                        Event::Key {
                            key: Key::Backspace,
                            pressed: true,
                            ..
                        } => {
                            typed.text.pop();
                            typed.at = now;
                            typed.changed = true;
                        }
                        _ => {}
                    }
                }
                typed.enter = self.input(|i| i.key_pressed(Key::Enter));
            }
            let wanted = typed.text.trim().to_lowercase();
            if !wanted.is_empty() && !typed.marked && label.to_lowercase().starts_with(&wanted) {
                typed.marked = true;
                hit = true;
                take = typed.enter;
            }
            let scroll = hit && typed.changed;
            self.data_mut(|d| d.insert_temp(id, typed));
            let mut response = self.selectable_label(selected || hit, label);
            if scroll {
                response.scroll_to_me(Some(Align::Center));
            }
            if (response.clicked() || take) && !selected {
                *current = value;
                response.mark_changed();
                if take {
                    self.close();
                }
            }
            return response;
        }
        let mut response = self.selectable_label(selected, label);
        if response.clicked() && !selected {
            *current = value;
            response.mark_changed();
        }
        response
    }
}
