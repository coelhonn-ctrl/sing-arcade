//! Cache de capas na GPU: decodifica em segundo plano, envia à GPU na thread de desenho
//! e solta as mais antigas. Capas em RGB565 (metade da memória de RGBA).
use sing_gfx::{Gfx, Tex};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

struct Entry { tex: Option<Tex>, ready_at: f64, used: u64, missing: bool, pending: bool }

/// Pedido à thread das capas: arquivo e tamanho máximo.
type Pedido = (PathBuf, i32, i32);
/// Resposta da thread: arquivo e a imagem já decodificada (pixels, largura, altura), se deu.
type Decodificada = (PathBuf, Option<(Vec<u8>, i32, i32)>);

pub struct Covers {
    map: HashMap<PathBuf, Entry>,
    tx: Sender<Pedido>,
    rx: Receiver<Decodificada>,
    tick: u64,
    pub max_loaded: usize,
}

impl Covers {
    #[allow(clippy::new_without_default)] // new() abre a thread das capas: não é um valor padrão barato
    pub fn new() -> Covers {
        let (tx, wrx) = channel::<Pedido>();
        let (wtx, rx) = channel();
        let _ = std::thread::Builder::new().name("capas".into()).stack_size(256 * 1024).spawn(move || {
            while let Ok((p, w, h)) = wrx.recv() {
                let r = std::fs::read(&p).ok().and_then(|d| crate::img::decode_png(&d, w, h, true));
                if wtx.send((p, r)).is_err() { break; }
            }
        });
        Covers { map: HashMap::new(), tx, rx, tick: 0, max_loaded: 48 }
    }

    /// Pede a imagem; devolve None enquanto não estiver pronta. `fade` vai de 0 a 1 desde que ficou pronta.
    pub fn get(&mut self, path: &std::path::Path, maxw: i32, maxh: i32, now: f64) -> Option<(Tex, f32)> {
        self.tick += 1;
        if let Some(e) = self.map.get_mut(path) {
            e.used = self.tick;
            if let Some(t) = e.tex { return Some((t, ((now - e.ready_at) / 0.35).clamp(0.0, 1.0) as f32)); }
            if e.missing || e.pending { return None; }
        }
        if !path.is_file() {
            self.map.insert(path.to_path_buf(), Entry { tex: None, ready_at: 0.0, used: self.tick, missing: true, pending: false });
            return None;
        }
        self.map.insert(path.to_path_buf(), Entry { tex: None, ready_at: 0.0, used: self.tick, missing: false, pending: true });
        let _ = self.tx.send((path.to_path_buf(), maxw, maxh));
        None
    }

    /// Envia à GPU o que já foi decodificado. true se mudou algo (precisa redesenhar).
    pub fn pump(&mut self, g: &mut Gfx, now: f64) -> bool {
        let mut changed = false;
        while let Ok((p, r)) = self.rx.try_recv() {
            let e = self.map.entry(p).or_insert(Entry { tex: None, ready_at: 0.0, used: self.tick, missing: false, pending: true });
            e.pending = false;
            match r {
                Some((px, w, h)) => { e.tex = Some(g.tex_create(w, h, true, &px)); e.ready_at = now; }
                None => e.missing = true,
            }
            changed = true;
        }
        self.trim(g, self.max_loaded);
        changed
    }

    /// Esquece "não existe" (capa nova chegou da rede).
    pub fn forget_missing(&mut self) { self.map.retain(|_, e| !e.missing); }

    /// Solta texturas além de `keep`, as usadas há mais tempo primeiro.
    pub fn trim(&mut self, g: &mut Gfx, keep: usize) {
        let loaded = self.map.values().filter(|e| e.tex.is_some()).count();
        if loaded <= keep { return; }
        let mut v: Vec<(u64, PathBuf)> = self.map.iter().filter(|(_, e)| e.tex.is_some()).map(|(p, e)| (e.used, p.clone())).collect();
        v.sort();
        for (_, p) in v.into_iter().take(loaded - keep) {
            if let Some(mut e) = self.map.remove(&p) { if let Some(t) = e.tex.as_mut() { g.tex_free(t); } }
        }
    }

    pub fn loaded(&self) -> usize { self.map.values().filter(|e| e.tex.is_some()).count() }
    pub fn pending(&self) -> bool { self.map.values().any(|e| e.pending) }
}
