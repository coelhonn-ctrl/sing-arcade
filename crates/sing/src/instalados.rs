//! Jogos que já estão no aparelho fora da pasta de ROMs:
//! - ROMs em pastas comuns (Downloads, Documentos, Emulation/roms do EmuDeck, cartão SD…);
//! - jogos instalados pelas lojas do PC (Steam, GOG, Epic);
//! - apps de jogo instalados no celular (a lista vem do Android, ver `plat::android`).
//!
//! Tudo aqui só lê arquivos de texto pequenos (manifestos das lojas) e lista pastas:
//! nada fica residente, roda na mesma thread da busca da biblioteca.
use std::path::{Path, PathBuf};

/// Jogo do próprio aparelho achado por uma loja ou pelo sistema.
#[derive(Clone, Debug, PartialEq)]
pub struct Achado {
    /// id do sistema em `SYSTEMS` (steam, gog, epic, android)
    pub sys: &'static str,
    /// id do jogo na loja (appid, AppName, pacote do Android)
    pub id: String,
    pub titulo: String,
    /// como abrir: link da loja (steam://…) ou caminho do executável
    pub abrir: String,
    /// capa que a loja já guardou no aparelho (Steam)
    pub capa: Option<PathBuf>,
}

/// Chave do jogo na biblioteca ("steam:570"). Não é caminho de arquivo: nunca existe no disco.
pub fn chave(sys: &str, id: &str) -> String { format!("{sys}:{id}") }

/// Pastas comuns onde as pessoas guardam ROMs, além da pasta escolhida.
/// Só as que existem; a busca entra nelas com as mesmas regras da pasta de ROMs
/// (subpastas com nome de console, arquivos soltos só com extensão de um console só).
pub fn pastas_comuns() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "android")]
    {
        let raiz = PathBuf::from("/storage/emulated/0");
        for n in ["ROMs", "roms", "Roms", "Download", "Documents", "Emulation/roms", "RetroArch/roms", "EmuDeck/roms", "Games", "Jogos"] { v.push(raiz.join(n)); }
        // cartões SD e pendrives: /storage/XXXX-XXXX
        if let Ok(rd) = std::fs::read_dir("/storage") {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n == "emulated" || n == "self" || n.starts_with('.') { continue; }
                v.push(e.path());
            }
        }
    }
    #[cfg(all(not(target_os = "android"), not(feature = "kms")))]
    {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
        if let Some(h) = &home {
            for n in ["Downloads", "Documents", "Documentos", "Desktop", "Área de Trabalho", "ROMs", "roms", "Games", "Jogos", "Emulation/roms", "RetroArch/roms"] { v.push(h.join(n)); }
        }
        #[cfg(windows)]
        for l in b'C'..=b'Z' {
            let d = PathBuf::from(format!("{}:\\", l as char));
            for n in ["ROMs", "roms", "Emulation\\roms", "RetroArch\\roms", "RetroArch-Win64\\roms"] {
                let p = d.join(n);
                if p.is_dir() { v.push(p); }
            }
        }
        #[cfg(not(windows))]
        if let Ok(rd) = std::fs::read_dir("/media").or_else(|_| std::fs::read_dir("/run/media")) {
            // pendrives e HDs externos montados: /media/<usuário>/<disco>/ROMs
            for u in rd.flatten() {
                if let Ok(discos) = std::fs::read_dir(u.path()) {
                    for d in discos.flatten() { for n in ["ROMs", "roms", "Emulation/roms"] { v.push(d.path().join(n)); } }
                }
            }
        }
    }
    v.retain(|p| p.is_dir());
    v
}

/// Jogos das lojas instaladas neste PC.
pub fn no_pc() -> Vec<Achado> {
    #[allow(unused_mut)]
    let mut v: Vec<Achado> = Vec::new();
    #[cfg(all(not(target_os = "android"), not(feature = "kms")))]
    {
        for raiz in steam_raizes() { v.extend(steam(&raiz)); }
        #[cfg(windows)]
        {
            let pd = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\ProgramData"));
            v.extend(epic(&pd.join("Epic\\EpicGamesLauncher\\Data\\Manifests")));
            v.extend(gog_windows());
        }
    }
    // a mesma pasta da Steam pode aparecer por dois caminhos (link simbólico no Linux)
    let mut vistos = std::collections::HashSet::new();
    v.retain(|a| vistos.insert(chave(a.sys, &a.id)));
    v
}

// ---------------- Steam ----------------

#[cfg(all(not(target_os = "android"), not(feature = "kms")))]
fn steam_raizes() -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(windows)]
    {
        if let Some(p) = reg_valor("HKCU\\Software\\Valve\\Steam", "SteamPath") { v.push(PathBuf::from(p.replace('/', "\\"))); }
        for k in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(p) = std::env::var_os(k) { v.push(PathBuf::from(p).join("Steam")); }
        }
    }
    #[cfg(not(windows))]
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        for n in [".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"] { v.push(h.join(n)); }
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for p in v {
        if !p.join("steamapps").is_dir() { continue; }
        let c = std::fs::canonicalize(&p).unwrap_or(p);
        if !out.contains(&c) { out.push(c); }
    }
    out
}

/// Todos os jogos instalados de uma instalação da Steam (todas as bibliotecas dela).
pub fn steam(raiz: &Path) -> Vec<Achado> {
    let mut libs = vec![raiz.to_path_buf()];
    if let Ok(t) = std::fs::read_to_string(raiz.join("steamapps").join("libraryfolders.vdf")) {
        for p in vdf_valores(&t, "path") {
            let p = PathBuf::from(p.replace("\\\\", "\\"));
            if !libs.contains(&p) { libs.push(p); }
        }
    }
    let mut v = Vec::new();
    for lib in libs {
        let Ok(rd) = std::fs::read_dir(lib.join("steamapps")) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if !n.starts_with("appmanifest_") || !n.ends_with(".acf") { continue; }
            let Ok(t) = std::fs::read_to_string(e.path()) else { continue };
            if let Some(mut a) = steam_acf(&t) {
                a.capa = steam_capa(raiz, &a.id);
                v.push(a);
            }
        }
    }
    v
}

/// Um appmanifest_*.acf. Só jogos instalados por inteiro, sem ferramentas (Proton, runtimes, redistribuíveis).
pub fn steam_acf(t: &str) -> Option<Achado> {
    let id = vdf_valores(t, "appid").into_iter().next()?;
    let nome = vdf_valores(t, "name").into_iter().next()?;
    let flags: u32 = vdf_valores(t, "StateFlags").into_iter().next().and_then(|s| s.parse().ok()).unwrap_or(0);
    if flags & 4 == 0 || id.parse::<u64>().is_err() { return None; }
    const FERRAMENTAS: [&str; 6] = ["Proton", "Steam Linux Runtime", "Steamworks Common", "SteamVR", "Steam Audio", "Spacewar"];
    if FERRAMENTAS.iter().any(|f| nome.starts_with(f)) || id == "228980" { return None; }
    Some(Achado { sys: "steam", abrir: format!("steam://rungameid/{id}"), id, titulo: nome, capa: None })
}

/// Capa vertical que a própria Steam já baixou (formato antigo e novo da pasta librarycache).
fn steam_capa(raiz: &Path, id: &str) -> Option<PathBuf> {
    let lc = raiz.join("appcache").join("librarycache");
    let antiga = lc.join(format!("{id}_library_600x900.jpg"));
    if antiga.is_file() { return Some(antiga); }
    let dir = lc.join(id);
    let nova = dir.join("library_600x900.jpg");
    if nova.is_file() { return Some(nova); }
    // Steam de 2024 em diante: às vezes dentro de uma subpasta com hash
    std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path().join("library_600x900.jpg")).find(|p| p.is_file())
}

/// Valores de uma chave em texto KeyValues da Valve ("chave"\t\t"valor"), em qualquer nível.
pub fn vdf_valores(t: &str, chave: &str) -> Vec<String> {
    let mut v = Vec::new();
    for l in t.lines() {
        let partes: Vec<&str> = l.split('"').collect();
        // linha `"chave"  "valor"` → ["", chave, "  ", valor, ""]
        if partes.len() >= 5 && partes[1].eq_ignore_ascii_case(chave) { v.push(partes[3].to_string()); }
    }
    v
}

// ---------------- Epic ----------------

/// Manifestos *.item do Epic Games Launcher (JSON, um por jogo instalado).
pub fn epic(dir: &Path) -> Vec<Achado> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "item"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok()).filter_map(|t| epic_item(&t)).collect()
}

pub fn epic_item(t: &str) -> Option<Achado> {
    let j: serde_json::Value = serde_json::from_str(t).ok()?;
    let s = |k: &str| j[k].as_str().unwrap_or("").to_string();
    let (app, ns, item, nome) = (s("AppName"), s("CatalogNamespace"), s("CatalogItemId"), s("DisplayName"));
    if app.is_empty() || nome.is_empty() || j["bIsIncompleteInstall"].as_bool() == Some(true) { return None; }
    // complementos (DLC) não abrem sozinhos
    if j["AppCategories"].as_array().is_some_and(|c| !c.iter().any(|x| x.as_str() == Some("games"))) { return None; }
    if !s("MainGameAppName").is_empty() && s("MainGameAppName") != app { return None; }
    let alvo = if ns.is_empty() || item.is_empty() { app.clone() } else { format!("{ns}%3A{item}%3A{app}") };
    Some(Achado { sys: "epic", abrir: format!("com.epicgames.launcher://apps/{alvo}?action=launch&silent=true"), id: app, titulo: nome, capa: None })
}

// ---------------- GOG ----------------

#[cfg(windows)]
fn gog_windows() -> Vec<Achado> {
    let Some(t) = reg_consulta(&["query", "HKLM\\SOFTWARE\\WOW6432Node\\GOG.com\\Games", "/s"]) else { return Vec::new() };
    gog_reg(&t)
}

/// Saída de `reg query HKLM\SOFTWARE\WOW6432Node\GOG.com\Games /s`: um bloco por jogo.
pub fn gog_reg(t: &str) -> Vec<Achado> {
    let mut v = Vec::new();
    let mut cur: Vec<(String, String)> = Vec::new();
    let mut fecha = |cur: &mut Vec<(String, String)>| {
        let get = |k: &str| cur.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|x| x.1.clone()).unwrap_or_default();
        let (id, nome, exe) = (get("gameID"), get("gameName"), get("exe"));
        // DLCs ficam com dependsOn preenchido; sem exe não há o que abrir
        if !id.is_empty() && !nome.is_empty() && !exe.is_empty() && get("dependsOn").is_empty() {
            v.push(Achado { sys: "gog", id, titulo: nome, abrir: exe, capa: None });
        }
        cur.clear();
    };
    for l in t.lines() {
        if l.starts_with("HKEY_") { fecha(&mut cur); continue; }
        let l = l.trim();
        let mut it = l.splitn(3, "    ");
        if let (Some(k), Some(tipo), Some(val)) = (it.next(), it.next(), it.next()) {
            if tipo.starts_with("REG_") { cur.push((k.to_string(), val.trim().to_string())); }
        }
    }
    fecha(&mut cur);
    v
}

#[cfg(windows)]
fn reg_consulta(args: &[&str]) -> Option<String> {
    use std::os::windows::process::CommandExt;
    const SEM_JANELA: u32 = 0x0800_0000;
    let o = std::process::Command::new("reg").args(args).creation_flags(SEM_JANELA).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

#[cfg(windows)]
fn reg_valor(chave: &str, nome: &str) -> Option<String> {
    let t = reg_consulta(&["query", chave, "/v", nome])?;
    t.lines().find_map(|l| { let l = l.trim(); l.strip_prefix(nome).map(|r| r.trim().split_once("    ").map(|x| x.1).unwrap_or("").trim().to_string()) }).filter(|s| !s.is_empty())
}

// ---------------- Android ----------------

/// Lista que o Android devolve (Ponte.jogosInstalados): "pacote\tnome" por linha.
pub fn apps_android(t: &str) -> Vec<Achado> {
    t.lines().filter_map(|l| {
        let (pkg, nome) = l.split_once('\t')?;
        let (pkg, nome) = (pkg.trim(), nome.trim());
        (!pkg.is_empty() && pkg.contains('.')).then(|| Achado { sys: "android", id: pkg.into(), titulo: if nome.is_empty() { pkg.into() } else { nome.into() }, abrir: pkg.into(), capa: None })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_manifesto() {
        let acf = "\"AppState\"\n{\n\t\"appid\"\t\t\"570\"\n\t\"Universe\"\t\t\"1\"\n\t\"name\"\t\t\"Dota 2\"\n\t\"StateFlags\"\t\t\"4\"\n}\n";
        let a = steam_acf(acf).unwrap();
        assert_eq!((a.id.as_str(), a.titulo.as_str(), a.abrir.as_str()), ("570", "Dota 2", "steam://rungameid/570"));
        // baixando (StateFlags sem o bit 4) e ferramentas não entram
        assert!(steam_acf(&acf.replace("\"4\"", "\"1026\"")).is_none());
        assert!(steam_acf(&acf.replace("Dota 2", "Proton 9.0")).is_none());
    }

    #[test]
    fn steam_bibliotecas() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t\t\"apps\"\n\t\t{\n\t\t\t\"570\"\t\t\"123\"\n\t\t}\n\t}\n}\n";
        assert_eq!(vdf_valores(vdf, "path"), vec!["C:\\\\Program Files (x86)\\\\Steam", "D:\\\\SteamLibrary"]);
    }

    #[test]
    fn steam_pasta_de_verdade() {
        let d = std::env::temp_dir().join(format!("sing-steam-{}", std::process::id()));
        let sa = d.join("steamapps");
        std::fs::create_dir_all(&sa).unwrap();
        std::fs::write(sa.join("appmanifest_10.acf"), "\"AppState\"\n{\n\"appid\" \"10\"\n\"name\" \"Counter-Strike\"\n\"StateFlags\" \"4\"\n}").unwrap();
        std::fs::write(sa.join("appmanifest_228980.acf"), "\"AppState\"\n{\n\"appid\" \"228980\"\n\"name\" \"Steamworks Common Redistributables\"\n\"StateFlags\" \"4\"\n}").unwrap();
        let lc = d.join("appcache/librarycache/10/abc");
        std::fs::create_dir_all(&lc).unwrap();
        std::fs::write(lc.join("library_600x900.jpg"), b"x").unwrap();
        let v = steam(&d);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].titulo, "Counter-Strike");
        assert_eq!(v[0].capa.as_deref(), Some(lc.join("library_600x900.jpg").as_path()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn epic_manifesto() {
        let j = r#"{"AppName":"Fortnite","DisplayName":"Fortnite","CatalogNamespace":"fn","CatalogItemId":"4fe7","bIsIncompleteInstall":false,"AppCategories":["public","games","applications"],"MainGameAppName":"Fortnite"}"#;
        let a = epic_item(j).unwrap();
        assert_eq!(a.abrir, "com.epicgames.launcher://apps/fn%3A4fe7%3AFortnite?action=launch&silent=true");
        assert!(epic_item(&j.replace("false", "true")).is_none());
        assert!(epic_item(&j.replace("\"games\",", "\"addons\",")).is_none());
    }

    #[test]
    fn gog_registro() {
        let t = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\GOG.com\\Games\\1207658924\r\n    gameID    REG_SZ    1207658924\r\n    gameName    REG_SZ    Unreal Gold\r\n    exe    REG_SZ    C:\\GOG Games\\Unreal Gold\\System\\Unreal.exe\r\n    dependsOn    REG_SZ    \r\n\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\GOG.com\\Games\\1\r\n    gameID    REG_SZ    1\r\n    gameName    REG_SZ    Um DLC\r\n    exe    REG_SZ    C:\\x.exe\r\n    dependsOn    REG_SZ    1207658924\r\n";
        let v = gog_reg(t);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].titulo.as_str(), v[0].abrir.as_str()), ("Unreal Gold", "C:\\GOG Games\\Unreal Gold\\System\\Unreal.exe"));
    }

    #[test]
    fn android_lista() {
        let v = apps_android("com.mojang.minecraftpe\tMinecraft\n\nsem_ponto\tX\ncom.a.b\t\n");
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].id.as_str(), v[0].titulo.as_str()), ("com.mojang.minecraftpe", "Minecraft"));
        assert_eq!(v[1].titulo, "com.a.b");
    }
}
