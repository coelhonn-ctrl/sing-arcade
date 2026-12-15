//! Sing Arcade · frontend libretro em Rust (núcleo, opções, saves e estados).
pub mod ffi;
pub mod host;
pub mod options;
pub mod saves;

pub use host::{Core, CoreConfig, Frontend, HostState};

static LOGGER: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

/// A plataforma define para onde vai o log (stderr no PC, logcat no Android).
pub fn set_logger(f: fn(&str)) { let _ = LOGGER.set(f); }

pub fn log(msg: &str) {
    match LOGGER.get() {
        Some(f) => f(msg),
        None => eprintln!("{msg}"),
    }
}
