# Mercury

Workspace para operar agentes de programação e acompanhar suas sessões.

## Composição de prompts

**Rascunho de prompt**:
Texto editável associado a um destino de conversa, que ainda não foi enviado ao agente.

**Ditado de prompt**:
Captura de voz que produz texto para um **Rascunho de prompt**, não uma mensagem enviada ao agente.
_Evitar_: comando de voz, envio por voz

## Orquestração

**Estado de atenção**:
Situação de um agente para o usuário: **precisa de você**, **trabalhando sozinho** ou **terminou e ainda não foi visto**.
_Evitar_: status, estado do agente

**Painel de orquestração**:
Interface que mostra sessões e **Estados de atenção** e recebe prompts, sem editar código.
_Evitar_: IDE de código, editor
