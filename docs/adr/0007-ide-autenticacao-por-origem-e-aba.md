# Autenticação da IDE por origem e aba

Decisão aprovada explicitamente pelo usuário em 2026-12-14, nesta conversa:
substituir o cookie compartilhado entre portas por fragmento URL + sessionStorage
por origem/aba, com Authorization Bearer explícito. Uma aba independente precisa
do link novamente. Esta decisão substitui somente a autenticação da ADR 0005.

## Motivo

NET-01 (`.audit/report.md`): cookies não são isolados por porta. Um serviço no
mesmo hostname, em outra porta, pode receber o cookie HttpOnly/SameSite e reutilizar
seu valor como Bearer. Renomear o cookie ou incluir a porta no nome não corrige isso.

## Contrato

- `mercury ide` imprime `http://127.0.0.1:PORT/#t=TOKEN` como saída intencional
  para o usuário. O fragmento não participa da requisição HTTP.
- A página captura o fragmento, remove-o da entrada atual do histórico com
  replaceState antes de chamar a API e guarda o token em sessionStorage. Sem
  permissão de storage, mantém somente em memória; reload então pede o link.
- sessionStorage separa origens (inclusive portas) e abas independentes. Reload
  da mesma aba preserva acesso; fechar a aba descarta o storage. Duplicação de
  aba/restauração pelo navegador pode copiar/restaurar seu estado; não é uma
  revogação criptográfica por aba. Não criamos abas com opener nem replicação.
- GET attention, POST RPC e SSE por fetch streaming enviam Authorization Bearer
  explicitamente, com credentials omit. Login manual guarda o token pela mesma
  fronteira e tenta novamente sem query/navegação. Token inválido gera 401/gate.
- Nenhuma API aceita cookie ou query como credencial; não há fallback legado,
  Set-Cookie de autenticação ou token em localStorage/logs. O link impresso é
  segredo e não deve ser compartilhado nem redirecionado para arquivos públicos.
- HTML/JS/CSS/favicon são agora um shell público, sem dados sensíveis. É uma
  mudança aprovada em relação ao shell protegido: permite carregar o código que
  lê o fragmento e a tela de login. Sessões, prompts, anexos, eventos e operações
  continuam autenticados no servidor antes de chegar ao backend.
- Bind loopback, Host/Origin exatos, CSP, ausência de aprovação CORS, allowlist,
  enquadramento e limites permanecem. CSRF não depende mais de cookie ambiente:
  Authorization explícito exige preflight entre origens, não aprovado. A UI
  continua enviando X-Mercury-IDE; clientes nativos Bearer não precisam dele.

## Launcher e limites

No macOS, --open passa o link por stdin ao osascript, não argv. No Windows usa
stdin do PowerShell não interativo/sem perfil. Os filhos têm stdout/stderr
suprimidos. No Linux/outros, xdg-open só recebe o shell público sem fragmento;
o usuário abre o link completo impresso para autenticar, evitando expor segredo
em argv do opener. Não há arquivo temporário com o token. Os ramos Windows/Linux
não foram executados no host macOS desta mudança; validação nativa permanece
necessária. O teste macOS usa executáveis falsos, sem abrir navegador pessoal.

sessionStorage é acessível a JavaScript da mesma origem: XSS continua capaz de
roubar credenciais. CSP e renderização como texto permanecem necessárias. O link
pode ser visto em scrollback/clipboard e pelo usuário: não é proteção contra
processos com privilégios equivalentes ou navegador comprometido. Cookies de
uma execução antiga não são migrados: reiniciar a IDE cria outro token.

Validação e limitações desta implementação: `.audit/fix-auth.md`.
