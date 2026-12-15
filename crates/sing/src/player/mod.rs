//! Player: roda um jogo num processo só dele. A central fecha antes de o jogo abrir, então durante o
//! jogo só existe este processo na memória. Ao sair, grava tudo, reabre a central com o resultado da
//! sessão e termina: o que o núcleo deixou na memória volta inteiro ao sistema.
//!
//! Argumentos (montados pela central):
//!   --core ARQ --rom ARQ --system DIR --saves DIR --states DIR --options ARQ --set chave=valor
//!   --title "Nome" --console "Super NES" --sys snes --accent #RRGGBB
//!   --touch-opacity 0..100 --touch-size 60..140 --vibrate --fps --smooth --integer
//!   --autosave-state --autoload-state --latency MS
mod conquistas;
mod menu;
mod touch;
mod video;

use crate::audio::{Audio, Ring};
use crate::plat::{Btn, Ev, Flow, Key, Plat, Screen, MAX_PADS, AX_LT, AX_RT, AX_LX, AX_LY, AX_RX, AX_RY};
use menu::{Action, Ctx, Menu, SLOTS};
use sing_gfx::{Gfx, F_MONO};
use sing_libretro::ffi::{self, joy};
use sing_libretro::saves::Saves;
use sing_libretro::{Core, CoreConfig, Frontend};
use std::ffi::{c_void, CStr};
use std::path::PathBuf;
use touch::{TouchPad, TouchResult};
use video::Video;

#[derive(Default, Clone)]
pub struct Args {
    pub core: PathBuf,
    pub rom: Option<PathBuf>,
    pub system: PathBuf,
    pub saves: PathBuf,
    pub states: PathBuf,
    pub options: Option<PathBuf>,
    pub sets: Vec<String>,
    pub title: String,
    pub console: String,
    pub sys: String,
    pub accent: u32,
    pub touch_opacity: i32,
    pub touch_size: i32,
    pub vibrate: bool,
    pub fps: bool,
    pub smooth: bool,
    pub integer: bool,
    pub autosave: bool,
    pub autoload: bool,
    pub latency: f64,
    /// pasta de dados do perfil (conquistas e conta)
    pub perfil: Option<PathBuf>,
}

pub fn parse_args(a: &[String], data: &std::path::Path) -> Args {
    let mut r = Args { accent: 0x8E7CFF, touch_opacity: 70, touch_size: 100, ..Default::default() };
    let mut i = 0;
    while i < a.len() {
        let v = a.get(i + 1).cloned().unwrap_or_default();
        let mut take = true;
        match a[i].as_str() {
            "--core" => r.core = v.into(),
            "--rom" => r.rom = Some(v.into()),
            "--system" => r.system = v.into(),
            "--saves" => r.saves = v.into(),
            "--states" => r.states = v.into(),
            "--options" => r.options = Some(v.into()),
            "--set" => r.sets.push(v),
            "--title" => r.title = v,
            "--console" => r.console = v,
            "--sys" => r.sys = v,
            "--accent" => r.accent = u32::from_str_radix(v.trim_start_matches('#'), 16).unwrap_or(0x8E7CFF),
            "--touch-opacity" => r.touch_opacity = v.parse::<i32>().unwrap_or(70).clamp(0, 100),
            "--touch-size" => r.touch_size = v.parse::<i32>().unwrap_or(100).clamp(70, 160),
            "--latency" => r.latency = v.parse().unwrap_or(0.0),
            "--perfil" => r.perfil = Some(v.into()),
            "--janela" | "--quadros" | "--captura" => {}
            other => {
                take = false;
                match other {
                    "--vibrate" => r.vibrate = true,
                    "--fps" => r.fps = true,
                    "--smooth" => r.smooth = true,
                    "--integer" => r.integer = true,
                    "--autosave-state" => r.autosave = true,
                    "--autoload-state" => r.autoload = true,
                    _ => sing_libretro::log(&format!("opção desconhecida: {other}")),
                }
            }
        }
        i += if take { 2 } else { 1 };
    }
    if r.system.as_os_str().is_empty() { r.system = data.join("bios"); }
    if r.saves.as_os_str().is_empty() { r.saves = data.join("saves"); }
    if r.states.as_os_str().is_empty() { r.states = data.join("estados"); }
    for d in [&r.system, &r.saves, &r.states] { let _ = std::fs::create_dir_all(d); }
    r
}

/// Estado do player que os callbacks do núcleo usam (separado do `Core` para o empréstimo funcionar).
/// Salvamento automático: a cada 5 minutos de jogo (o relógio recomeça quando você salva num espaço).
const AUTOSAVE_EVERY: f64 = 300.0;
/// Jogos com o salvamento automático desligado no menu de pausa (um caminho de ROM por linha).
const AUTOSAVE_OFF: &str = "salvamento-automatico-desligado.txt";

fn autosave_off_list(data: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(data.join(AUTOSAVE_OFF)).unwrap_or_default().lines().filter(|l| !l.is_empty()).map(String::from).collect()
}

/// "agora há pouco", "há 12 min", "há 3 h", "há 2 dias" (sem depender do fuso do aparelho).
fn ago(path: &std::path::Path) -> String {
    let secs = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|d| d.as_secs()).unwrap_or(0);
    match secs { 0..=59 => "agora há pouco".into(), 60..=3599 => format!("há {} min", secs / 60), 3600..=86399 => format!("há {} h", secs / 3600), _ => format!("há {} dias", secs / 86400) }
}

struct St {
    args: Args,
    video: Video,
    audio: Option<Audio>,
    ring: std::sync::Arc<Ring>,
    touch: TouchPad,
    menu: Menu,
    gfx: Option<Gfx>,
    keys: [bool; 16],
    saves: Saves,
    running: bool,
    paused: bool,
    ff: bool,
    frames: u64,
    started: f64,
    paused_time: f64,
    bg_since: Option<f64>,
    /// último estado salvo automaticamente durante o jogo (celular: se o sistema fechar o app, pouco se perde)
    auto_t: f64,
    /// salvamento automático ligado para este jogo (geral em Configurações e por jogo no menu de pausa)
    autosave_on: bool,
    /// a pessoa abriu o jogo do começo em vez de continuar do salvamento automático: o salvamento
    /// antigo não pode ser trocado por um de poucos segundos ao sair (só pelo próximo dos 5 min)
    auto_protegido: bool,
    window_ok: bool,
    background: bool,
    started_video: bool,
    exit_reason: &'static str,
    error: Option<(&'static str, String)>,
    last_pad_t: f64,
    last_touch_t: f64,
    rumble: [[u16; 2]; MAX_PADS],
    pacing_vsync: bool,
    swap_n: u32,
    next: f64,
    check_start: f64,
    check_frames: u64,
    vsync_checked: bool,
    sram_check_at: f64,
    fps_shown: f64,
    fps_frames: u64,
    fps_t: f64,
    last_draw: f64,
    combo_latch: bool,
    finished: bool,
    ach: Option<conquistas::Conquistas>,
}

struct Fe<'a> { p: &'a mut Plat, s: &'a mut St }

fn to16(v: f32) -> i16 { (v.clamp(-1.0, 1.0) * 32767.0) as i16 }

const PAD_MAP: [(Btn, u32); 16] = [
    (Btn::A, joy::B), (Btn::B, joy::A), (Btn::X, joy::Y), (Btn::Y, joy::X), (Btn::Select, joy::SELECT), (Btn::Start, joy::START),
    (Btn::Up, joy::UP), (Btn::Down, joy::DOWN), (Btn::Left, joy::LEFT), (Btn::Right, joy::RIGHT), (Btn::L1, joy::L), (Btn::R1, joy::R),
    (Btn::L2, joy::L2), (Btn::R2, joy::R2), (Btn::L3, joy::L3), (Btn::R3, joy::R3),
];

fn key_to_joy(k: Key) -> Option<u32> {
    Some(match k {
        Key::Up => joy::UP, Key::Down => joy::DOWN, Key::Left => joy::LEFT, Key::Right => joy::RIGHT,
        Key::Enter => joy::START, Key::Backspace | Key::Char('⇧') => joy::SELECT,
        Key::Char('z') => joy::B, Key::Char('x') => joy::A, Key::Char('a') => joy::Y, Key::Char('s') => joy::X,
        Key::Char('q') => joy::L, Key::Char('w') => joy::R, Key::Char('e') => joy::L2, Key::Char('r') => joy::R2,
        _ => return None,
    })
}

impl Fe<'_> {
    fn joypad(&self, port: u32, id: u32) -> bool {
        if self.s.menu.open || id > 15 { return false; }
        let p = self.p.pad(port as usize);
        if p.connected {
            if id == joy::L2 && p.axis[AX_LT] > 0.5 { return true; }
            if id == joy::R2 && p.axis[AX_RT] > 0.5 { return true; }
            if PAD_MAP.iter().any(|(b, j)| *j == id && p.pressed(*b)) { return true; }
        }
        port == 0 && (self.s.touch.pressed(id as usize) || self.s.keys[id as usize])
    }
}

impl Frontend for Fe<'_> {
    fn video_frame(&mut self, data: *const c_void, w: u32, h: u32, pitch: usize, fmt: u32) {
        if !self.s.window_ok && data != ffi::HW_FRAME_BUFFER_VALID { return; }
        let gl = self.p.gl();
        let av = sing_libretro::host::current_av();
        self.s.video.frame(&gl, data, w, h, pitch, fmt, &av.geometry);
    }
    fn audio(&mut self, s: &[i16]) { if let Some(a) = self.s.audio.as_mut() { a.push_samples(s); } }
    fn input_poll(&mut self) {}
    fn input_state(&mut self, port: u32, device: u32, index: u32, id: u32) -> i16 {
        if port >= 4 { return 0; }
        match device & ffi::DEVICE_MASK {
            ffi::DEVICE_JOYPAD => {
                if id == ffi::DEVICE_ID_JOYPAD_MASK {
                    let mut m = 0i16;
                    for b in 0..16 { if self.joypad(port, b) { m |= 1 << b; } }
                    m
                } else { self.joypad(port, id) as i16 }
            }
            ffi::DEVICE_ANALOG => {
                if self.s.menu.open { return 0; }
                let p = self.p.pad(port as usize);
                if index == 2 {
                    if p.connected && id == joy::L2 && p.axis[AX_LT] > 0.02 { return to16(p.axis[AX_LT]); }
                    if p.connected && id == joy::R2 && p.axis[AX_RT] > 0.02 { return to16(p.axis[AX_RT]); }
                    return if self.joypad(port, id) { 0x7fff } else { 0 };
                }
                let ax = (if index == 0 { 0 } else { 2 }) + (id == 1) as usize;
                let mut v = if p.connected { p.axis[[AX_LX, AX_LY, AX_RX, AX_RY][ax]] } else { 0.0 };
                if port == 0 && self.s.touch.axis[ax].abs() > v.abs() { v = self.s.touch.axis[ax]; }
                to16(v)
            }
            ffi::DEVICE_POINTER if port == 0 && index == 0 => {
                let (x, y, down) = self.s.touch.pointer;
                match id { 0 => x as i16, 1 => y as i16, 2 => (down && !self.s.menu.open) as i16, _ => 0 }
            }
            ffi::DEVICE_MOUSE if port == 0 && !self.s.menu.open && id == 2 => self.s.touch.pointer.2 as i16,
            _ => 0,
        }
    }
    fn rumble(&mut self, port: u32, effect: u32, strength: u16) -> bool {
        let port = port as usize;
        if port >= MAX_PADS { return false; }
        let slot = &mut self.s.rumble[port][(effect != 0) as usize];
        if *slot == strength { return true; }
        *slot = strength;
        let [st, wk] = self.s.rumble[port];
        self.p.rumble(port, st as f32 / 65535.0, wk as f32 / 65535.0);
        true
    }
    fn message(&mut self, text: &str, secs: f32) { let now = self.p.now(); self.s.menu.toast(text, secs as f64, now); }
    fn hw_framebuffer(&mut self) -> usize { self.s.video.fbo.map(|f| f.0.get() as usize).unwrap_or(0) }
    fn gl_proc(&mut self, name: &CStr) -> *const c_void { self.p.gl_proc(name) }
    fn geometry_changed(&mut self) {
        if self.s.video.hw_ready {
            let gl = self.p.gl();
            let av = sing_libretro::host::current_av();
            self.s.video.make_fbo(&gl, &av.geometry);
        }
    }
    fn av_changed(&mut self) {
        let av = sing_libretro::host::current_av();
        if let Some(a) = self.s.audio.as_mut() { a.set_rate(av.timing.sample_rate); }
        self.geometry_changed();
    }
}

pub struct Player { core: Option<Core>, s: St }

fn json_escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c { '"' => o += "\\\"", '\\' => o += "\\\\", '\n' => o += "\\n", c if (c as u32) < 0x20 => o += &format!("\\u{:04x}", c as u32), c => o.push(c) }
    }
    o
}

impl Player {
    pub fn new(p: &mut Plat, args: &[String]) -> Player {
        let a = parse_args(args, &p.paths.data);
        let saves = Saves::new(&a.saves, &a.states, a.rom.as_deref());
        let mut s = St {
            touch: TouchPad::new(&a.sys, a.touch_opacity, a.touch_size, a.vibrate, a.accent),
            menu: Menu::new(a.accent, &a.title, &a.console, ""),
            args: a, video: Video::default(), audio: None, ring: Ring::new(), gfx: None, keys: [false; 16], saves,
            running: true, paused: false, ff: false, frames: 0, started: 0.0, paused_time: 0.0, bg_since: None, auto_t: 0.0, autosave_on: false, auto_protegido: false, window_ok: false, background: false,
            started_video: false, exit_reason: "user", error: None, last_pad_t: -1.0, last_touch_t: -1.0, rumble: [[0; 2]; MAX_PADS],
            pacing_vsync: false, swap_n: 1, next: 0.0, check_start: 0.0, check_frames: 0, vsync_checked: false, sram_check_at: 0.0,
            fps_shown: 0.0, fps_frames: 0, fps_t: 0.0, last_draw: 0.0, combo_latch: false, finished: false, ach: None,
        };
        s.video.smooth = s.args.smooth;
        s.video.integer_scale = s.args.integer;
        if (0..MAX_PADS).any(|i| p.pad(i).connected) { s.last_pad_t = 0.0; } // controle já conectado: começa sem botões na tela
        let cfg = CoreConfig {
            core_path: &s.args.core, system_dir: &s.args.system, save_dir: &s.args.saves, options_file: s.args.options.as_deref(),
            forced: &s.args.sets, hw_allowed: true, gles_only: p.gl_es(),
        };
        let core = match Core::load(&cfg) {
            Ok(mut c) => {
                s.menu.core_name = c.library_name.clone();
                let rom = s.args.rom.clone();
                let tmp = p.paths.cache.clone();
                let r = c.load_game(&mut Fe { p, s: &mut s }, rom.as_deref(), &tmp);
                match r {
                    Ok(()) => Some(c),
                    Err(e) => {
                        s.error = Some(("content", format!("O núcleo não abriu o jogo ({e}). Confira se o arquivo é deste console e se a BIOS está na pasta de BIOS.")));
                        None
                    }
                }
            }
            Err(e) => { s.error = Some(("core", format!("Não consegui abrir o núcleo: {e}"))); None }
        };
        Player { core, s }
    }

    fn ctx(&self) -> Ctx<'_> {
        let mut slot_exists = [false; SLOTS as usize];
        for (i, e) in slot_exists.iter_mut().enumerate() { *e = self.s.saves.state_path(i as i32).is_file(); }
        let (mut dc, mut di, mut labels) = (0, 0, Vec::new());
        if let Some(d) = self.core.as_ref().and_then(|c| c.disk()) {
            unsafe {
                dc = d.get_num_images.map(|f| f()).unwrap_or(0);
                di = d.get_image_index.map(|f| f()).unwrap_or(0);
                for i in 0..dc {
                    let mut buf = [0i8; 200];
                    let l = match d.get_image_label { Some(f) if f(i, buf.as_mut_ptr() as *mut _, 200) => CStr::from_ptr(buf.as_ptr() as *const _).to_string_lossy().into_owned(), _ => String::new() };
                    labels.push(l);
                }
            }
        }
        Ctx {
            opts: self.core.as_ref().map(|c| c.st().opts.list.as_slice()).unwrap_or(&[]),
            disc_count: dc, disc_index: di, disc_labels: labels, slot_exists,
            session_s: self.s.last_draw - self.s.started - self.s.paused_time,
        }
    }

    fn on_window_ready(&mut self, p: &mut Plat) {
        self.s.window_ok = true;
        if self.s.started_video { self.choose_pacing(p); return; }
        let Some(core) = self.core.as_mut() else { return };
        let gl = p.gl();
        match Gfx::new(gl.clone(), p.gl_es()) {
            Ok(mut g) => { g.default_fbo = p.default_fbo(); crate::fonts::load_all(&mut g); self.s.gfx = Some(g); }
            Err(e) => { self.s.error = Some(("video", format!("Não consegui preparar a tela do jogo: {e}"))); return; }
        }
        if let Some(hw) = core.st().hw {
            self.s.video.hw = Some(hw);
            if !p.gl_core_create(hw.context_type, hw.version_major, hw.version_minor) {
                self.s.error = Some(("gl", "Este núcleo precisa de um recurso de OpenGL que o aparelho não ofereceu.".into()));
                return;
            }
            let av = core.av();
            if !self.s.video.make_fbo(&gl, &av.geometry) { self.s.error = Some(("gl", "Não consegui criar a imagem do núcleo 3D.".into())); return; }
            sing_libretro::log(&format!("OpenGL do núcleo: {}", crate::device::gl_renderer(&gl)));
            core.hw_context_reset(&mut Fe { p, s: &mut self.s });
            self.s.video.hw_ready = true;
        }
        self.s.started_video = true;
        // som, saves e estado automático
        let av = core.av();
        let rate = p.open_audio(self.s.ring.clone());
        let mut au = Audio::new(self.s.ring.clone(), rate, av.timing.sample_rate);
        if self.s.args.latency > 0.0 { au.latency_ms = self.s.args.latency; }
        self.s.audio = Some(au);
        self.s.saves.sram_load(core);
        self.s.started = p.now();
        let rom_s = self.s.args.rom.as_ref().map(|r| r.to_string_lossy().into_owned()).unwrap_or_default();
        self.s.autosave_on = self.s.args.autosave && !autosave_off_list(&p.paths.data).contains(&rom_s);
        // tem salvamento automático: pergunta se continua dele ou abre o jogo normalmente
        let auto = self.s.saves.state_path(-1);
        if self.s.autosave_on && self.s.args.autoload && auto.is_file() {
            let n = p.now();
            self.s.menu.show_continue(n, &ago(&auto));
            self.s.paused = true;
            self.s.auto_protegido = true;
        }
        if std::env::var_os("SING_SEM_CONQUISTAS").is_none() {
            let rom = self.s.args.rom.as_ref().map(|r| r.to_string_lossy().into_owned());
            let pd = self.s.args.perfil.clone().unwrap_or_else(|| p.paths.data.clone());
            self.s.ach = conquistas::Conquistas::start(pd, &self.s.args.sys, rom.as_deref(), core);
        }
        self.s.started = p.now();
        self.s.sram_check_at = self.s.started + 10.0;
        self.s.fps_t = self.s.started;
        self.s.last_draw = self.s.started;
        self.s.touch.insets = p.insets();
        self.s.menu.insets = p.insets();
        self.choose_pacing(p);
    }

    /// Ritmo: pela tela (vsync) quando a taxa da tela bate com a do jogo (ou é múltipla dela); senão pelo relógio.
    fn choose_pacing(&mut self, p: &mut Plat) {
        let Some(core) = self.core.as_mut() else { return };
        let fps = if core.av().timing.fps > 0.0 { core.av().timing.fps } else { 60.0 };
        p.set_frame_rate(fps as f32);
        let hz = p.refresh_rate().max(1.0) as f64;
        core.state().display_hz = hz as f32;
        let ratio = hz / fps;
        let k = ratio.round() as i64;
        self.s.pacing_vsync = false;
        self.s.swap_n = 0;
        if (1..=4).contains(&k) && (ratio - k as f64).abs() / (k as f64) < 0.02 { self.s.pacing_vsync = true; self.s.swap_n = k as u32; }
        core.state().vsync_pacing = self.s.pacing_vsync;
        p.swap_interval(self.s.swap_n);
        self.s.next = p.now();
        self.s.check_start = p.now();
        self.s.check_frames = 0;
        self.s.vsync_checked = false;
        sing_libretro::log(&format!("ritmo: jogo {fps:.2} quadros/s, tela {hz:.1} Hz, {}", if self.s.pacing_vsync { "vsync" } else { "relógio" }));
    }

    fn open_menu(&mut self, p: &mut Plat) {
        let now = p.now();
        // o Ctx empresta self: tira o menu, monta com os dados e devolve
        let mut m = std::mem::replace(&mut self.s.menu, Menu::new(0, "", "", ""));
        m.autosave = self.s.args.autosave.then_some(self.s.autosave_on);
        m.touch_size = (p.is_touch_device() && self.s.args.touch_opacity > 0).then_some(self.s.touch.size);
        { let ctx = self.ctx(); m.show(now, &ctx); }
        self.s.menu = m;
        self.s.paused = true;
        self.s.touch.release_all();
        if let Some(a) = self.s.audio.as_mut() { a.clear(); }
        if let Some(c) = self.core.as_ref() { self.s.saves.sram_save(c, false); } // quem pausa pode fechar o app em seguida
    }

    /// Roda `f` com o contexto GL da interface ativo (núcleos 3D têm o deles).
    fn with_ui<R>(&mut self, p: &mut Plat, f: impl FnOnce(&mut St, &mut Plat) -> R) -> R {
        let hw = self.s.video.hw_ready;
        if hw { let gl = p.gl(); self.s.video.fence_core(&gl); p.gl_use_core(false); self.s.video.wait_core(&gl); }
        let r = f(&mut self.s, p);
        if hw { let gl = p.gl(); self.s.video.drop_fence(&gl); p.gl_use_core(true); }
        r
    }

    fn save_state(&mut self, p: &mut Plat, slot: i32) -> bool {
        let Some(core) = self.core.as_mut() else { return false };
        let path = self.s.saves.state_path(slot);
        let ok = {
            let s = &mut self.s;
            let mut fe = Fe { p, s };
            let data = core.serialize(&mut fe);
            match data {
                Some(d) => sing_libretro::gravar_atomico(&path, &d).is_ok(),
                None => false,
            }
        };
        if ok {
            let png = PathBuf::from(format!("{}.png", path.display()));
            self.with_ui(p, |s, p| { let gl = p.gl(); s.video.thumbnail(&gl, &png); });
        }
        ok
    }

    fn do_action(&mut self, p: &mut Plat, a: Action) {
        let now = p.now();
        match a {
            Action::None => {}
            Action::Close => self.resume(p),
            Action::Save(slot) => {
                let ok = self.save_state(p, slot);
                if ok { self.s.auto_t = p.now(); }
                self.s.menu.toast(&if ok { format!("Estado salvo no espaço {}", slot + 1) } else { "Este núcleo não salva estado".into() }, 2.5, now);
                if ok { self.s.menu.close(now); self.resume(p); }
            }
            Action::Load(slot) => {
                let ok = match self.core.as_mut() { Some(c) => self.s.saves.clone().state_load(c, &mut Fe { p, s: &mut self.s }, slot), None => false };
                if ok { if let Some(a) = self.s.ach.as_mut() { a.reset(); } }
                self.s.menu.toast(&if ok { format!("Estado do espaço {} carregado", slot + 1) } else { format!("Não deu para carregar o espaço {}", slot + 1) }, 2.5, now);
                if ok { if let Some(a) = self.s.audio.as_mut() { a.clear(); } self.s.menu.close(now); self.resume(p); }
            }
            Action::ContinueAuto => {
                let ok = match self.core.as_mut() { Some(c) => self.s.saves.clone().state_load(c, &mut Fe { p, s: &mut self.s }, -1), None => false };
                if ok {
                    self.s.auto_protegido = false;
                    if let Some(a) = self.s.ach.as_mut() { a.reset(); }
                    if let Some(a) = self.s.audio.as_mut() { a.clear(); }
                }
                self.s.menu.toast(if ok { "Continuando do salvamento automático" } else { "Não deu para abrir o salvamento automático" }, 2.5, now);
                self.resume(p);
            }
            Action::AutoSave => {
                self.s.autosave_on = !self.s.autosave_on;
                self.s.menu.autosave = Some(self.s.autosave_on);
                self.s.auto_t = now;
                let rom = self.s.args.rom.as_ref().map(|r| r.to_string_lossy().into_owned()).unwrap_or_default();
                let mut v = autosave_off_list(&p.paths.data);
                v.retain(|x| x != &rom);
                if !self.s.autosave_on && !rom.is_empty() { v.push(rom); }
                let _ = sing_libretro::gravar_atomico(&p.paths.data.join(AUTOSAVE_OFF), v.iter().map(|x| format!("{x}\n")).collect::<String>().as_bytes());
                self.s.menu.toast(if self.s.autosave_on { "Salvamento automático ligado neste jogo" } else { "Salvamento automático desligado neste jogo" }, 2.5, now);
            }
            Action::Reset => {
                if let Some(c) = self.core.as_mut() { c.reset(&mut Fe { p, s: &mut self.s }); }
                if let Some(a) = self.s.ach.as_mut() { a.reset(); }
                self.s.menu.toast("Jogo reiniciado", 2.0, now);
                self.resume(p);
            }
            Action::Quit => { self.s.running = false; self.s.exit_reason = "user"; }
            Action::Disc(i) => {
                if let Some(d) = self.core.as_ref().and_then(|c| c.disk()) {
                    unsafe {
                        if let Some(f) = d.set_eject_state { f(true); }
                        if let Some(f) = d.set_image_index { f(i); }
                        if let Some(f) = d.set_eject_state { f(false); }
                    }
                    self.s.menu.toast(&format!("Disco {} inserido", i + 1), 2.5, now);
                }
            }
            Action::Cycle(idx, dir) => { if let Some(c) = self.core.as_mut() { c.state().opts.cycle(idx, dir); } }
            Action::TouchSize(d) => {
                let v = self.s.touch.size + if d == 0 { 20 } else { d.signum() * 10 };
                let v = if v > 160 { if d == 0 { 70 } else { 160 } } else { v.max(70) };
                self.s.touch.size = v;
                self.s.args.touch_size = v;
                self.s.menu.touch_size = Some(v);
                // grava já na configuração da central (vale para os próximos jogos, mesmo se o app fechar)
                let cfg = p.paths.data.join("central.cfg");
                if let Ok(t) = std::fs::read_to_string(&cfg) {
                    let mut out: String = t.lines().filter(|l| !l.starts_with("touch_size=")).map(|l| format!("{l}\n")).collect();
                    out += &format!("touch_size={v}\n");
                    let _ = sing_libretro::gravar_atomico(&cfg, out.as_bytes());
                }
            }
            Action::SaveOptions => { if let Some(c) = self.core.as_ref() { c.save_options(); } }
        }
    }

    fn resume(&mut self, p: &mut Plat) {
        self.s.paused = false;
        self.s.next = p.now();
        if let Some(a) = self.s.audio.as_mut() { a.clear(); }
    }

    fn go_background(&mut self, p: &mut Plat, bg: bool) {
        if bg == self.s.background { return; }
        self.s.background = bg;
        if bg {
            // saiu da frente: pausa, solta botões, grava o save (o sistema pode matar o processo)
            self.s.touch.release_all();
            self.s.keys = [false; 16];
            p.audio_pause(true);
            self.s.bg_since = Some(p.now());
            if let Some(c) = self.core.as_mut() {
                self.s.saves.sram_save(c, true);
                if self.s.autosave_on && self.s.started_video && !self.s.auto_protegido { let _ = self.s.saves.clone().state_save(c, &mut Fe { p, s: &mut self.s }, -1); }
            }
        } else {
            p.audio_pause(false);
            if let Some(a) = self.s.audio.as_mut() { a.clear(); }
            if let Some(t) = self.s.bg_since.take() { self.s.paused_time += p.now() - t; }
            // volta pausado: ninguém perde o jogo por um toque acidental (no PC, só se o menu já estava aberto)
            if cfg!(target_os = "android") && !self.s.menu.open && self.s.started_video { self.open_menu(p); }
            self.s.next = p.now();
        }
    }

    fn run_frame(&mut self, p: &mut Plat) {
        let Some(core) = self.core.as_mut() else { return };
        let vs = self.s.pacing_vsync && !self.s.ff;
        let delta = if vs { None } else { Some((1e6 / core.av().timing.fps.max(1.0)) as i64) };
        {
            let st = core.state();
            st.fast_forward = self.s.ff;
            st.paused = self.s.paused;
        }
        let mut fe = Fe { p, s: &mut self.s };
        core.frame_time_tick(&mut fe, delta);
        core.run(&mut fe);
        self.s.touch.tick();
        self.s.frames += 1;
        if let Some(a) = self.s.ach.as_mut() { a.frame(core, p.now()); }
        let (ff, paused) = (self.s.ff, self.s.paused);
        if let Some(a) = self.s.audio.as_mut() {
            a.mute = ff;
            let occ = a.end_frame(ff, paused);
            if let Some(cb) = core.st().audio_status { unsafe { cb(true, occ, occ < 25); } }
        }
        if core.st().shutdown { self.s.running = false; self.s.exit_reason = "core"; }
    }

    fn present(&mut self, p: &mut Plat) {
        let now = p.now();
        let dt = ((now - self.s.last_draw) as f32).clamp(0.0, 0.1);
        self.s.last_draw = now;
        let core_av = self.core.as_ref().map(|c| c.av()).unwrap_or_default();
        let rot = self.core.as_ref().map(|c| c.st().rotation).unwrap_or(0);
        let ctx_data = self.ctx();
        // pega o que o desenho do menu precisa sem segurar o empréstimo de self
        let opts_ptr: *const [sing_libretro::options::CoreOpt] = ctx_data.opts;
        let ctx2 = Ctx { opts: unsafe { &*opts_ptr }, disc_count: ctx_data.disc_count, disc_index: ctx_data.disc_index, disc_labels: ctx_data.disc_labels.clone(), slot_exists: ctx_data.slot_exists, session_s: ctx_data.session_s };
        drop(ctx_data);
        let show_touch = p.is_touch_device() && (self.s.last_pad_t < 0.0 || self.s.last_touch_t > self.s.last_pad_t) && !self.s.menu.open;
        let (fps_on, fps_shown) = (self.s.args.fps, self.s.fps_shown);
        self.with_ui(p, |s, p| {
            let (w, h) = p.size();
            let Some(g) = s.gfx.as_mut() else { return };
            g.begin(w, h);
            g.clear(0x000000);
            s.video.draw(g, w, h, &core_av.geometry, rot);
            s.touch.draw(g, w, h, show_touch, dt);
            if let Some(a) = s.ach.as_mut() { a.draw(g, w as f32, h as f32, p.insets()[1], now); }
            s.menu.draw(g, w as f32, h as f32, &ctx2, now);
            if fps_on {
                let t = format!("{fps_shown:.0} FPS");
                g.text(F_MONO, 18.0 * (h as f32 / 720.0).max(0.8), 16.0, 30.0, 0x9BD14B, 0.9, &t, 1.0);
            }
            g.end();
            p.swap();
        });
    }

    fn finish(&mut self, p: &mut Plat) -> Flow {
        if self.s.finished { return Flow::Exit; }
        self.s.finished = true;
        let mut secs = p.now() - self.s.started - self.s.paused_time;
        if !self.s.started_video || secs < 0.0 { secs = 0.0; }
        p.audio_pause(true);
        if let Some(c) = self.core.as_mut() {
            self.s.saves.sram_save(c, true);
            if self.s.autosave_on && self.s.started_video && !self.s.auto_protegido && self.s.exit_reason != "test" { let _ = self.s.saves.clone().state_save(c, &mut Fe { p, s: &mut self.s }, -1); }
            c.save_options();
            if self.s.video.hw_ready { c.hw_context_destroy(&mut Fe { p, s: &mut self.s }); }
        }
        self.core = None;
        p.close_audio();
        let (kind, msg) = self.s.error.clone().unwrap_or(("", String::new()));
        let rom = self.s.args.rom.as_ref().map(|r| r.to_string_lossy().into_owned()).unwrap_or_default();
        let json = format!("{{\"path\":\"{}\",\"seconds\":{secs:.1},\"reason\":\"{}\",\"frames\":{},\"errorKind\":\"{kind}\",\"error\":\"{}\"}}",
            json_escape(&rom), if kind.is_empty() { self.s.exit_reason } else { "error" }, self.s.frames, json_escape(&msg));
        sing_libretro::log(&format!("saindo: {json}"));
        p.return_to_central(&json);
        Flow::Exit
    }
}

impl Screen for Player {
    fn event(&mut self, p: &mut Plat, e: &Ev) {
        let now = p.now();
        match e {
            Ev::Quit => { self.s.running = false; self.s.exit_reason = "system"; return; }
            Ev::WindowReady => { self.on_window_ready(p); return; }
            Ev::WindowLost => { self.s.window_ok = false; return; }
            Ev::Pause => { self.go_background(p, true); return; }
            Ev::Resume => { self.go_background(p, false); return; }
            _ => {}
        }
        if !self.s.started_video { return; }
        // controles: quem foi usado por último decide se os botões da tela aparecem
        let (w, h) = p.size();
        let out = self.s.video.out;
        let was_open = self.s.menu.is_open_for_input();
        match e {
            Ev::TouchDown { id, x, y } => {
                self.s.last_touch_t = now;
                if !was_open && p.is_touch_device() {
                    if let TouchResult::OpenMenu = self.s.touch.down(*id, *x, *y, w, h, out) { self.open_menu(p); return; }
                    if self.s.touch.buzz && self.s.args.vibrate { p.vibrate(10); }
                }
            }
            Ev::TouchMove { id, x, y } if !was_open => { self.s.touch.moved(*id, *x, *y, out); if self.s.touch.buzz && self.s.args.vibrate { p.vibrate(10); } }
            Ev::TouchUp { id, x, y } if !was_open => self.s.touch.up(*id, *x, *y, out),
            Ev::PadDown { .. } => self.s.last_pad_t = now,
            Ev::PadAxis { value, .. } if value.abs() > 0.5 => self.s.last_pad_t = now,
            Ev::PadAdded { pad } => {
                let name = p.pad(*pad).name.clone();
                let msg = if name.is_empty() { "Controle conectado".to_string() } else { name };
                let extra = if p.is_touch_device() && self.s.args.touch_opacity > 0 { "  ·  botões da tela escondidos" } else { "" };
                self.s.menu.toast(&format!("{msg}{extra}"), 2.5, now);
                self.s.last_pad_t = now;
            }
            Ev::PadRemoved { pad } => {
                self.s.menu.toast(&format!("Controle {} desconectado", pad + 1), 2.5, now);
                if !(0..MAX_PADS).any(|i| p.pad(i).connected) { self.s.last_pad_t = -1.0; }
                if *pad == 0 && !self.s.menu.open { self.open_menu(p); }
            }
            _ => {}
        }
        if was_open {
            let ctx = self.ctx();
            let opts_ptr: *const [sing_libretro::options::CoreOpt] = ctx.opts;
            let ctx2 = Ctx { opts: unsafe { &*opts_ptr }, disc_count: ctx.disc_count, disc_index: ctx.disc_index, disc_labels: ctx.disc_labels.clone(), slot_exists: ctx.slot_exists, session_s: ctx.session_s };
            drop(ctx);
            if let Some(a) = self.s.menu.event(e, &ctx2, now) { self.do_action(p, a); }
            return;
        }
        match e {
            Ev::Back => self.open_menu(p),
            Ev::Key { key: Key::Escape | Key::F1, down: true, .. } => self.open_menu(p),
            Ev::Key { key: Key::Tab, down: true, repeat: false } => self.toggle_ff(p),
            Ev::Key { key, down, .. } => { if let Some(j) = key_to_joy(*key) { self.s.keys[j as usize] = *down; } }
            Ev::PadDown { btn: Btn::Guide, .. } => self.open_menu(p),
            Ev::PadDown { pad, btn: Btn::R3 } if p.pad(*pad).pressed(Btn::L3) => self.toggle_ff(p), // L3+R3: acelerar
            _ => {}
        }
    }

    fn frame(&mut self, p: &mut Plat) -> Flow {
        if self.s.error.is_some() || self.core.is_none() || !self.s.running { return self.finish(p); }
        if self.s.background || !self.s.window_ok || !self.s.started_video { self.s.next = p.now(); return Flow::Wait(Some(0.1)); }
        // Start + Select (ou botão central) abre o menu
        let combo = (0..MAX_PADS).any(|i| { let pd = p.pad(i); pd.connected && (pd.pressed(Btn::Guide) || (pd.pressed(Btn::Start) && pd.pressed(Btn::Select))) });
        if combo && !self.s.combo_latch && !self.s.menu.open { self.open_menu(p); }
        self.s.combo_latch = combo;
        if self.s.menu.open {
            let now = p.now();
            let ctx = self.ctx();
            let opts_ptr: *const [sing_libretro::options::CoreOpt] = ctx.opts;
            let ctx2 = Ctx { opts: unsafe { &*opts_ptr }, disc_count: ctx.disc_count, disc_index: ctx.disc_index, disc_labels: ctx.disc_labels.clone(), slot_exists: ctx.slot_exists, session_s: ctx.session_s };
            drop(ctx);
            let a = self.s.menu.tick(&ctx2, now);
            self.do_action(p, a);
        } else if self.s.paused && !self.s.menu.open {
            self.resume(p);
        }
        if !self.s.paused {
            let runs = if self.s.ff { 3 } else { 1 };
            for _ in 0..runs { self.run_frame(p); }
            if self.s.autosave_on && self.s.started_video && !self.s.paused {
                let now = p.now();
                if self.s.auto_t == 0.0 { self.s.auto_t = now; }
                if now - self.s.auto_t > AUTOSAVE_EVERY {
                    self.s.auto_t = now;
                    if let Some(c) = self.core.as_mut() {
                        self.s.saves.sram_save(c, true);
                        // 5 minutos jogando desde que abriu do começo: agora este é o progresso que vale
                        if self.s.saves.clone().state_save(c, &mut Fe { p, s: &mut self.s }, -1).is_some() { self.s.auto_protegido = false; }
                    }
                }
            }
        }
        if !self.s.running { return self.finish(p); }
        self.present(p);
        let t = p.now();
        self.s.fps_frames += 1;
        if t - self.s.fps_t >= 1.0 { self.s.fps_shown = self.s.fps_frames as f64 / (t - self.s.fps_t); self.s.fps_frames = 0; self.s.fps_t = t; }
        if t >= self.s.sram_check_at { if let Some(c) = self.core.as_ref() { self.s.saves.sram_save(c, false); } self.s.sram_check_at = t + 10.0; }
        if self.s.ff { self.s.next = t; return Flow::Poll; }
        if self.s.paused {
            // menu aberto: ~60 quadros/s com espera curta; poupa bateria
            std::thread::sleep(std::time::Duration::from_millis(16));
            self.s.next = p.now();
            self.s.check_start = self.s.next;
            self.s.check_frames = 0;
            return Flow::Poll;
        }
        let fps = self.core.as_ref().map(|c| c.av().timing.fps).filter(|f| *f > 0.0).unwrap_or(60.0);
        if self.s.pacing_vsync {
            // confere se a tela segura mesmo o ritmo; se não, passa para o relógio
            self.s.check_frames += 1;
            if !self.s.vsync_checked && t - self.s.check_start > 2.0 {
                let measured = self.s.check_frames as f64 / (t - self.s.check_start);
                self.s.vsync_checked = true;
                if measured > fps * 1.08 || measured < fps * 0.85 {
                    sing_libretro::log(&format!("vsync não segura o ritmo ({measured:.1} quadros/s); usando relógio"));
                    self.s.pacing_vsync = false;
                    self.s.swap_n = 0;
                    p.swap_interval(0);
                }
            }
            self.s.next = t;
            return Flow::Poll;
        }
        self.s.next += 1.0 / fps;
        let wait = self.s.next - p.now();
        if wait < -0.1 { self.s.next = p.now(); return Flow::Poll; }
        if wait > 0.0015 { std::thread::sleep(std::time::Duration::from_secs_f64(wait - 0.001)); }
        while p.now() < self.s.next { std::hint::spin_loop(); }
        Flow::Poll
    }
}

impl Player {
    fn toggle_ff(&mut self, p: &mut Plat) {
        self.s.ff = !self.s.ff;
        let now = p.now();
        self.s.menu.toast(if self.s.ff { "Acelerado" } else { "Velocidade normal" }, 1.5, now);
        p.swap_interval(if self.s.ff { 0 } else { self.s.swap_n });
        if !self.s.ff { if let Some(a) = self.s.audio.as_mut() { a.clear(); } }
    }
}
