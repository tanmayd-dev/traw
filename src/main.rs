//! traw — Fast GPU-accelerated hybrid drawing app with native Wayland + zwp_tablet_v2 input.

mod app;
mod config;
mod doc;
mod font;
mod gl;
mod png_io;
mod tools;
mod ui;

use app::App;
use config::{DEFAULT_WIN_H, DEFAULT_WIN_W};
use doc::Document;
use gl::GlRenderer;
use std::path::PathBuf;
use wayland_client::protocol::{
    wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_surface,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_egl::WlEglSurface;
use wayland_protocols::wp::tablet::zv2::client::{
    zwp_tablet_manager_v2, zwp_tablet_pad_v2, zwp_tablet_seat_v2, zwp_tablet_tool_v2,
    zwp_tablet_v2,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use xkbcommon::xkb;

struct State {
    app: App,
    compositor: Option<wl_compositor::WlCompositor>,
    wm_base: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    tablet_mgr: Option<zwp_tablet_manager_v2::ZwpTabletManagerV2>,
    _tablet_seat: Option<zwp_tablet_seat_v2::ZwpTabletSeatV2>,
    tablet_tools: Vec<zwp_tablet_tool_v2::ZwpTabletToolV2>,
    wl_surface: Option<wl_surface::WlSurface>,
    xdg_surface: Option<xdg_surface::XdgSurface>,
    xdg_toplevel: Option<xdg_toplevel::XdgToplevel>,
    egl_surface: Option<WlEglSurface>,
    configured: bool,
    pending_resize: Option<(i32, i32)>,
    xkb_ctx: xkb::Context,
    xkb_keymap: Option<xkb::Keymap>,
    xkb_state: Option<xkb::State>,
    pointer_pos: [f32; 2],
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        reg: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(reg.bind(name, version.min(4), qh, ()));
                }
                "xdg_wm_base" => {
                    state.wm_base = Some(reg.bind(name, version.min(3), qh, ()));
                }
                "wl_seat" => {
                    state.seat = Some(reg.bind(name, version.min(7), qh, ()));
                }
                "zwp_tablet_manager_v2" => {
                    state.tablet_mgr = Some(reg.bind(name, version.min(1), qh, ()));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for State {
    fn event(_: &mut Self, _: &wl_compositor::WlCompositor, _: wl_compositor::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wl_surface::WlSurface, ()> for State {
    fn event(_: &mut Self, _: &wl_surface::WlSurface, _: wl_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(_: &mut Self, wm: &xdg_wm_base::XdgWmBase, event: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(state: &mut Self, xs: &xdg_surface::XdgSurface, event: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = event {
            xs.ack_configure(serial);
            state.configured = true;
            if let Some((w, h)) = state.pending_resize.take() {
                if let Some(egl) = &state.egl_surface {
                    egl.resize(w, h, 0, 0);
                }
                state.app.resize(w, h);
            }
            state.app.needs_redraw = true;
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for State {
    fn event(state: &mut Self, _: &xdg_toplevel::XdgToplevel, event: xdg_toplevel::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => {
                if width > 0 && height > 0 {
                    state.pending_resize = Some((width, height));
                }
            }
            xdg_toplevel::Event::Close => {
                state.app.should_quit = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(state: &mut Self, seat: &wl_seat::WlSeat, event: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(caps) } = event {
            if caps.contains(wl_seat::Capability::Pointer) {
                seat.get_pointer(qh, ());
            }
            if caps.contains(wl_seat::Capability::Keyboard) {
                seat.get_keyboard(qh, ());
            }
            if let Some(mgr) = &state.tablet_mgr {
                if state._tablet_seat.is_none() {
                    state._tablet_seat = Some(mgr.get_tablet_seat(seat, qh, ()));
                }
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(state: &mut Self, _: &wl_pointer::WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_pointer::Event::Enter { surface_x, surface_y, .. } => {
                state.pointer_pos = [surface_x as f32, surface_y as f32];
                state.app.pointer_inside = true;
                state.app.pointer_screen = state.pointer_pos;
                state.app.needs_redraw = true;
            }
            wl_pointer::Event::Leave { .. } => {
                state.app.pointer_inside = false;
                state.app.needs_redraw = true;
            }
            wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                state.pointer_pos = [surface_x as f32, surface_y as f32];
                // Don't double-drive strokes when tablet stylus is actively touching.
                if !state.app.tablet.active {
                    state.app.on_pointer_move(state.pointer_pos[0], state.pointer_pos[1], 1.0);
                }
            }
            wl_pointer::Event::Button { button, state: btn_state, .. } => {
                if state.app.tablet.active {
                    return;
                }
                match btn_state {
                    WEnum::Value(wl_pointer::ButtonState::Pressed) => {
                        state.app.on_pointer_down(state.pointer_pos[0], state.pointer_pos[1], button, 1.0);
                    }
                    WEnum::Value(wl_pointer::ButtonState::Released) => {
                        state.app.on_pointer_up(Some(button));
                    }
                    _ => {}
                }
            }
            wl_pointer::Event::Axis { axis, value, .. } => {
                match axis {
                    WEnum::Value(wl_pointer::Axis::VerticalScroll) => {
                        state.app.on_scroll(value as f32 / 15.0);
                    }
                    WEnum::Value(wl_pointer::Axis::HorizontalScroll) => {
                        state.app.on_scroll_h(value as f32 / 15.0);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(state: &mut Self, _: &wl_keyboard::WlKeyboard, event: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_keyboard::Event::Keymap { fd, size, .. } => {
                if let Ok(km) = unsafe {
                    xkb::Keymap::new_from_fd(&state.xkb_ctx, fd, size as usize, xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS)
                } {
                    if let Some(km) = km {
                        state.xkb_state = Some(xkb::State::new(&km));
                        state.xkb_keymap = Some(km);
                    }
                }
            }
            wl_keyboard::Event::Key { key, state: key_state, .. } => {
                let pressed = matches!(key_state, WEnum::Value(wl_keyboard::KeyState::Pressed));
                let kc = xkb::Keycode::new(key + 8);
                if let Some(xs) = &mut state.xkb_state {
                    let sym = xs.key_get_one_sym(kc);
                    let name = xkb::keysym_get_name(sym);
                    let ch = xs.key_get_utf8(kc).chars().next();
                    let dir = if pressed { xkb::KeyDirection::Down } else { xkb::KeyDirection::Up };
                    xs.update_key(kc, dir);
                    state.app.on_key(&name, ch, pressed);
                }
            }
            wl_keyboard::Event::Modifiers { mods_depressed, mods_latched, mods_locked, group, .. } => {
                if let Some(xs) = &mut state.xkb_state {
                    xs.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                    state.app.ctrl_held = xs.mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE);
                    state.app.shift_held = xs.mod_name_is_active(xkb::MOD_NAME_SHIFT, xkb::STATE_MODS_EFFECTIVE);
                }
            }
            wl_keyboard::Event::Leave { .. } => {
                // Prevent stuck modifiers when focus switches away (e.g. Alt-Tab while holding Space/Ctrl).
                state.app.clear_modifiers();
            }
            _ => {}
        }
    }
}

// --- Native Wayland `zwp_tablet_v2` support (Huion / Wacom pressure, tilt, barrel buttons, eraser hook) ---

impl Dispatch<zwp_tablet_manager_v2::ZwpTabletManagerV2, ()> for State {
    fn event(_: &mut Self, _: &zwp_tablet_manager_v2::ZwpTabletManagerV2, _: zwp_tablet_manager_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<zwp_tablet_seat_v2::ZwpTabletSeatV2, ()> for State {
    fn event(state: &mut Self, _: &zwp_tablet_seat_v2::ZwpTabletSeatV2, event: zwp_tablet_seat_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let zwp_tablet_seat_v2::Event::ToolAdded { id } = event {
            state.tablet_tools.push(id);
            state.app.set_status("TABLET STYLUS CONNECTED");
        }
    }
}

impl Dispatch<zwp_tablet_v2::ZwpTabletV2, ()> for State {
    fn event(_: &mut Self, _: &zwp_tablet_v2::ZwpTabletV2, _: zwp_tablet_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<zwp_tablet_pad_v2::ZwpTabletPadV2, ()> for State {
    fn event(_: &mut Self, _: &zwp_tablet_pad_v2::ZwpTabletPadV2, _: zwp_tablet_pad_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<zwp_tablet_tool_v2::ZwpTabletToolV2, ()> for State {
    fn event(state: &mut Self, _: &zwp_tablet_tool_v2::ZwpTabletToolV2, event: zwp_tablet_tool_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            zwp_tablet_tool_v2::Event::Type { tool_type: WEnum::Value(tt) } => {
                // Hook kept ready for eraser-end styluses
                state.app.tablet.is_eraser_tip = matches!(tt, zwp_tablet_tool_v2::Type::Eraser);
            }
            zwp_tablet_tool_v2::Event::ProximityIn { .. } => {
                state.app.tablet.active = true;
                state.app.pointer_inside = true;
            }
            zwp_tablet_tool_v2::Event::ProximityOut => {
                state.app.tablet.active = false;
                state.app.tablet.pressure = 1.0;
                state.app.tablet.tilt = [0.0, 0.0];
                state.app.tablet.barrel_1 = false;
                state.app.tablet.barrel_2 = false;
            }
            zwp_tablet_tool_v2::Event::Motion { x, y } => {
                state.pointer_pos = [x as f32, y as f32];
                let p = state.app.tablet.pressure;
                state.app.on_pointer_move(state.pointer_pos[0], state.pointer_pos[1], p);
            }
            zwp_tablet_tool_v2::Event::Pressure { pressure } => {
                // zwp_tablet_v2 pressure is normalized 0..65535
                state.app.tablet.pressure = (pressure as f32 / 65535.0).clamp(0.0, 1.0);
                state.app.needs_redraw = true;
            }
            zwp_tablet_tool_v2::Event::Tilt { tilt_x, tilt_y } => {
                state.app.tablet.tilt = [tilt_x as f32, tilt_y as f32];
            }
            zwp_tablet_tool_v2::Event::Down { .. } => {
                let p = state.app.tablet.pressure.max(0.05);
                state.app.on_pointer_down(state.pointer_pos[0], state.pointer_pos[1], 272, p);
            }
            zwp_tablet_tool_v2::Event::Up => {
                state.app.on_pointer_up(Some(272));
            }
            zwp_tablet_tool_v2::Event::Button { button, state: btn_state, .. } => {
                let down = matches!(btn_state, WEnum::Value(zwp_tablet_tool_v2::ButtonState::Pressed));
                // BTN_STYLUS = 331 (0x14b), BTN_STYLUS2 = 332 (0x14c)
                match button {
                    331 => state.app.tablet.barrel_1 = down,
                    332 => {
                        state.app.tablet.barrel_2 = down;
                        if down {
                            state.app.sample_eyedropper(state.pointer_pos[0], state.pointer_pos[1]);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

fn load_initial_document(arg: Option<&str>) -> Document {
    let Some(path_str) = arg else {
        return Document::new_blank();
    };
    let path = PathBuf::from(path_str);
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "traw" {
        match Document::load_traw(&path) {
            Ok(doc) => return doc,
            Err(e) => eprintln!("traw: failed to load {}: {e}", path.display()),
        }
    } else if ext == "png" {
        match png_io::read_png_rgba(&path) {
            Ok((w, h, rgba)) => return Document::from_png_import(path, w, h, &rgba),
            Err(e) => eprintln!("traw: failed to import PNG {}: {e}", path.display()),
        }
    }
    Document::new_blank()
}

fn main() {
    let arg = std::env::args().nth(1);
    let doc = load_initial_document(arg.as_deref());

    let conn = Connection::connect_to_env().expect("failed to connect to Wayland display");
    let display = conn.display();
    let mut event_queue = conn.new_event_queue();
    let qh = event_queue.handle();

    let mut state = State {
        app: App::new(doc, DEFAULT_WIN_W, DEFAULT_WIN_H),
        compositor: None,
        wm_base: None,
        seat: None,
        tablet_mgr: None,
        _tablet_seat: None,
        tablet_tools: Vec::new(),
        wl_surface: None,
        xdg_surface: None,
        xdg_toplevel: None,
        egl_surface: None,
        configured: false,
        pending_resize: None,
        xkb_ctx: xkb::Context::new(xkb::CONTEXT_NO_FLAGS),
        xkb_keymap: None,
        xkb_state: None,
        pointer_pos: [DEFAULT_WIN_W as f32 * 0.5, DEFAULT_WIN_H as f32 * 0.5],
    };

    display.get_registry(&qh, ());
    event_queue.roundtrip(&mut state).expect("initial Wayland roundtrip failed");
    event_queue.roundtrip(&mut state).expect("seat/tablet Wayland roundtrip failed");

    let compositor = state.compositor.clone().expect("wl_compositor unavailable");
    let wm_base = state.wm_base.clone().expect("xdg_wm_base unavailable");

    let wl_surface = compositor.create_surface(&qh, ());
    let xdg_surface = wm_base.get_xdg_surface(&wl_surface, &qh, ());
    let xdg_toplevel = xdg_surface.get_toplevel(&qh, ());
    let initial_title = state.app.window_title();
    xdg_toplevel.set_title(initial_title.clone());
    xdg_toplevel.set_app_id("traw".to_string());
    state.app.last_title = initial_title;
    wl_surface.commit();

    state.wl_surface = Some(wl_surface.clone());
    state.xdg_surface = Some(xdg_surface);
    state.xdg_toplevel = Some(xdg_toplevel);

    // Ensure tablet seat is bound if tablet_mgr arrived after seat capabilities
    if let (Some(mgr), Some(seat)) = (&state.tablet_mgr, &state.seat) {
        if state._tablet_seat.is_none() {
            state._tablet_seat = Some(mgr.get_tablet_seat(seat, &qh, ()));
        }
    }

    while !state.configured {
        event_queue.blocking_dispatch(&mut state).expect("dispatch failed waiting for configure");
    }

    let egl_window = WlEglSurface::new(wl_surface.id(), state.app.win_w, state.app.win_h)
        .expect("failed to create WlEglSurface");
    let wl_dpy_ptr = conn.backend().display_ptr() as *mut std::ffi::c_void;
    let egl_win_ptr = egl_window.ptr() as *mut std::ffi::c_void;
    let mut renderer = GlRenderer::new(wl_dpy_ptr, egl_win_ptr).expect("failed to initialize EGL/GLES renderer");
    state.egl_surface = Some(egl_window);

    renderer.render(&mut state.app);
    state.app.needs_redraw = false;

    loop {
        if state.app.should_quit {
            break;
        }
        let title = state.app.window_title();
        if title != state.app.last_title {
            if let Some(tl) = &state.xdg_toplevel {
                tl.set_title(title.clone());
            }
            state.app.last_title = title;
        }
        event_queue.flush().ok();
        let _ = event_queue.dispatch_pending(&mut state);
        if state.app.needs_redraw {
            renderer.render(&mut state.app);
            state.app.needs_redraw = false;
            continue;
        }
        if let Err(e) = event_queue.blocking_dispatch(&mut state) {
            eprintln!("traw: Wayland dispatch error: {e}");
            break;
        }
        if state.app.needs_redraw {
            renderer.render(&mut state.app);
            state.app.needs_redraw = false;
        }
    }
}
