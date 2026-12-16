//! Sing Arcade v4: um código só (Rust) para PC (Windows/Linux) e Android.
//! A central e o player são o mesmo programa; cada jogo roda em processo próprio.
pub mod audio;
pub mod cheevos;
pub mod covers;
pub mod device;
pub mod externos;
pub mod fonts;
pub mod img;
pub mod instalados;
pub mod library;
pub mod medal;
pub mod net;
pub mod plat;
pub mod profiles;
pub mod update;
pub mod player;
pub mod shot;
pub mod sincronia;
pub mod systems;
pub mod ui;

/// Memória alocada pelo código Rust do app (só com a feature medir-mem; senão -1).
pub static APP_HEAP: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(-1);

#[cfg(feature = "medir-mem")]
pub mod medir {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::Ordering::Relaxed;
    pub struct Contador;
    unsafe impl GlobalAlloc for Contador {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 { super::APP_HEAP.fetch_add(l.size() as isize, Relaxed); System.alloc(l) }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) { super::APP_HEAP.fetch_sub(l.size() as isize, Relaxed); System.dealloc(p, l) }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { super::APP_HEAP.fetch_add(n as isize - l.size() as isize, Relaxed); System.realloc(p, l, n) }
    }
}

/// Lê um texto de um objeto JSON ({"chave":"valor"}).
/// Antes procurava `"chave"` no texto: em {"reason":"error","error":"..."} achava o valor "error"
/// no lugar da chave e a mensagem do erro sumia. Agora o JSON é lido de verdade.
pub fn json_str(js: &str, key: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(js.trim()).ok()?.get(key)?.as_str().map(String::from)
}

/// Lê um número de um objeto JSON.
pub fn json_num(js: &str, key: &str) -> Option<f64> {
    serde_json::from_str::<serde_json::Value>(js.trim()).ok()?.get(key)?.as_f64()
}

#[cfg(test)]
mod tests_json {
    #[test]
    fn chave_igual_a_valor() {
        let j = r#"{"path":"C:\\jogos\\a \"b\".sfc","seconds":12.5,"reason":"error","errorKind":"core","error":"núcleo travou"}"#;
        assert_eq!(super::json_str(j, "error").as_deref(), Some("núcleo travou"));
        assert_eq!(super::json_str(j, "reason").as_deref(), Some("error"));
        assert_eq!(super::json_str(j, "path").as_deref(), Some("C:\\jogos\\a \"b\".sfc"));
        assert_eq!(super::json_num(j, "seconds"), Some(12.5));
        assert_eq!(super::json_str("lixo", "path"), None);
    }
}

/// Texto com escapes para JSON.
pub fn json_esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn make_screen(p: &mut plat::Plat) -> Box<dyn plat::Screen> {
    match p.game_args().map(|a| a.to_vec()) {
        Some(a) => Box::new(player::Player::new(p, &a)),
        None => Box::new(ui::Central::new(p)),
    }
}

#[cfg(not(target_os = "android"))]
pub fn run_desktop() { plat::run(Box::new(make_screen)); }

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) { plat::run(app, Box::new(make_screen)); }

#[cfg(test)]
mod tests {
    #[test]
    fn json() {
        let j = r#"{"path":"C:\\ROMs\\a \"b\".sfc","seconds": 12.5}"#;
        assert_eq!(super::json_str(j, "path").unwrap(), "C:\\ROMs\\a \"b\".sfc");
        assert_eq!(super::json_num(j, "seconds"), Some(12.5));
    }
}
