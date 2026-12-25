//! Drawing tools (`src/tools.rs`):
//! - Pressure/tilt-sensitive soft/hard brush & eraser
//! - Bounded scanline/BFS flood fill with tolerance
//! - Vector shape rasterizer (Line, Arrow, Rect, Ellipse, Polyline) into sparse tiles

use crate::config::TILE_SIZE_I32;
use crate::doc::{blend_rgba, world_to_tile, Document, Tile, TileKey, VectorKind, VectorObj};
use std::collections::{HashMap, HashSet, VecDeque};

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

/// Stamp a single anti-aliased brush dab with optional stylus pressure & tilt ellipticity.
pub fn stamp_dab(
    doc: &mut Document,
    layer_idx: usize,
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

    for py in y0..=y1 {
        for px in x0..=x1 {
            let dx = px as f32 + 0.5 - wx;
            let dy = py as f32 + 0.5 - wy;
            let rx = dx * ca + dy * sa;
            let ry = -dx * sa + dy * ca;
            let dist = ((rx / elong) * (rx / elong) + ry * ry).sqrt();
            if dist <= r + 0.6 {
                let coverage = if dist <= r - 0.6 {
                    1.0
                } else {
                    ((r + 0.6 - dist) / 1.2).clamp(0.0, 1.0)
                };
                let a = (color[3] as f32 * coverage).round().clamp(0.0, 255.0) as u8;
                if a == 0 {
                    continue;
                }
                if eraser {
                    doc.erase_pixel_layer(layer_idx, px, py, a);
                } else {
                    doc.blend_pixel_layer(layer_idx, px, py, [color[0], color[1], color[2], a]);
                }
            }
        }
    }
}

/// Interpolate a smooth brush stroke segment between two points.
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
) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let dist = (dx * dx + dy * dy).sqrt();
    let step = (base_size * 0.2).max(1.0);
    let steps = (dist / step).ceil().max(1.0) as usize;

    for i in 0..=steps {
        let t = if steps == 0 { 1.0 } else { i as f32 / steps as f32 };
        let x = x0 + dx * t;
        let y = y0 + dy * t;
        let p = (p0 + (p1 - p0) * t).clamp(0.05, 1.0);
        let r = (base_size * 0.5 * (0.2 + 0.8 * p)).max(0.6);
        let a = (color[3] as f32 * opacity * (0.35 + 0.65 * p)).round().clamp(0.0, 255.0) as u8;
        stamp_dab(doc, layer_idx, x, y, r, [color[0], color[1], color[2], a], eraser, tilt);
    }
    doc.bump_version();
}

#[inline]
fn color_close(a: [u8; 4], b: [u8; 4], tol: i32) -> bool {
    (a[0] as i32 - b[0] as i32).abs() <= tol
        && (a[1] as i32 - b[1] as i32).abs() <= tol
        && (a[2] as i32 - b[2] as i32).abs() <= tol
        && (a[3] as i32 - b[3] as i32).abs() <= tol
}

/// Bounded flood fill on a raster layer. Uses the export region or content bounds (+ margin)
/// so clicking empty space on an infinite canvas never runs away forever.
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

    let target = doc.get_pixel_layer(layer_idx, start_x, start_y);
    let tol = tolerance as i32;
    if color_close(target, fill_color, 1) {
        return 0;
    }

    let mut q = VecDeque::new();
    let mut visited = HashSet::new();
    q.push_back((start_x, start_y));
    visited.insert((start_x, start_y));

    let max_pixels = 300_000usize;
    let mut filled = 0usize;

    while let Some((x, y)) = q.pop_front() {
        if filled >= max_pixels {
            break;
        }
        let cur = doc.get_pixel_layer(layer_idx, x, y);
        if !color_close(cur, target, tol) {
            continue;
        }
        doc.set_pixel_layer(layer_idx, x, y, fill_color);
        filled += 1;

        for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
            if nx >= min_x && nx <= max_x && ny >= min_y && ny <= max_y && visited.insert((nx, ny)) {
                q.push_back((nx, ny));
            }
        }
    }

    if filled > 0 {
        doc.bump_version();
    }
    filled
}

// --- Vector object rasterizer into sparse tile map ---

#[inline]
fn blend_tile_px(tiles: &mut HashMap<TileKey, Tile>, wx: i32, wy: i32, col: [u8; 4], ver: u64) {
    if col[3] == 0 {
        return;
    }
    let (key, lx, ly) = world_to_tile(wx, wy);
    let tile = tiles.entry(key).or_insert_with(|| Tile::new(ver));
    let dst = tile.get_px(lx, ly);
    tile.set_px(lx, ly, blend_rgba(dst, col));
    tile.version = ver;
}

fn draw_disc(tiles: &mut HashMap<TileKey, Tile>, cx: f32, cy: f32, r: f32, col: [u8; 4], ver: u64) {
    let rad = r.max(0.6);
    let pad = rad.ceil() as i32 + 1;
    let x0 = cx.floor() as i32 - pad;
    let y0 = cy.floor() as i32 - pad;
    let x1 = cx.ceil() as i32 + pad;
    let y1 = cy.ceil() as i32 + pad;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            if d <= rad + 0.5 {
                let cov = if d <= rad - 0.5 { 1.0 } else { (rad + 0.5 - d).clamp(0.0, 1.0) };
                let a = (col[3] as f32 * cov).round() as u8;
                if a > 0 {
                    blend_tile_px(tiles, x, y, [col[0], col[1], col[2], a], ver);
                }
            }
        }
    }
}

fn draw_line(
    tiles: &mut HashMap<TileKey, Tile>,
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

pub fn rasterize_vector_obj(obj: &VectorObj, tiles: &mut HashMap<TileKey, Tile>, ver: u64) {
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
                    for y in (y0.floor() as i32)..=(y1.ceil() as i32) {
                        for x in (x0.floor() as i32)..=(x1.ceil() as i32) {
                            blend_tile_px(tiles, x, y, fill, ver);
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
                draw_disc(tiles, obj.points[0][0], obj.points[0][1], obj.stroke_width * 0.6, obj.stroke_color, ver);
                return;
            }
            for w in obj.points.windows(2) {
                draw_line(tiles, w[0][0], w[0][1], w[1][0], w[1][1], obj.stroke_width, obj.stroke_color, ver);
            }
            if obj.closed && obj.points.len() >= 3 {
                let first = obj.points[0];
                let last = *obj.points.last().unwrap();
                draw_line(tiles, last[0], last[1], first[0], first[1], obj.stroke_width, obj.stroke_color, ver);
            }
        }
    }
}

/// Returns the world-space integer rect covered by a tile key.
#[allow(dead_code)]
pub fn tile_world_rect(key: TileKey) -> [f32; 4] {
    [
        (key.0 * TILE_SIZE_I32) as f32,
        (key.1 * TILE_SIZE_I32) as f32,
        TILE_SIZE_I32 as f32,
        TILE_SIZE_I32 as f32,
    ]
}
