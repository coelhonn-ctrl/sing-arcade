//! Sing Arcade · renderizador da interface (OpenGL 3.3 / OpenGL ES 3).
//! Tudo vai num único lote de vértices por quadro: formas, texto e imagens.
//! - Bordas suaves sem MSAA: polígonos ganham uma franja de 1 px; círculos e cantos arredondados usam SDF.
//! - Texto por campo de distância (SDF): um atlas de 1 MB serve todos os tamanhos.
//! - Capas em RGB565 (metade da memória de RGBA).
// primitivas de desenho recebem posição, tamanho, cor e opacidade soltos: agrupar só mudaria a forma das chamadas
#![allow(clippy::too_many_arguments)]
use glow::HasContext;
use std::collections::HashMap;
use std::rc::Rc;

pub mod anim;
pub use anim::*;

pub const F_TITLE: usize = 0;
pub const F_TEXT: usize = 1;
pub const F_BOLD: usize = 2;
pub const F_MONO: usize = 3;
const F_COUNT: usize = 4;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Vtx {
    x: f32, y: f32, u: f32, v: f32,
    r: u8, g: u8, b: u8, a: u8,
    m: f32, p0: f32, p1: f32, p2: f32, p3: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Tex { pub id: Option<glow::Texture>, pub w: i32, pub h: i32, pub rgb565: bool }

#[derive(Clone, Debug)]
pub struct LayoutBox { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub kind: u8, pub layer: u8, pub what: String }

const MAX_VTX: usize = 24000;
const ATLAS: i32 = 1024;
const SDF_BASE: f32 = 48.0;
const SDF_PAD: i32 = 6;
const GAP: i32 = 3;
const SDF_SCALE: f32 = 128.0 / SDF_PAD as f32;
const SDF_UP: i32 = 4;

#[derive(Clone, Copy, Default)]
struct Glyph { x0: f32, y0: f32, w: f32, h: f32, adv: f32, u0: f32, v0: f32, u1: f32, v1: f32, ix0: f32, iy0: f32, ix1: f32, iy1: f32 }

const VS: &str = "layout(location=0) in vec2 a_pos; layout(location=1) in vec2 a_uv; layout(location=2) in vec4 a_col;
layout(location=3) in vec4 a_ex; layout(location=4) in float a_ex2;
uniform vec2 u_scr; out vec2 v_uv; out vec4 v_col; out vec4 v_ex; out float v_ex2;
void main(){ v_uv=a_uv; v_col=a_col; v_ex=a_ex; v_ex2=a_ex2;
  gl_Position=vec4(a_pos.x/u_scr.x*2.0-1.0, 1.0-a_pos.y/u_scr.y*2.0, 0.0, 1.0); }
";

const FS: &str = "in vec2 v_uv; in vec4 v_col; in vec4 v_ex; in float v_ex2; uniform sampler2D u_tex; out vec4 o;
void main(){
  int m = int(v_ex.x + 0.5); vec4 c = v_col;
  if (m == 1) { float d = texture(u_tex, v_uv).r; float w = max(fwidth(d) * 0.7, 0.002); c.a *= smoothstep(0.5 - w, 0.5 + w, d); }
  else if (m == 7) { float d = texture(u_tex, v_uv).r; float w = max(fwidth(d) * 0.7, 0.002); float b = abs(d - 0.5); c.a *= 1.0 - smoothstep(v_ex.y - w, v_ex.y + w, b); }
  else if (m == 2) { c *= texture(u_tex, v_uv); }
  else if (m == 5) { vec4 t = texture(u_tex, v_uv); c.rgb *= t.bgr; }
  else if (m == 8) { c.rgb *= texture(u_tex, v_uv).rgb; }
  else if (m == 3) { float L = length(v_uv); float d = L - v_ex.y; float a = clamp(0.5 - d, 0.0, 1.0);
     if (v_ex.z > 0.0) a *= clamp(0.5 + d + v_ex.z, 0.0, 1.0); c.a *= a; }
  else if (m == 4) { vec2 q = abs(v_uv) - vec2(v_ex.y, v_ex.z) + v_ex.w;
     float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - v_ex.w; float a = clamp(0.5 - d, 0.0, 1.0);
     if (v_ex2 > 0.0) a *= clamp(0.5 + d + v_ex2, 0.0, 1.0); c.a *= a; }
  else if (m == 6) { float L = clamp(1.0 - length(v_uv) / v_ex.y, 0.0, 1.0); c.a *= L * L; }
  o = vec4(c.rgb * c.a, c.a);
}
";

pub struct Gfx {
    pub gl: Rc<glow::Context>,
    es: bool,
    vb: Vec<Vtx>,
    prog: glow::Program,
    vbo: glow::Buffer,
    vao: glow::VertexArray,
    white: glow::Texture,
    atlas: glow::Texture,
    u_scr: Option<glow::UniformLocation>,
    u_tex: Option<glow::UniformLocation>,
    cur_tex: glow::Texture,
    sw: i32,
    sh: i32,
    alpha: f32,
    clip_on: bool,
    clip_r: [f32; 4],
    fonts: [Option<ab_glyph::FontRef<'static>>; F_COUNT],
    glyphs: HashMap<(u8, u32), Glyph>,
    shelf: (i32, i32, i32),
    pub default_fbo: Option<glow::Framebuffer>,
    dbg_on: bool,
    dbg_layer: u8,
    dbg: Vec<LayoutBox>,
    wrap_h: f32,
}

fn clamp01(a: f32) -> f32 { a.clamp(0.0, 1.0) }

impl Gfx {
    /// `es`: contexto OpenGL ES 3 (celular); senão OpenGL 3.3 core (PC).
    pub fn new(gl: Rc<glow::Context>, es: bool) -> Result<Gfx, String> {
        unsafe {
            let header = if es { "#version 300 es\nprecision highp float;\n" } else { "#version 330 core\n" };
            let prog = gl.create_program()?;
            for (ty, src) in [(glow::VERTEX_SHADER, VS), (glow::FRAGMENT_SHADER, FS)] {
                let s = gl.create_shader(ty)?;
                gl.shader_source(s, &format!("{header}{src}"));
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) { return Err(format!("shader: {}", gl.get_shader_info_log(s))); }
                gl.attach_shader(prog, s);
            }
            gl.link_program(prog);
            if !gl.get_program_link_status(prog) { return Err(format!("programa: {}", gl.get_program_info_log(prog))); }
            let u_scr = gl.get_uniform_location(prog, "u_scr");
            let u_tex = gl.get_uniform_location(prog, "u_tex");
            let vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vao));
            let vbo = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let st = std::mem::size_of::<Vtx>() as i32;
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, st, 0);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, st, 8);
            gl.vertex_attrib_pointer_f32(2, 4, glow::UNSIGNED_BYTE, true, st, 16);
            gl.vertex_attrib_pointer_f32(3, 4, glow::FLOAT, false, st, 20);
            gl.vertex_attrib_pointer_f32(4, 1, glow::FLOAT, false, st, 32);
            for i in 0..5 { gl.enable_vertex_attrib_array(i); }
            gl.bind_vertex_array(None);
            let white = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(white));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA as i32, 1, 1, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&[255u8; 4])));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            let atlas = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(atlas));
            // atlas começa zerado: o filtro linear lê a borda entre os glifos
            let zero = vec![0u8; (ATLAS * ATLAS) as usize];
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R8 as i32, ATLAS, ATLAS, 0, glow::RED, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&zero)));
            for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            Ok(Gfx {
                gl, es, vb: Vec::with_capacity(4096), prog, vbo, vao, white, atlas, u_scr, u_tex, cur_tex: white,
                sw: 1, sh: 1, alpha: 1.0, clip_on: false, clip_r: [0.0; 4],
                fonts: [None, None, None, None], glyphs: HashMap::new(), shelf: (0, 0, 0), default_fbo: None,
                dbg_on: false, dbg_layer: 0, dbg: Vec::new(), wrap_h: 0.0,
            })
        }
    }

    pub fn is_es(&self) -> bool { self.es }
    pub fn size(&self) -> (i32, i32) { (self.sw, self.sh) }

    pub fn flush(&mut self) {
        if self.vb.is_empty() { return; }
        let gl = &self.gl;
        unsafe {
            gl.use_program(Some(self.prog));
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let bytes = std::slice::from_raw_parts(self.vb.as_ptr() as *const u8, self.vb.len() * std::mem::size_of::<Vtx>());
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.cur_tex));
            gl.uniform_1_i32(self.u_tex.as_ref(), 0);
            gl.uniform_2_f32(self.u_scr.as_ref(), self.sw as f32, self.sh as f32);
            gl.draw_arrays(glow::TRIANGLES, 0, self.vb.len() as i32);
        }
        self.vb.clear();
    }

    /// Começa o quadro (não limpa a tela). Deixa o estado do GL do jeito que o lote precisa.
    pub fn begin(&mut self, w: i32, h: i32) {
        self.sw = w.max(1);
        self.sh = h.max(1);
        self.vb.clear();
        self.alpha = 1.0;
        let gl = &self.gl;
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, self.default_fbo);
            gl.viewport(0, 0, w, h);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::STENCIL_TEST);
            gl.disable(glow::DITHER);
            gl.disable(glow::POLYGON_OFFSET_FILL);
            if !self.es { gl.disable(glow::FRAMEBUFFER_SRGB); }
            gl.color_mask(true, true, true, true);
            gl.bind_sampler(0, None);
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            gl.active_texture(glow::TEXTURE0);
            gl.disable(glow::SCISSOR_TEST);
            gl.enable(glow::BLEND);
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
        }
        self.clip_on = false;
    }

    pub fn clear(&mut self, rgb: u32) {
        unsafe {
            self.gl.clear_color(((rgb >> 16) & 255) as f32 / 255.0, ((rgb >> 8) & 255) as f32 / 255.0, (rgb & 255) as f32 / 255.0, 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
        }
    }

    pub fn end(&mut self) {
        self.flush();
        unsafe {
            self.gl.disable(glow::SCISSOR_TEST);
            self.gl.disable(glow::BLEND);
            self.gl.bind_vertex_array(None);
            self.gl.use_program(None);
        }
    }

    pub fn clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.flush();
        let (ix, iy, iw, ih) = (x.floor() as i32, y.floor() as i32, (w.ceil() as i32).max(0), (h.ceil() as i32).max(0));
        unsafe {
            self.gl.enable(glow::SCISSOR_TEST);
            self.gl.scissor(ix, self.sh - iy - ih, iw, ih);
        }
        self.clip_on = true;
        self.clip_r = [x, y, x + w, y + h];
    }

    pub fn noclip(&mut self) {
        if self.clip_on { self.flush(); unsafe { self.gl.disable(glow::SCISSOR_TEST); } self.clip_on = false; }
    }

    pub fn set_alpha(&mut self, a: f32) { self.alpha = clamp01(a); }
    pub fn alpha(&self) -> f32 { self.alpha }

    fn use_tex(&mut self, t: glow::Texture) {
        if t != self.cur_tex { self.flush(); self.cur_tex = t; }
    }

    fn room(&mut self, n: usize) {
        if self.vb.len() + n > MAX_VTX { self.flush(); }
    }

    #[inline]
    fn v(&self, x: f32, y: f32, u: f32, v: f32, rgb: u32, a: f32, m: f32, p: [f32; 4]) -> Vtx {
        let a = clamp01(a * self.alpha);
        Vtx { x, y, u, v, r: (rgb >> 16) as u8, g: (rgb >> 8) as u8, b: rgb as u8, a: (a * 255.0 + 0.5) as u8, m, p0: p[0], p1: p[1], p2: p[2], p3: p[3] }
    }

    #[allow(clippy::too_many_arguments)]
    fn quad_uv(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, u0: f32, v0: f32, u1: f32, v1: f32, rgb: u32, a: f32, m: f32, p: [f32; 4]) {
        self.room(6);
        let a0 = self.v(x0, y0, u0, v0, rgb, a, m, p);
        let a1 = self.v(x1, y0, u1, v0, rgb, a, m, p);
        let a2 = self.v(x1, y1, u1, v1, rgb, a, m, p);
        let a3 = self.v(x0, y1, u0, v1, rgb, a, m, p);
        self.vb.extend_from_slice(&[a0, a1, a2, a0, a2, a3]);
    }

    // ---------- formas ----------
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, rgb: u32, a: f32) {
        if w <= 0.0 || h <= 0.0 || a * self.alpha <= 0.002 { return; }
        self.poly(&[x, y, x + w, y, x + w, y + h, x, y + h], rgb, a);
    }

    pub fn rect_vgrad(&mut self, x: f32, y: f32, w: f32, h: f32, top: u32, at: f32, bot: u32, ab: f32) {
        if w <= 0.0 || h <= 0.0 { return; }
        self.room(6);
        let p = [0.0; 4];
        let a0 = self.v(x, y, 0.0, 0.0, top, at, 0.0, p);
        let a1 = self.v(x + w, y, 0.0, 0.0, top, at, 0.0, p);
        let a2 = self.v(x + w, y + h, 0.0, 0.0, bot, ab, 0.0, p);
        let a3 = self.v(x, y + h, 0.0, 0.0, bot, ab, 0.0, p);
        self.vb.extend_from_slice(&[a0, a1, a2, a0, a2, a3]);
    }

    pub fn rect_hgrad(&mut self, x: f32, y: f32, w: f32, h: f32, l: u32, al: f32, r: u32, ar: f32) {
        if w <= 0.0 || h <= 0.0 { return; }
        self.room(6);
        let p = [0.0; 4];
        let a0 = self.v(x, y, 0.0, 0.0, l, al, 0.0, p);
        let a1 = self.v(x + w, y, 0.0, 0.0, r, ar, 0.0, p);
        let a2 = self.v(x + w, y + h, 0.0, 0.0, r, ar, 0.0, p);
        let a3 = self.v(x, y + h, 0.0, 0.0, l, al, 0.0, p);
        self.vb.extend_from_slice(&[a0, a1, a2, a0, a2, a3]);
    }

    /// Polígono convexo com franja de 1 px (borda suave). `xy` = pares x,y.
    pub fn poly(&mut self, xy: &[f32], rgb: u32, a: f32) {
        let n = xy.len() / 2;
        if !(3..=16).contains(&n) || a * self.alpha <= 0.002 { return; }
        let mut area = 0.0;
        for i in 0..n { let j = (i + 1) % n; area += xy[i * 2] * xy[j * 2 + 1] - xy[j * 2] * xy[i * 2 + 1]; }
        let sgn = if area > 0.0 { 1.0 } else { -1.0 };
        let mut inn = [0f32; 32];
        let mut out = [0f32; 32];
        for i in 0..n {
            let p = (i + n - 1) % n;
            let q = (i + 1) % n;
            let (ex0, ey0) = (xy[i * 2] - xy[p * 2], xy[i * 2 + 1] - xy[p * 2 + 1]);
            let (ex1, ey1) = (xy[q * 2] - xy[i * 2], xy[q * 2 + 1] - xy[i * 2 + 1]);
            let l0 = (ex0 * ex0 + ey0 * ey0).sqrt().max(1e-4);
            let l1 = (ex1 * ex1 + ey1 * ey1).sqrt().max(1e-4);
            let (n0x, n0y, n1x, n1y) = (ey0 / l0 * sgn, -ex0 / l0 * sgn, ey1 / l1 * sgn, -ex1 / l1 * sgn);
            let (mut mx, mut my) = (n0x + n1x, n0y + n1y);
            let mut ml = (mx * mx + my * my).sqrt();
            if ml < 1e-4 { mx = n0x; my = n0y; ml = 1.0; }
            mx /= ml;
            my /= ml;
            let cosv = (mx * n0x + my * n0y).max(0.25);
            let k = 0.5 / cosv;
            inn[i * 2] = xy[i * 2] - mx * k;
            inn[i * 2 + 1] = xy[i * 2 + 1] - my * k;
            out[i * 2] = xy[i * 2] + mx * k;
            out[i * 2 + 1] = xy[i * 2 + 1] + my * k;
        }
        self.room((n - 2) * 3 + n * 6);
        let z = [0.0; 4];
        for i in 1..n - 1 {
            let a0 = self.v(inn[0], inn[1], 0.0, 0.0, rgb, a, 0.0, z);
            let a1 = self.v(inn[i * 2], inn[i * 2 + 1], 0.0, 0.0, rgb, a, 0.0, z);
            let a2 = self.v(inn[(i + 1) * 2], inn[(i + 1) * 2 + 1], 0.0, 0.0, rgb, a, 0.0, z);
            self.vb.extend_from_slice(&[a0, a1, a2]);
        }
        for i in 0..n {
            let j = (i + 1) % n;
            let a0 = self.v(inn[i * 2], inn[i * 2 + 1], 0.0, 0.0, rgb, a, 0.0, z);
            let a1 = self.v(inn[j * 2], inn[j * 2 + 1], 0.0, 0.0, rgb, a, 0.0, z);
            let b0 = self.v(out[i * 2], out[i * 2 + 1], 0.0, 0.0, rgb, 0.0, 0.0, z);
            let b1 = self.v(out[j * 2], out[j * 2 + 1], 0.0, 0.0, rgb, 0.0, 0.0, z);
            self.vb.extend_from_slice(&[a0, b0, b1, a0, b1, a1]);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn quad(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32, rgb: u32, a: f32) {
        self.poly(&[x0, y0, x1, y1, x2, y2, x3, y3], rgb, a);
    }

    pub fn tri(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, x2: f32, y2: f32, rgb: u32, a: f32) {
        self.poly(&[x0, y0, x1, y1, x2, y2], rgb, a);
    }

    /// Paralelogramo: topo deslocado +slant (recorte diagonal da identidade visual).
    pub fn para(&mut self, x: f32, y: f32, w: f32, h: f32, slant: f32, rgb: u32, a: f32) {
        if slant >= 0.0 { self.quad(x + slant, y, x + w, y, x + w - slant, y + h, x, y + h, rgb, a); }
        else { self.quad(x, y, x + w + slant, y, x + w, y + h, x - slant, y + h, rgb, a); }
    }

    pub fn para_stroke(&mut self, x: f32, y: f32, w: f32, h: f32, s: f32, th: f32, rgb: u32, a: f32) {
        let d = th;
        self.quad(x + s, y, x + w, y, x + w - s * d / h, y + d, x + s - s * d / h, y + d, rgb, a);
        self.quad(x + s * d / h, y + h - d, x + w - s + s * d / h, y + h - d, x + w - s, y + h, x, y + h, rgb, a);
        self.quad(x + s, y, x + s + d, y, x + d, y + h, x, y + h, rgb, a);
        self.quad(x + w - d, y, x + w, y, x + w - s, y + h, x + w - s - d, y + h, rgb, a);
    }

    pub fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32, th: f32, rgb: u32, a: f32) {
        self.rect(x, y, w, th, rgb, a);
        self.rect(x, y + h - th, w, th, rgb, a);
        self.rect(x, y + th, th, h - 2.0 * th, rgb, a);
        self.rect(x + w - th, y + th, th, h - 2.0 * th, rgb, a);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, rgb: u32, a: f32) {
        let e = r + 1.5;
        self.quad_uv(cx - e, cy - e, cx + e, cy + e, -e, -e, e, e, rgb, a, 3.0, [r, 0.0, 0.0, 0.0]);
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, th: f32, rgb: u32, a: f32) {
        let e = r + 1.5;
        self.quad_uv(cx - e, cy - e, cx + e, cy + e, -e, -e, e, e, rgb, a, 3.0, [r, th, 0.0, 0.0]);
    }

    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, rad: f32, rgb: u32, a: f32) {
        self.rrect_stroke(x, y, w, h, rad, 0.0, rgb, a);
    }

    pub fn rrect_stroke(&mut self, x: f32, y: f32, w: f32, h: f32, rad: f32, th: f32, rgb: u32, a: f32) {
        if w <= 0.0 || h <= 0.0 { return; }
        let (hw, hh, e) = (w / 2.0, h / 2.0, 1.5);
        let rad = rad.min(hw).min(hh);
        self.quad_uv(x - e, y - e, x + w + e, y + h + e, -hw - e, -hh - e, hw + e, hh + e, rgb, a, 4.0, [hw, hh, rad, th]);
    }

    /// Brilho radial suave.
    pub fn glow(&mut self, cx: f32, cy: f32, r: f32, rgb: u32, a: f32) {
        self.quad_uv(cx - r, cy - r, cx + r, cy + r, -r, -r, r, r, rgb, a, 6.0, [r, 0.0, 0.0, 0.0]);
    }

    // ---------- texturas ----------
    pub fn tex_create(&mut self, w: i32, h: i32, rgb565: bool, px: &[u8]) -> Tex {
        let gl = &self.gl;
        unsafe {
            let Ok(t) = gl.create_texture() else { return Tex::default() };
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, if rgb565 { 2 } else { 4 });
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
            if rgb565 {
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGB565 as i32, w, h, 0, glow::RGB, glow::UNSIGNED_SHORT_5_6_5, glow::PixelUnpackData::Slice(Some(px)));
            } else {
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(px)));
            }
            for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
            gl.bind_texture(glow::TEXTURE_2D, Some(self.cur_tex));
            Tex { id: Some(t), w, h, rgb565 }
        }
    }

    pub fn tex_free(&mut self, t: &mut Tex) {
        let Some(id) = t.id.take() else { return };
        if self.cur_tex == id { self.flush(); self.cur_tex = self.white; }
        unsafe { self.gl.delete_texture(id); }
    }

    pub fn image_raw(&mut self, id: glow::Texture, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], a: f32, swap_rb: bool) {
        if a * self.alpha <= 0.002 { return; }
        self.use_tex(id);
        self.quad_uv(x, y, x + w, y + h, uv[0], uv[1], uv[2], uv[3], 0xFFFFFF, a, if swap_rb { 5.0 } else { 2.0 }, [0.0; 4]);
    }

    pub fn image(&mut self, t: &Tex, x: f32, y: f32, w: f32, h: f32, a: f32) {
        if let Some(id) = t.id { self.image_raw(id, x, y, w, h, [0.0, 0.0, 1.0, 1.0], a, false); }
    }

    /// Recorta a imagem para preencher a caixa sem distorcer.
    pub fn image_fill(&mut self, t: &Tex, x: f32, y: f32, w: f32, h: f32, a: f32) {
        let Some(id) = t.id else { return };
        if w <= 0.0 || h <= 0.0 { return; }
        let (ta, ra) = (t.w as f32 / t.h as f32, w / h);
        let (mut u0, mut v0, mut u1, mut v1) = (0.0, 0.0, 1.0, 1.0);
        if ta > ra { let k = ra / ta; u0 = (1.0 - k) / 2.0; u1 = u0 + k; } else { let k = ta / ra; v0 = (1.0 - k) / 2.0; v1 = v0 + k; }
        self.image_raw(id, x, y, w, h, [u0, v0, u1, v1], a, false);
    }

    /// Quadro do jogo: coordenadas de textura por canto (TL, TR, BR, BL) para giro e espelho sem custo.
    /// O alfa da imagem NÃO é transparência (no PSP ele guarda o stencil): o quadro é sempre opaco.
    pub fn image_corners(&mut self, id: glow::Texture, x: f32, y: f32, w: f32, h: f32, uv: [f32; 8], a: f32, swap_rb: bool, linear: bool) {
        self.use_tex(id);
        unsafe {
            let gl = &self.gl;
            gl.bind_texture(glow::TEXTURE_2D, Some(id));
            let f = if linear { glow::LINEAR } else { glow::NEAREST } as i32;
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, f);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, f);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        }
        let m = if swap_rb { 5.0 } else { 8.0 };
        self.room(6);
        let z = [0.0; 4];
        let a0 = self.v(x, y, uv[0], uv[1], 0xFFFFFF, a, m, z);
        let a1 = self.v(x + w, y, uv[2], uv[3], 0xFFFFFF, a, m, z);
        let a2 = self.v(x + w, y + h, uv[4], uv[5], 0xFFFFFF, a, m, z);
        let a3 = self.v(x, y + h, uv[6], uv[7], 0xFFFFFF, a, m, z);
        self.vb.extend_from_slice(&[a0, a1, a2, a0, a2, a3]);
    }

    // ---------- texto ----------
    /// Fonte embutida no executável: lida direto dos bytes, sem cópia nem pré-processamento
    /// (o fontdue pré-processava todos os glifos: ~18 MB para as 4 fontes).
    pub fn font_load(&mut self, f: usize, data: &'static [u8]) -> bool {
        match ab_glyph::FontRef::try_from_slice(data) {
            Ok(font) => { self.fonts[f] = Some(font); true }
            Err(_) => false,
        }
    }

    /// Escala do ab_glyph para `px` pixels por em (mesma convenção do tamanho de fonte em CSS).
    fn px_scale(font: &ab_glyph::FontRef<'static>, px: f32) -> ab_glyph::PxScale {
        use ab_glyph::Font;
        let upm = font.units_per_em().unwrap_or(1000.0);
        ab_glyph::PxScale::from(px * font.height_unscaled() / upm)
    }

    fn atlas_reset(&mut self) {
        self.flush();
        let zero = vec![0u8; (ATLAS * ATLAS) as usize];
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.atlas));
            self.gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            self.gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, ATLAS, ATLAS, glow::RED, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&zero)));
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.cur_tex));
        }
        self.glyphs.clear();
        self.shelf = (0, 0, 0);
    }

    fn font_idx(&self, f: usize) -> Option<usize> {
        if self.fonts.get(f).is_some_and(|x| x.is_some()) { return Some(f); }
        (0..F_COUNT).find(|&i| self.fonts[i].is_some())
    }

    fn glyph(&mut self, f: usize, cp: char) -> Option<Glyph> {
        let f = self.font_idx(f)?;
        if let Some(g) = self.glyphs.get(&(f as u8, cp as u32)) { return Some(*g); }
        if self.glyphs.len() >= 1024 { self.atlas_reset(); }
        use ab_glyph::{Font, ScaleFont};
        let font = self.fonts[f].as_ref()?;
        let id = font.glyph_id(cp);
        if id.0 == 0 && !cp.is_whitespace() { return None; }
        let scale = Self::px_scale(font, SDF_BASE * SDF_UP as f32);
        let k = 1.0 / SDF_UP as f32;
        let mut g = Glyph { adv: font.as_scaled(scale).h_advance(id) * k, ..Default::default() };
        let mut bm: Option<(Vec<u8>, i32, i32, i32, i32)> = None;
        if let Some(og) = font.outline_glyph(id.with_scale_and_position(scale, ab_glyph::point(0.0, 0.0))) {
            let b = og.px_bounds();
            // caixa da tinta (y para baixo), na escala da base
            g.ix0 = b.min.x * k;
            g.ix1 = b.max.x * k;
            g.iy0 = b.min.y * k;
            g.iy1 = b.max.y * k;
            let (w, h) = (b.width() as i32, b.height() as i32);
            if w > 0 && h > 0 {
                let mut cov = vec![0u8; (w * h) as usize];
                og.draw(|x, y, c| { let i = (y as i32 * w + x as i32) as usize; if i < cov.len() { cov[i] = (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8; } });
                bm = Some((cov, w, h, b.min.x as i32, b.min.y as i32));
            }
        }
        if let Some((cov, cw, chh, bx, by)) = bm {
            let (sdf, w, h, xo, yo) = make_sdf(&cov, cw, chh, bx, by);
            let (mut sx, mut sy, mut sh) = self.shelf;
            if sx + w + GAP > ATLAS { sx = 0; sy += sh + GAP; sh = 0; }
            if sy + h + GAP > ATLAS { self.atlas_reset(); return self.glyph(f, cp); }
            self.flush();
            unsafe {
                let gl = &self.gl;
                gl.bind_texture(glow::TEXTURE_2D, Some(self.atlas));
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
                gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, sx, sy, w, h, glow::RED, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&sdf)));
                gl.bind_texture(glow::TEXTURE_2D, Some(self.cur_tex));
            }
            g.u0 = sx as f32 / ATLAS as f32;
            g.v0 = sy as f32 / ATLAS as f32;
            g.u1 = (sx + w) as f32 / ATLAS as f32;
            g.v1 = (sy + h) as f32 / ATLAS as f32;
            g.x0 = xo as f32;
            g.y0 = yo as f32;
            g.w = w as f32;
            g.h = h as f32;
            sx += w + GAP;
            sh = sh.max(h);
            self.shelf = (sx, sy, sh);
        }
        self.glyphs.insert((f as u8, cp as u32), g);
        Some(g)
    }

    fn kern(&self, f: usize, a: Option<char>, b: char) -> f32 {
        let (Some(a), Some(f)) = (a, self.font_idx(f)) else { return 0.0 };
        use ab_glyph::{Font, ScaleFont};
        let Some(font) = self.fonts[f].as_ref() else { return 0.0 };
        let sf = font.as_scaled(Self::px_scale(font, SDF_BASE));
        sf.kern(font.glyph_id(a), font.glyph_id(b))
    }

    pub fn text_w(&mut self, f: usize, size: f32, s: &str, spacing: f32) -> f32 {
        let k = size / SDF_BASE;
        let (mut w, mut prev, mut n) = (0.0, None, 0);
        for cp in s.chars() {
            let Some(g) = self.glyph(f, cp) else { continue };
            w += (g.adv + self.kern(f, prev, cp)) * k + spacing;
            prev = Some(cp);
            n += 1;
        }
        if n > 0 { w - spacing } else { 0.0 }
    }

    #[allow(clippy::too_many_arguments)]
    fn text_mode(&mut self, f: usize, size: f32, x: f32, y: f32, rgb: u32, a: f32, s: &str, spacing: f32, mode: f32, band: f32) -> f32 {
        if a * self.alpha <= 0.002 { return 0.0; }
        let (mut bx0, mut by0, mut bx1, mut by1) = (1e9f32, 1e9f32, -1e9f32, -1e9f32);
        let k = size / SDF_BASE;
        let mut pen = x;
        let mut prev = None;
        for cp in s.chars() {
            let Some(g) = self.glyph(f, cp) else { continue };
            self.use_tex(self.atlas);
            pen += self.kern(f, prev, cp) * k;
            if g.w > 0.0 {
                let (gx, gy) = (pen + g.x0 * k, y + g.y0 * k);
                self.quad_uv(gx, gy, gx + g.w * k, gy + g.h * k, g.u0, g.v0, g.u1, g.v1, rgb, a, mode, [band, 0.0, 0.0, 0.0]);
                bx0 = bx0.min(pen + g.ix0 * k);
                by0 = by0.min(y + g.iy0 * k);
                bx1 = bx1.max(pen + g.ix1 * k);
                by1 = by1.max(y + g.iy1 * k);
            }
            pen += g.adv * k + spacing;
            prev = Some(cp);
        }
        if self.dbg_on && mode == 1.0 && bx1 > bx0 && a * self.alpha >= 0.3 { self.debug_box(bx0, by0, bx1 - bx0, by1 - by0, s, 0); }
        pen - x
    }

    /// Texto com `y` na linha de base. Devolve a largura.
    pub fn text(&mut self, f: usize, size: f32, x: f32, y: f32, rgb: u32, a: f32, s: &str, spacing: f32) -> f32 {
        self.text_mode(f, size, x, y, rgb, a, s, spacing, 1.0, 0.0)
    }

    pub fn text_outline(&mut self, f: usize, size: f32, x: f32, y: f32, th: f32, rgb: u32, a: f32, s: &str, spacing: f32) -> f32 {
        let band = (th * 0.5) / (size / SDF_BASE) * SDF_SCALE / 255.0;
        self.text_mode(f, size, x, y, rgb, a, s, spacing, 7.0, band)
    }

    /// Corta com reticências para caber em `maxw`.
    pub fn text_fit(&mut self, f: usize, size: f32, x: f32, y: f32, maxw: f32, rgb: u32, a: f32, s: &str, spacing: f32) -> f32 {
        if self.text_w(f, size, s, spacing) <= maxw { return self.text(f, size, x, y, rgb, a, s, spacing); }
        let chars: Vec<char> = s.chars().collect();
        for n in (1..chars.len()).rev() {
            let t: String = chars[..n].iter().collect::<String>().trim_end().to_string() + "…";
            if self.text_w(f, size, &t, spacing) <= maxw { return self.text(f, size, x, y, rgb, a, &t, spacing); }
        }
        0.0
    }

    /// Altura da tinta acima da linha de base (acentos de maiúsculas incluídos).
    pub fn text_top(&mut self, f: usize, size: f32, s: &str) -> f32 {
        let k = size / SDF_BASE;
        let mut top = 0.0f32;
        for cp in s.chars() {
            if let Some(g) = self.glyph(f, cp) { if g.w > 0.0 { top = top.max(-g.iy0 * k); } }
        }
        top
    }

    fn wrap_line(&mut self, f: usize, size: f32, x: f32, y: f32, lh: f32, idx: usize, extra: &mut f32, rgb: u32, a: f32, line: &str, maxw: f32, fit: bool) {
        if idx > 0 {
            let need = self.text_top(f, size, line) + size * 0.06;
            if need > lh { *extra += need - lh; }
        }
        let yy = y + idx as f32 * lh + *extra;
        if fit { self.text_fit(f, size, x, yy, maxw, rgb, a, line, 0.0); } else { self.text(f, size, x, yy, rgb, a, line, 0.0); }
    }

    /// Texto quebrado em linhas; a linha seguinte desce o que precisar para o acento não invadir a de cima.
    pub fn text_wrap(&mut self, f: usize, size: f32, x: f32, y: f32, lh: f32, maxw: f32, rgb: u32, a: f32, s: &str, max_lines: usize) -> usize {
        let mut lines = 0usize;
        let mut extra = 0.0f32;
        self.wrap_h = 0.0;
        for (pi, para) in s.split('\n').enumerate() {
            if lines >= max_lines { break; }
            let _ = pi;
            let mut line = String::new();
            for word in para.split(' ').filter(|w| !w.is_empty()) {
                let test = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if !line.is_empty() && self.text_w(f, size, &test, 0.0) > maxw {
                    if lines == max_lines - 1 {
                        self.wrap_line(f, size, x, y, lh, lines, &mut extra, rgb, a, &test, maxw, true);
                        lines += 1;
                        self.wrap_h = (lines - 1) as f32 * lh + extra;
                        return lines;
                    }
                    self.wrap_line(f, size, x, y, lh, lines, &mut extra, rgb, a, &line, maxw, false);
                    lines += 1;
                    line = word.to_string();
                } else {
                    line = test;
                }
            }
            if !line.is_empty() && lines < max_lines {
                self.wrap_line(f, size, x, y, lh, lines, &mut extra, rgb, a, &line, maxw, true);
                lines += 1;
            }
        }
        self.wrap_h = if lines > 0 { (lines - 1) as f32 * lh + extra } else { 0.0 };
        lines
    }

    pub fn text_wrap_h(&self) -> f32 { self.wrap_h }

    pub fn text_lines(&mut self, f: usize, size: f32, maxw: f32, s: &str, max_lines: usize) -> usize {
        let was = self.dbg_on;
        self.dbg_on = false;
        let n = self.text_wrap(f, size, 0.0, 0.0, 0.0, maxw, 0, 0.0, s, max_lines);
        self.dbg_on = was;
        n
    }

    // ---------- checagem de layout (testes) ----------
    pub fn debug_layout(&mut self, on: bool) { self.dbg_on = on; self.dbg.clear(); self.dbg_layer = 0; }
    pub fn debug_layer(&mut self, l: u8) { self.dbg_layer = l; }
    pub fn debug_boxes(&self) -> &[LayoutBox] { &self.dbg }
    pub fn debug_box(&mut self, mut x: f32, mut y: f32, mut w: f32, mut h: f32, what: &str, kind: u8) {
        if !self.dbg_on || self.dbg.len() >= 256 { return; }
        if self.clip_on {
            let (x1, y1) = ((x + w).min(self.clip_r[2]), (y + h).min(self.clip_r[3]));
            x = x.max(self.clip_r[0]);
            y = y.max(self.clip_r[1]);
            w = x1 - x;
            h = y1 - y;
        }
        if w <= 0.0 || h <= 0.0 { return; }
        self.dbg.push(LayoutBox { x, y, w, h, kind, layer: self.dbg_layer, what: what.chars().take(47).collect() });
    }

    /// Lê a tela atual (testes e miniaturas).
    pub fn read_rgba(&self, w: i32, h: i32) -> Vec<u8> {
        let mut px = vec![0u8; (w * h * 4) as usize];
        unsafe {
            self.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            self.gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px)));
        }
        // de baixo para cima -> de cima para baixo
        let row = (w * 4) as usize;
        let mut out = vec![0u8; px.len()];
        for y in 0..h as usize { out[y * row..(y + 1) * row].copy_from_slice(&px[(h as usize - 1 - y) * row..(h as usize - y) * row]); }
        out
    }
}

/// SDF a partir do desenho em alta resolução: distância exata (Felzenszwalb) e redução 4x.
/// Sai igual para qualquer fonte e não erra em letras com contornos sobrepostos.
fn make_sdf(cov: &[u8], cw: i32, ch: i32, x0: i32, y0: i32) -> (Vec<u8>, i32, i32, i32, i32) {
    let up = SDF_UP;
    let ax0 = (x0 as f32 / up as f32).floor() as i32 * up;
    let ay0 = (y0 as f32 / up as f32).floor() as i32 * up;
    let pad = SDF_PAD * up;
    let x1 = x0 + cw;
    let y1 = y0 + ch;
    let big_w = ((x1 - ax0 + up - 1) / up) * up + 2 * pad;
    let big_h = ((y1 - ay0 + up - 1) / up) * up + 2 * pad;
    let n = (big_w * big_h) as usize;
    let mut inside = vec![0f32; n];
    let mut outside = vec![0f32; n];
    let ox = pad + x0 - ax0;
    let oy = pad + y0 - ay0;
    for i in 0..n { inside[i] = 0.0; outside[i] = 1e20; }
    for yy in 0..ch {
        for xx in 0..cw {
            if cov[(yy * cw + xx) as usize] >= 128 {
                let k = ((oy + yy) * big_w + ox + xx) as usize;
                outside[k] = 0.0;
                inside[k] = 1e20;
            }
        }
    }
    edt_2d(&mut outside, big_w as usize, big_h as usize);
    edt_2d(&mut inside, big_w as usize, big_h as usize);
    let (w, h) = (big_w / up, big_h / up);
    let mut sdf = vec![0u8; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0f32;
            for j in 0..up {
                for i in 0..up {
                    let k = ((y * up + j) * big_w + x * up + i) as usize;
                    acc += if inside[k] > 0.0 { inside[k].sqrt() - 0.5 } else { -(outside[k].sqrt() - 0.5) };
                }
            }
            let dist = acc / (up * up) as f32 / up as f32;
            sdf[(y * w + x) as usize] = (128.0 + dist * SDF_SCALE).clamp(0.0, 255.0) as u8;
        }
    }
    (sdf, w, h, ax0 / up - SDF_PAD, ay0 / up - SDF_PAD)
}

fn edt_1d(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32], n: usize) {
    let mut k = 0usize;
    v[0] = 0;
    z[0] = -1e20;
    z[1] = 1e20;
    for q in 1..n {
        let qf = q as f32;
        let calc = |vk: usize| { let vf = vk as f32; ((f[q] + qf * qf) - (f[vk] + vf * vf)) / (2.0 * qf - 2.0 * vf) };
        let mut s = calc(v[k]);
        while s <= z[k] { k -= 1; s = calc(v[k]); }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = 1e20;
    }
    k = 0;
    for (q, dist) in d.iter_mut().enumerate().take(n) {
        while z[k + 1] < q as f32 { k += 1; }
        let dq = q as f32 - v[k] as f32;
        *dist = dq * dq + f[v[k]];
    }
}

fn edt_2d(grid: &mut [f32], w: usize, h: usize) {
    let n = w.max(h);
    let mut f = vec![0f32; n];
    let mut d = vec![0f32; n];
    let mut z = vec![0f32; n + 1];
    let mut v = vec![0usize; n];
    for x in 0..w {
        for y in 0..h { f[y] = grid[y * w + x]; }
        edt_1d(&f, &mut d, &mut v, &mut z, h);
        for y in 0..h { grid[y * w + x] = d[y]; }
    }
    for y in 0..h {
        f[..w].copy_from_slice(&grid[y * w..(y + 1) * w]);
        edt_1d(&f, &mut d, &mut v, &mut z, w);
        grid[y * w..(y + 1) * w].copy_from_slice(&d[..w]);
    }
}
