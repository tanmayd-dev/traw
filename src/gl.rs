//! Direct EGL + OpenGL ES 2.0 GPU renderer (`src/gl.rs`).
//! Links directly to system `libEGL.so` and `libGLESv2.so` — fast compile, tiny binary, real GPU rendering.

use crate::app::{App, Camera};
use crate::config::{CHECK_A, CHECK_B, CHECK_SIZE_PX, TILE_SIZE, TILE_SIZE_I32};
use crate::doc::{LayerData, TileKey};
use crate::ui::render_hud;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_uint, c_void, CString};
use std::ptr;

type EGLDisplay = *mut c_void;
type EGLConfig = *mut c_void;
type EGLContext = *mut c_void;
type EGLSurface = *mut c_void;
type EGLNativeDisplayType = *mut c_void;
type EGLNativeWindowType = *mut c_void;
type EGLint = i32;
type EGLBoolean = u32;

const EGL_DEFAULT_DISPLAY: EGLNativeDisplayType = ptr::null_mut();
const EGL_NO_DISPLAY: EGLDisplay = ptr::null_mut();
const EGL_NO_CONTEXT: EGLContext = ptr::null_mut();
const EGL_NO_SURFACE: EGLSurface = ptr::null_mut();
const EGL_NONE: EGLint = 0x3038;
const EGL_SURFACE_TYPE: EGLint = 0x3033;
const EGL_WINDOW_BIT: EGLint = 0x0004;
const EGL_RED_SIZE: EGLint = 0x3024;
const EGL_GREEN_SIZE: EGLint = 0x3023;
const EGL_BLUE_SIZE: EGLint = 0x3022;
const EGL_ALPHA_SIZE: EGLint = 0x3021;
const EGL_RENDERABLE_TYPE: EGLint = 0x3040;
const EGL_OPENGL_ES2_BIT: EGLint = 0x0004;
const EGL_CONTEXT_CLIENT_VERSION: EGLint = 0x3098;
const EGL_OPENGL_ES_API: u32 = 0x30A0;

const GL_VERTEX_SHADER: c_uint = 0x8B31;
const GL_FRAGMENT_SHADER: c_uint = 0x8B30;
const GL_COMPILE_STATUS: c_uint = 0x8B81;
const GL_LINK_STATUS: c_uint = 0x8B82;
const GL_COLOR_BUFFER_BIT: c_uint = 0x00004000;
const GL_BLEND: c_uint = 0x0BE2;
const GL_SRC_ALPHA: c_uint = 0x0302;
const GL_ONE_MINUS_SRC_ALPHA: c_uint = 0x0303;
const GL_TEXTURE_2D: c_uint = 0x0DE1;
const GL_TEXTURE0: c_uint = 0x84C0;
const GL_TEXTURE_MIN_FILTER: c_uint = 0x2801;
const GL_TEXTURE_MAG_FILTER: c_uint = 0x2800;
const GL_TEXTURE_WRAP_S: c_uint = 0x2802;
const GL_TEXTURE_WRAP_T: c_uint = 0x2803;
const GL_LINEAR: c_int = 0x2601;
const GL_NEAREST: c_int = 0x2600;
const GL_CLAMP_TO_EDGE: c_int = 0x812F;
const GL_RGBA: c_uint = 0x1908;
const GL_UNSIGNED_BYTE: c_uint = 0x1401;
const GL_FLOAT: c_uint = 0x1406;
const GL_ARRAY_BUFFER: c_uint = 0x8892;
const GL_DYNAMIC_DRAW: c_uint = 0x88E8;
const GL_TRIANGLE_STRIP: c_uint = 0x0005;
const GL_LINE_STRIP: c_uint = 0x0003;
const GL_LINE_LOOP: c_uint = 0x0002;
const GL_LINES: c_uint = 0x0001;

#[link(name = "EGL")]
extern "C" {
    fn eglGetDisplay(display_id: EGLNativeDisplayType) -> EGLDisplay;
    fn eglInitialize(dpy: EGLDisplay, major: *mut EGLint, minor: *mut EGLint) -> EGLBoolean;
    fn eglBindAPI(api: u32) -> EGLBoolean;
    fn eglChooseConfig(
        dpy: EGLDisplay,
        attrib_list: *const EGLint,
        configs: *mut EGLConfig,
        config_size: EGLint,
        num_config: *mut EGLint,
    ) -> EGLBoolean;
    fn eglCreateContext(
        dpy: EGLDisplay,
        config: EGLConfig,
        share_context: EGLContext,
        attrib_list: *const EGLint,
    ) -> EGLContext;
    fn eglCreateWindowSurface(
        dpy: EGLDisplay,
        config: EGLConfig,
        win: EGLNativeWindowType,
        attrib_list: *const EGLint,
    ) -> EGLSurface;
    fn eglMakeCurrent(
        dpy: EGLDisplay,
        draw: EGLSurface,
        read: EGLSurface,
        ctx: EGLContext,
    ) -> EGLBoolean;
    fn eglSwapBuffers(dpy: EGLDisplay, surface: EGLSurface) -> EGLBoolean;
    fn eglSwapInterval(dpy: EGLDisplay, interval: EGLint) -> EGLBoolean;
    fn eglDestroySurface(dpy: EGLDisplay, surface: EGLSurface) -> EGLBoolean;
    fn eglDestroyContext(dpy: EGLDisplay, ctx: EGLContext) -> EGLBoolean;
    fn eglTerminate(dpy: EGLDisplay) -> EGLBoolean;
}

#[link(name = "GLESv2")]
extern "C" {
    fn glViewport(x: c_int, y: c_int, width: c_int, height: c_int);
    fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    fn glClear(mask: c_uint);
    fn glEnable(cap: c_uint);
    fn glBlendFunc(sfactor: c_uint, dfactor: c_uint);
    fn glLineWidth(width: f32);

    fn glCreateShader(shader_type: c_uint) -> c_uint;
    fn glShaderSource(shader: c_uint, count: c_int, string: *const *const c_char, length: *const c_int);
    fn glCompileShader(shader: c_uint);
    fn glGetShaderiv(shader: c_uint, pname: c_uint, params: *mut c_int);
    fn glGetShaderInfoLog(shader: c_uint, buf_size: c_int, length: *mut c_int, info_log: *mut c_char);
    fn glCreateProgram() -> c_uint;
    fn glAttachShader(program: c_uint, shader: c_uint);
    fn glLinkProgram(program: c_uint);
    fn glGetProgramiv(program: c_uint, pname: c_uint, params: *mut c_int);
    fn glUseProgram(program: c_uint);
    fn glGetUniformLocation(program: c_uint, name: *const c_char) -> c_int;
    fn glGetAttribLocation(program: c_uint, name: *const c_char) -> c_int;
    fn glUniform1i(loc: c_int, v0: c_int);
    fn glUniform1f(loc: c_int, v0: f32);
    fn glUniform2f(loc: c_int, v0: f32, v1: f32);
    fn glUniform3f(loc: c_int, v0: f32, v1: f32, v2: f32);
    fn glUniform4f(loc: c_int, v0: f32, v1: f32, v2: f32, v3: f32);

    fn glGenBuffers(n: c_int, buffers: *mut c_uint);
    fn glBindBuffer(target: c_uint, buffer: c_uint);
    fn glBufferData(target: c_uint, size: isize, data: *const c_void, usage: c_uint);
    fn glEnableVertexAttribArray(index: c_uint);
    fn glVertexAttribPointer(
        index: c_uint,
        size: c_int,
        ty: c_uint,
        normalized: u8,
        stride: c_int,
        pointer: *const c_void,
    );
    fn glDrawArrays(mode: c_uint, first: c_int, count: c_int);

    fn glGenTextures(n: c_int, textures: *mut c_uint);
    fn glDeleteTextures(n: c_int, textures: *const c_uint);
    fn glActiveTexture(texture: c_uint);
    fn glBindTexture(target: c_uint, texture: c_uint);
    fn glTexParameteri(target: c_uint, pname: c_uint, param: c_int);
    fn glTexImage2D(
        target: c_uint,
        level: c_int,
        internal_format: c_int,
        width: c_int,
        height: c_int,
        border: c_int,
        format: c_uint,
        ty: c_uint,
        pixels: *const c_void,
    );
}

struct CachedTex {
    tex: c_uint,
    version: u64,
}

pub struct GlRenderer {
    dpy: EGLDisplay,
    ctx: EGLContext,
    surf: EGLSurface,

    // Shaders
    prog_checker: c_uint,
    prog_tex: c_uint,
    prog_color: c_uint,
    vbo: c_uint,

    // Uniform locations
    u_chk_res: c_int,
    u_chk_a: c_int,
    u_chk_b: c_int,
    u_chk_sz: c_int,

    u_tex_sampler: c_int,
    u_tex_alpha: c_int,

    u_col_color: c_int,

    // Cached GPU textures per (layer_id, tile_x, tile_y)
    tile_textures: HashMap<(u32, TileKey), CachedTex>,
    hud_tex: c_uint,
    hud_buf: Vec<u8>,
    hud_w: i32,
    hud_h: i32,
    hud_version: u64,
}

const VS_POS_UV: &str = r#"
attribute vec2 a_pos;
attribute vec2 a_uv;
varying vec2 v_uv;
void main() {
    gl_Position = vec4(a_pos, 0.0, 1.0);
    v_uv = a_uv;
}
"#;

const FS_CHECKER: &str = r#"
precision mediump float;
uniform vec2 u_res;
uniform vec3 u_col_a;
uniform vec3 u_col_b;
uniform float u_cell;
void main() {
    vec2 p = floor(gl_FragCoord.xy / u_cell);
    float m = mod(p.x + p.y, 2.0);
    vec3 col = mix(u_col_a, u_col_b, m);
    gl_FragColor = vec4(col, 1.0);
}
"#;

const FS_TEX: &str = r#"
precision mediump float;
varying vec2 v_uv;
uniform sampler2D u_tex;
uniform float u_alpha;
void main() {
    vec4 c = texture2D(u_tex, v_uv);
    gl_FragColor = vec4(c.rgb, c.a * u_alpha);
}
"#;

const FS_COLOR: &str = r#"
precision mediump float;
uniform vec4 u_color;
void main() {
    gl_FragColor = u_color;
}
"#;

fn compile_shader(ty: c_uint, src: &str) -> Result<c_uint, String> {
    let csrc = CString::new(src).unwrap();
    unsafe {
        let sh = glCreateShader(ty);
        glShaderSource(sh, 1, &csrc.as_ptr(), ptr::null());
        glCompileShader(sh);
        let mut ok = 0;
        glGetShaderiv(sh, GL_COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut buf = vec![0u8; 512];
            let mut len = 0;
            glGetShaderInfoLog(sh, 512, &mut len, buf.as_mut_ptr() as *mut c_char);
            buf.truncate(len as usize);
            return Err(String::from_utf8_lossy(&buf).to_string());
        }
        Ok(sh)
    }
}

fn link_program(vs_src: &str, fs_src: &str) -> Result<c_uint, String> {
    let vs = compile_shader(GL_VERTEX_SHADER, vs_src)?;
    let fs = compile_shader(GL_FRAGMENT_SHADER, fs_src)?;
    unsafe {
        let p = glCreateProgram();
        glAttachShader(p, vs);
        glAttachShader(p, fs);
        glLinkProgram(p);
        let mut ok = 0;
        glGetProgramiv(p, GL_LINK_STATUS, &mut ok);
        if ok == 0 {
            return Err("shader program link failed".to_string());
        }
        Ok(p)
    }
}

fn uniform_loc(prog: c_uint, name: &str) -> c_int {
    let c = CString::new(name).unwrap();
    unsafe { glGetUniformLocation(prog, c.as_ptr()) }
}

fn attrib_loc(prog: c_uint, name: &str) -> c_uint {
    let c = CString::new(name).unwrap();
    unsafe { glGetAttribLocation(prog, c.as_ptr()) as c_uint }
}

fn world_to_ndc(wx: f32, wy: f32, cam: &Camera, win_w: f32, win_h: f32) -> [f32; 2] {
    let dx = wx - cam.cx;
    let dy = wy - cam.cy;
    let (s, c) = cam.rotation.sin_cos();
    let sx = (dx * c - dy * s) * cam.zoom + win_w * 0.5;
    let sy = (dx * s + dy * c) * cam.zoom + win_h * 0.5;
    [(sx / win_w) * 2.0 - 1.0, 1.0 - (sy / win_h) * 2.0]
}

fn screen_to_ndc(sx: f32, sy: f32, win_w: f32, win_h: f32) -> [f32; 2] {
    [(sx / win_w) * 2.0 - 1.0, 1.0 - (sy / win_h) * 2.0]
}

impl GlRenderer {
    pub fn new(wl_display: *mut c_void, egl_window: *mut c_void) -> Result<Self, String> {
        unsafe {
            let dpy = if wl_display.is_null() {
                eglGetDisplay(EGL_DEFAULT_DISPLAY)
            } else {
                eglGetDisplay(wl_display)
            };
            if dpy == EGL_NO_DISPLAY {
                return Err("eglGetDisplay failed".to_string());
            }
            let mut major = 0;
            let mut minor = 0;
            if eglInitialize(dpy, &mut major, &mut minor) == 0 {
                return Err("eglInitialize failed".to_string());
            }
            if eglBindAPI(EGL_OPENGL_ES_API) == 0 {
                return Err("eglBindAPI failed".to_string());
            }
            let cfg_attribs = [
                EGL_SURFACE_TYPE,
                EGL_WINDOW_BIT,
                EGL_RED_SIZE,
                8,
                EGL_GREEN_SIZE,
                8,
                EGL_BLUE_SIZE,
                8,
                EGL_ALPHA_SIZE,
                8,
                EGL_RENDERABLE_TYPE,
                EGL_OPENGL_ES2_BIT,
                EGL_NONE,
            ];
            let mut cfg: EGLConfig = ptr::null_mut();
            let mut num_cfg = 0;
            if eglChooseConfig(dpy, cfg_attribs.as_ptr(), &mut cfg, 1, &mut num_cfg) == 0 || num_cfg == 0 {
                return Err("eglChooseConfig failed".to_string());
            }
            let ctx_attribs = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
            let ctx = eglCreateContext(dpy, cfg, EGL_NO_CONTEXT, ctx_attribs.as_ptr());
            if ctx == EGL_NO_CONTEXT {
                return Err("eglCreateContext failed".to_string());
            }
            let surf = eglCreateWindowSurface(dpy, cfg, egl_window, ptr::null());
            if surf == EGL_NO_SURFACE {
                return Err("eglCreateWindowSurface failed".to_string());
            }
            if eglMakeCurrent(dpy, surf, surf, ctx) == 0 {
                return Err("eglMakeCurrent failed".to_string());
            }
            eglSwapInterval(dpy, 0);

            let prog_checker = link_program(VS_POS_UV, FS_CHECKER)?;
            let prog_tex = link_program(VS_POS_UV, FS_TEX)?;
            let prog_color = link_program(VS_POS_UV, FS_COLOR)?;

            let mut vbo = 0;
            glGenBuffers(1, &mut vbo);

            let mut hud_tex = 0;
            glGenTextures(1, &mut hud_tex);
            glBindTexture(GL_TEXTURE_2D, hud_tex);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);

            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);

            Ok(Self {
                dpy,
                ctx,
                surf,
                prog_checker,
                prog_tex,
                prog_color,
                vbo,
                u_chk_res: uniform_loc(prog_checker, "u_res"),
                u_chk_a: uniform_loc(prog_checker, "u_col_a"),
                u_chk_b: uniform_loc(prog_checker, "u_col_b"),
                u_chk_sz: uniform_loc(prog_checker, "u_cell"),
                u_tex_sampler: uniform_loc(prog_tex, "u_tex"),
                u_tex_alpha: uniform_loc(prog_tex, "u_alpha"),
                u_col_color: uniform_loc(prog_color, "u_color"),
                tile_textures: HashMap::new(),
                hud_tex,
                hud_buf: Vec::new(),
                hud_w: 0,
                hud_h: 0,
                hud_version: 0,
            })
        }
    }

    fn upload_verts(&self, verts: &[f32], prog: c_uint) {
        unsafe {
            glBindBuffer(GL_ARRAY_BUFFER, self.vbo);
            glBufferData(
                GL_ARRAY_BUFFER,
                (verts.len() * std::mem::size_of::<f32>()) as isize,
                verts.as_ptr() as *const c_void,
                GL_DYNAMIC_DRAW,
            );
            let a_pos = attrib_loc(prog, "a_pos");
            let a_uv = attrib_loc(prog, "a_uv");
            glEnableVertexAttribArray(a_pos);
            glVertexAttribPointer(a_pos, 2, GL_FLOAT, 0, 16, ptr::null());
            if a_uv != u32::MAX {
                glEnableVertexAttribArray(a_uv);
                glVertexAttribPointer(a_uv, 2, GL_FLOAT, 0, 16, 8 as *const c_void);
            }
        }
    }

    fn ensure_tile_tex(&mut self, layer_id: u32, key: TileKey, version: u64, rgba: &[u8]) -> c_uint {
        let entry = self.tile_textures.entry((layer_id, key)).or_insert_with(|| unsafe {
            let mut tex = 0;
            glGenTextures(1, &mut tex);
            glBindTexture(GL_TEXTURE_2D, tex);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            CachedTex { tex, version: 0 }
        });
        if entry.version != version {
            unsafe {
                glBindTexture(GL_TEXTURE_2D, entry.tex);
                glTexImage2D(
                    GL_TEXTURE_2D,
                    0,
                    GL_RGBA as c_int,
                    TILE_SIZE as c_int,
                    TILE_SIZE as c_int,
                    0,
                    GL_RGBA,
                    GL_UNSIGNED_BYTE,
                    rgba.as_ptr() as *const c_void,
                );
            }
            entry.version = version;
        }
        entry.tex
    }

    fn draw_world_lines(&self, pts: &[[f32; 2]], cam: &Camera, win_w: f32, win_h: f32, col: [f32; 4], mode: c_uint) {
        if pts.len() < 2 {
            return;
        }
        let mut verts = Vec::with_capacity(pts.len() * 4);
        for &[wx, wy] in pts {
            let ndc = world_to_ndc(wx, wy, cam, win_w, win_h);
            verts.extend_from_slice(&[ndc[0], ndc[1], 0.0, 0.0]);
        }
        unsafe {
            glUseProgram(self.prog_color);
            glUniform4f(self.u_col_color, col[0], col[1], col[2], col[3]);
            self.upload_verts(&verts, self.prog_color);
            glDrawArrays(mode, 0, pts.len() as c_int);
        }
    }

    pub fn render(&mut self, app: &mut App) {
        app.doc.rebuild_vector_caches();
        let w = app.win_w.max(1);
        let h = app.win_h.max(1);
        let wf = w as f32;
        let hf = h as f32;

        unsafe {
            glViewport(0, 0, w, h);
            glClearColor(0.11, 0.11, 0.09, 1.0);
            glClear(GL_COLOR_BUFFER_BIT);

            // 1. Checkerboard background
            glUseProgram(self.prog_checker);
            glUniform2f(self.u_chk_res, wf, hf);
            glUniform3f(self.u_chk_a, CHECK_A[0], CHECK_A[1], CHECK_A[2]);
            glUniform3f(self.u_chk_b, CHECK_B[0], CHECK_B[1], CHECK_B[2]);
            glUniform1f(self.u_chk_sz, CHECK_SIZE_PX);
            let fs_quad: [f32; 16] = [
                -1.0, -1.0, 0.0, 1.0,
                 1.0, -1.0, 1.0, 1.0,
                -1.0,  1.0, 0.0, 0.0,
                 1.0,  1.0, 1.0, 0.0,
            ];
            self.upload_verts(&fs_quad, self.prog_checker);
            glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);

            // 2. Subtle world origin crosshair
            glLineWidth(1.0);
        }
        self.draw_world_lines(&[[-24.0, 0.0], [24.0, 0.0]], &app.cam, wf, hf, [0.55, 0.58, 0.50, 0.45], GL_LINES);
        self.draw_world_lines(&[[0.0, -24.0], [0.0, 24.0]], &app.cam, wf, hf, [0.55, 0.58, 0.50, 0.45], GL_LINES);

        // 3. Draw all visible layers' sparse tiles
        unsafe {
            glUseProgram(self.prog_tex);
            glActiveTexture(GL_TEXTURE0);
            glUniform1i(self.u_tex_sampler, 0);
        }
        let cam = app.cam;
        for layer in &app.doc.layers {
            if !layer.visible {
                continue;
            }
            let ox = layer.offset[0];
            let oy = layer.offset[1];
            let tiles = match &layer.data {
                LayerData::Raster { tiles } => tiles,
                LayerData::Vector { cache_tiles, .. } => cache_tiles,
            };
            unsafe {
                glUniform1f(self.u_tex_alpha, layer.opacity);
            }
            for (&key, tile) in tiles {
                let tex = self.ensure_tile_tex(layer.id, key, tile.version, &tile.data);
                let x0 = (key.0 * TILE_SIZE_I32) as f32 + ox;
                let y0 = (key.1 * TILE_SIZE_I32) as f32 + oy;
                let x1 = x0 + TILE_SIZE_I32 as f32;
                let y1 = y0 + TILE_SIZE_I32 as f32;

                let p00 = world_to_ndc(x0, y0, &cam, wf, hf);
                let p10 = world_to_ndc(x1, y0, &cam, wf, hf);
                let p01 = world_to_ndc(x0, y1, &cam, wf, hf);
                let p11 = world_to_ndc(x1, y1, &cam, wf, hf);
                let quad: [f32; 16] = [
                    p00[0], p00[1], 0.0, 0.0,
                    p10[0], p10[1], 1.0, 0.0,
                    p01[0], p01[1], 0.0, 1.0,
                    p11[0], p11[1], 1.0, 1.0,
                ];
                unsafe {
                    glBindTexture(GL_TEXTURE_2D, tex);
                    self.upload_verts(&quad, self.prog_tex);
                    glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
                }
            }
        }

        // 4. Optional non-permanent ExportRegion dashed overlay
        if let Some(r) = app.doc.export_region {
            if r.visible {
                let x0 = r.x as f32;
                let y0 = r.y as f32;
                let x1 = (r.x + r.w) as f32;
                let y1 = (r.y + r.h) as f32;
                unsafe { glLineWidth(2.0); }
                self.draw_dashed_edge([x0, y0], [x1, y0], &cam, wf, hf, [0.545, 0.914, 0.992, 0.9]);
                self.draw_dashed_edge([x1, y0], [x1, y1], &cam, wf, hf, [0.545, 0.914, 0.992, 0.9]);
                self.draw_dashed_edge([x1, y1], [x0, y1], &cam, wf, hf, [0.545, 0.914, 0.992, 0.9]);
                self.draw_dashed_edge([x0, y1], [x0, y0], &cam, wf, hf, [0.545, 0.914, 0.992, 0.9]);
            }
        }

        // 5. Live shape drag preview
        if let Some(obj) = &app.shape_preview {
            if obj.points.len() >= 2 {
                let a = obj.points[0];
                let b = obj.points[1];
                let col = [
                    obj.stroke_color[0] as f32 / 255.0,
                    obj.stroke_color[1] as f32 / 255.0,
                    obj.stroke_color[2] as f32 / 255.0,
                    0.9,
                ];
                unsafe { glLineWidth(2.0); }
                match obj.kind {
                    crate::doc::VectorKind::Line | crate::doc::VectorKind::Arrow => {
                        self.draw_world_lines(&[a, b], &cam, wf, hf, col, GL_LINES);
                    }
                    crate::doc::VectorKind::Rect => {
                        let pts = [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]]];
                        self.draw_world_lines(&pts, &cam, wf, hf, col, GL_LINE_LOOP);
                    }
                    crate::doc::VectorKind::Ellipse => {
                        let cx = (a[0] + b[0]) * 0.5;
                        let cy = (a[1] + b[1]) * 0.5;
                        let rx = ((b[0] - a[0]) * 0.5).abs();
                        let ry = ((b[1] - a[1]) * 0.5).abs();
                        let mut pts = Vec::with_capacity(48);
                        for i in 0..48 {
                            let ang = (i as f32 / 48.0) * std::f32::consts::TAU;
                            pts.push([cx + ang.cos() * rx, cy + ang.sin() * ry]);
                        }
                        self.draw_world_lines(&pts, &cam, wf, hf, col, GL_LINE_LOOP);
                    }
                    _ => {}
                }
            }
        }

        // 6. Active VectorPen polyline preview
        if !app.poly_points.is_empty() {
            let mut pts = app.poly_points.clone();
            let cur_w = cam.screen_to_world(app.pointer_screen[0], app.pointer_screen[1], wf, hf);
            pts.push(cur_w);
            unsafe { glLineWidth(2.0); }
            self.draw_world_lines(&pts, &cam, wf, hf, [0.314, 0.980, 0.482, 0.95], GL_LINE_STRIP);
        }

        // 7. Live brush cursor ring
        if app.pointer_inside {
            let r_px = (app.brush_size * 0.5 * cam.zoom).max(3.0);
            let cx = app.pointer_screen[0];
            let cy = app.pointer_screen[1];
            let segs = 28usize;
            let mut verts = Vec::with_capacity(segs * 4);
            for i in 0..segs {
                let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                let ndc = screen_to_ndc(cx + a.cos() * r_px, cy + a.sin() * r_px, wf, hf);
                verts.extend_from_slice(&[ndc[0], ndc[1], 0.0, 0.0]);
            }
            unsafe {
                glLineWidth(1.0);
                glUseProgram(self.prog_color);
                glUniform4f(self.u_col_color, 0.97, 0.97, 0.95, 0.7);
                self.upload_verts(&verts, self.prog_color);
                glDrawArrays(GL_LINE_LOOP, 0, segs as c_int);
            }
        }

        // 8. Minimal Unokai HUD overlay texture (re-rasterized only when dirty)
        if self.hud_w != w || self.hud_h != h || self.hud_version != app.hud_version {
            let need = (w * h * 4) as usize;
            if self.hud_buf.len() != need {
                self.hud_buf.resize(need, 0);
            }
            render_hud(app, &mut self.hud_buf);
            unsafe {
                glBindTexture(GL_TEXTURE_2D, self.hud_tex);
                glTexImage2D(
                    GL_TEXTURE_2D,
                    0,
                    GL_RGBA as c_int,
                    w,
                    h,
                    0,
                    GL_RGBA,
                    GL_UNSIGNED_BYTE,
                    self.hud_buf.as_ptr() as *const c_void,
                );
            }
            self.hud_w = w;
            self.hud_h = h;
            self.hud_version = app.hud_version;
        }
        unsafe {
            glUseProgram(self.prog_tex);
            glActiveTexture(GL_TEXTURE0);
            glUniform1i(self.u_tex_sampler, 0);
            glUniform1f(self.u_tex_alpha, 1.0);
            glBindTexture(GL_TEXTURE_2D, self.hud_tex);
            let fs_quad: [f32; 16] = [
                -1.0, -1.0, 0.0, 1.0,
                 1.0, -1.0, 1.0, 1.0,
                -1.0,  1.0, 0.0, 0.0,
                 1.0,  1.0, 1.0, 0.0,
            ];
            self.upload_verts(&fs_quad, self.prog_tex);
            glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);

            eglSwapBuffers(self.dpy, self.surf);
        }
    }

    fn draw_dashed_edge(&self, a: [f32; 2], b: [f32; 2], cam: &Camera, wf: f32, hf: f32, col: [f32; 4]) {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1.0 {
            return;
        }
        let dash = (10.0 / cam.zoom).max(2.0);
        let step = dash * 1.8;
        let mut t = 0.0;
        let mut verts = Vec::new();
        while t < len {
            let t0 = t / len;
            let t1 = ((t + dash).min(len)) / len;
            let p0 = world_to_ndc(a[0] + dx * t0, a[1] + dy * t0, cam, wf, hf);
            let p1 = world_to_ndc(a[0] + dx * t1, a[1] + dy * t1, cam, wf, hf);
            verts.extend_from_slice(&[p0[0], p0[1], 0.0, 0.0, p1[0], p1[1], 0.0, 0.0]);
            t += step;
        }
        unsafe {
            glUseProgram(self.prog_color);
            glUniform4f(self.u_col_color, col[0], col[1], col[2], col[3]);
            self.upload_verts(&verts, self.prog_color);
            glDrawArrays(GL_LINES, 0, (verts.len() / 4) as c_int);
        }
    }
}

impl Drop for GlRenderer {
    fn drop(&mut self) {
        unsafe {
            for entry in self.tile_textures.values() {
                glDeleteTextures(1, &entry.tex);
            }
            if self.hud_tex != 0 {
                glDeleteTextures(1, &self.hud_tex);
            }
            eglDestroySurface(self.dpy, self.surf);
            eglDestroyContext(self.dpy, self.ctx);
            eglTerminate(self.dpy);
        }
    }
}
