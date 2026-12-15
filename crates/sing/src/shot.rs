//! Captura da tela em PNG (testes automáticos e miniatura dos estados salvos).
use glow::HasContext;
use std::path::Path;

pub fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> bool {
    let Ok(f) = std::fs::File::create(path) else { return false };
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fast);
    let Ok(mut wr) = e.write_header() else { return false };
    wr.write_image_data(rgba).is_ok()
}

pub fn save(gl: &glow::Context, (w, h): (i32, i32), path: &Path) {
    let mut px = vec![0u8; (w * h * 4) as usize];
    unsafe {
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
        gl.read_buffer(glow::BACK);
        gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
        gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px)));
    }
    let row = (w * 4) as usize;
    let mut out = vec![0u8; px.len()];
    for y in 0..h as usize { out[y * row..(y + 1) * row].copy_from_slice(&px[(h as usize - 1 - y) * row..(h as usize - y) * row]); }
    for a in out.chunks_mut(4) { a[3] = 255; }
    write_png(path, w as u32, h as u32, &out);
}
