# Auditoria de fluxos e segurança — 0.6.1

Feita em 15/12/2026 sobre a `main` com a 0.6.0 (PRs 4 e 5 já mesclados). Cobre todos os caminhos
que a pessoa percorre: abrir o app, biblioteca, painel de plataforma, abrir jogo, em jogo, menu de
pausa (salvar/carregar estado, salvamento automático por jogo, tamanho dos botões de toque, opções),
pergunta "Continuar de onde parou", configurações, atualização (pergunta e automática),
sincronização (pareamento, criptografia, corte no meio, versões diferentes), relatório de
travamento e caminhos do R36S/Sing OS.

Gravidade: **Crítica** (dados ou código de outro aparelho entram sem a pessoa aceitar) ·
**Alta** (perda de dados ou app inutilizável) · **Média** (comportamento errado que a pessoa
percebe) · **Baixa** (detalhe, endurecimento).

## Resumo

| # | Gravidade | Onde | Achado | Estado |
|---|---|---|---|---|
| 1 | Crítica | Sincronia | Aparelho pareado grava qualquer arquivo sem plano aceito, inclusive núcleo (código nativo) | Corrigido + teste |
| 2 | Alta | Saves/estados | Gravação não atômica: morrer no meio deixa o `.srm`/estado cortado | Corrigido + teste |
| 3 | Alta | Sincronia | Estado/save > 4 MB do mesmo tamanho é tratado como "igual" e não passa | Corrigido + teste |
| 4 | Alta | PC | Emulador que trava deixa a pessoa sem central (tela vazia) | Corrigido + teste real |
| 5 | Alta | Sincronia (Windows) | Conexão aceita herda "não bloqueante": envio grande falha, leitura gira a CPU | Corrigido (sem teste no Windows) |
| 6 | Média | Continuar de onde parou | "Abrir normalmente" e sair logo troca o salvamento automático antigo por um de segundos | Corrigido |
| 7 | Média | Central | Erro do jogo (núcleo, BIOS, GL) nunca era mostrado; `json_str` achava o valor `"error"` no lugar da chave | Corrigido + teste |
| 8 | Média | Central | Avisos com mais de 2,5 s ficavam invisíveis até os últimos 2,5 s; avisos longos saíam da tela | Corrigido + captura |
| 9 | Média | Atualização (Windows) | Falha no meio da troca deixava metade dos arquivos em cada versão | Corrigido + teste |
| 10 | Média | Atualização | Arquivo já baixado era reaproveitado só pelo tamanho, sem conferir o SHA-256 | Corrigido |
| 11 | Média | Menu de pausa | "Salvar" num espaço ocupado apagava o estado anterior com um aperto | Corrigido (2º aperto em 3 s) |
| 12 | Média | Sincronia | Versão do protocolo diferente só era bloqueada na tela de quem conecta | Corrigido no protocolo |
| 13 | Baixa | Configurações | `touch_size`/`touch_opacity` sem limite (arquivo editado ou vindo de outro aparelho) | Corrigido |
| 14 | Baixa | Diagnóstico | `diagnostico.txt` crescia para sempre; aviso dizia "progresso salvo" com salvamento desligado | Corrigido |
| 15 | Baixa | Conquistas | `conta.txt` (token RetroAchievements) sem permissão restrita no Linux/Sing OS | Corrigido (0600) |
| 16 | Baixa | Sincronia | Anúncios UDP falsos em massa enchiam a lista de aparelhos | Corrigido (máx. 16) |
| 17 | Média | Atualização | Pacotes não são assinados: confia só no HTTPS do GitHub e no SHA-256 que o próprio GitHub informa | **Aberto** (precisa de chave) |
| 18 | Baixa | Sing OS | Ports (`.sh`) rodam como root; com a sincronia, um port pode chegar de outro aparelho seu | Aberto (por desenho) |
| 19 | Baixa | Estados | Estado de outro núcleo/versão vai direto ao `unserialize`; alguns núcleos travam com estado errado | Aberto (o vigia do #4 cobre no PC) |
| 20 | Baixa | Wi-Fi (Linux PC) | Senha vai na linha de comando do `nmcli` (visível em `ps` por instantes) | Aberto |
| 21 | Baixa | Central/jogo (Android) | Central e jogo gravam `central.cfg` em processos diferentes; a central pode regravar o valor velho do tamanho dos botões | Aberto (mitigado: gravação atômica) |
| 22 | Baixa | Diagnóstico | Horas mostradas em UTC, não no fuso do aparelho | Aberto |

## Detalhes e como reproduzir

### 1. Sincronia aceitava arquivos sem o combinado (Crítica)
`Sessao::mensagem` só exigia "pareado": mensagens `M` (lista), `D`/`E` (dados) e `N` valiam a
qualquer momento, em qualquer direção, e a lista não era conferida contra o plano.
Consequências: (a) logo depois de confirmar o código, sem plano nenhum, o outro lado grava arquivos;
(b) a pessoa aceita "trazer daqui uma plataforma" e o outro lado manda para cá; (c) num plano
"só Super NES", o outro manda `nucleos/*.so`, `central.cfg`, Wi-Fi, conta. Como núcleos são código
nativo que o app carrega, isso é execução de código.
**Reproduzir (0.6.0):** `cargo test -p sing teste_intruso` com o `mod.rs`/`itens.rs` da 0.6.0 →
os 3 testes falham e aparece `nucleos/snes9x_libretro.so` gravado na vítima.
**Correção:** máquina de estados (`na_hora`): cada mensagem só vale na fase certa e no sentido
aceito; mensagem fora de hora encerra a sessão. Quem recebe confere cada item com `permitido()`
(tipo, pasta, console do plano; núcleo só no modo "meu" e mesma plataforma; itens em memória até 8 MB).

### 2. Saves e estados podiam ficar cortados (Alta)
`std::fs::write` direto no `.srm`, estados, `.state.auto`, opções do núcleo, `central.cfg`,
perfis, conquistas. No celular o sistema mata o processo em segundo plano; no R36S a bateria acaba.
**Reproduzir:** `cargo test -p sing-libretro morte_no_meio` com `std::fs::write` no lugar de
`gravar_atomico` → "arquivo cortado na rodada 0". **Correção:** `sing_libretro::gravar_atomico`
(temporário + fsync + rename + fsync da pasta) em todos esses arquivos. O teste mata o processo 12
vezes no meio da gravação de 24 MB e o arquivo está sempre inteiro.

### 3. Estados grandes não sincronizavam (Alta)
Acima de 4 MB o manifesto ia sem SHA-256 e quem recebe considerava "igual" pelo nome+tamanho.
Estado de N64/PSP/PS2 e cartão de memória têm sempre o mesmo tamanho → progresso velho no outro
aparelho, com "0 falhas". **Correção:** resumo sempre para tudo que não é ROM; vindo de aparelho
0.6.0 (sem resumo) compara também a data. Teste `estado_grande_do_mesmo_tamanho_passa`.

### 4. Travamento do emulador no PC (Alta)
A central sai ao abrir o jogo (para liberar memória) e quem a reabre é o próprio jogo ao terminar.
Se o núcleo derruba o processo, ninguém reabre: tela vazia (no Windows em modo "abre direto na
central", sem saída). **Correção:** processo vigia mínimo (`--vigiar`, sem janela) abre o jogo,
espera e reabre a central; sem resultado, grava o motivo ("erro de memória no núcleo", código de
exceção no Windows) em `ultimo-jogo.json` e `diagnostico.txt`. Testado com um núcleo que dá
segfault no quadro 30: a central volta e mostra o aviso (captura na pasta do projeto).

### 5. Conexão aceita no Windows (Alta)
O `TcpListener` fica não bloqueante; no Windows o socket aceito herda isso. Com timeout de escrita
ignorado, `write_all` de um pedaço de 256 KB devolve `WouldBlock` → "o outro aparelho parou de
responder" no meio da transferência. **Correção:** `set_nonblocking(false)` ao abrir a sessão.
Não testado no Windows de verdade.

### 6. Salvamento automático trocado ao espiar o jogo (Média)
Ao abrir, a pergunta "Continuar / Abrir normalmente"; escolhendo abrir normalmente (ou fechando a
pergunta) e saindo em seguida, o estado automático de horas antes era trocado pelo do início.
**Correção:** nesse caso o automático antigo só é substituído pelo salvamento periódico (5 min de
jogo), não ao sair nem ao ir para segundo plano.

### 7. Erro do jogo sumia (Média)
O jogo grava `{"reason":"error","error":"..."}` mas a central ignorava; além disso `json_str`
procurava `"error"` no texto e achava o **valor** de `reason`. **Correção:** leitura com
`serde_json`; a central mostra o motivo e registra em `diagnostico.txt`.

### 8–16
Ver tabela; cada um tem o comentário no código onde foi corrigido.

### 17. Pacotes de atualização sem assinatura (Aberto)
Quem conseguir publicar um Release no repositório (conta ou robô comprometido) entrega um `.exe`
ou um `.tar` do Sing OS que roda como root. No Android o sistema exige a mesma chave do APK; no
Windows e no Sing OS não há nada além do HTTPS. **Sugestão:** chave Ed25519 guardada só nos
secrets do GitHub Actions, assinatura `.sig` junto de cada pacote e a chave pública dentro do app.
Precisa que o Coelho crie o secret.

## O que não deu para testar aqui
- Windows de verdade: `netsh` (Wi-Fi), o socket herdado (#5), a troca de arquivos com `.exe` em uso
  e o vigia no Windows (compila para `x86_64-pc-windows-gnu`, não rodou).
- Android: não há NDK nesta máquina; o código mexido é comum, mas o APK não foi compilado. Morte do
  processo pelo sistema, ApplicationExitInfo e sugestões de Wi-Fi ficam para o celular.
- R36S/Sing OS: compila com `--features kms`; KMS, `wifi.txt` pelo `sing-init`, `.update` aplicado
  pelo initramfs e ports não foram rodados num aparelho.
- Rede real entre dois aparelhos (os testes usam 127.0.0.1).

## Testes novos
`sing-libretro`: `gravacao_atomica_troca_inteiro`, `morte_no_meio_da_gravacao`.
`sing`: `teste_intruso::{sem_plano_nao_grava, trazer_nao_vira_mandar, so_o_combinado_entra}`,
`estado_grande_do_mesmo_tamanho_passa`, `troca_falha_e_desfaz`, `tests_json::chave_igual_a_valor`.
