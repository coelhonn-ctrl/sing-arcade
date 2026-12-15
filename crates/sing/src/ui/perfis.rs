//! Seleção de perfis ("QUEM VAI JOGAR?"), como no design aprovado.
use super::*;
use crate::profiles::{self, Profile};

impl Central {
    /// Forma do avatar: 0 losango, 1 hexágono, 2 círculo, 3 octógono.
    pub(super) fn avatar(g: &mut Gfx, x: f32, y: f32, s: f32, p: &Profile, a: f32) {
        let (cx, cy, r) = (x + s / 2.0, y + s / 2.0, s / 2.0);
        match p.shape {
            0 => g.poly(&[cx, y, x + s, cy, cx, y + s, x, cy], p.color, a),
            1 => g.poly(&[x + s * 0.25, y, x + s * 0.75, y, x + s, cy, x + s * 0.75, y + s, x + s * 0.25, y + s, x, cy], p.color, a),
            2 => g.circle(cx, cy, r, p.color, a),
            _ => g.poly(&[x + s * 0.3, y, x + s * 0.7, y, x + s, y + s * 0.3, x + s, y + s * 0.7, x + s * 0.7, y + s, x + s * 0.3, y + s, x, y + s * 0.7, x, y + s * 0.3], p.color, a),
        }
        let ini: String = p.name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
        let fs = s * 0.42;
        let tw = g.text_w(F_TITLE, fs, &ini, 0.0);
        g.text(F_TITLE, fs, cx - tw / 2.0, cy + fs * 0.36, BG, a, &ini, 0.0);
    }

    pub(super) fn cur_profile(&self) -> &Profile { &self.profiles[self.prof.min(self.profiles.len() - 1)] }

    /// Troca o perfil em uso: conquistas, conta e saves passam a ser os dele.
    pub(super) fn use_profile(&mut self, i: usize) {
        let i = i.min(self.profiles.len() - 1);
        self.prof = i;
        let id = self.profiles[i].id.clone();
        profiles::set_current(&self.data, &id);
        self.pdata = profiles::dir(&self.data, &id);
        let _ = std::fs::create_dir_all(&self.pdata);
        self.ach_banners.clear();
        self.check_sing();
        if std::env::var_os("SING_TESTE_LAYOUT").is_none() { self.net.cheevos(&self.pdata); }
    }

    pub(super) fn open_profiles(&mut self) {
        if self.screen != Sc::Profiles { self.prof_from = if self.screen == Sc::Access { Sc::Home } else { self.screen }; }
        self.prof_sel = self.prof;
        self.prof_manage = false;
        self.prof_edit = None;
        self.set_accent(self.cur_profile().color);
        self.go(Sc::Profiles);
    }

    fn profile_level(&self, i: usize) -> u32 {
        let pd = profiles::dir(&self.data, &self.profiles[i].id);
        let unl = crate::cheevos::load_unlocks(&pd);
        let mut pts = 0;
        for u in &unl {
            if u.key == crate::cheevos::SING { pts += crate::cheevos::SING_ACHS.iter().find(|a| a.code == u.id).map(|a| a.points).unwrap_or(0); }
            else if let Some(g) = crate::cheevos::load_game(&pd, &u.key) { pts += g.achs.iter().find(|a| a.id.to_string() == u.id).map(|a| a.points).unwrap_or(0); }
        }
        1 + pts / 100
    }

    pub(super) fn draw_profiles(&mut self, g: &mut Gfx) {
        let u = self.u;
        let (w, h) = (self.w, self.h);
        let a = ease_out((self.t - self.screen_t) / 0.5) as f32;
        let n = self.profiles.len();
        let focus = self.prof_sel.min(n);
        let fc = if focus < n { self.profiles[focus].color } else { MUTED };
        // faixa diagonal na cor do perfil focado e o nome dele vazado ao fundo
        let px = w * 0.54;
        g.poly(&[px + (w - px) * 0.22, 0.0, w, 0.0, w, h, px, h], fc, 0.14 * a);
        if focus < n {
            let big = upper(&self.profiles[focus].name);
            g.text_outline(F_TITLE, 150.0 * u, w * 0.08, h * 0.5 + 170.0 * u, 1.0 * u, 0x1E222C, a, &format!("{big} · {big} · {big}"), 0.0);
        }
        let top = self.tb * 0.2 + 20.0 * u;
        let kicker = if self.prof_manage { "TOQUE EM UM PERFIL PARA EDITAR" } else { "SING ARCADE" };
        let kw = g.text_w(F_MONO, 8.5 * u, kicker, 2.2 * u);
        g.text(F_MONO, 8.5 * u, (w - kw) / 2.0, top + 26.0 * u, SOFT, a, kicker, 2.2 * u);
        let title = if self.prof_manage { "GERENCIAR PERFIS" } else { "QUEM VAI JOGAR?" };
        let ts = 46.0 * u;
        let tw = g.text_w(F_TITLE, ts, title, 0.0);
        // letras subindo uma a uma (sem quique)
        let mut x = (w - tw) / 2.0;
        let ty = top + 30.0 * u + ts;
        g.clip(0.0, ty - ts * 1.05, w, ts * 1.25);
        for (k, ch) in title.chars().enumerate() {
            let s = ch.to_string();
            let la = ease_out((self.t - self.screen_t - 0.03 * k as f64) / 0.45) as f32;
            g.text(F_TITLE, ts, x, ty + (1.0 - la) * ts * 0.9, TEXT, la, &s, 0.0);
            x += g.text_w(F_TITLE, ts, &s, 0.0);
        }
        g.noclip();
        if self.t - self.screen_t < 1.2 { self.wake(0.05); }
        // fichas dos perfis
        let tile = 64.0 * u;
        let slot = tile + 34.0 * u;
        let count = n + if n < profiles::MAX { 1 } else { 0 };
        let total = count as f32 * slot - 34.0 * u;
        let x0 = (w - total) / 2.0;
        let y0 = ty + 34.0 * u;
        for i in 0..count {
            let ia = a * ease_out((self.t - self.screen_t - 0.15 - 0.07 * i as f64) / 0.4) as f32;
            let tx = x0 + i as f32 * slot;
            let on = i == focus;
            let cx = tx + tile / 2.0;
            if i < n {
                let p = self.profiles[i].clone();
                if on { g.stroke_rect(tx - 5.0 * u, y0 - 5.0 * u, tile + 10.0 * u, tile + 10.0 * u, 1.5 * u, p.color, ia); }
                Self::avatar(g, tx, y0, tile, &p, ia * if on { 1.0 } else { 0.55 });
                if self.prof_manage { g.rect(tx, y0, tile, tile, BG, 0.35 * ia); g.stroke_rect(tx, y0, tile, tile, u, LINE, ia); }
                let nw = g.text_w(F_BOLD, 12.0 * u, &p.name, 0.0).min(slot);
                g.text_fit(F_BOLD, 12.0 * u, cx - nw / 2.0, y0 + tile + 22.0 * u, slot, if on { TEXT } else { MUTED }, ia, &p.name, 0.0);
                let sub = if self.prof_manage { "Editar".to_string() } else if i == self.prof { format!("Nível {} · em uso", self.profile_level(i)) } else { format!("Nível {}", self.profile_level(i)) };
                let sw = g.text_w(F_TEXT, 8.5 * u, &sub, 0.0).min(slot);
                g.text_fit(F_TEXT, 8.5 * u, cx - sw / 2.0, y0 + tile + 36.0 * u, slot, MUTED, ia, &sub, 0.0);
                self.hit(tx - 6.0 * u, y0 - 6.0 * u, tile + 12.0 * u, tile + 50.0 * u, A::ProfPick, i);
            } else {
                // novo perfil: contorno tracejado
                let d = 7.0 * u;
                let mut k = 0.0;
                while k < tile {
                    let l = d.min(tile - k);
                    g.rect(tx + k, y0, l * 0.6, u, LINE, ia * 1.5); g.rect(tx + k, y0 + tile - u, l * 0.6, u, LINE, ia * 1.5);
                    g.rect(tx, y0 + k, u, l * 0.6, LINE, ia * 1.5); g.rect(tx + tile - u, y0 + k, u, l * 0.6, LINE, ia * 1.5);
                    k += d;
                }
                if on { g.stroke_rect(tx - 5.0 * u, y0 - 5.0 * u, tile + 10.0 * u, tile + 10.0 * u, 1.5 * u, self.accent, ia); }
                g.rect(cx - 9.0 * u, y0 + tile / 2.0 - u, 18.0 * u, 2.0 * u, SOFT, ia);
                g.rect(cx - u, y0 + tile / 2.0 - 9.0 * u, 2.0 * u, 18.0 * u, SOFT, ia);
                let l = "Novo perfil";
                let nw = g.text_w(F_BOLD, 12.0 * u, l, 0.0);
                g.text(F_BOLD, 12.0 * u, cx - nw / 2.0, y0 + tile + 22.0 * u, SOFT, ia, l, 0.0);
                let s = format!("Até {}", profiles::MAX);
                let sw = g.text_w(F_TEXT, 8.5 * u, &s, 0.0);
                g.text(F_TEXT, 8.5 * u, cx - sw / 2.0, y0 + tile + 36.0 * u, MUTED, ia, &s, 0.0);
                self.hit(tx - 6.0 * u, y0 - 6.0 * u, tile + 12.0 * u, tile + 50.0 * u, A::ProfNew, 0);
            }
        }
        // botões
        let by = y0 + tile + 58.0 * u;
        let cta = if self.prof_manage { "Concluído".to_string() } else if focus < n { format!("Jogar como {}", self.profiles[focus].name) } else { "Criar perfil".into() };
        let b1 = (g.text_w(F_BOLD, 13.0 * u, &cta, 0.0) + 56.0 * u).clamp(150.0 * u, (w - 40.0 * u) * 0.55);
        let b2 = 140.0 * u;
        let bx = (w - b1 - b2 - 12.0 * u) / 2.0;
        let ba = a * ease_out((self.t - self.screen_t - 0.5) / 0.4) as f32;
        self.btn_primary(g, bx, by, b1, 32.0 * u, &cta, self.pad_mode && self.prof_btn == 0, A::ProfGo, 0, ba);
        self.btn_outline(g, bx + b1 + 12.0 * u, by, b2, 32.0 * u, if self.prof_manage { "Voltar" } else { "Gerenciar perfis" }, self.pad_mode && self.prof_btn == 1, A::ProfManage, 0, ba);
        if let Some(e) = self.prof_edit { g.debug_layer(1); self.draw_profile_edit(g, e); g.debug_layer(0); }
    }

    fn draw_profile_edit(&mut self, g: &mut Gfx, i: usize) {
        let u = self.u;
        let Some(p) = self.profiles.get(i).cloned() else { return };
        let a = ease_out((self.t - self.dlg_t) / 0.25) as f32;
        g.rect(0.0, 0.0, self.w, self.h, BG, 0.8 * a);
        let (w, h) = ((self.w - 40.0 * u).min(380.0 * u), 150.0 * u);
        let (x, y) = ((self.w - w) / 2.0, (self.h - h) / 2.0);
        g.para(x, y, w, h, 18.0 * u, SURF, a);
        g.para(x, y, w * 0.4, 4.0 * u, u, p.color, a);
        Self::avatar(g, x + 30.0 * u, y + 26.0 * u, 40.0 * u, &p, a);
        self.mono_label(g, x + 84.0 * u, y + 38.0 * u, "EDITAR PERFIL", p.color, a);
        g.text_fit(F_BOLD, 16.0 * u, x + 84.0 * u, y + 60.0 * u, w - 110.0 * u, TEXT, a, &p.name, 0.0);
        let main = p.id == profiles::MAIN;
        let note = if main { "O perfil principal não pode ser apagado." } else { "Apagar tira da lista; saves e conquistas dele ficam guardados." };
        g.text_fit(F_TEXT, 9.5 * u, x + 30.0 * u, y + 88.0 * u, w - 60.0 * u, MUTED, a, note, 0.0);
        let bw = 96.0 * u;
        let by = y + h - 44.0 * u;
        self.btn_primary(g, x + w - 30.0 * u - bw, by, bw, 30.0 * u, "Renomear", self.prof_btn == 0, A::ProfRename, i, a);
        if !main { self.btn_outline(g, x + w - 40.0 * u - 2.0 * bw, by, bw, 30.0 * u, "Apagar", self.prof_btn == 1, A::ProfDelete, i, a); }
        self.btn_outline(g, x + 30.0 * u, by, 80.0 * u, 30.0 * u, "Fechar", self.prof_btn == 2, A::ProfEditClose, 0, a);
    }

    pub(super) fn profile_action(&mut self, p: &mut Plat, act: A, arg: usize) {
        match act {
            A::Avatar => if self.screen == Sc::Profiles { self.back() } else { self.open_profiles() },
            A::ProfPick => {
                if self.prof_manage { self.prof_edit = Some(arg); self.prof_btn = 0; self.dlg_t = self.t; }
                else if arg == self.prof_sel || !self.pad_mode { self.prof_sel = arg; self.profile_go(); }
                else { self.prof_sel = arg; }
                if arg < self.profiles.len() { self.set_accent(self.profiles[arg].color); }
                self.wake(0.5);
            }
            A::ProfNew => { self.text_for = 1; p.ask_text("Novo perfil", ""); }
            A::ProfGo => {
                if self.prof_manage { self.prof_manage = false; self.screen_t = self.t; }
                else if self.prof_sel >= self.profiles.len() { self.text_for = 1; p.ask_text("Novo perfil", ""); }
                else { self.profile_go(); }
                self.wake(0.5);
            }
            A::ProfManage => { self.prof_manage = !self.prof_manage; self.screen_t = self.t; self.wake(0.6); }
            A::ProfRename => { self.text_for = 2 + arg; let n = self.profiles[arg].name.clone(); p.ask_text("Renomear perfil", &n); }
            A::ProfDelete => {
                let cur_id = self.cur_profile().id.clone();
                if profiles::remove(&self.data, &mut self.profiles, arg) {
                    let ni = self.profiles.iter().position(|x| x.id == cur_id).unwrap_or(0);
                    if ni != self.prof || self.profiles[ni].id != cur_id { self.use_profile(ni); } else { self.prof = ni; }
                    self.prof_sel = self.prof;
                    self.show_toast("Perfil tirado da lista", 2.5);
                }
                self.prof_edit = None;
                self.prof_btn = -1;
                self.wake(0.5);
            }
            A::ProfEditClose => { self.prof_edit = None; self.prof_btn = -1; self.wake(0.3); }
            _ => {}
        }
    }

    pub(super) fn profile_go(&mut self) {
        let i = self.prof_sel.min(self.profiles.len() - 1);
        if i != self.prof || !self.ach_synced { self.use_profile(i); }
        self.ach_synced = true;
        let back = if self.prof_from == Sc::Profiles { Sc::Home } else { self.prof_from };
        self.set_accent(Self::sys_accent(self.cur_sys()));
        self.go(back);
    }

    /// Resposta da janelinha de texto (novo perfil ou renomear).
    pub(super) fn check_text(&mut self, p: &mut Plat) {
        let Some(t) = p.take_text() else { return };
        match self.text_for {
            1 => match profiles::create(&self.data, &mut self.profiles, &t) {
                Some(i) => { self.prof_sel = i; self.set_accent(self.profiles[i].color); self.show_toast(&format!("Perfil {} criado", self.profiles[i].name), 2.5); }
                None => self.show_toast("Não deu para criar (nome vazio ou já tem 6 perfis)", 3.0),
            },
            sincronia::TEXT_ENDERECO => self.sync_address(&t),
            TEXT_CHAVE => {
                if t.trim().is_empty() {}
                else if crate::update::guardar_chave(&self.data, &t) { self.net.update(true); self.upd_forced = true; self.show_toast("Chave guardada. Procurando atualização…", 2.5); }
                else { self.show_toast("Isso não parece uma chave do GitHub (começa com github_pat_)", 4.0); }
            }
            k if k >= 2 => {
                let i = k - 2;
                if let Some(pr) = self.profiles.get_mut(i) { pr.name = t.chars().take(20).collect(); }
                profiles::save(&self.data, &self.profiles);
                self.prof_edit = None;
                self.prof_btn = -1;
            }
            _ => {}
        }
        self.text_for = 0;
        self.wake(0.5);
    }

    /// Setas no "quem vai jogar?": fichas na linha de cima, botões embaixo; na janelinha, os botões dela.
    pub(super) fn profiles_dir(&mut self, dx: i32, dy: i32) {
        let n = self.profiles.len();
        if let Some(e) = self.prof_edit {
            let main = self.profiles.get(e).map(|p| p.id == profiles::MAIN).unwrap_or(true);
            // ordem na tela: Fechar (2), Apagar (1), Renomear (0)
            let order: Vec<i32> = if main { vec![2, 0] } else { vec![2, 1, 0] };
            let k = order.iter().position(|&b| b == self.prof_btn).unwrap_or(order.len() - 1) as i32;
            self.prof_btn = order[(k + dx).clamp(0, order.len() as i32 - 1) as usize];
            return;
        }
        let count = n + if n < profiles::MAX { 1 } else { 0 };
        if dy > 0 && self.prof_btn < 0 { self.prof_btn = 0; }
        else if dy < 0 { self.prof_btn = -1; }
        if dx != 0 {
            if self.prof_btn < 0 {
                self.prof_sel = (self.prof_sel as i32 + dx).clamp(0, count as i32 - 1) as usize;
                if self.prof_sel < n { self.set_accent(self.profiles[self.prof_sel].color); }
            } else { self.prof_btn = (self.prof_btn + dx).clamp(0, 1); }
        }
    }

    pub(super) fn profiles_press(&mut self, p: &mut Plat) {
        if let Some(e) = self.prof_edit {
            let act = match self.prof_btn { 1 => A::ProfDelete, 2 => A::ProfEditClose, _ => A::ProfRename };
            return self.profile_action(p, act, e);
        }
        match self.prof_btn {
            0 => self.profile_action(p, A::ProfGo, 0),
            1 => self.profile_action(p, A::ProfManage, 0),
            _ => if self.prof_sel < self.profiles.len() { self.profile_action(p, A::ProfPick, self.prof_sel) } else { self.profile_action(p, A::ProfNew, 0) },
        }
    }
}
