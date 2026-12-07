# Evidências de validação — 2026-12-07

Ambiente local: macOS arm64, Rust 1.96.1 fixado pelo repositório, Zig 0.16.0.
Cargo executado com lockfile e cache offline; homes de provedores temporários.
Testes de IPC/PTY executados fora da restrição de socket do sandbox, removendo
MERCURY_STARTUP_CWD, MERCURY_WORKSPACE_ID, MERCURY_TAB_ID, MERCURY_PANE_ID,
MERCURY_ENV, MERCURY_SOCKET_PATH e MERCURY_BIN_PATH herdados.

## Resultados locais

| Verificação | Resultado |
|---|---|
| Binário principal, serial, revisão final | 3732 PASS, 14 ignorados, zero falhas |
| Todos os 17 alvos de integração do Mercury | 157 PASS, zero falhas |
| Bibliotecas do workspace e doctests, excluindo binário Mercury | 311 PASS, 2 ignorados |
| Preparação/reparo/opt-outs, revisão final | 5 PASS |
| Diagnóstico TOML sem conteúdo privado, ajuste final | 5 PASS; Clippy/build/fmt PASS |
| Memória/Knowledge após correção dos CLIs sintéticos, paralelos | 135 PASS |
| Repetições paralelas de reviewer/pipeline/review após correção completa | 3 × 14 PASS |
| Histórico após barreira de boot e Python portátil | 11 PASS; Clippy/fmt PASS |
| Manutenção Python e arquitetura | 80 PASS |
| `cargo clippy -p mercury --all-targets --locked --offline -- -D warnings` | PASS |
| `cargo build --workspace --locked --offline` | PASS |
| `cargo fmt --all -- --check` e `git diff --check` | PASS |
| Busca local de padrões de credenciais/caminhos pessoais no texto novo | Zero achados |

Comandos de testes: `cargo test -p mercury --bin mercury`,
`cargo test -p mercury --test '*'` e `cargo test --workspace --exclude mercury`,
todos com `--locked --offline -- --test-threads=1`. Preparação final filtrada por
`session_restore`. Manutenção: `python3 -m unittest` dos módulos
scripts.test_agent_detection_manifest_check, scripts.test_hermes_integration_asset,
scripts.test_package_windows_conpty, scripts.test_vendor_libghostty_vt,
scripts.test_vendor_portable_pty, scripts.test_windows_cross,
scripts.test_windows_input e scripts.test_ui_hot_path_architecture.

## Contrato ponta a ponta

`automatic_hooks_capture_id_and_cold_restart_resumes_without_history_selection`
inicia servidor real com CLI sintético em instalação temporária. Confirma
preparação automática, executa o hook instalado, observa o ID exato no snapshot,
encerra o processo, inicia outro servidor sobre o mesmo estado e confirma
`codex resume fixture-codex` no pane original sem abrir o Histórico.

Testes de estado/UI cobrem aviso por falta de ID, opt-outs, shell utilizável,
limpeza após vínculo e snapshot compatível. Preparação cobre idempotência,
registro/flag ausentes, hooks/statusline próprios, configuração inválida e
desinstalação/instalação explícitas. Integrações incluem Histórico, detach,
reattach e handoff.

## Ocorrências preservadas na avaliação

- O primeiro ensaio do reinício bloqueou no harness macOS mantendo o master PTY
  aberto durante wait; fechamento e prontidão do socket foram corrigidos. A
  execução ampla interrompida nessa versão não foi contabilizada como PASS.
- Histórico apresentou corrida: texto digitado era confundido com resultado de
  busca pronto. A espera agora exige a linha do resultado; integração completa
  posterior passou com 11/11 nesse alvo.
- Uma rodada principal concorrente com integrações registrou 3731 PASS e uma
  falha em `reload_aborts_an_in_flight_command_task_and_its_descendants`, teste
  preexistente com janela de 300 ms. Repetição isolada passou (1/1); não houve
  alteração no subsistema. Rodada principal serial final registrada acima.
- No primeiro push (`5f440ed`), o job Linux de memória do run 47879301355 falhou
  em duas verificações de resposta do revisor. Os CLIs sintéticos não consumiam
  stdin, permitindo encerramento antes da escrita do prompt. O harness passa a
  drenar stdin e preserva as mesmas asserções. O alvo `reviewer` passou 5/5
  localmente em execução paralela após a correção; a suíte completa Learn/Knowledge
  passou 135/135, com Clippy do crate e formatação PASS. Esse run inicial não é PASS.
- O run 47882352597 voltou a expor `Reviewer(Io(BrokenPipe))` no teste
  `completed_fixture_session_applies_and_undoes_exact_original_bytes`. A varredura
  dos fixtures Learn encontrou o mesmo padrão em pipeline.rs e review.rs; ambos
  também passam a consumir stdin antes de responder. A correção é de protocolo
  dos simuladores, preserva as asserções e não ignora erros do revisor real.
- O job macOS do run 47880342786 passou preparação/avisos e falhou ao consultar
  o hook antes do primeiro request da aplicação no smoke. O listener já pode
  aceitar conexão durante a preparação: o teste agora usa a resposta de
  workspace.create como barreira de boot. O fixture também expõe o Python do
  PATH do host no bin temporário, sem depender de /usr/bin/python3. Esse job
  inicial não é PASS; a correção não muda o bootstrap de produção.
- A primeira tentativa macOS de memória no run 47884091916 não executou passos:
  o GitHub encerrou a alocação após 15m2s com "The job was not acquired by Runner
  of type hosted even after multiple attempts" e aviso de capacidade ARM64.
  Repetição solicitada somente para esse job, sem alterar código nem ignorar testes.

## Gates e limites

Gate local: PASS. Revisão consolidada em review.md: nenhum bloqueador identificado.
SonarQube/Veracode/Wiz/cobertura quantitativa dispensados e não executados,
conforme CLAUDE.md/constituição, decisão de 2026-10-29. Não equivalem a PASS.

CI adicionado: `.github/workflows/session-restore.yml`, contratos em Linux/macOS
incluindo o reinício real com CLI sintético.

Evidência remota observada e conferida pela API do GitHub:

| Workflow | Linux | macOS |
|---|---|---|
| [Retomada, ce2ffb0](https://github.com/felipetomelin/mercury/actions/runs/47884091653) | PASS, 6m52s | PASS, 8m9s |
| [Memória/Knowledge, b1dfce4](https://github.com/felipetomelin/mercury/actions/runs/47883051785) | PASS, 52s | PASS, 1m8s |
| [Repetição Memória/Knowledge, ce2ffb0](https://github.com/felipetomelin/mercury/actions/runs/47884091916) | PASS, 54s | Sem runner na primeira tentativa; repetição solicitada, ainda na fila |

Retomada verifica preparação, opt-outs, avisos e hook → snapshot → encerramento
do processo → mesmo ID em servidor novo. Memória/Knowledge já passou em ambas
as plataformas no commit b1dfce4 após corrigir todos os fixtures. Conferido com
`git diff b1dfce4 ce2ffb0`: somente o harness do Histórico e a documentação mudam;
crates Learn/Knowledge, workflow de memória, Cargo.toml e Cargo.lock são idênticos.
O resultado de infraestrutura da repetição não é declarado PASS. O commit final
de evidências altera somente Markdown; os hashes acima identificam o código testado.
Rodadas intermediárias duplicadas de retomada foram canceladas após substituição
pelo commit final; isso não altera os resultados dos jobs já concluídos.

O ajuste posterior do diagnóstico TOML substitui o erro detalhado do parser por
mensagem fixa, preservando o arquivo e evitando conteúdo privado no log/UI.
As 5 verificações de preparação passaram novamente com marcador privado sintético;
Clippy global, build do workspace e formatação passaram após esse ajuste.

Não houve chamada de modelo, autenticação real nem reprodução na máquina da
outra pessoa. Windows nativo não foi qualificado nesta entrega. A retomada exige
CLI compatível, transcript e autenticação existentes; overrides podem bloquear
hooks. IDs nunca salvos exigem uma seleção pelo Histórico. Publicar no GitHub
não atualiza binários nem reinicia servidores já instalados.
