//! O laço da central: eventos, quadro, desenho de cada tela e a preparação do OpenGL.
use super::*;

impl Central {
    fn layout(&mut self, p: &Plat) {
        let (w, h) = p.size();
        self.w = w as f32;
        self.h = h as f32;
        self.u = self.h / 400.0;
        if self.w / self.u < 640.0 { self.u = self.w / 640.0; }
        let ins = p.insets();
        self.padl = (30.0 * self.u).max(ins[0] + 14.0 * self.u);
        self.padr = (30.0 * self.u).max(ins[2] + 14.0 * self.u);
        self.tb = 48.0 * self.u;
    }

    fn draw(&mut self, g: &mut Gfx, p: &Plat) {
        self.hits.clear();
        self.layout(p);
        let ak = ease_out((self.t - self.accent_t) / 0.45) as f32;
        self.accent = mix_rgb(self.accent_from, self.accent_to, ak);
        if ak < 1.0 { self.wake(0.05); }
        g.begin(self.w as i32, self.h as i32);
        g.clear(BG);
        match self.screen {
            Sc::Home => { self.update_home_scroll(); self.draw_home(g); }
            Sc::Panel => self.draw_panel(g),
            Sc::Catalog => self.draw_catalog(g),
            Sc::Settings => self.draw_settings(g, p),
            Sc::Access => self.draw_access(g),
            Sc::Achievements => self.draw_achievements(g),
            Sc::Profiles => self.draw_profiles(g),
            Sc::Sync => self.draw_sync(g),
        }
        g.debug_layer(3);
        if self.screen != Sc::Profiles { self.draw_topbar(g); }
        g.debug_layer(0);
        // progresso das capas, discreto no rodapé
        let st = &self.net.st;
        if st.busy.load(Ordering::Acquire) && st.core_state.load(Ordering::Acquire) != 1 && self.screen != Sc::Settings {
            let pr = st.progress.load(Ordering::Acquire) as f32 / 10000.0;
            if pr > 0.0 { g.rect(0.0, self.h - 2.0 * self.u, self.w * pr, 2.0 * self.u, self.accent, 0.8); }
            self.wake(0.5);
        }
        g.debug_layer(1);
        self.draw_dialog(g);
        g.debug_layer(2);
        self.draw_toast(g);
        self.draw_ach_banner(g);
        if self.layout_test { self.layout_check(g); }
        g.end();
    }

    /// Testes: acusa texto encostando em botão ou em outro texto (fora o rótulo do próprio botão).
    fn layout_check(&mut self, g: &mut Gfx) {
        let b = g.debug_boxes().to_vec();
        for i in 0..b.len() {
            for j in i + 1..b.len() {
                let (p, q) = (&b[i], &b[j]);
                if p.kind == 1 && q.kind == 1 { continue; }
                if p.layer != q.layer { continue; }
                let m = 0.5;
                if p.x + p.w <= q.x + m || q.x + q.w <= p.x + m || p.y + p.h <= q.y + m || q.y + q.h <= p.y + m { continue; }
                let (t, o) = if p.kind == 0 { (p, q) } else { (q, p) };
                if o.kind == 1 && t.x >= o.x - m && t.y >= o.y - m && t.x + t.w <= o.x + o.w + m && t.y + t.h <= o.y + o.h + m { continue; }
                if o.kind == 1 && t.what == o.what { continue; }
                let key = format!("{}|{}", t.what, o.what);
                if self.overlaps.contains(&key) { continue; }
                self.overlaps.push(key);
                eprintln!("SOBREPOSIÇÃO tela {:?}: \"{}\" ({:.0},{:.0} {:.0}x{:.0}) x {} \"{}\" ({:.0},{:.0} {:.0}x{:.0})",
                    self.screen, t.what, t.x, t.y, t.w, t.h, if o.kind == 1 { "botão" } else { "texto" }, o.what, o.x, o.y, o.w, o.h);
            }
        }
        g.debug_layout(true);
    }

    fn check_access(&mut self, p: &mut Plat) {
        let ok = p.has_storage_access();
        self.user = p.user_dir();
        if !ok && self.screen != Sc::Access { self.screen = Sc::Access; self.screen_t = self.t; }
        else if ok && self.screen == Sc::Access { self.screen = Sc::Home; self.screen_t = self.t; self.procurar_jogos(p); self.scanned = true; }
        self.check_picked(p);
        self.check_text(p);
        if let Some((u, pw)) = p.take_login() { self.net.login(u, pw, &self.pdata); self.show_toast("Entrando no RetroAchievements…", 3.0); }
    }

    fn check_picked(&mut self, p: &mut Plat) {
        if let Some(dir) = p.take_picked_folder() {
            if self.pasta_do_externo(p, &dir) { return; }
            if !dir.is_empty() {
                self.lib.data.lock().unwrap().set.rom_dir = dir;
                self.lib.save_settings();
                self.procurar_jogos(p);
                self.show_toast("Pasta escolhida. Procurando jogos…", 2.5);
            }
        }
    }

    fn init_gl(&mut self, p: &mut Plat) {
        if self.gfx.is_some() { return; }
        match Gfx::new(p.gl(), p.gl_es()) {
            Ok(mut g) => {
                g.default_fbo = p.default_fbo();
                if !crate::fonts::load_all(&mut g) { sing_libretro::log("fontes faltando"); }
                g.debug_layout(self.layout_test);
                self.gfx = Some(g);
            }
            Err(e) => { sing_libretro::log(&format!("renderizador não iniciou: {e}")); return; }
        }
        if self.dev.is_none() { self.dev = Some(device::detect(p.device_info())); }
        self.check_access(p);
        if !self.scanned && self.screen != Sc::Access { self.procurar_jogos(p); self.scanned = true; }
    }
}

impl Central {
    /// Analógico esquerdo vira direcional: só conta a passagem do limite, não cada leitura.
    fn ao_mover_analogico(&mut self, p: &mut Plat, pad: usize, axis: usize, value: f32) {
        if !((axis == AX_LX || axis == AX_LY) && pad < MAX_PADS) { return; }
        let k = (axis == AX_LY) as usize;
        let d = if value < -0.6 { -1 } else if value > 0.6 { 1 } else { 0 };
        if d == self.held[pad][k] { return; }
        self.held[pad][k] = d;
        if d != 0 {
            let b = match (k, d) { (0, -1) => Btn::Left, (0, _) => Btn::Right, (_, -1) => Btn::Up, _ => Btn::Down };
            self.pad_button(p, b);
        }
    }

    /// A biblioteca mudou (procura terminou, jogo novo): refaz as listas e dispara capas e conquistas.
    fn ao_mudar_biblioteca(&mut self) {
        self.lib_seen = self.lib.version();
        self.rebuild_lists();
        self.wake(0.6);
        if !self.scanning && !self.order_all.is_empty() && !self.net.st.busy.load(Ordering::Acquire) { self.net.covers(None); }
        // conquistas: confere as da Sing e sincroniza com o site uma vez por abertura
        if !self.scanning && !self.ach_synced && !matches!(self.screen, Sc::Access | Sc::Profiles) && !self.prof_start {
            self.ach_synced = true;
            self.check_sing();
            if std::env::var_os("SING_TESTE_LAYOUT").is_none() { self.net.cheevos(&self.pdata); }
        }
    }

    /// Testes automáticos: abre a tela pedida em SING_TESTE_TELA assim que a biblioteca estiver pronta.
    fn abrir_tela_de_teste(&mut self, p: &mut Plat) {
        // a sincronização também se testa com a biblioteca vazia (aparelho que vai receber)
        if self.teste_tela.as_deref() == Some("sincronia") && !self.lib.scanning.load(Ordering::Acquire) && self.gfx.is_some() {
            self.teste_tela = None;
            self.prof_start = false;
            self.go(Sc::Settings);
            self.set_cat = 5;
            self.open_sync();
        }
        if self.teste_tela.is_none() || self.lib.scanning.load(Ordering::Acquire) || self.tabs_sys.is_empty() { return; }
        let t = self.teste_tela.take().unwrap_or_default();
        let (what, arg) = t.split_once(':').unwrap_or((t.as_str(), "1"));
        let n: usize = arg.parse().unwrap_or(1);
        match what {
            "painel" => self.select_tab(n as i32),
            "catalogo" => { self.select_tab(n as i32); self.go(Sc::Catalog); }
            // Configurações → Núcleos com a linha N selecionada (ver os emuladores externos lá embaixo)
            "nucleos" => { self.go(Sc::Settings); self.set_cat = 1; self.set_sel = n; self.pad_mode = true; }
            "config" => { self.go(Sc::Settings); self.set_cat = n.min(SET_CATS.len() - 1); }
            "perfis" => {
                self.open_profiles();
                if n >= 2 { self.prof_manage = true; }
                if n >= 3 { self.prof_edit = Some(self.profiles.len().saturating_sub(1)); self.dlg_t = self.t; }
            }
            "conquistas" => { self.ach_filter = n.min(conquistas::ACH_FILTERS.len() - 1); self.ach_banners.clear(); self.open_achievements(); }
            "dialogo" => { self.dlg_core = true; self.dlg_t = self.t; self.dlg_msg = if n == 2 { "ext:rpcs3".into() } else { "ppsspp".into() }; }
            // aviso do celular sobre o primeiro jogo da lista (o console vem dele)
            // abre o jogo N da lista (testes de ponta a ponta do emulador externo)
            "jogar" => if let Some(&gi) = self.order_all.get(n.saturating_sub(1)) { self.launch(p, gi); },
            "aviso" => { self.dlg_all = 4; self.dlg_all_sel = 1; self.dlg_game = 0; self.dlg_t = self.t; }
            "todos" => {
                self.all_asked = true;
                if n == 3 { self.do_action(p, A::AllGo, 0); } else { self.dlg_all = n.clamp(1, 2) as u8; self.dlg_t = self.t; }
            }
            "atualizacao" => {
                *self.net.st.upd_offer.lock().unwrap() = Some(crate::update::Oferta::exemplo());
                self.open_update_offer();
                self.dlg_all_sel = n.saturating_sub(1).min(1);
            }
            "foco" => { self.pad_mode = true; self.zone = n.min(Z_COUNT - 1); }
            _ => {}
        }
    }

    /// O que a central pergunta uma vez ao abrir: quem vai jogar e se baixa os emuladores que faltam.
    fn perguntas_de_abertura(&mut self) {
        // abertura: "quem vai jogar?" (não aparece ao voltar de um jogo)
        if self.prof_start && self.screen != Sc::Access && self.teste_tela.is_none() {
            self.prof_start = false;
            self.open_profiles();
        }
        // primeira abertura (versão leve): oferece baixar de uma vez os emuladores que não vieram junto
        // no R36S (Sing OS) a central não oferece baixar núcleos (vêm no sistema)
        if !cfg!(feature = "kms") && !self.all_asked && !matches!(self.screen, Sc::Access | Sc::Profiles) && self.teste_tela.is_none() && !self.lib.scanning.load(Ordering::Acquire) {
            self.all_asked = true;
            let mark = self.data.join("emuladores-perguntado");
            if !mark.exists() && std::env::var_os("SING_TESTE_LAYOUT").is_none() {
                let _ = std::fs::write(&mark, b"1");
                if !self.missing_cores().is_empty() { self.dlg_all = 1; self.dlg_all_sel = 0; self.dlg_t = self.t; self.wake(0.5); }
            }
        }
    }

    /// Resultado da procura de atualização: avisa, guarda a oferta para perguntar ou abre o instalador.
    fn acompanhar_atualizacao(&mut self, p: &mut Plat) {
        let st = self.net.st.clone();
        let ur = st.upd_runs.load(Ordering::Acquire);
        if ur != self.upd_runs_seen {
            self.upd_runs_seen = ur;
            let k = st.upd_state.load(Ordering::Acquire);
            let m = st.upd_msg.lock().unwrap().clone();
            // sozinho só fala do que importa; quando a pessoa pediu, conta tudo
            if k == 9 { self.upd_pending = true; }
            else if self.upd_forced || matches!(k, 4 | 5) { self.show_toast(&m, 5.0); }
            self.upd_forced = false;
            // Android: abre o instalador do sistema, que pede a confirmação
            if k == 5 && cfg!(target_os = "android") {
                if let Some(f) = st.upd_file.lock().unwrap().clone() { p.install_update(&f.to_string_lossy()); }
            }
        }
        if matches!(st.upd_state.load(Ordering::Acquire), 1 | 2) && self.screen == Sc::Settings { self.wake(0.5); }
        // versão nova: pergunta assim que não houver outra janela nem a escolha de perfil na frente
        if self.upd_pending && self.dlg_all == 0 && !self.dlg_core && self.prof_edit.is_none() && !matches!(self.screen, Sc::Access | Sc::Profiles) {
            self.upd_pending = false;
            self.open_update_offer();
        }
    }

    /// Avisos das tarefas de rede (conquistas, capas, núcleo baixado) que chegaram desde o último quadro.
    fn acompanhar_rede(&mut self, p: &mut Plat) {
        let st = self.net.st.clone();
        let ar = st.ach_runs.load(Ordering::Acquire);
        if ar != self.ach_runs_seen {
            self.ach_runs_seen = ar;
            let m = st.ach_msg.lock().unwrap().clone();
            if !m.is_empty() { self.show_toast(&m, 4.0); }
        }
        let av = st.ach_ver.load(Ordering::Acquire);
        if av != self.ach_ver_seen { self.ach_ver_seen = av; self.check_sing(); self.wake(0.3); }
        let runs = st.covers_runs.load(Ordering::Acquire);
        if runs != self.runs_seen { self.runs_seen = runs; let m = st.status.lock().unwrap().clone(); self.show_toast(&m, 4.0); }
        let cv = st.covers_version.load(Ordering::Acquire);
        if cv != self.covers_seen { self.covers_seen = cv; self.covers.forget_missing(); self.wake(0.3); }
        self.acompanhar_externo(p);
        // o núcleo que faltava chegou: abre o jogo que estava esperando por ele
        if self.dlg_core && st.core_state.load(Ordering::Acquire) == 2 && *st.core_id.lock().unwrap() == self.dlg_msg {
            self.dlg_core = false;
            let gi = self.dlg_game;
            self.launch(p, gi);
        }
    }
}

/// Teclado na central: setas navegam, Enter/Espaço confirmam, Esc/Backspace voltam.
fn botao_da_tecla(key: &Key) -> Option<Btn> {
    match key {
        Key::Up => Some(Btn::Up), Key::Down => Some(Btn::Down), Key::Left => Some(Btn::Left), Key::Right => Some(Btn::Right),
        Key::Enter | Key::Space => Some(Btn::A),
        Key::Escape | Key::Backspace => Some(Btn::B),
        Key::Tab => Some(Btn::Select),
        Key::Char('q') => Some(Btn::L1), Key::Char('e') => Some(Btn::R1), Key::Char('y') => Some(Btn::Y),
        _ => None,
    }
}

impl Screen for Central {
    fn event(&mut self, p: &mut Plat, e: &Ev) {
        self.t = p.now();
        match e {
            Ev::Quit => self.running = false,
            Ev::WindowReady => { self.init_gl(p); self.wake(1.0); }
            Ev::Resume => { self.check_access(p); self.wake(0.5); }
            Ev::Pause => self.lib.save(),
            Ev::Back => { self.back(); self.wake(0.5); }
            Ev::TouchDown { .. } | Ev::TouchMove { .. } | Ev::TouchUp { .. } => self.on_touch(p, e),
            Ev::Scroll { dx, dy } => self.on_scroll(*dx, *dy),
            Ev::PadDown { btn, .. } => self.pad_button(p, *btn),
            Ev::PadAxis { pad, axis, value } => self.ao_mover_analogico(p, *pad, *axis, *value),
            Ev::PadAdded { .. } => self.show_toast("Controle conectado", 2.0),
            Ev::Key { key, down: true, .. } => { if let Some(b) = botao_da_tecla(key) { self.pad_button(p, b); } }
            Ev::Hover { .. } => {}
            _ => {}
        }
    }

    fn frame(&mut self, p: &mut Plat) -> Flow {
        if !self.running { self.lib.save(); return Flow::Exit; }
        self.t = p.now();
        self.dt = (self.t - self.last).min(0.1);
        self.last = self.t;
        if p.take_redraw() { self.wake(0.2); }
        self.check_picked(p);
        if self.sync.is_some() { self.sync_tick(p); }
        // Android: a rede só deixa passar anúncios de outros aparelhos com a trava pedida
        if self.sync.is_some() != self.lan_on { self.lan_on = self.sync.is_some(); p.rede_local(self.lan_on); }
        if self.lib.version() != self.lib_seen { self.ao_mudar_biblioteca(); }
        self.abrir_tela_de_teste(p);
        self.perguntas_de_abertura();
        self.acompanhar_atualizacao(p);
        self.acompanhar_rede(p);
        self.atualizar_externos(p, false);
        if self.screen == Sc::Home && self.recs.len() > 1 && self.t >= self.hero_switch_at && !self.tc.down { self.hero_go(self.hero_i as i32 + 1); }
        let Some(mut g) = self.gfx.take() else { return Flow::Wait(Some(0.3)) };
        if self.covers.pump(&mut g, self.t) { self.wake(0.1); }
        if self.t < self.wake_until || self.t - self.screen_t < 1.0 {
            if std::env::var_os("SING_DBG").is_some() { eprintln!("desenho t={:.2} wake={:.2} busy={} covers_pend={}", self.t, self.wake_until - self.t, self.net.st.busy.load(Ordering::Relaxed), self.covers.pending()); }
            self.draw(&mut g, p);
            self.gfx = Some(g);
            p.swap();
            Flow::Poll
        } else {
            self.gfx = Some(g);
            // parado: dorme até o próximo evento (ou a próxima troca do carrossel)
            // com a sincronização aberta, confere a thread 4 vezes por segundo (sem desenhar se nada mudou)
            let until = if self.sync.is_some() { 0.25 } else if self.screen == Sc::Home && self.recs.len() > 1 { self.hero_switch_at - self.t } else { 2.0 };
            Flow::Wait(Some(until.clamp(0.016, 1.0)))
        }
    }
}
