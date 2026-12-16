//! Ponte para o rcheevos (RetroAchievements): avalia as conquistas lendo a memória do núcleo
//! e calcula o "hash" do jogo que o site usa para reconhecê-lo. Um jogo por processo.
use std::ffi::{c_char, c_void, CString};

pub type MemFn = unsafe extern "C" fn(u32) -> *mut c_void;
pub type SizeFn = unsafe extern "C" fn(u32) -> usize;

extern "C" {
    fn sc_init(console: u32, mmap: *const c_void, m: Option<MemFn>, s: Option<SizeFn>) -> usize;
    fn sc_add(id: u32, memaddr: *const c_char) -> i32;
    fn sc_frame(out: *mut u32, max: i32) -> i32;
    fn sc_reset();
    fn sc_free();
    fn sc_hash_file(console: u32, path: *const c_char, out: *mut c_char) -> i32;
    fn sc_hash_buf(console: u32, buf: *const u8, len: usize, out: *mut c_char) -> i32;
    fn sc_md5(data: *const u8, len: usize, out: *mut c_char);
}

fn out_str(b: &[c_char; 33]) -> String { b.iter().take_while(|&&c| c != 0).map(|&c| c as u8 as char).collect() }

/// Hash do arquivo do jogo no formato do RetroAchievements (cada console tem sua regra).
pub fn hash_file(console: u32, path: &str) -> Option<String> {
    let p = CString::new(path).ok()?;
    let mut o = [0 as c_char; 33];
    (unsafe { sc_hash_file(console, p.as_ptr(), o.as_mut_ptr()) } != 0).then(|| out_str(&o))
}

/// Hash de um jogo já na memória (ROM tirada de dentro de um .zip).
pub fn hash_buf(console: u32, data: &[u8]) -> Option<String> {
    let mut o = [0 as c_char; 33];
    (unsafe { sc_hash_buf(console, data.as_ptr(), data.len(), o.as_mut_ptr()) } != 0).then(|| out_str(&o))
}

pub fn md5_hex(data: &[u8]) -> String {
    let mut o = [0 as c_char; 33];
    unsafe { sc_md5(data.as_ptr(), data.len(), o.as_mut_ptr()) };
    out_str(&o)
}

/// Avaliador das conquistas do jogo aberto.
pub struct Runtime { _p: () }

impl Runtime {
    /// `mmap` é o `retro_memory_map` que o núcleo informou (ou nulo). None se o núcleo não expõe memória.
    ///
    /// # Safety
    /// `mmap` precisa ser nulo ou apontar para um `retro_memory_map` válido enquanto o `Runtime` viver,
    /// e `mem`/`size` precisam devolver ponteiros/tamanhos coerentes da memória do núcleo.
    pub unsafe fn new(console: u32, mmap: *const c_void, mem: MemFn, size: SizeFn) -> Option<Runtime> {
        let total = unsafe { sc_init(console, mmap, Some(mem), Some(size)) };
        if total == 0 { unsafe { sc_free() }; return None; }
        Some(Runtime { _p: () })
    }
    pub fn add(&mut self, id: u32, memaddr: &str) -> bool {
        let Ok(m) = CString::new(memaddr) else { return false };
        unsafe { sc_add(id, m.as_ptr()) == 0 }
    }
    /// Roda uma vez por quadro; devolve as conquistas que acabaram de desbloquear.
    pub fn frame(&mut self) -> Vec<u32> {
        let mut o = [0u32; 64];
        let n = unsafe { sc_frame(o.as_mut_ptr(), 64) };
        o[..n.max(0) as usize].to_vec()
    }
    /// Depois de reiniciar o jogo ou carregar um estado: as conquistas voltam a esperar.
    pub fn reset(&mut self) { unsafe { sc_reset() } }
}

impl Drop for Runtime { fn drop(&mut self) { unsafe { sc_free() } } }

#[cfg(test)]
mod tests {
    #[test]
    fn md5() { assert_eq!(super::md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72"); }
    static mut RAM: [u8; 2048] = [0; 2048];
    unsafe extern "C" fn mem(id: u32) -> *mut std::ffi::c_void { if id == 2 { std::ptr::addr_of_mut!(RAM) as *mut _ } else { std::ptr::null_mut() } }
    unsafe extern "C" fn size(id: u32) -> usize { if id == 2 { 2048 } else { 0 } }
    #[test]
    fn avalia() {
        let mut rt = unsafe { super::Runtime::new(7, std::ptr::null(), mem, size) }.expect("memória");
        assert!(rt.add(42, "0xH0010=5"));
        for _ in 0..3 { assert!(rt.frame().is_empty()); }
        unsafe { RAM[0x10] = 5; }
        assert_eq!(rt.frame(), vec![42]);
        assert!(rt.frame().is_empty());
    }
    #[test]
    fn hash_nes() {
        // NES: hash ignora o cabeçalho iNES de 16 bytes
        let mut rom = vec![0u8; 16 + 16384 + 8192];
        rom[..4].copy_from_slice(b"NES\x1a"); rom[4] = 1; rom[5] = 1;
        let a = super::hash_buf(7, &rom).unwrap();
        assert_eq!(a, super::md5_hex(&rom[16..]));
    }
}
