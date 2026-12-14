use egui::RichText;

use crate::core::app_state::AppState;
use crate::core::events::{AppEvent, EventBus};
use crate::ui::theme::ThemePalette;

/// Renders a reusable modal confirmation dialog for destructive actions.
pub fn render_confirm_dialog(ctx: &egui::Context, state: &mut AppState, events: &mut EventBus) {
    let Some(dialog) = state.confirm_dialog.clone() else {
        return;
    };
    let p = ThemePalette::for_mode(state.theme);

    let mut close_dialog = false;
    let mut confirmed = false;

    egui::Window::new(&dialog.title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .fixed_size(egui::vec2(380.0, 140.0))
        .show(ctx, |ui| {
            ui.label(RichText::new(&dialog.message).color(p.text_primary));
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let confirm_btn = egui::Button::new(
                        RichText::new(&dialog.confirm_label).color(p.error).strong(),
                    );
                    if ui.add(confirm_btn).clicked() {
                        confirmed = true;
                        close_dialog = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close_dialog = true;
                    }
                });
            });
        });

    if confirmed {
        events.publish(AppEvent::ConfirmActionExecuted(dialog.action));
    }
    if close_dialog {
        state.confirm_dialog = None;
    }
}
