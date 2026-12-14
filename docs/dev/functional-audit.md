# Auditoria funcional (binario compilado, ambiente isolado)

Data: 2026-12-11. Branch `test/functional-audit`, base `integration/next` 9fc337a.
Binario: `target/debug/mercury` 0.9.3 (protocolo 23), build debug offline.

## Ambiente e salvaguardas

- `HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME`, `CLAUDE_CONFIG_DIR` e `CODEX_HOME` apontaram para `/private/tmp/ma/home`. `HERMES_HOME` desligado. `MERCURY_SOCKET_PATH` curto em `/private/tmp/ma/s.sock`. Sessao propria `--session audit` (o socket real ficou em `/private/tmp/ma/home/.config/mercury-dev/sessions/audit/`).
- Nenhum Claude ou Codex real foi chamado, nenhum provedor, nenhum `mercury update`, Learn desligado, Knowledge com `allow_external = false`.
- O "agente" usado foi `sleep` copiado para `bin/fakeagent` e um script Python que fala o socket JSON do proprio Mercury (`pane.report_agent`).
- Unico artefato fora do diretorio temporario: os arquivos de staging de `attachment.stage`, que o servidor grava em `$TMPDIR` do usuario (`/var/folders/.../mercury-clipboard-images-501/`). Removidos ao final da auditoria.
- Sem tmux no host: cenarios de TTY usaram `pty.fork` do Python (scripts em `/private/tmp/ma/pty*.py`).

## Matriz

Legenda: OK, PARCIAL, FALHA, NAO EXECUTADO.

| Feature | Resultado | Evidencia (comando e trecho) |
| --- | --- | --- |
| config check | OK | `mercury config check` -> `config: ok`, rc 0. Com `[theme] name="catppucin"` e `[bogus]`: `config: issues found` e lista de temas validos, rc 1. |
| server start/status/stop | OK | `mercury --session audit server` -> `mercury server running`; `status` -> `server: status: running`, `endpoint_compatible: yes`; `server stop` rc 0 e processo encerrado. Sem `--session`, `mercury status` consulta o socket de `MERCURY_SOCKET_PATH` e reporta `not running` (ver OBS-4). |
| live handoff | OK | `server.live_handoff` -> `ok`; novo PID com `server --handoff-import ...`; o shell do pane continuou o mesmo PID (13149) e o `pane.read` manteve `MARK_42`. 4 workspaces preservados. |
| restart com restauracao | OK | `server stop` e novo `server`: `session.snapshot` voltou os 4 workspaces (layout restaurado, processos nao, como documentado). |
| api ping | OK | `{"type":"pong","version":"0.9.3","protocol":23,"capabilities":{"live_handoff":true,...}}` |
| api session.snapshot | OK | `mercury api snapshot` e RPC direto: workspaces, tabs, panes, layouts, agents. |
| api usage.snapshot | OK | `{"type":"usage_snapshot",...,"providers":[claude "consultando", codex "indisponivel: CLI ausente"]}`; sem rede e sem credenciais, como esperado em ambiente isolado. |
| cron add/list/doctor | OK | `cron add --name audit-true --schedule "every 1h" --script /usr/bin/true --workdir ...` -> job criado; `0 3 * * *` aceito; `cron doctor` -> `findings: []`. Agenda invalida -> `invalid_cron_job` rc 1. |
| cron run/runs/log | OK | `cron run` -> `run_id`; `cron runs` -> `status: success`; `cron log RUN_ID` -> `text: "hello\n"` (script `/bin/echo --arg hello`). Log gravado com modo 0600. |
| cron pause/resume/rm | OK | pause `enabled:false`, resume `enabled:true`, `rm` -> `ok`; segundo `rm` -> `cron_remove_failed: job not found` rc 1. |
| cron log --help | FALHA (corrigido, ver BUG-1) | Antes: `cron log --help` executava o comando com `--help` como id (`invalid_run_id`) e `log` nao aparecia em `cron --help`. |
| route preview | OK | Com `[route] enabled` e regra `refactor -> codex`: `codex (headroom unknown)`; `--json` -> `matched_rule:0, provider:codex, headroom:unknown`; sem match -> `claude (headroom unknown)`. Prompt vazio -> rc 2 com mensagem. |
| history search | OK | Fixtures Claude e Codex no home temporario: `history search --query zebrafish` achou 3 hits (2 Claude, 1 Codex), `--provider codex` filtrou, termo inexistente e `--from 2030-01-01` -> `Nenhuma conversa encontrada`. |
| knowledge index/search/related | OK | Vault temporario com `[[wikilinks]]`: `index --json` -> job; `status` -> `notes:2, chunks:3, relations:2`; `search --query "fila parada"` -> 2 hits com fonte e trecho; `related --id "Meu Servico.md"` -> relacoes `references` explicitas. |
| knowledge exclusoes | OK | `exclusions=["Pessoal"]`: `search --query zzzprivado` -> `hits: []`. |
| knowledge avaliacao local sem LLM | PARCIAL | O `example evaluate` consome modelos, nao foi executado. Substituto sem LLM: corpus versionado (`tests/fixtures/evaluation`, 25 casos) indexado pelo binario e as 20 perguntas respondiveis buscadas por `knowledge search`: fonte esperada no top 5 em 20/20. As 5 sem resposta nao tem verificacao automatica sem modelo. |
| knowledge ask/capture sem modelo | OK (recusa correta) | `knowledge ask` -> `knowledge_job_failed: configure allowed Codex/Claude providers`; `capture` -> `capture provider must be claude or codex`. Nenhuma chamada externa. |
| learn status/list/show/diff/undo | OK | `learn status` -> `learn: enabled=false ... ledger: present`, `changes: applied=0 ...`; `learn list` vazio (`Nenhuma alteracao Learn encontrada`), `--json` -> `changes: []`; `learn show nonexist` -> `invalid_learn_id`. Cobertura de `show`, `diff` e `undo` agora automatizada com ledger sintetico (ver coberturas abaixo). |
| integration install/status/uninstall claude | OK | `status` -> `claude: current (v11)`; hooks `Stop`, `SessionStart`, `SessionEnd` adicionados sem remover os hooks `Stop`/`PreToolUse` do usuario; `statusLine` do usuario encadeada (`--chain-file`). Reinstalar e idempotente (1 entrada Mercury). `uninstall` restaura: `settings.json` semanticamente identico ao original (so a ordem das chaves muda). |
| integration install/status/uninstall codex | OK | `status` -> `codex: current (v9)`; `hooks.json` do usuario preservado, hooks Mercury removidos no `uninstall` (semanticamente identico). `config.toml` fica com `[features] hooks = true` adicionado e `uninstall` imprime `left codex config unchanged` (ver Observacoes). |
| mercury attention (texto e --json) | OK (automatizado) | Agente falso via `pane.report_agent` com fonte `fake-agent` e processo `fakeagent` no pane: texto `precisa de voce\tw5:p1\tfake-agent`; `--json` -> `[{"attention":"needs_you",...}]`; working -> `trabalhando sozinho`; idle -> `terminou e ainda nao foi visto`. Limitacao do agente falso: com fontes `mercury:claude` o relato e ignorado (fonte reservada) e sem processo vivo o estado expira em segundos. Agora automatizado com fonte `test` e agente `pi` (teste `attention_cli_reports_fake_agent_states_in_text_and_json`). |
| mercury ide: GET / | OK | Com `Authorization: Bearer TOKEN` -> 200 (HTML). Sem token a rota `/` tambem e 200 (so a UI estatica; ver Observacoes). |
| ide: token ausente/errado | OK | `/api/attention` sem token -> 401; token errado -> 401. |
| ide: Origin/Host | OK | `Origin: http://evil.com` -> 403 `forbidden origin`; `Host: evil.com` -> 403 `forbidden host`; origem `http://127.0.0.1:PORTA` -> 200. |
| ide: POST /api/rpc | OK | `session.snapshot` e `usage.snapshot` -> 200 com payload; `server.stop`, `agent.send_keys`, `attachment.stage` -> 403 `method not allowed`; corpo sem `id` -> 400 `invalid request`. |
| ide: /api/attention | OK | Mesmo conjunto de agentes que o CLI (`needs_you` para `w2:p1`). |
| ide: SSE /api/events | OK | `subscription_started` e, apos `workspace.create`, eventos `workspace_created`, `tab_created`, `pane_created`, `layout_updated`. |
| ide: Ctrl-C | OK | SIGINT -> processo encerrado, porta fechada (`curl` rc 7). |
| attachment.stage PNG valido | OK | PNG 1x1 (69 bytes): `attachment_staged`, `paste_text: "@/var/folders/.../api-msg1-...-0.a.png"`, arquivo modo 0600 em diretorio 0700. |
| attachment.stage limite 16 MiB | OK | Exatos 16 MiB (16777216 bytes) aceitos; 16 MiB + 1 -> `attachment_too_large: attachment is 16777217 bytes; the limit is 16 MiB per image`. |
| limite de linha 24 MiB | OK | Linha de 22 MiB -> `attachment_too_large`. Outros metodos acima de 1 MiB (`ping`, `session.snapshot`, `workspace.create` com 2 MiB) -> `invalid_request: api request line is too large`. Linha acima de 24 MiB: agora responde `request_too_large` antes de fechar (ver OBS-3, corrigido). |
| attachment.stage 21 arquivos | OK | 20 aceitos com `staged_in_message` 1..20; 21o e 22o -> `too_many_attachments`. |
| plugins | OK | `plugin link` do fixture, `list`, `action list`, `disable` (acao -> `plugin_disabled`), `enable`, `action invoke`, `log`, `unlink`. A acao do fixture falha porque chama `mercury` fora do PATH isolado (log `No such file or directory`), comportamento coerente. |
| themes | OK | `mercury`, `mercury-light`, `mercury_light` validos no `config check`; tema desconhecido avisa e lista validos; chave custom desconhecida avisa. Cliente PTY com `mercury-light` emite `48;2;244;249;247` e `38;2;26;58;65` (paleta clara); com `mercury` esses codigos nao aparecem. |
| detach/reattach (PTY) | OK | Cliente em PTY: com `onboarding = false`, `Ctrl-B q` -> log `client detached`, cliente sai com status 0, servidor e workspaces continuam, processo em background do pane (`sleep`, PID 13921) continuou vivo apos dois ciclos de attach/detach. |
| SSH | NAO EXECUTADO | sshd local desligado (`nc -z 127.0.0.1 22` falhou) e nao foi habilitado, conforme instrucao. |

## Bugs reais

### BUG-1 (corrigido, diff no worktree): `mercury cron log` fora da spec da CLI

- Sintoma: `mercury cron --help` nao lista `log`; `mercury cron log --help` nao imprime ajuda e executa o comando com `--help` como id.
- Reproducao: `mercury --session audit cron log --help` -> `{"error":{"code":"invalid_run_id","message":"invalid run id"},"id":"cli:cron:log"}` rc 1. Esperado: ajuda do comando, como em `cron rm --help` e `cron runs --help`.
- Causa raiz: `cron_command()` em `src/cli/spec.rs` nao declarava o subcomando `log`, embora `src/cli/cron.rs` o implemente. A spec alimenta o `--help` e a geracao de completion, entao `log` tambem ficava sem completion.
- Correcao: subcomando `log` com argumento `RUN_ID` em `cron_command()` (`src/cli/spec.rs`).
- Teste: `cli::spec::tests::cron_log_is_listed_in_the_spec_like_every_other_cron_command`. RED antes da correcao (a lista de comandos parava em `doctor` sem `log`), GREEN depois. Os 19 testes de `cli::spec` passam; `cargo fmt --check` e `cargo clippy --bin mercury --all-targets -D warnings` limpos. Verificacao no binario: `cron --help` lista `log     Show the output of a run` e `cron log --help` imprime `Usage: mercury cron log <RUN_ID>`.

## Observacoes (nao corrigidas)

- OBS-1 (decisao de produto): `uninstall codex` imprime `left codex config unchanged` e deixa `[features] hooks = true` no `config.toml`, inclusive quando o `install` foi quem o adicionou. Parece intencional (a flag pode ser usada por outros hooks); registrar como decisao.
  Opcoes (nenhuma aplicada; decisao de produto pendente):
  1. Manter como esta: a flag e compartilhada e o Mercury nao a possui. Custo: o `config.toml` nao volta ao estado pre-install.
  2. Registrar no install se o Mercury adicionou `[features] hooks = true` (marcador no estado do Mercury) e remove-lo no uninstall somente se ele o adicionou e nenhum outro hook usa a flag. Custo: estado extra e deteccao de outros hooks.
  3. Remover sempre no uninstall. Custo: pode desligar hooks de terceiros. Nao recomendada.
  Recomendacao: opcao 1 por ora, com `uninstall` dizendo claramente que a flag permanece e como remove-la; opcao 2 so se houver pedido de reversao completa.
- OBS-2 (decisao de produto): `GET /` da IDE retorna 200 sem token (so serve HTML/JS/CSS estaticos; todas as rotas `/api/*` exigem token). Coerente com o fragmento `#token=`, mas a pagina estatica fica acessivel a qualquer processo local que adivinhe a porta.
- OBS-3 (corrigido): uma linha acima de 24 MiB fazia o servidor fechar sem corpo de erro. Agora o servidor responde `{"error":{"code":"request_too_large","message":"api request line is too large"}}` (id vazio) e descarta o resto da linha em streaming, sem buffer, ate 64 MiB adicionais e 5 s de silencio; depois fecha. Os limites (1 MiB geral, 24 MiB so para `attachment.stage`) nao mudaram, e linhas entre 1 e 24 MiB de outros metodos continuam recebendo `invalid_request`. Clientes antigos que tratavam o fechamento como erro continuam vendo o fechamento, apenas depois de um corpo que podem ignorar. O codigo e uma string, sem mudanca de schema gerado. Teste: `oversized_request_line_gets_a_structured_error_and_the_server_survives` (socket real).
- OBS-4: `MERCURY_SOCKET_PATH` e ignorado quando `--session` e explicito (`active_api_socket_path`), por desenho. Em `mercury status` sem `--session`, o socket do ambiente e o consultado.
- OBS-5: no host de auditoria a primeira abertura do cliente TTY mostra onboarding e so aceita `Ctrl-B q` depois de `onboarding = false` na config. Comportamento esperado de primeira execucao, nao e defeito.
- OBS-6: o diretorio de staging de anexos fica em `$TMPDIR` do usuario real e nao no `HOME` isolado; por isso a limpeza manual ao fim.

## Nao executado

- SSH (`--remote`, `machine`): sshd local desligado.
- Knowledge/Learn com modelo externo (`ask`, `capture`, `example evaluate`, `native_smoke`) e Learn com itens reais no ledger: proibido chamar provedores.
- `mercury update` e `server update-agent-manifests`: proibidos (rede/instalacao).
- Agente Claude/Codex real e roteamento real (`route submit`): exigem CLIs autenticados.
- Verificacao visual (screenshots) da TUI e da IDE no navegador: sem vision na rota; apenas bytes ANSI e HTTP.
- Linux/Windows: apenas macOS.

## Arquivos

- `src/cli/spec.rs` (correcao BUG-1 e teste).
- `docs/dev/functional-audit.md` (este relatorio).

## Cobertura adicionada (fixtures sinteticas, diretorios temporarios, nunca o home real)
- `tests/server_headless.rs::learn_cli_show_diff_text_undo_and_unknown_id_over_a_synthetic_ledger`: ledger criado pela API (`Changes::apply`) em diretorio temporario; CLI `learn show`/`diff` em texto sem vazar conteudo, `show` de id inexistente (`invalid_learn_id`), `undo` restaura os bytes e o segundo `undo` falha com `learn_invalid_state`.
- `tests/server_headless.rs::attention_cli_reports_fake_agent_states_in_text_and_json`: agente falso (`pane.report_agent`, fonte `test`) em working, blocked, idle; texto e `--json`; `--mark-seen` limpa o pendente.
- Nenhuma mudanca de produto foi necessaria.
