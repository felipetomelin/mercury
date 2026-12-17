# ADR 0007 — Confirmação humana de operações sensíveis (E-01)

- Data: 2026-12-17.
- Decisão de produto: **aprovada pelo usuário** — exigir confirmação humana,
  não aprovável pela API, para operações sensíveis.
- Estado técnico: **desenho proposto; implementação bloqueada pela ausência de
  canal humano confiável**. Este ADR não corrige E-01 nem ativa uma proteção.
- Base inspecionada: `9f5e0c4`, branch `fix/sec-human-approval`.
- Escopo desta entrega: arquitetura local, contrato, tarefas e aceite. Nenhum
  Mercury/agente real ou exploração foi executado.

## 1. Por que não adicionar apenas um modal

A TUI tem transporte próprio, mas transporte diferente não prova origem humana:

| Evidência local | Consequência |
| --- | --- |
| `src/server/client_transport.rs:670-848` negocia versão/codecs/geometria no handshake; não autentica presença humana | `ClientShell` não é uma identidade humana |
| `src/protocol/wire.rs:482-615` serializa entrada e `ClientShellEndpointRequest` | uma nova variante `Approve` no mesmo protocolo seria uma aprovação programável |
| `src/client/endpoint_commands.rs:106-120` serializa o `Request` da shell | o tipo do pedido não distingue CLI, agente e usuário |
| `src/server/headless/endpoint_requests.rs:13-36,122-131` verifica modo/boot e encaminha ao processamento de API | modo, foco e boot são precondições de navegação, não consentimento |
| `src/server/client_commands.rs:19-28` anuncia os métodos Cron à shell | negar esses métodos só no socket JSON deixa outro ingresso; negar em todos sem alternativa quebra o assistente Cron |
| `src/app/api/cron.rs:173-315` modifica/reserva antes de qualquer confirmação humana | o ponto de autorização deve preceder persistência e reserva |
| `src/app/api/plugins/mod.rs:68-87,177-214` registra/executa conteúdo do manifesto | proteger apenas instalação não protege reativação ou manifesto substituído |
| `src/cli/plugin.rs:209-231,944-1000` aceita `--yes`, executa build antes do registro e persiste offline se não há servidor | um guard de `plugin.link` chega tarde demais e deixa fallback fora do servidor |
| `crates/mercury-cron/src/scheduler.rs:85-138,167-192` relê o arquivo sob lock | um check anterior no `App` pode usar definição antiga |
| `src/app/api/plugins/mod.rs:28-45` recarrega manifestos do disco | aprovar somente o caminho não congela o comando executado |

`human:true`, cabeçalho HTTP, Origin, token IDE, PID/UID do mesmo usuário,
`isatty`, `MERCURY_PANE_ID`, prefixo do request ID, conexão de shell e tecla
recebida em PTY **não conferem autoridade de aprovação**. Uma tecla de um pane
não deve alcançar um aprovador, mesmo se outro guard de entrada for removido.
Não adicionar segredo em ambiente de pane, arquivo de config, URL, clipboard
ou resposta RPC. Não usar o `confirm()` atual da CLI como prova humana.

## 2. Fronteira de confiança e pré-requisito bloqueante

A defesa pretendida impede que um agente induza **o Mercury** a executar uma
operação privilegiada por suas interfaces. Não é sandbox para qualquer processo
do mesmo UID que já possa executar comandos, alterar o binário do servidor,
inspecionar sua memória ou modificar os arquivos que o usuário executa.
Permissões `0600`/`0700` não isolam processos do mesmo UID. Não prometer proteção
contra esse adversário sem isolamento adicional do SO.

O aprovador deve ser **possuído pelo servidor**, fora de panes, da shell remota e
do DOM IDE. Propõe-se um broker nativo que mostre a operação exata em janela
própria e obtenha uma prova nova de presença do dono por mecanismo do SO. Um
botão comum, `osascript`/`zenity`, senha lida do stdin ou prompt na PTY não são
substitutos. A escolha e validação nativa do mecanismo por plataforma são um
**spike bloqueante**, não uma capacidade existente nem uma garantia deste ADR.
Se o backend não demonstrar resistência a entrada dos canais Mercury, não há
aprovação disponível. Não degradar silenciosamente para um modal TUI.

Contrato mínimo do backend:

1. O servidor cria um canal anônimo privado e inicia o broker de caminho fixo
   confiável; não aceita registro de aprovador por API ou por um novo listener.
   Descritores só do broker são fechados em todos os filhos (PTY, cron, plugin,
   build). O caminho do broker não vem do pedido, PATH ou config de pane.
2. O servidor entrega ao broker um snapshot e nonce próprios; o broker rende a
   revisão em superfície separada e só retorna confirmação após ação explícita
   nessa revisão **e** prova de presença nova. Nunca reutilizar autenticação de
   outra operação. O callback fica preso ao snapshot que originou a revisão.
3. O resultado entra em evento interno privado do servidor, não em `Method`,
   `ClientMessage`, `EndpointControl`, RPC IDE ou eventos de tecla/paste. Nenhum
   serializador público consegue fabricar um `HumanDecision`.
4. O backend não permite selecionar outro payload após autenticar. Mudança de
   foco/seleção/revisão cancela; bloqueio de sessão/cancelamento/erro não aprova.
5. Sem sessão gráfica/backend disponível, retornar `human_approval_unavailable`;
   sem fallback offline, `--yes`, aprovação global ou persistência de candidato
   ativo. SSH/headless continuam podendo consultar e propor, nunca aprovar.

A TUI continua como editor/status: envia candidato, mostra “aguardando revisão
local” e mantém o rascunho em recusa/erro. O humano revê e confirma no broker.
Isso não exige confiar no transporte da TUI ou em sua declaração de origem.
IDE e CLI seguem o mesmo contrato de proposta. Não abrir diálogo automaticamente
por cada pedido de agente: o humano abre a caixa de revisão local do broker;
propostas só aguardam nessa caixa, com origem marcada como **não verificada**.

## 3. Matriz proposta de operações

A política inspeciona a operação efetiva após resolver defaults e estado atual,
não só o nome do método. “Permitido” abaixo significa sem **nova** aprovação E-01;
validação, limites e políticas existentes continuam valendo. Isto não declara
prompts de LLM inofensivos nem amplia suas permissões.

| Operação efetiva | Regra proposta |
| --- | --- |
| Cron list/get/preview/runs/log/doctor | manter comportamento; sem confirmação |
| Cron pause (`paused=true`) ou remove | permitir contenção; revogar pendências/grants do alvo afetado |
| Cron add/edit Pane ou Headless sem `prompt_files` e com entrega apenas Local, sem passar por Script | manter escrita e assistente atuais; não bloquear `cron.*` genericamente |
| Cron resume/run desses jobs não sensíveis | manter comportamento existente, sem converter a classificação E-01 em negação de toda automação |
| Cron edit apenas `name`, sem alterar qualquer outro campo efetivo de job sensível já aprovado | permitir; nome não pode alterar a revisão em andamento; invalidar apresentação pendente antiga |
| Cron add Script, inclusive `enabled=false`; transição para Script; alteração de argv/workdir/schedule/fuso/timeout/catch_up/repeat/delivery/enabled de job sensível | propor e exigir consentimento antes de gravar/ativar; não persistir um Script não aprovado como job |
| Cron Headless com `prompt_files`, ou qualquer target com entrega Teams/Pane | revisão de leitura de arquivos/saída ao destino; não esconder esse vetor de E-01 sob target “não script” |
| Cron resume sensível | revisão nova após pause/revogação; não aprovar apenas pelo ID |
| Cron run manual sensível | consentimento de execução única, mesmo com grant de agenda; API não cria runs extras a partir de aprovação de agenda |
| Tick/catch-up sensível | somente com grant em memória para definição exata e escopo de agenda/repeat aprovado; nunca abrir prompt no tick |
| Plugin install/link/replace/update, inclusive disabled e caminho gerenciado | revisão antes de build, diretórios de usuário, registro ou ativação; `--yes` não é consentimento |
| Plugin enable ou manifesto/conteúdo aprovado alterado | revisão nova; não confiar no `enabled` vindo do registro |
| Plugin action/startup/event/link-handler | permitir somente comandos/artefatos do grant vigente, nos gatilhos expressamente aprovados; alteração invalida o grant |
| Plugin list/action.list/logs | consulta não concede execução nem atualiza grant ao recarregar manifesto |
| Plugin disable/unlink | permitir contenção; revogar grants e pendências; não matar subprocessos já lançados implicitamente |
| Learn/undo/reload de arquivo/handoff | não podem produzir aprovação; mudanças sensíveis invalidam grant; mutações benignas continuam funcionando |

A primeira versão propõe grants **somente por boot**, sem segredo persistido no
HOME. Jobs/plugins legados continuam visíveis, mas os sensíveis ficam com estado
`needs_human_approval` até revisão local, sem execução de startup/catch-up.
Reinício/handoff perde grants/pendências, não executa legado tacitamente e explica
a necessidade de revisão. Persistência de consentimento exige projeto separado
com integridade e âncora de confiança protegida; não aceitar `approved=true` no
`jobs.toml`/registro. Esta mudança de compatibilidade precisa de aceite explícito
antes de ativação; não está aplicada por este commit documental.

## 4. Snapshot exato e prevenção de TOCTOU

Criar um `PreparedSensitiveOperation` interno, não desserializável da API:

- `approval_id`/nonce gerados no servidor, `server_boot_id`, versão da policy,
  operação/escopo (instalar, autorizar agenda, executar uma vez), ID estável do
  recurso e revisão atual esperada;
- definição efetiva completa, com defaults/offset/agenda relativa resolvidos
  **uma vez** antes da revisão, sem UUID/data recalculados após consentimento;
- argv como vetor sem shell, diretório efetivo e ambiente/capabilities revisados;
  para Cron incluir prompt, arquivos autorizados, destinos e limites de execução;
- para plugin: fonte/ref resolvidos, commit, bytes do manifesto e árvore de
  artefatos preparada, comandos build/startup/actions/events/link-handlers e
  plataformas, caminhos de destino e precondição de substituição;
- prazo monotônico e digest de representação canônica versionada do snapshot
  inteiro. Não usar JSON bruto não canônico ou hash só do nome/caminho.

O broker mostra todos os efeitos, sem truncar silenciosamente comandos ou
caminhos. Escapar controles ANSI/C0/C1, bidi e separadores ambíguos em todos os
campos; distinguir texto de conteúdo de botões/instruções do Mercury. Não
registrar prompt, arquivo lido, tokens ou argv secretos em logs/telemetria.
O digest identifica a revisão, mas nunca substitui a apresentação completa.

A aprovação retorna apenas referência interna `(boot, nonce, digest)` pelo canal
privado; o servidor executa **o snapshot que já possui**, não um novo payload do
cliente. Sob `jobs_file_lock`/lock do registro, reler o estado corrente, comparar
a precondição e autorizar+consumir atomicamente antes de salvar/reservar. Mudar
alvo, revisão, manifesto, fonte, symlink ou defaults produz `approval_stale`;
exigir nova revisão, sem transplantar a decisão ao novo conteúdo. O check deve
ficar dentro da transação do scheduler, que hoje relê o disco por conta própria.

Para plugin install, preparar checkout sem rodar código não confiável; aprovar a
árvore e o plano antes de executar builds. O worker consome esse plano; não relê
comandos livremente do path original. Resultado do build pode criar artefatos,
mas não novos comandos/capabilities: mudança do manifesto/plano exige outra
revisão. Não recarregar/ativar arbitrariamente um diretório linkado mutável;
executar cópia preparada/pinada, com verificação antes de cada dispatch. Um link
“vivo” irrestrito é incompatível com aprovação ligada ao payload.

Comparar um hash e depois executar de um caminho mutável **não basta**. O spike
de artefatos deve provar uso da mesma cópia/handle preparado ao executar; quando
a plataforma não o suportar, falhar fechado ou delimitar explicitamente a
hipótese de integridade dos artefatos. Não alegar que um hash de manifesto fixa
scripts importados, interpretador, dependências, PATH ou conteúdo de arquivos de
prompt. Para referências dinâmicas, a UI deve autorizar explicitamente a
capability de ler/executar aquela referência, ou congelar seus bytes; não
apresentar essa autorização como aprovação de conteúdo imutável.

## 5. Estados, limites e interface pública proposta

Fluxo possuído pelo servidor, relógio monotônico injetável:

```text
validar/preparar -> pending (sem efeito sensível)
pending -> rejected | expired | cancelled | stale
pending -> authorizing (broker revisa aquele snapshot)
authorizing -> rejected | expired | cancelled | stale
 authorizing + decisão humana válida -> consuming (passo interno atômico)
consuming -> executed | failed (sem retry automático)
```

Não existe estado público “approved” reutilizável. Decisão duplicada, desconhecida,
antiga ou recebida no limite do TTL não executa. Remover snapshot/texto ao atingir
estado terminal, manter só status/digest/horário redigidos e limitados. Erro após
efeito potencial vira `failed`/resultado incerto, sem repetir build/spawn.
Grant de agenda/plugin nasce só após sucesso da instalação/ativação correspondente
ou revisão explícita de legado; não é token de autorização enviado ao chamador.

Valores iniciais **propostos**, não aprovados implicitamente: TTL de revisão
5 minutos, um diálogo ativo, até 32 propostas/servidor e 128 KiB/snapshot;
validar tamanho antes de copiar/alocar, limitar taxa global, deduplicar snapshots
idênticos sem renovar prazo e não permitir enchimento infinito por client IDs
inventados. Rejeitar excesso com `approval_queue_full`. Não guardar requests
RPC abertos nem bloquear a lane da shell durante minutos.

Contrato aditivo proposto: pedidos sensíveis existentes retornam erro estruturado
`human_approval_required` com `approval_id` de consulta, nunca sucesso de execução.
`approval.status` consulta status/resultado e `approval.cancel` só cancela proposta
pendente; **não existe `approval.approve`**, nem campo/flag de bypass. O ID público
não é segredo/capability e sua posse não aprova nada. Status não revela payloads
sensíveis. Reenvio do request original não consome consentimento; só o dispatcher
interno executa o snapshot. A shell libera a lane, acompanha status e atualiza a
lista apenas após execução confirmada, preservando suas proteções de respostas
fora de ordem. CLI não interativa sai com erro/pendência, não diz “installed”.

## 6. Implementação por fatias e critérios de aceite

1. **Bloqueante: backend de presença e canal privado.** Provar em fixture nativa
   que nenhum ingresso público produz decisão humana e que pane/build/plugin não
   herda o canal. Verificação humana real separada dos testes simulados. Não
   disponibilizar bindings/flags que aleguem aprovação enquanto só há backend
   falso. Plataforma sem prova permanece indisponível.
2. **Policy pura + state machine, TDD.** Arquivo sugerido `src/approval.rs` com
   classificação e snapshots; store em `App`; eventos de resultado privados em
   `server`. Testar RED/GREEN verticalmente: Script recusado sem consentimento,
   escrita Pane/Headless local preservada, alterações benignas/sensíveis distintas,
   TTL/recusa/replay/concorrência/restart, grants por escopo e limites.
3. **Cron transacional.** Reusar scheduler/lock/ledger, adicionando uma operação
   condicional que verifica precondição e grant com o arquivo já recarregado antes
   de gravar/reservar. Cobrir add/edit/resume/run/tick/catch-up, Learn/undo e legado;
   teste de troca da definição entre preparação e commit deve falhar sem reserva
   SQLite, escrita de job ou dispatch. Não adicionar allowlist só em `api/server`.
4. **Plugin e CLI.** Reusar parser, preview, normalização de fonte, worker de build
   e registro com lock; mover efeitos de instalação para o servidor/worker sob
   autorização, retirando build local anterior ao guard e fallback offline de
   link/install/enable. Revisões devem fixar manifesto/árvore antes da execução;
   testar mutação, troca de path, atualização, startup/eventos e `--yes`.
5. **Apresentação e compatibilidade.** Reusar forms/status da shell e lane de
   endpoint; não mudar variantes congeladas do protocolo para transportar
   aprovação. Regenerar schema/capacidades para consulta/cancelamento. Testar
   servidor velho/novo, ausência do broker, TTL e rascunho preservado. Não
   reinterpretar um erro `human_approval_required` como sucesso no wizard.
6. **Aceite integrado isolado.** Testes locais (sem agente/modelo real) dos ingressos
   JSON, lane ClientShell, IDE e CLI: campos/headers falsos, `--yes`, conexão de
   shell e entrada sintética de pane não executam nem aprovam. Injetar somente
   pelo backend de testes privado para testar o sucesso do snapshot exato; isso
   prova o reducer, **não presença humana**. Smoke nativo manual obrigatório:
   aprovar/rejeitar, trocar payload enquanto aberto, cancelar/bloquear sessão,
   expirar, reiniciar/handoff, disparar agenda revisada e revogar.

Gates de implementação: testes focados reais no crate/binário, contratos/schema,
integração da shell, build, Clippy, fmt, `git diff --check`, revisão local e smoke
nativo do backend por plataforma. Linux/Windows não se tornam suportados por um
teste macOS. Scanners externos/cobertura quantitativa permanecem dispensados,
nunca PASS fictício. E-01 só pode ser encerrado após todos os efeitos sensíveis
atravessarem a policy e o canal humano ter prova nativa; este ADR não os substitui.
