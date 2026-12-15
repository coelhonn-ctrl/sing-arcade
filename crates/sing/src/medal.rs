//! Medalha hexagonal das conquistas (mesma da central e do aviso dentro do jogo).
// desenho: posição, tamanho, cor e opacidade soltos, como no Gfx
#![allow(clippy::too_many_arguments)]
use sing_gfx::{Gfx, F_BOLD, F_MONO, F_TEXT};

pub const TIER_COLORS: [u32; 4] = [0xC98A5E, 0xC9D1DC, 0xFFC83D, 0xC77DFF];
pub const TIER_NAMES: [&str; 4] = ["BRONZE", "PRATA", "OURO", "LENDÁRIA"];
const LOCKED: u32 = 0x3A404D;
const INK: u32 = 0x07080C;

/// Hexágono de pé (como no design) com o ícone no meio. `icon`: 0 bandeira, 1 raio, 2 grade,
/// 3 estrela, 4 coroa, 5 lua, 6 combo, 7 mapa.
pub fn draw(g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, tier: u8, icon: u8, locked: bool, a: f32) {
    let c = if locked { LOCKED } else { TIER_COLORS[tier.min(3) as usize] };
    let hex = [x + w * 0.5, y, x + w, y + h * 0.25, x + w, y + h * 0.75, x + w * 0.5, y + h, x, y + h * 0.75, x, y + h * 0.25];
    g.poly(&hex, c, a);
    let (cx, cy, r) = (x + w * 0.5, y + h * 0.5, w.min(h) * 0.24);
    let ink = if locked { 0x12151C } else { INK };
    icon_shape(g, cx, cy, r, icon, ink, c, a);
}

fn icon_shape(g: &mut Gfx, cx: f32, cy: f32, r: f32, icon: u8, c: u32, back: u32, a: f32) {
    match icon {
        0 | 7 => {
            // bandeira: mastro e pano
            g.rect(cx - r * 0.85, cy - r, r * 0.22, r * 2.0, c, a);
            g.poly(&[cx - r * 0.63, cy - r, cx + r, cy - r, cx + r * 0.6, cy - r * 0.45, cx + r, cy + r * 0.1, cx - r * 0.63, cy + r * 0.1], c, a);
        }
        1 | 6 => {
            // raio
            g.poly(&[cx + r * 0.15, cy - r * 1.1, cx - r * 0.75, cy + r * 0.15, cx - r * 0.05, cy + r * 0.15, cx - r * 0.2, cy + r * 1.1, cx + r * 0.75, cy - r * 0.2, cx + r * 0.05, cy - r * 0.2], c, a);
        }
        2 => {
            let s = r * 0.8;
            for (dx, dy) in [(-1.0, -1.0), (0.15, -1.0), (-1.0, 0.15), (0.15, 0.15)] {
                g.rect(cx + dx * s, cy + dy * s, s * 0.85, s * 0.85, c, a);
            }
        }
        4 => {
            // coroa
            g.poly(&[cx - r, cy - r * 0.45, cx - r * 0.45, cy + r * 0.05, cx, cy - r * 0.85, cx + r * 0.45, cy + r * 0.05, cx + r, cy - r * 0.45, cx + r * 0.75, cy + r * 0.8, cx - r * 0.75, cy + r * 0.8], c, a);
        }
        5 => {
            // lua: círculo cheio menos um deslocado
            g.circle(cx, cy, r, c, a);
            g.circle(cx + r * 0.5, cy - r * 0.4, r * 0.8, back, a);
        }
        _ => {
            // estrela de 5 pontas
            let mut pts = Vec::with_capacity(20);
            for i in 0..10 {
                let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let rr = if i % 2 == 0 { r * 1.1 } else { r * 0.46 };
                pts.push(cx + ang.cos() * rr);
                pts.push(cy + ang.sin() * rr);
            }
            // poly preenche em leque a partir do primeiro ponto; a estrela precisa do centro
            for i in 0..10 {
                let j = (i + 1) % 10;
                g.tri(cx, cy, pts[i * 2], pts[i * 2 + 1], pts[j * 2], pts[j * 2 + 1], c, a);
            }
        }
    }
}


/// Aviso "CONQUISTA DESBLOQUEADA" (dentro do jogo e na central). `k` = opacidade/entrada 0..1.
pub fn banner(g: &mut Gfx, cw: f32, y: f32, s: f32, tier: u8, icon: u8, title: &str, desc: &str, points: u32, k: f32) {
    let (w, h) = ((560.0 * s).min(cw - 24.0 * s), 92.0 * s);
    let x = (cw - w) / 2.0;
    let tc = TIER_COLORS[tier.min(3) as usize];
    g.para(x, y, w, h, 18.0 * s, 0x12151C, 0.96 * k);
    g.para(x, y, w * 0.35, 4.0 * s, s, tc, k);
    draw(g, x + 24.0 * s, y + 14.0 * s, 58.0 * s, 64.0 * s, tier, icon, false, k);
    let tx = x + 100.0 * s;
    let tw = w - 100.0 * s - 90.0 * s;
    g.text_fit(F_MONO, 11.0 * s, tx, y + 26.0 * s, tw, tc, k, &format!("CONQUISTA DESBLOQUEADA · {}", TIER_NAMES[tier.min(3) as usize]), 1.5 * s);
    g.text_fit(F_BOLD, 19.0 * s, tx, y + 52.0 * s, tw, 0xF2F3F5, k, title, 0.0);
    g.text_fit(F_TEXT, 13.0 * s, tx, y + 74.0 * s, tw, 0xA9B0BC, k, desc, 0.0);
    let pts = format!("+{points}");
    let pw = g.text_w(F_BOLD, 22.0 * s, &pts, 0.0);
    g.text(F_BOLD, 22.0 * s, x + w - 34.0 * s - pw, y + 56.0 * s, tc, k, &pts, 0.0);
}
