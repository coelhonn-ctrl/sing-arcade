//! A central: Início (carrossel de recomendações, plataformas, fileiras), Painel estilo console,
//! Catálogo estilo streaming e Configurações. Visual aprovado: fundo #07080C, Anton nos títulos,
//! Space Grotesk no texto, JetBrains Mono nos rótulos, recortes diagonais, cor de cada console.
//! Sem quique: tudo desacelera até parar. Parada, a central não redesenha (CPU em zero).
//! Porta fiel da central Android em C (0.1.3), que já foi aprovada no celular.
use crate::device::{self, Device};
use crate::library::{self, cover_path, fmt_duration, Game, Library};
use crate::net::{self, Net, NetCtx};
use crate::plat::{Btn, Ev, Flow, Key, Plat, Screen, AX_LX, AX_LY, MAX_PADS};
use crate::systems::SYSTEMS;
use crate::covers::Covers;
use sing_gfx::anim::{approach, ease_out, mix_rgb};
use sing_gfx::{Gfx, F_BOLD, F_MONO, F_TEXT, F_TITLE};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::collections::VecDeque;

mod conquistas;
mod perfis;
mod sincronia;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const BG: u32 = 0x07080C;
const SURF: u32 = 0x12151C;
const SURF2: u32 = 0x181C25;
const LINE: u32 = 0x232833;
const TEXT: u32 = 0xF2F3F5;
const MUTED: u32 = 0x8D94A1;
const SOFT: u32 = 0xA9B0BC;
const DEFAULT_ACCENT: u32 = 0x8E7CFF;
const GREEN: u32 = 0x3DDC97;
const YELLOW: u32 = 0xFFC83D;
const RED: u32 = 0xFF5D73;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sc { Home, Panel, Catalog, Settings, Access, Achievements, Profiles, Sync }

const Z_HERO: usize = 0;
const Z_PLAT: usize = 1;
const Z_RECENT: usize = 2;
const Z_TOP: usize = 3;
const Z_COUNT: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tg { None, Page, RowPlat, RowRecent, RowPlayed, Panel, Tabs, Cat, Set, Hero, Ach, Sync }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum A { Drag, HeroDrag, Tab, Gear, HeroPlay, HeroPanel, Platform, Game, PanelGame, Play, Catalog, BackPanel, CatMode, CatGame, SetCat, SetRow, SetLeft, SetRight, Access, Pick, Rescan, DlgCancel, HeroDot, AllGo, AllLater, UpdGo, Trophy, AchFilter, AchLogin, Avatar, ProfPick, ProfNew, ProfGo, ProfManage, ProfRename, ProfDelete, ProfEditClose, SyncRow, SyncLeft, SyncRight, SyncBtn }

#[derive(Clone, Copy)]
struct Hit { x: f32, y: f32, w: f32, h: f32, act: A, arg: usize }

#[derive(Default, Clone, Copy)]
struct Touch { down: bool, moved: bool, id: i32, x0: f32, y0: f32, x: f32, y: f32, lx: f32, ly: f32, lt: f64, vx: f32, vy: f32 }

#[derive(Clone, Copy, PartialEq)]
enum RowKind { Info, Action, Toggle, Choice }
struct SRow { kind: RowKind, id: usize, label: String, value: String, help: String }

/// `text_for` da janelinha de texto que pede a chave do GitHub.
pub(super) const TEXT_CHAVE: usize = 1000;
const SET_CATS: [&str; 7] = ["Biblioteca", "Núcleos", "Controles", "Jogo", "Conquistas", "Sincronizar", "Sobre"];

pub struct Central {
    gfx: Option<Gfx>,
    covers: Covers,
    lib: Arc<Library>,
    net: Net,
    dev: Option<Device>,
    data: PathBuf,
    bundled: PathBuf,
    user: PathBuf,
    touch_ui: bool,
    // medidas
    w: f32, h: f32, u: f32, padl: f32, padr: f32, tb: f32,
    t: f64, dt: f64, last: f64, wake_until: f64,
    running: bool,
    screen: Sc,
    screen_t: f64,
    tab: usize,
    tabs_sys: Vec<usize>,
    tab_hl_x: f32, tab_hl_w: f32, tabs_scroll: f32,
    accent: u32, accent_from: u32, accent_to: u32, accent_t: f64,
    pad_mode: bool,
    lib_seen: u32, covers_seen: u32, runs_seen: u32,
    // dados
    games: Vec<Game>,
    count_by_sys: Vec<usize>,
    scanning: bool,
    rom_dir: String,
    order_all: Vec<usize>, order_sys: Vec<usize>, order_cat: Vec<usize>,
    cat_mode: i32,
    // início
    recs: Vec<(usize, &'static str)>,
    hero_i: usize, hero_t: f64, hero_switch_at: f64,
    home_scroll: f32, home_vel: f32, home_content_h: f32,
    zone: usize, zone_idx: [usize; Z_COUNT],
    row_x: [f32; Z_COUNT], row_vel: [f32; Z_COUNT],
    plat_list: Vec<usize>, recent: Vec<usize>, played: Vec<usize>,
    // painel
    panel_sel: usize, panel_x: f32, panel_sel_t: f64, panel_btn: i32,
    // catálogo
    cat_sel: usize, cat_scroll: f32, cat_vel: f32, cat_cols: usize,
    // configurações
    set_cat: usize, set_sel: usize, set_scroll: f32, srows: Vec<SRow>,
    // diálogo / aviso
    dlg_core: bool, dlg_game: usize, dlg_msg: String, dlg_t: f64,
    /// tela de baixar todos os emuladores: 0 fechada, 1 pergunta, 2 baixando/fim
    dlg_all: u8, dlg_all_sel: usize, all_asked: bool,
    // conquistas
    ach_list: Vec<crate::cheevos::View>, ach_filter: usize, ach_scroll: f32, ach_vel: f32, ach_sel: usize,
    ach_ver_seen: u32, ach_runs_seen: u32, ach_synced: bool, ach_queue: usize, ach_user: Option<String>,
    ach_banners: VecDeque<(String, String, u32, u8)>, ach_banner_t: f64, ach_from: Sc,
    // perfis
    profiles: Vec<crate::profiles::Profile>, prof: usize, pdata: PathBuf,
    prof_sel: usize, prof_manage: bool, prof_edit: Option<usize>, prof_from: Sc, prof_btn: i32, text_for: usize, prof_start: bool, upd_runs_seen: u32, upd_forced: bool, upd_pending: bool, upd_scroll: usize,
    toast: String, toast_until: f64, toast_from: f64,
    tc: Touch, tc_target: Tg,
    hits: Vec<Hit>,
    held: [[i32; 2]; MAX_PADS],
    scanned: bool,
    layout_test: bool,
    overlaps: Vec<String>,
    mem_kb: i64, mem_t: f64,
    /// Testes automáticos: tela inicial pedida por SING_TESTE_TELA (painel, catalogo, config:N, dialogo).
    teste_tela: Option<String>,
    /// tela de sincronização aberta (com ela fechada, nada da sincronização existe)
    sync: Option<Box<sincronia::SyncUi>>,
    lan_on: bool,
}

fn upper(s: &str) -> String { s.to_uppercase() }

fn hash_str(s: &str) -> u32 { let mut h: u32 = 2166136261; for b in s.bytes() { h = (h ^ b as u32).wrapping_mul(16777619); } h }

/// "dd/mm/aaaa" a partir de segundos desde 1970 (UTC).
fn fmt_date(secs: i64) -> String {
    if secs <= 0 { return "—".into(); }
    let z = secs.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{d:02}/{m:02}/{y}")
}

impl Central {
    pub fn new(p: &mut Plat) -> Central {
        let data = p.paths.data.clone();
        let lib = Library::new(&data);
        lib.load(&p.paths.user);
        let profs = crate::profiles::load(&data);
        let prof = crate::profiles::current(&data, &profs);
        let pdata = crate::profiles::dir(&data, &profs[prof].id);
        let _ = std::fs::create_dir_all(&pdata);
        let resultado = p.launch_result();
        if let Some(r) = &resultado { lib.apply_result(r); crate::profiles::record(&pdata, r); }
        let back_from_game = resultado.is_some();
        let net = Net::start(NetCtx { data: data.clone(), bundled: p.paths.bundled_cores.clone(), user: p.user_dir(), lib: lib.clone() });
        // atualização: apaga sobras da última troca e confere o GitHub (sozinho, no máximo a cada 6 h)
        crate::update::limpar_sobras();
        if std::env::var_os("SING_TESTE_LAYOUT").is_none() && std::env::var_os("SING_TESTE_TELA").is_none() { net.update(false); }
        let t = p.now();
        let mut c = Central {
            gfx: None, covers: Covers::new(), lib, net, dev: None,
            bundled: p.paths.bundled_cores.clone(), user: p.user_dir(), data,
            touch_ui: p.is_touch_device(),
            w: 0.0, h: 0.0, u: 1.0, padl: 0.0, padr: 0.0, tb: 0.0,
            t, dt: 0.0, last: t, wake_until: t + 1.0, running: true,
            screen: Sc::Home, screen_t: t, tab: 0, tabs_sys: Vec::new(),
            tab_hl_x: 0.0, tab_hl_w: 0.0, tabs_scroll: 0.0,
            accent: DEFAULT_ACCENT, accent_from: DEFAULT_ACCENT, accent_to: DEFAULT_ACCENT, accent_t: t,
            pad_mode: false, lib_seen: 0, covers_seen: 0, runs_seen: 0,
            games: Vec::new(), count_by_sys: vec![0; SYSTEMS.len()], scanning: false, rom_dir: String::new(),
            order_all: Vec::new(), order_sys: Vec::new(), order_cat: Vec::new(), cat_mode: 0,
            recs: Vec::new(), hero_i: 0, hero_t: t, hero_switch_at: t + 8.0,
            home_scroll: 0.0, home_vel: 0.0, home_content_h: 0.0,
            zone: Z_HERO, zone_idx: [0; Z_COUNT], row_x: [0.0; Z_COUNT], row_vel: [0.0; Z_COUNT],
            plat_list: Vec::new(), recent: Vec::new(), played: Vec::new(),
            panel_sel: 0, panel_x: 0.0, panel_sel_t: t, panel_btn: 0,
            cat_sel: 0, cat_scroll: 0.0, cat_vel: 0.0, cat_cols: 2,
            set_cat: 0, set_sel: 0, set_scroll: 0.0, srows: Vec::new(),
            dlg_core: false, dlg_game: 0, dlg_msg: String::new(), dlg_t: 0.0,
            dlg_all: 0, dlg_all_sel: 0, all_asked: false,
            ach_list: Vec::new(), ach_filter: 0, ach_scroll: 0.0, ach_vel: 0.0, ach_sel: 0, ach_ver_seen: 0, ach_runs_seen: 0, ach_synced: false,
            ach_queue: 0, ach_user: None, ach_banners: VecDeque::new(), ach_banner_t: 0.0, ach_from: Sc::Home,
            profiles: profs, prof, pdata, prof_sel: prof, prof_manage: false, prof_edit: None, prof_from: Sc::Home, prof_btn: -1, text_for: 0, upd_runs_seen: 0, upd_forced: false, upd_pending: false, upd_scroll: 0,
            prof_start: !back_from_game && std::env::var_os("SING_TESTE_LAYOUT").is_none(),
            toast: String::new(), toast_until: 0.0, toast_from: 0.0,
            tc: Touch::default(), tc_target: Tg::None, hits: Vec::with_capacity(400),
            held: [[0; 2]; MAX_PADS], scanned: false,
            layout_test: std::env::var_os("SING_TESTE_LAYOUT").is_some(), overlaps: Vec::new(),
            mem_kb: -1, mem_t: -10.0,
            teste_tela: std::env::var("SING_TESTE_TELA").ok(),
            sync: None,
            lan_on: false,
        };
        c.check_game_exit(p);
        c.rebuild_lists();
        // o jogo não abriu ou o emulador travou: a pessoa precisa saber o porquê, não só ver a central voltar
        if let Some(erro) = resultado.as_deref().filter(|r| crate::json_str(r, "reason").as_deref() == Some("error")).and_then(|r| crate::json_str(r, "error")) {
            let jogo = resultado.as_deref().and_then(|r| crate::json_str(r, "path")).and_then(|p| std::path::Path::new(&p).file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_default();
            c.registrar_diagnostico(&format!("{jogo}: {erro}"));
            c.show_toast(&erro, 9.0);
        }
        c.lib_seen = c.lib.version();
        if let Some(&(g, _)) = c.recs.first() { let a = SYSTEMS[c.games[g].sys].accent; c.accent_to = a; }
        c.accent = c.accent_to;
        c.accent_from = c.accent_to;
        c
    }

    /// Android 11+: pergunta ao sistema como o processo do jogo terminou. Se foi falta de memória,
    /// travamento do emulador ou "não responde", avisa e guarda em diagnostico.txt (aparece em Sobre).
    fn check_game_exit(&mut self, p: &mut Plat) {
        let seen = self.data.join("saida-vista.txt");
        let since: i64 = std::fs::read_to_string(&seen).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        let Some(all) = p.last_game_exit(since) else { return };
        let mut newest = since;
        let mut report: Option<(String, String, String)> = None;
        for l in all.lines() {
            let f: Vec<&str> = l.splitn(7, '\t').collect();
            if f.len() < 7 { continue; }
            let (ts, reason, status, pss) = (f[0].parse::<i64>().unwrap_or(0), f[1].parse::<i32>().unwrap_or(0), f[2], f[3].parse::<i64>().unwrap_or(0));
            newest = newest.max(ts);
            let why = match reason {
                2 => format!("o Android encerrou o jogo (sinal {status})"),
                3 => "o Android fechou o jogo por falta de memória".to_string(),
                4 => "erro no app (Java)".to_string(),
                5 => "o emulador travou (erro nativo)".to_string(),
                6 => "o jogo parou de responder".to_string(),
                7 => "o jogo não conseguiu iniciar".to_string(),
                9 => "uso excessivo de recursos (calor ou bateria)".to_string(),
                0 => "motivo desconhecido".to_string(),
                _ => continue, // saída normal, atualização, o próprio usuário fechou
            };
            if report.is_none() {
                let when = fmt_date(ts / 1000) + &{ let s = (ts / 1000).rem_euclid(86400); format!(" {:02}:{:02} UTC", s / 3600, s % 3600 / 60) };
                let extra = format!("memória do jogo {:.0} MB{}{}", pss as f64 / 1024.0, if f[6].is_empty() { "" } else { " · " }, f[6]);
                report = Some((when, why, extra));
            }
        }
        let _ = std::fs::write(&seen, newest.to_string());
        if let Some((when, why, extra)) = report {
            self.registrar_linha(&format!("{when}\t{why}\t{}", extra.replace(['\t', '\n'], " ")));
            let auto = if self.lib.settings().autosave { " O progresso salvo automaticamente continua lá." } else { "" };
            let m = format!("O último jogo fechou sozinho: {why}.{auto}");
            self.show_toast(&m, 9.0);
            self.wake(0.5);
        }
    }

    // ---------- utilidades ----------
    fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, act: A, arg: usize) {
        if self.hits.len() < 400 { self.hits.push(Hit { x, y, w, h, act, arg }); }
    }
    fn wake(&mut self, secs: f64) { if self.t + secs > self.wake_until { self.wake_until = self.t + secs; } }
    /// Uma linha em diagnostico.txt (aparece em Configurações → Sobre), com a data de agora.
    fn registrar_diagnostico(&mut self, texto: &str) {
        let ts = crate::library::now();
        let s = ts.rem_euclid(86400);
        let when = fmt_date(ts) + &format!(" {:02}:{:02} UTC", s / 3600, s % 3600 / 60);
        self.registrar_linha(&format!("{when}\t{}", texto.replace(['\t', '\n'], " ")));
    }

    /// Acrescenta ao diagnostico.txt guardando só as últimas 100 linhas (não cresce para sempre).
    fn registrar_linha(&mut self, linha: &str) {
        let f = self.data.join("diagnostico.txt");
        let antes = std::fs::read_to_string(&f).unwrap_or_default();
        let mut v: Vec<&str> = antes.lines().collect();
        v.push(linha);
        let ini = v.len().saturating_sub(100);
        let _ = sing_libretro::gravar_atomico(&f, v[ini..].iter().map(|l| format!("{l}\n")).collect::<String>().as_bytes());
    }

    fn show_toast(&mut self, m: &str, s: f64) { self.toast = m.into(); self.toast_from = self.t; self.toast_until = self.t + s; self.wake(0.4); }
    fn cur_sys(&self) -> Option<usize> { if self.tab > 0 && self.tab <= self.tabs_sys.len() { Some(self.tabs_sys[self.tab - 1]) } else { None } }
    fn sys_accent(s: Option<usize>) -> u32 { s.map(|s| SYSTEMS[s].accent).unwrap_or(DEFAULT_ACCENT) }
    fn set_accent(&mut self, c: u32) {
        if c == self.accent_to { return; }
        self.accent_from = self.accent;
        self.accent_to = c;
        self.accent_t = self.t;
        self.wake(0.5);
    }
    fn g(&self, i: usize) -> Option<&Game> { self.games.get(i) }
    fn core_id(&self, sys: usize) -> &'static str { self.lib.core_for(sys).plat_id() }
    fn missing_cores(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for sd in SYSTEMS.iter() {
            for c in sd.cores.iter() {
                let id = c.plat_id();
                if id.is_empty() || id == PORT_CORE || !net::core_available(id) || v.iter().any(|x| x == id) || self.core_installed(id).is_some() { continue; }
                v.push(id.into());
            }
        }
        v
    }
    fn open_achievements(&mut self) {
        if self.screen != Sc::Achievements { self.ach_from = if self.screen == Sc::Settings { Sc::Home } else { self.screen }; }
        self.ach_refresh();
        self.ach_sel = 0;
        self.ach_scroll = 0.0;
        self.go(Sc::Achievements);
    }
    fn ach_cols(&self) -> usize {
        let u = self.u;
        let cw = (300.0 * u).min((self.w - self.padl - self.padr) * 0.36);
        let rw = self.w - self.padr - (self.padl + cw + 18.0 * u);
        (((rw + 10.0 * u) / (170.0 * u)).floor() as usize).max(1)
    }
    fn core_installed(&self, id: &str) -> Option<PathBuf> {
        // ports não usam núcleo: quem roda é o script; "instalado" = PortMaster no sistema (só Sing OS)
        if id == PORT_CORE { return portmaster_sistema(); }
        net::core_path(&self.data, &self.bundled, id)
    }
    fn core_embedded(&self, p: &std::path::Path) -> bool { p.starts_with(&self.bundled) }
    fn rating(&self, weight: i32) -> i32 { self.dev.as_ref().map(|d| d.rating(weight)).unwrap_or(0) }

    // ---------- dados ----------
    fn rebuild_lists(&mut self) {
        {
            let d = self.lib.data.lock().unwrap();
            self.games = d.games.clone();
            self.count_by_sys = d.count_by_sys.clone();
            self.rom_dir = d.set.rom_dir.clone();
        }
        self.scanning = self.lib.scanning.load(Ordering::Acquire);
        self.order_all = self.lib.sorted(None, 0);
        self.tabs_sys = (0..SYSTEMS.len()).filter(|&s| self.count_by_sys.get(s).copied().unwrap_or(0) > 0).collect();
        if self.tab > self.tabs_sys.len() { self.tab = 0; }
        let s = self.cur_sys();
        self.order_sys = if s.is_some() { self.lib.sorted(s, 0) } else { Vec::new() };
        self.order_cat = if s.is_some() { self.lib.sorted(s, self.cat_mode.min(2)) } else { Vec::new() };
        if self.panel_sel >= self.order_sys.len() { self.panel_sel = self.order_sys.len().saturating_sub(1); }
        if self.cat_sel >= self.order_cat.len() { self.cat_sel = self.order_cat.len().saturating_sub(1); }
        self.plat_list = self.tabs_sys.clone();
        self.recent = self.lib.sorted(None, 3).into_iter().take(12).collect();
        self.played = self.lib.sorted(None, 2).into_iter().filter(|&i| self.games.get(i).is_some_and(|g| g.seconds > 0)).take(12).collect();
        // recomendações do carrossel
        let g = &self.games;
        let mut recs: Vec<(usize, &'static str)> = Vec::new();
        let last = (0..g.len()).filter(|&i| g[i].present && g[i].last_played > 0).max_by_key(|&i| g[i].last_played);
        if let Some(l) = last { recs.push((l, "CONTINUE JOGANDO")); }
        if let Some(&r0) = self.recent.first() { if Some(r0) != last { recs.push((r0, "CHEGOU AGORA")); } }
        let n_all = self.order_all.len();
        if n_all > 0 {
            let day = library::now() / 86400;
            let pick = self.order_all[((day * 7) as usize) % n_all];
            if !recs.iter().any(|r| r.0 == pick) { recs.push((pick, "CLÁSSICO DO DIA")); }
            // no seu estilo: jogo nunca jogado do console mais jogado
            let mut secs = vec![0i64; SYSTEMS.len()];
            for x in g.iter() { secs[x.sys] += x.seconds; }
            let best = (0..secs.len()).filter(|&k| secs[k] > 0).max_by_key(|&k| secs[k]);
            if let Some(b) = best {
                if let Some(&i) = self.order_all.iter().find(|&&i| g[i].sys == b && g[i].seconds == 0 && !recs.iter().any(|r| r.0 == i)) {
                    recs.push((i, "NO SEU ESTILO"));
                }
            }
            // desafio: um jogo de outro console, ainda não jogado
            if recs.len() < 5 {
                if let Some(&i) = self.order_all.iter().rev().find(|&&i| g[i].seconds == 0 && !recs.iter().any(|r| r.0 == i || g[r.0].sys == g[i].sys)) {
                    recs.push((i, "DESAFIO DA SEMANA"));
                }
            }
        }
        self.recs = recs;
        if self.hero_i >= self.recs.len() { self.hero_i = 0; }
        if self.zone_idx[Z_PLAT] >= self.plat_list.len() { self.zone_idx[Z_PLAT] = self.plat_list.len().saturating_sub(1); }
        if self.zone_idx[Z_RECENT] >= self.recent.len() { self.zone_idx[Z_RECENT] = 0; }
        if self.zone_idx[Z_TOP] >= self.played.len() { self.zone_idx[Z_TOP] = 0; }
    }

    // ---------- abrir jogo ----------
    fn launch(&mut self, p: &mut Plat, gi: usize) {
        let Some(g) = self.g(gi).cloned() else { return };
        // port (PortMaster): quem roda é o sistema, com a central fora da memória
        #[cfg(feature = "kms")]
        if SYSTEMS[g.sys].id == "ports" { p.launch_port(&g.path); return; }
        let cdef = self.lib.core_for(g.sys);
        let core = cdef.plat_id();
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

    // ---------- desenhos reutilizáveis ----------
    fn logo(&self, g: &mut Gfx, x: f32, y: f32, size: f32, col: u32, a: f32) {
        const PX: [(u8, u8); 22] = [(2,2),(4,2),(6,2),(8,2),(10,2),(0,4),(2,4),(0,6),(2,6),(2,8),(4,8),(6,8),(8,8),(8,10),(10,10),(8,12),(10,12),(0,14),(2,14),(4,14),(6,14),(8,14)];
        let c = size / 16.0;
        for (i, &(px, py)) in PX.iter().enumerate() {
            let mut k = ease_out((self.t - 0.05 * i as f64 - 0.1) / 0.3) as f32;
            if self.t > 2.0 { k = 1.0; }
            g.rect(x + px as f32 * c, y + py as f32 * c, 2.0 * c, 2.0 * c, col, a * k);
        }
        let blink = 0.75 + 0.25 * (self.t * 1.6).cos() as f32;
        g.rect(x + 14.0 * c, y, 2.0 * c, 2.0 * c, 0xFFFFFF, a * blink);
    }

    fn diamond(g: &mut Gfx, cx: f32, cy: f32, r: f32, col: u32, a: f32) { g.quad(cx, cy - r, cx + r, cy, cx, cy + r, cx - r, cy, col, a); }

    fn gear(g: &mut Gfx, cx: f32, cy: f32, r: f32, col: u32, a: f32) {
        for i in 0..8 {
            let ang = i as f32 * std::f32::consts::PI / 4.0;
            let (ca, sa) = (ang.cos(), ang.sin());
            let (w, r0, r1) = (r * 0.22, r * 0.62, r);
            let (px, py) = (-sa, ca);
            g.quad(cx + ca * r0 + px * w, cy + sa * r0 + py * w, cx + ca * r1 + px * w * 0.8, cy + sa * r1 + py * w * 0.8,
                   cx + ca * r1 - px * w * 0.8, cy + sa * r1 - py * w * 0.8, cx + ca * r0 - px * w, cy + sa * r0 - py * w, col, a);
        }
        g.ring(cx, cy, r * 0.72, r * 0.2, col, a);
        g.ring(cx, cy, r * 0.3, r * 0.12, col, a);
    }

    fn play_icon(g: &mut Gfx, x: f32, y: f32, s: f32, col: u32, a: f32) { g.tri(x, y, x + s * 0.9, y + s / 2.0, x, y + s, col, a); }

    /// Capa desenhada em código (enquanto a real não chega ou se não existir).
    fn art_cover(gm: &Game, g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, a: f32) {
        let ac = SYSTEMS[gm.sys].accent;
        let hsh = hash_str(&gm.title);
        let top = mix_rgb(ac, 0x1A1530, 0.35);
        let bot = mix_rgb(ac, 0x0B0D12, 0.86);
        let mid = mix_rgb(top, bot, 0.6);
        g.rect_vgrad(x, y, w, h * 0.62, top, a, mid, a);
        g.rect_vgrad(x, y + h * 0.62, w, h * 0.38, mid, a, bot, a);
        g.clip(x, y, w, h);
        let sx = x + w * (0.3 + (hsh % 40) as f32 / 100.0);
        let sun = mix_rgb(0x7CFF6B, ac, ((hsh >> 8) % 100) as f32 / 100.0);
        g.circle(sx, y + h * 0.1, w * 0.26, sun, a);
        for i in 0..9 {
            let yy = y + h * 0.5 + i as f32 * h * 0.055;
            g.rect(x, yy, w, h * 0.012 + i as f32 * 0.4, BG, a * 0.55);
        }
        g.noclip();
        let up = upper(&gm.title);
        let fs = w * 0.13;
        let tw = g.text_w(F_TITLE, fs, &up, 0.0);
        if tw <= w * 0.86 { g.text(F_TITLE, fs, x + (w - tw) / 2.0, y + h * 0.86, TEXT, a, &up, 0.0); }
        else { g.text_wrap(F_TITLE, fs, x + w * 0.08, y + h * 0.74, fs * 1.05, w * 0.84, TEXT, a, &up, 2); }
    }

    fn draw_cover(&mut self, g: &mut Gfx, gi: usize, x: f32, y: f32, w: f32, h: f32, a: f32, focus: bool, focus_k: f32) {
        let Some(gm) = self.games.get(gi) else { return };
        let p = cover_path(&self.data, gm, false);
        let got = self.covers.get(&p, 240, 336, self.t);
        let fade = got.map(|x| x.1).unwrap_or(0.0);
        if fade < 1.0 { Self::art_cover(gm, g, x, y, w, h, a); }
        if let Some((t, fade)) = got {
            g.rect(x, y, w, h, BG, a * fade);
            // capa inteira (sem cortar), centralizada, com o fundo preenchido pelo mesmo tom
            let (ta, ra) = (t.w as f32 / t.h as f32, w / h);
            if (ta - ra).abs() < 0.12 { g.image_fill(&t, x, y, w, h, a * fade); }
            else {
                g.image_fill(&t, x, y, w, h, a * fade * 0.25);
                let (mut dw, mut dh) = (w, h);
                if ta > ra { dh = w / ta; } else { dw = h * ta; }
                g.image(&t, x + (w - dw) / 2.0, y + (h - dh) / 2.0, dw, dh, a * fade);
            }
            if fade < 1.0 { self.wake(0.1); }
        }
        if focus {
            let u = self.u;
            g.stroke_rect(x - 3.0 * u, y - 3.0 * u, w + 6.0 * u, h + 6.0 * u, 1.6 * u, self.accent, a * focus_k);
            g.glow(x + w / 2.0, y + h / 2.0, w * 0.9, self.accent, a * 0.10 * focus_k);
        }
    }

    fn btn_primary(&mut self, g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, label: &str, focus: bool, act: A, arg: usize, a: f32) {
        let u = self.u;
        let s = h * 0.32;
        g.para(x, y, w, h, s, self.accent, a);
        if focus { g.para_stroke(x - 3.0 * u, y - 3.0 * u, w + 6.0 * u, h + 6.0 * u, s, 1.4 * u, TEXT, a); }
        let tw13 = g.text_w(F_BOLD, 13.0 * u, label, 0.0);
        // rótulo longo em botão estreito: a letra diminui em vez de vazar
        let fs = (13.0 * u).min(13.0 * u * (w - 44.0 * u) / tw13.max(1.0)).max(9.0 * u);
        let tw = tw13 * fs / (13.0 * u);
        let ix = x + (w - tw - 16.0 * u) / 2.0;
        Self::play_icon(g, ix, y + h / 2.0 - 5.0 * u, 10.0 * u, BG, a);
        g.text_fit(F_BOLD, fs, ix + 16.0 * u, y + h / 2.0 + fs * 0.354, w - 32.0 * u, BG, a, label, 0.0);
        g.debug_box(x, y, w, h, label, 1);
        self.hit(x, y, w, h, act, arg);
    }

    fn btn_outline(&mut self, g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, label: &str, focus: bool, act: A, arg: usize, a: f32) {
        let u = self.u;
        g.rect(x, y, w, h, BG, a * 0.55);
        g.stroke_rect(x, y, w, h, u, if focus { self.accent } else { LINE }, a);
        if focus { g.stroke_rect(x + u, y + u, w - 2.0 * u, h - 2.0 * u, 0.8 * u, self.accent, a * 0.6); }
        let tw = g.text_w(F_BOLD, 12.5 * u, label, 0.0);
        g.text(F_BOLD, 12.5 * u, x + (w - tw) / 2.0, y + h / 2.0 + 4.4 * u, TEXT, a, label, 0.0);
        g.debug_box(x, y, w, h, label, 1);
        self.hit(x, y, w, h, act, arg);
    }

    fn mono_label(&self, g: &mut Gfx, x: f32, y: f32, s: &str, col: u32, a: f32) { g.text(F_MONO, 9.5 * self.u, x, y, col, a, s, 2.2 * self.u); }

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

    // ---------- barra do topo ----------
    fn draw_topbar(&mut self, g: &mut Gfx) {
        let (u, w, tb) = (self.u, self.w, self.tb);
        g.rect(0.0, 0.0, w, tb, BG, 0.92);
        g.rect(0.0, tb - 1.0, w, 1.0, LINE, 1.0);
        let mut x = self.padl;
        self.logo(g, x, tb / 2.0 - 9.0 * u, 18.0 * u, self.accent, 1.0);
        x += 26.0 * u;
        let w1 = g.text(F_TITLE, 19.0 * u, x, tb / 2.0 + 7.5 * u, TEXT, 1.0, "SING", 0.4 * u);
        g.text(F_TITLE, 19.0 * u, x + w1 + 5.0 * u, tb / 2.0 + 7.5 * u, self.accent, 1.0, "ARCADE", 0.4 * u);
        let tx0 = x + 120.0 * u;
        let avail = w - self.padr - 138.0 * u - tx0;
        let n = self.tabs_sys.len();
        let mut pos = Vec::with_capacity(n + 1);
        let mut wid = Vec::with_capacity(n + 1);
        let mut cx = 0.0;
        for i in 0..=n {
            let tw = if i == 0 { g.text_w(F_TEXT, 12.5 * u, "Todas", 0.0) + 26.0 * u } else {
                let s = self.tabs_sys[i - 1];
                g.text_w(F_TEXT, 12.5 * u, SYSTEMS[s].name, 0.0) + g.text_w(F_MONO, 9.0 * u, &self.count_by_sys[s].to_string(), 0.0) + 44.0 * u
            };
            pos.push(cx);
            wid.push(tw);
            cx += tw + 4.0 * u;
        }
        let tab = self.tab.min(n);
        let mut want = self.tabs_scroll;
        if pos[tab] - want < 0.0 { want = pos[tab]; }
        if pos[tab] + wid[tab] - want > avail { want = pos[tab] + wid[tab] - avail; }
        if self.tc.down && self.tc_target == Tg::Tabs { want = self.tabs_scroll; }
        let maxs = (cx - avail).max(0.0);
        want = want.clamp(0.0, maxs);
        let dt = self.dt as f32;
        self.tabs_scroll = approach(self.tabs_scroll, want, dt, 14.0);
        if (self.tabs_scroll - want).abs() > 0.5 { self.wake(0.05); }
        let hx = tx0 + pos[tab] - self.tabs_scroll;
        let hw = wid[tab];
        if self.tab_hl_w <= 0.0 { self.tab_hl_x = hx; self.tab_hl_w = hw; }
        self.tab_hl_x = approach(self.tab_hl_x, hx, dt, 18.0);
        self.tab_hl_w = approach(self.tab_hl_w, hw, dt, 18.0);
        if (self.tab_hl_x - hx).abs() > 0.5 || (self.tab_hl_w - hw).abs() > 0.5 { self.wake(0.05); }
        g.clip(tx0 - 4.0 * u, 0.0, avail + 8.0 * u, tb);
        let th = 28.0 * u;
        let ty = tb / 2.0 - th / 2.0;
        g.para(self.tab_hl_x, ty, self.tab_hl_w, th, 5.0 * u, self.accent, 1.0);
        for i in 0..=n {
            let bx = tx0 + pos[i] - self.tabs_scroll;
            if bx > tx0 + avail || bx + wid[i] < tx0 - 4.0 * u { continue; }
            let over = (bx + wid[i]).min(self.tab_hl_x + self.tab_hl_w) - bx.max(self.tab_hl_x);
            let on = over > wid[i] * 0.5;
            let tcol = if on { BG } else if i == tab { TEXT } else { SOFT };
            if i == 0 { g.text(F_TEXT, 12.5 * u, bx + 13.0 * u, tb / 2.0 + 4.5 * u, tcol, 1.0, "Todas", 0.0); }
            else {
                let s = self.tabs_sys[i - 1];
                Self::diamond(g, bx + 16.0 * u, tb / 2.0, 4.0 * u, if on { BG } else { SYSTEMS[s].accent }, 1.0);
                let nw = g.text(F_TEXT, 12.5 * u, bx + 26.0 * u, tb / 2.0 + 4.5 * u, tcol, 1.0, SYSTEMS[s].name, 0.0);
                g.text(F_MONO, 9.0 * u, bx + 32.0 * u + nw, tb / 2.0 + 4.0 * u, if on { BG } else { MUTED }, 1.0, &self.count_by_sys[s].to_string(), 0.0);
            }
            self.hit(bx, ty, wid[i], th, A::Tab, i);
        }
        g.noclip();
        if self.tabs_scroll > 1.0 { g.rect_hgrad(tx0 - 4.0 * u, 0.0, 24.0 * u, tb - 1.0, BG, 1.0, BG, 0.0); }
        if self.tabs_scroll < maxs - 1.0 { g.rect_hgrad(tx0 + avail - 20.0 * u, 0.0, 24.0 * u, tb - 1.0, BG, 0.0, BG, 1.0); }
        self.hit(tx0, 0.0, avail, tb, A::Drag, 0);
        // engrenagem
        let gs = 32.0 * u;
        let (gx, gy) = (w - self.padr - gs, tb / 2.0 - gs / 2.0);
        let gon = self.screen == Sc::Settings;
        g.rect(gx, gy, gs, gs, if gon { self.accent } else { BG }, 1.0);
        g.stroke_rect(gx, gy, gs, gs, u, if gon { self.accent } else { LINE }, 1.0);
        Self::gear(g, gx + gs / 2.0, gy + gs / 2.0, 8.0 * u, if gon { BG } else { TEXT }, 1.0);
        self.hit(gx - 6.0 * u, 0.0, gs + 12.0 * u, tb, A::Gear, 0);
        // troféu: conquistas
        let tx = gx - gs - 10.0 * u;
        let ton = self.screen == Sc::Achievements;
        g.rect(tx, gy, gs, gs, if ton { self.accent } else { BG }, 1.0);
        g.stroke_rect(tx, gy, gs, gs, u, if ton { self.accent } else { LINE }, 1.0);
        Self::trophy(g, tx + gs / 2.0, gy + gs / 2.0 - u, 8.0 * u, if ton { BG } else { TEXT }, 1.0);
        if !self.ach_banners.is_empty() || self.ach_queue > 0 { g.circle(tx + gs - 4.0 * u, gy + 4.0 * u, 3.0 * u, if self.ach_queue > 0 { YELLOW } else { self.accent }, 1.0); }
        self.hit(tx - 4.0 * u, 0.0, gs + 8.0 * u, tb, A::Trophy, 0);
        // avatar do perfil: volta para "quem vai jogar?"
        let asz = 26.0 * u;
        let ax = tx - 10.0 * u - asz;
        let pr = self.cur_profile().clone();
        Self::avatar(g, ax, tb / 2.0 - asz / 2.0, asz, &pr, 1.0);
        self.hit(ax - 6.0 * u, 0.0, asz + 10.0 * u, tb, A::Avatar, 0);
    }

    // ---------- INÍCIO ----------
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

    fn section_title(&self, g: &mut Gfx, y: f32, title: &str, hint: Option<&str>, a: f32) {
        let u = self.u;
        g.text(F_TITLE, 22.0 * u, self.padl, y, TEXT, a, title, 0.3 * u);
        if let Some(h) = hint {
            let w = g.text_w(F_MONO, 9.0 * u, h, 2.0 * u);
            g.text(F_MONO, 9.0 * u, self.w - self.padr - w, y - 3.0 * u, MUTED, a, h, 2.0 * u);
        }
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

    fn draw_home(&mut self, g: &mut Gfx) {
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

    // ---------- PAINEL ----------
    fn panel_geom(&self) -> (f32, f32, f32) {
        let ch = 142.0 * self.u;
        let cw = ch * 0.71;
        (ch, cw, cw * 0.86 + 14.0 * self.u)
    }

    fn draw_panel(&mut self, g: &mut Gfx) {
        let Some(s) = self.cur_sys() else { return };
        let u = self.u;
        let (w, h, tb) = (self.w, self.h, self.tb);
        let sd = &SYSTEMS[s];
        let a = ease_out((self.t - self.screen_t) / 0.45) as f32;
        let n_sys = self.order_sys.len();
        let gi = self.order_sys.get(self.panel_sel).copied();
        let gm = gi.and_then(|i| self.games.get(i).cloned());
        if let Some(gm) = &gm {
            let mut bg = self.covers.get(&cover_path(&self.data, gm, true), 320, 240, self.t);
            if bg.is_none() { bg = self.covers.get(&cover_path(&self.data, gm, false), 240, 336, self.t); }
            let k = ease_out((self.t - self.panel_sel_t) / 0.7) as f32;
            let zoom = 1.06 - 0.06 * k;
            let (bx, bw) = (w * 0.3, w * 0.7);
            if let Some((t, fade)) = bg {
                g.image_fill(&t, bx - bw * (zoom - 1.0) / 2.0, tb - (h - tb) * (zoom - 1.0) / 2.0, bw * zoom, (h - tb) * zoom, 0.5 * fade * k * a);
            } else {
                g.circle(w * 0.72, h * 0.5, h * 0.36, mix_rgb(sd.accent, GREEN, 0.5), 0.35 * a * k);
                for i in 0..12 { g.rect(bx, h * 0.55 + i as f32 * 14.0 * u, bw, 3.0 * u + i as f32 * 0.3 * u, BG, 0.6 * a); }
            }
            g.glow(w * 0.7, h * 0.45, w * 0.5, sd.accent, 0.13 * a);
            g.rect_hgrad(bx, tb, bw * 0.6, h - tb, BG, 1.0, BG, 0.0);
            g.rect_vgrad(0.0, h * 0.55, w, h * 0.45, BG, 0.0, BG, 0.92);
            if k < 1.0 { self.wake(0.05); }
        }
        let x = self.padl;
        let y = tb + 64.0 * u;
        let up = upper(sd.name);
        let rise = (1.0 - a) * 14.0 * u;
        let meta = format!("{n_sys} {}  ·  {}  ·  {}", if n_sys == 1 { "JOGO" } else { "JOGOS" }, upper(sd.maker), sd.year);
        let room = w - self.padr - 112.0 * u - 16.0 * u - x - 18.0 * u - g.text_w(F_MONO, 9.5 * u, &meta, 2.2 * u);
        let mut ns = 56.0 * u;
        while ns > 30.0 * u && g.text_w(F_TITLE, ns, &up, 0.0) > room { ns -= 2.0 * u; }
        let nw = g.text(F_TITLE, ns, x, y + rise, TEXT, a, &up, 0.0);
        g.text(F_MONO, 9.5 * u, x + nw + 18.0 * u, y - 4.0 * u, SOFT, a, &meta, 2.2 * u);
        let pf = self.pad_mode && self.panel_btn == 2;
        self.btn_outline(g, w - self.padr - 112.0 * u, tb + 22.0 * u, 112.0 * u, 34.0 * u, "Ver mais  →", pf, A::Catalog, 0, a);
        let lab = format!("RECENTES PRIMEIRO, DEPOIS ORDEM DE CHEGADA  ·  {} DE {n_sys}", if n_sys > 0 { self.panel_sel + 1 } else { 0 });
        Self::diamond(g, x + 3.5 * u, y + 19.0 * u, 3.5 * u, sd.accent, a);
        self.mono_label(g, x + 14.0 * u, y + 22.5 * u, &lab, SOFT, a);
        // fileira: o focado maior, os outros menores e mais apagados
        let ry = y + 34.0 * u;
        let (ch, cw, step) = self.panel_geom();
        let want = self.panel_sel as f32 * step;
        if !(self.tc.down && self.tc_target == Tg::Panel) {
            self.panel_x = approach(self.panel_x, want, self.dt as f32, 13.0);
            if (self.panel_x - want).abs() > 0.5 { self.wake(0.05); }
        }
        self.hit(0.0, ry, w, ch, A::Drag, 2);
        let pos = x - self.panel_x;
        for i in 0..n_sys {
            let fi = i as f32;
            let d = (fi * step - self.panel_x).abs() / step;
            let sc = if d < 1.0 { 1.0 - 0.14 * d } else { 0.86 };
            let (cwi, chi) = (cw * sc, ch * sc);
            let mut px = pos + fi * step + if i > 0 { (cw - cw * 0.86) * ((fi * step - self.panel_x) / step + 1.0).min(1.0) } else { 0.0 };
            if fi * step < self.panel_x { px = pos + fi * step; }
            if px > w + 10.0 || px + cwi < -10.0 { continue; }
            let ia = a * if d < 1.0 { 1.0 - 0.35 * d } else { 0.65 };
            let gi2 = self.order_sys[i];
            self.draw_cover(g, gi2, px, ry + (ch - chi), cwi, chi, ia, i == self.panel_sel, (1.0 - d).max(0.0));
            self.hit(px, ry + (ch - chi), cwi, chi, A::PanelGame, i);
        }
        let (Some(gm), Some(gi)) = (gm, gi) else { return };
        let k = ease_out((self.t - self.panel_sel_t) / 0.4) as f32;
        let ty = ry + ch + 46.0 * u;
        let tup = upper(&gm.title);
        let right_col = w - self.padr - 270.0 * u;
        let mut fs = 38.0 * u;
        while fs > 22.0 * u && g.text_w(F_TITLE, fs, &tup, 0.0) > right_col - x { fs -= 2.0 * u; }
        g.text_fit(F_TITLE, fs, x, ty + (1.0 - k) * 10.0 * u, right_col - x, TEXT, a * k, &tup, 0.0);
        let cdef = self.lib.core_for(s);
        let cp = self.core_installed(cdef.plat_id());
        let v = [fmt_duration(gm.seconds), fmt_date(gm.added), gm.sessions.to_string(), cdef.label.to_string()];
        let lb = ["TEMPO JOGADO", "CHEGOU EM", "SESSÕES", "RODA COM"];
        let mut sx = x;
        let sy = ty + 26.0 * u;
        for i in 0..4 {
            self.mono_label(g, sx, sy, lb[i], MUTED, a * k);
            let mut tw = g.text(F_TEXT, 14.0 * u, sx, sy + 20.0 * u, TEXT, a * k, &v[i], 0.0);
            if i == 3 {
                let b = match &cp { Some(p) if self.core_embedded(p) => "EMBUTIDO", Some(_) => "INSTALADO", None => "BAIXA AO JOGAR" };
                let bc = if cp.is_some() { GREEN } else { YELLOW };
                let bw = g.text_w(F_MONO, 7.5 * u, b, u) + 12.0 * u;
                g.stroke_rect(sx + tw + 8.0 * u, sy + 7.0 * u, bw, 15.0 * u, 0.8 * u, bc, a * k);
                g.text(F_MONO, 7.5 * u, sx + tw + 14.0 * u, sy + 18.0 * u, bc, a * k, b, u);
                tw += bw + 8.0 * u;
            }
            sx += tw.max(g.text_w(F_MONO, 9.5 * u, lb[i], 2.2 * u)) + 30.0 * u;
            if sx > right_col - 40.0 * u { break; }
        }
        if let Some(b) = sd.bios { g.text_fit(F_TEXT, 10.5 * u, x, sy + 40.0 * u, right_col - x, YELLOW, a * k, b, 0.0); }
        let pf = self.pad_mode && self.panel_btn == 1;
        self.btn_primary(g, right_col + 20.0 * u, ty - 26.0 * u, 118.0 * u, 40.0 * u, "Jogar", pf, A::Play, gi, a);
        self.btn_outline(g, right_col + 148.0 * u, ty - 26.0 * u, 122.0 * u, 40.0 * u, "Catálogo", false, A::Catalog, 0, a);
    }

    // ---------- CATÁLOGO ----------
    fn draw_catalog(&mut self, g: &mut Gfx) {
        let Some(s) = self.cur_sys() else { return };
        let u = self.u;
        let (w, h, tb) = (self.w, self.h, self.tb);
        let sd = &SYSTEMS[s];
        let a = ease_out((self.t - self.screen_t) / 0.4) as f32;
        let x = self.padl;
        let y0 = tb + 50.0 * u;
        let gap = 16.0 * u;
        self.cat_cols = (((w - self.padl - self.padr + gap) / (92.0 * u + gap)) as usize).max(2);
        let cols = self.cat_cols;
        let cw = (w - self.padl - self.padr - (cols - 1) as f32 * gap) / cols as f32;
        let ch = cw * 1.4;
        let rowh = ch + 38.0 * u;
        let n_cat = self.order_cat.len();
        let rows = n_cat.div_ceil(cols);
        let view = h - y0 - 8.0 * u;
        let maxs = (rows as f32 * rowh + 20.0 * u - view).max(0.0);
        let dt = self.dt as f32;
        if self.pad_mode {
            let r = (self.cat_sel / cols) as f32;
            let mut want = self.cat_scroll;
            if r * rowh < want { want = r * rowh; }
            if r * rowh + rowh > want + view { want = r * rowh + rowh - view; }
            self.cat_scroll = approach(self.cat_scroll, want, dt, 14.0);
            if (self.cat_scroll - want).abs() > 0.5 { self.wake(0.05); }
        } else if !(self.tc.down && self.tc_target == Tg::Cat) && self.cat_vel.abs() > 1.0 {
            self.cat_scroll += self.cat_vel * dt;
            self.cat_vel *= (-dt * 4.0).exp();
            self.wake(0.05);
        }
        if self.cat_scroll < 0.0 { self.cat_scroll = approach(self.cat_scroll, 0.0, dt, 16.0); self.cat_vel = 0.0; self.wake(0.05); }
        if self.cat_scroll > maxs { self.cat_scroll = approach(self.cat_scroll, maxs, dt, 16.0); self.cat_vel = 0.0; self.wake(0.05); }
        g.glow(w * 0.8, tb, w * 0.5, sd.accent, 0.10 * a);
        g.clip(0.0, y0 - 6.0 * u, w, h - y0 + 6.0 * u);
        self.hit(0.0, y0, w, h - y0, A::Drag, 3);
        for i in 0..n_cat {
            let (r, c) = (i / cols, i % cols);
            let gx = x + c as f32 * (cw + gap);
            let gy = y0 + 8.0 * u + r as f32 * rowh - self.cat_scroll;
            if gy > h || gy + rowh < y0 - 10.0 { continue; }
            let ia = a * ease_out((self.t - self.screen_t - 0.02 * (i % 12) as f64) / 0.35) as f32;
            let gi = self.order_cat[i];
            let f = self.pad_mode && i == self.cat_sel;
            self.draw_cover(g, gi, gx, gy, cw, ch, ia, f, 1.0);
            let Some(gm) = self.games.get(gi) else { continue };
            g.text_fit(F_TEXT, 11.0 * u, gx, gy + ch + 15.0 * u, cw, TEXT, ia, &gm.title, 0.0);
            let sub = if self.cat_mode == 2 { fmt_duration(gm.seconds) } else if !gm.region.is_empty() { gm.region.clone() } else { sd.name.into() };
            g.text_fit(F_MONO, 8.0 * u, gx, gy + ch + 27.0 * u, cw, MUTED, ia, &sub, u);
            self.hit(gx, gy, cw, ch + 30.0 * u, A::CatGame, i);
        }
        g.noclip();
        g.rect_vgrad(0.0, tb, w, 56.0 * u, BG, 1.0, BG, 0.0);
        let tw = g.text(F_TITLE, 30.0 * u, x, tb + 40.0 * u, TEXT, a, &upper(sd.name), 0.0);
        g.text(F_MONO, 9.5 * u, x + tw + 12.0 * u, tb + 36.0 * u, SOFT, a, "·  CATÁLOGO", 2.2 * u);
        let modes = ["Recentes", "A–Z", "Mais jogados"];
        let mut bx = w - self.padr;
        for i in (0..3).rev() {
            let bw = g.text_w(F_TEXT, 11.5 * u, modes[i], 0.0) + 24.0 * u;
            bx -= bw;
            let on = self.cat_mode == i as i32;
            if on { g.para(bx, tb + 18.0 * u, bw, 26.0 * u, 4.0 * u, self.accent, a); }
            else { g.stroke_rect(bx, tb + 18.0 * u, bw, 26.0 * u, 0.8 * u, LINE, a); }
            g.text(F_TEXT, 11.5 * u, bx + 12.0 * u, tb + 35.5 * u, if on { BG } else { SOFT }, a, modes[i], 0.0);
            self.hit(bx, tb + 12.0 * u, bw, 38.0 * u, A::CatMode, i);
            bx -= 6.0 * u;
        }
        self.btn_outline(g, bx - 96.0 * u, tb + 18.0 * u, 90.0 * u, 26.0 * u, "←  Painel", false, A::BackPanel, 0, a);
    }

    // ---------- CONFIGURAÇÕES ----------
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

    fn srow(&mut self, kind: RowKind, id: usize, label: &str, value: &str, help: &str) {
        self.srows.push(SRow { kind, id, label: label.into(), value: value.into(), help: help.into() });
    }

    fn build_settings(&mut self, p: &Plat) {
        self.srows.clear();
        let set = self.lib.settings();
        let onoff = |b: bool| if b { "LIGADO" } else { "DESLIGADO" };
        match self.set_cat {
            0 => {
                self.srow(RowKind::Action, 1, "Pasta de ROMs", &set.rom_dir, "Um console por pasta: snes, nes, gba, gb, gbc, md, ps1, n64, psp, nds, dc, arcade…");
                let v = format!("{} jogos", self.order_all.len());
                self.srow(RowKind::Action, 2, if self.scanning { "Procurando jogos…" } else { "Procurar jogos agora" }, &v, "Lê a pasta de novo. Também acontece sozinho toda vez que a central abre.");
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
            1 => {
                let dl_id = self.net.st.core_id.lock().unwrap().clone();
                let dl_on = self.net.st.core_state.load(Ordering::Acquire) == 1;
                let missing = self.missing_cores().len();
                let v = if dl_on && self.net.st.busy.load(Ordering::Acquire) { self.net.st.status.lock().unwrap().clone() } else if missing == 0 { "todos instalados".into() } else { format!("faltam {missing}") };
                self.srow(RowKind::Action, 5, "Baixar todos os núcleos", &v, "Baixa de uma vez os emuladores que não vieram no app (precisa de internet; alguns são grandes).");
                for s in 0..SYSTEMS.len() {
                    let cdef = self.lib.core_for(s);
                    let id = cdef.plat_id();
                    if id == PORT_CORE { self.portmaster_row(s); continue; }
                    let nopt = SYSTEMS[s].cores.len();
                    let cp = self.core_installed(id);
                    let st = if dl_on && dl_id == id { "baixando…" } else if let Some(p) = &cp { if self.core_embedded(p) { "embutido" } else { "instalado" } } else if self.touch_ui { "toque para baixar" } else { "clique para baixar" };
                    let v = format!("{} · {st}", cdef.label);
                    let help = match self.rating(SYSTEMS[s].weight) { 2 => "Pesado para este aparelho: pode engasgar.", 1 => "Roda com ajustes automáticos para este aparelho.", _ => "" };
                    self.srow(if nopt > 1 { RowKind::Choice } else { RowKind::Action }, 100 + s, SYSTEMS[s].name, &v, help);
                }
            }
            2 => {
                if self.touch_ui {
                    self.srow(RowKind::Choice, 20, "Opacidade dos botões na tela", &format!("{}%", set.touch_opacity), "Os botões somem sozinhos quando um controle é usado.");
                    self.srow(RowKind::Choice, 21, "Tamanho dos botões na tela", &format!("{}%", set.touch_size), "Também dá para mudar no meio do jogo: menu de pausa → Tamanho dos botões.");
                    self.srow(RowKind::Toggle, 22, "Vibrar ao tocar", onoff(set.vibrate), "");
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
            3 => {
                self.srow(RowKind::Toggle, 30, "Salvamento automático", onoff(set.autosave), "Salva o jogo a cada 5 minutos e ao sair. Ao reabrir, pergunta se continua dele ou abre normalmente. Dá para desligar jogo por jogo no menu de pausa.");
                self.srow(RowKind::Toggle, 31, "Imagem suave", onoff(set.smooth), "Desligado: pixels nítidos (recomendado para 2D).");
                self.srow(RowKind::Toggle, 32, "Mostrar quadros por segundo", onoff(set.show_fps), "");
            }
            4 => {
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
            5 => {
                self.srow(RowKind::Action, 60, "Sincronizar com outro aparelho", "abrir", "Os dois aparelhos na mesma rede, com esta tela aberta nos dois.");
                self.srow(RowKind::Info, 0, "Clonar como meu", "tudo", "Jogos, capas, perfis, saves, conquistas, conta RetroAchievements, configurações, BIOS e redes Wi-Fi.");
                self.srow(RowKind::Info, 0, "Só jogos", "todos, uma plataforma ou escolhidos", "Para o aparelho de outra pessoa: contas e senhas nunca vão.");
                self.srow(RowKind::Info, 0, "Segurança", "cifrado de ponta a ponta", "Os dois mostram o mesmo código de 6 dígitos para você conferir. Depois, tudo vai cifrado (X25519 + ChaCha20-Poly1305).");
                self.srow(RowKind::Info, 0, "Se a conexão cair", "nada se perde", "Cada arquivo só troca o antigo quando chega inteiro e conferido (SHA-256). Na próxima vez, continua de onde parou.");
                self.srow(RowKind::Info, 0, "Leveza", "só com a tela aberta", "Fora da tela de sincronização, nada fica ligado nem escutando a rede.");
            }
            _ => {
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
        }
        if self.set_sel >= self.srows.len() { self.set_sel = self.srows.len().saturating_sub(1); }
    }

    fn settings_change(&mut self, p: &mut Plat, id: usize, dir: i32) {
        if (100..100 + SYSTEMS.len()).contains(&id) {
            let s = id - 100;
            let cores = SYSTEMS[s].cores;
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
                30 => s.autosave = !s.autosave,
                31 => s.smooth = !s.smooth,
                32 => s.show_fps = !s.show_fps,
                54 => s.auto_update = !s.auto_update,
                _ => changed = false,
            }
        }
        if changed { self.lib.save_settings(); return; }
        match id {
            1 => p.pick_folder(),
            2 => { self.lib.scan_async(); self.show_toast("Procurando jogos…", 2.0); }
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

    fn draw_settings(&mut self, g: &mut Gfx, p: &Plat) {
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

    // ---------- ACESSO (Android, primeira vez) ----------
    fn draw_access(&mut self, g: &mut Gfx) {
        let u = self.u;
        let a = ease_out((self.t - self.screen_t) / 0.5) as f32;
        let (x, y) = (self.padl, self.tb + 70.0 * u);
        let rise = (1.0 - a) * 14.0 * u;
        self.mono_label(g, x, y - 20.0 * u, "PRIMEIRO PASSO", self.accent, a);
        g.text(F_TITLE, 56.0 * u, x, y + 40.0 * u + rise, TEXT, a, "PRECISO VER", 0.0);
        g.text(F_TITLE, 56.0 * u, x, y + 98.0 * u + rise, TEXT, a, "SEUS JOGOS", 0.0);
        g.text_outline(F_TITLE, 150.0 * u, self.w * 0.55, y + 120.0 * u, 1.2 * u, LINE, a, "ROMS", 0.0);
        g.text_wrap(F_TEXT, 13.0 * u, x, y + 132.0 * u, 18.0 * u, self.w * 0.52, SOFT, a,
            "O Android pede a permissão “Acesso a todos os arquivos” para ler a pasta de ROMs e guardar saves em SingArcade. A central não lê mais nada além disso.", 4);
        let by = y + 132.0 * u + g.text_wrap_h() + 22.0 * u;
        let pm = self.pad_mode;
        self.btn_primary(g, x, by, 150.0 * u, 40.0 * u, "Dar acesso", pm, A::Access, 0, a);
    }

    // ---------- diálogo e aviso ----------
    fn open_update_offer(&mut self) {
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

    fn draw_dialog(&mut self, g: &mut Gfx) {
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
        g.text_fit(F_BOLD, 17.0 * u, x + 30.0 * u, y + 58.0 * u, w - 60.0 * u, TEXT, a, &format!("Baixando o núcleo {}", self.dlg_msg), 0.0);
        let msg = if self.touch_ui { "Depois disso, ele fica no celular e o jogo abre direto." } else { "Depois disso, ele fica no computador e o jogo abre direto." };
        g.text_fit(F_TEXT, 11.5 * u, x + 30.0 * u, y + 78.0 * u, w - 60.0 * u, SOFT, a, msg, 0.0);
        let cs = self.net.st.core_state.load(Ordering::Acquire);
        let pr = match cs { 1 => self.net.st.progress.load(Ordering::Acquire) as f32 / 10000.0, 2 => 1.0, _ => 0.0 };
        g.rect(x + 30.0 * u, y + 98.0 * u, w - 80.0 * u, 4.0 * u, LINE, a);
        g.rect(x + 30.0 * u, y + 98.0 * u, (w - 80.0 * u) * pr, 4.0 * u, self.accent, a);
        if cs == 3 { g.text(F_TEXT, 11.5 * u, x + 30.0 * u, y + 124.0 * u, RED, a, "Não deu para baixar. Confira a internet e tente de novo.", 0.0); }
        self.btn_outline(g, x + w - 130.0 * u, y + h - 44.0 * u, 100.0 * u, 30.0 * u, if cs == 3 { "Fechar" } else { "Cancelar" }, false, A::DlgCancel, 0, a);
        self.wake(0.2);
    }

    fn draw_toast(&mut self, g: &mut Gfx) {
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

    // ---------- navegação ----------
    fn go(&mut self, sc: Sc) {
        if sc == self.screen { return; }
        if sc != Sc::Sync { self.sync = None; }
        self.screen = sc;
        self.screen_t = self.t;
        self.hits.clear();
        if sc == Sc::Catalog { self.cat_scroll = 0.0; self.cat_vel = 0.0; }
        if sc == Sc::Settings { self.set_sel = 0; self.set_scroll = 0.0; }
        if let Some(g) = self.gfx.as_mut() { self.covers.trim(g, 24); }
        self.wake(0.7);
    }

    fn select_tab(&mut self, t: i32) {
        let t = t.clamp(0, self.tabs_sys.len() as i32) as usize;
        self.tab = t;
        self.panel_sel = 0;
        self.panel_x = 0.0;
        self.panel_sel_t = self.t;
        self.panel_btn = 0;
        self.cat_sel = 0;
        self.rebuild_lists();
        self.set_accent(Self::sys_accent(self.cur_sys()));
        self.go(if t == 0 { Sc::Home } else { Sc::Panel });
        if t > 0 { self.screen_t = self.t; }
        self.wake(0.7);
    }

    fn open_platform(&mut self, sys: usize) {
        if let Some(i) = self.tabs_sys.iter().position(|&s| s == sys) { self.select_tab(i as i32 + 1); }
    }

    fn hero_go(&mut self, i: i32) {
        if self.recs.is_empty() { return; }
        let n = self.recs.len() as i32;
        self.hero_i = ((i % n + n) % n) as usize;
        self.hero_t = self.t;
        self.hero_switch_at = self.t + 8.0;
        let s = self.games.get(self.recs[self.hero_i].0).map(|g| g.sys);
        self.set_accent(Self::sys_accent(s));
        self.wake(0.7);
    }

    fn back(&mut self) {
        if self.dlg_all > 0 { self.dlg_all = 0; self.wake(0.3); return; }
        if self.dlg_core { self.dlg_core = false; self.net.cancel(); return; }
        match self.screen {
            Sc::Catalog => self.go(Sc::Panel),
            Sc::Sync => self.sync_back(),
            Sc::Achievements => { let f = self.ach_from; self.go(f); }
            Sc::Profiles => {
                if self.prof_edit.is_some() { self.prof_edit = None; self.wake(0.3); }
                else if self.prof_manage { self.prof_manage = false; self.screen_t = self.t; self.wake(0.5); }
                else { self.prof_sel = self.prof; self.profile_go(); }
            }
            Sc::Settings => { self.go(if self.tab > 0 { Sc::Panel } else { Sc::Home }); self.set_accent(Self::sys_accent(self.cur_sys())); }
            Sc::Panel => self.select_tab(0),
            Sc::Home if self.home_scroll > 10.0 * self.u => { self.home_scroll = 0.0; self.wake(0.5); }
            _ => self.running = false,
        }
    }

    fn do_action(&mut self, p: &mut Plat, act: A, arg: usize) {
        match act {
            A::Tab => self.select_tab(arg as i32),
            A::Gear => if self.screen == Sc::Settings { self.back() } else { self.go(Sc::Settings) },
            A::Trophy => if self.screen == Sc::Achievements { self.back() } else { self.open_achievements() },
            A::AchFilter => { self.ach_filter = arg; self.ach_sel = 0; self.ach_scroll = 0.0; self.screen_t = self.t; self.wake(0.5); }
            A::AchLogin => p.ask_login(),
            A::Avatar | A::ProfPick | A::ProfNew | A::ProfGo | A::ProfManage | A::ProfRename | A::ProfDelete | A::ProfEditClose => self.profile_action(p, act, arg),
            A::HeroPlay | A::Play => self.launch(p, arg),
            A::HeroPanel | A::Platform => self.open_platform(arg),
            A::HeroDot => self.hero_go(arg as i32),
            A::Game => {
                let Some(sys) = self.games.get(arg).map(|g| g.sys) else { return };
                self.open_platform(sys);
                if let Some(i) = self.order_sys.iter().position(|&x| x == arg) { self.panel_sel = i; }
                self.panel_sel_t = self.t;
            }
            A::PanelGame => {
                if arg == self.panel_sel { if let Some(&gi) = self.order_sys.get(arg) { self.launch(p, gi); } }
                else { self.panel_sel = arg; self.panel_sel_t = self.t; self.wake(0.7); }
            }
            A::Catalog => self.go(Sc::Catalog),
            A::BackPanel => self.go(Sc::Panel),
            A::CatMode => { self.cat_mode = arg as i32; self.rebuild_lists(); self.screen_t = self.t; self.cat_scroll = 0.0; self.wake(0.6); }
            A::CatGame => {
                if let Some(&gi) = self.order_cat.get(arg) {
                    if let Some(i) = self.order_sys.iter().position(|&x| x == gi) { self.panel_sel = i; self.panel_sel_t = self.t; }
                    self.launch(p, gi);
                }
            }
            A::SetCat => { self.set_cat = arg; self.set_sel = 0; self.set_scroll = 0.0; self.screen_t = self.t; self.wake(0.5); }
            A::SetRow | A::SetLeft | A::SetRight => {
                self.set_sel = arg;
                self.build_settings(p);
                if let Some(id) = self.srows.get(arg).map(|r| r.id) {
                    self.settings_change(p, id, match act { A::SetLeft => -1, A::SetRight => 1, _ => 0 });
                }
                self.wake(0.3);
            }
            A::Access => p.request_storage_access(),
            A::Pick => p.pick_folder(),
            A::Rescan => { self.lib.scan_async(); self.show_toast("Procurando jogos…", 2.0); }
            A::DlgCancel => { if self.dlg_all > 0 { self.dlg_all = 0; } self.dlg_core = false; self.net.cancel(); self.wake(0.3); }
            A::AllGo => {
                let mut m = self.missing_cores();
                if let Some(k) = std::env::var("SING_TESTE_MAX").ok().and_then(|v| v.parse().ok()) { m.truncate(k); }
                if !m.is_empty() { self.net.core_all(m); }
                self.dlg_all = 2; self.dlg_all_sel = 0; self.dlg_t = self.t; self.wake(0.5);
            }
            A::AllLater => { self.dlg_all = 0; self.wake(0.3); }
            A::UpdGo => {
                self.dlg_all = 0;
                self.upd_forced = true;
                self.net.update_install();
                self.show_toast("Baixando a atualização… (progresso em Configurações → Sobre)", 3.0);
            }
            A::SyncRow | A::SyncLeft | A::SyncRight | A::SyncBtn => self.sync_action(p, act, arg),
            A::Drag | A::HeroDrag => {}
        }
    }

    fn tap(&mut self, p: &mut Plat, x: f32, y: f32) {
        let inside = |h: &Hit| x >= h.x && y >= h.y && x < h.x + h.w && y < h.y + h.h;
        if self.dlg_core || self.dlg_all > 0 {
            if let Some(h) = self.hits.iter().rev().find(|h| matches!(h.act, A::DlgCancel | A::AllGo | A::AllLater | A::UpdGo) && inside(h)).copied() { self.do_action(p, h.act, 0); }
            else if self.dlg_all == 3 {
                // toque fora dos botões: rola o que mudou (volta ao começo no fim)
                let n = self.net.st.upd_offer.lock().unwrap().as_ref().map(|o| o.novidades.len()).unwrap_or(0);
                self.upd_scroll = if self.upd_scroll + 4 >= n { 0 } else { self.upd_scroll + 4 };
                self.wake(0.3);
            }
            return;
        }
        if self.prof_edit.is_some() {
            match self.hits.iter().rev().find(|h| matches!(h.act, A::ProfRename | A::ProfDelete | A::ProfEditClose) && inside(h)).copied() {
                Some(h) => self.do_action(p, h.act, h.arg),
                None => { self.prof_edit = None; self.wake(0.3); }
            }
            return;
        }
        let found = self.hits.iter().rev().find(|h| inside(h) && !matches!(h.act, A::Drag | A::HeroDrag)).copied();
        if let Some(h) = found {
            if self.touch_ui && self.lib.settings().vibrate { p.vibrate(10); }
            self.do_action(p, h.act, h.arg);
        }
    }

    // ---------- controle e teclado ----------
    fn pad_dir(&mut self, dx: i32, dy: i32) {
        self.pad_mode = true;
        self.wake(0.5);
        let u = self.u;
        match self.screen {
            Sc::Home => {
                if dy != 0 {
                    let mut z = self.zone as i32;
                    loop {
                        z += dy;
                        let empty = (z == Z_PLAT as i32 && self.plat_list.is_empty()) || (z == Z_RECENT as i32 && self.recent.is_empty()) || (z == Z_TOP as i32 && self.played.is_empty());
                        if !(z >= 0 && z < Z_COUNT as i32 && empty) { break; }
                    }
                    if z >= 0 && z < Z_COUNT as i32 { self.zone = z as usize; }
                    let target = match self.zone { Z_HERO => 0.0, Z_PLAT => 220.0 * u, Z_RECENT => 330.0 * u, _ => 520.0 * u };
                    self.home_scroll = target.min((self.home_content_h - (self.h - self.tb)).max(0.0));
                    if self.zone == Z_HERO { self.home_scroll = 0.0; }
                }
                if dx != 0 {
                    let z = self.zone;
                    let n = match z { Z_HERO => 2, Z_PLAT => self.plat_list.len(), Z_RECENT => self.recent.len(), _ => self.played.len() };
                    if z == Z_HERO && !self.recs.is_empty() && ((dx > 0 && self.zone_idx[Z_HERO] == 1) || (dx < 0 && self.zone_idx[Z_HERO] == 0)) {
                        self.hero_go(self.hero_i as i32 + dx);
                        return;
                    }
                    self.zone_idx[z] = (self.zone_idx[z] as i32 + dx).clamp(0, n.max(1) as i32 - 1) as usize;
                }
            }
            Sc::Panel => {
                if dy < 0 { self.panel_btn = if self.panel_btn == 1 { 0 } else { 2 }; }
                else if dy > 0 { self.panel_btn = if self.panel_btn == 2 { 0 } else { 1 }; }
                let n = self.order_sys.len();
                if dx != 0 && self.panel_btn == 0 && n > 0 {
                    self.panel_sel = (self.panel_sel as i32 + dx).clamp(0, n as i32 - 1) as usize;
                    self.panel_sel_t = self.t;
                }
            }
            Sc::Catalog => {
                let ns = self.cat_sel as i32 + dx + dy * self.cat_cols as i32;
                if ns >= 0 && (ns as usize) < self.order_cat.len() { self.cat_sel = ns as usize; }
            }
            Sc::Settings => {
                if dy != 0 && !self.srows.is_empty() { self.set_sel = (self.set_sel as i32 + dy).clamp(0, self.srows.len() as i32 - 1) as usize; }
                // ◀▶ trocam o valor: feito em pad_button, que tem a plataforma
            }
            Sc::Access | Sc::Sync => {}
            Sc::Profiles => self.profiles_dir(dx, dy),
            Sc::Achievements => {
                let n = self.ach_shown().len();
                if n > 0 {
                    let cols = self.ach_cols();
                    let ns = self.ach_sel as i32 + dx + dy * cols as i32;
                    if ns >= 0 && (ns as usize) < n { self.ach_sel = ns as usize; }
                }
            }
        }
    }

    fn pad_button(&mut self, p: &mut Plat, b: Btn) {
        self.pad_mode = true;
        self.wake(0.5);
        if self.dlg_all > 0 {
            let running = self.net.st.core_state.load(Ordering::Acquire) == 1;
            match b {
                Btn::Left => self.dlg_all_sel = 1,
                Btn::Right => self.dlg_all_sel = 0,
                Btn::Up if self.dlg_all == 3 => self.upd_scroll = self.upd_scroll.saturating_sub(1),
                Btn::Down if self.dlg_all == 3 => self.upd_scroll += 1,
                Btn::B => self.back(),
                Btn::A => {
                    let act = match (self.dlg_all, self.dlg_all_sel, running) {
                        (3, 0, _) => A::UpdGo, (3, _, _) => A::AllLater,
                        (1, 0, _) => A::AllGo, (1, _, _) => A::AllLater,
                        (_, 1, true) => A::DlgCancel, _ => A::AllLater,
                    };
                    self.do_action(p, act, 0);
                }
                _ => {}
            }
            return;
        }
        if self.dlg_core { if matches!(b, Btn::B | Btn::A) { self.back(); } return; }
        if self.screen == Sc::Sync && b != Btn::Select { self.sync_pad(p, b); return; }
        let nset = SET_CATS.len();
        match b {
            Btn::Up => self.pad_dir(0, -1),
            Btn::Down => self.pad_dir(0, 1),
            Btn::Left | Btn::Right => {
                let dx = if b == Btn::Left { -1 } else { 1 };
                if self.screen == Sc::Settings {
                    if let Some(r) = self.srows.get(self.set_sel) {
                        if matches!(r.kind, RowKind::Choice | RowKind::Toggle) { let id = r.id; self.settings_change(p, id, dx); }
                    }
                } else { self.pad_dir(dx, 0); }
            }
            Btn::B => self.back(),
            Btn::L1 if self.screen == Sc::Achievements => { let n = conquistas::ACH_FILTERS.len(); self.do_action(p, A::AchFilter, (self.ach_filter + n - 1) % n); }
            Btn::R1 if self.screen == Sc::Achievements => { let n = conquistas::ACH_FILTERS.len(); self.do_action(p, A::AchFilter, (self.ach_filter + 1) % n); }
            Btn::L1 => if self.screen == Sc::Settings { self.set_cat = (self.set_cat + nset - 1) % nset; self.set_sel = 0; self.screen_t = self.t; } else { self.select_tab(self.tab as i32 - 1) },
            Btn::R1 => if self.screen == Sc::Settings { self.set_cat = (self.set_cat + 1) % nset; self.set_sel = 0; self.screen_t = self.t; } else { self.select_tab(self.tab as i32 + 1) },
            Btn::Select => self.do_action(p, A::Gear, 0),
            Btn::Y => match self.screen {
                Sc::Profiles => if self.prof_edit.is_none() { self.do_action(p, A::ProfManage, 0) },
                Sc::Panel => self.go(Sc::Catalog),
                Sc::Catalog => { self.cat_mode = (self.cat_mode + 1) % 3; self.rebuild_lists(); self.screen_t = self.t; }
                _ => {}
            },
            Btn::A | Btn::Start => match self.screen {
                Sc::Access => p.request_storage_access(),
                Sc::Profiles => self.profiles_press(p),
                Sc::Achievements => if self.ach_user.is_none() { p.ask_login(); },
                Sc::Home => {
                    match self.zone {
                        Z_HERO => {
                            if self.recs.is_empty() { self.do_action(p, if self.zone_idx[Z_HERO] == 1 { A::Rescan } else { A::Pick }, 0); }
                            else if self.zone_idx[Z_HERO] == 0 || b == Btn::Start { let gi = self.recs[self.hero_i].0; self.launch(p, gi); }
                            else if let Some(s) = self.games.get(self.recs[self.hero_i].0).map(|g| g.sys) { self.open_platform(s); }
                        }
                        Z_PLAT => if let Some(&s) = self.plat_list.get(self.zone_idx[Z_PLAT]) { self.open_platform(s); },
                        Z_RECENT => if let Some(&gi) = self.recent.get(self.zone_idx[Z_RECENT]) { self.do_action(p, A::Game, gi); },
                        _ => if let Some(&gi) = self.played.get(self.zone_idx[Z_TOP]) { self.do_action(p, A::Game, gi); },
                    }
                }
                Sc::Panel => {
                    if self.panel_btn == 2 { self.go(Sc::Catalog); }
                    else if let Some(&gi) = self.order_sys.get(self.panel_sel) { self.launch(p, gi); }
                }
                Sc::Catalog => if !self.order_cat.is_empty() { self.do_action(p, A::CatGame, self.cat_sel); },
                Sc::Settings => if let Some(r) = self.srows.get(self.set_sel) { if r.kind != RowKind::Info { let id = r.id; self.settings_change(p, id, 0); } },
                Sc::Sync => {}
            },
            _ => {}
        }
    }

    // ---------- toque e mouse ----------
    fn touch_target(&self, x: f32, y: f32) -> Tg {
        if y < self.tb { return Tg::Tabs; }
        match self.screen {
            Sc::Home => {
                let inside = |h: &Hit| x >= h.x && y >= h.y && x < h.x + h.w && y < h.y + h.h;
                for h in self.hits.iter().rev() {
                    if !inside(h) { continue; }
                    match (h.act, h.arg) {
                        (A::Platform, _) | (A::Drag, 1) => return Tg::RowPlat,
                        (A::Drag, a) if a == 10 + Z_RECENT => return Tg::RowRecent,
                        (A::Drag, a) if a == 10 + Z_TOP => return Tg::RowPlayed,
                        (A::HeroDrag, _) => return Tg::Hero,
                        _ => {}
                    }
                }
                Tg::Page
            }
            Sc::Panel => Tg::Panel,
            Sc::Catalog => Tg::Cat,
            Sc::Settings => Tg::Set,
            Sc::Access | Sc::Profiles => Tg::None,
            Sc::Sync => Tg::Sync,
            Sc::Achievements => Tg::Ach,
        }
    }

    fn on_touch(&mut self, p: &mut Plat, e: &Ev) {
        let slop = 9.0 * p.density();
        match *e {
            Ev::TouchDown { id, x, y } => {
                if self.tc.down { return; }
                self.pad_mode = false;
                self.tc = Touch { down: true, moved: false, id, x0: x, y0: y, x, y, lx: x, ly: y, lt: self.t, vx: 0.0, vy: 0.0 };
                self.tc_target = self.touch_target(x, y);
                self.home_vel = 0.0;
                self.cat_vel = 0.0;
                self.row_vel = [0.0; Z_COUNT];
                self.wake(0.3);
            }
            Ev::TouchMove { id, x, y } if self.tc.down && id == self.tc.id => {
                let (dx, dy) = (x - self.tc.lx, y - self.tc.ly);
                let dt = self.t - self.tc.lt;
                if dt > 0.001 {
                    self.tc.vx = self.tc.vx * 0.6 + (dx as f64 / dt) as f32 * 0.4;
                    self.tc.vy = self.tc.vy * 0.6 + (dy as f64 / dt) as f32 * 0.4;
                }
                self.tc.lx = x; self.tc.ly = y; self.tc.lt = self.t;
                self.tc.x = x; self.tc.y = y;
                if !self.tc.moved && ((x - self.tc.x0).abs() > slop || (y - self.tc.y0).abs() > slop) {
                    self.tc.moved = true;
                    let horiz = (x - self.tc.x0).abs() > (y - self.tc.y0).abs();
                    if matches!(self.tc_target, Tg::RowPlat | Tg::RowRecent | Tg::RowPlayed | Tg::Hero) && !horiz { self.tc_target = Tg::Page; }
                }
                if !self.tc.moved { return; }
                match self.tc_target {
                    Tg::Page => self.home_scroll -= dy,
                    Tg::RowPlat => self.row_x[Z_PLAT] -= dx,
                    Tg::RowRecent => self.row_x[Z_RECENT] -= dx,
                    Tg::RowPlayed => self.row_x[Z_TOP] -= dx,
                    Tg::Panel => self.panel_x -= dx,
                    Tg::Tabs => self.tabs_scroll -= dx,
                    Tg::Cat => self.cat_scroll -= dy,
                    Tg::Set => self.set_scroll -= dy,
                    Tg::Ach => self.ach_scroll -= dy,
                    Tg::Sync => self.sync_scroll_by(dy),
                    _ => {}
                }
                self.wake(0.3);
            }
            Ev::TouchUp { id, x, .. } if self.tc.down && id == self.tc.id => {
                self.tc.down = false;
                if !self.tc.moved { if x >= 0.0 { let (x0, y0) = (self.tc.x0, self.tc.y0); self.tap(p, x0, y0); } return; }
                if self.t - self.tc.lt > 0.08 { self.tc.vx = 0.0; self.tc.vy = 0.0; }
                let (vx, vy) = (self.tc.vx, self.tc.vy);
                match self.tc_target {
                    Tg::Page => self.home_vel = -vy,
                    Tg::RowPlat => self.row_vel[Z_PLAT] = -vx,
                    Tg::RowRecent => self.row_vel[Z_RECENT] = -vx,
                    Tg::RowPlayed => self.row_vel[Z_TOP] = -vx,
                    Tg::Cat => self.cat_vel = -vy,
                    Tg::Ach => self.ach_vel = -vy,
                    Tg::Hero => if (self.tc.x - self.tc.x0).abs() > 40.0 * self.u { self.hero_go(self.hero_i as i32 + if self.tc.x < self.tc.x0 { 1 } else { -1 }); },
                    Tg::Panel => {
                        let (_, _, step) = self.panel_geom();
                        let proj = self.panel_x - vx * 0.18;
                        let n = self.order_sys.len();
                        if n > 0 {
                            let ns = ((proj / step).round().max(0.0) as usize).min(n - 1);
                            if ns != self.panel_sel { self.panel_sel = ns; self.panel_sel_t = self.t; }
                        }
                    }
                    _ => {}
                }
                self.wake(1.0);
            }
            _ => {}
        }
    }

    /// Roda do mouse (PC): rola a página, as fileiras com Shift ou a fileira do painel.
    fn on_scroll(&mut self, dx: f32, dy: f32) {
        self.pad_mode = false;
        let d = if dy.abs() >= dx.abs() { dy } else { dx };
        match self.screen {
            Sc::Home => self.home_vel = 0.0 + (-d * 9.0),
            Sc::Catalog => self.cat_vel = -d * 9.0,
            Sc::Settings => self.set_scroll -= d,
            Sc::Achievements => self.ach_vel = -d * 9.0,
            Sc::Panel => {
                let n = self.order_sys.len();
                if n > 0 {
                    let ns = (self.panel_sel as i32 + if d < 0.0 { 1 } else { -1 }).clamp(0, n as i32 - 1) as usize;
                    if ns != self.panel_sel { self.panel_sel = ns; self.panel_sel_t = self.t; }
                }
            }
            Sc::Sync => self.sync_scroll_by(d),
            Sc::Access | Sc::Profiles => {}
        }
        self.wake(0.6);
    }

    // ---------- laço ----------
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

    fn update_home_scroll(&mut self) {
        let maxs = (self.home_content_h - (self.h - self.tb) + 10.0 * self.u).max(0.0);
        let dt = self.dt as f32;
        if !(self.tc.down && self.tc_target == Tg::Page) {
            if self.home_vel.abs() > 1.0 { self.home_scroll += self.home_vel * dt; self.home_vel *= (-dt * 4.0).exp(); self.wake(0.05); }
            if self.home_scroll < 0.0 { self.home_scroll = approach(self.home_scroll, 0.0, dt, 16.0); self.home_vel = 0.0; self.wake(0.05); }
            if self.home_scroll > maxs { self.home_scroll = approach(self.home_scroll, maxs, dt, 16.0); self.home_vel = 0.0; self.wake(0.05); }
        }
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

    fn check_access(&mut self, p: &mut Plat) {
        let ok = p.has_storage_access();
        self.user = p.user_dir();
        if !ok && self.screen != Sc::Access { self.screen = Sc::Access; self.screen_t = self.t; }
        else if ok && self.screen == Sc::Access { self.screen = Sc::Home; self.screen_t = self.t; self.lib.scan_async(); self.scanned = true; }
        self.check_picked(p);
        self.check_text(p);
        if let Some((u, pw)) = p.take_login() { self.net.login(u, pw, &self.pdata); self.show_toast("Entrando no RetroAchievements…", 3.0); }
    }

    fn check_picked(&mut self, p: &mut Plat) {
        if let Some(dir) = p.take_picked_folder() {
            if !dir.is_empty() {
                self.lib.data.lock().unwrap().set.rom_dir = dir;
                self.lib.save_settings();
                self.lib.scan_async();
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
        if !self.scanned && self.screen != Sc::Access { self.lib.scan_async(); self.scanned = true; }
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
            Ev::PadAxis { pad, axis, value } => {
                if (*axis == AX_LX || *axis == AX_LY) && *pad < MAX_PADS {
                    let k = (*axis == AX_LY) as usize;
                    let d = if *value < -0.6 { -1 } else if *value > 0.6 { 1 } else { 0 };
                    if d != self.held[*pad][k] {
                        self.held[*pad][k] = d;
                        if d != 0 {
                            let b = match (k, d) { (0, -1) => Btn::Left, (0, _) => Btn::Right, (_, -1) => Btn::Up, _ => Btn::Down };
                            self.pad_button(p, b);
                        }
                    }
                }
            }
            Ev::PadAdded { .. } => self.show_toast("Controle conectado", 2.0),
            Ev::Key { key, down: true, .. } => {
                let b = match key {
                    Key::Up => Some(Btn::Up), Key::Down => Some(Btn::Down), Key::Left => Some(Btn::Left), Key::Right => Some(Btn::Right),
                    Key::Enter | Key::Space => Some(Btn::A),
                    Key::Escape | Key::Backspace => Some(Btn::B),
                    Key::Tab => Some(Btn::Select),
                    Key::Char('q') => Some(Btn::L1), Key::Char('e') => Some(Btn::R1), Key::Char('y') => Some(Btn::Y),
                    _ => None,
                };
                if let Some(b) = b { self.pad_button(p, b); }
            }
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
        if self.lib.version() != self.lib_seen {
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
        // a sincronização também se testa com a biblioteca vazia (aparelho que vai receber)
        if self.teste_tela.as_deref() == Some("sincronia") && !self.lib.scanning.load(Ordering::Acquire) && self.gfx.is_some() {
            self.teste_tela = None;
            self.prof_start = false;
            self.go(Sc::Settings);
            self.set_cat = 5;
            self.open_sync();
        }
        if self.teste_tela.is_some() && !self.lib.scanning.load(Ordering::Acquire) && !self.tabs_sys.is_empty() {
            let t = self.teste_tela.take().unwrap_or_default();
            let (what, arg) = t.split_once(':').unwrap_or((t.as_str(), "1"));
            let n: usize = arg.parse().unwrap_or(1);
            match what {
                "painel" => self.select_tab(n as i32),
                "catalogo" => { self.select_tab(n as i32); self.go(Sc::Catalog); }
                "config" => { self.go(Sc::Settings); self.set_cat = n.min(SET_CATS.len() - 1); }
                "perfis" => { self.open_profiles(); if n >= 2 { self.prof_manage = true; } if n >= 3 { self.prof_edit = Some(self.profiles.len().saturating_sub(1)); self.dlg_t = self.t; } }
                "conquistas" => { self.ach_filter = n.min(conquistas::ACH_FILTERS.len() - 1); self.ach_banners.clear(); self.open_achievements(); }
                "dialogo" => { self.dlg_core = true; self.dlg_t = self.t; self.dlg_msg = "ppsspp".into(); }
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
        if self.dlg_core && st.core_state.load(Ordering::Acquire) == 2 && *st.core_id.lock().unwrap() == self.dlg_msg {
            self.dlg_core = false;
            let gi = self.dlg_game;
            self.launch(p, gi);
        }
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

/// Núcleo "port" do sistema Ports: não é libretro, quem roda é o PortMaster.
const PORT_CORE: &str = "port";

/// Script do PortMaster que vem no Sing OS (instala no cartão na primeira vez).
fn portmaster_sistema() -> Option<PathBuf> {
    #[cfg(feature = "kms")]
    { let p = std::path::Path::new(crate::library::PORTMASTER); if p.is_file() { return Some(p.to_path_buf()); } }
    None
}

/// Versão do PortMaster já instalada no cartão (roms/ports/PortMaster/version), se houver.
fn portmaster_cartao() -> Option<String> {
    let v = std::fs::read_to_string("/roms/ports/PortMaster/version").ok()?;
    let v = v.trim_matches(|c: char| c.is_whitespace() || c == '\0').to_string();
    if v.is_empty() { None } else { Some(v) }
}
