//! Compiled-in configuration & Unokai theme (`src/config.rs`).
//! Zero runtime config parsing, in the spirit of `twm` and `tim`.

pub const TILE_SIZE: usize = 256;
pub const TILE_SIZE_I32: i32 = TILE_SIZE as i32;
pub const TILE_BYTES: usize = TILE_SIZE * TILE_SIZE * 4;

pub const DEFAULT_WIN_W: i32 = 1280;
pub const DEFAULT_WIN_H: i32 = 800;

// UI layout dimensions (logical pixels)
pub const TOOL_RAIL_W: i32 = 54;
pub const RIGHT_PANEL_W: i32 = 256;
pub const STATUS_BAR_H: i32 = 26;

// Unokai-inspired palette (RGBA)
#[allow(dead_code)]
pub const COL_BG: [u8; 4] = [0x1c, 0x1d, 0x18, 0xf2];
pub const COL_PANEL: [u8; 4] = [0x22, 0x24, 0x1d, 0xee];
pub const COL_PANEL_ALT: [u8; 4] = [0x2c, 0x2e, 0x25, 0xff];
pub const COL_PANEL_HOVER: [u8; 4] = [0x38, 0x3b, 0x2f, 0xff];
pub const COL_BORDER: [u8; 4] = [0x45, 0x47, 0x3b, 0xff];
pub const COL_TEXT: [u8; 4] = [0xf8, 0xf8, 0xf2, 0xff];
pub const COL_MUTED: [u8; 4] = [0x92, 0x94, 0x84, 0xff];
pub const COL_ACCENT: [u8; 4] = [0x8b, 0xe9, 0xfd, 0xff]; // cyan
pub const COL_ACCENT_2: [u8; 4] = [0x50, 0xfa, 0x7b, 0xff]; // green
pub const COL_WARN: [u8; 4] = [0xff, 0xb8, 0x6c, 0xff]; // orange
#[allow(dead_code)]
pub const COL_PINK: [u8; 4] = [0xff, 0x79, 0xc6, 0xff]; // pink
pub const COL_DANGER: [u8; 4] = [0xff, 0x55, 0x55, 0xff]; // red
pub const COL_ACTIVE_BG: [u8; 4] = [0x33, 0x3c, 0x3e, 0xff];
pub const COL_TRACK: [u8; 4] = [0x18, 0x1a, 0x15, 0xff];

// Quick swatch palette (includes the 4 twm scratch-board colors first)
pub const QUICK_PALETTE: [[u8; 4]; 12] = [
    [0xf8, 0xf8, 0xf2, 0xff], // cream
    [0x8b, 0xe9, 0xfd, 0xff], // cyan
    [0x50, 0xfa, 0x7b, 0xff], // green
    [0xff, 0x79, 0xc6, 0xff], // pink
    [0xff, 0xb8, 0x6c, 0xff], // orange
    [0xf1, 0xfa, 0x8c, 0xff], // yellow
    [0xbd, 0x93, 0xf9, 0xff], // purple
    [0xff, 0x55, 0x55, 0xff], // red
    [0x1e, 0x1f, 0x1c, 0xff], // ink dark
    [0x49, 0x48, 0x3e, 0xff], // slate
    [0x92, 0x94, 0x84, 0xff], // muted
    [0x00, 0x00, 0x00, 0xff], // black
];

pub const DEFAULT_BRUSH_SIZE: f32 = 6.0;
pub const MIN_BRUSH_SIZE: f32 = 1.0;
pub const MAX_BRUSH_SIZE: f32 = 240.0;
pub const DEFAULT_UNDO_LIMIT: usize = 64;
pub const DEFAULT_FILL_TOLERANCE: u8 = 24;

// Camera limits
pub const MIN_ZOOM: f32 = 0.05;
pub const MAX_ZOOM: f32 = 32.0;

// Checkerboard colors (float RGB for GPU shader)
pub const CHECK_A: [f32; 3] = [0.165, 0.173, 0.145];
pub const CHECK_B: [f32; 3] = [0.215, 0.224, 0.188];
pub const CHECK_SIZE_PX: f32 = 16.0;

// `.traw` binary format header
pub const TRAW_MAGIC: &[u8; 4] = b"TRAW";
pub const TRAW_VERSION: u16 = 1;
