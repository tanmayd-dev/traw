//! Direct EGL + OpenGL ES 2.0 GPU renderer (`src/gl.rs`).
//! Links directly to system `libEGL.so` and `libGLESv2.so` — fast compile, tiny binary, real GPU rendering.

use crate::app::{App, Camera};
use crate::config::{CHECK_A, CHECK_B, CHECK_SIZE_PX, TILE_SIZE, TILE_SIZE_I32};
use crate::doc::{LayerData, TileKey, VectorKind};
use crate::tools::Tool;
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
const GL_TRIANGLE_FAN: c_uint = 0x0006;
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
    fn glTexSubImage2D(
        target: c_uint,
        level: c_int,
        xoffset: c_int,
        yoffset: c_int,
        width: c_int,
        height: c_int,
        format: c_uint,
        ty: c_uint,
        pixels: *const c_void,
    );
}

struct CachedTex {
    tex: c_uint,
    version: u64,
    allocated: bool,
    last_frame: u64,
}

#[derive(Clone, Copy)]
struct ProgAttribs {
    pos: c_int,
    uv: c_int,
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

    // Cached attribute locations
    att_checker: ProgAttribs,
    att_tex: ProgAttribs,
    att_color: ProgAttribs,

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
    frame_idx: u64,
    last_doc_version: u64,

    hud_tex: c_uint,
    hud_buf: Vec<u8>,
    hud_w: i32,
    hud_h: i32,
    hud_version: u64,

    scratch_verts: Vec<f32>,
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

fn prog_attribs(prog: c_uint) -> ProgAttribs {
    let pos_c = CString::new("a_pos").unwrap();
    let uv_c = CString::new("a_uv").unwrap();
    unsafe {
        ProgAttribs {
            pos: glGetAttribLocation(prog, pos_c.as_ptr()),
            uv: glGetAttribLocation(prog, uv_c.as_ptr()),
        }
    }
}

#[inline]
fn world_to_ndc(wx: f32, wy: f32, cam: &Camera, win_w: f32, win_h: f32, sin_r: f32, cos_r: f32) -> [f32; 2] {
    let dx = wx - cam.cx;
    let dy = wy - cam.cy;
    let sx = (dx * cos_r - dy * sin_r) * cam.zoom + win_w * 0.5;
    let sy = (dx * sin_r + dy * cos_r) * cam.zoom + win_h * 0.5;
    [(sx / win_w) * 2.0 - 1.0, 1.0 - (sy / win_h) * 2.0]
}

#[inline]
fn screen_to_ndc(sx: f32, sy: f32, win_w: f32, win_h: f32) -> [f32; 2] {
    [(sx / win_w) * 2.0 - 1.0, 1.0 - (sy / win_h) * 2.0]
}

#[inline]
fn quad_visible_ndc(p00: [f32; 2], p10: [f32; 2], p01: [f32; 2], p11: [f32; 2]) -> bool {
    let min_x = p00[0].min(p10[0]).min(p01[0]).min(p11[0]);
    let max_x = p00[0].max(p10[0]).max(p01[0]).max(p11[0]);
    let min_y = p00[1].min(p10[1]).min(p01[1]).min(p11[1]);
    let max_y = p00[1].max(p10[1]).max(p01[1]).max(p11[1]);
    max_x >= -1.0 && min_x <= 1.0 && max_y >= -1.0 && min_y <= 1.0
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
                att_checker: prog_attribs(prog_checker),
                att_tex: prog_attribs(prog_tex),
                att_color: prog_attribs(prog_color),
                u_chk_res: uniform_loc(prog_checker, "u_res"),
                u_chk_a: uniform_loc(prog_checker, "u_col_a"),
                u_chk_b: uniform_loc(prog_checker, "u_col_b"),
                u_chk_sz: uniform_loc(prog_checker, "u_cell"),
                u_tex_sampler: uniform_loc(prog_tex, "u_tex"),
                u_tex_alpha: uniform_loc(prog_tex, "u_alpha"),
                u_col_color: uniform_loc(prog_color, "u_color"),
                tile_textures: HashMap::new(),
                frame_idx: 0,
                last_doc_version: 0,
                hud_tex,
                hud_buf: Vec::new(),
                hud_w: 0,
                hud_h: 0,
                hud_version: 0,
                scratch_verts: Vec::with_capacity(256),
            })
        }
    }

    #[inline]
    fn upload_verts(&self, verts: &[f32], att: ProgAttribs) {
        unsafe {
            glBindBuffer(GL_ARRAY_BUFFER, self.vbo);
            glBufferData(
                GL_ARRAY_BUFFER,
                (verts.len() * std::mem::size_of::<f32>()) as isize,
                verts.as_ptr() as *const c_void,
                GL_DYNAMIC_DRAW,
            );
            if att.pos >= 0 {
                glEnableVertexAttribArray(att.pos as c_uint);
                glVertexAttribPointer(att.pos as c_uint, 2, GL_FLOAT, 0, 16, ptr::null());
            }
            if att.uv >= 0 {
                glEnableVertexAttribArray(att.uv as c_uint);
                glVertexAttribPointer(att.uv as c_uint, 2, GL_FLOAT, 0, 16, 8 as *const c_void);
            }
        }
    }

    fn ensure_tile_tex(&mut self, layer_id: u32, key: TileKey, version: u64, rgba: &[u8]) -> c_uint {
        let frame = self.frame_idx;
        let entry = self.tile_textures.entry((layer_id, key)).or_insert_with(|| unsafe {
            let mut tex = 0;
            glGenTextures(1, &mut tex);
            glBindTexture(GL_TEXTURE_2D, tex);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            CachedTex {
                tex,
                version: 0,
                allocated: false,
                last_frame: frame,
            }
        });
        entry.last_frame = frame;
        if entry.version != version {
            unsafe {
                glBindTexture(GL_TEXTURE_2D, entry.tex);
                if entry.allocated {
                    glTexSubImage2D(
                        GL_TEXTURE_2D,
                        0,
                        0,
                        0,
                        TILE_SIZE as c_int,
                        TILE_SIZE as c_int,
                        GL_RGBA,
                        GL_UNSIGNED_BYTE,
                        rgba.as_ptr() as *const c_void,
                    );
                } else {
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
                    entry.allocated = true;
                }
            }
            entry.version = version;
        }
        entry.tex
    }

    fn prune_stale_textures(&mut self, app: &App) {
        if self.last_doc_version == app.doc.version {
            return;
        }
        self.last_doc_version = app.doc.version;
        let layers = &app.doc.layers;
        self.tile_textures.retain(|&(layer_id, key), entry| {
            let keep = layers.iter().any(|l| {
                if l.id != layer_id {
                    return false;
                }
                match &l.data {
                    LayerData::Raster { tiles } => tiles.contains_key(&key),
                    LayerData::Vector { cache_tiles, .. } => cache_tiles.contains_key(&key),
                }
            });
            if !keep {
                unsafe {
                    glDeleteTextures(1, &entry.tex);
                }
            }
            keep
        });
    }

    fn draw_world_poly(
        &mut self,
        pts: &[[f32; 2]],
        cam: &Camera,
        win_w: f32,
        win_h: f32,
        sin_r: f32,
        cos_r: f32,
        col: [f32; 4],
        mode: c_uint,
    ) {
        if pts.len() < 2 {
            return;
        }
        self.scratch_verts.clear();
        for &[wx, wy] in pts {
            let ndc = world_to_ndc(wx, wy, cam, win_w, win_h, sin_r, cos_r);
            self.scratch_verts.extend_from_slice(&[ndc[0], ndc[1], 0.0, 0.0]);
        }
        unsafe {
            glUseProgram(self.prog_color);
            glUniform4f(self.u_col_color, col[0], col[1], col[2], col[3]);
            self.upload_verts(&self.scratch_verts, self.att_color);
            glDrawArrays(mode, 0, pts.len() as c_int);
        }
    }

    fn draw_screen_lines(&self, verts: &[f32], col: [f32; 4], mode: c_uint) {
        if verts.is_empty() {
            return;
        }
        unsafe {
            glUseProgram(self.prog_color);
            glUniform4f(self.u_col_color, col[0], col[1], col[2], col[3]);
            self.upload_verts(verts, self.att_color);
            glDrawArrays(mode, 0, (verts.len() / 4) as c_int);
        }
    }

    pub fn render(&mut self, app: &mut App) {
        self.frame_idx = self.frame_idx.wrapping_add(1);
        app.doc.rebuild_vector_caches();
        self.prune_stale_textures(app);

        let w = app.win_w.max(1);
        let h = app.win_h.max(1);
        let wf = w as f32;
        let hf = h as f32;
        let cam = app.cam;
        let (sin_r, cos_r) = cam.rotation.sin_cos();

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
            self.upload_verts(&fs_quad, self.att_checker);
            glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);

            // 2. Subtle world origin crosshair
            glLineWidth(1.0);
        }
        self.draw_world_poly(&[[-24.0, 0.0], [24.0, 0.0]], &cam, wf, hf, sin_r, cos_r, [0.55, 0.58, 0.50, 0.45], GL_LINES);
        self.draw_world_poly(&[[0.0, -24.0], [0.0, 24.0]], &cam, wf, hf, sin_r, cos_r, [0.55, 0.58, 0.50, 0.45], GL_LINES);

        // 3. Draw all visible layers' visible sparse tiles (with frustum culling)
        unsafe {
            glUseProgram(self.prog_tex);
            glActiveTexture(GL_TEXTURE0);
            glUniform1i(self.u_tex_sampler, 0);
        }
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
                let x0 = (key.0 * TILE_SIZE_I32) as f32 + ox;
                let y0 = (key.1 * TILE_SIZE_I32) as f32 + oy;
                let x1 = x0 + TILE_SIZE_I32 as f32;
                let y1 = y0 + TILE_SIZE_I32 as f32;

                let p00 = world_to_ndc(x0, y0, &cam, wf, hf, sin_r, cos_r);
                let p10 = world_to_ndc(x1, y0, &cam, wf, hf, sin_r, cos_r);
                let p01 = world_to_ndc(x0, y1, &cam, wf, hf, sin_r, cos_r);
                let p11 = world_to_ndc(x1, y1, &cam, wf, hf, sin_r, cos_r);
                if !quad_visible_ndc(p00, p10, p01, p11) {
                    continue;
                }

                let tex = self.ensure_tile_tex(layer.id, key, tile.version, &tile.data);
                let quad: [f32; 16] = [
                    p00[0], p00[1], 0.0, 0.0,
                    p10[0], p10[1], 1.0, 0.0,
                    p01[0], p01[1], 0.0, 1.0,
                    p11[0], p11[1], 1.0, 1.0,
                ];
                unsafe {
                    glBindTexture(GL_TEXTURE_2D, tex);
                    self.upload_verts(&quad, self.att_tex);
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
                self.draw_dashed_edge([x0, y0], [x1, y0], &cam, wf, hf, sin_r, cos_r, [0.545, 0.914, 0.992, 0.9]);
                self.draw_dashed_edge([x1, y0], [x1, y1], &cam, wf, hf, sin_r, cos_r, [0.545, 0.914, 0.992, 0.9]);
                self.draw_dashed_edge([x1, y1], [x0, y1], &cam, wf, hf, sin_r, cos_r, [0.545, 0.914, 0.992, 0.9]);
                self.draw_dashed_edge([x0, y1], [x0, y0], &cam, wf, hf, sin_r, cos_r, [0.545, 0.914, 0.992, 0.9]);
            }
        }

        // 5. Live shape drag preview (with arrowhead & fill)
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
                let fill_col = [col[0], col[1], col[2], 0.28];
                unsafe { glLineWidth(2.0); }
                match obj.kind {
                    VectorKind::Line => {
                        self.draw_world_poly(&[a, b], &cam, wf, hf, sin_r, cos_r, col, GL_LINES);
                    }
                    VectorKind::Arrow => {
                        self.draw_world_poly(&[a, b], &cam, wf, hf, sin_r, cos_r, col, GL_LINES);
                        let ang = (b[1] - a[1]).atan2(b[0] - a[0]);
                        let head = (obj.stroke_width * 3.5).max(12.0);
                        for sign in [-1.0_f32, 1.0_f32] {
                            let ha = ang + std::f32::consts::PI + sign * 0.52;
                            let hpt = [b[0] + ha.cos() * head, b[1] + ha.sin() * head];
                            self.draw_world_poly(&[b, hpt], &cam, wf, hf, sin_r, cos_r, col, GL_LINES);
                        }
                    }
                    VectorKind::Rect => {
                        let pts = [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]]];
                        if obj.fill_color.is_some() {
                            self.draw_world_poly(&pts, &cam, wf, hf, sin_r, cos_r, fill_col, GL_TRIANGLE_FAN);
                        }
                        self.draw_world_poly(&pts, &cam, wf, hf, sin_r, cos_r, col, GL_LINE_LOOP);
                    }
                    VectorKind::Ellipse => {
                        let cx = (a[0] + b[0]) * 0.5;
                        let cy = (a[1] + b[1]) * 0.5;
                        let rx = ((b[0] - a[0]) * 0.5).abs();
                        let ry = ((b[1] - a[1]) * 0.5).abs();
                        let mut pts = Vec::with_capacity(48);
                        for i in 0..48 {
                            let ang = (i as f32 / 48.0) * std::f32::consts::TAU;
                            pts.push([cx + ang.cos() * rx, cy + ang.sin() * ry]);
                        }
                        if obj.fill_color.is_some() {
                            self.draw_world_poly(&pts, &cam, wf, hf, sin_r, cos_r, fill_col, GL_TRIANGLE_FAN);
                        }
                        self.draw_world_poly(&pts, &cam, wf, hf, sin_r, cos_r, col, GL_LINE_LOOP);
                    }
                    VectorKind::Polyline => {}
                }
            }
        }

        // 6. Active VectorPen polyline preview + vertex markers
        if !app.poly_points.is_empty() {
            let mut pts = app.poly_points.clone();
            let cur_w = cam.screen_to_world(app.pointer_screen[0], app.pointer_screen[1], wf, hf);
            pts.push(cur_w);
            unsafe { glLineWidth(2.0); }
            self.draw_world_poly(&pts, &cam, wf, hf, sin_r, cos_r, [0.314, 0.980, 0.482, 0.95], GL_LINE_STRIP);

            // Draw small square markers on placed vertices
            let half = (4.0 / cam.zoom).max(1.5);
            for (i, &pt) in app.poly_points.iter().enumerate() {
                let mc = if i == 0 {
                    [0.545, 0.914, 0.992, 0.95] // cyan start vertex
                } else {
                    [0.97, 0.97, 0.95, 0.9]
                };
                let sq = [
                    [pt[0] - half, pt[1] - half],
                    [pt[0] + half, pt[1] - half],
                    [pt[0] + half, pt[1] + half],
                    [pt[0] - half, pt[1] + half],
                ];
                self.draw_world_poly(&sq, &cam, wf, hf, sin_r, cos_r, mc, GL_LINE_LOOP);
            }
        }

        // 7. Context-aware canvas cursor (hidden when hovering UI panels or export modal)
        if app.pointer_inside && !app.show_export_modal && !app.pointer_over_ui() {
            let cx = app.pointer_screen[0];
            let cy = app.pointer_screen[1];
            let eff_tool = if app.tablet.is_eraser_tip { Tool::Eraser } else { app.tool };
            match eff_tool {
                Tool::Brush | Tool::Eraser => {
                    let r_px = (app.brush_size * 0.5 * cam.zoom).max(3.0);
                    let segs = ((r_px * 1.2).clamp(24.0, 64.0)) as usize;
                    self.scratch_verts.clear();
                    for i in 0..segs {
                        let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                        let ndc = screen_to_ndc(cx + a.cos() * r_px, cy + a.sin() * r_px, wf, hf);
                        self.scratch_verts.extend_from_slice(&[ndc[0], ndc[1], 0.0, 0.0]);
                    }
                    let col = if eff_tool == Tool::Eraser {
                        [1.0, 0.55, 0.55, 0.8]
                    } else {
                        [0.97, 0.97, 0.95, 0.75]
                    };
                    unsafe {
                        glLineWidth(1.0);
                        glUseProgram(self.prog_color);
                        glUniform4f(self.u_col_color, col[0], col[1], col[2], col[3]);
                        self.upload_verts(&self.scratch_verts, self.att_color);
                        glDrawArrays(GL_LINE_LOOP, 0, segs as c_int);
                    }
                }
                _ => {
                    // Minimal crosshair for Fill, Shape, VectorPen, Eyedropper, Move, Hand
                    let arm = 8.0;
                    let p0 = screen_to_ndc(cx - arm, cy, wf, hf);
                    let p1 = screen_to_ndc(cx + arm, cy, wf, hf);
                    let p2 = screen_to_ndc(cx, cy - arm, wf, hf);
                    let p3 = screen_to_ndc(cx, cy + arm, wf, hf);
                    let verts = [
                        p0[0], p0[1], 0.0, 0.0,
                        p1[0], p1[1], 0.0, 0.0,
                        p2[0], p2[1], 0.0, 0.0,
                        p3[0], p3[1], 0.0, 0.0,
                    ];
                    unsafe { glLineWidth(1.0); }
                    self.draw_screen_lines(&verts, [0.97, 0.97, 0.95, 0.8], GL_LINES);
                }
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
                if self.hud_w == w && self.hud_h == h {
                    glTexSubImage2D(
                        GL_TEXTURE_2D,
                        0,
                        0,
                        0,
                        w,
                        h,
                        GL_RGBA,
                        GL_UNSIGNED_BYTE,
                        self.hud_buf.as_ptr() as *const c_void,
                    );
                } else {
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
            self.upload_verts(&fs_quad, self.att_tex);
            glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);

            eglSwapBuffers(self.dpy, self.surf);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_dashed_edge(
        &mut self,
        a: [f32; 2],
        b: [f32; 2],
        cam: &Camera,
        wf: f32,
        hf: f32,
        sin_r: f32,
        cos_r: f32,
        col: [f32; 4],
    ) {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1.0 {
            return;
        }
        let dash = (10.0 / cam.zoom).max(2.0);
        let step = dash * 1.8;
        let mut t = 0.0;
        self.scratch_verts.clear();
        while t < len {
            let t0 = t / len;
            let t1 = (t + dash).min(len) / len;
            let p0 = world_to_ndc(a[0] + dx * t0, a[1] + dy * t0, cam, wf, hf, sin_r, cos_r);
            let p1 = world_to_ndc(a[0] + dx * t1, a[1] + dy * t1, cam, wf, hf, sin_r, cos_r);
            self.scratch_verts
                .extend_from_slice(&[p0[0], p0[1], 0.0, 0.0, p1[0], p1[1], 0.0, 0.0]);
            t += step;
        }
        if !self.scratch_verts.is_empty() {
            unsafe {
                glUseProgram(self.prog_color);
                glUniform4f(self.u_col_color, col[0], col[1], col[2], col[3]);
                self.upload_verts(&self.scratch_verts, self.att_color);
                glDrawArrays(GL_LINES, 0, (self.scratch_verts.len() / 4) as c_int);
            }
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
