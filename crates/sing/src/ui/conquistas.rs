//! Tela de conquistas (design aprovado: cartão do jogador à esquerda, filtros e medalhas à direita)
//! e o aviso de desbloqueio das conquistas da Sing Arcade.
use super::*;
use crate::cheevos::{self, View};
use crate::medal;

pub(super) const ACH_FILTERS: [&str; 6] = ["Todas", "Desbloqueadas", "Bloqueadas", "Raras", "Sing Arcade", "RetroAchievements"];
const RA_COLOR: u32 = 0x66C0F4;
const CHIP_H: f32 = 74.0;
const GAP: f32 = 10.0;

/// Geração de cada sistema para a conquista "Linha do tempo": 1 = 8 bits, 2 = 16 bits, 4 = 32 bits ou mais.
fn generation(id: &str) -> u8 {
    match id {
        "nes" | "sms" | "gb" | "gbc" | "gg" | "a2600" | "a5200" | "a7800" | "sg1000" | "coleco" | "intv" | "o2" | "vectrex" | "msx" | "c64" | "zx" | "cpc" | "pokemini" | "supervision" | "wswan" | "ngp" | "lynx" => 1,
        "snes" | "md" | "pce" | "pcecd" | "sgfx" | "segacd" | "neocd" | "amiga" | "atarist" | "32x" | "gba" | "vb" => 2,
        "ps1" | "n64" | "saturn" | "dc" | "psp" | "ps2" | "gc" | "wii" | "nds" | "3ds" | "3do" | "pcfx" | "jaguar" => 4,
        _ => 0,
    }
}

impl Central {
    pub(super) fn ach_refresh(&mut self) {
        let games: Vec<(String, String)> = self.games.iter().filter(|g| g.present).map(|g| (g.path.clone(), g.title.clone())).collect();
        let mut v = cheevos::views(&self.pdata, &games);
        // desbloqueadas primeiro (mais recentes no topo), depois as que faltam por jogo e pontos
        v.sort_by(|a, b| b.unlocked.cmp(&a.unlocked).then(b.when.cmp(&a.when)).then(a.sing.cmp(&b.sing).reverse()).then(a.game.cmp(&b.game)).then(b.points.cmp(&a.points)));
        self.ach_list = v;
        self.ach_queue = cheevos::queued(&self.pdata);
        self.ach_user = cheevos::load_account(&self.pdata).map(|a| a.user);
        self.ach_sel = self.ach_sel.min(self.ach_shown().len().saturating_sub(1));
    }

    fn ach_keep(&self, a: &View) -> bool {
        match self.ach_filter {
            1 => a.unlocked,
            2 => !a.unlocked,
            3 => cheevos::tier(a.points) >= 2,
            4 => a.sing,
            5 => !a.sing,
            _ => true,
        }
    }

    pub(super) fn ach_shown(&self) -> Vec<usize> {
        (0..self.ach_list.len()).filter(|&i| self.ach_keep(&self.ach_list[i])).collect()
    }

    /// Confere as conquistas da Sing com o que está na biblioteca e mostra as novas.
    pub(super) fn check_sing(&mut self) {
        let mut st = cheevos::Stats { played_games: 0, consoles: Default::default(), seconds: 0, library: 0, game_unlocks: 0, max_sessions: 0, max_game_seconds: 0, gens: 0 };
        // tempo jogado do perfil; o principal, sem registro próprio ainda, herda o histórico da biblioteca
        let own = crate::profiles::played(&self.pdata);
        let main = self.cur_profile().id == crate::profiles::MAIN;
        for g in self.games.iter().filter(|g| g.present) {
            st.library += 1;
            let (secs, sess, played) = match &own {
                Some(v) => match v.iter().find(|p| p.path == g.path) { Some(p) => (p.seconds, p.sessions, true), None => (0, 0, false) },
                None if main => (g.seconds, g.sessions, g.sessions > 0 || g.last_played > 0),
                None => (0, 0, false),
            };
            if played {
                st.played_games += 1;
                let id = SYSTEMS[g.sys].id;
                st.consoles.insert(id.to_string());
                st.gens |= generation(id);
            }
            st.seconds += secs;
            st.max_sessions = st.max_sessions.max(sess);
            st.max_game_seconds = st.max_game_seconds.max(secs);
        }
        st.game_unlocks = cheevos::load_unlocks(&self.pdata).iter().filter(|u| u.key != cheevos::SING).count() as u32;
        for a in cheevos::check_sing(&self.pdata, &st) {
            self.ach_banners.push_back((a.title.to_string(), a.desc.to_string(), a.points, a.icon));
        }
        if !self.ach_banners.is_empty() { self.ach_banner_t = self.t; self.wake(0.5); }
        self.ach_refresh();
    }

    pub(super) fn draw_ach_banner(&mut self, g: &mut Gfx) {
        let Some((title, desc, pts, icon)) = self.ach_banners.front().cloned() else { return };
        let t = self.t - self.ach_banner_t;
        let show = 4.5;
        if t > show { self.ach_banners.pop_front(); self.ach_banner_t = self.t; self.wake(0.3); return; }
        let k = ease_out(t / 0.35).min(((show - t) / 0.4).min(1.0)) as f32;
        let s = self.u * 0.55;
        medal::banner(g, self.w, self.tb + 12.0 * self.u - (1.0 - k) * 8.0 * s, s, cheevos::tier(pts), icon, &title, &desc, pts, k);
        self.wake(0.05);
    }

    /// Troféu no cabeçalho (ao lado da engrenagem).
    pub(super) fn trophy(g: &mut Gfx, cx: f32, cy: f32, r: f32, c: u32, a: f32) {
        g.poly(&[cx - r * 0.75, cy - r, cx + r * 0.75, cy - r, cx + r * 0.55, cy - r * 0.05, cx + r * 0.2, cy + r * 0.3, cx - r * 0.2, cy + r * 0.3, cx - r * 0.55, cy - r * 0.05], c, a);
        g.rect(cx - r * 0.12, cy + r * 0.3, r * 0.24, r * 0.4, c, a);
        g.rect(cx - r * 0.5, cy + r * 0.7, r, r * 0.25, c, a);
        g.ring(cx - r * 0.78, cy - r * 0.5, r * 0.3, r * 0.14, c, a);
        g.ring(cx + r * 0.78, cy - r * 0.5, r * 0.3, r * 0.14, c, a);
    }

    #[allow(clippy::too_many_arguments)] // desenho: coordenadas soltas, como no Gfx
    fn arc(g: &mut Gfx, cx: f32, cy: f32, r: f32, th: f32, frac: f32, c: u32, a: f32) {
        let n = (64.0 * frac).ceil().max(1.0) as usize;
        let (ri, ro) = (r - th / 2.0, r + th / 2.0);
        for i in 0..n {
            let a0 = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac * i as f32 / n as f32;
            let a1 = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac * (i + 1) as f32 / n as f32;
            g.quad(cx + a0.cos() * ri, cy + a0.sin() * ri, cx + a0.cos() * ro, cy + a0.sin() * ro, cx + a1.cos() * ro, cy + a1.sin() * ro, cx + a1.cos() * ri, cy + a1.sin() * ri, c, a);
        }
    }

    #[allow(clippy::too_many_arguments)] // desenho: coordenadas soltas, como no Gfx
    fn bar(g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, parts: &[(u32, f32)], gap: f32, a: f32) {
        let total: f32 = parts.iter().map(|p| p.1).sum();
        if total <= 0.0 { g.rect(x, y, w, h, LINE, a); return; }
        let n = parts.iter().filter(|p| p.1 > 0.0).count();
        let free = w - gap * (n.saturating_sub(1)) as f32;
        let mut cx = x;
        for &(c, v) in parts.iter().filter(|p| p.1 > 0.0) {
            let pw = free * v / total;
            g.rect(cx, y, pw, h, c, a);
            cx += pw + gap;
        }
    }

    pub(super) fn draw_achievements(&mut self, g: &mut Gfx) {
        let u = self.u;
        let (w, h, tb) = (self.w, self.h, self.tb);
        let a = ease_out((self.t - self.screen_t) / 0.4) as f32;
        let x = self.padl;
        let ty = tb + 46.0 * u;
        g.text(F_TITLE, 24.0 * u, x, ty, TEXT, a, "CONQUISTAS", 0.0);
        let busy = self.net.st.ach_busy.load(Ordering::Acquire);
        let sub = if busy { self.net.st.status.lock().unwrap().clone() } else if self.ach_user.is_none() { "Sing Arcade · entre no RetroAchievements para ver as dos jogos".into() }
            else if self.ach_queue > 0 { format!("{} na fila para enviar quando houver internet", self.ach_queue) } else { "Tudo sincronizado".into() };
        let tw = g.text_w(F_TITLE, 24.0 * u, "CONQUISTAS", 0.0);
        g.text_fit(F_MONO, 8.5 * u, x + tw + 16.0 * u, ty - 2.0 * u, w - self.padr - x - tw - 16.0 * u, MUTED, a, &upper(&sub), 1.2 * u);
        if busy { self.wake(0.3); }

        // ---- cartão do jogador ----
        let top = ty + 18.0 * u;
        let cw = (300.0 * u).min((w - x - self.padr) * 0.36);
        let ch = (h - top - 14.0 * u).min(300.0 * u);
        let rise = (1.0 - a) * 10.0 * u;
        let cy = top + rise;
        g.poly(&[x, cy, x + cw - 24.0 * u, cy, x + cw, cy + 24.0 * u, x + cw, cy + ch, x, cy + ch], SURF, a);
        let unl: Vec<&View> = self.ach_list.iter().filter(|v| v.unlocked).collect();
        let points: u32 = unl.iter().map(|v| v.points).sum();
        let level = 1 + points / 100;
        let frac = (points % 100) as f32 / 100.0;
        let (rx, ry, rr) = (x + 18.0 * u + 34.0 * u, cy + 18.0 * u + 34.0 * u, 30.0 * u);
        g.ring(rx, ry, rr, 5.0 * u, LINE, a);
        if frac > 0.0 { Self::arc(g, rx, ry, rr, 5.0 * u, frac * a, self.accent, a); }
        let lw = g.text_w(F_MONO, 6.5 * u, "NÍVEL", 1.0 * u);
        g.text(F_MONO, 6.5 * u, rx - lw / 2.0, ry - 6.0 * u, MUTED, a, "NÍVEL", 1.0 * u);
        let ls = level.to_string();
        let lnw = g.text_w(F_TITLE, 20.0 * u, &ls, 0.0);
        g.text(F_TITLE, 20.0 * u, rx - lnw / 2.0, ry + 13.0 * u, TEXT, a, &ls, 0.0);
        let nx = rx + rr + 16.0 * u;
        let nw = x + cw - 14.0 * u - nx;
        let name = self.cur_profile().name.clone();
        g.text_fit(F_BOLD, 14.0 * u, nx, ry - 8.0 * u, nw, TEXT, a, &name, 0.0);
        let rank = match level { 1 => "Recém-chegado", 2..=3 => "Explorador", 4..=6 => "Caçador de relíquias", 7..=10 => "Veterano", _ => "Lenda" };
        g.text_fit(F_TEXT, 10.0 * u, nx, ry + 7.0 * u, nw, SOFT, a, rank, 0.0);
        g.text_fit(F_MONO, 8.0 * u, nx, ry + 21.0 * u, nw, SOFT, a, &format!("{} / {} PONTOS", points % 100, 100), 0.5 * u);
        let sy = ry + rr + 26.0 * u;
        let legend = unl.iter().filter(|v| cheevos::tier(v.points) == 3).count();
        let col = (cw - 36.0 * u) / 3.0;
        for (i, (l, v)) in [("GANHAS", unl.len().to_string()), ("LENDÁRIAS", legend.to_string()), ("PONTOS", points.to_string())].iter().enumerate() {
            let sx = x + 18.0 * u + col * i as f32;
            g.text_fit(F_MONO, 6.5 * u, sx, sy, col - 6.0 * u, MUTED, a, l, 0.8 * u);
            g.text_fit(F_TITLE, 17.0 * u, sx, sy + 22.0 * u, col - 6.0 * u, TEXT, a, v, 0.0);
        }
        let bx = x + 18.0 * u;
        let bw = cw - 36.0 * u;
        let mut by = sy + 42.0 * u;
        // conta do RetroAchievements deste perfil, sempre à vista no pé do cartão
        let lb = cy + ch - 44.0 * u;
        let ch = ch - 44.0 * u;
        if by + 70.0 * u < cy + ch {
            let (ns, nr) = (unl.iter().filter(|v| v.sing).count(), unl.iter().filter(|v| !v.sing).count());
            g.text(F_TEXT, 9.5 * u, bx, by, SOFT, a, "Por origem", 0.0);
            Self::bar(g, bx, by + 7.0 * u, bw, 6.0 * u, &[(self.accent, ns as f32), (RA_COLOR, nr as f32)], 2.0 * u, a);
            g.text_fit(F_TEXT, 8.5 * u, bx, by + 26.0 * u, bw, MUTED, a, &format!("Sing {ns}   ·   RetroAchievements {nr}"), 0.0);
            by += 40.0 * u;
        }
        if by + 34.0 * u < cy + ch {
            let mut t = [0f32; 4];
            for v in &unl { t[cheevos::tier(v.points) as usize] += 1.0; }
            g.text(F_TEXT, 9.5 * u, bx, by, SOFT, a, "Por raridade", 0.0);
            let parts: Vec<(u32, f32)> = (0..4).map(|i| (medal::TIER_COLORS[i], t[i])).collect();
            Self::bar(g, bx, by + 7.0 * u, bw, 6.0 * u, &parts, 2.0 * u, a);
            g.text_fit(F_TEXT, 8.5 * u, bx, by + 26.0 * u, bw, MUTED, a, "Bronze   ·   Prata   ·   Ouro   ·   Lendária", 0.0);
        }

        match self.ach_user.clone() {
            None => self.btn_primary(g, bx, lb, bw, 28.0 * u, "Entrar no RetroAchievements", self.pad_mode, A::AchLogin, 0, a),
            Some(ra) => {
                g.circle(bx + 4.0 * u, lb + 14.0 * u, 3.0 * u, GREEN, a);
                g.text_fit(F_TEXT, 9.5 * u, bx + 14.0 * u, lb + 17.5 * u, bw - 14.0 * u, SOFT, a, &format!("RetroAchievements: {ra}"), 0.0);
            }
        }

        // ---- filtros ----
        let rx0 = x + cw + 18.0 * u;
        let rw = w - self.padr - rx0;
        let fh = 22.0 * u;
        let mut fx = rx0;
        let mut fy = top;
        for (i, l) in ACH_FILTERS.iter().enumerate() {
            let lw = g.text_w(F_TEXT, 10.0 * u, l, 0.0) + 24.0 * u;
            if fx + lw > rx0 + rw && fx > rx0 { fx = rx0; fy += fh + 6.0 * u; }
            let on = i == self.ach_filter;
            if on { g.para(fx, fy, lw, fh, 4.0 * u, self.accent, a); } else { g.para_stroke(fx, fy, lw, fh, 4.0 * u, u, LINE, a); }
            g.text(F_TEXT, 10.0 * u, fx + 12.0 * u, fy + fh / 2.0 + 3.6 * u, if on { BG } else { TEXT }, a, l, 0.0);
            self.hit(fx, fy, lw, fh, A::AchFilter, i);
            fx += lw + 6.0 * u;
        }

        // ---- medalhas ----
        let gy = fy + fh + 12.0 * u;
        let view = h - gy - 8.0 * u;
        let shown = self.ach_shown();
        let gap = GAP * u;
        let cols = (((rw + gap) / (160.0 * u + gap)).floor() as usize).max(1);
        let chw = (rw - gap * (cols - 1) as f32) / cols as f32;
        let chh = CHIP_H * u * 0.62;
        let rows = shown.len().div_ceil(cols);
        let content = rows as f32 * (chh + gap);
        if !(self.tc.down && self.tc_target == Tg::Ach) {
            let mut want = self.ach_scroll + self.ach_vel * self.dt as f32;
            self.ach_vel *= (1.0 - 6.0 * self.dt as f32).max(0.0);
            if self.ach_vel.abs() < 5.0 { self.ach_vel = 0.0; } else { self.wake(0.05); }
            if self.pad_mode && !shown.is_empty() {
                let r = (self.ach_sel.min(shown.len() - 1) / cols) as f32;
                if r * (chh + gap) < want { want = r * (chh + gap); }
                if r * (chh + gap) + chh > want + view { want = r * (chh + gap) + chh - view; }
            }
            want = want.clamp(0.0, (content - view).max(0.0));
            self.ach_scroll = approach(self.ach_scroll, want, self.dt as f32, 14.0);
            if (self.ach_scroll - want).abs() > 0.5 { self.wake(0.05); }
        }
        if shown.is_empty() {
            let msg = if self.ach_filter == 5 && self.ach_user.is_none() { "Entre no RetroAchievements pelo botão do cartão ao lado para ver as conquistas dos jogos." }
                else if self.ach_filter == 5 { "Nenhum jogo da biblioteca tem conquistas guardadas ainda. Elas chegam na próxima vez que houver internet." }
                else { "Nada por aqui ainda." };
            g.text_wrap(F_TEXT, 11.0 * u, rx0, gy + 20.0 * u, 16.0 * u, rw, SOFT, a, msg, 3);
            return;
        }
        g.clip(rx0 - 2.0 * u, gy, rw + 4.0 * u, view);
        for (k, &i) in shown.iter().enumerate() {
            let (c, r) = (k % cols, k / cols);
            let cx = rx0 + c as f32 * (chw + gap);
            let cyy = gy + r as f32 * (chh + gap) - self.ach_scroll;
            if cyy > h || cyy + chh < gy { continue; }
            let v = self.ach_list[i].clone();
            let ia = a * ease_out((self.t - self.screen_t - 0.02 * k.min(20) as f64) / 0.3) as f32;
            let sel = self.pad_mode && k == self.ach_sel;
            let tier = cheevos::tier(v.points);
            let tc = medal::TIER_COLORS[tier as usize];
            let op: f32 = if v.unlocked { 1.0 } else { 0.55 };
            g.rect(cx, cyy, chw, chh, SURF, ia);
            g.stroke_rect(cx, cyy, chw, chh, u, if sel { self.accent } else if v.unlocked { mix_rgb(LINE, tc, 0.35) } else { LINE }, ia);
            let mh = chh - 14.0 * u;
            let mw = mh * 0.9;
            medal::draw(g, cx + 9.0 * u, cyy + 7.0 * u, mw, mh, tier, v.icon, !v.unlocked, ia);
            if v.unlocked && !v.badge.is_empty() {
                let bp = cheevos::badge_path(&cheevos::dir(&self.pdata), &v.badge, false);
                if bp.is_file() {
                    if let Some((tex, _)) = self.covers.get(&bp, 64, 64, self.t) {
                        let s = mw * 0.56;
                        g.image(&tex, cx + 9.0 * u + (mw - s) / 2.0, cyy + 7.0 * u + (mh - s) / 2.0, s, s, ia);
                    }
                }
            }
            let tx = cx + 9.0 * u + mw + 10.0 * u;
            let tw = cx + chw - 8.0 * u - tx;
            let src = if v.sing { "SING" } else { "RA" };
            let srcw = g.text_w(F_MONO, 6.5 * u, src, 0.8 * u) + 8.0 * u;
            let tierw = g.text_w(F_MONO, 6.5 * u, medal::TIER_NAMES[tier as usize], 0.8 * u);
            g.text(F_MONO, 6.5 * u, tx, cyy + 13.0 * u, if v.unlocked { tc } else { MUTED }, ia * op.max(0.8), medal::TIER_NAMES[tier as usize], 0.8 * u);
            let gx0 = tx + tierw + 8.0 * u;
            g.text_fit(F_MONO, 6.5 * u, gx0, cyy + 13.0 * u, (tx + tw - srcw - 6.0 * u - gx0).max(0.0), MUTED, ia, &upper(&v.game), 0.6 * u);
            let sx = tx + tw - srcw;
            g.stroke_rect(sx, cyy + 6.0 * u, srcw, 10.0 * u, u * 0.8, if v.sing { self.accent } else { RA_COLOR }, ia * op);
            g.text(F_MONO, 6.5 * u, sx + 4.0 * u, cyy + 13.5 * u, if v.sing { self.accent } else { RA_COLOR }, ia * op, src, 0.8 * u);
            g.text_fit(F_BOLD, 11.0 * u, tx, cyy + 27.0 * u, tw, TEXT, ia * op, &v.title, 0.0);
            g.text_fit(F_TEXT, 8.5 * u, tx, cyy + 38.0 * u, tw, SOFT, ia * op, &v.desc, 0.0);
        }
        g.noclip();
        if self.covers.pending() { self.wake(0.1); }
    }
}
