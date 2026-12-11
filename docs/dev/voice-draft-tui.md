# Ditado: TUI de ponta a ponta com motor abstrato

O ditado local está ligado à TUI, **desligado por padrão** e disponível só no macOS. A revisão usa `ClientShellState`, `TextEditor` e a composição da TUI; captura e transcrição ficam atrás de portas, de modo que a suíte usa fakes e nunca abre o microfone nem roda whisper.

## Uso

1. Em `config.toml`, ligue e aponte o modelo (não há modelo embutido nem download; a escolha segue pendente da triagem com voz humana, ver `voice-model-triage.md`):

   ```toml
   [voice]
   enabled = true
   model_path = "/caminho/ggml-modelo.bin"   # obrigatório
   whisper_cli_path = "/caminho/whisper-cli" # opcional; padrão: whisper-cli no PATH
   language = "pt"                           # ou "auto"
   prompt = "cargo, clippy, src/main.rs"     # opcional, vocabulário genérico
   ```

2. `prefix+shift+v` (`keys.dictate`) inicia a gravação; o mesmo atalho para. `Esc` cancela e descarta o áudio, deixando o rascunho anterior intacto. Dentro da revisão a TUI consome todas as teclas, então o prefixo seguido do atalho também é tratado ali; qualquer outra tecla depois do prefixo é descartada, não digitada.
3. A tela mostra **Gravando (microfone ativo)** em vermelho, depois **Transcrevendo**, depois a revisão com o texto acrescentado ao fim do rascunho (nunca sobrescreve). Enter no editor insere quebra de linha e nunca envia. **F6: Copiar rascunho** emite somente `ClipboardWrite` com o texto integral. Não há envio ao agente, colagem na PTY nem Enter sintético.
4. O destino (workspace e terminal) é fixado ao iniciar. Trocar o foco não redireciona; se o terminal sumir ou for substituído, o texto vira rascunho **Recuperado**, editável e copiável.

`prefix+shift+v` não colide com `prefix+v` (dividir painel) nem com `prefix+shift+d` (fechar workspace). Há testes de colisão contra os atalhos padrão e de diagnóstico quando o usuário reatribui `dictate` a uma tecla já usada.

## Estados e mensagens

| Situação | Comportamento |
| --- | --- |
| `[voice] enabled = false` | "Ditado desligado: defina enabled = true em [voice]". |
| Modelo ausente ou inexistente | "Modelo de voz não configurado" ou "não encontrado", antes de qualquer pedido de permissão. A TUI segue usável. |
| `whisper-cli` ausente | "whisper-cli não encontrado", com a dica de `whisper_cli_path`. |
| Outra plataforma | "Ditado indisponível nesta plataforma". |
| Endpoint SSH ou remoto | "Ditado indisponível em endpoint remoto" (ADR). |
| Servidor sem `terminal_id` nos panes | Indisponível: sem identidade estável do terminal. |
| Permissão ainda não decidida | O primeiro atalho só **solicita** a permissão e avisa para acionar de novo. Consultar o estado nunca abre o microfone nem exibe prompt. |
| Permissão negada | Mensagem com o caminho em Ajustes do Sistema. Nada é iniciado. |
| Falha na captura ou na transcrição | Mensagem na revisão; o rascunho é preservado e uma nova tentativa começa limpa. |
| Resultado atrasado ou de sessão cancelada | Ignorado por id de sessão. |

## Módulos

- `src/voice/dictation.rs`: porta `DictationBackend` (iniciar, parar, cancelar, `poll`), a que a TUI enxerga.
- `src/voice/local_dictation.rs`: `LocalDictation` compõe `AudioCapture` (adaptador macOS) e `Transcriber`. O motor é construído a cada início a partir de `[voice]`, então recarregar a config vale sem reiniciar. A transcrição roda em thread própria; `Drop`, cancelar e erro liberam microfone e processo.
- `src/voice/engine.rs`: porta `Transcriber` (PCM mono `f32` + taxa, saída texto) e `WhisperCli`, que executa o `whisper-cli` do whisper.cpp com `Command` e vetor de argumentos, sem shell, sem rede e sem baixar modelo. O PCM é reamostrado para 16 kHz e gravado em WAV temporário **0600** (criação exclusiva) somente porque o `whisper-cli` lê arquivo. O arquivo é removido em sucesso, erro, timeout (120 s), cancelamento e panic (guarda `Drop`). A saída passa por `spoken_symbols_to_text` antes de entrar no rascunho.
- `src/config/voice.rs`: `[voice]` estrito (`deny_unknown_fields`); `language` não pode começar com `-` e `prompt` é uma linha de até 1000 caracteres, para nunca virar opção do binário.
- `src/protocol/wire.rs`: `ClientShellPane.terminal_id` (opcional, `#[serde(default)]`) leva a identidade estável do terminal do servidor local ao cliente. Servidores antigos não enviam o campo e o ditado fica indisponível.

## Contrato ainda não implementado (envio)

O envio ao agente continua fora de escopo. Para habilitá-lo, falta o contrato abaixo.

- Negociar `voice_draft_target_v1` para o endpoint **local**. Na mesma projeção lógica que o snapshot da shell, transmitir `VoiceDraftTargetsV1 { boot_id, projection_revision, panes: [{ pane_id, terminal_id, conversation_id }] }`. Obter `workspace_id` do pane na mesma revisão. `pane_id` serve apenas para resolver o foco inicial; `terminal_id` é a identidade estável do terminal e `conversation_id` é emitido pelo servidor/adaptador, muda ao trocar a conversa e não pode ser inferido do pane, PID, título ou status. Ausência desse dado desabilita o envio. Descartar metadados de outra geração da conexão, boot ou revisão; não oferecer a capacidade via SSH.
- Só após confirmação explícita, a operação local proposta `SubmitVoiceDraftV1 { boot_id, workspace_id, terminal_id, conversation_id, submission_id, text }` resolve e compara as quatro identidades **no servidor, atomicamente com a aceitação do texto** pelo adaptador da conversa. Usar `submission_id` para que a mesma confirmação não provoque duas entregas. O texto é um campo de mensagem, incluindo quebras de linha, não bytes de teclado/PTY. Se o adaptador não garante essa operação, o recurso permanece sem envio. Não fazer fallback para `Paste`, `TextCommit`, Enter sintético ou resolução pelo foco.
- Responder `Accepted { submission_id }` somente após aceitação pelo destino esperado; em alvo ausente, divergência, falta de suporte ou erro, preservar o texto para revisão. Uma resposta perdida não confirma entrega nem autoriza retry sem deduplicação. Antes de expor a ação, testar substituição da conversa entre o clique e a recepção, reinício, ausência de capacidade e confirmação duplicada.

## Testes

- `cargo test --locked -p mercury --bin mercury voice` cobre o motor (WAV, reamostragem, arquivo temporário 0600 e remoção, argumentos sem shell, cancelamento, timeout, falha), o `LocalDictation` (permissão, cancelamento, resultado por id, `Drop`), a config `[voice]` e o fluxo da TUI com fakes (iniciar, parar, transcrever, rascunho, copiar, cancelar, falha, resultado atrasado, foco trocado, remoto, plataforma sem suporte).
- Os testes de processo usam um script `sh` no lugar do `whisper-cli`; nenhum binário ou modelo real é executado.

## Teste manual pendente (TCC e voz real)

Não executado nesta rodada (sem autorização de microfone). Em um host macOS assinado com `NSMicrophoneUsageDescription`, ver `macos-voice-capture.md`:

1. Com `[voice] enabled = true`, `model_path` e `whisper-cli` válidos e permissão ainda indeterminada, acionar `prefix+shift+v`: deve só pedir a permissão. Negar e confirmar a mensagem; autorizar e acionar de novo.
2. Gravar uma frase em PT-BR com termos como "src barra main ponto rs", parar, e conferir o rascunho (`src/main.rs`), o indicador de gravação e que o microfone é liberado ao parar, cancelar (`Esc`) e no limite de 30 s.
3. Confirmar que nenhum `mercury-voice-*.wav` resta no diretório temporário após sucesso, erro e cancelamento, e que `F6` copia sem enviar nada ao agente.
4. Executar a validação com 20 a 30 frases de voz humana exigida pela ADR antes de fixar o modelo.
