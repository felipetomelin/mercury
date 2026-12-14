# Skills de terceiros por instalação opt-in

O Mercury não embute nem instala skills de terceiros por padrão. Um comando explícito, `mercury integration skills`, mostra o plano (origem, versão fixada, destino, arquivos) e só então delega ao instalador oficial de cada agente, mantendo um caminho por agente para não duplicar skills. Nunca puxa `main` automaticamente, não sobrescreve skills do usuário com o mesmo nome e registra o que instalou para remover só isso. O auto-install existente continua restrito aos hooks do próprio Mercury.

Isso vale porque uma skill vira instrução permanente do agente, o catálogo de terceiros muda com frequência e algumas skills dependem de outras (`grill-with-docs` exige `grilling` e `domain-modeling`) e escrevem arquivos no repositório do usuário. O Learn trata skills de terceiros como somente leitura.

Download: sem `--source`, `install --yes` busca cada arquivo em `raw.githubusercontent.com/<repo>/<commit fixado>/skills/...` (https, nunca branch ou tag móvel, redirecionamento só para o mesmo host, limites de tamanho/quantidade, timeout) e verifica todos os sha256 antes da primeira escrita. `--source DIR` verifica apenas os sha256 por arquivo; não confere o commit do checkout.
