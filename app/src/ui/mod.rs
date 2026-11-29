mod about;
mod settings;

use crate::model::{
    format_attributes, format_bytes, format_count, format_timestamp, matches_query, DriveInfo,
    ExtensionStat, MftArena, INVALID_NODE,
};
use crate::scanner::{
    compute_scoped_extensions, enumerate_drives, start_scan, ScanHandle, ScanUpdate,
};
use crate::theme::{FxTheme, ThemeMode};
use crate::treemap::{ColorMode, TreemapController};
use crossbeam_channel::{unbounded, Receiver, Sender};
use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, CursorIcon, FontFamily, FontId, Margin, Pos2, Rect,
    RichText, Rounding, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
};
use egui_extras::{Column, TableBuilder};
use std::collections::HashSet;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

struct ExtStatsRequest {
    arena: Arc<MftArena>,
    scope: u32,
    theme: FxTheme,
    generation: u64,
}

struct ExtStatsResult {
    scope: u32,
    generation: u64,
    stats: Vec<ExtensionStat>,
}

struct ExtStatsController {
    req_tx: Sender<ExtStatsRequest>,
    res_rx: Receiver<ExtStatsResult>,
}

impl ExtStatsController {
    fn new(ctx: egui::Context) -> Self {
        let (req_tx, req_rx) = unbounded::<ExtStatsRequest>();
        let (res_tx, res_rx) = unbounded::<ExtStatsResult>();
        std::thread::spawn(move || {
            while let Ok(mut latest) = req_rx.recv() {
                while let Ok(newer) = req_rx.try_recv() {
                    latest = newer;
                }
                let stats = compute_scoped_extensions(&latest.arena, latest.scope, &latest.theme);
                if res_tx
                    .send(ExtStatsResult {
                        scope: latest.scope,
                        generation: latest.generation,
                        stats,
                    })
                    .is_err()
                {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self { req_tx, res_rx }
    }

    fn request(&self, arena: &Arc<MftArena>, scope: u32, theme: &FxTheme, generation: u64) {
        let _ = self.req_tx.send(ExtStatsRequest {
            arena: Arc::clone(arena),
            scope,
            theme: *theme,
            generation,
        });
    }
}

const MIN_SIZE_PRESETS: [(&str, u64); 5] = [
    ("All Files", 0),
    ("256 KB", 256 * 1024),
    ("1 MB", 1024 * 1024),
    ("10 MB", 10 * 1024 * 1024),
    ("50 MB", 50 * 1024 * 1024),
];

fn min_size_label(bytes: u64) -> &'static str {
    for (lbl, b) in MIN_SIZE_PRESETS {
        if b == bytes {
            return lbl;
        }
    }
    "Custom"
}

struct AppConfig {
    theme_mode: ThemeMode,
    font_scale: f32,
    cushion_relief: f32,
    min_treemap_file_size: u64,
    color_mode: ColorMode,
    treemap_height_frac: f32,
    types_panel_width: f32,
    show_free_space: bool,
    show_types_panel: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::Dark,
            font_scale: 1.0,
            cushion_relief: 0.75,
            min_treemap_file_size: 1024 * 1024, // 1 MB default
            color_mode: ColorMode::FileType,
            treemap_height_frac: 0.42,
            types_panel_width: 280.0,
            show_free_space: true,
            show_types_panel: true,
        }
    }
}

impl AppConfig {
    fn config_path() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|d| {
            PathBuf::from(d)
                .join("FXdesignz")
                .join("FXdisk")
                .join("config.toml")
        })
    }

    fn load() -> Self {
        let mut cfg = Self::default();
        let Some(path) = Self::config_path() else {
            return cfg;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return cfg;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let k = k.trim();
                let v = v.trim().trim_matches('"');
                match k {
                    "theme_mode" => {
                        cfg.theme_mode = if v.eq_ignore_ascii_case("light") {
                            ThemeMode::Light
                        } else {
                            ThemeMode::Dark
                        };
                    }
                    "font_scale" => {
                        if let Ok(x) = v.parse::<f32>() {
                            cfg.font_scale = x.clamp(0.85, 1.40);
                        }
                    }
                    "cushion_relief" => {
                        if let Ok(x) = v.parse::<f32>() {
                            cfg.cushion_relief = x.clamp(0.2, 1.0);
                        }
                    }
                    "min_treemap_file_size" => {
                        if let Ok(x) = v.parse::<u64>() {
                            cfg.min_treemap_file_size = x;
                        }
                    }
                    "color_mode" => {
                        cfg.color_mode = if v.eq_ignore_ascii_case("filesize") {
                            ColorMode::FileSize
                        } else {
                            ColorMode::FileType
                        };
                    }
                    "treemap_height_frac" => {
                        if let Ok(x) = v.parse::<f32>() {
                            cfg.treemap_height_frac = x.clamp(0.18, 0.78);
                        }
                    }
                    "types_panel_width" => {
                        if let Ok(x) = v.parse::<f32>() {
                            cfg.types_panel_width = x.clamp(190.0, 600.0);
                        }
                    }
                    "show_free_space" => {
                        if let Ok(b) = v.parse::<bool>() {
                            cfg.show_free_space = b;
                        }
                    }
                    "show_types_panel" => {
                        if let Ok(b) = v.parse::<bool>() {
                            cfg.show_types_panel = b;
                        }
                    }
                    _ => {}
                }
            }
        }
        cfg
    }

    fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mode_str = match self.theme_mode {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        };
        let cm_str = match self.color_mode {
            ColorMode::FileType => "filetype",
            ColorMode::FileSize => "filesize",
        };
        let content = format!(
            "theme_mode = \"{}\"\nfont_scale = {:.2}\ncushion_relief = {:.2}\nmin_treemap_file_size = {}\ncolor_mode = \"{}\"\ntreemap_height_frac = {:.3}\ntypes_panel_width = {:.1}\nshow_free_space = {}\nshow_types_panel = {}\n",
            mode_str,
            self.font_scale,
            self.cushion_relief,
            self.min_treemap_file_size,
            cm_str,
            self.treemap_height_frac,
            self.types_panel_width,
            self.show_free_space,
            self.show_types_panel
        );
        let _ = std::fs::write(&path, content);
    }
}

#[derive(Clone, Copy)]
struct VisibleRow {
    node_id: u32,
    depth: u16,
    has_children: bool,
    is_expanded: bool,
}

pub struct FXtreeApp {
    theme: FxTheme,
    logo_dark: Option<TextureHandle>,
    logo_light: Option<TextureHandle>,

    drives: Vec<DriveInfo>,
    selected_drive_idx: Option<usize>,
    path_input: String,
    filter_input: String,
    last_filter_applied: String,

    color_mode: ColorMode,
    font_scale: f32,
    cushion_relief: f32,
    min_treemap_file_size: u64,
    selected_ext_highlight: Option<String>,
    show_free_space: bool,
    show_types_panel: bool,
    show_settings: bool,
    show_about: bool,

    // User-resizable split ratios
    treemap_height_frac: f32,
    types_panel_width: f32,

    arena: Option<Arc<MftArena>>,
    arena_generation: u64,
    scan_handle: Option<ScanHandle>,
    scan_progress_files: u64,
    scan_progress_dirs: u64,
    scan_progress_bytes: u64,
    scan_error: Option<String>,

    expanded: HashSet<u32>,
    visible_rows: Vec<VisibleRow>,
    selected_node: Option<u32>,
    scroll_to_row: Option<usize>,
    treemap_zoom_root: u32,

    scoped_ext_root: u32,
    scoped_extensions: Vec<ExtensionStat>,
    ext_stats: ExtStatsController,

    treemap: TreemapController,
    treemap_context_node: Option<u32>,
    toast: Option<(String, Instant)>,

    // Screenshot automation
    screenshot_path: Option<PathBuf>,
    screenshot_requested: bool,
    screenshot_frames: u32,
}

fn load_logo_texture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    // Pre-filter to 3x HiDPI target height (90px) using Lanczos3 so downscaling to 26-30px is razor-sharp
    let target_h = 90u32;
    let resized = if h > target_h {
        let target_w = ((w as f64) * (target_h as f64) / (h as f64)).round().max(1.0) as u32;
        image::imageops::resize(&img, target_w, target_h, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let (rw, rh) = resized.dimensions();
    let color_img =
        ColorImage::from_rgba_unmultiplied([rw as usize, rh as usize], &resized.into_raw());
    Some(ctx.load_texture(name, color_img, TextureOptions::LINEAR))
}

impl FXtreeApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_scan: Option<PathBuf>,
        screenshot_path: Option<PathBuf>,
    ) -> Self {
        FxTheme::configure_fonts(&cc.egui_ctx);
        let cfg = AppConfig::load();
        let theme = FxTheme::from_mode(cfg.theme_mode);
        theme.apply_to_egui(&cc.egui_ctx, cfg.font_scale);

        let logo_dark = load_logo_texture(
            &cc.egui_ctx,
            "fxdisk_logo_dark",
            include_bytes!("../../assets/FXdisk_rev.png"),
        );
        let logo_light = load_logo_texture(
            &cc.egui_ctx,
            "fxdisk_logo_light",
            include_bytes!("../../assets/FXdisk.png"),
        );

        let drives = enumerate_drives();
        let default_path = initial_scan
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();

        let selected_drive_idx = initial_scan.as_ref().and_then(|p| {
            let ps = p.to_string_lossy().to_ascii_lowercase();
            drives
                .iter()
                .position(|d| d.root.to_ascii_lowercase() == ps)
        });

        let treemap = TreemapController::new(cc.egui_ctx.clone());
        let ext_stats = ExtStatsController::new(cc.egui_ctx.clone());

        let mut app = Self {
            theme,
            logo_dark,
            logo_light,
            drives,
            selected_drive_idx,
            path_input: default_path,
            filter_input: String::new(),
            last_filter_applied: String::new(),
            color_mode: cfg.color_mode,
            font_scale: cfg.font_scale,
            cushion_relief: cfg.cushion_relief,
            min_treemap_file_size: cfg.min_treemap_file_size,
            selected_ext_highlight: None,
            show_free_space: cfg.show_free_space,
            show_types_panel: cfg.show_types_panel,
            show_settings: false,
            show_about: false,
            treemap_height_frac: cfg.treemap_height_frac,
            types_panel_width: cfg.types_panel_width,
            arena: None,
            arena_generation: 0,
            scan_handle: None,
            scan_progress_files: 0,
            scan_progress_dirs: 0,
            scan_progress_bytes: 0,
            scan_error: None,
            expanded: HashSet::new(),
            visible_rows: Vec::new(),
            selected_node: None,
            scroll_to_row: None,
            treemap_zoom_root: INVALID_NODE,
            scoped_ext_root: INVALID_NODE,
            scoped_extensions: Vec::new(),
            ext_stats,
            treemap,
            treemap_context_node: None,
            toast: None,
            screenshot_path,
            screenshot_requested: false,
            screenshot_frames: 0,
        };

        if let Some(scan_path) = initial_scan {
            app.begin_scan(scan_path, &cc.egui_ctx);
        }

        app
    }

    fn save_config(&self) {
        AppConfig {
            theme_mode: self.theme.mode,
            font_scale: self.font_scale,
            cushion_relief: self.cushion_relief,
            min_treemap_file_size: self.min_treemap_file_size,
            color_mode: self.color_mode,
            treemap_height_frac: self.treemap_height_frac,
            types_panel_width: self.types_panel_width,
            show_free_space: self.show_free_space,
            show_types_panel: self.show_types_panel,
        }
        .save();
    }

    pub(super) fn reset_to_defaults(&mut self, ctx: &egui::Context) {
        let def = AppConfig::default();
        self.font_scale = def.font_scale;
        self.cushion_relief = def.cushion_relief;
        self.min_treemap_file_size = def.min_treemap_file_size;
        self.color_mode = def.color_mode;
        self.treemap_height_frac = def.treemap_height_frac;
        self.types_panel_width = def.types_panel_width;
        self.show_free_space = def.show_free_space;
        self.show_types_panel = def.show_types_panel;
        self.set_theme_mode(def.theme_mode, ctx);
        self.set_toast("Settings reset to defaults".to_string());
    }

    fn toggle_theme(&mut self, ctx: &egui::Context) {
        let next = match self.theme.mode {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        };
        self.set_theme_mode(next, ctx);
    }

    fn set_theme_mode(&mut self, mode: ThemeMode, ctx: &egui::Context) {
        self.theme = FxTheme::from_mode(mode);
        self.theme.apply_to_egui(ctx, self.font_scale);
        if let Some(arena) = &self.arena {
            let scope = if self.scoped_ext_root == INVALID_NODE
                || (self.scoped_ext_root as usize) >= arena.nodes.len()
            {
                arena.root
            } else {
                self.scoped_ext_root
            };
            self.ext_stats
                .request(arena, scope, &self.theme, self.arena_generation);
        }
        self.treemap.invalidate();
        self.save_config();
    }

    fn begin_scan(&mut self, path: PathBuf, ctx: &egui::Context) {
        if let Some(handle) = self.scan_handle.take() {
            handle
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.path_input = path.to_string_lossy().to_string();
        self.scan_error = None;
        self.scan_progress_files = 0;
        self.scan_progress_dirs = 0;
        self.scan_progress_bytes = 0;
        self.scan_handle = Some(start_scan(path, self.theme, ctx.clone()));
    }

    fn poll_ext_stats(&mut self) {
        let mut latest: Option<ExtStatsResult> = None;
        while let Ok(res) = self.ext_stats.res_rx.try_recv() {
            latest = Some(res);
        }
        if let Some(res) = latest {
            if res.generation == self.arena_generation && res.scope == self.scoped_ext_root {
                self.scoped_extensions = res.stats;
            }
        }
    }

    fn poll_scan(&mut self) {
        let Some(handle) = &self.scan_handle else {
            return;
        };

        let mut finished: Option<Result<Arc<MftArena>, String>> = None;
        while let Ok(msg) = handle.rx.try_recv() {
            match msg {
                ScanUpdate::Progress { files, dirs, bytes } => {
                    self.scan_progress_files = files;
                    self.scan_progress_dirs = dirs;
                    self.scan_progress_bytes = bytes;
                }
                ScanUpdate::Finished(res) => {
                    finished = Some(res);
                }
            }
        }

        if let Some(res) = finished {
            self.scan_handle = None;
            match res {
                Ok(arena) => {
                    let root = arena.root;
                    self.expanded.clear();
                    self.expanded.insert(root);
                    self.selected_node = Some(root);
                    self.treemap_zoom_root = root;
                    self.scoped_ext_root = root;
                    self.scoped_extensions = arena.extensions.clone();
                    self.arena = Some(arena);
                    self.arena_generation = self.arena_generation.wrapping_add(1);
                    self.treemap.reset_for_new_arena();
                    self.rebuild_visible_rows();
                }
                Err(err) => {
                    self.scan_error = Some(err);
                }
            }
        }
    }

    fn rebuild_visible_rows(&mut self) {
        self.visible_rows.clear();
        let Some(arena) = &self.arena else {
            return;
        };
        let filter = self.filter_input.trim();
        let has_filter = !filter.is_empty();

        if !has_filter {
            fn visit_unfiltered(
                arena: &MftArena,
                id: u32,
                depth: u16,
                expanded: &HashSet<u32>,
                out: &mut Vec<VisibleRow>,
            ) {
                let children = arena.children(id);
                let has_children = !children.is_empty();
                let is_expanded = has_children && expanded.contains(&id);
                out.push(VisibleRow {
                    node_id: id,
                    depth,
                    has_children,
                    is_expanded,
                });
                if is_expanded {
                    for &cid in children {
                        visit_unfiltered(arena, cid, depth + 1, expanded, out);
                    }
                }
            }
            visit_unfiltered(arena, arena.root, 0, &self.expanded, &mut self.visible_rows);
        } else {
            self.visible_rows.push(VisibleRow {
                node_id: arena.root,
                depth: 0,
                has_children: false,
                is_expanded: true,
            });
            for idx in 0..arena.nodes.len() {
                let id = idx as u32;
                if id == arena.root {
                    continue;
                }
                if matches_query(filter, arena.node_name(id)) {
                    self.visible_rows.push(VisibleRow {
                        node_id: id,
                        depth: 1,
                        has_children: false,
                        is_expanded: false,
                    });
                    if self.visible_rows.len() >= 25_000 {
                        break;
                    }
                }
            }
        }
    }

    fn update_scoped_extensions(&mut self, node_id: u32) {
        let Some(arena) = &self.arena else {
            return;
        };
        if (node_id as usize) >= arena.nodes.len() {
            return;
        }
        let scope = if arena.nodes[node_id as usize].is_dir() {
            node_id
        } else {
            let p = arena.nodes[node_id as usize].parent;
            if p == INVALID_NODE {
                arena.root
            } else {
                p
            }
        };
        if self.scoped_ext_root != scope {
            self.scoped_ext_root = scope;
            if scope == arena.root {
                self.scoped_extensions = arena.extensions.clone();
            } else {
                self.ext_stats
                    .request(arena, scope, &self.theme, self.arena_generation);
            }
        }
    }

    fn select_and_reveal(&mut self, node_id: u32) {
        let Some(arena) = &self.arena else {
            return;
        };
        if (node_id as usize) >= arena.nodes.len() {
            return;
        }
        let ancestors = arena.ancestors(node_id);
        for anc in ancestors {
            if anc != node_id {
                self.expanded.insert(anc);
            }
        }
        self.selected_node = Some(node_id);
        self.update_scoped_extensions(node_id);
        self.rebuild_visible_rows();
        if let Some(pos) = self.visible_rows.iter().position(|r| r.node_id == node_id) {
            self.scroll_to_row = Some(pos);
        }
    }

    fn export_csv(&mut self) {
        let Some(arena) = &self.arena else {
            self.set_toast("No scan results to export".to_string());
            return;
        };
        let Some(save_path) = rfd::FileDialog::new()
            .set_file_name("fxdisk_export.csv")
            .add_filter("CSV", &["csv"])
            .save_file()
        else {
            return;
        };

        match File::create(&save_path) {
            Ok(mut f) => {
                let _ = writeln!(
                    f,
                    "Path,Type,Size,Allocated,Files,Folders,Modified,Attributes"
                );
                let limit = self.visible_rows.len().min(100_000);
                for row in &self.visible_rows[..limit] {
                    let n = &arena.nodes[row.node_id as usize];
                    let path = arena.node_path(row.node_id);
                    let kind = if n.is_dir() { "Folder" } else { "File" };
                    let escaped = path.to_string_lossy().replace('"', "\"\"");
                    let _ = writeln!(
                        f,
                        "\"{}\",{},{},{},{},{},{},{}",
                        escaped,
                        kind,
                        n.size,
                        n.allocated,
                        n.file_count,
                        n.dir_count,
                        format_timestamp(n.modified_secs),
                        format_attributes(n.attrs),
                    );
                }
                self.set_toast(format!("Exported {} rows to CSV", limit));
            }
            Err(e) => {
                self.set_toast(format!("Export failed: {}", e));
            }
        }
    }

    fn open_help_file(&mut self) {
        if let Some(help_path) = find_help_file() {
            open_with_default_app(&help_path.to_string_lossy());
        } else {
            self.set_toast("Help file not found (docs/help.html)".to_string());
        }
    }

    fn set_toast(&mut self, msg: String) {
        self.toast = Some((msg, Instant::now()));
    }

    fn handle_screenshot_lifecycle(&mut self, ctx: &egui::Context) {
        let Some(shot_path) = self.screenshot_path.clone() else {
            return;
        };
        ctx.request_repaint();
        self.screenshot_frames += 1;

        let scan_done = self.scan_handle.is_none();
        let treemap_ready = self.arena.is_none() || self.treemap.texture.is_some();

        if scan_done && treemap_ready && self.screenshot_frames >= 6 && !self.screenshot_requested {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }

        let captured = ctx.input(|i| {
            i.events.iter().find_map(|ev| {
                if let egui::Event::Screenshot { image, .. } = ev {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });

        if let Some(color_image) = captured {
            let [w, h] = color_image.size;
            let raw: Vec<u8> = color_image
                .pixels
                .iter()
                .flat_map(|c| [c.r(), c.g(), c.b(), c.a()])
                .collect();
            if let Some(img) = image::RgbaImage::from_raw(w as u32, h as u32, raw) {
                if let Some(parent) = shot_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = img.save(&shot_path);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for FXtreeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_scan();
        self.poll_ext_stats();
        self.treemap.poll_upload(ctx);

        if self.filter_input != self.last_filter_applied {
            self.last_filter_applied = self.filter_input.clone();
            self.rebuild_visible_rows();
            self.treemap.invalidate();
        }

        // Order matters: Left Drive Rail spans full height; Right side has Telemetry, Action, Footer, and Workspace
        self.render_left_drive_rail(ctx);
        self.render_telemetry_bar(ctx);
        self.render_action_bar(ctx);
        self.render_diagnostic_footer(ctx);
        self.render_main_workspace(ctx);

        if self.show_settings {
            self.render_settings_modal(ctx);
        }
        if self.show_about {
            self.render_about_modal(ctx);
        }

        if let Some((msg, at)) = &self.toast {
            if at.elapsed().as_secs_f32() < 3.5 {
                egui::Area::new(egui::Id::new("fx_toast"))
                    .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -38.0))
                    .show(ctx, |ui| {
                        self.theme
                            .card_frame()
                            .fill(self.theme.surface_header)
                            .stroke(Stroke::new(1.0_f32, self.theme.crimson_border))
                            .show(ui, |ui| {
                                ui.label(RichText::new(msg).color(self.theme.text_primary));
                            });
                    });
            } else {
                self.toast = None;
            }
        }

        self.handle_screenshot_lifecycle(ctx);
    }
}

impl FXtreeApp {
    fn render_left_drive_rail(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        egui::SidePanel::left("fx_drive_rail")
            .exact_width(226.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(t.rail_bg)
                    .stroke(Stroke::new(1.0_f32, t.border))
                    .inner_margin(Margin::same(0.0)),
            )
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    // Brand Logo Header (top of rail, bottom-aligned 1.1.0 baseline)
                    egui::Frame::none()
                        .inner_margin(Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), 28.0),
                                egui::Layout::left_to_right(Align::Max),
                                |ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                                    let logo_opt = match t.mode {
                                        ThemeMode::Dark => &self.logo_dark,
                                        ThemeMode::Light => &self.logo_light,
                                    };
                                    if let Some(tex) = logo_opt {
                                        let sz = tex.size_vec2();
                                        let target_h = 26.0;
                                        let target_w = target_h * (sz.x / sz.y.max(1.0));
                                        ui.image((tex.id(), Vec2::new(target_w, target_h)));
                                    } else {
                                        let (mark_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(26.0, 22.0),
                                            Sense::hover(),
                                        );
                                        t.paint_fx_mark(ui.painter(), mark_rect);
                                        ui.label(
                                            RichText::new("FXdisk")
                                                .size(16.0)
                                                .strong()
                                                .color(t.text_primary),
                                        );
                                    }
                                    ui.label(
                                        RichText::new("1.1.0")
                                            .font(FontId::new(11.0, FontFamily::Monospace))
                                            .color(t.text_secondary),
                                    );
                                },
                            );
                        });

                    // Hairline divider
                    let div_rect = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 1.0),
                        Sense::hover(),
                    ).0;
                    ui.painter().rect_filled(div_rect, Rounding::ZERO, t.border_subtle);

                    // Footer height reservation
                    let footer_h = 52.0;
                    let list_h = (ui.available_height() - footer_h).max(100.0);

                    // Scrollable Drive Cards
                    let mut clicked_drive: Option<(usize, String)> = None;
                    egui::ScrollArea::vertical()
                        .id_salt("fx_drive_cards_scroll")
                        .max_height(list_h)
                        .show(ui, |ui| {
                            egui::Frame::none()
                                .inner_margin(Margin::symmetric(10.0, 10.0))
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 8.0);
                                    for (idx, drive) in self.drives.iter().enumerate() {
                                        let is_selected = self.selected_drive_idx == Some(idx);
                                        if render_drive_card(ui, drive, is_selected, &t) {
                                            clicked_drive = Some((idx, drive.root.clone()));
                                        }
                                    }
                                });
                        });

                    if let Some((idx, root)) = clicked_drive {
                        self.selected_drive_idx = Some(idx);
                        self.begin_scan(PathBuf::from(root), ctx);
                    }

                    // Push footer to bottom
                    let rem = (ui.available_height() - footer_h).max(0.0);
                    if rem > 0.0 {
                        ui.add_space(rem);
                    }

                    // Bottom-Left Pinned Footer (Settings, Theme Toggle Sun/Moon, & Info)
                    let fdiv_rect = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 1.0),
                        Sense::hover(),
                    ).0;
                    ui.painter().rect_filled(fdiv_rect, Rounding::ZERO, t.border_subtle);

                    egui::Frame::none()
                        .inner_margin(Margin::symmetric(12.0, 10.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if fx_vector_icon_button(ui, VectorIcon::Settings, 30.0, &t)
                                    .on_hover_text("Settings")
                                    .clicked()
                                {
                                    self.show_settings = true;
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                                        if fx_vector_icon_button(ui, VectorIcon::Info, 30.0, &t)
                                            .on_hover_text("About FXdisk")
                                            .clicked()
                                        {
                                            self.show_about = true;
                                        }
                                        if fx_vector_icon_button(ui, VectorIcon::Help, 30.0, &t)
                                            .on_hover_text("User Guide (Help)")
                                            .clicked()
                                        {
                                            self.open_help_file();
                                        }
                                        let (theme_icon, theme_tip) = match t.mode {
                                            ThemeMode::Dark => (VectorIcon::Sun, "Switch to Light Mode"),
                                            ThemeMode::Light => (VectorIcon::Moon, "Switch to Dark Mode"),
                                        };
                                        if fx_vector_icon_button(ui, theme_icon, 30.0, &t)
                                            .on_hover_text(theme_tip)
                                            .clicked()
                                        {
                                            self.toggle_theme(ctx);
                                        }
                                    },
                                );
                            });
                        });
                });
            });
    }

    fn render_telemetry_bar(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        egui::TopBottomPanel::top("fx_telemetry_bar")
            .frame(
                egui::Frame::none()
                    .fill(t.canvas_bg)
                    .stroke(Stroke::new(1.0_f32, t.border_subtle))
                    .inner_margin(Margin::symmetric(14.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);

                    if self.scan_handle.is_some() {
                        ui.spinner();
                        ui.label(
                            RichText::new("SCANNING")
                                .size(11.5)
                                .strong()
                                .color(t.status_warning),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Files: {}   Folders: {}   MFT/Data: {}",
                                format_count(self.scan_progress_files),
                                format_count(self.scan_progress_dirs),
                                format_bytes(self.scan_progress_bytes)
                            ))
                            .font(FontId::new(12.0, FontFamily::Monospace))
                            .color(t.text_secondary),
                        );
                        return;
                    }

                    if let Some(err) = &self.scan_error {
                        ui.label(
                            RichText::new(format!("Error: {}", err))
                                .size(12.0)
                                .color(t.status_error),
                        );
                        return;
                    }

                    let Some(arena) = &self.arena else {
                        if let Some(drv) = self.selected_drive_idx.and_then(|i| self.drives.get(i)) {
                            let title = if drv.label.is_empty() {
                                drv.root.clone()
                            } else {
                                format!("{} ({})", drv.root, drv.label)
                            };
                            ui.label(
                                RichText::new(title)
                                    .size(13.0)
                                    .strong()
                                    .color(t.text_primary),
                            );
                            badge(
                                ui,
                                &format!("{} $MFT", drv.fs_type),
                                t.surface_header,
                                t.text_secondary,
                                t.border,
                                t.spacing.badge_rounding,
                            );
                        } else {
                            ui.label(
                                RichText::new("Select a drive from the left rail or enter a path and click RESCAN.")
                                    .size(12.0)
                                    .color(t.text_secondary),
                            );
                        }
                        return;
                    };

                    // Active volume title + method badge + capacity bar + green free-space readout
                    let title = if arena.volume_label.is_empty() {
                        arena.root_path.to_string_lossy().to_string()
                    } else {
                        format!(
                            "{} ({})",
                            arena.root_path.to_string_lossy(),
                            arena.volume_label
                        )
                    };
                    ui.label(
                        RichText::new(title)
                            .size(13.0)
                            .strong()
                            .color(t.text_primary),
                    );

                    badge(
                        ui,
                        &arena.scan_method,
                        t.surface_header,
                        t.text_secondary,
                        t.border,
                        t.spacing.badge_rounding,
                    );

                    if arena.volume_total_bytes > 0 {
                        let used = arena
                            .volume_total_bytes
                            .saturating_sub(arena.volume_free_bytes);
                        let frac =
                            (used as f32 / arena.volume_total_bytes as f32).clamp(0.0, 1.0);

                        let (bar_rect, _) =
                            ui.allocate_exact_size(Vec2::new(82.0, 6.0), Sense::hover());
                        ui.painter()
                            .rect_filled(bar_rect, Rounding::same(2.0), t.surface_header);
                        let fill_rect = Rect::from_min_size(
                            bar_rect.min,
                            Vec2::new(bar_rect.width() * frac, bar_rect.height()),
                        );
                        ui.painter()
                            .rect_filled(fill_rect, Rounding::same(2.0), t.crimson);

                        ui.label(
                            RichText::new(format!("{} free", format_bytes(arena.volume_free_bytes)))
                                .font(FontId::new(11.5, FontFamily::Monospace))
                                .color(t.status_ready),
                        );
                    }

                    // Right-aligned tabular telemetry
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(16.0, 0.0);
                        let elapsed_str = if arena.scan_duration_secs < 1.0 {
                            format!("{:.0} ms", arena.scan_duration_secs * 1000.0)
                        } else {
                            format!("{:.2} s", arena.scan_duration_secs)
                        };

                        telemetry_kv(ui, "Elapsed:", &elapsed_str, &t);
                        telemetry_kv(ui, "Folders:", &format_count(arena.total_dirs), &t);
                        telemetry_kv(ui, "Files:", &format_count(arena.total_files), &t);
                        telemetry_kv(ui, "Scanned:", &format_bytes(arena.total_allocated), &t);
                    });
                });
            });
    }

    fn render_action_bar(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        let h = t.spacing.control_height;

        egui::TopBottomPanel::top("fx_action_bar")
            .frame(
                egui::Frame::none()
                    .fill(t.card_bg)
                    .stroke(Stroke::new(1.0_f32, t.border_subtle))
                    .inner_margin(Margin::symmetric(14.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);

                    // Editable path input
                    let path_resp = ui.add_sized(
                        [240.0, h],
                        egui::TextEdit::singleline(&mut self.path_input)
                            .hint_text("C:\\")
                            .vertical_align(Align::Center),
                    );
                    if path_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        let p = PathBuf::from(self.path_input.trim());
                        self.begin_scan(p, ctx);
                    }

                    // Browse... button
                    if fx_button(
                        ui,
                        "Browse...",
                        h,
                        t.surface_header,
                        t.text_primary,
                        t.border,
                        t.spacing.control_rounding,
                        false,
                    )
                    .clicked()
                    {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            self.begin_scan(folder, ctx);
                        }
                    }

                    // Wildcard filter input
                    ui.add_sized(
                        [180.0, h],
                        egui::TextEdit::singleline(&mut self.filter_input)
                            .hint_text("*.rs, *.exe")
                            .vertical_align(Align::Center),
                    );

                    // Free Space crimson checkbox
                    if fx_checkbox(ui, &mut self.show_free_space, "Free Space", &t).changed() {
                        self.treemap.invalidate();
                    }

                    // Right-aligned Export CSV + RESCAN CTA
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);

                        if self.scan_handle.is_some() {
                            if fx_button(
                                ui,
                                "CANCEL",
                                h,
                                t.crimson_active,
                                Color32::WHITE,
                                t.crimson_border,
                                t.spacing.control_rounding,
                                true,
                            )
                            .clicked()
                            {
                                if let Some(handle) = self.scan_handle.take() {
                                    handle
                                        .cancel
                                        .store(true, std::sync::atomic::Ordering::Relaxed);
                                }
                            }
                        } else if fx_button(
                            ui,
                            "RESCAN",
                            h,
                            t.crimson,
                            Color32::WHITE,
                            t.crimson_border,
                            t.spacing.control_rounding,
                            true,
                        )
                        .clicked()
                        {
                            let p = PathBuf::from(self.path_input.trim());
                            self.begin_scan(p, ctx);
                        }

                        if fx_button(
                            ui,
                            "Export CSV",
                            h,
                            t.surface_header,
                            t.text_primary,
                            t.border,
                            t.spacing.control_rounding,
                            false,
                        )
                        .clicked()
                        {
                            self.export_csv();
                        }
                    });
                });
            });
    }

    fn render_diagnostic_footer(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        egui::TopBottomPanel::bottom("fx_diagnostic_footer")
            .exact_height(28.0)
            .frame(
                egui::Frame::none()
                    .fill(t.card_bg)
                    .stroke(Stroke::new(1.0_f32, t.border))
                    .inner_margin(Margin::symmetric(14.0, 4.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);

                    let (dot_color, status_text) = if self.scan_handle.is_some() {
                        (t.status_warning, "SCANNING")
                    } else if self.scan_error.is_some() {
                        (t.status_error, "ERROR")
                    } else {
                        (t.status_ready, "READY")
                    };

                    let (dot_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                    ui.painter()
                        .circle_filled(dot_rect.center(), 3.5, dot_color);
                    ui.label(
                        RichText::new(status_text)
                            .size(11.0)
                            .strong()
                            .color(t.text_primary),
                    );

                    if let Some(arena) = &self.arena {
                        ui.label(
                            RichText::new(format!(
                                "Engine: {}   Nodes: {}   Vol Used: {}",
                                arena.scan_method,
                                format_count(arena.nodes.len() as u64),
                                format_bytes(arena.volume_used_bytes)
                            ))
                            .font(FontId::new(11.0, FontFamily::Monospace))
                            .color(t.text_secondary),
                        );
                    } else {
                        ui.label(
                            RichText::new("Engine: Direct NTFS $MFT + NtQueryDirectoryFile")
                                .size(11.0)
                                .color(t.text_secondary),
                        );
                    }
                });
            });
    }

    fn render_main_workspace(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(t.canvas_bg)
                    .inner_margin(Margin::same(8.0)),
            )
            .show(ctx, |ui| {
                let avail = ui.available_size();
                let splitter_h = 6.0_f32;
                let usable_h = (avail.y - splitter_h - 2.0).max(240.0);
                let bot_h =
                    (usable_h * self.treemap_height_frac).clamp(130.0, usable_h - 140.0);
                let top_h = (usable_h - bot_h).max(140.0);

                // Top Split using explicit exact-rect allocation (tree_rect | splitter_rect | file_types_rect)
                let upper_avail = ui.available_rect_before_wrap();
                let upper_rect = Rect::from_min_size(upper_avail.min, Vec2::new(avail.x, top_h));
                let types_w = if self.show_types_panel {
                    self.types_panel_width
                        .clamp(210.0, (avail.x * 0.45).max(230.0))
                } else {
                    38.0
                };
                let splitter_w = if self.show_types_panel { 6.0 } else { 4.0 };
                let splitter_x = (upper_rect.right() - types_w - splitter_w)
                    .max(upper_rect.left() + 200.0);

                let tree_rect = Rect::from_min_max(
                    upper_rect.min,
                    Pos2::new(splitter_x, upper_rect.max.y),
                );
                let splitter_rect = Rect::from_min_max(
                    Pos2::new(splitter_x, upper_rect.min.y),
                    Pos2::new(splitter_x + splitter_w, upper_rect.max.y),
                );
                let file_types_rect = Rect::from_min_max(
                    Pos2::new(splitter_x + splitter_w, upper_rect.min.y),
                    upper_rect.max,
                );

                ui.advance_cursor_after_rect(upper_rect);

                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(tree_rect), |ui| {
                    ui.set_clip_rect(tree_rect);
                    self.render_tree_card(ui);
                });

                if self.show_types_panel {
                    let vsplit_resp = ui.interact(
                        splitter_rect,
                        ui.id().with("fx_upper_vsplit"),
                        Sense::drag(),
                    );
                    if vsplit_resp.hovered() || vsplit_resp.dragged() {
                        ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
                    }
                    if vsplit_resp.dragged() {
                        let delta_x = vsplit_resp.drag_delta().x;
                        self.types_panel_width = (self.types_panel_width - delta_x)
                            .clamp(210.0, (avail.x * 0.48).max(230.0));
                    }
                    if vsplit_resp.drag_stopped() {
                        self.save_config();
                    }
                    let grip_c = if vsplit_resp.hovered() || vsplit_resp.dragged() {
                        t.crimson
                    } else {
                        t.border
                    };
                    let vc = splitter_rect.center();
                    ui.painter().line_segment(
                        [Pos2::new(vc.x, vc.y - 18.0), Pos2::new(vc.x, vc.y + 18.0)],
                        Stroke::new(2.0_f32, grip_c),
                    );
                }

                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(file_types_rect), |ui| {
                    ui.set_clip_rect(file_types_rect);
                    self.render_file_types_card(ui);
                });

                // Draggable horizontal splitter between Upper Workspace and Bottom Treemap
                let (hsplit_rect, hsplit_resp) =
                    ui.allocate_exact_size(Vec2::new(avail.x, splitter_h), Sense::drag());
                if hsplit_resp.hovered() || hsplit_resp.dragged() {
                    ctx.set_cursor_icon(CursorIcon::ResizeVertical);
                }
                if hsplit_resp.dragged() {
                    let delta_y = hsplit_resp.drag_delta().y;
                    self.treemap_height_frac =
                        (self.treemap_height_frac - delta_y / usable_h).clamp(0.18, 0.78);
                }
                if hsplit_resp.drag_stopped() {
                    self.save_config();
                }
                let hgrip_c = if hsplit_resp.hovered() || hsplit_resp.dragged() {
                    t.crimson
                } else {
                    t.border
                };
                let hc = hsplit_rect.center();
                ui.painter().line_segment(
                    [Pos2::new(hc.x - 24.0, hc.y), Pos2::new(hc.x + 24.0, hc.y)],
                    Stroke::new(2.0_f32, hgrip_c),
                );

                // Bottom Split: Cushion Squarified Treemap
                self.render_treemap_card(ui, avail.x, bot_h);
            });
    }

    fn render_tree_card(&mut self, ui: &mut egui::Ui) {
        let t = self.theme;
        let cell_h = ui.available_height();
        let cell_w = ui.available_width();
        egui::Frame::group(ui.style())
            .fill(t.card_bg)
            .stroke(Stroke::new(1.0_f32, t.border))
            .rounding(Rounding::same(t.spacing.card_rounding))
            .outer_margin(Margin::ZERO)
            .inner_margin(Margin::same(10.0))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new((cell_w - 22.0).max(200.0), (cell_h - 22.0).max(100.0)));
                ui.set_max_size(Vec2::new((cell_w - 22.0).max(200.0), (cell_h - 22.0).max(100.0)));
                if self.arena.is_none() {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("Select a drive from the left rail or click RESCAN")
                                .size(13.0)
                                .color(t.text_muted),
                        );
                    });
                    return;
                }

                        let mut toggle_expand: Option<u32> = None;
                        let mut select_id: Option<u32> = None;
                        let mut zoom_id: Option<u32> = None;
                        let mut ctx_toast: Option<String> = None;

                        let arena = Arc::clone(self.arena.as_ref().unwrap());
                        let total_rows = self.visible_rows.len();
                        let s = self.font_scale;
                        let row_h = (t.spacing.row_height * s).round();
                        let body_sz = 13.0 * s;
                        let mono_sz = 12.5 * s;
                        let icon_sz = (15.0 * s).clamp(13.0, 22.0);

                        let mut table = TableBuilder::new(ui)
                            .striped(true)
                            .resizable(true)
                            .cell_layout(egui::Layout::left_to_right(Align::Center))
                            .column(Column::remainder().at_least(150.0))
                            .column(Column::initial(104.0).at_least(80.0))
                            .column(Column::initial(78.0).at_least(62.0))
                            .column(Column::initial(78.0).at_least(62.0))
                            .column(Column::initial(64.0).at_least(48.0))
                            .column(Column::initial(62.0).at_least(48.0))
                            .column(Column::initial(114.0).at_least(96.0))
                            .column(Column::initial(48.0).at_least(40.0));

                        if let Some(target_row) = self.scroll_to_row.take() {
                            table = table.scroll_to_row(target_row, Some(Align::Center));
                        }

                        table
                            .header(t.spacing.header_height, |mut header| {
                                let cols = [
                                    ("NAME", false),
                                    ("% PARENT", false),
                                    ("SIZE ↓", true),
                                    ("ALLOCATED", true),
                                    ("FILES", true),
                                    ("FOLDERS", true),
                                    ("MODIFIED", false),
                                    ("ATTRS", false),
                                ];
                                for (title, right) in cols {
                                    header.col(|ui| {
                                        if right {
                                            ui.with_layout(
                                                egui::Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(title)
                                                            .size(10.5)
                                                            .strong()
                                                            .color(t.text_secondary),
                                                    );
                                                },
                                            );
                                        } else {
                                            if title == "MODIFIED" {
                                                ui.add_space(8.0);
                                            }
                                            ui.label(
                                                RichText::new(title)
                                                    .size(10.5)
                                                    .strong()
                                                    .color(t.text_secondary),
                                            );
                                        }
                                    });
                                }
                            })
                            .body(|body| {
                                body.rows(row_h, total_rows, |mut row| {
                                    let r_idx = row.index();
                                    let vrow = self.visible_rows[r_idx];
                                    let node = &arena.nodes[vrow.node_id as usize];
                                    let is_selected = self.selected_node == Some(vrow.node_id);

                                    row.set_selected(is_selected);

                                    row.col(|ui| {
                                        if is_selected {
                                            let r = ui.max_rect();
                                            ui.painter().line_segment(
                                                [
                                                    Pos2::new(r.min.x, r.min.y),
                                                    Pos2::new(r.min.x, r.max.y),
                                                ],
                                                Stroke::new(3.0_f32, t.crimson_border),
                                            );
                                        }
                                        let indent = (vrow.depth as f32) * 16.0;
                                        ui.add_space(indent);

                                        if vrow.has_children {
                                            let (caret_rect, caret_resp) = ui.allocate_exact_size(
                                                Vec2::splat(16.0),
                                                Sense::click(),
                                            );
                                            paint_caret(
                                                ui.painter(),
                                                caret_rect,
                                                vrow.is_expanded,
                                                if caret_resp.hovered() {
                                                    t.text_primary
                                                } else {
                                                    t.text_secondary
                                                },
                                            );
                                            if caret_resp.clicked() {
                                                toggle_expand = Some(vrow.node_id);
                                            }
                                        } else {
                                            ui.add_space(16.0);
                                        }

                                        let (icon_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(icon_sz, icon_sz),
                                            Sense::hover(),
                                        );
                                        paint_node_icon(
                                            ui.painter(),
                                            icon_rect,
                                            node.is_dir(),
                                            t.extension_color(arena.node_ext(vrow.node_id)),
                                            t.crimson,
                                        );

                                        let name = arena.node_name(vrow.node_id);
                                        let resp = ui.add(
                                            egui::Label::new(
                                                RichText::new(name)
                                                    .size(body_sz)
                                                    .color(t.text_primary),
                                            )
                                            .truncate()
                                            .selectable(false)
                                            .sense(Sense::click()),
                                        );
                                        if resp.clicked() {
                                            select_id = Some(vrow.node_id);
                                        }
                                        if resp.double_clicked() && node.is_dir() {
                                            zoom_id = Some(vrow.node_id);
                                        }
                                        resp.context_menu(|ui| {
                                            render_item_context_menu(
                                                ui,
                                                &arena,
                                                vrow.node_id,
                                                &mut select_id,
                                                &mut zoom_id,
                                                &mut ctx_toast,
                                            );
                                        });
                                    });

                                    row.col(|ui| {
                                        let parent_alloc = if node.parent != INVALID_NODE {
                                            arena.nodes[node.parent as usize].allocated.max(1)
                                        } else {
                                            node.allocated.max(1)
                                        };
                                        let pct = ((node.allocated as f64 / parent_alloc as f64)
                                            * 100.0)
                                            .clamp(0.0, 100.0)
                                            as f32;

                                        let bar_w = 46.0;
                                        let (bar_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(bar_w, 6.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            bar_rect,
                                            Rounding::same(2.0),
                                            t.input_bg,
                                        );
                                        let fill_w = (bar_w * (pct / 100.0)).max(if pct > 0.0 {
                                            2.0
                                        } else {
                                            0.0
                                        });
                                        if fill_w > 0.0 {
                                            let fill_rect = Rect::from_min_size(
                                                bar_rect.min,
                                                Vec2::new(fill_w, bar_rect.height()),
                                            );
                                            ui.painter().rect_filled(
                                                fill_rect,
                                                Rounding::same(2.0),
                                                t.crimson,
                                            );
                                        }

                                        ui.label(
                                            RichText::new(format!("{:5.1}%", pct))
                                                .font(FontId::new(mono_sz, FontFamily::Monospace))
                                                .color(t.text_secondary),
                                        );
                                    });

                                    row.col(|ui| {
                                        mono_right_sz(ui, &format_bytes(node.size), mono_sz, t.text_primary);
                                    });

                                    row.col(|ui| {
                                        mono_right_sz(
                                            ui,
                                            &format_bytes(node.allocated),
                                            mono_sz,
                                            t.text_secondary,
                                        );
                                    });

                                    row.col(|ui| {
                                        let txt = if node.is_dir() {
                                            format_count(node.file_count)
                                        } else {
                                            "—".to_string()
                                        };
                                        mono_right_sz(ui, &txt, mono_sz, t.text_secondary);
                                    });

                                    row.col(|ui| {
                                        let txt = if node.is_dir() {
                                            format_count(node.dir_count)
                                        } else {
                                            "—".to_string()
                                        };
                                        mono_right_sz(ui, &txt, mono_sz, t.text_secondary);
                                    });

                                    row.col(|ui| {
                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new(format_timestamp(node.modified_secs))
                                                .font(FontId::new(mono_sz, FontFamily::Monospace))
                                                .color(t.text_muted),
                                        );
                                    });

                                    row.col(|ui| {
                                        ui.label(
                                            RichText::new(format_attributes(node.attrs))
                                                .font(FontId::new(mono_sz, FontFamily::Monospace))
                                                .color(t.text_muted),
                                        );
                                    });
                                });
                            });

                        if let Some(id) = toggle_expand {
                            if self.expanded.contains(&id) {
                                self.expanded.remove(&id);
                            } else {
                                self.expanded.insert(id);
                            }
                            self.rebuild_visible_rows();
                        }
                        if let Some(id) = select_id {
                            self.selected_node = Some(id);
                            self.update_scoped_extensions(id);
                        }
                        if let Some(id) = zoom_id {
                            self.treemap_zoom_root = id;
                            self.treemap.invalidate();
                        }
                        if let Some(msg) = ctx_toast {
                            self.set_toast(msg);
                        }
            });
    }

    fn render_file_types_card(&mut self, ui: &mut egui::Ui) {
        let t = self.theme;
        let cell_h = ui.available_height();
        let cell_w = ui.available_width();
        egui::Frame::group(ui.style())
            .fill(t.card_bg)
            .stroke(Stroke::new(1.0_f32, t.border))
            .rounding(Rounding::same(t.spacing.card_rounding))
            .outer_margin(Margin::ZERO)
            .inner_margin(Margin::same(10.0))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new((cell_w - 22.0).max(24.0), (cell_h - 22.0).max(100.0)));
                ui.set_max_size(Vec2::new((cell_w - 22.0).max(24.0), (cell_h - 22.0).max(100.0)));
                if !self.show_types_panel {
                    ui.vertical_centered(|ui| {
                        if ui.button("<").clicked() {
                            self.show_types_panel = true;
                        }
                    });
                    return;
                }

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("FILE TYPES")
                                    .size(11.0)
                                    .strong()
                                    .color(t.text_primary),
                            );
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                let mode_lbl = match self.color_mode {
                                    ColorMode::FileType => "Shade: File Type",
                                    ColorMode::FileSize => "Shade: File Size",
                                };
                                if fx_button(
                                    ui,
                                    mode_lbl,
                                    20.0,
                                    t.surface_header,
                                    t.text_secondary,
                                    t.border,
                                    t.spacing.badge_rounding,
                                    false,
                                )
                                .on_hover_text("Toggle Treemap Shade Key: File Type / File Size")
                                .clicked()
                                {
                                    self.color_mode = match self.color_mode {
                                        ColorMode::FileType => ColorMode::FileSize,
                                        ColorMode::FileSize => ColorMode::FileType,
                                    };
                                    self.treemap.invalidate();
                                    self.save_config();
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);

                        if self.scoped_extensions.is_empty() {
                            ui.label(RichText::new("No files in scope").color(t.text_muted));
                            return;
                        }

                        let total_alloc: u64 = self
                            .scoped_extensions
                            .iter()
                            .map(|e| e.allocated_bytes)
                            .sum::<u64>()
                            .max(1);

                        let mut clicked_ext: Option<String> = None;
                        egui::ScrollArea::vertical()
                            .id_salt("file_types_scroll")
                            .auto_shrink([false, false])
                            .max_height(ui.available_height())
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(4.0, 5.0);
                                let row_w = ui.available_width();
                                for stat in self.scoped_extensions.iter().take(120) {
                                    let pct = (stat.allocated_bytes as f64 / total_alloc as f64)
                                        * 100.0;
                                    let norm_ext = if stat.ext == "(no ext)" {
                                        String::new()
                                    } else {
                                        stat.ext.trim_start_matches('.').to_ascii_lowercase()
                                    };
                                    let is_hl = self.selected_ext_highlight.as_ref() == Some(&norm_ext);

                                    let (row_rect, row_resp) = ui.allocate_exact_size(
                                        Vec2::new(row_w, 20.0),
                                        Sense::click(),
                                    );
                                    if is_hl {
                                        ui.painter().rect_filled(
                                            row_rect,
                                            Rounding::same(2.0),
                                            t.row_selected,
                                        );
                                        ui.painter().rect_stroke(
                                            row_rect,
                                            Rounding::same(2.0),
                                            Stroke::new(1.0_f32, t.crimson_border),
                                        );
                                    } else if row_resp.hovered() {
                                        ui.painter().rect_filled(
                                            row_rect,
                                            Rounding::same(2.0),
                                            t.row_hover,
                                        );
                                    }

                                    let sw_rect = Rect::from_min_size(
                                        Pos2::new(row_rect.min.x + 4.0, row_rect.center().y - 5.0),
                                        Vec2::splat(10.0),
                                    );
                                    ui.painter().rect_filled(
                                        sw_rect,
                                        Rounding::same(2.0),
                                        stat.color,
                                    );

                                    // Fixed right-aligned columns: [bar 30px] [8px] [size ~68px] [8px] [count ~56px]
                                    let count_x = row_rect.max.x - 4.0;
                                    let size_x = row_rect.max.x - 66.0;
                                    let bar_w = 28.0;
                                    let bar_x = row_rect.max.x - 168.0;
                                    let label_max_x = (bar_x - 6.0).max(sw_rect.max.x + 36.0);

                                    let ext_clip = Rect::from_min_max(
                                        Pos2::new(sw_rect.max.x + 6.0, row_rect.min.y),
                                        Pos2::new(label_max_x, row_rect.max.y),
                                    );
                                    ui.painter().with_clip_rect(ext_clip).text(
                                        Pos2::new(sw_rect.max.x + 6.0, row_rect.center().y),
                                        Align2::LEFT_CENTER,
                                        &stat.ext,
                                        FontId::new(11.5, FontFamily::Proportional),
                                        t.text_primary,
                                    );

                                    if bar_x > sw_rect.max.x + 48.0 {
                                        let bar_rect = Rect::from_min_size(
                                            Pos2::new(bar_x, row_rect.center().y - 2.5),
                                            Vec2::new(bar_w, 5.0),
                                        );
                                        ui.painter().rect_filled(
                                            bar_rect,
                                            Rounding::same(2.0),
                                            t.input_bg,
                                        );
                                        let fill_w = (bar_w * (pct as f32 / 100.0)).max(1.5);
                                        ui.painter().rect_filled(
                                            Rect::from_min_size(
                                                bar_rect.min,
                                                Vec2::new(fill_w, 5.0),
                                            ),
                                            Rounding::same(2.0),
                                            if is_hl { t.crimson } else { stat.color },
                                        );
                                    }

                                    ui.painter().text(
                                        Pos2::new(size_x, row_rect.center().y),
                                        Align2::RIGHT_CENTER,
                                        format_bytes(stat.allocated_bytes),
                                        FontId::new(11.0, FontFamily::Monospace),
                                        t.text_primary,
                                    );
                                    ui.painter().text(
                                        Pos2::new(count_x, row_rect.center().y),
                                        Align2::RIGHT_CENTER,
                                        format_count(stat.file_count),
                                        FontId::new(10.5, FontFamily::Monospace),
                                        t.text_secondary,
                                    );

                                    if row_resp.hovered() {
                                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                    }
                                    if row_resp.clicked() {
                                        clicked_ext = Some(norm_ext);
                                    }
                                }
                            });

                        if let Some(ext) = clicked_ext {
                            if self.selected_ext_highlight.as_ref() == Some(&ext) {
                                self.selected_ext_highlight = None;
                            } else {
                                self.selected_ext_highlight = Some(ext);
                            }
                        }
            });
    }

    fn render_treemap_card(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let t = self.theme;
        ui.allocate_ui_with_layout(
            Vec2::new(width, height),
            egui::Layout::top_down(Align::Min),
            |ui| {
                t.card_frame()
                    .inner_margin(Margin::same(12.0))
                    .show(ui, |ui| {
                        let inner_w = (width - 26.0).max(200.0);
                        let inner_h = (height - 26.0).max(80.0);
                        ui.set_min_size(Vec2::new(inner_w, inner_h));
                        ui.set_max_size(Vec2::new(inner_w, inner_h));

                        // Header bar: TREEMAP + 26px path box + 26x26 nav icon buttons + 26px Min dropdown + Legend
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                            ui.spacing_mut().interact_size.y = 26.0;
                            ui.label(
                                RichText::new("TREEMAP")
                                    .size(11.0)
                                    .strong()
                                    .color(t.text_primary),
                            );
                            if let Some(arena) = &self.arena {
                                let breadcrumb_id = self
                                    .selected_node
                                    .filter(|&id| (id as usize) < arena.nodes.len())
                                    .unwrap_or(self.treemap_zoom_root);
                                if breadcrumb_id != INVALID_NODE
                                    && (breadcrumb_id as usize) < arena.nodes.len()
                                {
                                    let zpath = arena.node_path(breadcrumb_id);
                                    path_box_26(ui, &zpath.to_string_lossy(), &t);

                                    let can_zoom_in = self.selected_node.is_some_and(|sel| {
                                        (sel as usize) < arena.nodes.len()
                                            && arena.nodes[sel as usize].is_dir()
                                            && sel != self.treemap_zoom_root
                                    });
                                    let can_up_or_reset = self.treemap_zoom_root != INVALID_NODE
                                        && self.treemap_zoom_root != arena.root
                                        && (self.treemap_zoom_root as usize) < arena.nodes.len();

                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
                                        if fx_nav_icon_button(
                                            ui,
                                            VectorNavIcon::ZoomIn,
                                            can_zoom_in,
                                            "Zoom Treemap into Selected Folder",
                                            &t,
                                        ) {
                                            if let Some(sel) = self.selected_node {
                                                self.treemap_zoom_root = sel;
                                                self.treemap.invalidate();
                                            }
                                        }
                                        if fx_nav_icon_button(
                                            ui,
                                            VectorNavIcon::Up,
                                            can_up_or_reset,
                                            "Go Up One Folder Level",
                                            &t,
                                        ) {
                                            let p =
                                                arena.nodes[self.treemap_zoom_root as usize].parent;
                                            self.treemap_zoom_root = if p == INVALID_NODE {
                                                arena.root
                                            } else {
                                                p
                                            };
                                            self.treemap.invalidate();
                                        }
                                        if fx_nav_icon_button(
                                            ui,
                                            VectorNavIcon::Home,
                                            can_up_or_reset,
                                            "Reset Treemap to Drive Root",
                                            &t,
                                        ) {
                                            self.treemap_zoom_root = arena.root;
                                            self.treemap.invalidate();
                                        }
                                    });
                                }
                            }

                            // Compact Min Treemap File Size quick-selector (26px height)
                            let min_lbl = min_size_label(self.min_treemap_file_size);
                            egui::ComboBox::from_id_salt("fx_tm_min_size")
                                .width(86.0)
                                .height(26.0)
                                .selected_text(
                                    RichText::new(format!("Min: {}", min_lbl))
                                        .size(11.0)
                                        .color(t.text_secondary),
                                )
                                .show_ui(ui, |ui| {
                                    for (lbl, bytes) in MIN_SIZE_PRESETS {
                                        if ui
                                            .selectable_value(
                                                &mut self.min_treemap_file_size,
                                                bytes,
                                                lbl,
                                            )
                                            .changed()
                                        {
                                            self.treemap.invalidate();
                                            self.save_config();
                                        }
                                    }
                                });

                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(12.0, 0.0);
                                match self.color_mode {
                                    ColorMode::FileType => {
                                        legend_item(ui, t.treemap.code_db.start, "Code/DB", &t);
                                        legend_item(ui, t.treemap.images_design.start, "Images", &t);
                                        legend_item(ui, t.treemap.media.start, "Media", &t);
                                        legend_item(ui, t.treemap.exec_libs.start, "Exec/Libs", &t);
                                        legend_item(
                                            ui,
                                            t.treemap.models_archives.start,
                                            "Models/Archives",
                                            &t,
                                        );
                                    }
                                    ColorMode::FileSize => {
                                        legend_item(
                                            ui,
                                            t.size_luminance_color(1024),
                                            "< 1 MB",
                                            &t,
                                        );
                                        legend_item(
                                            ui,
                                            t.size_luminance_color(50 * 1024 * 1024),
                                            "1–100 MB",
                                            &t,
                                        );
                                        legend_item(
                                            ui,
                                            t.size_luminance_color(2 * 1024 * 1024 * 1024),
                                            "≥ 1 GB",
                                            &t,
                                        );
                                    }
                                }
                            });
                        });

                        ui.add_space(6.0);

                        let canvas_avail = ui.available_size();
                        let (canvas_rect, response) = ui.allocate_exact_size(
                            Vec2::new(canvas_avail.x.max(16.0), canvas_avail.y.max(16.0)),
                            Sense::click(),
                        );

                        if let Some(arena) = self.arena.clone() {
                            let arena = &arena;
                            let zoom_root = if self.treemap_zoom_root == INVALID_NODE {
                                arena.root
                            } else {
                                self.treemap_zoom_root
                            };
                            let px_w = canvas_rect.width().floor().max(16.0) as usize;
                            let px_h = canvas_rect.height().floor().max(16.0) as usize;

                            self.treemap.request_if_needed(
                                arena,
                                zoom_root,
                                px_w,
                                px_h,
                                self.show_free_space,
                                self.color_mode,
                                self.cushion_relief,
                                self.min_treemap_file_size,
                                &self.filter_input,
                                &self.theme,
                                self.arena_generation,
                            );

                            let tex_ready = self.treemap.rendered_generation
                                == self.arena_generation
                                && self.treemap.texture.is_some();
                            if tex_ready {
                                let tex = self.treemap.texture.as_ref().unwrap();
                                let img_rect = Rect::from_min_size(
                                    canvas_rect.min,
                                    Vec2::new(
                                        self.treemap.rendered_width as f32,
                                        self.treemap.rendered_height as f32,
                                    ),
                                );
                                ui.painter().image(
                                    tex.id(),
                                    img_rect,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );

                                // Paint crisp in-cell labels where space permits
                                for tm_rect in &self.treemap.rects {
                                    let r = tm_rect.to_egui_rect(canvas_rect.min);
                                    let rw = r.width();
                                    let rh = r.height();

                                    if tm_rect.is_free_space {
                                        if rw >= 76.0 && rh >= 38.0 {
                                            let cp = ui.painter().with_clip_rect(r.shrink(4.0));
                                            let center = r.center();
                                            cp.text(
                                                Pos2::new(center.x, center.y - 8.0),
                                                Align2::CENTER_CENTER,
                                                "FREE SPACE",
                                                FontId::new(11.0, FontFamily::Proportional),
                                                t.text_secondary,
                                            );
                                            cp.text(
                                                Pos2::new(center.x, center.y + 8.0),
                                                Align2::CENTER_CENTER,
                                                format_bytes(arena.volume_free_bytes),
                                                FontId::new(11.0, FontFamily::Monospace),
                                                t.text_secondary,
                                            );
                                        }
                                        continue;
                                    }

                                    let nid = tm_rect.node_id;
                                    if (nid as usize) >= arena.nodes.len() {
                                        continue;
                                    }
                                    if rw >= 72.0 && rh >= 34.0 {
                                        let (name_str, size_val) = if tm_rect.consolidated_count > 0 {
                                            (
                                                format!(
                                                    "[{} files < {}]",
                                                    format_count(tm_rect.consolidated_count as u64),
                                                    min_size_label(self.min_treemap_file_size)
                                                ),
                                                tm_rect.consolidated_bytes,
                                            )
                                        } else {
                                            let node = &arena.nodes[nid as usize];
                                            (
                                                arena.node_name(nid).to_string(),
                                                node.allocated.max(node.size),
                                            )
                                        };
                                        let fg = Color32::WHITE;
                                        let shadow = Color32::BLACK;
                                        let cp = ui.painter().with_clip_rect(r.shrink(5.0));
                                        let size_str = format_bytes(size_val);
                                        let name_pos = Pos2::new(r.min.x + 6.0, r.min.y + 5.0);
                                        let size_pos = Pos2::new(r.min.x + 6.0, r.max.y - 5.0);
                                        cp.text(
                                            name_pos + Vec2::new(1.0, 1.0),
                                            Align2::LEFT_TOP,
                                            &name_str,
                                            FontId::new(11.0, FontFamily::Proportional),
                                            shadow,
                                        );
                                        cp.text(
                                            size_pos + Vec2::new(1.0, 1.0),
                                            Align2::LEFT_BOTTOM,
                                            &size_str,
                                            FontId::new(10.5, FontFamily::Monospace),
                                            shadow,
                                        );
                                        cp.text(
                                            name_pos,
                                            Align2::LEFT_TOP,
                                            name_str,
                                            FontId::new(11.0, FontFamily::Proportional),
                                            fg,
                                        );
                                        cp.text(
                                            size_pos,
                                            Align2::LEFT_BOTTOM,
                                            size_str,
                                            FontId::new(10.5, FontFamily::Monospace),
                                            fg,
                                        );
                                    }
                                }

                                // Highlight matching files if an extension is selected in FILE TYPES
                                if let Some(hl_ext) = &self.selected_ext_highlight {
                                    for tm_rect in &self.treemap.rects {
                                        if tm_rect.is_free_space || tm_rect.consolidated_count > 0 {
                                            continue;
                                        }
                                        let nid = tm_rect.node_id;
                                        if (nid as usize) < arena.nodes.len()
                                            && arena.node_ext(nid).eq_ignore_ascii_case(hl_ext)
                                        {
                                            let r = tm_rect.to_egui_rect(canvas_rect.min);
                                            if r.width() >= 2.0 && r.height() >= 2.0 {
                                                ui.painter().rect_stroke(
                                                    r,
                                                    Rounding::ZERO,
                                                    Stroke::new(1.5_f32, Color32::WHITE),
                                                );
                                            }
                                        }
                                    }
                                }

                                // Clean 1px structural border around the entire Treemap viewport container
                                ui.painter().rect_stroke(
                                    img_rect,
                                    Rounding::ZERO,
                                    Stroke::new(1.0_f32, t.border),
                                );

                                // Border-only high-contrast selection outline (zero interior wash)
                                if let Some(sel) = self.selected_node {
                                    if let Some(tm_rect) = self.treemap.find_rect_for_node(sel) {
                                        let r = tm_rect.to_egui_rect(canvas_rect.min);
                                        match t.mode {
                                            ThemeMode::Dark => {
                                                ui.painter().rect_stroke(
                                                    r.expand(1.0),
                                                    Rounding::ZERO,
                                                    Stroke::new(1.0_f32, Color32::BLACK),
                                                );
                                                ui.painter().rect_stroke(
                                                    r,
                                                    Rounding::ZERO,
                                                    Stroke::new(2.0_f32, Color32::WHITE),
                                                );
                                            }
                                            ThemeMode::Light => {
                                                ui.painter().rect_stroke(
                                                    r.expand(0.5),
                                                    Rounding::ZERO,
                                                    Stroke::new(2.0_f32, Color32::from_rgb(0x14, 0x14, 0x14)),
                                                );
                                                if r.width() > 4.0 && r.height() > 4.0 {
                                                    ui.painter().rect_stroke(
                                                        r.shrink(1.0),
                                                        Rounding::ZERO,
                                                        Stroke::new(1.0_f32, Color32::WHITE),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }

                                if let Some(pointer) = response.hover_pos() {
                                    let local = pointer - canvas_rect.min;
                                    if let Some(hit) = self.treemap.hit_test(local.x, local.y) {
                                        let hl = hit.to_egui_rect(canvas_rect.min);
                                        ui.painter().rect_stroke(
                                            hl,
                                            Rounding::ZERO,
                                            Stroke::new(1.5_f32, Color32::WHITE),
                                        );

                                        if hit.is_free_space {
                                            egui::show_tooltip_at_pointer(
                                                ui.ctx(),
                                                ui.layer_id(),
                                                egui::Id::new("fx_tm_tip"),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new("Free Space")
                                                            .strong()
                                                            .color(t.status_ready),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "Available: {}",
                                                            format_bytes(arena.volume_free_bytes)
                                                        ))
                                                        .font(FontId::new(
                                                            12.0,
                                                            FontFamily::Monospace,
                                                        )),
                                                    );
                                                },
                                            );
                                        } else if hit.consolidated_count > 0 {
                                            let nid = hit.node_id;
                                            let parent_path = arena.node_path(nid);
                                            let parent_alloc = arena.nodes[nid as usize].allocated.max(1);
                                            let pct = (hit.consolidated_bytes as f64 / parent_alloc as f64) * 100.0;
                                            egui::show_tooltip_at_pointer(
                                                ui.ctx(),
                                                ui.layer_id(),
                                                egui::Id::new("fx_tm_tip"),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "[{} files < {}]",
                                                            format_count(hit.consolidated_count as u64),
                                                            min_size_label(self.min_treemap_file_size)
                                                        ))
                                                        .strong()
                                                        .color(t.text_primary),
                                                    );
                                                    ui.label(
                                                        RichText::new(parent_path.to_string_lossy().to_string())
                                                            .size(11.5)
                                                            .color(t.text_secondary),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "Combined: {}   ({:.2}%)",
                                                            format_bytes(hit.consolidated_bytes),
                                                            pct
                                                        ))
                                                        .font(FontId::new(11.5, FontFamily::Monospace))
                                                        .color(t.status_info),
                                                    );
                                                },
                                            );
                                        } else {
                                            let nid = hit.node_id;
                                            let n = &arena.nodes[nid as usize];
                                            let parent_alloc = if n.parent != INVALID_NODE {
                                                arena.nodes[n.parent as usize].allocated.max(1)
                                            } else {
                                                n.allocated.max(1)
                                            };
                                            let pct = (n.allocated as f64 / parent_alloc as f64)
                                                * 100.0;
                                            let full_path = arena.node_path(nid);

                                            egui::show_tooltip_at_pointer(
                                                ui.ctx(),
                                                ui.layer_id(),
                                                egui::Id::new("fx_tm_tip"),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(arena.node_name(nid))
                                                            .strong()
                                                            .color(t.text_primary),
                                                    );
                                                    ui.label(
                                                        RichText::new(
                                                            full_path.to_string_lossy().to_string(),
                                                        )
                                                        .size(11.5)
                                                        .color(t.text_secondary),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "Logical: {}   Allocated: {}   ({:.2}%)",
                                                            format_bytes(n.size),
                                                            format_bytes(n.allocated),
                                                            pct
                                                        ))
                                                        .font(FontId::new(
                                                            11.5,
                                                            FontFamily::Monospace,
                                                        ))
                                                        .color(t.status_info),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "Modified: {}",
                                                            format_timestamp(n.modified_secs)
                                                        ))
                                                        .font(FontId::new(
                                                            11.5,
                                                            FontFamily::Monospace,
                                                        ))
                                                        .color(t.text_muted),
                                                    );
                                                },
                                            );

                                            if response.clicked() {
                                                self.select_and_reveal(nid);
                                            } else if response.double_clicked() {
                                                let target_zoom = if n.is_dir() {
                                                    nid
                                                } else if n.parent != INVALID_NODE {
                                                    n.parent
                                                } else {
                                                    arena.root
                                                };
                                                self.treemap_zoom_root = target_zoom;
                                                self.treemap.invalidate();
                                            }
                                            if response.secondary_clicked() {
                                                self.treemap_context_node = Some(nid);
                                            }
                                        }
                                    }
                                }

                                if let Some(ctx_nid) = self.treemap_context_node {
                                    let mut tm_select: Option<u32> = None;
                                    let mut tm_zoom: Option<u32> = None;
                                    let mut tm_toast: Option<String> = None;
                                    response.context_menu(|ui| {
                                        render_item_context_menu(
                                            ui,
                                            arena,
                                            ctx_nid,
                                            &mut tm_select,
                                            &mut tm_zoom,
                                            &mut tm_toast,
                                        );
                                    });
                                    if let Some(id) = tm_select {
                                        self.select_and_reveal(id);
                                    }
                                    if let Some(id) = tm_zoom {
                                        self.treemap_zoom_root = id;
                                        self.treemap.invalidate();
                                    }
                                    if let Some(msg) = tm_toast {
                                        self.set_toast(msg);
                                    }
                                }
                            } else {
                                ui.centered_and_justified(|ui| {
                                    ui.label(
                                        RichText::new("Rendering cushion treemap...")
                                            .color(t.text_secondary),
                                    );
                                });
                            }
                        } else {
                            ui.painter().rect_filled(
                                canvas_rect,
                                Rounding::ZERO,
                                t.input_bg,
                            );
                            ui.painter().rect_stroke(
                                canvas_rect,
                                Rounding::ZERO,
                                Stroke::new(1.0_f32, t.border),
                            );
                        }
                    });
            },
        );
    }

}

fn render_item_context_menu(
    ui: &mut egui::Ui,
    arena: &MftArena,
    node_id: u32,
    select_id: &mut Option<u32>,
    zoom_id: &mut Option<u32>,
    toast: &mut Option<String>,
) {
    if (node_id as usize) >= arena.nodes.len() {
        return;
    }
    let node = &arena.nodes[node_id as usize];
    let full_path = arena.node_path(node_id);
    let full_str = full_path.to_string_lossy().to_string();
    let parent_str = full_path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| full_str.clone());

    if ui.button("Open in File Explorer").clicked() {
        let _ = std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", full_str))
            .spawn();
        ui.close_menu();
    }

    let open_label = if node.is_dir() {
        "Open Folder"
    } else {
        "Open / Launch"
    };
    if ui.button(open_label).clicked() {
        let _ = std::process::Command::new("explorer.exe")
            .arg(&full_str)
            .spawn();
        ui.close_menu();
    }

    ui.separator();

    if ui.button("Copy Full Path").clicked() {
        ui.ctx().copy_text(full_str.clone());
        *toast = Some("Copied full path to clipboard".to_string());
        ui.close_menu();
    }

    if ui.button("Copy Parent Folder Path").clicked() {
        ui.ctx().copy_text(parent_str);
        *toast = Some("Copied parent folder path to clipboard".to_string());
        ui.close_menu();
    }

    if ui.button("Zoom Treemap to Folder").clicked() {
        let target_dir = if node.is_dir() {
            node_id
        } else if node.parent != INVALID_NODE {
            node.parent
        } else {
            arena.root
        };
        *select_id = Some(target_dir);
        *zoom_id = Some(target_dir);
        ui.close_menu();
    }

    ui.separator();

    if ui.button("Properties").clicked() {
        open_windows_properties(&full_str);
        ui.close_menu();
    }
}

#[cfg(target_os = "windows")]
fn open_windows_properties(path: &str) {
    shell_execute_verb(path, "properties");
}

#[cfg(target_os = "windows")]
fn open_with_default_app(path: &str) {
    shell_execute_verb(path, "open");
}

#[cfg(target_os = "windows")]
fn shell_execute_verb(path: &str, verb_str: &str) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;

    #[repr(C)]
    #[allow(non_snake_case)]
    struct SHELLEXECUTEINFOW {
        cbSize: u32,
        fMask: u32,
        hwnd: *mut core::ffi::c_void,
        lpVerb: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShow: i32,
        hInstApp: *mut core::ffi::c_void,
        lpIDList: *mut core::ffi::c_void,
        lpClass: *const u16,
        hkeyClass: *mut core::ffi::c_void,
        dwHotKey: u32,
        hIcon: *mut core::ffi::c_void,
        hProcess: *mut core::ffi::c_void,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteExW(pExecInfo: *mut SHELLEXECUTEINFOW) -> i32;
    }

    const SEE_MASK_INVOKEIDLIST: u32 = 0x0000_000C;
    const SW_SHOW: i32 = 5;

    let verb: Vec<u16> = OsStr::new(verb_str)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let file: Vec<u16> = OsStr::new(path).encode_wide().chain(Some(0)).collect();

    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST,
        hwnd: null_mut(),
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: null_mut(),
        lpDirectory: null_mut(),
        nShow: SW_SHOW,
        hInstApp: null_mut(),
        lpIDList: null_mut(),
        lpClass: null_mut(),
        hkeyClass: null_mut(),
        dwHotKey: 0,
        hIcon: null_mut(),
        hProcess: null_mut(),
    };

    unsafe {
        ShellExecuteExW(&mut info);
    }
}

#[cfg(not(target_os = "windows"))]
fn open_windows_properties(_path: &str) {}

#[cfg(not(target_os = "windows"))]
fn open_with_default_app(_path: &str) {}

fn find_help_file() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidates = [
                dir.join("docs").join("help.html"),
                dir.join("help.html"),
            ];
            for c in candidates {
                if c.is_file() {
                    return Some(c);
                }
            }
            if let Some(root) = dir.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
                let dev_help = root.join("docs").join("help.html");
                if dev_help.is_file() {
                    return Some(dev_help);
                }
            }
        }
    }
    let cwd_help = PathBuf::from("docs").join("help.html");
    if cwd_help.is_file() {
        return Some(cwd_help);
    }
    None
}

fn render_drive_card(
    ui: &mut egui::Ui,
    drive: &DriveInfo,
    is_selected: bool,
    t: &FxTheme,
) -> bool {
    let w = ui.available_width();
    let h = 64.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());

    let bg = if is_selected {
        t.crimson_card_fill
    } else if resp.hovered() {
        t.row_hover
    } else {
        t.card_bg
    };
    let border = if is_selected {
        t.crimson_border
    } else {
        t.border
    };

    ui.painter()
        .rect_filled(rect, Rounding::same(t.spacing.card_rounding), bg);
    ui.painter().rect_stroke(
        rect,
        Rounding::same(t.spacing.card_rounding),
        Stroke::new(1.0_f32, border),
    );

    let inner = rect.shrink2(Vec2::new(10.0, 8.0));

    // Row 1: Drive icon + Letter: Label (left) + FS type (right)
    let letter = drive.root.trim_end_matches('\\');
    let title = if drive.label.is_empty() {
        letter.to_string()
    } else {
        format!("{} {}", letter, drive.label)
    };
    let icon_rect = Rect::from_min_size(Pos2::new(inner.min.x, inner.min.y + 1.0), Vec2::new(13.0, 11.0));
    let icon_color = if is_selected { t.crimson_border } else { t.text_secondary };
    ui.painter()
        .rect_stroke(icon_rect, Rounding::same(2.0), Stroke::new(1.2_f32, icon_color));
    ui.painter().circle_filled(
        Pos2::new(icon_rect.max.x - 3.5, icon_rect.center().y),
        1.2,
        icon_color,
    );

    ui.painter().text(
        Pos2::new(inner.max.x, inner.min.y),
        Align2::RIGHT_TOP,
        &drive.fs_type,
        FontId::new(10.5, FontFamily::Proportional),
        t.text_secondary,
    );

    let title_clip = Rect::from_min_max(
        Pos2::new(inner.min.x + 18.0, inner.min.y - 1.0),
        Pos2::new(inner.max.x - 36.0, inner.min.y + 16.0),
    );
    ui.painter().with_clip_rect(title_clip).text(
        Pos2::new(inner.min.x + 18.0, inner.min.y),
        Align2::LEFT_TOP,
        title,
        FontId::new(12.0, FontFamily::Proportional),
        t.text_primary,
    );

    // Row 2: Capacity bar
    let bar_rect = Rect::from_min_size(
        Pos2::new(inner.min.x, inner.min.y + 22.0),
        Vec2::new(inner.width(), 4.5),
    );
    ui.painter()
        .rect_filled(bar_rect, Rounding::same(2.0), t.surface_header);
    if drive.total_bytes > 0 {
        let used = drive.total_bytes.saturating_sub(drive.free_bytes);
        let frac = (used as f32 / drive.total_bytes as f32).clamp(0.0, 1.0);
        let fill_w = (bar_rect.width() * frac).max(2.0);
        let fill_color = if is_selected { t.crimson } else { t.text_muted };
        ui.painter().rect_filled(
            Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height())),
            Rounding::same(2.0),
            fill_color,
        );
    }

    // Row 3: Free (left) + Total (right)
    ui.painter().text(
        Pos2::new(inner.min.x, inner.max.y),
        Align2::LEFT_BOTTOM,
        format!("{} free", format_bytes(drive.free_bytes)),
        FontId::new(10.5, FontFamily::Monospace),
        t.text_secondary,
    );
    ui.painter().text(
        Pos2::new(inner.max.x, inner.max.y),
        Align2::RIGHT_BOTTOM,
        format_bytes(drive.total_bytes),
        FontId::new(10.5, FontFamily::Monospace),
        t.text_secondary,
    );

    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn telemetry_kv(ui: &mut egui::Ui, label: &str, value: &str, t: &FxTheme) {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        label,
        0.0,
        egui::TextFormat {
            font_id: FontId::new(11.5, FontFamily::Proportional),
            color: t.text_secondary,
            ..Default::default()
        },
    );
    job.append(
        &format!(" {}", value),
        0.0,
        egui::TextFormat {
            font_id: FontId::new(11.5, FontFamily::Monospace),
            color: t.text_primary,
            ..Default::default()
        },
    );
    ui.label(job);
}

fn legend_item(ui: &mut egui::Ui, color: Color32, label: &str, t: &FxTheme) {
    // Note: called inside right_to_left, so add label first, then swatch on its left
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 0.0);
        ui.label(RichText::new(label).size(11.0).color(t.text_secondary));
        let (sw, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
        ui.painter().rect_filled(sw, Rounding::same(2.0), color);
    });
}

#[derive(Clone, Copy)]
enum VectorNavIcon {
    ZoomIn,
    Up,
    Home,
}

fn path_box_26(ui: &mut egui::Ui, text: &str, t: &FxTheme) {
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        FontId::new(11.0, FontFamily::Monospace),
        t.text_secondary,
    );
    let w = (galley.size().x + 16.0).clamp(44.0, 260.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::hover());
    ui.painter().rect_filled(
        rect,
        Rounding::same(t.spacing.control_rounding),
        t.surface_header,
    );
    ui.painter().rect_stroke(
        rect,
        Rounding::same(t.spacing.control_rounding),
        Stroke::new(1.0_f32, t.border),
    );
    let clip = rect.shrink2(Vec2::new(8.0, 2.0));
    ui.painter().with_clip_rect(clip).galley(
        Pos2::new(clip.min.x, rect.center().y - galley.size().y * 0.5),
        galley,
        t.text_secondary,
    );
}

fn fx_nav_icon_button(
    ui: &mut egui::Ui,
    icon: VectorNavIcon,
    enabled: bool,
    tooltip: &str,
    t: &FxTheme,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), sense);
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let bg = if !enabled {
        t.surface_header.gamma_multiply(0.35)
    } else if hovered {
        t.row_hover
    } else {
        t.surface_header
    };
    let border = if !enabled {
        t.border.gamma_multiply(0.35)
    } else if hovered {
        t.crimson_border
    } else {
        t.border
    };
    let fg = if !enabled {
        t.text_primary.gamma_multiply(0.35)
    } else if hovered {
        Color32::WHITE
    } else {
        t.text_primary
    };

    ui.painter()
        .rect_filled(rect, Rounding::same(t.spacing.control_rounding), bg);
    ui.painter().rect_stroke(
        rect,
        Rounding::same(t.spacing.control_rounding),
        Stroke::new(1.0_f32, border),
    );

    let c = rect.center();
    let st = Stroke::new(1.5_f32, fg);
    match icon {
        VectorNavIcon::ZoomIn => {
            let lens_c = Pos2::new(c.x - 1.5, c.y - 1.5);
            ui.painter().circle_stroke(lens_c, 4.6, st);
            ui.painter().line_segment(
                [
                    Pos2::new(lens_c.x + 3.2, lens_c.y + 3.2),
                    Pos2::new(c.x + 5.8, c.y + 5.8),
                ],
                Stroke::new(1.7_f32, fg),
            );
            // '+' inside lens
            ui.painter().line_segment(
                [
                    Pos2::new(lens_c.x - 2.1, lens_c.y),
                    Pos2::new(lens_c.x + 2.1, lens_c.y),
                ],
                Stroke::new(1.3_f32, fg),
            );
            ui.painter().line_segment(
                [
                    Pos2::new(lens_c.x, lens_c.y - 2.1),
                    Pos2::new(lens_c.x, lens_c.y + 2.1),
                ],
                Stroke::new(1.3_f32, fg),
            );
        }
        VectorNavIcon::Up => {
            ui.painter().line_segment(
                [Pos2::new(c.x, c.y + 5.0), Pos2::new(c.x, c.y - 4.5)],
                st,
            );
            ui.painter().line_segment(
                [Pos2::new(c.x - 4.0, c.y - 0.5), Pos2::new(c.x, c.y - 4.8)],
                st,
            );
            ui.painter().line_segment(
                [Pos2::new(c.x + 4.0, c.y - 0.5), Pos2::new(c.x, c.y - 4.8)],
                st,
            );
        }
        VectorNavIcon::Home => {
            // Roof
            ui.painter().line_segment(
                [Pos2::new(c.x - 5.5, c.y - 0.5), Pos2::new(c.x, c.y - 5.2)],
                st,
            );
            ui.painter().line_segment(
                [Pos2::new(c.x + 5.5, c.y - 0.5), Pos2::new(c.x, c.y - 5.2)],
                st,
            );
            // Walls + base
            ui.painter().line_segment(
                [Pos2::new(c.x - 4.0, c.y - 1.5), Pos2::new(c.x - 4.0, c.y + 4.8)],
                st,
            );
            ui.painter().line_segment(
                [Pos2::new(c.x + 4.0, c.y - 1.5), Pos2::new(c.x + 4.0, c.y + 4.8)],
                st,
            );
            ui.painter().line_segment(
                [Pos2::new(c.x - 4.0, c.y + 4.8), Pos2::new(c.x + 4.0, c.y + 4.8)],
                st,
            );
        }
    }

    let resp = resp.on_hover_text(tooltip);
    enabled && resp.clicked()
}

#[derive(Clone, Copy)]
enum VectorIcon {
    Settings,
    Help,
    Info,
    Sun,
    Moon,
}

fn fx_vector_icon_button(
    ui: &mut egui::Ui,
    icon: VectorIcon,
    size: f32,
    t: &FxTheme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let bg = if resp.hovered() {
        t.row_hover
    } else {
        t.surface_header
    };
    let border = if resp.hovered() {
        t.crimson_border
    } else {
        t.border
    };
    ui.painter()
        .rect_filled(rect, Rounding::same(t.spacing.control_rounding), bg);
    ui.painter().rect_stroke(
        rect,
        Rounding::same(t.spacing.control_rounding),
        Stroke::new(1.0_f32, border),
    );

    let c = rect.center();
    let fg = if resp.hovered() {
        t.text_primary
    } else {
        t.text_secondary
    };
    match icon {
        VectorIcon::Settings => {
            ui.painter()
                .circle_stroke(c, 4.5, Stroke::new(1.6_f32, fg));
            ui.painter().circle_filled(c, 1.6, fg);
            for i in 0..6 {
                let ang = (i as f32) * std::f32::consts::TAU / 6.0;
                let p0 = Pos2::new(c.x + ang.cos() * 4.8, c.y + ang.sin() * 4.8);
                let p1 = Pos2::new(c.x + ang.cos() * 6.8, c.y + ang.sin() * 6.8);
                ui.painter()
                    .line_segment([p0, p1], Stroke::new(1.8_f32, fg));
            }
        }
        VectorIcon::Help => {
            ui.painter()
                .circle_stroke(c, 6.5, Stroke::new(1.4_f32, fg));
            ui.painter().text(
                Pos2::new(c.x, c.y + 0.2),
                Align2::CENTER_CENTER,
                "?",
                FontId::new(10.5, FontFamily::Proportional),
                fg,
            );
        }
        VectorIcon::Info => {
            ui.painter()
                .circle_stroke(c, 6.5, Stroke::new(1.4_f32, fg));
            ui.painter()
                .circle_filled(Pos2::new(c.x, c.y - 3.0), 1.1, fg);
            ui.painter().line_segment(
                [Pos2::new(c.x, c.y - 0.5), Pos2::new(c.x, c.y + 3.6)],
                Stroke::new(1.6_f32, fg),
            );
        }
        VectorIcon::Sun => {
            ui.painter()
                .circle_stroke(c, 3.6, Stroke::new(1.5_f32, fg));
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::TAU / 8.0;
                let p0 = Pos2::new(c.x + ang.cos() * 5.2, c.y + ang.sin() * 5.2);
                let p1 = Pos2::new(c.x + ang.cos() * 7.2, c.y + ang.sin() * 7.2);
                ui.painter()
                    .line_segment([p0, p1], Stroke::new(1.4_f32, fg));
            }
        }
        VectorIcon::Moon => {
            ui.painter().circle_filled(c, 5.8, fg);
            ui.painter()
                .circle_filled(Pos2::new(c.x + 2.6, c.y - 1.8), 4.6, bg);
        }
    }
    resp
}

fn fx_checkbox(ui: &mut egui::Ui, checked: &mut bool, label: &str, t: &FxTheme) -> egui::Response {
    let text_galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::new(12.0, FontFamily::Proportional),
        t.text_primary,
    );
    let box_sz = 15.0;
    let total_w = box_sz + 7.0 + text_galley.size().x + 4.0;
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(total_w, 24.0), Sense::click());

    if resp.clicked() {
        *checked = !*checked;
        resp.mark_changed();
    }

    let box_rect = Rect::from_min_size(
        Pos2::new(rect.min.x, rect.center().y - box_sz * 0.5),
        Vec2::splat(box_sz),
    );
    let fill = if *checked { t.crimson } else { t.input_bg };
    let border = if *checked {
        t.crimson_border
    } else if resp.hovered() {
        t.crimson_border
    } else {
        t.border
    };

    ui.painter()
        .rect_filled(box_rect, Rounding::same(t.spacing.badge_rounding), fill);
    ui.painter().rect_stroke(
        box_rect,
        Rounding::same(t.spacing.badge_rounding),
        Stroke::new(1.0_f32, border),
    );

    if *checked {
        let c = box_rect.center();
        let stroke = Stroke::new(1.8_f32, Color32::WHITE);
        ui.painter()
            .line_segment([Pos2::new(c.x - 3.5, c.y + 0.5), Pos2::new(c.x - 1.0, c.y + 3.0)], stroke);
        ui.painter()
            .line_segment([Pos2::new(c.x - 1.0, c.y + 3.0), Pos2::new(c.x + 4.0, c.y - 3.0)], stroke);
    }

    ui.painter().galley(
        Pos2::new(box_rect.max.x + 7.0, rect.center().y - text_galley.size().y * 0.5),
        text_galley,
        t.text_primary,
    );

    resp
}

#[allow(clippy::too_many_arguments)]
fn fx_button(
    ui: &mut egui::Ui,
    text: &str,
    height: f32,
    fill: Color32,
    fg: Color32,
    border: Color32,
    rounding: f32,
    strong: bool,
) -> egui::Response {
    let mut rt = RichText::new(text).size(12.0).color(fg);
    if strong {
        rt = rt.strong();
    }
    let btn = egui::Button::new(rt)
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(rounding))
        .min_size(Vec2::new(0.0, height));
    ui.add(btn)
}

fn badge(
    ui: &mut egui::Ui,
    text: &str,
    fill: Color32,
    fg: Color32,
    border: Color32,
    rounding: f32,
) {
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(rounding))
        .inner_margin(Margin::symmetric(7.0, 2.0))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .font(FontId::new(10.5, FontFamily::Monospace))
                    .color(fg),
            );
        });
}

fn mono_right_sz(ui: &mut egui::Ui, text: &str, size: f32, color: Color32) {
    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
        ui.label(
            RichText::new(text)
                .font(FontId::new(size, FontFamily::Monospace))
                .color(color),
        );
    });
}

fn paint_caret(painter: &egui::Painter, rect: Rect, expanded: bool, color: Color32) {
    let c = rect.center();
    let pts = if expanded {
        vec![
            Pos2::new(c.x - 4.0, c.y - 2.5),
            Pos2::new(c.x + 4.0, c.y - 2.5),
            Pos2::new(c.x, c.y + 3.0),
        ]
    } else {
        vec![
            Pos2::new(c.x - 2.5, c.y - 4.0),
            Pos2::new(c.x + 3.0, c.y),
            Pos2::new(c.x - 2.5, c.y + 4.0),
        ]
    };
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

fn paint_node_icon(
    painter: &egui::Painter,
    rect: Rect,
    is_dir: bool,
    file_color: Color32,
    folder_color: Color32,
) {
    let r = rect.shrink(1.5);
    if is_dir {
        let tab = Rect::from_min_size(r.min, Vec2::new(r.width() * 0.45, r.height() * 0.28));
        let body = Rect::from_min_max(Pos2::new(r.min.x, r.min.y + r.height() * 0.18), r.max);
        painter.rect_filled(tab, Rounding::same(1.5), folder_color);
        painter.rect_filled(body, Rounding::same(2.0), folder_color);
    } else {
        painter.rect_filled(r, Rounding::same(2.0), file_color);
    }
}
