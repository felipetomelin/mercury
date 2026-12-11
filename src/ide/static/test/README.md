# Testes da IDE web

Sem build de frontend, pacotes npm ou dependências de teste externas.

## Funções puras e sintaxe ESM

```sh
node --test src/ide/static/test/*.test.mjs
```

Cobre os limites de 16 MiB e 20 anexos, agrupamento estável por urgência,
composição da mensagem e o formato Unix de `src/server/attachment_paste.rs`:
relativo dentro do workspace, absoluto fora dele, prefixo, aspas, escapes e
recusa de caracteres de controle. `app.js` e `lib.js` também são compilados
explicitamente como ESM para detectar erros de sintaxe do navegador.

## Chrome real com servidor real (macOS)

Depois de `cargo build --offline --locked` com a toolchain do projeto:

```sh
MERCURY_SMOKE_TMP="$HOME/.hermes/cache/scratch" \
  node src/ide/static/test/browser-smoke.mjs
```

O script usa somente bibliotecas nativas do Node (incluindo WebSocket/CDP).
`MERCURY_BIN` e `CHROME_BIN` podem indicar outros binários. O diretório temporário
padrão é `.cache/ide-smoke` do repositório. Servidor, IDE, Chrome e arquivos
transitórios são encerrados/removidos em `finally`. O socket é curto em `/tmp`.
HOME/XDG, homes dos agentes e perfil do Chrome são isolados; `HERMES_HOME` não
é herdado. Learn/Knowledge e preparação automática de integrações ficam desligados.
O clipboard textual é restaurado depois da verificação de cópia.

Usa hooks explicitamente sintéticos de `pi` pelo socket real, sem executar
qualquer provedor. Verifica três grupos de urgência, saída real da API, caminhos
colados, mensagem de limite de 20 arquivos, imagem acima de 16 MiB, bloqueio de
envio por erro, alvos de botão de pelo menos 44 px, overflow horizontal zero nas
três vistas em 1440 e 390 px, clipboard real, Enter sem envio, envio explícito por
botão e Ctrl+Enter recusado pelo agente bloqueado, retenção do rascunho, gate 401
e recuperação de conexão por retry. As falhas de rede induzidas para testar
401/offline são separadas da coleta inicial de console/rede sem erros.

## Validação em 2026-12-11

- `node --test src/ide/static/test/*.test.mjs`: 17 passaram, zero falhas.
- `cargo test --offline --locked -p mercury ide:: -- --test-threads=1`: 24 passaram.
- `cargo fmt --all --check`: passou.
- `cargo clippy --offline --locked -p mercury --all-targets -- -D warnings`: passou.
- `cargo build --offline --locked` e `git diff --check`: passaram.
- Chrome headless: 1440 px com colunas 340/740/360 px; 390 px com uma coluna.
  Overflow horizontal medido: zero nas três vistas; nenhum botão visível menor
  que 44 px; console e respostas de rede iniciais sem erros. Cópia, Enter sem
  envio, recusa real do prompt explícito, token inválido e retry passaram.

## Limites e integração pendente

- Esta branch preserva o contrato HTTP Rust existente, exceto pelas rotas de
  `lib.js` e favicon vazio (204). Na base atual `attachment.stage` não está na
  allowlist da IDE e o limite HTTP ainda é 256 KiB. O cliente faz o POST real
  com `data_base64`, `message_id`, workspace/agente e apresenta a recusa, mas o
  upload de imagem até 16 MiB precisa da alteração de backend do integrador.
  O smoke não declara sucesso de staging nesta base.
- O servidor de staging aceita imagens, não qualquer documento. Arquivos não
  suportados têm de ser recusados pelo servidor e ficam em erro no composer.
- O formato de anexos usa exatamente `attachment.paste_text`. Não há método
  exposto para ler `[attachments]` para caminhos arbitrários colados: esses
  seguem o formato padrão testado no cliente e os controles locais editáveis.
- Voz na IDE está indisponível de propósito. Nenhum microfone é aberto, nenhuma
  transcrição é simulada. O botão informa que o ditado está na TUI
  (`prefix+shift+v`); Copiar rascunho funciona sem captura de áudio na IDE.
- Aprovações, fila e configuração de modelo do mockup não possuem contrato de
  mutação nesta API. O painel mostra dados reais do agente e orienta decidir
  permissões na TUI, sem simular sucesso ou enviar teclas cruas.
- Migração cookie HttpOnly: a fronteira de autenticação é `api()`, com
  `credentials: 'same-origin'`, `X-Mercury-Requested: 1` e fallback fragmento/Bearer.
  Reexecutar os testes Rust/Chrome depois da integração do contrato de auth.
