//! Emuladores externos: os consoles que não têm núcleo libretro que preste (PS3, PS4, Switch,
//! Xbox, Xbox 360, PS Vita, Wii U) e alternativas mais fortes para PS2 e 3DS.
//!
//! A central baixa cada um da fonte oficial (Releases do GitHub ou do Forgejo do próprio projeto),
//! guarda numa pasta só dele e abre o jogo pela linha de comando (PC) ou por Intent (Android).
//! Nunca baixa nem inclui BIOS, firmware ou chaves: isso cada emulador pede na primeira vez.
//! No Sing OS (R36S) nada disto existe: o aparelho não aguenta esses consoles.
//!
//! No `SystemDef` um emulador externo é um núcleo com id `ext:<id>`.
use std::path::{Path, PathBuf};

/// De onde vem o emulador. Os dois servidores respondem a lista de Releases no mesmo formato
/// (`[{tag_name, prerelease, assets:[{name, browser_download_url, size, digest?}]}]`).
#[derive(Clone, Copy)]
pub enum Fonte {
    GitHub(&'static str),
    /// Forgejo/Gitea do próprio projeto: (servidor, dono/repositório). Ex.: Eden saiu do GitHub em 2026.
    Forgejo(&'static str, &'static str),
}

/// Qual arquivo do Release serve para esta plataforma.
#[derive(Clone, Copy)]
pub struct Pacote {
    pub fonte: Fonte,
    /// Pedaços que o nome do arquivo precisa ter (minúsculo).
    pub quer: &'static [&'static str],
    /// Desempate: o primeiro pedaço que aparecer ganha.
    pub prefere: &'static [&'static str],
    /// Pedaços que descartam o arquivo.
    pub evita: &'static [&'static str],
    /// Aceita pré-lançamento (projetos que só publicam versões contínuas).
    pub previa: bool,
}

/// Como o jogo chega ao app Android do emulador.
#[derive(Clone, Copy, PartialEq)]
pub enum Entrega {
    /// Intent com o arquivo como dado (content:// da Sing Arcade, só leitura).
    Dado,
    /// Extra com o caminho do arquivo ou pasta.
    ExtraCaminho(&'static str),
    /// Extra com o content:// do arquivo (texto).
    ExtraUri(&'static str),
    /// Extra com o conteúdo do arquivo (.ps4/.psvita guardam o código do jogo).
    ExtraConteudo(&'static str),
    /// Extra lista ["-r", código] (Vita3K).
    ListaConteudo(&'static str),
    /// O emulador não aceita jogo de fora: só abre o app.
    SoAbrir,
}

#[derive(Clone, Copy)]
pub struct AppAndroid {
    /// Pacotes conhecidos (o primeiro instalado é usado). O do APK baixado também vale.
    pub pacotes: &'static [&'static str],
    /// Atividade completa. Vazia = a de abertura do app.
    pub atividade: &'static str,
    /// Ação da Intent. Vazia = android.intent.action.VIEW.
    pub acao: &'static str,
    pub entrega: Entrega,
    /// Para pasta de jogo (PS3 em pasta): outro jeito de entregar. None = igual a `entrega`.
    pub entrega_pasta: Option<Entrega>,
}

pub struct Externo {
    pub id: &'static str,
    pub nome: &'static str,
    /// Página oficial (abre quando não há download automático).
    pub site: &'static str,
    /// Situação do projeto, mostrada nas Configurações.
    pub situacao: &'static str,
    pub windows: Option<Pacote>,
    pub linux: Option<Pacote>,
    pub android: Option<Pacote>,
    /// Executáveis sem extensão (".exe" no Windows; no Linux também vale um .AppImage com o nome).
    pub exes: &'static [&'static str],
    /// Argumentos no PC: {rom} = arquivo/pasta do jogo.
    pub args: &'static [&'static str],
    /// Argumentos no PC para jogo por código (.ps4/.psvita): {codigo} = conteúdo do arquivo.
    pub args_codigo: &'static [&'static str],
    pub app: Option<AppAndroid>,
}

const fn gh(repo: &'static str, quer: &'static [&'static str], prefere: &'static [&'static str], evita: &'static [&'static str]) -> Option<Pacote> {
    Some(Pacote { fonte: Fonte::GitHub(repo), quer, prefere, evita, previa: false })
}
const fn gh_previa(repo: &'static str, quer: &'static [&'static str], prefere: &'static [&'static str], evita: &'static [&'static str]) -> Option<Pacote> {
    Some(Pacote { fonte: Fonte::GitHub(repo), quer, prefere, evita, previa: true })
}

/// Arquivos que nunca são o emulador (símbolos de depuração, código-fonte, outras arquiteturas).
const LIXO: &[&str] = &["symbols", "debug", "pdb", "source", "src.", ".sha", ".sig", ".asc", ".txt", ".json", ".dmg", "macos", "-mac", "darwin", ".msi"];
const NAO_X64: &[&str] = &["arm64", "aarch64", "armhf", "armv7", "-arm."];

pub static EXTERNOS: &[Externo] = &[
    // ---------------- PS2 ----------------
    Externo {
        id: "pcsx2", nome: "PCSX2", site: "https://pcsx2.net/downloads", situacao: "ativo (o melhor no PC)",
        windows: gh("PCSX2/pcsx2", &["windows", "x64"], &["qt"], &[]),
        linux: gh("PCSX2/pcsx2", &[".appimage"], &[], &[]),
        android: None,
        exes: &["pcsx2-qt", "pcsx2-qtx64-avx2", "pcsx2-qtx64", "pcsx2"],
        args: &["-batch", "-fullscreen", "--", "{rom}"], args_codigo: &[],
        app: None,
    },
    Externo {
        id: "armsx2", nome: "ARMSX2", site: "https://github.com/ARMSX2/ARMSX2/releases", situacao: "ativo (PCSX2 nativo no Android)",
        windows: None, linux: None,
        android: gh("ARMSX2/ARMSX2", &[".apk"], &["release"], &["debug"]),
        exes: &[], args: &[], args_codigo: &[],
        app: Some(AppAndroid { pacotes: &["com.armsx2", "come.nanodata.armsx2", "com.armsx2.nightly"], atividade: "com.armsx2.MainActivity", acao: "", entrega: Entrega::Dado, entrega_pasta: None }),
    },
    Externo {
        id: "nethersx2", nome: "NetherSX2 / AetherSX2", site: "https://github.com/Trixarian/NetherSX2-patch", situacao: "parado; use se já tiver instalado",
        windows: None, linux: None, android: None,
        exes: &[], args: &[], args_codigo: &[],
        app: Some(AppAndroid { pacotes: &["xyz.aethersx2.android"], atividade: "xyz.aethersx2.android.EmulationActivity", acao: "android.intent.action.MAIN", entrega: Entrega::ExtraUri("bootPath"), entrega_pasta: None }),
    },
    // ---------------- PS3 ----------------
    Externo {
        id: "rpcs3", nome: "RPCS3", site: "https://rpcs3.net/download", situacao: "ativo",
        windows: gh("RPCS3/rpcs3-binaries-win", &["win64"], &["msvc"], &[]),
        linux: gh("RPCS3/rpcs3-binaries-linux", &[".appimage"], &[], &[]),
        android: None,
        exes: &["rpcs3"], args: &["--no-gui", "{rom}"], args_codigo: &[],
        app: None,
    },
    Externo {
        id: "armsx3", nome: "ARMSX3", site: "https://github.com/ARMSX2/ARMSX3", situacao: "experimental (RPCS3 no Android, desde ago/2026)",
        windows: None, linux: None,
        android: gh_previa("ARMSX2/ARMSX3", &[".apk"], &["release"], &["debug"]),
        exes: &[], args: &[], args_codigo: &[],
        app: Some(AppAndroid { pacotes: &["com.armsx3"], atividade: "com.armsx2.Main", acao: "", entrega: Entrega::ExtraCaminho("path"), entrega_pasta: None }),
    },
    Externo {
        id: "aps3e", nome: "aPS3e", site: "https://github.com/aenu1/aps3e", situacao: "experimental",
        windows: None, linux: None,
        android: gh("aenu1/aps3e", &[".apk"], &[], &["debug"]),
        exes: &[], args: &[], args_codigo: &[],
        app: Some(AppAndroid { pacotes: &["aenu.aps3e", "aenu.aps3e.premium"], atividade: "aenu.aps3e.EmulatorActivity", acao: "aenu.intent.action.APS3E",
            entrega: Entrega::ExtraUri("iso_uri"), entrega_pasta: Some(Entrega::ExtraCaminho("game_dir")) }),
    },
    // ---------------- PS4 ----------------
    Externo {
        id: "shadps4", nome: "shadPS4", site: "https://shadps4.net/", situacao: "ativo",
        windows: gh("shadps4-emu/shadPS4", &["win64", ".zip"], &["sdl", "qt"], &[]),
        linux: gh("shadps4-emu/shadPS4", &["linux"], &["sdl", "qt"], &[]),
        android: None,
        exes: &["shadps4", "shadPS4"], args: &["{rom}"], args_codigo: &["-g", "{codigo}"],
        app: None,
    },
    Externo {
        id: "bachatas4", nome: "Bachata S4", site: "https://github.com/JICA98/Bachata-S4", situacao: "experimental (shadPS4 no Android)",
        windows: None, linux: None,
        android: gh("JICA98/Bachata-S4", &[".apk"], &["github", "release"], &["debug"]),
        exes: &[], args: &[], args_codigo: &[],
        app: Some(AppAndroid { pacotes: &["com.bachatas4.android.github", "com.bachatas4.android"], atividade: "com.bachatas4.android.DirectLaunchActivity", acao: "",
            entrega: Entrega::ExtraConteudo("game_id"), entrega_pasta: Some(Entrega::SoAbrir) }),
    },
    // ---------------- Switch ----------------
    Externo {
        id: "eden", nome: "Eden", site: "https://eden-emu.dev/", situacao: "ativo (o mais atualizado)",
        windows: Some(Pacote { fonte: Fonte::Forgejo("git.eden-emu.dev", "eden-emu/eden"), quer: &["windows", "amd64", ".zip"], prefere: &["pgo", "msvc"], evita: &[], previa: false }),
        linux: Some(Pacote { fonte: Fonte::Forgejo("git.eden-emu.dev", "eden-emu/eden"), quer: &["linux", "amd64", ".appimage"], prefere: &["pgo"], evita: &[], previa: false }),
        android: Some(Pacote { fonte: Fonte::Forgejo("git.eden-emu.dev", "eden-emu/eden"), quer: &["android", ".apk"], prefere: &["standard"], evita: &["chromeos", "legacy"], previa: false }),
        exes: &["eden"], args: &["-f", "-g", "{rom}"], args_codigo: &[],
        app: Some(AppAndroid { pacotes: &["dev.eden.eden_emulator", "dev.legacy.eden_emulator"], atividade: "org.yuzu.yuzu_emu.activities.EmulationActivity",
            acao: "android.nfc.action.TECH_DISCOVERED", entrega: Entrega::Dado, entrega_pasta: None }),
    },
    Externo {
        id: "citron", nome: "Citron Neo", site: "https://citron-neo.github.io/", situacao: "ativo (versões contínuas)",
        windows: gh_previa("citron-neo/CI", &["windows"], &["x64", "amd64"], &[]),
        linux: gh_previa("citron-neo/CI", &[".appimage"], &["x86_64", "amd64"], &[]),
        android: gh_previa("citron-neo/CI", &[".apk"], &[], &[]),
        exes: &["citron"], args: &["-f", "-g", "{rom}"], args_codigo: &[],
        app: Some(AppAndroid { pacotes: &["org.citron.citron_emu", "org.citron.emu"], atividade: "", acao: "", entrega: Entrega::Dado, entrega_pasta: None }),
    },
    Externo {
        id: "ryubing", nome: "Ryubing (Ryujinx)", site: "https://ryujinx.app/", situacao: "ativo (continuação do Ryujinx)",
        windows: Some(Pacote { fonte: Fonte::Forgejo("git.ryujinx.app", "projects/Ryubing"), quer: &["win", "x64", ".zip"], prefere: &[], evita: &[], previa: false }),
        linux: Some(Pacote { fonte: Fonte::Forgejo("git.ryujinx.app", "projects/Ryubing"), quer: &["x64", ".appimage"], prefere: &[], evita: &[], previa: false }),
        android: None,
        exes: &["Ryujinx", "Ryujinx.Ava"], args: &["{rom}"], args_codigo: &[],
        app: None,
    },
    Externo {
        id: "yuzu", nome: "yuzu / Sudachi / Suyu / Torzu", site: "https://github.com/suyu-emu", situacao: "descontinuados; use o que já tiver instalado",
        windows: None, linux: None, android: None,
        exes: &["yuzu", "sudachi", "suyu", "torzu"], args: &["-f", "-g", "{rom}"], args_codigo: &[],
        app: Some(AppAndroid { pacotes: &["org.yuzu.yuzu_emu", "org.sudachi.sudachi_emu", "dev.suyu.suyu_emu", "org.torzu.torzu_emu"], atividade: "", acao: "", entrega: Entrega::Dado, entrega_pasta: None }),
    },
    // ---------------- Xbox / Xbox 360 ----------------
    Externo {
        id: "xemu", nome: "xemu", site: "https://xemu.app/", situacao: "ativo",
        windows: gh("xemu-project/xemu", &["win", ".zip"], &["release", "x86_64"], &["dbg", "pdb"]),
        linux: gh("xemu-project/xemu", &[".appimage"], &["x86_64"], &["dbg"]),
        android: None,
        exes: &["xemu"], args: &["-full-screen", "-dvd_path", "{rom}"], args_codigo: &[],
        app: None,
    },
    Externo {
        id: "hakux", nome: "hakuX", site: "https://github.com/rfandango/hakuX", situacao: "experimental",
        windows: None, linux: None,
        android: gh("rfandango/hakuX", &[".apk"], &[], &["debug"]),
        exes: &[], args: &[], args_codigo: &[],
        app: Some(AppAndroid { pacotes: &["com.rfandango.haku_x"], atividade: "com.rfandango.haku_x.LauncherActivity", acao: "", entrega: Entrega::Dado, entrega_pasta: None }),
    },
    Externo {
        id: "xenia", nome: "Xenia Canary", site: "https://xenia.jp/", situacao: "ativo (só Windows)",
        windows: gh_previa("xenia-canary/xenia-canary-releases", &[".zip"], &["windows"], &["linux"]),
        linux: None, android: None,
        exes: &["xenia_canary", "xenia"], args: &["--fullscreen=true", "{rom}"], args_codigo: &[],
        app: None,
    },
    Externo {
        id: "xendroid", nome: "XenDroid", site: "https://github.com/rfandango/XenDroid", situacao: "experimental (desde jul/2026)",
        windows: None, linux: None,
        android: gh("rfandango/XenDroid", &[".apk"], &[], &["debug"]),
        exes: &[], args: &[], args_codigo: &[],
        app: Some(AppAndroid { pacotes: &["xendroid.compose"], atividade: "xendroid.compose.EmulatorHostActivity", acao: "", entrega: Entrega::Dado, entrega_pasta: None }),
    },
    // ---------------- PS Vita / Wii U / 3DS ----------------
    Externo {
        id: "vita3k", nome: "Vita3K", site: "https://vita3k.org/", situacao: "ativo",
        windows: gh_previa("Vita3K/Vita3K", &["windows"], &[], &[]),
        linux: gh_previa("Vita3K/Vita3K", &[".appimage"], &["x86_64"], &[]),
        android: gh_previa("Vita3K/Vita3K", &[".apk"], &[], &[]),
        exes: &["Vita3K"], args: &[], args_codigo: &["-F", "-r", "{codigo}"],
        app: Some(AppAndroid { pacotes: &["org.vita3k.emulator"], atividade: "org.vita3k.emulator.Emulator", acao: "", entrega: Entrega::ListaConteudo("AppStartParameters"), entrega_pasta: None }),
    },
    Externo {
        id: "cemu", nome: "Cemu", site: "https://cemu.info/", situacao: "ativo",
        windows: gh_previa("cemu-project/Cemu", &["windows", ".zip"], &["x64"], &[]),
        linux: gh_previa("cemu-project/Cemu", &[".appimage"], &["x86_64"], &[]),
        android: gh_previa("cemu-project/Cemu", &[".apk"], &[], &[]),
        exes: &["Cemu"], args: &["-f", "-g", "{rom}"], args_codigo: &[],
        app: Some(AppAndroid { pacotes: &["info.cemu.cemu", "info.cemu.Cemu"], atividade: "info.cemu.cemu.emulation.EmulationActivity", acao: "", entrega: Entrega::Dado, entrega_pasta: None }),
    },
    Externo {
        id: "azahar", nome: "Azahar", site: "https://azahar-emu.org/", situacao: "ativo (sucessor do Citra)",
        windows: gh("azahar-emu/azahar", &["windows", ".zip"], &["msvc"], &["installer"]),
        linux: gh("azahar-emu/azahar", &[".appimage"], &["x86_64"], &[]),
        android: gh("azahar-emu/azahar", &[".apk"], &["vanilla"], &[]),
        exes: &["azahar"], args: &["{rom}"], args_codigo: &[],
        app: Some(AppAndroid { pacotes: &["org.azahar_emu.azahar", "io.github.lime3ds.android"], atividade: "org.citra.citra_emu.activities.EmulationActivity", acao: "", entrega: Entrega::Dado, entrega_pasta: None }),
    },
];

/// `ext:rpcs3` -> o emulador. Qualquer outro id (núcleo libretro) -> None.
pub fn por_id(core_id: &str) -> Option<&'static Externo> {
    let id = core_id.strip_prefix("ext:")?;
    EXTERNOS.iter().find(|e| e.id == id)
}

pub fn e_externo(core_id: &str) -> bool { core_id.starts_with("ext:") }

impl Externo {
    /// Pacote de download desta plataforma.
    pub fn pacote(&self) -> Option<&Pacote> {
        if cfg!(feature = "kms") { None }
        else if cfg!(target_os = "android") { self.android.as_ref() }
        else if cfg!(windows) { self.windows.as_ref() }
        else { self.linux.as_ref() }
    }

    /// Existe nesta plataforma (baixa sozinho ou dá para usar um já instalado).
    pub fn disponivel(&self) -> bool {
        if cfg!(feature = "kms") { return false; }
        if cfg!(target_os = "android") { self.app.is_some() } else { !self.exes.is_empty() }
    }
}

// ------------------------------------------------------------------ escolher o arquivo do Release

pub struct Arquivo { pub nome: String, pub url: String, pub tam: u64, pub sha256: Option<String> }

/// Endereço da API: o Release oficial mais novo ou, para quem só publica versões contínuas, a
/// lista dos mais recentes (os mais novos primeiro).
pub fn url_releases(p: &Pacote) -> String {
    let fim = if p.previa { "releases?per_page=15&limit=15" } else { "releases/latest" };
    match p.fonte {
        Fonte::GitHub(r) => format!("https://api.github.com/repos/{r}/{fim}"),
        Fonte::Forgejo(h, r) => format!("https://{h}/api/v1/repos/{r}/{fim}"),
    }
}

/// Nota de um arquivo para o pacote: None = não serve. Maior = melhor.
fn nota(p: &Pacote, nome: &str) -> Option<usize> {
    let n = nome.to_ascii_lowercase();
    if !p.quer.iter().all(|q| n.contains(q)) { return None; }
    if p.evita.iter().any(|q| n.contains(q)) || LIXO.iter().any(|q| n.contains(q)) { return None; }
    let android = cfg!(target_os = "android");
    if android {
        if !n.ends_with(".apk") || n.contains("x86") || n.contains("armeabi") { return None; }
    } else {
        if NAO_X64.iter().any(|q| n.contains(q)) || n.ends_with(".apk") { return None; }
        let ok = if cfg!(windows) { n.ends_with(".zip") || n.ends_with(".7z") } else { n.ends_with(".appimage") || n.ends_with(".zip") };
        if !ok { return None; }
        if cfg!(windows) && (n.contains("linux") || n.contains("ubuntu")) { return None; }
        if !cfg!(windows) && n.contains("windows") { return None; }
    }
    // preferido mais cedo na lista vale mais; AppImage direto ganha de zip
    let pref = p.prefere.iter().position(|q| n.contains(q)).map(|i| 100 - i).unwrap_or(0);
    Some(pref * 2 + usize::from(n.ends_with(".appimage")))
}

/// Escolhe o arquivo certo na lista de Releases (JSON do GitHub ou do Forgejo).
pub fn escolher(p: &Pacote, js: &serde_json::Value) -> Option<Arquivo> {
    // releases/latest devolve um objeto só
    let um = [js.clone()];
    let lista = match js.as_array() { Some(v) => v.as_slice(), None => &um[..] };
    for rel in lista {
        if rel["draft"].as_bool() == Some(true) { continue; }
        if rel["prerelease"].as_bool() == Some(true) && !p.previa { continue; }
        let mut melhor: Option<(usize, &serde_json::Value)> = None;
        for a in rel["assets"].as_array().into_iter().flatten() {
            let Some(nm) = a["name"].as_str() else { continue };
            let Some(n) = nota(p, nm) else { continue };
            if melhor.is_none_or(|(m, _)| n > m) { melhor = Some((n, a)); }
        }
        if let Some((_, a)) = melhor {
            return Some(Arquivo {
                nome: a["name"].as_str()?.to_string(),
                url: a["browser_download_url"].as_str()?.to_string(),
                tam: a["size"].as_u64().unwrap_or(0),
                sha256: a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(String::from),
            });
        }
    }
    None
}

// ------------------------------------------------------------------ instalar (PC: pasta própria; Android: APK)

/// Pasta onde a central guarda os emuladores que baixou.
pub fn pasta(data: &Path, e: &Externo) -> PathBuf { data.join("emuladores").join(e.id) }

/// Pastas que a pessoa apontou (emulador que já estava instalado): `id<TAB>pasta` por linha.
fn arquivo_pastas(data: &Path) -> PathBuf { data.join("emuladores").join("pastas.txt") }

pub fn pasta_apontada(data: &Path, e: &Externo) -> Option<PathBuf> {
    let t = std::fs::read_to_string(arquivo_pastas(data)).ok()?;
    t.lines().filter_map(|l| l.split_once('\t')).find(|(k, _)| *k == e.id).map(|(_, v)| PathBuf::from(v))
}

pub fn apontar_pasta(data: &Path, e: &Externo, dir: &str) {
    let arq = arquivo_pastas(data);
    let mut linhas: Vec<String> = std::fs::read_to_string(&arq).unwrap_or_default().lines()
        .filter(|l| l.split_once('\t').is_some_and(|(k, _)| k != e.id)).map(String::from).collect();
    linhas.push(format!("{}\t{dir}", e.id));
    if let Some(p) = arq.parent() { let _ = std::fs::create_dir_all(p); }
    let _ = sing_libretro::gravar_atomico(&arq, (linhas.join("\n") + "\n").as_bytes());
}

/// O executável do emulador (pasta apontada primeiro, depois a baixada).
pub fn executavel(data: &Path, e: &Externo) -> Option<PathBuf> {
    if !e.disponivel() || cfg!(target_os = "android") { return None; }
    let mut onde = Vec::new();
    if let Some(p) = pasta_apontada(data, e) { onde.push(p); }
    onde.push(pasta(data, e));
    onde.iter().find_map(|d| procurar_exe(d, e.exes, 0))
}

fn procurar_exe(dir: &Path, exes: &[&str], fundo: u32) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    let mut sub = Vec::new();
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() { sub.push(p); continue; }
        let nome = ent.file_name().to_string_lossy().to_ascii_lowercase();
        for x in exes {
            let x = x.to_ascii_lowercase();
            let bate = if cfg!(windows) { nome == format!("{x}.exe") }
                else { nome == x || (nome.ends_with(".appimage") && nome.starts_with(&x)) };
            if bate { return Some(p); }
        }
    }
    if fundo >= 3 { return None; }
    sub.sort();
    sub.iter().find_map(|d| procurar_exe(d, exes, fundo + 1))
}

/// APK baixado (Android): fica em files/emuladores/ até o instalador do sistema terminar.
pub fn apk(data: &Path, e: &Externo) -> PathBuf { data.join("emuladores").join(format!("{}.apk", e.id)) }

/// Põe o arquivo baixado no lugar. PC: extrai .zip/.7z ou marca o AppImage como executável.
/// Android: só confere que é um APK (quem instala é o sistema, com a confirmação da pessoa).
pub fn preparar(data: &Path, e: &Externo, baixado: &Path, nome: &str) -> Result<PathBuf, String> {
    if cfg!(target_os = "android") {
        let dest = apk(data, e);
        std::fs::rename(baixado, &dest).map_err(|_| "não deu para guardar o APK".to_string())?;
        return Ok(dest);
    }
    let dir = pasta(data, e);
    let nova = dir.with_extension("novo");
    let _ = std::fs::remove_dir_all(&nova);
    std::fs::create_dir_all(&nova).map_err(|_| "sem permissão para criar a pasta do emulador".to_string())?;
    let n = nome.to_ascii_lowercase();
    if n.ends_with(".appimage") {
        let dest = nova.join(nome);
        std::fs::rename(baixado, &dest).map_err(|_| "não deu para guardar o AppImage".to_string())?;
        marcar_executavel(&dest);
    } else if n.ends_with(".zip") {
        extrair_zip(baixado, &nova)?;
    } else if n.ends_with(".7z") {
        extrair_7z(baixado, &nova)?;
    } else {
        return Err("formato de arquivo desconhecido".into());
    }
    let _ = std::fs::remove_file(baixado);
    // zip com AppImage dentro (shadPS4 no Linux)
    if !cfg!(windows) { marcar_appimages(&nova, 0); }
    if procurar_exe(&nova, e.exes, 0).is_none() {
        let _ = std::fs::remove_dir_all(&nova);
        return Err(format!("o pacote baixado não tem o {}", e.nome));
    }
    // troca a versão antiga pela nova só no fim (configurações do emulador ficam na pasta dele no
    // modo portátil: guarda a pasta user/ e portable.txt se existirem)
    if dir.is_dir() {
        for guardar in ["user", "portable.txt", "config", "dev_hdd0", "dev_flash"] {
            let (de, para) = (dir.join(guardar), nova.join(guardar));
            if de.exists() && !para.exists() { let _ = std::fs::rename(&de, &para); }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::rename(&nova, &dir).map_err(|_| "não deu para pôr o emulador no lugar".to_string())?;
    Ok(dir)
}

fn extrair_zip(zip: &Path, dest: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip).map_err(|_| "download sumiu".to_string())?;
    let mut za = zip::ZipArchive::new(f).map_err(|_| "arquivo .zip com defeito".to_string())?;
    for i in 0..za.len() {
        let mut ent = za.by_index(i).map_err(|_| "arquivo .zip com defeito".to_string())?;
        // nome fora da pasta (../) é ignorado
        let Some(rel) = ent.enclosed_name() else { continue };
        let out = dest.join(rel);
        if ent.is_dir() { let _ = std::fs::create_dir_all(&out); continue; }
        if let Some(p) = out.parent() { let _ = std::fs::create_dir_all(p); }
        let mut w = std::fs::File::create(&out).map_err(|_| "sem espaço para extrair o emulador".to_string())?;
        std::io::copy(&mut ent, &mut w).map_err(|_| "sem espaço para extrair o emulador".to_string())?;
        #[cfg(unix)]
        if let Some(m) = ent.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(m & 0o777));
        }
    }
    Ok(())
}

#[cfg(all(feature = "desktop", not(target_os = "android")))]
fn extrair_7z(arq: &Path, dest: &Path) -> Result<(), String> {
    sevenz_rust2::decompress_file(arq, dest).map_err(|_| "arquivo .7z com defeito".to_string())
}
#[cfg(not(all(feature = "desktop", not(target_os = "android"))))]
fn extrair_7z(_arq: &Path, _dest: &Path) -> Result<(), String> { Err("arquivo .7z não é aceito aqui".into()) }

fn marcar_executavel(_p: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(_p, std::fs::Permissions::from_mode(0o755));
    }
}

fn marcar_appimages(dir: &Path, fundo: u32) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() && fundo < 3 { marcar_appimages(&p, fundo + 1); }
        else if p.to_string_lossy().to_ascii_lowercase().ends_with(".appimage") { marcar_executavel(&p); }
    }
}

// ------------------------------------------------------------------ abrir o jogo

/// Jogo por código (.ps4, .psvita): o arquivo só guarda o código do jogo instalado no emulador.
pub fn codigo_do_arquivo(rom: &str) -> Option<String> {
    let ext = Path::new(rom).extension()?.to_string_lossy().to_ascii_lowercase();
    if !matches!(ext.as_str(), "ps4" | "psvita") || Path::new(rom).is_dir() { return None; }
    let t = std::fs::read_to_string(rom).ok()?;
    let c = t.trim();
    // o arquivo vazio vale pelo nome (CUSA00001.ps4)
    let c = if c.is_empty() { Path::new(rom).file_stem()?.to_str()?.trim() } else { c };
    (!c.is_empty() && c.len() < 64 && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')).then(|| c.to_string())
}

/// O arquivo que o emulador abre: jogo do PS4 em pasta abre pelo eboot.bin.
pub fn alvo(rom: &str) -> String {
    let p = Path::new(rom);
    if p.is_dir() {
        for n in ["eboot.bin", "EBOOT.BIN"] { if p.join(n).is_file() && p.join("sce_sys").is_dir() { return p.join(n).to_string_lossy().into_owned(); } }
    }
    rom.to_string()
}

/// Linha de comando no PC: [executável, argumentos...].
pub fn linha_de_comando(exe: &Path, e: &Externo, rom: &str) -> Vec<String> {
    let codigo = codigo_do_arquivo(rom);
    let modelo = if codigo.is_some() && !e.args_codigo.is_empty() { e.args_codigo } else if e.args.is_empty() { &["{rom}"][..] } else { e.args };
    let alvo = alvo(rom);
    let mut v = vec![exe.to_string_lossy().into_owned()];
    for a in modelo {
        v.push(a.replace("{rom}", &alvo).replace("{codigo}", codigo.as_deref().unwrap_or("")));
    }
    v
}

/// Pedido para o Android abrir o emulador (vai para Ponte.abrirEmulador).
pub struct PedidoAndroid {
    pub pacote: String,
    pub atividade: String,
    pub acao: String,
    /// caminho do arquivo para virar content:// (vazio = sem dado)
    pub dado: String,
    /// "s<TAB>nome<TAB>valor" (texto), "u<TAB>nome<TAB>caminho" (vira content://), "a<TAB>nome<TAB>v1\x1fv2" (lista)
    pub extras: Vec<String>,
}

pub fn pedido_android(e: &Externo, pacote: &str, rom: &str) -> Option<PedidoAndroid> {
    let app = e.app.as_ref()?;
    let pasta = Path::new(rom).is_dir();
    let entrega = if pasta { app.entrega_pasta.unwrap_or(app.entrega) } else { app.entrega };
    let alvo = alvo(rom);
    let codigo = codigo_do_arquivo(rom).unwrap_or_default();
    let mut p = PedidoAndroid { pacote: pacote.into(), atividade: app.atividade.into(), acao: app.acao.into(), dado: String::new(), extras: Vec::new() };
    match entrega {
        Entrega::Dado => p.dado = alvo,
        Entrega::ExtraCaminho(n) => p.extras.push(format!("s\t{n}\t{alvo}")),
        Entrega::ExtraUri(n) => p.extras.push(format!("u\t{n}\t{alvo}")),
        Entrega::ExtraConteudo(n) => p.extras.push(format!("s\t{n}\t{codigo}")),
        Entrega::ListaConteudo(n) => p.extras.push(format!("a\t{n}\t-r\x1f{codigo}")),
        Entrega::SoAbrir => { p.atividade.clear(); p.acao.clear(); }
    }
    Some(p)
}

/// Pacote Android que a pessoa tem instalado: o que veio no APK baixado (anotado depois da
/// instalação) ou um dos conhecidos.
pub fn pacotes_para_conferir() -> Vec<&'static str> {
    EXTERNOS.iter().filter_map(|e| e.app.as_ref()).flat_map(|a| a.pacotes.iter().copied()).collect()
}

/// Anotação do pacote de um APK baixado (o nome pode mudar entre versões do emulador).
pub fn pacote_anotado(data: &Path, e: &Externo) -> Option<String> {
    std::fs::read_to_string(data.join("emuladores").join(format!("{}.pacote", e.id))).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn anotar_pacote(data: &Path, e: &Externo, pacote: &str) {
    let d = data.join("emuladores");
    let _ = std::fs::create_dir_all(&d);
    let _ = std::fs::write(d.join(format!("{}.pacote", e.id)), pacote);
}

// ------------------------------------------------------------------ aviso do celular

/// Consoles que rodam mal até em celular topo de linha: aviso claro antes de abrir.
pub fn aviso_celular(sys: &str) -> Option<&'static str> {
    Some(match sys {
        "ps2" => "PS2 no celular só roda bem em aparelho topo de linha, e mesmo assim nem todo jogo.",
        "ps3" => "PS3 no celular é experimental: poucos jogos abrem, e quase sempre lentos.",
        "ps4" => "PS4 no celular é experimental: só alguns jogos funcionam.",
        "switch" => "Switch no celular pede aparelho topo de linha e esquenta bastante.",
        "xbox" | "x360" => "Xbox no celular é experimental: poucos jogos abrem.",
        "wiiu" => "Wii U no celular pede aparelho topo de linha.",
        "vita" => "PS Vita no celular ainda é experimental.",
        _ => return None,
    })
}

// ------------------------------------------------------------------ PARAM.SFO (nome dos jogos em pasta)

/// Título gravado no PARAM.SFO (PS3 e PS4). Formato: cabeçalho de 20 bytes, tabela de chaves e de dados.
pub fn titulo_sfo(arq: &Path) -> Option<String> {
    let d = std::fs::read(arq).ok()?;
    if d.len() < 20 || &d[0..4] != b"\0PSF" { return None; }
    let le32 = |o: usize| -> Option<usize> { Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?) as usize) };
    let le16 = |o: usize| -> Option<usize> { Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?) as usize) };
    let (chaves, dados, n) = (le32(8)?, le32(12)?, le32(16)?.min(256));
    for i in 0..n {
        let e = 20 + i * 16;
        let k = chaves + le16(e)?;
        let fim = d.get(k..)?.iter().position(|&b| b == 0)?;
        if &d[k..k + fim] != b"TITLE" { continue; }
        let (usado, ini) = (le32(e + 4)?, dados + le32(e + 12)?);
        let v = d.get(ini..ini + usado)?;
        let s = String::from_utf8_lossy(v).trim_end_matches('\0').trim().replace(['\n', '\r'], " ");
        return (!s.is_empty()).then_some(s);
    }
    None
}

/// Pasta que é um jogo inteiro (PS3 em pasta, PS4 instalado). Devolve o PARAM.SFO dela.
pub fn sfo_da_pasta(dir: &Path) -> Option<PathBuf> {
    [dir.join("PS3_GAME").join("PARAM.SFO"), dir.join("PARAM.SFO"), dir.join("sce_sys").join("param.sfo")]
        .into_iter().find(|p| p.is_file())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn rel(nomes: &[&str], previa: bool) -> serde_json::Value {
        let assets: Vec<_> = nomes.iter().map(|n| serde_json::json!({"name": n, "browser_download_url": format!("https://x/{n}"), "size": 10})).collect();
        serde_json::json!([{ "tag_name": "v1", "prerelease": previa, "assets": assets }])
    }

    #[test]
    fn ids_unicos_e_achaveis() {
        for (i, e) in EXTERNOS.iter().enumerate() {
            assert!(EXTERNOS[..i].iter().all(|o| o.id != e.id), "id repetido {}", e.id);
            assert!(por_id(&format!("ext:{}", e.id)).is_some());
            assert!(e.app.is_some() || !e.exes.is_empty(), "{} não roda em lugar nenhum", e.id);
        }
        assert!(por_id("snes9x").is_none());
    }

    #[test]
    fn escolhe_o_arquivo_da_plataforma() {
        let eden = por_id("ext:eden").unwrap();
        let js = rel(&[
            "Eden-Windows-v0.2.1-amd64-msvc-standard.zip", "Eden-Windows-v0.2.1-amd64-clang-pgo.zip", "Eden-Windows-v0.2.1-mingw-arm64-clang-pgo.zip",
            "Eden-Linux-v0.2.1-amd64-clang-pgo.AppImage", "Eden-Linux-v0.2.1-aarch64-clang-pgo.AppImage",
            "Eden-Android-v0.2.1-standard.apk", "Eden-Android-v0.2.1-chromeos.apk", "Eden-Source-v0.2.1.tar.zst",
        ], false);
        let a = escolher(eden.pacote().unwrap(), &js).unwrap();
        if cfg!(windows) { assert_eq!(a.nome, "Eden-Windows-v0.2.1-amd64-clang-pgo.zip"); }
        else if cfg!(target_os = "android") { assert_eq!(a.nome, "Eden-Android-v0.2.1-standard.apk"); }
        else { assert_eq!(a.nome, "Eden-Linux-v0.2.1-amd64-clang-pgo.AppImage"); }
        // pré-lançamento só vale para quem pede
        let rp = por_id("ext:rpcs3").unwrap();
        let js = rel(&["rpcs3-v0.0.43-1_win64_msvc.7z", "rpcs3-v0.0.43-1_linux64.AppImage"], true);
        assert!(escolher(rp.pacote().unwrap(), &js).is_none());
        let js = rel(&["rpcs3-v0.0.43-1_win64_msvc.7z", "rpcs3-v0.0.43-1_linux64.AppImage", "rpcs3-v0.0.43-1_linux_aarch64.AppImage"], false);
        let a = escolher(rp.pacote().unwrap(), &js).unwrap();
        assert!(if cfg!(windows) { a.nome.ends_with(".7z") } else { a.nome.ends_with("linux64.AppImage") });
    }

    #[test]
    fn linha_de_comando_e_codigo() {
        let d = std::env::temp_dir().join(format!("sing-ext-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let ps4 = d.join("Bloodborne.ps4");
        std::fs::write(&ps4, "CUSA00900\n").unwrap();
        let sh = por_id("ext:shadps4").unwrap();
        let v = linha_de_comando(Path::new("/x/shadps4"), sh, &ps4.to_string_lossy());
        assert_eq!(v[1..], ["-g", "CUSA00900"]);
        // jogo instalado em pasta abre pelo eboot.bin
        let jogo = d.join("CUSA00900");
        std::fs::create_dir_all(jogo.join("sce_sys")).unwrap();
        std::fs::write(jogo.join("eboot.bin"), b"x").unwrap();
        let v = linha_de_comando(Path::new("/x/shadps4"), sh, &jogo.to_string_lossy());
        assert!(v[1].ends_with("eboot.bin"));
        let vita = por_id("ext:vita3k").unwrap();
        let pv = d.join("PCSE00001.psvita");
        std::fs::write(&pv, "").unwrap();
        let p = pedido_android(vita, "org.vita3k.emulator", &pv.to_string_lossy()).unwrap();
        assert_eq!(p.extras, ["a\tAppStartParameters\t-r\x1fPCSE00001"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    #[cfg(all(unix, not(target_os = "android")))]
    fn acha_o_baixado_e_o_apontado() {
        let d = std::env::temp_dir().join(format!("sing-ext-exe-{}", std::process::id()));
        let eden = por_id("ext:eden").unwrap();
        assert!(executavel(&d, eden).is_none());
        // baixado: AppImage dentro de subpasta
        let sub = pasta(&d, eden).join("x");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("Eden-Linux-v0.2.1-amd64-clang-pgo.AppImage"), b"x").unwrap();
        assert!(executavel(&d, eden).unwrap().ends_with("x/Eden-Linux-v0.2.1-amd64-clang-pgo.AppImage"));
        // apontado ganha do baixado; trocar a pasta não duplica a linha
        let velho = d.join("velho");
        std::fs::create_dir_all(&velho).unwrap();
        std::fs::write(velho.join("eden"), b"x").unwrap();
        apontar_pasta(&d, eden, "/nao/existe");
        apontar_pasta(&d, eden, &velho.to_string_lossy());
        assert_eq!(executavel(&d, eden).unwrap(), velho.join("eden"));
        assert_eq!(std::fs::read_to_string(d.join("emuladores/pastas.txt")).unwrap().lines().count(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Extrai um .7z de verdade (LZMA2 + BCJ, como o do RPCS3) e guarda as configurações da versão
    /// anterior. Precisa do arquivo em SING_TESTE_7Z (com rpcs3/bin/rpcs3 dentro).
    #[test]
    #[ignore]
    #[cfg(all(unix, feature = "desktop", not(target_os = "android")))]
    fn prepara_7z_e_guarda_config() {
        let Ok(arq) = std::env::var("SING_TESTE_7Z") else { return };
        let d = std::env::temp_dir().join(format!("sing-ext-7z-{}", std::process::id()));
        let rp = por_id("ext:rpcs3").unwrap();
        std::fs::create_dir_all(pasta(&d, rp).join("config")).unwrap();
        std::fs::write(pasta(&d, rp).join("config/x.yml"), b"meu").unwrap();
        let tmp = d.join("baixado.7z");
        std::fs::copy(arq, &tmp).unwrap();
        preparar(&d, rp, &tmp, "rpcs3-v0.0.43_win64_msvc.7z").unwrap();
        assert!(executavel(&d, rp).is_some());
        assert_eq!(std::fs::read(pasta(&d, rp).join("config/x.yml")).unwrap(), b"meu");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn le_titulo_do_sfo() {
        // SFO mínimo com duas chaves: CATEGORY e TITLE
        let chaves = b"CATEGORY\0TITLE\0\0";
        let dados: Vec<u8> = [b"DG\0\0".as_slice(), b"God of War III\0\0".as_slice()].concat();
        let (kt, dt) = (20 + 2 * 16, 20 + 2 * 16 + chaves.len());
        let mut v = Vec::new();
        v.extend(b"\0PSF");
        v.extend(1u32.to_le_bytes());
        v.extend((kt as u32).to_le_bytes());
        v.extend((dt as u32).to_le_bytes());
        v.extend(2u32.to_le_bytes());
        for (ko, usado, max, dofs) in [(0u16, 3u32, 4u32, 0u32), (9, 15, 16, 4)] {
            v.extend(ko.to_le_bytes());
            v.extend(0x0204u16.to_le_bytes());
            v.extend(usado.to_le_bytes());
            v.extend(max.to_le_bytes());
            v.extend(dofs.to_le_bytes());
        }
        v.extend(chaves);
        v.extend(&dados);
        let f = std::env::temp_dir().join(format!("sing-sfo-{}", std::process::id()));
        std::fs::write(&f, &v).unwrap();
        assert_eq!(titulo_sfo(&f).as_deref(), Some("God of War III"));
        let _ = std::fs::remove_file(f);
    }
}
