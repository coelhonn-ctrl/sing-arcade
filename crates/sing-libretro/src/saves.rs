//! Saves da bateria (.srm) e estados. Mesmos nomes do RetroArch: saves antigos funcionam se copiados.
use crate::host::{Core, Frontend};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Saves {
    pub save_dir: PathBuf,
    pub state_dir: PathBuf,
    pub rom_base: String,
    crc: u32,
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; }
    }
    !c
}

impl Saves {
    pub fn new(save_dir: &Path, state_dir: &Path, rom: Option<&Path>) -> Saves {
        let rom_base = rom.and_then(|r| r.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "sem-jogo".into());
        Saves { save_dir: save_dir.into(), state_dir: state_dir.into(), rom_base, crc: 0 }
    }

    fn sram_path(&self) -> PathBuf { self.save_dir.join(format!("{}.srm", self.rom_base)) }

    /// -1 = automático (ao sair), 0 = .state, n = .stateN
    pub fn state_path(&self, slot: i32) -> PathBuf {
        let name = match slot {
            s if s < 0 => format!("{}.state.auto", self.rom_base),
            0 => format!("{}.state", self.rom_base),
            s => format!("{}.state{s}", self.rom_base),
        };
        self.state_dir.join(name)
    }

    pub fn sram_load(&mut self, core: &mut Core) {
        let Some(mem) = core.save_ram_mut() else { return };
        if let Ok(data) = std::fs::read(self.sram_path()) {
            let n = data.len().min(mem.len());
            mem[..n].copy_from_slice(&data[..n]);
            crate::log(&format!("save carregado: {}", self.sram_path().display()));
        }
        self.crc = crc32(mem);
    }

    /// Grava a bateria quando ela muda (checado a cada poucos segundos) e sempre ao sair.
    pub fn sram_save(&mut self, core: &Core, force: bool) {
        let Some(mem) = core.save_ram() else { return };
        let crc = crc32(mem);
        if !force && crc == self.crc { return; }
        // nunca grava por cima com o arquivo pela metade: um save de bateria cortado é jogo perdido
        if crate::gravar_atomico(&self.sram_path(), mem).is_ok() { self.crc = crc; }
    }

    pub fn state_save(&self, core: &mut Core, fe: &mut dyn Frontend, slot: i32) -> Option<PathBuf> {
        let data = core.serialize(fe)?;
        let p = self.state_path(slot);
        crate::gravar_atomico(&p, &data).ok()?;
        Some(p)
    }

    pub fn state_load(&self, core: &mut Core, fe: &mut dyn Frontend, slot: i32) -> bool {
        match std::fs::read(self.state_path(slot)) {
            Ok(d) => core.unserialize(fe, &d),
            Err(_) => false,
        }
    }
}
