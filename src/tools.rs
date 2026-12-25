//! Drawing tools (`src/tools.rs`):
//! - Tile-direct pressure/tilt-sensitive anti-aliased brush & eraser
//! - Fast scanline flood fill with flat visited array and tolerance
//! - Vector shape rasterizer (Line, Arrow, Rect, Ellipse, Polyline + closed fill) into CoW sparse tiles

use crate::config::{TILE_SIZE, TILE_SIZE_I32};
use crate::doc::{Document, LayerData, Tile, TileKey, TileMap, VectorKind, VectorObj};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Brush,
    Eraser,
    VectorPen,
    Shape,
    Fill,
    Move,
    Hand,
    Eyedropper,
}

impl Tool {
    pub fn all() -> &'static [Tool] {
        &[
            Tool::Brush,
            Tool::Eraser,
            Tool::VectorPen,
            Tool::Shape,
            Tool::Fill,
            Tool::Move,
            Tool::Hand,
            Tool::Eyedropper,
        ]
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Tool::Brush => "BRU",
            Tool::Eraser => "ERS",
            Tool::VectorPen => "PEN",
            Tool::Shape => "SHP",
            Tool::Fill => "FIL",
            Tool::Move => "MOV",
            Tool::Hand => "PAN",
            Tool::Eyedropper => "EYE",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tool::Brush => "BRUSH",
            Tool::Eraser => "ERASER",
            Tool::VectorPen => "VECTOR PEN",
            Tool::Shape => "SHAPE",
            Tool::Fill => "FILL",
            Tool::Move => "MOVE",
            Tool::Hand => "HAND/PAN",
            Tool::Eyedropper => "EYEDROP",
        }
    }

    pub fn hotkey(self) -> &'static str {
        match self {
            Tool::Brush => "B",
            Tool::Eraser => "E",
            Tool::VectorPen => "P",
            Tool::Shape => "S",
            Tool::Fill => "G",
            Tool::Move => "V",
            Tool::Hand => "H",
            Tool::Eyedropper => "I",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    Rect,
    Ellipse,
    Line,
    Arrow,
}

impl ShapeKind {
    pub fn cycle(self) -> Self {
        match self {
            ShapeKind::Rect => ShapeKind::Ellipse,
            ShapeKind::Ellipse => ShapeKind::Line,
            ShapeKind::Line => ShapeKind::Arrow,
            ShapeKind::Arrow => ShapeKind::Rect,
        }
    }

    pub fn to_vector_kind(self) -> VectorKind {
        match self {
            ShapeKind::Rect => VectorKind::Rect,
            ShapeKind::Ellipse => VectorKind::Ellipse,
            ShapeKind::Line => VectorKind::Line,
            ShapeKind::Arrow => VectorKind::Arrow,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ShapeKind::Rect => "RECT",
            ShapeKind::Ellipse => "OVAL",
            ShapeKind::Line => "LINE",
            ShapeKind::Arrow => "ARR",
        }
    }
}

/// Constrain a shape drag endpoint when `Shift` is held:
/// - Rect / Ellipse: square / circle
/// - Line / Arrow: snap angle to nearest 45° increment
pub fn constrain_shape_end(kind: VectorKind, start: [f32; 2], end: [f32; 2]) -> [f32; 2] {
    let dx = end[0] - start[0];
    let dy = end[1] - start[1];
    match kind {
        VectorKind::Rect | VectorKind::Ellipse => {
            let side = dx.abs().max(dy.abs());
            let sx = if dx < 0.0 { -1.0 } else { 1.0 };
            let sy = if dy < 0.0 { -1.0 } else { 1.0 };
            [start[0] + sx * side, start[1] + sy * side]
        }
        VectorKind::Line | VectorKind::Arrow => {
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1e-4 {
                return end;
            }
            let ang = dy.atan2(dx);
            let step = std::f32::consts::FRAC_PI_4;
            let snapped = (ang / step).round() * step;
            [start[0] + snapped.cos() * len, start[1] + snapped.sin() * len]
        }
        VectorKind::Polyline => end,
    }
}

/// Stamp a single anti-aliased brush dab directly into overlapping tiles.
/// Looks up each touched tile once (via `Arc::make_mut`) instead of per-pixel hashing.
#[allow(clippy::too_many_arguments)]
fn stamp_dab_tiles(
    tiles: &mut TileMap,
    ver: u64,
    wx: f32,
    wy: f32,
    radius: f32,
    color: [u8; 4],
    eraser: bool,
    tilt: [f32; 2],
) {
    let r = radius.max(0.6);
    let tilt_mag = (tilt[0] * tilt[0] + tilt[1] * tilt[1]).sqrt().min(60.0);
    let elong = 1.0 + (tilt_mag / 60.0) * 0.85;
    let angle = if tilt_mag > 2.0 { tilt[1].atan2(tilt[0]) } else { 0.0 };
    let (sa, ca) = angle.sin_cos();

    let pad = (r * elong).ceil() as i32 + 1;
    let x0 = wx.floor() as i32 - pad;
    let y0 = wy.floor() as i32 - pad;
    let x1 = wx.ceil() as i32 + pad;
    let y1 = wy.ceil() as i32 + pad;

    let tx0 = x0.div_euclid(TILE_SIZE_I32);
    let ty0 = y0.div_euclid(TILE_SIZE_I32);
    let tx1 = x1.div_euclid(TILE_SIZE_I32);
    let ty1 = y1.div_euclid(TILE_SIZE_I32);

    let inv_elong = 1.0 / elong;
    let r_plus = r + 0.6;
    let r_minus = r - 0.6;
    let ca_f = color[3] as f32;

    for ty in ty0..=ty1 {
        let base_y = ty * TILE_SIZE_I32;
        let iy0 = y0.max(base_y);
        let iy1 = y1.min(base_y + TILE_SIZE_I32 - 1);
        for tx in tx0..=tx1 {
            let base_x = tx * TILE_SIZE_I32;
            let ix0 = x0.max(base_x);
            let ix1 = x1.min(base_x + TILE_SIZE_I32 - 1);
            let key = (tx, ty);

            // For eraser, skip allocating non-existent empty tiles.
            if eraser && !tiles.contains_key(&key) {
                continue;
            }
            let arc_tile = if eraser {
                tiles.get_mut(&key).unwrap()
            } else {
                tiles.entry(key).or_insert_with(|| Arc::new(Tile::new(ver)))
            };
            let tile = Arc::make_mut(arc_tile);
            let mut touched = false;

            for py in iy0..=iy1 {
                let ly = (py - base_y) as usize;
                let dy = py as f32 + 0.5 - wy;
                let dy_sa = dy * sa;
                let dy_ca = dy * ca;
                for px in ix0..=ix1 {
                    let dx = px as f32 + 0.5 - wx;
                    let rx = (dx * ca + dy_sa) * inv_elong;
                    let ry = -dx * sa + dy_ca;
                    let dist = (rx * rx + ry * ry).sqrt();
                    if dist <= r_plus {
                        let coverage = if dist <= r_minus {
                            1.0
                        } else {
                            ((r_plus - dist) / 1.2).clamp(0.0, 1.0)
                        };
                        let a = (ca_f * coverage + 0.5).clamp(0.0, 255.0) as u8;
                        if a == 0 {
                            continue;
                        }
                        let lx = (px - base_x) as usize;
                        if eraser {
                            tile.erase_px(lx, ly, a);
                        } else {
                            tile.blend_px(lx, ly, [color[0], color[1], color[2], a]);
                        }
                        touched = true;
                    }
                }
            }
            if touched {
                tile.version = ver;
            }
        }
    }
}

/// Interpolate a smooth brush stroke segment between two points.
/// When `include_start` is false, skips `i = 0` so connected segments don't double-stamp joints.
#[allow(clippy::too_many_arguments)]
pub fn stroke_segment(
    doc: &mut Document,
    layer_idx: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    base_size: f32,
    opacity: f32,
    color: [u8; 4],
    p0: f32,
    p1: f32,
    tilt: [f32; 2],
    eraser: bool,
    include_start: bool,
) {
    let ver = doc.version.wrapping_add(1).max(1);
    let Some(layer) = doc.layers.get_mut(layer_idx) else {
        return;
    };
    let LayerData::Raster { tiles } = &mut layer.data else {
        return;
    };

    let dx = x1 - x0;
    let dy = y1 - y0;
    let dist = (dx * dx + dy * dy).sqrt();
    let step = (base_size * 0.22).max(1.0);
    let steps = (dist / step).ceil().max(1.0) as usize;
    let start_i = if include_start || dist < 1e-3 { 0 } else { 1 };

    for i in start_i..=steps {
        let t = i as f32 / steps as f32;
        let x = x0 + dx * t;
        let y = y0 + dy * t;
        let p = (p0 + (p1 - p0) * t).clamp(0.05, 1.0);
        let r = (base_size * 0.5 * (0.2 + 0.8 * p)).max(0.6);
        let a = (color[3] as f32 * opacity * (0.35 + 0.65 * p) + 0.5)
            .clamp(0.0, 255.0) as u8;
        stamp_dab_tiles(tiles, ver, x, y, r, [color[0], color[1], color[2], a], eraser, tilt);
    }
    doc.version = ver;
}

#[inline]
fn color_close(a: [u8; 4], b: [u8; 4], tol: i32) -> bool {
    (a[0] as i32 - b[0] as i32).abs() <= tol
        && (a[1] as i32 - b[1] as i32).abs() <= tol
        && (a[2] as i32 - b[2] as i32).abs() <= tol
        && (a[3] as i32 - b[3] as i32).abs() <= tol
}

/// Fast bounded scanline flood fill on a raster layer using a flat visited bitset.
/// Bounds use the export region or content bounds (+ margin) so empty space never runs away.
pub fn flood_fill(
    doc: &mut Document,
    layer_idx: usize,
    start_x: i32,
    start_y: i32,
    fill_color: [u8; 4],
    tolerance: u8,
) -> usize {
    let bounds = if let Some(r) = doc.export_region {
        [r.x - 16, r.y - 16, r.x + r.w + 16, r.y + r.h + 16]
    } else if let Some([bx, by, bw, bh]) = doc.content_bounds() {
        [bx - 64, by - 64, bx + bw + 64, by + bh + 64]
    } else {
        [start_x - 256, start_y - 256, start_x + 256, start_y + 256]
    };
    let min_x = bounds[0].min(start_x);
    let min_y = bounds[1].min(start_y);
    let max_x = bounds[2].max(start_x);
    let max_y = bounds[3].max(start_y);

    let width = (max_x - min_x + 1).max(1) as usize;
    let height = (max_y - min_y + 1).max(1) as usize;

    let target = doc.get_pixel_layer(layer_idx, start_x, start_y);
    let tol = tolerance as i32;
    if color_close(target, fill_color, 1) {
        return 0;
    }

    // Safety cap on visited array memory for extreme canvas bounds
    if width.saturating_mul(height) > 16_000_000 {
        return 0;
    }

    let ver = doc.version.wrapping_add(1).max(1);
    let Some(layer) = doc.layers.get_mut(layer_idx) else {
        return 0;
    };
    let LayerData::Raster { tiles } = &mut layer.data else {
        return 0;
    };

    let get_px = |tiles: &TileMap, wx: i32, wy: i32| -> [u8; 4] {
        let tx = wx.div_euclid(TILE_SIZE_I32);
        let ty = wy.div_euclid(TILE_SIZE_I32);
        let lx = wx.rem_euclid(TILE_SIZE_I32) as usize;
        let ly = wy.rem_euclid(TILE_SIZE_I32) as usize;
        tiles
            .get(&(tx, ty))
            .map(|t| t.get_px(lx, ly))
            .unwrap_or([0, 0, 0, 0])
    };

    let set_px = |tiles: &mut TileMap, wx: i32, wy: i32, col: [u8; 4]| {
        let tx = wx.div_euclid(TILE_SIZE_I32);
        let ty = wy.div_euclid(TILE_SIZE_I32);
        let lx = wx.rem_euclid(TILE_SIZE_I32) as usize;
        let ly = wy.rem_euclid(TILE_SIZE_I32) as usize;
        let arc_tile = tiles.entry((tx, ty)).or_insert_with(|| Arc::new(Tile::new(ver)));
        let tile = Arc::make_mut(arc_tile);
        tile.set_px(lx, ly, col);
        tile.version = ver;
    };

    let mut visited = vec![0u8; width * height];
    let mut stack = vec![(start_x, start_y)];
    let max_pixels = 500_000usize;
    let mut filled = 0usize;

    while let Some((sx, sy)) = stack.pop() {
        if filled >= max_pixels {
            break;
        }
        let vy = (sy - min_y) as usize;
        let vx_s = (sx - min_x) as usize;
        if visited[vy * width + vx_s] != 0 {
            continue;
        }
        if !color_close(get_px(tiles, sx, sy), target, tol) {
            continue;
        }

        // Expand left
        let mut lx = sx;
        while lx > min_x {
            let vidx = vy * width + (lx - 1 - min_x) as usize;
            if visited[vidx] != 0 || !color_close(get_px(tiles, lx - 1, sy), target, tol) {
                break;
            }
            lx -= 1;
        }

        // Expand right
        let mut rx = sx;
        while rx < max_x {
            let vidx = vy * width + (rx + 1 - min_x) as usize;
            if visited[vidx] != 0 || !color_close(get_px(tiles, rx + 1, sy), target, tol) {
                break;
            }
            rx += 1;
        }

        // Fill span and queue neighbors above/below
        let mut above_open = false;
        let mut below_open = false;
        for x in lx..=rx {
            let vx = (x - min_x) as usize;
            visited[vy * width + vx] = 1;
            set_px(tiles, x, sy, fill_color);
            filled += 1;

            if sy > min_y {
                let up_idx = (vy - 1) * width + vx;
                let matches = visited[up_idx] == 0 && color_close(get_px(tiles, x, sy - 1), target, tol);
                if matches && !above_open {
                    stack.push((x, sy - 1));
                    above_open = true;
                } else if !matches {
                    above_open = false;
                }
            }
            if sy < max_y {
                let dn_idx = (vy + 1) * width + vx;
                let matches = visited[dn_idx] == 0 && color_close(get_px(tiles, x, sy + 1), target, tol);
                if matches && !below_open {
                    stack.push((x, sy + 1));
                    below_open = true;
                } else if !matches {
                    below_open = false;
                }
            }
        }
    }

    if filled > 0 {
        doc.version = ver;
    }
    filled
}

// --- Vector object rasterizer into sparse CoW tile map ---

fn blend_tile_px(tiles: &mut TileMap, wx: i32, wy: i32, col: [u8; 4], ver: u64) {
    if col[3] == 0 {
        return;
    }
    let tx = wx.div_euclid(TILE_SIZE_I32);
    let ty = wy.div_euclid(TILE_SIZE_I32);
    let lx = wx.rem_euclid(TILE_SIZE_I32) as usize;
    let ly = wy.rem_euclid(TILE_SIZE_I32) as usize;
    let arc_tile = tiles.entry((tx, ty)).or_insert_with(|| Arc::new(Tile::new(ver)));
    let tile = Arc::make_mut(arc_tile);
    tile.blend_px(lx, ly, col);
    tile.version = ver;
}

fn draw_disc(tiles: &mut TileMap, cx: f32, cy: f32, r: f32, col: [u8; 4], ver: u64) {
    stamp_dab_tiles(tiles, ver, cx, cy, r, col, false, [0.0, 0.0]);
}

fn draw_line(
    tiles: &mut TileMap,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    width: f32,
    col: [u8; 4],
    ver: u64,
) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt();
    let step = (width * 0.25).clamp(0.5, 2.0);
    let steps = (len / step).ceil().max(1.0) as usize;
    let r = (width * 0.5).max(0.6);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        draw_disc(tiles, x0 + dx * t, y0 + dy * t, r, col, ver);
    }
}

/// Even-odd scanline polygon fill for closed polylines.
fn fill_polygon(tiles: &mut TileMap, pts: &[[f32; 2]], fill: [u8; 4], ver: u64) {
    if pts.len() < 3 || fill[3] == 0 {
        return;
    }
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in pts {
        min_y = min_y.min(p[1]);
        max_y = max_y.max(p[1]);
    }
    let y0 = min_y.floor() as i32;
    let y1 = max_y.ceil() as i32;
    let mut xs = Vec::with_capacity(pts.len());
    let n = pts.len();
    for y in y0..=y1 {
        let sy = y as f32 + 0.5;
        xs.clear();
        for i in 0..n {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            if (a[1] <= sy && b[1] > sy) || (b[1] <= sy && a[1] > sy) {
                let t = (sy - a[1]) / (b[1] - a[1]);
                xs.push(a[0] + t * (b[0] - a[0]));
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        for pair in xs.chunks_exact(2) {
            let x_start = pair[0].floor() as i32;
            let x_end = pair[1].ceil() as i32;
            let ty = y.div_euclid(TILE_SIZE_I32);
            let ly = y.rem_euclid(TILE_SIZE_I32) as usize;
            let tx0 = x_start.div_euclid(TILE_SIZE_I32);
            let tx1 = x_end.div_euclid(TILE_SIZE_I32);
            for tx in tx0..=tx1 {
                let base_x = tx * TILE_SIZE_I32;
                let ix0 = x_start.max(base_x);
                let ix1 = x_end.min(base_x + TILE_SIZE_I32 - 1);
                let arc_tile = tiles.entry((tx, ty)).or_insert_with(|| Arc::new(Tile::new(ver)));
                let tile = Arc::make_mut(arc_tile);
                for x in ix0..=ix1 {
                    let lx = (x - base_x) as usize;
                    tile.blend_px(lx, ly, fill);
                }
                tile.version = ver;
            }
        }
    }
}

pub fn rasterize_vector_obj(obj: &VectorObj, tiles: &mut TileMap, ver: u64) {
    if obj.points.is_empty() {
        return;
    }
    match obj.kind {
        VectorKind::Line => {
            if obj.points.len() >= 2 {
                let a = obj.points[0];
                let b = obj.points[1];
                draw_line(tiles, a[0], a[1], b[0], b[1], obj.stroke_width, obj.stroke_color, ver);
            }
        }
        VectorKind::Arrow => {
            if obj.points.len() >= 2 {
                let a = obj.points[0];
                let b = obj.points[1];
                draw_line(tiles, a[0], a[1], b[0], b[1], obj.stroke_width, obj.stroke_color, ver);
                let ang = (b[1] - a[1]).atan2(b[0] - a[0]);
                let head = (obj.stroke_width * 3.5).max(12.0);
                for sign in [-1.0_f32, 1.0_f32] {
                    let ha = ang + std::f32::consts::PI + sign * 0.52;
                    let hx = b[0] + ha.cos() * head;
                    let hy = b[1] + ha.sin() * head;
                    draw_line(tiles, b[0], b[1], hx, hy, obj.stroke_width, obj.stroke_color, ver);
                }
            }
        }
        VectorKind::Rect => {
            if obj.points.len() >= 2 {
                let x0 = obj.points[0][0].min(obj.points[1][0]);
                let y0 = obj.points[0][1].min(obj.points[1][1]);
                let x1 = obj.points[0][0].max(obj.points[1][0]);
                let y1 = obj.points[0][1].max(obj.points[1][1]);
                if let Some(fill) = obj.fill_color {
                    let iy0 = y0.floor() as i32;
                    let iy1 = y1.ceil() as i32;
                    let ix0 = x0.floor() as i32;
                    let ix1 = x1.ceil() as i32;
                    let ty0 = iy0.div_euclid(TILE_SIZE_I32);
                    let ty1 = iy1.div_euclid(TILE_SIZE_I32);
                    let tx0 = ix0.div_euclid(TILE_SIZE_I32);
                    let tx1 = ix1.div_euclid(TILE_SIZE_I32);
                    for ty in ty0..=ty1 {
                        let base_y = ty * TILE_SIZE_I32;
                        let ry0 = iy0.max(base_y);
                        let ry1 = iy1.min(base_y + TILE_SIZE_I32 - 1);
                        for tx in tx0..=tx1 {
                            let base_x = tx * TILE_SIZE_I32;
                            let rx0 = ix0.max(base_x);
                            let rx1 = ix1.min(base_x + TILE_SIZE_I32 - 1);
                            let arc_tile = tiles.entry((tx, ty)).or_insert_with(|| Arc::new(Tile::new(ver)));
                            let tile = Arc::make_mut(arc_tile);
                            for y in ry0..=ry1 {
                                let ly = (y - base_y) as usize;
                                for x in rx0..=rx1 {
                                    let lx = (x - base_x) as usize;
                                    tile.blend_px(lx, ly, fill);
                                }
                            }
                            tile.version = ver;
                        }
                    }
                }
                if obj.stroke_color[3] > 0 {
                    draw_line(tiles, x0, y0, x1, y0, obj.stroke_width, obj.stroke_color, ver);
                    draw_line(tiles, x1, y0, x1, y1, obj.stroke_width, obj.stroke_color, ver);
                    draw_line(tiles, x1, y1, x0, y1, obj.stroke_width, obj.stroke_color, ver);
                    draw_line(tiles, x0, y1, x0, y0, obj.stroke_width, obj.stroke_color, ver);
                }
            }
        }
        VectorKind::Ellipse => {
            if obj.points.len() >= 2 {
                let cx = (obj.points[0][0] + obj.points[1][0]) * 0.5;
                let cy = (obj.points[0][1] + obj.points[1][1]) * 0.5;
                let rx = ((obj.points[1][0] - obj.points[0][0]) * 0.5).abs().max(1.0);
                let ry = ((obj.points[1][1] - obj.points[0][1]) * 0.5).abs().max(1.0);
                if let Some(fill) = obj.fill_color {
                    let y0 = (cy - ry).floor() as i32;
                    let y1 = (cy + ry).ceil() as i32;
                    let x0 = (cx - rx).floor() as i32;
                    let x1 = (cx + rx).ceil() as i32;
                    for y in y0..=y1 {
                        for x in x0..=x1 {
                            let nx = (x as f32 + 0.5 - cx) / rx;
                            let ny = (y as f32 + 0.5 - cy) / ry;
                            if nx * nx + ny * ny <= 1.0 {
                                blend_tile_px(tiles, x, y, fill, ver);
                            }
                        }
                    }
                }
                if obj.stroke_color[3] > 0 {
                    let segs = ((rx + ry) * 0.8).clamp(32.0, 256.0) as usize;
                    for i in 0..segs {
                        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
                        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
                        draw_line(
                            tiles,
                            cx + a0.cos() * rx,
                            cy + a0.sin() * ry,
                            cx + a1.cos() * rx,
                            cy + a1.sin() * ry,
                            obj.stroke_width,
                            obj.stroke_color,
                            ver,
                        );
                    }
                }
            }
        }
        VectorKind::Polyline => {
            if obj.points.len() == 1 {
                draw_disc(
                    tiles,
                    obj.points[0][0],
                    obj.points[0][1],
                    obj.stroke_width * 0.6,
                    obj.stroke_color,
                    ver,
                );
                return;
            }
            if obj.closed && obj.points.len() >= 3 {
                if let Some(fill) = obj.fill_color {
                    fill_polygon(tiles, &obj.points, fill, ver);
                }
            }
            if obj.stroke_color[3] > 0 {
                for w in obj.points.windows(2) {
                    draw_line(
                        tiles,
                        w[0][0],
                        w[0][1],
                        w[1][0],
                        w[1][1],
                        obj.stroke_width,
                        obj.stroke_color,
                        ver,
                    );
                }
                if obj.closed && obj.points.len() >= 3 {
                    let first = obj.points[0];
                    let last = *obj.points.last().unwrap();
                    draw_line(
                        tiles,
                        last[0],
                        last[1],
                        first[0],
                        first[1],
                        obj.stroke_width,
                        obj.stroke_color,
                        ver,
                    );
                }
            }
        }
    }
}

/// Returns the world-space integer rect covered by a tile key.
#[allow(dead_code)]
pub fn tile_world_rect(key: TileKey) -> [f32; 4] {
    let _ = TILE_SIZE;
    [
        (key.0 * TILE_SIZE_I32) as f32,
        (key.1 * TILE_SIZE_I32) as f32,
        TILE_SIZE_I32 as f32,
        TILE_SIZE_I32 as f32,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanline_flood_fill_stays_inside_border() {
        let mut doc = Document::new_blank();
        let wall = [0xff, 0xff, 0xff, 0xff];
        let fill = [0x8b, 0xe9, 0xfd, 0xff];
        // Draw a 10x10 hollow square from (0,0) to (10,10)
        for i in 0..=10 {
            doc.set_pixel_layer(0, i, 0, wall);
            doc.set_pixel_layer(0, i, 10, wall);
            doc.set_pixel_layer(0, 0, i, wall);
            doc.set_pixel_layer(0, 10, i, wall);
        }
        let n = flood_fill(&mut doc, 0, 5, 5, fill, 0);
        assert_eq!(n, 9 * 9);
        assert_eq!(doc.get_pixel_layer(0, 5, 5), fill);
        assert_eq!(doc.get_pixel_layer(0, 0, 0), wall);
        assert_eq!(doc.get_pixel_layer(0, -1, 5), [0, 0, 0, 0]);
    }

    #[test]
    fn closed_polyline_fill_rasterizes_interior() {
        let mut tiles: TileMap = TileMap::new();
        let obj = VectorObj {
            kind: VectorKind::Polyline,
            points: vec![[10.0, 10.0], [50.0, 10.0], [50.0, 50.0], [10.0, 50.0]],
            stroke_color: [0xff, 0x00, 0x00, 0xff],
            stroke_width: 2.0,
            fill_color: Some([0x00, 0xff, 0x00, 0xff]),
            closed: true,
        };
        rasterize_vector_obj(&obj, &mut tiles, 1);
        let t = tiles.get(&(0, 0)).expect("expected tile (0,0)");
        assert_eq!(t.get_px(30, 30), [0x00, 0xff, 0x00, 0xff]);
    }

    #[test]
    fn shift_constrain_square_and_45deg() {
        assert_eq!(
            constrain_shape_end(VectorKind::Rect, [10.0, 10.0], [30.0, 20.0]),
            [30.0, 30.0]
        );
        let p = constrain_shape_end(VectorKind::Line, [0.0, 0.0], [100.0, 10.0]);
        assert!((p[1]).abs() < 0.01);
        assert!((p[0] - (100.0_f32.hypot(10.0))).abs() < 0.01);
    }
}
