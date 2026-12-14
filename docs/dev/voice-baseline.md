# Linha de base antes do ditado de prompt

Checkout `92aa3f6`, macOS arm64, Rust `1.96.1` e Zig `0.16.0`. Somente documentação e `.gitignore` tinham sido alterados no checkout principal; o código de voz estava em worktrees separados.

`env -u HERMES_HOME cargo test --workspace --locked --quiet -- --test-threads=1` saiu com código 0: **4.200 passaram, 0 falharam e 16 foram ignorados**. O binário principal respondeu por 3.732 aprovados e 14 ignorados. Também passaram `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` e `git diff --check`. Isso não atesta ditado, microfone, instalador com modelo, agentes autenticados ou outras plataformas.

A primeira execução herdou `HERMES_HOME`. O fixture de integração troca `HOME`, mas a resolução do diretório do Hermes prioriza `HERMES_HOME`. O teste escreveu o plugin `mercury-agent-state` no perfil ativo, falhou ao conferir a configuração do fixture e propagou falhas pelo mutex compartilhado. O plugin foi removido pelo CLI do Hermes; a remoção alterou apenas sua entrada na lista de plugins habilitados. O teste isolado e a repetição completa passaram sem a variável. Nas próximas rodadas, limpe `HERMES_HOME` do ambiente do processo de teste.

## Primeira regressão da fundação de voz

Em `feat/voice-foundation`, sobre `92aa3f6`, a suíte completa offline em macOS saiu com código 0 após juntar a captura nativa ao build e o editor de rascunho restrito a testes. O binário principal passou **3.752 testes**, contra 3.732 na linha de base, com 14 ignorados nas duas execuções. Clippy sem avisos, formatação e cinco cenários nativos com PCM sintético passaram. Não foi um teste com microfone, modelo ou envio ao agente.
