//! Plataforma Android: NativeActivity (android-activity), EGL/OpenGL ES 3, AAudio e a ponte Java
//! que já existia (com.singarcade.app.Ponte). Porta do plat_android.c da 0.1.3, com as mesmas regras:
//! - o contexto da interface vive num pbuffer mesmo sem janela (núcleos 3D não perdem nada);
//! - núcleo 3D tem contexto próprio que compartilha texturas (estado do GL nunca vaza);
//! - controles: o Java marca um byte quando algo conecta/desconecta; aqui só se lê memória.
use super::*;
use android_activity::input::{Axis, InputEvent, KeyAction, MotionAction};
use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
use jni::objects::{GlobalRef, JClass, JIntArray, JObject, JObjectArray, JString, JValue};
use jni::{JNIEnv, JavaVM};
use khronos_egl as egl;
use std::collections::VecDeque;
use std::ffi::{c_void, CStr, CString};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[link(name = "EGL")]
extern "C" {}
#[link(name = "android")]
extern "C" {
    fn ANativeWindow_setBuffersGeometry(w: *mut c_void, width: i32, height: i32, format: i32) -> i32;
}
extern "C" {
    fn __system_property_get(name: *const std::ffi::c_char, value: *mut std::ffi::c_char) -> i32;
}

type Egl = egl::Instance<egl::Static>;
const KEYBOARD_DEV: i32 = -1000;

fn log_line(s: &str) {
    // logcat (tag SingArcade)
    #[link(name = "log")]
    extern "C" { fn __android_log_write(prio: i32, tag: *const std::ffi::c_char, text: *const std::ffi::c_char) -> i32; }
    let t = CString::new("SingArcade").unwrap_or_default();
    let m = CString::new(s.replace('\0', " ")).unwrap_or_default();
    unsafe { __android_log_write(4, t.as_ptr(), m.as_ptr()); }
}

pub fn prop(name: &str) -> String {
    let n = CString::new(name).unwrap_or_default();
    let mut buf = [0 as std::ffi::c_char; 92];
    unsafe {
        let len = __system_property_get(n.as_ptr(), buf.as_mut_ptr());
        if len <= 0 { return String::new(); }
        CStr::from_ptr(buf.as_ptr()).to_string_lossy().trim().to_string()
    }
}

pub struct Plat {
    app: AndroidApp,
    egl: Egl,
    dpy: egl::Display,
    cfg: egl::Config,
    ctx: egl::Context,
    pbuf: egl::Surface,
    surf: Option<egl::Surface>,
    window: Option<ndk::native_window::NativeWindow>,
    core: Option<(egl::Context, egl::Surface)>,
    want_core: bool,
    gl: Rc<glow::Context>,
    sw: i32,
    sh: i32,
    swap_iv: i32,
    wanted_hz: f32,
    density: f32,
    insets: [f32; 4],
    insets_at: f64,
    pads: [PadState; MAX_PADS],
    pad_dev: [i32; MAX_PADS],
    pads_changed: Box<u8>,
    vm: JavaVM,
    activity: GlobalRef,
    ponte: GlobalRef,
    pub paths: Paths,
    ext_dir: PathBuf,
    game_args: Option<Vec<String>>,
    pending: VecDeque<Ev>,
    start: Instant,
    audio: Option<ndk::audio::AudioStream>,
    redraw: bool,
    leaving: bool,
    gles: Option<libloading::Library>,
}

impl Plat {
    fn env(&self) -> JNIEnv<'_> { self.vm.attach_current_thread_permanently().expect("JNI") }

    fn clear_exc(env: &mut JNIEnv) { if env.exception_check().unwrap_or(false) { let _ = env.exception_describe(); let _ = env.exception_clear(); } }

    /// Chama um método estático da Ponte. `with_activity` põe a Activity como primeiro argumento.
    fn call(&self, name: &str, sig: &str, args: &[JValue]) -> Option<jni::objects::JValueOwned<'_>> {
        let mut env = self.env();
        let cls: &JClass = self.ponte.as_obj().into();
        let r = env.call_static_method(cls, name, sig, args);
        Self::clear_exc(&mut env);
        r.ok()
    }

    fn call_string(&self, name: &str, sig: &str, args: &[JValue]) -> Option<String> {
        let v = self.call(name, sig, args)?;
        let o = v.l().ok()?;
        if o.is_null() { return None; }
        let mut env = self.env();
        let js = JString::from(o);
        let s: String = env.get_string(&js).ok()?.into();
        let _ = env.delete_local_ref(js);
        Some(s)
    }

    fn act(&self) -> JValue<'_, '_> { JValue::Object(self.activity.as_obj()) }

    pub fn size(&self) -> (i32, i32) { (self.sw, self.sh) }
    pub fn density(&self) -> f32 { self.density }
    pub fn insets(&self) -> [f32; 4] { self.insets }
    fn refresh_insets(&mut self) {
        let now = self.now();
        if now - self.insets_at < 2.0 && self.insets_at > 0.0 { return; }
        self.insets_at = now;
        let Some(v) = self.call("recortes", "(Landroid/app/Activity;)[I", &[self.act()]) else { return };
        let Ok(o) = v.l() else { return };
        if o.is_null() { return; }
        let mut env = self.env();
        let arr = JIntArray::from(o);
        let mut c = [0i32; 4];
        let ok = env.get_int_array_region(&arr, 0, &mut c).is_ok();
        let _ = env.delete_local_ref(arr);
        drop(env);
        if ok { self.insets = c.map(|x| x as f32); }
    }
    pub fn now(&self) -> f64 { self.start.elapsed().as_secs_f64() }
    pub fn gl(&self) -> Rc<glow::Context> { self.gl.clone() }
    pub fn gl_es(&self) -> bool { true }
    pub fn default_fbo(&self) -> Option<glow::Framebuffer> { None }
    pub fn swap(&mut self) { if let Some(s) = self.surf { let _ = self.egl.swap_buffers(self.dpy, s); } }
    pub fn swap_interval(&mut self, n: u32) {
        self.swap_iv = n as i32;
        if self.surf.is_none() { return; }
        if self.want_core { self.make_ui_current(); }
        let _ = self.egl.swap_interval(self.dpy, n as i32);
        if self.want_core { self.make_core_current(); }
    }
    pub fn refresh_rate(&self) -> f32 {
        self.call("taxaTela", "(Landroid/app/Activity;)F", &[self.act()]).and_then(|v| v.f().ok()).filter(|r| *r > 1.0).unwrap_or(60.0)
    }
    pub fn set_frame_rate(&mut self, hz: f32) { self.wanted_hz = hz; self.apply_frame_rate(); }
    fn apply_frame_rate(&self) {
        let (Some(w), true) = (self.window.as_ref(), self.wanted_hz > 0.0) else { return };
        // ANativeWindow_setFrameRate (Android 11+): a tela troca para a taxa do jogo quando pode
        unsafe {
            if let Ok(lib) = libloading::Library::new("libandroid.so") {
                if let Ok(f) = lib.get::<unsafe extern "C" fn(*mut c_void, f32, i8) -> i32>(b"ANativeWindow_setFrameRate\0") {
                    f(w.ptr().as_ptr() as *mut c_void, self.wanted_hz, 0);
                }
            }
        }
    }

    fn make_ui_current(&self) {
        let s = self.surf.unwrap_or(self.pbuf);
        let _ = self.egl.make_current(self.dpy, Some(s), Some(s), Some(self.ctx));
    }
    fn make_core_current(&self) {
        if let Some((c, s)) = self.core { let _ = self.egl.make_current(self.dpy, Some(s), Some(s), Some(c)); }
    }

    /// Contexto próprio do núcleo 3D: compartilha texturas com o da interface.
    pub fn gl_core_create(&mut self, context_type: u32, _major: u32, _minor: u32) -> bool {
        use sing_libretro::ffi::*;
        if !matches!(context_type, HW_OPENGLES2 | HW_OPENGLES3 | HW_OPENGLES_VERSION) { return false; }
        if self.core.is_some() { return true; }
        let Ok(c) = self.egl.create_context(self.dpy, self.cfg, Some(self.ctx), &[egl::CONTEXT_CLIENT_VERSION, 3, egl::NONE]) else { return false };
        let Ok(s) = self.egl.create_pbuffer_surface(self.dpy, self.cfg, &[egl::WIDTH, 1, egl::HEIGHT, 1, egl::NONE]) else {
            let _ = self.egl.destroy_context(self.dpy, c);
            return false;
        };
        self.core = Some((c, s));
        self.want_core = true;
        self.make_core_current();
        true
    }
    pub fn gl_use_core(&mut self, on: bool) {
        self.want_core = on && self.core.is_some();
        if self.want_core { self.make_core_current(); } else { self.make_ui_current(); }
    }
    pub fn gl_proc(&self, name: &CStr) -> *const c_void {
        let s = name.to_str().unwrap_or("");
        if let Some(f) = self.egl.get_proc_address(s) { return f as *const c_void; }
        if let Some(l) = &self.gles {
            unsafe { if let Ok(f) = l.get::<*const c_void>(name.to_bytes_with_nul()) { return *f; } }
        }
        std::ptr::null()
    }

    pub fn pad(&self, i: usize) -> &PadState { &self.pads[i.min(MAX_PADS - 1)] }
    pub fn rumble(&mut self, pad: usize, strong: f32, weak: f32) {
        if pad >= MAX_PADS || !self.pads[pad].connected || self.pad_dev[pad] < 0 { return; }
        let f = strong.max(weak);
        let dev = self.pad_dev[pad];
        self.call("vibrarControle", "(III)V", &[JValue::Int(dev), JValue::Int(if f > 0.0 { 1000 } else { 0 }), JValue::Int((f * 255.0) as i32)]);
    }
    pub fn vibrate(&mut self, ms: i32) { self.call("vibrar", "(Landroid/app/Activity;I)V", &[self.act(), JValue::Int(ms)]); }
    pub fn has_storage_access(&self) -> bool {
        self.call("temAcesso", "(Landroid/app/Activity;)Z", &[self.act()]).and_then(|v| v.z().ok()).unwrap_or(false)
    }
    pub fn request_storage_access(&mut self) { self.call("pedirAcesso", "(Landroid/app/Activity;)V", &[self.act()]); }
    pub fn is_touch_device(&self) -> bool { true }
    /// Onde ficam BIOS, saves e estados: SingArcade no armazenamento (com acesso) ou a pasta interna.
    pub fn user_dir(&self) -> PathBuf {
        if self.has_storage_access() { self.ext_dir.join("SingArcade") } else { self.paths.data.clone() }
    }
    pub fn take_redraw(&mut self) -> bool { std::mem::take(&mut self.redraw) }
    /// Sincronização aberta: pede ao Wi-Fi para deixar passar os anúncios de outros aparelhos
    /// (sem isso, muitos celulares descartam broadcast para economizar bateria). Fechou, solta.
    pub fn rede_local(&mut self, on: bool) { self.call("travaRede", "(Landroid/app/Activity;Z)V", &[self.act(), JValue::Bool(on as u8)]); }
    /// Redes recebidas de outro aparelho viram sugestões do Android (a pessoa confirma na notificação).
    pub fn add_wifi(&mut self, redes: &[(String, String)]) -> usize {
        let mut env = self.env();
        let (Ok(a), Ok(b)) = (env.new_object_array(redes.len() as i32, "java/lang/String", JObject::null()), env.new_object_array(redes.len() as i32, "java/lang/String", JObject::null())) else { return 0 };
        for (i, (s, p)) in redes.iter().enumerate() {
            if let (Ok(x), Ok(y)) = (env.new_string(s), env.new_string(p)) {
                let _ = env.set_object_array_element(&a, i as i32, &x);
                let _ = env.set_object_array_element(&b, i as i32, &y);
            }
        }
        drop(env);
        self.call("sugerirWifi", "(Landroid/app/Activity;[Ljava/lang/String;[Ljava/lang/String;)I", &[self.act(), JValue::Object(&a), JValue::Object(&b)]).and_then(|v| v.i().ok()).unwrap_or(0).max(0) as usize
    }
    pub fn pick_folder(&mut self) { self.call("escolherPasta", "(Landroid/app/Activity;)V", &[self.act()]); }
    pub fn take_picked_folder(&mut self) -> Option<String> { self.call_string("pegarPasta", "()Ljava/lang/String;", &[]) }
    /// Pede usuário e senha do RetroAchievements num diálogo do Android (a senha não fica guardada).
    pub fn ask_login(&mut self) { self.call("pedirLogin", "(Landroid/app/Activity;)V", &[self.act()]); }
    /// Pede um texto curto (nome de perfil) num diálogo do Android.
    pub fn ask_text(&mut self, title: &str, initial: &str) {
        let mut env = self.env();
        let (Ok(t), Ok(i)) = (env.new_string(title), env.new_string(initial)) else { return };
        drop(env);
        self.call("pedirTexto", "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;)V", &[self.act(), JValue::Object(&t), JValue::Object(&i)]);
    }
    /// Como o processo do jogo terminou pela última vez depois de `since_ms` (Android 11+).
    pub fn last_game_exit(&mut self, since_ms: i64) -> Option<String> {
        self.call_string("ultimaSaida", "(Landroid/app/Activity;J)Ljava/lang/String;", &[self.act(), JValue::Long(since_ms)])
    }
    pub fn take_text(&mut self) -> Option<String> {
        let s = self.call_string("pegarTexto", "()Ljava/lang/String;", &[])?;
        (!s.trim().is_empty()).then(|| s.trim().to_string())
    }
    pub fn take_login(&mut self) -> Option<(String, String)> {
        let s = self.call_string("pegarLogin", "()Ljava/lang/String;", &[])?;
        let (u, p) = s.split_once('\t')?;
        (!u.is_empty() && !p.is_empty()).then(|| (u.to_string(), p.to_string()))
    }

    pub fn open_audio(&mut self, ring: Arc<crate::audio::Ring>) -> Option<u32> {
        use ndk::audio::*;
        let stream = AudioStreamBuilder::new().ok()?
            .direction(AudioDirection::Output)
            .format(AudioFormat::PCM_I16)
            .channel_count(2)
            .performance_mode(AudioPerformanceMode::LowLatency)
            .usage(AudioUsage::Game)
            .content_type(AudioContentType::Music)
            .data_callback(Box::new(move |_s, data, frames| {
                let out = unsafe { std::slice::from_raw_parts_mut(data as *mut i16, frames as usize * 2) };
                ring.pull(out);
                AudioCallbackResult::Continue
            }))
            .open_stream().ok()?;
        let rate = stream.sample_rate() as u32;
        let _ = stream.request_start();
        log_line(&format!("áudio: AAudio {rate} Hz, rajada {} quadros", stream.frames_per_burst()));
        self.audio = Some(stream);
        Some(rate)
    }
    pub fn audio_pause(&mut self, p: bool) {
        if let Some(s) = &self.audio { let _ = if p { s.request_pause() } else { s.request_start() }; }
    }
    pub fn close_audio(&mut self) { if let Some(s) = self.audio.take() { let _ = s.request_stop(); } }

    /// Central: abre a tela do jogo (outro processo) e fecha esta.
    pub fn launch_game(&mut self, args: Vec<String>) {
        let mut env = self.env();
        let Ok(arr) = env.new_object_array(args.len() as i32, "java/lang/String", JObject::null()) else { return };
        for (i, a) in args.iter().enumerate() {
            if let Ok(s) = env.new_string(a) { let _ = env.set_object_array_element(&arr, i as i32, &s); let _ = env.delete_local_ref(s); }
        }
        drop(env);
        self.call("abrirJogo", "(Landroid/app/Activity;[Ljava/lang/String;)V", &[self.act(), JValue::Object(&arr)]);
        self.leaving = true;
    }
    pub fn game_args(&self) -> Option<&[String]> { self.game_args.as_deref() }
    pub fn return_to_central(&mut self, result_json: &str) {
        let mut env = self.env();
        let Ok(s) = env.new_string(result_json) else { return };
        drop(env);
        self.call("voltarCentral", "(Landroid/app/Activity;Ljava/lang/String;)V", &[self.act(), JValue::Object(&s)]);
        self.leaving = true;
    }
    pub fn launch_result(&mut self) -> Option<String> { self.call_string("resultado", "(Landroid/app/Activity;)Ljava/lang/String;", &[self.act()]).filter(|s| !s.is_empty()) }
    /// Abre o instalador do Android com o APK baixado (o sistema pede a confirmação).
    pub fn install_update(&mut self, path: &str) {
        let mut env = self.env();
        let Ok(s) = env.new_string(path) else { return };
        drop(env);
        self.call("instalarApk", "(Landroid/app/Activity;Ljava/lang/String;)V", &[self.act(), JValue::Object(&s)]);
    }
    /// Lista de textos Java (String[]) para passar à Ponte.
    fn jarray<'a>(env: &mut JNIEnv<'a>, v: &[String]) -> Option<JObjectArray<'a>> {
        let arr = env.new_object_array(v.len() as i32, "java/lang/String", JObject::null()).ok()?;
        for (i, x) in v.iter().enumerate() {
            let s = env.new_string(x).ok()?;
            let _ = env.set_object_array_element(&arr, i as i32, &s);
            let _ = env.delete_local_ref(s);
        }
        Some(arr)
    }
    /// Quais destes pacotes (emuladores externos) estão instalados.
    pub fn pacotes_instalados(&mut self, nomes: &[String]) -> Vec<String> {
        let mut env = self.env();
        let Some(arr) = Self::jarray(&mut env, nomes) else { return Vec::new() };
        drop(env);
        self.call_string("pacotesInstalados", "(Landroid/app/Activity;[Ljava/lang/String;)Ljava/lang/String;", &[self.act(), JValue::Object(&arr)])
            .map(|t| t.lines().filter(|l| !l.is_empty()).map(String::from).collect()).unwrap_or_default()
    }
    /// Abre o jogo no app do emulador externo. A central continua aberta por trás.
    pub fn abrir_emulador(&mut self, p: &crate::externos::PedidoAndroid) -> bool {
        let mut env = self.env();
        let (Ok(a), Ok(b), Ok(c), Ok(d)) = (env.new_string(&p.pacote), env.new_string(&p.atividade), env.new_string(&p.acao), env.new_string(&p.dado)) else { return false };
        let Some(ex) = Self::jarray(&mut env, &p.extras) else { return false };
        drop(env);
        self.call("abrirEmulador", "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;)Z",
            &[self.act(), JValue::Object(&a), JValue::Object(&b), JValue::Object(&c), JValue::Object(&d), JValue::Object(&ex)])
            .and_then(|v| v.z().ok()).unwrap_or(false)
    }
    /// Nome do pacote de um APK baixado (o do emulador pode mudar entre versões).
    pub fn pacote_do_apk(&mut self, apk: &str) -> Option<String> {
        let env = self.env();
        let s = env.new_string(apk).ok()?;
        drop(env);
        self.call_string("pacoteDoApk", "(Landroid/app/Activity;Ljava/lang/String;)Ljava/lang/String;", &[self.act(), JValue::Object(&s)]).filter(|s| !s.is_empty())
    }
    pub fn open_url(&self, url: &str) {
        let mut env = self.env();
        let Ok(s) = env.new_string(url) else { return };
        drop(env);
        self.call("abrirLink", "(Landroid/app/Activity;Ljava/lang/String;)V", &[self.act(), JValue::Object(&s)]);
    }
    /// Abre um app de jogo instalado no celular (pelo pacote).
    pub fn abrir_nativo(&mut self, pacote: &str) {
        let mut env = self.env();
        let Ok(s) = env.new_string(pacote) else { return };
        drop(env);
        self.call("abrirApp", "(Landroid/app/Activity;Ljava/lang/String;)V", &[self.act(), JValue::Object(&s)]);
    }
    /// Apps de jogo instalados (categoria Jogo no Android). O ícone de cada um vira a capa em `capas`, uma vez só.
    pub fn jogos_instalados(&mut self, capas: &std::path::Path) -> Vec<crate::instalados::Achado> {
        let _ = std::fs::create_dir_all(capas);
        let mut env = self.env();
        let Ok(s) = env.new_string(capas.to_string_lossy()) else { return Vec::new() };
        drop(env);
        let t = self.call_string("jogosInstalados", "(Landroid/app/Activity;Ljava/lang/String;)Ljava/lang/String;", &[self.act(), JValue::Object(&s)]).unwrap_or_default();
        crate::instalados::apps_android(&t)
    }
    pub fn device_info(&self) -> crate::device::RawDevice {
        let man = prop("ro.product.manufacturer");
        let model = prop("ro.product.model");
        let soc_m = prop("ro.soc.model");
        let soc_k = prop("ro.soc.manufacturer");
        let plat = prop("ro.board.platform");
        let model = if model.to_lowercase().starts_with(&man.to_lowercase()) || man.is_empty() { model } else { format!("{man} {model}") };
        let soc = if !soc_m.is_empty() { if soc_k.is_empty() { soc_m } else { format!("{soc_k} {soc_m}") } } else { plat };
        crate::device::android_raw(&self.gl, model, soc)
    }

    // ---------- janela ----------
    fn window_up(&mut self) {
        let Some(w) = self.app.native_window() else { return };
        unsafe { ANativeWindow_setBuffersGeometry(w.ptr().as_ptr() as *mut c_void, 0, 0, 2 /* RGBX_8888 */); }
        let s = unsafe { self.egl.create_window_surface(self.dpy, self.cfg, w.ptr().as_ptr() as egl::NativeWindowType, None) };
        let Ok(s) = s else { log_line("superfície EGL falhou"); return };
        self.surf = Some(s);
        self.window = Some(w);
        self.make_ui_current();
        let _ = self.egl.swap_interval(self.dpy, self.swap_iv);
        self.query_size();
        if self.want_core { self.make_core_current(); }
        self.apply_frame_rate();
        self.insets_at = 0.0;
        self.refresh_insets();
        self.redraw = true;
        self.pending.push_back(Ev::WindowReady);
    }
    fn window_down(&mut self) {
        if let Some(s) = self.surf.take() {
            let _ = self.egl.make_current(self.dpy, Some(self.pbuf), Some(self.pbuf), Some(self.ctx));
            let _ = self.egl.destroy_surface(self.dpy, s);
            if self.want_core { self.make_core_current(); }
        }
        self.window = None;
        self.pending.push_back(Ev::WindowLost);
    }
    fn query_size(&mut self) {
        if let Some(s) = self.surf {
            self.sw = self.egl.query_surface(self.dpy, s, egl::WIDTH).unwrap_or(self.sw);
            self.sh = self.egl.query_surface(self.dpy, s, egl::HEIGHT).unwrap_or(self.sh);
        }
    }

    // ---------- controles ----------
    fn pad_slot(&mut self, dev: i32, create: bool) -> Option<usize> {
        if let Some(i) = (0..MAX_PADS).find(|&i| self.pads[i].connected && self.pad_dev[i] == dev) { return Some(i); }
        if !create { return None; }
        let i = (0..MAX_PADS).find(|&i| !self.pads[i].connected)?;
        let name = if dev == KEYBOARD_DEV { "Teclado".to_string() } else { self.call_string("nomeControle", "(I)Ljava/lang/String;", &[JValue::Int(dev)]).unwrap_or_default() };
        self.pads[i] = PadState { connected: true, name, ..Default::default() };
        self.pad_dev[i] = dev;
        self.pending.push_back(Ev::PadAdded { pad: i });
        Some(i)
    }

    fn scan_pads(&mut self) {
        let Some(v) = self.call("controlesConectados", "()[I", &[]) else { return };
        let Ok(o) = v.l() else { return };
        if o.is_null() { return; }
        let mut env = self.env();
        let arr = JIntArray::from(o);
        let n = env.get_array_length(&arr).unwrap_or(0).clamp(0, 16) as usize;
        let mut ids = [0i32; 16];
        let _ = env.get_int_array_region(&arr, 0, &mut ids[..n]);
        let _ = env.delete_local_ref(arr);
        drop(env);
        for &id in &ids[..n] { self.pad_slot(id, true); }
        for p in 0..MAX_PADS {
            if !self.pads[p].connected || self.pad_dev[p] < 0 { continue; }
            if ids[..n].contains(&self.pad_dev[p]) { continue; }
            self.pads[p] = PadState::default();
            self.pending.push_back(Ev::PadRemoved { pad: p });
        }
    }

    fn set_button(&mut self, slot: usize, b: Btn, down: bool) {
        if self.pads[slot].btn[b as usize] == down { return; }
        self.pads[slot].btn[b as usize] = down;
        self.pending.push_back(if down { Ev::PadDown { pad: slot, btn: b } } else { Ev::PadUp { pad: slot, btn: b } });
    }
    fn set_axis(&mut self, slot: usize, ax: usize, mut v: f32) {
        if v.abs() < 0.08 { v = 0.0; }
        if self.pads[slot].axis[ax] == v { return; }
        self.pads[slot].axis[ax] = v;
        self.pending.push_back(Ev::PadAxis { pad: slot, axis: ax, value: v });
    }

    fn key_to_btn(kc: u32, keyboard: bool) -> Option<Btn> {
        use ndk_sys::*;
        Some(match kc {
            AKEYCODE_BUTTON_A => Btn::A, AKEYCODE_BUTTON_B => Btn::B, AKEYCODE_BUTTON_X => Btn::X, AKEYCODE_BUTTON_Y => Btn::Y,
            AKEYCODE_BUTTON_L1 => Btn::L1, AKEYCODE_BUTTON_R1 => Btn::R1, AKEYCODE_BUTTON_L2 => Btn::L2, AKEYCODE_BUTTON_R2 => Btn::R2,
            AKEYCODE_BUTTON_THUMBL => Btn::L3, AKEYCODE_BUTTON_THUMBR => Btn::R3,
            AKEYCODE_BUTTON_START => Btn::Start, AKEYCODE_BUTTON_SELECT => Btn::Select, AKEYCODE_BUTTON_MODE => Btn::Guide,
            AKEYCODE_DPAD_UP => Btn::Up, AKEYCODE_DPAD_DOWN => Btn::Down, AKEYCODE_DPAD_LEFT => Btn::Left, AKEYCODE_DPAD_RIGHT => Btn::Right,
            AKEYCODE_DPAD_CENTER => Btn::A,
            _ if keyboard => match kc {
                AKEYCODE_Z => Btn::A, AKEYCODE_X => Btn::B, AKEYCODE_A => Btn::X, AKEYCODE_S => Btn::Y,
                AKEYCODE_Q => Btn::L1, AKEYCODE_W => Btn::R1, AKEYCODE_ENTER => Btn::Start,
                AKEYCODE_SHIFT_RIGHT | AKEYCODE_SPACE => Btn::Select, AKEYCODE_F1 => Btn::Guide,
                _ => return None,
            },
            _ => return None,
        })
    }

    fn on_input(&mut self, ev: &InputEvent) -> InputStatus {
        use ndk_sys::*;
        match ev {
            InputEvent::KeyEvent(k) => {
                let kc: u32 = k.key_code().into();
                if matches!(kc, AKEYCODE_VOLUME_UP | AKEYCODE_VOLUME_DOWN | AKEYCODE_VOLUME_MUTE) { return InputStatus::Unhandled; }
                let down = k.action() == KeyAction::Down;
                let repeat = k.repeat_count() > 0;
                if kc == AKEYCODE_BACK || kc == AKEYCODE_ESCAPE {
                    if down && !repeat { self.pending.push_back(Ev::Back); }
                    return InputStatus::Handled;
                }
                let src: u32 = k.source().into();
                let has = |m: u32| src & m == m;
                let gamepad = has(AINPUT_SOURCE_GAMEPAD) || has(AINPUT_SOURCE_JOYSTICK) || has(AINPUT_SOURCE_DPAD);
                let keyboard = !gamepad && has(AINPUT_SOURCE_KEYBOARD);
                let Some(b) = Self::key_to_btn(kc, keyboard) else { return InputStatus::Unhandled };
                let dev = if keyboard { KEYBOARD_DEV } else { k.device_id() };
                if let Some(slot) = self.pad_slot(dev, true) {
                    if down && repeat { self.pending.push_back(Ev::PadDown { pad: slot, btn: b }); } else { self.set_button(slot, b, down); }
                }
                InputStatus::Handled
            }
            InputEvent::MotionEvent(m) => {
                let src: u32 = m.source().into();
                let has = |x: u32| src & x == x;
                if has(AINPUT_SOURCE_JOYSTICK) {
                    let Some(slot) = self.pad_slot(m.device_id(), true) else { return InputStatus::Handled };
                    let p = m.pointer_at_index(0);
                    self.set_axis(slot, AX_LX, p.axis_value(Axis::X));
                    self.set_axis(slot, AX_LY, p.axis_value(Axis::Y));
                    self.set_axis(slot, AX_RX, p.axis_value(Axis::Z));
                    self.set_axis(slot, AX_RY, p.axis_value(Axis::Rz));
                    let lt = p.axis_value(Axis::Ltrigger).max(p.axis_value(Axis::Brake));
                    let rt = p.axis_value(Axis::Rtrigger).max(p.axis_value(Axis::Gas));
                    self.set_axis(slot, AX_LT, lt);
                    self.set_axis(slot, AX_RT, rt);
                    // gatilhos analógicos também viram L2/R2 digitais; o direcional em eixo (hat) vira botões
                    self.set_button(slot, Btn::L2, lt > 0.5);
                    self.set_button(slot, Btn::R2, rt > 0.5);
                    let (hx, hy) = (p.axis_value(Axis::HatX), p.axis_value(Axis::HatY));
                    self.set_button(slot, Btn::Left, hx < -0.5);
                    self.set_button(slot, Btn::Right, hx > 0.5);
                    self.set_button(slot, Btn::Up, hy < -0.5);
                    self.set_button(slot, Btn::Down, hy > 0.5);
                    return InputStatus::Handled;
                }
                if has(AINPUT_SOURCE_TOUCHSCREEN) || has(AINPUT_SOURCE_MOUSE) {
                    let idx = m.pointer_index();
                    match m.action() {
                        MotionAction::Down | MotionAction::PointerDown => {
                            let p = m.pointer_at_index(idx);
                            self.pending.push_back(Ev::TouchDown { id: p.pointer_id(), x: p.x(), y: p.y() });
                        }
                        MotionAction::Up | MotionAction::PointerUp => {
                            let p = m.pointer_at_index(idx);
                            self.pending.push_back(Ev::TouchUp { id: p.pointer_id(), x: p.x(), y: p.y() });
                        }
                        MotionAction::Move => {
                            for p in m.pointers() { self.pending.push_back(Ev::TouchMove { id: p.pointer_id(), x: p.x(), y: p.y() }); }
                        }
                        MotionAction::Cancel => {
                            for p in m.pointers() { self.pending.push_back(Ev::TouchUp { id: p.pointer_id(), x: -1.0, y: -1.0 }); }
                        }
                        _ => {}
                    }
                    return InputStatus::Handled;
                }
                InputStatus::Unhandled
            }
            _ => InputStatus::Unhandled,
        }
    }

    fn on_main(&mut self, m: MainEvent) {
        match m {
            MainEvent::InitWindow { .. } => self.window_up(),
            MainEvent::TerminateWindow { .. } => self.window_down(),
            MainEvent::WindowResized { .. } | MainEvent::ConfigChanged { .. } | MainEvent::ContentRectChanged { .. } => {
                self.query_size();
                self.insets_at = 0.0;
                self.refresh_insets();
                self.redraw = true;
            }
            MainEvent::RedrawNeeded { .. } => self.redraw = true,
            MainEvent::GainedFocus => self.pending.push_back(Ev::Resume),
            MainEvent::Resume { .. } => self.pending.push_back(Ev::Resume),
            MainEvent::Pause => self.pending.push_back(Ev::Pause),
            MainEvent::Destroy => self.pending.push_back(Ev::Quit),
            MainEvent::InsetsChanged { .. } => { self.insets_at = 0.0; self.refresh_insets(); self.redraw = true; }
            _ => {}
        }
    }

    fn finish_activity(&self) {
        let mut env = self.env();
        let _ = env.call_method(self.activity.as_obj(), "finish", "()V", &[]);
        Self::clear_exc(&mut env);
    }
}

fn create_plat(app: &AndroidApp) -> Result<Plat, String> {
    let egl = egl::Instance::new(egl::Static);
    let dpy = unsafe { egl.get_display(egl::DEFAULT_DISPLAY) }.ok_or("sem display EGL")?;
    egl.initialize(dpy).map_err(|e| format!("EGL: {e}"))?;
    let att = [egl::RENDERABLE_TYPE, egl::OPENGL_ES3_BIT, egl::SURFACE_TYPE, egl::WINDOW_BIT | egl::PBUFFER_BIT,
        egl::RED_SIZE, 8, egl::GREEN_SIZE, 8, egl::BLUE_SIZE, 8, egl::ALPHA_SIZE, 0, egl::DEPTH_SIZE, 0, egl::STENCIL_SIZE, 0, egl::NONE];
    let cfg = egl.choose_first_config(dpy, &att).ok().flatten().ok_or("sem configuração EGL ES3")?;
    let ctx = egl.create_context(dpy, cfg, None, &[egl::CONTEXT_CLIENT_VERSION, 3, egl::NONE]).map_err(|e| format!("contexto ES3: {e}"))?;
    let pbuf = egl.create_pbuffer_surface(dpy, cfg, &[egl::WIDTH, 1, egl::HEIGHT, 1, egl::NONE]).map_err(|e| format!("pbuffer: {e}"))?;
    egl.make_current(dpy, Some(pbuf), Some(pbuf), Some(ctx)).map_err(|e| format!("make_current: {e}"))?;
    let gles = unsafe { libloading::Library::new("libGLESv3.so").ok() };
    let gl = unsafe {
        glow::Context::from_loader_function_cstr(|s| {
            if let Some(f) = egl.get_proc_address(s.to_str().unwrap_or("")) { return f as *const c_void; }
            if let Some(l) = &gles { if let Ok(f) = l.get::<*const c_void>(s.to_bytes_with_nul()) { return *f; } }
            std::ptr::null()
        })
    };
    // JNI: a Ponte vem do class loader da Activity (FindClass na thread nativa não acha classes do app)
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread_permanently().map_err(|e| e.to_string())?;
    let act_obj = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let activity = env.new_global_ref(&act_obj).map_err(|e| e.to_string())?;
    let loader = env.call_method(&act_obj, "getClassLoader", "()Ljava/lang/ClassLoader;", &[]).and_then(|v| v.l()).map_err(|e| e.to_string())?;
    let name = env.new_string("com.singarcade.app.Ponte").map_err(|e| e.to_string())?;
    let cls = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)]).and_then(|v| v.l()).map_err(|e| e.to_string())?;
    let ponte = env.new_global_ref(&cls).map_err(|e| e.to_string())?;
    drop(env);
    let data = app.internal_data_path().unwrap_or_else(|| PathBuf::from("/data/local/tmp"));
    let cache = data.join("..").join("cache");
    let _ = std::fs::create_dir_all(&data);
    let _ = std::fs::create_dir_all(&cache);
    std::env::set_var("TMPDIR", &cache);
    let density = app.config().density().filter(|d| *d > 0 && *d < 0xfffe).map(|d| d as f32 / 160.0).unwrap_or(2.0);
    let mut p = Plat {
        app: app.clone(), egl, dpy, cfg, ctx, pbuf, surf: None, window: None, core: None, want_core: false, gl: Rc::new(gl),
        sw: 1, sh: 1, swap_iv: 1, wanted_hz: 0.0, density, insets: [0.0; 4], insets_at: 0.0,
        pads: Default::default(), pad_dev: [0; MAX_PADS], pads_changed: Box::new(1), vm, activity, ponte,
        paths: Paths { data: data.clone(), cache, bundled_cores: PathBuf::new(), user: PathBuf::new() }, ext_dir: PathBuf::new(),
        game_args: None, pending: VecDeque::new(), start: Instant::now(), audio: None, redraw: true, leaving: false, gles: None,
    };
    p.gles = unsafe { libloading::Library::new("libGLESv3.so").ok() };
    let act = p.activity.clone();
    let a = JValue::Object(act.as_obj());
    p.paths.bundled_cores = p.call_string("dirNativo", "(Landroid/app/Activity;)Ljava/lang/String;", &[a]).map(PathBuf::from).unwrap_or_default();
    p.ext_dir = p.call_string("dirExterno", "()Ljava/lang/String;", &[]).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/storage/emulated/0"));
    p.paths.user = p.ext_dir.clone();
    // argumentos do jogo (só na tela do jogo)
    if let Some(v) = p.call("argsJogo", "(Landroid/app/Activity;)[Ljava/lang/String;", &[JValue::Object(act.as_obj())]) {
        if let Ok(o) = v.l() {
            if !o.is_null() {
                let mut env = p.env();
                let arr = JObjectArray::from(o);
                let n = env.get_array_length(&arr).unwrap_or(0);
                let mut out = Vec::new();
                for i in 0..n {
                    if let Ok(e) = env.get_object_array_element(&arr, i) {
                        let js = JString::from(e);
                        if let Ok(s) = env.get_string(&js) { out.push(String::from(s)); }
                        let _ = env.delete_local_ref(js);
                    }
                }
                p.game_args = Some(out);
            }
        }
    }
    // controles: o Java avisa por este byte quando algo conecta ou desconecta
    {
        let ptr = &mut *p.pads_changed as *mut u8;
        let mut env = p.env();
        if let Ok(buf) = unsafe { env.new_direct_byte_buffer(ptr, 1) } {
            drop(env);
            p.call("observarControles", "(Landroid/app/Activity;Ljava/nio/ByteBuffer;)V", &[JValue::Object(act.as_obj()), JValue::Object(&buf)]);
        }
    }
    log_line(&format!("dados={} nativos={} externo={} densidade={:.2} jogo={}", p.paths.data.display(), p.paths.bundled_cores.display(), p.ext_dir.display(), density, p.game_args.is_some()));
    Ok(p)
}

type MakeScreen = Box<dyn FnMut(&mut Plat) -> Box<dyn Screen>>;

pub fn run(app: AndroidApp, mut make: MakeScreen) {
    sing_libretro::set_logger(log_line);
    std::panic::set_hook(Box::new(|i| log_line(&format!("PÂNICO: {i}"))));
    let mut p = match create_plat(&app) {
        Ok(p) => p,
        Err(e) => { log_line(&format!("plataforma não iniciou: {e}")); std::process::exit(1); }
    };
    let mut screen = make(&mut p);
    let mut flow = Flow::Poll;
    let mut quit = false;
    loop {
        let timeout = match flow {
            Flow::Poll => Some(Duration::ZERO),
            Flow::Wait(None) => Some(Duration::from_secs(1)),
            Flow::Wait(Some(t)) => Some(Duration::from_secs_f64(t.clamp(0.0, 1.0))),
            Flow::Exit => break,
        };
        let mut first = true;
        loop {
            // espera só na primeira volta; depois esvazia o que chegou sem bloquear
            let t = if first { timeout } else { Some(Duration::ZERO) };
            first = false;
            let mut got = false;
            app.poll_events(t, |e| {
                if let PollEvent::Main(m) = e { p.on_main(m); got = true; }
            });
            if let Ok(mut it) = app.input_events_iter() {
                while it.next(|ev| { got = true; p.on_input(ev) }) {}
            }
            if !got || !p.pending.is_empty() { break; }
        }
        if unsafe { std::ptr::read_volatile(&*p.pads_changed) } != 0 {
            *p.pads_changed = 0;
            p.scan_pads();
        }
        while let Some(e) = p.pending.pop_front() {
            if matches!(e, Ev::Quit) { quit = true; }
            screen.event(&mut p, &e);
        }
        if quit { break; }
        flow = if p.surf.is_some() || p.game_args.is_some() { screen.frame(&mut p) } else { Flow::Wait(Some(0.3)) };
        if flow == Flow::Exit {
            if !p.leaving {
                // central fechada pelo voltar: termina a Activity; o processo sai logo abaixo
                p.finish_activity();
                break;
            }
            // abrindo o jogo ou voltando à central: o Java troca de tela; espera a Activity ser destruída
            let t0 = p.now();
            while !quit && p.now() - t0 < 3.0 {
                app.poll_events(Some(Duration::from_millis(100)), |e| { if let PollEvent::Main(MainEvent::Destroy) = e { quit = true; } });
            }
            break;
        }
    }
    drop(screen);
    p.close_audio();
    // processo inteiro sai: nada fica ocupando memória em segundo plano
    std::process::exit(0);
}
