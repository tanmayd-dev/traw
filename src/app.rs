//! Central application state & event logic (`src/app.rs`).

use crate::config::{
    DEFAULT_BRUSH_SIZE, DEFAULT_FILL_TOLERANCE, MAX_BRUSH_SIZE, MAX_ZOOM, MIN_BRUSH_SIZE, MIN_ZOOM,
    QUICK_PALETTE, RIGHT_PANEL_W, STATUS_BAR_H, TOOL_RAIL_W,
};
use crate::doc::{Document, ExportOptions, LayerData, VectorKind, VectorObj};
use crate::tools::{constrain_shape_end, flood_fill, stroke_segment, ShapeKind, Tool};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Debug, Clone, Copy)]
pub struct Camera {
    /// World coordinate shown at screen center.
    pub cx: f32,
    pub cy: f32,
    /// Pixels per world unit.
    pub zoom: f32,
    /// Canvas rotation in radians.
    pub rotation: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            cx: 0.0,
            cy: 0.0,
            zoom: 1.0,
            rotation: 0.0,
        }
    }
}

impl Camera {
    pub fn screen_to_world(&self, sx: f32, sy: f32, win_w: f32, win_h: f32) -> [f32; 2] {
        let dx = (sx - win_w * 0.5) / self.zoom;
        let dy = (sy - win_h * 0.5) / self.zoom;
        let (s, c) = (-self.rotation).sin_cos();
        [self.cx + dx * c - dy * s, self.cy + dx * s + dy * c]
    }

    pub fn fit_rect(&mut self, x: f32, y: f32, w: f32, h: f32, win_w: f32, win_h: f32) {
        self.cx = x + w * 0.5;
        self.cy = y + h * 0.5;
        self.rotation = 0.0;
        let pad_w = (win_w - (TOOL_RAIL_W + RIGHT_PANEL_W + 60) as f32).max(200.0);
        let pad_h = (win_h - (STATUS_BAR_H + 80) as f32).max(200.0);
        let zx = pad_w / w.max(1.0);
        let zy = pad_h / h.max(1.0);
        self.zoom = (zx.min(zy) * 0.85).clamp(MIN_ZOOM, 8.0);
    }

    pub fn reset(&mut self) {
        self.cx = 0.0;
        self.cy = 0.0;
        self.zoom = 1.0;
        self.rotation = 0.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureMode {
    None,
    Drawing,
    Pan,
    Scale,
    Rotate,
    MoveLayer,
    ShapeDrag,
    UiSlider(SliderKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderKind {
    BrushSize,
    BrushOpacity,
    FillTolerance,
    LayerOpacity,
}

#[derive(Debug, Clone, Copy)]
pub struct TabletState {
    pub active: bool,
    pub pressure: f32,
    pub tilt: [f32; 2], // degrees (-60..60)
    pub is_eraser_tip: bool,
    pub barrel_1: bool,
    pub barrel_2: bool,
}

impl Default for TabletState {
    fn default() -> Self {
        Self {
            active: false,
            pressure: 1.0,
            tilt: [0.0, 0.0],
            is_eraser_tip: false,
            barrel_1: false,
            barrel_2: false,
        }
    }
}

pub struct App {
    pub doc: Document,
    pub cam: Camera,
    pub win_w: i32,
    pub win_h: i32,
    pub tool: Tool,
    pub shape_kind: ShapeKind,
    pub shape_fill: bool,
    pub color_idx: Option<usize>,
    pub custom_color: [u8; 4],
    pub brush_size: f32,
    pub brush_opacity: f32,
    pub fill_tolerance: u8,
    pub show_ui: bool,
    pub show_export_modal: bool,
    pub export_opts: ExportOptions,
    pub editing_export_path: bool,

    // Modifier & input tracking
    pub ctrl_held: bool,
    pub shift_held: bool,
    pub space_held: bool,
    pub r_held: bool,
    pub pointer_screen: [f32; 2],
    pub pointer_inside: bool,
    pub button_down: bool,
    pub active_button: Option<u32>,
    pub tablet: TabletState,
    pub hover_id: u32,

    // Active gesture state
    pub gesture: GestureMode,
    pub last_screen: [f32; 2],
    pub last_world: [f32; 2],
    pub last_pressure: f32,
    pub drag_start_world: [f32; 2],
    pub shape_preview: Option<VectorObj>,
    pub poly_points: Vec<[f32; 2]>,

    pub status_msg: String,
    pub status_until: Instant,
    pub needs_redraw: bool,
    pub should_quit: bool,
    pub hud_version: u64,
    pub last_title: String,
}

impl App {
    pub fn new(doc: Document, win_w: i32, win_h: i32) -> Self {
        let default_export = doc
            .last_export_path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "export.png".to_string());
        let mut cam = Camera::default();
        if let Some(r) = doc.export_region {
            cam.fit_rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, win_w as f32, win_h as f32);
        }
        Self {
            doc,
            cam,
            win_w,
            win_h,
            tool: Tool::Brush,
            shape_kind: ShapeKind::Rect,
            shape_fill: false,
            color_idx: Some(0),
            custom_color: QUICK_PALETTE[0],
            brush_size: DEFAULT_BRUSH_SIZE,
            brush_opacity: 1.0,
            fill_tolerance: DEFAULT_FILL_TOLERANCE,
            show_ui: true,
            show_export_modal: false,
            export_opts: ExportOptions {
                path: default_export,
                ..ExportOptions::default()
            },
            editing_export_path: false,
            ctrl_held: false,
            shift_held: false,
            space_held: false,
            r_held: false,
            pointer_screen: [win_w as f32 * 0.5, win_h as f32 * 0.5],
            pointer_inside: false,
            button_down: false,
            active_button: None,
            tablet: TabletState::default(),
            hover_id: 0,
            gesture: GestureMode::None,
            last_screen: [0.0, 0.0],
            last_world: [0.0, 0.0],
            last_pressure: 1.0,
            drag_start_world: [0.0, 0.0],
            shape_preview: None,
            poly_points: Vec::new(),
            status_msg: "READY  |  SPACE:PAN  ^Z:UNDO  TAB:ZEN".to_string(),
            status_until: Instant::now() + std::time::Duration::from_secs(5),
            needs_redraw: true,
            should_quit: false,
            hud_version: 1,
            last_title: String::new(),
        }
    }

    pub fn window_title(&self) -> String {
        let star = if self.doc.dirty { "*" } else { "" };
        format!("traw — {}{}", self.doc.display_name(), star)
    }

    pub fn active_color(&self) -> [u8; 4] {
        self.custom_color
    }

    pub fn set_palette_color(&mut self, idx: usize) {
        let i = idx % QUICK_PALETTE.len();
        self.color_idx = Some(i);
        self.custom_color = QUICK_PALETTE[i];
        self.bump_hud();
    }

    pub fn set_custom_color(&mut self, col: [u8; 4]) {
        self.custom_color = [col[0], col[1], col[2], 255];
        self.color_idx = QUICK_PALETTE
            .iter()
            .position(|p| p[0] == col[0] && p[1] == col[1] && p[2] == col[2]);
        self.bump_hud();
    }

    pub fn pointer_over_ui(&self) -> bool {
        if !self.show_ui {
            return false;
        }
        let x = self.pointer_screen[0] as i32;
        let y = self.pointer_screen[1] as i32;
        x < TOOL_RAIL_W || x >= self.win_w - RIGHT_PANEL_W || y >= self.win_h - STATUS_BAR_H
    }

    pub fn clear_modifiers(&mut self) {
        self.ctrl_held = false;
        self.shift_held = false;
        self.space_held = false;
        self.r_held = false;
    }

    pub fn bump_hud(&mut self) {
        self.hud_version = self.hud_version.wrapping_add(1).max(1);
        self.needs_redraw = true;
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_msg = msg.into();
        self.status_until = Instant::now() + std::time::Duration::from_secs(4);
        self.bump_hud();
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        if w > 0 && h > 0 && (w != self.win_w || h != self.win_h) {
            self.win_w = w;
            self.win_h = h;
            self.bump_hud();
        }
    }

    pub fn step_brush_size(&mut self, bigger: bool) {
        let cur = self.brush_size;
        let delta = if cur < 12.0 {
            1.0
        } else if cur < 32.0 {
            2.0
        } else if cur < 80.0 {
            4.0
        } else {
            8.0
        };
        let next = if bigger { cur + delta } else { cur - delta };
        self.brush_size = next.clamp(MIN_BRUSH_SIZE, MAX_BRUSH_SIZE);
        self.set_status(format!("SIZE {:.0} PX", self.brush_size));
    }

    pub fn reset_or_fit_view(&mut self) {
        if let Some(r) = self.doc.export_region {
            if r.visible {
                self.cam.fit_rect(
                    r.x as f32,
                    r.y as f32,
                    r.w as f32,
                    r.h as f32,
                    self.win_w as f32,
                    self.win_h as f32,
                );
                self.set_status("FIT EXPORT REGION");
                return;
            }
        }
        self.cam.reset();
        self.set_status("RESET VIEW");
    }

    pub fn toggle_export_region(&mut self) {
        match &mut self.doc.export_region {
            Some(r) => {
                r.visible = !r.visible;
                let state = if r.visible { "SHOWN" } else { "HIDDEN" };
                self.set_status(format!("EXPORT REGION {state}"));
            }
            None => {
                if let Some([x, y, w, h]) = self.doc.content_bounds() {
                    self.doc.export_region = Some(crate::doc::ExportRegion {
                        x,
                        y,
                        w,
                        h,
                        visible: true,
                    });
                    self.set_status(format!("EXPORT REGION {w}X{h}"));
                } else {
                    self.doc.export_region = Some(crate::doc::ExportRegion {
                        x: 0,
                        y: 0,
                        w: 512,
                        h: 512,
                        visible: true,
                    });
                    self.set_status("EXPORT REGION 512X512");
                }
            }
        }
    }

    pub fn clear_export_region(&mut self) {
        if self.doc.export_region.take().is_some() {
            self.set_status("EXPORT REGION CLEARED");
        }
    }

    pub fn save_project(&mut self) {
        let path = self
            .doc
            .project_path
            .clone()
            .unwrap_or_else(|| PathBuf::from("drawing.traw"));
        match self.doc.save_traw(&path) {
            Ok(()) => self.set_status(format!("SAVED {}", path.display())),
            Err(e) => self.set_status(format!("SAVE ERR: {e}")),
        }
    }

    pub fn quick_export_png(&mut self) {
        let mut opts = self.export_opts.clone();
        if let Some(p) = &self.doc.last_export_path {
            opts.path = p.to_string_lossy().to_string();
        }
        match self.doc.export_png(&opts) {
            Ok((w, h, p)) => self.set_status(format!("EXPORTED {w}X{h} -> {}", p.display())),
            Err(e) => self.set_status(format!("EXPORT ERR: {e}")),
        }
    }

    pub fn commit_export_modal(&mut self) {
        let opts = self.export_opts.clone();
        match self.doc.export_png(&opts) {
            Ok((w, h, p)) => {
                self.show_export_modal = false;
                self.editing_export_path = false;
                self.set_status(format!("EXPORTED {w}X{h} -> {}", p.display()));
            }
            Err(e) => self.set_status(format!("EXPORT ERR: {e}")),
        }
    }

    pub fn commit_polyline(&mut self, closed: bool) {
        if self.poly_points.is_empty() {
            return;
        }
        let pts = std::mem::take(&mut self.poly_points);
        let idx = self.doc.ensure_active_vector();
        self.doc.push_undo();
        let col = self.active_color();
        let obj = VectorObj {
            kind: VectorKind::Polyline,
            points: pts,
            stroke_color: col,
            stroke_width: self.brush_size,
            fill_color: if self.shape_fill && closed { Some(col) } else { None },
            closed,
        };
        if let Some(layer) = self.doc.layers.get_mut(idx) {
            if let LayerData::Vector { objects, dirty, .. } = &mut layer.data {
                objects.push(obj);
                *dirty = true;
            }
        }
        self.doc.rebuild_vector_caches();
        self.doc.bump_version();
        self.set_status(if closed {
            "CLOSED PATH COMMITTED"
        } else {
            "VECTOR PATH COMMITTED"
        });
    }

    pub fn apply_slider_value(&mut self, kind: SliderKind, frac: f32) {
        let t = frac.clamp(0.0, 1.0);
        match kind {
            SliderKind::BrushSize => {
                // Quadratic curve feels great: fine control at small sizes, quick jump to large sizes.
                let val = MIN_BRUSH_SIZE + (MAX_BRUSH_SIZE - MIN_BRUSH_SIZE) * (t * t);
                self.brush_size = val.round().clamp(MIN_BRUSH_SIZE, MAX_BRUSH_SIZE);
            }
            SliderKind::BrushOpacity => {
                self.brush_opacity = (0.05 + 0.95 * t).clamp(0.05, 1.0);
            }
            SliderKind::FillTolerance => {
                self.fill_tolerance = (t * 128.0).round().clamp(0.0, 128.0) as u8;
            }
            SliderKind::LayerOpacity => {
                self.doc.set_active_opacity(0.05 + 0.95 * t);
            }
        }
        self.bump_hud();
    }

    fn effective_camera_gesture(&self, button_code: u32) -> Option<GestureMode> {
        if button_code == 274 {
            return Some(GestureMode::Pan);
        }
        if self.space_held || self.tool == Tool::Hand || self.tablet.barrel_1 {
            if self.space_held && self.ctrl_held {
                return Some(GestureMode::Scale);
            }
            if self.space_held && self.shift_held {
                return Some(GestureMode::Rotate);
            }
            return Some(GestureMode::Pan);
        }
        if self.r_held {
            return Some(GestureMode::Rotate);
        }
        None
    }

    pub fn sample_eyedropper(&mut self, sx: f32, sy: f32) {
        let world = self.cam.screen_to_world(sx, sy, self.win_w as f32, self.win_h as f32);
        let col = self.doc.sample_composited(world[0].round() as i32, world[1].round() as i32);
        if col[3] > 0 {
            self.set_custom_color(col);
            self.set_status(format!("PICKED #{:02X}{:02X}{:02X}", col[0], col[1], col[2]));
        } else {
            self.set_status("EMPTY PIXEL");
        }
    }

    pub fn on_pointer_down(&mut self, sx: f32, sy: f32, button_code: u32, pressure: f32) {
        self.pointer_screen = [sx, sy];
        self.pointer_inside = true;
        self.button_down = true;
        self.active_button = Some(button_code);
        self.last_screen = [sx, sy];
        self.last_pressure = pressure.clamp(0.05, 1.0);

        // UI hit test first (only on primary button when not holding Space/R).
        if button_code == 272 && !self.space_held && !self.r_held {
            if let Some(slider) = crate::ui::hit_slider(self, sx as i32, sy as i32) {
                self.gesture = GestureMode::UiSlider(slider);
                crate::ui::update_slider_from_x(self, slider, sx as i32);
                return;
            }
            if crate::ui::handle_click(self, sx as i32, sy as i32) {
                self.button_down = false;
                self.active_button = None;
                self.bump_hud();
                return;
            }
        }
        if self.show_export_modal {
            return;
        }

        // Camera gesture
        if let Some(g) = self.effective_camera_gesture(button_code) {
            self.gesture = g;
            self.needs_redraw = true;
            return;
        }

        // Right-click or barrel button 2 acts as exact eyedropper
        if button_code == 273 || self.tablet.barrel_2 || self.tool == Tool::Eyedropper {
            self.sample_eyedropper(sx, sy);
            return;
        }

        if button_code != 272 {
            return;
        }

        let world = self.cam.screen_to_world(sx, sy, self.win_w as f32, self.win_h as f32);
        let eff_tool = if self.tablet.is_eraser_tip {
            Tool::Eraser
        } else {
            self.tool
        };

        self.last_world = world;
        self.drag_start_world = world;

        match eff_tool {
            Tool::Brush | Tool::Eraser => {
                let idx = self.doc.ensure_active_raster();
                self.doc.push_undo();
                let eraser = eff_tool == Tool::Eraser;
                let off = self.doc.layers[idx].offset;
                let col = self.active_color();
                stroke_segment(
                    &mut self.doc,
                    idx,
                    world[0] - off[0],
                    world[1] - off[1],
                    world[0] - off[0],
                    world[1] - off[1],
                    self.brush_size,
                    self.brush_opacity,
                    col,
                    self.last_pressure,
                    self.last_pressure,
                    self.tablet.tilt,
                    eraser,
                    true,
                );
                self.gesture = GestureMode::Drawing;
                self.needs_redraw = true;
            }
            Tool::Fill => {
                let idx = self.doc.ensure_active_raster();
                self.doc.push_undo();
                let off = self.doc.layers[idx].offset;
                let col = self.active_color();
                let n = flood_fill(
                    &mut self.doc,
                    idx,
                    (world[0] - off[0]).round() as i32,
                    (world[1] - off[1]).round() as i32,
                    col,
                    self.fill_tolerance,
                );
                self.set_status(format!("FILLED {n} PX"));
            }
            Tool::Shape => {
                self.gesture = GestureMode::ShapeDrag;
                let col = self.active_color();
                self.shape_preview = Some(VectorObj {
                    kind: self.shape_kind.to_vector_kind(),
                    points: vec![world, world],
                    stroke_color: col,
                    stroke_width: self.brush_size,
                    fill_color: if self.shape_fill { Some(col) } else { None },
                    closed: false,
                });
                self.needs_redraw = true;
            }
            Tool::VectorPen => {
                self.poly_points.push(world);
                self.set_status(format!(
                    "PATH {} PTS  (ENTER:COMMIT  ^+ENTER:CLOSE  ESC:CANCEL)",
                    self.poly_points.len()
                ));
            }
            Tool::Move => {
                self.doc.push_undo();
                self.gesture = GestureMode::MoveLayer;
            }
            Tool::Hand => {
                self.gesture = GestureMode::Pan;
            }
            Tool::Eyedropper => {}
        }
    }

    pub fn on_pointer_move(&mut self, sx: f32, sy: f32, pressure: f32) {
        let prev_screen = self.pointer_screen;
        self.pointer_screen = [sx, sy];
        self.pointer_inside = true;
        let dx_s = sx - prev_screen[0];
        let dy_s = sy - prev_screen[1];

        // Track UI hover state only when idle (bumps HUD only when hover target changes).
        if self.gesture == GestureMode::None {
            let new_hover = crate::ui::hit_hover_id(self, sx as i32, sy as i32);
            if new_hover != self.hover_id {
                self.hover_id = new_hover;
                self.bump_hud();
            }
        }

        let world = self.cam.screen_to_world(sx, sy, self.win_w as f32, self.win_h as f32);

        match self.gesture {
            GestureMode::UiSlider(kind) => {
                crate::ui::update_slider_from_x(self, kind, sx as i32);
            }
            GestureMode::Pan => {
                let (s, c) = (-self.cam.rotation).sin_cos();
                let wx_d = (dx_s / self.cam.zoom) * c - (dy_s / self.cam.zoom) * s;
                let wy_d = (dx_s / self.cam.zoom) * s + (dy_s / self.cam.zoom) * c;
                self.cam.cx -= wx_d;
                self.cam.cy -= wy_d;
                self.bump_hud();
            }
            GestureMode::Scale => {
                let factor = (1.0 + (dx_s - dy_s) * 0.008).clamp(0.75, 1.35);
                self.cam.zoom = (self.cam.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
                self.bump_hud();
            }
            GestureMode::Rotate => {
                self.cam.rotation += dx_s * 0.008;
                self.bump_hud();
            }
            GestureMode::Drawing => {
                let idx = self.doc.active_layer;
                if let Some(layer) = self.doc.layers.get(idx) {
                    if !layer.is_vector() {
                        let eraser = self.tablet.is_eraser_tip || self.tool == Tool::Eraser;
                        let p = pressure.clamp(0.05, 1.0);
                        let off = layer.offset;
                        let col = self.active_color();
                        stroke_segment(
                            &mut self.doc,
                            idx,
                            self.last_world[0] - off[0],
                            self.last_world[1] - off[1],
                            world[0] - off[0],
                            world[1] - off[1],
                            self.brush_size,
                            self.brush_opacity,
                            col,
                            self.last_pressure,
                            p,
                            self.tablet.tilt,
                            eraser,
                            false,
                        );
                        self.last_pressure = p;
                        self.last_world = world;
                        self.needs_redraw = true;
                    }
                }
            }
            GestureMode::ShapeDrag => {
                if let Some(obj) = &mut self.shape_preview {
                    let end = if self.shift_held {
                        constrain_shape_end(obj.kind, obj.points[0], world)
                    } else {
                        world
                    };
                    obj.points[1] = end;
                    self.needs_redraw = true;
                }
            }
            GestureMode::MoveLayer => {
                let d_wx = world[0] - self.last_world[0];
                let d_wy = world[1] - self.last_world[1];
                if let Some(layer) = self.doc.layers.get_mut(self.doc.active_layer) {
                    layer.offset[0] += d_wx;
                    layer.offset[1] += d_wy;
                    self.doc.dirty = true;
                    self.doc.bump_version();
                }
                self.last_world = world;
                self.needs_redraw = true;
            }
            GestureMode::None => {
                self.needs_redraw = true;
            }
        }
        self.last_screen = [sx, sy];
    }

    pub fn on_pointer_up(&mut self, button_code: Option<u32>) {
        if let (Some(released), Some(active)) = (button_code, self.active_button) {
            if released != active {
                return;
            }
        }
        self.button_down = false;
        self.active_button = None;
        if self.gesture == GestureMode::ShapeDrag {
            if let Some(obj) = self.shape_preview.take() {
                let idx = self.doc.ensure_active_vector();
                self.doc.push_undo();
                if let Some(layer) = self.doc.layers.get_mut(idx) {
                    if let LayerData::Vector { objects, dirty, .. } = &mut layer.data {
                        objects.push(obj);
                        *dirty = true;
                    }
                }
                self.doc.rebuild_vector_caches();
                self.doc.bump_version();
                self.set_status(format!("{} COMMITTED", self.shape_kind.label()));
            }
        }
        self.gesture = GestureMode::None;
        self.needs_redraw = true;
    }

    pub fn on_scroll(&mut self, dy: f32) {
        if dy.abs() < 0.01 {
            return;
        }
        if self.shift_held {
            self.cam.rotation += (-dy * 0.08).clamp(-0.4, 0.4);
            self.bump_hud();
        } else {
            let before = self.cam.screen_to_world(
                self.pointer_screen[0],
                self.pointer_screen[1],
                self.win_w as f32,
                self.win_h as f32,
            );
            let factor = if dy < 0.0 { 1.12 } else { 1.0 / 1.12 };
            self.cam.zoom = (self.cam.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
            let after = self.cam.screen_to_world(
                self.pointer_screen[0],
                self.pointer_screen[1],
                self.win_w as f32,
                self.win_h as f32,
            );
            self.cam.cx += before[0] - after[0];
            self.cam.cy += before[1] - after[1];
            self.bump_hud();
        }
    }

    pub fn on_scroll_h(&mut self, dx: f32) {
        if dx.abs() < 0.01 {
            return;
        }
        let (s, c) = (-self.cam.rotation).sin_cos();
        let step = dx * 28.0 / self.cam.zoom;
        self.cam.cx += step * c;
        self.cam.cy += step * s;
        self.bump_hud();
    }

    pub fn on_key(&mut self, keysym_name: &str, ch: Option<char>, pressed: bool) {
        match keysym_name {
            "Control_L" | "Control_R" => self.ctrl_held = pressed,
            "Shift_L" | "Shift_R" => self.shift_held = pressed,
            "space" => self.space_held = pressed,
            "r" | "R" => self.r_held = pressed,
            _ => {}
        }
        if !pressed {
            return;
        }

        // Export modal path typing
        if self.show_export_modal {
            if keysym_name == "Escape" {
                self.show_export_modal = false;
                self.editing_export_path = false;
                self.bump_hud();
                return;
            }
            if keysym_name == "Return" {
                self.commit_export_modal();
                return;
            }
            if self.editing_export_path {
                if self.ctrl_held && (keysym_name == "u" || keysym_name == "U") {
                    self.export_opts.path.clear();
                    self.bump_hud();
                    return;
                }
                if keysym_name == "BackSpace" {
                    self.export_opts.path.pop();
                    self.bump_hud();
                    return;
                }
                if let Some(c) = ch {
                    if !c.is_control() {
                        self.export_opts.path.push(c);
                        self.bump_hud();
                        return;
                    }
                }
            }
            return;
        }

        // Ctrl shortcuts
        if self.ctrl_held {
            match keysym_name {
                "s" | "S" => self.save_project(),
                "e" => self.quick_export_png(),
                "E" => {
                    self.show_export_modal = true;
                    self.bump_hud();
                }
                "z" => {
                    if self.doc.undo() {
                        self.set_status(format!("UNDO ({})", self.doc.undo_len()));
                    }
                }
                "Z" | "y" | "Y" => {
                    if self.doc.redo() {
                        self.set_status(format!("REDO ({})", self.doc.redo_len()));
                    }
                }
                "d" | "D" => {
                    if self.doc.duplicate_active_layer() {
                        self.set_status("DUPLICATED LAYER");
                    }
                }
                "q" | "Q" => self.should_quit = true,
                _ => {}
            }
            return;
        }

        match keysym_name {
            "Escape" => {
                if !self.poly_points.is_empty() {
                    self.poly_points.clear();
                    self.set_status("PATH CANCELLED");
                }
            }
            "Return" => {
                if !self.poly_points.is_empty() {
                    self.commit_polyline(self.shift_held);
                }
            }
            "Tab" => {
                self.show_ui = !self.show_ui;
                self.bump_hud();
            }
            "b" | "B" => {
                self.tool = Tool::Brush;
                self.set_status("BRUSH");
            }
            "e" | "E" => {
                self.tool = Tool::Eraser;
                self.set_status("ERASER");
            }
            "p" | "P" => {
                self.tool = Tool::VectorPen;
                self.set_status("VECTOR PEN (CLICK PTS, ENTER COMMIT)");
            }
            "s" | "S" => {
                if self.tool == Tool::Shape {
                    self.shape_kind = self.shape_kind.cycle();
                } else {
                    self.tool = Tool::Shape;
                }
                self.set_status(format!("SHAPE: {}", self.shape_kind.label()));
            }
            "f" | "F" => {
                self.shape_fill = !self.shape_fill;
                self.set_status(if self.shape_fill { "SHAPE FILL ON" } else { "SHAPE FILL OFF" });
            }
            "g" | "G" => {
                self.tool = Tool::Fill;
                self.set_status("FLOOD FILL");
            }
            "v" | "V" => {
                self.tool = Tool::Move;
                self.set_status("MOVE LAYER");
            }
            "h" | "H" => {
                self.tool = Tool::Hand;
                self.set_status("HAND / PAN");
            }
            "i" | "I" => {
                self.tool = Tool::Eyedropper;
                self.set_status("EYEDROPPER");
            }
            "0" => self.reset_or_fit_view(),
            "R" => {
                let step = std::f32::consts::FRAC_PI_2;
                self.cam.rotation = ((self.cam.rotation / step).round() + 1.0) * step;
                self.set_status(format!(
                    "ROTATE {:.0}°",
                    self.cam.rotation.to_degrees().rem_euclid(360.0)
                ));
            }
            "o" | "O" => self.toggle_export_region(),
            "bracketleft" => self.step_brush_size(false),
            "bracketright" => self.step_brush_size(true),
            "n" | "N" => {
                if self.shift_held {
                    self.doc.add_vector_layer();
                    self.set_status("NEW VECTOR LAYER");
                } else {
                    self.doc.add_raster_layer();
                    self.set_status("NEW RASTER LAYER");
                }
            }
            "Delete" => {
                if self.doc.clear_active_layer() {
                    self.set_status("LAYER CLEARED");
                }
            }
            "1" => self.set_palette_color(0),
            "2" => self.set_palette_color(1),
            "3" => self.set_palette_color(2),
            "4" => self.set_palette_color(3),
            _ => {}
        }
    }
}
