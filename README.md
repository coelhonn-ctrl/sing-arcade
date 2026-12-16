# Sing Arcade

Central de jogos com emuladores libretro, em Rust. Consoles sem núcleo libretro (PS3, PS4, Switch,
Xbox, Xbox 360, PS Vita, Wii U) rodam em emuladores externos que a central baixa da fonte oficial
e abre direto no jogo (`crates/sing/src/externos.rs`; nunca no Sing OS). Um código só para:

- **Windows / Linux (PC):** `cargo build --release -p sing` (Windows: `--target x86_64-pc-windows-gnu`). Binário `sing-arcade`.
- **Android:** `android/compilar-apk.sh <pasta com núcleos>` (precisa da chave pessoal fora do repositório: `CHAVE=... SING_CHAVE_SENHA=...`).
- **Sing OS (R36S e parecidos, RK3326):** `--no-default-features --features kms` para aarch64 (`cargo zigbuild --target aarch64-unknown-linux-gnu.2.31`), mais `crates/sing-init` e `sing-os/montar-imagem.sh`.

## Pastas

| Pasta | O que é |
|---|---|
| `crates/sing` | central (`ui/`), player (`player/`), biblioteca, capas, rede, conquistas, perfis, atualização, emuladores externos; `plat/` = desktop, android, kms |
| `crates/sing-libretro` | hospedeiro libretro |
| `crates/sing-gfx` | desenho (lotes, recortes diagonais, texto) |
| `crates/sing-cheevos` | rcheevos (RetroAchievements) vendorizado |
| `crates/sing-init` | PID 1 do Sing OS |
| `sing-os/` | montagem da imagem do Sing OS, ports/PortMaster |
| `android/` | projeto Android sem Gradle (ponte Java fina) |

## Regras

- Nada de ROMs, BIOS, chaves de console, chave de assinatura ou tokens no repositório.
- Núcleos e pacotes grandes vão como assets dos Releases, não no git.
- Cada versão consolidada vira um Release `vX.Y.Z`; os apps se atualizam a partir do Release mais novo (veja `docs/atualizacoes.md`).

Uso pessoal.
