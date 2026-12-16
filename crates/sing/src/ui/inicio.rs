//! Tela Início: carrossel de recomendações e as fileiras (plataformas, recentes, mais jogados).
use super::*;

impl Central {
    fn draw_hero(&mut self, g: &mut Gfx, y0: f32, hh: f32) {
        let u = self.u;
        let a = ease_out((self.t - self.screen_t) / 0.5) as f32;
        let fz = |s: &Self, i: usize| s.pad_mode && s.zone == Z_HERO && s.zone_idx[Z_HERO] == i;
        if self.recs.is_empty() {
            let x = self.padl;
            self.mono_label(g, x, y0 + 26.0 * u, if self.order_all.is_empty() { "SUA CENTRAL · NENHUM JOGO AINDA" } else { "SUA CENTRAL" }, self.accent, a);
            let (l1, l2) = if self.scanning { ("PROCURANDO", "SEUS JOGOS") } else { ("BEM-VINDO", "À SING ARCADE") };
            let rise = (1.0 - a) * 14.0 * u;
            g.text(F_TITLE, 58.0 * u, x, y0 + 86.0 * u + rise, TEXT, a, l1, 0.0);
            let l2y = y0 + 86.0 * u + (60.0 * u).max(g.text_top(F_TITLE, 58.0 * u, l2) + 4.0 * u);
            g.text(F_TITLE, 58.0 * u, x, l2y + rise, TEXT, a, l2, 0.0);
            g.text_outline(F_TITLE, 150.0 * u, self.w * 0.56, y0 + 160.0 * u, 1.2 * u, LINE, a, "JOGAR", 0.0);
            let msg = if cfg!(feature = "kms") {
                "Copie seus jogos para a pasta roms do cartão (partição SING_DADOS, abre em qualquer PC), uma pasta por console (snes, nes, gba, psx, n64, psp…).".to_string()
            } else {
                format!("Coloque seus jogos em {}, uma pasta por console (snes, nes, gba, ps1, n64, psp…).", self.rom_dir)
            };
            let ty = l2y + 30.0 * u;
            g.text_wrap(F_TEXT, 12.5 * u, x, ty, 17.0 * u, self.w * 0.5, SOFT, a, &msg, 3);
            let by = (y0 + hh - 44.0 * u).max(ty + g.text_wrap_h() + 18.0 * u);
            let (f0, f1) = (fz(self, 0), fz(self, 1));
            if cfg!(feature = "kms") {
                // no portátil a pasta é fixa (cartão): só procurar de novo
                self.btn_outline(g, x, by, 150.0 * u, 36.0 * u, "Procurar de novo", f0 || f1, A::Rescan, 0, a);
            } else {
                self.btn_outline(g, x, by, 150.0 * u, 36.0 * u, "Trocar pasta", f0, A::Pick, 0, a);
                self.btn_outline(g, x + 160.0 * u, by, 150.0 * u, 36.0 * u, "Procurar de novo", f1, A::Rescan, 0, a);
            }
            return;
        }
        let (gi, label) = self.recs[self.hero_i];
        let Some(gm) = self.games.get(gi).cloned() else { return };
        let k = ease_out((self.t - self.hero_t) / 0.6) as f32;
        // fundo: tela do jogo (ou a capa) escurecida à direita
        let mut snap = self.covers.get(&cover_path(&self.data, &gm, true), 320, 240, self.t);
        if snap.is_none() { snap = self.covers.get(&cover_path(&self.data, &gm, false), 240, 336, self.t); }
        let (bx, by) = (self.w * 0.36, self.tb);
        let (bw, bh) = (self.w - bx, y0 + hh + 10.0 * u - self.tb);
        if let Some((t, fade)) = snap { g.image_fill(&t, bx, by, bw, bh, 0.55 * fade * k); }
        g.glow(bx + bw * 0.6, by + bh * 0.5, bw * 0.7, SYSTEMS[gm.sys].accent, 0.14 * k);
        g.rect_hgrad(bx, by, bw * 0.55, bh, BG, 1.0, BG, 0.0);
        g.rect_vgrad(bx, by + bh * 0.6, bw, bh * 0.4, BG, 0.0, BG, 1.0);
        // capa à direita
        let ch = hh - 26.0 * u;
        let cw = ch * 0.71;
        let cx = self.w - self.padr - cw - 10.0 * u + (1.0 - k) * 24.0 * u;
        let hf = self.pad_mode && self.zone == Z_HERO;
        self.draw_cover(g, gi, cx, y0 + 8.0 * u, cw, ch, k, hf, 1.0);
        // texto
        let x = self.padl;
        let maxw = cx - self.padl - 40.0 * u;
        let lab = format!("{label}  ·  {}/{}", self.hero_i + 1, self.recs.len());
        self.mono_label(g, x, y0 + 24.0 * u, &lab, SYSTEMS[gm.sys].accent, k);
        let up = upper(&gm.title);
        let mut fs = 50.0 * u;
        while fs > 28.0 * u && g.text_w(F_TITLE, fs, &up, 0.0) > maxw * 1.9 { fs -= 2.0 * u; }
        while fs > 26.0 * u {
            g.text_wrap(F_TITLE, fs, 0.0, 0.0, fs, maxw, 0, 0.0, &up, 2);
            if 34.0 * u + fs + g.text_wrap_h() + 22.0 * u + 14.0 * u <= hh - 46.0 * u { break; }
            fs -= 2.0 * u;
        }
        let rise = (1.0 - k) * 16.0 * u;
        g.text_wrap(F_TITLE, fs, x, y0 + 34.0 * u + fs + rise, fs, maxw, TEXT, k, &up, 2);
        let my = y0 + 34.0 * u + fs + g.text_wrap_h() + 22.0 * u;
        let sd = &SYSTEMS[gm.sys];
        let meta = if gm.seconds > 0 { format!("{}  ·  {} jogadas  ·  {} sessões", sd.name, fmt_duration(gm.seconds), gm.sessions) }
            else { format!("{}  ·  {}  ·  ainda não jogado", sd.name, sd.maker) };
        g.text(F_TEXT, 13.0 * u, x, my, SOFT, k, &meta, 0.0);
        let by2 = (y0 + hh - 46.0 * u).max(my + 14.0 * u);
        let (f0, f1) = (fz(self, 0), fz(self, 1));
        self.btn_primary(g, x, by2, 118.0 * u, 38.0 * u, "Jogar", f0, A::HeroPlay, gi, k);
        self.btn_outline(g, x + 130.0 * u, by2, 136.0 * u, 38.0 * u, "Ver no painel", f1, A::HeroPanel, gm.sys, k);
        for i in 0..self.recs.len() {
            let (dx, dy) = (x + 290.0 * u + i as f32 * 20.0 * u, by2 + 16.0 * u);
            g.para(dx, dy, 14.0 * u, 5.0 * u, 2.0 * u, if i == self.hero_i { sd.accent } else { LINE }, k);
            self.hit(dx - 3.0 * u, dy - 10.0 * u, 20.0 * u, 25.0 * u, A::HeroDot, i);
        }
        self.hit(self.padl, y0, cx - self.padl, hh - 50.0 * u, A::HeroDrag, gi);
    }

    fn row_scroll_update(&mut self, z: usize, item_w: f32, n: usize, view_w: f32) {
        let maxs = (n as f32 * item_w - view_w).max(0.0);
        let dt = self.dt as f32;
        let dragging = self.tc.down && matches!((self.tc_target, z), (Tg::RowPlat, Z_PLAT) | (Tg::RowRecent, Z_RECENT) | (Tg::RowPlayed, Z_TOP));
        if !dragging {
            if self.pad_mode && self.zone == z {
                let fx = self.zone_idx[z] as f32 * item_w;
                let mut want = self.row_x[z];
                if fx - want < 0.0 { want = fx; }
                if fx + item_w - want > view_w { want = fx + item_w - view_w; }
                self.row_x[z] = approach(self.row_x[z], want, dt, 14.0);
                if (self.row_x[z] - want).abs() > 0.5 { self.wake(0.05); }
            } else if self.row_vel[z].abs() > 1.0 {
                self.row_x[z] += self.row_vel[z] * dt;
                self.row_vel[z] *= (-dt * 4.5).exp();
                self.wake(0.05);
            }
        }
        if self.row_x[z] < 0.0 { self.row_x[z] = approach(self.row_x[z], 0.0, dt, 16.0); self.row_vel[z] = 0.0; self.wake(0.05); }
        if self.row_x[z] > maxs { self.row_x[z] = approach(self.row_x[z], maxs, dt, 16.0); self.row_vel[z] = 0.0; self.wake(0.05); }
    }

    pub(super) fn draw_home(&mut self, g: &mut Gfx) {
        let u = self.u;
        let (w, h, tb) = (self.w, self.h, self.tb);
        let a = ease_out((self.t - self.screen_t) / 0.45) as f32;
        let mut y = tb + 8.0 * u - self.home_scroll;
        let hh = if h / u < 380.0 { 214.0 * u } else { 232.0 * u };
        g.clip(0.0, tb, w, h - tb);
        self.draw_hero(g, y, hh);
        y += hh + 30.0 * u;
        // plataformas
        if !self.plat_list.is_empty() {
            self.section_title(g, y, "SUAS PLATAFORMAS", Some(if self.touch_ui { "TOQUE PARA ABRIR O PAINEL" } else if cfg!(feature = "kms") { "APERTE A PARA ABRIR O PAINEL" } else { "CLIQUE PARA ABRIR O PAINEL" }), a);
            y += 14.0 * u;
            let (cw, ch, gap) = (176.0 * u, 86.0 * u, 12.0 * u);
            let n = self.plat_list.len();
            self.row_scroll_update(Z_PLAT, cw + gap, n, w - self.padl - self.padr);
            self.hit(0.0, y, w, ch + 8.0 * u, A::Drag, 1);
            for i in 0..n {
                let x = self.padl + i as f32 * (cw + gap) - self.row_x[Z_PLAT];
                if x > w || x + cw < 0.0 { continue; }
                let s = self.plat_list[i];
                let sd = &SYSTEMS[s];
                let ia = a * ease_out((self.t - self.screen_t - 0.05 * i as f64) / 0.4) as f32;
                g.rect(x, y, cw, ch, SURF, ia);
                g.clip(x.max(0.0), y, cw, ch);
                g.quad(x + cw * 0.55, y, x + cw, y, x + cw, y + ch, x + cw * 0.85, y + ch, sd.accent, ia * 0.16);
                g.quad(x + cw * 0.72, y, x + cw, y, x + cw, y + ch * 0.6, x + cw * 0.95, y + ch * 0.6, sd.accent, ia * 0.12);
                g.clip(0.0, tb, w, h - tb);
                let meta = format!("{} · {} · {}", upper(sd.maker), sd.year, sd.gen);
                g.text(F_MONO, 8.0 * u, x + 13.0 * u, y + 19.0 * u, MUTED, ia, &meta, 1.4 * u);
                g.text_fit(F_TITLE, 21.0 * u, x + 13.0 * u, y + 46.0 * u, cw - 26.0 * u, TEXT, ia, &upper(sd.name), 0.0);
                let c = self.count_by_sys[s];
                g.text(F_TEXT, 11.5 * u, x + 13.0 * u, y + 71.0 * u, SOFT, ia, &format!("{c} {}", if c == 1 { "jogo" } else { "jogos" }), 0.0);
                let inst = self.core_installed(self.core_id(s)).is_some();
                let rt = self.rating(sd.weight);
                let badge = if inst { ["LISO", "COM AJUSTES", "PESADO"][rt.clamp(0, 2) as usize] } else { "BAIXA NO 1º JOGO" };
                let bc = if inst { [GREEN, YELLOW, RED][rt.clamp(0, 2) as usize] } else { MUTED };
                let bw = g.text_w(F_MONO, 7.5 * u, badge, 1.2 * u) + 22.0 * u;
                g.stroke_rect(x + cw - bw - 10.0 * u, y + ch - 25.0 * u, bw, 16.0 * u, 0.8 * u, bc, ia);
                Self::diamond(g, x + cw - bw - 2.0 * u, y + ch - 17.0 * u, 2.6 * u, bc, ia);
                g.text(F_MONO, 7.5 * u, x + cw - bw + 4.0 * u, y + ch - 14.0 * u, bc, ia, badge, 1.2 * u);
                if self.pad_mode && self.zone == Z_PLAT && self.zone_idx[Z_PLAT] == i {
                    g.stroke_rect(x - 3.0 * u, y - 3.0 * u, cw + 6.0 * u, ch + 6.0 * u, 1.6 * u, self.accent, ia);
                }
                self.hit(x, y, cw, ch, A::Platform, s);
            }
            y += ch + 36.0 * u;
        }
        // chegaram agora / mais jogados
        for pass in 0..2 {
            let list = if pass == 1 { self.played.clone() } else { self.recent.clone() };
            let z = if pass == 1 { Z_TOP } else { Z_RECENT };
            if list.is_empty() { continue; }
            self.section_title(g, y, if pass == 1 { "MAIS JOGADOS" } else { "CHEGARAM AGORA" }, Some(if pass == 1 { "TEMPO DE JOGO" } else { "ÚLTIMOS ADICIONADOS" }), a);
            y += 14.0 * u;
            let (cw, ch, gap) = (96.0 * u, 134.0 * u, 14.0 * u);
            self.row_scroll_update(z, cw + gap, list.len(), w - self.padl - self.padr);
            self.hit(0.0, y, w, ch + 30.0 * u, A::Drag, 10 + z);
            for (i, &gi) in list.iter().enumerate() {
                let x = self.padl + i as f32 * (cw + gap) - self.row_x[z];
                if x > w || x + cw < 0.0 { continue; }
                let ia = a * ease_out((self.t - self.screen_t - 0.04 * i as f64 - 0.1) / 0.4) as f32;
                let f = self.pad_mode && self.zone == z && self.zone_idx[z] == i;
                self.draw_cover(g, gi, x, y, cw, ch, ia, f, 1.0);
                let Some(gm) = self.games.get(gi) else { continue };
                let sub = if pass == 1 { fmt_duration(gm.seconds) } else { SYSTEMS[gm.sys].name.to_string() };
                g.text_fit(F_TEXT, 11.0 * u, x, y + ch + 15.0 * u, cw, TEXT, ia, &gm.title, 0.0);
                g.text_fit(F_MONO, 8.0 * u, x, y + ch + 27.0 * u, cw, MUTED, ia, &sub, u);
                self.hit(x, y, cw, ch + 30.0 * u, A::Game, gi);
            }
            y += ch + 52.0 * u;
        }
        // números
        if !self.order_all.is_empty() {
            let total: i64 = self.games.iter().map(|g| g.seconds).sum();
            let v = [self.order_all.len().to_string(), self.plat_list.len().to_string(), fmt_duration(total)];
            let l = ["JOGOS", "PLATAFORMAS", "TEMPO JOGADO"];
            let mut x = self.padl;
            for i in 0..3 {
                self.mono_label(g, x, y, l[i], MUTED, a);
                g.text(F_TITLE, 30.0 * u, x, y + 36.0 * u, TEXT, a, &v[i], 0.0);
                x += g.text_w(F_MONO, 9.5 * u, l[i], 2.2 * u).max(g.text_w(F_TITLE, 30.0 * u, &v[i], 0.0)) + 36.0 * u;
            }
            y += 60.0 * u;
        }
        g.noclip();
        self.home_content_h = y + self.home_scroll - tb;
    }

    pub(super) fn update_home_scroll(&mut self) {
        let maxs = (self.home_content_h - (self.h - self.tb) + 10.0 * self.u).max(0.0);
        let dt = self.dt as f32;
        if !(self.tc.down && self.tc_target == Tg::Page) {
            if self.home_vel.abs() > 1.0 { self.home_scroll += self.home_vel * dt; self.home_vel *= (-dt * 4.0).exp(); self.wake(0.05); }
            if self.home_scroll < 0.0 { self.home_scroll = approach(self.home_scroll, 0.0, dt, 16.0); self.home_vel = 0.0; self.wake(0.05); }
            if self.home_scroll > maxs { self.home_scroll = approach(self.home_scroll, maxs, dt, 16.0); self.home_vel = 0.0; self.wake(0.05); }
        }
    }
}
