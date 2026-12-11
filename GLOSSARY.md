# Mercury

Workspace para operar agentes de programação e acompanhar suas sessões.

## Composição de prompts

**Rascunho de prompt**:
Texto editável associado a um destino de conversa, que ainda não foi enviado ao agente.

**Ditado de prompt**:
Captura de voz que produz texto para um **Rascunho de prompt**, não uma mensagem enviada ao agente.
_Evitar_: comando de voz, envio por voz

**Motor de transcrição**:
Componente local, atrás de uma porta, que converte o áudio capturado em texto sem rede; hoje o `whisper-cli` com o modelo que o usuário configura em `[voice]`.
_Evitar_: serviço de voz, reconhecimento na nuvem

## Orquestração

**Fila de mensagens**:
FIFO de texto digitado e enfileirado explicitamente para um agente, em memória do servidor. Permite pausa e cancelamento de itens ainda não enviados. Só entrega em Idle e pronto, com pane e terminal originais; não habilita envio de ditado nem garante identidade de conversa. Reiniciar descarta a fila.

**Perfil de agente**:
Preset de lançamento salvo em `[agent_profiles.<nome>]`, com modelo, esforço e instruções suportadas pelo agente. Aplica-se apenas ao `agent.start`, nunca altera um agente em execução nem concede permissões. CLI: `mercury agent start ... --profile NOME`.

**Estado de atenção**:
Situação de um agente para o usuário: **precisa de você**, **trabalhando sozinho** ou **terminou e ainda não foi visto**.
_Evitar_: status, estado do agente

**Painel de orquestração**:
Interface que mostra sessões e **Estados de atenção** e recebe prompts, sem editar código.
_Evitar_: IDE de código, editor
