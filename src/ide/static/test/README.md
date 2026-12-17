# Testes da IDE web

Sem build de frontend, pacotes npm ou dependências de teste externas.

## Funções puras e sintaxe ESM

```sh
node --test src/ide/static/test/*.test.mjs
```

Cobre caminhos relativos/absolutos, prefixo/aspas/escapes Unix, caracteres de
controle, composição, agrupamento de atenção, limites de 16 MiB e 20 anexos.
Compila app.js, lib.js e i18n.js como ESM para detectar erros de sintaxe do navegador.

`i18n.test.mjs` cobre as tabelas `en` e `pt-BR`: mesmas chaves, sem valores vazios,
mesmos placeholders, resolucao salvo > `?lang=` > ingles (invalido cai em ingles,
`navigator.language` nao e usado) e rotulos de urgencia (`needs_you`,
`finished_unseen`, `working`) que mudam com o idioma.

## Chrome real com servidor real (macOS)

Depois de `cargo build --offline --locked` com a toolchain do projeto:

```sh
MERCURY_SMOKE_TMP="$HOME/.hermes/cache/scratch" \
  node src/ide/static/test/browser-smoke.mjs
```

Somente bibliotecas nativas do Node (incluindo WebSocket/CDP). `MERCURY_BIN`
e `CHROME_BIN` podem indicar outros binários. O scratch padrão é
`.cache/ide-smoke` no repositório; sockets ficam no scratch e precisam de caminho
curto o suficiente para Unix. HOME/XDG, homes de agentes, staging e Chrome são
isolados; HERMES_HOME não é herdado. Chrome usa `--disable-gpu`,
`--password-store=basic` e `--use-mock-keychain` para não depender da GPU/keychain
pessoal. Cada comando CDP tem timeout de 30 s e uma conexão encerrada rejeita
comandos pendentes; timeout é falha real, não PASS. O negativo >24 MiB transmite
HTTP em chunks e lê o 413 precoce, evitando que fetch o descarte com EPIPE quando
o servidor fecha após seu drain limitado. Learn/Knowledge e preparação automática de
integrações ficam desligados. Filhos e temporários são removidos em `finally`.
O clipboard textual é restaurado após a verificação de cópia.

Hooks de pi são explicitamente sintéticos, sem executar provedor. Exercita:

- Shell HTML/JS/CSS público, sem dados de sessão ou Set-Cookie. APIs sem Bearer,
  com cookie (mesmo com `X-Mercury-IDE: 1`) ou token em query recebem 401.
- Entrada `/#t=TOKEN` capturada em sessionStorage por origem/aba e removida da
  barra antes da API. RPC, attention e SSE via fetch levam Authorization explícito,
  `credentials: omit`; não há token em localStorage, cookie ou query.
- Reload mantém acesso; aba independente precisa novamente do link/token.
  Login recusa token errado e permite corrigir sem navegação/query. Uma porta
  loopback diferente não lê o storage nem recebe Cookie/Authorization.
- Testes Node executam o bootstrap/API reais em VM e cobrem storage bloqueado
  (token só em memória: nesse caso reload exige novamente o link).
- Upload de PNG pelo navegador e pelo HTTP real; bytes gravados são conferidos.
  O HTTP aceita base64 de 16 MiB de bytes mais envelope (máximo 24 MiB somente
  para attachment.stage); outros métodos continuam limitados a 256 KiB.
- Imagem de 16 MiB é aceita, 16 MiB + 1 byte é recusada pela API, envelope acima
  de 24 MiB recebe 413. A API recusa o 21º anexo da mesma mensagem.
- A UI limita a seleção de 21 arquivos a 20 e exibe erro de tamanho antes de enviar.
- Estados de atenção vêm do servidor. Abrir sessão/detalhe reconhece somente a
  completion_seq exibida; o CLI vê o reconhecimento, e reconhecer uma conclusão
  antiga não apaga uma nova.
- Idioma: padrao ingles, clique em PT-BR troca em tempo real (rotulos `Precisa de
  você`, `Fila`, `Enviar`, `lang` do html), volta para EN, escolha persiste apos
  reload (so o codigo em `mercury-lang`), escolha salva vence `?lang=`, `?lang=fr`
  e ignorado, foco por Tab visivel, alvos >=44 px, overflow 0 em 1440/390 nos dois
  idiomas. Use caminhos reais (sem symlink) em `MERCURY_SMOKE_TMP`, ex. `/private/tmp`
  no macOS.
- Overflow horizontal zero e botões visíveis >=44 px em list/chat/detail nas
  larguras 1440/390. Exceções de runtime e respostas HTTP iniciais são coletadas.
- Clipboard real, Enter sem envio, botão/Ctrl+Enter explícitos recusados pelo
  agente bloqueado, rascunho preservado, desconexão/retry. Falhas induzidas de
  401/offline ficam separadas da coleta inicial sem erros.

## Limites explícitos

- Staging aceita imagens PNG/JPEG/GIF/WebP/BMP, não documentos arbitrários.
- Anexos usam exatamente attachment.paste_text e a configuração do servidor.
  Caminhos arbitrários colados usam o formato padrão testado e controles locais;
  não há API para consultar sua configuração de formatação.
- Voz está indisponível na IDE. Nenhum microfone/provedor/transcrição é simulado.
  O botão explica a disponibilidade na TUI; copiar rascunho não captura áudio.
- **Enfileirar** é uma ação explícita separada de Enviar: somente texto digitado,
  sem anexos/caminhos adicionados. A aba **Fila** lista destino pane/terminal,
  estados, pausa/retoma e cancelamento apenas de queued. Os cinco métodos queue
  necessários passam pela mesma autenticação/CSRF e limite HTTP ordinário.
- Falha de acao de fila reabilita os controles no fim da acao (sem esperar o polling); texto hostil (`<img onerror>`, `<script>`, `<svg onload>`) em item da fila, nome da sessao e saida do agente permanece texto inerte: nenhum elemento injetado, `window.__xss` indefinido, sem erro de console e sem `innerHTML` no app.js.
- Falha preserva o rascunho e pede conferência antes de nova tentativa manual.
  Fila e rascunhos ficam somente em memória; localStorage mantém apenas tema e idioma (`mercury-lang`, só o código).
- Não há UI de lançamento: perfis continuam no servidor/CLI, sem seletor fictício.
  Perfis não concedem permissões nem modificam agentes em execução. Aprovações
  continuam no terminal, sem teclas cruas.
- O smoke é local com estados sintéticos: não prova execução com Claude/Codex,
  identidade de conversa, microfone real, publicação ou configuração pessoal.
