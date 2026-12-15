//! Conquistas dentro do jogo: avalia a cada quadro, guarda o desbloqueio na hora (funciona sem
//! internet) e tenta enviar em segundo plano. O que não subir fica na fila para a central mandar.
use crate::cheevos::{self, Account, Ach, Unlock};
use crate::medal;
use sing_gfx::{ease_out, Gfx};
use sing_libretro::Core;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

const SHOW: f64 = 5.0;

pub struct Conquistas {
    rt: Option<sing_cheevos::Runtime>,
    console: u32,
    hash: String,
    data: PathBuf,
    acc: Option<Account>,
    achs: HashMap<u32, Ach>,
    pending: Option<Receiver<Result<cheevos::GameDefs, String>>>,
    banners: VecDeque<Ach>,
    banner_t: f64,
    pub total: usize,
    pub done: usize,
}

impl Conquistas {
    /// Chamado logo depois do jogo carregar (o mapa de memória do núcleo já existe).
    pub fn start(data: PathBuf, sys: &str, rom: Option<&str>, core: &Core) -> Option<Conquistas> {
        let console = cheevos::ra_console(sys);
        if console == 0 { return None; }
        let hash = rom.and_then(|r| cheevos::cached_hash(&data, r)).or_else(|| {
            let (bytes, path) = core.content();
            match bytes { Some(b) => sing_cheevos::hash_buf(console, b), None => rom.and_then(|r| cheevos::hash_path(console, r)).or_else(|| sing_cheevos::hash_file(console, &path)) }
        })?;
        sing_libretro::log(&format!("conquistas: console {console}, hash {hash}"));
        let acc = cheevos::load_account(&data);
        let mut c = Conquistas { rt: None, console, hash: hash.clone(), data: data.clone(), acc: acc.clone(), achs: HashMap::new(), pending: None, banners: VecDeque::new(), banner_t: 0.0, total: 0, done: 0 };
        match cheevos::load_game(&data, &hash) {
            Some(g) => c.activate(core, g),
            None => {
                // nunca visto: se tiver conta e internet, busca agora sem travar o jogo
                let acc = acc?;
                let (tx, rx) = channel();
                std::thread::spawn(move || { let _ = tx.send(cheevos::fetch_and_save(&data, &acc, &hash)); });
                c.pending = Some(rx);
            }
        }
        Some(c)
    }

    fn activate(&mut self, core: &Core, g: cheevos::GameDefs) {
        if g.achs.is_empty() { return; }
        let have: HashSet<String> = cheevos::load_unlocks(&self.data).into_iter().filter(|u| u.key == self.hash).map(|u| u.id).collect();
        self.total = g.achs.len();
        self.done = g.achs.iter().filter(|a| have.contains(&a.id.to_string())).count();
        let (mem, size) = core.memory_fns();
        // o mapa e as funções de memória vêm do núcleo carregado, que vive mais que o avaliador
        let Some(mut rt) = (unsafe { sing_cheevos::Runtime::new(self.console, core.memory_map(), mem, size) }) else {
            sing_libretro::log("conquistas: o núcleo não mostra a memória do jogo");
            return;
        };
        let mut n = 0;
        for a in g.achs {
            if have.contains(&a.id.to_string()) { continue; }
            if rt.add(a.id, &a.memaddr) { n += 1; self.achs.insert(a.id, a); }
        }
        sing_libretro::log(&format!("conquistas: {} de {} ativas ({})", n, self.total, g.title));
        self.rt = Some(rt);
    }

    /// Uma vez por quadro, depois do núcleo rodar.
    pub fn frame(&mut self, core: &Core, now: f64) {
        if let Some(rx) = &self.pending {
            if let Ok(r) = rx.try_recv() {
                self.pending = None;
                match r { Ok(g) => self.activate(core, g), Err(e) => sing_libretro::log(&format!("conquistas: não deu para buscar ({e})")) }
            }
        }
        let Some(rt) = self.rt.as_mut() else { return };
        for id in rt.frame() {
            let Some(a) = self.achs.remove(&id) else { continue };
            let when = cheevos::now();
            cheevos::append_unlock(&self.data, &Unlock { key: self.hash.clone(), id: id.to_string(), when, synced: false });
            self.done += 1;
            if let Some(acc) = self.acc.clone() {
                let (data, hash) = (self.data.clone(), self.hash.clone());
                std::thread::spawn(move || {
                    if cheevos::award(&acc, id, &hash, 0).is_ok() {
                        cheevos::append_unlock(&data, &Unlock { key: hash, id: id.to_string(), when, synced: true });
                    }
                });
            }
            if self.banners.is_empty() { self.banner_t = now; }
            self.banners.push_back(a);
        }
    }

    /// Depois de reiniciar ou carregar estado.
    pub fn reset(&mut self) { if let Some(rt) = self.rt.as_mut() { rt.reset(); } }

    pub fn showing(&self) -> bool { !self.banners.is_empty() }

    /// Aviso de desbloqueio no topo da tela.
    pub fn draw(&mut self, g: &mut Gfx, cw: f32, ch: f32, top: f32, now: f64) {
        let Some(a) = self.banners.front().cloned() else { return };
        let t = now - self.banner_t;
        if t > SHOW {
            self.banners.pop_front();
            self.banner_t = now;
            return;
        }
        let k = (ease_out(t / 0.35).min(((SHOW - t) / 0.4).min(1.0))) as f32;
        let s = (ch / 720.0).clamp(0.7, 2.0);
        let y = top + 24.0 * s - (1.0 - k) * 14.0 * s;
        medal::banner(g, cw, y, s, cheevos::tier(a.points), 3, &a.title, &a.desc, a.points, k);
    }
}
