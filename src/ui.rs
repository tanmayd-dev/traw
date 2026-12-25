//! Minimal Unokai HUD overlay (`src/ui.rs`):
//! - Slim left tool rail
//! - Compact right panel (Color palette, Brush controls, Layers, Export Region)
//! - Bottom 1-line status bar
//! - `Ctrl+Shift+E` Export Options modal

use crate::app::App;
use crate::config::{
    COL_ACCENT, COL_ACCENT_2, COL_ACTIVE_BG, COL_BORDER, COL_DANGER, COL_MUTED, COL_PANEL,
    COL_PANEL_ALT, COL_TEXT, COL_WARN, MAX_BRUSH_SIZE, MIN_BRUSH_SIZE, QUICK_PALETTE,
    RIGHT_PANEL_W, STATUS_BAR_H, TOOL_RAIL_W,
};
use crate::font::Surface;
use crate::tools::Tool;
use std::time::Instant;

fn hit(px: i32, py: i32, x: i32, y: i32, w: i32, h: i32) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

fn export_modal_rect(win_w: i32, win_h: i32) -> (i32, i32, i32, i32) {
    let mw = 400.min(win_w - 40);
    let mh = 236.min(win_h - 40);
    ((win_w - mw) / 2, (win_h - mh) / 2, mw, mh)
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
        // Region toggle
        if hit(x, y, mx + 18, my + 48, 170, 24) {
            app.export_opts.use_region = !app.export_opts.use_region;
            return true;
        }
        // Bg toggle
        if hit(x, y, mx + 204, my + 48, 176, 24) {
            app.export_opts.transparent_bg = !app.export_opts.transparent_bg;
            return true;
        }
        // Scale buttons: 1x, 2x, 4x
        for (i, sc) in [1u32, 2, 4].iter().enumerate() {
            if hit(x, y, mx + 86 + i as i32 * 56, my + 88, 48, 24) {
                app.export_opts.scale = *sc;
                return true;
            }
        }
        // Path box
        if hit(x, y, mx + 18, my + 138, mw - 36, 26) {
            app.editing_export_path = true;
            return true;
        }
        // Cancel / Export buttons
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

    // Bottom status bar eats clicks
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
            let sx = px + col * 37;
            let sy = 30 + row * 28;
            if hit(x, y, sx, sy, 32, 22) {
                app.color_idx = i;
                app.bump_hud();
                return true;
            }
        }

        // Brush size - / +
        let cy = 114;
        if hit(x, y, px + 70, cy - 4, 28, 22) {
            app.brush_size = (app.brush_size - 2.0).max(MIN_BRUSH_SIZE);
            return true;
        }
        if hit(x, y, px + 146, cy - 4, 28, 22) {
            app.brush_size = (app.brush_size + 2.0).min(MAX_BRUSH_SIZE);
            return true;
        }
        // Opacity - / +
        let oy = 142;
        if hit(x, y, px + 70, oy - 4, 28, 22) {
            app.brush_opacity = (app.brush_opacity - 0.1).clamp(0.1, 1.0);
            return true;
        }
        if hit(x, y, px + 146, oy - 4, 28, 22) {
            app.brush_opacity = (app.brush_opacity + 0.1).clamp(0.1, 1.0);
            return true;
        }

        // Shape fill toggle
        if hit(x, y, px, 170, pw, 22) {
            app.shape_fill = !app.shape_fill;
            return true;
        }

        // Layer action buttons
        let ly_btn = 224;
        if hit(x, y, px, ly_btn, 40, 22) {
            app.doc.add_raster_layer();
            app.set_status("NEW RASTER LAYER");
            return true;
        }
        if hit(x, y, px + 44, ly_btn, 40, 22) {
            app.doc.add_vector_layer();
            app.set_status("NEW VECTOR LAYER");
            return true;
        }
        if hit(x, y, px + 88, ly_btn, 36, 22) {
            app.doc.move_active_layer(1);
            return true;
        }
        if hit(x, y, px + 128, ly_btn, 36, 22) {
            app.doc.move_active_layer(-1);
            return true;
        }
        if hit(x, y, px + 168, ly_btn, 26, 22) {
            app.doc.merge_down_active();
            app.set_status("MERGED DOWN");
            return true;
        }
        if hit(x, y, px + 198, ly_btn, 26, 22) {
            app.doc.delete_active_layer();
            return true;
        }

        // Active layer opacity - / +
        let op_y = 252;
        if hit(x, y, px + 70, op_y - 4, 28, 20) {
            app.doc.adjust_active_opacity(-0.1);
            return true;
        }
        if hit(x, y, px + 146, op_y - 4, 28, 20) {
            app.doc.adjust_active_opacity(0.1);
            return true;
        }

        // Layer list rows (top-to-bottom visually)
        let list_y = 282;
        let max_rows = ((h - STATUS_BAR_H - 96 - list_y) / 28).max(1) as usize;
        for (row, idx) in (0..app.doc.layers.len()).rev().take(max_rows).enumerate() {
            let ry = list_y + row as i32 * 28;
            if hit(x, y, px, ry, 28, 24) {
                app.doc.toggle_layer_visibility(idx);
                return true;
            }
            if hit(x, y, px + 28, ry, pw - 28, 24) {
                app.doc.active_layer = idx;
                app.bump_hud();
                return true;
            }
        }

        // Region & Save/Export footer buttons inside right panel
        let fy = h - STATUS_BAR_H - 76;
        if hit(x, y, px, fy, 108, 24) {
            app.toggle_export_region();
            return true;
        }
        if hit(x, y, px + 114, fy, 110, 24) {
            app.clear_export_region();
            return true;
        }
        if hit(x, y, px, fy + 32, 72, 26) {
            app.save_project();
            return true;
        }
        if hit(x, y, px + 76, fy + 32, 72, 26) {
            app.quick_export_png();
            return true;
        }
        if hit(x, y, px + 152, fy + 32, 72, 26) {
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

    if app.show_ui {
        // Left tool rail
        s.fill_rect(0, 0, TOOL_RAIL_W, h - STATUS_BAR_H, COL_PANEL);
        s.fill_rect(TOOL_RAIL_W - 1, 0, 1, h - STATUS_BAR_H, COL_BORDER);
        for (i, &tool) in Tool::all().iter().enumerate() {
            let by = 10 + i as i32 * 48;
            let active = app.tool == tool;
            s.fill_rect(
                4,
                by,
                TOOL_RAIL_W - 8,
                42,
                if active { COL_ACTIVE_BG } else { COL_PANEL_ALT },
            );
            s.stroke_rect(
                4,
                by,
                TOOL_RAIL_W - 8,
                42,
                if active { COL_ACCENT } else { COL_BORDER },
            );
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

        s.draw_text("COLOR", px, 12, 1, COL_MUTED);
        for (i, &col) in QUICK_PALETTE.iter().enumerate() {
            let col_i = (i % 6) as i32;
            let row_i = (i / 6) as i32;
            let sx = px + col_i * 37;
            let sy = 30 + row_i * 28;
            s.fill_rect(sx, sy, 32, 22, col);
            let border = if i == app.color_idx { COL_TEXT } else { COL_BORDER };
            s.stroke_rect(sx, sy, 32, 22, border);
            if i == app.color_idx {
                s.stroke_rect(sx - 1, sy - 1, 34, 24, COL_ACCENT);
            }
        }

        // Brush controls
        let cy = 114;
        s.draw_text("SIZE", px, cy + 3, 1, COL_MUTED);
        draw_btn(&mut s, px + 70, cy - 4, 28, 22, "-", false);
        let sz_txt = format!("{:.0}", app.brush_size);
        let szw = Surface::text_width(&sz_txt, 1);
        s.draw_text(&sz_txt, px + 100 + (44 - szw) / 2, cy + 3, 1, COL_TEXT);
        draw_btn(&mut s, px + 146, cy - 4, 28, 22, "+", false);

        let oy = 142;
        s.draw_text("OPACITY", px, oy + 3, 1, COL_MUTED);
        draw_btn(&mut s, px + 70, oy - 4, 28, 22, "-", false);
        let op_txt = format!("{:.0}%", app.brush_opacity * 100.0);
        let opw = Surface::text_width(&op_txt, 1);
        s.draw_text(&op_txt, px + 100 + (44 - opw) / 2, oy + 3, 1, COL_TEXT);
        draw_btn(&mut s, px + 146, oy - 4, 28, 22, "+", false);

        draw_btn(
            &mut s,
            px,
            170,
            pw,
            22,
            if app.shape_fill { "SHAPE FILL: ON (F)" } else { "SHAPE FILL: OFF (F)" },
            app.shape_fill,
        );

        // Layers section
        s.fill_rect(px, 200, pw, 1, COL_BORDER);
        s.draw_text("LAYERS", px, 208, 1, COL_MUTED);
        let ly_btn = 224;
        draw_btn(&mut s, px, ly_btn, 40, 22, "+RST", false);
        draw_btn(&mut s, px + 44, ly_btn, 40, 22, "+VEC", false);
        draw_btn(&mut s, px + 88, ly_btn, 36, 22, "UP", false);
        draw_btn(&mut s, px + 128, ly_btn, 36, 22, "DN", false);
        draw_btn(&mut s, px + 168, ly_btn, 26, 22, "M", false);
        draw_btn_col(&mut s, px + 198, ly_btn, 26, 22, "X", COL_DANGER);

        let op_y = 252;
        s.draw_text("LYR OP", px, op_y + 2, 1, COL_MUTED);
        draw_btn(&mut s, px + 70, op_y - 4, 28, 20, "-", false);
        let lop = app.doc.layers.get(app.doc.active_layer).map(|l| l.opacity).unwrap_or(1.0);
        let lop_txt = format!("{:.0}%", lop * 100.0);
        let lopw = Surface::text_width(&lop_txt, 1);
        s.draw_text(&lop_txt, px + 100 + (44 - lopw) / 2, op_y + 2, 1, COL_TEXT);
        draw_btn(&mut s, px + 146, op_y - 4, 28, 20, "+", false);

        let list_y = 282;
        let max_rows = ((h - STATUS_BAR_H - 96 - list_y) / 28).max(1) as usize;
        for (row, idx) in (0..app.doc.layers.len()).rev().take(max_rows).enumerate() {
            let l = &app.doc.layers[idx];
            let ry = list_y + row as i32 * 28;
            let active = idx == app.doc.active_layer;
            s.fill_rect(px, ry, pw, 24, if active { COL_ACTIVE_BG } else { COL_PANEL_ALT });
            s.stroke_rect(px, ry, pw, 24, if active { COL_ACCENT } else { COL_BORDER });
            // Visibility eye box
            s.fill_rect(px + 6, ry + 6, 12, 12, if l.visible { COL_ACCENT_2 } else { COL_BORDER });
            let tag = if l.is_vector() { "V" } else { "R" };
            s.draw_text(tag, px + 26, ry + 8, 1, if l.is_vector() { COL_WARN } else { COL_ACCENT });
            let mut label = l.name.clone();
            if label.len() > 20 {
                label.truncate(20);
            }
            s.draw_text(&label, px + 40, ry + 8, 1, if l.visible { COL_TEXT } else { COL_MUTED });
        }

        // Region & file actions
        let fy = h - STATUS_BAR_H - 76;
        s.fill_rect(px, fy - 10, pw, 1, COL_BORDER);
        let reg_vis = app.doc.export_region.is_some_and(|r| r.visible);
        draw_btn(&mut s, px, fy, 108, 24, if reg_vis { "REGION: ON" } else { "REGION: OFF" }, reg_vis);
        draw_btn(&mut s, px + 114, fy, 110, 24, "CLR REGION", false);
        draw_btn(&mut s, px, fy + 32, 72, 26, "SAVE", false);
        draw_btn(&mut s, px + 76, fy + 32, 72, 26, "EXP PNG", false);
        draw_btn(&mut s, px + 152, fy + 32, 72, 26, "OPTS...", false);
    }

    // Bottom status bar (always visible unless zen toggled? keep thin bar for orientation)
    let sy = h - STATUS_BAR_H;
    s.fill_rect(0, sy, w, STATUS_BAR_H, COL_PANEL);
    s.fill_rect(0, sy, w, 1, COL_BORDER);

    let deg = app.cam.rotation.to_degrees().rem_euclid(360.0);
    let left_txt = format!(
        "{}  |  {:.0}%  |  {:.0}°  |  P:{:.0}%  |  T:{:.0},{:.0}",
        app.tool.name(),
        app.cam.zoom * 100.0,
        deg,
        app.tablet.pressure * 100.0,
        app.tablet.tilt[0],
        app.tablet.tilt[1],
    );
    s.draw_text(&left_txt, 10, sy + 9, 1, COL_TEXT);

    if Instant::now() < app.status_until {
        let rw = Surface::text_width(&app.status_msg, 1);
        s.draw_text(&app.status_msg, (w - rw - 12).max(320), sy + 9, 1, COL_ACCENT);
    } else if let Some(r) = app.doc.export_region {
        let tag = format!("EXPORT {}X{}  |  TAB:UI  ^S:SAVE  ^E:PNG", r.w, r.h);
        let rw = Surface::text_width(&tag, 1);
        s.draw_text(&tag, (w - rw - 12).max(320), sy + 9, 1, COL_MUTED);
    } else {
        let tag = "TAB:UI  ^S:SAVE  ^E:PNG  ^+SHIFT+E:OPTS";
        let rw = Surface::text_width(tag, 1);
        s.draw_text(tag, (w - rw - 12).max(320), sy + 9, 1, COL_MUTED);
    }

    // Export Options Modal (Ctrl+Shift+E)
    if app.show_export_modal {
        s.fill_rect(0, 0, w, h, [0, 0, 0, 0x99]);
        let (mx, my, mw, mh) = export_modal_rect(w, h);
        s.fill_rect(mx, my, mw, mh, COL_PANEL);
        s.stroke_rect(mx, my, mw, mh, COL_ACCENT);
        s.draw_text("EXPORT PNG OPTIONS", mx + 18, my + 16, 2, COL_TEXT);

        draw_btn(
            &mut s,
            mx + 18,
            my + 48,
            170,
            24,
            if app.export_opts.use_region { "AREA: REGION" } else { "AREA: FULL" },
            app.export_opts.use_region,
        );
        draw_btn(
            &mut s,
            mx + 204,
            my + 48,
            176,
            24,
            if app.export_opts.transparent_bg { "BG: TRANSPARENT" } else { "BG: SOLID DARK" },
            app.export_opts.transparent_bg,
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
            );
        }

        s.draw_text("OUTPUT PATH (CLICK TO EDIT)", mx + 18, my + 122, 1, COL_MUTED);
        s.fill_rect(mx + 18, my + 138, mw - 36, 26, COL_PANEL_ALT);
        s.stroke_rect(
            mx + 18,
            my + 138,
            mw - 36,
            26,
            if app.editing_export_path { COL_ACCENT } else { COL_BORDER },
        );
        s.draw_text(&app.export_opts.path, mx + 26, my + 148, 1, COL_TEXT);

        draw_btn(&mut s, mx + mw - 196, my + mh - 42, 84, 28, "CANCEL", false);
        draw_btn(&mut s, mx + mw - 102, my + mh - 42, 84, 28, "EXPORT", true);
    }
}

fn draw_btn(s: &mut Surface<'_>, x: i32, y: i32, w: i32, h: i32, label: &str, active: bool) {
    s.fill_rect(x, y, w, h, if active { COL_ACTIVE_BG } else { COL_PANEL_ALT });
    s.stroke_rect(x, y, w, h, if active { COL_ACCENT } else { COL_BORDER });
    let tw = Surface::text_width(label, 1);
    s.draw_text(
        label,
        x + (w - tw) / 2,
        y + (h - 7) / 2,
        1,
        if active { COL_ACCENT } else { COL_TEXT },
    );
}

fn draw_btn_col(
    s: &mut Surface<'_>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    label: &str,
    col: [u8; 4],
) {
    s.fill_rect(x, y, w, h, COL_PANEL_ALT);
    s.stroke_rect(x, y, w, h, COL_BORDER);
    let tw = Surface::text_width(label, 1);
    s.draw_text(label, x + (w - tw) / 2, y + (h - 7) / 2, 1, col);
}
