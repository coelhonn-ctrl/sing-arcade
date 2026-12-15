//! Redes Wi-Fi conhecidas (só no modo "clonar como meu"). Nome e senha só existem em memória
//! e no canal cifrado; quem recebe entrega direto ao sistema.
//!   Windows: netsh wlan export/add profile (perfis em XML)
//!   Linux (PC): nmcli (NetworkManager), quando o sistema deixa ler a senha
//!   Sing OS: wifi.txt no cartão (rede=/senha=, uma ou mais redes)
//!   Android: o sistema não deixa nenhum app ler senhas salvas; ao receber, as redes viram
//!            sugestões do Android (a pessoa confirma na notificação) — feito em plat/android.rs
use std::path::Path;

pub type Rede = (String, String);

#[cfg(windows)]
fn cmd(args: &[&str]) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let o = std::process::Command::new("netsh").args(args).creation_flags(0x0800_0000).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

#[cfg(windows)]
fn tag<'a>(x: &'a str, t: &str) -> Option<&'a str> {
    let a = x.find(&format!("<{t}>"))? + t.len() + 2;
    let b = x[a..].find(&format!("</{t}>"))? + a;
    Some(&x[a..b])
}

#[cfg(windows)]
fn xml_esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

#[cfg(windows)]
fn xml_des(s: &str) -> String { s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&") }

/// Redes deste aparelho com senha (as abertas também vão, com senha vazia).
pub fn exportar(_user: &Path) -> Vec<Rede> {
    #[cfg(windows)]
    {
        let dir = std::env::temp_dir().join(format!("sing-wifi-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut v = Vec::new();
        if cmd(&["wlan", "export", "profile", "key=clear", &format!("folder={}", dir.display())]).is_some() {
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let x = std::fs::read_to_string(e.path()).unwrap_or_default();
                let _ = std::fs::remove_file(e.path());
                let Some(ssid) = tag(&x, "SSIDConfig").and_then(|s| tag(s, "name")).map(xml_des) else { continue };
                let senha = tag(&x, "keyMaterial").map(xml_des).unwrap_or_default();
                let aberta = tag(&x, "authentication").is_some_and(|a| a == "open");
                if !senha.is_empty() || aberta { v.push((ssid, senha)); }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        return v;
    }
    #[cfg(all(target_os = "linux", not(feature = "kms")))]
    {
        let run = |a: &[&str]| std::process::Command::new("nmcli").args(a).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        let mut v = Vec::new();
        for l in run(&["-t", "-f", "NAME,TYPE", "connection", "show"]).unwrap_or_default().lines() {
            let Some((nome, tipo)) = l.rsplit_once(':') else { continue };
            if tipo != "802-11-wireless" { continue; }
            let nome = nome.replace("\\:", ":");
            let Some(o) = run(&["-s", "-g", "802-11-wireless.ssid,802-11-wireless-security.psk", "connection", "show", "id", &nome]) else { continue };
            let mut it = o.lines();
            let ssid = it.next().unwrap_or("").to_string();
            let senha = it.next().unwrap_or("").to_string();
            if !ssid.is_empty() { v.push((ssid, senha)); }
        }
        return v;
    }
    #[cfg(feature = "kms")]
    {
        return ler_wifi_txt(&std::fs::read_to_string(_user.join("wifi.txt")).unwrap_or_default());
    }
    #[allow(unreachable_code)]
    Vec::new()
}

/// Pares rede=/senha= do wifi.txt do Sing OS (várias redes, uma depois da outra).
pub fn ler_wifi_txt(t: &str) -> Vec<Rede> {
    let mut v: Vec<Rede> = Vec::new();
    for l in t.lines() {
        let l = l.trim_start_matches('\u{feff}').trim();
        if l.starts_with('#') { continue; }
        let Some((k, val)) = l.split_once('=') else { continue };
        let val = val.trim().to_string();
        match k.trim().to_lowercase().as_str() {
            "rede" | "ssid" => if !val.is_empty() { v.push((val, String::new())); },
            "senha" | "password" => if let Some(u) = v.last_mut() { if u.1.is_empty() { u.1 = val; } },
            _ => {}
        }
    }
    v
}

/// Acrescenta redes ao wifi.txt (as que já estão lá ficam como estão).
pub fn juntar_wifi_txt(t: &str, novas: &[Rede]) -> String {
    let tem = ler_wifi_txt(t);
    let mut out = t.to_string();
    // um wifi.txt novo vem com "rede=" vazio: a rede recebida entra no lugar dele
    if tem.is_empty() { out = out.lines().filter(|l| { let k = l.trim().to_lowercase(); !(k == "rede=" || k == "senha=") }).map(|l| format!("{l}\n")).collect(); }
    if !out.is_empty() && !out.ends_with('\n') { out.push('\n'); }
    for (s, p) in novas {
        if s.contains(['\n', '\r']) || p.contains(['\n', '\r']) || tem.iter().any(|(x, _)| x == s) { continue; }
        out += &format!("rede={s}\nsenha={p}\n");
    }
    out
}

/// Entrega as redes ao sistema. Devolve quantas entraram.
pub fn importar(_user: &Path, redes: &[Rede]) -> usize {
    #[cfg(windows)]
    {
        let dir = std::env::temp_dir().join(format!("sing-wifi-in-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut n = 0;
        for (i, (s, p)) in redes.iter().enumerate() {
            let hex: String = s.bytes().map(|b| format!("{b:02X}")).collect();
            let seg = if p.is_empty() {
                "<authEncryption><authentication>open</authentication><encryption>none</encryption><useOneX>false</useOneX></authEncryption>".to_string()
            } else {
                format!("<authEncryption><authentication>WPA2PSK</authentication><encryption>AES</encryption><useOneX>false</useOneX></authEncryption><sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", xml_esc(p))
            };
            let x = format!("<?xml version=\"1.0\"?>\n<WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{n}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{n}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security>{seg}</security></MSM></WLANProfile>", n = xml_esc(s));
            let f = dir.join(format!("{i}.xml"));
            if std::fs::write(&f, x).is_ok() && cmd(&["wlan", "add", "profile", &format!("filename={}", f.display()), "user=all"]).is_some() { n += 1; }
            let _ = std::fs::remove_file(&f);
        }
        let _ = std::fs::remove_dir_all(&dir);
        return n;
    }
    #[cfg(all(target_os = "linux", not(feature = "kms")))]
    {
        let mut n = 0;
        for (s, p) in redes {
            let mut c = std::process::Command::new("nmcli");
            c.args(["connection", "add", "type", "wifi", "con-name", s, "ssid", s]);
            if !p.is_empty() { c.args(["wifi-sec.key-mgmt", "wpa-psk", "wifi-sec.psk", p]); }
            if c.output().map(|o| o.status.success()).unwrap_or(false) { n += 1; }
        }
        return n;
    }
    #[cfg(feature = "kms")]
    {
        let f = _user.join("wifi.txt");
        let t = std::fs::read_to_string(&f).unwrap_or_default();
        let antes = ler_wifi_txt(&t).len();
        let novo = juntar_wifi_txt(&t, redes);
        let depois = ler_wifi_txt(&novo).len();
        return if super::itens::gravar_atomico(&f, novo.as_bytes()).is_ok() { depois - antes } else { 0 };
    }
    #[allow(unreachable_code)]
    { let _ = redes; 0 }
}

/// Este aparelho consegue mandar as senhas do Wi-Fi?
pub fn exporta() -> bool { !cfg!(target_os = "android") }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wifi_txt() {
        let novo = "# Wi-Fi do Sing OS\nrede=\nsenha=\n";
        let r = vec![("Casa".to_string(), "s3nha=1".to_string()), ("Rua".to_string(), String::new())];
        let t = juntar_wifi_txt(novo, &r);
        assert_eq!(ler_wifi_txt(&t), r);
        let t2 = juntar_wifi_txt(&t, &[("Casa".into(), "outra".into()), ("Trabalho".into(), "x".into())]);
        assert_eq!(ler_wifi_txt(&t2).len(), 3);
        assert_eq!(ler_wifi_txt(&t2)[0].1, "s3nha=1");
    }
}
