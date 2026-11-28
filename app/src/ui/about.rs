use super::{fx_button, FXtreeApp};
use crate::theme::ThemeMode;
use eframe::egui::{self, Align, Align2, Color32, CursorIcon, RichText, Sense, Vec2};

const GITHUB_URL: &str = "https://github.com/FXcodez/FXdisk";

impl FXtreeApp {
    pub(super) fn render_about_modal(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        egui::Window::new("About FXdisk")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(470.0, 295.0))
            .frame(t.modal_frame())
            .show(ctx, |ui| {
                // Theme-aware full FXdisk wordmark logo lockup
                let logo_opt = match t.mode {
                    ThemeMode::Dark => &self.logo_dark,
                    ThemeMode::Light => &self.logo_light,
                };
                if let Some(tex) = logo_opt {
                    let sz = tex.size_vec2();
                    let target_h = 30.0;
                    let target_w = target_h * (sz.x / sz.y.max(1.0));
                    ui.image((tex.id(), Vec2::new(target_w, target_h)));
                } else {
                    let (mark_rect, _) =
                        ui.allocate_exact_size(Vec2::new(38.0, 34.0), Sense::hover());
                    t.paint_fx_mark(ui.painter(), mark_rect);
                }

                ui.add_space(6.0);
                ui.label(
                    RichText::new("FXdesignz FZC  •  fxcodez.com  •  V1.1.0")
                        .size(11.5)
                        .strong()
                        .color(t.crimson_border),
                );

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(10.0);

                ui.label(
                    RichText::new(
                        "Pure native Rust Windows 11 disk space analyzer powered by direct NTFS $MFT volume parsing, virtualized tree tables, and GPU-blitted cushion squarified treemaps.",
                    )
                    .size(12.5)
                    .color(t.text_secondary),
                );

                ui.add_space(12.0);

                // Clickable GitHub repository link with Crimson hover accent
                let link_resp = ui.add(
                    egui::Label::new(
                        RichText::new(format!("GitHub: {}", GITHUB_URL))
                            .size(12.5)
                            .color(t.crimson_border),
                    )
                    .sense(Sense::click()),
                );
                if link_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if link_resp.clicked() {
                    ctx.open_url(egui::OpenUrl::new_tab(GITHUB_URL));
                }

                ui.add_space(18.0);
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if fx_button(
                        ui,
                        "CLOSE",
                        t.spacing.control_height,
                        t.crimson,
                        Color32::WHITE,
                        t.crimson_border,
                        t.spacing.control_rounding,
                        true,
                    )
                    .clicked()
                    {
                        self.show_about = false;
                    }
                });
            });
    }
}
