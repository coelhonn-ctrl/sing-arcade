//! Perfis: cada pessoa tem suas conquistas, saves, estados e conta do RetroAchievements.
//! A biblioteca (ROMs, capas, núcleos) é uma só para todos.
//!   perfis.txt         id, nome, cor, forma
//!   perfil-atual.txt   id do perfil em uso
//!   perfis/<id>/       dados do perfil (o perfil "principal" usa a própria pasta de dados,
//!                      para quem já usava a central não perder nada)
use std::path::{Path, PathBuf};

pub const MAIN: &str = "principal";
pub const COLORS: [u32; 6] = [0x8E7CFF, 0xFF3D5A, 0x3DDC97, 0xFFC83D, 0x66C0F4, 0xFF8A3D];
pub const MAX: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub struct Profile { pub id: String, pub name: String, pub color: u32, pub shape: u8 }

fn clean(s: &str) -> String { s.replace(['\t', '\n', '\r'], " ").trim().chars().take(20).collect() }

pub fn load(data: &Path) -> Vec<Profile> {
    let mut v = Vec::new();
    if let Ok(t) = std::fs::read_to_string(data.join("perfis.txt")) {
        for l in t.lines() {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 4 || f[0].is_empty() { continue; }
            v.push(Profile { id: f[0].into(), name: f[1].into(), color: u32::from_str_radix(f[2], 16).unwrap_or(COLORS[0]), shape: f[3].parse().unwrap_or(0) });
        }
    }
    if !v.iter().any(|p| p.id == MAIN) { v.insert(0, Profile { id: MAIN.into(), name: "Jogador".into(), color: COLORS[0], shape: 0 }); }
    v
}

pub fn save(data: &Path, v: &[Profile]) {
    let mut s = String::new();
    for p in v { s += &format!("{}\t{}\t{:06X}\t{}\n", p.id, clean(&p.name), p.color, p.shape); }
    let _ = sing_libretro::gravar_atomico(&data.join("perfis.txt"), s.as_bytes());
}

pub fn current(data: &Path, v: &[Profile]) -> usize {
    let id = std::fs::read_to_string(data.join("perfil-atual.txt")).unwrap_or_default();
    v.iter().position(|p| p.id == id.trim()).unwrap_or(0)
}

pub fn set_current(data: &Path, id: &str) { let _ = sing_libretro::gravar_atomico(&data.join("perfil-atual.txt"), id.as_bytes()); }

/// Pasta de dados do perfil (conquistas, conta, tempo jogado).
pub fn dir(data: &Path, id: &str) -> PathBuf {
    if id == MAIN { data.to_path_buf() } else { data.join("perfis").join(id) }
}

/// Pasta de saves/estados do perfil dentro da pasta do usuário.
pub fn user_sub(user: &Path, id: &str, name: &str) -> PathBuf {
    if id == MAIN { user.join(name) } else { user.join("perfis").join(id).join(name) }
}

pub fn create(data: &Path, v: &mut Vec<Profile>, name: &str) -> Option<usize> {
    let name = clean(name);
    if name.is_empty() || v.len() >= MAX { return None; }
    let n = v.len();
    let id = format!("p{}", crate::cheevos::now());
    v.push(Profile { id: id.clone(), name, color: COLORS[n % COLORS.len()], shape: (n % 4) as u8 });
    let _ = std::fs::create_dir_all(dir(data, &id));
    save(data, v);
    Some(v.len() - 1)
}

/// Tira o perfil da lista. Os arquivos dele ficam (saves nunca são apagados sem querer).
pub fn remove(data: &Path, v: &mut Vec<Profile>, i: usize) -> bool {
    if i >= v.len() || v[i].id == MAIN { return false; }
    v.remove(i);
    save(data, v);
    true
}

// ---------- tempo jogado por perfil ----------

#[derive(Clone, Debug, Default)]
pub struct Played { pub path: String, pub seconds: i64, pub sessions: i64, pub last: i64 }

pub fn played(pdata: &Path) -> Option<Vec<Played>> {
    let t = std::fs::read_to_string(pdata.join("jogado.tsv")).ok()?;
    Some(t.lines().filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        (f.len() >= 4).then(|| Played { path: f[0].into(), seconds: f[1].parse().unwrap_or(0), sessions: f[2].parse().unwrap_or(0), last: f[3].parse().unwrap_or(0) })
    }).collect())
}

/// Soma uma sessão de jogo ao perfil (resultado que o player devolve ao sair).
pub fn record(pdata: &Path, result_json: &str) {
    let Some(path) = crate::json_str(result_json, "path") else { return };
    let secs = crate::json_num(result_json, "seconds").unwrap_or(0.0) as i64;
    if path.is_empty() { return; }
    let mut v = played(pdata).unwrap_or_default();
    let now = crate::cheevos::now();
    match v.iter_mut().find(|p| p.path == path) {
        Some(p) => { p.seconds += secs; p.sessions += 1; p.last = now; }
        None => v.push(Played { path, seconds: secs, sessions: 1, last: now }),
    }
    let _ = std::fs::create_dir_all(pdata);
    let s: String = v.iter().map(|p| format!("{}\t{}\t{}\t{}\n", p.path, p.seconds, p.sessions, p.last)).collect();
    let _ = sing_libretro::gravar_atomico(&pdata.join("jogado.tsv"), s.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn perfis() {
        let d = std::env::temp_dir().join(format!("sing-perfis-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut v = load(&d);
        assert_eq!(v.len(), 1);
        let i = create(&d, &mut v, "Lia").unwrap();
        assert_eq!(load(&d)[i].name, "Lia");
        set_current(&d, &v[i].id);
        assert_eq!(current(&d, &load(&d)), i);
        let pd = dir(&d, &v[i].id);
        record(&pd, r#"{"path":"/r/a.nes","seconds":30.5}"#);
        record(&pd, r#"{"path":"/r/a.nes","seconds":10}"#);
        let p = played(&pd).unwrap();
        assert_eq!((p[0].seconds, p[0].sessions), (40, 2));
        assert!(!remove(&d, &mut v, 0));
        assert!(remove(&d, &mut v, i));
        let _ = std::fs::remove_dir_all(&d);
    }
}
