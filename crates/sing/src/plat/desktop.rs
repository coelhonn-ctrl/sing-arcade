//! Plataforma do PC (Windows e Linux): janela winit, OpenGL via glutin (WGL/GLX/EGL),
//! controles via gilrs (XInput no Windows, evdev no Linux) e som via cpal (WASAPI/ALSA).
use super::*;
use glutin::config::{ConfigTemplateBuilder, GlConfig};
use glutin::context::{ContextApi, ContextAttributesBuilder, GlProfile, NotCurrentGlContext, PossiblyCurrentContext, PossiblyCurrentGlContext, Version};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::surface::{GlSurface, Surface, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use raw_window_handle::HasWindowHandle;
use std::ffi::{c_void, CStr, CString};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as WKey, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};

pub struct Plat {
    pub window: Window,
    surface: Surface<WindowSurface>,
    ui_ctx: PossiblyCurrentContext,
    core_ctx: Option<PossiblyCurrentContext>,
    core_current: bool,
    gl_config: glutin::config::Config,
    gl: Rc<glow::Context>,
    es: bool,
    pads: [PadState; MAX_PADS],
    gilrs: Option<gilrs::Gilrs>,
    pad_ids: [Option<gilrs::GamepadId>; MAX_PADS],
    pub paths: Paths,
    game_args: Option<Vec<String>>,
    pending_launch: Option<Vec<String>>,
    start: Instant,
    cursor: (f32, f32),
    mouse_down: bool,
    pub opts: DesktopOpts,
    audio_stream: Option<cpal::Stream>,
    pending: Vec<Ev>,
    redraw: bool,
    frame_no: u64,
    picked: Arc<std::sync::Mutex<Option<String>>>,
    login: Arc<std::sync::Mutex<Option<(String, String)>>>,
    text: Arc<std::sync::Mutex<Option<String>>>,
}

#[derive(Clone, Default)]
pub struct DesktopOpts {
    pub window_size: Option<(u32, u32)>,
    pub frames: Option<u64>,
    /// testes: sai (e captura) depois de tantos segundos, em vez de contar quadros
    pub seconds: Option<f64>,
    pub screenshot: Option<std::path::PathBuf>,
    pub fullscreen: bool,
}

fn log_line(s: &str) { eprintln!("{s}"); }

fn dirs() -> Paths {
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let data = if let Some(d) = std::env::var_os("SING_DADOS") {
        PathBuf::from(d)
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or(home.clone()).join("Sing Arcade")
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or(home.join(".local/share")).join("sing-arcade")
    };
    let cache = std::env::temp_dir();
    let _ = std::fs::create_dir_all(&data);
    Paths { bundled_cores: exe_dir.join("nucleos"), user: data.clone(), data, cache }
}

impl Plat {
    pub fn size(&self) -> (i32, i32) { let s = self.window.inner_size(); (s.width as i32, s.height as i32) }
    pub fn density(&self) -> f32 { self.window.scale_factor() as f32 }
    pub fn insets(&self) -> [f32; 4] { [0.0; 4] }
    pub fn now(&self) -> f64 { self.start.elapsed().as_secs_f64() }
    pub fn gl(&self) -> Rc<glow::Context> { self.gl.clone() }
    pub fn gl_es(&self) -> bool { self.es }
    pub fn default_fbo(&self) -> Option<glow::Framebuffer> { None }

    pub fn swap(&mut self) {
        // testes: guarda o último quadro desenhado antes de trocar (depois da troca o buffer é indefinido)
        if let (Some(path), Some(n)) = (self.opts.screenshot.clone(), self.opts.frames) {
            if self.frame_no + 4 >= n { crate::shot::save(&self.gl, self.size(), &path); }
        }
        let _ = self.surface.swap_buffers(&self.ui_ctx);
    }
    pub fn swap_interval(&mut self, n: u32) {
        let iv = NonZeroU32::new(n).map(SwapInterval::Wait).unwrap_or(SwapInterval::DontWait);
        let _ = self.surface.set_swap_interval(&self.ui_ctx, iv);
    }
    pub fn refresh_rate(&self) -> f32 {
        self.window.current_monitor().and_then(|m| m.refresh_rate_millihertz()).map(|m| m as f32 / 1000.0).unwrap_or(60.0)
    }
    pub fn set_frame_rate(&mut self, _hz: f32) {}

    /// Cria o contexto do núcleo 3D (texturas compartilhadas com o da interface).
    pub fn gl_core_create(&mut self, context_type: u32, major: u32, minor: u32) -> bool {
        use sing_libretro::ffi::*;
        let raw = self.window.window_handle().ok().map(|h| h.as_raw());
        let display = self.gl_config.display();
        let (api, profile) = match context_type {
            HW_OPENGL_CORE => (ContextApi::OpenGl(Some(Version::new(major.max(3) as u8, if major >= 3 { minor as u8 } else { 3 }))), Some(GlProfile::Core)),
            HW_OPENGL => (ContextApi::OpenGl(if major >= 2 { Some(Version::new(major as u8, minor as u8)) } else { None }), Some(GlProfile::Compatibility)),
            _ => (ContextApi::Gles(Some(Version::new(if context_type == HW_OPENGLES2 { 2 } else { major.max(3) as u8 }, if context_type == HW_OPENGLES2 { 0 } else { minor as u8 }))), None),
        };
        let mut b = ContextAttributesBuilder::new().with_sharing(&self.ui_ctx).with_context_api(api);
        if let Some(p) = profile { b = b.with_profile(p); }
        let attrs = b.build(raw);
        let ctx = unsafe { display.create_context(&self.gl_config, &attrs) };
        let ctx = match ctx {
            Ok(c) => c,
            Err(e) => {
                log_line(&format!("contexto do núcleo ({context_type} {major}.{minor}) falhou: {e}; tentando compatibilidade"));
                let attrs = ContextAttributesBuilder::new().with_sharing(&self.ui_ctx).with_profile(GlProfile::Compatibility).build(raw);
                match unsafe { display.create_context(&self.gl_config, &attrs) } { Ok(c) => c, Err(_) => return false }
            }
        };
        match ctx.make_current(&self.surface) {
            Ok(c) => { self.core_ctx = Some(c); self.core_current = true; true }
            Err(_) => false,
        }
    }

    /// true: contexto do núcleo; false: da interface.
    pub fn gl_use_core(&mut self, on: bool) {
        if on == self.core_current { return; }
        let ok = if on {
            match &self.core_ctx { Some(c) => c.make_current(&self.surface).is_ok(), None => false }
        } else {
            self.ui_ctx.make_current(&self.surface).is_ok()
        };
        if ok { self.core_current = on; }
    }

    pub fn gl_proc(&self, name: &CStr) -> *const c_void { self.gl_config.display().get_proc_address(name) }

    pub fn pad(&self, i: usize) -> &PadState { &self.pads[i.min(MAX_PADS - 1)] }
    pub fn rumble(&mut self, _pad: usize, _strong: f32, _weak: f32) {}
    pub fn vibrate(&mut self, _ms: i32) {}
    pub fn has_storage_access(&self) -> bool { true }
    pub fn request_storage_access(&mut self) {}
    pub fn is_touch_device(&self) -> bool { std::env::var_os("SING_TESTE_TOQUE").is_some() }

    pub fn font(&self, name: &str) -> Option<&'static [u8]> { crate::fonts::get(name) }

    pub fn open_audio(&mut self, ring: Arc<crate::audio::Ring>) -> Option<u32> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let dev = host.default_output_device()?;
        let cfg = dev.default_output_config().ok()?;
        let rate = cfg.sample_rate().0;
        let ch = cfg.channels() as usize;
        let sc = cpal::StreamConfig { channels: cfg.channels(), sample_rate: cfg.sample_rate(), buffer_size: cpal::BufferSize::Default };
        let mut tmp: Vec<i16> = Vec::new();
        let err = |e| eprintln!("áudio: {e}");
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_output_stream(&sc, move |out: &mut [f32], _| {
                let frames = out.len() / ch;
                tmp.resize(frames * 2, 0);
                ring.pull(&mut tmp);
                for (i, f) in out.chunks_mut(ch).enumerate() {
                    for (c, s) in f.iter_mut().enumerate() { *s = tmp[i * 2 + c.min(1)] as f32 / 32768.0; }
                }
            }, err, None),
            cpal::SampleFormat::I16 => dev.build_output_stream(&sc, move |out: &mut [i16], _| {
                let frames = out.len() / ch;
                tmp.resize(frames * 2, 0);
                ring.pull(&mut tmp);
                for (i, f) in out.chunks_mut(ch).enumerate() {
                    for (c, s) in f.iter_mut().enumerate() { *s = tmp[i * 2 + c.min(1)]; }
                }
            }, err, None),
            _ => return None,
        }.ok()?;
        stream.play().ok()?;
        self.audio_stream = Some(stream);
        log_line(&format!("áudio: {rate} Hz, {ch} canais"));
        Some(rate)
    }
    pub fn audio_pause(&mut self, p: bool) {
        use cpal::traits::StreamTrait;
        if let Some(s) = &self.audio_stream { if p { let _ = s.pause(); } else { let _ = s.play(); } }
    }
    pub fn close_audio(&mut self) { self.audio_stream = None; }

    /// Central: abre o jogo em outro processo e fecha esta (a memória da central volta toda ao sistema).
    pub fn launch_game(&mut self, args: Vec<String>) { self.pending_launch = Some(args); }
    pub fn game_args(&self) -> Option<&[String]> { self.game_args.as_deref() }
    /// Jogo: grava o resultado e reabre a central.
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
    /// Só o Android precisa: no PC a troca é feita direto pela atualização.
    pub fn install_update(&mut self, _path: &str) {}
    /// Emuladores externos (só o Android pergunta ao sistema; no PC a central procura o executável).
    pub fn pacotes_instalados(&mut self, _nomes: &[String]) -> Vec<String> { Vec::new() }
    pub fn abrir_emulador(&mut self, _p: &crate::externos::PedidoAndroid) -> bool { false }
    pub fn pacote_do_apk(&mut self, _apk: &str) -> Option<String> { None }
    pub fn open_url(&self, url: &str) {
        #[cfg(windows)]
        let _ = std::process::Command::new("explorer").arg(url).spawn();
        #[cfg(not(windows))]
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
    /// Jogo instalado no PC: link da loja (steam://, com.epicgames.launcher://) ou executável (GOG).
    pub fn abrir_nativo(&mut self, alvo: &str) {
        if alvo.contains("://") { self.open_url(alvo); return; }
        let exe = std::path::Path::new(alvo);
        let mut c = std::process::Command::new(exe);
        if let Some(d) = exe.parent() { c.current_dir(d); }
        if let Err(e) = c.spawn() { sing_libretro::log(&format!("não abriu {alvo}: {e}")); }
    }
    /// Só o Android tem apps de jogo; os jogos das lojas do PC a biblioteca acha sozinha.
    pub fn jogos_instalados(&mut self, _capas: &std::path::Path) -> Vec<crate::instalados::Achado> { Vec::new() }
    pub fn toggle_fullscreen(&mut self) {
        let f = if self.window.fullscreen().is_some() { None } else { Some(Fullscreen::Borderless(None)) };
        self.window.set_fullscreen(f);
    }
    /// A janela precisa ser redesenhada (mudou de tamanho, foi exposta).
    /// Onde ficam BIOS, saves e estados (no PC: a pasta de dados, a mesma da v0.3).
    pub fn user_dir(&self) -> PathBuf { self.paths.data.clone() }
    pub fn take_redraw(&mut self) -> bool { std::mem::take(&mut self.redraw) }
    /// Sincronização aberta/fechada (só o Android precisa pedir algo ao sistema).
    pub fn rede_local(&mut self, _on: bool) {}
    /// Escolher a pasta de ROMs: diálogo do sistema em segundo plano (PowerShell no Windows, zenity/kdialog no Linux).
    pub fn pick_folder(&mut self) {
        let out = self.picked.clone();
        let _ = std::thread::Builder::new().name("pasta".into()).spawn(move || {
            #[cfg(windows)]
            let r = {
                use std::os::windows::process::CommandExt;
                let ps = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = 'Pasta de ROMs da Sing Arcade'; if ($d.ShowDialog() -eq 'OK') { [Console]::OutputEncoding = [Text.Encoding]::UTF8; $d.SelectedPath }";
                std::process::Command::new("powershell").args(["-NoProfile", "-STA", "-Command", ps]).creation_flags(0x0800_0000).output()
            };
            #[cfg(not(windows))]
            let r = std::process::Command::new("zenity").args(["--file-selection", "--directory", "--title=Pasta de ROMs da Sing Arcade"]).output()
                .or_else(|_| std::process::Command::new("kdialog").args(["--getexistingdirectory", "."]).output());
            if let Ok(o) = r {
                let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if !s.is_empty() { *out.lock().unwrap() = Some(s); }
            }
        });
    }
    pub fn take_picked_folder(&mut self) -> Option<String> {
        let r = self.picked.lock().unwrap().take();
        if r.is_some() { self.redraw = true; }
        r
    }
    /// Pede usuário e senha do RetroAchievements numa janelinha do sistema (a senha não fica guardada).
    pub fn ask_login(&mut self) {
        let out = self.login.clone();
        let _ = std::thread::Builder::new().name("login".into()).spawn(move || {
            #[cfg(windows)]
            let r = {
                use std::os::windows::process::CommandExt;
                let ps = r#"Add-Type -AssemblyName System.Windows.Forms; [Console]::OutputEncoding = [Text.Encoding]::UTF8
$f = New-Object Windows.Forms.Form; $f.Text = 'RetroAchievements'; $f.Width = 340; $f.Height = 210; $f.StartPosition = 'CenterScreen'; $f.FormBorderStyle = 'FixedDialog'; $f.MaximizeBox = $false; $f.TopMost = $true
$l1 = New-Object Windows.Forms.Label; $l1.Text = 'Usuário'; $l1.Left = 16; $l1.Top = 16; $l1.Width = 290; $f.Controls.Add($l1)
$u = New-Object Windows.Forms.TextBox; $u.Left = 16; $u.Top = 36; $u.Width = 290; $f.Controls.Add($u)
$l2 = New-Object Windows.Forms.Label; $l2.Text = 'Senha'; $l2.Left = 16; $l2.Top = 66; $l2.Width = 290; $f.Controls.Add($l2)
$p = New-Object Windows.Forms.TextBox; $p.Left = 16; $p.Top = 86; $p.Width = 290; $p.UseSystemPasswordChar = $true; $f.Controls.Add($p)
$ok = New-Object Windows.Forms.Button; $ok.Text = 'Entrar'; $ok.Left = 206; $ok.Top = 122; $ok.Width = 100; $ok.DialogResult = 'OK'; $f.Controls.Add($ok); $f.AcceptButton = $ok
if ($f.ShowDialog() -eq 'OK') { $u.Text; $p.Text }"#;
                std::process::Command::new("powershell").args(["-NoProfile", "-STA", "-Command", ps]).creation_flags(0x0800_0000).output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).replace('\r', "").replacen('\n', "\t", 1))
            };
            #[cfg(not(windows))]
            let r = std::process::Command::new("zenity").args(["--forms", "--title=RetroAchievements", "--text=Entre na sua conta", "--add-entry=Usuário", "--add-password=Senha", "--separator=\t"]).output()
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
            if let Ok(s) = r {
                let s = s.trim_end_matches(['\n', '\r']);
                if let Some((u, p)) = s.split_once('\t') {
                    if !u.trim().is_empty() && !p.is_empty() { *out.lock().unwrap() = Some((u.trim().to_string(), p.trim_end_matches(['\n', '\r']).to_string())); }
                }
            }
        });
    }
    /// Pede um texto curto (nome de perfil) numa janelinha do sistema.
    pub fn ask_text(&mut self, title: &str, initial: &str) {
        let out = self.text.clone();
        let (title, initial) = (title.replace(['\'', '"'], ""), initial.replace(['\'', '"'], ""));
        let _ = std::thread::Builder::new().name("texto".into()).spawn(move || {
            #[cfg(windows)]
            let r = {
                use std::os::windows::process::CommandExt;
                let ps = format!("Add-Type -AssemblyName Microsoft.VisualBasic; [Console]::OutputEncoding = [Text.Encoding]::UTF8; [Microsoft.VisualBasic.Interaction]::InputBox('Nome', '{title}', '{initial}')");
                std::process::Command::new("powershell").args(["-NoProfile", "-STA", "-Command", &ps]).creation_flags(0x0800_0000).output()
            };
            #[cfg(not(windows))]
            let r = std::process::Command::new("zenity").args(["--entry", &format!("--title={title}"), "--text=Nome", &format!("--entry-text={initial}")]).output();
            if let Ok(o) = r {
                let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if !s.is_empty() { *out.lock().unwrap() = Some(s); }
            }
        });
    }
    pub fn last_game_exit(&mut self, _since_ms: i64) -> Option<String> { None }
    pub fn take_text(&mut self) -> Option<String> {
        let r = self.text.lock().unwrap().take();
        if r.is_some() { self.redraw = true; }
        r
    }
    pub fn take_login(&mut self) -> Option<(String, String)> {
        let r = self.login.lock().unwrap().take();
        if r.is_some() { self.redraw = true; }
        r
    }
    pub fn device_info(&self) -> crate::device::RawDevice { crate::device::desktop_raw(&self.gl) }

    fn poll_pads(&mut self) {
        let Some(g) = self.gilrs.as_mut() else { return };
        while let Some(ev) = g.next_event() {
            use gilrs::{Axis, Button, EventType};
            let slot = match self.pad_ids.iter().position(|p| *p == Some(ev.id)) {
                Some(s) => s,
                None => {
                    let Some(s) = self.pad_ids.iter().position(|p| p.is_none()) else { continue };
                    self.pad_ids[s] = Some(ev.id);
                    self.pads[s] = PadState { connected: true, name: g.gamepad(ev.id).name().to_string(), ..Default::default() };
                    self.pending.push(Ev::PadAdded { pad: s });
                    s
                }
            };
            let map = |b: Button| -> Option<Btn> {
                Some(match b {
                    Button::South => Btn::A, Button::East => Btn::B, Button::West => Btn::X, Button::North => Btn::Y,
                    Button::LeftTrigger => Btn::L1, Button::RightTrigger => Btn::R1,
                    Button::LeftTrigger2 => Btn::L2, Button::RightTrigger2 => Btn::R2,
                    Button::LeftThumb => Btn::L3, Button::RightThumb => Btn::R3,
                    Button::Start => Btn::Start, Button::Select => Btn::Select, Button::Mode => Btn::Guide,
                    Button::DPadUp => Btn::Up, Button::DPadDown => Btn::Down, Button::DPadLeft => Btn::Left, Button::DPadRight => Btn::Right,
                    _ => return None,
                })
            };
            match ev.event {
                EventType::ButtonPressed(b, _) => if let Some(b) = map(b) {
                    self.pads[slot].btn[b as usize] = true;
                    self.pending.push(Ev::PadDown { pad: slot, btn: b });
                },
                EventType::ButtonReleased(b, _) => if let Some(b) = map(b) {
                    self.pads[slot].btn[b as usize] = false;
                    self.pending.push(Ev::PadUp { pad: slot, btn: b });
                },
                EventType::ButtonChanged(b, v, _) => {
                    let ax = match b { Button::LeftTrigger2 => AX_LT, Button::RightTrigger2 => AX_RT, _ => continue };
                    self.pads[slot].axis[ax] = v;
                }
                EventType::AxisChanged(a, v, _) => {
                    let (ax, v) = match a {
                        Axis::LeftStickX => (AX_LX, v), Axis::LeftStickY => (AX_LY, -v),
                        Axis::RightStickX => (AX_RX, v), Axis::RightStickY => (AX_RY, -v),
                        Axis::LeftZ => (AX_LT, v), Axis::RightZ => (AX_RT, v),
                        _ => continue,
                    };
                    self.pads[slot].axis[ax] = v;
                    self.pending.push(Ev::PadAxis { pad: slot, axis: ax, value: v });
                }
                EventType::Disconnected => {
                    self.pads[slot] = PadState::default();
                    self.pad_ids[slot] = None;
                    self.pending.push(Ev::PadRemoved { pad: slot });
                }
                _ => {}
            }
        }
    }
}

type MakeScreen = Box<dyn FnMut(&mut Plat) -> Box<dyn Screen>>;

struct Runner {
    plat: Option<Plat>,
    screen: Option<Box<dyn Screen>>,
    make: MakeScreen,
    game_args: Option<Vec<String>>,
    opts: DesktopOpts,
    frames: u64,
    exit_launch: Option<Vec<String>>,
}

fn create_plat(el: &ActiveEventLoop, game_args: Option<Vec<String>>, opts: &DesktopOpts) -> Result<Plat, String> {
    let mut attrs = Window::default_attributes().with_title("Sing Arcade").with_visible(true);
    if let Some((w, h)) = opts.window_size {
        attrs = attrs.with_inner_size(winit::dpi::PhysicalSize::new(w, h)).with_resizable(false);
    } else {
        attrs = attrs.with_maximized(true).with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
        if opts.fullscreen { attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None))); }
    }
    if let Some(icon) = crate::fonts::window_icon() { attrs = attrs.with_window_icon(Some(icon)); }
    let template = ConfigTemplateBuilder::new().with_alpha_size(8);
    let (window, gl_config) = DisplayBuilder::new()
        .with_window_attributes(Some(attrs))
        .build(el, template, |mut cs| {
            let first = cs.next().unwrap();
            cs.fold(first, |a, b| if b.num_samples() < a.num_samples() { b } else { a })
        })
        .map_err(|e| format!("janela/OpenGL: {e}"))?;
    let window = window.ok_or("sem janela")?;
    let raw = window.window_handle().ok().map(|h| h.as_raw());
    let display = gl_config.display();
    let core33 = ContextAttributesBuilder::new().with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3)))).with_profile(GlProfile::Core).build(raw);
    let es3 = ContextAttributesBuilder::new().with_context_api(ContextApi::Gles(Some(Version::new(3, 0)))).build(raw);
    let (nc, es) = match unsafe { display.create_context(&gl_config, &core33) } {
        Ok(c) => (c, false),
        Err(e) => {
            log_line(&format!("OpenGL 3.3 indisponível ({e}); tentando OpenGL ES 3"));
            (unsafe { display.create_context(&gl_config, &es3) }.map_err(|e| format!("sem OpenGL 3.3 nem ES 3: {e}"))?, true)
        }
    };
    let sattrs = window.build_surface_attributes(Default::default()).map_err(|e| e.to_string())?;
    let surface = unsafe { display.create_window_surface(&gl_config, &sattrs) }.map_err(|e| e.to_string())?;
    let ui_ctx = nc.make_current(&surface).map_err(|e| e.to_string())?;
    let gl = unsafe { glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s)) };
    let gilrs = gilrs::GilrsBuilder::new().with_default_filters(true).build().ok();
    let mut p = Plat {
        window, surface, ui_ctx, core_ctx: None, core_current: false, gl_config, gl: Rc::new(gl), es,
        pads: Default::default(), gilrs, pad_ids: [None; MAX_PADS], paths: dirs(), game_args,
        pending_launch: None, start: Instant::now(), cursor: (0.0, 0.0), mouse_down: false, opts: opts.clone(),
        audio_stream: None, pending: Vec::new(), redraw: true, frame_no: 0, picked: Default::default(), login: Default::default(), text: Default::default(),
    };
    // controles já conectados
    if let Some(g) = p.gilrs.as_ref() {
        let found: Vec<(gilrs::GamepadId, String)> = g.gamepads().filter(|(_, gp)| gp.is_connected()).map(|(id, gp)| (id, gp.name().to_string())).take(MAX_PADS).collect();
        for (i, (id, name)) in found.into_iter().enumerate() {
            p.pad_ids[i] = Some(id);
            p.pads[i] = PadState { connected: true, name, ..Default::default() };
        }
    }
    p.swap_interval(1);
    Ok(p)
}

fn map_key(k: &WKey) -> Option<Key> {
    Some(match k {
        WKey::Named(NamedKey::ArrowUp) => Key::Up,
        WKey::Named(NamedKey::ArrowDown) => Key::Down,
        WKey::Named(NamedKey::ArrowLeft) => Key::Left,
        WKey::Named(NamedKey::ArrowRight) => Key::Right,
        WKey::Named(NamedKey::Enter) => Key::Enter,
        WKey::Named(NamedKey::Escape) => Key::Escape,
        WKey::Named(NamedKey::Backspace) => Key::Backspace,
        WKey::Named(NamedKey::Tab) => Key::Tab,
        WKey::Named(NamedKey::Space) => Key::Space,
        WKey::Named(NamedKey::F11) => Key::F11,
        WKey::Named(NamedKey::F1) => Key::F1,
        WKey::Named(NamedKey::Shift) => Key::Char('⇧'),
        WKey::Character(c) => Key::Char(c.chars().next()?.to_ascii_lowercase()),
        _ => return None,
    })
}

impl Runner {
    fn dispatch(&mut self, e: Ev) {
        if let (Some(p), Some(s)) = (self.plat.as_mut(), self.screen.as_mut()) { s.event(p, &e); }
    }
}

impl ApplicationHandler for Runner {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.plat.is_some() { return; }
        match create_plat(el, self.game_args.take(), &self.opts) {
            Ok(mut p) => {
                let s = (self.make)(&mut p);
                self.plat = Some(p);
                self.screen = Some(s);
                self.dispatch(Ev::WindowReady);
            }
            Err(e) => {
                log_line(&format!("não deu para abrir a janela: {e}"));
                if mesa::relaunch() { log_line("abrindo de novo com OpenGL em software (Mesa)"); }
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(p) = self.plat.as_mut() else { return };
        let ev = match event {
            WindowEvent::CloseRequested => Some(Ev::Quit),
            WindowEvent::Resized(s) => {
                if let (Some(w), Some(h)) = (NonZeroU32::new(s.width), NonZeroU32::new(s.height)) { p.surface.resize(&p.ui_ctx, w, h); }
                p.redraw = true;
                None
            }
            WindowEvent::RedrawRequested => { p.redraw = true; None }
            // perder o foco não pausa (no PC dá para jogar com a janela atrás); minimizar/cobrir, sim
            WindowEvent::Occluded(o) => Some(if o { Ev::Pause } else { Ev::Resume }),
            WindowEvent::CursorMoved { position, .. } => {
                p.cursor = (position.x as f32, position.y as f32);
                Some(if p.mouse_down { Ev::TouchMove { id: 0, x: p.cursor.0, y: p.cursor.1 } } else { Ev::Hover { x: p.cursor.0, y: p.cursor.1 } })
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                p.mouse_down = state == ElementState::Pressed;
                let (x, y) = p.cursor;
                Some(if p.mouse_down { Ev::TouchDown { id: 0, x, y } } else { Ev::TouchUp { id: 0, x, y } })
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => Some(Ev::Back),
            WindowEvent::MouseWheel { delta, .. } => Some(match delta {
                MouseScrollDelta::LineDelta(x, y) => Ev::Scroll { dx: x * 60.0, dy: y * 60.0 },
                MouseScrollDelta::PixelDelta(d) => Ev::Scroll { dx: d.x as f32, dy: d.y as f32 },
            }),
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed && event.logical_key == WKey::Named(NamedKey::F11) { p.toggle_fullscreen(); }
                map_key(&event.logical_key).map(|key| Ev::Key { key, down: event.state == ElementState::Pressed, repeat: event.repeat })
            }
            _ => None,
        };
        if let Some(e) = ev {
            let quit = matches!(e, Ev::Quit);
            self.dispatch(e);
            if quit && self.screen.is_none() { el.exit(); }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(p) = self.plat.as_mut() else { return };
        p.poll_pads();
        let pend: Vec<Ev> = std::mem::take(&mut p.pending);
        for e in pend { self.dispatch(e); }
        let (Some(p), Some(s)) = (self.plat.as_mut(), self.screen.as_mut()) else { return };
        p.frame_no = self.frames;
        if let Some(sec) = p.opts.seconds {
            let t = p.now();
            if t + 0.3 >= sec { p.redraw = true; }
            if t >= sec && p.opts.frames.is_none() { p.opts.frames = Some(self.frames + 3); }
        }
        if p.opts.frames.is_some_and(|n| self.frames + 6 >= n) { p.redraw = true; }
        let mut flow = s.frame(p);
        self.frames += 1;
        if let Some(n) = p.opts.frames {
            if self.frames >= n {
                let (pss, rss) = read_mem_kb();
                let app = crate::APP_HEAP.load(std::sync::atomic::Ordering::Relaxed);
                println!("MEMORIA pss_kb={pss} rss_kb={rss} app_heap_kb={} quadros={}", if app >= 0 { app / 1024 } else { -1 }, self.frames);
                flow = Flow::Exit;
            }
        }
        if p.pending_launch.is_some() { flow = Flow::Exit; }
        match flow {
            Flow::Poll => el.set_control_flow(ControlFlow::Poll),
            Flow::Wait(None) => el.set_control_flow(ControlFlow::Wait),
            Flow::Wait(Some(t)) => el.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_secs_f64(t.max(0.001)))),
            Flow::Exit => {
                self.exit_launch = p.pending_launch.take();
                self.screen = None;
                el.exit();
            }
        }
    }
}

/// Variável que o vigia põe no processo do jogo (aí quem reabre a central é o vigia).
const VIGIADO: &str = "SING_VIGIADO";

/// Vigia do jogo (processo mínimo, sem janela nem GL): abre o jogo, espera e reabre a central.
/// Sem ele, um núcleo que trava (erro de memória, falta de BIOS que derruba o emulador) deixava a
/// pessoa sem nada na tela, sem a central e sem saber o que houve. Com ele, a central volta e mostra
/// o motivo, que também fica em diagnostico.txt.
fn vigiar(args: &[String]) {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("sing-arcade"));
    let resultado = dirs().data.join("ultimo-jogo.json");
    let _ = std::fs::remove_file(&resultado);
    if args.first().map(String::as_str) == Some("--externo") {
        vigiar_externo(&args[1..], &resultado);
        reabrir_central(&exe);
        return;
    }
    let fim = std::process::Command::new(&exe).arg("--jogo").args(args).env(VIGIADO, "1").status();
    if !resultado.is_file() {
        let rom = args.iter().position(|a| a == "--rom").and_then(|i| args.get(i + 1)).cloned().unwrap_or_default();
        let como = match &fim {
            Ok(s) => {
                #[cfg(unix)]
                let sinal = std::os::unix::process::ExitStatusExt::signal(s);
                #[cfg(not(unix))]
                let sinal: Option<i32> = None;
                match (s.code(), sinal) {
                    (_, Some(11)) => "erro de memória no núcleo".to_string(),
                    (_, Some(n)) => format!("sinal {n}"),
                    // no Windows o travamento vem como código de exceção (0xC0000005 = acesso inválido)
                    (Some(c), _) if !(0..=0xFFFF).contains(&c) => format!("código {:#X}", c as u32),
                    (Some(c), _) => format!("código {c}"),
                    (None, None) => "fechado pelo sistema".into(),
                }
            }
            Err(e) => format!("não abriu: {e}"),
        };
        log_line(&format!("o jogo terminou sem resultado ({como})"));
        let msg = format!("O emulador fechou de repente ({como}). Se repetir, tente outro núcleo em Configurações → Núcleos.");
        let _ = sing_libretro::gravar_atomico(&resultado, format!("{{\"path\":\"{}\",\"seconds\":0,\"reason\":\"error\",\"errorKind\":\"crash\",\"error\":\"{}\"}}", crate::json_esc(&rom), crate::json_esc(&msg)).as_bytes());
    }
    reabrir_central(&exe);
}

fn reabrir_central(exe: &std::path::Path) {
    let mut c = std::process::Command::new(exe);
    c.arg("--voltou");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0000_0008); // DETACHED_PROCESS
    }
    if let Err(e) = c.spawn() { log_line(&format!("não reabri a central: {e}")); }
}

/// Emulador externo (RPCS3, Eden, shadPS4…): `rom executável argumentos…`. Roda com a pasta dele
/// como pasta atual (alguns procuram os arquivos ao lado do .exe), espera fechar e grava o tempo
/// jogado. Se fechar logo de cara com erro, a central mostra o motivo provável.
fn vigiar_externo(args: &[String], resultado: &std::path::Path) {
    let (Some(rom), Some(prog)) = (args.first(), args.get(1)) else { return };
    let nome = std::path::Path::new(prog).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut c = std::process::Command::new(prog);
    c.args(&args[2..]);
    if let Some(d) = std::path::Path::new(prog).parent() { c.current_dir(d); }
    let ini = Instant::now();
    let fim = c.status();
    let secs = ini.elapsed().as_secs_f64();
    let erro = match &fim {
        Err(e) => Some(format!("O {nome} não abriu ({e}).")),
        Ok(s) if !s.success() && secs < 5.0 => Some(format!("O {nome} fechou logo ao abrir ({}). Confira no próprio emulador o firmware/chaves e se o jogo está no formato certo.",
            s.code().map(|c| format!("código {c}")).unwrap_or_else(|| "sem código".into()))),
        _ => None,
    };
    let json = match &erro {
        Some(m) => { log_line(m); format!("{{\"path\":\"{}\",\"seconds\":{secs:.1},\"reason\":\"error\",\"errorKind\":\"externo\",\"error\":\"{}\"}}", crate::json_esc(rom), crate::json_esc(m)) }
        None => format!("{{\"path\":\"{}\",\"seconds\":{secs:.1},\"reason\":\"user\"}}", crate::json_esc(rom)),
    };
    let _ = sing_libretro::gravar_atomico(resultado, json.as_bytes());
}

/// Opções da linha de comando: as de teste da central e, depois de `--jogo`, os argumentos do jogo.
fn ler_argumentos(all: &[String]) -> (DesktopOpts, Option<Vec<String>>) {
    let mut opts = DesktopOpts::default();
    let mut game_args: Option<Vec<String>> = None;
    let mut i = 0;
    while i < all.len() {
        match all[i].as_str() {
            "--jogo" => { game_args = Some(all[i + 1..].to_vec()); break; }
            "--segundos" => { opts.seconds = all.get(i + 1).and_then(|s| s.parse().ok()); i += 1; }
            "--tela-cheia" => opts.fullscreen = true,
            a => if opcao_herdavel(&mut opts, a, all.get(i + 1)) { i += 1; },
        }
        i += 1;
    }
    // o jogo herda as opções de teste da central (janela, quadros) quando vierem depois de --jogo
    if let Some(g) = &game_args {
        for (k, a) in g.iter().enumerate() { opcao_herdavel(&mut opts, a, g.get(k + 1)); }
    }
    (opts, game_args)
}

/// `--janela LxA`, `--quadros N` e `--captura arquivo`, que valem tanto para a central quanto para o jogo.
/// Devolve se `nome` era uma delas (o valor é o argumento seguinte).
fn opcao_herdavel(opts: &mut DesktopOpts, nome: &str, valor: Option<&String>) -> bool {
    match nome {
        "--janela" => { if let Some((w, h)) = valor.and_then(|s| s.split_once('x')) { opts.window_size = w.parse().ok().zip(h.parse().ok()); } }
        "--quadros" => opts.frames = valor.and_then(|s| s.parse().ok()),
        "--captura" => opts.screenshot = valor.map(PathBuf::from),
        _ => return false,
    }
    true
}

pub fn run(make: MakeScreen) {
    sing_libretro::set_logger(log_line);
    let todos: Vec<String> = std::env::args().skip(1).collect();
    if todos.first().map(String::as_str) == Some("--vigiar") { vigiar(&todos[1..]); return; }
    mesa::setup();
    let (opts, game_args) = ler_argumentos(&todos);
    let el = match EventLoop::new() { Ok(e) => e, Err(e) => { log_line(&format!("sem sistema de janelas: {e}")); return; } };
    let mut r = Runner { plat: None, screen: None, make, game_args, opts, frames: 0, exit_launch: None };
    let _ = el.run_app(&mut r);
    let launch = r.exit_launch.take();
    drop(r);
    if let Some(args) = launch {
        let voltar = args.first().map(|s| s.as_str()) == Some("--voltou");
        // jogo vigiado: quem reabre a central é o vigia, que está esperando este processo terminar
        if voltar && std::env::var_os(VIGIADO).is_some() { return; }
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("sing-arcade"));
        let mut cmd = std::process::Command::new(exe);
        if !voltar { cmd.arg("--vigiar"); }
        cmd.args(&args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0000_0008); // DETACHED_PROCESS
        }
        if let Err(e) = cmd.spawn() { log_line(&format!("não abri o próximo processo: {e}")); }
    }
}

pub fn c_string(s: &str) -> CString { CString::new(s).unwrap_or_default() }

/// OpenGL em software para máquina sem 3D (VM, driver básico). Se a janela não abre com GL 3.3/ES 3,
/// o programa se abre de novo com SING_MESA=1, e o Windows passa a achar o opengl32.dll da pasta mesa/
/// antes do do sistema. O processo do jogo herda a variável.
mod mesa {
    #[cfg(windows)]
    fn dir() -> Option<std::path::PathBuf> {
        let d = std::env::current_exe().ok()?.parent()?.join("mesa");
        d.join("opengl32.dll").exists().then_some(d)
    }
    #[cfg(windows)]
    pub fn setup() {
        #[link(name = "kernel32")]
        extern "system" { fn SetDllDirectoryW(path: *const u16) -> i32; }
        if std::env::var_os("SING_MESA").is_none() { return; }
        let Some(d) = dir() else { return };
        use std::os::windows::ffi::OsStrExt;
        let w: Vec<u16> = d.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        unsafe { SetDllDirectoryW(w.as_ptr()); }
    }
    #[cfg(windows)]
    pub fn relaunch() -> bool {
        if std::env::var_os("SING_MESA").is_some() || dir().is_none() { return false; }
        let Ok(exe) = std::env::current_exe() else { return false };
        let mut c = std::process::Command::new(exe);
        c.args(std::env::args_os().skip(1)).env("SING_MESA", "1");
        // jogo com vigia: espera o novo processo para o vigia ver como o jogo terminou de verdade
        if std::env::var_os(super::VIGIADO).is_some() { return c.status().is_ok(); }
        c.spawn().is_ok()
    }
    #[cfg(not(windows))]
    pub fn setup() {}
    #[cfg(not(windows))]
    pub fn relaunch() -> bool { false }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn argumentos() {
        let a: Vec<String> = "--janela 800x600 --tela-cheia --quadros 5 --jogo --rom x.sfc --captura a.png".split(' ').map(String::from).collect();
        let (o, jogo) = ler_argumentos(&a);
        assert_eq!(o.window_size, Some((800, 600)));
        assert_eq!(o.frames, Some(5));
        assert!(o.fullscreen);
        assert_eq!(o.screenshot, Some(PathBuf::from("a.png")));
        assert_eq!(jogo.unwrap(), vec!["--rom", "x.sfc", "--captura", "a.png"]);
    }
}
