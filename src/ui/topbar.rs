use egui::{CornerRadius, Frame, Margin, RichText, Sense, Stroke, Vec2};

use crate::core::app_state::AppState;
use crate::core::events::{AppEvent, EventBus};
use crate::core::navigation::module_ids;
use crate::ui::components::vector_icon::paint_icon;
use crate::ui::theme::ThemeColors;

pub fn render_topbar(ctx: &egui::Context, state: &mut AppState, events: &mut EventBus) {
    let frame = Frame::new()
        .fill(ThemeColors::BG_MAIN)
        .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
        .inner_margin(Margin::symmetric(12, 6));

    egui::TopBottomPanel::top("top_nav_bar")
        .exact_height(44.0)
        .frame(frame)
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                // Sidebar toggle button
                let (toggle_rect, toggle_resp) =
                    ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                if toggle_resp.hovered() {
                    ui.painter().rect_filled(
                        toggle_rect,
                        CornerRadius::same(4),
                        ThemeColors::BG_SECONDARY,
                    );
                }
                paint_icon(
                    ui.painter(),
                    toggle_rect.shrink(4.0),
                    "menu",
                    ThemeColors::TEXT_PRIMARY,
                );
                if toggle_resp
                    .on_hover_text(if state.sidebar_collapsed {
                        "Expand sidebar"
                    } else {
                        "Collapse sidebar"
                    })
                    .clicked()
                {
                    state.sidebar_collapsed = !state.sidebar_collapsed;
                }

                ui.add_space(4.0);

                // Application logo
                let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                paint_icon(ui.painter(), logo_rect, "logo", ThemeColors::ACCENT);

                ui.add_space(2.0);
                ui.label(
                    RichText::new("3D Scanner Studio")
                        .size(14.5)
                        .strong()
                        .color(ThemeColors::TEXT_PRIMARY),
                );

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(8.0);

                ui.label(
                    RichText::new(state.workspace_name())
                        .size(13.0)
                        .color(ThemeColors::TEXT_SECONDARY),
                );

                // Right-aligned controls
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let is_settings = state.active_module_id == module_ids::SETTINGS;
                    let fill = if is_settings {
                        ThemeColors::ACCENT_SOFT
                    } else {
                        ThemeColors::BG_SECONDARY
                    };
                    let stroke_color = if is_settings {
                        ThemeColors::ACCENT
                    } else {
                        ThemeColors::BORDER
                    };
                    let text_color = if is_settings {
                        ThemeColors::ACCENT
                    } else {
                        ThemeColors::TEXT_PRIMARY
                    };

                    let btn_resp = Frame::new()
                        .fill(fill)
                        .stroke(Stroke::new(1.0_f32, stroke_color))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (icon_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                paint_icon(ui.painter(), icon_rect, "settings", text_color);
                                ui.label(RichText::new("Settings").size(12.5).color(text_color));
                            });
                        })
                        .response
                        .interact(Sense::click());

                    if btn_resp.clicked() {
                        events.publish(AppEvent::NavigateToModule(
                            module_ids::SETTINGS.to_string(),
                        ));
                    }

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!("Project: {}", state.current_project.name))
                            .size(12.5)
                            .color(ThemeColors::TEXT_SECONDARY),
                    );
                });
            });
        });
}
