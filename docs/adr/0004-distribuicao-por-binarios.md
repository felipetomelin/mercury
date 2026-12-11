# Distribuição por binários pré-compilados

O Mercury é distribuído por binários pré-compilados (macOS arm64 e Intel, Linux x64 e arm64, Windows x64), uma fórmula Homebrew binária em tap próprio e um pacote npm no padrão de pacotes opcionais por plataforma, todos gerados por CI em runners do GitHub com checksums e atestação de proveniência. O nome `mercury` já existe no Homebrew core e no npm, então os nomes públicos são `felipetomelin/mercury/mercury` e `@felipetomelin/mercury`. Uma instalação gerenciada por brew ou npm não se autoatualiza; o `mercury update` aponta para o gerenciador.

Compilar de fonte no usuário exigiria Zig 0.16 e Rust pinado, e por isso não é o caminho padrão. Publicar é irreversível para quem já instalou, então nenhum release sai antes de um ensaio em runner limpo.

Em aberto: propriedade do domínio `mercury.dev` (decide o feed do updater), assinatura e notarização, glibc ou musl no Linux, Windows arm64, e onde fica o modelo de voz.

O primeiro release Linux é glibc (Ubuntu 22.04 ou mais recente); musl fica para depois de testar o build do PTY e do Ghostty. O catálogo de detecção de agentes, hoje apontado para `mercury.dev`, passa a ser servido pelo GitHub Releases, como o feed do atualizador.
