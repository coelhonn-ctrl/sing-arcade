//! sing-init: o primeiro processo do Sing OS (PID 1), no lugar do systemd.
//!
//! Faz só o necessário e sai do caminho:
//! 1. monta /proc, /sys, /dev, /run e /tmp (se o initramfs ainda não montou);
//! 2. carrega os módulos do kernel dos dispositivos presentes (como o udev faria, lendo
//!    modules.alias), e depois os de quem for conectado (USB: Wi-Fi, controles);
//! 3. escolhe o driver da GPU (libmali ou Mesa) e prepara as pastas de dados;
//! 4. abre a Sing Arcade e a reabre se ela fechar; desliga ou reinicia quando ela pedir;
//! 5. roda ports (PortMaster) quando a central pede, com ela fora da memória;
//! 6. sobe o Wi-Fi (dbus + iwd) só se um adaptador USB aparecer.
//!
//! Sem serviços parados à toa. Parado, não usa CPU: dorme esperando eventos.
use std::collections::HashSet;
use std::ffi::CString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LOG_MAX: u64 = 256 * 1024;

struct Log(Option<fs::File>);
impl Log {
    fn line(&mut self, s: &str) {
        let t = uptime();
        let l = format!("[{t:8.3}] {s}\n");
        let _ = std::io::stderr().write_all(l.as_bytes());
        if let Some(f) = &mut self.0 { let _ = f.write_all(l.as_bytes()); }
        if let Ok(mut k) = fs::OpenOptions::new().write(true).open("/dev/kmsg") { let _ = k.write_all(format!("sing-init: {s}\n").as_bytes()); }
    }
}

fn uptime() -> f64 { fs::read_to_string("/proc/uptime").ok().and_then(|s| s.split_whitespace().next()?.parse().ok()).unwrap_or(0.0) }

fn c(s: &str) -> CString { CString::new(s).unwrap() }

fn mount(src: &str, dst: &str, fstype: &str, flags: libc::c_ulong, data: &str) -> bool {
    let _ = fs::create_dir_all(dst);
    unsafe { libc::mount(c(src).as_ptr(), c(dst).as_ptr(), c(fstype).as_ptr(), flags, c(data).as_ptr() as *const libc::c_void) == 0 }
}

fn is_mounted(dst: &str) -> bool {
    fs::read_to_string("/proc/mounts").map(|m| m.lines().any(|l| l.split_whitespace().nth(1) == Some(dst))).unwrap_or(false)
}

fn cmdline_get(key: &str) -> Option<String> {
    let s = fs::read_to_string("/proc/cmdline").ok()?;
    s.split_whitespace().find_map(|a| a.strip_prefix(&format!("{key}=")).map(|v| v.to_string()))
}

// ------------------------------------------------------------------ módulos

struct Modules {
    dir: PathBuf,
    alias: Vec<(String, String)>,
    deps: std::collections::HashMap<String, Vec<String>>,
    loaded: HashSet<String>,
}

fn mod_name(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().split('.').next().unwrap_or("").replace('-', "_")).unwrap_or_default()
}

impl Modules {
    fn new() -> Option<Modules> {
        let mut u: libc::utsname = unsafe { std::mem::zeroed() };
        unsafe { libc::uname(&mut u) };
        let rel = unsafe { std::ffi::CStr::from_ptr(u.release.as_ptr()) }.to_string_lossy().into_owned();
        let dir = ["/lib/modules", "/usr/lib/modules", "/usr/lib/kernel-overlays/base/lib/modules"]
            .iter().map(|d| Path::new(d).join(&rel)).find(|p| p.join("modules.dep").exists())?;
        let mut alias = Vec::new();
        for l in fs::read_to_string(dir.join("modules.alias")).unwrap_or_default().lines() {
            let mut it = l.split_whitespace();
            if it.next() != Some("alias") { continue; }
            if let (Some(pat), Some(m)) = (it.next(), it.next()) { alias.push((pat.to_string(), m.replace('-', "_"))); }
        }
        let mut deps = std::collections::HashMap::new();
        for l in fs::read_to_string(dir.join("modules.dep")).unwrap_or_default().lines() {
            let Some((m, d)) = l.split_once(':') else { continue };
            let mut v = vec![m.trim().to_string()];
            v.extend(d.split_whitespace().map(|s| s.to_string()));
            deps.insert(mod_name(m), v);
        }
        let mut loaded = HashSet::new();
        for l in fs::read_to_string("/proc/modules").unwrap_or_default().lines() {
            if let Some(n) = l.split_whitespace().next() { loaded.insert(n.to_string()); }
        }
        Some(Modules { dir, alias, deps, loaded })
    }

    fn load(&mut self, name: &str, log: &mut Log) {
        let name = name.replace('-', "_");
        if self.loaded.contains(&name) { return; }
        let Some(files) = self.deps.get(&name).cloned() else { return };
        // dependências primeiro (estão depois do próprio módulo na linha do modules.dep)
        for f in files.iter().rev() {
            let n = mod_name(f);
            if self.loaded.contains(&n) { continue; }
            let p = self.dir.join(f);
            let Ok(file) = fs::File::open(&p) else { continue };
            use std::os::fd::AsRawFd;
            // módulo comprimido (.ko.zst/.ko.xz/.ko.gz): o próprio kernel descomprime (MODULE_INIT_COMPRESSED_FILE)
            let flags = if f.ends_with(".ko") { 0 } else { 4 };
            let r = unsafe { libc::syscall(libc::SYS_finit_module, file.as_raw_fd(), c("").as_ptr(), flags) };
            if r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EEXIST) {
                self.loaded.insert(n.clone());
                log.line(&format!("módulo {n}"));
            } else {
                log.line(&format!("módulo {n} falhou: {}", std::io::Error::last_os_error()));
                self.loaded.insert(n);
            }
        }
    }

    fn load_alias(&mut self, modalias: &str, log: &mut Log) {
        let ma = c(modalias);
        let hits: Vec<String> = self.alias.iter()
            .filter(|(pat, _)| unsafe { libc::fnmatch(c(pat).as_ptr(), ma.as_ptr(), 0) } == 0)
            .map(|(_, m)| m.clone()).collect();
        // os dois drivers da GPU disputam o mesmo aparelho: só o escolhido carrega, e explicitamente
        for m in hits { if !matches!(m.as_str(), "panfrost" | "mali_kbase" | "bifrost_kbase") { self.load(&m, log); } }
    }

    /// Todos os dispositivos já presentes (coldplug).
    fn coldplug(&mut self, log: &mut Log) {
        let mut seen = HashSet::new();
        let mut stack = vec![PathBuf::from("/sys/devices")];
        while let Some(d) = stack.pop() {
            let Ok(rd) = fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_symlink() { continue; }
                if ft.is_dir() { stack.push(e.path()); continue; }
                if e.file_name() == "modalias" {
                    if let Ok(s) = fs::read_to_string(e.path()) {
                        let s = s.trim().to_string();
                        if !s.is_empty() && seen.insert(s.clone()) { self.load_alias(&s, log); }
                    }
                }
            }
        }
    }
}

/// Canal de eventos do kernel (o que o udev escuta): avisa quando algo é conectado.
fn uevent_socket() -> Option<i32> {
    unsafe {
        let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, libc::NETLINK_KOBJECT_UEVENT);
        if fd < 0 { return None; }
        let mut sa: libc::sockaddr_nl = std::mem::zeroed();
        sa.nl_family = libc::AF_NETLINK as u16;
        sa.nl_groups = 1;
        if libc::bind(fd, &sa as *const _ as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_nl>() as u32) < 0 { libc::close(fd); return None; }
        Some(fd)
    }
}

#[derive(Default)]
struct Mudou { entrada: bool, wifi: bool }

fn read_uevents(fd: i32, mods: &mut Option<Modules>, log: &mut Log) -> Mudou {
    let mut out = Mudou::default();
    let mut buf = [0u8; 8192];
    loop {
        let n = unsafe { libc::recv(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), 0) };
        if n <= 0 { break; }
        let msg = &buf[..n as usize];
        let mut add = false;
        let mut alias = None;
        let mut fw: Option<String> = None;
        for part in msg.split(|b| *b == 0) {
            let s = String::from_utf8_lossy(part);
            if s == "ACTION=add" { add = true; }
            if let Some(a) = s.strip_prefix("MODALIAS=") { alias = Some(a.to_string()); }
            if let Some(f) = s.strip_prefix("FIRMWARE=") { fw = Some(f.to_string()); }
            if s == "SUBSYSTEM=input" { out.entrada = true; }
            if s.starts_with("INTERFACE=wl") { out.wifi = true; }
        }
        if add {
            if let (Some(a), Some(m)) = (alias, mods.as_mut()) { m.load_alias(&a, log); }
        }
        if let Some(f) = fw { log.line(&format!("kernel pediu firmware {f}")); }
    }
    out
}

// ------------------------------------------------------------------ ports (PortMaster)

/// /dev/input/by-path como o udev faria. Os scripts dos ports acham o controle do portátil por ele
/// (ex.: platform-odroidgo3-joypad-event-joystick no R36S).
fn input_links() {
    let dir = Path::new("/dev/input/by-path");
    let _ = fs::create_dir_all(dir);
    let Ok(rd) = fs::read_dir("/sys/class/input") else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !n.starts_with("event") { continue; }
        let Ok(real) = fs::canonicalize(e.path()) else { continue };
        let comps: Vec<String> = real.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        // só aparelhos da placa: /sys/devices/platform/<nome>/input/inputN/eventN
        let Some(i) = comps.iter().position(|c| c == "platform") else { continue };
        if comps.get(i + 2).map(|s| s.as_str()) != Some("input") { continue; }
        let caps = fs::read_to_string(e.path().join("device/capabilities/key")).unwrap_or_default();
        let joy = has_bit(&caps, 0x130) || has_bit(&caps, 0x120);
        let link = dir.join(format!("platform-{}-event{}", comps[i + 1], if joy { "-joystick" } else { "" }));
        let _ = fs::remove_file(&link);
        let _ = std::os::unix::fs::symlink(format!("../{n}"), &link);
    }
}

/// Bit de uma máscara do sysfs ("1f 0 ffff...": palavras de 64 bits, a mais alta primeiro).
fn has_bit(mask: &str, bit: usize) -> bool {
    let words: Vec<u64> = mask.split_whitespace().rev().filter_map(|w| u64::from_str_radix(w, 16).ok()).collect();
    words.get(bit / 64).map(|w| w & (1u64 << (bit % 64)) != 0).unwrap_or(false)
}

fn json_esc(s: &str) -> String {
    let mut o = String::new();
    for ch in s.chars() { match ch { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), c if (c as u32) < 0x20 => {}, c => o.push(c) } }
    o
}

// ------------------------------------------------------------------ Wi-Fi (adaptador USB)

/// Sobe o dbus e o iwd na primeira vez que aparece um adaptador Wi-Fi. A rede vem do arquivo
/// wifi.txt na raiz do cartão (rede=..., senha=..., uma ou mais redes). Sem adaptador, nada disso roda.
fn wifi_start(storage: &Path, mods: &mut Option<Modules>, log: &mut Log, started: &mut bool) {
    if *started { return; }
    let has = fs::read_dir("/sys/class/net").map(|rd| rd.flatten().any(|e| e.path().join("wireless").exists() || e.path().join("phy80211").exists())).unwrap_or(false);
    if !has || !Path::new("/usr/bin/iwd").exists() { return; }
    *started = true;
    // o iwd usa a criptografia do kernel (chaves WPA)
    if let Some(m) = mods.as_mut() { for n in ["pkcs8_key_parser", "algif_aead", "arc4", "ecdh_generic", "authenc", "seqiv"] { m.load(n, log); } }
    let _ = fs::create_dir_all("/run/iwd");
    let _ = fs::create_dir_all("/run/dbus");
    let cfg = fs::read_to_string(storage.join("wifi.txt")).unwrap_or_default();
    // uma ou mais redes: cada "rede=" começa uma, o "senha=" seguinte é dela
    // (a sincronização entre aparelhos acrescenta redes neste mesmo formato)
    let mut redes: Vec<(String, String)> = Vec::new();
    for l in cfg.lines() {
        let l = l.trim_start_matches('\u{feff}').trim();
        if l.starts_with('#') { continue; }
        if let Some((k, v)) = l.split_once('=') {
            match k.trim().to_lowercase().as_str() {
                "rede" | "ssid" => if !v.trim().is_empty() { redes.push((v.trim().to_string(), String::new())) },
                "senha" | "password" => if let Some(r) = redes.last_mut() { if r.1.is_empty() { r.1 = v.trim().to_string(); } },
                _ => {}
            }
        }
    }
    for (r, senha) in &redes {
        // nome do arquivo do iwd: texto simples, ou "=" + hexadecimal se tiver outros caracteres
        let simples = r.chars().all(|c| c.is_ascii_alphanumeric() || " -_".contains(c));
        let nome = if simples { r.clone() } else { format!("={}", r.bytes().map(|b| format!("{b:02x}")).collect::<String>()) };
        let (ext, corpo) = if senha.is_empty() { ("open", String::new()) } else { ("psk", format!("[Security]\nPassphrase={senha}\n")) };
        let _ = fs::write(format!("/run/iwd/{nome}.{ext}"), format!("{corpo}[Settings]\nAutoConnect=true\n"));
        log.line(&format!("Wi-Fi: rede {r}"));
    }
    if redes.is_empty() { log.line("Wi-Fi: adaptador encontrado, mas falta o arquivo wifi.txt no cartão"); }
    let quiet = |c: &mut std::process::Command| { c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()); };
    let mut d = std::process::Command::new("/usr/bin/dbus-daemon");
    d.args(["--system", "--nofork", "--nopidfile"]); quiet(&mut d);
    if let Err(e) = d.spawn() { log.line(&format!("dbus não abriu: {e}")); }
    std::thread::sleep(Duration::from_millis(300));
    let mut w = std::process::Command::new("/usr/bin/iwd");
    w.env("STATE_DIRECTORY", "/run/iwd").env("CONFIGURATION_DIRECTORY", "/etc/iwd"); quiet(&mut w);
    match w.spawn() { Ok(_) => log.line("Wi-Fi: iwd aberto"), Err(e) => log.line(&format!("iwd não abriu: {e}")) }
}

// ------------------------------------------------------------------ primeiro boot

/// No primeiro boot a partição de dados (exFAT, pequena na imagem) passa a ocupar o resto do cartão.
/// Só roda com a partição vazia (sem .sing): nada a perder.
fn grow_storage(storage: &Path) {
    let st = storage.to_string_lossy().to_string();
    let Some(dev) = fs::read_to_string("/proc/mounts").ok().and_then(|m| m.lines().find(|l| l.split_whitespace().nth(1) == Some(st.as_str())).and_then(|l| l.split_whitespace().next().map(|s| s.to_string()))) else { return };
    // /dev/mmcblk0p2 -> disco mmcblk0, partição 2
    let name = dev.trim_start_matches("/dev/").to_string();
    let Some(pos) = name.rfind(|c: char| !c.is_ascii_digit()) else { return };
    let pno: i32 = name[pos + 1..].parse().unwrap_or(0);
    let disk = name[..=pos].trim_end_matches('p').to_string();
    if pno != 2 || !Path::new(&format!("/sys/class/block/{disk}")).exists() { return; }
    let rd = |p: String| fs::read_to_string(p).ok().and_then(|s| s.trim().parse::<u64>().ok());
    let (Some(disk_secs), Some(start), Some(size)) = (rd(format!("/sys/class/block/{disk}/size")), rd(format!("/sys/class/block/{name}/start")), rd(format!("/sys/class/block/{name}/size"))) else { return };
    // termina alinhado em 1 MiB; não vale a pena se ganhar menos de 256 MiB
    let new_size = ((disk_secs - start) / 2048) * 2048;
    if new_size < size + 256 * 2048 { return; }
    let k = |m: &str| { if let Ok(mut f) = fs::OpenOptions::new().write(true).open("/dev/kmsg") { let _ = f.write_all(format!("sing-init: {m}\n").as_bytes()); } };
    k(&format!("primeiro boot: aumentando {dev} de {} MiB para {} MiB", size / 2048, new_size / 2048));
    unsafe { libc::umount2(c(&st).as_ptr(), 0); }
    use std::os::fd::AsRawFd;
    use std::io::{Read, Seek, SeekFrom};
    let ok = (|| -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new().read(true).write(true).open(format!("/dev/{disk}"))?;
        let mut mbr = [0u8; 512];
        f.read_exact(&mut mbr)?;
        if mbr[510] != 0x55 || mbr[511] != 0xAA { return Err(std::io::Error::other("sem MBR")); }
        let e = 446 + 16 * (pno as usize - 1);
        let cur_start = u32::from_le_bytes(mbr[e + 8..e + 12].try_into().unwrap()) as u64;
        if cur_start != start { return Err(std::io::Error::other("tabela diferente do kernel")); }
        mbr[e + 12..e + 16].copy_from_slice(&(new_size as u32).to_le_bytes());
        f.seek(SeekFrom::Start(0))?;
        f.write_all(&mbr)?;
        f.sync_all()?;
        // avisa o kernel do novo tamanho sem reler a tabela toda (a partição 1 está em uso)
        #[repr(C)]
        struct BlkpgPart { start: i64, length: i64, pno: i32, devname: [u8; 64], volname: [u8; 64] }
        #[repr(C)]
        struct BlkpgIoctl { op: i32, flags: i32, datalen: i32, data: *mut libc::c_void }
        let mut part = BlkpgPart { start: (start * 512) as i64, length: (new_size * 512) as i64, pno, devname: [0; 64], volname: [0; 64] };
        let mut arg = BlkpgIoctl { op: 3, flags: 0, datalen: std::mem::size_of::<BlkpgPart>() as i32, data: &mut part as *mut _ as *mut libc::c_void };
        const BLKPG: libc::c_ulong = 0x1269;
        if unsafe { libc::ioctl(f.as_raw_fd(), BLKPG as _, &mut arg) } != 0 { return Err(std::io::Error::last_os_error()); }
        Ok(())
    })();
    match ok {
        Ok(()) => {
            let r = std::process::Command::new("/usr/bin/mkfs.exfat").args(["-L", "SING_DADOS", &dev]).status();
            k(&format!("mkfs.exfat: {r:?}"));
        }
        Err(e) => k(&format!("não aumentei a partição: {e}")),
    }
    for fst in ["exfat", "vfat"] {
        if mount(&dev, &st, fst, libc::MS_NOATIME, "") { break; }
    }
}

// ------------------------------------------------------------------ energia

fn power_off(reboot: bool, log: &mut Log) -> ! {
    log.line(if reboot { "reiniciando" } else { "desligando" });
    unsafe {
        libc::kill(-1, libc::SIGTERM);
        std::thread::sleep(Duration::from_millis(400));
        libc::kill(-1, libc::SIGKILL);
        libc::sync();
        for m in ["/storage", "/flash"] {
            libc::umount2(c(m).as_ptr(), libc::MNT_DETACH);
        }
        libc::sync();
        libc::reboot(if reboot { libc::RB_AUTOBOOT } else { libc::RB_POWER_OFF });
    }
    loop { std::thread::sleep(Duration::from_secs(60)); }
}

fn reap() -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    loop {
        let mut st = 0;
        let pid = unsafe { libc::waitpid(-1, &mut st, libc::WNOHANG) };
        if pid <= 0 { break; }
        out.push((pid, st));
    }
    out
}

fn main() {
    let pid1 = std::process::id() == 1;
    // ------------------------------------------------ sistemas de arquivos básicos
    if !is_mounted("/proc") { mount("proc", "/proc", "proc", libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC, ""); }
    if !is_mounted("/sys") { mount("sysfs", "/sys", "sysfs", libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC, ""); }
    if !is_mounted("/dev") { mount("devtmpfs", "/dev", "devtmpfs", libc::MS_NOSUID, "mode=0755"); }
    if !is_mounted("/run") { mount("tmpfs", "/run", "tmpfs", libc::MS_NOSUID | libc::MS_NODEV, "mode=0755,size=8m"); }
    if !is_mounted("/tmp") { mount("tmpfs", "/tmp", "tmpfs", libc::MS_NOSUID | libc::MS_NODEV, "mode=1777,size=64m"); }
    let _ = fs::create_dir_all("/dev/shm");
    if !is_mounted("/dev/shm") { mount("tmpfs", "/dev/shm", "tmpfs", libc::MS_NOSUID | libc::MS_NODEV, "mode=1777,size=16m"); }

    // ------------------------------------------------ dados (cartão)
    // No Sing OS o initramfs já montou a partição de dados em /storage. Fora dele: sing.dados=/dev/xxx.
    let storage = PathBuf::from(std::env::var("SING_STORAGE").unwrap_or_else(|_| "/storage".into()));
    if !is_mounted(&storage.to_string_lossy()) {
        if let Some(dev) = cmdline_get("sing.dados") {
            for fst in ["exfat", "vfat", "ext4"] {
                if mount(&dev, &storage.to_string_lossy(), fst, libc::MS_NOATIME, "") { break; }
            }
        }
    }
    let first_boot = !storage.join(".sing").exists();
    if first_boot { grow_storage(&storage); }
    let data = storage.join(".sing");
    for d in ["roms", "bios", "saves", "estados"] { let _ = fs::create_dir_all(storage.join(d)); }
    let _ = fs::create_dir_all(&data);
    // sem Wi-Fi nesta versão: os núcleos já vêm no sistema, então não pergunta se quer baixar
    if first_boot { let _ = fs::write(data.join("emuladores-perguntado"), "1"); }
    // modelo do arquivo de Wi-Fi (só vale com um adaptador USB ligado)
    if !storage.join("wifi.txt").exists() {
        let _ = fs::write(storage.join("wifi.txt"), "# Wi-Fi do Sing OS (precisa de um adaptador Wi-Fi USB no R36S)\n# Escreva o nome da rede e a senha depois do sinal de igual e salve.\nrede=\nsenha=\n");
    }
    // modelo do arquivo da chave do GitHub (atualização do Sing OS pelo Wi-Fi)
    if !storage.join("github.txt").exists() {
        let _ = fs::write(storage.join("github.txt"), "# Atualização do Sing OS pelo GitHub (precisa de Wi-Fi)\n# Cole depois do sinal de igual a chave só leitura do GitHub (começa com github_pat_) e salve.\n# Com a chave, o Sing OS baixa a versão nova sozinho e instala na próxima vez que ligar.\nchave=\n");
    }
    // ports e o "Tools" do ArkOS/dArkOS (lojas da comunidade instalam apps lá; /opt/system/Tools aponta para cá)
    for d in ["roms/ports", "roms/tools", ".sing/home"] { let _ = fs::create_dir_all(storage.join(d)); }
    let logp = data.join("sing-init.log");
    if fs::metadata(&logp).map(|m| m.len() > LOG_MAX).unwrap_or(false) { let _ = fs::rename(&logp, data.join("sing-init.log.1")); }
    let mut log = Log(fs::OpenOptions::new().create(true).append(true).open(&logp).ok());
    log.line(&format!("Sing OS iniciando (pid {})", std::process::id()));

    // ------------------------------------------------ módulos e eventos do kernel
    let t0 = Instant::now();
    let mut mods = Modules::new();
    let uev = uevent_socket();
    if let Some(m) = mods.as_mut() {
        m.coldplug(&mut log);
        // driver da GPU: libmali usa o mali_kbase; Mesa usa o panfrost
        let gpu = fs::read_to_string(data.join("gpu")).unwrap_or_default();
        if gpu.trim() == "panfrost" { m.load("panfrost", &mut log); } else { m.load("mali_kbase", &mut log); }
        // vibração e LEDs dos portáteis
        for extra in ["pwm_vibra", "leds_pwm"] { m.load(extra, &mut log); }
    } else {
        log.line("sem modules.dep: seguindo só com o que está no kernel");
    }
    log.line(&format!("módulos em {:.0} ms", t0.elapsed().as_secs_f64() * 1000.0));

    // ------------------------------------------------ ambiente da Sing Arcade
    let gpu = fs::read_to_string(data.join("gpu")).unwrap_or_default();
    let mut libpath = String::new();
    if gpu.trim() != "panfrost" && Path::new("/usr/lib/mali/libEGL.so.1").exists() { libpath.push_str("/usr/lib/mali:"); }
    libpath.push_str("/usr/lib");
    let exe = std::env::var("SING_EXE").unwrap_or_else(|_| "/usr/bin/sing-arcade".into());
    let env: Vec<(String, String)> = vec![
        ("HOME".into(), data.to_string_lossy().into()),
        ("PATH".into(), "/usr/bin".into()),
        ("LD_LIBRARY_PATH".into(), libpath),
        ("SING_DADOS".into(), data.to_string_lossy().into()),
        ("SING_USUARIO".into(), storage.to_string_lossy().into()),
        ("SING_NUCLEOS".into(), std::env::var("SING_NUCLEOS").unwrap_or_else(|_| "/usr/lib/sing/nucleos".into())),
        ("SING_CACHE".into(), "/tmp".into()),
        ("SSL_CERT_FILE".into(), "/etc/ssl/cert.pem".into()),
        ("MALI_WAYLAND_AFBC".into(), "0".into()),
        ("MESA_SHADER_CACHE_DIR".into(), data.join("cache-shaders").to_string_lossy().into()),
    ];
    let extra_env: Vec<(String, String)> = fs::read_to_string(data.join("ambiente"))
        .unwrap_or_default().lines().filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))).collect();

    // ambiente dos ports: o mesmo da central, mais o que os scripts do PortMaster esperam
    let port_home = data.join("home");
    let _ = fs::create_dir_all(&port_home);
    let mut port_env: Vec<(String, String)> = env.iter().filter(|(k, _)| !k.starts_with("SING_") && k != "HOME").cloned().collect();
    port_env.extend([
        ("HOME".to_string(), port_home.to_string_lossy().into_owned()),
        ("PATH".into(), "/usr/bin:/bin".into()),
        ("TERM".into(), "linux".into()),
        ("LANG".into(), "C.UTF-8".into()),
        ("XDG_RUNTIME_DIR".into(), "/run/sing/xdg".into()),
        ("SDL_AUDIODRIVER".into(), "alsa".into()),
        ("REQUESTS_CA_BUNDLE".into(), "/etc/ssl/cert.pem".into()),
    ]);
    let _ = fs::create_dir_all("/run/sing/xdg");
    input_links();
    // o kernel chama o modprobe sozinho para alguns módulos (criptografia do Wi-Fi, por exemplo)
    let _ = fs::write("/proc/sys/kernel/modprobe", "/usr/bin/modprobe");
    let mut wifi_on = false;
    wifi_start(&storage, &mut mods, &mut log, &mut wifi_on);

    // ------------------------------------------------ laço principal
    // Na tela fica um só programa: a central, o jogo (a central se troca por ele) ou um port.
    // Para abrir um port a central escreve o caminho em /run/sing/port e sai: assim ela não ocupa
    // memória enquanto o port roda, e volta (com --voltou) quando ele fecha.
    enum Quem { Central, Port { path: String, t0: Instant, pgid: i32 } }
    let mut child: Option<(std::process::Child, Quem)> = None;
    let mut voltou = false;
    let mut fails: Vec<Instant> = Vec::new();
    let ctl = PathBuf::from("/run/sing");
    let _ = fs::create_dir_all(&ctl);
    log.line(&format!("pronto em {:.2} s desde o boot", uptime()));
    // medição opcional: crie o arquivo .sing/medir no cartão e a cada 10 s o registro ganha RAM e CPU
    let measure = data.join("medir").exists();
    let mut last_measure = Instant::now();
    let mut last_cpu: Option<(u64, u64)> = None;
    loop {
        if child.is_none() {
            let port = fs::read_to_string(ctl.join("port")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let _ = fs::remove_file(ctl.join("port"));
            if let Some(path) = port {
                use std::os::unix::process::CommandExt;
                let logf = data.join("ports.log");
                if fs::metadata(&logf).map(|m| m.len() > LOG_MAX).unwrap_or(false) { let _ = fs::rename(&logf, data.join("ports.log.1")); }
                let out = fs::OpenOptions::new().create(true).append(true).open(&logf);
                let dir = Path::new(&path).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| storage.clone());
                let mut cmd = std::process::Command::new("/usr/bin/bash");
                cmd.arg(&path).env_clear().envs(port_env.iter().cloned()).envs(extra_env.iter().cloned()).current_dir(&dir).process_group(0);
                if let Ok(mut f) = out { let _ = writeln!(f, "==== {path}"); if let Ok(f2) = f.try_clone() { cmd.stdout(f2); } cmd.stderr(f); }
                match cmd.spawn() {
                    Ok(ch) => { log.line(&format!("port aberto: {path} (pid {})", ch.id())); let pgid = ch.id() as i32; child = Some((ch, Quem::Port { path, t0: Instant::now(), pgid })); }
                    Err(e) => { log.line(&format!("não abri o port {path}: {e}")); voltou = true; }
                }
            }
        }
        if child.is_none() {
            // fechou 5 vezes em 30 s: espera um pouco para não ficar em laço
            fails.retain(|t| t.elapsed() < Duration::from_secs(30));
            if fails.len() >= 5 { log.line("a Sing Arcade fechou várias vezes seguidas; esperando 10 s"); std::thread::sleep(Duration::from_secs(10)); fails.clear(); }
            let errf = fs::OpenOptions::new().create(true).append(true).open(data.join("sing-arcade.log"));
            let mut cmd = std::process::Command::new(&exe);
            cmd.env_clear().envs(env.iter().cloned()).envs(extra_env.iter().cloned()).current_dir(&data);
            if std::mem::take(&mut voltou) { cmd.arg("--voltou"); }
            if let Ok(f) = errf { if let Ok(f2) = f.try_clone() { cmd.stdout(f2); } cmd.stderr(f); }
            match cmd.spawn() {
                Ok(ch) => { log.line(&format!("Sing Arcade aberta (pid {})", ch.id())); child = Some((ch, Quem::Central)); }
                Err(e) => { log.line(&format!("não abri {exe}: {e}")); std::thread::sleep(Duration::from_secs(3)); fails.push(Instant::now()); continue; }
            }
        }
        // dorme até um evento do kernel ou 1 s (para colher processos que terminaram)
        if let Some(fd) = uev {
            let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            if unsafe { libc::poll(&mut pfd, 1, 1000) } > 0 {
                let m = read_uevents(fd, &mut mods, &mut log);
                if m.entrada { input_links(); }
                if m.wifi { wifi_start(&storage, &mut mods, &mut log, &mut wifi_on); }
            }
        } else {
            std::thread::sleep(Duration::from_secs(1));
        }
        if measure && last_measure.elapsed() >= Duration::from_secs(10) {
            last_measure = Instant::now();
            if let Some((ch, _)) = child.as_ref() { log.line(&medir(ch.id(), &mut last_cpu)); }
        }
        let ended = if pid1 { reap() } else { Vec::new() };
        let mine = child.as_ref().map(|(c, _)| c.id() as i32);
        let mut child_done = ended.iter().find(|(p, _)| Some(*p) == mine).map(|(_, st)| *st);
        if !pid1 {
            if let Some((ch, _)) = child.as_mut() { if let Ok(Some(st)) = ch.try_wait() { child_done = Some(st.into_raw_status()); } }
        }
        if let Some(st) = child_done {
            let (_, quem) = child.take().unwrap();
            let code = if libc::WIFEXITED(st) { libc::WEXITSTATUS(st) } else { -1 };
            match quem {
                Quem::Port { path, t0, pgid } => {
                    // o que o port deixou rodando (gptokeyb, etc.) sai junto
                    unsafe { libc::kill(-pgid, libc::SIGKILL); }
                    let secs = t0.elapsed().as_secs_f64();
                    log.line(&format!("port fechou (código {code}, {secs:.0} s)"));
                    let _ = fs::write(data.join("ultimo-jogo.json"), format!("{{\"path\":\"{}\",\"seconds\":{secs:.1}}}", json_esc(&path)));
                    voltou = true;
                }
                Quem::Central => {
                    // a central pede pela pasta de controle o que fazer ao sair
                    if ctl.join("desligar").exists() { power_off(false, &mut log); }
                    if ctl.join("reiniciar").exists() { power_off(true, &mut log); }
                    if ctl.join("port").exists() { continue; }
                    log.line(&format!("Sing Arcade terminou (código {code}); abrindo de novo"));
                    if code != 0 { fails.push(Instant::now()); }
                    if !pid1 && code == 0 && std::env::var_os("SING_TESTE_UMA_VEZ").is_some() { return; }
                }
            }
        }
    }
}

/// Uma linha com a RAM do sistema, a da Sing (PSS) e a CPU dela desde a última medida.
fn medir(pid: u32, last: &mut Option<(u64, u64)>) -> String {
    let mi = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let kb = |k: &str| mi.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).unwrap_or(0);
    let used = kb("MemTotal:").saturating_sub(kb("MemAvailable:"));
    let pss = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("Pss:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())).unwrap_or(0);
    let st = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    let f: Vec<&str> = st.rsplit(')').next().unwrap_or("").split_whitespace().collect();
    let ticks = f.get(11).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) + f.get(12).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let total: u64 = fs::read_to_string("/proc/stat").ok().and_then(|s| s.lines().next().map(|l| l.split_whitespace().skip(1).filter_map(|v| v.parse::<u64>().ok()).sum())).unwrap_or(0);
    let cpu = match *last { Some((t0, a0)) if total > a0 => 100.0 * (ticks.saturating_sub(t0)) as f64 / (total - a0) as f64 * 4.0, _ => 0.0 };
    *last = Some((ticks, total));
    let temp = fs::read_to_string("/sys/class/thermal/thermal_zone0/temp").ok().and_then(|s| s.trim().parse::<f64>().ok()).map(|t| format!(" · {:.0}°C", t / 1000.0)).unwrap_or_default();
    format!("medida: sistema usa {} MB · Sing {} MB (PSS) · CPU da Sing {:.1}% de um núcleo{temp}", used / 1024, pss / 1024, cpu)
}

trait RawStatus { fn into_raw_status(self) -> i32; }
impl RawStatus for std::process::ExitStatus {
    fn into_raw_status(self) -> i32 { use std::os::unix::process::ExitStatusExt; self.into_raw() }
}
