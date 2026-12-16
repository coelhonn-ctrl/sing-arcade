//! Painel estilo console: os jogos de uma plataforma numa fileira, com o selecionado em destaque.
use super::*;

impl Central {
    pub(super) fn panel_geom(&self) -> (f32, f32, f32) {
        let ch = 142.0 * self.u;
        let cw = ch * 0.71;
        (ch, cw, cw * 0.86 + 14.0 * self.u)
    }

    pub(super) fn draw_panel(&mut self, g: &mut Gfx) {
        let Some(s) = self.cur_sys() else { return };
        let u = self.u;
        let (w, h, tb) = (self.w, self.h, self.tb);
        let sd = &SYSTEMS[s];
        let a = ease_out((self.t - self.screen_t) / 0.45) as f32;
        let n_sys = self.order_sys.len();
        let gi = self.order_sys.get(self.panel_sel).copied();
        let gm = gi.and_then(|i| self.games.get(i).cloned());
        if let Some(gm) = &gm {
            let mut bg = self.covers.get(&cover_path(&self.data, gm, true), 320, 240, self.t);
            if bg.is_none() { bg = self.covers.get(&cover_path(&self.data, gm, false), 240, 336, self.t); }
            let k = ease_out((self.t - self.panel_sel_t) / 0.7) as f32;
            let zoom = 1.06 - 0.06 * k;
            let (bx, bw) = (w * 0.3, w * 0.7);
            if let Some((t, fade)) = bg {
                g.image_fill(&t, bx - bw * (zoom - 1.0) / 2.0, tb - (h - tb) * (zoom - 1.0) / 2.0, bw * zoom, (h - tb) * zoom, 0.5 * fade * k * a);
            } else {
                g.circle(w * 0.72, h * 0.5, h * 0.36, mix_rgb(sd.accent, GREEN, 0.5), 0.35 * a * k);
                for i in 0..12 { g.rect(bx, h * 0.55 + i as f32 * 14.0 * u, bw, 3.0 * u + i as f32 * 0.3 * u, BG, 0.6 * a); }
            }
            g.glow(w * 0.7, h * 0.45, w * 0.5, sd.accent, 0.13 * a);
            g.rect_hgrad(bx, tb, bw * 0.6, h - tb, BG, 1.0, BG, 0.0);
            g.rect_vgrad(0.0, h * 0.55, w, h * 0.45, BG, 0.0, BG, 0.92);
            if k < 1.0 { self.wake(0.05); }
        }
        let x = self.padl;
        let y = tb + 64.0 * u;
        let up = upper(sd.name);
        let rise = (1.0 - a) * 14.0 * u;
        let meta = format!("{n_sys} {}  ·  {}  ·  {}", if n_sys == 1 { "JOGO" } else { "JOGOS" }, upper(sd.maker), sd.year);
        let room = w - self.padr - 112.0 * u - 16.0 * u - x - 18.0 * u - g.text_w(F_MONO, 9.5 * u, &meta, 2.2 * u);
        let mut ns = 56.0 * u;
        while ns > 30.0 * u && g.text_w(F_TITLE, ns, &up, 0.0) > room { ns -= 2.0 * u; }
        let nw = g.text(F_TITLE, ns, x, y + rise, TEXT, a, &up, 0.0);
        g.text(F_MONO, 9.5 * u, x + nw + 18.0 * u, y - 4.0 * u, SOFT, a, &meta, 2.2 * u);
        let pf = self.pad_mode && self.panel_btn == 2;
        self.btn_outline(g, w - self.padr - 112.0 * u, tb + 22.0 * u, 112.0 * u, 34.0 * u, "Ver mais  →", pf, A::Catalog, 0, a);
        let lab = format!("RECENTES PRIMEIRO, DEPOIS ORDEM DE CHEGADA  ·  {} DE {n_sys}", if n_sys > 0 { self.panel_sel + 1 } else { 0 });
        Self::diamond(g, x + 3.5 * u, y + 19.0 * u, 3.5 * u, sd.accent, a);
        self.mono_label(g, x + 14.0 * u, y + 22.5 * u, &lab, SOFT, a);
        // fileira: o focado maior, os outros menores e mais apagados
        let ry = y + 34.0 * u;
        let (ch, cw, step) = self.panel_geom();
        let want = self.panel_sel as f32 * step;
        if !(self.tc.down && self.tc_target == Tg::Panel) {
            self.panel_x = approach(self.panel_x, want, self.dt as f32, 13.0);
            if (self.panel_x - want).abs() > 0.5 { self.wake(0.05); }
        }
        self.hit(0.0, ry, w, ch, A::Drag, 2);
        let pos = x - self.panel_x;
        for i in 0..n_sys {
            let fi = i as f32;
            let d = (fi * step - self.panel_x).abs() / step;
            let sc = if d < 1.0 { 1.0 - 0.14 * d } else { 0.86 };
            let (cwi, chi) = (cw * sc, ch * sc);
            let mut px = pos + fi * step + if i > 0 { (cw - cw * 0.86) * ((fi * step - self.panel_x) / step + 1.0).min(1.0) } else { 0.0 };
            if fi * step < self.panel_x { px = pos + fi * step; }
            if px > w + 10.0 || px + cwi < -10.0 { continue; }
            let ia = a * if d < 1.0 { 1.0 - 0.35 * d } else { 0.65 };
            let gi2 = self.order_sys[i];
            self.draw_cover(g, gi2, px, ry + (ch - chi), cwi, chi, ia, i == self.panel_sel, (1.0 - d).max(0.0));
            self.hit(px, ry + (ch - chi), cwi, chi, A::PanelGame, i);
        }
        let (Some(gm), Some(gi)) = (gm, gi) else { return };
        let k = ease_out((self.t - self.panel_sel_t) / 0.4) as f32;
        let ty = ry + ch + 46.0 * u;
        let tup = upper(&gm.title);
        let right_col = w - self.padr - 270.0 * u;
        let mut fs = 38.0 * u;
        while fs > 22.0 * u && g.text_w(F_TITLE, fs, &tup, 0.0) > right_col - x { fs -= 2.0 * u; }
        g.text_fit(F_TITLE, fs, x, ty + (1.0 - k) * 10.0 * u, right_col - x, TEXT, a * k, &tup, 0.0);
        let cdef = self.lib.core_for(s);
        let cp = self.core_installed(cdef.plat_id());
        // jogo da loja ou app do celular roda fora da central: não dá para medir o tempo daqui
        let tempo = if crate::systems::is_native(s) { "fora da central".to_string() } else { fmt_duration(gm.seconds) };
        let v = [tempo, fmt_date(gm.added), gm.sessions.to_string(), cdef.label.to_string()];
        let lb = ["TEMPO JOGADO", "CHEGOU EM", "SESSÕES", "RODA COM"];
        let mut sx = x;
        let sy = ty + 26.0 * u;
        for i in 0..4 {
            self.mono_label(g, sx, sy, lb[i], MUTED, a * k);
            let mut tw = g.text(F_TEXT, 14.0 * u, sx, sy + 20.0 * u, TEXT, a * k, &v[i], 0.0);
            if i == 3 {
                let b = match &cp { Some(p) if self.core_embedded(p) => "EMBUTIDO", Some(_) => "INSTALADO", None => "BAIXA AO JOGAR" };
                let bc = if cp.is_some() { GREEN } else { YELLOW };
                let bw = g.text_w(F_MONO, 7.5 * u, b, u) + 12.0 * u;
                g.stroke_rect(sx + tw + 8.0 * u, sy + 7.0 * u, bw, 15.0 * u, 0.8 * u, bc, a * k);
                g.text(F_MONO, 7.5 * u, sx + tw + 14.0 * u, sy + 18.0 * u, bc, a * k, b, u);
                tw += bw + 8.0 * u;
            }
            sx += tw.max(g.text_w(F_MONO, 9.5 * u, lb[i], 2.2 * u)) + 30.0 * u;
            if sx > right_col - 40.0 * u { break; }
        }
        let mut ly = sy + 40.0 * u;
        if let Some(b) = sd.bios { g.text_fit(F_TEXT, 10.5 * u, x, ly, right_col - x, YELLOW, a * k, b, 0.0); ly += 16.0 * u; }
        if cfg!(target_os = "android") {
            if let Some(av) = crate::externos::aviso_celular(sd.id) { g.text_fit(F_TEXT, 10.5 * u, x, ly, right_col - x, RED, a * k, &format!("Não recomendado no celular: {av}"), 0.0); }
        }
        let pf = self.pad_mode && self.panel_btn == 1;
        self.btn_primary(g, right_col + 20.0 * u, ty - 26.0 * u, 118.0 * u, 40.0 * u, "Jogar", pf, A::Play, gi, a);
        self.btn_outline(g, right_col + 148.0 * u, ty - 26.0 * u, 122.0 * u, 40.0 * u, "Catálogo", false, A::Catalog, 0, a);
    }
}
