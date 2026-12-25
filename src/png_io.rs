//! Minimal zlib-backed PNG reader/writer (`src/png_io.rs`).
//! Links directly against system `libz.so` — zero extra Rust crates required.

use std::fs;
use std::io;
use std::path::Path;

#[link(name = "z")]
extern "C" {
    fn compress2(
        dest: *mut u8,
        dest_len: *mut libc::c_ulong,
        source: *const u8,
        source_len: libc::c_ulong,
        level: libc::c_int,
    ) -> libc::c_int;
    fn compressBound(source_len: libc::c_ulong) -> libc::c_ulong;
    fn uncompress(
        dest: *mut u8,
        dest_len: *mut libc::c_ulong,
        source: *const u8,
        source_len: libc::c_ulong,
    ) -> libc::c_int;
}

const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

pub fn zlib_compress(data: &[u8], level: i32) -> io::Result<Vec<u8>> {
    unsafe {
        let bound = compressBound(data.len() as libc::c_ulong) as usize;
        let mut out = vec![0u8; bound];
        let mut out_len = bound as libc::c_ulong;
        let rc = compress2(
            out.as_mut_ptr(),
            &mut out_len,
            data.as_ptr(),
            data.len() as libc::c_ulong,
            level,
        );
        if rc != 0 {
            return Err(io::Error::new(io::ErrorKind::Other, format!("zlib compress failed: {rc}")));
        }
        out.truncate(out_len as usize);
        Ok(out)
    }
}

pub fn zlib_decompress(data: &[u8], expected_len: usize) -> io::Result<Vec<u8>> {
    let mut cap = expected_len.max(64);
    for _ in 0..8 {
        let mut out = vec![0u8; cap];
        let mut out_len = cap as libc::c_ulong;
        let rc = unsafe {
            uncompress(
                out.as_mut_ptr(),
                &mut out_len,
                data.as_ptr(),
                data.len() as libc::c_ulong,
            )
        };
        if rc == 0 {
            out.truncate(out_len as usize);
            return Ok(out);
        }
        if rc == -5 {
            // Z_BUF_ERROR
            cap = cap.saturating_mul(2);
            continue;
        }
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("zlib uncompress failed: {rc}")));
    }
    Err(io::Error::new(io::ErrorKind::InvalidData, "zlib output exceeded retry limit"))
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn write_chunk(out: &mut Vec<u8>, ctype: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(ctype);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

pub fn encode_png_rgba(w: u32, h: u32, rgba: &[u8]) -> io::Result<Vec<u8>> {
    let expected = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "PNG dimensions overflow"))?;
    if rgba.len() != expected {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "RGBA buffer size mismatch"));
    }

    let stride = w as usize * 4;
    let mut raw = Vec::with_capacity((stride + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0); // filter type None
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }
    let idat = zlib_compress(&raw, 6)?;

    let mut out = Vec::with_capacity(idat.len() + 64);
    out.extend_from_slice(PNG_SIG);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_chunk(&mut out, b"IHDR", &ihdr);
    write_chunk(&mut out, b"IDAT", &idat);
    write_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let tmp_name = format!(
        ".{}.tmp.{}",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("traw"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);
    fs::write(&tmp_path, bytes)?;
    fs::rename(&tmp_path, path)
}

pub fn write_png_rgba(path: &Path, w: u32, h: u32, rgba: &[u8]) -> io::Result<()> {
    let bytes = encode_png_rgba(w, h, rgba)?;
    write_atomic(path, &bytes)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let ai = a as i32;
    let bi = b as i32;
    let ci = c as i32;
    let p = ai + bi - ci;
    let pa = (p - ai).abs();
    let pb = (p - bi).abs();
    let pc = (p - ci).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

pub fn decode_png_rgba(bytes: &[u8]) -> io::Result<(u32, u32, Vec<u8>)> {
    if bytes.len() < 8 || &bytes[0..8] != PNG_SIG {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a PNG file"));
    }
    let mut pos = 8;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut idat = Vec::new();
    let mut plte: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();

    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        let ctype = &bytes[pos + 4..pos + 8];
        pos += 8;
        if pos + len + 4 > bytes.len() {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated PNG chunk"));
        }
        let data = &bytes[pos..pos + len];
        pos += len + 4; // skip CRC

        match ctype {
            b"IHDR" => {
                if data.len() < 13 {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "bad IHDR"));
                }
                width = u32::from_be_bytes(data[0..4].try_into().unwrap());
                height = u32::from_be_bytes(data[4..8].try_into().unwrap());
                bit_depth = data[8];
                color_type = data[9];
                interlace = data[12];
            }
            b"PLTE" => {
                for chunk in data.chunks_exact(3) {
                    plte.push([chunk[0], chunk[1], chunk[2]]);
                }
            }
            b"tRNS" => {
                trns = data.to_vec();
            }
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
    }

    if width == 0 || height == 0 || bit_depth != 8 || interlace != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported PNG format ({width}x{height}, depth={bit_depth}, interlace={interlace})"),
        ));
    }

    let bpp: usize = match color_type {
        0 => 1, // Gray
        2 => 3, // RGB
        3 => 1, // Indexed
        4 => 2, // GrayA
        6 => 4, // RGBA
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "unsupported PNG color type")),
    };

    let row_bytes = width as usize * bpp;
    let raw_len = (row_bytes + 1) * height as usize;
    let raw = zlib_decompress(&idat, raw_len)?;
    if raw.len() < raw_len {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "short decompressed PNG"));
    }

    let mut decoded = vec![0u8; row_bytes * height as usize];
    for y in 0..height as usize {
        let filter = raw[y * (row_bytes + 1)];
        let src = &raw[y * (row_bytes + 1) + 1..y * (row_bytes + 1) + 1 + row_bytes];
        let dst_start = y * row_bytes;
        for x in 0..row_bytes {
            let left = if x >= bpp { decoded[dst_start + x - bpp] } else { 0 };
            let up = if y > 0 { decoded[dst_start - row_bytes + x] } else { 0 };
            let ul = if y > 0 && x >= bpp {
                decoded[dst_start - row_bytes + x - bpp]
            } else {
                0
            };
            let v = match filter {
                0 => src[x],
                1 => src[x].wrapping_add(left),
                2 => src[x].wrapping_add(up),
                3 => src[x].wrapping_add(((left as u16 + up as u16) / 2) as u8),
                4 => src[x].wrapping_add(paeth(left, up, ul)),
                _ => src[x],
            };
            decoded[dst_start + x] = v;
        }
    }

    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    match color_type {
        6 => rgba.copy_from_slice(&decoded),
        2 => {
            for i in 0..(width as usize * height as usize) {
                rgba[i * 4] = decoded[i * 3];
                rgba[i * 4 + 1] = decoded[i * 3 + 1];
                rgba[i * 4 + 2] = decoded[i * 3 + 2];
                rgba[i * 4 + 3] = 255;
            }
        }
        0 => {
            for i in 0..(width as usize * height as usize) {
                let g = decoded[i];
                rgba[i * 4] = g;
                rgba[i * 4 + 1] = g;
                rgba[i * 4 + 2] = g;
                rgba[i * 4 + 3] = 255;
            }
        }
        4 => {
            for i in 0..(width as usize * height as usize) {
                let g = decoded[i * 2];
                rgba[i * 4] = g;
                rgba[i * 4 + 1] = g;
                rgba[i * 4 + 2] = g;
                rgba[i * 4 + 3] = decoded[i * 2 + 1];
            }
        }
        3 => {
            for i in 0..(width as usize * height as usize) {
                let idx = decoded[i] as usize;
                let rgb = plte.get(idx).copied().unwrap_or([0, 0, 0]);
                let a = trns.get(idx).copied().unwrap_or(255);
                rgba[i * 4] = rgb[0];
                rgba[i * 4 + 1] = rgb[1];
                rgba[i * 4 + 2] = rgb[2];
                rgba[i * 4 + 3] = a;
            }
        }
        _ => unreachable!(),
    }
    Ok((width, height, rgba))
}

pub fn read_png_rgba(path: &Path) -> io::Result<(u32, u32, Vec<u8>)> {
    let bytes = fs::read(path)?;
    decode_png_rgba(&bytes)
}
