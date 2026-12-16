//! Emuladores externos na central: saber quais estão instalados, baixar, abrir o jogo neles e o
//! aviso claro de que PS2/PS3/PS4/Switch no celular não são recomendados.
use super::*;
use crate::externos::{self, Externo};

/// De quanto em quanto tempo a central confere de novo o que está instalado (o emulador pode ter
/// sido instalado ou removido fora dela).
const CONFERIR_A_CADA: f64 = 4.0;

impl Central {
    /// Confere quais emuladores externos existem aqui. PC: procura o executável na pasta baixada ou
    /// na apontada. Android: pergunta ao sistema quais pacotes estão instalados.
    pub(super) fn atualizar_externos(&mut self, p: &mut Plat, agora: bool) {
        if cfg!(feature = "kms") || (!agora && self.t - self.ext_t < CONFERIR_A_CADA) { return; }
        self.ext_t = self.t;
        let mut achados = Vec::new();
        if cfg!(target_os = "android") {
            let mut nomes: Vec<String> = externos::pacotes_para_conferir().into_iter().map(String::from).collect();
            nomes.extend(externos::EXTERNOS.iter().filter_map(|e| externos::pacote_anotado(&self.data, e)));
            let instalados = p.pacotes_instalados(&nomes);
            for e in externos::EXTERNOS {
                let Some(app) = &e.app else { continue };
                let anotado = externos::pacote_anotado(&self.data, e);
                let achou = anotado.iter().map(String::as_str).chain(app.pacotes.iter().copied()).find(|n| instalados.iter().any(|i| i == n));
                if let Some(n) = achou { achados.push((e.id, PathBuf::from(n))); }
            }
        } else {
            for e in externos::EXTERNOS {
                if let Some(x) = externos::executavel(&self.data, e) { achados.push((e.id, x)); }
            }
        }
        if achados != self.ext_achados { self.ext_achados = achados; self.wake(0.3); }
    }

    /// Executável (PC) ou pacote (Android) do emulador externo, se estiver instalado.
    pub(super) fn ext_instalado(&self, e: &Externo) -> Option<PathBuf> {
        self.ext_achados.iter().find(|(id, _)| *id == e.id).map(|(_, p)| p.clone())
    }

    /// Abrir um jogo num emulador externo (chamado por `launch`).
    pub(super) fn abrir_externo(&mut self, p: &mut Plat, gi: usize, e: &'static Externo, core: &str) {
        let Some(g) = self.g(gi).cloned() else { return };
        let sys = SYSTEMS[g.sys].id;
        // celular: aviso claro antes do primeiro jogo de cada console pesado (vale até fechar a central)
        if cfg!(target_os = "android") && externos::aviso_celular(sys).is_some() && !self.aviso_ok.contains(&sys) {
            self.dlg_all = 4; self.dlg_all_sel = 1; self.dlg_game = gi; self.dlg_t = self.t; self.wake(0.5);
            return;
        }
        self.atualizar_externos(p, true);
        let Some(onde) = self.ext_instalado(e) else {
            if e.pacote().is_some() {
                self.dlg_core = true;
                self.dlg_game = gi;
                self.dlg_t = self.t;
                self.dlg_msg = core.into();
                self.net.core(core);
                self.wake(1.0);
            } else {
                p.open_url(e.site);
                let m = if cfg!(target_os = "android") { format!("Instale o {} pelo site oficial e toque no jogo de novo", e.nome) }
                    else { format!("Instale o {} pelo site oficial e aponte a pasta dele em Configurações → Núcleos", e.nome) };
                self.show_toast(&m, 6.0);
            }
            return;
        };
        {
            let mut d = self.lib.data.lock().unwrap();
            if let Some(x) = d.games.iter_mut().find(|x| x.path == g.path) { x.last_played = library::now(); }
        }
        self.lib.save();
        if cfg!(target_os = "android") {
            let pacote = onde.to_string_lossy().into_owned();
            if let Some(ped) = externos::pedido_android(e, &pacote, &g.path) {
                if !p.abrir_emulador(&ped) { self.show_toast(&format!("O {} não abriu. Abra o jogo pelo próprio emulador.", e.nome), 5.0); }
            }
            return;
        }
        // PC: a central sai da memória; o vigia abre o emulador, espera e reabre a central
        let mut a = vec!["--externo".to_string(), g.path.clone()];
        a.extend(externos::linha_de_comando(&onde, e, &g.path));
        p.launch_game(a);
    }

    /// Chegou um emulador externo baixado: no Android entrega o APK ao instalador do sistema.
    pub(super) fn acompanhar_externo(&mut self, p: &mut Plat) {
        let Some(pronto) = self.net.st.ext_pronto.lock().unwrap().take() else { return };
        let id = self.net.st.core_id.lock().unwrap().clone();
        let Some(e) = externos::por_id(&id) else { return };
        if cfg!(target_os = "android") {
            if let Some(pk) = p.pacote_do_apk(&pronto.to_string_lossy()) { externos::anotar_pacote(&self.data, e, &pk); }
            p.install_update(&pronto.to_string_lossy());
            // o jogo abre na próxima vez: o app ainda precisa da confirmação da pessoa no instalador
            if self.dlg_core && self.dlg_msg == id { self.dlg_core = false; }
            self.show_toast(&format!("Confirme a instalação do {} e toque no jogo de novo", e.nome), 6.0);
        }
        self.atualizar_externos(p, true);
    }

    /// Configurações → Núcleos: a linha do console com emulador externo e, embaixo, como usar um
    /// que já estava instalado (PC) ou o site oficial (celular).
    pub(super) fn linha_externo(&mut self, s: usize, e: &'static Externo, baixando: bool) {
        let sd = &SYSTEMS[s];
        let nopt = sd.cores.iter().filter(|c| c.disponivel()).count();
        let inst = self.ext_instalado(e);
        let st = if baixando { "baixando…" } else if inst.is_some() { "instalado" }
            else if e.pacote().is_some() { if self.touch_ui { "toque para baixar" } else { "clique para baixar" } }
            else { "instale pelo site" };
        let v = format!("{} · {st}", e.nome);
        let mut help = format!("Emulador externo, {}.", e.situacao);
        if cfg!(target_os = "android") { if let Some(a) = externos::aviso_celular(sd.id) { help = format!("NÃO RECOMENDADO NO CELULAR. {a}"); } }
        self.srow(if nopt > 1 { RowKind::Choice } else { RowKind::Action }, 100 + s, sd.name, &v, &help);
        if cfg!(target_os = "android") {
            self.srow(RowKind::Action, 400 + s, &format!("   Site oficial do {}", e.nome), "abrir", "Versões e instruções do próprio projeto.");
        } else {
            let onde = externos::pasta_apontada(&self.data, e).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| "escolher pasta".into());
            self.srow(RowKind::Action, 400 + s, &format!("   Usar um {} já instalado", e.nome), &onde, "Aponte a pasta onde ele está (vale também para versões antigas).");
        }
    }

    /// Botão da linha do console: baixa o emulador, ou abre o site quando não há download automático.
    pub(super) fn acao_externo(&mut self, p: &mut Plat, s: usize) {
        let Some(e) = externos::por_id(self.core_id(s)) else { return };
        self.atualizar_externos(p, true);
        if self.ext_instalado(e).is_some() { self.show_toast(&format!("{} já está pronto", e.nome), 2.0); }
        else if e.pacote().is_some() { self.net.core(self.core_id(s)); self.show_toast(&format!("Baixando o {}…", e.nome), 2.5); }
        else { p.open_url(e.site); self.show_toast(&format!("Instale o {} pelo site oficial", e.nome), 4.0); }
    }

    /// Configurações → Núcleos: usar um emulador que já estava instalado (escolhe a pasta dele).
    pub(super) fn apontar_externo(&mut self, p: &mut Plat, e: &'static Externo) {
        self.ext_pick = Some(e);
        p.pick_folder();
    }

    /// Volta do seletor de pasta, quando ele foi aberto para um emulador. Devolve se tratou.
    pub(super) fn pasta_do_externo(&mut self, p: &mut Plat, dir: &str) -> bool {
        let Some(e) = self.ext_pick.take() else { return false };
        if dir.is_empty() { return true; }
        externos::apontar_pasta(&self.data, e, dir);
        self.atualizar_externos(p, true);
        let m = if self.ext_instalado(e).is_some() { format!("{} encontrado", e.nome) } else { format!("Não achei o {} nessa pasta", e.nome) };
        self.show_toast(&m, 3.5);
        true
    }

    /// Texto do erro na janela de download: o motivo vindo do emulador externo, se houver.
    pub(super) fn erro_download(&self) -> String {
        let st = self.net.st.status.lock().unwrap().clone();
        match st.strip_prefix("Não deu: ") {
            Some(m) if externos::e_externo(&self.dlg_msg) => format!("Não deu: {m}."),
            _ => "Não deu para baixar. Confira a internet e tente de novo.".into(),
        }
    }

    /// Janela do aviso do celular (dlg_all == 4).
    pub(super) fn draw_dialog_aviso(&mut self, g: &mut Gfx) {
        let u = self.u;
        let a = ease_out((self.t - self.dlg_t) / 0.25) as f32;
        g.rect(0.0, 0.0, self.w, self.h, BG, 0.8 * a);
        let (w, h) = ((self.w - 40.0 * u).min(520.0 * u), 200.0 * u);
        let (x, y) = ((self.w - w) / 2.0, (self.h - h) / 2.0 + (1.0 - a) * 10.0 * u);
        let (lx, tw) = (x + 30.0 * u, w - 60.0 * u);
        g.para(x, y, w, h, 18.0 * u, SURF, a);
        g.para(x, y, w * 0.4, 4.0 * u, u, RED, a);
        let sys = self.g(self.dlg_game).map(|g| g.sys).unwrap_or(0);
        let sd = &SYSTEMS[sys];
        self.mono_label(g, lx, y + 32.0 * u, "NÃO RECOMENDADO NO CELULAR", RED, a);
        g.text_fit(F_BOLD, 18.0 * u, lx, y + 62.0 * u, tw, TEXT, a, &format!("{} pesa demais para celular", sd.name), 0.0);
        g.text_fit(F_TEXT, 11.5 * u, lx, y + 86.0 * u, tw, SOFT, a, externos::aviso_celular(sd.id).unwrap_or(""), 0.0);
        g.text_fit(F_TEXT, 11.5 * u, lx, y + 104.0 * u, tw, SOFT, a, "Para jogar de verdade, use a Sing Arcade no PC.", 0.0);
        let (bw, bh, by) = (160.0 * u, 32.0 * u, y + h - 50.0 * u);
        self.btn_outline(g, x + w - 30.0 * u - bw, by, bw, bh, "Abrir mesmo assim", self.dlg_all_sel == 0, A::AvisoGo, 0, a);
        self.btn_primary(g, x + w - 44.0 * u - 2.0 * bw, by, bw, bh, "Voltar", self.dlg_all_sel == 1, A::AllLater, 0, a);
        self.wake(0.2);
    }

    /// "Abrir mesmo assim": não pergunta de novo para este console até a central fechar.
    pub(super) fn aviso_aceito(&mut self, p: &mut Plat) {
        self.dlg_all = 0;
        let gi = self.dlg_game;
        if let Some(g) = self.g(gi) { self.aviso_ok.push(SYSTEMS[g.sys].id); }
        self.launch(p, gi);
    }
}
