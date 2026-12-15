//! Detecção do aparelho (modelo, chip, GPU, RAM) → nível 0 (fraco) … 4 (topo de linha),
//! e ajustes automáticos por núcleo para esse nível. Mesma tabela da versão Android em C.
use glow::HasContext;

#[derive(Clone, Debug, Default)]
pub struct RawDevice { pub model: String, pub soc: String, pub gpu: String, pub cores: i32, pub max_mhz: i32, pub ram_mb: i32 }

#[derive(Clone, Debug, Default)]
pub struct Device { pub raw: RawDevice, pub tier: i32, pub reason: String }

fn num_after(s: &str, key: &str) -> Option<i32> {
    let i = s.find(key)? + key.len();
    let rest: String = s[i..].chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    rest.parse().ok()
}

pub fn gl_renderer(gl: &glow::Context) -> String { unsafe { gl.get_parameter_string(glow::RENDERER) } }

fn ram_mb() -> i32 {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        if let Ok(m) = std::fs::read_to_string("/proc/meminfo") {
            for l in m.lines() {
                if let Some(v) = l.strip_prefix("MemTotal:") { return v.trim().trim_end_matches("kB").trim().parse::<i64>().unwrap_or(0) as i32 / 1024; }
            }
        }
        0
    }
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Ms { len: u32, load: u32, total: u64, avail: u64, tp: u64, ap: u64, tv: u64, av: u64, ae: u64 }
        extern "system" { fn GlobalMemoryStatusEx(m: *mut Ms) -> i32; }
        let mut m = Ms { len: std::mem::size_of::<Ms>() as u32, load: 0, total: 0, avail: 0, tp: 0, ap: 0, tv: 0, av: 0, ae: 0 };
        if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 { (m.total / (1 << 20)) as i32 } else { 0 }
    }
}

fn max_mhz() -> i32 {
    let mut best = 0;
    for c in 0..32 {
        if let Ok(s) = std::fs::read_to_string(format!("/sys/devices/system/cpu/cpu{c}/cpufreq/cpuinfo_max_freq")) {
            best = best.max(s.trim().parse::<i32>().unwrap_or(0) / 1000);
        }
    }
    best
}

/// Nome do processador (Linux: /proc/cpuinfo; Windows: registro, via variável do sistema como reserva).
fn cpu_name() -> String {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let o = std::process::Command::new("reg").creation_flags(0x0800_0000).args(["query", r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0", "/v", "ProcessorNameString"]).output();
        if let Ok(o) = o {
            let s = String::from_utf8_lossy(&o.stdout);
            if let Some(l) = s.lines().find(|l| l.contains("ProcessorNameString")) {
                if let Some(v) = l.split("REG_SZ").nth(1) { return v.trim().to_string(); }
            }
        }
        std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default()
    }
    #[cfg(not(windows))]
    {
        std::fs::read_to_string("/proc/cpuinfo").ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("model name")).and_then(|l| l.split(':').nth(1)).map(|v| v.trim().to_string()))
            .unwrap_or_default()
    }
}

pub fn desktop_raw(gl: &glow::Context) -> RawDevice {
    RawDevice {
        model: if cfg!(windows) { "PC com Windows".into() } else { "PC com Linux".into() },
        soc: cpu_name(),
        gpu: gl_renderer(gl),
        cores: std::thread::available_parallelism().map(|n| n.get() as i32).unwrap_or(1),
        max_mhz: max_mhz(),
        ram_mb: ram_mb(),
    }
}

pub fn android_raw(gl: &glow::Context, model: String, soc: String) -> RawDevice {
    RawDevice { model, soc, gpu: gl_renderer(gl), cores: std::thread::available_parallelism().map(|n| n.get() as i32).unwrap_or(1), max_mhz: max_mhz(), ram_mb: ram_mb() }
}

/// Nível só pela GPU; None se não reconhecer.
fn gpu_tier(r: &str) -> Option<(i32, String)> {
    let low = r.to_lowercase();
    // PC
    if low.contains("llvmpipe") || low.contains("swiftshader") || low.contains("softpipe") || low.contains("microsoft basic") || low.contains("gdi generic") {
        return Some((0, "renderização por software".into()));
    }
    if low.contains("geforce") || low.contains("nvidia") || low.contains("radeon rx") || low.contains("radeon pro") || low.contains("arc(tm) a") || low.contains("intel(r) arc") {
        return Some((4, "placa de vídeo dedicada".into()));
    }
    if low.contains("radeon") || low.contains("iris xe") || low.contains("780m") || low.contains("680m") { return Some((3, "vídeo integrado forte".into())); }
    if low.contains("intel") || low.contains("virgl") || low.contains("uhd") { return Some((2, "vídeo integrado".into())); }
    // celular
    if let Some(n) = num_after(r, "Adreno") {
        let t = if n >= 730 { 4 } else if n >= 650 { 3 } else if n >= 618 { 2 } else if n >= 540 { 1 } else { 0 };
        return Some((t, format!("Adreno {n}")));
    }
    if r.contains("Immortalis") { return Some((4, "Mali Immortalis".into())); }
    if r.contains("Xclipse") { let n = num_after(r, "Xclipse").unwrap_or(0); return Some((if n >= 900 { 4 } else { 2 }, format!("Xclipse {n}"))); }
    if let Some(i) = r.find("Mali-G") {
        let n: i32 = r[i + 6..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
        let t = match n { 925 | 720 | 715 | 710 => 4, 615 | 610 | 78 => 3, 510 | 77 | 76 | 68 | 57 => 2, 72 | 71 | 52 => 1, _ => 0 };
        return Some((t, format!("Mali-G{n}")));
    }
    if r.contains("Mali") { return Some((0, "Mali antigo".into())); }
    if r.contains("PowerVR") { return Some((if r.contains("BXM") { 2 } else { 1 }, "PowerVR".into())); }
    None
}

pub fn detect(raw: RawDevice) -> Device {
    let (mut t, mut why) = gpu_tier(&raw.gpu).unwrap_or_else(|| {
        let m = raw.max_mhz;
        (if m >= 3000 { 3 } else if m >= 2400 { 2 } else if m >= 1800 { 1 } else { 0 }, format!("CPU {:.1} GHz", m as f32 / 1000.0))
    });
    let ram_gb = (raw.ram_mb + 512) / 1024;
    let cap = if ram_gb <= 0 { 4 } else if ram_gb < 3 { 1 } else if ram_gb < 4 { 2 } else if ram_gb < 6 { 3 } else { 4 };
    if t > cap { t = cap; why += &format!(", limitado por {ram_gb} GB de RAM"); }
    Device { raw, tier: t, reason: why }
}

pub fn tier_name(t: i32) -> &'static str {
    ["Básico", "Entrada", "Intermediário", "Avançado", "Topo de linha"].get(t as usize).copied().unwrap_or("—")
}

impl Device {
    /// Nota do console neste aparelho: 0 liso, 1 com ajustes, 2 pesado.
    pub fn rating(&self, weight: i32) -> i32 {
        if weight <= 0 { return 0; }
        let d = self.tier - weight;
        if d >= 1 { 0 } else if d == 0 { 1 } else { 2 }
    }

    /// Ajustes do núcleo para este aparelho ("chave=valor;..."). Vêm antes dos padrões do console.
    pub fn core_sets(&self, core: &str) -> String {
        let t = self.tier;
        match core {
            "ppsspp" => format!("ppsspp_backend=opengl;ppsspp_internal_resolution={};ppsspp_auto_frameskip={};ppsspp_frameskip={}",
                if t >= 4 { "1440x816" } else if t >= 2 { "960x544" } else { "480x272" }, if t <= 1 { "enabled" } else { "disabled" }, if t <= 0 { "1" } else { "0" }),
            "mupen64plus_next_gles3" | "mupen64plus_next" => format!("mupen64plus-43screensize={};mupen64plus-ThreadedRenderer={};mupen64plus-EnableFBEmulation={}",
                if t >= 4 { "1280x960" } else if t >= 3 { "960x720" } else if t >= 1 { "640x480" } else { "320x240" }, if t >= 2 { "True" } else { "False" }, if t >= 2 { "True" } else { "False" }),
            "flycast" => format!("reicast_internal_resolution={};reicast_threaded_rendering=enabled;reicast_auto_skip_frame={}",
                if t >= 4 { "1920x1440" } else if t >= 3 { "1280x960" } else { "640x480" }, if t >= 3 { "disabled" } else if t == 2 { "some" } else { "more" }),
            "pcsx_rearmed" => format!("pcsx_rearmed_neon_enhancement_enable={}", if t >= 3 { "enabled" } else { "disabled" }),
            "melondsds" => format!("melonds_threaded_renderer={}", if t >= 1 { "enabled" } else { "disabled" }),
            _ => String::new(),
        }
    }
}
