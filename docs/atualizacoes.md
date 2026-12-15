# Atualizações automáticas

Cada versão consolidada vira um **Release** `vX.Y.Z` neste repositório. Ao abrir, a central
confere o Release mais novo e, se a versão for maior que a instalada, baixa o pacote da sua
plataforma.

## Custo

- No máximo **uma conferência a cada 6 horas** (a central reabre a cada jogo; nas outras vezes é
  só um `stat` num arquivo de marca). "Procurar atualização agora" ignora o intervalo.
- Uma chamada pequena à API (`releases/latest`), na thread de rede que já existe. Nada fica rodando.
- O download só acontece quando há versão nova; o arquivo é conferido por tamanho e sha256.

## Por plataforma

| Plataforma | Arquivo do Release | Como aplica |
|---|---|---|
| Windows | `*-windows-atualizacao.zip` | Troca os arquivos da pasta na hora (o `.exe` em uso vira `.old`, apagado na abertura seguinte). Vale na próxima vez que a central abrir. A pasta precisa aceitar gravação (não use Arquivos de Programas). |
| Android | `*-android-leve.apk` ou `*-android-completo.apk` (o mesmo tipo instalado) | Abre o instalador do Android, que pede confirmação. Na primeira vez o Android pede para liberar "instalar apps desconhecidos" para a Sing Arcade. Mesma chave de assinatura: instala por cima. |
| Sing OS (R36S) | `*-singos-atualizacao.tar` | Com Wi-Fi, baixa para `.update/` no cartão. O initramfs do Arch R confere o md5 e instala KERNEL e SYSTEM na próxima vez que o aparelho ligar. |

## A chave (repositório privado)

O repositório é privado, então cada aparelho guarda uma **chave só de leitura** do GitHub. Ela
nunca vai no código nem no chat.

1. Abra https://github.com/settings/personal-access-tokens/new (token "fine-grained").
2. Nome: `Sing Arcade` (ou um por aparelho). Validade: a que preferir; quando vencer, gere outra.
3. **Repository access:** *Only select repositories* → `sing-arcade`.
4. **Permissions → Repository permissions → Contents:** *Read-only* (Metadata entra sozinho).
5. Gere e copie (começa com `github_pat_`).
6. No app: **Configurações → Sobre → Atualizações automáticas** e cole.
   No Sing OS: edite `github.txt` na raiz da partição SING_DADOS (`chave=github_pat_...`).

A chave fica em `github-chave.txt` na pasta de dados do app. "Apagar a chave" desliga as atualizações.

## Publicar uma versão

1. Suba `version` em `Cargo.toml` e, no Android, `versionCode`/`versionName` em `android/app/AndroidManifest.xml`.
2. Compile: Windows (`cargo build --release -p sing --target x86_64-pc-windows-gnu` + `scripts/empacotar-windows.sh`),
   Android (`android/compilar-apk.sh` leve e completo, com a chave pessoal), Sing OS
   (`sing-os/montar-imagem.sh` com `ATUALIZACAO=...-singos-atualizacao.tar`).
3. `scripts/publicar-release.sh X.Y.Z <pasta com os pacotes> notas.md <commit>`. O Release nasce
   como rascunho e só é publicado depois que todos os arquivos subiram.

Teste sem rede: `scripts/teste-atualizacao.py 8765` e
`SING_TESTE_API=http://127.0.0.1:8765 SING_TESTE_SUFIXO=-teste.bin cargo test -p sing --lib update -- --include-ignored`.
