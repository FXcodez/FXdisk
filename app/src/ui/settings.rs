use super::{fx_button, fx_checkbox, min_size_label, FXtreeApp, MIN_SIZE_PRESETS};
use crate::theme::ThemeMode;
use crate::treemap::ColorMode;
use eframe::egui::{self, Align, Align2, Color32, FontFamily, FontId, RichText, Vec2};

impl FXtreeApp {
    pub(super) fn render_settings_modal(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        let mut changed = false;

        egui::Window::new("Settings")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(490.0, 415.0))
            .frame(t.modal_frame())
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Appearance & Workspace")
                        .size(15.0)
                        .strong()
                        .color(t.text_primary),
                );
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(12.0);

                // Theme Mode (solid Brand Crimson active state)
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Theme Mode:").color(t.text_primary));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                        for (label, mode) in [
                            ("Light (Soft Gray)", ThemeMode::Light),
                            ("Dark (Deep Jet)", ThemeMode::Dark),
                        ] {
                            let active = self.theme.mode == mode;
                            if segmented_button(ui, label, active, &t).clicked() {
                                self.set_theme_mode(mode, ctx);
                            }
                        }
                    });
                });

                ui.add_space(12.0);

                // Interface & Table Font Scale
                ui.label(
                    RichText::new("Interface & Table Font Scale")
                        .strong()
                        .color(t.text_primary),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                    for (label, val) in [
                        ("Compact 90%", 0.90_f32),
                        ("Default 100%", 1.00_f32),
                        ("Large 115%", 1.15_f32),
                        ("Extra 130%", 1.30_f32),
                    ] {
                        let active = (self.font_scale - val).abs() < 0.02;
                        if segmented_button(ui, label, active, &t).clicked() {
                            self.font_scale = val;
                            self.theme.apply_to_egui(ctx, self.font_scale);
                            changed = true;
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Slider::new(&mut self.font_scale, 0.85..=1.40)
                                .step_by(0.01)
                                .text("Scale"),
                        )
                        .changed()
                    {
                        self.theme.apply_to_egui(ctx, self.font_scale);
                        changed = true;
                    }
                    ui.label(
                        RichText::new(format!("{:.0}%", self.font_scale * 100.0))
                            .font(FontId::new(12.0, FontFamily::Monospace))
                            .color(t.text_secondary),
                    );
                });

                ui.add_space(12.0);

                // Treemap Cushion Depth
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Treemap Cushion Depth:").color(t.text_primary));
                    if ui
                        .add(
                            egui::Slider::new(&mut self.cushion_relief, 0.20..=1.0)
                                .step_by(0.05)
                                .show_value(false),
                        )
                        .changed()
                    {
                        self.treemap.invalidate();
                        changed = true;
                    }
                    let relief_lbl = if self.cushion_relief < 0.40 {
                        "Subtle"
                    } else if self.cushion_relief < 0.75 {
                        "Balanced"
                    } else {
                        "Deep 3D"
                    };
                    ui.label(
                        RichText::new(relief_lbl)
                            .font(FontId::new(11.5, FontFamily::Monospace))
                            .color(t.text_secondary),
                    );
                });

                ui.add_space(10.0);

                // Min Treemap File Size
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Min Treemap File Size:").color(t.text_primary));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let lbl = min_size_label(self.min_treemap_file_size);
                        egui::ComboBox::from_id_salt("fx_settings_min_size")
                            .width(120.0)
                            .selected_text(lbl)
                            .show_ui(ui, |ui| {
                                for (p_lbl, p_bytes) in MIN_SIZE_PRESETS {
                                    if ui
                                        .selectable_value(
                                            &mut self.min_treemap_file_size,
                                            p_bytes,
                                            p_lbl,
                                        )
                                        .changed()
                                    {
                                        self.treemap.invalidate();
                                        changed = true;
                                    }
                                }
                            });
                    });
                });

                ui.add_space(10.0);

                // Treemap Shade Key (solid Brand Crimson active state)
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Treemap Shade Key:").color(t.text_primary));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                        for (label, cm) in [
                            ("File Size", ColorMode::FileSize),
                            ("File Type", ColorMode::FileType),
                        ] {
                            let active = self.color_mode == cm;
                            if segmented_button(ui, label, active, &t).clicked() {
                                self.color_mode = cm;
                                self.treemap.invalidate();
                                changed = true;
                            }
                        }
                    });
                });

                ui.add_space(10.0);
                if fx_checkbox(
                    ui,
                    &mut self.show_free_space,
                    "Show Free Space slice in Treemap",
                    &t,
                )
                .changed()
                {
                    self.treemap.invalidate();
                    changed = true;
                }

                ui.add_space(6.0);
                if fx_checkbox(ui, &mut self.show_types_panel, "Show FILE TYPES sidebar", &t)
                    .changed()
                {
                    changed = true;
                }

                ui.add_space(18.0);

                // Footer: Reset to Defaults (left) & CLOSE (right)
                ui.horizontal(|ui| {
                    if fx_button(
                        ui,
                        "Reset to Defaults",
                        t.spacing.control_height,
                        t.surface_header,
                        t.text_primary,
                        t.border,
                        t.spacing.control_rounding,
                        false,
                    )
                    .clicked()
                    {
                        self.reset_to_defaults(ctx);
                    }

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
                            self.show_settings = false;
                            self.save_config();
                        }
                    });
                });
            });

        if changed {
            self.save_config();
        }
    }
}

fn segmented_button(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    t: &crate::theme::FxTheme,
) -> egui::Response {
    let fill = if active { t.crimson } else { t.surface_header };
    let fg = if active { Color32::WHITE } else { t.text_primary };
    let border = if active { t.crimson_border } else { t.border };
    fx_button(
        ui,
        label,
        26.0,
        fill,
        fg,
        border,
        t.spacing.control_rounding,
        active,
    )
}
