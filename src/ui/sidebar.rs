use egui::{CornerRadius, Frame, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::core::app_state::AppState;
use crate::core::events::{AppEvent, EventBus};
use crate::core::navigation::{ModuleSection, NavItem};
use crate::ui::components::vector_icon::paint_icon;
use crate::ui::theme::ThemePalette;

pub fn render_sidebar(
    ctx: &egui::Context,
    state: &AppState,
    nav_items: &[NavItem],
    events: &mut EventBus,
) {
    let p = ThemePalette::for_mode(state.theme);
    let width = if state.sidebar_collapsed { 52.0 } else { 216.0 };

    let frame = Frame::new()
        .fill(p.bg_sidebar)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(Margin::symmetric(8, 10));

    egui::SidePanel::left("left_sidebar")
        .resizable(false)
        .exact_width(width)
        .frame(frame)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (idx, section) in ModuleSection::ALL.iter().enumerate() {
                        let items: Vec<&NavItem> = nav_items
                            .iter()
                            .filter(|item| item.section == *section)
                            .collect();

                        if items.is_empty() {
                            continue;
                        }

                        if idx > 0 {
                            ui.add_space(10.0);
                            if state.sidebar_collapsed {
                                ui.separator();
                                ui.add_space(6.0);
                            }
                        }

                        if !state.sidebar_collapsed {
                            ui.label(
                                RichText::new(section.label())
                                    .size(10.5)
                                    .strong()
                                    .color(p.text_secondary),
                            );
                            ui.add_space(4.0);
                        }

                        for item in items {
                            let is_active = state.active_module_id == item.id;
                            let row_height = 32.0;
                            let avail_w = ui.available_width();
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(avail_w, row_height),
                                Sense::click(),
                            );

                            let bg = if is_active {
                                p.accent_soft
                            } else if resp.hovered() {
                                p.bg_secondary
                            } else {
                                egui::Color32::TRANSPARENT
                            };

                            if bg != egui::Color32::TRANSPARENT {
                                ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
                            }

                            if is_active {
                                let indicator = Rect::from_min_size(
                                    Pos2::new(rect.left(), rect.top() + 6.0),
                                    Vec2::new(3.0, rect.height() - 12.0),
                                );
                                ui.painter()
                                    .rect_filled(indicator, CornerRadius::same(2), p.accent);
                            }

                            let text_color = if is_active { p.accent } else { p.text_primary };
                            let icon_color = if is_active {
                                p.accent
                            } else {
                                p.text_secondary
                            };

                            if state.sidebar_collapsed {
                                let icon_rect =
                                    Rect::from_center_size(rect.center(), Vec2::splat(16.0));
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
                                    text_color,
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
