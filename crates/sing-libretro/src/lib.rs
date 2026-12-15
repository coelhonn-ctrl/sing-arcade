//! Sing Arcade · frontend libretro em Rust (núcleo, opções, saves e estados).
pub mod ffi;
pub mod host;
pub mod options;
pub mod saves;

pub use host::{Core, CoreConfig, Frontend, HostState};

static LOGGER: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

/// A plataforma define para onde vai o log (stderr no PC, logcat no Android).
pub fn set_logger(f: fn(&str)) { let _ = LOGGER.set(f); }

pub fn log(msg: &str) {
    match LOGGER.get() {
        Some(f) => f(msg),
        None => eprintln!("{msg}"),
    }
}

/// Grava `dados` em `p` sem nunca deixar o arquivo pela metade: escreve num temporário ao lado,
/// força para o disco (fsync) e só então troca pelo nome final (rename é atômico no mesmo disco).
/// Se o app morrer no meio (bateria, sistema matando o processo), fica o arquivo antigo inteiro.
pub fn gravar_atomico(p: &std::path::Path, dados: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
    let mut nome = p.as_os_str().to_owned();
    nome.push(".sing.tmp");
    let tmp = std::path::PathBuf::from(nome);
    let r = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(dados)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, p)
    })();
    if r.is_err() { let _ = std::fs::remove_file(&tmp); return r; }
    // a troca de nome também precisa chegar ao disco (cartão SD desligado na hora)
    #[cfg(unix)]
    if let Some(d) = p.parent() { if let Ok(f) = std::fs::File::open(d) { let _ = f.sync_all(); } }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn gravacao_atomica_troca_inteiro() {
        let d = std::env::temp_dir().join(format!("sing-atomico-{}", std::process::id()));
        let p = d.join("sub/j.srm");
        super::gravar_atomico(&p, b"um").unwrap();
        super::gravar_atomico(&p, b"dois").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"dois");
        assert_eq!(std::fs::read_dir(d.join("sub")).unwrap().count(), 1, "sobrou temporário");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Mata de verdade um processo no meio da gravação, várias vezes: o arquivo tem que estar sempre
    /// inteiro (todo A ou todo B). Com `std::fs::write` direto, este teste pega arquivo cortado.
    #[test]
    #[cfg(unix)]
    fn morte_no_meio_da_gravacao() {
        const N: usize = 24 << 20;
        if let Ok(p) = std::env::var("SING_TESTE_GRAVADOR") {
            let p = std::path::PathBuf::from(p);
            let (a, b) = (vec![b'A'; N], vec![b'B'; N]);
            for i in 0.. { super::gravar_atomico(&p, if i % 2 == 0 { &a } else { &b }).unwrap(); }
        }
        let d = std::env::temp_dir().join(format!("sing-morte-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let p = d.join("j.srm");
        super::gravar_atomico(&p, &vec![b'A'; N]).unwrap();
        let exe = std::env::current_exe().unwrap();
        for i in 0..12u64 {
            let mut c = std::process::Command::new(&exe)
                .args(["--exact", "tests::morte_no_meio_da_gravacao", "--nocapture"])
                .env("SING_TESTE_GRAVADOR", &p).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
                .spawn().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(40 + i * 37));
            c.kill().unwrap();
            let _ = c.wait();
            let v = std::fs::read(&p).unwrap();
            assert_eq!(v.len(), N, "arquivo cortado na rodada {i}");
            assert!(v.iter().all(|&x| x == v[0]), "arquivo misturado na rodada {i}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
