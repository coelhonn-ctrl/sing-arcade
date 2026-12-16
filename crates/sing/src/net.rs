//! Tarefas de rede em segundo plano: capas reais (acervo libretro-thumbnails, o mesmo do RetroArch,
//! com espelho no GitHub) e núcleos (buildbot do libretro). Uma thread só, com fila: nunca disputa
//! CPU com a interface.
use crate::library::{cover_path, Game, Library};
use crate::systems::{normalize_name, SystemDef, SYSTEMS};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

const THUMBS: &str = "https://thumbnails.libretro.com";
const GH_RAW: &str = "https://raw.githubusercontent.com/libretro-thumbnails";

#[cfg(target_os = "android")]
const BUILDBOT: &str = "https://buildbot.libretro.com/nightly/android/latest/arm64-v8a";
#[cfg(windows)]
const BUILDBOT: &str = "https://buildbot.libretro.com/nightly/windows/x86_64/latest";
#[cfg(all(not(windows), not(target_os = "android"), not(target_arch = "aarch64")))]
const BUILDBOT: &str = "https://buildbot.libretro.com/nightly/linux/x86_64/latest";
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const BUILDBOT: &str = "https://buildbot.libretro.com/nightly/linux/aarch64/latest";

pub fn core_file(id: &str) -> String {
    if cfg!(target_os = "android") { format!("{id}_libretro_android.so") }
    else if cfg!(windows) { format!("{id}_libretro.dll") }
    else { format!("{id}_libretro.so") }
}

#[derive(Default)]
pub struct NetState {
    pub busy: AtomicBool,
    pub progress: AtomicU32, // 0..10000
    pub covers_version: AtomicU32,
    pub core_state: AtomicI32, // 0 nada, 1 baixando, 2 pronto, 3 falhou
    pub covers_runs: AtomicU32,
    pub status: Mutex<String>,
    pub core_id: Mutex<String>,
    pub all_done: AtomicU32,
    pub all_total: AtomicU32,
    pub all_fails: AtomicU32,
    /// conquistas: versão (muda a cada sincronização), contador de avisos e o aviso
    pub ach_ver: AtomicU32,
    pub ach_runs: AtomicU32,
    pub ach_msg: Mutex<String>,
    pub ach_busy: AtomicBool,
    /// atualização do app: 0 nada, 1 conferindo, 2 baixando, 3 em dia, 4 instalada (Windows),
    /// 5 pronta para instalar (Android/Sing OS), 6 erro, 8 Release sem arquivo daqui,
    /// 9 versão nova à espera da decisão (`upd_offer`)
    pub upd_state: AtomicU32,
    pub upd_progress: AtomicU32,
    /// muda a cada conferência que terminou (a central mostra o aviso uma vez)
    pub upd_runs: AtomicU32,
    pub upd_msg: Mutex<String>,
    pub upd_file: Mutex<Option<PathBuf>>,
    pub upd_offer: Mutex<Option<crate::update::Oferta>>,
    /// emulador externo recém-baixado: pasta (PC) ou APK (Android, a central abre o instalador)
    pub ext_pronto: Mutex<Option<PathBuf>>,
    cancel: AtomicBool,
}

enum Job { Covers { sys: Option<usize>, force: bool }, Core(String), CoreAll(Vec<String>), Cheevos(PathBuf), Login(String, String, PathBuf), Update(bool), UpdateInstall }

pub struct Net {
    pub st: Arc<NetState>,
    tx: Sender<Job>,
}

pub struct NetCtx { pub data: PathBuf, pub bundled: PathBuf, pub user: PathBuf, pub lib: Arc<Library> }

/// Caminho do núcleo instalado (o baixado tem prioridade: serve de atualização).
/// Núcleos que o buildbot não publica para esta plataforma (não adianta oferecer download).
pub fn core_available(id: &str) -> bool {
    if cfg!(target_os = "android") { !matches!(id, "kronos" | "azahar") } else if cfg!(windows) { id != "yabasanshiro" } else { true }
}

pub fn core_path(data: &Path, bundled: &Path, id: &str) -> Option<PathBuf> {
    let f = core_file(id);
    let dl = data.join("nucleos").join(&f);
    if dl.is_file() { return Some(dl); }
    let b = if cfg!(target_os = "android") { bundled.join(format!("lib{f}")) } else { bundled.join(&f) };
    if b.is_file() { return Some(b); }
    #[cfg(all(target_os = "linux", not(target_os = "android")))]
    {
        // testes no Linux: núcleos instalados pelo sistema (apt install libretro-*)
        let sys = Path::new(if cfg!(target_arch = "aarch64") { "/usr/lib/aarch64-linux-gnu/libretro" } else { "/usr/lib/x86_64-linux-gnu/libretro" }).join(&f);
        if sys.is_file() { return Some(sys); }
    }
    None
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .timeout_global(Some(std::time::Duration::from_secs(120)))
        .user_agent(concat!("Sing-Arcade/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn fetch_text(a: &ureq::Agent, url: &str, max: u64) -> Option<String> {
    let mut r = a.get(url).call().ok()?;
    r.body_mut().with_config().limit(max).read_to_string().ok()
}

fn download(a: &ureq::Agent, url: &str, dest: &Path, st: Option<&NetState>) -> bool {
    use std::io::{Read, Write};
    let Ok(mut r) = a.get(url).call() else { return false };
    let total = r.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let tmp = dest.with_extension("part");
    if let Some(p) = dest.parent() { let _ = std::fs::create_dir_all(p); }
    let Ok(mut f) = std::fs::File::create(&tmp) else { return false };
    let mut rd = r.body_mut().with_config().limit(512 << 20).reader();
    let mut buf = vec![0u8; 65536];
    let mut done = 0u64;
    loop {
        if st.is_some_and(|s| s.cancel.load(Ordering::Relaxed)) { let _ = std::fs::remove_file(&tmp); return false; }
        match rd.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if f.write_all(&buf[..n]).is_err() { let _ = std::fs::remove_file(&tmp); return false; }
                done += n as u64;
                if let (Some(s), true) = (st, total > 0) { s.progress.store((done * 10000 / total) as u32, Ordering::Relaxed); }
            }
            Err(_) => { let _ = std::fs::remove_file(&tmp); return false; }
        }
    }
    drop(f);
    std::fs::rename(&tmp, dest).is_ok()
}

fn install_core(a: &ureq::Agent, ctx: &NetCtx, st: &NetState, id: &str) -> bool {
    let f = core_file(id);
    let dir = ctx.data.join("nucleos");
    let _ = std::fs::create_dir_all(&dir);
    let zip = dir.join(format!("{id}.zip"));
    st.progress.store(0, Ordering::Relaxed);
    if !download(a, &format!("{BUILDBOT}/{f}.zip"), &zip, Some(st)) { return false; }
    let ok = (|| -> Option<()> {
        let mut za = zip::ZipArchive::new(std::fs::File::open(&zip).ok()?).ok()?;
        for i in 0..za.len() {
            let mut e = za.by_index(i).ok()?;
            if !e.name().ends_with(&f) && !e.name().contains(".so") && !e.name().contains(".dll") { continue; }
            let tmp = dir.join(format!("{f}.tmp"));
            let mut out = std::fs::File::create(&tmp).ok()?;
            std::io::copy(&mut e, &mut out).ok()?;
            std::fs::rename(tmp, dir.join(&f)).ok()?;
            return Some(());
        }
        None
    })().is_some();
    let _ = std::fs::remove_file(zip);
    ok
}

fn sha256_arquivo(p: &Path) -> Option<String> {
    use sha2::Digest;
    use std::io::Read;
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        match f.read(&mut buf) { Ok(0) => break, Ok(n) => h.update(&buf[..n]), Err(_) => return None }
    }
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Emulador externo: acha o arquivo certo no Release oficial, baixa (conferindo o sha256 quando
/// o servidor informa) e põe no lugar. No Android devolve o APK, que a central entrega ao instalador.
fn install_externo(a: &ureq::Agent, ctx: &NetCtx, st: &NetState, e: &crate::externos::Externo) -> Result<PathBuf, String> {
    let pk = e.pacote().ok_or_else(|| format!("o {} não tem download automático aqui", e.nome))?;
    let js = fetch_text(a, &crate::externos::url_releases(pk), 4 << 20).ok_or("sem resposta do servidor do emulador")?;
    let js: serde_json::Value = serde_json::from_str(&js).map_err(|_| "resposta estranha do servidor do emulador".to_string())?;
    let arq = crate::externos::escolher(pk, &js).ok_or_else(|| format!("o Release do {} não tem arquivo para este aparelho", e.nome))?;
    let dir = ctx.data.join("emuladores");
    let _ = std::fs::create_dir_all(&dir);
    let tmp = dir.join(format!("{}.baixando", e.id));
    st.progress.store(0, Ordering::Relaxed);
    if !download(a, &arq.url, &tmp, Some(st)) { return Err("o download falhou".into()); }
    if let Some(sha) = &arq.sha256 {
        let ok = sha256_arquivo(&tmp).is_some_and(|h| h == *sha);
        if !ok { let _ = std::fs::remove_file(&tmp); return Err("o arquivo baixado não confere (sha256)".into()); }
    }
    if arq.tam > 0 && std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0) != arq.tam {
        let _ = std::fs::remove_file(&tmp);
        return Err("download incompleto".into());
    }
    *st.status.lock().unwrap() = format!("Instalando o {}", e.nome);
    let r = crate::externos::preparar(&ctx.data, e, &tmp, &arq.nome);
    let _ = std::fs::remove_file(&tmp);
    r
}

// ---------- capas ----------

/// "Legend of Zelda, The - A Link to the Past (USA)" e "The Legend of Zelda: A Link to the Past" viram a mesma chave.
pub fn title_key(name: &str) -> String {
    let mut s = String::new();
    let mut depth = 0;
    for ch in name.chars() {
        match ch {
            '(' | '[' => { depth += 1; continue; }
            ')' | ']' => { if depth > 0 { depth -= 1; } continue; }
            _ => {}
        }
        if depth > 0 { continue; }
        if ch == '&' { s += " and "; continue; }
        s.push(if ch == '_' { ' ' } else { ch });
    }
    if let Some(i) = s.rfind('.') {
        let tail = &s[i + 1..];
        if (2..=4).contains(&tail.len()) && tail.chars().all(|c| c.is_ascii_alphanumeric()) { s.truncate(i); }
    }
    let mut s = s.to_lowercase();
    for art in [", the", ", a", ", an"] {
        if let Some(i) = s.find(art) {
            let nx = s[i + art.len()..].chars().next();
            if nx.is_some_and(|c| c.is_alphabetic()) { continue; }
            s = format!("{} {}{}", &art[2..], &s[..i], &s[i + art.len()..]);
            break;
        }
    }
    // remove a palavra "the"
    let words: Vec<&str> = s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && *w != "the").collect();
    normalize_name(&words.join(" "))
}

fn words(s: &str) -> Vec<String> {
    let mut s2 = String::new();
    let mut depth = 0;
    for ch in s.chars() {
        match ch { '(' | '[' => depth += 1, ')' | ']' => { if depth > 0 { depth -= 1 } } _ if depth == 0 => s2.push(ch), _ => {} }
    }
    s2.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && *w != "the").map(normalize_name).collect()
}

fn word_sim(a: &[String], b: &[String]) -> f32 {
    if a.is_empty() || b.is_empty() { return 0.0; }
    let common = a.iter().filter(|w| b.contains(w)).count();
    common as f32 / (a.len() + b.len() - common) as f32
}

const REGIONS: [&str; 5] = ["usa", "world", "brazil", "europe", "japan"];
fn region_rank(name: &str, pref: &str) -> i32 {
    let low = name.to_lowercase();
    let want = pref.to_lowercase();
    if !want.is_empty() && low.contains(&want) { return 0; }
    for (i, r) in REGIONS.iter().enumerate() {
        if low.contains(&format!("({r}")) || low.contains(&format!(", {r}")) { return i as i32 + 1; }
    }
    9
}
fn penalty(n: &str) -> i32 {
    let low = n.to_lowercase();
    let mut p = 0;
    if ["beta", "demo", "proto", "sample", "kiosk"].iter().any(|w| low.contains(w)) { p += 10; }
    if low.contains("(rev") { p += 1; }
    p
}

fn thumb_name(s: &str) -> String { s.chars().map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c }).collect() }

fn url_encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { o.push(b as char); } else { o += &format!("%{b:02X}"); }
    }
    o
}
fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) { o.push(v); i += 3; continue; }
        }
        if s[i..].starts_with("&amp;") { o.push(b'&'); i += 5; continue; }
        o.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&o).into_owned()
}

/// Lista de capas de um console (cache de 14 dias). kind: "Named_Boxarts" ou "Named_Snaps".
fn get_list(a: &ureq::Agent, data: &Path, s: &SystemDef, kind: &str) -> Vec<String> {
    let dir = data.join("capas").join("_listas");
    let _ = std::fs::create_dir_all(&dir);
    let cache = dir.join(format!("{}-{kind}.txt", s.id));
    if let Ok(md) = std::fs::metadata(&cache) {
        let fresh = md.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|e| e.as_secs() < 14 * 86400);
        if fresh {
            if let Ok(t) = std::fs::read_to_string(&cache) {
                let v: Vec<String> = t.lines().filter(|l| !l.is_empty()).map(String::from).collect();
                if !v.is_empty() { return v; }
            }
        }
    }
    let mut v = Vec::new();
    if let Some(html) = fetch_text(a, &format!("{THUMBS}/{}/{kind}/", url_encode(s.thumbs)), 16 << 20) {
        for part in html.split("href=\"").skip(1) {
            let Some(e) = part.find('"') else { continue };
            let h = &part[..e];
            if h.len() > 4 && h.to_ascii_lowercase().ends_with(".png") && !h.starts_with('?') && !h.starts_with('/') {
                v.push(url_decode(&h[..h.len() - 4]));
            }
        }
    }
    if !v.is_empty() { let _ = std::fs::write(&cache, v.join("\n")); }
    v
}

fn best_match<'a>(g: &Game, l: &'a [String]) -> Option<&'a str> {
    let exact = thumb_name(&g.base);
    if let Some(n) = l.iter().find(|n| **n == exact) { return Some(n); }
    let key = title_key(&g.base);
    if key.is_empty() { return None; }
    let mut best: Option<&str> = None;
    let mut best_score = i32::MAX;
    for n in l {
        if title_key(n) != key { continue; }
        let sc = region_rank(n, &g.region) * 100 + penalty(n) * 10 + n.len() as i32 / 8;
        if sc < best_score { best_score = sc; best = Some(n); }
    }
    if best.is_some() { return best; }
    // sem nome igual: aceita o mais parecido se as palavras baterem quase todas
    let gw = words(&g.base);
    let mut best_sim = 0.0f32;
    for n in l {
        let sim = word_sim(&gw, &words(n));
        let sc = region_rank(n, &g.region) * 100 + penalty(n) * 10;
        if sim > best_sim + 0.001 || (sim > best_sim - 0.001 && best.is_some() && sc < best_score) { best_sim = sim; best_score = sc; best = Some(n); }
    }
    if best_sim >= 0.8 { best } else { None }
}

fn fetch_png(a: &ureq::Agent, st: &NetState, s: &SystemDef, kind: &str, name: &str, dest: &Path) -> bool {
    let nm = url_encode(name);
    let ok = download(a, &format!("{THUMBS}/{}/{kind}/{nm}.png", url_encode(s.thumbs)), dest, Some(st))
        || download(a, &format!("{GH_RAW}/{}/master/{kind}/{nm}.png", url_encode(&s.thumbs.replace(' ', "_"))), dest, Some(st));
    if !ok { return false; }
    let good = std::fs::read(dest).map(|d| d.len() > 8 && d[0] == 0x89 && d[1] == b'P').unwrap_or(false);
    if !good { let _ = std::fs::remove_file(dest); }
    good
}

/// Capa vertical de um jogo da Steam que a própria Steam ainda não guardou no PC (vem da loja).
fn steam_cover(a: &ureq::Agent, st: &NetState, data: &Path, g: &Game) -> bool {
    let p = cover_path(data, g, false);
    if !g.base.bytes().all(|c| c.is_ascii_digit()) { return false; }
    let tmp = p.with_extension("jpg.parte");
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    let url = format!("https://shared.steamstatic.com/store_item_assets/steam/apps/{}/library_600x900.jpg", g.base);
    let ok = download(a, &url, &tmp, Some(st)) && std::fs::read(&tmp).is_ok_and(|d| crate::img::jpeg_to_png(&d, &p, 320, 480));
    // sem marca de "não tem": sem internet ou com a loja fora do ar, a próxima busca tenta de novo
    let _ = std::fs::remove_file(&tmp);
    ok
}

fn covers_for(a: &ureq::Agent, ctx: &NetCtx, st: &NetState, sys: Option<usize>, force: bool) -> String {
    let (mut total, mut found, mut missing, mut offline) = (0, 0, 0, false);
    for (si, s) in SYSTEMS.iter().enumerate() {
        if sys.is_some_and(|x| x != si) { continue; }
        // ports: a capa vem da pasta do próprio port; Steam: da loja; GOG, Epic e apps do celular: ícone/sem capa
        if s.thumbs.is_empty() && s.id != "steam" { continue; }
        let todo: Vec<Game> = {
            let d = ctx.lib.data.lock().unwrap();
            d.games.iter().filter(|g| g.sys == si && g.present).filter(|g| {
                let p = cover_path(&ctx.data, g, false);
                if p.is_file() { return false; }
                let none = p.with_extension("png.nada");
                let recent = std::fs::metadata(&none).ok().and_then(|m| m.modified().ok()).and_then(|m| m.elapsed().ok()).is_some_and(|e| e.as_secs() < 7 * 86400);
                force || !recent
            }).cloned().collect()
        };
        if todo.is_empty() { continue; }
        *st.status.lock().unwrap() = format!("Capas de {}", s.name);
        if s.id == "steam" {
            total += todo.len();
            for g in &todo {
                if st.cancel.load(Ordering::Relaxed) { break; }
                if steam_cover(a, st, &ctx.data, g) { found += 1; } else { missing += 1; }
                st.covers_version.fetch_add(1, Ordering::Release);
            }
            continue;
        }
        let box_l = get_list(a, &ctx.data, s, "Named_Boxarts");
        let snap_l = if box_l.is_empty() { Vec::new() } else { get_list(a, &ctx.data, s, "Named_Snaps") };
        total += todo.len();
        for g in &todo {
            if st.cancel.load(Ordering::Relaxed) { break; }
            let p = cover_path(&ctx.data, g, false);
            let ps = cover_path(&ctx.data, g, true);
            let mut got = false;
            if !box_l.is_empty() {
                if let Some(m) = best_match(g, &box_l) { got = fetch_png(a, st, s, "Named_Boxarts", m, &p); }
            } else {
                // sem lista (servidor fora do ar): tenta os nomes mais prováveis
                let t = thumb_name(&g.title);
                for n in [thumb_name(&g.base), format!("{t} (USA)"), format!("{t} (World)"), format!("{t} (Europe)")] {
                    if fetch_png(a, st, s, "Named_Boxarts", &n, &p) { got = true; break; }
                }
            }
            if !snap_l.is_empty() { if let Some(m) = best_match(g, &snap_l) { fetch_png(a, st, s, "Named_Snaps", m, &ps); } }
            if got { found += 1; }
            else if !box_l.is_empty() { let _ = std::fs::write(p.with_extension("png.nada"), b""); missing += 1; }
            else { offline = true; }
            st.covers_version.fetch_add(1, Ordering::Release);
        }
    }
    let pl = |n: usize| if n == 1 { "" } else { "s" };
    if total == 0 { "Todos os jogos já têm capa".into() }
    else if offline && found == 0 { "Sem conexão com o servidor de capas".into() }
    else if missing > 0 { format!("{found} capa{} baixada{} · {missing} jogo{} sem capa no acervo", pl(found), pl(found), pl(missing)) }
    else { format!("{found} capa{} baixada{}", pl(found), pl(found)) }
}

impl Net {
    pub fn start(ctx: NetCtx) -> Net {
        let st = Arc::new(NetState::default());
        let (tx, rx) = channel::<Job>();
        let st2 = st.clone();
        let _ = std::thread::Builder::new().name("rede".into()).stack_size(512 * 1024).spawn(move || {
            let a = agent();
            while let Ok(job) = rx.recv() {
                st2.busy.store(true, Ordering::Release);
                st2.cancel.store(false, Ordering::Relaxed);
                match job {
                    Job::Covers { sys, force } => {
                        let m = covers_for(&a, &ctx, &st2, sys, force);
                        *st2.status.lock().unwrap() = m;
                        if force { st2.covers_runs.fetch_add(1, Ordering::Release); }
                    }
                    Job::Cheevos(pd) => {
                        let m = cheevos_sync(&ctx, &st2, &pd);
                        *st2.ach_msg.lock().unwrap() = m;
                        st2.ach_runs.fetch_add(1, Ordering::Release);
                    }
                    Job::Login(u, pw, pd) => {
                        st2.ach_busy.store(true, Ordering::Release);
                        let m = match crate::cheevos::login(&u, &pw) {
                            Ok(acc) => {
                                crate::cheevos::save_account(&pd, &acc);
                                let _ = cheevos_sync(&ctx, &st2, &pd);
                                format!("Conectado como {}", acc.user)
                            }
                            Err(e) => format!("Não deu para entrar: {e}"),
                        };
                        *st2.ach_msg.lock().unwrap() = m;
                        st2.ach_runs.fetch_add(1, Ordering::Release);
                    }
                    job @ (Job::Update(_) | Job::UpdateInstall) => {
                        use crate::update::Fim;
                        st2.upd_state.store(1, Ordering::Release);
                        st2.upd_progress.store(0, Ordering::Relaxed);
                        let fim = match job {
                            Job::Update(force) => {
                                let auto = ctx.lib.data.lock().unwrap().set.auto_update;
                                crate::update::conferir(&a, &ctx.data, &ctx.user, &ctx.bundled, force, auto, &st2.upd_progress, &st2.cancel)
                            }
                            _ => match st2.upd_offer.lock().unwrap().clone() {
                                Some(of) => crate::update::instalar(&a, &ctx.data, &ctx.user, &of, &st2.upd_progress, &st2.cancel),
                                None => Fim::Cedo,
                            },
                        };
                        let (k, m) = match fim {
                            Fim::Cedo => (0, String::new()),
                            Fim::EmDia => (3, format!("Sing Arcade {} é a mais nova", crate::update::VERSAO)),
                            Fim::SemArquivo(v) => (8, format!("A versão {v} saiu, mas ainda sem pacote para este aparelho")),
                            Fim::Instalada(v) => (4, format!("Sing Arcade {v} instalada. Vale na próxima vez que a central abrir")),
                            Fim::Pronta(v, f) => {
                                *st2.upd_file.lock().unwrap() = Some(f);
                                (5, if cfg!(feature = "kms") { format!("Sing OS {v} baixado. Instala sozinho quando você ligar de novo") } else { format!("Sing Arcade {v} baixada. Toque em Instalar") })
                            }
                            Fim::Disponivel(of) => {
                                let m = format!("Sing Arcade {} disponível", of.ver);
                                *st2.upd_offer.lock().unwrap() = Some(of);
                                (9, m)
                            }
                            Fim::Erro(e) => (6, format!("Atualização: {e}")),
                        };
                        st2.upd_state.store(k, Ordering::Release);
                        *st2.upd_msg.lock().unwrap() = m;
                        if k != 0 { st2.upd_runs.fetch_add(1, Ordering::Release); }
                    }
                    Job::CoreAll(ids) => {
                        st2.core_state.store(1, Ordering::Release);
                        let (n, mut fails) = (ids.len(), 0);
                        st2.all_total.store(n as u32, Ordering::Release);
                        st2.all_fails.store(0, Ordering::Release);
                        for (i, id) in ids.iter().enumerate() {
                            st2.all_done.store(i as u32, Ordering::Release);
                            if st2.cancel.load(Ordering::Relaxed) { break; }
                            *st2.core_id.lock().unwrap() = id.clone();
                            *st2.status.lock().unwrap() = format!("Baixando {}/{n}: {id}", i + 1);
                            if !install_core(&a, &ctx, &st2, id) { fails += 1; st2.all_fails.store(fails as u32, Ordering::Release); }
                        }
                        if !st2.cancel.load(Ordering::Relaxed) { st2.all_done.store(n as u32, Ordering::Release); }
                        st2.core_state.store(2, Ordering::Release);
                        *st2.status.lock().unwrap() = if fails == 0 { format!("{n} núcleos instalados") } else { format!("{} de {n} núcleos instalados ({fails} falharam)", n - fails) };
                    }
                    Job::Core(id) if crate::externos::e_externo(&id) => {
                        *st2.core_id.lock().unwrap() = id.clone();
                        st2.core_state.store(1, Ordering::Release);
                        let r = match crate::externos::por_id(&id) {
                            Some(e) => { *st2.status.lock().unwrap() = format!("Baixando o {}", e.nome); install_externo(&a, &ctx, &st2, e).map(|p| (e, p)) }
                            None => Err("emulador desconhecido".into()),
                        };
                        let ok = r.is_ok();
                        *st2.status.lock().unwrap() = match r {
                            Ok((e, p)) => { *st2.ext_pronto.lock().unwrap() = Some(p); format!("{} pronto", e.nome) }
                            Err(m) => format!("Não deu: {m}"),
                        };
                        st2.core_state.store(if ok { 2 } else { 3 }, Ordering::Release);
                    }
                    Job::Core(id) => {
                        *st2.core_id.lock().unwrap() = id.clone();
                        st2.core_state.store(1, Ordering::Release);
                        *st2.status.lock().unwrap() = format!("Baixando o núcleo {id}");
                        let ok = install_core(&a, &ctx, &st2, &id);
                        st2.core_state.store(if ok { 2 } else { 3 }, Ordering::Release);
                        *st2.status.lock().unwrap() = if ok { format!("Núcleo {id} instalado") } else { format!("Não deu para baixar o núcleo {id}") };
                    }
                }
                st2.busy.store(false, Ordering::Release);
            }
        });
        Net { st, tx }
    }
    pub fn covers(&self, sys: Option<usize>) { let _ = self.tx.send(Job::Covers { sys, force: false }); }
    pub fn covers_now(&self) { let _ = self.tx.send(Job::Covers { sys: None, force: true }); }
    pub fn core(&self, id: &str) {
        self.st.core_state.store(1, Ordering::Release);
        *self.st.core_id.lock().unwrap() = id.into();
        let _ = self.tx.send(Job::Core(id.into()));
    }
    pub fn core_all(&self, ids: Vec<String>) {
        self.st.core_state.store(1, Ordering::Release);
        self.st.all_done.store(0, Ordering::Release);
        self.st.all_total.store(ids.len() as u32, Ordering::Release);
        let _ = self.tx.send(Job::CoreAll(ids));
    }
    /// `pd` = pasta de dados do perfil em uso.
    pub fn cheevos(&self, pd: &Path) { let _ = self.tx.send(Job::Cheevos(pd.to_path_buf())); }
    pub fn login(&self, user: String, pass: String, pd: &Path) { let _ = self.tx.send(Job::Login(user, pass, pd.to_path_buf())); }
    /// Confere o Release mais novo do GitHub (sozinho no máximo a cada poucas horas; `force` = agora).
    pub fn update(&self, force: bool) {
        if force { self.st.upd_state.store(1, Ordering::Release); }
        // Sing OS: o Wi-Fi (adaptador USB) costuma conectar depois que a central abre. Sem rede
        // ainda, uma thread pequena espera o DNS aparecer (até 10 min) e só então pede a conferência.
        #[cfg(feature = "kms")]
        if !force && !kms_tem_rede() {
            let tx = self.tx.clone();
            let _ = std::thread::Builder::new().name("espera-rede".into()).stack_size(64 * 1024).spawn(move || {
                for _ in 0..40 {
                    std::thread::sleep(std::time::Duration::from_secs(15));
                    if kms_tem_rede() { let _ = tx.send(Job::Update(false)); return; }
                }
            });
            return;
        }
        let _ = self.tx.send(Job::Update(force));
    }
    /// Baixa e aplica a versão que a pessoa aceitou (a da última oferta).
    pub fn update_install(&self) {
        self.st.upd_state.store(1, Ordering::Release);
        let _ = self.tx.send(Job::UpdateInstall);
    }
    pub fn cancel(&self) { self.st.cancel.store(true, Ordering::Relaxed); }
}

/// Sincroniza as conquistas; devolve um aviso curto (vazio quando não há nada a contar).
fn cheevos_sync(ctx: &NetCtx, st: &NetState, pd: &Path) -> String {
    st.ach_busy.store(true, Ordering::Release);
    let games: Vec<(String, &'static str)> = {
        let d = ctx.lib.data.lock().unwrap();
        d.games.iter().filter(|g| g.present).map(|g| (g.path.clone(), crate::systems::SYSTEMS[g.sys].id)).collect()
    };
    let cdir = crate::cheevos::dir(pd);
    let rep = crate::cheevos::sync(pd, &cdir, &games, &|m: &str| { *st.status.lock().unwrap() = m.to_string(); });
    st.ach_busy.store(false, Ordering::Release);
    st.ach_ver.fetch_add(1, Ordering::Release);
    let mut parts = Vec::new();
    if rep.sent > 0 { parts.push(format!("{} conquista{} feita{} sem internet enviada{}", rep.sent, pl(rep.sent), pl(rep.sent), pl(rep.sent))); }
    if rep.pulled > 0 { parts.push(format!("{} conquista{} trazida{} da sua conta", rep.pulled, pl(rep.pulled), pl(rep.pulled))); }
    parts.join(" · ")
}

/// Sing OS: o iwd escreve o DNS em /run/resolv.conf quando o Wi-Fi conecta.
#[cfg(feature = "kms")]
fn kms_tem_rede() -> bool {
    std::fs::read_to_string("/run/resolv.conf").is_ok_and(|t| t.lines().any(|l| l.trim_start().starts_with("nameserver")))
}

fn pl(n: u32) -> &'static str { if n == 1 { "" } else { "s" } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chaves() {
        assert_eq!(title_key("Legend of Zelda, The - A Link to the Past (USA)"), title_key("The Legend of Zelda: A Link to the Past"));
        let a = words("God of War Chains of Olympus");
        let b = words("God of War - Chains of Olympus (USA)");
        assert!(word_sim(&a, &b) >= 0.8);
    }
}
