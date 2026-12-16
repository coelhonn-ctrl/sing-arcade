//! O que passa de um aparelho para o outro: a lista (manifesto) montada por quem manda e a
//! gravação segura em quem recebe.
//!
//! Gravação: cada arquivo chega em `<destino>.sing-parte` (com `.sing-parte.txt` dizendo de qual
//! arquivo ele é parte). Só quando chega inteiro e o SHA-256 bate, ele é gravado no disco de
//! verdade (fsync) e trocado de uma vez pelo nome final (rename). Corte no meio = o arquivo antigo
//! continua intacto, e a próxima sincronização continua da parte que já chegou.
use crate::library::{Game, Library};
use crate::profiles;
use crate::systems::{self, SYSTEMS};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

pub const PARTE: &str = ".sing-parte";
pub const ANTES: &str = ".antes-da-sincronia";
/// Arquivos pequenos levam o SHA-256 no manifesto: iguais nos dois lados não passam de novo.
const HASH_ATE: u64 = 4 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Tipo {
    /// jogo (rel = "<console>/<caminho dentro da pasta do console>")
    Rom,
    /// capa e tela (rel dentro da pasta de dados)
    Capa,
    /// save de um jogo escolhido: vai para o perfil em uso de quem recebe
    Save,
    Estado,
    /// arquivos da pasta de dados (perfis, conquistas, conta, opções dos núcleos)
    Dados,
    /// arquivos da pasta do usuário (saves e estados de todos os perfis, BIOS)
    Usuario,
    /// configurações da central (sem a pasta de ROMs, que é de cada aparelho)
    Cfg,
    /// tempo jogado e data de cada jogo
    Tempo,
    /// lista de arquivo cuja 1ª coluna é um jogo (jogado.tsv, salvamento automático desligado)
    Caminhos,
    /// redes Wi-Fi conhecidas (nome e senha)
    Wifi,
}

pub const TIPOS: [Tipo; 10] = [Tipo::Rom, Tipo::Capa, Tipo::Save, Tipo::Estado, Tipo::Dados, Tipo::Usuario, Tipo::Cfg, Tipo::Tempo, Tipo::Caminhos, Tipo::Wifi];

impl Tipo {
    pub fn nome(self) -> &'static str {
        match self {
            Tipo::Rom => "rom", Tipo::Capa => "capa", Tipo::Save => "save", Tipo::Estado => "estado", Tipo::Dados => "dados",
            Tipo::Usuario => "usuario", Tipo::Cfg => "cfg", Tipo::Tempo => "tempo", Tipo::Caminhos => "caminhos", Tipo::Wifi => "wifi",
        }
    }
    pub fn de(s: &str) -> Option<Tipo> { TIPOS.iter().copied().find(|t| t.nome() == s) }
    /// Conteúdo pequeno montado na hora (não é arquivo inteiro do disco).
    pub fn em_memoria(self) -> bool { matches!(self, Tipo::Cfg | Tipo::Tempo | Tipo::Caminhos | Tipo::Wifi) }
    /// Antes de trocar, guarda o que já existia (nunca perde save sem querer).
    fn guarda_antigo(self) -> bool { matches!(self, Tipo::Save | Tipo::Estado | Tipo::Dados | Tipo::Usuario) }
}

#[derive(Clone, Debug)]
pub enum Origem { Arquivo(PathBuf), Mem(Vec<u8>) }

#[derive(Clone, Debug)]
pub struct Item { pub tipo: Tipo, pub rel: String, pub tam: u64, pub mtime: i64, pub hash: Option<[u8; 32]>, pub origem: Origem }

/// Pastas deste aparelho.
#[derive(Clone)]
pub struct Lugar { pub data: PathBuf, pub user: PathBuf, pub perfil: String, pub lib: Arc<Library> }

impl Lugar {
    pub fn rom_dir(&self) -> PathBuf { PathBuf::from(self.lib.settings().rom_dir) }
}

/// Um jogo da biblioteca, com os arquivos dele (disco com várias faixas vai inteiro).
#[derive(Clone, Debug)]
pub struct Jogo { pub sys: usize, pub titulo: String, pub g: Game, pub arquivos: Vec<PathBuf>, pub tam: u64 }

pub fn jogos_locais(lib: &Library) -> Vec<Jogo> {
    let mut v: Vec<Jogo> = lib.data.lock().unwrap().games.iter()
        // jogos das lojas e apps do celular não são arquivos: cada aparelho instala os seus
        .filter(|g| g.present && !crate::systems::is_native(g.sys)).cloned().map(|g| {
        let mut arquivos = arquivos_do_jogo(Path::new(&g.path));
        if SYSTEMS[g.sys].id == "ports" { arquivos_do_port(Path::new(&g.path), &mut arquivos); }
        let tam = arquivos.iter().map(|a| std::fs::metadata(a).map(|m| m.len()).unwrap_or(0)).sum();
        Jogo { sys: g.sys, titulo: g.title.clone(), g, arquivos, tam }
    }).filter(|j| !j.arquivos.is_empty()).collect();
    v.sort_by_key(|j| (j.sys, j.titulo.to_lowercase()));
    v
}

/// Port (Sing OS): o script sozinho não roda; vão junto a pasta do jogo (GAMEDIR) e os runtimes
/// do PortMaster que ele monta. A loja PortMaster em si é do sistema e nunca passa.
fn arquivos_do_port(script: &Path, out: &mut Vec<PathBuf>) {
    #[cfg(feature = "kms")]
    if script == Path::new(crate::library::PORTMASTER) { out.clear(); return; }
    if let Some(dir) = crate::library::port_gamedir(script) {
        let mut achados = Vec::new();
        if dir.is_dir() { varrer(&dir, &dir, &mut achados, 0); }
        out.extend(achados.into_iter().map(|(_, p)| p));
    }
    out.extend(crate::library::port_runtimes(script));
}

/// Ports só passam de um Sing OS (R36S e parecidos) para outro: são programas Linux ARM de
/// portátil, que não rodam no Windows nem no Android.
pub fn ports_compativeis(plat_outro: &str) -> bool {
    cfg!(feature = "kms") && plat_outro == "Sing OS"
}

/// O arquivo do jogo e os que ele cita (.cue → .bin, .gdi → faixas, .m3u → discos, .ccd → .img/.sub).
pub fn arquivos_do_jogo(p: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    juntar(p, &mut out, 0);
    out
}

fn juntar(p: &Path, out: &mut Vec<PathBuf>, prof: u32) {
    if out.iter().any(|x| x == p) || !p.is_file() { return; }
    out.push(p.to_path_buf());
    if prof > 3 { return; }
    let dir = p.parent().unwrap_or(Path::new("."));
    let ext = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let ler = || -> String {
        // listas de faixas são pequenas; um .cue enorme não é um .cue
        if std::fs::metadata(p).map(|m| m.len() > 256 << 10).unwrap_or(true) { return String::new(); }
        std::fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
    };
    let mut filhos: Vec<String> = Vec::new();
    match ext.as_str() {
        "cue" => for l in ler().lines() {
            let t = l.trim();
            if !t.to_ascii_uppercase().starts_with("FILE ") { continue; }
            let r = &t[5..];
            let nome = if let Some(a) = r.find('"') { r[a + 1..].split('"').next().unwrap_or("").to_string() } else { r.split_whitespace().next().unwrap_or("").to_string() };
            filhos.push(nome);
        },
        "gdi" => for l in ler().lines().skip(1) {
            let nome = if let Some(a) = l.find('"') { l[a + 1..].split('"').next().unwrap_or("").to_string() } else { l.split_whitespace().nth(4).unwrap_or("").to_string() };
            filhos.push(nome);
        },
        "m3u" => for l in ler().lines() {
            let t = l.trim();
            if !t.is_empty() && !t.starts_with('#') { filhos.push(t.to_string()); }
        },
        "ccd" | "mds" => {
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            for e in if ext == "ccd" { &["img", "sub"][..] } else { &["mdf"][..] } { filhos.push(format!("{stem}.{e}")); }
        }
        _ => {}
    }
    for f in filhos {
        if f.is_empty() { continue; }
        let c = dir.join(f.replace('\\', "/"));
        // só arquivos dentro da pasta do jogo (nada de ../)
        if seguro(&f.replace('\\', "/")) { juntar(&c, out, prof + 1); }
    }
}

/// Caminho relativo sem saída da pasta (nada de "..", raiz ou letra de unidade).
pub fn seguro(rel: &str) -> bool {
    if rel.is_empty() || rel.contains(['\t', '\n', '\r', '\0', '\\', ':']) { return false; }
    Path::new(rel).components().all(|c| matches!(c, Component::Normal(_)))
}

fn rel_de(base: &Path, p: &Path) -> Option<String> {
    let r = p.strip_prefix(base).ok()?;
    let s = r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
    seguro(&s).then_some(s)
}

/// "snes/Pasta/Jogo.sfc": caminho a partir da pasta do console (vale em qualquer aparelho).
pub fn rel_rom(rom_dir: &Path, sys: usize, p: &Path) -> Option<String> {
    let mut raiz = None;
    for a in p.ancestors().skip(1) {
        if a == rom_dir { break; }
        if a.file_name().and_then(|n| systems::for_folder(&n.to_string_lossy())) == Some(sys) { raiz = Some(a); }
    }
    let sub = match raiz { Some(r) => rel_de(r, p)?, None => p.file_name()?.to_string_lossy().into_owned() };
    let s = format!("{}/{sub}", SYSTEMS[sys].id);
    seguro(&s).then_some(s)
}

fn mtime(p: &Path) -> i64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn sha_arquivo(p: &Path) -> Option<[u8; 32]> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = Sha256::new();
    let mut b = vec![0u8; 64 << 10];
    loop {
        let n = f.read(&mut b).ok()?;
        if n == 0 { break; }
        h.update(&b[..n]);
    }
    Some(h.finalize().into())
}

fn item_arquivo(tipo: Tipo, rel: String, p: &Path) -> Option<Item> {
    let tam = std::fs::metadata(p).ok().filter(|m| m.is_file())?.len();
    // saves, estados e cartões de memória têm sempre o mesmo tamanho: só o conteúdo diz se mudou
    let hash = if tam <= HASH_ATE || tipo != Tipo::Rom { sha_arquivo(p) } else { None };
    Some(Item { tipo, rel, tam, mtime: mtime(p), hash, origem: Origem::Arquivo(p.to_path_buf()) })
}

fn item_mem(tipo: Tipo, rel: &str, v: Vec<u8>) -> Item {
    let hash = Some(Sha256::digest(&v).into());
    Item { tipo, rel: rel.into(), tam: v.len() as u64, mtime: 0, hash, origem: Origem::Mem(v) }
}

fn ignorar(nome: &str) -> bool {
    nome.ends_with(PARTE) || nome.ends_with(".sing-parte.txt") || nome == ANTES || nome.ends_with(".tmp") || nome == "baixando.part"
}

/// Todos os arquivos de uma pasta (recursivo), com caminho relativo a `base`.
fn varrer(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>, prof: u32) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let nome = e.file_name().to_string_lossy().into_owned();
        if ignorar(&nome) { continue; }
        let p = e.path();
        let Ok(md) = std::fs::symlink_metadata(&p) else { continue };
        if md.is_dir() { if prof < 8 { varrer(base, &p, out, prof + 1); } }
        else if md.is_file() { if let Some(r) = rel_de(base, &p) { out.push((r, p)); } }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modo { Meu, Todos, Plataforma, Escolha }

impl Modo {
    pub fn de(n: u64) -> Modo { match n { 0 => Modo::Meu, 1 => Modo::Todos, 2 => Modo::Plataforma, _ => Modo::Escolha } }
    pub fn num(self) -> u64 { match self { Modo::Meu => 0, Modo::Todos => 1, Modo::Plataforma => 2, Modo::Escolha => 3 } }
}

/// O que a pessoa escolheu.
#[derive(Clone, Debug, PartialEq)]
pub struct Plano {
    /// true: quem conectou manda; false: quem conectou traz
    pub enviar: bool,
    pub modo: Modo,
    /// console (id) no modo Plataforma
    pub sistema: String,
    /// posições na lista de jogos de quem manda (modo Escolha)
    pub jogos: Vec<usize>,
    /// leva saves e estados dos jogos (no modo Meu vai sempre tudo)
    pub saves: bool,
}

impl Plano {
    pub fn json(&self) -> String {
        serde_json::json!({"enviar": self.enviar, "modo": self.modo.num(), "sistema": self.sistema, "jogos": self.jogos, "saves": self.saves}).to_string()
    }
    pub fn de_json(s: &str) -> Option<Plano> {
        let v: serde_json::Value = serde_json::from_str(s).ok()?;
        Some(Plano {
            enviar: v["enviar"].as_bool()?,
            modo: Modo::de(v["modo"].as_u64()?),
            sistema: v["sistema"].as_str().unwrap_or("").into(),
            jogos: v["jogos"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as usize)).collect()).unwrap_or_default(),
            saves: v["saves"].as_bool().unwrap_or(false),
        })
    }
    pub fn escolhidos<'a>(&self, jogos: &'a [Jogo]) -> Vec<&'a Jogo> {
        match self.modo {
            Modo::Meu | Modo::Todos => jogos.iter().collect(),
            Modo::Plataforma => jogos.iter().filter(|j| SYSTEMS[j.sys].id == self.sistema).collect(),
            Modo::Escolha => self.jogos.iter().filter_map(|&i| jogos.get(i)).collect(),
        }
    }
}

/// O que quem recebe aceita (vem na apresentação dele).
pub struct Aceita { pub sistemas: HashSet<String>, pub tipos: HashSet<String>, pub mesma_plataforma: bool }

/// Resumo do que ficou de fora por incompatibilidade.
#[derive(Default, Debug)]
pub struct Fora { pub jogos: u32, pub itens: u32 }

/// Monta a lista do que vai passar (lado que manda).
pub fn manifesto(l: &Lugar, jogos: &[Jogo], plano: &Plano, ac: &Aceita, wifi: Vec<(String, String)>) -> (Vec<Item>, Fora) {
    let mut v: Vec<Item> = Vec::new();
    let mut fora = Fora::default();
    let rom_dir = l.rom_dir();
    let meu = plano.modo == Modo::Meu;
    let mut vistos: HashSet<PathBuf> = HashSet::new();
    let mut rels_jogo: HashMap<String, String> = HashMap::new();
    let mut tempo = String::new();
    let (saves, estados) = (profiles::user_sub(&l.user, &l.perfil, "saves"), profiles::user_sub(&l.user, &l.perfil, "estados"));
    for j in plano.escolhidos(jogos) {
        if !ac.sistemas.contains(SYSTEMS[j.sys].id) { fora.jogos += 1; continue; }
        let Some(rel_principal) = rel_rom(&rom_dir, j.sys, Path::new(&j.g.path)) else { continue };
        for a in &j.arquivos {
            let rel = rel_rom(&rom_dir, j.sys, a).or_else(|| Some(format!("{}/{}", SYSTEMS[j.sys].id, a.file_name()?.to_string_lossy())));
            if let Some(it) = rel.and_then(|r| item_arquivo(Tipo::Rom, r, a)) { if vistos.insert(a.clone()) { v.push(it); } }
        }
        rels_jogo.insert(j.g.path.clone(), rel_principal.clone());
        for snap in [false, true] {
            let c = crate::library::cover_path(&l.data, &j.g, snap);
            if let Some(it) = rel_de(&l.data, &c).and_then(|r| item_arquivo(Tipo::Capa, r, &c)) { if vistos.insert(c) { v.push(it); } }
        }
        if plano.saves && !meu { v.extend(saves_do_jogo(j, &saves, &estados)); }
        if meu && (j.g.seconds > 0 || j.g.last_played > 0) {
            tempo += &format!("{rel_principal}\t{}\t{}\t{}\t{}\n", j.g.added, j.g.last_played, j.g.seconds, j.g.sessions);
        }
    }
    if meu {
        for (tipo, rel, p) in arquivos_do_aparelho(l, ac.mesma_plataforma) {
            if vistos.insert(p.clone()) { if let Some(it) = item_arquivo(tipo, rel, &p) { v.push(it); } }
        }
        v.extend(tabelas_traduzidas(l, &rels_jogo));
        if let Ok(cfg) = std::fs::read_to_string(l.data.join("central.cfg")) {
            let c: String = cfg.lines().filter(|x| !x.starts_with("rom_dir=")).map(|x| format!("{x}\n")).collect();
            v.push(item_mem(Tipo::Cfg, "central.cfg", c.into_bytes()));
        }
        if !tempo.is_empty() { v.push(item_mem(Tipo::Tempo, "biblioteca", tempo.into_bytes())); }
        if !wifi.is_empty() {
            let w: String = wifi.iter().map(|(s, p)| format!("{s}\t{p}\n")).collect();
            v.push(item_mem(Tipo::Wifi, "wifi", w.into_bytes()));
        }
    }
    let antes = v.len();
    v.retain(|i| ac.tipos.contains(i.tipo.nome()) && !i.rel.contains(['\t', '\n']));
    fora.itens += (antes - v.len()) as u32;
    (v, fora)
}

/// Saves e estados de um jogo (arquivos que começam com o nome base dele).
fn saves_do_jogo(j: &Jogo, saves: &Path, estados: &Path) -> Vec<Item> {
    let mut v = Vec::new();
    let pre = format!("{}.", j.g.base);
    for (tipo, dir) in [(Tipo::Save, saves), (Tipo::Estado, estados)] {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with(&pre) && !ignorar(&n) {
                if let Some(it) = item_arquivo(tipo, n, &e.path()) { v.push(it); }
            }
        }
    }
    v
}

/// "Clonar como meu": tudo das pastas de dados e do usuário que passa como arquivo (tipo, caminho relativo, arquivo).
fn arquivos_do_aparelho(l: &Lugar, mesma_plataforma: bool) -> Vec<(Tipo, String, PathBuf)> {
    let mut arqs: Vec<(Tipo, String, PathBuf)> = Vec::new();
    let mut dados = vec!["perfis.txt", "perfil-atual.txt", "perfis", "conquistas", "github-chave.txt", "opcoes", "emuladores-perguntado", "capas"];
    if mesma_plataforma { dados.push("nucleos"); }
    for (tipo, base, nomes) in [(Tipo::Dados, &l.data, dados), (Tipo::Usuario, &l.user, vec!["saves", "estados", "perfis", "bios"])] {
        for n in nomes {
            let p = base.join(n);
            let mut achados = Vec::new();
            if p.is_dir() { varrer(base, &p, &mut achados, 0); } else if p.is_file() { achados.push((n.to_string(), p)); }
            for (rel, p) in achados {
                // tabelas com caminhos de jogos: vão traduzidas (cada aparelho tem a sua pasta de ROMs)
                let nome = p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                if tipo == Tipo::Dados && nome == "jogado.tsv" { continue; }
                // perfis/<id>/saves|estados são da pasta do usuário; o resto de perfis/<id> é dado
                let saves_de_perfil = rel.starts_with("perfis/") && matches!(rel.split('/').nth(2), Some("saves" | "estados"));
                if rel.starts_with("perfis/") && saves_de_perfil != (tipo == Tipo::Usuario) { continue; }
                let tipo = if tipo == Tipo::Dados && rel.starts_with("capas/") { Tipo::Capa } else { tipo };
                arqs.push((tipo, rel, p));
            }
        }
    }
    arqs
}

/// Tabelas por perfil com caminho de jogo na 1ª coluna: vão com o caminho relativo à pasta de ROMs
/// (`rels_jogo`: caminho daqui → relativo), e só as linhas de jogos que também vão.
fn tabelas_traduzidas(l: &Lugar, rels_jogo: &HashMap<String, String>) -> Vec<Item> {
    let mut tabelas: Vec<PathBuf> = vec![l.data.join("salvamento-automatico-desligado.txt"), l.data.join("jogado.tsv")];
    for e in std::fs::read_dir(l.data.join("perfis")).into_iter().flatten().flatten() { tabelas.push(e.path().join("jogado.tsv")); }
    let mut v = Vec::new();
    for t in tabelas {
        let Ok(txt) = std::fs::read_to_string(&t) else { continue };
        let Some(rel) = rel_de(&l.data, &t) else { continue };
        let mut out = String::new();
        for linha in txt.lines() {
            let (c0, resto) = linha.split_once('\t').map(|(a, b)| (a, Some(b))).unwrap_or((linha, None));
            if let Some(r) = rels_jogo.get(c0) { out += r; if let Some(x) = resto { out.push('\t'); out += x; } out.push('\n'); }
        }
        v.push(item_mem(Tipo::Caminhos, &rel, out.into_bytes()));
    }
    v
}

pub fn manifesto_texto(v: &[Item]) -> String {
    let mut s = String::new();
    for i in v {
        let h = i.hash.map(|h| h.iter().map(|b| format!("{b:02x}")).collect::<String>()).unwrap_or_else(|| "-".into());
        s += &format!("{}\t{}\t{}\t{}\t{}\n", i.tipo.nome(), i.rel, i.tam, i.mtime, h);
    }
    s
}

/// Item como quem recebe enxerga (sem a origem).
#[derive(Clone, Debug)]
pub struct Chegando { pub tipo: Tipo, pub rel: String, pub tam: u64, pub mtime: i64, pub hash: Option<[u8; 32]> }

pub fn ler_manifesto(s: &str) -> Vec<Option<Chegando>> {
    s.lines().map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() < 5 { return None; }
        let hash = if c[4] == "-" { None } else {
            let b: Option<Vec<u8>> = (0..c[4].len()).step_by(2).map(|i| c[4].get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok())).collect();
            Some(b?.try_into().ok()?)
        };
        Some(Chegando { tipo: Tipo::de(c[0])?, rel: c[1].into(), tam: c[2].parse().ok()?, mtime: c[3].parse().unwrap_or(0), hash })
    }).collect()
}

/// Maior item montado em memória (configurações, tempo jogado, Wi-Fi) que quem recebe aceita.
pub const MAX_MEM: u64 = 8 << 20;
/// Pastas de dados e do usuário que o modo "clonar como meu" pode trazer (mesma lista de quem manda).
const DADOS_OK: [&str; 9] = ["perfis.txt", "perfil-atual.txt", "perfis", "conquistas", "github-chave.txt", "opcoes", "emuladores-perguntado", "capas", "nucleos"];
const USUARIO_OK: [&str; 4] = ["saves", "estados", "perfis", "bios"];

/// Quem recebe confere cada item da lista contra o plano que aceitou: o outro aparelho não pode
/// mandar mais do que foi combinado (núcleo, conta, Wi-Fi ou configuração fora do modo "meu",
/// outro console no modo "uma plataforma", arquivo fora das pastas conhecidas).
pub fn permitido(c: &Chegando, plano: &Plano, mesma_plataforma: bool) -> bool {
    if !seguro(&c.rel) { return false; }
    if c.tipo.em_memoria() && c.tam > MAX_MEM { return false; }
    let primeiro = c.rel.split('/').next().unwrap_or("");
    let meu = plano.modo == Modo::Meu;
    match c.tipo {
        // ports só entram num Sing OS
        Tipo::Rom => (primeiro != "ports" || cfg!(feature = "kms")) && (plano.modo != Modo::Plataforma || primeiro == plano.sistema),
        Tipo::Capa => primeiro == "capas",
        Tipo::Save | Tipo::Estado => plano.saves && !meu,
        Tipo::Dados => meu && DADOS_OK.contains(&primeiro) && (primeiro != "nucleos" || mesma_plataforma),
        Tipo::Usuario => meu && USUARIO_OK.contains(&primeiro),
        Tipo::Caminhos => meu && (c.rel == "salvamento-automatico-desligado.txt" || c.rel == "jogado.tsv"
            || (primeiro == "perfis" && c.rel.ends_with("/jogado.tsv") && c.rel.matches('/').count() == 2)),
        Tipo::Cfg => meu && c.rel == "central.cfg",
        Tipo::Tempo | Tipo::Wifi => meu,
    }
}

/// Pasta de cada console dentro da pasta de ROMs de quem recebe (a que já existe, ou o id).
pub fn pastas_rom(rom_dir: &Path) -> HashMap<usize, PathBuf> {
    let mut m = HashMap::new();
    for e in std::fs::read_dir(rom_dir).into_iter().flatten().flatten() {
        if !e.path().is_dir() { continue; }
        if let Some(s) = systems::for_folder(&e.file_name().to_string_lossy()) { m.entry(s).or_insert(e.path()); }
    }
    m
}

/// Onde o item fica neste aparelho (None = não dá para receber com segurança).
pub fn destino(l: &Lugar, pastas: &HashMap<usize, PathBuf>, tipo: Tipo, rel: &str) -> Option<PathBuf> {
    if !seguro(rel) { return None; }
    Some(match tipo {
        Tipo::Rom => {
            let (sys_id, sub) = rel.split_once('/')?;
            let s = systems::by_id(sys_id)?;
            // ports só entram num Sing OS
            if sys_id == "ports" && !cfg!(feature = "kms") { return None; }
            pastas.get(&s).cloned().unwrap_or_else(|| l.rom_dir().join(sys_id)).join(sub)
        }
        Tipo::Capa | Tipo::Dados | Tipo::Caminhos => l.data.join(rel),
        Tipo::Usuario => l.user.join(rel),
        Tipo::Save => profiles::user_sub(&l.user, &l.perfil, "saves").join(rel),
        Tipo::Estado => profiles::user_sub(&l.user, &l.perfil, "estados").join(rel),
        Tipo::Cfg | Tipo::Tempo | Tipo::Wifi => PathBuf::new(),
    })
}

fn parte_de(dst: &Path) -> (PathBuf, PathBuf) {
    let mut a = dst.as_os_str().to_owned(); a.push(PARTE);
    let mut b = a.clone(); b.push(".txt");
    (PathBuf::from(a), PathBuf::from(b))
}

fn marca(c: &Chegando) -> String { format!("{}\t{}", c.tam, c.mtime) }

/// Quanto deste item ainda precisa vir: None = já está igual aqui; Some(n) = mandar a partir do byte n.
pub fn falta(c: &Chegando, dst: &Path) -> Option<u64> {
    if c.tipo.em_memoria() { return Some(0); }
    if let Ok(md) = std::fs::metadata(dst) {
        if md.is_file() && md.len() == c.tam {
            match c.hash {
                Some(h) => if sha_arquivo(dst) == Some(h) { return None; },
                // ROM grande de mesmo nome e tamanho: já está aqui. Outro tipo sem resumo (aparelho
                // na 0.6.0) só é igual se a data também for: estado e save não mudam de tamanho.
                None => if c.tipo == Tipo::Rom || (c.mtime > 0 && mtime(dst) == c.mtime) { return None; },
            }
        }
    }
    let (p, m) = parte_de(dst);
    let ok = std::fs::read_to_string(&m).map(|t| t == marca(c)).unwrap_or(false);
    let n = std::fs::metadata(&p).map(|x| x.len()).unwrap_or(0);
    Some(if ok && n <= c.tam { n } else { 0 })
}

/// Um arquivo chegando.
pub struct Recebendo {
    pub c: Chegando,
    pub dst: PathBuf,
    parte: PathBuf,
    meta: PathBuf,
    arq: Option<io::BufWriter<std::fs::File>>,
    mem: Vec<u8>,
    h: Sha256,
    pub escrito: u64,
}

impl Recebendo {
    pub fn abrir(c: Chegando, dst: PathBuf, desde: u64) -> io::Result<Recebendo> {
        let (parte, meta) = parte_de(&dst);
        let mut r = Recebendo { c, dst, parte, meta, arq: None, mem: Vec::new(), h: Sha256::new(), escrito: 0 };
        if r.c.tipo.em_memoria() { return Ok(r); }
        if let Some(d) = r.dst.parent() { std::fs::create_dir_all(d)?; }
        std::fs::write(&r.meta, marca(&r.c))?;
        let mut f = std::fs::OpenOptions::new().create(true).read(true).write(true).truncate(desde == 0).open(&r.parte)?;
        if desde > 0 {
            // o que já tinha chegado entra na conta do SHA-256 (e é conferido no fim)
            let mut b = vec![0u8; 64 << 10];
            let mut lido = 0u64;
            while lido < desde {
                let m = ((desde - lido).min(b.len() as u64)) as usize;
                let k = f.read(&mut b[..m])?;
                if k == 0 { break; }
                r.h.update(&b[..k]);
                lido += k as u64;
            }
            if lido != desde { return Err(io::Error::other("parte menor que o esperado")); }
            f.set_len(desde)?;
            f.seek(SeekFrom::Start(desde))?;
        }
        r.escrito = desde;
        r.arq = Some(io::BufWriter::with_capacity(256 << 10, f));
        Ok(r)
    }

    pub fn escrever(&mut self, b: &[u8]) -> io::Result<()> {
        if self.escrito + b.len() as u64 > self.c.tam { return Err(io::Error::other("arquivo maior que o anunciado")); }
        self.h.update(b);
        self.escrito += b.len() as u64;
        match self.arq.as_mut() { Some(f) => f.write_all(b), None => { self.mem.extend_from_slice(b); Ok(()) } }
    }

    /// Confere e troca. `ok`: conteúdo em memória (itens especiais) ou None se gravou no disco.
    pub fn fechar(mut self, hash: [u8; 32], antes: &Path) -> io::Result<Option<Vec<u8>>> {
        let certo = self.escrito == self.c.tam && self.h.clone().finalize().as_slice() == hash && self.c.hash.is_none_or(|h| h == hash);
        let Some(arq) = self.arq.take() else {
            return if certo { Ok(Some(std::mem::take(&mut self.mem))) } else { Err(io::Error::other("conteúdo não confere")) };
        };
        let f = arq.into_inner().map_err(|e| e.into_error())?;
        if !certo {
            drop(f);
            let _ = std::fs::remove_file(&self.parte);
            let _ = std::fs::remove_file(&self.meta);
            return Err(io::Error::other("conteúdo não confere (SHA-256)"));
        }
        f.sync_all()?;
        drop(f);
        if self.c.tipo.guarda_antigo() && self.dst.is_file() {
            let b = antes.join(self.c.tipo.nome()).join(&self.c.rel);
            if let Some(d) = b.parent() { let _ = std::fs::create_dir_all(d); }
            if std::fs::rename(&self.dst, &b).is_err() { let _ = std::fs::copy(&self.dst, &b); }
        }
        std::fs::rename(&self.parte, &self.dst)?;
        let _ = std::fs::remove_file(&self.meta);
        if self.c.mtime > 0 {
            let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(self.c.mtime as u64);
            if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&self.dst) { let _ = f.set_modified(t); }
        }
        Ok(None)
    }
}

/// Grava um arquivo pequeno de forma atômica (temporário + rename).
pub fn gravar_atomico(p: &Path, conteudo: &[u8]) -> io::Result<()> { sing_libretro::gravar_atomico(p, conteudo) }

/// Tabelas com caminho de jogo: troca "snes/Jogo.sfc" pelo caminho daqui.
pub fn traduzir_caminhos(l: &Lugar, pastas: &HashMap<usize, PathBuf>, txt: &str) -> String {
    let mut out = String::new();
    for linha in txt.lines() {
        let (c0, resto) = linha.split_once('\t').map(|(a, b)| (a, Some(b))).unwrap_or((linha, None));
        let Some(p) = destino(l, pastas, Tipo::Rom, c0) else { continue };
        out += &p.to_string_lossy();
        if let Some(x) = resto { out.push('\t'); out += x; }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caminhos_seguros() {
        assert!(seguro("snes/Jogo (USA).sfc"));
        assert!(!seguro("../fora"));
        assert!(!seguro("/etc/passwd"));
        assert!(!seguro("snes/../../x"));
        assert!(!seguro("C:/Windows"));
        assert!(!seguro("a\\b"));
        assert!(!seguro(""));
    }

    #[test]
    fn id_do_console_e_pasta_dele() {
        for (i, s) in SYSTEMS.iter().enumerate() { assert_eq!(systems::for_folder(s.id), Some(i), "{}", s.id); }
    }

    #[test]
    fn cue_leva_as_faixas() {
        let d = std::env::temp_dir().join(format!("sing-cue-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        std::fs::write(d.join("j.cue"), "FILE \"j (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\nFILE \"j (Track 2).bin\" BINARY\nFILE \"../fora.bin\" BINARY\n").unwrap();
        std::fs::write(d.join("j (Track 1).bin"), b"a").unwrap();
        std::fs::write(d.join("j (Track 2).bin"), b"b").unwrap();
        let v = arquivos_do_jogo(&d.join("j.cue"));
        assert_eq!(v.len(), 3);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn port_leva_pasta_e_runtime() {
        let d = std::env::temp_dir().join(format!("sing-port-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let ports = d.join("ports");
        std::fs::create_dir_all(ports.join("jogo/conf")).unwrap();
        std::fs::create_dir_all(ports.join("PortMaster/libs")).unwrap();
        std::fs::write(ports.join("Jogo.sh"), "GAMEDIR=\"/$directory/ports/jogo\"\nruntime=\"mono-6.12\"\n").unwrap();
        std::fs::write(ports.join("jogo/conf/a.ini"), b"a").unwrap();
        std::fs::write(ports.join("jogo/jogo.aarch64"), b"b").unwrap();
        std::fs::write(ports.join("PortMaster/libs/mono-6.12.squashfs"), b"c").unwrap();
        std::fs::write(ports.join("PortMaster/libs/outro.squashfs"), b"d").unwrap();
        let script = ports.join("Jogo.sh");
        let mut v = arquivos_do_jogo(&script);
        arquivos_do_port(&script, &mut v);
        let mut rels: Vec<String> = v.iter().filter_map(|p| rel_rom(&d, crate::systems::ports_index(), p)).collect();
        rels.sort();
        assert_eq!(rels, ["ports/Jogo.sh", "ports/PortMaster/libs/mono-6.12.squashfs", "ports/jogo/conf/a.ini", "ports/jogo/jogo.aarch64"]);
        assert!(!ports_compativeis("Windows") && !ports_compativeis("Android"));
        assert_eq!(ports_compativeis("Sing OS"), cfg!(feature = "kms"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rel_da_rom() {
        let r = Path::new("/r");
        let snes = systems::by_id("snes").unwrap();
        assert_eq!(rel_rom(r, snes, Path::new("/r/Super Nintendo/RPG/a.sfc")).unwrap(), "snes/RPG/a.sfc");
        assert_eq!(rel_rom(r, snes, Path::new("/r/a.sfc")).unwrap(), "snes/a.sfc");
    }

    /// Estado de 5 MB mudou mas tem o mesmo tamanho (sempre tem): precisa passar de novo.
    #[test]
    fn estado_grande_do_mesmo_tamanho_passa() {
        let d = std::env::temp_dir().join(format!("sing-estado-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let (novo, velho) = (d.join("novo.state1"), d.join("velho.state1"));
        std::fs::write(&novo, vec![1u8; 5 << 20]).unwrap();
        std::fs::write(&velho, vec![2u8; 5 << 20]).unwrap();
        let it = item_arquivo(Tipo::Estado, "j.state1".into(), &novo).unwrap();
        assert!(it.hash.is_some(), "estado grande foi sem resumo");
        let c = Chegando { tipo: it.tipo, rel: it.rel.clone(), tam: it.tam, mtime: it.mtime, hash: it.hash };
        assert_eq!(falta(&c, &velho), Some(0));
        // aparelho na 0.6.0 manda sem resumo: data diferente também passa
        let c0 = Chegando { hash: None, mtime: mtime(&novo) + 60, ..c.clone() };
        assert_eq!(falta(&c0, &velho), Some(0));
        // ROM grande de mesmo nome e tamanho continua sem passar de novo
        let r = Chegando { tipo: Tipo::Rom, hash: None, ..c };
        assert_eq!(falta(&r, &velho), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn grava_retoma_e_confere() {
        let d = std::env::temp_dir().join(format!("sing-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let dst = d.join("saves/j.srm");
        let conteudo: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let hash: [u8; 32] = Sha256::digest(&conteudo).into();
        let c = Chegando { tipo: Tipo::Save, rel: "j.srm".into(), tam: conteudo.len() as u64, mtime: 1_700_000_000, hash: None };
        assert_eq!(falta(&c, &dst), Some(0));
        // corte no meio
        let mut r = Recebendo::abrir(c.clone(), dst.clone(), 0).unwrap();
        r.escrever(&conteudo[..123_457]).unwrap();
        drop(r);
        assert!(!dst.exists());
        let desde = falta(&c, &dst).unwrap();
        assert_eq!(desde, 123_457);
        let mut r = Recebendo::abrir(c.clone(), dst.clone(), desde).unwrap();
        r.escrever(&conteudo[desde as usize..]).unwrap();
        // já existia um save: vai para a pasta de guardados
        std::fs::write(&dst, b"antigo").unwrap();
        r.fechar(hash, &d.join(ANTES)).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), conteudo);
        assert_eq!(std::fs::read(d.join(ANTES).join("save/j.srm")).unwrap(), b"antigo");
        assert!(!parte_de(&dst).0.exists());
        // conteúdo errado não troca o arquivo
        let mut r = Recebendo::abrir(c.clone(), dst.clone(), 0).unwrap();
        r.escrever(&vec![0u8; conteudo.len()]).unwrap();
        assert!(r.fechar(hash, &d.join(ANTES)).is_err());
        assert_eq!(std::fs::read(&dst).unwrap(), conteudo);
        let _ = std::fs::remove_dir_all(&d);
    }
}
