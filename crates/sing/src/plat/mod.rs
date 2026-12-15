//! Camada de plataforma. O resto do código (central, player, renderizador) só fala com o `Plat`
//! e recebe `Ev`. Implementações: `desktop` (Windows e Linux: winit + glutin + gilrs + cpal)
//! e `android` (NativeActivity + EGL + AAudio + uma ponte Java fina).
use std::path::PathBuf;

#[cfg(all(not(target_os = "android"), not(feature = "kms")))]
mod desktop;
#[cfg(all(not(target_os = "android"), not(feature = "kms")))]
pub use desktop::*;

#[cfg(target_os = "android")]
pub mod android;
#[cfg(target_os = "android")]
pub use android::*;

/// Botões no padrão de controle moderno (posição física, layout Xbox).
/// A = baixo, B = direita, X = esquerda, Y = cima.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum Btn { A = 0, B, X, Y, L1, R1, L2, R2, L3, R3, Start, Select, Guide, Up, Down, Left, Right }
pub const BTN_COUNT: usize = 17;

pub const AX_LX: usize = 0;
pub const AX_LY: usize = 1;
pub const AX_RX: usize = 2;
pub const AX_RY: usize = 3;
pub const AX_LT: usize = 4;
pub const AX_RT: usize = 5;
pub const MAX_PADS: usize = 4;

#[derive(Clone, Debug, Default)]
pub struct PadState {
    pub connected: bool,
    pub name: String,
    pub btn: [bool; BTN_COUNT],
    pub axis: [f32; 6],
}

impl PadState {
    pub fn pressed(&self, b: Btn) -> bool { self.btn[b as usize] }
}

/// Teclas do teclado que a central e o player entendem (o resto é ignorado).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key { Up, Down, Left, Right, Enter, Escape, Backspace, Tab, Space, F11, F1, Char(char) }

#[derive(Clone, Debug)]
pub enum Ev {
    TouchDown { id: i32, x: f32, y: f32 },
    TouchMove { id: i32, x: f32, y: f32 },
    TouchUp { id: i32, x: f32, y: f32 },
    /// Ponteiro sem clique (mouse no PC): só realce.
    Hover { x: f32, y: f32 },
    Scroll { dx: f32, dy: f32 },
    PadDown { pad: usize, btn: Btn },
    PadUp { pad: usize, btn: Btn },
    PadAxis { pad: usize, axis: usize, value: f32 },
    PadAdded { pad: usize },
    PadRemoved { pad: usize },
    Key { key: Key, down: bool, repeat: bool },
    /// Botão voltar do sistema (Android) ou Esc.
    Back,
    Pause,
    Resume,
    WindowLost,
    WindowReady,
    Quit,
}

/// O que a tela quer depois deste quadro.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Flow {
    /// Desenha de novo assim que possível (jogo rodando, animação).
    Poll,
    /// Nada mudando: espera evento (ou até o tempo dado, em segundos).
    Wait(Option<f64>),
    Exit,
}

#[derive(Clone, Debug)]
pub struct Paths {
    /// Pasta interna do app: biblioteca, capas, núcleos baixados, opções.
    pub data: PathBuf,
    pub cache: PathBuf,
    /// Núcleos que vêm com o app (pasta do .exe no PC; libs nativas do APK no Android).
    pub bundled_cores: PathBuf,
    /// Onde ficam ROMs, BIOS, saves e estados por padrão.
    pub user: PathBuf,
}

/// Uma tela do app (a central ou o player). A plataforma entrega eventos e pede quadros.
pub trait Screen {
    fn event(&mut self, p: &mut Plat, e: &Ev);
    fn frame(&mut self, p: &mut Plat) -> Flow;
}

pub fn read_mem_kb() -> (i64, i64) {
    // (PSS, RSS) em KB, quando o sistema informa
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let mut pss = -1;
        let mut rss = -1;
        if let Ok(s) = std::fs::read_to_string("/proc/self/smaps_rollup") {
            for l in s.lines() {
                let v = |l: &str| l.split_whitespace().nth(1).and_then(|x| x.parse().ok()).unwrap_or(-1);
                if l.starts_with("Pss:") { pss = v(l); }
                if l.starts_with("Rss:") { rss = v(l); }
            }
        }
        (pss, rss)
    }
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct Pmc { cb: u32, faults: u32, peak_ws: usize, ws: usize, qp: usize, qpp: usize, qnp: usize, qnpp: usize, pagefile: usize, peak_pf: usize, private: usize }
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn K32GetProcessMemoryInfo(p: isize, c: *mut Pmc, cb: u32) -> i32;
        }
        let mut c = Pmc { cb: std::mem::size_of::<Pmc>() as u32, ..Default::default() };
        unsafe {
            if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) != 0 {
                return ((c.private / 1024) as i64, (c.ws / 1024) as i64);
            }
        }
        (-1, -1)
    }
}

#[cfg(all(target_os = "linux", feature = "kms"))]
mod kms;
#[cfg(all(target_os = "linux", feature = "kms"))]
pub use kms::*;
