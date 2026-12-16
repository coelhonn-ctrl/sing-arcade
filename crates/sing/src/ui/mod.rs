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

// Cada tela e cada assunto num arquivo; todos estendem `Central` com `impl Central { … }`.
mod acesso;      // tela de acesso aos arquivos (Android)
mod ajustes;     // Configurações
mod catalogo;    // Catálogo (grade de capas)
mod conquistas;  // tela de conquistas e aviso de desbloqueio
mod controle;    // direcional e botões do controle/teclado
mod desenho;     // logo, ícones, capas e botões reutilizáveis
mod diagnostico; // como o último jogo terminou, diagnostico.txt
mod dialogos;    // janelas por cima da tela e o aviso no rodapé
mod externo;     // emuladores externos (PS3, PS4, Switch…) e o aviso do celular
mod inicio;      // Início (carrossel e fileiras)
mod jogo;        // abrir um jogo
mod laco;        // eventos, quadro e desenho de cada tela (impl Screen)
mod navegacao;   // troca de tela e o que cada ação faz
mod painel;      // Painel estilo console
mod perfis;      // "quem vai jogar?"
mod sincronia;   // sincronizar com outro aparelho
mod toque;       // toque e mouse
mod topo;        // barra do topo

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
enum A { Drag, HeroDrag, Tab, Gear, HeroPlay, HeroPanel, Platform, Game, PanelGame, Play, Catalog, BackPanel, CatMode, CatGame, SetCat, SetRow, SetLeft, SetRight, Access, Pick, Rescan, DlgCancel, AvisoGo, HeroDot, AllGo, AllLater, UpdGo, Trophy, AchFilter, AchLogin, Avatar, ProfPick, ProfNew, ProfGo, ProfManage, ProfRename, ProfDelete, ProfEditClose, SyncRow, SyncLeft, SyncRight, SyncBtn }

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
    /// janelas: 0 fechada, 1 baixar todos (pergunta), 2 baixando/fim, 3 atualização, 4 aviso do celular
    dlg_all: u8, dlg_all_sel: usize, all_asked: bool,
    // emuladores externos: os instalados (executável ou pacote Android), quando conferiu,
    // para qual o seletor de pasta foi aberto e os consoles cujo aviso do celular já foi aceito
    ext_achados: Vec<(&'static str, PathBuf)>, ext_t: f64, ext_pick: Option<&'static crate::externos::Externo>, aviso_ok: Vec<&'static str>,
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
            ext_achados: Vec::new(), ext_t: -100.0, ext_pick: None, aviso_ok: Vec::new(),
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

    fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, act: A, arg: usize) {
        if self.hits.len() < 400 { self.hits.push(Hit { x, y, w, h, act, arg }); }
    }

    fn wake(&mut self, secs: f64) { if self.t + secs > self.wake_until { self.wake_until = self.t + secs; } }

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
                // emuladores externos ficam fora do "baixar todos": são grandes e cada um tem seu instalador
                if id.is_empty() || id == PORT_CORE || crate::externos::e_externo(id) || !c.disponivel() || v.iter().any(|x| x == id) || self.core_installed(id).is_some() { continue; }
                v.push(id.into());
            }
        }
        v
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
        // jogos do próprio aparelho: quem roda é a loja ou o Android
        if id == crate::systems::NATIVO { return Some(PathBuf::new()); }
        if let Some(e) = crate::externos::por_id(id) { return self.ext_instalado(e); }
        net::core_path(&self.data, &self.bundled, id)
    }

    fn core_embedded(&self, p: &std::path::Path) -> bool { p.starts_with(&self.bundled) }

    fn rating(&self, weight: i32) -> i32 { self.dev.as_ref().map(|d| d.rating(weight)).unwrap_or(0) }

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
