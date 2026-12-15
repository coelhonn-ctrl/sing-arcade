//! Carrega o núcleo libretro e responde às perguntas que ele faz ao frontend (environment).
//!
//! O libretro só conhece funções C globais, então existe um estado global (um núcleo por processo,
//! sempre na mesma thread). Quem desenha, toca o som e lê os controles é o `Frontend` da plataforma.
use crate::ffi::{self, env, *};
use crate::options::{cstr, Options};
use std::ffi::{c_char, c_uint, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub trait Frontend {
    fn video_frame(&mut self, data: *const c_void, w: u32, h: u32, pitch: usize, fmt: u32);
    fn audio(&mut self, interleaved: &[i16]);
    fn input_poll(&mut self);
    fn input_state(&mut self, port: u32, device: u32, index: u32, id: u32) -> i16;
    fn rumble(&mut self, _port: u32, _effect: u32, _strength: u16) -> bool { false }
    fn message(&mut self, _text: &str, _seconds: f32) {}
    fn hw_framebuffer(&mut self) -> usize { 0 }
    fn gl_proc(&mut self, _name: &CStr) -> *const c_void { std::ptr::null() }
    fn geometry_changed(&mut self) {}
    fn av_changed(&mut self) {}
}

pub struct HostState {
    pub core_path: CString,
    pub system_dir: CString,
    pub save_dir: CString,
    pub pixfmt: u32,
    pub rotation: u32,
    pub hw: Option<HwRenderCallback>,
    /// Contextos 3D aceitos: no celular só OpenGL ES; no PC, OpenGL e ES.
    pub hw_allowed: bool,
    pub gles_only: bool,
    pub opts: Options,
    pub av: SystemAvInfo,
    pub disk: Option<DiskControl>,
    pub frame_time: Option<FrameTimeCallback>,
    pub keyboard: Option<KeyboardFn>,
    pub audio_status: Option<unsafe extern "C" fn(bool, c_uint, bool)>,
    pub support_no_game: bool,
    pub shutdown: bool,
    pub fast_forward: bool,
    pub paused: bool,
    pub vsync_pacing: bool,
    pub display_hz: f32,
    /// `retro_memory_map` informado pelo núcleo (para as conquistas); nulo se não informou.
    pub memory_map: *const c_void,
    username: CString,
}

static mut HOST: *mut HostState = std::ptr::null_mut();
static mut FE: Option<*mut (dyn Frontend + 'static)> = None;
static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn host() -> &'static mut HostState {
    // SAFETY: o núcleo só chama de volta enquanto existe um `Core` vivo, na thread dele.
    unsafe { &mut *HOST }
}

fn fe() -> Option<&'static mut dyn Frontend> {
    unsafe { FE.map(|p| &mut *p) }
}

struct FeGuard;
impl Drop for FeGuard {
    fn drop(&mut self) { unsafe { FE = None; } }
}
fn enter(f: &mut dyn Frontend) -> FeGuard {
    let p: *mut dyn Frontend = f;
    unsafe { FE = Some(std::mem::transmute::<*mut dyn Frontend, *mut (dyn Frontend + 'static)>(p)); }
    FeGuard
}

fn now_us() -> i64 {
    START.get_or_init(Instant::now).elapsed().as_micros() as i64
}

extern "C" {
    fn sing_log_cb(level: i32, fmt: *const c_char, ...);
}

#[no_mangle]
extern "C" fn sing_log_rust(level: i32, msg: *const c_char) {
    let tag = ["debug", "info", "aviso", "erro"][level.clamp(0, 3) as usize];
    let m = unsafe { cstr(msg) };
    crate::log(&format!("[{tag}] {}", m.trim_end()));
}

unsafe extern "C" fn perf_time() -> i64 { now_us() }
unsafe extern "C" fn perf_counter() -> u64 { now_us() as u64 }
unsafe extern "C" fn perf_features() -> u64 {
    let mut f = 0u64;
    #[cfg(target_arch = "x86_64")]
    {
        if std::is_x86_feature_detected!("sse") { f |= 1 << 3; }
        if std::is_x86_feature_detected!("sse2") { f |= 1 << 4; }
        if std::is_x86_feature_detected!("sse3") { f |= 1 << 6; }
        if std::is_x86_feature_detected!("ssse3") { f |= 1 << 7; }
        if std::is_x86_feature_detected!("sse4.1") { f |= 1 << 8; }
        if std::is_x86_feature_detected!("sse4.2") { f |= 1 << 9; }
        if std::is_x86_feature_detected!("avx") { f |= 1 << 0; }
        if std::is_x86_feature_detected!("avx2") { f |= 1 << 1; }
    }
    #[cfg(target_arch = "aarch64")]
    { f |= 1 << 5; } // NEON
    f
}
unsafe extern "C" fn perf_noop(_c: *mut PerfCounter) {}
unsafe extern "C" fn perf_start(c: *mut PerfCounter) { (*c).call_cnt += 1; (*c).start = now_us() as u64; }
unsafe extern "C" fn perf_stop(c: *mut PerfCounter) { (*c).total += now_us() as u64 - (*c).start; }
unsafe extern "C" fn perf_log() {}

unsafe extern "C" fn rumble_cb(port: c_uint, effect: c_uint, strength: u16) -> bool {
    fe().map(|f| f.rumble(port, effect, strength)).unwrap_or(false)
}
unsafe extern "C" fn get_fb() -> usize { fe().map(|f| f.hw_framebuffer()).unwrap_or(0) }
unsafe extern "C" fn get_proc(sym: *const c_char) -> ProcAddress {
    if sym.is_null() { return None; }
    let p = fe().map(|f| f.gl_proc(CStr::from_ptr(sym))).unwrap_or(std::ptr::null());
    if p.is_null() { None } else { Some(std::mem::transmute::<*const c_void, unsafe extern "C" fn()>(p)) }
}
unsafe extern "C" fn video_cb(data: *const c_void, w: c_uint, h: c_uint, pitch: usize) {
    let fmt = host().pixfmt;
    if let Some(f) = fe() { f.video_frame(data, w, h, pitch, fmt); }
}
unsafe extern "C" fn audio_sample_cb(l: i16, r: i16) {
    if let Some(f) = fe() { f.audio(&[l, r]); }
}
unsafe extern "C" fn audio_batch_cb(data: *const i16, frames: usize) -> usize {
    if let Some(f) = fe() { f.audio(std::slice::from_raw_parts(data, frames * 2)); }
    frames
}
unsafe extern "C" fn input_poll_cb() { if let Some(f) = fe() { f.input_poll(); } }
unsafe extern "C" fn input_state_cb(port: c_uint, device: c_uint, index: c_uint, id: c_uint) -> i16 {
    fe().map(|f| f.input_state(port, device, index, id)).unwrap_or(0)
}

fn hw_supported(t: u32) -> bool {
    let h = host();
    let es = matches!(t, HW_OPENGLES2 | HW_OPENGLES3 | HW_OPENGLES_VERSION);
    if h.gles_only { es } else { es || t == HW_OPENGL || t == HW_OPENGL_CORE }
}

unsafe extern "C" fn environment_cb(cmd: c_uint, data: *mut c_void) -> bool {
    let h = host();
    match cmd {
        env::SET_ROTATION => { h.rotation = *(data as *const c_uint) & 3; true }
        env::GET_OVERSCAN => { if !data.is_null() { *(data as *mut bool) = false; } true }
        env::GET_CAN_DUPE => { *(data as *mut bool) = true; true }
        env::SET_MESSAGE => {
            let m = &*(data as *const Message);
            if !m.msg.is_null() {
                let secs = (m.frames as f32 / 60.0).max(2.0);
                if let Some(f) = fe() { f.message(&cstr(m.msg), secs); }
            }
            true
        }
        env::SET_MESSAGE_EXT => {
            let m = &*(data as *const MessageExt);
            if !m.msg.is_null() {
                let text = cstr(m.msg);
                crate::log(&format!("núcleo: {text}"));
                if m.target != 2 {
                    if let Some(f) = fe() { f.message(&text, (m.duration as f32 / 1000.0).max(2.0)); }
                }
            }
            true
        }
        env::GET_MESSAGE_INTERFACE_VERSION => { *(data as *mut c_uint) = 1; true }
        env::SHUTDOWN => { h.shutdown = true; true }
        env::SET_PERFORMANCE_LEVEL => true,
        env::GET_SYSTEM_DIRECTORY | env::GET_CORE_ASSETS_DIRECTORY => { *(data as *mut *const c_char) = h.system_dir.as_ptr(); true }
        env::GET_SAVE_DIRECTORY => { *(data as *mut *const c_char) = h.save_dir.as_ptr(); true }
        env::GET_LIBRETRO_PATH => { *(data as *mut *const c_char) = h.core_path.as_ptr(); true }
        env::SET_PIXEL_FORMAT => {
            let f = *(data as *const u32);
            if f > PIXEL_RGB565 { return false; }
            h.pixfmt = f;
            true
        }
        env::SET_INPUT_DESCRIPTORS => true,
        env::SET_KEYBOARD_CALLBACK => {
            h.keyboard = Some(*(data as *const KeyboardFn));
            true
        }
        env::SET_DISK_CONTROL_INTERFACE => {
            // a interface antiga é o começo da nova
            let mut d = DiskControl::default();
            std::ptr::copy_nonoverlapping(data as *const u8, &mut d as *mut DiskControl as *mut u8, 7 * std::mem::size_of::<usize>());
            h.disk = Some(d);
            true
        }
        env::SET_DISK_CONTROL_EXT_INTERFACE => { h.disk = Some(*(data as *const DiskControl)); true }
        env::GET_DISK_CONTROL_INTERFACE_VERSION => { *(data as *mut c_uint) = 1; true }
        env::SET_HW_RENDER => {
            let hw = &mut *(data as *mut HwRenderCallback);
            if !h.hw_allowed || !hw_supported(hw.context_type) {
                crate::log(&format!("núcleo pediu contexto 3D tipo {}: não suportado aqui", hw.context_type));
                return false;
            }
            hw.get_current_framebuffer = Some(get_fb);
            hw.get_proc_address = Some(get_proc);
            h.hw = Some(*hw);
            true
        }
        env::GET_PREFERRED_HW_RENDER => {
            if !h.hw_allowed { return false; }
            *(data as *mut c_uint) = if h.gles_only { HW_OPENGLES3 } else { HW_OPENGL_CORE };
            true
        }
        env::SET_HW_SHARED_CONTEXT => true,
        env::GET_HW_RENDER_INTERFACE => false,
        env::GET_VARIABLE => {
            let v = &mut *(data as *mut Variable);
            if v.key.is_null() { return false; }
            v.value = h.opts.get_ptr(&cstr(v.key));
            !v.value.is_null()
        }
        env::SET_VARIABLES => { h.opts.register_legacy(data as *const Variable); true }
        env::SET_VARIABLE => {
            if data.is_null() { return true; }
            let v = &*(data as *const Variable);
            !v.key.is_null() && !v.value.is_null() && h.opts.set_value(&cstr(v.key), &cstr(v.value))
        }
        env::GET_VARIABLE_UPDATE => { *(data as *mut bool) = h.opts.updated; h.opts.updated = false; true }
        env::GET_CORE_OPTIONS_VERSION => { *(data as *mut c_uint) = 2; true }
        env::SET_CORE_OPTIONS => { h.opts.register_v1(data as *const CoreOptionDefinition); true }
        env::SET_CORE_OPTIONS_INTL => {
            let o = &*(data as *const CoreOptionsIntl);
            h.opts.register_v1(o.us);
            if !o.local.is_null() { h.opts.localize_v1(o.local); }
            true
        }
        env::SET_CORE_OPTIONS_V2 => { h.opts.register_v2(data as *const CoreOptionsV2); true }
        env::SET_CORE_OPTIONS_V2_INTL => {
            let o = &*(data as *const CoreOptionsV2Intl);
            h.opts.register_v2(o.us);
            if !o.local.is_null() { h.opts.localize_v2(o.local); }
            true
        }
        env::SET_CORE_OPTIONS_DISPLAY => {
            let d = data as *const CoreOptionDisplay;
            if !d.is_null() && !(*d).key.is_null() { h.opts.set_visible(&cstr((*d).key), (*d).visible); }
            true
        }
        env::SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK => {
            let c = data as *const Option<unsafe extern "C" fn() -> bool>;
            h.opts.update_display = if c.is_null() { None } else { *c };
            true
        }
        env::SET_SUPPORT_NO_GAME => { h.support_no_game = *(data as *const bool); true }
        env::GET_LOG_INTERFACE => {
            (*(data as *mut LogCallback)).log = std::mem::transmute::<unsafe extern "C" fn(i32, *const c_char, ...), _>(sing_log_cb);
            true
        }
        env::GET_PERF_INTERFACE => {
            let p = &mut *(data as *mut PerfCallback);
            p.get_time_usec = perf_time;
            p.get_cpu_features = perf_features;
            p.get_perf_counter = perf_counter;
            p.perf_register = perf_noop;
            p.perf_start = perf_start;
            p.perf_stop = perf_stop;
            p.perf_log = perf_log;
            true
        }
        env::GET_RUMBLE_INTERFACE => { (*(data as *mut RumbleInterface)).set_rumble_state = rumble_cb; true }
        env::GET_INPUT_DEVICE_CAPABILITIES => {
            *(data as *mut u64) = (1 << DEVICE_JOYPAD) | (1 << DEVICE_ANALOG) | (1 << DEVICE_POINTER) | (1 << DEVICE_MOUSE) | (1 << DEVICE_KEYBOARD);
            true
        }
        env::GET_INPUT_BITMASKS => true,
        env::GET_INPUT_MAX_USERS => { *(data as *mut c_uint) = 4; true }
        env::SET_MEMORY_MAPS => { h.memory_map = data as *const c_void; true }
        env::SET_CONTROLLER_INFO | env::SET_SUBSYSTEM_INFO | env::SET_SUPPORT_ACHIEVEMENTS
        | env::SET_SERIALIZATION_QUIRKS | env::SET_PROC_ADDRESS_CALLBACK | env::SET_CONTENT_INFO_OVERRIDE
        | env::SET_MINIMUM_AUDIO_LATENCY => true,
        env::GET_USERNAME => { *(data as *mut *const c_char) = h.username.as_ptr(); true }
        env::GET_LANGUAGE => { *(data as *mut c_uint) = LANGUAGE_PORTUGUESE_BRAZIL; true }
        env::SET_GEOMETRY => {
            let g = &*(data as *const GameGeometry);
            h.av.geometry.base_width = g.base_width;
            h.av.geometry.base_height = g.base_height;
            h.av.geometry.aspect_ratio = g.aspect_ratio;
            if let Some(f) = fe() { f.geometry_changed(); }
            true
        }
        env::SET_SYSTEM_AV_INFO => {
            h.av = *(data as *const SystemAvInfo);
            if let Some(f) = fe() { f.av_changed(); }
            true
        }
        env::SET_FRAME_TIME_CALLBACK => { h.frame_time = Some(*(data as *const FrameTimeCallback)); true }
        env::SET_AUDIO_CALLBACK => false,
        env::SET_AUDIO_BUFFER_STATUS_CALLBACK => {
            let c = data as *const Option<unsafe extern "C" fn(bool, c_uint, bool)>;
            h.audio_status = if c.is_null() { None } else { *c };
            true
        }
        env::GET_AUDIO_VIDEO_ENABLE => { *(data as *mut i32) = 3; true }
        env::GET_FASTFORWARDING => { *(data as *mut bool) = h.fast_forward; true }
        env::SET_FASTFORWARDING_OVERRIDE => false,
        env::GET_TARGET_REFRESH_RATE => { *(data as *mut f32) = h.display_hz; true }
        env::GET_THROTTLE_STATE => {
            let t = &mut *(data as *mut ThrottleState);
            t.mode = if h.paused { 3 } else if h.fast_forward { 1 } else if h.vsync_pacing { 4 } else { 0 };
            t.rate = if h.fast_forward { 0.0 } else { h.av.timing.fps as f32 };
            true
        }
        env::GET_SAVESTATE_CONTEXT => { *(data as *mut i32) = 0; true }
        env::GET_JIT_CAPABLE => { *(data as *mut bool) = true; true }
        _ => false,
    }
}

type Sym<T> = libloading::Symbol<'static, T>;

pub struct Core {
    _lib: &'static libloading::Library,
    lib_raw: *mut libloading::Library,
    init: Sym<unsafe extern "C" fn()>,
    deinit: Sym<unsafe extern "C" fn()>,
    get_system_av_info: Sym<unsafe extern "C" fn(*mut SystemAvInfo)>,
    set_controller_port_device: Sym<unsafe extern "C" fn(c_uint, c_uint)>,
    reset_fn: Sym<unsafe extern "C" fn()>,
    run_fn: Sym<unsafe extern "C" fn()>,
    serialize_size: Sym<unsafe extern "C" fn() -> usize>,
    serialize_fn: Sym<unsafe extern "C" fn(*mut c_void, usize) -> bool>,
    unserialize_fn: Sym<unsafe extern "C" fn(*const c_void, usize) -> bool>,
    load_game_fn: Sym<unsafe extern "C" fn(*const GameInfo) -> bool>,
    unload_game_fn: Sym<unsafe extern "C" fn()>,
    get_memory_data: Sym<unsafe extern "C" fn(c_uint) -> *mut c_void>,
    get_memory_size: Sym<unsafe extern "C" fn(c_uint) -> usize>,
    pub library_name: String,
    pub library_version: String,
    pub extensions: String,
    pub need_fullpath: bool,
    pub block_extract: bool,
    pub name: String,
    state: Box<HostState>,
    game_loaded: bool,
    rom_data: Vec<u8>,
    rom_path: CString,
    extracted: Option<PathBuf>,
}

pub struct CoreConfig<'a> {
    pub core_path: &'a Path,
    pub system_dir: &'a Path,
    pub save_dir: &'a Path,
    pub options_file: Option<&'a Path>,
    pub forced: &'a [String],
    pub hw_allowed: bool,
    pub gles_only: bool,
}

fn c_path(p: &Path) -> CString { CString::new(p.to_string_lossy().as_bytes()).unwrap_or_default() }

impl Core {
    pub fn load(cfg: &CoreConfig) -> Result<Core, String> {
        unsafe {
            if !HOST.is_null() { return Err("já existe um núcleo aberto neste processo".into()); }
            #[cfg(windows)]
            set_dll_dir(cfg.core_path);
            let lib = libloading::Library::new(cfg.core_path).map_err(|e| format!("não abri o núcleo: {e}"))?;
            let raw = Box::into_raw(Box::new(lib));
            let lib: &'static libloading::Library = &*raw;
            macro_rules! sym {
                ($n:literal) => {
                    lib.get(concat!("retro_", $n, "\0").as_bytes()).map_err(|_| format!("núcleo sem retro_{}", $n))?
                };
            }
            let api_version: Sym<unsafe extern "C" fn() -> c_uint> = sym!("api_version");
            let get_system_info: Sym<unsafe extern "C" fn(*mut SystemInfo)> = sym!("get_system_info");
            let set_environment: Sym<unsafe extern "C" fn(EnvironmentFn)> = sym!("set_environment");
            let set_video: Sym<unsafe extern "C" fn(VideoRefreshFn)> = sym!("set_video_refresh");
            let set_sample: Sym<unsafe extern "C" fn(AudioSampleFn)> = sym!("set_audio_sample");
            let set_batch: Sym<unsafe extern "C" fn(AudioBatchFn)> = sym!("set_audio_sample_batch");
            let set_poll: Sym<unsafe extern "C" fn(InputPollFn)> = sym!("set_input_poll");
            let set_state: Sym<unsafe extern "C" fn(InputStateFn)> = sym!("set_input_state");
            if api_version() != ffi::API_VERSION { crate::log("API do núcleo diferente"); }
            let mut info: SystemInfo = std::mem::zeroed();
            get_system_info(&mut info);
            let mut name = cfg.core_path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if let Some(i) = name.find("_libretro") { name.truncate(i); }
            let mut opts = Options::default();
            if let Some(f) = cfg.options_file { opts.load_file(f); }
            for kv in cfg.forced { opts.add_forced(kv); }
            let mut state = Box::new(HostState {
                core_path: c_path(cfg.core_path),
                system_dir: c_path(cfg.system_dir),
                save_dir: c_path(cfg.save_dir),
                pixfmt: PIXEL_0RGB1555,
                rotation: 0,
                hw: None,
                hw_allowed: cfg.hw_allowed,
                gles_only: cfg.gles_only,
                opts,
                av: SystemAvInfo::default(),
                disk: None,
                frame_time: None,
                keyboard: None,
                audio_status: None,
                support_no_game: false,
                shutdown: false,
                fast_forward: false,
                paused: false,
                vsync_pacing: false,
                display_hz: 60.0, memory_map: std::ptr::null(),
                username: CString::new("Jogador").unwrap(),
            });
            HOST = &mut *state;
            let core = Core {
                _lib: lib,
                lib_raw: raw,
                init: sym!("init"),
                deinit: sym!("deinit"),
                get_system_av_info: sym!("get_system_av_info"),
                set_controller_port_device: sym!("set_controller_port_device"),
                reset_fn: sym!("reset"),
                run_fn: sym!("run"),
                serialize_size: sym!("serialize_size"),
                serialize_fn: sym!("serialize"),
                unserialize_fn: sym!("unserialize"),
                load_game_fn: sym!("load_game"),
                unload_game_fn: sym!("unload_game"),
                get_memory_data: sym!("get_memory_data"),
                get_memory_size: sym!("get_memory_size"),
                library_name: cstr(info.library_name),
                library_version: cstr(info.library_version),
                extensions: cstr(info.valid_extensions),
                need_fullpath: info.need_fullpath,
                block_extract: info.block_extract,
                name,
                state,
                game_loaded: false,
                rom_data: Vec::new(),
                rom_path: CString::default(),
                extracted: None,
            };
            set_environment(environment_cb);
            (core.init)();
            set_video(video_cb);
            set_sample(audio_sample_cb);
            set_batch(audio_batch_cb);
            set_poll(input_poll_cb);
            set_state(input_state_cb);
            Ok(core)
        }
    }

    pub fn state(&mut self) -> &mut HostState { &mut self.state }
    pub fn st(&self) -> &HostState { &self.state }
    pub fn av(&self) -> SystemAvInfo { self.state.av }

    fn accepts_ext(&self, ext: &str) -> bool {
        self.extensions.split('|').any(|e| e.eq_ignore_ascii_case(ext))
    }

    /// ROM dentro de .zip: se o núcleo não lê zip sozinho, extrai o arquivo do jogo para a pasta temporária.
    fn extract_zip(&self, zip: &Path, tmp_dir: &Path) -> Result<PathBuf, String> {
        let f = std::fs::File::open(zip).map_err(|e| e.to_string())?;
        let mut za = zip::ZipArchive::new(f).map_err(|e| format!("zip inválido: {e}"))?;
        let mut best_valid: Option<(usize, u64)> = None;
        let mut best_any: Option<(usize, u64)> = None;
        for i in 0..za.len() {
            let Ok(e) = za.by_index(i) else { continue };
            if e.is_dir() { continue; }
            let size = e.size();
            let ext = Path::new(e.name()).extension().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            if self.accepts_ext(&ext) && best_valid.map_or(true, |(_, s)| size > s) { best_valid = Some((i, size)); }
            if best_any.map_or(true, |(_, s)| size > s) { best_any = Some((i, size)); }
        }
        let (idx, _) = best_valid.or(best_any).ok_or("zip vazio")?;
        let mut e = za.by_index(idx).map_err(|e| e.to_string())?;
        let name = Path::new(e.name()).file_name().map(|n| n.to_owned()).ok_or("nome inválido no zip")?;
        let dir = tmp_dir.join("sing-arcade-rom");
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join(name);
        let mut f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut e, &mut f).map_err(|e| e.to_string())?;
        Ok(out)
    }

    pub fn load_game(&mut self, fe_: &mut dyn Frontend, rom: Option<&Path>, tmp_dir: &Path) -> Result<(), String> {
        let _g = enter(fe_);
        let mut gi = GameInfo { path: std::ptr::null(), data: std::ptr::null(), size: 0, meta: std::ptr::null() };
        if let Some(rom) = rom {
            let mut path = rom.to_path_buf();
            let ext = rom.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if ext == "zip" && !self.block_extract && !self.accepts_ext("zip") {
                path = self.extract_zip(rom, tmp_dir)?;
                self.extracted = Some(path.clone());
            }
            self.rom_path = c_path(&path);
            gi.path = self.rom_path.as_ptr();
            if !self.need_fullpath {
                self.rom_data = std::fs::read(&path).map_err(|e| format!("não li o arquivo do jogo: {e}"))?;
                gi.data = self.rom_data.as_ptr() as *const c_void;
                gi.size = self.rom_data.len();
            }
        } else if !self.state.support_no_game {
            return Err("este núcleo precisa de um jogo".into());
        }
        let ok = unsafe { (self.load_game_fn)(if rom.is_some() { &gi } else { std::ptr::null() }) };
        if !ok { return Err("o núcleo recusou o jogo".into()); }
        self.game_loaded = true;
        unsafe {
            let mut av = SystemAvInfo::default();
            (self.get_system_av_info)(&mut av);
            self.state.av = av;
            for p in 0..4 { (self.set_controller_port_device)(p, DEVICE_JOYPAD); }
        }
        Ok(())
    }

    pub fn run(&mut self, fe_: &mut dyn Frontend) {
        let _g = enter(fe_);
        unsafe { (self.run_fn)(); }
    }

    pub fn reset(&mut self, fe_: &mut dyn Frontend) {
        let _g = enter(fe_);
        unsafe { (self.reset_fn)(); }
    }

    /// Chama o context_reset/destroy do núcleo 3D com o frontend ativo.
    pub fn hw_context_reset(&mut self, fe_: &mut dyn Frontend) {
        let _g = enter(fe_);
        if let Some(hw) = self.state.hw { if let Some(f) = hw.context_reset { unsafe { f(); } } }
    }
    pub fn hw_context_destroy(&mut self, fe_: &mut dyn Frontend) {
        let _g = enter(fe_);
        if let Some(hw) = self.state.hw { if let Some(f) = hw.context_destroy { unsafe { f(); } } }
    }

    pub fn frame_time_tick(&mut self, fe_: &mut dyn Frontend, delta_us: Option<i64>) {
        if let Some(ft) = self.state.frame_time {
            if let Some(cb) = ft.callback {
                let _g = enter(fe_);
                unsafe { cb(delta_us.unwrap_or(ft.reference)); }
            }
        }
    }

    pub fn save_ram(&self) -> Option<&[u8]> {
        unsafe {
            let size = (self.get_memory_size)(MEMORY_SAVE_RAM);
            let data = (self.get_memory_data)(MEMORY_SAVE_RAM) as *const u8;
            if size == 0 || data.is_null() { None } else { Some(std::slice::from_raw_parts(data, size)) }
        }
    }

    pub fn save_ram_mut(&mut self) -> Option<&mut [u8]> {
        unsafe {
            let size = (self.get_memory_size)(MEMORY_SAVE_RAM);
            let data = (self.get_memory_data)(MEMORY_SAVE_RAM) as *mut u8;
            if size == 0 || data.is_null() { None } else { Some(std::slice::from_raw_parts_mut(data, size)) }
        }
    }

    pub fn serialize(&mut self, fe_: &mut dyn Frontend) -> Option<Vec<u8>> {
        let _g = enter(fe_);
        unsafe {
            let size = (self.serialize_size)();
            if size == 0 { return None; }
            let mut buf = vec![0u8; size];
            if (self.serialize_fn)(buf.as_mut_ptr() as *mut c_void, size) { Some(buf) } else { None }
        }
    }

    pub fn unserialize(&mut self, fe_: &mut dyn Frontend, data: &[u8]) -> bool {
        let _g = enter(fe_);
        unsafe { (self.unserialize_fn)(data.as_ptr() as *const c_void, data.len()) }
    }

    pub fn disk(&self) -> Option<DiskControl> { self.state.disk }
    /// Funções de memória do núcleo, para as conquistas.
    pub fn memory_fns(&self) -> (unsafe extern "C" fn(u32) -> *mut c_void, unsafe extern "C" fn(u32) -> usize) {
        (*self.get_memory_data, *self.get_memory_size)
    }
    pub fn memory_map(&self) -> *const c_void { self.state.memory_map }
    /// O jogo como o núcleo recebeu: bytes na memória (se carregado assim) e o caminho do arquivo.
    pub fn content(&self) -> (Option<&[u8]>, String) {
        let d = (!self.rom_data.is_empty()).then_some(self.rom_data.as_slice());
        (d, self.rom_path.to_string_lossy().into_owned())
    }

    pub fn save_options(&self) { self.state.opts.save_file(&self.name); }
}

impl Drop for Core {
    fn drop(&mut self) {
        unsafe {
            if self.game_loaded { (self.unload_game_fn)(); }
            (self.deinit)();
            HOST = std::ptr::null_mut();
            // a biblioteca fica carregada: alguns núcleos não suportam ser descarregados
            // (o processo do jogo termina logo depois e devolve tudo ao sistema)
            let _ = self.lib_raw;
        }
        if let Some(p) = &self.extracted { let _ = std::fs::remove_file(p); }
    }
}

#[cfg(windows)]
fn set_dll_dir(core: &Path) {
    use std::os::windows::ffi::OsStrExt;
    extern "system" { fn SetDllDirectoryW(p: *const u16) -> i32; }
    if let Some(dir) = core.parent() {
        let w: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe { SetDllDirectoryW(w.as_ptr()); }
    }
}

/// Geometria/tempo atuais do núcleo aberto (para o frontend consultar de dentro dos callbacks).
pub fn current_av() -> SystemAvInfo { unsafe { if HOST.is_null() { SystemAvInfo::default() } else { (*HOST).av } } }
pub fn current_rotation() -> u32 { unsafe { if HOST.is_null() { 0 } else { (*HOST).rotation } } }
