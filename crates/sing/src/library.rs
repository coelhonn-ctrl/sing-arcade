//! Biblioteca: jogos encontrados na pasta de ROMs, tempo jogado e configurações da central.
//! Mesmos arquivos da versão Android em C (biblioteca.tsv, central.cfg): atualizar não perde nada.
use crate::systems::{self, SYSTEMS};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct Game {
    pub path: String,
    pub base: String,
    pub title: String,
    pub region: String,
    pub sys: usize,
    pub added: i64,
    pub last_played: i64,
    pub seconds: i64,
    pub sessions: i64,
    pub present: bool,
    pub order: usize,
    /// Jogo do próprio aparelho (Steam, GOG, Epic, app do Android): link ou executável que abre.
    /// Vazio nas ROMs. Vem da busca, não é gravado (muda se o jogo for reinstalado em outro lugar).
    pub abrir: String,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub rom_dir: String,
    pub touch_opacity: i32,
    pub touch_size: i32,
    pub vibrate: bool,
    pub show_fps: bool,
    pub smooth: bool,
    pub autosave: bool,
    /// atualização: true = baixa e instala sozinha; false = mostra o que mudou e pergunta
    pub auto_update: bool,
    /// além da pasta de ROMs: pastas comuns, cartão SD, jogos das lojas do PC e apps de jogo do celular
    pub procurar_aparelho: bool,
    pub core_choice: Vec<(String, String)>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { rom_dir: String::new(), touch_opacity: 70, touch_size: 100, vibrate: true, show_fps: false, smooth: false, autosave: true, auto_update: false, procurar_aparelho: true, core_choice: Vec::new() }
    }
}

#[derive(Default)]
pub struct LibData {
    pub games: Vec<Game>,
    pub set: Settings,
    pub count_by_sys: Vec<usize>,
}

pub struct Library {
    pub data: Mutex<LibData>,
    pub version: AtomicU32,
    pub scanning: AtomicBool,
    pub dir: PathBuf,
    /// Apps de jogo do celular, entregues pela central antes de cada busca (a lista vem do Android).
    pub apps: Mutex<Vec<crate::instalados::Achado>>,
}

pub fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }

fn fill_game(path: &str, sys: usize) -> Game {
    let file = Path::new(path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let base = match file.rfind('.') { Some(i) if i > 0 => file[..i].to_string(), _ => file.clone() };
    let (mut title, region) = systems::make_title(&base);
    // jogo em pasta (PS3, PS4): o nome de verdade está no PARAM.SFO
    if matches!(SYSTEMS[sys].id, "ps3" | "ps4") {
        if let Some(t) = crate::externos::sfo_da_pasta(Path::new(path)).and_then(|f| crate::externos::titulo_sfo(&f)) { title = t; }
    }
    Game { path: path.into(), base, title, region, sys, added: 0, last_played: 0, seconds: 0, sessions: 0, present: true, order: 0, abrir: String::new() }
}

/// Jogo instalado no aparelho: a chave ("steam:570") faz o papel do caminho.
fn native_game(a: &crate::instalados::Achado) -> Option<Game> {
    let sys = systems::by_id(a.sys)?;
    let path = crate::instalados::chave(a.sys, &a.id);
    Some(Game { base: a.id.clone(), title: a.titulo.clone(), region: String::new(), abrir: a.abrir.clone(), ..fill_game(&path, sys) })
}

fn ext_of(p: &str) -> String {
    Path::new(p).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Pasta de ROMs padrão: a primeira das comuns que existir.
pub fn default_rom_dir(user: &Path, data: &Path) -> String {
    // a central da v0.3 (Electron) já pode ter uma pasta escolhida
    if let Ok(js) = std::fs::read_to_string(data.join("sing-arcade.json")) {
        if let Some(i) = js.find("\"romsDir\":\"") {
            let rest = &js[i + 11..];
            if let Some(e) = rest.find('"') {
                let d = rest[..e].replace("\\\\", "\\");
                if !d.is_empty() && Path::new(&d).is_dir() { return d; }
            }
        }
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    let mut cands: Vec<PathBuf> = Vec::new();
    for n in ["ROMs", "roms", "Roms", "ROMS", "Games", "Jogos", "RetroArch/roms", "Download/ROMs"] { cands.push(user.join(n)); }
    if let Some(h) = &home {
        for n in ["ROMs", "roms", "Documents/ROMs", "Documentos/ROMs", "Jogos", "Games/ROMs"] { cands.push(h.join(n)); }
    }
    for c in &cands { if c.is_dir() { return c.to_string_lossy().into_owned(); } }
    user.join("ROMs").to_string_lossy().into_owned()
}

/// Lê o central.cfg. `rom_dir`: false = mantém a pasta de ROMs atual (vinda de outro aparelho).
fn parse_cfg(s: &mut Settings, cfg: &str, rom_dir: bool) {
    let mut cores = Vec::new();
    for line in cfg.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let n = v.trim().parse::<i32>().unwrap_or(0);
        match k {
            "rom_dir" => if rom_dir { s.rom_dir = v.to_string() },
            // valores fora da faixa (arquivo editado à mão ou vindo de outro aparelho) não quebram a tela
            "touch_opacity" => s.touch_opacity = n.clamp(0, 100),
            "touch_size" => s.touch_size = n.clamp(70, 160),
            "vibrate" => s.vibrate = n != 0,
            "show_fps" => s.show_fps = n != 0,
            "smooth" => s.smooth = n != 0,
            "autosave" => s.autosave = n != 0,
            "auto_update" => s.auto_update = n != 0,
            "procurar_aparelho" => s.procurar_aparelho = n != 0,
            _ if k.starts_with("core.") => cores.push((k[5..].to_string(), v.to_string())),
            _ => {}
        }
    }
    if rom_dir || !cores.is_empty() { s.core_choice = cores; }
}

impl Library {
    pub fn new(dir: &Path) -> Arc<Library> {
        Arc::new(Library { data: Mutex::new(LibData { count_by_sys: vec![0; SYSTEMS.len()], ..Default::default() }), version: AtomicU32::new(0), scanning: AtomicBool::new(false), dir: dir.into(), apps: Mutex::new(Vec::new()) })
    }

    pub fn bump(&self) { self.version.fetch_add(1, Ordering::Release); }
    pub fn version(&self) -> u32 { self.version.load(Ordering::Acquire) }

    pub fn load(&self, user: &Path) {
        let mut d = self.data.lock().unwrap();
        if let Ok(cfg) = std::fs::read_to_string(self.dir.join("central.cfg")) { parse_cfg(&mut d.set, &cfg, true); }
        if d.set.rom_dir.is_empty() { d.set.rom_dir = default_rom_dir(user, &self.dir); }
        if let Ok(tsv) = std::fs::read_to_string(self.dir.join("biblioteca.tsv")) {
            for line in tsv.lines() {
                let c: Vec<&str> = line.split('\t').collect();
                if c.len() < 6 { continue; }
                let Some(sys) = systems::by_id(c[1]) else { continue };
                let mut g = fill_game(c[0], sys);
                g.added = c[2].parse().unwrap_or(0);
                g.last_played = c[3].parse().unwrap_or(0);
                g.seconds = c[4].parse().unwrap_or(0);
                g.sessions = c[5].parse().unwrap_or(0);
                // presença real é confirmada pela próxima busca; até lá, confia no arquivo existir
                g.present = Path::new(&g.path).exists();
                d.games.push(g);
            }
        }
        recount(&mut d);
        drop(d);
        self.bump();
    }

    pub fn save(&self) {
        let d = self.data.lock().unwrap();
        let mut out = String::new();
        for g in &d.games {
            out += &format!("{}\t{}\t{}\t{}\t{}\t{}\n", g.path, SYSTEMS[g.sys].id, g.added, g.last_played, g.seconds, g.sessions);
        }
        drop(d);
        let p = self.dir.join("biblioteca.tsv");
        let _ = sing_libretro::gravar_atomico(&p, out.as_bytes());
    }

    pub fn save_settings(&self) {
        let d = self.data.lock().unwrap();
        let s = &d.set;
        let mut out = format!("rom_dir={}\ntouch_opacity={}\ntouch_size={}\nvibrate={}\nshow_fps={}\nsmooth={}\nautosave={}\nauto_update={}\nprocurar_aparelho={}\n",
            s.rom_dir, s.touch_opacity, s.touch_size, s.vibrate as i32, s.show_fps as i32, s.smooth as i32, s.autosave as i32, s.auto_update as i32, s.procurar_aparelho as i32);
        for (k, v) in &s.core_choice { out += &format!("core.{k}={v}\n"); }
        let _ = sing_libretro::gravar_atomico(&self.dir.join("central.cfg"), out.as_bytes());
    }

    /// Configurações vindas de outro aparelho (sincronização): tudo menos a pasta de ROMs.
    pub fn aplicar_cfg(&self, cfg: &str) {
        parse_cfg(&mut self.data.lock().unwrap().set, cfg, false);
        self.save_settings();
        self.bump();
    }

    /// Tempo jogado vindo de outro aparelho: (caminho daqui, console, adicionado, última vez, segundos, sessões).
    /// Fica o maior de cada lado; jogo que ainda não está na lista entra (a próxima busca confirma).
    pub fn mesclar_tempo(&self, v: &[(String, usize, i64, i64, i64, i64)]) {
        let mut d = self.data.lock().unwrap();
        for (path, sys, added, last, secs, sess) in v {
            let i = match d.games.iter().position(|g| &g.path == path) {
                Some(i) => i,
                None => { let mut g = fill_game(path, *sys); g.added = *added; g.present = Path::new(path).exists(); d.games.push(g); d.games.len() - 1 }
            };
            let g = &mut d.games[i];
            g.last_played = g.last_played.max(*last);
            g.seconds = g.seconds.max(*secs);
            g.sessions = g.sessions.max(*sess);
        }
        recount(&mut d);
        drop(d);
        self.save();
        self.bump();
    }

    /// Procura jogos na pasta de ROMs em segundo plano.
    pub fn scan_async(self: &Arc<Self>) {
        if self.scanning.swap(true, Ordering::AcqRel) { return; }
        let me = self.clone();
        let _ = std::thread::Builder::new().name("biblioteca".into()).stack_size(256 * 1024).spawn(move || {
            let (root, aparelho) = { let d = me.data.lock().unwrap(); (d.set.rom_dir.clone(), d.set.procurar_aparelho) };
            let mut found = Vec::new();
            scan_dir(&mut found, Path::new(&root), None, 0);
            if aparelho { me.scan_device(&mut found, &root); }
            // Sing OS: a loja PortMaster aparece como o primeiro item de Ports
            #[cfg(feature = "kms")]
            if Path::new(PORTMASTER).exists() {
                found.push(fill_game(PORTMASTER, systems::ports_index()));
            }
            #[cfg(feature = "kms")]
            for g in &found { if SYSTEMS[g.sys].id == "ports" { port_cover(&me.dir, g); } }
            let t = now();
            {
                let mut d = me.data.lock().unwrap();
                for g in d.games.iter_mut() { g.present = false; }
                for mut ng in found {
                    if let Some(g) = d.games.iter_mut().find(|g| g.path == ng.path) {
                        g.present = true;
                        g.sys = ng.sys;
                        // jogo da loja: o nome e o jeito de abrir vêm sempre da busca
                        if !ng.abrir.is_empty() { g.title = ng.title; g.base = ng.base; g.abrir = ng.abrir; }
                        continue;
                    }
                    ng.added = t;
                    d.games.push(ng);
                }
                // jogos que sumiram e nunca foram jogados saem; os jogados ficam (podem voltar)
                d.games.retain(|g| g.present || g.seconds > 0);
                recount(&mut d);
                sing_libretro::log(&format!("biblioteca: {} jogos em {root}", d.games.len()));
            }
            me.scanning.store(false, Ordering::Release);
            me.bump();
            me.save();
        });
    }

    /// ROMs nas pastas comuns e jogos instalados no aparelho (lojas do PC, apps do celular).
    /// Cada arquivo entra uma vez só, mesmo achado por dois caminhos.
    fn scan_device(&self, found: &mut Vec<Game>, root: &str) {
        let t0 = std::time::Instant::now();
        let antes = found.len();
        let mut vistos: std::collections::HashSet<PathBuf> = found.iter().map(|g| canon(&g.path)).collect();
        for dir in crate::instalados::pastas_comuns() {
            let mut v = Vec::new();
            scan_dir(&mut v, &dir, None, 0);
            for g in v { if vistos.insert(canon(&g.path)) { found.push(g); } }
        }
        let roms = found.len() - antes;
        let mut nativos = crate::instalados::no_pc();
        nativos.extend(self.apps.lock().unwrap().iter().cloned());
        for a in &nativos {
            let Some(g) = native_game(a) else { continue };
            if let Some(src) = &a.capa { steam_cover(&self.dir, &g, src); }
            found.push(g);
        }
        sing_libretro::log(&format!("biblioteca: aparelho {roms} ROMs fora de {root} e {} instalados ({} ms)", nativos.len(), t0.elapsed().as_millis()));
    }

    /// Resultado do jogo que acabou de fechar: {"path":"...","seconds":123.4,...}
    pub fn apply_result(&self, json: &str) {
        let Some(path) = crate::json_str(json, "path") else { return };
        let secs = crate::json_num(json, "seconds").unwrap_or(0.0);
        {
            let mut d = self.data.lock().unwrap();
            if let Some(g) = d.games.iter_mut().find(|g| g.path == path) {
                g.seconds += (secs + 0.5) as i64;
                if secs >= 3.0 { g.sessions += 1; }
                g.last_played = now();
            }
        }
        self.bump();
        self.save();
    }

    /// Índices ordenados. mode 0: recentes primeiro, depois ordem de chegada; 1 A-Z; 2 mais jogados; 3 chegada.
    pub fn sorted(&self, sys: Option<usize>, mode: i32) -> Vec<usize> {
        let d = self.data.lock().unwrap();
        let mut v: Vec<usize> = (0..d.games.len()).filter(|&i| d.games[i].present && sys.is_none_or(|s| d.games[i].sys == s)).collect();
        let g = &d.games;
        v.sort_by(|&a, &b| {
            let (x, y) = (&g[a], &g[b]);
            let tc = || x.title.to_lowercase().cmp(&y.title.to_lowercase());
            match mode {
                1 => tc(),
                2 => y.seconds.cmp(&x.seconds).then_with(tc),
                3 => y.added.cmp(&x.added).then_with(tc),
                _ => {
                    if (x.last_played != 0 || y.last_played != 0) && x.last_played != y.last_played { return y.last_played.cmp(&x.last_played); }
                    x.order.cmp(&y.order).then_with(tc)
                }
            }
        });
        v
    }

    pub fn game(&self, i: usize) -> Option<Game> { self.data.lock().unwrap().games.get(i).cloned() }
    pub fn settings(&self) -> Settings { self.data.lock().unwrap().set.clone() }

    pub fn core_for(&self, sys: usize) -> &'static systems::CoreDef {
        let d = self.data.lock().unwrap();
        let s = &SYSTEMS[sys];
        if let Some((_, id)) = d.set.core_choice.iter().find(|(k, _)| k == s.id) {
            if let Some(c) = s.cores.iter().find(|c| (c.id == id || c.plat_id() == id) && c.disponivel()) { return c; }
        }
        // portátil (R36S e parecidos): núcleos leves primeiro, escolhidos para um Cortex-A35
        #[cfg(feature = "kms")]
        for id in systems::handheld_pref(s.id) {
            if let Some(c) = s.cores.iter().find(|c| c.id == *id) { return c; }
        }
        // o primeiro que existe aqui (PS3 no celular: ARMSX3; no PC: RPCS3)
        s.cores.iter().find(|c| c.disponivel()).unwrap_or(&s.cores[0])
    }
}

fn canon(p: &str) -> PathBuf { std::fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p)) }

/// Capa que a Steam já tem no disco (JPEG 600x900) vira a capa da central, uma vez só.
fn steam_cover(data: &Path, g: &Game, src: &Path) {
    let dest = cover_path(data, g, false);
    if dest.is_file() { return; }
    let Ok(jpg) = std::fs::read(src) else { return };
    if let Some(p) = dest.parent() { let _ = std::fs::create_dir_all(p); }
    crate::img::jpeg_to_png(&jpg, &dest, 320, 480);
}

fn recount(d: &mut LibData) {
    d.count_by_sys = vec![0; SYSTEMS.len()];
    let mut order = vec![0usize; SYSTEMS.len()];
    for g in d.games.iter_mut() {
        if g.present { d.count_by_sys[g.sys] += 1; }
        g.order = order[g.sys];
        order[g.sys] += 1;
    }
}

/// Abre a loja PortMaster (script do sistema, instala no cartão na primeira vez).
#[cfg(feature = "kms")]
pub const PORTMASTER: &str = "/usr/share/sing/PortMaster.sh";

/// Pasta de dados de um port: GAMEDIR do script ("/$directory/ports/<nome>"), ao lado do .sh.
pub fn port_gamedir(script: &Path) -> Option<PathBuf> {
    let txt = std::fs::read_to_string(script).ok()?;
    let gd = txt.lines().find_map(|l| l.trim().strip_prefix("GAMEDIR="))?;
    let gd = gd.trim_matches(|c| c == '"' || c == '\'');
    let i = gd.find("/ports/")?;
    let name = gd[i + 7..].split('/').next().unwrap_or("");
    if name.is_empty() || name.contains('$') || name.contains("..") { return None; }
    Some(script.parent()?.join(name))
}

/// Runtimes do PortMaster que um port monta (runtime="mono-6.12.0.122" → PortMaster/libs/<nome>.squashfs).
pub fn port_runtimes(script: &Path) -> Vec<PathBuf> {
    let Ok(txt) = std::fs::read_to_string(script) else { return Vec::new() };
    let Some(libs) = script.parent().map(|p| p.join("PortMaster").join("libs")) else { return Vec::new() };
    txt.lines().filter_map(|l| l.trim().strip_prefix("runtime=")).map(|r| r.trim_matches(|c| c == '"' || c == '\'').to_string())
        .filter(|r| !r.is_empty() && !r.contains(['$', '/']) && !r.contains(".."))
        .map(|r| libs.join(format!("{r}.squashfs"))).filter(|p| p.is_file()).collect()
}

/// Capa de um port: a imagem que o PortMaster põe na pasta do jogo (GAMEDIR do script).
#[cfg(feature = "kms")]
fn port_cover(data: &Path, g: &Game) {
    let dest = cover_path(data, g, false);
    if dest.is_file() { return; }
    let dir = if g.path == PORTMASTER {
        PathBuf::from("/roms/ports/PortMaster")
    } else {
        let Some(d) = port_gamedir(Path::new(&g.path)) else { return };
        d
    };
    for n in ["cover.png", "screenshot.png", "Cover.png", "Screenshot.png"] {
        let src = dir.join(n);
        if src.is_file() {
            if let Some(p) = dest.parent() { let _ = std::fs::create_dir_all(p); }
            let _ = std::fs::copy(&src, &dest);
            return;
        }
    }
}

fn skip_file(s: &systems::SystemDef, ext: &str) -> bool {
    s.disc && matches!(ext, "bin" | "img" | "sub" | "wav" | "raw")
}

fn scan_dir(out: &mut Vec<Game>, dir: &Path, forced: Option<usize>, depth: u32) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let entries: Vec<_> = rd.flatten().collect();
    // se a pasta tem .m3u, os .cue/.chd dela são discos do mesmo jogo
    let has_m3u = entries.iter().any(|e| ext_of(&e.file_name().to_string_lossy()) == "m3u");
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') { continue; }
        let full = e.path();
        // tipo vem da própria listagem (sem abrir cada arquivo): pastas como Downloads e DCIM ficam baratas
        let Ok(ft) = e.file_type() else { continue };
        let is_dir = if ft.is_symlink() { full.is_dir() } else { ft.is_dir() };
        if is_dir {
            // jogo do PS3/PS4 em pasta: a pasta inteira é um jogo
            if let Some(f) = forced.filter(|&f| matches!(SYSTEMS[f].id, "ps3" | "ps4")) {
                if crate::externos::sfo_da_pasta(&full).is_some() {
                    let mut g = fill_game(&full.to_string_lossy(), f);
                    g.added = std::fs::metadata(&full).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
                    out.push(g);
                    continue;
                }
            }
            if depth >= 3 { continue; }
            // pastas dentro de ports/ são os arquivos de cada port (só os .sh da raiz são jogos)
            if forced.is_some_and(|f| SYSTEMS[f].id == "ports") { continue; }
            let s = forced.or_else(|| systems::for_folder(&name));
            // pasta "steam", "android"…: jogos instalados não são ROMs, vêm das lojas
            if s.is_some_and(systems::is_native) { continue; }
            // Sing OS: consoles que só rodam com emulador externo (PS3, Switch…) não existem lá
            if cfg!(feature = "kms") && s.is_some_and(|i| systems::so_externo(&SYSTEMS[i])) { continue; }
            if s.is_some() || depth == 0 { scan_dir(out, &full, s, depth + 1); }
            continue;
        }
        let ext = ext_of(&name);
        let s = match forced {
            Some(f) => {
                let sd = &SYSTEMS[f];
                let mut s = None;
                if ext == "zip" || ext == "7z" {
                    if !matches!(sd.id, "psp" | "gc" | "3ds" | "dc" | "saturn" | "ps2" | "wii" | "3do" | "pcfx" | "neocd" | "segacd" | "pcecd" | "scummvm"
                        | "ps3" | "ps4" | "switch" | "xbox" | "x360" | "vita" | "wiiu") { s = Some(f); }
                } else if sd.id != "arcade" && systems::has_ext(sd, &ext) && !skip_file(sd, &ext) {
                    s = Some(f);
                }
                if s.is_some() && has_m3u && sd.disc && ext != "m3u" { s = None; }
                s
            }
            None => systems::for_loose_ext(&ext).filter(|&i| !(cfg!(feature = "kms") && systems::so_externo(&SYSTEMS[i]))),
        };
        let Some(s) = s else { continue };
        // ports só existem no Sing OS, e só os .sh da pasta ports
        if SYSTEMS[s].id == "ports" && (!cfg!(feature = "kms") || forced != Some(s)) { continue; }
        let mut g = fill_game(&full.to_string_lossy(), s);
        let Ok(md) = std::fs::metadata(&full) else { continue };
        g.added = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
        out.push(g);
    }
}

/// Onde a capa do jogo fica guardada.
pub fn cover_path(data: &Path, g: &Game, snap: bool) -> PathBuf {
    let safe: String = g.base.chars().map(|c| if "/\\:*?\"<>|&`".contains(c) { '_' } else { c }).collect();
    data.join("capas").join(SYSTEMS[g.sys].id).join(format!("{safe}{}.png", if snap { ".tela" } else { "" }))
}

pub fn fmt_duration(s: i64) -> String {
    if s < 60 { return "menos de 1 min".into(); }
    let (h, m) = (s / 3600, (s % 3600) / 60);
    if h == 0 { format!("{m} min") } else if m == 0 { format!("{h} h") } else { format!("{h} h {m} min") }
}
