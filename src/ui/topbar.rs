use egui::{CornerRadius, Frame, Margin, RichText, Sense, Stroke, Vec2};

use crate::core::app_state::{AppState, SystemStatus, ThemeMode};
use crate::core::events::{AppEvent, EventBus};
use crate::core::navigation::module_ids;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::components::vector_icon::paint_icon;
use crate::ui::theme::ThemePalette;

pub fn render_topbar(ctx: &egui::Context, state: &mut AppState, events: &mut EventBus) {
    let p = ThemePalette::for_mode(state.theme);
    let frame = Frame::new()
        .fill(p.bg_main)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(Margin::symmetric(12, 6));

    egui::TopBottomPanel::top("top_nav_bar")
        .exact_height(46.0)
        .frame(frame)
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                // Sidebar toggle
                let (toggle_rect, toggle_resp) =
                    ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                if toggle_resp.hovered() {
                    ui.painter()
                        .rect_filled(toggle_rect, CornerRadius::same(4), p.bg_secondary);
                }
                paint_icon(ui.painter(), toggle_rect.shrink(4.0), "menu", p.text_primary);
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

                // App logo + name
                let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                paint_icon(ui.painter(), logo_rect, "logo", p.accent);

                ui.add_space(2.0);
                ui.label(
                    RichText::new("3D Scanner Studio")
                        .size(14.5)
                        .strong()
                        .color(p.text_primary),
                );

                ui.separator();

                // Current project name + Save button
                let project_label = if state.current_project.dirty {
                    format!("{} *", state.current_project.name)
                } else {
                    state.current_project.name.clone()
                };
                ui.label(
                    RichText::new(format!("Project: {project_label}"))
                        .size(13.0)
                        .color(p.text_secondary),
                );

                if ui
                    .button("Save")
                    .on_hover_text("Save current project metadata (Milestone 6 expands full archive persistence)")
                    .clicked()
                {
                    events.publish(AppEvent::SaveCurrentProjectRequested);
                }

                ui.separator();

                // Current system status
                let (sys_tone, sys_label) = match &state.system_status {
                    SystemStatus::Ready => (BadgeTone::Success, "System: Ready".to_string()),
                    SystemStatus::Busy(op) => (BadgeTone::Accent, format!("System: {op}")),
                    SystemStatus::Warning(w) => (BadgeTone::Warning, format!("System: {w}")),
                    SystemStatus::Error(e) => (BadgeTone::Error, format!("System: {e}")),
                };
                status_badge(ui, &sys_label, sys_tone);

                // Right-aligned shortcuts
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let is_settings = state.active_module_id == module_ids::SETTINGS;
                    let fill = if is_settings {
                        p.accent_soft
                    } else {
                        p.bg_secondary
                    };
                    let stroke_color = if is_settings { p.accent } else { p.border };
                    let text_color = if is_settings {
                        p.accent
                    } else {
                        p.text_primary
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

                    if btn_resp
                        .on_hover_text("Open application settings")
                        .clicked()
                    {
                        events.publish(AppEvent::NavigateToModule(
                            module_ids::SETTINGS.to_string(),
                        ));
                    }

                    // Theme switcher
                    let theme_label = match state.theme {
                        ThemeMode::Light => "Dark Theme",
                        ThemeMode::Dark => "Light Theme",
                    };
                    if ui
                        .button(theme_label)
                        .on_hover_text("Switch between Light and Dark studio themes")
                        .clicked()
                    {
                        let next = match state.theme {
                            ThemeMode::Light => ThemeMode::Dark,
                            ThemeMode::Dark => ThemeMode::Light,
                        };
                        events.publish(AppEvent::ThemeChanged(next));
                    }

                    // Inspector panel toggle
                    let inspector_label = if state.inspector_open {
                        "Hide Inspector"
                    } else {
                        "Show Inspector"
                    };
                    if ui
                        .button(inspector_label)
                        .on_hover_text("Toggle the context-sensitive right Inspector panel")
                        .clicked()
                    {
                        state.inspector_open = !state.inspector_open;
                    }
                });
            });
        });
}
