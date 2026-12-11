# IDE web local como primeiro corte

A primeira IDE é uma aplicação web servida pelo próprio `mercury` e aberta em `localhost`; uma casca Tauri pode embrulhá-la depois, reaproveitando o core em Rust. O servidor HTTP e WebSocket escuta somente em `127.0.0.1`, exige um token por sessão e rejeita requisições cujo `Origin` ou `Host` não seja o esperado. Aceitamos a camada extra de segurança porque é o caminho mais barato para provar a API, e o navegador já oferece colar imagem, arrastar arquivos e microfone em `localhost`.

Anexos: imagem de até 16 MiB (limite atual do Mercury), até 20 arquivos por mensagem, em staging por 24 h e removidos depois. O caminho colado entra no prompt relativo ao workspace e com prefixo `@` por padrão; absoluto, aspas e prefixo são configuráveis por agente em um único ponto.

O ditado na IDE usa o mesmo motor local da TUI e entrega o texto no rascunho, com **Copiar rascunho**; o envio direto só vale depois do contrato de identidade da conversa (ver `docs/dev/voice-draft-tui.md`).
