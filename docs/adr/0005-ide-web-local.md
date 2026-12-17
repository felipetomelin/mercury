# IDE web local como primeiro corte

**Autenticação substituída pela ADR 0007 (aprovação explícita em 2026-12-14).**
As decisões abaixo sobre página protegida e cookie/query descrevem o contrato
anterior; não são fallback permitido. O contrato vigente é fragmento,
sessionStorage por origem/aba e Authorization explícito nas APIs.

A primeira IDE é uma aplicação web servida pelo próprio `mercury` e aberta em `localhost`; uma casca Tauri pode embrulhá-la depois, reaproveitando o core em Rust. O servidor HTTP e WebSocket escuta somente em `127.0.0.1`, exige um token por sessão e rejeita requisições cujo `Origin` ou `Host` não seja o esperado. Aceitamos a camada extra de segurança porque é o caminho mais barato para provar a API, e o navegador já oferece colar imagem, arrastar arquivos e microfone em `localhost`.

Anexos: imagem de até 16 MiB (limite atual do Mercury), até 20 arquivos por mensagem, em staging por 24 h e removidos depois. O caminho colado entra no prompt relativo ao workspace e com prefixo `@` por padrão; absoluto, aspas e prefixo são configuráveis por agente em um único ponto.

O ditado na IDE usa o mesmo motor local da TUI e entrega o texto no rascunho, com **Copiar rascunho**; o envio direto só vale depois do contrato de identidade da conversa (ver `docs/dev/voice-draft-tui.md`).

A página inicial também exige o token: sem ele, `GET /` responde 401 como as demais rotas, para que o servidor local não revele a própria existência. A URL impressa pelo `mercury ide` já leva o token, então o uso normal não muda.

O "visto" de cada conclusão é guardado no servidor, em memória, por sessão, e compartilhado por CLI, TUI e IDE. Reiniciar o servidor zera o estado e nada é gravado em disco.

A URL de entrada usa `/?t=TOKEN`: o servidor valida a credencial, define um cookie de sessão `HttpOnly; SameSite=Strict; Path=/` e responde 302 para `/`, sem token no `Location`; não há log de URL ou cookie. Todas as páginas, estáticos e rotas API aceitam esse cookie ou `Authorization: Bearer`, com `Host` e `Origin` validados; `POST /api/rpc` autenticado só por cookie também exige o cabeçalho customizado `X-Mercury-IDE`, sem CORS para aprovar requisições de outra origem. `attention.get` e `attention.mark_seen` usam o mesmo store em memória do foco da TUI, por pane e `completion_seq`, sem persistência e sem recuar o visto.
