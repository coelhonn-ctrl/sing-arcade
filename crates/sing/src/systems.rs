//! Consoles e núcleos que a Sing Arcade conhece. Os nomes de núcleo são os do buildbot do libretro.
pub struct CoreDef {
    pub id: &'static str,
    /// No PC alguns núcleos têm outro nome (o N64 do celular é a versão GLES3).
    pub id_pc: Option<&'static str>,
    pub label: &'static str,
    /// Vem dentro do APK (no PC todos vêm no instalador Completo).
    pub embedded: bool,
    /// Ajustes automáticos: "chave=valor;chave=valor".
    pub settings: &'static str,
}

pub struct SystemDef {
    pub id: &'static str,
    pub name: &'static str,
    pub maker: &'static str,
    pub gen: &'static str,
    pub year: i32,
    pub accent: u32,
    /// Nomes de pasta aceitos (sem acento, minúsculo), separados por |.
    pub folders: &'static str,
    pub exts: &'static str,
    /// Sistema no acervo libretro-thumbnails.
    pub thumbs: &'static str,
    pub bios: Option<&'static str>,
    /// 0 leve … 3 só em aparelho topo de linha.
    pub weight: i32,
    /// Jogos em CD (ignora .bin/.img soltos).
    pub disc: bool,
    pub cores: &'static [CoreDef],
}

const fn c(id: &'static str, label: &'static str, embedded: bool, settings: &'static str) -> CoreDef {
    CoreDef { id, id_pc: None, label, embedded, settings }
}

/// Emulador externo (ver `externos.rs`): id `ext:<nome>`. Só aparece onde existe.
const fn x(id: &'static str, label: &'static str) -> CoreDef {
    CoreDef { id, id_pc: None, label, embedded: false, settings: "" }
}

pub static SYSTEMS: &[SystemDef] = &[
    SystemDef { id: "nes", name: "NES", maker: "Nintendo", gen: "8-BIT", year: 1983, accent: 0xFF3D5A, folders: "nes|famicom|fc|nintendo", exts: "nes|fds|unf|unif",
        thumbs: "Nintendo - Nintendo Entertainment System", bios: None, weight: 0, disc: false,
        cores: &[c("fceumm", "FCEUmm", true, ""), c("nestopia", "Nestopia", false, ""), c("mesen", "Mesen", false, "")] },
    SystemDef { id: "snes", name: "Super NES", maker: "Nintendo", gen: "16-BIT", year: 1990, accent: 0x8B7CFF, folders: "snes|supernintendo|superfamicom|sfc|supernes", exts: "sfc|smc|swc|fig|bs",
        thumbs: "Nintendo - Super Nintendo Entertainment System", bios: None, weight: 0, disc: false,
        cores: &[c("snes9x", "Snes9x", true, ""), c("snes9x2010", "Snes9x 2010 (leve)", false, ""), c("bsnes", "bsnes", false, "")] },
    SystemDef { id: "md", name: "Mega Drive", maker: "Sega", gen: "16-BIT", year: 1988, accent: 0x2EC4FF, folders: "megadrive|genesis|md|segagenesis", exts: "md|gen|smd|bin|32x",
        thumbs: "Sega - Mega Drive - Genesis", bios: None, weight: 0, disc: false,
        cores: &[c("genesis_plus_gx", "Genesis Plus GX", true, ""), c("picodrive", "PicoDrive", false, "")] },
    SystemDef { id: "sms", name: "Master System", maker: "Sega", gen: "8-BIT", year: 1985, accent: 0xFF5D73, folders: "mastersystem|sms|segamastersystem", exts: "sms",
        thumbs: "Sega - Master System - Mark III", bios: None, weight: 0, disc: false,
        cores: &[c("genesis_plus_gx", "Genesis Plus GX", true, ""), c("picodrive", "PicoDrive", false, "")] },
    SystemDef { id: "gg", name: "Game Gear", maker: "Sega", gen: "PORTÁTIL", year: 1990, accent: 0x3DD6C4, folders: "gamegear|gg", exts: "gg",
        thumbs: "Sega - Game Gear", bios: None, weight: 0, disc: false,
        cores: &[c("genesis_plus_gx", "Genesis Plus GX", true, "")] },
    SystemDef { id: "gb", name: "Game Boy", maker: "Nintendo", gen: "PORTÁTIL", year: 1989, accent: 0x9BD14B, folders: "gb|gameboy", exts: "gb",
        thumbs: "Nintendo - Game Boy", bios: None, weight: 0, disc: false,
        cores: &[c("gambatte", "Gambatte", true, "gambatte_gb_colorization=internal;gambatte_gb_internal_palette=GB - DMG"), c("mgba", "mGBA", true, "")] },
    SystemDef { id: "gbc", name: "Game Boy Color", maker: "Nintendo", gen: "PORTÁTIL", year: 1998, accent: 0xFFC83D, folders: "gbc|gameboycolor", exts: "gbc",
        thumbs: "Nintendo - Game Boy Color", bios: None, weight: 0, disc: false,
        cores: &[c("gambatte", "Gambatte", true, ""), c("mgba", "mGBA", true, ""), c("sameboy", "SameBoy", false, "")] },
    SystemDef { id: "gba", name: "Game Boy Advance", maker: "Nintendo", gen: "PORTÁTIL", year: 2001, accent: 0xC77DFF, folders: "gba|gameboyadvance", exts: "gba",
        thumbs: "Nintendo - Game Boy Advance", bios: None, weight: 0, disc: false,
        cores: &[c("mgba", "mGBA", true, "mgba_skip_bios=ON"), c("vba_next", "VBA Next", false, ""), c("gpsp", "gpSP (leve)", false, "")] },
    SystemDef { id: "n64", name: "Nintendo 64", maker: "Nintendo", gen: "64-BIT", year: 1996, accent: 0x3DDC97, folders: "n64|nintendo64", exts: "n64|z64|v64",
        thumbs: "Nintendo - Nintendo 64", bios: None, weight: 2, disc: false,
        cores: &[CoreDef { id: "mupen64plus_next_gles3", id_pc: Some("mupen64plus_next"), label: "Mupen64Plus-Next", embedded: true,
            settings: "mupen64plus-rdp-plugin=gliden64;mupen64plus-rsp-plugin=hle;mupen64plus-43screensize=960x720;mupen64plus-cpucore=dynamic_recompiler;mupen64plus-EnableFBEmulation=True;mupen64plus-txFilterMode=None" },
            c("parallel_n64", "ParaLLEl N64", false, "")] },
    SystemDef { id: "nds", name: "Nintendo DS", maker: "Nintendo", gen: "PORTÁTIL", year: 2004, accent: 0xE8E8F0, folders: "nds|ds|nintendods", exts: "nds",
        thumbs: "Nintendo - Nintendo DS", bios: None, weight: 2, disc: false,
        cores: &[c("melondsds", "melonDS DS", true, "melonds_console_mode=ds;melonds_jit_enable=enabled;melonds_touch_mode=touch"), c("melonds", "melonDS", false, ""),
            c("desmume", "DeSmuME", false, "desmume_cpu_mode=jit;desmume_frameskip=1")] },
    SystemDef { id: "ps1", name: "PlayStation", maker: "Sony", gen: "32-BIT", year: 1994, accent: 0xFFB020, folders: "ps1|psx|playstation|psone", exts: "cue|chd|pbp|m3u|ccd|iso",
        thumbs: "Sony - PlayStation", bios: None, weight: 1, disc: true,
        cores: &[c("pcsx_rearmed", "PCSX ReARMed", true, "pcsx_rearmed_drc=enabled;pcsx_rearmed_neon_enhancement_enable=disabled"), c("swanstation", "SwanStation", false, ""), c("mednafen_psx_hw", "Beetle PSX HW", false, "")] },
    SystemDef { id: "saturn", name: "Saturn", maker: "Sega", gen: "32-BIT", year: 1994, accent: 0xB48CFF, folders: "saturn|segasaturn", exts: "cue|chd|m3u|ccd",
        thumbs: "Sega - Saturn", bios: Some("sega_101.bin e mpr-17933.bin na pasta de BIOS"), weight: 3, disc: true,
        cores: &[c("yabasanshiro", "YabaSanshiro", false, ""), c("mednafen_saturn", "Beetle Saturn", false, ""), c("kronos", "Kronos", false, "")] },
    SystemDef { id: "dc", name: "Dreamcast", maker: "Sega", gen: "128-BIT", year: 1998, accent: 0xFF7A3D, folders: "dreamcast|dc", exts: "gdi|cdi|chd|cue|m3u",
        thumbs: "Sega - Dreamcast", bios: None, weight: 2, disc: true,
        cores: &[c("flycast", "Flycast", true, "reicast_internal_resolution=640x480;reicast_threaded_rendering=enabled")] },
    SystemDef { id: "psp", name: "PSP", maker: "Sony", gen: "PORTÁTIL", year: 2004, accent: 0x7CF5FF, folders: "psp", exts: "iso|cso|pbp|chd",
        thumbs: "Sony - PlayStation Portable", bios: None, weight: 2, disc: false,
        cores: &[c("ppsspp", "PPSSPP", true, "ppsspp_backend=opengl;ppsspp_internal_resolution=960x544;ppsspp_cpu_core=JIT;ppsspp_fast_memory=enabled")] },
    SystemDef { id: "pce", name: "PC Engine", maker: "NEC", gen: "8-BIT", year: 1987, accent: 0xFF8FB1, folders: "pcengine|pce|turbografx|tg16", exts: "pce",
        thumbs: "NEC - PC Engine - TurboGrafx 16", bios: None, weight: 0, disc: false,
        cores: &[c("mednafen_pce_fast", "Beetle PCE Fast", false, "")] },
    SystemDef { id: "a2600", name: "Atari 2600", maker: "Atari", gen: "8-BIT", year: 1977, accent: 0xFF9F43, folders: "atari2600|2600|atari", exts: "a26",
        thumbs: "Atari - 2600", bios: None, weight: 0, disc: false,
        cores: &[c("stella2014", "Stella 2014", false, ""), c("stella", "Stella", false, "")] },
    SystemDef { id: "arcade", name: "Arcade", maker: "Vários", gen: "ARCADE", year: 1980, accent: 0xFF3DCB, folders: "arcade|fbneo|mame|neogeo|cps1|cps2|cps3", exts: "",
        thumbs: "FBNeo - Arcade Games", bios: None, weight: 1, disc: false,
        cores: &[c("fbneo", "FinalBurn Neo", false, ""), c("mame2003_plus", "MAME 2003-Plus", false, ""), c("mame2010", "MAME 2010", false, "")] },
    SystemDef { id: "gc", name: "GameCube", maker: "Nintendo", gen: "128-BIT", year: 2001, accent: 0x9D7CFF, folders: "gc|gamecube|ngc", exts: "iso|gcm|rvz|ciso|gcz",
        thumbs: "Nintendo - GameCube", bios: None, weight: 3, disc: false,
        cores: &[c("dolphin", "Dolphin", false, "")] },
    SystemDef { id: "3ds", name: "Nintendo 3DS", maker: "Nintendo", gen: "PORTÁTIL", year: 2011, accent: 0xFF4F64, folders: "3ds|n3ds|nintendo3ds", exts: "3ds|cci|cxi|3dsx",
        thumbs: "Nintendo - Nintendo 3DS", bios: None, weight: 3, disc: false,
        cores: &[c("citra", "Citra", false, ""), c("azahar", "Azahar (núcleo)", false, ""), x("ext:azahar", "Azahar")] },
    // ---- mais consoles e computadores (pedido: o máximo de emuladores que existir em libretro) ----
    SystemDef { id: "32x", name: "Sega 32X", maker: "Sega", gen: "32-BIT", year: 1994, accent: 0xFF6B3D, folders: "32x|sega32x", exts: "32x",
        thumbs: "Sega - 32X", bios: None, weight: 0, disc: false,
        cores: &[c("picodrive", "PicoDrive", false, "")] },
    SystemDef { id: "segacd", name: "Sega CD", maker: "Sega", gen: "16-BIT", year: 1991, accent: 0x5AA9FF, folders: "segacd|megacd|mega-cd", exts: "cue|chd|m3u|iso",
        thumbs: "Sega - Mega-CD - Sega CD", bios: Some("bios_CD_U.bin, bios_CD_E.bin, bios_CD_J.bin na pasta de BIOS"), weight: 0, disc: true,
        cores: &[c("genesis_plus_gx", "Genesis Plus GX", true, ""), c("picodrive", "PicoDrive", false, "")] },
    SystemDef { id: "sg1000", name: "SG-1000", maker: "Sega", gen: "8-BIT", year: 1983, accent: 0x7FD0FF, folders: "sg1000|sg-1000", exts: "sg",
        thumbs: "Sega - SG-1000", bios: None, weight: 0, disc: false,
        cores: &[c("genesis_plus_gx", "Genesis Plus GX", true, ""), c("gearsystem", "Gearsystem", false, "")] },
    SystemDef { id: "pcecd", name: "PC Engine CD", maker: "NEC", gen: "16-BIT", year: 1988, accent: 0xFFA3C4, folders: "pcenginecd|pcecd|turbografxcd|tg16cd", exts: "cue|chd|m3u|ccd",
        thumbs: "NEC - PC Engine CD - TurboGrafx-CD", bios: Some("syscard3.pce na pasta de BIOS"), weight: 0, disc: true,
        cores: &[c("mednafen_pce_fast", "Beetle PCE Fast", false, "")] },
    SystemDef { id: "sgfx", name: "SuperGrafx", maker: "NEC", gen: "16-BIT", year: 1989, accent: 0xFF7FA8, folders: "supergrafx|sgx", exts: "sgx",
        thumbs: "NEC - PC Engine SuperGrafx", bios: None, weight: 0, disc: false,
        cores: &[c("mednafen_supergrafx", "Beetle SuperGrafx", false, "")] },
    SystemDef { id: "pcfx", name: "PC-FX", maker: "NEC", gen: "32-BIT", year: 1994, accent: 0xE07FFF, folders: "pcfx|pc-fx", exts: "cue|chd|m3u|ccd",
        thumbs: "NEC - PC-FX", bios: Some("pcfx.rom na pasta de BIOS"), weight: 1, disc: true,
        cores: &[c("mednafen_pcfx", "Beetle PC-FX", false, "")] },
    SystemDef { id: "a5200", name: "Atari 5200", maker: "Atari", gen: "8-BIT", year: 1982, accent: 0xFFB347, folders: "atari5200|5200", exts: "a52",
        thumbs: "Atari - 5200", bios: Some("5200.rom na pasta de BIOS"), weight: 0, disc: false,
        cores: &[c("a5200", "a5200", false, ""), c("atari800", "Atari800", false, "")] },
    SystemDef { id: "a7800", name: "Atari 7800", maker: "Atari", gen: "8-BIT", year: 1986, accent: 0xFFC56B, folders: "atari7800|7800", exts: "a78",
        thumbs: "Atari - 7800", bios: None, weight: 0, disc: false,
        cores: &[c("prosystem", "ProSystem", false, "")] },
    SystemDef { id: "lynx", name: "Atari Lynx", maker: "Atari", gen: "PORTÁTIL", year: 1989, accent: 0xFFD36B, folders: "lynx|atarilynx", exts: "lnx|o",
        thumbs: "Atari - Lynx", bios: Some("lynxboot.img na pasta de BIOS"), weight: 0, disc: false,
        cores: &[c("handy", "Handy", false, ""), c("mednafen_lynx", "Beetle Lynx", false, "")] },
    SystemDef { id: "jaguar", name: "Atari Jaguar", maker: "Atari", gen: "64-BIT", year: 1993, accent: 0xFF5A36, folders: "jaguar|atarijaguar", exts: "j64|jag",
        thumbs: "Atari - Jaguar", bios: None, weight: 1, disc: false,
        cores: &[c("virtualjaguar", "Virtual Jaguar", false, "")] },
    SystemDef { id: "ngp", name: "Neo Geo Pocket", maker: "SNK", gen: "PORTÁTIL", year: 1998, accent: 0x8FE3A0, folders: "ngp|neogeopocket|ngpc|neogeopocketcolor", exts: "ngp|ngc",
        thumbs: "SNK - Neo Geo Pocket Color", bios: None, weight: 0, disc: false,
        cores: &[c("mednafen_ngp", "Beetle NeoPop", false, ""), c("race", "RACE", false, "")] },
    SystemDef { id: "neocd", name: "Neo Geo CD", maker: "SNK", gen: "16-BIT", year: 1994, accent: 0xFFE14D, folders: "neogeocd|neocd", exts: "cue|chd",
        thumbs: "SNK - Neo Geo CD", bios: Some("BIOS do Neo Geo CD em bios/neocd"), weight: 0, disc: true,
        cores: &[c("neocd", "NeoCD", false, "")] },
    SystemDef { id: "wswan", name: "WonderSwan", maker: "Bandai", gen: "PORTÁTIL", year: 1999, accent: 0x6BE0FF, folders: "wonderswan|wswan|wonderswancolor|wsc", exts: "ws|wsc",
        thumbs: "Bandai - WonderSwan Color", bios: None, weight: 0, disc: false,
        cores: &[c("mednafen_wswan", "Beetle WonderSwan", false, "")] },
    SystemDef { id: "vb", name: "Virtual Boy", maker: "Nintendo", gen: "32-BIT", year: 1995, accent: 0xFF3030, folders: "virtualboy|vb", exts: "vb|vboy",
        thumbs: "Nintendo - Virtual Boy", bios: None, weight: 0, disc: false,
        cores: &[c("mednafen_vb", "Beetle VB", false, "")] },
    SystemDef { id: "pokemini", name: "Pokémon Mini", maker: "Nintendo", gen: "PORTÁTIL", year: 2001, accent: 0xFFE066, folders: "pokemini|pokemonmini", exts: "min",
        thumbs: "Nintendo - Pokemon Mini", bios: None, weight: 0, disc: false,
        cores: &[c("pokemini", "PokeMini", false, "")] },
    SystemDef { id: "3do", name: "3DO", maker: "Panasonic", gen: "32-BIT", year: 1993, accent: 0xD9A441, folders: "3do|panasonic3do", exts: "iso|cue|chd",
        thumbs: "The 3DO Company - 3DO", bios: Some("panafz10.bin na pasta de BIOS"), weight: 1, disc: true,
        cores: &[c("opera", "Opera", false, "")] },
    SystemDef { id: "coleco", name: "ColecoVision", maker: "Coleco", gen: "8-BIT", year: 1982, accent: 0xA3A3FF, folders: "coleco|colecovision", exts: "col",
        thumbs: "Coleco - ColecoVision", bios: Some("colecovision.rom na pasta de BIOS"), weight: 0, disc: false,
        cores: &[c("gearcoleco", "Gearcoleco", false, "")] },
    SystemDef { id: "intv", name: "Intellivision", maker: "Mattel", gen: "8-BIT", year: 1979, accent: 0xC7A36B, folders: "intellivision|intv", exts: "int",
        thumbs: "Mattel - Intellivision", bios: Some("exec.bin e grom.bin na pasta de BIOS"), weight: 0, disc: false,
        cores: &[c("freeintv", "FreeIntv", false, "")] },
    SystemDef { id: "vectrex", name: "Vectrex", maker: "GCE", gen: "8-BIT", year: 1982, accent: 0x9CFFB0, folders: "vectrex", exts: "vec",
        thumbs: "GCE - Vectrex", bios: None, weight: 0, disc: false,
        cores: &[c("vecx", "vecx", false, "")] },
    SystemDef { id: "o2", name: "Odyssey²", maker: "Magnavox", gen: "8-BIT", year: 1978, accent: 0xB7E36B, folders: "odyssey2|videopac|o2", exts: "bin",
        thumbs: "Magnavox - Odyssey2", bios: Some("o2rom.bin na pasta de BIOS"), weight: 0, disc: false,
        cores: &[c("o2em", "O2EM", false, "")] },
    SystemDef { id: "supervision", name: "Supervision", maker: "Watara", gen: "PORTÁTIL", year: 1992, accent: 0xB0C4B1, folders: "supervision|watara", exts: "sv",
        thumbs: "Watara - Supervision", bios: None, weight: 0, disc: false,
        cores: &[c("potator", "Potator", false, "")] },
    SystemDef { id: "ps2", name: "PlayStation 2", maker: "Sony", gen: "128-BIT", year: 2000, accent: 0x5B7CFF, folders: "ps2|playstation2", exts: "iso|chd|cso|bin",
        thumbs: "Sony - PlayStation 2", bios: Some("BIOS do PS2 (scph*.bin) em bios/pcsx2/bios"), weight: 3, disc: false,
        cores: &[c("pcsx2", "PCSX2 (núcleo)", false, ""), x("ext:pcsx2", "PCSX2"), x("ext:armsx2", "ARMSX2"), x("ext:nethersx2", "NetherSX2 / AetherSX2"), c("play", "Play!", false, "")] },
    SystemDef { id: "wii", name: "Wii", maker: "Nintendo", gen: "128-BIT", year: 2006, accent: 0x9FE7FF, folders: "wii", exts: "iso|rvz|wbfs|ciso|gcz|wad",
        thumbs: "Nintendo - Wii", bios: None, weight: 3, disc: false,
        cores: &[c("dolphin", "Dolphin", false, "")] },
    SystemDef { id: "msx", name: "MSX", maker: "Microsoft", gen: "COMPUTADOR", year: 1983, accent: 0x6BA5FF, folders: "msx|msx2", exts: "rom|mx1|mx2|dsk|cas",
        thumbs: "Microsoft - MSX", bios: Some("pasta Machines do blueMSX em bios"), weight: 0, disc: false,
        cores: &[c("bluemsx", "blueMSX", false, ""), c("fmsx", "fMSX", false, "")] },
    SystemDef { id: "c64", name: "Commodore 64", maker: "Commodore", gen: "COMPUTADOR", year: 1982, accent: 0x8F8FFF, folders: "c64|commodore64", exts: "d64|t64|prg|crt|tap",
        thumbs: "Commodore - 64", bios: None, weight: 0, disc: false,
        cores: &[c("vice_x64", "VICE x64", false, "")] },
    SystemDef { id: "amiga", name: "Amiga", maker: "Commodore", gen: "COMPUTADOR", year: 1985, accent: 0xFF8C5A, folders: "amiga", exts: "adf|hdf|lha|ipf|m3u",
        thumbs: "Commodore - Amiga", bios: Some("kick34005.A500 e outras Kickstart na pasta de BIOS"), weight: 0, disc: false,
        cores: &[c("puae", "PUAE", false, "")] },
    SystemDef { id: "zx", name: "ZX Spectrum", maker: "Sinclair", gen: "COMPUTADOR", year: 1982, accent: 0xFF5050, folders: "zxspectrum|spectrum|zx", exts: "tzx|tap|z80|sna|scl|trd",
        thumbs: "Sinclair - ZX Spectrum", bios: None, weight: 0, disc: false,
        cores: &[c("fuse", "Fuse", false, "")] },
    SystemDef { id: "cpc", name: "Amstrad CPC", maker: "Amstrad", gen: "COMPUTADOR", year: 1984, accent: 0x50C8FF, folders: "amstradcpc|cpc", exts: "dsk|sna|cdt",
        thumbs: "Amstrad - CPC", bios: None, weight: 0, disc: false,
        cores: &[c("cap32", "Caprice32", false, "")] },
    SystemDef { id: "atarist", name: "Atari ST", maker: "Atari", gen: "COMPUTADOR", year: 1985, accent: 0xB0B0B0, folders: "atarist|st", exts: "st|msa|stx",
        thumbs: "Atari - ST", bios: Some("tos.img na pasta de BIOS"), weight: 0, disc: false,
        cores: &[c("hatari", "Hatari", false, "")] },
    SystemDef { id: "pc98", name: "PC-98", maker: "NEC", gen: "COMPUTADOR", year: 1982, accent: 0x7FB3D5, folders: "pc98|pc-98", exts: "d98|fdi|hdi|hdm",
        thumbs: "NEC - PC-98", bios: Some("arquivos do NP2kai em bios/np2kai"), weight: 0, disc: false,
        cores: &[c("np2kai", "Neko Project II kai", false, "")] },
    SystemDef { id: "dos", name: "DOS", maker: "PC", gen: "COMPUTADOR", year: 1981, accent: 0xC0C0C0, folders: "dos|msdos|pc", exts: "exe|com|bat|dosz",
        thumbs: "DOS", bios: None, weight: 0, disc: false,
        cores: &[c("dosbox_pure", "DOSBox Pure", false, "")] },
    SystemDef { id: "scummvm", name: "ScummVM", maker: "Aventuras", gen: "COMPUTADOR", year: 1987, accent: 0x7FE07F, folders: "scummvm|scumm", exts: "scummvm",
        thumbs: "ScummVM", bios: None, weight: 0, disc: false,
        cores: &[c("scummvm", "ScummVM", false, "")] },
    // ---- consoles modernos: só emuladores externos (sem núcleo libretro). Nunca no Sing OS. ----
    SystemDef { id: "ps3", name: "PlayStation 3", maker: "Sony", gen: "HD", year: 2006, accent: 0x6E8BFF, folders: "ps3|playstation3", exts: "iso|ps3",
        thumbs: "Sony - PlayStation 3", bios: Some("Firmware do PS3 (PS3UPDAT.PUP): instale pelo próprio emulador"), weight: 3, disc: false,
        cores: &[x("ext:rpcs3", "RPCS3"), x("ext:armsx3", "ARMSX3"), x("ext:aps3e", "aPS3e")] },
    SystemDef { id: "ps4", name: "PlayStation 4", maker: "Sony", gen: "HD", year: 2013, accent: 0x3D7BFF, folders: "ps4|playstation4", exts: "ps4",
        thumbs: "Sony - PlayStation 4", bios: Some("Jogo instalado em pasta (com eboot.bin) ou arquivo .ps4 com o código do jogo"), weight: 3, disc: false,
        cores: &[x("ext:shadps4", "shadPS4"), x("ext:bachatas4", "Bachata S4")] },
    SystemDef { id: "switch", name: "Nintendo Switch", maker: "Nintendo", gen: "HÍBRIDO", year: 2017, accent: 0xFF4D5E, folders: "switch|nintendoswitch|ns", exts: "nsp|xci|nca|nro|nso",
        thumbs: "", bios: Some("prod.keys e firmware do seu Switch: instale pelo próprio emulador"), weight: 3, disc: false,
        cores: &[x("ext:eden", "Eden"), x("ext:citron", "Citron Neo"), x("ext:ryubing", "Ryubing (Ryujinx)"), x("ext:yuzu", "yuzu / Sudachi / Suyu / Torzu")] },
    SystemDef { id: "xbox", name: "Xbox", maker: "Microsoft", gen: "128-BIT", year: 2001, accent: 0x52D05A, folders: "xbox|xboxclassic", exts: "iso|xiso",
        thumbs: "Microsoft - Xbox", bios: Some("BIOS, MCPX e HDD do Xbox: configure no xemu"), weight: 3, disc: false,
        cores: &[x("ext:xemu", "xemu"), x("ext:hakux", "hakuX")] },
    SystemDef { id: "x360", name: "Xbox 360", maker: "Microsoft", gen: "HD", year: 2005, accent: 0x7BE35C, folders: "xbox360|x360", exts: "iso|xex|zar",
        thumbs: "Microsoft - Xbox 360", bios: None, weight: 3, disc: false,
        cores: &[x("ext:xenia", "Xenia Canary"), x("ext:xendroid", "XenDroid")] },
    SystemDef { id: "vita", name: "PS Vita", maker: "Sony", gen: "PORTÁTIL", year: 2011, accent: 0x5AC8FF, folders: "psvita|vita", exts: "psvita",
        thumbs: "Sony - PlayStation Vita", bios: Some("Firmware do Vita e jogos instalados pelo Vita3K; o .psvita guarda o código do jogo"), weight: 3, disc: false,
        cores: &[x("ext:vita3k", "Vita3K")] },
    SystemDef { id: "wiiu", name: "Wii U", maker: "Nintendo", gen: "HD", year: 2012, accent: 0x3FC5FF, folders: "wiiu|wii-u", exts: "wua|wud|wux|rpx|wuhb",
        thumbs: "Nintendo - Wii U", bios: Some("keys.txt do seu Wii U na pasta do Cemu"), weight: 3, disc: false,
        cores: &[x("ext:cemu", "Cemu")] },
    // Ports (PortMaster): jogos de PC recompilados para o portátil. Só no Sing OS (feature kms);
    // cada um é um script .sh em roms/ports que o sing-init roda com a central fora da memória.
    // roms/tools (menu Tools do ArkOS/dArkOS, onde lojas como a R36S Store instalam apps) entra junto.
    SystemDef { id: "ports", name: "Ports", maker: "PortMaster", gen: "PC PORTADO", year: 2020, accent: 0xF2A93B, folders: "ports|port|portmaster|tools", exts: "sh",
        thumbs: "", bios: None, weight: 0, disc: false,
        cores: &[c("port", "PortMaster", true, "")] },
    // Jogos do próprio aparelho: instalados pelas lojas do PC ou como app no celular.
    // Não usam núcleo nem ROM: a central só abre (a loja ou o Android rodam o jogo).
    SystemDef { id: "steam", name: "Steam", maker: "Valve", gen: "PC", year: 2003, accent: 0x66C0F4, folders: "steam", exts: "",
        thumbs: "", bios: None, weight: 0, disc: false, cores: &[c(NATIVO, "Steam", true, "")] },
    SystemDef { id: "gog", name: "GOG", maker: "GOG.com", gen: "PC", year: 2008, accent: 0xB96CFF, folders: "gog", exts: "",
        thumbs: "", bios: None, weight: 0, disc: false, cores: &[c(NATIVO, "GOG", true, "")] },
    SystemDef { id: "epic", name: "Epic Games", maker: "Epic", gen: "PC", year: 2018, accent: 0xE8E8E8, folders: "epic|epicgames", exts: "",
        thumbs: "", bios: None, weight: 0, disc: false, cores: &[c(NATIVO, "Epic Games", true, "")] },
    SystemDef { id: "android", name: "Jogos do celular", maker: "Android", gen: "CELULAR", year: 2008, accent: 0x3DDC84, folders: "android|apps", exts: "",
        thumbs: "", bios: None, weight: 0, disc: false, cores: &[c(NATIVO, "Android", true, "")] },
];

/// "Núcleo" dos jogos do próprio aparelho: não é libretro, quem roda é a loja ou o sistema.
pub const NATIVO: &str = "nativo";

/// Jogo instalado no aparelho (Steam, GOG, Epic, app do Android), não ROM.
pub fn is_native(sys: usize) -> bool { SYSTEMS.get(sys).is_some_and(|s| s.cores.first().is_some_and(|c| c.id == NATIVO)) }

/// Índice do sistema "Ports".
pub fn ports_index() -> usize { SYSTEMS.iter().position(|s| s.id == "ports").unwrap_or(0) }

/// Console que só roda com emulador externo (PS3, PS4, Switch…): não existe no Sing OS.
pub fn so_externo(s: &SystemDef) -> bool { s.cores.iter().all(|c| crate::externos::e_externo(c.id)) }

impl CoreDef {
    /// Existe nesta plataforma (núcleo do buildbot daqui, ou emulador externo que roda aqui).
    pub fn disponivel(&self) -> bool {
        match crate::externos::por_id(self.id) {
            Some(e) => e.disponivel(),
            None => !crate::externos::e_externo(self.id) && crate::net::core_available(self.plat_id()),
        }
    }

    /// Nome do núcleo nesta plataforma.
    pub fn plat_id(&self) -> &'static str {
        if cfg!(target_os = "android") { self.id } else { self.id_pc.unwrap_or(self.id) }
    }
}

/// Minúsculo e sem acento, só letras e números.
pub fn normalize_name(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        let c = match ch {
            'à'..='å' | 'À'..='Å' => 'a',
            'ç' | 'Ç' => 'c',
            'è'..='ë' | 'È'..='Ë' => 'e',
            'ì'..='ï' | 'Ì'..='Ï' => 'i',
            'ñ' | 'Ñ' => 'n',
            'ò'..='ö' | 'ø' | 'Ò'..='Ö' | 'Ø' => 'o',
            'ù'..='ü' | 'Ù'..='Ü' => 'u',
            c => c.to_ascii_lowercase(),
        };
        if c.is_ascii_alphanumeric() { o.push(c); }
    }
    o
}

fn in_list(list: &str, item: &str) -> bool { !item.is_empty() && list.split('|').any(|x| x == item) }

pub fn by_id(id: &str) -> Option<usize> { SYSTEMS.iter().position(|s| s.id == id) }

pub fn for_folder(folder: &str) -> Option<usize> {
    let n = normalize_name(folder);
    SYSTEMS.iter().position(|s| in_list(s.folders, &n) || normalize_name(s.name) == n || s.id == n)
}

pub fn has_ext(s: &SystemDef, ext: &str) -> bool { in_list(s.exts, &ext.to_ascii_lowercase()) }

/// Extensão que só um console usa (jogo solto fora das pastas por console).
pub fn for_loose_ext(ext: &str) -> Option<usize> {
    let mut hit = None;
    for (i, s) in SYSTEMS.iter().enumerate() {
        if has_ext(s, ext) { if hit.is_some() { return None; } hit = Some(i); }
    }
    hit
}

/// "Legend of Zelda, The - A Link to the Past (USA) [!]" -> ("The Legend of Zelda - A Link to the Past", "USA")
pub fn make_title(base: &str) -> (String, String) {
    let mut t = String::new();
    let mut region = String::new();
    let mut depth = 0;
    let chars: Vec<char> = base.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '(' || ch == '[' {
            if ch == '(' && region.is_empty() {
                if let Some(e) = chars[i + 1..].iter().position(|&c| c == ')') { region = chars[i + 1..i + 1 + e].iter().collect(); }
            }
            depth += 1;
            continue;
        }
        if ch == ')' || ch == ']' { if depth > 0 { depth -= 1; } continue; }
        if depth == 0 { t.push(if ch == '_' { ' ' } else { ch }); }
    }
    let t = t.trim_end().to_string();
    let title = if let Some(i) = t.find(", The") {
        let after = &t[i + 5..];
        if after.is_empty() || after.starts_with(' ') || after.starts_with(':') { format!("The {}{}", &t[..i], after) } else { t.clone() }
    } else { t.clone() };
    (if title.is_empty() { base.to_string() } else { title }, region)
}

/// Ordem de preferência de núcleo nos portáteis fracos (RK3326: 4x Cortex-A35, Mali-G31).
/// O que não estiver na lista do console fica com o padrão dele.
pub fn handheld_pref(sys: &str) -> &'static [&'static str] {
    match sys {
        "nes" => &["fceumm"],
        "snes" => &["snes9x2010", "snes9x"],
        "md" | "sms" | "gg" | "segacd" | "32x" => &["picodrive", "genesis_plus_gx"],
        "gb" | "gbc" => &["gambatte"],
        "gba" => &["gpsp", "mgba"],
        "psx" | "ps1" => &["pcsx_rearmed"],
        "n64" => &["mupen64plus_next", "parallel_n64"],
        "pce" | "pcecd" => &["mednafen_pce_fast"],
        "a2600" => &["stella2014", "stella"],
        _ => &[],
    }
}
