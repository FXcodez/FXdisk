use crate::model::{matches_query, MftArena, INVALID_NODE};
use crate::theme::{FxTheme, ThemeMode};
use crossbeam_channel::{unbounded, Receiver, Sender};
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    FileType,
    FileSize,
}

#[derive(Clone, Copy, Debug)]
pub struct TreemapRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub node_id: u32,
    pub is_free_space: bool,
    pub consolidated_count: u32,
    pub consolidated_bytes: u64,
}

impl TreemapRect {
    #[inline]
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }

    #[inline]
    pub fn to_egui_rect(&self, origin: Pos2) -> Rect {
        Rect::from_min_max(
            Pos2::new(origin.x + self.x0, origin.y + self.y0),
            Pos2::new(origin.x + self.x1, origin.y + self.y1),
        )
    }
}

pub struct TreemapRequest {
    pub arena: Arc<MftArena>,
    pub zoom_root: u32,
    pub width: usize,
    pub height: usize,
    pub show_free_space: bool,
    pub color_mode: ColorMode,
    pub cushion_relief: f32,
    pub min_file_size: u64,
    pub filter: String,
    pub theme: FxTheme,
    pub generation: u64,
}

pub struct TreemapResult {
    pub image: ColorImage,
    pub rects: Vec<TreemapRect>,
    pub dir_bounds: HashMap<u32, TreemapRect>,
    pub zoom_root: u32,
    pub width: usize,
    pub height: usize,
    pub generation: u64,
}

pub struct TreemapController {
    req_tx: Sender<TreemapRequest>,
    res_rx: Receiver<TreemapResult>,
    pub texture: Option<TextureHandle>,
    pub rects: Vec<TreemapRect>,
    pub dir_bounds: HashMap<u32, TreemapRect>,
    pub rendered_zoom_root: u32,
    pub rendered_width: usize,
    pub rendered_height: usize,
    pub rendered_generation: u64,
    last_sent_key: Option<(u32, usize, usize, bool, ColorMode, u16, u64, String, u64)>,
}

impl TreemapController {
    pub fn new(ctx: egui::Context) -> Self {
        let (req_tx, req_rx) = unbounded::<TreemapRequest>();
        let (res_tx, res_rx) = unbounded::<TreemapResult>();

        std::thread::spawn(move || {
            while let Ok(mut latest) = req_rx.recv() {
                while let Ok(newer) = req_rx.try_recv() {
                    latest = newer;
                }
                let result = render_treemap_offscreen(&latest);
                if res_tx.send(result).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });

        Self {
            req_tx,
            res_rx,
            texture: None,
            rects: Vec::new(),
            dir_bounds: HashMap::new(),
            rendered_zoom_root: INVALID_NODE,
            rendered_width: 0,
            rendered_height: 0,
            rendered_generation: 0,
            last_sent_key: None,
        }
    }

    pub fn invalidate(&mut self) {
        self.last_sent_key = None;
    }

    pub fn reset_for_new_arena(&mut self) {
        self.last_sent_key = None;
        self.texture = None;
        self.rects.clear();
        self.dir_bounds.clear();
        self.rendered_zoom_root = INVALID_NODE;
        self.rendered_generation = 0;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn request_if_needed(
        &mut self,
        arena: &Arc<MftArena>,
        zoom_root: u32,
        width: usize,
        height: usize,
        show_free_space: bool,
        color_mode: ColorMode,
        cushion_relief: f32,
        min_file_size: u64,
        filter: &str,
        theme: &FxTheme,
        generation: u64,
    ) {
        if width < 16 || height < 16 {
            return;
        }
        let relief_key = (cushion_relief * 100.0).round() as u16;
        let key = (
            zoom_root,
            width,
            height,
            show_free_space,
            color_mode,
            relief_key,
            min_file_size,
            filter.to_string(),
            generation,
        );
        if self.last_sent_key.as_ref() == Some(&key) {
            return;
        }
        self.last_sent_key = Some(key);
        let _ = self.req_tx.send(TreemapRequest {
            arena: Arc::clone(arena),
            zoom_root,
            width,
            height,
            show_free_space,
            color_mode,
            cushion_relief,
            min_file_size,
            filter: filter.to_string(),
            theme: *theme,
            generation,
        });
    }

    pub fn poll_upload(&mut self, ctx: &egui::Context) {
        let mut latest: Option<TreemapResult> = None;
        while let Ok(res) = self.res_rx.try_recv() {
            latest = Some(res);
        }
        if let Some(res) = latest {
            let tex = ctx.load_texture("fxtree_cushion_treemap", res.image, TextureOptions::NEAREST);
            self.texture = Some(tex);
            self.rects = res.rects;
            self.dir_bounds = res.dir_bounds;
            self.rendered_zoom_root = res.zoom_root;
            self.rendered_width = res.width;
            self.rendered_height = res.height;
            self.rendered_generation = res.generation;
        }
    }

    #[inline]
    pub fn hit_test(&self, local_x: f32, local_y: f32) -> Option<&TreemapRect> {
        for r in self.rects.iter().rev() {
            if r.contains(local_x, local_y) {
                return Some(r);
            }
        }
        None
    }

    pub fn find_rect_for_node(&self, node_id: u32) -> Option<&TreemapRect> {
        if let Some(r) = self.dir_bounds.get(&node_id) {
            return Some(r);
        }
        self.rects
            .iter()
            .find(|r| !r.is_free_space && r.consolidated_count == 0 && r.node_id == node_id)
    }
}

#[derive(Clone, Copy)]
struct WeightedItem {
    node_id: u32,
    weight: u64,
    consolidated_count: u32,
}

fn is_volume_root_path(path: &std::path::Path) -> bool {
    let s = path.to_string_lossy();
    let b = s.as_bytes();
    (b.len() == 3 && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
        || (b.len() == 2 && b[1] == b':')
}

fn render_treemap_offscreen(req: &TreemapRequest) -> TreemapResult {
    let w = req.width;
    let h = req.height;
    let bg = req.theme.canvas_bg;
    let mut pixels = vec![bg; w * h];
    let mut rects = Vec::with_capacity(4096);
    let mut dir_bounds = HashMap::with_capacity(512);

    if (req.zoom_root as usize) < req.arena.nodes.len() {
        let is_vol_root =
            req.zoom_root == req.arena.root && is_volume_root_path(&req.arena.root_path);
        let include_free =
            req.show_free_space && is_vol_root && req.arena.volume_free_bytes > 0;

        let used_width_px = if include_free {
            let root_node = &req.arena.nodes[req.zoom_root as usize];
            let used_bytes = root_node.allocated.max(root_node.size).max(1) as f64;
            let free_bytes = req.arena.volume_free_bytes as f64;
            let frac = used_bytes / (used_bytes + free_bytes);
            (w as f64 * frac).round().clamp(4.0, (w - 4).max(4) as f64) as usize
        } else {
            w
        };

        layout_and_shade(
            req,
            req.zoom_root,
            0,
            0,
            used_width_px,
            h,
            0,
            None,
            &mut pixels,
            &mut rects,
            &mut dir_bounds,
        );

        if include_free && w > used_width_px + 1 {
            let free_color = req.theme.treemap.free_space.start;
            for y in 0..h {
                let row_offset = y * w;
                for x in used_width_px..w {
                    pixels[row_offset + x] = free_color;
                }
            }
            let free_border = match req.theme.mode {
                ThemeMode::Dark => Color32::from_rgb(0x33, 0x33, 0x33),
                ThemeMode::Light => Color32::from_rgb(0xCB, 0xD5, 0xE1),
            };
            draw_rect_border(
                used_width_px,
                0,
                w,
                h,
                w,
                h,
                free_border,
                &mut pixels,
            );
            rects.push(TreemapRect {
                x0: used_width_px as f32,
                y0: 0.0,
                x1: w as f32,
                y1: h as f32,
                node_id: INVALID_NODE,
                is_free_space: true,
                consolidated_count: 0,
                consolidated_bytes: req.arena.volume_free_bytes,
            });
        }
    }

    let image = ColorImage {
        size: [w, h],
        pixels,
    };

    TreemapResult {
        image,
        rects,
        dir_bounds,
        zoom_root: req.zoom_root,
        width: w,
        height: h,
        generation: req.generation,
    }
}

#[allow(clippy::too_many_arguments)]
fn layout_and_shade(
    req: &TreemapRequest,
    node_id: u32,
    px0: usize,
    py0: usize,
    px1: usize,
    py1: usize,
    depth: usize,
    parent_bounds: Option<(usize, usize, usize, usize)>,
    pixels: &mut [Color32],
    rects: &mut Vec<TreemapRect>,
    dir_bounds: &mut HashMap<u32, TreemapRect>,
) {
    if px0 >= px1 || py0 >= py1 {
        return;
    }
    let pw = px1 - px0;
    let ph = py1 - py0;

    let arena = &req.arena;
    let node = &arena.nodes[node_id as usize];
    let children = arena.children(node_id);

    if node.is_dir() {
        dir_bounds.insert(
            node_id,
            TreemapRect {
                x0: px0 as f32,
                y0: py0 as f32,
                x1: px1 as f32,
                y1: py1 as f32,
                node_id,
                is_free_space: false,
                consolidated_count: 0,
                consolidated_bytes: node.allocated.max(node.size),
            },
        );
    }

    if !node.is_dir() || children.is_empty() || pw < 4 || ph < 4 || depth >= 10 {
        paint_leaf_node(
            req,
            node_id,
            0,
            node.allocated.max(node.size),
            px0,
            py0,
            px1,
            py1,
            parent_bounds,
            pixels,
            rects,
        );
        return;
    }

    // Partition children into directories, files >= min_file_size, and consolidated < min_file_size
    let mut items: Vec<WeightedItem> = Vec::with_capacity(children.len());
    let mut culled_bytes: u64 = 0;
    let mut culled_count: u32 = 0;

    for &cid in children {
        let cn = &arena.nodes[cid as usize];
        let w = cn.allocated.max(cn.size);
        if w == 0 {
            continue;
        }
        if !cn.is_dir() && req.min_file_size > 0 && w < req.min_file_size {
            culled_bytes = culled_bytes.saturating_add(w);
            culled_count = culled_count.saturating_add(1);
        } else {
            items.push(WeightedItem {
                node_id: cid,
                weight: w,
                consolidated_count: 0,
            });
        }
    }

    if culled_bytes > 0 {
        items.push(WeightedItem {
            node_id,
            weight: culled_bytes,
            consolidated_count: culled_count,
        });
        items.sort_unstable_by(|a, b| b.weight.cmp(&a.weight));
    }

    if items.is_empty() {
        paint_leaf_node(
            req,
            node_id,
            0,
            node.allocated.max(node.size),
            px0,
            py0,
            px1,
            py1,
            parent_bounds,
            pixels,
            rects,
        );
        return;
    }

    let dir_rect = Some((px0, py0, px1, py1));
    let laid_out = squarify_exact(&items, px0, py0, px1, py1, node_id);
    for (item, bx0, by0, bx1, by1) in laid_out {
        if item.consolidated_count > 0 {
            paint_leaf_node(
                req,
                item.node_id,
                item.consolidated_count,
                item.weight,
                bx0,
                by0,
                bx1,
                by1,
                dir_rect,
                pixels,
                rects,
            );
        } else {
            layout_and_shade(
                req,
                item.node_id,
                bx0,
                by0,
                bx1,
                by1,
                depth + 1,
                dir_rect,
                pixels,
                rects,
                dir_bounds,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_leaf_node(
    req: &TreemapRequest,
    node_id: u32,
    consolidated_count: u32,
    bytes: u64,
    px0: usize,
    py0: usize,
    px1: usize,
    py1: usize,
    parent_bounds: Option<(usize, usize, usize, usize)>,
    pixels: &mut [Color32],
    rects: &mut Vec<TreemapRect>,
) {
    if px0 >= px1 || py0 >= py1 {
        return;
    }
    let arena = &req.arena;

    let base_color = if consolidated_count > 0 {
        req.theme.treemap.other_neutral.sample(0.45)
    } else if !req.filter.trim().is_empty() && !matches_query(&req.filter, arena.node_name(node_id)) {
        req.theme.input_bg
    } else {
        match req.color_mode {
            ColorMode::FileType => {
                let ext = arena.node_ext(node_id);
                req.theme.extension_color(ext)
            }
            ColorMode::FileSize => req.theme.size_luminance_color(bytes),
        }
    };

    shade_pillow_cushion(
        px0,
        py0,
        px1,
        py1,
        parent_bounds,
        req.width,
        base_color,
        req.cushion_relief,
        pixels,
    );

    rects.push(TreemapRect {
        x0: px0 as f32,
        y0: py0 as f32,
        x1: px1 as f32,
        y1: py1 as f32,
        node_id,
        is_free_space: false,
        consolidated_count,
        consolidated_bytes: bytes,
    });
}

/// True 3D parabolic pillow shading with zero harsh grid borders.
/// Brightness modulates smoothly from 0.35x at the outer edge up to 1.25x at the center,
/// combined with a top-left directional light bias and optional parent folder outer bevel.
#[allow(clippy::too_many_arguments)]
#[inline]
fn shade_pillow_cushion(
    px0: usize,
    py0: usize,
    px1: usize,
    py1: usize,
    parent_bounds: Option<(usize, usize, usize, usize)>,
    img_w: usize,
    base: Color32,
    cushion_relief: f32,
    pixels: &mut [Color32],
) {
    let w = (px1 - px0).max(1) as f64;
    let h = (py1 - py0).max(1) as f64;
    let relief = (cushion_relief as f64).clamp(0.0, 1.0);

    let br = base.r() as f64;
    let bg = base.g() as f64;
    let bb = base.b() as f64;

    let (par_x0, par_y0, par_w, par_h, has_parent) = match parent_bounds {
        Some((ax0, ay0, ax1, ay1)) if ax1 > ax0 && ay1 > ay0 => {
            (ax0 as f64, ay0 as f64, (ax1 - ax0) as f64, (ay1 - ay0) as f64, true)
        }
        _ => (0.0, 0.0, 1.0, 1.0, false),
    };

    for y in py0..py1 {
        let fy = y as f64 + 0.5;
        let ny = (2.0 * (fy - py0 as f64) / h - 1.0).clamp(-1.0, 1.0);
        let one_minus_ny2 = (1.0 - ny * ny).max(0.0);

        let p_ny_term = if has_parent {
            let pny = (2.0 * (fy - par_y0) / par_h - 1.0).clamp(-1.0, 1.0);
            (1.0 - pny * pny).max(0.0)
        } else {
            1.0
        };

        let row_offset = y * img_w;
        for x in px0..px1 {
            let fx = x as f64 + 0.5;
            let nx = (2.0 * (fx - px0 as f64) / w - 1.0).clamp(-1.0, 1.0);
            let h_leaf = (1.0 - nx * nx).max(0.0) * one_minus_ny2;

            let h_parent = if has_parent {
                let pnx = (2.0 * (fx - par_x0) / par_w - 1.0).clamp(-1.0, 1.0);
                let hp = (1.0 - pnx * pnx).max(0.0) * p_ny_term;
                0.82 + 0.18 * hp
            } else {
                1.0
            };

            // Subtle top-left directional light bias
            let light_bias = (1.0 - 0.16 * nx - 0.20 * ny).clamp(0.75, 1.25);
            let raw_intensity = (0.35 + 0.90 * h_leaf * light_bias) * h_parent;
            let intensity = (1.0 + (raw_intensity - 1.0) * relief).clamp(0.25, 1.32);

            let r = (br * intensity).clamp(0.0, 255.0) as u8;
            let g = (bg * intensity).clamp(0.0, 255.0) as u8;
            let b = (bb * intensity).clamp(0.0, 255.0) as u8;
            pixels[row_offset + x] = Color32::from_rgb(r, g, b);
        }
    }
}

fn draw_rect_border(
    px0: usize,
    py0: usize,
    px1: usize,
    py1: usize,
    img_w: usize,
    img_h: usize,
    color: Color32,
    pixels: &mut [Color32],
) {
    if px0 + 1 >= px1 || py0 + 1 >= py1 || px1 > img_w || py1 > img_h {
        return;
    }
    let top = py0;
    let bot = py1 - 1;
    for x in px0..px1 {
        pixels[top * img_w + x] = color;
        pixels[bot * img_w + x] = color;
    }
    let left = px0;
    let right = px1 - 1;
    for y in py0..py1 {
        pixels[y * img_w + left] = color;
        pixels[y * img_w + right] = color;
    }
}

/// Exact integer-snapped squarified layout:
/// - Last item in every row/column snaps to the exact parent boundary (zero sub-pixel holes)
/// - Any trailing items that would fall below 2x2 px are consolidated into a single block
fn squarify_exact(
    items: &[WeightedItem],
    mut px0: usize,
    mut py0: usize,
    px1: usize,
    py1: usize,
    parent_dir_id: u32,
) -> Vec<(WeightedItem, usize, usize, usize, usize)> {
    let total_weight: f64 = items.iter().map(|i| i.weight as f64).sum();
    if total_weight <= 0.0 || px0 >= px1 || py0 >= py1 {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(items.len());
    let mut idx = 0usize;
    let mut rem_weight = total_weight;

    while idx < items.len() {
        let w = px1.saturating_sub(px0);
        let h = py1.saturating_sub(py0);
        if w == 0 || h == 0 {
            break;
        }

        // If remaining space is too small (< 3px), consolidate all remaining items into one block
        if w < 3 || h < 3 {
            let rem_count: u32 = items[idx..]
                .iter()
                .map(|i| i.consolidated_count.max(1))
                .sum();
            let rem_bytes: u64 = items[idx..].iter().map(|i| i.weight).sum();
            out.push((
                WeightedItem {
                    node_id: parent_dir_id,
                    weight: rem_bytes,
                    consolidated_count: rem_count,
                },
                px0,
                py0,
                px1,
                py1,
            ));
            break;
        }

        let wf = w as f64;
        let hf = h as f64;
        let rem_area = wf * hf;
        let scale = rem_area / rem_weight.max(1.0);
        let short_side = wf.min(hf);

        let mut row: Vec<WeightedItem> = Vec::new();
        let mut row_area = 0.0f64;
        let mut row_weight = 0.0f64;

        while idx < items.len() {
            let item = items[idx];
            let area = item.weight as f64 * scale;
            if row.is_empty() {
                row.push(item);
                row_area += area;
                row_weight += item.weight as f64;
                idx += 1;
                continue;
            }
            let cur_worst = worst_aspect(&row, row_area, short_side, scale);
            row.push(item);
            let new_area = row_area + area;
            let new_worst = worst_aspect(&row, new_area, short_side, scale);
            if new_worst <= cur_worst {
                row_area = new_area;
                row_weight += item.weight as f64;
                idx += 1;
            } else {
                row.pop();
                break;
            }
        }

        let is_last_strip = idx >= items.len();

        if w >= h {
            let strip_w = if is_last_strip {
                w
            } else {
                ((row_area / hf).round() as usize).clamp(2, w)
            };
            let strip_x1 = (px0 + strip_w).min(px1);
            let mut cy = py0;
            let mut rem_row_w = row_weight.max(1.0);

            for (ri, item) in row.iter().enumerate() {
                let is_last_item = ri + 1 == row.len();
                let rem_h = py1.saturating_sub(cy);
                if rem_h == 0 {
                    break;
                }
                let ih = if is_last_item {
                    rem_h
                } else {
                    let frac = (item.weight as f64) / rem_row_w;
                    let raw = (rem_h as f64 * frac).round() as usize;
                    raw.clamp(1, rem_h)
                };
                let next_cy = (cy + ih).min(py1);
                if next_cy > cy {
                    out.push((*item, px0, cy, strip_x1, next_cy));
                }
                cy = next_cy;
                rem_row_w = (rem_row_w - item.weight as f64).max(1.0);
            }
            px0 = strip_x1;
        } else {
            let strip_h = if is_last_strip {
                h
            } else {
                ((row_area / wf).round() as usize).clamp(2, h)
            };
            let strip_y1 = (py0 + strip_h).min(py1);
            let mut cx = px0;
            let mut rem_row_w = row_weight.max(1.0);

            for (ri, item) in row.iter().enumerate() {
                let is_last_item = ri + 1 == row.len();
                let rem_w = px1.saturating_sub(cx);
                if rem_w == 0 {
                    break;
                }
                let iw = if is_last_item {
                    rem_w
                } else {
                    let frac = (item.weight as f64) / rem_row_w;
                    let raw = (rem_w as f64 * frac).round() as usize;
                    raw.clamp(1, rem_w)
                };
                let next_cx = (cx + iw).min(px1);
                if next_cx > cx {
                    out.push((*item, cx, py0, next_cx, strip_y1));
                }
                cx = next_cx;
                rem_row_w = (rem_row_w - item.weight as f64).max(1.0);
            }
            py0 = strip_y1;
        }

        rem_weight = (rem_weight - row_weight).max(1.0);
    }

    out
}

#[inline]
fn worst_aspect(row: &[WeightedItem], row_area: f64, side: f64, scale: f64) -> f64 {
    if row.is_empty() || row_area <= 0.0 || side <= 0.0 {
        return f64::MAX;
    }
    let s2 = side * side;
    let a2 = row_area * row_area;
    let mut worst = 0.0f64;
    for item in row {
        let a = (item.weight as f64 * scale).max(1e-6);
        let r1 = (s2 * a) / a2;
        let r2 = a2 / (s2 * a);
        let r = r1.max(r2);
        if r > worst {
            worst = r;
        }
    }
    worst
}
