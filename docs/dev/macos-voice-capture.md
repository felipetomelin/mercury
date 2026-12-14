# Captura de voz no macOS: adaptador nativo

Para alvos macOS, o build do Mercury compila `src/voice/macos_capture.m` com
ARC via `xcrun`, empacota o objeto em uma biblioteca estática e configura a
linkagem com AVFoundation e Foundation. Outros alvos ignoram esse passo.
O wrapper Rust é privado e não é chamado na inicialização, na CLI, na TUI
ou por IPC. O build não consulta TCC nem abre a entrada de áudio.

- Consulte `mercury_mac_capture_permission_status` sem abrir o microfone. Só
  chame `mercury_mac_capture_request_permission` após uma ação explícita; seu
  retorno `OK` não significa que o usuário aceitou. Consulte o status novamente.
- `mercury_mac_capture_start` exige autorização prévia, não exibe prompt e
  retorna um handle em caso de sucesso. O tap do `AVAudioEngine` converte os
  canais de entrada para PCM mono `float32` na taxa nativa, sem reamostragem.
  Cada sessão tem um limite de 30 s por relógio monotônico e por número de
  amostras, sem gravação em disco nem envio de áudio.
- `stop` encerra a entrada e retorna uma visão emprestada do PCM, válida até
  `cancel` ou `destroy`. `cancel` libera o buffer sem retornar áudio. Chame
  `destroy` uma vez em ambos os caminhos. Serialize as operações do handle
  e não use o ponteiro retornado após invalidá-lo.

O wrapper separa consulta, pedido de autorização e início da sessão. O
`stop` consome a sessão, copia o PCM para um `Vec<f32>` e libera o handle;
uma captura vazia retorna `None`. `cancel` e `Drop` descartam a entrada sem
retornar áudio. Antes do macOS 10.14, a autorização é tratada como indisponível.

## Exercício sem hardware

Na raiz do worktree, execute `bash scripts/test_macos_capture.sh`. O script
compila o adaptador isoladamente e testa o mesmo caminho de ingestão com
`AVAudioPCMBuffer` sintético. Não cria um `AVAudioEngine`, não consulta TCC e
não pede permissão. Somente artefatos temporários da compilação vão ao disco.

Execute também `cargo test --locked -p mercury --bin mercury macos_capture::tests`
no macOS. Os testes Rust usam uma ABI simulada para verificar status, PCM
e liberação de recursos. Um teste referencia os seis símbolos da biblioteca
real para obrigar a linkagem, sem chamá-los.

## Validação manual pendente (TCC)

Somente em uma rodada com autorização explícita para usar o microfone:

1. Use um host de teste com identidade de assinatura estável,
   `NSMicrophoneUsageDescription` no `Info.plist` e o entitlement de entrada
   de áudio apropriado à assinatura/sandbox.
2. Com autorização ainda não determinada, confirme que consultar status ou
   tentar iniciar não exibe prompt. Acione o pedido separadamente, negue e
   confirme que o adaptador não inicia. Repita com autorização concedida.
3. Grave uma amostra curta e confirme que `stop` retorna PCM não vazio;
   em sessões separadas, confirme que `cancel` descarta o áudio e que o
   microfone é liberado também no limite de 30 s.
