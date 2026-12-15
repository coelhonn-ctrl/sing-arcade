//! Fontes da identidade visual (Anton, Space Grotesk, JetBrains Mono), embutidas no binário.
//! Ficam mapeadas do arquivo: só as páginas usadas entram na memória.
pub static ANTON: &[u8] = include_bytes!("../assets/fonts/Anton-Regular.ttf");
pub static GROTESK_MED: &[u8] = include_bytes!("../assets/fonts/SpaceGrotesk-Medium.ttf");
pub static GROTESK_BOLD: &[u8] = include_bytes!("../assets/fonts/SpaceGrotesk-Bold.ttf");
pub static MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf");

pub fn get(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "title" => ANTON,
        "text" => GROTESK_MED,
        "bold" => GROTESK_BOLD,
        "mono" => MONO,
        _ => return None,
    })
}

pub fn load_all(g: &mut sing_gfx::Gfx) -> bool {
    g.font_load(sing_gfx::F_TITLE, ANTON)
        & g.font_load(sing_gfx::F_TEXT, GROTESK_MED)
        & g.font_load(sing_gfx::F_BOLD, GROTESK_BOLD)
        & g.font_load(sing_gfx::F_MONO, MONO)
}

#[cfg(all(not(target_os = "android"), not(feature = "kms")))]
pub fn window_icon() -> Option<winit::window::Icon> {
    let (px, w, h) = crate::img::decode_png(include_bytes!("../assets/icon.png"), 256, 256, false)?;
    winit::window::Icon::from_rgba(px, w as u32, h as u32).ok()
}
