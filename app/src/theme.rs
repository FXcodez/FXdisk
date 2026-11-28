use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, Margin, Painter, Pos2, Rect, Rounding, Stroke, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug)]
pub struct GradientPair {
    pub start: Color32,
    pub end: Color32,
}

impl GradientPair {
    pub const fn new(start: Color32, end: Color32) -> Self {
        Self { start, end }
    }

    #[inline]
    pub fn sample(self, t: f32) -> Color32 {
        let t = t.clamp(0.0, 1.0);
        let r = self.start.r() as f32 + (self.end.r() as f32 - self.start.r() as f32) * t;
        let g = self.start.g() as f32 + (self.end.g() as f32 - self.start.g() as f32) * t;
        let b = self.start.b() as f32 + (self.end.b() as f32 - self.start.b() as f32) * t;
        Color32::from_rgb(r.round() as u8, g.round() as u8, b.round() as u8)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FxTreemapPalettes {
    pub models_archives: GradientPair, // Crimson (#AA182C -> #DC2626)
    pub exec_libs: GradientPair,       // Steel Sapphire Blue (#2563EB -> #38BDF8)
    pub media: GradientPair,           // Deep Emerald Teal (#0D9488 -> #10B981)
    pub images_design: GradientPair,   // Warm Amber Gold (#D97706 -> #F59E0B)
    pub code_db: GradientPair,         // Royal Indigo Violet (#6D28D9 -> #8B5CF6)
    pub other_neutral: GradientPair,   // Cool Silver Slate (#475569 -> #64748B)
    pub free_space: GradientPair,
}

#[derive(Clone, Copy, Debug)]
pub struct FxSpacing {
    pub card_padding: f32,
    pub modal_padding: f32,
    pub control_height: f32,
    pub button_pad_x: f32,
    pub button_pad_y: f32,
    pub item_gap: f32,
    pub row_height: f32,
    pub header_height: f32,
    pub card_rounding: f32,
    pub control_rounding: f32,
    pub badge_rounding: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct FxTheme {
    pub mode: ThemeMode,
    // Surfaces
    pub canvas_bg: Color32,
    pub rail_bg: Color32,
    pub card_bg: Color32,
    pub surface_header: Color32,
    pub input_bg: Color32,
    pub row_hover: Color32,
    pub row_selected: Color32,
    pub row_alt: Color32,
    pub border: Color32,
    pub border_subtle: Color32,
    // Text
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub text_active: Color32,
    // Selective Spot Crimson (#AA182C)
    pub crimson: Color32,
    pub crimson_hover: Color32,
    pub crimson_active: Color32,
    pub crimson_border: Color32,
    pub crimson_card_fill: Color32,
    // Semantic Status Badges
    pub status_ready: Color32,
    pub status_warning: Color32,
    pub status_error: Color32,
    pub status_info: Color32,
    // Visuals
    pub treemap: FxTreemapPalettes,
    pub spacing: FxSpacing,
}

impl FxTheme {
    pub fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            canvas_bg: Color32::from_rgb(0x14, 0x14, 0x14),       // #141414 Deep Jet
            rail_bg: Color32::from_rgb(0x18, 0x18, 0x18),         // #181818 Left Rail
            card_bg: Color32::from_rgb(0x1E, 0x1E, 0x1E),         // #1E1E1E Elevated Slate
            surface_header: Color32::from_rgb(0x26, 0x26, 0x26),  // #262626
            input_bg: Color32::from_rgb(0x18, 0x18, 0x18),        // #181818
            row_hover: Color32::from_rgb(0x24, 0x24, 0x24),
            row_selected: Color32::from_rgba_unmultiplied(0xAA, 0x18, 0x2C, 46), // rgba(170,24,44,0.18)
            row_alt: Color32::from_rgb(0x19, 0x19, 0x19),
            border: Color32::from_rgb(0x33, 0x33, 0x33),          // #333333
            border_subtle: Color32::from_rgb(0x28, 0x28, 0x28),
            text_primary: Color32::from_rgb(0xF5, 0xF5, 0xF5),    // #F5F5F5
            text_secondary: Color32::from_rgb(0x9E, 0x9E, 0x9E),  // #9E9E9E
            text_muted: Color32::from_rgb(0x70, 0x70, 0x70),
            text_active: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            crimson: Color32::from_rgb(0xAA, 0x18, 0x2C),         // #AA182C
            crimson_hover: Color32::from_rgb(0x85, 0x12, 0x21),   // #851221
            crimson_active: Color32::from_rgb(0x6C, 0x0E, 0x1B),  // #6C0E1B
            crimson_border: Color32::from_rgb(0xC7, 0x20, 0x36),  // #C72036
            crimson_card_fill: Color32::from_rgb(0x2A, 0x16, 0x19),
            status_ready: Color32::from_rgb(0x2E, 0xCC, 0x71),    // #2ECC71
            status_warning: Color32::from_rgb(0xE6, 0x7E, 0x22),  // #E67E22
            status_error: Color32::from_rgb(0xAA, 0x18, 0x2C),    // #AA182C
            status_info: Color32::from_rgb(0x34, 0x98, 0xDB),     // #3498DB
            treemap: Self::dark_treemap_palettes(),
            spacing: Self::default_spacing(),
        }
    }

    pub fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            canvas_bg: Color32::from_rgb(0xF0, 0xF2, 0xF5),       // #F0F2F5 Soft Gray
            rail_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),         // #FFFFFF Pure White
            card_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),         // #FFFFFF Pure White
            surface_header: Color32::from_rgb(0xE8, 0xEA, 0xED),  // #E8EAED
            input_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),        // #FFFFFF
            row_hover: Color32::from_rgb(0xF3, 0xF4, 0xF6),
            row_selected: Color32::from_rgb(0xFD, 0xEC, 0xEE),    // #FDECEE
            row_alt: Color32::from_rgb(0xF9, 0xFA, 0xFB),
            border: Color32::from_rgb(0xD1, 0xD5, 0xDB),          // #D1D5DB
            border_subtle: Color32::from_rgb(0xE5, 0xE7, 0xEB),
            text_primary: Color32::from_rgb(0x1A, 0x1A, 0x1A),    // #1A1A1A
            text_secondary: Color32::from_rgb(0x5F, 0x63, 0x68),  // #5F6368
            text_muted: Color32::from_rgb(0x80, 0x86, 0x8B),
            text_active: Color32::from_rgb(0xAA, 0x18, 0x2C),     // #AA182C
            crimson: Color32::from_rgb(0xAA, 0x18, 0x2C),         // #AA182C
            crimson_hover: Color32::from_rgb(0x85, 0x12, 0x21),   // #851221
            crimson_active: Color32::from_rgb(0x6C, 0x0E, 0x1B),  // #6C0E1B
            crimson_border: Color32::from_rgb(0xC7, 0x20, 0x36),  // #C72036
            crimson_card_fill: Color32::from_rgb(0xFD, 0xEC, 0xEE),
            status_ready: Color32::from_rgb(0x2E, 0xCC, 0x71),    // #2ECC71
            status_warning: Color32::from_rgb(0xE6, 0x7E, 0x22),  // #E67E22
            status_error: Color32::from_rgb(0xAA, 0x18, 0x2C),    // #AA182C
            status_info: Color32::from_rgb(0x34, 0x98, 0xDB),     // #3498DB
            treemap: Self::light_treemap_palettes(),
            spacing: Self::default_spacing(),
        }
    }

    const fn dark_treemap_palettes() -> FxTreemapPalettes {
        FxTreemapPalettes {
            models_archives: GradientPair::new(
                Color32::from_rgb(0xAA, 0x18, 0x2C),
                Color32::from_rgb(0xDC, 0x26, 0x26),
            ),
            exec_libs: GradientPair::new(
                Color32::from_rgb(0x25, 0x63, 0xEB),
                Color32::from_rgb(0x38, 0xBD, 0xF8),
            ),
            media: GradientPair::new(
                Color32::from_rgb(0x0D, 0x94, 0x88),
                Color32::from_rgb(0x10, 0xB9, 0x81),
            ),
            images_design: GradientPair::new(
                Color32::from_rgb(0xD9, 0x77, 0x06),
                Color32::from_rgb(0xF5, 0x9E, 0x0B),
            ),
            code_db: GradientPair::new(
                Color32::from_rgb(0x6D, 0x28, 0xD9),
                Color32::from_rgb(0x8B, 0x5C, 0xF6),
            ),
            other_neutral: GradientPair::new(
                Color32::from_rgb(0x47, 0x55, 0x69),
                Color32::from_rgb(0x64, 0x74, 0x8B),
            ),
            free_space: GradientPair::new(
                Color32::from_rgb(0x18, 0x18, 0x18),
                Color32::from_rgb(0x18, 0x18, 0x18),
            ),
        }
    }

    const fn light_treemap_palettes() -> FxTreemapPalettes {
        FxTreemapPalettes {
            models_archives: GradientPair::new(
                Color32::from_rgb(0xAA, 0x18, 0x2C),
                Color32::from_rgb(0xDC, 0x26, 0x26),
            ),
            exec_libs: GradientPair::new(
                Color32::from_rgb(0x25, 0x63, 0xEB),
                Color32::from_rgb(0x38, 0xBD, 0xF8),
            ),
            media: GradientPair::new(
                Color32::from_rgb(0x0D, 0x94, 0x88),
                Color32::from_rgb(0x10, 0xB9, 0x81),
            ),
            images_design: GradientPair::new(
                Color32::from_rgb(0xD9, 0x77, 0x06),
                Color32::from_rgb(0xF5, 0x9E, 0x0B),
            ),
            code_db: GradientPair::new(
                Color32::from_rgb(0x6D, 0x28, 0xD9),
                Color32::from_rgb(0x8B, 0x5C, 0xF6),
            ),
            other_neutral: GradientPair::new(
                Color32::from_rgb(0x47, 0x55, 0x69),
                Color32::from_rgb(0x64, 0x74, 0x8B),
            ),
            free_space: GradientPair::new(
                Color32::from_rgb(0xE2, 0xE8, 0xF0),
                Color32::from_rgb(0xE2, 0xE8, 0xF0),
            ),
        }
    }

    const fn default_spacing() -> FxSpacing {
        FxSpacing {
            card_padding: 12.0,
            modal_padding: 24.0,
            control_height: 30.0,
            button_pad_x: 14.0,
            button_pad_y: 5.0,
            item_gap: 8.0,
            row_height: 25.0,
            header_height: 27.0,
            card_rounding: 4.0,
            control_rounding: 3.0,
            badge_rounding: 2.0,
        }
    }

    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }

    pub fn configure_fonts(ctx: &egui::Context) {
        let mut fonts = FontDefinitions::default();
        // Prefer crisp Windows system fonts (Segoe UI / Consolas) if present
        let prop_candidates = [
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
        ];
        for path in prop_candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert("fx_sans".to_owned(), FontData::from_owned(bytes));
                if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                    fam.insert(0, "fx_sans".to_owned());
                }
                break;
            }
        }
        let mono_candidates = [
            r"C:\Windows\Fonts\consola.ttf",
            r"C:\Windows\Fonts\lucon.ttf",
        ];
        for path in mono_candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert("fx_mono".to_owned(), FontData::from_owned(bytes));
                if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
                    fam.insert(0, "fx_mono".to_owned());
                }
                break;
            }
        }
        ctx.set_fonts(fonts);
    }

    pub fn apply_to_egui(&self, ctx: &egui::Context, font_scale: f32) {
        let scale = font_scale.clamp(0.85, 1.40);
        let mut visuals = match self.mode {
            ThemeMode::Dark => egui::Visuals::dark(),
            ThemeMode::Light => egui::Visuals::light(),
        };

        visuals.panel_fill = self.canvas_bg;
        visuals.window_fill = self.card_bg;
        visuals.extreme_bg_color = self.input_bg;
        visuals.faint_bg_color = self.row_alt;
        visuals.window_stroke = Stroke::new(1.0_f32, self.border);
        visuals.window_rounding = Rounding::same(self.spacing.card_rounding);
        visuals.selection.bg_fill = self.row_selected;
        visuals.selection.stroke = Stroke::new(1.0_f32, self.crimson_border);

        let r = self.spacing.control_rounding;
        visuals.widgets.noninteractive.bg_fill = self.card_bg;
        visuals.widgets.noninteractive.weak_bg_fill = self.card_bg;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.noninteractive.rounding = Rounding::same(r);

        visuals.widgets.inactive.bg_fill = self.surface_header;
        visuals.widgets.inactive.weak_bg_fill = self.surface_header;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.inactive.rounding = Rounding::same(r);

        visuals.widgets.hovered.bg_fill = self.row_hover;
        visuals.widgets.hovered.weak_bg_fill = self.row_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.crimson_border);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.hovered.rounding = Rounding::same(r);

        visuals.widgets.active.bg_fill = self.row_selected;
        visuals.widgets.active.weak_bg_fill = self.row_selected;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.crimson);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.active.rounding = Rounding::same(r);

        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        style.spacing.button_padding = Vec2::new(self.spacing.button_pad_x, self.spacing.button_pad_y);
        style.spacing.item_spacing = Vec2::new(self.spacing.item_gap, 5.0);
        style.spacing.interact_size = Vec2::new(36.0, self.spacing.control_height);
        style.spacing.window_margin = Margin::same(self.spacing.modal_padding);
        style.interaction.selectable_labels = false;

        style.text_styles.insert(
            egui::TextStyle::Small,
            egui::FontId::new(10.5 * scale, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Body,
            egui::FontId::new(13.0 * scale, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::new(12.0 * scale, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::new(17.0 * scale, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Monospace,
            egui::FontId::new(12.5 * scale, FontFamily::Monospace),
        );

        ctx.set_style(style);
    }

    pub fn card_frame(&self) -> egui::Frame {
        egui::Frame::none()
            .fill(self.card_bg)
            .stroke(Stroke::new(1.0_f32, self.border))
            .rounding(Rounding::same(self.spacing.card_rounding))
            .inner_margin(Margin::same(self.spacing.card_padding))
    }

    pub fn modal_frame(&self) -> egui::Frame {
        egui::Frame::window(&egui::Style::default())
            .fill(self.card_bg)
            .stroke(Stroke::new(1.0_f32, self.border))
            .rounding(Rounding::same(self.spacing.card_rounding))
            .inner_margin(Margin::same(self.spacing.modal_padding))
    }

    /// Smooth logarithmic luminance ramp from deep dark crimson/charcoal (>= 1 GB)
    /// to luminous silver-blue (< 1 MB) for `File Size` shade key mode.
    pub fn size_luminance_color(&self, bytes: u64) -> Color32 {
        let log_b = (bytes.max(1024) as f64).log10(); // 3.0 (1 KB) .. 9.0+ (1 GB+)
        let t = ((log_b - 4.0) / 5.5).clamp(0.0, 1.0) as f32; // 0.0 = small (<10KB), 1.0 = >=3GB
        let ramp = GradientPair::new(
            Color32::from_rgb(0x94, 0xA3, 0xB8), // Luminous silver-blue (< 1 MB)
            Color32::from_rgb(0xAA, 0x18, 0x2C), // Deep crimson (>= 1 GB)
        );
        ramp.sample(t)
    }

    pub fn extension_gradient(&self, ext: &str) -> GradientPair {
        let e = ext.trim_start_matches('.').to_ascii_lowercase();
        match e.as_str() {
            // AI Models & Archives -> Brand Crimson (#AA182C -> #DC2626)
            "safetensors" | "gguf" | "onnx" | "pt" | "pth" | "ckpt" | "h5" | "bin" | "zip"
            | "7z" | "rar" | "tar" | "gz" | "xz" | "zst" | "bz2" | "iso" | "img" | "vhd"
            | "vhdx" | "vmdk" | "wim" | "cab" => self.treemap.models_archives,

            // Executables & Libraries -> Steel Sapphire Blue (#2563EB -> #38BDF8)
            "dll" | "exe" | "sys" | "msi" | "lib" | "rlib" | "so" | "dylib" | "pdb" | "obj"
            | "o" | "a" | "rmeta" | "d" | "wasm" | "ps1" | "bat" | "cmd" | "sh" => {
                self.treemap.exec_libs
            }

            // Video, Audio & Media -> Deep Emerald Teal (#0D9488 -> #10B981)
            "mp4" | "mov" | "mkv" | "avi" | "wmv" | "webm" | "flv" | "m4v" | "wav" | "flac"
            | "mp3" | "aac" | "ogg" | "m4a" | "wma" => self.treemap.media,

            // Images & Design Assets -> Warm Amber Gold (#D97706 -> #F59E0B)
            "png" | "jpg" | "jpeg" | "psd" | "ai" | "webp" | "exr" | "hdr" | "svg" | "ico"
            | "gif" | "bmp" | "tiff" | "blend" | "fbx" | "gltf" | "glb" | "stl" => {
                self.treemap.images_design
            }

            // Code, Scripts & Databases -> Royal Indigo Violet (#6D28D9 -> #8B5CF6)
            "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "go" | "c" | "cpp" | "cc" | "h"
            | "hpp" | "cs" | "java" | "kt" | "swift" | "rb" | "php" | "html" | "css" | "scss"
            | "db" | "sqlite" | "sqlite3" | "parquet" | "sql" | "json" | "jsonl" | "toml"
            | "yaml" | "yml" | "xml" | "pak" | "md" | "txt" | "log" | "csv" | "pdf" => {
                self.treemap.code_db
            }

            // Other / Uncategorized -> Cool Silver Slate (#475569 -> #64748B)
            _ => self.treemap.other_neutral,
        }
    }

    pub fn extension_color(&self, ext: &str) -> Color32 {
        let pair = self.extension_gradient(ext);
        let e = ext.trim_start_matches('.').to_ascii_lowercase();
        let mut hash: u32 = 2166136261;
        for b in e.bytes() {
            hash ^= b as u32;
            hash = hash.wrapping_mul(16777619);
        }
        let t = (hash % 100) as f32 / 99.0;
        pair.sample(t)
    }

    /// Renders the FX chevron-stencil mark for modals/fallbacks.
    pub fn paint_fx_mark(&self, painter: &Painter, rect: Rect) {
        let w = rect.width();
        let h = rect.height();
        let x0 = rect.min.x;
        let y0 = rect.min.y;

        painter.rect_filled(
            rect,
            Rounding::same(3.0),
            Color32::from_rgb(0x14, 0x14, 0x14),
        );
        painter.rect_stroke(
            rect,
            Rounding::same(3.0),
            Stroke::new(1.0_f32, Color32::from_rgb(0x33, 0x33, 0x33)),
        );

        let pad_x = w * 0.14;
        let pad_y = h * 0.18;
        let stem_w = (w * 0.14).max(2.0);
        let bar_h = (h * 0.15).max(2.0);
        let f_left = x0 + pad_x;
        let f_right = x0 + w * 0.46;
        let f_top = y0 + pad_y;
        let f_bot = y0 + h - pad_y;

        painter.rect_filled(
            Rect::from_min_max(Pos2::new(f_left, f_top), Pos2::new(f_left + stem_w, f_bot)),
            Rounding::same(1.0),
            self.crimson,
        );
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(f_left, f_top), Pos2::new(f_right, f_top + bar_h)),
            Rounding::same(1.0),
            self.crimson,
        );
        let mid_y = y0 + h * 0.47;
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(f_left, mid_y),
                Pos2::new(f_right - w * 0.05, mid_y + bar_h * 0.9),
            ),
            Rounding::same(1.0),
            self.crimson,
        );

        let x_left = x0 + w * 0.52;
        let x_right = x0 + w - pad_x;
        let stroke_w = (w * 0.11).max(1.8);
        painter.line_segment(
            [Pos2::new(x_right, f_top), Pos2::new(x_left, f_bot)],
            Stroke::new(stroke_w, Color32::from_rgb(0x9E, 0x9E, 0x9E)),
        );
        painter.line_segment(
            [Pos2::new(x_left, f_top), Pos2::new(x_right, f_bot)],
            Stroke::new(stroke_w, Color32::from_rgb(0xF5, 0xF5, 0xF5)),
        );
    }
}
