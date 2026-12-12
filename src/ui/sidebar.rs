use egui::{CornerRadius, Frame, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::core::app_state::AppState;
use crate::core::events::{AppEvent, EventBus};
use crate::core::navigation::{ModuleCategory, NavItem};
use crate::ui::components::vector_icon::paint_icon;
use crate::ui::theme::ThemeColors;

pub fn render_sidebar(
    ctx: &egui::Context,
    state: &AppState,
    nav_items: &[NavItem],
    events: &mut EventBus,
) {
    let width = if state.sidebar_collapsed { 52.0 } else { 228.0 };

    let frame = Frame::new()
        .fill(ThemeColors::BG_SIDEBAR)
        .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
        .inner_margin(Margin::symmetric(8, 10));

    egui::SidePanel::left("left_sidebar")
        .resizable(false)
        .exact_width(width)
        .frame(frame)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (idx, category) in ModuleCategory::ALL_SIDEBAR.iter().enumerate() {
                        let items: Vec<&NavItem> = nav_items
                            .iter()
                            .filter(|item| item.category == Some(*category))
                            .collect();

                        if items.is_empty() {
                            continue;
                        }

                        if idx > 0 {
                            ui.add_space(8.0);
                            if state.sidebar_collapsed {
                                ui.separator();
                                ui.add_space(6.0);
                            }
                        }

                        if !state.sidebar_collapsed {
                            ui.label(
                                RichText::new(category.label())
                                    .size(10.5)
                                    .strong()
                                    .color(ThemeColors::TEXT_SECONDARY),
                            );
                            ui.add_space(4.0);
                        }

                        for item in items {
                            let is_active = state.active_module_id == item.id;
                            let row_height = 30.0;
                            let avail_w = ui.available_width();
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(avail_w, row_height),
                                Sense::click(),
                            );

                            let bg = if is_active {
                                ThemeColors::ACCENT_SOFT
                            } else if resp.hovered() {
                                ThemeColors::BG_SECONDARY
                            } else {
                                egui::Color32::TRANSPARENT
                            };

                            if bg != egui::Color32::TRANSPARENT {
                                ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
                            }

                            if is_active {
                                let indicator = Rect::from_min_size(
                                    Pos2::new(rect.left(), rect.top() + 5.0),
                                    Vec2::new(3.0, rect.height() - 10.0),
                                );
                                ui.painter().rect_filled(
                                    indicator,
                                    CornerRadius::same(2),
                                    ThemeColors::ACCENT,
                                );
                            }

                            let content_color = if is_active {
                                ThemeColors::ACCENT
                            } else {
                                ThemeColors::TEXT_PRIMARY
                            };
                            let icon_color = if is_active {
                                ThemeColors::ACCENT
                            } else {
                                ThemeColors::TEXT_SECONDARY
                            };

                            if state.sidebar_collapsed {
                                let icon_rect = Rect::from_center_size(
                                    rect.center(),
                                    Vec2::splat(16.0),
                                );
                                paint_icon(ui.painter(), icon_rect, &item.icon, icon_color);
                            } else {
                                let icon_rect = Rect::from_center_size(
                                    Pos2::new(rect.left() + 18.0, rect.center().y),
                                    Vec2::splat(15.0),
                                );
                                paint_icon(ui.painter(), icon_rect, &item.icon, icon_color);

                                ui.painter().text(
                                    Pos2::new(rect.left() + 34.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    &item.title,
                                    egui::FontId::proportional(13.0),
                                    content_color,
                                );
                            }

                            let resp = if state.sidebar_collapsed {
                                resp.on_hover_text(&item.title)
                            } else {
                                resp
                            };

                            if resp.clicked() {
                                events.publish(AppEvent::NavigateToModule(item.id.clone()));
                            }
                        }
                    }
                });
        });
}
