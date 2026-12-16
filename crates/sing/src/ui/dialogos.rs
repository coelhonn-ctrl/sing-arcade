//! Janelas por cima da tela (núcleo baixando, baixar todos, atualização) e o aviso no rodapé.
use super::*;

impl Central {
    pub(super) fn open_update_offer(&mut self) {
        if self.net.st.upd_offer.lock().unwrap().is_none() { return; }
        self.dlg_all = 3; self.dlg_all_sel = 0; self.upd_scroll = 0; self.dlg_t = self.t; self.wake(0.5);
    }

    /// "Versão nova": o que mudou da instalada até ela, e a escolha.
    fn draw_dialog_update(&mut self, g: &mut Gfx) {
        let u = self.u;
        let a = ease_out((self.t - self.dlg_t) / 0.25) as f32;
        let Some(of) = self.net.st.upd_offer.lock().unwrap().clone() else { self.dlg_all = 0; return };
        g.rect(0.0, 0.0, self.w, self.h, BG, 0.8 * a);
        let w = (self.w - 40.0 * u).min(600.0 * u);
        let h = (self.h - 40.0 * u).min(440.0 * u);
        let (x, y) = ((self.w - w) / 2.0, (self.h - h) / 2.0 + (1.0 - a) * 10.0 * u);
        let (lx, tw) = (x + 30.0 * u, w - 60.0 * u);
        g.para(x, y, w, h, 18.0 * u, SURF, a);
        g.para(x, y, w * 0.4, 4.0 * u, u, self.accent, a);
        self.mono_label(g, lx, y + 32.0 * u, "ATUALIZAÇÃO", self.accent, a);
        g.text_fit(F_BOLD, 18.0 * u, lx, y + 62.0 * u, tw, TEXT, a, &format!("Sing Arcade {} disponível", of.ver), 0.0);
        let como = if cfg!(feature = "kms") { "baixa agora e instala na próxima vez que ligar" }
            else if cfg!(target_os = "android") { "baixa e abre o instalador do Android" }
            else { "baixa e troca; vale na próxima vez que a central abrir" };
        let n = g.text_wrap(F_TEXT, 11.5 * u, lx, y + 84.0 * u, 16.0 * u, tw, SOFT, a, &format!("Você tem a {VERSION}. Atualizar {como}. Jogos, saves e capas ficam."), 2);
        // o que mudou (rola com cima/baixo quando não cabe)
        let (by, bh) = (y + h - 50.0 * u, 32.0 * u);
        let (top, bottom) = (y + (100.0 + 16.0 * n.max(1) as f32) * u, by - 14.0 * u);
        let lh = 18.0 * u;
        let total = of.novidades.len();
        self.upd_scroll = self.upd_scroll.min(total.saturating_sub(1));
        let mut ly = top + 12.0 * u;
        for (i, l) in of.novidades.iter().enumerate().skip(self.upd_scroll) {
            if ly > bottom { g.text(F_MONO, 10.0 * u, lx, bottom + 2.0 * u, SOFT, a, &format!("↓ mais {}", total - i), 0.0); break; }
            if l.starts_with("Versão ") {
                if i > self.upd_scroll { ly += 6.0 * u; }
                g.text(F_BOLD, 13.0 * u, lx, ly, self.accent, a, l, 0.0);
                ly += lh;
            } else {
                let n = g.text_wrap(F_TEXT, 12.0 * u, lx + 4.0 * u, ly, lh, tw - 4.0 * u, TEXT, a, l, 3);
                ly += lh * n.max(1) as f32;
            }
        }
        if self.upd_scroll > 0 { g.text(F_MONO, 10.0 * u, x + w - 30.0 * u - 60.0 * u, top, SOFT, a, "↑ acima", 0.0); }
        let bw = 140.0 * u;
        self.btn_primary(g, x + w - 30.0 * u - bw, by, bw, bh, "Atualizar", self.dlg_all_sel == 0, A::UpdGo, 0, a);
        self.btn_outline(g, x + w - 44.0 * u - 2.0 * bw, by, bw, bh, "Agora não", self.dlg_all_sel == 1, A::AllLater, 0, a);
    }

    fn draw_dialog_all(&mut self, g: &mut Gfx) {
        if self.dlg_all == 3 { self.draw_dialog_update(g); return; }
        if self.dlg_all == 4 { self.draw_dialog_aviso(g); return; }
        let u = self.u;
        let a = ease_out((self.t - self.dlg_t) / 0.25) as f32;
        g.rect(0.0, 0.0, self.w, self.h, BG, 0.8 * a);
        let (w, h) = ((self.w - 40.0 * u).min(520.0 * u), 210.0 * u);
        let (x, y) = ((self.w - w) / 2.0, (self.h - h) / 2.0 + (1.0 - a) * 10.0 * u);
        let (lx, tw) = (x + 30.0 * u, w - 60.0 * u);
        g.para(x, y, w, h, 18.0 * u, SURF, a);
        g.para(x, y, w * 0.4, 4.0 * u, u, self.accent, a);
        let st = self.net.st.clone();
        let (bh, by) = (32.0 * u, y + h - 50.0 * u);
        if self.dlg_all == 1 {
            let n = self.missing_cores().len();
            self.mono_label(g, lx, y + 32.0 * u, "EMULADORES", self.accent, a);
            g.text_fit(F_BOLD, 18.0 * u, lx, y + 62.0 * u, tw, TEXT, a, &if n == 1 { "Baixar o emulador que falta?".to_string() } else { format!("Baixar os {n} emuladores que faltam?") }, 0.0);
            let some_bundled = std::fs::read_dir(&self.bundled).map(|mut r| r.next().is_some()).unwrap_or(false);
            let l1 = if some_bundled { "Os mais usados já vieram junto. Faltam os maiores (PS2, GameCube, 3DS, arcade…)." } else { "Esta versão veio sem emuladores para ficar pequena." };
            g.text_fit(F_TEXT, 11.5 * u, lx, y + 86.0 * u, tw, SOFT, a, l1, 0.0);
            g.text_fit(F_TEXT, 11.5 * u, lx, y + 104.0 * u, tw, SOFT, a, "Baixe todos agora (precisa de internet) ou cada um quando abrir um jogo.", 0.0);
            let bw = 140.0 * u;
            self.btn_primary(g, x + w - 30.0 * u - bw, by, bw, bh, "Baixar todos", self.dlg_all_sel == 0, A::AllGo, 0, a);
            self.btn_outline(g, x + w - 44.0 * u - 2.0 * bw, by, bw, bh, "Agora não", self.dlg_all_sel == 1, A::AllLater, 0, a);
        } else {
            let (done, total) = (st.all_done.load(Ordering::Acquire), st.all_total.load(Ordering::Acquire).max(1));
            let running = st.core_state.load(Ordering::Acquire) == 1;
            let fails = st.all_fails.load(Ordering::Acquire);
            let cur = st.core_id.lock().unwrap().clone();
            let pr_one = if running { st.progress.load(Ordering::Acquire) as f32 / 10000.0 } else { 0.0 };
            let pr = ((done as f32 + pr_one) / total as f32).min(1.0);
            self.mono_label(g, lx, y + 32.0 * u, &format!("EMULADORES · {} DE {}", (done + running as u32).min(total), total), self.accent, a);
            let label = SYSTEMS.iter().flat_map(|sd| sd.cores.iter()).find(|c| c.plat_id() == cur).map(|c| c.label).unwrap_or("");
            let title = if running { if label.is_empty() { "Preparando…".into() } else { format!("Baixando {label}") } } else if fails > 0 { format!("{} de {} instalados", total - fails, total) } else { "Tudo pronto".into() };
            g.text_fit(F_BOLD, 18.0 * u, lx, y + 62.0 * u, tw, TEXT, a, &title, 0.0);
            let msg = if running { "Pode continuar usando a central; o download segue em segundo plano." } else if fails > 0 { "Alguns não baixaram. Eles baixam sozinhos quando você abrir um jogo." } else { "Todos os emuladores estão instalados." };
            g.text_fit(F_TEXT, 11.5 * u, lx, y + 86.0 * u, tw, SOFT, a, msg, 0.0);
            g.rect(lx, y + 112.0 * u, tw, 6.0 * u, LINE, a);
            g.rect(lx, y + 112.0 * u, tw * pr, 6.0 * u, self.accent, a);
            g.text(F_MONO, 10.0 * u, lx, y + 136.0 * u, SOFT, a, &format!("{}%", (pr * 100.0) as i32), 0.0);
            let bw = 150.0 * u;
            if running {
                self.btn_outline(g, x + w - 30.0 * u - bw, by, bw, bh, "Segundo plano", self.dlg_all_sel == 0, A::AllLater, 0, a);
                self.btn_outline(g, x + w - 44.0 * u - 2.0 * bw, by, bw, bh, "Cancelar", self.dlg_all_sel == 1, A::DlgCancel, 0, a);
            } else {
                self.btn_primary(g, x + w - 30.0 * u - bw, by, bw, bh, "Fechar", true, A::AllLater, 0, a);
            }
        }
        self.wake(0.2);
    }

    pub(super) fn draw_dialog(&mut self, g: &mut Gfx) {
        if self.dlg_all > 0 { self.draw_dialog_all(g); return; }
        if !self.dlg_core { return; }
        let u = self.u;
        let a = ease_out((self.t - self.dlg_t) / 0.25) as f32;
        g.rect(0.0, 0.0, self.w, self.h, BG, 0.75 * a);
        let (w, h) = (420.0 * u, 150.0 * u);
        let (x, y) = ((self.w - w) / 2.0, (self.h - h) / 2.0 + (1.0 - a) * 10.0 * u);
        g.para(x, y, w, h, 18.0 * u, SURF, a);
        g.para(x, y, w * 0.4, 4.0 * u, u, self.accent, a);
        self.mono_label(g, x + 30.0 * u, y + 30.0 * u, "PRIMEIRA VEZ NESTE CONSOLE", self.accent, a);
        let ext = crate::externos::por_id(&self.dlg_msg);
        let titulo = match ext { Some(e) => format!("Baixando o emulador {}", e.nome), None => format!("Baixando o núcleo {}", self.dlg_msg) };
        g.text_fit(F_BOLD, 17.0 * u, x + 30.0 * u, y + 58.0 * u, w - 60.0 * u, TEXT, a, &titulo, 0.0);
        let msg = match (ext.is_some(), cfg!(target_os = "android")) {
            (true, true) => "Do site oficial. Depois o Android pede para confirmar a instalação.",
            (true, false) => "Do site oficial. Depois disso, ele fica no computador e o jogo abre direto.",
            (false, true) => "Depois disso, ele fica no celular e o jogo abre direto.",
            (false, false) => "Depois disso, ele fica no computador e o jogo abre direto.",
        };
        g.text_fit(F_TEXT, 11.5 * u, x + 30.0 * u, y + 78.0 * u, w - 60.0 * u, SOFT, a, msg, 0.0);
        let cs = self.net.st.core_state.load(Ordering::Acquire);
        let pr = match cs { 1 => self.net.st.progress.load(Ordering::Acquire) as f32 / 10000.0, 2 => 1.0, _ => 0.0 };
        g.rect(x + 30.0 * u, y + 98.0 * u, w - 80.0 * u, 4.0 * u, LINE, a);
        g.rect(x + 30.0 * u, y + 98.0 * u, (w - 80.0 * u) * pr, 4.0 * u, self.accent, a);
        if cs == 3 { g.text(F_TEXT, 11.5 * u, x + 30.0 * u, y + 124.0 * u, RED, a, &self.erro_download(), 0.0); }
        self.btn_outline(g, x + w - 130.0 * u, y + h - 44.0 * u, 100.0 * u, 30.0 * u, if cs == 3 { "Fechar" } else { "Cancelar" }, false, A::DlgCancel, 0, a);
        self.wake(0.2);
    }

    pub(super) fn draw_toast(&mut self, g: &mut Gfx) {
        let left = self.toast_until - self.t;
        if left <= 0.0 || self.toast.is_empty() { return; }
        let u = self.u;
        let a = (ease_out((self.t - self.toast_from) / 0.25)).min((left / 0.3).min(1.0)) as f32;
        // aviso comprido (erro do jogo, motivo do fechamento) quebra em linhas em vez de sair da tela
        let max_w = (self.w - self.padl - self.padr - 50.0 * u).max(120.0 * u);
        let mut linhas: Vec<String> = Vec::new();
        for palavra in self.toast.split(' ') {
            match linhas.last_mut() {
                Some(l) if g.text_w(F_TEXT, 12.5 * u, &format!("{l} {palavra}"), 0.0) <= max_w => { l.push(' '); l.push_str(palavra); }
                _ => linhas.push(palavra.to_string()),
            }
        }
        let tw = linhas.iter().map(|l| g.text_w(F_TEXT, 12.5 * u, l, 0.0)).fold(0.0f32, f32::max);
        let (h, w) = (36.0 * u + (linhas.len().max(1) - 1) as f32 * 18.0 * u, tw + 50.0 * u);
        let (x, y) = (self.w - self.padr - w, self.h - h - 18.0 * u + (1.0 - a) * 8.0 * u);
        g.para(x, y, w, h, 10.0 * u, SURF2, a * 0.97);
        g.para(x, y, 14.0 * u, h, 10.0 * u, self.accent, a);
        for (i, l) in linhas.iter().enumerate() {
            g.text(F_TEXT, 12.5 * u, x + 28.0 * u, y + 22.5 * u + i as f32 * 18.0 * u, TEXT, a, l, 0.0);
        }
        self.wake(0.1);
    }
}
