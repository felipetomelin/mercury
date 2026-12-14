# Distribuição por binários pré-compilados

O Mercury é distribuído por binários pré-compilados (macOS arm64 e Intel, Linux x64 e arm64), uma fórmula Homebrew binária em tap próprio e um pacote npm no padrão de pacotes opcionais por plataforma, todos gerados por CI em runners do GitHub com checksums e atestação de proveniência. O nome `mercury` já existe no Homebrew core e no npm, então os nomes públicos são `felipetomelin/mercury/mercury` e `@ftomelin/mercury`. Uma instalação gerenciada por brew ou npm não se autoatualiza; o `mercury update` aponta para o gerenciador.

Compilar de fonte no usuário exigiria Zig 0.16 e Rust pinado, e por isso não é o caminho padrão. Publicar é irreversível para quem já instalou, então nenhum release sai antes de um ensaio em runner limpo.

Decidido: o feed do updater é o GitHub Releases do repositório `felipetomelin/mercury`; nenhum domínio de terceiros (`mercury.dev` não pertence ao mantenedor) entra no caminho de atualização. Um alias em `ftomelin.dev` (Cloudflare) é opcional e futuro. Em aberto: assinatura e notarização, glibc ou musl no Linux, e onde fica o modelo de voz.

O primeiro release Linux é glibc (Ubuntu 22.04 ou mais recente); musl fica para depois de testar o build do PTY e do Ghostty. O catálogo de detecção de agentes passa a ser servido pelo GitHub Releases, como o feed do atualizador.

Windows nativo fica fora do release por enquanto. O CI real mostrou que o Zig 0.16.0 não compila o simdutf vendido do libghostty-vt para `x86_64-windows-msvc` (detalhes em `docs/dev/cross-platform-status.md`), então o alvo foi retirado da matriz de release, do `latest.json`, do pacote npm e do workflow. O código específico de Windows no app, o `install.ps1` e o `package_windows_conpty.py` permanecem, e o job Windows do `ci.yml` segue informativo. Condição para reabrir: atualizar o libghostty-vt vendido para uma versão que compile no Windows, ou fechar um alvo `windows-gnu` funcional; em qualquer dos casos, reinserir a linha em `targets.json`, `latest.json`, `npm/` e `release.yml` com teste.


## Decisoes de lancamento (0.10.0)

- **Versao.** A primeira versao publicada e a 0.10.0 (tag `v0.10.0`). O 1.0 fica
  para quando as lacunas conhecidas fecharem.
- **Escopo npm.** `@ftomelin/mercury` e os pacotes de plataforma sob o mesmo
  escopo, o do usuario `ftomelin` (nao exige criar organizacao).
- **macOS sem assinatura.** O binario nao e assinado nem notarizado: nao ha
  certificado Developer ID. O release informa isso. Quem baixa pelo navegador
  ve o aviso do Gatekeeper; instalacoes por Homebrew, npm e `curl` nao deveriam
  marcar o arquivo com quarentena, mas isso nao foi medido com o artefato real.
  O ditado por voz depende de chave de permissao do microfone e precisara de
  assinatura quando sair da espera.
