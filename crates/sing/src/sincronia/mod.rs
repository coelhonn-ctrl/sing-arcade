//! Sincronizar aparelhos na mesma rede (Configurações → Sincronizar).
//!
//! Só existe enquanto a tela de sincronização está aberta: abrir a tela cria uma thread que
//! anuncia o aparelho na rede (UDP, a cada 1,5 s) e espera conexão (TCP); fechar a tela para tudo.
//! Fora dela, nada roda e nenhuma porta fica aberta.
//!
//! Sessão: quem escolhe o aparelho conecta; os dois mostram o mesmo código de 6 dígitos e as
//! pessoas confirmam nas duas telas (veja `canal`). Daí em diante tudo vai cifrado:
//!   H apresentação (consoles e tipos que este aparelho entende)   G lista de jogos
//!   P plano (quem manda, o quê)   A aceito   Y recusado   U "atualize-se"   X cancelar
//!   M manifesto   N o que falta (e de onde continuar)   D pedaço   E fim do arquivo + SHA-256
//!   F fim da lista   R relatório
pub mod canal;
pub mod itens;
pub mod wifi;

use canal::{Pareado, Sentido};
use itens::{Chegando, Item, Jogo, Lugar, Origem, Plano, Recebendo, Tipo};
use std::collections::HashMap;
use std::io::{self, Read};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Porta da descoberta (UDP) e das conexões (TCP).
pub const PORTA: u16 = 47630;
/// Formato das mensagens. Mudou de jeito incompatível: sobe. As letras K, X e U nunca mudam,
/// para dois aparelhos de versões diferentes ainda conseguirem pedir atualização.
pub const PROTO: u32 = 1;
const PEDACO: usize = 256 << 10;
const VERSAO: &str = env!("CARGO_PKG_VERSION");

pub fn plataforma() -> &'static str {
    if cfg!(target_os = "android") { "Android" } else if cfg!(feature = "kms") { "Sing OS" } else if cfg!(windows) { "Windows" } else { "Linux" }
}

/// 0 iguais, 1 só o último número muda (ajuste), 2 versões diferentes de verdade.
pub fn distancia(a: &str, b: &str) -> u8 {
    let p = |v: &str| -> Vec<u32> { v.trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0)).collect() };
    let (x, y) = (p(a), p(b));
    if x == y { 0 } else if x.get(..2) == y.get(..2) { 1 } else { 2 }
}

/// a é mais nova que b?
pub fn mais_nova(a: &str, b: &str) -> bool {
    let p = |v: &str| -> Vec<u32> { v.trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0)).collect() };
    p(a) > p(b)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fase {
    Procurando,
    Conectando,
    /// os dois conferem o código
    Codigo,
    /// pareados: quem conectou escolhe o que fazer; o outro espera
    Pronto,
    /// chegou um plano para aceitar (lado que não conectou) ou esperando resposta (lado que conectou)
    Proposta,
    Preparando,
    Transferindo,
    Fim,
    Erro,
}

#[derive(Clone, Debug)]
pub struct Vizinho { pub nome: String, pub versao: String, pub plat: String, pub end: SocketAddr, id: String, visto: Instant }

#[derive(Clone, Debug)]
pub struct JogoRemoto { pub sys: Option<usize>, pub titulo: String, pub tam: u64 }

#[derive(Clone, Debug, Default)]
pub struct Outro {
    pub nome: String,
    pub versao: String,
    pub plat: String,
    pub proto: u32,
    pub sistemas: Vec<String>,
    pub tipos: Vec<String>,
    /// manda senhas de Wi-Fi (o Android não deixa ler)
    pub wifi: bool,
    pub jogos: Vec<JogoRemoto>,
    pub com_info: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Resumo {
    pub copiados: u32,
    pub iguais: u32,
    pub falhas: Vec<String>,
    pub fora_jogos: u32,
    pub fora_itens: u32,
    pub bytes: u64,
    pub segundos: f64,
    /// redes recebidas: a central entrega ao sistema (no Android, pela plataforma)
    pub wifi: Vec<wifi::Rede>,
    /// este aparelho recebeu perfis/configurações: a central relê tudo
    pub recarregar: bool,
    /// este aparelho foi quem recebeu
    pub recebeu: bool,
}

pub struct Estado {
    pub fase: Fase,
    pub iniciador: bool,
    pub codigo: String,
    pub confirmei: bool,
    pub outro: Outro,
    pub vizinhos: Vec<Vizinho>,
    pub plano: Option<Plano>,
    /// este aparelho é quem manda os arquivos
    pub mando: bool,
    pub msg: String,
    pub atual: String,
    pub total: u64,
    pub feito: u64,
    pub arqs_total: u32,
    pub arqs_feitos: u32,
    pub inicio: Option<Instant>,
    pub resumo: Resumo,
    pub pediu_atualizar: bool,
    pub meu_ip: String,
    pub porta: u16,
    pub descoberta: bool,
    /// lista de jogos deste aparelho, na ordem que o outro recebeu (o plano usa essas posições)
    pub meus_jogos: Vec<JogoRemoto>,
}

pub enum Cmd { Conectar(SocketAddr), Confirmar(bool), Plano(Plano), Responder(bool), PedirAtualizar, Voltar }

pub struct Sincronia { pub st: Arc<Mutex<Estado>>, tx: Sender<Cmd>, parar: Arc<AtomicBool>, cancelar: Arc<AtomicBool> }

impl Drop for Sincronia {
    fn drop(&mut self) { self.parar.store(true, Ordering::Relaxed); }
}

impl Sincronia {
    /// Abre a sincronização (a tela abriu). `nome` aparece no outro aparelho.
    pub fn abrir(nome: String, lugar: Lugar) -> Sincronia {
        let st = Arc::new(Mutex::new(Estado {
            fase: Fase::Procurando, iniciador: false, codigo: String::new(), confirmei: false, outro: Outro::default(), vizinhos: Vec::new(),
            plano: None, mando: false, msg: String::new(), atual: String::new(), total: 0, feito: 0, arqs_total: 0, arqs_feitos: 0, inicio: None,
            resumo: Resumo::default(), pediu_atualizar: false, meu_ip: ip_local().map(|i| i.to_string()).unwrap_or_default(), porta: 0, descoberta: false, meus_jogos: Vec::new(),
        }));
        let (tx, rx) = channel();
        let parar = Arc::new(AtomicBool::new(false));
        let cancelar = Arc::new(AtomicBool::new(false));
        let (s2, p2, c2) = (st.clone(), parar.clone(), cancelar.clone());
        let _ = std::thread::Builder::new().name("sincronia".into()).stack_size(256 << 10).spawn(move || principal(nome, lugar, s2, rx, p2, c2));
        Sincronia { st, tx, parar, cancelar }
    }
    pub fn cmd(&self, c: Cmd) { let _ = self.tx.send(c); }
    /// Para a sessão (também no meio de um arquivo) e volta a procurar aparelhos.
    pub fn cancelar(&self) {
        let f = self.st.lock().unwrap().fase;
        if f == Fase::Transferindo { self.cancelar.store(true, Ordering::Relaxed); }
        self.cmd(Cmd::Voltar);
    }
}

fn ip_local() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    // não manda nada: só pergunta ao sistema qual interface sairia para a rede
    s.connect("192.168.1.1:9").or_else(|_| s.connect("10.0.0.1:9")).ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|i| !i.is_unspecified() && !i.is_loopback())
}

fn porta_tcp() -> u16 { std::env::var("SING_SINC_PORTA").ok().and_then(|v| v.parse().ok()).unwrap_or(PORTA) }

fn principal(nome: String, lugar: Lugar, st: Arc<Mutex<Estado>>, rx: Receiver<Cmd>, parar: Arc<AtomicBool>, cancelar: Arc<AtomicBool>) {
    let id = canal::aleatorio();
    let udp = UdpSocket::bind(("0.0.0.0", PORTA)).ok();
    let udp_envio = UdpSocket::bind("0.0.0.0:0").ok();
    if let Some(u) = &udp { let _ = u.set_read_timeout(Some(Duration::from_millis(120))); }
    if let Some(u) = &udp_envio { let _ = u.set_broadcast(true); }
    let mut tcp = None;
    let base = porta_tcp();
    for p in base..base + 6 { if let Ok(l) = TcpListener::bind(("0.0.0.0", p)) { tcp = Some(l); break; } }
    let porta = tcp.as_ref().and_then(|l| l.local_addr().ok()).map(|a| a.port()).unwrap_or(0);
    if let Some(l) = &tcp { let _ = l.set_nonblocking(true); }
    {
        let mut s = st.lock().unwrap();
        s.porta = porta;
        s.descoberta = udp.is_some();
        if tcp.is_none() { s.fase = Fase::Erro; s.msg = "Não deu para abrir a conexão de rede deste aparelho.".into(); }
    }
    let mut ultimo = Instant::now() - Duration::from_secs(10);
    let mut buf = [0u8; 600];
    while !parar.load(Ordering::Relaxed) {
        let procurando = st.lock().unwrap().fase == Fase::Procurando;
        if procurando && ultimo.elapsed() > Duration::from_millis(1500) {
            ultimo = Instant::now();
            if let Some(u) = &udp_envio {
                let b = format!("SINGSYNC\t{PROTO}\t{id:x}\t{}\t{VERSAO}\t{}\t{porta}", nome.replace('\t', " "), plataforma());
                let _ = u.send_to(b.as_bytes(), (Ipv4Addr::BROADCAST, PORTA));
                // em PCs com várias placas, o broadcast geral pode sair pela placa errada
                if let Some(IpAddr::V4(ip)) = ip_local() { let o = ip.octets(); let _ = u.send_to(b.as_bytes(), (Ipv4Addr::new(o[0], o[1], o[2], 255), PORTA)); }
                // duas centrais no mesmo computador (testes) também se acham
                let _ = u.send_to(b.as_bytes(), (Ipv4Addr::LOCALHOST, PORTA));
            }
        }
        match &udp {
            Some(u) => if let Ok((n, de)) = u.recv_from(&mut buf) { anuncio(&st, &buf[..n], de, id); },
            None => std::thread::sleep(Duration::from_millis(120)),
        }
        st.lock().unwrap().vizinhos.retain(|v| v.visto.elapsed() < Duration::from_secs(6));
        if let Some(l) = &tcp {
            if let Ok((s, _)) = l.accept() {
                if procurando { rodar_sessao(s, false, &nome, &lugar, &st, &rx, &parar, &cancelar); } else { drop(s); }
            }
        }
        loop {
            match rx.try_recv() {
                Ok(Cmd::Conectar(a)) => {
                    st.lock().unwrap().fase = Fase::Conectando;
                    match TcpStream::connect_timeout(&a, Duration::from_secs(5)) {
                        Ok(s) => rodar_sessao(s, true, &nome, &lugar, &st, &rx, &parar, &cancelar),
                        Err(e) => {
                            let por = match e.kind() {
                                io::ErrorKind::ConnectionRefused => "a tela de sincronização não está aberta lá".to_string(),
                                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => "o outro aparelho não respondeu (mesma rede?)".to_string(),
                                _ => e.to_string(),
                            };
                            let mut s = st.lock().unwrap(); s.fase = Fase::Erro; s.msg = format!("Não conectou em {a}: {por}.");
                        }
                    }
                }
                Ok(Cmd::Voltar) => { let mut s = st.lock().unwrap(); s.fase = Fase::Procurando; s.msg.clear(); s.plano = None; }
                Ok(_) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
    }
}

fn anuncio(st: &Mutex<Estado>, b: &[u8], de: SocketAddr, id: u64) {
    let Ok(t) = std::str::from_utf8(b) else { return };
    let c: Vec<&str> = t.split('\t').collect();
    if c.len() < 7 || c[0] != "SINGSYNC" || c[2] == format!("{id:x}") { return; }
    let Ok(porta) = c[6].parse::<u16>() else { return };
    let end = SocketAddr::new(de.ip(), porta);
    let mut s = st.lock().unwrap();
    let v = Vizinho { nome: c[3].chars().take(40).collect(), versao: c[4].chars().take(16).collect(), plat: c[5].chars().take(12).collect(), end, id: c[2].chars().take(20).collect(), visto: Instant::now() };
    // o mesmo aparelho pode chegar por dois caminhos (rede e o próprio computador): fica um, o da rede
    match s.vizinhos.iter_mut().find(|x| x.id == v.id) {
        Some(x) => { let manter = !x.end.ip().is_loopback() && end.ip().is_loopback(); let e0 = x.end; *x = v; if manter { x.end = e0; } }
        None => s.vizinhos.push(v),
    }
}

fn rodar_sessao(s: TcpStream, ini: bool, nome: &str, lugar: &Lugar, st: &Arc<Mutex<Estado>>, rx: &Receiver<Cmd>, parar: &Arc<AtomicBool>, cancelar: &Arc<AtomicBool>) {
    cancelar.store(false, Ordering::Relaxed);
    {
        let mut e = st.lock().unwrap();
        e.fase = Fase::Conectando; e.iniciador = ini; e.codigo.clear(); e.confirmei = false; e.outro = Outro::default(); e.plano = None;
        e.mando = false; e.msg.clear(); e.atual.clear(); e.total = 0; e.feito = 0; e.arqs_total = 0; e.arqs_feitos = 0; e.inicio = None;
        e.resumo = Resumo::default(); e.vizinhos.clear();
    }
    let fim_sessao = Arc::new(AtomicBool::new(false));
    let r = Sessao::nova(s, ini, nome, lugar.clone(), st.clone(), parar.clone(), cancelar.clone(), fim_sessao.clone()).and_then(|mut x| x.rodar(rx));
    fim_sessao.store(true, Ordering::Relaxed);
    let mut e = st.lock().unwrap();
    match r {
        Ok(()) => { e.fase = Fase::Fim; if let Some(t) = e.inicio { e.resumo.segundos = t.elapsed().as_secs_f64(); } }
        Err(m) => { e.fase = Fase::Erro; e.msg = m; }
    }
}

type Msg = Result<Vec<u8>, String>;

struct Sessao {
    s: TcpStream,
    envio: Sentido,
    rxm: Receiver<Msg>,
    ini: bool,
    lugar: Lugar,
    st: Arc<Mutex<Estado>>,
    parar: Arc<AtomicBool>,
    cancelar: Arc<AtomicBool>,
    local_ok: bool,
    remoto_ok: bool,
    pareado: bool,
    jogos: Vec<Jogo>,
    plano: Option<Plano>,
    // lado que manda
    itens: Vec<Item>,
    // lado que recebe
    chegando: Vec<Option<Chegando>>,
    destinos: HashMap<usize, (PathBuf, u64)>,
    cur: Option<(usize, Recebendo)>,
    especiais: Vec<(Tipo, String, Vec<u8>)>,
    falhou: HashMap<usize, String>,
    tentativas: u32,
    ult_dado: Instant,
    antes: PathBuf,
}

fn txt(v: &[u8]) -> String { String::from_utf8_lossy(v).into_owned() }

impl Sessao {
    fn nova(mut s: TcpStream, ini: bool, nome: &str, lugar: Lugar, st: Arc<Mutex<Estado>>, parar: Arc<AtomicBool>, cancelar: Arc<AtomicBool>, fim: Arc<AtomicBool>) -> Result<Sessao, String> {
        let _ = s.set_nodelay(true);
        let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
        let _ = s.set_write_timeout(Some(Duration::from_secs(60)));
        let ola = format!("SING\t{PROTO}\t{VERSAO}\t{}\t{}", plataforma(), nome.replace(['\t', '\n'], " "));
        let p: Pareado = if ini { canal::parear_conectando(&mut s, &ola, &parar) } else { canal::parear_recebendo(&mut s, &ola, &parar) }
            .map_err(|e| format!("Não deu para parear: {e}"))?;
        let c: Vec<&str> = p.ola_outro.split('\t').collect();
        if c.len() < 5 || c[0] != "SING" { return Err("O outro lado não é uma Sing Arcade.".into()); }
        {
            let mut e = st.lock().unwrap();
            e.codigo = p.codigo.clone();
            e.outro.proto = c[1].parse().unwrap_or(0);
            e.outro.versao = c[2].chars().take(16).collect();
            e.outro.plat = c[3].chars().take(12).collect();
            e.outro.nome = c[4].chars().take(40).collect();
            e.fase = Fase::Codigo;
        }
        // leitor: decifra o que chega e entrega em fila curta (se o disco atrasar, a rede espera)
        let (txm, rxm) = sync_channel::<Msg>(16);
        let mut rs = s.try_clone().map_err(|e| e.to_string())?;
        let mut recebe = p.recebe;
        let p2 = parar.clone();
        let _ = std::thread::Builder::new().name("sincronia-leitor".into()).stack_size(128 << 10).spawn(move || {
            let junto = AtomicBool::new(false);
            loop {
                if fim.load(Ordering::Relaxed) || p2.load(Ordering::Relaxed) { junto.store(true, Ordering::Relaxed); }
                let r = canal::ler_quadro(&mut rs, canal::MAX_QUADRO + 64, &junto, Duration::from_secs(24 * 3600))
                    .and_then(|q| recebe.abrir(q));
                let fim_agora = r.is_err();
                if txm.send(r.map_err(|e| match e.kind() {
                    io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted => "O outro aparelho saiu da sincronização.".to_string(),
                    io::ErrorKind::Interrupted => "parado".to_string(),
                    _ => format!("A conexão caiu: {e}"),
                })).is_err() || fim_agora { break; }
            }
        });
        let antes = lugar.user.join(itens::ANTES).join(format!("{}", crate::library::now()));
        Ok(Sessao {
            s, envio: p.envio, rxm, ini, lugar, st, parar, cancelar, local_ok: false, remoto_ok: false, pareado: false, jogos: Vec::new(), plano: None,
            itens: Vec::new(), chegando: Vec::new(), destinos: HashMap::new(), cur: None, especiais: Vec::new(), falhou: HashMap::new(), tentativas: 0,
            ult_dado: Instant::now(), antes,
        })
    }

    fn mandar(&mut self, tipo: u8, corpo: &[u8]) -> Result<(), String> {
        let mut v = Vec::with_capacity(1 + corpo.len() + 16);
        v.push(tipo);
        v.extend_from_slice(corpo);
        self.envio.fechar(&mut v).map_err(|e| e.to_string())?;
        canal::escrever_quadro(&mut self.s, &v).map_err(|e| match e.kind() {
            io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted => "O outro aparelho saiu da sincronização. O que já passou fica; da próxima vez continua dali.".to_string(),
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => "O outro aparelho parou de responder (a rede caiu?). Da próxima vez continua dali.".to_string(),
            _ => format!("A conexão caiu: {e}"),
        })
    }

    fn e(&self) -> std::sync::MutexGuard<'_, Estado> { self.st.lock().unwrap() }

    fn rodar(&mut self, rx: &Receiver<Cmd>) -> Result<(), String> {
        loop {
            if self.parar.load(Ordering::Relaxed) { let _ = self.mandar(b'X', "O outro aparelho fechou a sincronização.".as_bytes()); return Err("Fechado.".into()); }
            loop {
                match rx.try_recv() {
                    Ok(c) => if self.comando(c)? { return Ok(()); },
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Err("Fechado.".into()),
                }
            }
            match self.rxm.recv_timeout(Duration::from_millis(100)) {
                Ok(Ok(m)) => if self.mensagem(m)? { return Ok(()); },
                Ok(Err(e)) => return Err(e),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err("A conexão caiu.".into()),
            }
            let parado = self.e().fase == Fase::Transferindo && !self.e().mando && self.ult_dado.elapsed() > Duration::from_secs(90);
            if parado { return Err("O outro aparelho parou de mandar. Sincronize de novo: continua de onde parou.".into()); }
        }
    }

    /// true = sessão terminou bem
    fn comando(&mut self, c: Cmd) -> Result<bool, String> {
        match c {
            Cmd::Confirmar(true) if !self.local_ok => {
                self.local_ok = true;
                self.e().confirmei = true;
                self.mandar(b'K', b"")?;
                if self.remoto_ok { self.pareou()?; }
            }
            Cmd::Confirmar(false) => {
                let _ = self.mandar(b'X', "Os códigos não eram iguais na outra tela.".as_bytes());
                return Err("Pareamento cancelado: os códigos não eram iguais. Se não foi engano, alguém pode estar tentando se passar pelo outro aparelho.".into());
            }
            Cmd::Plano(p) if self.ini && self.pareado => {
                self.mandar(b'P', p.json().as_bytes())?;
                { let mut e = self.e(); e.plano = Some(p.clone()); e.fase = Fase::Proposta; e.msg.clear(); }
                self.plano = Some(p);
            }
            Cmd::Responder(sim) if !self.ini && self.plano.is_some() => {
                if !sim {
                    self.mandar(b'Y', b"")?;
                    self.plano = None;
                    let mut e = self.e(); e.plano = None; e.fase = Fase::Pronto;
                } else {
                    self.mandar(b'A', b"")?;
                    let p = self.plano.clone().unwrap();
                    self.comecar(!p.enviar)?;
                }
            }
            Cmd::PedirAtualizar => self.mandar(b'U', b"")?,
            Cmd::Voltar => {
                let _ = self.mandar(b'X', "O outro aparelho cancelou.".as_bytes());
                return Err("Você cancelou. O que já chegou fica guardado e a próxima sincronização continua dali.".into());
            }
            _ => {}
        }
        Ok(false)
    }

    fn pareou(&mut self) -> Result<(), String> {
        self.pareado = true;
        self.jogos = itens::jogos_locais(&self.lugar.lib);
        let sistemas: Vec<&str> = crate::systems::SYSTEMS.iter().map(|s| s.id).collect();
        let tipos: Vec<&str> = itens::TIPOS.iter().map(|t| t.nome()).collect();
        let h = serde_json::json!({"sistemas": sistemas, "tipos": tipos, "wifi": wifi::exporta()}).to_string();
        self.mandar(b'H', h.as_bytes())?;
        let mut g = String::new();
        for j in &self.jogos { g += &format!("{}\t{}\t{}\n", crate::systems::SYSTEMS[j.sys].id, j.titulo.replace(['\t', '\n'], " "), j.tam); }
        self.mandar(b'G', g.as_bytes())?;
        let meus = self.jogos.iter().map(|j| JogoRemoto { sys: Some(j.sys), titulo: j.titulo.clone(), tam: j.tam }).collect();
        let mut e = self.e();
        e.meus_jogos = meus;
        e.fase = Fase::Pronto;
        Ok(())
    }

    fn mensagem(&mut self, m: Vec<u8>) -> Result<bool, String> {
        let Some((&t, corpo)) = m.split_first() else { return Ok(false) };
        if !self.pareado && !matches!(t, b'K' | b'X' | b'U') { return Ok(false); }
        match t {
            b'K' => { self.remoto_ok = true; if self.local_ok && !self.pareado { self.pareou()?; } }
            b'X' => return Err(if corpo.is_empty() { "O outro aparelho cancelou.".into() } else { txt(corpo) }),
            b'U' => self.e().pediu_atualizar = true,
            b'H' => {
                let v: serde_json::Value = serde_json::from_slice(corpo).unwrap_or_default();
                let lista = |k: &str| -> Vec<String> { v[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
                let mut e = self.e();
                e.outro.sistemas = lista("sistemas");
                e.outro.tipos = lista("tipos");
                e.outro.wifi = v["wifi"].as_bool().unwrap_or(false);
                e.outro.com_info = true;
            }
            b'G' => {
                let j: Vec<JogoRemoto> = txt(corpo).lines().filter_map(|l| {
                    let c: Vec<&str> = l.split('\t').collect();
                    (c.len() >= 3).then(|| JogoRemoto { sys: crate::systems::by_id(c[0]), titulo: c[1].into(), tam: c[2].parse().unwrap_or(0) })
                }).collect();
                self.e().outro.jogos = j;
            }
            b'P' if !self.ini => {
                let p = Plano::de_json(&txt(corpo)).ok_or("Plano inválido do outro aparelho.")?;
                let mut e = self.e(); e.plano = Some(p.clone()); e.fase = Fase::Proposta;
                drop(e);
                self.plano = Some(p);
            }
            b'Y' if self.ini => { let mut e = self.e(); e.fase = Fase::Pronto; e.plano = None; e.msg = "O outro aparelho recusou.".into(); }
            b'A' if self.ini => { let enviar = self.plano.as_ref().map(|p| p.enviar).unwrap_or(false); self.comecar(enviar)?; }
            b'M' => self.recebeu_manifesto(corpo)?,
            b'N' => { self.mandar_arquivos(corpo)?; }
            b'D' => self.dado(corpo)?,
            b'E' => self.fim_arquivo(corpo)?,
            b'F' => return self.fim_lista(),
            b'R' => {
                let v: serde_json::Value = serde_json::from_slice(corpo).unwrap_or_default();
                let mut e = self.e();
                e.resumo.copiados = v["copiados"].as_u64().unwrap_or(0) as u32;
                e.resumo.iguais = v["iguais"].as_u64().unwrap_or(0) as u32;
                e.resumo.falhas = v["falhas"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                return Ok(true);
            }
            _ => {}
        }
        Ok(false)
    }

    /// Plano aceito. `mando`: este aparelho é a origem.
    fn comecar(&mut self, mando: bool) -> Result<(), String> {
        { let mut e = self.e(); e.mando = mando; e.fase = Fase::Preparando; e.inicio = Some(Instant::now()); e.resumo.recebeu = !mando; }
        if !mando { return Ok(()); }
        let p = self.plano.clone().ok_or("sem plano")?;
        let outro = self.e().outro.clone();
        let ac = itens::Aceita {
            sistemas: outro.sistemas.iter().cloned().collect(),
            tipos: outro.tipos.iter().cloned().collect(),
            mesma_plataforma: outro.plat == plataforma(),
        };
        let redes = if p.modo == itens::Modo::Meu { wifi::exportar(&self.lugar.user) } else { Vec::new() };
        let (v, fora) = itens::manifesto(&self.lugar, &self.jogos, &p, &ac, redes);
        { let mut e = self.e(); e.resumo.fora_jogos = fora.jogos; e.resumo.fora_itens = fora.itens; }
        self.mandar(b'M', itens::manifesto_texto(&v).as_bytes())?;
        self.itens = v;
        Ok(())
    }

    // ---------- quem recebe ----------
    fn recebeu_manifesto(&mut self, corpo: &[u8]) -> Result<(), String> {
        self.chegando = itens::ler_manifesto(&txt(corpo));
        let pastas = itens::pastas_rom(&self.lugar.rom_dir());
        let mut falta = String::new();
        let (mut total, mut n, mut iguais) = (0u64, 0u32, 0u32);
        for (i, c) in self.chegando.iter().enumerate() {
            let Some(c) = c else { continue };
            let Some(dst) = itens::destino(&self.lugar, &pastas, c.tipo, &c.rel) else { continue };
            match itens::falta(c, &dst) {
                None => iguais += 1,
                Some(desde) => { falta += &format!("{i}\t{desde}\n"); total += c.tam - desde.min(c.tam); n += 1; self.destinos.insert(i, (dst, desde)); }
            }
        }
        {
            let mut e = self.e();
            e.total = total; e.arqs_total = n; e.resumo.iguais = iguais; e.fase = Fase::Transferindo;
        }
        self.ult_dado = Instant::now();
        self.mandar(b'N', falta.as_bytes())
    }

    fn dado(&mut self, corpo: &[u8]) -> Result<(), String> {
        self.ult_dado = Instant::now();
        if corpo.len() < 4 { return Err("pedaço inválido".into()); }
        let idx = u32::from_be_bytes([corpo[0], corpo[1], corpo[2], corpo[3]]) as usize;
        if self.cur.as_ref().map(|c| c.0) != Some(idx) {
            let (Some(Some(c)), Some((dst, desde))) = (self.chegando.get(idx), self.destinos.get(&idx)) else { return Err("pedaço de arquivo que não foi pedido".into()) };
            let r = Recebendo::abrir(c.clone(), dst.clone(), *desde).map_err(|e| format!("Não deu para gravar {}: {e}", c.rel))?;
            self.e().atual = c.rel.clone();
            self.cur = Some((idx, r));
        }
        let (_, r) = self.cur.as_mut().unwrap();
        r.escrever(&corpo[4..]).map_err(|e| format!("Não deu para gravar {}: {e}", r.c.rel))?;
        self.e().feito += (corpo.len() - 4) as u64;
        Ok(())
    }

    fn fim_arquivo(&mut self, corpo: &[u8]) -> Result<(), String> {
        self.ult_dado = Instant::now();
        if corpo.len() != 36 { return Err("fim de arquivo inválido".into()); }
        let idx = u32::from_be_bytes([corpo[0], corpo[1], corpo[2], corpo[3]]) as usize;
        let mut h = [0u8; 32];
        h.copy_from_slice(&corpo[4..]);
        // arquivo vazio não manda pedaço nenhum
        if self.cur.as_ref().map(|c| c.0) != Some(idx) { self.dado(&corpo[..4])?; }
        let (_, r) = self.cur.take().unwrap();
        let (tipo, rel) = (r.c.tipo, r.c.rel.clone());
        match r.fechar(h, &self.antes) {
            Ok(Some(mem)) => { self.especiais.push((tipo, rel, mem)); self.falhou.remove(&idx); self.e().arqs_feitos += 1; }
            Ok(None) => { self.falhou.remove(&idx); let mut e = self.e(); e.arqs_feitos += 1; e.resumo.copiados += 1; }
            Err(e) => { self.falhou.insert(idx, format!("{rel}: {e}")); }
        }
        Ok(())
    }

    fn fim_lista(&mut self) -> Result<bool, String> {
        // o que chegou com defeito passa de novo, do começo (até 2 vezes)
        if !self.falhou.is_empty() && self.tentativas < 2 {
            self.tentativas += 1;
            let mut s = String::new();
            for &i in self.falhou.keys() {
                if let Some((_, desde)) = self.destinos.get_mut(&i) { *desde = 0; }
                s += &format!("{i}\t0\n");
            }
            self.mandar(b'N', s.as_bytes())?;
            return Ok(false);
        }
        self.aplicar_especiais();
        let falhas: Vec<String> = self.falhou.values().cloned().collect();
        let (copiados, iguais) = { let e = self.e(); (e.resumo.copiados, e.resumo.iguais) };
        { let mut e = self.e(); e.resumo.falhas = falhas.clone(); e.resumo.bytes = e.feito; }
        let r = serde_json::json!({"copiados": copiados, "iguais": iguais, "falhas": falhas}).to_string();
        let _ = self.mandar(b'R', r.as_bytes());
        self.lugar.lib.scan_async();
        Ok(true)
    }

    fn aplicar_especiais(&mut self) {
        let pastas = itens::pastas_rom(&self.lugar.rom_dir());
        let mut recarregar = false;
        for (tipo, rel, mem) in std::mem::take(&mut self.especiais) {
            let t = txt(&mem);
            match tipo {
                Tipo::Cfg => { self.lugar.lib.aplicar_cfg(&t); recarregar = true; }
                Tipo::Tempo => {
                    let v: Vec<_> = t.lines().filter_map(|l| {
                        let c: Vec<&str> = l.split('\t').collect();
                        if c.len() < 5 { return None; }
                        let p = itens::destino(&self.lugar, &pastas, Tipo::Rom, c[0])?;
                        let sys = crate::systems::by_id(c[0].split('/').next()?)?;
                        let n = |i: usize| c[i].parse::<i64>().unwrap_or(0);
                        Some((p.to_string_lossy().into_owned(), sys, n(1), n(2), n(3), n(4)))
                    }).collect();
                    self.lugar.lib.mesclar_tempo(&v);
                }
                Tipo::Caminhos => {
                    let novo = itens::traduzir_caminhos(&self.lugar, &pastas, &t);
                    let _ = itens::gravar_atomico(&self.lugar.data.join(&rel), novo.as_bytes());
                    recarregar = true;
                }
                Tipo::Wifi => {
                    let r: Vec<wifi::Rede> = t.lines().filter_map(|l| l.split_once('\t').map(|(a, b)| (a.to_string(), b.to_string()))).collect();
                    self.e().resumo.wifi = r;
                }
                _ => {}
            }
        }
        if self.plano.as_ref().is_some_and(|p| p.modo == itens::Modo::Meu) { recarregar = true; }
        self.e().resumo.recarregar = recarregar;
    }

    // ---------- quem manda ----------
    fn mandar_arquivos(&mut self, corpo: &[u8]) -> Result<(), String> {
        let pedidos: Vec<(usize, u64)> = txt(corpo).lines().filter_map(|l| {
            let (a, b) = l.split_once('\t')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        }).filter(|(i, d): &(usize, u64)| *i < self.itens.len() && *d <= self.itens[*i].tam).collect();
        {
            let mut e = self.e();
            if e.fase != Fase::Transferindo {
                e.total = pedidos.iter().map(|(i, d)| self.itens[*i].tam - d).sum();
                e.arqs_total = pedidos.len() as u32;
                e.resumo.iguais = (self.itens.len() - pedidos.len()) as u32;
            }
            e.fase = Fase::Transferindo;
        }
        let mut buf = vec![0u8; PEDACO];
        for (idx, desde) in pedidos {
            let it = self.itens[idx].clone();
            self.e().atual = it.rel.clone();
            let mut h = <sha2::Sha256 as sha2::Digest>::new();
            let id = (idx as u32).to_be_bytes();
            match &it.origem {
                Origem::Mem(v) => {
                    sha2::Digest::update(&mut h, v);
                    let mut c = id.to_vec(); c.extend_from_slice(v);
                    self.mandar(b'D', &c)?;
                    self.e().feito += v.len() as u64;
                }
                Origem::Arquivo(p) => {
                    let mut f = std::fs::File::open(p).map_err(|e| format!("Não deu para ler {}: {e}", it.rel))?;
                    // o pedaço que o outro já tem entra no SHA-256 sem passar pela rede
                    let mut lido = 0u64;
                    while lido < desde {
                        let k = f.read(&mut buf[..((desde - lido).min(PEDACO as u64)) as usize]).map_err(|e| e.to_string())?;
                        if k == 0 { break; }
                        sha2::Digest::update(&mut h, &buf[..k]);
                        lido += k as u64;
                    }
                    let mut total = lido;
                    loop {
                        let k = f.read(&mut buf).map_err(|e| format!("Não deu para ler {}: {e}", it.rel))?;
                        if k == 0 || total >= it.tam { break; }
                        let k = k.min((it.tam - total) as usize);
                        sha2::Digest::update(&mut h, &buf[..k]);
                        let mut c = Vec::with_capacity(4 + k);
                        c.extend_from_slice(&id);
                        c.extend_from_slice(&buf[..k]);
                        self.mandar(b'D', &c)?;
                        total += k as u64;
                        self.e().feito += k as u64;
                        self.atender()?;
                    }
                }
            }
            let mut c = id.to_vec();
            c.extend_from_slice(&sha2::Digest::finalize(h));
            self.mandar(b'E', &c)?;
            let mut e = self.e(); e.arqs_feitos += 1; e.resumo.bytes = e.feito;
        }
        self.mandar(b'F', b"")?;
        Ok(())
    }

    /// No meio de um arquivo: confere se a pessoa cancelou ou se o outro saiu.
    fn atender(&mut self) -> Result<(), String> {
        if self.parar.load(Ordering::Relaxed) { let _ = self.mandar(b'X', "O outro aparelho fechou a sincronização.".as_bytes()); return Err("Fechado.".into()); }
        if self.cancelar.swap(false, Ordering::Relaxed) {
            let _ = self.mandar(b'X', "O outro aparelho cancelou.".as_bytes());
            return Err("Você cancelou. O que já chegou fica guardado e a próxima sincronização continua dali.".into());
        }
        match self.rxm.try_recv() {
            Ok(Ok(m)) if m.first() == Some(&b'X') => Err(txt(&m[1..])),
            Ok(Err(e)) => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;

    fn esperar(s: &Sincronia, f: Fase) -> std::sync::MutexGuard<'_, Estado> {
        let t = Instant::now();
        loop {
            {
                let e = s.st.lock().unwrap();
                if e.fase == f { return e; }
                assert!(t.elapsed() < Duration::from_secs(20), "esperando {f:?}, está em {:?}: {}", e.fase, e.msg);
                assert!(e.fase != Fase::Erro || f == Fase::Procurando, "erro: {}", e.msg);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn aparelho(nome: &str) -> (PathBuf, Lugar) {
        let d = std::env::temp_dir().join(format!("sing-sinc-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("ROMs")).unwrap();
        std::fs::write(d.join("central.cfg"), format!("rom_dir={}\nsmooth=1\n", d.join("ROMs").display())).unwrap();
        let lib = Library::new(&d);
        lib.load(&d);
        (d.clone(), Lugar { data: d.clone(), user: d.clone(), perfil: crate::profiles::MAIN.into(), lib })
    }

    #[test]
    fn dois_aparelhos_ponta_a_ponta() {
        std::env::set_var("SING_SINC_PORTA", "47700");
        let (da, la) = aparelho("a");
        let (db, lb) = aparelho("b");
        // A tem um jogo de Super NES (dentro de subpasta), um de PS1 com faixas, capa, save e estado
        let rom: Vec<u8> = (0..700_000u32).map(|i| (i * 7 % 253) as u8).collect();
        std::fs::create_dir_all(da.join("ROMs/Super Nintendo/RPG")).unwrap();
        std::fs::write(da.join("ROMs/Super Nintendo/RPG/Jogo (USA).sfc"), &rom).unwrap();
        std::fs::create_dir_all(da.join("ROMs/ps1/Disco")).unwrap();
        std::fs::write(da.join("ROMs/ps1/Disco/d.cue"), "FILE \"d.bin\" BINARY\n").unwrap();
        std::fs::write(da.join("ROMs/ps1/Disco/d.bin"), vec![9u8; 1_300_000]).unwrap();
        std::fs::create_dir_all(da.join("saves")).unwrap();
        std::fs::write(da.join("saves/Jogo (USA).srm"), b"save A").unwrap();
        std::fs::create_dir_all(da.join("estados")).unwrap();
        std::fs::write(da.join("estados/Jogo (USA).state1"), b"estado A").unwrap();
        let snes = crate::systems::by_id("snes").unwrap();
        let ps1 = crate::systems::by_id("ps1").unwrap();
        let p1 = da.join("ROMs/Super Nintendo/RPG/Jogo (USA).sfc").to_string_lossy().into_owned();
        let p2 = da.join("ROMs/ps1/Disco/d.cue").to_string_lossy().into_owned();
        la.lib.mesclar_tempo(&[(p1.clone(), snes, 1, 2, 3600, 4), (p2, ps1, 1, 0, 0, 0)]);
        let g = la.lib.data.lock().unwrap().games[0].clone();
        let capa = crate::library::cover_path(&da, &g, false);
        std::fs::create_dir_all(capa.parent().unwrap()).unwrap();
        std::fs::write(&capa, b"png").unwrap();
        std::fs::write(da.join("perfis.txt"), "principal\tCoelho\t8E7CFF\t0\n").unwrap();
        std::fs::create_dir_all(da.join("conquistas")).unwrap();
        std::fs::write(da.join("conquistas/conta.txt"), "coelho\ttoken").unwrap();
        // B já tinha um save do mesmo jogo: tem que ir para a pasta de guardados
        std::fs::create_dir_all(db.join("saves")).unwrap();
        std::fs::write(db.join("saves/Jogo (USA).srm"), b"save B antigo").unwrap();

        let a = Sincronia::abrir("Aparelho A".into(), la.clone());
        let b = Sincronia::abrir("Aparelho B".into(), lb.clone());
        std::thread::sleep(Duration::from_millis(300));
        let pb = b.st.lock().unwrap().porta;
        assert_ne!(pb, 0);
        a.cmd(Cmd::Conectar(SocketAddr::from(([127, 0, 0, 1], pb))));
        let ca = esperar(&a, Fase::Codigo).codigo.clone();
        let cb = esperar(&b, Fase::Codigo).codigo.clone();
        assert_eq!(ca, cb);
        assert_eq!(b.st.lock().unwrap().outro.nome, "Aparelho A");
        a.cmd(Cmd::Confirmar(true));
        b.cmd(Cmd::Confirmar(true));
        drop(esperar(&a, Fase::Pronto));
        drop(esperar(&b, Fase::Pronto));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(a.st.lock().unwrap().outro.jogos.len(), 0);
        assert_eq!(b.st.lock().unwrap().outro.jogos.len(), 2);
        // 1ª: clonar como meu, A manda
        a.cmd(Cmd::Plano(Plano { enviar: true, modo: itens::Modo::Meu, sistema: String::new(), jogos: vec![], saves: true }));
        assert_eq!(esperar(&b, Fase::Proposta).plano.as_ref().unwrap().modo, itens::Modo::Meu);
        b.cmd(Cmd::Responder(true));
        let ea = esperar(&a, Fase::Fim);
        assert!(ea.resumo.falhas.is_empty(), "{:?}", ea.resumo.falhas);
        drop(ea);
        let eb = esperar(&b, Fase::Fim);
        assert!(eb.resumo.recarregar);
        drop(eb);
        let rb = itens::pastas_rom(&db.join("ROMs"));
        assert_eq!(std::fs::read(rb[&snes].join("RPG/Jogo (USA).sfc")).unwrap(), rom);
        assert_eq!(std::fs::read(db.join("ROMs/ps1/Disco/d.bin")).unwrap().len(), 1_300_000);
        assert_eq!(std::fs::read(db.join("saves/Jogo (USA).srm")).unwrap(), b"save A");
        assert_eq!(std::fs::read(db.join("estados/Jogo (USA).state1")).unwrap(), b"estado A");
        assert!(std::fs::read_to_string(db.join("conquistas/conta.txt")).unwrap().contains("token"));
        assert!(db.join(capa.strip_prefix(&da).unwrap()).is_file());
        assert!(lb.lib.settings().smooth);
        assert_eq!(lb.lib.settings().rom_dir, db.join("ROMs").to_string_lossy());
        let guardado = std::fs::read_dir(db.join(itens::ANTES)).unwrap().next().unwrap().unwrap().path().join("usuario/saves/Jogo (USA).srm");
        assert_eq!(std::fs::read(guardado).unwrap(), b"save B antigo");
        let segs = lb.lib.data.lock().unwrap().games.iter().find(|g| g.sys == snes).map(|g| g.seconds);
        assert_eq!(segs, Some(3600));
        // 2ª: B escolhe trazer de A só o jogo de PS1; nada muda (já está igual), nada passa de novo
        a.cmd(Cmd::Voltar);
        b.cmd(Cmd::Voltar);
        drop(esperar(&a, Fase::Procurando));
        drop(esperar(&b, Fase::Procurando));
        let pa = a.st.lock().unwrap().porta;
        b.cmd(Cmd::Conectar(SocketAddr::from(([127, 0, 0, 1], pa))));
        drop(esperar(&a, Fase::Codigo));
        drop(esperar(&b, Fase::Codigo));
        a.cmd(Cmd::Confirmar(true));
        b.cmd(Cmd::Confirmar(true));
        drop(esperar(&b, Fase::Pronto));
        std::thread::sleep(Duration::from_millis(200));
        let lista = b.st.lock().unwrap().outro.jogos.clone();
        let i = lista.iter().position(|j| j.sys == Some(ps1)).unwrap();
        b.cmd(Cmd::Plano(Plano { enviar: false, modo: itens::Modo::Escolha, sistema: String::new(), jogos: vec![i], saves: false }));
        drop(esperar(&a, Fase::Proposta));
        a.cmd(Cmd::Responder(true));
        let eb = esperar(&b, Fase::Fim);
        assert_eq!(eb.resumo.copiados, 0);
        assert_eq!(eb.resumo.iguais, 2);
        drop(eb);
        // 3ª: códigos diferentes = recusar; nada passa
        b.cmd(Cmd::Voltar);
        a.cmd(Cmd::Voltar);
        drop(esperar(&b, Fase::Procurando));
        drop(esperar(&a, Fase::Procurando));
        b.cmd(Cmd::Conectar(SocketAddr::from(([127, 0, 0, 1], pa))));
        drop(esperar(&a, Fase::Codigo));
        a.cmd(Cmd::Confirmar(false));
        let t = Instant::now();
        while b.st.lock().unwrap().fase != Fase::Erro { assert!(t.elapsed() < Duration::from_secs(10)); std::thread::sleep(Duration::from_millis(20)); }
        drop(a);
        drop(b);
        let _ = std::fs::remove_dir_all(&da);
        let _ = std::fs::remove_dir_all(&db);
    }

    /// Corte no meio: o arquivo antigo não é tocado e a próxima vez continua de onde parou.
    #[test]
    fn corte_no_meio_e_retomada() {
        std::env::set_var("SING_SINC_PORTA", "47720");
        let (da, la) = aparelho("corte-a");
        let (db, lb) = aparelho("corte-b");
        let rom: Vec<u8> = (0..48_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
        std::fs::create_dir_all(da.join("ROMs/psp")).unwrap();
        std::fs::write(da.join("ROMs/psp/Grande.iso"), &rom).unwrap();
        let psp = crate::systems::by_id("psp").unwrap();
        la.lib.mesclar_tempo(&[(da.join("ROMs/psp/Grande.iso").to_string_lossy().into_owned(), psp, 1, 0, 0, 0)]);
        let dst = db.join("ROMs/psp/Grande.iso");
        let a = Sincronia::abrir("A".into(), la.clone());
        let parear = |a: &Sincronia, b: &Sincronia| {
            std::thread::sleep(Duration::from_millis(200));
            let pb = b.st.lock().unwrap().porta;
            a.cmd(Cmd::Conectar(SocketAddr::from(([127, 0, 0, 1], pb))));
            drop(esperar(a, Fase::Codigo));
            drop(esperar(b, Fase::Codigo));
            a.cmd(Cmd::Confirmar(true));
            b.cmd(Cmd::Confirmar(true));
            drop(esperar(a, Fase::Pronto));
            drop(esperar(b, Fase::Pronto));
            a.cmd(Cmd::Plano(Plano { enviar: true, modo: itens::Modo::Todos, sistema: String::new(), jogos: vec![], saves: false }));
            drop(esperar(b, Fase::Proposta));
            b.cmd(Cmd::Responder(true));
        };
        let b = Sincronia::abrir("B".into(), lb.clone());
        parear(&a, &b);
        let t = Instant::now();
        while b.st.lock().unwrap().feito < 8_000_000 { assert!(t.elapsed() < Duration::from_secs(20)); std::thread::sleep(Duration::from_millis(2)); }
        drop(b); // o aparelho B fechou a sincronização no meio
        let t = Instant::now();
        while a.st.lock().unwrap().fase != Fase::Erro { assert!(t.elapsed() < Duration::from_secs(20)); std::thread::sleep(Duration::from_millis(20)); }
        assert!(!dst.exists(), "arquivo incompleto não pode aparecer com o nome final");
        std::thread::sleep(Duration::from_millis(300));
        a.cmd(Cmd::Voltar);
        drop(esperar(&a, Fase::Procurando));
        let b = Sincronia::abrir("B".into(), lb.clone());
        parear(&a, &b);
        let eb = esperar(&b, Fase::Fim);
        assert!(eb.resumo.falhas.is_empty());
        assert!(eb.total < rom.len() as u64, "retomou do começo: {}", eb.total);
        drop(eb);
        assert!(std::fs::read(&dst).unwrap() == rom);
        drop(a);
        drop(b);
        let _ = std::fs::remove_dir_all(&da);
        let _ = std::fs::remove_dir_all(&db);
    }
}

#[cfg(test)]
mod teste_descoberta {
    use super::*;
    #[test]
    #[ignore]
    fn acha_vizinho() {
        let d = std::env::temp_dir().join("sing-desc");
        let _ = std::fs::create_dir_all(&d);
        let lib = crate::library::Library::new(&d);
        let s = Sincronia::abrir("X".into(), Lugar { data: d.clone(), user: d.clone(), perfil: "principal".into(), lib });
        std::thread::sleep(Duration::from_millis(300));
        println!("descoberta={}", s.st.lock().unwrap().descoberta);
        let u = UdpSocket::bind("0.0.0.0:0").unwrap();
        for _ in 0..5 {
            u.send_to("SINGSYNC\t1\tabc\tTeste\t0.6.0\tAndroid\t47650".as_bytes(), ("127.0.0.1", PORTA)).unwrap();
            std::thread::sleep(Duration::from_millis(300));
        }
        println!("vizinhos={:?}", s.st.lock().unwrap().vizinhos);
    }
}
