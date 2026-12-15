//! Conquistas: RetroAchievements (com conta) e as próprias da Sing Arcade (sem conta).
//!
//! Guarda só o que precisa para funcionar sem internet (pedido do Coelho):
//!   conquistas/conta.txt          usuário e token (a senha nunca é guardada)
//!   conquistas/jogos/<hash>.txt   regras das conquistas de cada jogo da biblioteca
//!   conquistas/desbloqueios.txt   o que você desbloqueou; as linhas com 0 no fim esperam envio
//!   conquistas/hashes.txt         hash já calculado de cada arquivo (evita reler jogos grandes)
//! Com internet, `sync` manda a fila, traz o que a conta já tem no site e busca as regras dos jogos novos.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const SING: &str = "sing";
const HOST: &str = "https://retroachievements.org/dorequest.php";
const BADGES: &str = "https://media.retroachievements.org/Badge/";

/// Console no RetroAchievements para cada sistema da central (0 = sem conquistas).
pub fn ra_console(sys_id: &str) -> u32 {
    match sys_id {
        "md" => 1, "n64" => 2, "snes" => 3, "gb" => 4, "gba" => 5, "gbc" => 6, "nes" => 7, "pce" => 8,
        "segacd" => 9, "32x" => 10, "sms" => 11, "ps1" => 12, "lynx" => 13, "ngp" => 14, "gg" => 15,
        "gc" => 16, "jaguar" => 17, "nds" => 18, "wii" => 19, "ps2" => 21, "o2" => 23, "pokemini" => 24,
        "a2600" => 25, "dos" => 26, "arcade" => 27, "vb" => 28, "msx" => 29, "c64" => 30, "sg1000" => 33,
        "amiga" => 35, "atarist" => 36, "cpc" => 37, "saturn" => 39, "dc" => 40, "psp" => 41, "3do" => 43,
        "coleco" => 44, "intv" => 45, "vectrex" => 46, "pc98" => 48, "pcfx" => 49, "a5200" => 50,
        "a7800" => 51, "wswan" => 53, "neocd" => 56, "zx" => 59, "3ds" => 62, "supervision" => 63,
        "pcecd" => 76, "sgfx" => 8,
        _ => 0,
    }
}

/// Faixa da medalha pelo valor em pontos (como no design: bronze, prata, ouro, lendária).
pub fn tier(points: u32) -> u8 {
    match points { 0..=4 => 0, 5..=9 => 1, 10..=24 => 2, _ => 3 }
}

pub fn dir(data: &Path) -> PathBuf { data.join("conquistas") }

// ---------- conta ----------

#[derive(Clone, Debug, PartialEq)]
pub struct Account { pub user: String, pub token: String }

pub fn load_account(data: &Path) -> Option<Account> {
    let t = std::fs::read_to_string(dir(data).join("conta.txt")).ok()?;
    let mut l = t.lines();
    let (user, token) = (l.next()?.trim().to_string(), l.next()?.trim().to_string());
    (!user.is_empty() && !token.is_empty()).then_some(Account { user, token })
}

pub fn save_account(data: &Path, a: &Account) {
    let d = dir(data);
    let _ = std::fs::create_dir_all(&d);
    let f = d.join("conta.txt");
    let _ = sing_libretro::gravar_atomico(&f, format!("{}\n{}\n", a.user, a.token).as_bytes());
    // o token dá acesso à conta: só este usuário do sistema lê
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)); }
}

/// Sai da conta. As regras guardadas e o que ainda não foi enviado ficam (voltam a subir no próximo login).
pub fn logout(data: &Path) { let _ = std::fs::remove_file(dir(data).join("conta.txt")); }

// ---------- regras de cada jogo ----------

#[derive(Clone, Debug, Default)]
pub struct Ach { pub id: u32, pub points: u32, pub badge: String, pub title: String, pub desc: String, pub memaddr: String }

#[derive(Clone, Debug, Default)]
pub struct GameDefs { pub game_id: u32, pub title: String, pub achs: Vec<Ach> }

fn clean(s: &str) -> String { s.replace(['\t', '\n', '\r'], " ") }

fn game_file(data: &Path, hash: &str) -> PathBuf { dir(data).join("jogos").join(format!("{hash}.txt")) }

pub fn load_game(data: &Path, hash: &str) -> Option<GameDefs> {
    let t = std::fs::read_to_string(game_file(data, hash)).ok()?;
    let mut g = GameDefs::default();
    for line in t.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f.first() {
            Some(&"G") if f.len() >= 3 => { g.game_id = f[1].parse().unwrap_or(0); g.title = f[2].into(); }
            Some(&"A") if f.len() >= 7 => g.achs.push(Ach {
                id: f[1].parse().unwrap_or(0), points: f[2].parse().unwrap_or(0), badge: f[3].into(),
                title: f[4].into(), desc: f[5].into(), memaddr: f[6].into(),
            }),
            _ => {}
        }
    }
    Some(g)
}

fn save_game(data: &Path, hash: &str, g: &GameDefs) {
    let p = game_file(data, hash);
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    let mut s = format!("G\t{}\t{}\n", g.game_id, clean(&g.title));
    for a in &g.achs {
        s += &format!("A\t{}\t{}\t{}\t{}\t{}\t{}\n", a.id, a.points, clean(&a.badge), clean(&a.title), clean(&a.desc), clean(&a.memaddr));
    }
    let _ = std::fs::write(p, s);
}

// ---------- desbloqueios ----------

#[derive(Clone, Debug, PartialEq)]
pub struct Unlock { pub key: String, pub id: String, pub when: i64, pub synced: bool }

fn unlocks_file(data: &Path) -> PathBuf { dir(data).join("desbloqueios.txt") }

pub fn load_unlocks(data: &Path) -> Vec<Unlock> {
    let Ok(t) = std::fs::read_to_string(unlocks_file(data)) else { return Vec::new() };
    let mut v: Vec<Unlock> = Vec::new();
    for line in t.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 4 { continue; }
        let u = Unlock { key: f[0].into(), id: f[1].into(), when: f[2].parse().unwrap_or(0), synced: f[3] == "1" };
        // a mesma conquista pode aparecer duas vezes (pendente e depois enviada): vale a última
        if let Some(o) = v.iter_mut().find(|o| o.key == u.key && o.id == u.id) { o.synced |= u.synced; } else { v.push(u); }
    }
    v
}

pub fn append_unlock(data: &Path, u: &Unlock) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(dir(data));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(unlocks_file(data)) {
        let _ = writeln!(f, "{}\t{}\t{}\t{}", u.key, u.id, u.when, if u.synced { 1 } else { 0 });
    }
}

fn save_unlocks(data: &Path, v: &[Unlock]) {
    let mut s = String::new();
    for u in v { s += &format!("{}\t{}\t{}\t{}\n", u.key, u.id, u.when, if u.synced { 1 } else { 0 }); }
    let _ = sing_libretro::gravar_atomico(&unlocks_file(data), s.as_bytes());
}

// ---------- hash do jogo ----------

/// Hash de um arquivo do jogo (arquivo solto ou primeiro arquivo dentro de um .zip).
pub fn hash_path(console: u32, path: &str) -> Option<String> {
    if console == 0 { return None; }
    let lower = path.to_ascii_lowercase();
    // arcade e DOS reconhecem pelo nome do .zip; os demais pelo conteúdo
    if lower.ends_with(".zip") && console != 27 && console != 26 {
        let f = std::fs::File::open(path).ok()?;
        let mut z = zip::ZipArchive::new(f).ok()?;
        let mut best: Option<(usize, u64)> = None;
        for i in 0..z.len() {
            let Ok(e) = z.by_index(i) else { continue };
            if e.is_dir() || e.size() > (64 << 20) { continue; }
            if best.map_or(true, |(_, sz)| sz < e.size()) { best = Some((i, e.size())); }
        }
        let best = best.map(|b| b.0);
        let mut e = z.by_index(best?).ok()?;
        let mut buf = Vec::with_capacity(e.size() as usize);
        std::io::Read::read_to_end(&mut e, &mut buf).ok()?;
        return sing_cheevos::hash_buf(console, &buf);
    }
    sing_cheevos::hash_file(console, path)
}

struct HashCache { map: HashMap<String, (u64, i64, String)>, dirty: bool }

impl HashCache {
    fn load(data: &Path) -> HashCache {
        let mut map = HashMap::new();
        if let Ok(t) = std::fs::read_to_string(dir(data).join("hashes.txt")) {
            for l in t.lines() {
                let f: Vec<&str> = l.split('\t').collect();
                if f.len() == 4 { map.insert(f[0].to_string(), (f[1].parse().unwrap_or(0), f[2].parse().unwrap_or(0), f[3].to_string())); }
            }
        }
        HashCache { map, dirty: false }
    }
    fn get(&mut self, console: u32, path: &str) -> Option<String> {
        let md = std::fs::metadata(path).ok()?;
        let mt = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
        if let Some((s, m, h)) = self.map.get(path) { if *s == md.len() && *m == mt { return (!h.is_empty()).then(|| h.clone()); } }
        let h = hash_path(console, path).unwrap_or_default();
        self.map.insert(path.into(), (md.len(), mt, h.clone()));
        self.dirty = true;
        (!h.is_empty()).then_some(h)
    }
    fn save(&self, data: &Path, keep: &HashSet<String>) {
        if !self.dirty && self.map.keys().all(|k| keep.contains(k)) { return; }
        let mut s = String::new();
        for (p, (sz, mt, h)) in &self.map { if keep.contains(p) { s += &format!("{}\t{sz}\t{mt}\t{h}\n", clean(p)); } }
        let _ = std::fs::create_dir_all(dir(data));
        let _ = std::fs::write(dir(data).join("hashes.txt"), s);
    }
}

/// Hash de um jogo da biblioteca usando o que já foi calculado antes.
pub fn cached_hash(data: &Path, path: &str) -> Option<String> {
    let t = std::fs::read_to_string(dir(data).join("hashes.txt")).ok()?;
    t.lines().find_map(|l| { let f: Vec<&str> = l.split('\t').collect(); (f.len() == 4 && f[0] == path && !f[3].is_empty()).then(|| f[3].to_string()) })
}

// ---------- site ----------

pub fn user_agent() -> String { format!("SingArcade/{} rcheevos/11.6", env!("CARGO_PKG_VERSION")) }

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(10)))
        .timeout_global(Some(std::time::Duration::from_secs(40)))
        .user_agent(user_agent())
        .http_status_as_error(false)
        .build()
        .into()
}

fn call(a: &ureq::Agent, form: &[(&str, &str)]) -> Result<serde_json::Value, String> {
    let mut r = a.post(HOST).send_form(form.iter().copied()).map_err(|e| format!("sem conexão ({e})"))?;
    let body = r.body_mut().with_config().limit(8 << 20).read_to_string().map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|_| format!("resposta inesperada do site ({})", r.status()))?;
    if v["Success"].as_bool() == Some(false) {
        return Err(v["Error"].as_str().unwrap_or("o site recusou").to_string());
    }
    Ok(v)
}

/// Entra na conta. Devolve o token, que é o que fica guardado.
pub fn login(user: &str, password: &str) -> Result<Account, String> {
    let v = call(&agent(), &[("r", "login2"), ("u", user), ("p", password)])?;
    let token = v["Token"].as_str().ok_or("o site não mandou o token")?.to_string();
    let user = v["User"].as_str().unwrap_or(user).to_string();
    Ok(Account { user, token })
}

fn fetch_game(a: &ureq::Agent, acc: &Account, hash: &str) -> Result<GameDefs, String> {
    let v = call(a, &[("r", "gameid"), ("m", hash)])?;
    let gid = v["GameID"].as_u64().unwrap_or(0) as u32;
    if gid == 0 { return Ok(GameDefs::default()); }
    let gs = gid.to_string();
    let v = call(a, &[("r", "patch"), ("u", &acc.user), ("t", &acc.token), ("g", &gs)])?;
    let p = &v["PatchData"];
    let mut g = GameDefs { game_id: gid, title: p["Title"].as_str().unwrap_or("").into(), achs: Vec::new() };
    for x in p["Achievements"].as_array().map(|v| v.as_slice()).unwrap_or(&[]) {
        // 3 = oficiais; as não oficiais (5) ficam de fora, como no RetroArch
        if x["Flags"].as_u64() != Some(3) { continue; }
        g.achs.push(Ach {
            id: x["ID"].as_u64().unwrap_or(0) as u32,
            points: x["Points"].as_u64().unwrap_or(0) as u32,
            badge: x["BadgeName"].as_str().unwrap_or("").into(),
            title: x["Title"].as_str().unwrap_or("").into(),
            desc: x["Description"].as_str().unwrap_or("").into(),
            memaddr: x["MemAddr"].as_str().unwrap_or("").into(),
        });
    }
    Ok(g)
}

/// Busca e guarda as regras de um jogo agora (usado pelo jogo aberto quando ainda não tinha cache).
pub fn fetch_and_save(data: &Path, acc: &Account, hash: &str) -> Result<GameDefs, String> {
    let a = agent();
    let g = fetch_game(&a, acc, hash)?;
    save_game(data, hash, &g);
    if g.game_id > 0 && !g.achs.is_empty() {
        if let Ok(ids) = fetch_unlocks(&a, acc, g.game_id) {
            let have: HashSet<String> = load_unlocks(data).into_iter().filter(|u| u.key == hash).map(|u| u.id).collect();
            for id in ids {
                if !have.contains(&id.to_string()) { append_unlock(data, &Unlock { key: hash.into(), id: id.to_string(), when: 0, synced: true }); }
            }
        }
    }
    Ok(g)
}

fn fetch_unlocks(a: &ureq::Agent, acc: &Account, gid: u32) -> Result<Vec<u32>, String> {
    let gs = gid.to_string();
    let v = call(a, &[("r", "unlocks"), ("u", &acc.user), ("t", &acc.token), ("g", &gs), ("h", "0")])?;
    Ok(v["UserUnlocks"].as_array().map(|x| x.iter().filter_map(|i| i.as_u64().map(|n| n as u32)).collect()).unwrap_or_default())
}

/// Envia um desbloqueio. `secs_ago` > 0 quando foi feito sem internet (o site registra a hora certa).
pub fn award(acc: &Account, id: u32, hash: &str, secs_ago: i64) -> Result<(), String> {
    award_with(&agent(), acc, id, hash, secs_ago)
}

fn award_with(a: &ureq::Agent, acc: &Account, id: u32, hash: &str, secs_ago: i64) -> Result<(), String> {
    let ids = id.to_string();
    let o = secs_ago.max(0).to_string();
    let mut sig = format!("{id}{}0", acc.user);
    if secs_ago > 0 { sig += &format!("{id}{o}"); }
    let v = sing_cheevos::md5_hex(sig.as_bytes());
    let mut form = vec![("r", "awardachievement"), ("u", acc.user.as_str()), ("t", acc.token.as_str()), ("a", ids.as_str()), ("h", "0"), ("m", hash)];
    if secs_ago > 0 { form.push(("o", o.as_str())); }
    form.push(("v", v.as_str()));
    match call(a, &form) {
        Ok(_) => Ok(()),
        // já estava desbloqueada no site: conta como enviada
        Err(e) if e.to_ascii_lowercase().contains("already") => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }

#[derive(Default, Debug)]
pub struct SyncReport { pub sent: u32, pub pulled: u32, pub games: u32, pub error: Option<String> }

/// Sincroniza nos dois sentidos. `games` = (caminho, id do sistema) de cada jogo da biblioteca.
/// `status` recebe mensagens curtas de andamento.
pub fn sync(data: &Path, cache: &Path, games: &[(String, &str)], status: &dyn Fn(&str)) -> SyncReport {
    let mut rep = SyncReport::default();
    // 1. hash de cada jogo (sem internet também: é o que o player usa para achar as regras)
    let mut hc = HashCache::load(data);
    let mut lib: Vec<(String, String)> = Vec::new(); // (caminho, hash)
    for (i, (p, sys)) in games.iter().enumerate() {
        let c = ra_console(sys);
        if c == 0 { continue; }
        if i % 8 == 0 { status(&format!("Reconhecendo jogos {}/{}", i + 1, games.len())); }
        if let Some(h) = hc.get(c, p) { lib.push((p.clone(), h)); }
    }
    hc.save(data, &games.iter().map(|g| g.0.clone()).collect());
    let hashes: HashSet<&str> = lib.iter().map(|x| x.1.as_str()).collect();
    // 2. limpa regras de jogos que saíram da biblioteca
    if let Ok(rd) = std::fs::read_dir(dir(data).join("jogos")) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().trim_end_matches(".txt").to_string();
            if !hashes.contains(n.as_str()) { let _ = std::fs::remove_file(e.path()); }
        }
    }
    let Some(acc) = load_account(data) else { return rep };
    let a = agent();
    // 3. manda a fila
    let mut unl = load_unlocks(data);
    let t = now();
    for u in unl.iter_mut().filter(|u| !u.synced && u.key != SING) {
        let Ok(id) = u.id.parse::<u32>() else { continue };
        status("Enviando conquistas feitas sem internet");
        match award_with(&a, &acc, id, &u.key, t - u.when) {
            Ok(()) => { u.synced = true; rep.sent += 1; }
            Err(e) => { rep.error = Some(e); break; }
        }
    }
    if rep.error.as_deref().is_some_and(|e| e.starts_with("sem conexão")) { save_unlocks(data, &unl); return rep; }
    // 4. regras dos jogos novos e o que a conta já tem no site
    let week = 7 * 24 * 3600;
    let mut seen: HashSet<String> = HashSet::new();
    for (n, (_, h)) in lib.iter().enumerate() {
        if !seen.insert(h.clone()) { continue; }
        let f = game_file(data, h);
        let old = std::fs::metadata(&f).ok().and_then(|m| m.modified().ok()).and_then(|m| m.elapsed().ok()).map(|d| d.as_secs() as i64);
        let mut g = load_game(data, h);
        // jogo sem conquistas: pergunta de novo depois de uma semana; com conquistas: atualiza a cada semana
        if g.is_none() || old.unwrap_or(i64::MAX) > week {
            status(&format!("Buscando conquistas {}/{}", n + 1, lib.len()));
            match fetch_game(&a, &acc, h) {
                Ok(ng) => { save_game(data, h, &ng); g = Some(ng); rep.games += 1; }
                Err(e) => { rep.error = Some(e); if g.is_none() { continue; } }
            }
        }
        let Some(g) = g else { continue };
        if g.game_id == 0 || g.achs.is_empty() { continue; }
        if let Ok(ids) = fetch_unlocks(&a, &acc, g.game_id) {
            for id in ids {
                let ids = id.to_string();
                if let Some(u) = unl.iter_mut().find(|u| u.key == *h && u.id == ids) { u.synced = true; continue; }
                unl.push(Unlock { key: h.clone(), id: ids, when: 0, synced: true });
                rep.pulled += 1;
            }
        }
    }
    save_unlocks(data, &unl);
    // ícones só das conquistas que você já tem (as bloqueadas usam a medalha cinza desenhada)
    let mut n = 0;
    for (_, h) in lib.iter() {
        let Some(g) = load_game(data, h) else { continue };
        for a in &g.achs {
            if unl.iter().any(|u| u.key == *h && u.id == a.id.to_string()) && !badge_path(cache, &a.badge, false).is_file() {
                if n % 10 == 0 { status("Baixando ícones das conquistas"); }
                fetch_badge(cache, &a.badge, false);
                n += 1;
            }
        }
    }
    rep
}

/// Uma conquista como a central mostra.
#[derive(Clone, Debug)]
pub struct View { pub title: String, pub desc: String, pub game: String, pub points: u32, pub icon: u8, pub sing: bool, pub unlocked: bool, pub when: i64, pub badge: String }

/// Junta as conquistas da Sing e as dos jogos da biblioteca (só o que está guardado no aparelho).
pub fn views(data: &Path, games: &[(String, String)]) -> Vec<View> {
    let unl = load_unlocks(data);
    let got = |k: &str, id: &str| unl.iter().find(|u| u.key == k && u.id == id).map(|u| u.when);
    let mut v: Vec<View> = SING_ACHS.iter().map(|a| {
        let w = got(SING, a.code);
        View { title: a.title.into(), desc: a.desc.into(), game: "Sing Arcade".into(), points: a.points, icon: a.icon, sing: true, unlocked: w.is_some(), when: w.unwrap_or(0), badge: String::new() }
    }).collect();
    let hashes: HashMap<String, String> = std::fs::read_to_string(dir(data).join("hashes.txt")).unwrap_or_default().lines()
        .filter_map(|l| { let f: Vec<&str> = l.split('\t').collect(); (f.len() == 4 && !f[3].is_empty()).then(|| (f[0].to_string(), f[3].to_string())) }).collect();
    let mut seen = HashSet::new();
    for (path, title) in games {
        let Some(h) = hashes.get(path) else { continue };
        if !seen.insert(h.clone()) { continue; }
        let Some(g) = load_game(data, h) else { continue };
        let gname = if g.title.is_empty() { title.clone() } else { g.title.clone() };
        for a in g.achs {
            let w = got(h, &a.id.to_string());
            v.push(View { title: a.title, desc: a.desc, game: gname.clone(), points: a.points, icon: 3, sing: false, unlocked: w.is_some(), when: w.unwrap_or(0), badge: a.badge });
        }
    }
    v
}

/// Quantos desbloqueios esperam envio.
pub fn queued(data: &Path) -> usize { load_unlocks(data).iter().filter(|u| !u.synced && u.key != SING).count() }

/// Baixa o ícone de uma conquista (64x64) para a pasta de cache, se ainda não tiver.
pub fn badge_path(cache: &Path, badge: &str, locked: bool) -> PathBuf {
    cache.join("medalhas").join(format!("{badge}{}.png", if locked { "_lock" } else { "" }))
}

pub fn fetch_badge(cache: &Path, badge: &str, locked: bool) -> bool {
    let p = badge_path(cache, badge, locked);
    if p.is_file() { return true; }
    if badge.is_empty() || !badge.chars().all(|c| c.is_ascii_alphanumeric()) { return false; }
    let url = format!("{BADGES}{badge}{}.png", if locked { "_lock" } else { "" });
    let Ok(mut r) = agent().get(&url).call() else { return false };
    if r.status() != 200 { return false; }
    let Ok(b) = r.body_mut().with_config().limit(256 << 10).read_to_vec() else { return false };
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    std::fs::write(&p, b).is_ok()
}

// ---------- conquistas da Sing Arcade (offline, sem conta) ----------

pub struct SingAch { pub code: &'static str, pub title: &'static str, pub desc: &'static str, pub points: u32, pub icon: u8 }

/// Ícones: 0 bandeira, 1 raio, 2 grade, 3 estrela, 4 coroa, 5 lua, 6 combo, 7 mapa.
pub const SING_ACHS: &[SingAch] = &[
    SingAch { code: "primeiro", title: "Primeiro passo", desc: "Abra seu primeiro jogo", points: 2, icon: 0 },
    SingAch { code: "conquista1", title: "Caçador iniciante", desc: "Desbloqueie sua primeira conquista de jogo", points: 5, icon: 3 },
    SingAch { code: "conquista25", title: "Caçador de relíquias", desc: "Desbloqueie 25 conquistas de jogos", points: 10, icon: 3 },
    SingAch { code: "conquista100", title: "Lenda da caça", desc: "Desbloqueie 100 conquistas de jogos", points: 25, icon: 4 },
    SingAch { code: "consoles3", title: "Viajante", desc: "Jogue em 3 consoles diferentes", points: 5, icon: 7 },
    SingAch { code: "consoles10", title: "Colecionador", desc: "Jogue em 10 consoles diferentes", points: 10, icon: 2 },
    SingAch { code: "geracoes", title: "Linha do tempo", desc: "Jogue um console de 8, um de 16 e um de 32 bits ou mais", points: 10, icon: 6 },
    SingAch { code: "horas10", title: "Maratona", desc: "Jogue 10 horas no total", points: 10, icon: 1 },
    SingAch { code: "horas100", title: "Sem fim", desc: "Jogue 100 horas no total", points: 25, icon: 4 },
    SingAch { code: "biblioteca50", title: "Acervo", desc: "Tenha 50 jogos na biblioteca", points: 5, icon: 2 },
    SingAch { code: "fa", title: "Fã de carteirinha", desc: "Jogue o mesmo jogo por 5 horas", points: 10, icon: 5 },
    SingAch { code: "retorno", title: "De volta", desc: "Abra o mesmo jogo em 5 dias diferentes", points: 5, icon: 0 },
];

/// Dados que as conquistas da Sing usam, tirados da biblioteca.
pub struct Stats { pub played_games: u32, pub consoles: HashSet<String>, pub seconds: i64, pub library: u32, pub game_unlocks: u32, pub max_sessions: i64, pub max_game_seconds: i64, pub gens: u8 }

/// Confere as conquistas da Sing e registra as novas. Devolve as que acabaram de desbloquear.
pub fn check_sing(data: &Path, st: &Stats) -> Vec<&'static SingAch> {
    let have: HashSet<String> = load_unlocks(data).into_iter().filter(|u| u.key == SING).map(|u| u.id).collect();
    let ok = |c: &str| match c {
        "primeiro" => st.played_games >= 1,
        "conquista1" => st.game_unlocks >= 1,
        "conquista25" => st.game_unlocks >= 25,
        "conquista100" => st.game_unlocks >= 100,
        "consoles3" => st.consoles.len() >= 3,
        "consoles10" => st.consoles.len() >= 10,
        "geracoes" => st.gens & 7 == 7,
        "horas10" => st.seconds >= 10 * 3600,
        "horas100" => st.seconds >= 100 * 3600,
        "biblioteca50" => st.library >= 50,
        "fa" => st.max_game_seconds >= 5 * 3600,
        "retorno" => st.max_sessions >= 5,
        _ => false,
    };
    let t = now();
    let mut new = Vec::new();
    for a in SING_ACHS {
        if !have.contains(a.code) && ok(a.code) {
            append_unlock(data, &Unlock { key: SING.into(), id: a.code.into(), when: t, synced: true });
            new.push(a);
        }
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arquivos() {
        let d = std::env::temp_dir().join(format!("sing-cheevos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        save_account(&d, &Account { user: "Coelho".into(), token: "abc".into() });
        assert_eq!(load_account(&d).unwrap().token, "abc");
        let g = GameDefs { game_id: 10, title: "Jogo\tX".into(), achs: vec![Ach { id: 5, points: 10, badge: "123".into(), title: "T".into(), desc: "D".into(), memaddr: "0xH0010=5".into() }] };
        save_game(&d, "h1", &g);
        let l = load_game(&d, "h1").unwrap();
        assert_eq!((l.game_id, l.title.as_str(), l.achs[0].memaddr.as_str()), (10, "Jogo X", "0xH0010=5"));
        append_unlock(&d, &Unlock { key: "h1".into(), id: "5".into(), when: 100, synced: false });
        append_unlock(&d, &Unlock { key: "h1".into(), id: "5".into(), when: 100, synced: true });
        let u = load_unlocks(&d);
        assert_eq!(u.len(), 1);
        assert!(u[0].synced);
        let st = Stats { played_games: 1, consoles: ["nes".to_string()].into(), seconds: 0, library: 3, game_unlocks: 1, max_sessions: 1, max_game_seconds: 0, gens: 1 };
        let n = check_sing(&d, &st);
        assert_eq!(n.iter().map(|a| a.code).collect::<Vec<_>>(), vec!["primeiro", "conquista1"]);
        assert!(check_sing(&d, &st).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
