//! Vídeo do player.
//! - Núcleos 2D: o quadro vai direto para uma textura (RGB565 como está; XRGB8888 com troca de canais
//!   no shader). Nenhuma conversão por pixel na CPU, nenhuma cópia extra.
//! - Núcleos 3D: desenham num FBO nosso, num contexto GL SÓ DELES (texturas compartilhadas com o da
//!   interface). Assim o desenho da interface nunca deixa estado "sujo" para o núcleo.
//! - O quadro do jogo é sempre opaco: o alfa não é transparência (no PSP ele guarda o stencil).
use glow::HasContext;
use sing_gfx::Gfx;
use sing_libretro::ffi::*;

#[derive(Default)]
pub struct Video {
    pub hw: Option<HwRenderCallback>,
    pub hw_ready: bool,
    pub sw_tex: Option<glow::Texture>,
    pub sw_w: i32,
    pub sw_h: i32,
    pub sw_fmt: u32,
    conv: Vec<u16>,
    pub fbo: Option<glow::Framebuffer>,
    pub fbo_tex: Option<glow::Texture>,
    fbo_depth: Option<glow::Renderbuffer>,
    pub fbo_w: i32,
    pub fbo_h: i32,
    pub frame_w: i32,
    pub frame_h: i32,
    pub have_frame: bool,
    pub hw_frame_valid: bool,
    pub out: (i32, i32, i32, i32),
    pub smooth: bool,
    pub integer_scale: bool,
    fence: Option<glow::Fence>,
}

impl Video {
    /// No contexto do núcleo: cria/aumenta o FBO onde ele desenha.
    pub fn make_fbo(&mut self, gl: &glow::Context, geo: &GameGeometry) -> bool {
        let w = if geo.max_width > 0 { geo.max_width as i32 } else { 640 };
        let h = if geo.max_height > 0 { geo.max_height as i32 } else { 480 };
        if self.fbo.is_some() && w <= self.fbo_w && h <= self.fbo_h { return true; }
        let Some(hw) = self.hw else { return false };
        unsafe {
            if let Some(f) = self.fbo.take() { gl.delete_framebuffer(f); }
            if let Some(t) = self.fbo_tex.take() { gl.delete_texture(t); }
            if let Some(d) = self.fbo_depth.take() { gl.delete_renderbuffer(d); }
            let Ok(tex) = gl.create_texture() else { return false };
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            let Ok(fbo) = gl.create_framebuffer() else { return false };
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
            gl.bind_texture(glow::TEXTURE_2D, None); // não deixa nada nosso ligado no contexto do núcleo
            if hw.depth {
                if let Ok(rb) = gl.create_renderbuffer() {
                    gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rb));
                    if hw.stencil {
                        gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH24_STENCIL8, w, h);
                        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_STENCIL_ATTACHMENT, glow::RENDERBUFFER, Some(rb));
                    } else {
                        gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, w, h);
                        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(rb));
                    }
                    gl.bind_renderbuffer(glow::RENDERBUFFER, None);
                    self.fbo_depth = Some(rb);
                }
            }
            let st = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            self.fbo = Some(fbo);
            self.fbo_tex = Some(tex);
            self.fbo_w = w;
            self.fbo_h = h;
            if st != glow::FRAMEBUFFER_COMPLETE { sing_libretro::log(&format!("FBO incompleto (0x{st:x})")); return false; }
        }
        true
    }

    fn ensure_sw_tex(&mut self, gl: &glow::Context, w: i32, h: i32, fmt: u32, geo: &GameGeometry) {
        let f = if fmt == PIXEL_0RGB1555 { PIXEL_RGB565 } else { fmt };
        if self.sw_tex.is_some() && w <= self.sw_w && h <= self.sw_h && f == self.sw_fmt { return; }
        unsafe {
            if self.sw_tex.is_none() { self.sw_tex = gl.create_texture().ok(); }
            let tw = w.max(geo.max_width as i32);
            let th = h.max(geo.max_height as i32);
            gl.bind_texture(glow::TEXTURE_2D, self.sw_tex);
            if f == PIXEL_XRGB8888 {
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, tw, th, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            } else {
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGB as i32, tw, th, 0, glow::RGB, glow::UNSIGNED_SHORT_5_6_5, glow::PixelUnpackData::Slice(None));
            }
            self.sw_w = tw;
            self.sw_h = th;
            self.sw_fmt = f;
        }
    }

    #[allow(clippy::too_many_arguments)] // mesmos dados que o núcleo entrega em retro_video_refresh
    pub fn frame(&mut self, gl: &glow::Context, data: *const std::ffi::c_void, w: u32, h: u32, pitch: usize, fmt: u32, geo: &GameGeometry) {
        if data.is_null() { return; } // quadro repetido: fica o anterior
        self.frame_w = w as i32;
        self.frame_h = h as i32;
        self.have_frame = true;
        if data == HW_FRAME_BUFFER_VALID { self.hw_frame_valid = true; return; }
        self.hw_frame_valid = false;
        self.ensure_sw_tex(gl, w as i32, h as i32, fmt, geo);
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, self.sw_tex);
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            if fmt == PIXEL_0RGB1555 {
                // raro (núcleos antigos): converte para 565
                self.conv.resize((w * h) as usize, 0);
                for y in 0..h as usize {
                    let row = std::slice::from_raw_parts((data as *const u8).add(y * pitch) as *const u16, w as usize);
                    for (x, &p) in row.iter().enumerate() {
                        self.conv[y * w as usize + x] = ((p & 0x7FE0) << 1) | ((p & 0x0200) >> 4) | (p & 0x1F);
                    }
                }
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 2);
                gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
                let bytes = std::slice::from_raw_parts(self.conv.as_ptr() as *const u8, self.conv.len() * 2);
                gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, w as i32, h as i32, glow::RGB, glow::UNSIGNED_SHORT_5_6_5, glow::PixelUnpackData::Slice(Some(bytes)));
                return;
            }
            let b = if fmt == PIXEL_XRGB8888 { 4 } else { 2 };
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, b);
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, (pitch / b as usize) as i32);
            let len = pitch * (h as usize - 1) + w as usize * b as usize;
            let bytes = std::slice::from_raw_parts(data as *const u8, len);
            if b == 4 {
                gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, w as i32, h as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(bytes)));
            } else {
                gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, w as i32, h as i32, glow::RGB, glow::UNSIGNED_SHORT_5_6_5, glow::PixelUnpackData::Slice(Some(bytes)));
            }
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
        }
    }

    fn aspect(&self, geo: &GameGeometry, rotation: u32) -> f64 {
        let w = if self.frame_w > 0 { self.frame_w } else { geo.base_width as i32 };
        let h = if self.frame_h > 0 { self.frame_h } else { geo.base_height as i32 };
        let mut a = if geo.aspect_ratio > 0.0 { geo.aspect_ratio as f64 } else if h > 0 { w as f64 / h as f64 } else { 4.0 / 3.0 };
        if rotation & 1 == 1 { a = 1.0 / a; }
        a
    }

    pub fn dst_rect(&self, ww: i32, wh: i32, geo: &GameGeometry, rotation: u32) -> (i32, i32, i32, i32) {
        let a = self.aspect(geo, rotation);
        let (mut w, mut h) = (((wh as f64) * a + 0.5) as i32, wh);
        if w > ww { w = ww; h = (w as f64 / a + 0.5) as i32; }
        let fh = if rotation & 1 == 1 { if self.frame_w > 0 { self.frame_w } else { geo.base_width as i32 } } else if self.frame_h > 0 { self.frame_h } else { geo.base_height as i32 };
        if self.integer_scale && fh > 0 {
            let k = wh / fh;
            if k >= 1 { let ih = fh * k; let iw = (ih as f64 * a + 0.5) as i32; if iw <= ww { w = iw; h = ih; } }
        }
        ((ww - w) / 2, (wh - h) / 2, w, h)
    }

    /// Núcleo 3D: termina o quadro no contexto dele (cerca na GPU) antes de passar ao da interface.
    pub fn fence_core(&mut self, gl: &glow::Context) {
        if self.hw.is_none() { return; }
        unsafe {
            self.fence = gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0).ok();
            gl.flush();
        }
    }
    pub fn wait_core(&mut self, gl: &glow::Context) {
        if let Some(f) = self.fence { unsafe { gl.wait_sync(f, 0, glow::TIMEOUT_IGNORED); } }
    }
    pub fn drop_fence(&mut self, gl: &glow::Context) {
        if let Some(f) = self.fence.take() { unsafe { gl.delete_sync(f); } }
    }

    /// Desenha o quadro do jogo (opaco, com giro e espelho pelas coordenadas dos cantos).
    pub fn draw(&mut self, g: &mut Gfx, w: i32, h: i32, geo: &GameGeometry, rotation: u32) {
        if std::env::var_os("SING_DBG").is_some() { eprintln!("draw have={} hw={} fw={} sw={:?} {}x{}", self.have_frame, self.hw_frame_valid, self.frame_w, self.sw_tex.is_some(), w, h); }
        if !self.have_frame { return; }
        let r = self.dst_rect(w, h, geo, rotation);
        self.out = r;
        let (tex, u1, v1, swap, flip) = if self.hw_frame_valid {
            let Some(t) = self.fbo_tex else { return };
            (t, self.frame_w as f32 / self.fbo_w as f32, self.frame_h as f32 / self.fbo_h as f32, false, self.hw.is_some_and(|h| h.bottom_left_origin))
        } else {
            let Some(t) = self.sw_tex else { return };
            (t, self.frame_w as f32 / self.sw_w.max(1) as f32, self.frame_h as f32 / self.sw_h.max(1) as f32, self.sw_fmt == PIXEL_XRGB8888, false)
        };
        let c = [[0.0, if flip { v1 } else { 0.0 }], [u1, if flip { v1 } else { 0.0 }], [u1, if flip { 0.0 } else { v1 }], [0.0, if flip { 0.0 } else { v1 }]];
        let rot = (rotation & 3) as usize;
        let mut uv = [0f32; 8];
        for i in 0..4 { uv[i * 2] = c[(i + rot) % 4][0]; uv[i * 2 + 1] = c[(i + rot) % 4][1]; }
        g.image_corners(tex, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, uv, 1.0, swap, self.smooth);
    }

    /// Miniatura do estado salvo: lê a imagem do jogo da GPU (no contexto da interface).
    pub fn thumbnail(&self, gl: &glow::Context, path: &std::path::Path) -> bool {
        if !self.have_frame { return false; }
        let (w, h) = (self.frame_w, self.frame_h);
        let tex = if self.hw_frame_valid { self.fbo_tex } else { self.sw_tex };
        let flip = self.hw_frame_valid && self.hw.is_some_and(|h| h.bottom_left_origin);
        let swap = !self.hw_frame_valid && self.sw_fmt == PIXEL_XRGB8888;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        unsafe {
            let Ok(fb) = gl.create_framebuffer() else { return false };
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, tex, 0);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut rgba)));
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.delete_framebuffer(fb);
        }
        let row = (w * 4) as usize;
        let mut out = vec![0u8; rgba.len()];
        for y in 0..h as usize {
            let src = if flip { h as usize - 1 - y } else { y };
            for x in 0..w as usize {
                let s = &rgba[src * row + x * 4..src * row + x * 4 + 4];
                let d = &mut out[y * row + x * 4..y * row + x * 4 + 4];
                d[0] = if swap { s[2] } else { s[0] };
                d[1] = s[1];
                d[2] = if swap { s[0] } else { s[2] };
                d[3] = 255;
            }
        }
        crate::shot::write_png(path, w as u32, h as u32, &out)
    }
}
