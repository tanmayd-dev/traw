//! Minimal Unokai HUD overlay (`src/ui.rs`):
//! - Slim left tool rail with hover & active accent bar
//! - Right panel with active color hex readout, draggable sliders, brush dot preview,
//!   layer actions (+RST, +VEC, DUP, UP, DN, M, CLR, X), and export controls
//! - Bottom status bar (hidden in zen mode `Tab`)
//! - `Ctrl+Shift+E` Export Options modal with live output pixel dimensions

use crate::app::{App, SliderKind};
use crate::config::{
    COL_ACCENT, COL_ACCENT_2, COL_ACTIVE_BG, COL_BORDER, COL_DANGER, COL_MUTED, COL_PANEL,
    COL_PANEL_ALT, COL_PANEL_HOVER, COL_TEXT, COL_TRACK, COL_WARN, MAX_BRUSH_SIZE, MIN_BRUSH_SIZE,
    QUICK_PALETTE, RIGHT_PANEL_W, STATUS_BAR_H, TOOL_RAIL_W,
};
use crate::font::Surface;
use crate::tools::Tool;
use std::time::Instant;

fn hit(px: i32, py: i32, x: i32, y: i32, w: i32, h: i32) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

fn export_modal_rect(win_w: i32, win_h: i32) -> (i32, i32, i32, i32) {
    let mw = 420.min(win_w - 40);
    let mh = 258.min(win_h - 40);
    ((win_w - mw) / 2, (win_h - mh) / 2, mw, mh)
}

fn slider_geometry(app: &App, kind: SliderKind) -> (i32, i32, i32, i32) {
    let rx = app.win_w - RIGHT_PANEL_W;
    let px = rx + 12;
    let pw = RIGHT_PANEL_W - 24;
    let sx = px + 62;
    let sw = pw - 104;
    let sh = 16;
    let sy = match kind {
        SliderKind::BrushSize => 116,
        SliderKind::BrushOpacity => 142,
        SliderKind::FillTolerance => 168,
        SliderKind::LayerOpacity => 282,
    };
    (sx, sy, sw, sh)
}

pub fn hit_slider(app: &App, x: i32, y: i32) -> Option<SliderKind> {
    if !app.show_ui || app.show_export_modal {
        return None;
    }
    for kind in [
        SliderKind::BrushSize,
        SliderKind::BrushOpacity,
        SliderKind::FillTolerance,
        SliderKind::LayerOpacity,
    ] {
        let (sx, sy, sw, sh) = slider_geometry(app, kind);
        if hit(x, y, sx - 4, sy - 3, sw + 8, sh + 6) {
            return Some(kind);
        }
    }
    None
}

pub fn update_slider_from_x(app: &mut App, kind: SliderKind, x: i32) {
    let (sx, _, sw, _) = slider_geometry(app, kind);
    let frac = (x - sx) as f32 / sw.max(1) as f32;
    app.apply_slider_value(kind, frac);
}

/// Returns a lightweight numeric ID for the widget under `(x, y)` to drive hover highlights.
pub fn hit_hover_id(app: &App, x: i32, y: i32) -> u32 {
    let w = app.win_w;
    let h = app.win_h;
    if app.show_export_modal {
        let (mx, my, mw, mh) = export_modal_rect(w, h);
        if hit(x, y, mx + 18, my + 48, 178, 24) { return 900; }
        if hit(x, y, mx + 206, my + 48, 196, 24) { return 901; }
        for i in 0..3 {
            if hit(x, y, mx + 86 + i * 56, my + 88, 48, 24) { return 910 + i as u32; }
        }
        if hit(x, y, mx + mw - 196, my + mh - 42, 84, 28) { return 920; }
        if hit(x, y, mx + mw - 102, my + mh - 42, 84, 28) { return 921; }
        return 0;
    }
    if !app.show_ui || y >= h - STATUS_BAR_H {
        return 0;
    }
    if x < TOOL_RAIL_W {
        for (i, _) in Tool::all().iter().enumerate() {
            let by = 10 + i as i32 * 48;
            if hit(x, y, 4, by, TOOL_RAIL_W - 8, 42) {
                return 100 + i as u32;
            }
        }
        return 0;
    }
    let rx = w - RIGHT_PANEL_W;
    if x >= rx {
        let px = rx + 12;
        let pw = RIGHT_PANEL_W - 24;
        for i in 0..QUICK_PALETTE.len() {
            let col = (i % 6) as i32;
            let row = (i / 6) as i32;
            if hit(x, y, px + col * 39, 34 + row * 28, 34, 22) {
                return 200 + i as u32;
            }
        }
        if hit(x, y, px, 196, pw, 22) { return 300; }
        // Layer buttons
        let ly_btn = 250;
        let btns = [(0, 38), (41, 38), (82, 32), (117, 26), (146, 26), (175, 22), (200, 32)];
        for (i, (ox, bw)) in btns.iter().enumerate() {
            if hit(x, y, px + ox, ly_btn, *bw, 22) {
                return 400 + i as u32;
            }
        }
        let list_y = 310;
        let max_rows = ((h - STATUS_BAR_H - 96 - list_y) / 28).max(1) as usize;
        for (row, _) in (0..app.doc.layers.len()).rev().take(max_rows).enumerate() {
            let ry = list_y + row as i32 * 28;
            if hit(x, y, px, ry, pw, 24) {
                return 500 + row as u32;
            }
        }
        let fy = h - STATUS_BAR_H - 76;
        if hit(x, y, px, fy, 112, 24) { return 600; }
        if hit(x, y, px + 118, fy, 114, 24) { return 601; }
        if hit(x, y, px, fy + 32, 74, 26) { return 602; }
        if hit(x, y, px + 79, fy + 32, 74, 26) { return 603; }
        if hit(x, y, px + 158, fy + 32, 74, 26) { return 604; }
    }
    0
}

pub fn handle_click(app: &mut App, x: i32, y: i32) -> bool {
    let w = app.win_w;
    let h = app.win_h;

    if app.show_export_modal {
        let (mx, my, mw, mh) = export_modal_rect(w, h);
        if !hit(x, y, mx, my, mw, mh) {
            app.show_export_modal = false;
            app.editing_export_path = false;
            return true;
        }
        if hit(x, y, mx + 18, my + 48, 178, 24) {
            app.export_opts.use_region = !app.export_opts.use_region;
            return true;
        }
        if hit(x, y, mx + 206, my + 48, 196, 24) {
            app.export_opts.transparent_bg = !app.export_opts.transparent_bg;
            return true;
        }
        for (i, sc) in [1u32, 2, 4].iter().enumerate() {
            if hit(x, y, mx + 86 + i as i32 * 56, my + 88, 48, 24) {
                app.export_opts.scale = *sc;
                return true;
            }
        }
        if hit(x, y, mx + 18, my + 158, mw - 36, 26) {
            app.editing_export_path = true;
            return true;
        }
        if hit(x, y, mx + mw - 196, my + mh - 42, 84, 28) {
            app.show_export_modal = false;
            app.editing_export_path = false;
            return true;
        }
        if hit(x, y, mx + mw - 102, my + mh - 42, 84, 28) {
            app.commit_export_modal();
            return true;
        }
        app.editing_export_path = false;
        return true;
    }

    if !app.show_ui {
        return false;
    }

    if y >= h - STATUS_BAR_H {
        return true;
    }

    // Left tool rail
    if x < TOOL_RAIL_W {
        for (i, &tool) in Tool::all().iter().enumerate() {
            let by = 10 + i as i32 * 48;
            if hit(x, y, 4, by, TOOL_RAIL_W - 8, 42) {
                if tool == Tool::Shape && app.tool == Tool::Shape {
                    app.shape_kind = app.shape_kind.cycle();
                    app.set_status(format!("SHAPE: {}", app.shape_kind.label()));
                } else {
                    app.tool = tool;
                    app.set_status(tool.name());
                }
                return true;
            }
        }
        return true;
    }

    // Right panel
    let rx = w - RIGHT_PANEL_W;
    if x >= rx {
        let px = rx + 12;
        let pw = RIGHT_PANEL_W - 24;

        // Swatches (6 x 2 grid)
        for i in 0..QUICK_PALETTE.len() {
            let col = (i % 6) as i32;
            let row = (i / 6) as i32;
            if hit(x, y, px + col * 39, 34 + row * 28, 34, 22) {
                app.set_palette_color(i);
                return true;
            }
        }

        // Shape fill toggle
        if hit(x, y, px, 196, pw, 22) {
            app.shape_fill = !app.shape_fill;
            app.set_status(if app.shape_fill { "SHAPE FILL ON" } else { "SHAPE FILL OFF" });
            return true;
        }

        // Layer action buttons: +R, +V, DUP, UP, DN, M, X
        let ly_btn = 250;
        if hit(x, y, px, ly_btn, 38, 22) {
            app.doc.add_raster_layer();
            app.set_status("NEW RASTER LAYER");
            return true;
        }
        if hit(x, y, px + 41, ly_btn, 38, 22) {
            app.doc.add_vector_layer();
            app.set_status("NEW VECTOR LAYER");
            return true;
        }
        if hit(x, y, px + 82, ly_btn, 32, 22) {
            if app.doc.duplicate_active_layer() {
                app.set_status("DUPLICATED LAYER");
            }
            return true;
        }
        if hit(x, y, px + 117, ly_btn, 26, 22) {
            app.doc.move_active_layer(1);
            return true;
        }
        if hit(x, y, px + 146, ly_btn, 26, 22) {
            app.doc.move_active_layer(-1);
            return true;
        }
        if hit(x, y, px + 175, ly_btn, 22, 22) {
            if app.doc.merge_down_active() {
                app.set_status("MERGED DOWN");
            }
            return true;
        }
        if hit(x, y, px + 200, ly_btn, 32, 22) {
            if app.doc.delete_active_layer() {
                app.set_status("DELETED LAYER");
            }
            return true;
        }

        // Layer list rows (top-to-bottom visually)
        let list_y = 310;
        let max_rows = ((h - STATUS_BAR_H - 96 - list_y) / 28).max(1) as usize;
        for (row, idx) in (0..app.doc.layers.len()).rev().take(max_rows).enumerate() {
            let ry = list_y + row as i32 * 28;
            if hit(x, y, px, ry, 26, 24) {
                app.doc.toggle_layer_visibility(idx);
                return true;
            }
            if hit(x, y, px + 26, ry, pw - 26, 24) {
                app.doc.active_layer = idx;
                app.bump_hud();
                return true;
            }
        }

        // Region & Save/Export footer buttons inside right panel
        let fy = h - STATUS_BAR_H - 76;
        if hit(x, y, px, fy, 112, 24) {
            app.toggle_export_region();
            return true;
        }
        if hit(x, y, px + 118, fy, 114, 24) {
            app.clear_export_region();
            return true;
        }
        if hit(x, y, px, fy + 32, 74, 26) {
            app.save_project();
            return true;
        }
        if hit(x, y, px + 79, fy + 32, 74, 26) {
            app.quick_export_png();
            return true;
        }
        if hit(x, y, px + 158, fy + 32, 74, 26) {
            app.show_export_modal = true;
            return true;
        }
        return true;
    }

    false
}

pub fn render_hud(app: &App, out: &mut [u8]) {
    let w = app.win_w;
    let h = app.win_h;
    out.fill(0);
    let mut s = Surface { w, h, pixels: out };
    let hov = app.hover_id;

    if app.show_ui {
        // Left tool rail
        s.fill_rect(0, 0, TOOL_RAIL_W, h - STATUS_BAR_H, COL_PANEL);
        s.fill_rect(TOOL_RAIL_W - 1, 0, 1, h - STATUS_BAR_H, COL_BORDER);
        for (i, &tool) in Tool::all().iter().enumerate() {
            let by = 10 + i as i32 * 48;
            let active = app.tool == tool;
            let is_hov = hov == 100 + i as u32;
            let bg = if active {
                COL_ACTIVE_BG
            } else if is_hov {
                COL_PANEL_HOVER
            } else {
                COL_PANEL_ALT
            };
            s.fill_rect(4, by, TOOL_RAIL_W - 8, 42, bg);
            s.stroke_rect(
                4,
                by,
                TOOL_RAIL_W - 8,
                42,
                if active { COL_ACCENT } else { COL_BORDER },
            );
            if active {
                s.fill_rect(4, by + 6, 3, 30, COL_ACCENT);
            }
            let lbl = if tool == Tool::Shape && active {
                app.shape_kind.label()
            } else {
                tool.short_label()
            };
            let tw = Surface::text_width(lbl, 1);
            s.draw_text(
                lbl,
                4 + (TOOL_RAIL_W - 8 - tw) / 2,
                by + 11,
                1,
                if active { COL_ACCENT } else { COL_TEXT },
            );
            let hk = tool.hotkey();
            let hkw = Surface::text_width(hk, 1);
            s.draw_text(hk, 4 + (TOOL_RAIL_W - 8 - hkw) / 2, by + 26, 1, COL_MUTED);
        }

        // Right panel
        let rx = w - RIGHT_PANEL_W;
        let px = rx + 12;
        let pw = RIGHT_PANEL_W - 24;
        s.fill_rect(rx, 0, RIGHT_PANEL_W, h - STATUS_BAR_H, COL_PANEL);
        s.fill_rect(rx, 0, 1, h - STATUS_BAR_H, COL_BORDER);

        // Active color header + live swatch + hex readout
        let active_col = app.active_color();
        s.draw_text("COLOR", px, 13, 1, COL_MUTED);
        let hex = format!("#{:02X}{:02X}{:02X}", active_col[0], active_col[1], active_col[2]);
        let hw = Surface::text_width(&hex, 1);
        s.draw_text(&hex, px + pw - hw - 24, 13, 1, COL_TEXT);
        s.fill_rect(px + pw - 18, 9, 18, 16, active_col);
        s.stroke_rect(px + pw - 18, 9, 18, 16, COL_BORDER);

        // Quick swatch grid (6 x 2)
        for (i, &col) in QUICK_PALETTE.iter().enumerate() {
            let col_i = (i % 6) as i32;
            let row_i = (i / 6) as i32;
            let sx = px + col_i * 39;
            let sy = 34 + row_i * 28;
            let selected = app.color_idx == Some(i);
            let is_hov = hov == 200 + i as u32;
            s.fill_rect(sx, sy, 34, 22, col);
            let border = if selected {
                COL_TEXT
            } else if is_hov {
                COL_ACCENT
            } else {
                COL_BORDER
            };
            s.stroke_rect(sx, sy, 34, 22, border);
            if selected {
                s.stroke_rect(sx - 1, sy - 1, 36, 24, COL_ACCENT);
            }
        }

        // Brush section with live dot preview & draggable sliders
        s.fill_rect(px, 98, pw, 1, COL_BORDER);
        let size_t = ((app.brush_size - MIN_BRUSH_SIZE) / (MAX_BRUSH_SIZE - MIN_BRUSH_SIZE))
            .clamp(0.0, 1.0)
            .sqrt();
        draw_slider(
            app,
            &mut s,
            px,
            SliderKind::BrushSize,
            "SIZE",
            size_t,
            &format!("{:.0}", app.brush_size),
            COL_ACCENT,
        );
        // Tiny visual brush dot preview beside size label
        let dot_r = (app.brush_size * 0.25).clamp(1.5, 6.0);
        s.fill_circle((px + 46) as f32, 124.0, dot_r, active_col);

        let op_t = ((app.brush_opacity - 0.05) / 0.95).clamp(0.0, 1.0);
        draw_slider(
            app,
            &mut s,
            px,
            SliderKind::BrushOpacity,
            "OPAC",
            op_t,
            &format!("{:.0}%", app.brush_opacity * 100.0),
            COL_ACCENT,
        );

        let tol_t = (app.fill_tolerance as f32 / 128.0).clamp(0.0, 1.0);
        draw_slider(
            app,
            &mut s,
            px,
            SliderKind::FillTolerance,
            "TOL",
            tol_t,
            &format!("{}", app.fill_tolerance),
            COL_ACCENT_2,
        );

        draw_btn(
            &mut s,
            px,
            196,
            pw,
            22,
            if app.shape_fill { "SHAPE FILL: ON (F)" } else { "SHAPE FILL: OFF (F)" },
            app.shape_fill,
            hov == 300,
        );

        // Layers section
        s.fill_rect(px, 226, pw, 1, COL_BORDER);
        let lyr_hdr = format!("LAYERS ({})", app.doc.layers.len());
        s.draw_text(&lyr_hdr, px, 234, 1, COL_MUTED);
        let ly_btn = 250;
        draw_btn(&mut s, px, ly_btn, 38, 22, "+RST", false, hov == 400);
        draw_btn(&mut s, px + 41, ly_btn, 38, 22, "+VEC", false, hov == 401);
        draw_btn(&mut s, px + 82, ly_btn, 32, 22, "DUP", false, hov == 402);
        draw_btn(&mut s, px + 117, ly_btn, 26, 22, "UP", false, hov == 403);
        draw_btn(&mut s, px + 146, ly_btn, 26, 22, "DN", false, hov == 404);
        draw_btn(&mut s, px + 175, ly_btn, 22, 22, "M", false, hov == 405);
        draw_btn_col(&mut s, px + 200, ly_btn, 32, 22, "DEL", COL_DANGER, hov == 406);

        let lop = app.doc.layers.get(app.doc.active_layer).map(|l| l.opacity).unwrap_or(1.0);
        let lop_t = ((lop - 0.05) / 0.95).clamp(0.0, 1.0);
        draw_slider(
            app,
            &mut s,
            px,
            SliderKind::LayerOpacity,
            "LYR OP",
            lop_t,
            &format!("{:.0}%", lop * 100.0),
            COL_WARN,
        );

        let list_y = 310;
        let max_rows = ((h - STATUS_BAR_H - 96 - list_y) / 28).max(1) as usize;
        for (row, idx) in (0..app.doc.layers.len()).rev().take(max_rows).enumerate() {
            let l = &app.doc.layers[idx];
            let ry = list_y + row as i32 * 28;
            let active = idx == app.doc.active_layer;
            let is_hov = hov == 500 + row as u32;
            let bg = if active {
                COL_ACTIVE_BG
            } else if is_hov {
                COL_PANEL_HOVER
            } else {
                COL_PANEL_ALT
            };
            s.fill_rect(px, ry, pw, 24, bg);
            s.stroke_rect(px, ry, pw, 24, if active { COL_ACCENT } else { COL_BORDER });
            // Visibility eye box
            s.fill_rect(px + 6, ry + 6, 12, 12, if l.visible { COL_ACCENT_2 } else { COL_TRACK });
            s.stroke_rect(px + 6, ry + 6, 12, 12, if l.visible { COL_ACCENT_2 } else { COL_BORDER });
            let tag = if l.is_vector() { "V" } else { "R" };
            s.draw_text(tag, px + 26, ry + 8, 1, if l.is_vector() { COL_WARN } else { COL_ACCENT });
            s.draw_text_clipped(
                &l.name,
                px + 40,
                ry + 8,
                pw - 76,
                1,
                if l.visible { COL_TEXT } else { COL_MUTED },
            );
            let op_s = format!("{:.0}%", l.opacity * 100.0);
            let opw = Surface::text_width(&op_s, 1);
            s.draw_text(&op_s, px + pw - opw - 6, ry + 8, 1, COL_MUTED);
        }

        // Region & file actions
        let fy = h - STATUS_BAR_H - 76;
        s.fill_rect(px, fy - 10, pw, 1, COL_BORDER);
        let reg_vis = app.doc.export_region.is_some_and(|r| r.visible);
        draw_btn(
            &mut s,
            px,
            fy,
            112,
            24,
            if reg_vis { "REGION: ON" } else { "REGION: OFF" },
            reg_vis,
            hov == 600,
        );
        draw_btn(&mut s, px + 118, fy, 114, 24, "CLR REGION", false, hov == 601);
        draw_btn(&mut s, px, fy + 32, 74, 26, "SAVE", false, hov == 602);
        draw_btn(&mut s, px + 79, fy + 32, 74, 26, "EXP PNG", false, hov == 603);
        draw_btn(&mut s, px + 158, fy + 32, 74, 26, "OPTS...", false, hov == 604);

        // Bottom status bar
        let sy = h - STATUS_BAR_H;
        s.fill_rect(0, sy, w, STATUS_BAR_H, COL_PANEL);
        s.fill_rect(0, sy, w, 1, COL_BORDER);

        let deg = app.cam.rotation.to_degrees().rem_euclid(360.0);
        let wc = app.cam.screen_to_world(app.pointer_screen[0], app.pointer_screen[1], w as f32, h as f32);
        let dirty_mark = if app.doc.dirty { "*" } else { "" };
        let left_txt = format!(
            "{}{}  |  {:.0}%  |  {:.0}°  |  {:.0},{:.0}  |  P:{:.0}%",
            app.tool.name(),
            dirty_mark,
            app.cam.zoom * 100.0,
            deg,
            wc[0],
            wc[1],
            app.tablet.pressure * 100.0,
        );
        s.draw_text(&left_txt, 10, sy + 9, 1, COL_TEXT);

        if Instant::now() < app.status_until {
            let rw = Surface::text_width(&app.status_msg, 1);
            s.draw_text(&app.status_msg, (w - rw - 12).max(360), sy + 9, 1, COL_ACCENT);
        } else if let Some(r) = app.doc.export_region {
            let tag = format!("EXPORT {}X{}  |  U:{} R:{}  |  TAB:ZEN", r.w, r.h, app.doc.undo_len(), app.doc.redo_len());
            let rw = Surface::text_width(&tag, 1);
            s.draw_text(&tag, (w - rw - 12).max(360), sy + 9, 1, COL_MUTED);
        } else {
            let tag = format!("U:{} R:{}  |  TAB:ZEN  ^S:SAVE  ^E:PNG", app.doc.undo_len(), app.doc.redo_len());
            let rw = Surface::text_width(&tag, 1);
            s.draw_text(&tag, (w - rw - 12).max(360), sy + 9, 1, COL_MUTED);
        }
    } else if Instant::now() < app.status_until {
        // Minimal floating toast in zen mode
        let tw = Surface::text_width(&app.status_msg, 1);
        let tx = (w - tw) / 2;
        let ty = h - 34;
        s.fill_rect(tx - 10, ty - 6, tw + 20, 20, COL_PANEL);
        s.stroke_rect(tx - 10, ty - 6, tw + 20, 20, COL_BORDER);
        s.draw_text(&app.status_msg, tx, ty, 1, COL_ACCENT);
    }

    // Export Options Modal (Ctrl+Shift+E)
    if app.show_export_modal {
        s.fill_rect(0, 0, w, h, [0, 0, 0, 0xaa]);
        let (mx, my, mw, mh) = export_modal_rect(w, h);
        s.fill_rect(mx, my, mw, mh, COL_PANEL);
        s.stroke_rect(mx, my, mw, mh, COL_ACCENT);
        s.draw_text("EXPORT PNG OPTIONS", mx + 18, my + 16, 2, COL_TEXT);

        draw_btn(
            &mut s,
            mx + 18,
            my + 48,
            178,
            24,
            if app.export_opts.use_region { "AREA: REGION" } else { "AREA: FULL" },
            app.export_opts.use_region,
            hov == 900,
        );
        draw_btn(
            &mut s,
            mx + 206,
            my + 48,
            196,
            24,
            if app.export_opts.transparent_bg { "BG: TRANSPARENT" } else { "BG: SOLID DARK" },
            app.export_opts.transparent_bg,
            hov == 901,
        );

        s.draw_text("SCALE", mx + 18, my + 95, 1, COL_MUTED);
        for (i, sc) in [1u32, 2, 4].iter().enumerate() {
            draw_btn(
                &mut s,
                mx + 86 + i as i32 * 56,
                my + 88,
                48,
                24,
                &format!("{sc}X"),
                app.export_opts.scale == *sc,
                hov == 910 + i as u32,
            );
        }

        let [_, _, out_w, out_h] = app.doc.export_dimensions(&app.export_opts);
        let dim_txt = format!("OUTPUT: {} X {} PX", out_w, out_h);
        s.draw_text(&dim_txt, mx + 266, my + 95, 1, COL_ACCENT_2);

        s.draw_text("OUTPUT PATH (CLICK TO EDIT, ^U CLEAR)", mx + 18, my + 140, 1, COL_MUTED);
        s.fill_rect(mx + 18, my + 158, mw - 36, 26, COL_PANEL_ALT);
        s.stroke_rect(
            mx + 18,
            my + 158,
            mw - 36,
            26,
            if app.editing_export_path { COL_ACCENT } else { COL_BORDER },
        );
        let display_path = if app.editing_export_path {
            format!("{}|", app.export_opts.path)
        } else {
            app.export_opts.path.clone()
        };
        let max_chars = ((mw - 52) / 6).max(1) as usize;
        let len = display_path.chars().count();
        let shown: String = if len > max_chars {
            display_path.chars().skip(len - max_chars).collect()
        } else {
            display_path
        };
        s.draw_text(&shown, mx + 26, my + 168, 1, COL_TEXT);

        draw_btn(&mut s, mx + mw - 196, my + mh - 42, 84, 28, "CANCEL", false, hov == 920);
        draw_btn(&mut s, mx + mw - 102, my + mh - 42, 84, 28, "EXPORT", true, hov == 921);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_slider(
    app: &App,
    s: &mut Surface<'_>,
    px: i32,
    kind: SliderKind,
    label: &str,
    frac: f32,
    val_txt: &str,
    fill_col: [u8; 4],
) {
    let (sx, sy, sw, sh) = slider_geometry(app, kind);
    s.draw_text(label, px, sy + 4, 1, COL_MUTED);
    s.fill_rect(sx, sy + 2, sw, sh - 4, COL_TRACK);
    s.stroke_rect(sx, sy + 2, sw, sh - 4, COL_BORDER);
    let fill_w = ((sw - 2) as f32 * frac.clamp(0.0, 1.0)).round() as i32;
    if fill_w > 0 {
        s.fill_rect(sx + 1, sy + 3, fill_w, sh - 6, fill_col);
    }
    let knob_x = sx + fill_w.clamp(0, sw - 4);
    s.fill_rect(knob_x, sy, 4, sh, COL_TEXT);
    let vw = Surface::text_width(val_txt, 1);
    s.draw_text(val_txt, sx + sw + 38 - vw, sy + 4, 1, COL_TEXT);
}

#[allow(clippy::too_many_arguments)]
fn draw_btn(
    s: &mut Surface<'_>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    label: &str,
    active: bool,
    hovered: bool,
) {
    let bg = if active {
        COL_ACTIVE_BG
    } else if hovered {
        COL_PANEL_HOVER
    } else {
        COL_PANEL_ALT
    };
    s.fill_rect(x, y, w, h, bg);
    s.stroke_rect(
        x,
        y,
        w,
        h,
        if active || hovered { COL_ACCENT } else { COL_BORDER },
    );
    let tw = Surface::text_width(label, 1);
    s.draw_text(
        label,
        x + (w - tw) / 2,
        y + (h - 7) / 2,
        1,
        if active { COL_ACCENT } else { COL_TEXT },
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_btn_col(
    s: &mut Surface<'_>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    label: &str,
    col: [u8; 4],
    hovered: bool,
) {
    s.fill_rect(x, y, w, h, if hovered { COL_PANEL_HOVER } else { COL_PANEL_ALT });
    s.stroke_rect(x, y, w, h, if hovered { col } else { COL_BORDER });
    let tw = Surface::text_width(label, 1);
    s.draw_text(label, x + (w - tw) / 2, y + (h - 7) / 2, 1, col);
}
