//! Sing Arcade v4: um código só (Rust) para PC (Windows/Linux) e Android.
//! A central e o player são o mesmo programa; cada jogo roda em processo próprio.
pub mod audio;
pub mod cheevos;
pub mod covers;
pub mod device;
pub mod fonts;
pub mod img;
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

/// Lê um texto de um JSON simples ({"chave":"valor"}), com escapes.
pub fn json_str(js: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let i = js.find(&pat)? + pat.len();
    let rest = js[i..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let mut out = String::new();
    let mut it = rest.chars();
    while let Some(c) = it.next() {
        match c {
            '"' => return Some(out),
            '\\' => match it.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'u' => {
                    let h: String = it.by_ref().take(4).collect();
                    out.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?).unwrap_or('?'));
                }
                o => out.push(o),
            },
            c => out.push(c),
        }
    }
    None
}

/// Lê um número de um JSON simples.
pub fn json_num(js: &str, key: &str) -> Option<f64> {
    let pat = format!("\"{key}\"");
    let i = js.find(&pat)? + pat.len();
    let rest = js[i..].trim_start().strip_prefix(':')?.trim_start();
    let end = rest.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))).unwrap_or(rest.len());
    rest[..end].parse().ok()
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
