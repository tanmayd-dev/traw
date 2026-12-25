//! Hybrid document model (`src/doc.rs`):
//! - Infinite/growable sparse 256x256 RGBA tiled raster layers
//! - Editable vector layers (Line, Arrow, Rect, Ellipse, Polyline/Bezier)
//! - Optional non-permanent `ExportRegion` overlay
//! - Undo / Redo stack
//! - Single custom binary `.traw` format (v1) with zlib-compressed tiles
//! - PNG import (single transparent layer) & flattened export

use crate::config::{DEFAULT_UNDO_LIMIT, TILE_BYTES, TILE_SIZE, TILE_SIZE_I32, TRAW_MAGIC, TRAW_VERSION};
use crate::png_io::{write_png_rgba, zlib_compress, zlib_decompress};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub type TileKey = (i32, i32);

#[inline]
pub fn world_to_tile(wx: i32, wy: i32) -> (TileKey, usize, usize) {
    let tx = wx.div_euclid(TILE_SIZE_I32);
    let ty = wy.div_euclid(TILE_SIZE_I32);
    let lx = wx.rem_euclid(TILE_SIZE_I32) as usize;
    let ly = wy.rem_euclid(TILE_SIZE_I32) as usize;
    ((tx, ty), lx, ly)
}

#[derive(Clone)]
pub struct Tile {
    pub data: Vec<u8>,
    pub version: u64,
}

impl Tile {
    pub fn new(version: u64) -> Self {
        Self {
            data: vec![0u8; TILE_BYTES],
            version,
        }
    }

    pub fn is_empty(&self) -> bool {
        // Fast check on alpha bytes
        self.data.chunks_exact(4).all(|px| px[3] == 0)
    }

    #[inline]
    pub fn get_px(&self, lx: usize, ly: usize) -> [u8; 4] {
        let i = (ly * TILE_SIZE + lx) * 4;
        [self.data[i], self.data[i + 1], self.data[i + 2], self.data[i + 3]]
    }

    #[inline]
    pub fn set_px(&mut self, lx: usize, ly: usize, col: [u8; 4]) {
        let i = (ly * TILE_SIZE + lx) * 4;
        self.data[i..i + 4].copy_from_slice(&col);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorKind {
    Line = 0,
    Arrow = 1,
    Rect = 2,
    Ellipse = 3,
    Polyline = 4,
}

#[derive(Debug, Clone)]
pub struct VectorObj {
    pub kind: VectorKind,
    /// Control points in world coordinates.
    /// Line/Arrow/Rect/Ellipse use [start, end]; Polyline uses N points.
    pub points: Vec<[f32; 2]>,
    pub stroke_color: [u8; 4],
    pub stroke_width: f32,
    pub fill_color: Option<[u8; 4]>,
    pub closed: bool,
}

#[allow(dead_code)]
impl VectorObj {
    pub fn bounds(&self) -> Option<[f32; 4]> {
        if self.points.is_empty() {
            return None;
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &[x, y] in &self.points {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let pad = self.stroke_width.max(2.0) + if self.kind == VectorKind::Arrow { 16.0 } else { 2.0 };
        Some([min_x - pad, min_y - pad, max_x + pad, max_y + pad])
    }

    pub fn translate(&mut self, dx: f32, dy: f32) {
        for p in &mut self.points {
            p[0] += dx;
            p[1] += dy;
        }
    }

    pub fn hit_test(&self, wx: f32, wy: f32, tol: f32) -> bool {
        let Some([x0, y0, x1, y1]) = self.bounds() else {
            return false;
        };
        wx >= x0 - tol && wx <= x1 + tol && wy >= y0 - tol && wy <= y1 + tol
    }
}

#[derive(Clone)]
pub enum LayerData {
    Raster {
        tiles: HashMap<TileKey, Tile>,
    },
    Vector {
        objects: Vec<VectorObj>,
        /// Cached rasterized tiles so the GPU renders vector layers through the exact same pipeline.
        cache_tiles: HashMap<TileKey, Tile>,
        dirty: bool,
    },
}

#[derive(Clone)]
pub struct Layer {
    pub id: u32,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub offset: [f32; 2],
    pub data: LayerData,
}

impl Layer {
    pub fn is_vector(&self) -> bool {
        matches!(self.data, LayerData::Vector { .. })
    }

    pub fn new_raster(id: u32, name: String) -> Self {
        Self {
            id,
            name,
            visible: true,
            opacity: 1.0,
            offset: [0.0, 0.0],
            data: LayerData::Raster {
                tiles: HashMap::new(),
            },
        }
    }

    pub fn new_vector(id: u32, name: String) -> Self {
        Self {
            id,
            name,
            visible: true,
            opacity: 1.0,
            offset: [0.0, 0.0],
            data: LayerData::Vector {
                objects: Vec::new(),
                cache_tiles: HashMap::new(),
                dirty: true,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ExportRegion {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub visible: bool,
}

#[derive(Debug, Clone)]
pub struct ExportOptions {
    pub use_region: bool,
    pub scale: u32, // 1, 2, or 4
    pub transparent_bg: bool,
    pub bg_color: [u8; 4],
    pub path: String,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            use_region: true,
            scale: 1,
            transparent_bg: true,
            bg_color: [0x1e, 0x1f, 0x1c, 0xff],
            path: "export.png".to_string(),
        }
    }
}

#[derive(Clone)]
struct UndoEntry {
    layers: Vec<Layer>,
    active_layer: usize,
    export_region: Option<ExportRegion>,
}

pub struct Document {
    pub layers: Vec<Layer>,
    pub active_layer: usize,
    pub next_layer_id: u32,
    pub version: u64,
    pub project_path: Option<PathBuf>,
    pub last_export_path: Option<PathBuf>,
    pub export_region: Option<ExportRegion>,
    pub dirty: bool,
    undo_stack: Vec<UndoEntry>,
    redo_stack: Vec<UndoEntry>,
}

impl Document {
    pub fn new_blank() -> Self {
        let mut doc = Self {
            layers: vec![Layer::new_raster(1, "Layer 1".to_string())],
            active_layer: 0,
            next_layer_id: 2,
            version: 1,
            project_path: None,
            last_export_path: None,
            export_region: None,
            dirty: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };
        doc.bump_version();
        doc
    }

    pub fn from_png_import(path: PathBuf, w: u32, h: u32, rgba: &[u8]) -> Self {
        let mut doc = Self::new_blank();
        doc.layers[0].name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported")
            .to_string();
        doc.blit_rgba_into_layer(0, 0, 0, w as i32, h as i32, rgba);
        doc.export_region = Some(ExportRegion {
            x: 0,
            y: 0,
            w: w as i32,
            h: h as i32,
            visible: true,
        });
        doc.last_export_path = Some(path);
        doc.dirty = false;
        doc.bump_version();
        doc
    }

    #[inline]
    pub fn bump_version(&mut self) {
        self.version = self.version.wrapping_add(1).max(1);
    }

    pub fn push_undo(&mut self) {
        let entry = UndoEntry {
            layers: self.layers.clone(),
            active_layer: self.active_layer,
            export_region: self.export_region,
        };
        self.undo_stack.push(entry);
        if self.undo_stack.len() > DEFAULT_UNDO_LIMIT {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.dirty = true;
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let cur = UndoEntry {
            layers: std::mem::replace(&mut self.layers, prev.layers),
            active_layer: std::mem::replace(&mut self.active_layer, prev.active_layer),
            export_region: std::mem::replace(&mut self.export_region, prev.export_region),
        };
        self.redo_stack.push(cur);
        for l in &mut self.layers {
            if let LayerData::Vector { dirty, .. } = &mut l.data {
                *dirty = true;
            }
        }
        self.bump_version();
        self.dirty = true;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let cur = UndoEntry {
            layers: std::mem::replace(&mut self.layers, next.layers),
            active_layer: std::mem::replace(&mut self.active_layer, next.active_layer),
            export_region: std::mem::replace(&mut self.export_region, next.export_region),
        };
        self.undo_stack.push(cur);
        for l in &mut self.layers {
            if let LayerData::Vector { dirty, .. } = &mut l.data {
                *dirty = true;
            }
        }
        self.bump_version();
        self.dirty = true;
        true
    }

    pub fn add_raster_layer(&mut self) {
        self.push_undo();
        let id = self.next_layer_id;
        self.next_layer_id += 1;
        let name = format!("Layer {id}");
        let insert_at = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(insert_at, Layer::new_raster(id, name));
        self.active_layer = insert_at;
        self.bump_version();
    }

    pub fn add_vector_layer(&mut self) {
        self.push_undo();
        let id = self.next_layer_id;
        self.next_layer_id += 1;
        let name = format!("Vec {id}");
        let insert_at = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(insert_at, Layer::new_vector(id, name));
        self.active_layer = insert_at;
        self.bump_version();
    }

    pub fn ensure_active_vector(&mut self) -> usize {
        if self.layers.get(self.active_layer).is_some_and(|l| l.is_vector()) {
            return self.active_layer;
        }
        self.add_vector_layer();
        self.active_layer
    }

    pub fn ensure_active_raster(&mut self) -> usize {
        if self.layers.get(self.active_layer).is_some_and(|l| !l.is_vector()) {
            return self.active_layer;
        }
        self.add_raster_layer();
        self.active_layer
    }

    pub fn delete_active_layer(&mut self) -> bool {
        if self.layers.len() <= 1 {
            return false;
        }
        self.push_undo();
        self.layers.remove(self.active_layer);
        if self.active_layer >= self.layers.len() {
            self.active_layer = self.layers.len() - 1;
        }
        self.bump_version();
        true
    }

    pub fn move_active_layer(&mut self, delta: i32) -> bool {
        let cur = self.active_layer as i32;
        let target = cur + delta;
        if target < 0 || target >= self.layers.len() as i32 {
            return false;
        }
        self.push_undo();
        self.layers.swap(cur as usize, target as usize);
        self.active_layer = target as usize;
        self.bump_version();
        true
    }

    pub fn toggle_layer_visibility(&mut self, idx: usize) {
        if let Some(l) = self.layers.get_mut(idx) {
            l.visible = !l.visible;
            self.dirty = true;
            self.bump_version();
        }
    }

    pub fn adjust_active_opacity(&mut self, delta: f32) {
        if let Some(l) = self.layers.get_mut(self.active_layer) {
            l.opacity = (l.opacity + delta).clamp(0.05, 1.0);
            self.dirty = true;
            self.bump_version();
        }
    }

    pub fn merge_down_active(&mut self) -> bool {
        if self.active_layer == 0 || self.layers.len() < 2 {
            return false;
        }
        self.push_undo();
        self.rebuild_vector_caches();
        let top = self.layers.remove(self.active_layer);
        let dst_idx = self.active_layer - 1;
        let top_opacity = top.opacity;
        let top_off = [top.offset[0].round() as i32, top.offset[1].round() as i32];

        // Ensure destination is raster
        if self.layers[dst_idx].is_vector() {
            let mut converted = Layer::new_raster(self.layers[dst_idx].id, self.layers[dst_idx].name.clone());
            converted.visible = self.layers[dst_idx].visible;
            converted.opacity = self.layers[dst_idx].opacity;
            converted.offset = self.layers[dst_idx].offset;
            if let LayerData::Vector { cache_tiles, .. } = &self.layers[dst_idx].data {
                converted.data = LayerData::Raster {
                    tiles: cache_tiles.clone(),
                };
            }
            self.layers[dst_idx] = converted;
        }

        let top_tiles: Vec<(TileKey, Vec<u8>)> = match top.data {
            LayerData::Raster { tiles } => tiles.into_iter().map(|(k, t)| (k, t.data)).collect(),
            LayerData::Vector { cache_tiles, .. } => {
                cache_tiles.into_iter().map(|(k, t)| (k, t.data)).collect()
            }
        };

        let dst_off = [
            self.layers[dst_idx].offset[0].round() as i32,
            self.layers[dst_idx].offset[1].round() as i32,
        ];
        if top.visible {
            let dx = top_off[0] - dst_off[0];
            let dy = top_off[1] - dst_off[1];
            for ((tx, ty), data) in top_tiles {
                let wx0 = tx * TILE_SIZE_I32 + dx;
                let wy0 = ty * TILE_SIZE_I32 + dy;
                self.blend_rgba_into_layer(dst_idx, wx0, wy0, TILE_SIZE_I32, TILE_SIZE_I32, &data, top_opacity);
            }
        }
        self.active_layer = dst_idx;
        self.bump_version();
        true
    }

    pub fn set_pixel_layer(&mut self, layer_idx: usize, wx: i32, wy: i32, col: [u8; 4]) {
        let ver = self.version;
        let Some(layer) = self.layers.get_mut(layer_idx) else {
            return;
        };
        let LayerData::Raster { tiles } = &mut layer.data else {
            return;
        };
        let (key, lx, ly) = world_to_tile(wx, wy);
        if col[3] == 0 {
            if let Some(tile) = tiles.get_mut(&key) {
                tile.set_px(lx, ly, [0, 0, 0, 0]);
                tile.version = ver;
            }
            return;
        }
        let tile = tiles.entry(key).or_insert_with(|| Tile::new(ver));
        tile.set_px(lx, ly, col);
        tile.version = ver;
    }

    pub fn get_pixel_layer(&self, layer_idx: usize, wx: i32, wy: i32) -> [u8; 4] {
        let Some(layer) = self.layers.get(layer_idx) else {
            return [0, 0, 0, 0];
        };
        let (key, lx, ly) = world_to_tile(wx, wy);
        let tile_map = match &layer.data {
            LayerData::Raster { tiles } => tiles,
            LayerData::Vector { cache_tiles, .. } => cache_tiles,
        };
        tile_map.get(&key).map(|t| t.get_px(lx, ly)).unwrap_or([0, 0, 0, 0])
    }

    pub fn blend_pixel_layer(&mut self, layer_idx: usize, wx: i32, wy: i32, src: [u8; 4]) {
        if src[3] == 0 {
            return;
        }
        let dst = self.get_pixel_layer(layer_idx, wx, wy);
        let out = blend_rgba(dst, src);
        self.set_pixel_layer(layer_idx, wx, wy, out);
    }

    pub fn erase_pixel_layer(&mut self, layer_idx: usize, wx: i32, wy: i32, alpha: u8) {
        let dst = self.get_pixel_layer(layer_idx, wx, wy);
        if dst[3] == 0 {
            return;
        }
        let na = (dst[3] as f32 * (1.0 - alpha as f32 / 255.0)).round().clamp(0.0, 255.0) as u8;
        let out = if na == 0 { [0, 0, 0, 0] } else { [dst[0], dst[1], dst[2], na] };
        self.set_pixel_layer(layer_idx, wx, wy, out);
    }

    pub fn blit_rgba_into_layer(&mut self, layer_idx: usize, wx0: i32, wy0: i32, w: i32, h: i32, rgba: &[u8]) {
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let px = [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]];
                if px[3] > 0 {
                    self.set_pixel_layer(layer_idx, wx0 + x, wy0 + y, px);
                }
            }
        }
    }

    fn blend_rgba_into_layer(
        &mut self,
        layer_idx: usize,
        wx0: i32,
        wy0: i32,
        w: i32,
        h: i32,
        rgba: &[u8],
        opacity: f32,
    ) {
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let a = (rgba[i + 3] as f32 * opacity).round().clamp(0.0, 255.0) as u8;
                if a > 0 {
                    let px = [rgba[i], rgba[i + 1], rgba[i + 2], a];
                    self.blend_pixel_layer(layer_idx, wx0 + x, wy0 + y, px);
                }
            }
        }
    }

    pub fn sample_composited(&self, wx: i32, wy: i32) -> [u8; 4] {
        let mut acc = [0u8; 4];
        for layer in &self.layers {
            if !layer.visible {
                continue;
            }
            let lx = (wx as f32 - layer.offset[0]).round() as i32;
            let ly = (wy as f32 - layer.offset[1]).round() as i32;
            let i = self.layers.iter().position(|l| l.id == layer.id).unwrap();
            let mut px = self.get_pixel_layer(i, lx, ly);
            px[3] = (px[3] as f32 * layer.opacity).round().clamp(0.0, 255.0) as u8;
            if px[3] > 0 {
                acc = blend_rgba(acc, px);
            }
        }
        acc
    }

    pub fn rebuild_vector_caches(&mut self) {
        let ver = self.version.wrapping_add(1).max(1);
        let mut changed = false;
        for layer in &mut self.layers {
            if let LayerData::Vector {
                objects,
                cache_tiles,
                dirty,
            } = &mut layer.data
            {
                if !*dirty {
                    continue;
                }
                cache_tiles.clear();
                for obj in objects.iter() {
                    crate::tools::rasterize_vector_obj(obj, cache_tiles, ver);
                }
                *dirty = false;
                changed = true;
            }
        }
        if changed {
            self.version = ver;
        }
    }

    /// Bounding box across all visible layers in world pixels `[x, y, w, h]`.
    pub fn content_bounds(&self) -> Option<[i32; 4]> {
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;

        for layer in &self.layers {
            if !layer.visible {
                continue;
            }
            let ox = layer.offset[0].round() as i32;
            let oy = layer.offset[1].round() as i32;
            let tile_map = match &layer.data {
                LayerData::Raster { tiles } => tiles,
                LayerData::Vector { cache_tiles, .. } => cache_tiles,
            };
            for (&(tx, ty), tile) in tile_map {
                if tile.is_empty() {
                    continue;
                }
                let base_x = tx * TILE_SIZE_I32 + ox;
                let base_y = ty * TILE_SIZE_I32 + oy;
                for ly in 0..TILE_SIZE {
                    for lx in 0..TILE_SIZE {
                        let i = (ly * TILE_SIZE + lx) * 4;
                        if tile.data[i + 3] > 0 {
                            let wx = base_x + lx as i32;
                            let wy = base_y + ly as i32;
                            min_x = min_x.min(wx);
                            min_y = min_y.min(wy);
                            max_x = max_x.max(wx + 1);
                            max_y = max_y.max(wy + 1);
                        }
                    }
                }
            }
        }

        if min_x < max_x && min_y < max_y {
            Some([min_x, min_y, max_x - min_x, max_y - min_y])
        } else {
            None
        }
    }

    pub fn export_png(&mut self, opts: &ExportOptions) -> io::Result<(u32, u32, PathBuf)> {
        self.rebuild_vector_caches();
        let region = if opts.use_region {
            self.export_region.map(|r| [r.x, r.y, r.w, r.h])
        } else {
            None
        }
        .or_else(|| self.content_bounds())
        .unwrap_or([0, 0, 512, 512]);

        let [rx, ry, rw, rh] = region;
        let scale = opts.scale.clamp(1, 4) as i32;
        let out_w = (rw.max(1) * scale) as u32;
        let out_h = (rh.max(1) * scale) as u32;

        let mut rgba = vec![0u8; out_w as usize * out_h as usize * 4];
        if !opts.transparent_bg {
            for px in rgba.chunks_exact_mut(4) {
                px.copy_from_slice(&opts.bg_color);
            }
        }

        for layer in &self.layers {
            if !layer.visible {
                continue;
            }
            let ox = layer.offset[0].round() as i32;
            let oy = layer.offset[1].round() as i32;
            let tile_map = match &layer.data {
                LayerData::Raster { tiles } => tiles,
                LayerData::Vector { cache_tiles, .. } => cache_tiles,
            };
            for oy_px in 0..out_h as i32 {
                let wy = ry + oy_px / scale - oy;
                for ox_px in 0..out_w as i32 {
                    let wx = rx + ox_px / scale - ox;
                    let (key, lx, ly) = world_to_tile(wx, wy);
                    if let Some(tile) = tile_map.get(&key) {
                        let mut src = tile.get_px(lx, ly);
                        src[3] = (src[3] as f32 * layer.opacity).round().clamp(0.0, 255.0) as u8;
                        if src[3] > 0 {
                            let idx = ((oy_px as u32 * out_w + ox_px as u32) * 4) as usize;
                            let dst = [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]];
                            let out = blend_rgba(dst, src);
                            rgba[idx..idx + 4].copy_from_slice(&out);
                        }
                    }
                }
            }
        }

        let path = PathBuf::from(&opts.path);
        write_png_rgba(&path, out_w, out_h, &rgba)?;
        self.last_export_path = Some(path.clone());
        Ok((out_w, out_h, path))
    }

    // --- Custom single-file binary format `.traw` v1 ---

    pub fn save_traw(&mut self, path: &Path) -> io::Result<()> {
        let mut out = Vec::with_capacity(4096);
        out.extend_from_slice(TRAW_MAGIC);
        out.extend_from_slice(&TRAW_VERSION.to_le_bytes());

        // Flags: bit 0 = has export region
        let flags: u16 = if self.export_region.is_some() { 1 } else { 0 };
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&(self.active_layer as u32).to_le_bytes());
        out.extend_from_slice(&self.next_layer_id.to_le_bytes());
        out.extend_from_slice(&(self.layers.len() as u32).to_le_bytes());

        if let Some(r) = self.export_region {
            out.extend_from_slice(&r.x.to_le_bytes());
            out.extend_from_slice(&r.y.to_le_bytes());
            out.extend_from_slice(&r.w.to_le_bytes());
            out.extend_from_slice(&r.h.to_le_bytes());
            out.push(if r.visible { 1 } else { 0 });
        }

        for layer in &self.layers {
            out.extend_from_slice(&layer.id.to_le_bytes());
            let name_bytes = layer.name.as_bytes();
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(name_bytes);
            out.push(if layer.visible { 1 } else { 0 });
            out.extend_from_slice(&layer.opacity.to_le_bytes());
            out.extend_from_slice(&layer.offset[0].to_le_bytes());
            out.extend_from_slice(&layer.offset[1].to_le_bytes());

            match &layer.data {
                LayerData::Raster { tiles } => {
                    out.push(0); // raster
                    let non_empty: Vec<_> = tiles.iter().filter(|(_, t)| !t.is_empty()).collect();
                    out.extend_from_slice(&(non_empty.len() as u32).to_le_bytes());
                    for (&(tx, ty), tile) in non_empty {
                        let comp = zlib_compress(&tile.data, 4)?;
                        out.extend_from_slice(&tx.to_le_bytes());
                        out.extend_from_slice(&ty.to_le_bytes());
                        out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
                        out.extend_from_slice(&comp);
                    }
                }
                LayerData::Vector { objects, .. } => {
                    out.push(1); // vector
                    out.extend_from_slice(&(objects.len() as u32).to_le_bytes());
                    for obj in objects {
                        out.push(obj.kind as u8);
                        out.push(if obj.closed { 1 } else { 0 });
                        out.extend_from_slice(&obj.stroke_color);
                        out.extend_from_slice(&obj.stroke_width.to_le_bytes());
                        if let Some(fill) = obj.fill_color {
                            out.push(1);
                            out.extend_from_slice(&fill);
                        } else {
                            out.push(0);
                        }
                        out.extend_from_slice(&(obj.points.len() as u32).to_le_bytes());
                        for p in &obj.points {
                            out.extend_from_slice(&p[0].to_le_bytes());
                            out.extend_from_slice(&p[1].to_le_bytes());
                        }
                    }
                }
            }
        }

        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        fs::write(path, out)?;
        self.project_path = Some(path.to_path_buf());
        self.dirty = false;
        Ok(())
    }

    pub fn load_traw(path: &Path) -> io::Result<Self> {
        let bytes = fs::read(path)?;
        let mut cur = Cursor::new(&bytes);

        let magic = cur.read_bytes(4)?;
        if magic != TRAW_MAGIC {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid .traw magic"));
        }
        let version = cur.read_u16()?;
        if version != TRAW_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unsupported .traw version: {version}"),
            ));
        }
        let flags = cur.read_u16()?;
        let active_layer = cur.read_u32()? as usize;
        let next_layer_id = cur.read_u32()?;
        let layer_count = cur.read_u32()? as usize;

        let export_region = if (flags & 1) != 0 {
            let x = cur.read_i32()?;
            let y = cur.read_i32()?;
            let w = cur.read_i32()?;
            let h = cur.read_i32()?;
            let visible = cur.read_u8()? != 0;
            Some(ExportRegion { x, y, w, h, visible })
        } else {
            None
        };

        let mut layers = Vec::with_capacity(layer_count);
        for _ in 0..layer_count {
            let id = cur.read_u32()?;
            let name_len = cur.read_u16()? as usize;
            let name = String::from_utf8_lossy(cur.read_bytes(name_len)?).to_string();
            let visible = cur.read_u8()? != 0;
            let opacity = cur.read_f32()?;
            let off_x = cur.read_f32()?;
            let off_y = cur.read_f32()?;
            let kind = cur.read_u8()?;

            let data = match kind {
                0 => {
                    let count = cur.read_u32()? as usize;
                    let mut tiles = HashMap::with_capacity(count);
                    for _ in 0..count {
                        let tx = cur.read_i32()?;
                        let ty = cur.read_i32()?;
                        let clen = cur.read_u32()? as usize;
                        let comp = cur.read_bytes(clen)?;
                        let raw = zlib_decompress(comp, TILE_BYTES)?;
                        if raw.len() != TILE_BYTES {
                            return Err(io::Error::new(io::ErrorKind::InvalidData, "bad tile size"));
                        }
                        tiles.insert((tx, ty), Tile { data: raw, version: 1 });
                    }
                    LayerData::Raster { tiles }
                }
                1 => {
                    let count = cur.read_u32()? as usize;
                    let mut objects = Vec::with_capacity(count);
                    for _ in 0..count {
                        let vkind = match cur.read_u8()? {
                            0 => VectorKind::Line,
                            1 => VectorKind::Arrow,
                            2 => VectorKind::Rect,
                            3 => VectorKind::Ellipse,
                            _ => VectorKind::Polyline,
                        };
                        let closed = cur.read_u8()? != 0;
                        let sc = cur.read_bytes(4)?;
                        let stroke_color = [sc[0], sc[1], sc[2], sc[3]];
                        let stroke_width = cur.read_f32()?;
                        let has_fill = cur.read_u8()? != 0;
                        let fill_color = if has_fill {
                            let fc = cur.read_bytes(4)?;
                            Some([fc[0], fc[1], fc[2], fc[3]])
                        } else {
                            None
                        };
                        let plen = cur.read_u32()? as usize;
                        let mut points = Vec::with_capacity(plen);
                        for _ in 0..plen {
                            let px = cur.read_f32()?;
                            let py = cur.read_f32()?;
                            points.push([px, py]);
                        }
                        objects.push(VectorObj {
                            kind: vkind,
                            points,
                            stroke_color,
                            stroke_width,
                            fill_color,
                            closed,
                        });
                    }
                    LayerData::Vector {
                        objects,
                        cache_tiles: HashMap::new(),
                        dirty: true,
                    }
                }
                _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "unknown layer kind")),
            };

            layers.push(Layer {
                id,
                name,
                visible,
                opacity,
                offset: [off_x, off_y],
                data,
            });
        }

        if layers.is_empty() {
            layers.push(Layer::new_raster(1, "Layer 1".to_string()));
        }
        let active_layer = active_layer.min(layers.len() - 1);
        let mut doc = Self {
            layers,
            active_layer,
            next_layer_id,
            version: 1,
            project_path: Some(path.to_path_buf()),
            last_export_path: None,
            export_region,
            dirty: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };
        doc.rebuild_vector_caches();
        Ok(doc)
    }
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn read_bytes(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if self.pos + n > self.data.len() {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated .traw file"));
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn read_u8(&mut self) -> io::Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }
    fn read_u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_le_bytes(self.read_bytes(2)?.try_into().unwrap()))
    }
    fn read_u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.read_bytes(4)?.try_into().unwrap()))
    }
    fn read_i32(&mut self) -> io::Result<i32> {
        Ok(i32::from_le_bytes(self.read_bytes(4)?.try_into().unwrap()))
    }
    fn read_f32(&mut self) -> io::Result<f32> {
        Ok(f32::from_le_bytes(self.read_bytes(4)?.try_into().unwrap()))
    }
}

#[inline]
pub fn blend_rgba(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    if src[3] == 0 {
        return dst;
    }
    if src[3] == 255 || dst[3] == 0 {
        return src;
    }
    let sa = src[3] as f32 / 255.0;
    let da = dst[3] as f32 / 255.0;
    let oa = sa + da * (1.0 - sa);
    if oa <= 1e-6 {
        return [0, 0, 0, 0];
    }
    let mut out = [0u8; 4];
    for c in 0..3 {
        let sc = src[c] as f32 / 255.0;
        let dc = dst[c] as f32 / 255.0;
        out[c] = (((sc * sa + dc * da * (1.0 - sa)) / oa) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    }
    out[3] = (oa * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::png_io::read_png_rgba;

    #[test]
    fn traw_and_png_round_trip() {
        let dir = std::env::temp_dir().join(format!("traw_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let traw_path = dir.join("sample.traw");
        let png_path = dir.join("sample.png");

        let mut doc = Document::new_blank();
        doc.set_pixel_layer(0, 10, 20, [0x8b, 0xe9, 0xfd, 0xff]);
        doc.set_pixel_layer(0, -5, -8, [0x50, 0xfa, 0x7b, 0x80]);
        doc.add_vector_layer();
        if let LayerData::Vector { objects, dirty, .. } = &mut doc.layers[1].data {
            objects.push(VectorObj {
                kind: VectorKind::Rect,
                points: vec![[0.0, 0.0], [16.0, 16.0]],
                stroke_color: [0xff, 0x79, 0xc6, 0xff],
                stroke_width: 2.0,
                fill_color: None,
                closed: false,
            });
            *dirty = true;
        }
        doc.export_region = Some(ExportRegion {
            x: -16,
            y: -16,
            w: 64,
            h: 64,
            visible: true,
        });

        doc.save_traw(&traw_path).expect("save_traw failed");
        let loaded = Document::load_traw(&traw_path).expect("load_traw failed");
        assert_eq!(loaded.layers.len(), 2);
        assert_eq!(loaded.get_pixel_layer(0, 10, 20), [0x8b, 0xe9, 0xfd, 0xff]);
        assert_eq!(loaded.get_pixel_layer(0, -5, -8), [0x50, 0xfa, 0x7b, 0x80]);
        assert!(loaded.layers[1].is_vector());
        let reg = loaded.export_region.expect("missing export_region");
        assert_eq!((reg.x, reg.y, reg.w, reg.h, reg.visible), (-16, -16, 64, 64, true));

        let opts = ExportOptions {
            use_region: true,
            scale: 1,
            transparent_bg: true,
            bg_color: [0, 0, 0, 0],
            path: png_path.to_string_lossy().to_string(),
        };
        let (w, h, out) = doc.export_png(&opts).expect("export_png failed");
        assert_eq!((w, h), (64, 64));
        let (dw, dh, rgba) = read_png_rgba(&out).expect("read_png_rgba failed");
        assert_eq!((dw, dh), (64, 64));
        // Transparent background corner at (0,0) -> world (-16,-16)
        assert_eq!(rgba[3], 0);
        // Cyan pixel at world (10,20) -> output (26,36)
        let idx = ((36 * 64 + 26) * 4) as usize;
        assert_eq!(&rgba[idx..idx + 4], &[0x8b, 0xe9, 0xfd, 0xff]);

        let imported = Document::from_png_import(out, dw, dh, &rgba);
        assert_eq!(imported.layers.len(), 1);
        let ireg = imported.export_region.unwrap();
        assert_eq!((ireg.w, ireg.h), (64, 64));

        let _ = fs::remove_dir_all(&dir);
    }
}
