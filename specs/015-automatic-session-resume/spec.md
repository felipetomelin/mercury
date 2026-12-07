# Retomada de conversas por padrão

Status: aprovada pelo pedido de execução e publicação do usuário em 2026-12-07.

## Problema

Retomada de agentes está habilitada por padrão, mas a captura do ID depende de
integrações apresentadas como opcionais. Sem o ID, o snapshot conserva abas e
pastas, e o usuário só descobre a perda ao reabrir o Mercury. O comportamento de
uma instalação preparada não se reproduz automaticamente em uma instalação nova.

## Solução e esclarecimentos

Preparar/reparar automaticamente integrações Claude/Codex disponíveis ao iniciar
o servidor. Usar os instaladores protegidos existentes e os homes configurados;
preservar hooks/configuração do usuário e não executar modelos. Respeitar
resume_agents_on_restore=false, uma opção própria de preparação automática e a
desinstalação explícita por provedor. Não mudar consentimentos de Learn/Knowledge.
Guardar o último agente conhecido como metadado opcional do snapshot e mostrar
aviso por pane quando a retomada solicitada não tiver referência utilizável.
A pasta/shell continuam utilizáveis; vínculo válido recebido depois limpa o aviso.
Nunca escolher a conversa mais recente por diretório para compensar ID ausente.
A sessão nativa continua sendo retomada por ID; o Mercury não impõe outro modelo.

## Aceite

- Instalação nova com CLI disponível prepara sua integração antes do uso; só
  Claude/Codex participam da preparação automática desta entrega.
- Reinício idempotente não reescreve instalações saudáveis; hook removido ou
  registro global ausente provoca reparo. Ausência de CLI não instala software.
- Erro de escrita/configuração/transporte gera diagnóstico visível e não impede
  abrir Mercury. Arquivos inválidos ou links inseguros não são sobrescritos.
- Opções false e uninstall explícito impedem reinstalação; install explícito
  reabilita o provedor. As preferências acompanham o home do provedor.
- Snapshot compatível carrega último agente; falta de ID informa como recuperar
  pelo histórico e corrigir integração, sem abrir um chat arbitrário.
- Retomada por ID, dedupe, shell comum e handoff existente são preservados.
- Testes usam homes temporários, hooks/CLIs sintéticos e IPC quando aplicável.
  Build/fmt/Clippy, testes relevantes e revisão local precedem commit/push.

## Trade-offs e limites

Hooks passam a ser preparados automaticamente quando a retomada está ativa.
Usuários podem optar por não preparar e conservar retomada manual. Integrações de
projeto/plugins podem sobrepor registros globais; falhas devem ser diagnosticadas.
Chats antigos cujo ID nunca foi salvo exigem seleção manual uma vez. Não há
migração de autenticação, instalação de CLIs ou escolha automática de modelos.

## Tarefas e dependências

G1 configuração e preparação, G2 preferências e saúde dos hooks, G3 snapshot e
aviso, G4 testes/revisão/publicação. Reutilizar integration/config_file, session,
persist/restore e UI de panes. Sem dependências externas novas.
