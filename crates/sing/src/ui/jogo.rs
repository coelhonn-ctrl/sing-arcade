//! Abrir um jogo: monta os argumentos do player (núcleo, pastas do perfil, ajustes) e passa a vez para ele.
use super::*;

impl Central {
    /// Jogo instalado no aparelho: a loja (Steam, Epic), o executável (GOG) ou o Android abrem.
    /// O tempo jogado não dá para medir de fora; conta a sessão e "jogado agora" para os recentes.
    fn launch_native(&mut self, p: &mut Plat, g: &Game) {
        if g.abrir.is_empty() { self.show_toast("Este jogo não está mais instalado", 2.5); return; }
        p.abrir_nativo(&g.abrir);
        {
            let mut d = self.lib.data.lock().unwrap();
            if let Some(x) = d.games.iter_mut().find(|x| x.path == g.path) { x.sessions += 1; x.last_played = library::now(); }
        }
        self.lib.bump();
        self.lib.save();
        self.show_toast(&format!("Abrindo {}…", g.title), 2.5);
    }

    /// Procura jogos de novo. No celular, pega antes a lista de apps de jogo instalados (só a central fala com o Android).
    pub(super) fn procurar_jogos(&mut self, p: &mut Plat) {
        let apps = if self.lib.settings().procurar_aparelho { p.jogos_instalados(&self.data.join("capas").join("android")) } else { Vec::new() };
        *self.lib.apps.lock().unwrap() = apps;
        self.lib.scan_async();
    }

    pub(super) fn launch(&mut self, p: &mut Plat, gi: usize) {
        let Some(g) = self.g(gi).cloned() else { return };
        // port (PortMaster): quem roda é o sistema, com a central fora da memória
        #[cfg(feature = "kms")]
        if SYSTEMS[g.sys].id == "ports" { p.launch_port(&g.path); return; }
        if crate::systems::is_native(g.sys) { self.launch_native(p, &g); return; }
        let cdef = self.lib.core_for(g.sys);
        let core = cdef.plat_id();
        if let Some(e) = crate::externos::por_id(core) { self.abrir_externo(p, gi, e, core); return; }
        let Some(cpath) = self.core_installed(core) else {
            self.dlg_core = true;
            self.dlg_game = gi;
            self.dlg_t = self.t;
            self.dlg_msg = core.into();
            self.net.core(core);
            self.wake(1.0);
            return;
        };
        self.user = p.user_dir();
        let user_dir = |n: &str| { let d = self.user.join(n); let _ = std::fs::create_dir_all(&d); d.to_string_lossy().into_owned() };
        let bios = user_dir("bios");
        let pid = self.cur_profile().id.clone();
        let pdir = |n: &str| { let d = crate::profiles::user_sub(&self.user, &pid, n); let _ = std::fs::create_dir_all(&d); d.to_string_lossy().into_owned() };
        let (saves, states) = (pdir("saves"), pdir("estados"));
        // arquivos de apoio que vêm junto (PPSSPP, Dolphin; não são BIOS): copia uma vez para a pasta de BIOS
        if let Some(dir) = self.bundled.parent() { copy_support(&dir.join("sistema"), std::path::Path::new(&bios)); }
        let od = self.data.join("opcoes");
        let _ = std::fs::create_dir_all(&od);
        let set = self.lib.settings();
        let sd = &SYSTEMS[g.sys];
        let mut a: Vec<String> = Vec::new();
        let mut kv = |k: &str, v: String| { a.push(k.into()); a.push(v); };
        kv("--core", cpath.to_string_lossy().into_owned());
        kv("--rom", g.path.clone());
        kv("--system", bios);
        kv("--saves", saves);
        kv("--states", states);
        kv("--options", od.join(format!("{core}.opt")).to_string_lossy().into_owned());
        kv("--title", g.title.clone());
        kv("--perfil", self.pdata.to_string_lossy().into_owned());
        kv("--console", sd.name.into());
        kv("--sys", sd.id.into());
        kv("--accent", format!("#{:06X}", sd.accent & 0xFFFFFF));
        kv("--touch-opacity", set.touch_opacity.to_string());
        kv("--touch-size", set.touch_size.to_string());
        if set.vibrate { a.push("--vibrate".into()); }
        if set.show_fps { a.push("--fps".into()); }
        if set.smooth { a.push("--smooth".into()); }
        if set.autosave { a.push("--autosave-state".into()); a.push("--autoload-state".into()); }
        // primeiro os ajustes deste aparelho (o primeiro --set de cada chave vale), depois os do console
        let dev_sets = self.dev.as_ref().map(|d| d.core_sets(core)).unwrap_or_default();
        for s in dev_sets.split(';').chain(cdef.settings.split(';')) {
            if s.contains('=') { a.push("--set".into()); a.push(s.into()); }
        }
        // repassa opções de teste (janela, quadros, captura) para o processo do jogo
        if let Ok(v) = std::env::var("SING_TESTE_JOGO") { a.extend(v.split_whitespace().map(String::from)); }
        {
            let mut d = self.lib.data.lock().unwrap();
            if let Some(x) = d.games.iter_mut().find(|x| x.path == g.path) { x.last_played = library::now(); }
        }
        self.lib.save();
        p.launch_game(a);
    }
}

/// Copia cada pasta de apoio que ainda não existe no destino (nunca sobrescreve o que o usuário pôs lá).
fn copy_support(from: &std::path::Path, to: &std::path::Path) {
    fn copy_dir(a: &std::path::Path, b: &std::path::Path) {
        let _ = std::fs::create_dir_all(b);
        let Ok(rd) = std::fs::read_dir(a) else { return };
        for e in rd.flatten() {
            let (src, dst) = (e.path(), b.join(e.file_name()));
            if src.is_dir() { copy_dir(&src, &dst); } else if !dst.exists() { let _ = std::fs::copy(&src, &dst); }
        }
    }
    let Ok(rd) = std::fs::read_dir(from) else { return };
    for e in rd.flatten() {
        let dst = to.join(e.file_name());
        if e.path().is_dir() && !dst.exists() { copy_dir(&e.path(), &dst); }
    }
}
