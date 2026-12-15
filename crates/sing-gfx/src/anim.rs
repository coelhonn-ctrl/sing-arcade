//! Utilidades de animação. Regra da casa: nada de quique, só desaceleração.

/// Aproxima cubic-bezier(.22,1,.36,1): desacelera forte e chega sem passar do ponto.
pub fn ease_out(t: f64) -> f64 { if t <= 0.0 { 0.0 } else if t >= 1.0 { 1.0 } else { 1.0 - (1.0 - t).powf(4.2) } }

pub fn ease_in_out(t: f64) -> f64 {
    if t <= 0.0 { 0.0 } else if t >= 1.0 { 1.0 } else if t < 0.5 { 8.0 * t.powi(4) } else { 1.0 - (-2.0 * t + 2.0).powi(4) / 2.0 }
}

/// Aproximação exponencial (interrompível, nunca passa do alvo).
pub fn approach(cur: f32, target: f32, dt: f32, speed: f32) -> f32 {
    let k = 1.0 - (-dt * speed).exp();
    let v = cur + (target - cur) * k;
    if (target - v).abs() < 0.05 { target } else { v }
}

pub fn mix_rgb(a: u32, b: u32, t: f32) -> u32 {
    if t <= 0.0 { return a; }
    if t >= 1.0 { return b; }
    let ch = |s: u32| -> u32 {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        ((x + (y - x) * t) as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}
