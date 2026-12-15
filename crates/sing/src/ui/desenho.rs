//! Desenhos reutilizáveis: logo, ícones, capas e botões.
// desenho: posição, tamanho, cor e opacidade soltos, como no Gfx
#![allow(clippy::too_many_arguments)]
use super::*;

fn hash_str(s: &str) -> u32 { let mut h: u32 = 2166136261; for b in s.bytes() { h = (h ^ b as u32).wrapping_mul(16777619); } h }

impl Central {
    pub(super) fn logo(&self, g: &mut Gfx, x: f32, y: f32, size: f32, col: u32, a: f32) {
        const PX: [(u8, u8); 22] = [(2,2),(4,2),(6,2),(8,2),(10,2),(0,4),(2,4),(0,6),(2,6),(2,8),(4,8),(6,8),(8,8),(8,10),(10,10),(8,12),(10,12),(0,14),(2,14),(4,14),(6,14),(8,14)];
        let c = size / 16.0;
        for (i, &(px, py)) in PX.iter().enumerate() {
            let mut k = ease_out((self.t - 0.05 * i as f64 - 0.1) / 0.3) as f32;
            if self.t > 2.0 { k = 1.0; }
            g.rect(x + px as f32 * c, y + py as f32 * c, 2.0 * c, 2.0 * c, col, a * k);
        }
        let blink = 0.75 + 0.25 * (self.t * 1.6).cos() as f32;
        g.rect(x + 14.0 * c, y, 2.0 * c, 2.0 * c, 0xFFFFFF, a * blink);
    }

    pub(super) fn diamond(g: &mut Gfx, cx: f32, cy: f32, r: f32, col: u32, a: f32) { g.quad(cx, cy - r, cx + r, cy, cx, cy + r, cx - r, cy, col, a); }

    pub(super) fn gear(g: &mut Gfx, cx: f32, cy: f32, r: f32, col: u32, a: f32) {
        for i in 0..8 {
            let ang = i as f32 * std::f32::consts::PI / 4.0;
            let (ca, sa) = (ang.cos(), ang.sin());
            let (w, r0, r1) = (r * 0.22, r * 0.62, r);
            let (px, py) = (-sa, ca);
            g.quad(cx + ca * r0 + px * w, cy + sa * r0 + py * w, cx + ca * r1 + px * w * 0.8, cy + sa * r1 + py * w * 0.8,
                   cx + ca * r1 - px * w * 0.8, cy + sa * r1 - py * w * 0.8, cx + ca * r0 - px * w, cy + sa * r0 - py * w, col, a);
        }
        g.ring(cx, cy, r * 0.72, r * 0.2, col, a);
        g.ring(cx, cy, r * 0.3, r * 0.12, col, a);
    }

    fn play_icon(g: &mut Gfx, x: f32, y: f32, s: f32, col: u32, a: f32) { g.tri(x, y, x + s * 0.9, y + s / 2.0, x, y + s, col, a); }

    /// Capa desenhada em código (enquanto a real não chega ou se não existir).
    fn art_cover(gm: &Game, g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, a: f32) {
        let ac = SYSTEMS[gm.sys].accent;
        let hsh = hash_str(&gm.title);
        let top = mix_rgb(ac, 0x1A1530, 0.35);
        let bot = mix_rgb(ac, 0x0B0D12, 0.86);
        let mid = mix_rgb(top, bot, 0.6);
        g.rect_vgrad(x, y, w, h * 0.62, top, a, mid, a);
        g.rect_vgrad(x, y + h * 0.62, w, h * 0.38, mid, a, bot, a);
        g.clip(x, y, w, h);
        let sx = x + w * (0.3 + (hsh % 40) as f32 / 100.0);
        let sun = mix_rgb(0x7CFF6B, ac, ((hsh >> 8) % 100) as f32 / 100.0);
        g.circle(sx, y + h * 0.1, w * 0.26, sun, a);
        for i in 0..9 {
            let yy = y + h * 0.5 + i as f32 * h * 0.055;
            g.rect(x, yy, w, h * 0.012 + i as f32 * 0.4, BG, a * 0.55);
        }
        g.noclip();
        let up = upper(&gm.title);
        let fs = w * 0.13;
        let tw = g.text_w(F_TITLE, fs, &up, 0.0);
        if tw <= w * 0.86 { g.text(F_TITLE, fs, x + (w - tw) / 2.0, y + h * 0.86, TEXT, a, &up, 0.0); }
        else { g.text_wrap(F_TITLE, fs, x + w * 0.08, y + h * 0.74, fs * 1.05, w * 0.84, TEXT, a, &up, 2); }
    }

    pub(super) fn draw_cover(&mut self, g: &mut Gfx, gi: usize, x: f32, y: f32, w: f32, h: f32, a: f32, focus: bool, focus_k: f32) {
        let Some(gm) = self.games.get(gi) else { return };
        let p = cover_path(&self.data, gm, false);
        let got = self.covers.get(&p, 240, 336, self.t);
        let fade = got.map(|x| x.1).unwrap_or(0.0);
        if fade < 1.0 { Self::art_cover(gm, g, x, y, w, h, a); }
        if let Some((t, fade)) = got {
            g.rect(x, y, w, h, BG, a * fade);
            // capa inteira (sem cortar), centralizada, com o fundo preenchido pelo mesmo tom
            let (ta, ra) = (t.w as f32 / t.h as f32, w / h);
            if (ta - ra).abs() < 0.12 { g.image_fill(&t, x, y, w, h, a * fade); }
            else {
                g.image_fill(&t, x, y, w, h, a * fade * 0.25);
                let (mut dw, mut dh) = (w, h);
                if ta > ra { dh = w / ta; } else { dw = h * ta; }
                g.image(&t, x + (w - dw) / 2.0, y + (h - dh) / 2.0, dw, dh, a * fade);
            }
            if fade < 1.0 { self.wake(0.1); }
        }
        if focus {
            let u = self.u;
            g.stroke_rect(x - 3.0 * u, y - 3.0 * u, w + 6.0 * u, h + 6.0 * u, 1.6 * u, self.accent, a * focus_k);
            g.glow(x + w / 2.0, y + h / 2.0, w * 0.9, self.accent, a * 0.10 * focus_k);
        }
    }

    pub(super) fn btn_primary(&mut self, g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, label: &str, focus: bool, act: A, arg: usize, a: f32) {
        let u = self.u;
        let s = h * 0.32;
        g.para(x, y, w, h, s, self.accent, a);
        if focus { g.para_stroke(x - 3.0 * u, y - 3.0 * u, w + 6.0 * u, h + 6.0 * u, s, 1.4 * u, TEXT, a); }
        let tw13 = g.text_w(F_BOLD, 13.0 * u, label, 0.0);
        // rótulo longo em botão estreito: a letra diminui em vez de vazar
        let fs = (13.0 * u).min(13.0 * u * (w - 44.0 * u) / tw13.max(1.0)).max(9.0 * u);
        let tw = tw13 * fs / (13.0 * u);
        let ix = x + (w - tw - 16.0 * u) / 2.0;
        Self::play_icon(g, ix, y + h / 2.0 - 5.0 * u, 10.0 * u, BG, a);
        g.text_fit(F_BOLD, fs, ix + 16.0 * u, y + h / 2.0 + fs * 0.354, w - 32.0 * u, BG, a, label, 0.0);
        g.debug_box(x, y, w, h, label, 1);
        self.hit(x, y, w, h, act, arg);
    }

    pub(super) fn btn_outline(&mut self, g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, label: &str, focus: bool, act: A, arg: usize, a: f32) {
        let u = self.u;
        g.rect(x, y, w, h, BG, a * 0.55);
        g.stroke_rect(x, y, w, h, u, if focus { self.accent } else { LINE }, a);
        if focus { g.stroke_rect(x + u, y + u, w - 2.0 * u, h - 2.0 * u, 0.8 * u, self.accent, a * 0.6); }
        let tw = g.text_w(F_BOLD, 12.5 * u, label, 0.0);
        g.text(F_BOLD, 12.5 * u, x + (w - tw) / 2.0, y + h / 2.0 + 4.4 * u, TEXT, a, label, 0.0);
        g.debug_box(x, y, w, h, label, 1);
        self.hit(x, y, w, h, act, arg);
    }

    pub(super) fn mono_label(&self, g: &mut Gfx, x: f32, y: f32, s: &str, col: u32, a: f32) { g.text(F_MONO, 9.5 * self.u, x, y, col, a, s, 2.2 * self.u); }

    pub(super) fn section_title(&self, g: &mut Gfx, y: f32, title: &str, hint: Option<&str>, a: f32) {
        let u = self.u;
        g.text(F_TITLE, 22.0 * u, self.padl, y, TEXT, a, title, 0.3 * u);
        if let Some(h) = hint {
            let w = g.text_w(F_MONO, 9.0 * u, h, 2.0 * u);
            g.text(F_MONO, 9.0 * u, self.w - self.padr - w, y - 3.0 * u, MUTED, a, h, 2.0 * u);
        }
    }
}
