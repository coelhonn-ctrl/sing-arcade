//! Tela "Sincronizar com outro aparelho" (Configurações → Sincronizar).
//! Enquanto ela está aberta existe a thread da sincronização; fechou, tudo para.
use super::*;
use crate::sincronia::itens::{Lugar, Modo, Plano};
use crate::sincronia::{self, Cmd, Fase, JogoRemoto, Sincronia};

/// `text_for` da janelinha que pede o endereço do outro aparelho.
pub(super) const TEXT_ENDERECO: usize = 1001;

pub(super) struct SyncUi {
    s: Sincronia,
    from: Sc,
    sel: usize,
    scroll: f32,
    rows: Vec<SRow>,
    enviar: bool,
    modo: Modo,
    sys_i: usize,
    saves: bool,
    marcados: Vec<bool>,
    picker: bool,
    pick_sys: Option<usize>,
    btn: usize,
    fase: Fase,
    fase_t: f64,
    fim_feito: bool,
    vel: (f64, u64, f64),
    /// passo do roteiro de teste (SING_TESTE_SINC)
    roteiro: u8,
    assinatura: Vec<u64>,
}

const MODOS: [Modo; 4] = [Modo::Meu, Modo::Todos, Modo::Plataforma, Modo::Escolha];

fn bytes(n: u64) -> String {
    let f = n as f64;
    let s = if f >= 1e9 { format!("{:.1} GB", f / 1e9) } else if f >= 1e6 { format!("{:.0} MB", f / 1e6) } else if f >= 1e3 { format!("{:.0} KB", f / 1e3) } else { format!("{n} bytes") };
    s.replace('.', ",")
}

fn duracao(s: f64) -> String {
    let s = s.round() as u64;
    if s < 60 { format!("{s} s") } else if s < 3600 { format!("{} min {} s", s / 60, s % 60) } else { format!("{} h {} min", s / 3600, s % 3600 / 60) }
}

fn modo_nome(m: Modo) -> &'static str {
    match m { Modo::Meu => "Clonar como meu (tudo)", Modo::Todos => "Todos os jogos", Modo::Plataforma => "Jogos de uma plataforma", Modo::Escolha => "Escolher jogos" }
}

impl Central {
    pub(super) fn open_sync(&mut self) {
        if self.sync.is_some() { return; }
        let model = self.dev.as_ref().map(|d| d.raw.model.clone()).filter(|m| !m.trim().is_empty()).unwrap_or_else(|| sincronia::plataforma().into());
        let nome = format!("{} · {}", self.cur_profile().name, model);
        let lugar = Lugar { data: self.data.clone(), user: self.user.clone(), perfil: self.cur_profile().id.clone(), lib: self.lib.clone() };
        self.sync = Some(Box::new(SyncUi {
            s: Sincronia::abrir(nome, lugar), from: self.screen, sel: 0, scroll: 0.0, rows: Vec::new(), enviar: true, modo: Modo::Todos, sys_i: 0,
            saves: true, marcados: Vec::new(), picker: false, pick_sys: None, btn: 0, fase: Fase::Procurando, fase_t: self.t, fim_feito: false, vel: (0.0, 0, 0.0), roteiro: 0, assinatura: Vec::new(),
        }));
        self.go(Sc::Sync);
    }

    /// Sair da tela: `go` solta a sincronização (para a thread e fecha as portas).
    pub(super) fn close_sync(&mut self) {
        let from = self.sync.as_ref().map(|s| s.from).unwrap_or(Sc::Settings);
        self.go(if from == Sc::Sync { Sc::Settings } else { from });
    }

    /// Lista de jogos de quem manda (a ordem é a que o plano usa).
    fn sync_fonte(&self) -> Vec<JogoRemoto> {
        let Some(s) = &self.sync else { return Vec::new() };
        let e = s.s.st.lock().unwrap();
        if s.enviar { e.meus_jogos.clone() } else { e.outro.jogos.clone() }
    }

    fn sync_plats(l: &[JogoRemoto]) -> Vec<(usize, usize)> {
        let mut v: Vec<(usize, usize)> = Vec::new();
        for j in l {
            let Some(s) = j.sys else { continue };
            match v.iter_mut().find(|x| x.0 == s) { Some(x) => x.1 += 1, None => v.push((s, 1)) }
        }
        v.sort_by_key(|x| x.0);
        v
    }

    fn sync_plano(&self, fonte: &[JogoRemoto]) -> Option<Plano> {
        let s = self.sync.as_ref()?;
        let plats = Self::sync_plats(fonte);
        Some(Plano {
            enviar: s.enviar,
            modo: s.modo,
            sistema: plats.get(s.sys_i).map(|x| SYSTEMS[x.0].id.to_string()).unwrap_or_default(),
            jogos: s.marcados.iter().enumerate().filter(|(_, &m)| m).map(|(i, _)| i).collect(),
            saves: s.saves,
        })
    }

    /// Jogos e tamanho do que o plano leva.
    fn sync_conta(plano: &Plano, fonte: &[JogoRemoto]) -> (usize, u64) {
        let sel: Vec<&JogoRemoto> = match plano.modo {
            Modo::Meu | Modo::Todos => fonte.iter().collect(),
            Modo::Plataforma => fonte.iter().filter(|j| j.sys.map(|s| SYSTEMS[s].id) == Some(plano.sistema.as_str())).collect(),
            Modo::Escolha => plano.jogos.iter().filter_map(|&i| fonte.get(i)).collect(),
        };
        (sel.len(), sel.iter().map(|j| j.tam).sum())
    }

    /// Chamado a cada quadro com a tela aberta: acompanha a thread.
    pub(super) fn sync_tick(&mut self, p: &mut Plat) {
        let _ = &p; // só o Android usa (Wi-Fi recebido)
        let t = self.t;
        let Some(s) = self.sync.as_mut() else { return };
        let (fase, pediu, feito) = {
            let mut e = s.s.st.lock().unwrap();
            (e.fase, std::mem::take(&mut e.pediu_atualizar), e.feito)
        };
        if fase != s.fase {
            s.fase = fase;
            s.fase_t = t;
            s.btn = 0;
            s.sel = 0;
            s.scroll = 0.0;
            s.picker = false;
            if fase == Fase::Transferindo { s.vel = (t, feito, 0.0); }
            if fase == Fase::Procurando { s.fim_feito = false; }
        }
        if fase == Fase::Transferindo && t - s.vel.0 > 1.0 {
            let v = (feito.saturating_sub(s.vel.1)) as f64 / (t - s.vel.0);
            s.vel = (t, feito, if s.vel.2 == 0.0 { v } else { s.vel.2 * 0.6 + v * 0.4 });
        }
        if fase == Fase::Fim && !s.fim_feito {
            s.fim_feito = true;
            let r = s.s.st.lock().unwrap().resumo.clone();
            if r.recebeu && r.recarregar {
                // perfis, conquistas e configurações vieram do outro aparelho
                self.profiles = crate::profiles::load(&self.data);
                let i = crate::profiles::current(&self.data, &self.profiles);
                self.use_profile(i);
                self.ach_refresh();
            }
            if !r.wifi.is_empty() {
                #[cfg(target_os = "android")]
                let n = p.add_wifi(&r.wifi);
                #[cfg(not(target_os = "android"))]
                let n = crate::sincronia::wifi::importar(&self.user, &r.wifi);
                let m = if n > 0 { format!("{n} rede(s) Wi-Fi adicionada(s)") } else { "As redes Wi-Fi não entraram (o sistema não deixou)".into() };
                self.show_toast(&m, 4.0);
            }
        }
        if let Ok(r) = std::env::var("SING_TESTE_SINC") { self.sync_roteiro(p, &r); }
        if pediu {
            self.upd_forced = true;
            self.net.update(true);
            self.show_toast("O outro aparelho pediu: procurando a versão nova…", 3.5);
        }
        // só redesenha quando algo mudou (parada, a tela não gasta CPU)
        let assinatura = {
            let Some(s) = self.sync.as_ref() else { return };
            let e = s.s.st.lock().unwrap();
            let v: Vec<u64> = vec![e.fase as u64, e.vizinhos.len() as u64, e.feito / (256 << 10), e.arqs_feitos as u64, e.outro.jogos.len() as u64,
                e.meus_jogos.len() as u64, e.confirmei as u64, e.msg.len() as u64, e.outro.com_info as u64, e.vizinhos.iter().map(|v| v.end.port() as u64).sum()];
            v
        };
        if let Some(s) = self.sync.as_mut() {
            if s.assinatura != assinatura { s.assinatura = assinatura; self.wake(0.45); }
        }
    }

    fn sync_rows(&mut self) {
        let Some(s) = self.sync.as_ref() else { return };
        let mut rows: Vec<SRow> = Vec::new();
        let mut r = |kind: RowKind, id: usize, label: &str, value: &str, help: &str| rows.push(SRow { kind, id, label: label.into(), value: value.into(), help: help.into() });
        let e = s.s.st.lock().unwrap();
        match e.fase {
            Fase::Procurando => {
                for (i, v) in e.vizinhos.iter().enumerate() {
                    r(RowKind::Action, 100 + i, &v.nome, &format!("{} · {}", v.plat, v.versao), &format!("{} · toque para conectar", v.end.ip()));
                }
                if e.vizinhos.is_empty() {
                    let help = if e.descoberta { "Abra esta tela no outro aparelho também, na mesma rede Wi-Fi." } else { "A busca automática não abriu neste aparelho: use o endereço." };
                    r(RowKind::Info, 0, "Procurando aparelhos…", "", help);
                }
                if !cfg!(feature = "kms") { r(RowKind::Action, 90, "Conectar pelo endereço", "", "Se o outro não aparecer: digite o IP que aparece na tela dele."); }
            }
            Fase::Pronto if e.iniciador && s.picker => {
                let fonte = if s.enviar { &e.meus_jogos } else { &e.outro.jogos };
                let n = s.marcados.iter().filter(|&&m| m).count();
                r(RowKind::Action, 10, "Pronto", &format!("{n} marcado(s)"), "");
                let filtro = s.pick_sys.map(|x| SYSTEMS[x].name).unwrap_or("Todas");
                r(RowKind::Choice, 11, "Plataforma", filtro, "");
                for (i, j) in fonte.iter().enumerate() {
                    if s.pick_sys.is_some() && j.sys != s.pick_sys { continue; }
                    let m = s.marcados.get(i).copied().unwrap_or(false);
                    let sys = j.sys.map(|x| SYSTEMS[x].name).unwrap_or("?");
                    r(RowKind::Toggle, 1000 + i, &j.titulo, if m { "LIGADO" } else { "DESLIGADO" }, &format!("{sys} · {}", bytes(j.tam)));
                }
            }
            Fase::Pronto if e.iniciador => {
                let outro = e.outro.nome.split(" · ").next().unwrap_or("").to_string();
                let fonte = if s.enviar { &e.meus_jogos } else { &e.outro.jogos };
                r(RowKind::Choice, 1, "Direção", &if s.enviar { format!("Mandar daqui para {outro}") } else { format!("Trazer de {outro} para cá") }, "");
                let ajuda = match (s.modo, s.enviar) {
                    (Modo::Meu, true) => "Fica igual a este, com perfis, saves, contas, BIOS e Wi-Fi. Só para aparelhos seus.".to_string(),
                    (Modo::Meu, false) => "Este fica igual ao outro, com perfis, saves, contas, BIOS e Wi-Fi.".to_string(),
                    _ => "Só jogos e capas (e os saves, se quiser). Contas e senhas nunca vão nesses modos.".to_string(),
                };
                r(RowKind::Choice, 2, "O que passar", modo_nome(s.modo), &ajuda);
                let plats = Self::sync_plats(fonte);
                if s.modo == Modo::Plataforma {
                    let v = plats.get(s.sys_i).map(|x| format!("{} ({} jogos)", SYSTEMS[x.0].name, x.1)).unwrap_or_else(|| "nenhuma".into());
                    r(RowKind::Choice, 3, "Plataforma", &v, "");
                }
                if s.modo == Modo::Escolha {
                    let n = s.marcados.iter().filter(|&&m| m).count();
                    r(RowKind::Action, 4, "Escolher os jogos", &format!("{n} marcado(s)"), "");
                }
                if s.modo != Modo::Meu { r(RowKind::Toggle, 5, "Levar saves e estados", if s.saves { "LIGADO" } else { "DESLIGADO" }, "Vão para o perfil em uso do aparelho que recebe. O save que já existia lá fica guardado."); }
                let plano = Plano { enviar: s.enviar, modo: s.modo, sistema: plats.get(s.sys_i).map(|x| SYSTEMS[x.0].id.to_string()).unwrap_or_default(),
                    jogos: s.marcados.iter().enumerate().filter(|(_, &m)| m).map(|(i, _)| i).collect(), saves: s.saves };
                let (n, tam) = Self::sync_conta(&plano, fonte);
                r(RowKind::Info, 0, "Jogos", &format!("{n} · {}", bytes(tam)), "O que já está igual no outro lado não passa de novo.");
                let d = sincronia::distancia(VERSION, &e.outro.versao);
                let proto = e.outro.proto != sincronia::PROTO;
                if d == 2 || proto {
                    let help = if proto { "O jeito de sincronizar mudou entre elas: atualize o mais antigo primeiro." } else { "Dá para atualizar o mais antigo antes, ou passar só o que ele entende." };
                    r(RowKind::Info, 0, "Versões diferentes", &format!("aqui {VERSION} · lá {}", e.outro.versao), help);
                    let quem = if sincronia::mais_nova(VERSION, &e.outro.versao) { outro.clone() } else { "este aparelho".into() };
                    r(RowKind::Action, 7, &format!("Atualizar {quem} antes"), "recomendado", "Procura a versão nova pela internet.");
                }
                r(RowKind::Action, 8, if d == 2 && !proto { "Passar só o que for compatível" } else { "Começar" }, "", "");
                r(RowKind::Action, 9, "Desconectar", "", "");
            }
            _ => {}
        }
        drop(e);
        if let Some(s) = self.sync.as_mut() {
            s.rows = rows;
            if s.sel >= s.rows.len() { s.sel = s.rows.len().saturating_sub(1); }
        }
    }

    /// Escolha numa linha (dir 0 = apertar; -1/1 = trocar o valor).
    fn sync_row(&mut self, p: &mut Plat, id: usize, dir: i32) {
        let fonte = self.sync_fonte();
        let Some(s) = self.sync.as_mut() else { return };
        let step = if dir == 0 { 1 } else { dir };
        match id {
            90 => { self.text_for = TEXT_ENDERECO; p.ask_text("Endereço do outro aparelho (ex.: 192.168.0.12)", ""); }
            100.. if id < 1000 => {
                let v = s.s.st.lock().unwrap().vizinhos.get(id - 100).map(|v| v.end);
                if let Some(a) = v { s.s.cmd(Cmd::Conectar(a)); }
            }
            1 => { s.enviar = !s.enviar; s.marcados.clear(); s.sys_i = 0; }
            2 => { let i = MODOS.iter().position(|&m| m == s.modo).unwrap_or(0) as i32; s.modo = MODOS[((i + step).rem_euclid(4)) as usize]; }
            3 => { let n = Self::sync_plats(&fonte).len().max(1) as i32; s.sys_i = ((s.sys_i as i32 + step).rem_euclid(n)) as usize; }
            4 => { s.picker = true; s.sel = 0; s.scroll = 0.0; s.pick_sys = None; }
            5 => s.saves = !s.saves,
            7 => {
                let outro = s.s.st.lock().unwrap().outro.versao.clone();
                if sincronia::mais_nova(VERSION, &outro) { s.s.cmd(Cmd::PedirAtualizar); self.show_toast("Pedido enviado: o outro aparelho vai procurar a versão nova", 3.5); }
                else { self.upd_forced = true; self.net.update(true); self.show_toast("Procurando a versão nova…", 2.5); }
            }
            8 => {
                let proto = s.s.st.lock().unwrap().outro.proto != sincronia::PROTO;
                if proto { self.show_toast("Atualize o aparelho mais antigo primeiro", 3.0); return; }
                let Some(plano) = self.sync_plano(&fonte) else { return };
                let (n, _) = Self::sync_conta(&plano, &fonte);
                if n == 0 && plano.modo != Modo::Meu { self.show_toast(if plano.modo == Modo::Escolha { "Marque pelo menos um jogo" } else { "Não há jogos para passar" }, 2.5); return; }
                if let Some(s) = self.sync.as_ref() { s.s.cmd(Cmd::Plano(plano)); }
            }
            9 => s.s.cancelar(),
            10 => { s.picker = false; s.sel = 0; s.scroll = 0.0; }
            11 => {
                let plats: Vec<usize> = Self::sync_plats(&fonte).into_iter().map(|x| x.0).collect();
                let k = s.pick_sys.and_then(|x| plats.iter().position(|&y| y == x)).map(|i| i as i32 + 1).unwrap_or(0);
                let n = plats.len() as i32 + 1;
                let nk = (k + step).rem_euclid(n);
                s.pick_sys = if nk == 0 { None } else { Some(plats[nk as usize - 1]) };
            }
            1000.. => {
                let i = id - 1000;
                if s.marcados.len() < fonte.len() { s.marcados.resize(fonte.len(), false); }
                if let Some(m) = s.marcados.get_mut(i) { *m = !*m; }
            }
            _ => {}
        }
        self.wake(0.3);
    }

    /// Botões das fases de mensagem (0 principal, 1 secundário).
    fn sync_btns(&self) -> Vec<(&'static str, usize)> {
        let Some(s) = &self.sync else { return Vec::new() };
        let e = s.s.st.lock().unwrap();
        match e.fase {
            Fase::Codigo if !e.confirmei => vec![("São iguais", 0), ("Não são", 1)],
            Fase::Proposta if !e.iniciador => vec![("Aceitar", 0), ("Recusar", 1)],
            Fase::Fim => vec![("Concluir", 0)],
            Fase::Erro => vec![("Voltar", 0)],
            Fase::Procurando => vec![],
            Fase::Pronto if e.iniciador => vec![],
            _ => vec![("Cancelar", 1)],
        }
    }

    fn sync_btn(&mut self, k: usize) {
        let Some(s) = self.sync.as_ref() else { return };
        let (fase, conf, ini) = { let e = s.s.st.lock().unwrap(); (e.fase, e.confirmei, e.iniciador) };
        match (fase, k) {
            (Fase::Codigo, 0) if !conf => s.s.cmd(Cmd::Confirmar(true)),
            (Fase::Codigo, 1) if !conf => s.s.cmd(Cmd::Confirmar(false)),
            (Fase::Proposta, 0) if !ini => s.s.cmd(Cmd::Responder(true)),
            (Fase::Proposta, 1) if !ini => s.s.cmd(Cmd::Responder(false)),
            (Fase::Fim | Fase::Erro, _) => s.s.cmd(Cmd::Voltar),
            _ => s.s.cancelar(),
        }
        self.wake(0.3);
    }

    pub(super) fn sync_action(&mut self, p: &mut Plat, act: A, arg: usize) {
        match act {
            A::SyncBtn => self.sync_btn(arg),
            A::SyncRow | A::SyncLeft | A::SyncRight => {
                let Some(id) = self.sync.as_ref().and_then(|s| s.rows.get(arg)).map(|r| r.id) else { return };
                if let Some(s) = self.sync.as_mut() { s.sel = arg; }
                self.sync_row(p, id, match act { A::SyncLeft => -1, A::SyncRight => 1, _ => 0 });
            }
            _ => {}
        }
    }

    /// Voltar: fecha a lista de jogos, cancela a sessão ou sai da tela.
    pub(super) fn sync_back(&mut self) {
        let Some(s) = self.sync.as_mut() else { return self.go(Sc::Settings) };
        if s.picker { s.picker = false; s.sel = 0; s.scroll = 0.0; self.wake(0.3); return; }
        let f = s.s.st.lock().unwrap().fase;
        match f {
            Fase::Procurando | Fase::Fim | Fase::Erro => self.close_sync(),
            _ => s.s.cancelar(),
        }
        self.wake(0.3);
    }

    pub(super) fn sync_pad(&mut self, p: &mut Plat, b: Btn) {
        let btns = self.sync_btns();
        let Some(s) = self.sync.as_mut() else { return };
        let lista = !s.rows.is_empty() && btns.is_empty();
        match b {
            Btn::B => self.sync_back(),
            Btn::Up | Btn::Down if lista => { let d = if b == Btn::Up { -1 } else { 1 }; s.sel = (s.sel as i32 + d).clamp(0, s.rows.len() as i32 - 1) as usize; }
            Btn::Left | Btn::Right if lista => {
                let d = if b == Btn::Left { -1 } else { 1 };
                if let Some(r) = s.rows.get(s.sel) { if matches!(r.kind, RowKind::Choice | RowKind::Toggle) { let id = r.id; self.sync_row(p, id, d); } }
            }
            Btn::Left | Btn::Right => { if !btns.is_empty() { s.btn = if b == Btn::Left { 0 } else { btns.len() - 1 }; } }
            Btn::L1 | Btn::R1 if s.picker => self.sync_row(p, 11, if b == Btn::L1 { -1 } else { 1 }),
            Btn::A | Btn::Start => {
                if lista {
                    if let Some(r) = s.rows.get(s.sel) { if r.kind != RowKind::Info { let id = r.id; self.sync_row(p, id, 0); } }
                } else if let Some(&(_, k)) = btns.get(s.btn.min(btns.len().saturating_sub(1))) { self.sync_btn(k); }
            }
            _ => {}
        }
        self.wake(0.4);
    }

    pub(super) fn sync_scroll_by(&mut self, d: f32) { if let Some(s) = self.sync.as_mut() { s.scroll -= d; } }

    pub(super) fn draw_sync(&mut self, g: &mut Gfx) {
        self.sync_rows();
        let Some(s) = self.sync.as_ref() else { return };
        let u = self.u;
        let (w, h, tb) = (self.w, self.h, self.tb);
        let a = ease_out((self.t - self.screen_t) / 0.4) as f32;
        let x = self.padl;
        let y = tb + 46.0 * u;
        g.text(F_TITLE, 24.0 * u, x, y, TEXT, a, "SINCRONIZAR", 0.0);
        // este aparelho
        let lw = 170.0 * u;
        let (ip, porta, plat) = { let e = s.s.st.lock().unwrap(); (e.meu_ip.clone(), e.porta, sincronia::plataforma()) };
        let cy = y + 30.0 * u;
        self.mono_label(g, x, cy, "ESTE APARELHO", self.accent, a);
        let nome = self.cur_profile().name.clone();
        g.text_fit(F_BOLD, 14.0 * u, x, cy + 22.0 * u, lw, TEXT, a, &nome, 0.0);
        g.text_fit(F_TEXT, 11.0 * u, x, cy + 40.0 * u, lw, SOFT, a, &format!("{plat} · {VERSION}"), 0.0);
        if !ip.is_empty() {
            let end = if porta == sincronia::PORTA || porta == 0 { ip } else { format!("{ip}:{porta}") };
            g.text_fit(F_MONO, 10.5 * u, x, cy + 58.0 * u, lw, SOFT, a, &end, 0.0);
        }
        g.text_wrap(F_TEXT, 9.5 * u, x, cy + 84.0 * u, 13.0 * u, lw, MUTED, a,
            "Abra esta tela nos dois aparelhos, na mesma rede. Tudo vai cifrado de ponta a ponta. Fora desta tela, nada fica ligado.", 6);
        // painel da direita
        let px = x + lw + 30.0 * u;
        let pw = w - self.padr - px;
        let top = tb + 16.0 * u;
        let fase = s.fase;
        let fa = a * ease_out((self.t - s.fase_t) / 0.35) as f32;
        let rise = (1.0 - fa) * 8.0 * u;
        if !s.rows.is_empty() {
            self.sync_draw_rows(g, px, top, pw, h - top - 8.0 * u, fa);
            return;
        }
        let e = s.s.st.lock().unwrap();
        let outro = e.outro.nome.clone();
        let mut ty = top + 40.0 * u + rise;
        let mut kicker = String::new();
        let mut titulo = String::new();
        let mut corpo = String::new();
        let mut grande: Option<String> = None;
        let mut barra: Option<f32> = None;
        match fase {
            Fase::Conectando => { kicker = "CONECTANDO".into(); titulo = "Conectando…".into(); corpo = "Combinando as chaves de criptografia com o outro aparelho.".into(); }
            Fase::Codigo => {
                kicker = format!("PAREANDO COM {}", upper(&outro));
                grande = Some(e.codigo.clone());
                corpo = if e.confirmei { "Esperando a confirmação no outro aparelho…".into() }
                    else { "O outro aparelho tem que mostrar exatamente este número. Se for diferente, toque em “Não são”: alguém pode estar no meio.".into() };
            }
            Fase::Pronto => { kicker = format!("CONECTADO A {}", upper(&outro)); titulo = "Esperando a escolha".into(); corpo = format!("{outro} está escolhendo o que passar."); }
            Fase::Proposta if e.iniciador => { kicker = "PEDIDO ENVIADO".into(); titulo = format!("Esperando {outro} aceitar…"); }
            Fase::Proposta => {
                let pl = e.plano.clone();
                kicker = format!("PEDIDO DE {}", upper(&outro));
                if let Some(pl) = pl {
                    let fonte = if pl.enviar { &e.outro.jogos } else { &e.meus_jogos };
                    let (n, tam) = Self::sync_conta(&pl, fonte);
                    titulo = if pl.enviar { format!("{outro} quer mandar para cá") } else { format!("{outro} quer levar daqui") };
                    corpo = match (pl.modo, pl.enviar) {
                        (Modo::Meu, true) => format!("Clonar como meu: este aparelho fica igual ao dele ({n} jogos, {}), com perfis, saves, conquistas, conta RetroAchievements, configurações, BIOS e redes Wi-Fi. Saves daqui que forem trocados ficam guardados.", bytes(tam)),
                        (Modo::Meu, false) => format!("Clonar como meu: TUDO deste aparelho ({n} jogos, {}), inclusive a conta RetroAchievements e as senhas do Wi-Fi. Só aceite se o outro aparelho também for seu.", bytes(tam)),
                        (m, _) => {
                            let o = match m { Modo::Plataforma => format!("os jogos de {}", crate::systems::by_id(&pl.sistema).map(|s| SYSTEMS[s].name).unwrap_or("uma plataforma")), Modo::Escolha => "os jogos escolhidos".into(), _ => "todos os jogos".into() };
                            format!("{} ({n}, {}){}.", o[..1].to_uppercase() + &o[1..], bytes(tam), if pl.saves { ", com saves e estados" } else { "" })
                        }
                    };
                    if sincronia::distancia(VERSION, &e.outro.versao) == 2 { corpo += &format!(" Versões diferentes (aqui {VERSION}, lá {}): passa só o que for compatível.", e.outro.versao); }
                }
            }
            Fase::Preparando => { kicker = "PREPARANDO".into(); titulo = "Montando a lista…".into(); corpo = "Conferindo o que já existe dos dois lados.".into(); }
            Fase::Transferindo => {
                kicker = if e.mando { format!("MANDANDO PARA {}", upper(&outro)) } else { format!("RECEBENDO DE {}", upper(&outro)) };
                let pr = if e.total > 0 { (e.feito as f64 / e.total as f64).min(1.0) } else { 0.0 };
                grande = Some(format!("{}%", (pr * 100.0).floor() as u32));
                barra = Some(pr as f32);
                let v = s.vel.2;
                titulo = format!("{} de {} arquivos · {} de {}{}", e.arqs_feitos.min(e.arqs_total), e.arqs_total, bytes(e.feito), bytes(e.total), if v > 0.0 { format!(" · {}/s", bytes(v as u64)) } else { String::new() });
                corpo = format!("{}\nSe a conexão cair, nada se perde: na próxima vez continua de onde parou.", e.atual);
            }
            Fase::Fim => {
                let r = &e.resumo;
                kicker = "PRONTO".into();
                titulo = "Sincronização concluída".into();
                corpo = format!("{} arquivo(s) copiado(s) · {} já estavam iguais · {} em {}.", r.copiados, r.iguais, bytes(r.bytes), duracao(r.segundos));
                if !r.falhas.is_empty() { corpo += &format!(" {} não passaram (tente de novo): {}.", r.falhas.len(), r.falhas[0]); }
                if r.fora_jogos > 0 { corpo += &format!(" {} jogo(s) ficaram de fora: o outro aparelho não tem esses consoles.", r.fora_jogos); }
                if !r.wifi.is_empty() { corpo += &format!(" {} rede(s) Wi-Fi recebida(s).", r.wifi.len()); }
                let meu = e.plano.as_ref().is_some_and(|p| p.modo == Modo::Meu);
                let sem_wifi = if r.recebeu { !e.outro.wifi } else { !sincronia::wifi::exporta() };
                if meu && sem_wifi { corpo += " O Android não deixa nenhum app ler senhas de Wi-Fi: as redes não foram junto."; }
            }
            Fase::Erro => { kicker = "NÃO DEU".into(); titulo = "A sincronização parou".into(); corpo = e.msg.clone(); }
            _ => {}
        }
        drop(e);
        self.mono_label(g, px, ty, &kicker, self.accent, fa);
        ty += 12.0 * u;
        if let Some(gr) = &grande {
            let fs = 64.0 * u;
            g.text(F_TITLE, fs, px, ty + fs * 0.92, TEXT, fa, gr, 4.0 * u);
            ty += fs + 6.0 * u;
        }
        if let Some(pr) = barra {
            g.rect(px, ty, pw, 4.0 * u, LINE, fa);
            g.rect(px, ty, pw * pr, 4.0 * u, self.accent, fa);
            ty += 16.0 * u;
        }
        if !titulo.is_empty() {
            let n = g.text_wrap(F_BOLD, 16.0 * u, px, ty + 18.0 * u, 21.0 * u, pw, TEXT, fa, &titulo, 2);
            ty += 21.0 * u * n.max(1) as f32 + 6.0 * u;
        }
        for (k, linha) in corpo.lines().enumerate() {
            let col = if k == 0 && fase == Fase::Transferindo { SOFT } else { MUTED };
            let n = g.text_wrap(F_TEXT, 11.5 * u, px, ty + 14.0 * u, 16.0 * u, pw, col, fa, linha, 6);
            ty += 16.0 * u * n.max(1) as f32 + 4.0 * u;
        }
        let btns = self.sync_btns();
        let by = (ty + 18.0 * u).min(h - 50.0 * u);
        let bw = 130.0 * u;
        let sel = self.sync.as_ref().map(|s| s.btn).unwrap_or(0);
        for (i, (label, k)) in btns.iter().enumerate() {
            let bx = px + i as f32 * (bw + 12.0 * u);
            let foco = self.pad_mode && sel == i;
            if *k == 0 { self.btn_primary(g, bx, by, bw, 32.0 * u, label, foco, A::SyncBtn, *k, fa); }
            else { self.btn_outline(g, bx, by, bw, 32.0 * u, label, foco, A::SyncBtn, *k, fa); }
        }
    }

    fn sync_draw_rows(&mut self, g: &mut Gfx, px: f32, top: f32, pw: f32, view: f32, a: f32) {
        let u = self.u;
        let rh = 50.0 * u;
        let (n, sel, mut scroll) = { let s = self.sync.as_ref().unwrap(); (s.rows.len(), s.sel, s.scroll) };
        if !(self.tc.down && self.tc_target == Tg::Sync) {
            let mut want = scroll;
            if self.pad_mode {
                let s = sel as f32;
                if s * rh < want { want = s * rh; }
                if s * rh + rh > want + view { want = s * rh + rh - view; }
            }
            want = want.clamp(0.0, (n as f32 * rh - view).max(0.0));
            scroll = approach(scroll, want, self.dt as f32, 14.0);
            if (scroll - want).abs() > 0.5 { self.wake(0.05); }
        }
        if let Some(s) = self.sync.as_mut() { s.scroll = scroll; }
        let rows: Vec<(RowKind, String, String, String)> = self.sync.as_ref().unwrap().rows.iter().map(|r| (r.kind, r.label.clone(), r.value.clone(), r.help.clone())).collect();
        g.clip(px - 10.0 * u, top, pw + 20.0 * u, view);
        for (i, (kind, label, value, help)) in rows.iter().enumerate() {
            let ry = top + i as f32 * rh - scroll;
            if ry > top + view || ry + rh < top { continue; }
            let on = self.pad_mode && i == sel;
            g.rect(px, ry + 2.0 * u, pw, rh - 4.0 * u, SURF, a * if on { 1.0 } else { 0.7 });
            if on { g.rect(px, ry + 2.0 * u, 3.0 * u, rh - 4.0 * u, self.accent, a); }
            let tog = *kind == RowKind::Toggle;
            let vc = if tog { if value == "LIGADO" { GREEN } else { MUTED } } else { SOFT };
            let (vf, vs, sp) = if tog { (F_MONO, 10.0 * u, 1.5 * u) } else { (F_TEXT, 11.5 * u, 0.0) };
            let maxv = pw * 0.44;
            let vw = g.text_w(vf, vs, value, sp).min(maxv);
            let vx = px + pw - 14.0 * u - vw - if *kind == RowKind::Choice { 16.0 * u } else { 0.0 };
            // com ajuda embaixo, o valor sobe para a linha do título e a ajuda usa a largura toda
            g.text_fit(vf, vs, vx, ry + if help.is_empty() { 29.0 } else { 21.0 } * u, maxv, vc, a, value, sp);
            let lmax = vx - 14.0 * u - (px + 14.0 * u);
            let destaque = matches!(label.as_str(), "Começar" | "Passar só o que for compatível" | "Pronto");
            // sem valor à direita, o texto usa a linha toda
            let lw = if value.is_empty() { pw - 28.0 * u } else { (pw * 0.52).min(lmax) };
            let hw = pw - 28.0 * u - if *kind == RowKind::Choice { 16.0 * u } else { 0.0 };
            g.text_fit(if destaque { F_BOLD } else { F_TEXT }, 13.0 * u, px + 14.0 * u, ry + if help.is_empty() { 29.0 } else { 21.0 } * u, lw, if destaque { self.accent } else { TEXT }, a, label, 0.0);
            if !help.is_empty() { g.text_fit(F_TEXT, 9.5 * u, px + 14.0 * u, ry + 37.0 * u, hw, MUTED, a, help, 0.0); }
            if *kind == RowKind::Choice {
                let ax = px + pw - 18.0 * u;
                g.tri(ax, ry + 20.0 * u, ax + 7.0 * u, ry + 25.0 * u, ax, ry + 30.0 * u, SOFT, a);
                self.hit(px + pw * 0.5, ry, pw * 0.25, rh, A::SyncLeft, i);
                self.hit(px + pw * 0.75, ry, pw * 0.25, rh, A::SyncRight, i);
                self.hit(px, ry, pw * 0.5, rh, A::SyncRight, i);
            } else if *kind != RowKind::Info { self.hit(px, ry, pw, rh, A::SyncRow, i); }
        }
        g.noclip();
    }

    /// Testes: SING_TESTE_SINC="conectar=127.0.0.1:47631;confirmar;plano=meu;trazer;aceitar;ate=pronto"
    /// faz sozinho o que a pessoa faria, até a fase de `ate` (para capturar cada tela).
    fn sync_roteiro(&mut self, p: &mut Plat, r: &str) {
        let tem = |k: &str| r.split(';').any(|x| x == k || x.starts_with(&format!("{k}=")));
        let val = |k: &str| r.split(';').find_map(|x| x.strip_prefix(&format!("{k}=")).map(String::from));
        let ate = val("ate").unwrap_or_default();
        let t = self.t;
        let Some(s) = self.sync.as_mut() else { return };
        let (fase, conf, ini) = { let e = s.s.st.lock().unwrap(); (e.fase, e.confirmei, e.iniciador) };
        let nome = format!("{fase:?}").to_lowercase();
        if nome == ate || t - s.fase_t < 1.5 { return; }
        match fase {
            Fase::Procurando if tem("conectar") && s.roteiro == 0 => {
                s.roteiro = 1;
                if let Some(a) = val("conectar").and_then(|a| a.parse().ok()) { s.s.cmd(Cmd::Conectar(a)); }
            }
            Fase::Codigo if tem("confirmar") && !conf => s.s.cmd(Cmd::Confirmar(true)),
            Fase::Pronto if ini && tem("plano") && !s.picker && s.roteiro < 2 => {
                s.roteiro = 2;
                s.enviar = !tem("trazer");
                s.modo = match val("plano").as_deref() { Some("meu") => Modo::Meu, Some("plataforma") => Modo::Plataforma, Some("escolha") => Modo::Escolha, _ => Modo::Todos };
                if s.modo == Modo::Escolha { s.marcados = vec![true, false, true]; }
                if ate != "plano" { self.sync_row(p, 8, 0); }
            }
            Fase::Proposta if !ini && tem("aceitar") => s.s.cmd(Cmd::Responder(true)),
            _ => {}
        }
    }

    /// Endereço digitado: "192.168.0.12" ou "192.168.0.12:47631".
    pub(super) fn sync_address(&mut self, t: &str) {
        let t = t.trim();
        let a = t.parse::<std::net::SocketAddr>().ok().or_else(|| t.parse::<std::net::IpAddr>().ok().map(|ip| std::net::SocketAddr::new(ip, sincronia::PORTA)));
        match (a, self.sync.as_ref()) {
            (Some(a), Some(s)) => s.s.cmd(Cmd::Conectar(a)),
            (None, _) => self.show_toast("Endereço inválido (exemplo: 192.168.0.12)", 3.0),
            _ => {}
        }
    }
}
