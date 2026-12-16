//! Catálogo estilo streaming: a grade de capas de uma plataforma.
use super::*;

impl Central {
    pub(super) fn draw_catalog(&mut self, g: &mut Gfx) {
        let Some(s) = self.cur_sys() else { return };
        let u = self.u;
        let (w, h, tb) = (self.w, self.h, self.tb);
        let sd = &SYSTEMS[s];
        let a = ease_out((self.t - self.screen_t) / 0.4) as f32;
        let x = self.padl;
        let y0 = tb + 50.0 * u;
        let gap = 16.0 * u;
        self.cat_cols = (((w - self.padl - self.padr + gap) / (92.0 * u + gap)) as usize).max(2);
        let cols = self.cat_cols;
        let cw = (w - self.padl - self.padr - (cols - 1) as f32 * gap) / cols as f32;
        let ch = cw * 1.4;
        let rowh = ch + 38.0 * u;
        let n_cat = self.order_cat.len();
        let rows = n_cat.div_ceil(cols);
        let view = h - y0 - 8.0 * u;
        let maxs = (rows as f32 * rowh + 20.0 * u - view).max(0.0);
        let dt = self.dt as f32;
        if self.pad_mode {
            let r = (self.cat_sel / cols) as f32;
            let mut want = self.cat_scroll;
            if r * rowh < want { want = r * rowh; }
            if r * rowh + rowh > want + view { want = r * rowh + rowh - view; }
            self.cat_scroll = approach(self.cat_scroll, want, dt, 14.0);
            if (self.cat_scroll - want).abs() > 0.5 { self.wake(0.05); }
        } else if !(self.tc.down && self.tc_target == Tg::Cat) && self.cat_vel.abs() > 1.0 {
            self.cat_scroll += self.cat_vel * dt;
            self.cat_vel *= (-dt * 4.0).exp();
            self.wake(0.05);
        }
        if self.cat_scroll < 0.0 { self.cat_scroll = approach(self.cat_scroll, 0.0, dt, 16.0); self.cat_vel = 0.0; self.wake(0.05); }
        if self.cat_scroll > maxs { self.cat_scroll = approach(self.cat_scroll, maxs, dt, 16.0); self.cat_vel = 0.0; self.wake(0.05); }
        g.glow(w * 0.8, tb, w * 0.5, sd.accent, 0.10 * a);
        g.clip(0.0, y0 - 6.0 * u, w, h - y0 + 6.0 * u);
        self.hit(0.0, y0, w, h - y0, A::Drag, 3);
        for i in 0..n_cat {
            let (r, c) = (i / cols, i % cols);
            let gx = x + c as f32 * (cw + gap);
            let gy = y0 + 8.0 * u + r as f32 * rowh - self.cat_scroll;
            if gy > h || gy + rowh < y0 - 10.0 { continue; }
            let ia = a * ease_out((self.t - self.screen_t - 0.02 * (i % 12) as f64) / 0.35) as f32;
            let gi = self.order_cat[i];
            let f = self.pad_mode && i == self.cat_sel;
            self.draw_cover(g, gi, gx, gy, cw, ch, ia, f, 1.0);
            let Some(gm) = self.games.get(gi) else { continue };
            g.text_fit(F_TEXT, 11.0 * u, gx, gy + ch + 15.0 * u, cw, TEXT, ia, &gm.title, 0.0);
            let sub = if self.cat_mode == 2 { fmt_duration(gm.seconds) } else if !gm.region.is_empty() { gm.region.clone() } else { sd.name.into() };
            g.text_fit(F_MONO, 8.0 * u, gx, gy + ch + 27.0 * u, cw, MUTED, ia, &sub, u);
            self.hit(gx, gy, cw, ch + 30.0 * u, A::CatGame, i);
        }
        g.noclip();
        g.rect_vgrad(0.0, tb, w, 56.0 * u, BG, 1.0, BG, 0.0);
        let tw = g.text(F_TITLE, 30.0 * u, x, tb + 40.0 * u, TEXT, a, &upper(sd.name), 0.0);
        g.text(F_MONO, 9.5 * u, x + tw + 12.0 * u, tb + 36.0 * u, SOFT, a, "·  CATÁLOGO", 2.2 * u);
        let modes = ["Recentes", "A–Z", "Mais jogados"];
        let mut bx = w - self.padr;
        for i in (0..3).rev() {
            let bw = g.text_w(F_TEXT, 11.5 * u, modes[i], 0.0) + 24.0 * u;
            bx -= bw;
            let on = self.cat_mode == i as i32;
            if on { g.para(bx, tb + 18.0 * u, bw, 26.0 * u, 4.0 * u, self.accent, a); }
            else { g.stroke_rect(bx, tb + 18.0 * u, bw, 26.0 * u, 0.8 * u, LINE, a); }
            g.text(F_TEXT, 11.5 * u, bx + 12.0 * u, tb + 35.5 * u, if on { BG } else { SOFT }, a, modes[i], 0.0);
            self.hit(bx, tb + 12.0 * u, bw, 38.0 * u, A::CatMode, i);
            bx -= 6.0 * u;
        }
        self.btn_outline(g, bx - 96.0 * u, tb + 18.0 * u, 90.0 * u, 26.0 * u, "←  Painel", false, A::BackPanel, 0, a);
    }
}
