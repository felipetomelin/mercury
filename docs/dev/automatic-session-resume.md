# Retomar o mesmo chat ao reabrir Mercury

A retomada está habilitada por padrão. Ao iniciar o servidor, Mercury também
prepara ou repara os hooks de sessão de Claude/Codex encontrados na instalação.
Não é necessário repetir uma configuração particular do autor do repositório.
A preparação usa PATH, CODEX_HOME e CLAUDE_CONFIG_DIR da instalação/servidor e não
instala os CLIs, autentica usuários nem chama modelos. No Unix os hooks exigem
bash e python3 disponíveis no PATH do servidor.

## Configuração

```toml
[session]
resume_agents_on_restore = true
auto_install_agent_integrations = true
```

Ambas são true quando omitidas. `resume_agents_on_restore=false` desativa retomada
e preparação. `auto_install_agent_integrations=false` desativa somente a preparação
automática; referências já salvas continuam utilizáveis para retomar conversas.
A preparação acontece no início do servidor, incluindo após handoff de ownership.
Depois de atualizar o binário, reinicie o servidor para aplicar o comportamento;
fechar e reabrir apenas um cliente pode manter o servidor antigo em execução.

## Preferências e configuração do provedor

`mercury integration uninstall codex` (ou claude) registra um opt-out no home do
respectivo provedor, em `.mercury-session-restore-disabled`. O próximo boot não
reinstala essa integração. `mercury integration install codex` reabilita-a após
uma instalação bem-sucedida. Não é necessário editar esse marcador manualmente.

Hooks próprios do usuário e suas opções são preservados pelos instaladores
existentes. A preparação automática Claude altera os hooks e preserva a statusline;
a instalação explícita continua oferecendo a integração completa. Config inválida,
asset não gerenciado, links inseguros ou erro de permissão não provocam sobrescrita
silenciosa nem impedem abrir Mercury: o diagnóstico indica o comando de reparo.
`mercury integration status` verifica registro global além da versão do script.
Overrides de projeto/plugins ainda podem bloquear o disparo dos hooks.

## Conversas antigas sem ID

Restaurar abas/diretórios não implica que um ID de conversa tenha sido salvo.
O snapshot passa a conservar o último agente reconhecido. Quando não existe
referência utilizável, o shell abre com um aviso por pane, também disponível no
campo restore_error da API pane.info. O aviso não bloqueia entrada e desaparece
ao receber um vínculo válido. Se retomar estiver desativado não há aviso.

Para um chat antigo cujo ID nunca foi registrado, abra a conversa uma vez pelo
Histórico depois de reparar a integração. Mercury não escolhe o último chat do
diretório: isso poderia associar a conversa errada. Snapshots antigos sem qualquer
evidência do agente não permitem diagnosticar retroativamente qual CLI estava aberto.

A retomada executa o comando nativo por ID (por exemplo, codex resume ID). O
Mercury não força outro modelo; a configuração da conversa é recuperada pelo CLI.
Autenticação, presença do transcript e compatibilidade do CLI continuam necessárias.

## Evidências e testes

Testes usam homes de agentes temporários. Cobrem preparação nova, reparo de
registro ausente, idempotência, preservação de hooks, opt-outs, configuração
inválida e aviso com shell utilizável. O teste de integração
`automatic_hooks_capture_id_and_cold_restart_resumes_without_history_selection`
usa servidor, socket, hook instalado e snapshot reais, com CLI sintético. Após
registrar o ID pelo hook e encerrar o processo, um novo servidor retoma exatamente
esse ID sem seleção de Histórico. Não usa autenticação/modelo ou chats pessoais.

O workflow Automatic conversation restore executa esses contratos em Linux/macOS.
Isso valida os ambientes observados; qualificação nativa Windows é separada.
