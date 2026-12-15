#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(feature = "medir-mem")]
#[global_allocator]
static A: sing::medir::Contador = sing::medir::Contador;

fn main() {
    #[cfg(feature = "medir-mem")]
    sing::APP_HEAP.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    sing::run_desktop();
}
