//! Built-in crisp 5x7 ASCII bitmap font & software RGBA drawing primitives for the minimal HUD.

#[inline]
pub fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        ':' => [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
        ';' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b01000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '=' => [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '\\' => [0b10000, 0b01000, 0b01000, 0b00100, 0b00010, 0b00010, 0b00001],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        '<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        '>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '?' => [0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0b00000, 0b00100],
        '*' => [0b00000, 0b10101, 0b01110, 0b11111, 0b01110, 0b10101, 0b00000],
        '#' => [0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000],
        '~' => [0b00000, 0b00000, 0b01001, 0b10110, 0b00000, 0b00000, 0b00000],
        '°' => [0b00110, 0b01001, 0b00110, 0b00000, 0b00000, 0b00000, 0b00000],
        '^' => [0b00100, 0b01010, 0b10001, 0b00000, 0b00000, 0b00000, 0b00000],
        '&' => [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101],
        ' ' => [0; 7],
        _ => [0b00000, 0b01110, 0b01010, 0b01010, 0b01010, 0b01110, 0b00000],
    }
}

pub struct Surface<'a> {
    pub w: i32,
    pub h: i32,
    pub pixels: &'a mut [u8],
}

impl<'a> Surface<'a> {
    #[inline]
    pub fn blend_px(&mut self, x: i32, y: i32, col: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || col[3] == 0 {
            return;
        }
        let idx = ((y * self.w + x) * 4) as usize;
        let sa = col[3] as u32;
        if sa == 255 {
            self.pixels[idx..idx + 4].copy_from_slice(&col);
            return;
        }
        let da = self.pixels[idx + 3] as u32;
        if da == 0 {
            self.pixels[idx..idx + 4].copy_from_slice(&col);
            return;
        }
        let inv_sa = 255 - sa;
        let out_a = sa + (da * inv_sa + 127) / 255;
        if out_a == 0 {
            self.pixels[idx..idx + 4].copy_from_slice(&[0, 0, 0, 0]);
            return;
        }
        let da_scaled = (da * inv_sa + 127) / 255;
        for c in 0..3 {
            let sc = col[c] as u32;
            let dc = self.pixels[idx + c] as u32;
            let oc = (sc * sa + dc * da_scaled + out_a / 2) / out_a;
            self.pixels[idx + c] = oc.min(255) as u8;
        }
        self.pixels[idx + 3] = out_a.min(255) as u8;
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, col: [u8; 4]) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.w);
        let y1 = (y + h).min(self.h);
        if x0 >= x1 || y0 >= y1 || col[3] == 0 {
            return;
        }
        if col[3] == 255 {
            let span = (x1 - x0) as usize;
            for py in y0..y1 {
                let row = ((py * self.w + x0) * 4) as usize;
                for px in 0..span {
                    let i = row + px * 4;
                    self.pixels[i..i + 4].copy_from_slice(&col);
                }
            }
        } else {
            let sa = col[3] as u32;
            let inv_sa = 255 - sa;
            for py in y0..y1 {
                let row = ((py * self.w + x0) * 4) as usize;
                for px in 0..(x1 - x0) as usize {
                    let i = row + px * 4;
                    let da = self.pixels[i + 3] as u32;
                    if da == 0 {
                        self.pixels[i..i + 4].copy_from_slice(&col);
                    } else {
                        let da_scaled = (da * inv_sa + 127) / 255;
                        let out_a = sa + da_scaled;
                        for c in 0..3 {
                            let oc = (col[c] as u32 * sa + self.pixels[i + c] as u32 * da_scaled + out_a / 2) / out_a;
                            self.pixels[i + c] = oc.min(255) as u8;
                        }
                        self.pixels[i + 3] = out_a.min(255) as u8;
                    }
                }
            }
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, col: [u8; 4]) {
        let rad = r.max(0.5);
        let pad = rad.ceil() as i32 + 1;
        let x0 = (cx.floor() as i32 - pad).max(0);
        let y0 = (cy.floor() as i32 - pad).max(0);
        let x1 = (cx.ceil() as i32 + pad).min(self.w - 1);
        let y1 = (cy.ceil() as i32 + pad).min(self.h - 1);
        for py in y0..=y1 {
            for px in x0..=x1 {
                let dx = px as f32 + 0.5 - cx;
                let dy = py as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                if d <= rad + 0.5 {
                    let cov = if d <= rad - 0.5 { 1.0 } else { (rad + 0.5 - d).clamp(0.0, 1.0) };
                    let a = (col[3] as f32 * cov + 0.5).clamp(0.0, 255.0) as u8;
                    if a > 0 {
                        self.blend_px(px, py, [col[0], col[1], col[2], a]);
                    }
                }
            }
        }
    }

    pub fn stroke_rect(&mut self, x: i32, y: i32, w: i32, h: i32, col: [u8; 4]) {
        if w <= 0 || h <= 0 {
            return;
        }
        self.fill_rect(x, y, w, 1, col);
        self.fill_rect(x, y + h - 1, w, 1, col);
        self.fill_rect(x, y, 1, h, col);
        self.fill_rect(x + w - 1, y, 1, h, col);
    }

    pub fn draw_text(&mut self, text: &str, x: i32, y: i32, scale: i32, col: [u8; 4]) {
        let mut cx = x;
        let s = scale.max(1);
        for ch in text.chars() {
            let bits = glyph_5x7(ch);
            for (row, &mask) in bits.iter().enumerate() {
                for col_i in 0..5 {
                    if (mask & (1 << (4 - col_i))) != 0 {
                        self.fill_rect(cx + col_i * s, y + row as i32 * s, s, s, col);
                    }
                }
            }
            cx += 6 * s;
        }
    }

    pub fn draw_text_clipped(&mut self, text: &str, x: i32, y: i32, max_w: i32, scale: i32, col: [u8; 4]) {
        let s = scale.max(1);
        let char_w = 6 * s;
        if max_w < char_w {
            return;
        }
        let max_chars = ((max_w + s) / char_w).max(0) as usize;
        let count = text.chars().count();
        if count <= max_chars {
            self.draw_text(text, x, y, s, col);
        } else {
            let slice: String = text.chars().take(max_chars).collect();
            self.draw_text(&slice, x, y, s, col);
        }
    }

    pub fn text_width(text: &str, scale: i32) -> i32 {
        let n = text.chars().count() as i32;
        if n == 0 {
            0
        } else {
            (n * 6 - 1) * scale.max(1)
        }
    }
}
