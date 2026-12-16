//! Plataforma dos portáteis Linux sem servidor gráfico (R36S, clones e parecidos).
//!
//! Nada de X, Wayland, SDL ou compositor: a imagem vai da GPU direto para a tela
//! (KMS/DRM + GBM + EGL + OpenGL ES), os controles são lidos direto do kernel (evdev)
//! e o som vai direto para o ALSA. As bibliotecas do sistema (libEGL, libgbm, libasound)
//! são abertas em tempo de execução, então o mesmo binário serve para libmali e Mesa/Panfrost,
//! e para qualquer distro (Sing OS, Arch R, dArkOS).
use super::*;
use drm::control::{connector, crtc, framebuffer, Device as ControlDevice, Mode, PageFlipFlags};
use glow::HasContext;
use khronos_egl as egl;
use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::fs::File;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn log_line(s: &str) { eprintln!("{s}"); }

// ---------------------------------------------------------------- DRM / GBM

struct Card(File);
impl AsFd for Card { fn as_fd(&self) -> BorrowedFd<'_> { self.0.as_fd() } }
impl drm::Device for Card {}
impl ControlDevice for Card {}

const GBM_FORMAT_XRGB8888: u32 = 0x3432_5258;
const GBM_FORMAT_ARGB8888: u32 = 0x3432_5241;
const GBM_BO_USE_SCANOUT: u32 = 1;
const GBM_BO_USE_RENDERING: u32 = 4;

/// As poucas funções da libgbm que usamos (libmali e Mesa têm as duas).
struct Gbm {
    _lib: libloading::Library,
    create_device: unsafe extern "C" fn(c_int) -> *mut c_void,
    surface_create: unsafe extern "C" fn(*mut c_void, u32, u32, u32, u32) -> *mut c_void,
    lock_front: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    release: unsafe extern "C" fn(*mut c_void, *mut c_void),
    bo_handle: unsafe extern "C" fn(*mut c_void) -> u64,
    bo_stride: unsafe extern "C" fn(*mut c_void) -> u32,
    bo_width: unsafe extern "C" fn(*mut c_void) -> u32,
    bo_height: unsafe extern "C" fn(*mut c_void) -> u32,
}

fn open_lib(names: &[&str]) -> Result<libloading::Library, String> {
    let mut last = String::new();
    for n in names {
        match unsafe { libloading::Library::new(n) } { Ok(l) => return Ok(l), Err(e) => last = e.to_string() }
    }
    Err(format!("{}: {last}", names.join(" / ")))
}

impl Gbm {
    fn load() -> Result<Gbm, String> {
        let lib = open_lib(&["libgbm.so.1", "libgbm.so"])?;
        unsafe {
            macro_rules! f { ($n:literal) => { *lib.get(concat!($n, "\0").as_bytes()).map_err(|e| format!("{}: {e}", $n))? } }
            Ok(Gbm {
                create_device: f!("gbm_create_device"),
                surface_create: f!("gbm_surface_create"),
                lock_front: f!("gbm_surface_lock_front_buffer"),
                release: f!("gbm_surface_release_buffer"),
                bo_handle: f!("gbm_bo_get_handle"),
                bo_stride: f!("gbm_bo_get_stride"),
                bo_width: f!("gbm_bo_get_width"),
                bo_height: f!("gbm_bo_get_height"),
                _lib: lib,
            })
        }
    }
}

struct BoBuf { w: u32, h: u32, pitch: u32, handle: u32 }
impl drm::buffer::Buffer for BoBuf {
    fn size(&self) -> (u32, u32) { (self.w, self.h) }
    fn format(&self) -> drm::buffer::DrmFourcc { drm::buffer::DrmFourcc::Xrgb8888 }
    fn pitch(&self) -> u32 { self.pitch }
    fn handle(&self) -> drm::buffer::Handle { drm::control::from_u32(self.handle).expect("handle do buffer") }
}

// ---------------------------------------------------------------- evdev

mod ev {
    pub const EV_KEY: u16 = 1;
    pub const EV_ABS: u16 = 3;
    pub const EV_SW: u16 = 5;
    pub const SW_HEADPHONE_INSERT: u16 = 2;
    pub const SYN_DROPPED: u16 = 3;
    pub const EV_SYN: u16 = 0;
    const fn ioc(dir: u64, nr: u64, size: u64) -> u64 { (dir << 30) | (size << 16) | ((b'E' as u64) << 8) | nr }
    pub const fn eviocgname(len: u64) -> u64 { ioc(2, 0x06, len) }
    pub const fn eviocgbit(ev: u64, len: u64) -> u64 { ioc(2, 0x20 + ev, len) }
    pub const fn eviocgabs(abs: u64) -> u64 { ioc(2, 0x40 + abs, 24) }
    pub const fn eviocgsw(len: u64) -> u64 { ioc(2, 0x1b, len) }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct InputEvent { sec: i64, usec: i64, kind: u16, code: u16, value: i32 }

#[repr(C)]
#[derive(Default)]
struct AbsInfo { value: i32, min: i32, max: i32, fuzz: i32, flat: i32, res: i32 }

#[derive(PartialEq)]
enum DevKind { Pad(usize), Keys, Jack }

struct InDev {
    file: File,
    path: PathBuf,
    kind: DevKind,
    abs: Vec<(u16, i32, i32)>,
}

fn test_bit(bits: &[u8], n: usize) -> bool { bits.get(n / 8).is_some_and(|b| b & (1 << (n % 8)) != 0) }

fn pad_btn(code: u16) -> Option<Btn> {
    // posição física (padrão moderno): A = baixo, B = direita, X = esquerda, Y = cima
    Some(match code {
        0x130 => Btn::A, 0x131 => Btn::B, 0x133 => Btn::Y, 0x134 => Btn::X,
        0x136 => Btn::L1, 0x137 => Btn::R1, 0x138 => Btn::L2, 0x139 => Btn::R2,
        0x13a => Btn::Select, 0x13b => Btn::Start, 0x13c => Btn::Guide,
        0x13d => Btn::L3, 0x13e => Btn::R3,
        0x220 => Btn::Up, 0x221 => Btn::Down, 0x222 => Btn::Left, 0x223 => Btn::Right,
        _ => return None,
    })
}

fn key_of(code: u16) -> Option<Key> {
    Some(match code {
        103 => Key::Up, 108 => Key::Down, 105 => Key::Left, 106 => Key::Right,
        28 | 96 => Key::Enter, 1 => Key::Escape, 14 => Key::Backspace, 15 => Key::Tab, 57 => Key::Space,
        59 => Key::F1, 87 => Key::F11,
        16 => Key::Char('q'), 18 => Key::Char('e'), 21 => Key::Char('y'), 42 | 54 => Key::Char('⇧'),
        _ => return None,
    })
}

const KEY_VOLUMEDOWN: u16 = 114;
const KEY_VOLUMEUP: u16 = 115;
const KEY_POWER: u16 = 116;

// ---------------------------------------------------------------- ALSA

struct Alsa {
    lib: libloading::Library,
}
type SndPcm = *mut c_void;

impl Alsa {
    fn load() -> Option<Alsa> { open_lib(&["libasound.so.2", "libasound.so"]).ok().map(|lib| Alsa { lib }) }

    /// Abre o mixer da placa padrão e chama `f` com (tabela de funções, mixer). Fecha no fim.
    fn with_mixer(&self, f: &mut dyn FnMut(&MixFns, *mut c_void)) {
        unsafe {
            let g = |n: &str| self.lib.get::<*const c_void>(n.as_bytes()).ok().map(|s| *s);
            macro_rules! t { ($n:literal) => { match g(concat!($n, "\0")) { Some(p) => std::mem::transmute(p), None => return } } }
            let m = MixFns {
                open: t!("snd_mixer_open"), attach: t!("snd_mixer_attach"), reg: t!("snd_mixer_selem_register"), load: t!("snd_mixer_load"),
                first: t!("snd_mixer_first_elem"), next: t!("snd_mixer_elem_next"), name: t!("snd_mixer_selem_get_name"),
                has_vol: t!("snd_mixer_selem_has_playback_volume"), range: t!("snd_mixer_selem_get_playback_volume_range"),
                set_vol: t!("snd_mixer_selem_set_playback_volume_all"),
                is_enum: t!("snd_mixer_selem_is_enumerated"), enum_items: t!("snd_mixer_selem_get_enum_items"),
                enum_name: t!("snd_mixer_selem_get_enum_item_name"), set_enum: t!("snd_mixer_selem_set_enum_item"),
                has_sw: t!("snd_mixer_selem_has_playback_switch"), set_sw: t!("snd_mixer_selem_set_playback_switch_all"),
                close: t!("snd_mixer_close"),
            };
            let mut mx: *mut c_void = std::ptr::null_mut();
            if (m.open)(&mut mx, 0) < 0 { return; }
            if (m.attach)(mx, c"default".as_ptr()) < 0 || (m.reg)(mx, std::ptr::null_mut(), std::ptr::null_mut()) < 0 || (m.load)(mx) < 0 { (m.close)(mx); return; }
            f(&m, mx);
            (m.close)(mx);
        }
    }

    fn elems(m: &MixFns, mx: *mut c_void) -> Vec<(String, *mut c_void)> {
        let mut v = Vec::new();
        unsafe {
            let mut e = (m.first)(mx);
            while !e.is_null() {
                let n = (m.name)(e);
                if !n.is_null() { v.push((CStr::from_ptr(n).to_string_lossy().into_owned(), e)); }
                e = (m.next)(e);
            }
        }
        v
    }

    /// Volume: passo em % (0 = só reaplica o valor salvo). Devolve o volume final.
    fn volume(&self, step: i64, saved: &std::path::Path) -> i64 {
        let mut pct: i64 = std::fs::read_to_string(saved).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(70);
        pct = (pct + step * 5).clamp(0, 100);
        self.with_mixer(&mut |m, mx| unsafe {
            let els = Self::elems(m, mx);
            // o controle principal: Master/Playback/DAC/Speaker, nessa ordem; senão o primeiro com volume
            let pick = ["Master", "Playback", "DAC", "Speaker", "PCM"].iter()
                .find_map(|w| els.iter().find(|(n, e)| n == w && (m.has_vol)(*e) != 0))
                .or_else(|| els.iter().find(|(_, e)| (m.has_vol)(*e) != 0));
            if let Some((_, e)) = pick {
                let (mut lo, mut hi) = (0i64, 0i64);
                (m.range)(*e, &mut lo, &mut hi);
                (m.set_vol)(*e, lo + (hi - lo) * pct / 100);
                if (m.has_sw)(*e) != 0 { (m.set_sw)(*e, (pct > 0) as c_int); }
            }
        });
        let _ = std::fs::write(saved, pct.to_string());
        pct
    }

    /// Escolhe a saída (alto-falante ou fone) no controle de rota da placa, quando existe.
    fn set_path(&self, ctl: &str, item: &str, spk_switch: Option<(&str, bool)>) {
        self.with_mixer(&mut |m, mx| unsafe {
            for (n, e) in Self::elems(m, mx) {
                if n == ctl && (m.is_enum)(e) != 0 {
                    let cnt = (m.enum_items)(e);
                    for i in 0..cnt.max(0) {
                        let mut b = [0 as c_char; 64];
                        (m.enum_name)(e, i as c_uint, b.len(), b.as_mut_ptr());
                        if CStr::from_ptr(b.as_ptr()).to_string_lossy() == item { (m.set_enum)(e, 0, i as c_uint); }
                    }
                }
                if let Some((sw, on)) = spk_switch { if n == sw && (m.has_sw)(e) != 0 { (m.set_sw)(e, on as c_int); } }
            }
        });
    }
}

struct MixFns {
    open: unsafe extern "C" fn(*mut *mut c_void, c_int) -> c_int,
    attach: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int,
    reg: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> c_int,
    load: unsafe extern "C" fn(*mut c_void) -> c_int,
    first: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    next: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    name: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    has_vol: unsafe extern "C" fn(*mut c_void) -> c_int,
    range: unsafe extern "C" fn(*mut c_void, *mut i64, *mut i64) -> c_int,
    set_vol: unsafe extern "C" fn(*mut c_void, i64) -> c_int,
    is_enum: unsafe extern "C" fn(*mut c_void) -> c_int,
    enum_items: unsafe extern "C" fn(*mut c_void) -> c_int,
    enum_name: unsafe extern "C" fn(*mut c_void, c_uint, usize, *mut c_char) -> c_int,
    set_enum: unsafe extern "C" fn(*mut c_void, c_int, c_uint) -> c_int,
    has_sw: unsafe extern "C" fn(*mut c_void) -> c_int,
    set_sw: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
    close: unsafe extern "C" fn(*mut c_void) -> c_int,
}

/// Saída de som por modelo (tirado das regras por aparelho do Arch R).
struct AudioProfile { ctl: String, spk: String, hp: String, hp_in_value: i32, spk_switch: Option<String> }

fn audio_profile() -> AudioProfile {
    let dt = |p: &str| std::fs::read(format!("/proc/device-tree/{p}")).ok().map(|b| String::from_utf8_lossy(&b).trim_end_matches('\0').to_string());
    let model = dt("model").unwrap_or_default();
    let node_on = |n: &str| dt(&format!("{n}/compatible")).is_some() && dt(&format!("{n}/status")).map(|s| s == "okay" || s == "ok").unwrap_or(true);
    let mut p = AudioProfile { ctl: "Playback Path".into(), spk: "SPK".into(), hp: "HP".into(), hp_in_value: 0, spk_switch: None };
    match model.as_str() {
        // no R36S original e no R33S a placa tem os nomes trocados
        "Game Console R36S" | "Game Console R33S" => { p.spk = "HP".into(); p.hp = "SPK".into(); }
        "R36S Clone" => { p.hp_in_value = 1; if node_on("rk817-sound-amplified") { p.spk = "HP".into(); } }
        _ => {}
    }
    // ajuste manual: SING_SOM="controle;alto-falante;fone;valor-do-fone-plugado"
    if let Ok(v) = std::env::var("SING_SOM") {
        let f: Vec<&str> = v.split(';').collect();
        if f.len() >= 3 { p.ctl = f[0].into(); p.spk = f[1].into(); p.hp = f[2].into(); }
        if let Some(x) = f.get(3).and_then(|x| x.parse().ok()) { p.hp_in_value = x; }
    }
    p
}

struct AudioOut { stop: Arc<AtomicBool>, paused: Arc<AtomicBool>, th: Option<std::thread::JoinHandle<()>> }

impl Drop for AudioOut {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.th.take() { let _ = t.join(); }
    }
}

fn start_audio(ring: Arc<crate::audio::Ring>, rate: u32) -> Option<AudioOut> {
    let alsa = Alsa::load()?;
    type Open = unsafe extern "C" fn(*mut SndPcm, *const c_char, c_int, c_int) -> c_int;
    type SetP = unsafe extern "C" fn(SndPcm, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int;
    type Write = unsafe extern "C" fn(SndPcm, *const c_void, std::ffi::c_ulong) -> std::ffi::c_long;
    type Recover = unsafe extern "C" fn(SndPcm, c_int, c_int) -> c_int;
    type Close = unsafe extern "C" fn(SndPcm) -> c_int;
    let (open, setp, write, recover, close): (Open, SetP, Write, Recover, Close) = unsafe {
        (
            *alsa.lib.get(b"snd_pcm_open\0").ok()?, *alsa.lib.get(b"snd_pcm_set_params\0").ok()?,
            *alsa.lib.get(b"snd_pcm_writei\0").ok()?, *alsa.lib.get(b"snd_pcm_recover\0").ok()?,
            *alsa.lib.get(b"snd_pcm_close\0").ok()?,
        )
    };
    let dev = std::env::var("SING_ALSA").unwrap_or_else(|_| "default".into());
    let cdev = CString::new(dev.clone()).ok()?;
    let mut pcm: SndPcm = std::ptr::null_mut();
    // SND_PCM_STREAM_PLAYBACK=0, SND_PCM_FORMAT_S16_LE=2, SND_PCM_ACCESS_RW_INTERLEAVED=3; 40 ms de buffer
    unsafe {
        if open(&mut pcm, cdev.as_ptr(), 0, 0) < 0 { log_line(&format!("áudio: não abri {dev}")); return None; }
        if setp(pcm, 2, 3, 2, rate, 1, 40_000) < 0 { close(pcm); log_line("áudio: formato recusado"); return None; }
    }
    let stop = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));
    let (s2, p2) = (stop.clone(), paused.clone());
    let pcm_addr = pcm as usize;
    let th = std::thread::Builder::new().name("som".into()).spawn(move || {
        let _keep = alsa;
        let pcm = pcm_addr as SndPcm;
        // 256 quadros por escrita: ~5 ms a 48 kHz
        let mut buf = vec![0i16; 256 * 2];
        while !s2.load(Ordering::Acquire) {
            if p2.load(Ordering::Acquire) { buf.fill(0); } else { ring.pull(&mut buf); }
            let n = unsafe { write(pcm, buf.as_ptr() as *const c_void, 256) };
            if n < 0 { unsafe { recover(pcm, n as c_int, 1); } }
        }
        unsafe { close(pcm); }
    }).ok()?;
    log_line(&format!("áudio: ALSA {dev}, {rate} Hz"));
    Some(AudioOut { stop, paused, th: Some(th) })
}

// ---------------------------------------------------------------- ajustes de CPU/GPU

/// Governadores do kernel: econômico na central, desempenho no jogo. Só escreve se existir.
fn set_perf(game: bool) {
    if std::env::var_os("SING_SEM_GOVERNADOR").is_some() { return; }
    let w = |p: &str, v: &str| { let _ = std::fs::write(p, v); };
    let cpu = "/sys/devices/system/cpu/cpufreq/policy0";
    if game {
        w(&format!("{cpu}/scaling_governor"), "performance");
    } else {
        w(&format!("{cpu}/scaling_governor"), "schedutil");
    }
    if let Ok(rd) = std::fs::read_dir("/sys/class/devfreq") {
        for e in rd.flatten() {
            let p = e.path();
            let name = std::fs::read_to_string(p.join("name")).unwrap_or_default();
            let is_gpu = name.contains("gpu") || p.to_string_lossy().contains("gpu");
            let is_dmc = name.contains("dmc") || p.to_string_lossy().contains("dmc");
            if is_gpu || is_dmc {
                let g = if game { "performance" } else { "simple_ondemand" };
                let _ = std::fs::write(p.join("governor"), g);
            }
        }
    }
}

// ---------------------------------------------------------------- Plat

static TEXTO: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub struct Plat {
    card: Card,
    gbm: Gbm,
    #[allow(dead_code)]
    gbm_dev: *mut c_void,
    gbm_surf: *mut c_void,
    crtc: crtc::Handle,
    conn: connector::Handle,
    mode: Mode,
    crtc_set: bool,
    fbs: HashMap<usize, framebuffer::Handle>,
    shown_bo: *mut c_void,
    flip_bo: *mut c_void,
    flip_pending: bool,
    swap_n: u32,
    egl: egl::DynamicInstance<egl::EGL1_4>,
    dpy: egl::Display,
    cfg: egl::Config,
    ctx: egl::Context,
    surf: egl::Surface,
    core: Option<(egl::Context, Option<egl::Surface>)>,
    core_current: bool,
    gl: Rc<glow::Context>,
    gles: Option<libloading::Library>,
    /// rotação da tela (0, 90, 180, 270): a interface desenha num FBO e a troca gira
    rot: u32,
    rot_fbo: Option<(glow::Framebuffer, glow::Texture, glow::Program, glow::Buffer)>,
    w: i32,
    h: i32,
    devs: Vec<InDev>,
    inotify: Option<File>,
    pads: [PadState; MAX_PADS],
    pub paths: Paths,
    game_args: Option<Vec<String>>,
    pending_launch: Option<Vec<String>>,
    pending: VecDeque<Ev>,
    start: Instant,
    audio: Option<AudioOut>,
    alsa_mixer: Option<Alsa>,
    /// estado da chave do fone (valor cru do kernel), quando muda
    jack: Option<i32>,
    audio_prof: AudioProfile,
    redraw: bool,
    pub frames_limit: Option<u64>,
    pub screenshot: Option<PathBuf>,
    frame_no: u64,
}

fn dirs() -> Paths {
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let home = env("HOME").unwrap_or_else(|| PathBuf::from("/tmp"));
    let data = env("SING_DADOS").unwrap_or_else(|| home.join(".local/share/sing-arcade"));
    let user = env("SING_USUARIO").unwrap_or_else(|| data.clone());
    let _ = std::fs::create_dir_all(&data);
    Paths {
        bundled_cores: env("SING_NUCLEOS").unwrap_or_else(|| exe_dir.join("nucleos")),
        cache: env("SING_CACHE").unwrap_or_else(std::env::temp_dir),
        user,
        data,
    }
}

impl Plat {
    pub fn size(&self) -> (i32, i32) { (self.w, self.h) }
    /// Telas pequenas (3,5" a 4,5"): a interface é pensada em pixels de 640x480.
    pub fn density(&self) -> f32 { std::env::var("SING_DENSIDADE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0) }
    pub fn insets(&self) -> [f32; 4] { [0.0; 4] }
    pub fn now(&self) -> f64 { self.start.elapsed().as_secs_f64() }
    pub fn gl(&self) -> Rc<glow::Context> { self.gl.clone() }
    pub fn gl_es(&self) -> bool { true }
    pub fn default_fbo(&self) -> Option<glow::Framebuffer> { self.rot_fbo.as_ref().map(|r| r.0) }

    pub fn swap(&mut self) {
        if let (Some(path), Some(n)) = (self.screenshot.clone(), self.frames_limit) {
            if self.frame_no + 4 >= n { crate::shot::save(&self.gl, self.size(), &path); }
        }
        if self.rot != 0 { self.draw_rotated(); }
        let _ = self.egl.swap_buffers(self.dpy, self.surf);
        self.present();
    }

    fn present(&mut self) {
        // espera a troca anterior (vsync); com intervalo 0 não espera: descarta o quadro se a tela ainda não pegou o anterior
        if self.flip_pending {
            let wait = self.swap_n > 0;
            if !self.wait_flip(wait) {
                let bo = unsafe { (self.gbm.lock_front)(self.gbm_surf) };
                if !bo.is_null() { unsafe { (self.gbm.release)(self.gbm_surf, bo) }; }
                return;
            }
        }
        let bo = unsafe { (self.gbm.lock_front)(self.gbm_surf) };
        if bo.is_null() { return; }
        let fb = match self.fb_for(bo) { Some(f) => f, None => { unsafe { (self.gbm.release)(self.gbm_surf, bo) }; return; } };
        if !self.crtc_set {
            if let Err(e) = self.card.set_crtc(self.crtc, Some(fb), (0, 0), &[self.conn], Some(self.mode)) { log_line(&format!("tela: set_crtc falhou: {e}")); }
            self.crtc_set = true;
            if !self.shown_bo.is_null() { unsafe { (self.gbm.release)(self.gbm_surf, self.shown_bo) }; }
            self.shown_bo = bo;
            return;
        }
        match self.card.page_flip(self.crtc, fb, PageFlipFlags::EVENT, None) {
            Ok(()) => { self.flip_bo = bo; self.flip_pending = true; }
            Err(e) => {
                // alguns drivers recusam a troca sem a tela estar "ligada": volta para set_crtc
                log_line(&format!("tela: page_flip falhou ({e}); usando set_crtc"));
                let _ = self.card.set_crtc(self.crtc, Some(fb), (0, 0), &[self.conn], Some(self.mode));
                if !self.shown_bo.is_null() { unsafe { (self.gbm.release)(self.gbm_surf, self.shown_bo) }; }
                self.shown_bo = bo;
            }
        }
    }

    /// true quando a troca pendente terminou.
    fn wait_flip(&mut self, block: bool) -> bool {
        while self.flip_pending {
            if !block {
                let mut pfd = libc::pollfd { fd: self.card.0.as_raw_fd(), events: libc::POLLIN, revents: 0 };
                if unsafe { libc::poll(&mut pfd, 1, 0) } <= 0 { return false; }
            }
            match self.card.receive_events() {
                Ok(evs) => for e in evs {
                    if let drm::control::Event::PageFlip(_) = e {
                        self.flip_pending = false;
                        if !self.shown_bo.is_null() { unsafe { (self.gbm.release)(self.gbm_surf, self.shown_bo) }; }
                        self.shown_bo = self.flip_bo;
                        self.flip_bo = std::ptr::null_mut();
                    }
                },
                Err(_) => { self.flip_pending = false; }
            }
        }
        true
    }

    fn fb_for(&mut self, bo: *mut c_void) -> Option<framebuffer::Handle> {
        if let Some(f) = self.fbs.get(&(bo as usize)) { return Some(*f); }
        let b = unsafe {
            BoBuf { w: (self.gbm.bo_width)(bo), h: (self.gbm.bo_height)(bo), pitch: (self.gbm.bo_stride)(bo), handle: (self.gbm.bo_handle)(bo) as u32 }
        };
        match self.card.add_framebuffer(&b, 24, 32) {
            Ok(f) => { self.fbs.insert(bo as usize, f); Some(f) }
            Err(e) => { log_line(&format!("tela: add_framebuffer falhou: {e}")); None }
        }
    }

    pub fn swap_interval(&mut self, n: u32) { self.swap_n = n; }
    pub fn refresh_rate(&self) -> f32 { self.mode.vrefresh().max(1) as f32 }
    pub fn set_frame_rate(&mut self, _hz: f32) {}

    pub fn gl_core_create(&mut self, context_type: u32, _major: u32, _minor: u32) -> bool {
        use sing_libretro::ffi::*;
        if !matches!(context_type, HW_OPENGLES2 | HW_OPENGLES3 | HW_OPENGLES_VERSION) { return false; }
        if self.core.is_some() { self.gl_use_core(true); return true; }
        let ver = if context_type == HW_OPENGLES2 { 2 } else { 3 };
        let c = match self.egl.create_context(self.dpy, self.cfg, Some(self.ctx), &[egl::CONTEXT_CLIENT_VERSION, ver, egl::NONE]) {
            Ok(c) => c,
            Err(_) => match self.egl.create_context(self.dpy, self.cfg, Some(self.ctx), &[egl::CONTEXT_CLIENT_VERSION, 2, egl::NONE]) { Ok(c) => c, Err(_) => return false },
        };
        // sem superfície própria (surfaceless) quando o driver deixa; senão um pbuffer de 1x1
        let s = self.egl.create_pbuffer_surface(self.dpy, self.cfg, &[egl::WIDTH, 1, egl::HEIGHT, 1, egl::NONE]).ok();
        self.core = Some((c, s));
        self.gl_use_core(true);
        self.core_current
    }
    pub fn gl_use_core(&mut self, on: bool) {
        if on {
            if let Some((c, s)) = self.core {
                let ok = self.egl.make_current(self.dpy, s, s, Some(c)).is_ok() || self.egl.make_current(self.dpy, Some(self.surf), Some(self.surf), Some(c)).is_ok();
                self.core_current = ok;
            }
        } else if self.core_current {
            let _ = self.egl.make_current(self.dpy, Some(self.surf), Some(self.surf), Some(self.ctx));
            self.core_current = false;
        }
    }
    pub fn gl_proc(&self, name: &CStr) -> *const c_void {
        if let Some(f) = self.egl.get_proc_address(name.to_str().unwrap_or("")) { return f as *const c_void; }
        if let Some(l) = &self.gles {
            unsafe { if let Ok(f) = l.get::<*const c_void>(name.to_bytes_with_nul()) { return *f; } }
        }
        std::ptr::null()
    }

    pub fn pad(&self, i: usize) -> &PadState { &self.pads[i.min(MAX_PADS - 1)] }
    pub fn rumble(&mut self, _pad: usize, _strong: f32, _weak: f32) {}
    pub fn vibrate(&mut self, _ms: i32) {}
    pub fn has_storage_access(&self) -> bool { true }
    pub fn request_storage_access(&mut self) {}
    pub fn is_touch_device(&self) -> bool { false }
    pub fn font(&self, name: &str) -> Option<&'static [u8]> { crate::fonts::get(name) }

    pub fn open_audio(&mut self, ring: Arc<crate::audio::Ring>) -> Option<u32> {
        let rate = std::env::var("SING_ALSA_HZ").ok().and_then(|s| s.parse().ok()).unwrap_or(48_000);
        self.audio = Some(start_audio(ring, rate)?);
        Some(rate)
    }
    pub fn audio_pause(&mut self, p: bool) { if let Some(a) = &self.audio { a.paused.store(p, Ordering::Release); } }
    pub fn close_audio(&mut self) { self.audio = None; }

    pub fn launch_game(&mut self, args: Vec<String>) { self.pending_launch = Some(args); }
    /// Port: o sing-init roda o script depois que a central sair, e a reabre com --voltou.
    pub fn launch_port(&mut self, script: &str) {
        let _ = std::fs::create_dir_all("/run/sing");
        if std::fs::write("/run/sing/port", script).is_ok() { self.pending_launch = Some(vec!["--port".into()]); }
    }
    pub fn game_args(&self) -> Option<&[String]> { self.game_args.as_deref() }
    pub fn return_to_central(&mut self, result_json: &str) {
        let _ = std::fs::write(self.paths.data.join("ultimo-jogo.json"), result_json);
        self.pending_launch = Some(vec!["--voltou".into()]);
    }
    pub fn launch_result(&mut self) -> Option<String> {
        if !std::env::args().any(|a| a == "--voltou") { return None; }
        let p = self.paths.data.join("ultimo-jogo.json");
        let r = std::fs::read_to_string(&p).ok();
        let _ = std::fs::remove_file(p);
        r
    }
    /// No Sing OS quem instala é o initramfs, ao ligar.
    pub fn install_update(&mut self, _path: &str) {}
    /// Emuladores externos (só o Android pergunta ao sistema; no PC a central procura o executável).
    pub fn pacotes_instalados(&mut self, _nomes: &[String]) -> Vec<String> { Vec::new() }
    pub fn abrir_emulador(&mut self, _p: &crate::externos::PedidoAndroid) -> bool { false }
    pub fn pacote_do_apk(&mut self, _apk: &str) -> Option<String> { None }
    pub fn open_url(&self, _url: &str) {}
    /// Sem lojas nem apps no portátil: os jogos são ROMs e ports.
    pub fn abrir_nativo(&mut self, _alvo: &str) {}
    pub fn jogos_instalados(&mut self, _capas: &std::path::Path) -> Vec<crate::instalados::Achado> { Vec::new() }
    pub fn toggle_fullscreen(&mut self) {}
    pub fn user_dir(&self) -> PathBuf { self.paths.user.clone() }
    pub fn take_redraw(&mut self) -> bool { std::mem::take(&mut self.redraw) }
    /// Sincronização aberta/fechada (só o Android precisa pedir algo ao sistema).
    pub fn rede_local(&mut self, _on: bool) {}
    /// Sem diálogo de pastas no portátil: as ROMs ficam no cartão (pasta roms/ da partição de dados).
    pub fn pick_folder(&mut self) {}
    // Sem teclado no portátil: nome de perfil vira o sugerido (ou "Jogador N"); conta do
    // RetroAchievements e chave do GitHub entram por arquivo no cartão.
    pub fn ask_text(&mut self, _title: &str, initial: &str) {
        let n = if initial.is_empty() { format!("Jogador {}", (self.now() as u32 % 90) + 10) } else { initial.to_string() };
        *TEXTO.lock().unwrap() = Some(n);
        self.redraw = true;
    }
    pub fn take_text(&mut self) -> Option<String> { TEXTO.lock().unwrap().take() }
    pub fn ask_login(&mut self) {}
    pub fn take_login(&mut self) -> Option<(String, String)> { None }
    pub fn last_game_exit(&mut self, _since_ms: i64) -> Option<String> { None }
    pub fn take_picked_folder(&mut self) -> Option<String> { None }
    pub fn device_info(&self) -> crate::device::RawDevice {
        let mut d = crate::device::desktop_raw(&self.gl);
        if let Ok(m) = std::fs::read_to_string("/proc/device-tree/model") {
            let m = m.trim_end_matches('\0').trim().to_string();
            if !m.is_empty() { d.model = m; }
        }
        if let Ok(c) = std::fs::read("/proc/device-tree/compatible") {
            for part in c.split(|b| *b == 0) {
                let s = String::from_utf8_lossy(part);
                if let Some(soc) = s.strip_prefix("rockchip,") { d.soc = soc.to_uppercase(); }
            }
        }
        d
    }

    /// Alto-falante ou fone, conforme a chave do fone (sem chave: alto-falante).
    fn apply_audio_route(&mut self) {
        let Some(v) = self.jack.take() else { return };
        let Some(m) = &self.alsa_mixer else { return };
        let hp = v != i32::MIN && v == self.audio_prof.hp_in_value;
        let pr = &self.audio_prof;
        let item = if hp { pr.hp.clone() } else { pr.spk.clone() };
        m.set_path(&pr.ctl, &item, pr.spk_switch.as_deref().map(|s| (s, !hp)));
        log_line(&format!("som: saída {} ({item})", if hp { "fone" } else { "alto-falante" }));
    }

    // ------------------------------------------------ entrada

    fn scan_inputs(&mut self) {
        let Ok(rd) = std::fs::read_dir("/dev/input") else { return };
        let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("event"))).collect();
        paths.sort();
        for p in paths {
            if self.devs.iter().any(|d| d.path == p) { continue; }
            self.open_input(p);
        }
    }

    fn open_input(&mut self, path: PathBuf) {
        use std::os::unix::fs::OpenOptionsExt;
        let Ok(file) = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC).open(&path) else { return };
        let fd = file.as_raw_fd();
        let mut name = [0u8; 128];
        unsafe { libc::ioctl(fd, ev::eviocgname(name.len() as u64) as _, name.as_mut_ptr()); }
        let name = CStr::from_bytes_until_nul(&name).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
        let mut keys = [0u8; 0x300 / 8];
        unsafe { libc::ioctl(fd, ev::eviocgbit(ev::EV_KEY as u64, keys.len() as u64) as _, keys.as_mut_ptr()); }
        let mut absb = [0u8; 8];
        unsafe { libc::ioctl(fd, ev::eviocgbit(ev::EV_ABS as u64, absb.len() as u64) as _, absb.as_mut_ptr()); }
        let is_pad = test_bit(&keys, 0x130) || test_bit(&keys, 0x220) || test_bit(&keys, 0x120) || (test_bit(&absb, 0) && test_bit(&absb, 1) && !test_bit(&keys, 0x110));
        let mut swb = [0u8; 2];
        unsafe { libc::ioctl(fd, ev::eviocgbit(ev::EV_SW as u64, swb.len() as u64) as _, swb.as_mut_ptr()); }
        let is_jack = test_bit(&swb, ev::SW_HEADPHONE_INSERT as usize);
        let is_keys = test_bit(&keys, 28) || test_bit(&keys, KEY_POWER as usize) || test_bit(&keys, KEY_VOLUMEUP as usize);
        let mut abs = Vec::new();
        for a in [0u16, 1, 2, 3, 4, 5, 9, 10, 0x10, 0x11] {
            if test_bit(&absb, a as usize) {
                let mut ai = AbsInfo::default();
                if unsafe { libc::ioctl(fd, ev::eviocgabs(a as u64) as _, &mut ai) } >= 0 { abs.push((a, ai.min, ai.max)); }
            }
        }
        let kind = if is_pad {
            let Some(slot) = (0..MAX_PADS).find(|i| !self.pads[*i].connected) else { return };
            self.pads[slot] = PadState { connected: true, name: name.clone(), ..Default::default() };
            self.pending.push_back(Ev::PadAdded { pad: slot });
            DevKind::Pad(slot)
        } else if is_keys {
            DevKind::Keys
        } else if is_jack {
            let mut st = [0u8; 2];
            unsafe { libc::ioctl(fd, ev::eviocgsw(st.len() as u64) as _, st.as_mut_ptr()); }
            self.jack = Some(test_bit(&st, ev::SW_HEADPHONE_INSERT as usize) as i32);
            DevKind::Jack
        } else {
            return;
        };
        log_line(&format!("entrada: {} \"{name}\" ({})", path.display(), if is_pad { "controle" } else if is_jack { "fone" } else { "teclas" }));
        self.devs.push(InDev { file, path, kind, abs });
    }

    fn read_inputs(&mut self) {
        let mut gone = Vec::new();
        let mut buf = [InputEvent::default(); 64];
        for (i, d) in self.devs.iter_mut().enumerate() {
            loop {
                let n = unsafe { libc::read(d.file.as_raw_fd(), buf.as_mut_ptr() as *mut c_void, std::mem::size_of_val(&buf)) };
                if n <= 0 {
                    if n < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ENODEV) { gone.push(i); }
                    break;
                }
                let cnt = n as usize / std::mem::size_of::<InputEvent>();
                for e in &buf[..cnt] {
                    if e.kind == ev::EV_SW && e.code == ev::SW_HEADPHONE_INSERT { self.jack = Some(e.value); continue; }
                    Self::handle_ev(&mut self.pending, &mut self.pads, d, e);
                }
            }
        }
        for i in gone.into_iter().rev() {
            let d = self.devs.remove(i);
            if let DevKind::Pad(s) = d.kind {
                self.pads[s] = PadState::default();
                self.pending.push_back(Ev::PadRemoved { pad: s });
            }
        }
    }

    fn handle_ev(pending: &mut VecDeque<Ev>, pads: &mut [PadState; MAX_PADS], d: &InDev, e: &InputEvent) {
        match (e.kind, &d.kind) {
            (ev::EV_KEY, DevKind::Pad(slot)) => {
                let slot = *slot;
                if let Some(b) = pad_btn(e.code) {
                    if e.value == 2 { return; }
                    let down = e.value != 0;
                    pads[slot].btn[b as usize] = down;
                    pending.push_back(if down { Ev::PadDown { pad: slot, btn: b } } else { Ev::PadUp { pad: slot, btn: b } });
                } else if e.value == 1 && (e.code == KEY_VOLUMEUP || e.code == KEY_VOLUMEDOWN) {
                    pending.push_back(Ev::Key { key: Key::Char(if e.code == KEY_VOLUMEUP { '+' } else { '-' }), down: true, repeat: false });
                }
            }
            (ev::EV_ABS, DevKind::Pad(slot)) => {
                let slot = *slot;
                let Some(&(_, mn, mx)) = d.abs.iter().find(|a| a.0 == e.code) else { return };
                match e.code {
                    0x10 | 0x11 => {
                        // cruz digital como eixo (controles USB)
                        let (neg, pos) = if e.code == 0x10 { (Btn::Left, Btn::Right) } else { (Btn::Up, Btn::Down) };
                        for (b, on) in [(neg, e.value < 0), (pos, e.value > 0)] {
                            if pads[slot].btn[b as usize] != on {
                                pads[slot].btn[b as usize] = on;
                                pending.push_back(if on { Ev::PadDown { pad: slot, btn: b } } else { Ev::PadUp { pad: slot, btn: b } });
                            }
                        }
                    }
                    _ => {
                        let span = (mx - mn).max(1) as f32;
                        let (ax, v) = match e.code {
                            0 => (AX_LX, (e.value - mn) as f32 / span * 2.0 - 1.0),
                            1 => (AX_LY, (e.value - mn) as f32 / span * 2.0 - 1.0),
                            3 => (AX_RX, (e.value - mn) as f32 / span * 2.0 - 1.0),
                            4 => (AX_RY, (e.value - mn) as f32 / span * 2.0 - 1.0),
                            2 | 10 => (AX_LT, (e.value - mn) as f32 / span),
                            5 | 9 => (AX_RT, (e.value - mn) as f32 / span),
                            _ => return,
                        };
                        let v = if v.abs() < 0.08 { 0.0 } else { v.clamp(-1.0, 1.0) };
                        if (pads[slot].axis[ax] - v).abs() > 0.004 {
                            pads[slot].axis[ax] = v;
                            pending.push_back(Ev::PadAxis { pad: slot, axis: ax, value: v });
                        }
                    }
                }
            }
            (ev::EV_KEY, DevKind::Keys) => {
                if e.code == KEY_POWER { if e.value == 1 { pending.push_back(Ev::Key { key: Key::Char('⏻'), down: true, repeat: false }); } return; }
                if e.code == KEY_VOLUMEUP || e.code == KEY_VOLUMEDOWN {
                    if e.value != 0 { pending.push_back(Ev::Key { key: Key::Char(if e.code == KEY_VOLUMEUP { '+' } else { '-' }), down: true, repeat: e.value == 2 }); }
                    return;
                }
                if let Some(k) = key_of(e.code) { pending.push_back(Ev::Key { key: k, down: e.value != 0, repeat: e.value == 2 }); }
            }
            (ev::EV_SYN, _) if e.code == ev::SYN_DROPPED => {}
            _ => {}
        }
    }

    fn poll_fds(&mut self, timeout: Option<Duration>) {
        let mut fds: Vec<libc::pollfd> = self.devs.iter().map(|d| libc::pollfd { fd: d.file.as_raw_fd(), events: libc::POLLIN, revents: 0 }).collect();
        if let Some(i) = &self.inotify { fds.push(libc::pollfd { fd: i.as_raw_fd(), events: libc::POLLIN, revents: 0 }); }
        let ms = match timeout { Some(t) => t.as_millis().min(i32::MAX as u128) as i32, None => -1 };
        let r = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, ms) };
        if r <= 0 { return; }
        if let Some(i) = &self.inotify {
            if fds.last().is_some_and(|f| f.revents != 0) {
                let mut b = [0u8; 4096];
                while unsafe { libc::read(i.as_raw_fd(), b.as_mut_ptr() as *mut c_void, b.len()) } > 0 {}
                // o nó aparece antes de ter permissão: dá um instante
                std::thread::sleep(Duration::from_millis(50));
                self.scan_inputs();
            }
        }
        self.read_inputs();
    }

    // ------------------------------------------------ rotação

    fn setup_rotation(&mut self) {
        let gl = self.gl.clone();
        let (pw, ph) = (self.mode.size().0 as i32, self.mode.size().1 as i32);
        unsafe {
            let tex = gl.create_texture().ok();
            let fbo = gl.create_framebuffer().ok();
            let (Some(tex), Some(fbo)) = (tex, fbo) else { self.rot = 0; return };
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA as i32, self.w, self.h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            let vs = "attribute vec2 p; attribute vec2 t; varying vec2 v; void main(){ v=t; gl_Position=vec4(p,0.0,1.0); }";
            let fs = "precision mediump float; varying vec2 v; uniform sampler2D s; void main(){ gl_FragColor=texture2D(s,v); }";
            let prog = gl.create_program().unwrap();
            for (k, src) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] {
                let sh = gl.create_shader(k).unwrap();
                gl.shader_source(sh, src);
                gl.compile_shader(sh);
                gl.attach_shader(prog, sh);
            }
            gl.bind_attrib_location(prog, 0, "p");
            gl.bind_attrib_location(prog, 1, "t");
            gl.link_program(prog);
            // cantos da tela física (x,y) e qual canto da textura cai em cada um
            let uv: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
            let k = match self.rot { 90 => [2, 0, 3, 1], 180 => [3, 2, 1, 0], 270 => [1, 3, 0, 2], _ => [0, 1, 2, 3] };
            let pos = [[-1.0f32, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]];
            let mut data = Vec::new();
            for i in 0..4 { data.extend_from_slice(&pos[i]); data.extend_from_slice(&uv[k[i]]); }
            let vb = gl.create_buffer().unwrap();
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vb));
            let bytes: Vec<u8> = data.iter().flat_map(|f| f.to_ne_bytes()).collect();
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes, glow::STATIC_DRAW);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            self.rot_fbo = Some((fbo, tex, prog, vb));
        }
        log_line(&format!("tela: rotação {}°, painel {pw}x{ph}, interface {}x{}", self.rot, self.w, self.h));
    }

    fn draw_rotated(&mut self) {
        let Some((_, tex, prog, vb)) = self.rot_fbo else { return };
        let gl = &self.gl;
        let (pw, ph) = (self.mode.size().0 as i32, self.mode.size().1 as i32);
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(0, 0, pw, ph);
            gl.disable(glow::BLEND);
            gl.disable(glow::SCISSOR_TEST);
            gl.use_program(Some(prog));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vb));
            gl.enable_vertex_attrib_array(0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 16, 0);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, 16, 8);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.use_program(None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.rot_fbo.as_ref().unwrap().0));
        }
    }
}

fn pick_output(card: &Card) -> Result<(connector::Handle, crtc::Handle, Mode), String> {
    let res = card.resource_handles().map_err(|e| format!("DRM sem recursos: {e}"))?;
    for &c in res.connectors() {
        let Ok(info) = card.get_connector(c, true) else { continue };
        if info.state() != connector::State::Connected || info.modes().is_empty() { continue; }
        let mode = *info.modes().iter().find(|m| m.mode_type().contains(drm::control::ModeTypeFlags::PREFERRED)).unwrap_or(&info.modes()[0]);
        let mut crtcs = Vec::new();
        if let Some(enc) = info.current_encoder().and_then(|e| card.get_encoder(e).ok()) {
            if let Some(cr) = enc.crtc() { crtcs.push(cr); }
        }
        for &e in info.encoders() {
            if let Ok(enc) = card.get_encoder(e) { crtcs.extend(res.filter_crtcs(enc.possible_crtcs())); }
        }
        if let Some(&cr) = crtcs.first() { return Ok((c, cr, mode)); }
    }
    Err("nenhuma tela conectada".into())
}

fn create_plat(game_args: Option<Vec<String>>) -> Result<Plat, String> {
    let dev = std::env::var("SING_DRM").unwrap_or_else(|_| {
        (0..4).map(|i| format!("/dev/dri/card{i}")).find(|p| std::path::Path::new(p).exists()).unwrap_or_else(|| "/dev/dri/card0".into())
    });
    let file = std::fs::OpenOptions::new().read(true).write(true).open(&dev).map_err(|e| format!("{dev}: {e}"))?;
    let card = Card(file);
    let (conn, crtc, mode) = pick_output(&card)?;
    let (pw, ph) = (mode.size().0 as i32, mode.size().1 as i32);
    let gbm = Gbm::load()?;
    let gbm_dev = unsafe { (gbm.create_device)(card.0.as_raw_fd()) };
    if gbm_dev.is_null() { return Err("gbm_create_device falhou".into()); }

    let egl = unsafe { egl::DynamicInstance::<egl::EGL1_4>::load_required_from_filename("libEGL.so.1") }
        .or_else(|_| unsafe { egl::DynamicInstance::<egl::EGL1_4>::load_required_from_filename("libEGL.so") })
        .map_err(|e| format!("libEGL: {e}"))?;
    let dpy = unsafe { egl.get_display(gbm_dev as egl::NativeDisplayType) }.ok_or("EGL sem display GBM")?;
    egl.initialize(dpy).map_err(|e| format!("eglInitialize: {e}"))?;
    egl.bind_api(egl::OPENGL_ES_API).map_err(|e| format!("eglBindAPI: {e}"))?;
    let attrs = [
        egl::SURFACE_TYPE, egl::WINDOW_BIT, egl::RENDERABLE_TYPE, egl::OPENGL_ES2_BIT,
        egl::RED_SIZE, 8, egl::GREEN_SIZE, 8, egl::BLUE_SIZE, 8, egl::DEPTH_SIZE, 0, egl::NONE,
    ];
    let mut cfgs = Vec::with_capacity(64);
    egl.choose_config(dpy, &attrs, &mut cfgs).map_err(|e| format!("eglChooseConfig: {e}"))?;
    let mut chosen = None;
    let mut fmt = GBM_FORMAT_XRGB8888;
    for want in [GBM_FORMAT_XRGB8888, GBM_FORMAT_ARGB8888] {
        if let Some(c) = cfgs.iter().find(|c| egl.get_config_attrib(dpy, **c, egl::NATIVE_VISUAL_ID).ok() == Some(want as i32)) { chosen = Some(*c); fmt = want; break; }
    }
    let cfg = chosen.or_else(|| cfgs.first().copied()).ok_or("nenhuma configuração EGL")?;
    let gbm_surf = unsafe { (gbm.surface_create)(gbm_dev, pw as u32, ph as u32, fmt, GBM_BO_USE_SCANOUT | GBM_BO_USE_RENDERING) };
    if gbm_surf.is_null() { return Err("gbm_surface_create falhou".into()); }
    let ctx = egl.create_context(dpy, cfg, None, &[egl::CONTEXT_CLIENT_VERSION, 3, egl::NONE])
        .or_else(|_| egl.create_context(dpy, cfg, None, &[egl::CONTEXT_CLIENT_VERSION, 2, egl::NONE]))
        .map_err(|e| format!("contexto GLES: {e}"))?;
    let surf = unsafe { egl.create_window_surface(dpy, cfg, gbm_surf as egl::NativeWindowType, None) }.map_err(|e| format!("superfície EGL: {e}"))?;
    egl.make_current(dpy, Some(surf), Some(surf), Some(ctx)).map_err(|e| format!("eglMakeCurrent: {e}"))?;
    let gles = open_lib(&["libGLESv2.so.2", "libGLESv2.so"]).ok();
    let gl = unsafe {
        glow::Context::from_loader_function_cstr(|s| {
            if let Some(f) = egl.get_proc_address(s.to_str().unwrap_or("")) { return f as *const c_void; }
            if let Some(l) = &gles { if let Ok(f) = l.get::<*const c_void>(s.to_bytes_with_nul()) { return *f; } }
            std::ptr::null()
        })
    };
    let renderer = unsafe { gl.get_parameter_string(glow::RENDERER) };
    log_line(&format!("tela: {dev} {pw}x{ph}@{}Hz, GL: {renderer}", mode.vrefresh()));

    let rot: u32 = std::env::var("SING_ROTACAO").ok().and_then(|s| s.parse().ok()).filter(|r| matches!(r, 90 | 180 | 270)).unwrap_or(0);
    let (w, h) = if rot == 90 || rot == 270 { (ph, pw) } else { (pw, ph) };

    let inotify = unsafe {
        let fd = libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC);
        if fd >= 0 && libc::inotify_add_watch(fd, c"/dev/input".as_ptr(), libc::IN_CREATE | libc::IN_DELETE | libc::IN_ATTRIB) >= 0 {
            use std::os::fd::FromRawFd;
            Some(File::from_raw_fd(fd))
        } else { None }
    };
    let mut p = Plat {
        card, gbm, gbm_dev, gbm_surf, crtc, conn, mode, crtc_set: false, fbs: HashMap::new(),
        shown_bo: std::ptr::null_mut(), flip_bo: std::ptr::null_mut(), flip_pending: false, swap_n: 1,
        egl, dpy, cfg, ctx, surf, core: None, core_current: false, gl: Rc::new(gl), gles,
        rot, rot_fbo: None, w, h, devs: Vec::new(), inotify, pads: Default::default(), paths: dirs(), game_args,
        pending_launch: None, pending: VecDeque::new(), start: Instant::now(), audio: None,
        alsa_mixer: Alsa::load(), jack: None, audio_prof: audio_profile(), redraw: true, frames_limit: None, screenshot: None, frame_no: 0,
    };
    if rot != 0 { p.setup_rotation(); }
    p.scan_inputs();
    if p.jack.is_none() { p.jack = Some(i32::MIN); }
    p.apply_audio_route();
    if let Some(m) = &p.alsa_mixer { m.volume(0, &p.paths.data.join("volume")); }
    Ok(p)
}

impl Drop for Plat {
    fn drop(&mut self) {
        let _ = self.wait_flip(true);
        for (_, fb) in self.fbs.drain() { let _ = self.card.destroy_framebuffer(fb); }
        let _ = self.egl.make_current(self.dpy, None, None, None);
        if let Some((c, s)) = self.core.take() {
            if let Some(s) = s { let _ = self.egl.destroy_surface(self.dpy, s); }
            let _ = self.egl.destroy_context(self.dpy, c);
        }
        let _ = self.egl.destroy_surface(self.dpy, self.surf);
        let _ = self.egl.destroy_context(self.dpy, self.ctx);
        let _ = self.egl.terminate(self.dpy);
    }
}

type MakeScreen = Box<dyn FnMut(&mut Plat) -> Box<dyn Screen>>;

pub fn run(mut make: MakeScreen) {
    sing_libretro::set_logger(log_line);
    let all: Vec<String> = std::env::args().skip(1).collect();
    let mut game_args: Option<Vec<String>> = None;
    let mut frames: Option<u64> = None;
    let mut shot: Option<PathBuf> = None;
    let mut i = 0;
    while i < all.len() {
        match all[i].as_str() {
            "--jogo" => { game_args = Some(all[i + 1..].to_vec()); break; }
            "--quadros" => { frames = all.get(i + 1).and_then(|s| s.parse().ok()); i += 1; }
            "--captura" => { shot = all.get(i + 1).map(PathBuf::from); i += 1; }
            _ => {}
        }
        i += 1;
    }
    set_perf(game_args.is_some());
    let mut p = match create_plat(game_args) {
        Ok(p) => p,
        Err(e) => { log_line(&format!("não deu para abrir a tela: {e}")); std::process::exit(2); }
    };
    p.frames_limit = frames;
    p.screenshot = shot;
    let mut screen = make(&mut p);
    p.pending.push_back(Ev::WindowReady);
    let mut flow = Flow::Poll;
    let mut n: u64 = 0;
    loop {
        let timeout = match flow {
            Flow::Poll => Some(Duration::ZERO),
            Flow::Wait(None) => None,
            Flow::Wait(Some(t)) => Some(Duration::from_secs_f64(t.max(0.0))),
            Flow::Exit => break,
        };
        // pendências já na fila: não dorme
        p.poll_fds(if p.pending.is_empty() { timeout } else { Some(Duration::ZERO) });
        if p.jack.is_some() { p.apply_audio_route(); }
        while let Some(e) = p.pending.pop_front() {
            if let Ev::Key { key: Key::Char('⏻'), .. } = e {
                // botão de energia: na central desliga (o sing-init cuida do resto); no jogo abre o menu
                if p.game_args.is_none() && std::path::Path::new("/run/sing").is_dir() {
                    let _ = std::fs::write("/run/sing/desligar", "");
                    flow = Flow::Exit;
                    break;
                }
                screen.event(&mut p, &Ev::Back);
                continue;
            }
            if let Ev::Key { key: Key::Char(c @ ('+' | '-')), .. } = e {
                if let Some(m) = &p.alsa_mixer { m.volume(if c == '+' { 1 } else { -1 }, &p.paths.data.join("volume")); }
                continue;
            }
            screen.event(&mut p, &e);
        }
        if flow == Flow::Exit { break; }
        p.frame_no = n;
        if p.frames_limit.is_some_and(|l| n + 6 >= l) { p.redraw = true; }
        flow = screen.frame(&mut p);
        n += 1;
        if let Some(l) = p.frames_limit {
            if n >= l {
                let (pss, rss) = read_mem_kb();
                println!("MEMORIA pss_kb={pss} rss_kb={rss} quadros={n}");
                flow = Flow::Exit;
            }
        }
        if p.pending_launch.is_some() { flow = Flow::Exit; }
    }
    let launch = p.pending_launch.take();
    drop(screen);
    p.close_audio();
    drop(p);
    // port: só sai; o sing-init vê /run/sing/port e cuida do resto
    if launch.as_ref().is_some_and(|a| a.first().map(|s| s.as_str()) == Some("--port")) { std::process::exit(0); }
    if let Some(args) = launch {
        // troca este processo pelo próximo (mesmo PID: o sing-init continua cuidando dele)
        use std::os::unix::process::CommandExt;
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("sing-arcade"));
        let mut cmd = std::process::Command::new(exe);
        if args.first().map(|s| s.as_str()) != Some("--voltou") { cmd.arg("--jogo"); }
        cmd.args(&args);
        let e = cmd.exec();
        log_line(&format!("não abri o próximo processo: {e}"));
        std::process::exit(3);
    }
}

pub fn c_string(s: &str) -> CString { CString::new(s).unwrap_or_default() }
