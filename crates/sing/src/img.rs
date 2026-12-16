//! Decodificação de capas (PNG) já reduzidas para o tamanho de exibição. RGB565 economiza metade.
pub fn decode_png(data: &[u8], maxw: i32, maxh: i32, rgb565: bool) -> Option<(Vec<u8>, i32, i32)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(data));
    dec.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0u8; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    let (sw, sh) = (info.width as i32, info.height as i32);
    let ch = match info.color_type { png::ColorType::Rgba => 4, png::ColorType::GrayscaleAlpha => 2, _ => return None };
    // redução por caixa: tamanho final cabe em maxw x maxh
    let k = (maxw as f32 / sw as f32).min(maxh as f32 / sh as f32).min(1.0);
    let (dw, dh) = (((sw as f32 * k).round() as i32).max(1), ((sh as f32 * k).round() as i32).max(1));
    let bpp = if rgb565 { 2 } else { 4 };
    let mut out = vec![0u8; (dw * dh * bpp) as usize];
    for y in 0..dh {
        let y0 = y * sh / dh;
        let y1 = ((y + 1) * sh / dh).max(y0 + 1);
        for x in 0..dw {
            let x0 = x * sw / dw;
            let x1 = ((x + 1) * sw / dw).max(x0 + 1);
            let (mut r_, mut g_, mut b_, mut a_, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let p = ((yy * sw + xx) * ch) as usize;
                    let (r, g, b, a) = if ch == 4 { (buf[p], buf[p + 1], buf[p + 2], buf[p + 3]) } else { (buf[p], buf[p], buf[p], buf[p + 1]) };
                    // fundo escuro da casa por trás de transparência
                    let a32 = a as u32;
                    r_ += (r as u32 * a32 + 7 * (255 - a32)) / 255;
                    g_ += (g as u32 * a32 + 8 * (255 - a32)) / 255;
                    b_ += (b as u32 * a32 + 12 * (255 - a32)) / 255;
                    a_ += a32;
                    n += 1;
                }
            }
            let (r, g, b) = (r_ / n, g_ / n, b_ / n);
            let o = ((y * dw + x) * bpp) as usize;
            if rgb565 {
                let v = (((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)) as u16;
                out[o..o + 2].copy_from_slice(&v.to_le_bytes());
            } else {
                out[o] = r as u8; out[o + 1] = g as u8; out[o + 2] = b as u8; out[o + 3] = (a_ / n) as u8;
            }
        }
    }
    Some((out, dw, dh))
}

/// Converte uma capa JPEG (Steam) para o PNG da central, já reduzida para caber em maxw x maxh.
pub fn jpeg_to_png(data: &[u8], dest: &std::path::Path, maxw: u32, maxh: u32) -> bool {
    let mut dec = jpeg_decoder::Decoder::new(std::io::Cursor::new(data));
    let Ok(px) = dec.decode() else { return false };
    let Some(info) = dec.info() else { return false };
    let (sw, sh) = (info.width as u32, info.height as u32);
    let ch = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => 3,
        jpeg_decoder::PixelFormat::L8 => 1,
        _ => return false,
    };
    if sw == 0 || sh == 0 || px.len() < (sw * sh * ch) as usize { return false; }
    let k = (maxw as f32 / sw as f32).min(maxh as f32 / sh as f32).min(1.0);
    let (dw, dh) = (((sw as f32 * k).round() as u32).max(1), ((sh as f32 * k).round() as u32).max(1));
    let mut out = vec![0u8; (dw * dh * 3) as usize];
    for y in 0..dh {
        let (y0, y1) = (y * sh / dh, ((y + 1) * sh / dh).max(y * sh / dh + 1));
        for x in 0..dw {
            let (x0, x1) = (x * sw / dw, ((x + 1) * sw / dw).max(x * sw / dw + 1));
            let mut acc = [0u32; 3];
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let p = ((yy * sw + xx) * ch) as usize;
                    for (c, a) in acc.iter_mut().enumerate() { *a += px[p + if ch == 3 { c } else { 0 }] as u32; }
                }
            }
            let n = (y1 - y0) * (x1 - x0);
            let o = ((y * dw + x) * 3) as usize;
            for c in 0..3 { out[o + c] = (acc[c] / n) as u8; }
        }
    }
    let mut buf = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut buf, dw, dh);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let Ok(mut w) = enc.write_header() else { return false };
        if w.write_image_data(&out).is_err() { return false; }
    }
    sing_libretro::gravar_atomico(dest, &buf).is_ok()
}
