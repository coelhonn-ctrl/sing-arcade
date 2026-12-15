//! Áudio do jogo: reamostragem linear + controle dinâmico de taxa (±0,5%) numa fila circular sem trava.
//! Casa o relógio do jogo com o da saída de som sem estalos e sem atraso crescente.
//! A saída (WASAPI/ALSA via cpal no PC, AAudio no Android) só puxa da fila.
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

const RING_FRAMES: u32 = 16384; // ~340 ms a 48 kHz; potência de 2
const DRC_MAX: f64 = 0.005;

pub struct Ring {
    buf: Box<[std::cell::UnsafeCell<i16>]>,
    rd: AtomicU32,
    wr: AtomicU32,
}
// SAFETY: um produtor (thread do jogo) e um consumidor (thread de áudio); índices atômicos separam as áreas.
unsafe impl Sync for Ring {}
unsafe impl Send for Ring {}

impl Ring {
    pub fn new() -> Arc<Ring> {
        Arc::new(Ring {
            buf: (0..RING_FRAMES * 2).map(|_| std::cell::UnsafeCell::new(0)).collect(),
            rd: AtomicU32::new(0),
            wr: AtomicU32::new(0),
        })
    }
    pub fn fill(&self) -> u32 { self.wr.load(Ordering::Acquire).wrapping_sub(self.rd.load(Ordering::Acquire)) }

    fn push(&self, s: &[i16]) {
        let w = self.wr.load(Ordering::Acquire);
        let r = self.rd.load(Ordering::Acquire);
        let space = RING_FRAMES - w.wrapping_sub(r);
        let frames = ((s.len() / 2) as u32).min(space);
        for i in 0..frames {
            let k = (w.wrapping_add(i) & (RING_FRAMES - 1)) as usize;
            unsafe {
                *self.buf[k * 2].get() = s[i as usize * 2];
                *self.buf[k * 2 + 1].get() = s[i as usize * 2 + 1];
            }
        }
        self.wr.store(w.wrapping_add(frames), Ordering::Release);
    }

    /// Chamado pela thread de áudio: entrega `out.len()/2` quadros (silêncio se faltar).
    pub fn pull(&self, out: &mut [i16]) {
        let r = self.rd.load(Ordering::Acquire);
        let w = self.wr.load(Ordering::Acquire);
        let want = (out.len() / 2) as u32;
        let n = want.min(w.wrapping_sub(r));
        for i in 0..n {
            let k = (r.wrapping_add(i) & (RING_FRAMES - 1)) as usize;
            unsafe {
                out[i as usize * 2] = *self.buf[k * 2].get();
                out[i as usize * 2 + 1] = *self.buf[k * 2 + 1].get();
            }
        }
        for v in out[n as usize * 2..].iter_mut() { *v = 0; }
        self.rd.store(r.wrapping_add(n), Ordering::Release);
    }

    pub fn clear(&self) { self.rd.store(self.wr.load(Ordering::Acquire), Ordering::Release); }
    fn skip(&self, n: u32) {
        let f = self.fill();
        self.rd.fetch_add(n.min(f), Ordering::AcqRel);
    }
}

pub struct Audio {
    pub ring: Arc<Ring>,
    pub out_rate: u32,
    in_rate: f64,
    pos: f64,
    prev: [i16; 2],
    buf: Vec<i16>,
    pub latency_ms: f64,
    drc: f64,
    pub mute: bool,
    /// Sem saída de som (teste no PC sem placa): consome no ritmo do relógio.
    null_clock: Option<std::time::Instant>,
    null_eaten: f64,
}

impl Audio {
    pub fn new(ring: Arc<Ring>, out_rate: Option<u32>, in_rate: f64) -> Audio {
        Audio {
            ring,
            out_rate: out_rate.unwrap_or(48000),
            in_rate: if in_rate > 0.0 { in_rate } else { 44100.0 },
            pos: 0.0,
            prev: [0; 2],
            buf: Vec::with_capacity(8192),
            latency_ms: 48.0,
            drc: 0.0,
            mute: false,
            null_clock: if out_rate.is_none() { Some(std::time::Instant::now()) } else { None },
            null_eaten: 0.0,
        }
    }

    pub fn set_rate(&mut self, in_rate: f64) {
        self.in_rate = if in_rate > 0.0 { in_rate } else { 44100.0 };
        self.pos = 0.0;
    }

    pub fn push_samples(&mut self, s: &[i16]) {
        if self.mute { return; }
        let step = self.in_rate / (self.out_rate as f64 * (1.0 + self.drc));
        for fr in s.chunks_exact(2) {
            let (l, r) = (fr[0], fr[1]);
            while self.pos < 1.0 {
                let t = self.pos;
                self.buf.push((self.prev[0] as f64 + (l as f64 - self.prev[0] as f64) * t) as i16);
                self.buf.push((self.prev[1] as f64 + (r as f64 - self.prev[1] as f64) * t) as i16);
                self.pos += step;
            }
            self.pos -= 1.0;
            self.prev = [l, r];
        }
    }

    /// Ocupação da fila em relação à latência alvo (1.0 = no alvo).
    pub fn fill_ratio(&mut self) -> f64 {
        if let Some(t0) = self.null_clock {
            let el = t0.elapsed().as_secs_f64() * self.out_rate as f64;
            let eat = (el - self.null_eaten) as u32;
            if eat > 0 { self.null_eaten += eat as f64; self.ring.skip(eat); }
        }
        let target = self.out_rate as f64 * self.latency_ms / 1000.0;
        self.ring.fill() as f64 / target
    }

    /// Fim do quadro: manda o que o núcleo produziu e ajusta a taxa. Devolve a ocupação (0..100).
    pub fn end_frame(&mut self, fast_forward: bool, paused: bool) -> u32 {
        if !self.buf.is_empty() {
            if self.fill_ratio() > 3.0 { self.ring.clear(); } // atraso acumulado: joga fora
            if !fast_forward && !paused { self.ring.push(&self.buf); }
            self.buf.clear();
        }
        let fill = (self.fill_ratio() / 2.0).min(1.0);
        self.drc = (1.0 - 2.0 * fill) * DRC_MAX;
        (fill * 100.0) as u32
    }

    pub fn clear(&mut self) { self.ring.clear(); self.buf.clear(); }
}
