//! Configurações: as linhas de cada categoria e o que cada uma muda.
use super::*;
use crate::library::Settings;

fn ligado(b: bool) -> &'static str { if b { "LIGADO" } else { "DESLIGADO" } }

impl Central {
    /// Linhas de Configurações → Sobre que cuidam da atualização pelo GitHub.
    fn update_rows(&mut self) {
        let st = self.net.st.clone();
        let tem = crate::update::chave(&self.data, &self.user).is_some();
        let k = st.upd_state.load(Ordering::Acquire);
        let v = match k {
            1 | 2 => match st.upd_progress.load(Ordering::Relaxed) { 0 => "conferindo…".to_string(), n => format!("baixando {}%", n / 100) },
            0 => String::new(),
            _ => st.upd_msg.lock().unwrap().clone(),
        };
        let ajuda = if cfg!(feature = "kms") {
            "Com Wi-Fi, o Sing OS confere no máximo a cada 6 horas, baixa a versão nova e instala quando ligar de novo."
        } else {
            "Sozinha, a central confere no máximo a cada 6 horas, sem atrapalhar nada."
        };
        let auto = self.lib.data.lock().unwrap().set.auto_update;
        self.srow(RowKind::Toggle, 54, "Atualizar sozinho", if auto { "ligado" } else { "perguntar antes" },
            "Ligado: baixa e instala a versão nova sem perguntar. Desligado: mostra o que mudou e você escolhe se atualiza.");
        if k == 9 {
            let nv = st.upd_offer.lock().unwrap().as_ref().map(|o| o.ver.clone()).unwrap_or_default();
            self.srow(RowKind::Action, 55, "Ver o que mudou e atualizar", &format!("versão {nv}"), "");
        }
        self.srow(RowKind::Action, 51, "Procurar atualização agora", &v, ajuda);
        if k == 5 && cfg!(target_os = "android") { self.srow(RowKind::Action, 52, "Instalar atualização", "", "Abre o instalador do Android. Instala por cima: jogos, saves e capas ficam."); }
        // a chave só é necessária se o repositório voltar a ser privado
        let ajuda_chave = if cfg!(feature = "kms") { "Só se o repositório for privado: arquivo github.txt no cartão." } else { "Só se o repositório for privado: token só leitura do GitHub. Fica só neste aparelho." };
        self.srow(RowKind::Action, 50, "Chave do GitHub", if tem { "guardada" } else { "não precisa" }, ajuda_chave);
        if tem && !cfg!(feature = "kms") { self.srow(RowKind::Action, 53, "Apagar a chave", "", "As atualizações continuam, sem chave."); }
    }

    /// Linha do PortMaster em Núcleos: no Sing OS vem no sistema e instala no cartão ao abrir;
    /// no Windows e no Android não existe (os ports são programas Linux ARM de portátil).
    fn portmaster_row(&mut self, s: usize) {
        if portmaster_sistema().is_none() {
            let (v, help) = if cfg!(feature = "kms") {
                ("PortMaster · não veio no sistema", "Esta imagem do Sing OS não trouxe o PortMaster.")
            } else {
                ("PortMaster · só no Sing OS", "Os ports do PortMaster são jogos recompilados para Linux de portátil (R36S e parecidos). Não rodam no Windows nem no Android.")
            };
            self.srow(RowKind::Info, 0, SYSTEMS[s].name, v, help);
            return;
        }
        let v = match portmaster_cartao() {
            Some(ver) => format!("PortMaster · embutido · {ver} no cartão"),
            None => "PortMaster · embutido · instala ao abrir".into(),
        };
        let help = if self.touch_ui { "Vem no Sing OS. Toque para instalar ou atualizar no cartão (roms/ports) e abrir a loja de ports." } else { "Vem no Sing OS. Aperte A para instalar ou atualizar no cartão (roms/ports) e abrir a loja de ports." };
        self.srow(RowKind::Action, 100 + s, SYSTEMS[s].name, &v, help);
    }

    pub(super) fn srow(&mut self, kind: RowKind, id: usize, label: &str, value: &str, help: &str) {
        self.srows.push(SRow { kind, id, label: label.into(), value: value.into(), help: help.into() });
    }

    pub(super) fn build_settings(&mut self, p: &Plat) {
        self.srows.clear();
        let set = self.lib.settings();
        match self.set_cat {
            0 => self.linhas_biblioteca(&set),
            1 => self.linhas_nucleos(),
            2 => self.linhas_controles(&set, p),
            3 => self.linhas_jogo(&set),
            4 => self.linhas_conquistas(),
            5 => self.linhas_sincronizar(),
            _ => self.linhas_sobre(),
        }
        if self.set_sel >= self.srows.len() { self.set_sel = self.srows.len().saturating_sub(1); }
    }

    /// Biblioteca: pasta de ROMs, procura, capas, BIOS e saves.
    fn linhas_biblioteca(&mut self, set: &Settings) {
        self.srow(RowKind::Action, 1, "Pasta de ROMs", &set.rom_dir, "Um console por pasta: snes, nes, gba, gb, gbc, md, ps1, n64, psp, nds, dc, arcade…");
        let v = format!("{} jogos", self.order_all.len());
        self.srow(RowKind::Action, 2, if self.scanning { "Procurando jogos…" } else { "Procurar jogos agora" }, &v, "Lê a pasta de novo. Também acontece sozinho toda vez que a central abre.");
        let help = if cfg!(target_os = "android") { "Além da pasta de ROMs: Download, Documents, Emulation/roms, RetroArch/roms e cartão SD, e os jogos instalados no celular (abrem direto daqui)." }
            else { "Além da pasta de ROMs: Downloads, Documentos, Emulation/roms, RetroArch/roms e discos externos, e os jogos instalados pela Steam, GOG e Epic (abrem pela loja)." };
        self.srow(RowKind::Toggle, 6, "Procurar no aparelho todo", ligado(set.procurar_aparelho), help);
        let st = self.net.st.status.lock().unwrap().clone();
        let busy = self.net.st.busy.load(Ordering::Acquire);
        let v = if busy && self.net.st.core_state.load(Ordering::Acquire) != 1 {
            format!("{}%", self.net.st.progress.load(Ordering::Acquire) / 100)
        } else if st.is_empty() { "libretro-thumbnails".into() } else { st };
        self.srow(RowKind::Action, 3, "Baixar capas reais", &v, "Capa e uma tela de cada jogo, do acervo aberto do libretro (o mesmo do RetroArch).");
        if !self.touch_ui { self.srow(RowKind::Action, 4, "Abrir a pasta de ROMs", "", "Abre no gerenciador de arquivos para você colocar jogos."); }
        let b = self.user.join("bios").to_string_lossy().into_owned();
        self.srow(RowKind::Info, 0, "BIOS", &b, "Coloque aqui as BIOS que você tem (Saturn, PS1 opcional). A central nunca baixa BIOS.");
        let s = self.user.join("saves").to_string_lossy().into_owned();
        self.srow(RowKind::Info, 0, "Saves e estados", &s, "Mesmos nomes do RetroArch: dá para copiar saves antigos para cá.");
    }

    /// Núcleos: baixar todos e o emulador de cada console.
    fn linhas_nucleos(&mut self) {
        let dl_id = self.net.st.core_id.lock().unwrap().clone();
        let dl_on = self.net.st.core_state.load(Ordering::Acquire) == 1;
        let missing = self.missing_cores().len();
        let v = if dl_on && self.net.st.busy.load(Ordering::Acquire) { self.net.st.status.lock().unwrap().clone() } else if missing == 0 { "todos instalados".into() } else { format!("faltam {missing}") };
        self.srow(RowKind::Action, 5, "Baixar todos os núcleos", &v, "Baixa de uma vez os emuladores que não vieram no app (precisa de internet; alguns são grandes).");
        for (s, sd) in SYSTEMS.iter().enumerate() {
            if crate::systems::is_native(s) { continue; }
            let cdef = self.lib.core_for(s);
            let id = cdef.plat_id();
            if id == PORT_CORE { self.portmaster_row(s); continue; }
            // PS3, Switch… não existem no Sing OS
            if !cdef.disponivel() { continue; }
            if let Some(e) = crate::externos::por_id(id) { self.linha_externo(s, e, dl_on && dl_id == id); continue; }
            let nopt = sd.cores.iter().filter(|c| c.disponivel()).count();
            let cp = self.core_installed(id);
            let st = if dl_on && dl_id == id { "baixando…" } else if let Some(p) = &cp { if self.core_embedded(p) { "embutido" } else { "instalado" } } else if self.touch_ui { "toque para baixar" } else { "clique para baixar" };
            let v = format!("{} · {st}", cdef.label);
            let help = match self.rating(sd.weight) { 2 => "Pesado para este aparelho: pode engasgar.", 1 => "Roda com ajustes automáticos para este aparelho.", _ => "" };
            self.srow(if nopt > 1 { RowKind::Choice } else { RowKind::Action }, 100 + s, sd.name, &v, help);
        }
    }

    /// Controles: botões na tela (toque) ou teclado, e os controles conectados.
    fn linhas_controles(&mut self, set: &Settings, p: &Plat) {
        if self.touch_ui {
            self.srow(RowKind::Choice, 20, "Opacidade dos botões na tela", &format!("{}%", set.touch_opacity), "Os botões somem sozinhos quando um controle é usado.");
            self.srow(RowKind::Choice, 21, "Tamanho dos botões na tela", &format!("{}%", set.touch_size), "Também dá para mudar no meio do jogo: menu de pausa → Tamanho dos botões.");
            self.srow(RowKind::Toggle, 22, "Vibrar ao tocar", ligado(set.vibrate), "");
        } else {
            self.srow(RowKind::Info, 0, "Teclado no jogo", "Setas · Z X A S · Enter · Esc", "Z=B, X=A, A=Y, S=X, Q/W=L/R, Enter=Start, Backspace=Select, Esc=menu, Tab=acelerar.");
        }
        let mut np = 0;
        for i in 0..MAX_PADS {
            let pd = p.pad(i);
            if pd.connected {
                let name = if pd.name.is_empty() { "Controle".to_string() } else { pd.name.clone() };
                self.srow(RowKind::Info, 0, &name, &format!("Jogador {}", i + 1), "");
                np += 1;
            }
        }
        if np == 0 {
            let help = if self.touch_ui { "Pareie um controle Bluetooth no Android e aperte qualquer botão. Xbox, DualShock, DualSense, 8BitDo e genéricos funcionam." }
                else { "Conecte por USB ou Bluetooth e aperte qualquer botão. Xbox, DualShock, DualSense, 8BitDo e genéricos funcionam." };
            self.srow(RowKind::Info, 0, "Nenhum controle detectado ainda", "", help);
        }
    }

    /// Jogo: salvamento automático, imagem e quadros por segundo.
    fn linhas_jogo(&mut self, set: &Settings) {
        self.srow(RowKind::Toggle, 30, "Salvamento automático", ligado(set.autosave), "Salva o jogo a cada 5 minutos e ao sair. Ao reabrir, pergunta se continua dele ou abre normalmente. Dá para desligar jogo por jogo no menu de pausa.");
        self.srow(RowKind::Toggle, 31, "Imagem suave", ligado(set.smooth), "Desligado: pixels nítidos (recomendado para 2D).");
        self.srow(RowKind::Toggle, 32, "Mostrar quadros por segundo", ligado(set.show_fps), "");
    }

    /// Conquistas: conta do RetroAchievements e sincronização.
    fn linhas_conquistas(&mut self) {
        let busy = self.net.st.ach_busy.load(Ordering::Acquire);
        match self.ach_user.clone() {
            Some(u) => self.srow(RowKind::Action, 40, "Conta do RetroAchievements", &u, "Conquistas dos jogos emulados. Só o token fica guardado, nunca a senha."),
            None => self.srow(RowKind::Action, 40, "Conta do RetroAchievements", "Entrar", "Conquistas dos jogos emulados. Só o token fica guardado, nunca a senha."),
        }
        let v = if busy { self.net.st.status.lock().unwrap().clone() } else if self.ach_queue > 0 { format!("{} na fila", self.ach_queue) } else { "em dia".into() };
        self.srow(RowKind::Action, 41, "Sincronizar agora", &v, "Manda o que foi feito sem internet e busca as conquistas dos jogos novos.");
        self.srow(RowKind::Action, 42, "Ver conquistas", "", "Também pelo troféu no alto da tela.");
        self.srow(RowKind::Info, 0, "Sem internet", "funciona", "As conquistas desbloqueiam offline e sobem quando a conexão voltar.");
        self.srow(RowKind::Info, 0, "O que fica guardado", "só o necessário", "Regras dos jogos da biblioteca, o que você desbloqueou e os ícones das conquistas que você tem.");
        if self.ach_user.is_some() { self.srow(RowKind::Action, 43, "Sair da conta", "", "O que ainda não subiu continua na fila para a próxima conta."); }
        if busy { self.wake(0.3); }
    }

    /// Sincronizar com outro aparelho: o que é e como protege.
    fn linhas_sincronizar(&mut self) {
        self.srow(RowKind::Action, 60, "Sincronizar com outro aparelho", "abrir", "Os dois aparelhos na mesma rede, com esta tela aberta nos dois.");
        self.srow(RowKind::Info, 0, "Clonar como meu", "tudo", "Jogos, capas, perfis, saves, conquistas, conta RetroAchievements, configurações, BIOS e redes Wi-Fi.");
        self.srow(RowKind::Info, 0, "Só jogos", "todos, uma plataforma ou escolhidos", "Para o aparelho de outra pessoa: contas e senhas nunca vão.");
        self.srow(RowKind::Info, 0, "Segurança", "cifrado de ponta a ponta", "Os dois mostram o mesmo código de 6 dígitos para você conferir. Depois, tudo vai cifrado (X25519 + ChaCha20-Poly1305).");
        self.srow(RowKind::Info, 0, "Se a conexão cair", "nada se perde", "Cada arquivo só troca o antigo quando chega inteiro e conferido (SHA-256). Na próxima vez, continua de onde parou.");
        self.srow(RowKind::Info, 0, "Leveza", "só com a tela aberta", "Fora da tela de sincronização, nada fica ligado nem escutando a rede.");
    }

    /// Sobre: memória, versão, atualização, diagnóstico e o aparelho.
    fn linhas_sobre(&mut self) {
        if self.t - self.mem_t > 1.0 { self.mem_kb = crate::plat::read_mem_kb().0; self.mem_t = self.t; }
        let mem = if self.mem_kb > 0 { format!("{:.1} MB", self.mem_kb as f64 / 1024.0) } else { "—".into() };
        self.srow(RowKind::Info, 0, "Memória da central agora", &mem, "Memória real deste processo. Durante o jogo, a central sai da memória e fica só o player.");
        let os = if cfg!(target_os = "android") { "Android" } else if cfg!(windows) { "Windows" } else { "Linux" };
        self.srow(RowKind::Info, 0, "Versão", &format!("Sing Arcade {VERSION} · {os} · Rust"), "");
        self.update_rows();
        if let Some(l) = std::fs::read_to_string(self.data.join("diagnostico.txt")).ok().and_then(|t| t.lines().last().map(String::from)) {
            let f: Vec<&str> = l.splitn(3, '\t').collect();
            if f.len() == 3 { self.srow(RowKind::Info, 0, "Último fechamento inesperado", f[0], &format!("{} · {}", f[1], f[2])); }
        }
        if let Some(d) = self.dev.clone() {
            self.srow(RowKind::Info, 0, "Aparelho", &d.raw.model, "");
            self.srow(RowKind::Info, 0, "Chip", &d.raw.soc, "");
            let v = if d.raw.max_mhz > 0 { format!("{} núcleos · até {:.1} GHz · {:.1} GB de RAM", d.raw.cores, d.raw.max_mhz as f64 / 1000.0, d.raw.ram_mb as f64 / 1024.0) }
                else { format!("{} núcleos · {:.1} GB de RAM", d.raw.cores, d.raw.ram_mb as f64 / 1024.0) };
            self.srow(RowKind::Info, 0, "Processador e memória", &v, "");
            self.srow(RowKind::Info, 0, "GPU", &d.raw.gpu, "");
            let why = format!("Pela {}. PSP, N64, DC, PS1 e DS se ajustam a isso.", d.reason);
            self.srow(RowKind::Info, 0, "Nível do aparelho", &format!("{} ({} de 4)", device::tier_name(d.tier), d.tier), &why);
        }
        let v = format!("{} de {}", self.covers.loaded(), self.covers.max_loaded);
        self.srow(RowKind::Info, 0, "Capas na memória de vídeo", &v, "Só as que estão na tela e em volta; as outras são soltas sozinhas.");
        self.srow(RowKind::Info, 0, "Núcleos", "libretro (buildbot oficial)", "Os principais vêm com o app; os outros são baixados quando aparece um jogo do console.");
        self.srow(RowKind::Info, 0, "Uso", "Pessoal, sem ROMs nem BIOS", "A central nunca baixa nem inclui jogos, BIOS, firmware ou chaves.");
    }

    pub(super) fn settings_change(&mut self, p: &mut Plat, id: usize, dir: i32) {
        // "usar um já instalado" (PC) / "site oficial" (celular) do emulador externo do console
        if (400..400 + SYSTEMS.len()).contains(&id) {
            if let Some(e) = crate::externos::por_id(self.core_id(id - 400)) {
                if cfg!(target_os = "android") { p.open_url(e.site); } else { self.apontar_externo(p, e); }
            }
            return;
        }
        if (100..100 + SYSTEMS.len()).contains(&id) {
            let s = id - 100;
            // só os que existem aqui (no celular não aparece RPCS3; no PC não aparece ARMSX2)
            let cores: Vec<&crate::systems::CoreDef> = SYSTEMS[s].cores.iter().filter(|c| c.disponivel()).collect();
            let cur_id = self.lib.core_for(s).id;
            let cur = cores.iter().position(|c| c.id == cur_id).unwrap_or(0);
            if cores.len() > 1 && dir != 0 {
                let n = cores.len() as i32;
                let nc = ((cur as i32 + dir + n) % n) as usize;
                {
                    let mut d = self.lib.data.lock().unwrap();
                    d.set.core_choice.retain(|(k, _)| k != SYSTEMS[s].id);
                    d.set.core_choice.push((SYSTEMS[s].id.into(), cores[nc].id.into()));
                }
                self.lib.save_settings();
            } else if dir == 0 && self.core_id(s) == PORT_CORE {
                // PortMaster: abrir instala/atualiza no cartão e abre a loja de ports
                #[cfg(feature = "kms")]
                if portmaster_sistema().is_some() { p.launch_port(crate::library::PORTMASTER); return; }
                self.show_toast(if cfg!(feature = "kms") { "Este Sing OS veio sem o PortMaster" } else { "PortMaster só roda no Sing OS (R36S)" }, 3.0);
            } else if dir == 0 && crate::externos::e_externo(self.core_id(s)) {
                self.acao_externo(p, s);
            } else if dir == 0 {
                let id = self.core_id(s);
                if self.core_installed(id).is_none() { self.net.core(id); self.show_toast("Baixando o núcleo…", 2.5); }
                else { self.show_toast("Este núcleo já está pronto", 2.0); }
            }
            return;
        }
        let step = if dir != 0 { dir } else { 1 };
        let mut changed = true;
        {
            let mut d = self.lib.data.lock().unwrap();
            let s = &mut d.set;
            match id {
                20 => { s.touch_opacity += step * 10; if s.touch_opacity > 100 { s.touch_opacity = if dir != 0 { 100 } else { 30 }; } s.touch_opacity = s.touch_opacity.max(30); }
                21 => { s.touch_size += step * 10; if s.touch_size > 160 { s.touch_size = if dir != 0 { 160 } else { 70 }; } s.touch_size = s.touch_size.max(70); }
                22 => s.vibrate = !s.vibrate,
                6 => s.procurar_aparelho = !s.procurar_aparelho,
                30 => s.autosave = !s.autosave,
                31 => s.smooth = !s.smooth,
                32 => s.show_fps = !s.show_fps,
                54 => s.auto_update = !s.auto_update,
                _ => changed = false,
            }
        }
        if changed {
            self.lib.save_settings();
            if id == 6 { self.procurar_jogos(p); self.show_toast("Procurando jogos…", 2.0); }
            return;
        }
        match id {
            1 => p.pick_folder(),
            2 => { self.procurar_jogos(p); self.show_toast("Procurando jogos…", 2.0); }
            3 => { self.net.covers_now(); self.show_toast("Procurando capas…", 2.5); }
            4 => { let d = self.rom_dir.clone(); let _ = std::fs::create_dir_all(&d); p.open_url(&d); }
            40 => { p.ask_login(); }
            41 => { self.net.cheevos(&self.pdata); self.show_toast("Sincronizando conquistas…", 2.0); }
            42 => self.open_achievements(),
            60 => self.open_sync(),
            50 => {
                if cfg!(feature = "kms") { self.show_toast("Escreva a chave no arquivo github.txt do cartão (partição SING_DADOS)", 4.0); }
                else { self.text_for = TEXT_CHAVE; p.ask_text("Chave do GitHub (só leitura)", ""); }
            }
            51 => { self.upd_forced = true; self.net.update(true); self.show_toast("Procurando atualização…", 2.0); }
            52 => if let Some(f) = self.net.st.upd_file.lock().unwrap().clone() { p.install_update(&f.to_string_lossy()); },
            55 => self.open_update_offer(),
            53 => { crate::update::apagar_chave(&self.data); self.show_toast("Chave apagada", 2.5); }
            43 => { crate::cheevos::logout(&self.pdata); self.ach_refresh(); self.show_toast("Você saiu da conta", 2.0); }
            5 => {
                let m = self.missing_cores();
                if m.is_empty() { self.show_toast("Todos os núcleos já estão instalados", 2.5); }
                else if self.net.st.core_state.load(Ordering::Acquire) == 1 { self.dlg_all = 2; self.dlg_t = self.t; self.wake(0.5); }
                else { self.dlg_all = 1; self.dlg_all_sel = 0; self.dlg_t = self.t; self.wake(0.5); }
            }
            _ => {}
        }
    }

    pub(super) fn draw_settings(&mut self, g: &mut Gfx, p: &Plat) {
        self.build_settings(p);
        let u = self.u;
        let (w, h, tb) = (self.w, self.h, self.tb);
        let a = ease_out((self.t - self.screen_t) / 0.4) as f32;
        let x = self.padl;
        let y = tb + 46.0 * u;
        g.text(F_TITLE, 24.0 * u, x, y, TEXT, a, "CONFIGURAÇÕES", 0.0);
        let lw = 160.0 * u;
        for (i, c) in SET_CATS.iter().enumerate() {
            let cy = y + 22.0 * u + i as f32 * 36.0 * u;
            let on = i == self.set_cat;
            if on { g.para(x - 8.0 * u, cy, lw, 30.0 * u, 5.0 * u, self.accent, a); }
            g.text(F_TEXT, 13.0 * u, x + 6.0 * u, cy + 20.0 * u, if on { BG } else { SOFT }, a, c, 0.0);
            self.hit(x - 8.0 * u, cy, lw, 30.0 * u, A::SetCat, i);
        }
        let px = x + lw + 30.0 * u;
        let pw = w - self.padr - px;
        let rh = 50.0 * u;
        let top = tb + 16.0 * u;
        let view = h - top - 8.0 * u;
        let n = self.srows.len();
        if !(self.tc.down && self.tc_target == Tg::Set) {
            let mut want = self.set_scroll;
            if self.pad_mode {
                let s = self.set_sel as f32;
                if s * rh < want { want = s * rh; }
                if s * rh + rh > want + view { want = s * rh + rh - view; }
            }
            want = want.clamp(0.0, (n as f32 * rh - view).max(0.0));
            self.set_scroll = approach(self.set_scroll, want, self.dt as f32, 14.0);
            if (self.set_scroll - want).abs() > 0.5 { self.wake(0.05); }
        }
        g.clip(px - 10.0 * u, top, pw + 20.0 * u, view);
        for i in 0..n {
            let ry = top + i as f32 * rh - self.set_scroll;
            if ry > h || ry + rh < top { continue; }
            let ia = a * ease_out((self.t - self.screen_t - 0.03 * i as f64) / 0.3) as f32;
            let sel = self.pad_mode && i == self.set_sel;
            let r = &self.srows[i];
            let (kind, help_empty) = (r.kind, r.help.is_empty());
            g.rect(px, ry + 2.0 * u, pw, rh - 4.0 * u, SURF, ia * if sel { 1.0 } else { 0.7 });
            if sel { g.rect(px, ry + 2.0 * u, 3.0 * u, rh - 4.0 * u, self.accent, ia); }
            let tog = kind == RowKind::Toggle;
            let vc = if tog { if r.value == "LIGADO" { GREEN } else { MUTED } } else { SOFT };
            let (vf, vs, sp) = if tog { (F_MONO, 10.0 * u, 1.5 * u) } else { (F_TEXT, 11.5 * u, 0.0) };
            let maxv = pw * 0.44;
            let vw = g.text_w(vf, vs, &r.value, sp).min(maxv);
            let vx = px + pw - 14.0 * u - vw - if kind == RowKind::Choice { 16.0 * u } else { 0.0 };
            g.text_fit(vf, vs, vx, ry + 29.0 * u, maxv, vc, ia, &r.value, sp);
            let lmax = vx - 14.0 * u - (px + 14.0 * u);
            g.text_fit(F_TEXT, 13.0 * u, px + 14.0 * u, ry + if help_empty { 29.0 } else { 21.0 } * u, (pw * 0.48).min(lmax), TEXT, ia, &r.label, 0.0);
            if !help_empty { g.text_fit(F_TEXT, 9.5 * u, px + 14.0 * u, ry + 37.0 * u, (pw * 0.52).min(lmax), MUTED, ia, &r.help, 0.0); }
            if kind == RowKind::Choice {
                let ax = px + pw - 18.0 * u;
                g.tri(ax, ry + 20.0 * u, ax + 7.0 * u, ry + 25.0 * u, ax, ry + 30.0 * u, SOFT, ia);
                self.hit(px + pw * 0.5, ry, pw * 0.25, rh, A::SetLeft, i);
                self.hit(px + pw * 0.75, ry, pw * 0.25, rh, A::SetRight, i);
                self.hit(px, ry, pw * 0.5, rh, A::SetRight, i);
            } else if kind != RowKind::Info { self.hit(px, ry, pw, rh, A::SetRow, i); }
        }
        g.noclip();
        if self.set_cat == 6 { self.wake(1.0); }
    }
}
