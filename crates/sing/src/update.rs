//! Atualização pelo GitHub Releases.
//!
//! O repositório é público: a conferência e o download vão sem chave. A chave só leitura do GitHub
//! (Configurações → Sobre; no Sing OS `github.txt` no cartão) continua aceita, para o caso de o
//! repositório voltar a ser privado. A chave nunca vai no código.
//!
//! Custo mínimo: a central confere no máximo a cada [`INTERVALO_H`] horas (um `stat` num arquivo
//! de marca quando ainda não deu a hora), na thread de rede que já existe, com uma única chamada
//! pequena à API. Só baixa quando o Release mais novo tem versão maior que a do app.
//!
//! Como cada plataforma aplica:
//! - Windows: baixa `*-windows-atualizacao.zip` e troca os arquivos na hora (o .exe em uso é
//!   renomeado para `.old`, o Windows permite). Vale na próxima abertura da central, que acontece
//!   sozinha ao voltar de qualquer jogo.
//! - Android: baixa o APK (leve ou completo, o mesmo tipo que está instalado) e abre o instalador
//!   do sistema, que pede a confirmação.
//! - Sing OS (R36S): baixa `*-singos-atualizacao.tar` para `.update/` no cartão; o initramfs do
//!   Arch R aplica KERNEL e SYSTEM (com conferência de md5) na próxima vez que o aparelho ligar.
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

pub const REPO: &str = "coelhonn-ctrl/sing-arcade";
pub const VERSAO: &str = env!("CARGO_PKG_VERSION");
/// Intervalo mínimo entre conferências automáticas.
pub const INTERVALO_H: u64 = 6;

/// Resultado de uma conferência.
pub enum Fim {
    /// Ainda não deu a hora de conferir de novo (nada foi feito).
    Cedo,
    EmDia,
    /// Release novo sem arquivo para esta plataforma.
    SemArquivo(String),
    /// Windows: arquivos trocados; vale na próxima abertura.
    Instalada(String),
    /// Android/Sing OS: arquivo baixado e pronto (`caminho`).
    Pronta(String, PathBuf),
    /// Versão nova encontrada, à espera da escolha da pessoa (atualização automática desligada).
    Disponivel(Oferta),
    Erro(String),
}

/// Versão nova à espera da decisão: o que baixar e o que mudou desde a instalada.
#[derive(Clone, Debug, Default)]
pub struct Oferta {
    pub ver: String,
    nome: String,
    url: String,
    tam: u64,
    digest: Option<String>,
    /// O que mudou da versão instalada até a nova (todas as versões no meio), já em texto simples.
    pub novidades: Vec<String>,
}

impl Oferta {
    /// Só para a tela de teste (SING_TESTE_TELA=atualizacao).
    pub fn exemplo() -> Oferta {
        let mut n = notas_de("0.5.3", "- Atualização pergunta antes e mostra o que mudou\n- Opção Atualizar sozinho em Configurações → Sobre");
        n.extend(notas_de("0.5.2", "- Salvamento automático a cada 5 minutos, com escolha ao reabrir o jogo\n- Correções no menu de pausa"));
        Oferta { ver: "0.5.3".into(), novidades: n, ..Default::default() }
    }
}

// ---------------------------------------------------------------- chave

fn chave_arquivo(data: &Path) -> PathBuf { data.join("github-chave.txt") }

/// Tira a chave de um texto: aceita a chave pura ou linhas `chave=...`; ignora comentários.
fn achar_chave(txt: &str) -> Option<String> {
    for l in txt.lines() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') { continue; }
        let v = l.split_once('=').map(|(_, v)| v.trim()).unwrap_or(l);
        if v.len() >= 20 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { return Some(v.to_string()); }
    }
    None
}

/// Chave guardada no aparelho (ou, no Sing OS, a do arquivo `github.txt` do cartão).
pub fn chave(data: &Path, user: &Path) -> Option<String> {
    if let Some(c) = std::fs::read_to_string(chave_arquivo(data)).ok().and_then(|t| achar_chave(&t)) { return Some(c); }
    if cfg!(feature = "kms") { return std::fs::read_to_string(user.join("github.txt")).ok().and_then(|t| achar_chave(&t)); }
    None
}

/// Guarda a chave digitada. Devolve falso se o texto não parece uma chave do GitHub.
pub fn guardar_chave(data: &Path, txt: &str) -> bool {
    let Some(c) = achar_chave(txt) else { return false };
    let f = chave_arquivo(data);
    let ok = sing_libretro::gravar_atomico(&f, format!("{c}\n").as_bytes()).is_ok();
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)); }
    // chave nova: confere na próxima vez sem esperar o intervalo
    let _ = std::fs::remove_file(data.join("atualizacao-marca"));
    ok
}

pub fn apagar_chave(data: &Path) { let _ = std::fs::remove_file(chave_arquivo(data)); }

// ---------------------------------------------------------------- versões

/// "v0.6.1", "0.6.1-beta" → [0, 6, 1]; o que não for número conta como 0.
pub(crate) fn partes(v: &str) -> [u32; 3] {
    let mut r = [0; 3];
    for (i, p) in v.trim().trim_start_matches(['v', 'V']).split(['.', '-', '+']).take(3).enumerate() {
        r[i] = p.parse().unwrap_or(0);
    }
    r
}

/// `nova` é mais nova que `atual`?
pub fn mais_nova(nova: &str, atual: &str) -> bool { partes(nova) > partes(atual) }

/// Fim do nome do arquivo do Release que serve a esta plataforma.
fn sufixo(bundled: &Path) -> Option<&'static str> {
    if let Ok(t) = std::env::var("SING_TESTE_SUFIXO") { return Some(Box::leak(t.into_boxed_str())); }
    if cfg!(feature = "kms") { return Some("-singos-atualizacao.tar"); }
    if cfg!(windows) { return Some("-windows-atualizacao.zip"); }
    if cfg!(target_os = "android") {
        // mesmo tipo do instalado: o completo traz todos os núcleos dentro do APK
        let n = std::fs::read_dir(bundled).map(|d| d.flatten().filter(|e| e.file_name().to_string_lossy().ends_with("_libretro_android.so")).count()).unwrap_or(0);
        return Some(if n >= 55 { "-android-completo.apk" } else { "-android-leve.apk" });
    }
    None // Linux de mesa: roda do código, sem pacote
}

/// Pasta onde o arquivo baixado fica até ser aplicado.
fn destino(data: &Path, user: &Path) -> PathBuf {
    if cfg!(feature = "kms") {
        // o initramfs procura em /storage/.update (o cartão)
        std::env::var_os("SING_ATUALIZAR_EM").map(PathBuf::from).unwrap_or_else(|| user.join(".update"))
    } else {
        data.join("atualizacao")
    }
}

// ---------------------------------------------------------------- conferir e baixar

/// Endereço da API (trocável só para teste local).
fn api_base() -> String { std::env::var("SING_TESTE_API").unwrap_or_else(|_| "https://api.github.com".into()) }

fn api(a: &ureq::Agent, url: &str, chave: Option<&str>) -> Result<ureq::http::Response<ureq::Body>, (u16, String)> {
    let mut rq = a.get(url);
    if let Some(c) = chave { rq = rq.header("Authorization", &format!("Bearer {c}")); }
    rq.header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(401) => (401, "a chave do GitHub foi recusada (vencida ou apagada?)".into()),
            ureq::Error::StatusCode(c @ (403 | 404)) if chave.is_some() => (c, "a chave não dá acesso ao repositório da Sing Arcade".into()),
            ureq::Error::StatusCode(403) => (403, "o GitHub limitou as consultas; tenta de novo mais tarde".into()),
            ureq::Error::StatusCode(404) => (404, "repositório não encontrado (ficou privado? ponha a chave)".into()),
            ureq::Error::StatusCode(c) => (c, format!("o GitHub respondeu {c}")),
            _ => (0, "sem internet".into()),
        })
}

/// Confere o Release mais novo. Com `auto`, já baixa e aplica; sem, devolve a oferta com as
/// novidades para a pessoa decidir (ver [`instalar`]).
/// `forcar` ignora o intervalo. `progresso` vai de 0 a 10000 durante o download.
#[allow(clippy::too_many_arguments)]
pub fn conferir(a: &ureq::Agent, data: &Path, user: &Path, bundled: &Path, forcar: bool, auto: bool, progresso: &AtomicU32, cancelar: &AtomicBool) -> Fim {
    let marca = data.join("atualizacao-marca");
    if !forcar {
        let recente = std::fs::metadata(&marca).and_then(|m| m.modified()).ok()
            .and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() < INTERVALO_H * 3600);
        if recente { return Fim::Cedo; }
    }
    let chave = chave(data, user);
    let chave = chave.as_deref();
    let Some(suf) = sufixo(bundled) else { return Fim::EmDia };

    let mut r = match api(a, &format!("{}/repos/{REPO}/releases/latest", api_base()), chave) {
        Ok(r) => r,
        // 404 serve para "sem acesso" e para "ainda não há Release": o repositório responde?
        Err((404, e)) => return if api(a, &format!("{}/repos/{REPO}", api_base()), chave).is_ok() { Fim::EmDia } else { Fim::Erro(e) },
        Err((_, e)) => return Fim::Erro(e),
    };
    let Ok(txt) = r.body_mut().with_config().limit(1 << 20).read_to_string() else { return Fim::Erro("resposta do GitHub cortada".into()) };
    let _ = std::fs::write(&marca, b"");
    let Ok(j) = serde_json::from_str::<serde_json::Value>(&txt) else { return Fim::Erro("resposta do GitHub estranha".into()) };
    let tag = j["tag_name"].as_str().unwrap_or_default().to_string();
    let ver = tag.trim_start_matches(['v', 'V']).to_string();
    if !mais_nova(&ver, VERSAO) { return Fim::EmDia; }
    let Some(asset) = j["assets"].as_array().and_then(|v| v.iter().find(|x| x["name"].as_str().is_some_and(|n| n.ends_with(suf)))) else {
        return Fim::SemArquivo(ver);
    };
    let mut of = Oferta {
        ver: ver.clone(),
        nome: asset["name"].as_str().unwrap_or("atualizacao").to_string(),
        url: asset["url"].as_str().unwrap_or_default().to_string(),
        tam: asset["size"].as_u64().unwrap_or(0),
        digest: asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(str::to_ascii_lowercase),
        novidades: Vec::new(),
    };
    if auto { return instalar(a, data, user, &of, progresso, cancelar); }
    // só quando vai perguntar: uma chamada a mais para juntar as notas das versões no meio
    of.novidades = novidades(a, chave, &ver).unwrap_or_else(|| notas_de(&ver, j["body"].as_str().unwrap_or("")));
    Fim::Disponivel(of)
}

/// Baixa e aplica uma versão já encontrada por [`conferir`].
pub fn instalar(a: &ureq::Agent, data: &Path, user: &Path, of: &Oferta, progresso: &AtomicU32, cancelar: &AtomicBool) -> Fim {
    let chave = chave(data, user);
    let dir = destino(data, user);
    let _ = std::fs::create_dir_all(&dir);
    // Sing OS: o initramfs aplica qualquer .tar da pasta; o nome final só aparece completo e conferido
    let final_ = if cfg!(feature = "kms") { dir.join(format!("SingOS-{}.tar", of.ver)) } else { dir.join(&of.nome) };
    // arquivo de outra tentativa só vale se o tamanho e o SHA-256 baterem (antes bastava o tamanho)
    let pronto = final_.is_file() && std::fs::metadata(&final_).map(|m| m.len()).unwrap_or(0) == of.tam
        && of.digest.as_deref().is_none_or(|d| crate::sincronia::itens::sha_arquivo(&final_).map(|h| h.iter().map(|b| format!("{b:02x}")).collect::<String>()).as_deref() == Some(d));
    if !pronto {
        if let Err(e) = baixar(a, &of.url, chave.as_deref(), &dir.join("baixando.part"), &final_, of.tam, of.digest.as_deref(), progresso, cancelar) { return Fim::Erro(e); }
    }
    aplicar(&of.ver, &final_, &dir)
}

/// O que mudou de [`VERSAO`] até `nova`: as notas de cada Release no meio, da mais nova para a mais velha.
fn novidades(a: &ureq::Agent, chave: Option<&str>, nova: &str) -> Option<Vec<String>> {
    let mut r = api(a, &format!("{}/repos/{REPO}/releases?per_page=30", api_base()), chave).ok()?;
    let txt = r.body_mut().with_config().limit(2 << 20).read_to_string().ok()?;
    let j: serde_json::Value = serde_json::from_str(&txt).ok()?;
    let mut rels: Vec<(String, String)> = j.as_array()?.iter()
        .filter(|x| !x["draft"].as_bool().unwrap_or(false) && !x["prerelease"].as_bool().unwrap_or(false))
        .map(|x| (x["tag_name"].as_str().unwrap_or("").trim_start_matches(['v', 'V']).to_string(), x["body"].as_str().unwrap_or("").to_string()))
        .filter(|(v, _)| mais_nova(v, VERSAO) && !mais_nova(v, nova))
        .collect();
    rels.sort_by_key(|r| std::cmp::Reverse(partes(&r.0)));
    let out: Vec<String> = rels.iter().flat_map(|(v, b)| notas_de(v, b)).collect();
    (!out.is_empty()).then_some(out)
}

/// Notas de um Release em linhas simples: "Versão X" e os itens da lista, sem marcação.
fn notas_de(ver: &str, corpo: &str) -> Vec<String> {
    let limpa = |l: &str| l.replace("**", "").replace('`', "").replace("__", "").trim().to_string();
    let mut itens: Vec<String> = corpo.lines().map(str::trim)
        .filter_map(|l| l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")))
        .map(|l| format!("• {}", limpa(l))).collect();
    if itens.is_empty() {
        // sem lista: as primeiras frases que não são tabela nem título
        itens = corpo.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('|') && !l.starts_with('#'))
            .take(3).map(limpa).collect();
    }
    let mut out = vec![format!("Versão {ver}")];
    out.extend(itens);
    out
}

#[allow(clippy::too_many_arguments)]
fn baixar(a: &ureq::Agent, url: &str, chave: Option<&str>, tmp: &Path, final_: &Path, tam: u64, digest: Option<&str>, progresso: &AtomicU32, cancelar: &AtomicBool) -> Result<(), String> {
    use sha2::Digest;
    // a API responde com um redirecionamento para o arquivo; o ureq não repassa a chave para lá
    let mut rq = a.get(url);
    if let Some(c) = chave { rq = rq.header("Authorization", &format!("Bearer {c}")); }
    let mut r = rq
        .header("Accept", "application/octet-stream")
        .config().timeout_global(Some(std::time::Duration::from_secs(3600))).build()
        .call().map_err(|_| "não deu para baixar a atualização".to_string())?;
    let mut f = std::fs::File::create(tmp).map_err(|_| "sem espaço ou sem permissão para salvar a atualização".to_string())?;
    let mut rd = r.body_mut().with_config().limit(2 << 30).reader();
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut n = 0u64;
    progresso.store(0, Ordering::Relaxed);
    let erro = |m: &str| { let _ = std::fs::remove_file(tmp); Err(m.to_string()) };
    loop {
        if cancelar.load(Ordering::Relaxed) { return erro("cancelado"); }
        match rd.read(&mut buf) {
            Ok(0) => break,
            Ok(k) => {
                if f.write_all(&buf[..k]).is_err() { return erro("sem espaço para salvar a atualização"); }
                h.update(&buf[..k]);
                n += k as u64;
                if let Some(p) = (n.min(tam) * 10000).checked_div(tam) { progresso.store(p as u32, Ordering::Relaxed); }
            }
            Err(_) => return erro("a conexão caiu no meio do download"),
        }
    }
    if f.sync_all().is_err() { return erro("não deu para gravar a atualização"); }
    drop(f);
    if tam > 0 && n != tam { return erro("download incompleto"); }
    if let Some(d) = digest {
        let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != d { return erro("o arquivo baixado não confere (sha256)"); }
    }
    std::fs::rename(tmp, final_).map_err(|_| "não deu para gravar a atualização".to_string())
}

fn aplicar(ver: &str, arq: &Path, dir: &Path) -> Fim {
    if cfg!(windows) {
        let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) else { return Fim::Erro("pasta do app não encontrada".into()) };
        return match trocar_arquivos(arq, &exe_dir) {
            Ok(()) => { let _ = std::fs::remove_dir_all(dir); Fim::Instalada(ver.to_string()) }
            Err(e) => Fim::Erro(e),
        };
    }
    if cfg!(feature = "kms") {
        // sobras de outras versões não podem ficar: o initramfs pega o primeiro .tar
        if let Ok(d) = std::fs::read_dir(dir) {
            for e in d.flatten() {
                let p = e.path();
                if p != arq && p.extension().is_some_and(|x| x == "tar") { let _ = std::fs::remove_file(p); }
            }
        }
    } else if let Ok(d) = std::fs::read_dir(dir) {
        // Android: só o APK novo fica guardado
        for e in d.flatten() { if e.path() != arq { let _ = std::fs::remove_file(e.path()); } }
    }
    Fim::Pronta(ver.to_string(), arq.to_path_buf())
}

/// Extrai o .zip por cima da pasta do app. Arquivo que já existe é renomeado para `.old` antes
/// (o Windows deixa renomear um .exe/.dll em uso, mas não sobrescrever); `limpar_sobras` apaga depois.
/// Em duas fases: 1) extrai tudo como `.novo` (nada do app muda; falta de espaço aqui não estraga
/// nada); 2) troca arquivo por arquivo. Se uma troca falhar, desfaz as que já foram: o app nunca
/// fica metade numa versão e metade na outra.
fn trocar_arquivos(zip: &Path, pasta: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip).map_err(|_| "atualização sumiu".to_string())?;
    let mut za = zip::ZipArchive::new(f).map_err(|_| "atualização com defeito".to_string())?;
    let nome_com = |p: &Path, fim: &str| p.with_file_name(format!("{}.{fim}", p.file_name().unwrap_or_default().to_string_lossy()));
    let mut novos: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::new(); // (destino, .novo, caminho no pacote)
    let limpar = |v: &[(PathBuf, PathBuf, PathBuf)]| for (_, n, _) in v { let _ = std::fs::remove_file(n); };
    for i in 0..za.len() {
        let mut e = match za.by_index(i) { Ok(e) => e, Err(_) => { limpar(&novos); return Err("atualização com defeito".into()); } };
        let Some(rel) = e.enclosed_name() else { continue };
        // os pacotes trazem tudo dentro de "Sing Arcade/"
        let rel: PathBuf = rel.components().skip(1).collect();
        if rel.as_os_str().is_empty() { continue; }
        let dest = pasta.join(&rel);
        if e.is_dir() { let _ = std::fs::create_dir_all(&dest); continue; }
        if let Some(p) = dest.parent() { let _ = std::fs::create_dir_all(p); }
        let novo = nome_com(&dest, "novo");
        let r = std::fs::File::create(&novo).map_err(|_| "a pasta do app não aceita gravação (está em Arquivos de Programas?)".to_string())
            .and_then(|mut out| std::io::copy(&mut e, &mut out).and_then(|_| out.sync_all()).map_err(|_| "sem espaço para atualizar".to_string()));
        novos.push((dest, novo, rel));
        if let Err(m) = r { limpar(&novos); return Err(m); }
    }
    let mut feitos: Vec<(PathBuf, Option<PathBuf>)> = Vec::new(); // (destino, .old guardado)
    let desfazer = |feitos: &[(PathBuf, Option<PathBuf>)]| for (dest, velho) in feitos.iter().rev() {
        let _ = std::fs::remove_file(dest);
        if let Some(v) = velho { let _ = std::fs::rename(v, dest); }
    };
    for (k, (dest, novo, rel)) in novos.iter().enumerate() {
        let mut velho = None;
        if dest.exists() {
            let v = nome_com(dest, "old");
            let _ = std::fs::remove_file(&v);
            if std::fs::rename(dest, &v).is_err() {
                desfazer(&feitos); limpar(&novos[k..]);
                return Err(format!("{} está em uso; nada foi trocado", rel.display()));
            }
            velho = Some(v);
        }
        if std::fs::rename(novo, dest).is_err() {
            if let Some(v) = &velho { let _ = std::fs::rename(v, dest); }
            desfazer(&feitos); limpar(&novos[k..]);
            return Err(format!("não deu para trocar {}; nada foi trocado", rel.display()));
        }
        feitos.push((dest.clone(), velho));
    }
    Ok(())
}

/// Apaga os `.old` que a última atualização deixou (só no Windows; barato: uma leitura de pasta).
pub fn limpar_sobras() {
    if !cfg!(windows) { return; }
    let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) else { return };
    let mut pastas = vec![dir];
    while let Some(d) = pastas.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { if p.file_name().is_some_and(|n| n == "mesa") { pastas.push(p); } continue; }
            if p.extension().is_some_and(|x| x == "old") { let _ = std::fs::remove_file(p); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versoes() {
        assert!(mais_nova("v0.5.1", "0.5.0"));
        assert!(mais_nova("0.10.0", "0.9.9"));
        assert!(!mais_nova("v0.5.0", "0.5.0"));
        assert!(!mais_nova("0.4.9", "0.5.0"));
    }
    #[test]
    fn notas() {
        let n = notas_de("0.5.2", "Intro **forte**.\n\n| a | b |\n\nNovidades:\n- Pergunta antes de **atualizar**\n* mostra `o que mudou`\n");
        assert_eq!(n, vec!["Versão 0.5.2", "• Pergunta antes de atualizar", "• mostra o que mudou"]);
        assert_eq!(notas_de("1.0.0", "# Título\nSó texto."), vec!["Versão 1.0.0", "Só texto."]);
    }
    #[test]
    fn chaves() {
        assert_eq!(achar_chave("github_pat_11ABCDEFG0123456789_abcdefXYZ\n").as_deref(), Some("github_pat_11ABCDEFG0123456789_abcdefXYZ"));
        assert_eq!(achar_chave("# comentário\nchave = ghp_abcdefghijklmnopqrstuvwxyz0123\n").as_deref(), Some("ghp_abcdefghijklmnopqrstuvwxyz0123"));
        assert_eq!(achar_chave("chave=\n"), None);
        assert_eq!(achar_chave("olá mundo"), None);
    }
    /// Ponta a ponta contra um servidor falso (scripts/teste-atualizacao.py): conferir → baixar →
    /// conferir sha256 → deixar pronto. Rodar com SING_TESTE_API=http://127.0.0.1:PORTA.
    #[test]
    #[ignore]
    fn ponta_a_ponta() {
        let t = std::env::temp_dir().join(format!("sing-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(&t).unwrap();
        assert!(guardar_chave(&t, "github_pat_TESTE0123456789abcdefghij"));
        let a: ureq::Agent = ureq::Agent::config_builder().build().into();
        let (p, c) = (AtomicU32::new(0), AtomicBool::new(false));
        match conferir(&a, &t, &t, &t, false, true, &p, &c) {
            Fim::Pronta(v, f) => { assert_eq!(v, "9.9.9"); assert_eq!(std::fs::read(f).unwrap(), b"pacote-novo"); }
            Fim::Erro(e) => panic!("erro: {e}"),
            _ => panic!("esperava Pronta"),
        }
        assert_eq!(p.load(Ordering::Relaxed), 10000);
        // logo em seguida: não confere de novo (intervalo)
        assert!(matches!(conferir(&a, &t, &t, &t, false, true, &p, &c), Fim::Cedo));
        // perguntando: devolve a oferta com as novidades das versões no meio, sem baixar
        match conferir(&a, &t, &t, &t, true, false, &p, &c) {
            Fim::Disponivel(of) => {
                assert_eq!(of.ver, "9.9.9");
                assert_eq!(of.novidades, vec!["Versão 9.9.9", "• Coisa nova", "Versão 9.9.8", "• Correção do meio"]);
                assert!(matches!(instalar(&a, &t, &t, &of, &p, &c), Fim::Pronta(..)));
            }
            _ => panic!("esperava Disponivel"),
        }
        let _ = std::fs::remove_dir_all(&t);
    }

    /// Uma troca falha no meio (o arquivo não sai do lugar, como um .dll travado no Windows):
    /// a que já tinha sido feita é desfeita e o app fica inteiro na versão antiga.
    #[test]
    fn troca_falha_e_desfaz() {
        let t = std::env::temp_dir().join(format!("sing-upd-falha-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join("app/mesa")).unwrap();
        std::fs::write(t.join("app/sing-arcade.exe"), b"velho").unwrap();
        std::fs::write(t.join("app/mesa/opengl32.dll"), b"velho").unwrap();
        // no lugar do .old há uma pasta com coisa dentro: o rename do segundo arquivo falha
        std::fs::create_dir_all(t.join("app/mesa/opengl32.dll.old/x")).unwrap();
        let z = t.join("a.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&z).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            w.start_file("Sing Arcade/sing-arcade.exe", o).unwrap(); w.write_all(b"novo").unwrap();
            w.start_file("Sing Arcade/mesa/opengl32.dll", o).unwrap(); w.write_all(b"novo").unwrap();
            w.finish().unwrap();
        }
        let r = trocar_arquivos(&z, &t.join("app"));
        assert!(r.is_err());
        assert_eq!(std::fs::read(t.join("app/sing-arcade.exe")).unwrap(), b"velho", "ficou meio atualizado");
        assert_eq!(std::fs::read(t.join("app/mesa/opengl32.dll")).unwrap(), b"velho");
        assert!(!t.join("app/sing-arcade.exe.novo").exists() && !t.join("app/mesa/opengl32.dll.novo").exists());
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn troca_no_windows() {
        let t = std::env::temp_dir().join(format!("sing-upd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join("app/mesa")).unwrap();
        std::fs::write(t.join("app/sing-arcade.exe"), b"velho").unwrap();
        std::fs::write(t.join("app/mesa/opengl32.dll"), b"velho").unwrap();
        let z = t.join("a.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&z).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            w.add_directory("Sing Arcade/", o).unwrap();
            w.start_file("Sing Arcade/sing-arcade.exe", o).unwrap(); w.write_all(b"novo").unwrap();
            w.start_file("Sing Arcade/mesa/opengl32.dll", o).unwrap(); w.write_all(b"novo").unwrap();
            w.start_file("../fora.txt", o).unwrap(); w.write_all(b"x").unwrap();
            w.finish().unwrap();
        }
        trocar_arquivos(&z, &t.join("app")).unwrap();
        assert_eq!(std::fs::read(t.join("app/sing-arcade.exe")).unwrap(), b"novo");
        assert_eq!(std::fs::read(t.join("app/sing-arcade.exe.old")).unwrap(), b"velho");
        assert_eq!(std::fs::read(t.join("app/mesa/opengl32.dll")).unwrap(), b"novo");
        assert!(!t.join("fora.txt").exists());
        let _ = std::fs::remove_dir_all(&t);
    }
}
