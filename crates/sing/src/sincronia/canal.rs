//! Canal cifrado entre dois aparelhos, sem servidor e sem senha guardada.
//!
//! Pareamento (comparação de código, como no Bluetooth):
//!   1. quem conecta manda o resumo (SHA-256) da sua chave pública X25519, sem a chave
//!   2. quem recebe manda a chave pública dele
//!   3. quem conecta revela a chave; o outro confere com o resumo
//!   4. os dois calculam o segredo (X25519) e, dele, um código de 6 dígitos
//!
//! O compromisso do passo 1 impede um intruso no meio de escolher chaves até os códigos
//! baterem: ele teria uma chance em um milhão. As pessoas conferem o código nas duas telas.
//! Depois disso, tudo vai cifrado com ChaCha20-Poly1305 (uma chave por sentido, contador
//! como nonce): ninguém na rede lê nem altera nada sem a conexão cair.
use aws_lc_rs::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305};
use aws_lc_rs::agreement::{agree_ephemeral, EphemeralPrivateKey, UnparsedPublicKey, X25519};
use aws_lc_rs::hkdf;
use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Maior quadro aceito (pedaço de arquivo + cabeçalho + etiqueta).
pub const MAX_QUADRO: usize = 1 << 20;
/// Maior quadro antes do pareamento (só textos curtos).
const MAX_ABERTO: usize = 8 << 10;
const ROTULO: &[u8] = b"sing-arcade-sincronia-1";

fn erro(m: &str) -> io::Error { io::Error::other(m.to_string()) }

/// Lê `buf` inteiro, aguentando os intervalos de leitura do socket; desiste se `parar` ligar
/// ou se nada chegar por `ocioso`.
pub fn ler_tudo(s: &mut TcpStream, buf: &mut [u8], parar: &AtomicBool, ocioso: Duration) -> io::Result<()> {
    let mut n = 0;
    let mut ultimo = Instant::now();
    while n < buf.len() {
        if parar.load(Ordering::Relaxed) { return Err(io::Error::new(io::ErrorKind::Interrupted, "parado")); }
        match s.read(&mut buf[n..]) {
            Ok(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "conexão fechada")),
            Ok(k) => { n += k; ultimo = Instant::now(); }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => {
                if ultimo.elapsed() > ocioso { return Err(io::Error::new(io::ErrorKind::TimedOut, "o outro aparelho parou de responder")); }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

pub fn ler_quadro(s: &mut TcpStream, max: usize, parar: &AtomicBool, ocioso: Duration) -> io::Result<Vec<u8>> {
    let mut t = [0u8; 4];
    ler_tudo(s, &mut t, parar, ocioso)?;
    let n = u32::from_be_bytes(t) as usize;
    if n > max { return Err(erro("quadro grande demais")); }
    let mut v = vec![0u8; n];
    ler_tudo(s, &mut v, parar, ocioso)?;
    Ok(v)
}

pub fn escrever_quadro(s: &mut TcpStream, dados: &[u8]) -> io::Result<()> {
    let mut v = Vec::with_capacity(4 + dados.len());
    v.extend_from_slice(&(dados.len() as u32).to_be_bytes());
    v.extend_from_slice(dados);
    s.write_all(&v)
}

/// Um sentido do canal: chave + contador. O contador nunca repete (cada quadro usa um novo).
pub struct Sentido { chave: LessSafeKey, cont: u64 }

impl Sentido {
    fn new(k: &[u8; 32]) -> Sentido {
        Sentido { chave: LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, k).expect("chave")), cont: 0 }
    }
    fn nonce(&mut self) -> io::Result<Nonce> {
        if self.cont == u64::MAX { return Err(erro("contador esgotado")); }
        let mut n = [0u8; 12];
        n[4..].copy_from_slice(&self.cont.to_be_bytes());
        self.cont += 1;
        Ok(Nonce::assume_unique_for_key(n))
    }
    /// Cifra no lugar (acrescenta a etiqueta de 16 bytes).
    pub fn fechar(&mut self, v: &mut Vec<u8>) -> io::Result<()> {
        let n = self.nonce()?;
        self.chave.seal_in_place_append_tag(n, Aad::empty(), v).map_err(|_| erro("falha ao cifrar"))
    }
    /// Decifra no lugar; qualquer alteração no caminho vira erro.
    pub fn abrir(&mut self, mut v: Vec<u8>) -> io::Result<Vec<u8>> {
        let n = self.nonce()?;
        let k = self.chave.open_in_place(n, Aad::empty(), &mut v).map_err(|_| erro("dados alterados ou chave errada"))?.len();
        v.truncate(k);
        Ok(v)
    }
}

/// Resultado do pareamento: o código para as pessoas conferirem e as chaves dos dois sentidos.
pub struct Pareado { pub codigo: String, pub envio: Sentido, pub recebe: Sentido, pub ola_outro: String }

struct Len32;
impl hkdf::KeyType for Len32 { fn len(&self) -> usize { 32 } }

fn derivar(segredo: &[u8], transcrito: &[u8; 32]) -> ([u8; 32], [u8; 32], [u8; 32]) {
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, transcrito).extract(segredo);
    let um = |info: &[u8]| {
        let mut o = [0u8; 32];
        prk.expand(&[ROTULO, info], Len32).and_then(|okm| okm.fill(&mut o)).expect("hkdf");
        o
    };
    (um(b"conecta-para-recebe"), um(b"recebe-para-conecta"), um(b"codigo"))
}

fn codigo_de(k: &[u8; 32]) -> String {
    let n = u32::from_be_bytes([k[0], k[1], k[2], k[3]]) % 1_000_000;
    format!("{:03} {:03}", n / 1000, n % 1000)
}

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn de_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) { return None; }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

fn chaves() -> io::Result<(EphemeralPrivateKey, Vec<u8>)> {
    let rng = SystemRandom::new();
    let sk = EphemeralPrivateKey::generate(&X25519, &rng).map_err(|_| erro("sem gerador aleatório"))?;
    let pk = sk.compute_public_key().map_err(|_| erro("chave"))?.as_ref().to_vec();
    Ok((sk, pk))
}

fn segredo(sk: EphemeralPrivateKey, pk_outro: &[u8]) -> io::Result<Vec<u8>> {
    agree_ephemeral(sk, UnparsedPublicKey::new(&X25519, pk_outro), erro("chave do outro aparelho inválida"), |s| Ok(s.to_vec()))
}

/// Bytes aleatórios (identificador da sessão de descoberta).
pub fn aleatorio() -> u64 {
    let mut b = [0u8; 8];
    let _ = SystemRandom::new().fill(&mut b);
    u64::from_le_bytes(b)
}

const OCIOSO_PAREAR: Duration = Duration::from_secs(20);

/// Lado que conecta. `ola` é um texto curto (nome, versão…) que vai aberto, mas entra no transcrito.
pub fn parear_conectando(s: &mut TcpStream, ola: &str, parar: &AtomicBool) -> io::Result<Pareado> {
    let (sk, pk) = chaves()?;
    let compromisso = Sha256::digest(&pk);
    escrever_quadro(s, format!("{ola}\n{}", hex(&compromisso)).as_bytes())?;
    let r = String::from_utf8(ler_quadro(s, MAX_ABERTO, parar, OCIOSO_PAREAR)?).map_err(|_| erro("resposta inválida"))?;
    let (ola_outro, pk_hex) = r.rsplit_once('\n').ok_or_else(|| erro("resposta inválida"))?;
    let pk_outro = de_hex(pk_hex).filter(|k| k.len() == 32).ok_or_else(|| erro("chave do outro aparelho inválida"))?;
    escrever_quadro(s, hex(&pk).as_bytes())?;
    let t = transcrito(ola, &compromisso, ola_outro, &pk_outro, &pk);
    let seg = segredo(sk, &pk_outro)?;
    let (a, b, c) = derivar(&seg, &t);
    Ok(Pareado { codigo: codigo_de(&c), envio: Sentido::new(&a), recebe: Sentido::new(&b), ola_outro: ola_outro.into() })
}

/// Lado que recebe a conexão.
pub fn parear_recebendo(s: &mut TcpStream, ola: &str, parar: &AtomicBool) -> io::Result<Pareado> {
    let p = String::from_utf8(ler_quadro(s, MAX_ABERTO, parar, OCIOSO_PAREAR)?).map_err(|_| erro("pedido inválido"))?;
    let (ola_outro, comp_hex) = p.rsplit_once('\n').ok_or_else(|| erro("pedido inválido"))?;
    let compromisso = de_hex(comp_hex).filter(|k| k.len() == 32).ok_or_else(|| erro("pedido inválido"))?;
    let (sk, pk) = chaves()?;
    escrever_quadro(s, format!("{ola}\n{}", hex(&pk)).as_bytes())?;
    let r = String::from_utf8(ler_quadro(s, MAX_ABERTO, parar, OCIOSO_PAREAR)?).map_err(|_| erro("resposta inválida"))?;
    let pk_outro = de_hex(r.trim()).filter(|k| k.len() == 32).ok_or_else(|| erro("chave do outro aparelho inválida"))?;
    if Sha256::digest(&pk_outro).as_slice() != compromisso.as_slice() { return Err(erro("a chave do outro aparelho não bate com o compromisso")); }
    let mut c = [0u8; 32];
    c.copy_from_slice(&compromisso);
    let t = transcrito(ola_outro, &c.into(), ola, &pk, &pk_outro);
    let seg = segredo(sk, &pk_outro)?;
    let (a, b, cod) = derivar(&seg, &t);
    Ok(Pareado { codigo: codigo_de(&cod), envio: Sentido::new(&b), recebe: Sentido::new(&a), ola_outro: ola_outro.into() })
}

fn transcrito(ola_c: &str, comp: &sha2::digest::Output<Sha256>, ola_r: &str, pk_r: &[u8], pk_c: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    for parte in [ROTULO, ola_c.as_bytes(), comp.as_slice(), ola_r.as_bytes(), pk_r, pk_c] {
        h.update((parte.len() as u32).to_be_bytes());
        h.update(parte);
    }
    h.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn pareia_e_cifra() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let end = l.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
            let parar = AtomicBool::new(false);
            let mut p = parear_recebendo(&mut s, "B", &parar).unwrap();
            let q = ler_quadro(&mut s, MAX_QUADRO, &parar, Duration::from_secs(5)).unwrap();
            let msg = p.recebe.abrir(q).unwrap();
            let mut v = b"resposta".to_vec();
            p.envio.fechar(&mut v).unwrap();
            escrever_quadro(&mut s, &v).unwrap();
            (p.codigo, p.ola_outro, msg)
        });
        let mut s = TcpStream::connect(end).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        let parar = AtomicBool::new(false);
        let mut p = parear_conectando(&mut s, "A", &parar).unwrap();
        let mut v = b"oi".to_vec();
        p.envio.fechar(&mut v).unwrap();
        escrever_quadro(&mut s, &v).unwrap();
        let q = ler_quadro(&mut s, MAX_QUADRO, &parar, Duration::from_secs(5)).unwrap();
        assert_eq!(p.recebe.abrir(q).unwrap(), b"resposta");
        let (cod_b, ola_a, msg) = t.join().unwrap();
        assert_eq!(cod_b, p.codigo);
        assert_eq!(p.codigo.len(), 7);
        assert_eq!(ola_a, "A");
        assert_eq!(p.ola_outro, "B");
        assert_eq!(msg, b"oi");
    }

    #[test]
    fn alteracao_e_detectada() {
        let k = [7u8; 32];
        let (mut a, mut b) = (Sentido::new(&k), Sentido::new(&k));
        let mut v = b"saves".to_vec();
        a.fechar(&mut v).unwrap();
        v[0] ^= 1;
        assert!(b.abrir(v).is_err());
    }
}
