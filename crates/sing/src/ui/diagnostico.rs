//! Diagnóstico: como o último jogo terminou e o registro em diagnostico.txt (aparece em Configurações → Sobre).
use super::*;

impl Central {
    /// Android 11+: pergunta ao sistema como o processo do jogo terminou. Se foi falta de memória,
    /// travamento do emulador ou "não responde", avisa e guarda em diagnostico.txt (aparece em Sobre).
    pub(super) fn check_game_exit(&mut self, p: &mut Plat) {
        let seen = self.data.join("saida-vista.txt");
        let since: i64 = std::fs::read_to_string(&seen).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        let Some(all) = p.last_game_exit(since) else { return };
        let mut newest = since;
        let mut report: Option<(String, String, String)> = None;
        for l in all.lines() {
            let f: Vec<&str> = l.splitn(7, '\t').collect();
            if f.len() < 7 { continue; }
            let (ts, reason, status, pss) = (f[0].parse::<i64>().unwrap_or(0), f[1].parse::<i32>().unwrap_or(0), f[2], f[3].parse::<i64>().unwrap_or(0));
            newest = newest.max(ts);
            let why = match reason {
                2 => format!("o Android encerrou o jogo (sinal {status})"),
                3 => "o Android fechou o jogo por falta de memória".to_string(),
                4 => "erro no app (Java)".to_string(),
                5 => "o emulador travou (erro nativo)".to_string(),
                6 => "o jogo parou de responder".to_string(),
                7 => "o jogo não conseguiu iniciar".to_string(),
                9 => "uso excessivo de recursos (calor ou bateria)".to_string(),
                0 => "motivo desconhecido".to_string(),
                _ => continue, // saída normal, atualização, o próprio usuário fechou
            };
            if report.is_none() {
                let when = fmt_date(ts / 1000) + &{ let s = (ts / 1000).rem_euclid(86400); format!(" {:02}:{:02} UTC", s / 3600, s % 3600 / 60) };
                let extra = format!("memória do jogo {:.0} MB{}{}", pss as f64 / 1024.0, if f[6].is_empty() { "" } else { " · " }, f[6]);
                report = Some((when, why, extra));
            }
        }
        let _ = std::fs::write(&seen, newest.to_string());
        if let Some((when, why, extra)) = report {
            self.registrar_linha(&format!("{when}\t{why}\t{}", extra.replace(['\t', '\n'], " ")));
            let auto = if self.lib.settings().autosave { " O progresso salvo automaticamente continua lá." } else { "" };
            let m = format!("O último jogo fechou sozinho: {why}.{auto}");
            self.show_toast(&m, 9.0);
            self.wake(0.5);
        }
    }

    /// Uma linha em diagnostico.txt (aparece em Configurações → Sobre), com a data de agora.
    pub(super) fn registrar_diagnostico(&mut self, texto: &str) {
        let ts = crate::library::now();
        let s = ts.rem_euclid(86400);
        let when = fmt_date(ts) + &format!(" {:02}:{:02} UTC", s / 3600, s % 3600 / 60);
        self.registrar_linha(&format!("{when}\t{}", texto.replace(['\t', '\n'], " ")));
    }

    /// Acrescenta ao diagnostico.txt guardando só as últimas 100 linhas (não cresce para sempre).
    fn registrar_linha(&mut self, linha: &str) {
        let f = self.data.join("diagnostico.txt");
        let antes = std::fs::read_to_string(&f).unwrap_or_default();
        let mut v: Vec<&str> = antes.lines().collect();
        v.push(linha);
        let ini = v.len().saturating_sub(100);
        let _ = sing_libretro::gravar_atomico(&f, v[ini..].iter().map(|l| format!("{l}\n")).collect::<String>().as_bytes());
    }
}
